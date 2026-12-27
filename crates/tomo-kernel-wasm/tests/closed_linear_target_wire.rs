use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::{session_document::DocumentGeometryV2, KernelSessionV2},
    Curve3D,
};

const WALLS: &str = "00000000-0000-0000-0000-000000000010";
const RECTANGLE: &str = "00000000-0000-0000-0000-000000000011";

fn plane() -> Plane {
    Plane {
        origin: Vec3::new(13., -4., 0.), x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0.6, 0.8), normal: Vec3::new(0., -0.8, 0.6),
    }
}

fn p(x: f64, y: f64) -> Vec3 {
    plane().point_at(x, y)
}

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let input = req.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_CLOSED_LINEAR_TARGET_WITNESS").is_some() {
        println!("CLOSED_LINEAR_TARGET_WIRE {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    rpc(r, doc, json!({"op":"execute","expectedRevision":rev,"command":command}))
}

fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = rpc(r, doc, json!({"op":"checkpoint","expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}

fn seed(r: &mut KernelDocumentRegistryV2, doc: &str, rectangle: bool) -> String {
    assert_eq!(rpc(r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":WALLS,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["revision"], 1);
    let geometry = if rectangle {
        // Power-of-two sides preserve these tilted authored corners exactly.
        json!({"type":"rectangle","id":"rail","placement":plane(),"width":4.,"height":4.})
    } else {
        json!({"type":"polyline","id":"rail","points":[p(0.,0.),p(4.,0.),p(4.,4.),p(0.,4.)],"closed":true})
    };
    let created = execute(r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":WALLS,"object_id":RECTANGLE,"geometry":geometry
    }}}));
    assert_eq!(created["revision"], 2, "{created}");
    for (i, (id, a, b)) in [("lower",p(2.,-1.),p(2.,0.5)), ("upper",p(2.,3.5),p(2.,5.))]
        .into_iter().enumerate()
    {
        assert_eq!(execute(r, doc, 2+i as u64, json!({"type":"line","id":id,"start":a,"end":b}))["ok"], true);
    }
    let knife = json!({"type":"polyline","id":"seam-knife",
        "points":[p(-2.,-4.),p(0.,0.),p(3.,6.)],"closed":false});
    assert_eq!(execute(r, doc, 4, knife)["ok"], true);
    // This knife crosses the projected outline but misses both finite edges in 3D.
    let skew = plane().normal * 0.05;
    assert_eq!(execute(r, doc, 5, json!({"type":"line","id":"skew","start":p(2.,-1.)+skew,
        "end":p(2.,5.)+skew}))["ok"], true);
    checkpoint(r, doc, 6)
}

fn assert_path(s: &KernelSessionV2, id: &str, closed: bool, expected: &[Vec3]) {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        s.entity(&EntityIdV2(id.into())) else { panic!("missing native polyline {id}") };
    assert_eq!(curve.degree, 1);
    assert_eq!(curve.closed, closed);
    assert_eq!(curve.control_points.len(), expected.len());
    for (actual, want) in curve.control_points.iter().zip(expected) {
        assert_eq!(actual.weight, 1.);
        assert!(actual.pos.distance(*want) <= 1e-9, "{actual:?} != {want:?}");
    }
}

fn assert_layer(s: &KernelSessionV2, id: &str, uuid: Option<&str>) {
    let row = s.document_graph().unwrap().objects.iter().find(|row|
        matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id: native } if native.0 == id)
    ).expect("missing authored curve binding");
    assert_eq!(row.layer.0, WALLS);
    if let Some(uuid) = uuid {
        assert_eq!(row.id.0, uuid);
    }
}

fn committed_view(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, id: &str) -> Value {
    let reply = rpc(r, doc, json!({"op":"read","expectedRevision":rev,"entityId":id,"chordTolerance":0.001}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["views"][0].clone()
}

#[test]
fn finite_knives_split_native_tilted_rectangle_and_keep_one_wrapped_path() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "closed-linear-finite-split";
    let before = seed(&mut r, doc, true);
    let old = KernelSessionV2::import_checkpoint_json("linear-target-original", &before).unwrap();
    let split = |cutters: &[&str]| json!({"type":"replace_exact","edit":{
        "operation":"split_batch","targets":["rail"],"cutters":cutters,"points":[],"chart":Plane::xy(),
        "output_prefix":"piece"
    }});
    for knives in [&["lower"][..], &["skew"][..]] {
        assert_eq!(execute(&mut r, doc, 6, split(knives))["ok"], false);
        assert_eq!(checkpoint(&mut r, doc, 6), before);
    }
    let preview = execute(&mut r, doc, 6, json!({"type":"preview","owner":"closed-linear-split","base_revision":6,
        "edit":split(&["lower","upper","skew"])}));
    assert_eq!(preview["ok"], true, "{preview}");
    let out = &preview["result"]["reply"]["output"];
    assert_eq!(out["change"]["upserted"], json!(["piece:0:0","piece:0:1"]));
    assert_eq!(out["change"]["removed"], json!(["rail"]));
    let stage = rpc(&mut r, doc, json!({"op":"read","expectedRevision":6,"chordTolerance":0.001,
        "entityIds":["piece:0:0","piece:0:1"],"previewLease":out["lease"]}));
    assert_eq!(stage["ok"], true, "{stage}");
    let ghosts = stage["result"]["views"].as_array().unwrap();
    assert_eq!(ghosts.len(), 2);
    assert_eq!(checkpoint(&mut r, doc, 6), before);
    assert_eq!(execute(&mut r, doc, 6, json!({"type":"commit_preview","lease":out["lease"]}))["revision"], 7);
    for (id, ghost) in ["piece:0:0","piece:0:1"].into_iter().zip(ghosts) {
        assert_eq!(committed_view(&mut r, doc, 7, id), *ghost);
    }

    let mut cold = KernelSessionV2::import_checkpoint_json("closed-linear-split-cold",&checkpoint(&mut r,doc,7)).unwrap();
    let right = [p(2.,0.),p(4.,0.),p(4.,4.),p(2.,4.)];
    let left = [p(2.,4.),p(0.,4.),p(0.,0.),p(2.,0.)];
    assert_path(&cold, "piece:0:0", false, &right);
    assert_path(&cold, "piece:0:1", false, &left);
    assert_layer(&cold, "piece:0:0", None);
    assert_layer(&cold, "piece:0:1", None);
    for id in ["lower","upper","seam-knife","skew"] {
        let id = EntityIdV2(id.into());
        assert_eq!(cold.entity(&id), old.entity(&id));
    }
    let graph = cold.document_graph().unwrap().clone();
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(), old.document_graph());
    assert_eq!(cold.entity(&EntityIdV2("rail".into())), old.entity(&EntityIdV2("rail".into())));
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_path(&cold, "piece:0:1", false, &left);
    assert_eq!(cold.document_graph(), Some(&graph));

    let seam_doc = "closed-linear-shared-seam";
    seed(&mut r, seam_doc, false);
    let seam = execute(&mut r, seam_doc, 6, split(&["seam-knife"]));
    assert_eq!(seam["revision"], 7, "{seam}");
    assert_eq!(seam["result"]["reply"]["output"]["change"]["upserted"], json!(["piece:0:0","piece:0:1"]));
    let cold = KernelSessionV2::import_checkpoint_json("closed-linear-seam-cold",&checkpoint(&mut r,seam_doc,7)).unwrap();
    assert_path(&cold, "piece:0:0", false, &[p(0.,0.),p(4.,0.),p(4.,4.),p(2.,4.)]);
    assert_path(&cold, "piece:0:1", false, &[p(2.,4.),p(0.,4.),p(0.,0.)]);
}

fn trim(chart: Plane, uv: [f64; 2], world: Option<Vec3>) -> Value {
    let mut edit = json!({"operation":"trim_picked","curve":"rail","cutters":["lower","upper"],
        "chart":chart,"pick":uv,"output_prefix":"keep"});
    if let Some(hit) = world {
        edit["world_picks"] = json!([hit]);
    }
    json!({"type":"curve_edit","edits":[edit]})
}

#[test]
fn trim_closed_rectangle_keeps_actual_3d_survivor_original_walls_id_and_legacy_uv() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "closed-linear-world-trim";
    let before = seed(&mut r, doc, true);
    let old = KernelSessionV2::import_checkpoint_json("closed-linear-trim-original",&before).unwrap();
    let f = plane();
    let edge = Plane { x_axis:f.y_axis, y_axis:f.normal, normal:f.x_axis, ..f };
    let uv = [1.5,0.];
    // The two opposite sides have the same edge-on UV. Only the real 3D
    // evidence distinguishes which one the user picked.
    assert_eq!(execute(&mut r,doc,6,trim(edge,uv,None))["ok"],false);
    assert_eq!(checkpoint(&mut r,doc,6),before);
    let old_view = committed_view(&mut r,doc,6,"rail");
    let preview = execute(&mut r,doc,6,json!({"type":"preview","owner":"closed-linear-trim","base_revision":6,
        "edit":trim(edge,uv,Some(p(4.,1.5)))}));
    assert_eq!(preview["ok"],true,"{preview}");
    let out = &preview["result"]["reply"]["output"];
    assert_eq!(out["change"]["upserted"],json!(["rail"]));
    assert_eq!(out["change"]["removed"],json!([]));
    let stage = rpc(&mut r,doc,json!({"op":"read","expectedRevision":6,"chordTolerance":0.001,
        "entityIds":["rail"],"previewLease":out["lease"]}));
    assert_eq!(stage["ok"],true,"{stage}");
    let ghost = &stage["result"]["views"][0];
    assert_ne!(ghost["display"]["positions"], old_view["display"]["positions"]);
    assert_eq!(checkpoint(&mut r,doc,6),before);
    assert_eq!(execute(&mut r,doc,6,json!({"type":"commit_preview","lease":out["lease"]}))["revision"],7);
    assert_eq!(*ghost,committed_view(&mut r,doc,7,"rail"));

    let left = [p(2.,4.),p(0.,4.),p(0.,0.),p(2.,0.)];
    let right = [p(2.,0.),p(4.,0.),p(4.,4.),p(2.,4.)];
    let mut cold = KernelSessionV2::import_checkpoint_json("closed-linear-trim-cold",&checkpoint(&mut r,doc,7)).unwrap();
    assert_path(&cold,"rail",false,&left);
    assert_layer(&cold,"rail",Some(RECTANGLE));
    assert_eq!(cold.document_graph(),old.document_graph());
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(cold.entity(&EntityIdV2("rail".into())),old.entity(&EntityIdV2("rail".into())));
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_path(&cold,"rail",false,&left);
    assert_layer(&cold,"rail",Some(RECTANGLE));

    for (doc, choice, expected) in [
        ("closed-linear-opposite-world",trim(edge,uv,Some(p(0.,1.5))),right),
        ("closed-linear-native-uv",trim(f,[4.,1.5],None),left),
    ] {
        assert_eq!(rpc(&mut r,doc,json!({"op":"stage_open","archive":before}))["revision"],6);
        let reply = execute(&mut r,doc,6,choice);
        assert_eq!(reply["revision"],7,"{reply}");
        let cold = KernelSessionV2::import_checkpoint_json("closed-linear-other-trim",&checkpoint(&mut r,doc,7)).unwrap();
        assert_path(&cold,"rail",false,&expected);
        assert_layer(&cold,"rail",Some(RECTANGLE));
    }
}

#[test]
fn trim_multiple_linear_survivors_keeps_the_source_binding_and_inherits_the_layer() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "closed-linear-multiple-trim";
    seed(&mut r, doc, false);
    for (i, (id, x)) in [("left-cut",1.),("right-cut",3.)].into_iter().enumerate() {
        let made = execute(&mut r, doc, 6+i as u64, json!({"type":"line","id":id,"start":p(x,-1.),"end":p(x,5.)}));
        assert_eq!(made["ok"], true, "{made}");
    }
    let before = checkpoint(&mut r,doc,8);
    let old = KernelSessionV2::import_checkpoint_json("closed-linear-multiple-before",&before).unwrap();
    let hit = p(2.,0.);
    let reply = execute(&mut r,doc,8,json!({"type":"curve_edit","edits":[{
        "operation":"trim_picked","curve":"rail","cutters":["left-cut","right-cut"],"chart":plane(),
        "pick":[2.,0.],"world_picks":[hit],"output_prefix":"keep"
    }]}));
    assert_eq!(reply["revision"],9,"{reply}");
    assert_eq!(reply["result"]["reply"]["output"]["change"]["removed"],json!([]));
    let mut cold = KernelSessionV2::import_checkpoint_json("closed-linear-multiple-after",&checkpoint(&mut r,doc,9)).unwrap();
    assert_path(&cold,"rail",false,&[p(3.,0.),p(4.,0.),p(4.,4.),p(3.,4.)]);
    assert_path(&cold,"keep:2",false,&[p(1.,4.),p(0.,4.),p(0.,0.),p(1.,0.)]);
    let Some(KernelEntityV2::Curve { curve:Curve3D::Line { start,end }, .. }) =
        cold.entity(&EntityIdV2("keep:1".into())) else { panic!("missing top linear survivor") };
    assert!(start.distance(p(3.,4.)) <= 1e-9 && end.distance(p(1.,4.)) <= 1e-9);
    assert_layer(&cold,"rail",Some(RECTANGLE));
    for id in ["keep:1","keep:2"] { assert_layer(&cold,id,None); }
    let graph = cold.document_graph().unwrap().clone();
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(),old.document_graph());
    assert_eq!(cold.entity(&EntityIdV2("rail".into())),old.entity(&EntityIdV2("rail".into())));
    assert!(cold.entity(&EntityIdV2("keep:1".into())).is_none());
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(),Some(&graph));
    assert_layer(&cold,"rail",Some(RECTANGLE));
}

#[test]
fn exact_3d_overlap_at_seam_is_not_a_cut_but_a_nearly_parallel_crossing_is() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "closed-linear-overlap";
    let p = Vec3::new;
    let [a,b,c,d] = [p(0.,0.,0.),p(3.,3.,9.),p(3.,4.,9.),p(0.,1.,0.)];
    let epsilon = 4.*f64::EPSILON;
    assert_eq!(rpc(&mut r,doc,json!({"op":"open"}))["ok"],true);
    for (i, cmd) in [
        json!({"type":"polyline","id":"rail","points":[a,b,c,d],"closed":true}),
        json!({"type":"line","id":"overlap","start":a,"end":p(1.,1.,3.)}),
        json!({"type":"line","id":"upper","start":p(1.5,2.4,4.5),"end":p(1.5,2.6,4.5)}),
        json!({"type":"line","id":"near-parallel","start":p(1.,1.+epsilon,3.),"end":p(2.,2.-epsilon,6.)}),
    ].into_iter().enumerate() {
        assert_eq!(execute(&mut r,doc,i as u64,cmd)["revision"],i+1);
    }
    let split = |cutters:&[&str]| json!({"type":"replace_exact","edit":{
        "operation":"split_batch","targets":["rail"],"cutters":cutters,"points":[],"chart":Plane::xy(),
        "output_prefix":"piece"
    }});
    let before = checkpoint(&mut r,doc,4);
    let bad = execute(&mut r,doc,4,split(&["overlap","upper"]));
    assert_eq!(bad["ok"],false,"{bad}");
    assert!(bad["error"]["message"].as_str().unwrap().contains("two distinct finite contacts"),"{bad}");
    assert_eq!(checkpoint(&mut r,doc,4),before);
    let done = execute(&mut r,doc,4,split(&["overlap","upper","near-parallel"]));
    assert_eq!(done["revision"],5,"{done}");
    assert_eq!(done["result"]["reply"]["output"]["change"]["upserted"],json!(["piece:0:0","piece:0:1"]));
    let after = KernelSessionV2::import_checkpoint_json("closed-overlap-both-real-cuts",&checkpoint(&mut r,doc,5)).unwrap();
    let (lower,upper) = (p(1.5,1.5,4.5),p(1.5,2.5,4.5));
    assert_path(&after,"piece:0:0",false,&[lower,b,c,upper]);
    assert_path(&after,"piece:0:1",false,&[upper,d,a,lower]);
}

#[test]
fn closed_linear_edits_count_exactly_concurrent_knives_once_but_keep_distinct_contacts() {
    let mut r = KernelDocumentRegistryV2::default();
    let p = |x,y| Vec3::new(x,y,0.);
    let doc = "closed-linear-concurrent-knives";
    assert_eq!(rpc(&mut r,doc,json!({"op":"open"}))["ok"],true);
    let line = |id, start, end| json!({"type":"line","id":id,"start":start,"end":end});
    for (i, cmd) in [
        json!({"type":"polyline","id":"rail","points":[p(-2.,0.),p(5.,0.),p(5.,4.),p(-2.,4.)],"closed":true}),
        line("vertical",p(0.,-1.),p(0.,1.)),
        // The second endpoint is exactly -2 times the first in binary64.
        // Both knives cross at one literal point but t rounds differently.
        line("oblique",p(-0.01,-0.15),p(0.02,0.3)),
        line("upper",p(0.,3.),p(0.,5.)),
        line("nearby",p(2e-9,-1.),p(2e-9,1.)),
    ].into_iter().enumerate() {
        assert_eq!(execute(&mut r,doc,i as u64,cmd)["revision"],i+1);
    }
    let before = checkpoint(&mut r,doc,5);
    let split = |cutters: &[&str]| json!({"type":"replace_exact","edit":{
        "operation":"split_batch","targets":["rail"],"cutters":cutters,"points":[],"chart":Plane::xy(),
        "output_prefix":"piece"
    }});
    let knives = ["vertical","oblique","upper"];
    let changed = execute(&mut r,doc,5,split(&knives));
    assert_eq!(changed["revision"],6,"{changed}");
    assert_eq!(changed["result"]["reply"]["output"]["change"]["upserted"],json!(["piece:0:0","piece:0:1"]));
    let s = KernelSessionV2::import_checkpoint_json("closed-concurrent-split",&checkpoint(&mut r,doc,6)).unwrap();
    assert_path(&s,"piece:0:0",false,&[p(0.,0.),p(5.,0.),p(5.,4.),p(0.,4.)]);
    assert_path(&s,"piece:0:1",false,&[p(0.,4.),p(-2.,4.),p(-2.,0.),p(0.,0.)]);

    let doc = "closed-linear-concurrent-trim";
    assert_eq!(rpc(&mut r,doc,json!({"op":"stage_open","archive":before}))["revision"],5);
    let reply = execute(&mut r,doc,5,json!({"type":"curve_edit","edits":[{
        "operation":"trim_picked","curve":"rail","cutters":knives,"chart":Plane::xy(),"pick":[4.,0.],
        "world_picks":[p(4.,0.)],"output_prefix":"keep"
    }]}));
    assert_eq!(reply["revision"],6,"{reply}");
    let s = KernelSessionV2::import_checkpoint_json("closed-concurrent-trim",&checkpoint(&mut r,doc,6)).unwrap();
    assert_path(&s,"rail",false,&[p(0.,4.),p(-2.,4.),p(-2.,0.),p(0.,0.)]);

    let doc = "closed-linear-distinct-nearby";
    assert_eq!(rpc(&mut r,doc,json!({"op":"stage_open","archive":before}))["revision"],5);
    let changed = execute(&mut r,doc,5,split(&["nearby","oblique","upper","vertical"]));
    assert_eq!(changed["revision"],6,"{changed}");
    assert_eq!(changed["result"]["reply"]["output"]["change"]["upserted"],json!(["piece:0:0","piece:0:1","piece:0:2"]));
    let s = KernelSessionV2::import_checkpoint_json("closed-distinct-split",&checkpoint(&mut r,doc,6)).unwrap();
    let Some(KernelEntityV2::Curve { curve:Curve3D::Line {start,end}, .. }) =
        s.entity(&EntityIdV2("piece:0:0".into())) else { panic!("missing real short interval"); };
    assert!(start.distance(p(0.,0.))<1e-14 && end.distance(p(2e-9,0.))<1e-14);
}
