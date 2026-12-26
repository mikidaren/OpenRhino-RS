use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};

const WALLS: &str = "00000000-0000-0000-0000-000000000010";

fn plane() -> Plane {
    Plane {
        origin: Vec3::new(13., -4., 7.), x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0.6, 0.8), normal: Vec3::new(0., -0.8, 0.6),
    }
}

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let input = request.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_LINEAR_SPLINE_CUTTERS_WITNESS").is_some() {
        println!("LINEAR_SPLINE_CUTTERS_WIRE {}", json!([input, output]));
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

fn authored(id: usize, geometry: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":WALLS,"object_id":format!("00000000-0000-0000-0000-{id:012x}"), "geometry":geometry
    }}})
}

fn spline(id: &str, degree: usize, knots: &[f64], poles: &[[f64; 3]], closed: bool) -> Value {
    let controls: Vec<_> = poles.iter().map(|&[x,y,w]| {
        let p = plane().point_at(x,y);
        [p.x,p.y,p.z,w]
    }).collect();
    json!({"type":"nurbs_curve","id":id,"degree":degree,"knots":knots,"controls":controls,"closed":closed})
}

fn seed(r: &mut KernelDocumentRegistryV2, doc: &str) {
    assert_eq!(rpc(r,doc,json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":WALLS,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["ok"], true);
    assert_eq!(execute(r, doc, 1, authored(31, json!({"type":"circle","id":"rail","placement":plane(),"radius":5.})))["ok"], true);
    // The closed seam is the shared knife vertex (3,4), on the source. A
    // second root lies in the interior of the weighted span (8,0)..(0,0).
    let knife = spline("knife",1,&[0.,0.,0.3,1.3,1.5,2.,2.],
        &[[3.,4.,1.],[8.,4.,2.],[8.,0.,0.75],[0.,0.,1.5],[3.,4.,1.]],true);
    assert_eq!(execute(r, doc, 2, authored(32, knife))["ok"], true);
}

fn curve<'a>(s: &'a KernelSessionV2, id: &str) -> &'a Curve3D {
    let Some(KernelEntityV2::Curve { curve, .. }) = s.entity(&EntityIdV2(id.into()))
        else { panic!("missing native curve {id}") };
    curve
}

fn assert_arc(s: &KernelSessionV2, id: &str, from: f64, to: f64) {
    let Curve3D::Arc { frame, radius, angles } = curve(s,id) else { panic!("not an analytic arc: {id}") };
    assert_eq!(*frame,plane());
    assert_eq!(*radius,5.);
    assert!((angles.min-from).abs()*radius < 1e-9 && (angles.max-to).abs()*radius < 1e-9);
}

#[test]
fn closed_weighted_knife_splits_at_its_seam_once_and_keeps_the_authored_layer() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "closed-weighted-split";
    seed(&mut r, doc);
    // The infinite support at y=3 crosses the circle; neither finite span does.
    let miss = spline("miss",1,&[0.,0.,0.7,2.,2.],&[[-8.,3.,1.],[-6.,3.,2.],[-5.,3.,1.]],false);
    assert_eq!(execute(&mut r, doc, 3, miss)["ok"], true);
    let before = checkpoint(&mut r, doc, 4);
    let split = |knife| json!({"type":"replace_exact","edit":{"operation":"split_batch",
        "targets":["rail"],"cutters":[knife],"points":[],"chart":Plane::xy(),"output_prefix":"part"}});
    let invalid = execute(&mut r, doc, 4, split("miss"));
    assert_eq!(invalid["ok"], false, "{invalid}");
    assert_eq!(checkpoint(&mut r, doc, 4), before);

    let preview = execute(&mut r, doc, 4, json!({"type":"preview","owner":"closed-weighted-split","base_revision":4,"edit":split("knife")}));
    assert_eq!(preview["ok"], true, "{preview}");
    let reply = &preview["result"]["reply"]["output"];
    assert_eq!(reply["change"]["upserted"], json!(["part:0:0","part:0:1"]));
    assert_eq!(reply["change"]["removed"], json!(["rail"]));
    let display = rpc(&mut r,doc,json!({"op":"read","expectedRevision":4,"chordTolerance":0.001,
        "entityIds":["part:0:0","part:0:1"],"previewLease":reply["lease"]}));
    assert_eq!(display["result"]["views"].as_array().unwrap().len(),2);
    assert!(display["result"]["views"].as_array().unwrap().iter().all(|v|v["display"]["representation"]=="conic_polyline"));
    assert_eq!(checkpoint(&mut r, doc, 4), before);
    assert_eq!(execute(&mut r, doc, 4, json!({"type":"commit_preview","lease":reply["lease"]}))["revision"],5);

    let saved = checkpoint(&mut r, doc, 5);
    let original = KernelSessionV2::import_checkpoint_json("closed-knife-original",&before).unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("closed-knife-cold",&saved).unwrap();
    let cut = 4_f64.atan2(3.);
    assert_arc(&cold,"part:0:0",0.,cut);
    assert_arc(&cold,"part:0:1",cut,std::f64::consts::TAU);
    assert!(cold.entity(&EntityIdV2("part:0:2".into())).is_none());
    assert_eq!(curve(&cold,"knife"),curve(&original,"knife"));
    assert_eq!(cold.document_graph().unwrap().objects.len(),3);
    assert!(cold.document_graph().unwrap().objects.iter().all(|v|v.layer.0==WALLS));
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(),original.document_graph());
    assert_eq!(curve(&cold,"rail"),curve(&original,"rail"));
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_arc(&cold,"part:0:1",cut,std::f64::consts::TAU);
}

#[test]
fn closed_weighted_boundary_trims_and_extends_true_tilted_arcs() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "closed-weighted-picks";
    seed(&mut r, doc);
    let p = plane();
    assert_eq!(execute(&mut r, doc, 3, authored(33,json!({"type":"arc","id":"short","placement":p,
        "radius":5.,"angles":{"min":20_f64.to_radians(),"max":40_f64.to_radians()}})))["ok"],true);
    let saved = checkpoint(&mut r, doc, 4);
    let original = KernelSessionV2::import_checkpoint_json("weighted-picks-original",&saved).unwrap();
    let trim = execute(&mut r,doc,4,json!({"type":"curve_edit","edits":[{
        "operation":"trim_picked","curve":"rail","cutters":["knife"],"chart":Plane::xy(),
        "pick":[13.,-7.],"world_picks":[p.point_at(0.,-5.)],"output_prefix":"keep"
    }]}));
    assert_eq!(trim["revision"],5,"{trim}");
    let cut = 4_f64.atan2(3.);
    let cold = KernelSessionV2::import_checkpoint_json("weighted-trim-cold",&checkpoint(&mut r,doc,5)).unwrap();
    assert_arc(&cold,"keep:1",0.,cut);
    assert!(cold.entity(&EntityIdV2("keep:2".into())).is_none());
    let doc = "closed-weighted-extend";
    assert_eq!(rpc(&mut r,doc,json!({"op":"stage_open","archive":saved}))["ok"],true);
    let a = 38_f64.to_radians();
    let click = p.point_at(5.*a.cos(),5.*a.sin());
    let extend = execute(&mut r,doc,4,json!({"type":"curve_edit","edits":[{
        "operation":"extend_picked","curve":"short","cutters":["knife"],"chart":Plane::xy(),
        "pick":[click.x,click.y],"world_pick":click
    }]}));
    assert_eq!(extend["revision"],5,"{extend}");
    let cold = KernelSessionV2::import_checkpoint_json("weighted-extend-cold",&checkpoint(&mut r,doc,5)).unwrap();
    assert_arc(&cold,"short",20_f64.to_radians(),cut);
    assert_eq!(cold.document_graph(),original.document_graph());
    assert_eq!(curve(&cold,"knife"),curve(&original,"knife"));
}

#[test]
fn spatial_line_extends_to_nearest_isolated_weighted_polygon_edge_not_its_plane() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "linear-spline-line-extend";
    seed(&mut r, doc);
    let p = plane();
    let at = |x,t,z| p.point_at(x,t) + p.normal*z;
    assert_eq!(execute(&mut r, doc, 3, authored(33,json!({"type":"line","id":"ray",
        "start":at(0.,0.,0.),"end":at(0.,1.,0.)})))["ok"],true);
    let polygon = |id, knots: &[f64], poles: &[[f64;4]], closed| {
        let controls: Vec<_> = poles.iter().map(|&[x,t,z,w]| {
            let p = at(x,t,z);
            [p.x,p.y,p.z,w]
        }).collect();
        json!({"type":"nurbs_curve","id":id,"degree":1,"knots":knots,"controls":controls,"closed":closed})
    };
    // The source crosses the interior of this rectangular boundary's plane,
    // but no finite edge of the boundary is there.
    let plane_only = polygon("plane-only", &[0.,0.,1.,2.,3.,4.,4.], &[
        [-2.,2.,-1.,1.], [2.,2.,-1.,2.], [2.,2.,1.,1.], [-2.,2.,1.,0.75], [-2.,2.,-1.,1.]
    ], true);
    // The two panels meet at the actual three-dimensional knot vertex at t=3.
    let closed = polygon("closed", &[0.,0.,0.2,0.8,1.5,3.,4.,4.], &[
        [-2.,3.,0.,1.], [0.,3.,0.,2.], [2.,3.,1.,0.5], [2.,6.,0.,3.], [-2.,6.,0.,0.8], [-2.,3.,0.,1.]
    ], true);
    let skew = polygon("spatial-miss", &[0.,0.,0.6,1.4,2.,2.], &[
        [-3.,1.7,0.5,1.],[-1.,1.7,0.05,2.],[1.,1.7,0.05,0.5],[3.,1.7,0.5,1.]
    ], false);
    let overlaps = polygon("overlap-and-cross", &[0.,0.,1.,2.,3.,4.,5.,5.], &[
        [1.,2.,0.,1.],[0.,2.,0.,1.],[0.,2.5,0.,2.],[1.,2.5,0.,1.],[1.,4.,0.,0.75],[-1.,4.,0.,1.]
    ], false);
    for (i, geometry) in [plane_only,closed,skew,overlaps].into_iter().enumerate() {
        let reply = execute(&mut r, doc, 4 + i as u64, geometry);
        assert_eq!(reply["ok"],true,"{reply}");
    }

    let before = checkpoint(&mut r, doc, 8);
    let original = KernelSessionV2::import_checkpoint_json("linear-extend-original",&before).unwrap();
    let chart = Plane { y_axis:p.normal,normal:-p.y_axis,..p };
    let extend = |knives: &[&str], hit| json!({"type":"curve_edit","edits":[{
        "operation":"extend_picked","curve":"ray","cutters":knives,"chart":chart,"pick":[0.,0.],"world_pick":hit
    }]});
    for (knives, hit) in [(&["plane-only","spatial-miss"][..], at(0.,1.,0.)),
                         (&["closed"][..],at(0.,0.,0.))] {
        let refusal = execute(&mut r,doc,8,extend(knives,hit));
        assert_eq!(refusal["ok"],false,"{refusal}");
        assert_eq!(checkpoint(&mut r,doc,8),before);
    }

    let live_ray = |r: &mut KernelDocumentRegistryV2, revision: u64| {
        let read = rpc(r,doc,json!({"op":"read","expectedRevision":revision,"chordTolerance":0.001,"entityId":"ray"}));
        assert_eq!(read["ok"],true,"{read}");
        read["result"]["views"].clone()
    };
    let old_view = live_ray(&mut r,8);
    let preview = execute(&mut r,doc,8,json!({"type":"preview","owner":"spatial-extend","base_revision":8,
        "edit":extend(&["overlap-and-cross","plane-only","spatial-miss","closed"],at(0.,1.,0.))}));
    assert_eq!(preview["ok"],true,"{preview}");
    let pending = &preview["result"]["reply"]["output"];
    assert_eq!(pending["change"]["upserted"],json!(["ray"]));
    assert_eq!(pending["change"]["removed"],json!([]));
    let display = rpc(&mut r,doc,json!({"op":"read","expectedRevision":8,"chordTolerance":0.001,
        "entityIds":["ray"],"previewLease":pending["lease"]}));
    assert_eq!(display["ok"],true,"{display}");
    let staged = &display["result"]["views"];
    assert_eq!(staged.as_array().unwrap().len(),1);
    assert_eq!(staged[0]["entityId"],"ray");
    assert_eq!(staged[0]["display"]["representation"],"line","{display}");
    assert_ne!(
        staged[0]["display"]["positions"].as_array().unwrap(),
        old_view[0]["display"]["positions"].as_array().unwrap(),
    );
    assert_eq!(checkpoint(&mut r,doc,8),before);
    assert_eq!(execute(&mut r,doc,8,json!({"type":"commit_preview","lease":pending["lease"]}))["revision"],9);
    assert_eq!(staged,&live_ray(&mut r,9));

    let check_line = |s: &KernelSessionV2, t| {
        let Curve3D::Line { start,end } = curve(s,"ray") else { panic!("Extend must keep the analytic line") };
        assert_eq!(*start,at(0.,0.,0.));
        assert!(end.distance(at(0.,t,0.)) < 1e-9, "{end:?}");
        assert_eq!(s.document_graph(),original.document_graph());
    };
    let mut cold = KernelSessionV2::import_checkpoint_json("linear-extend-cold",&checkpoint(&mut r,doc,9)).unwrap();
    check_line(&cold,3.);
    for id in ["closed","plane-only","spatial-miss","overlap-and-cross"] {
        assert_eq!(curve(&cold,id),curve(&original,id));
    }
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(curve(&cold,"ray"),curve(&original,"ray"));
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    check_line(&cold,3.);

    let doc = "linear-spline-isolated-only";
    assert_eq!(rpc(&mut r,doc,json!({"op":"stage_open","archive":before}))["ok"],true);
    // Co-linear contact at t=2..2.5, including its shared end vertices,
    // is not an isolated crossing of this same curve. Stop at t=4.
    let isolated = execute(&mut r,doc,8,extend(&["overlap-and-cross"],at(0.,1.,0.)));
    assert_eq!(isolated["revision"],9,"{isolated}");
    let cold = KernelSessionV2::import_checkpoint_json("linear-extend-overlap-cold",&checkpoint(&mut r,doc,9)).unwrap();
    check_line(&cold,4.);
}
