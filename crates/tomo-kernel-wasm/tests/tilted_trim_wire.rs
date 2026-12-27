use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::{session_document::DocumentGeometryV2, KernelSessionV2},
    Curve3D,
};

const WALLS: &str = "00000000-0000-0000-0000-000000000010";

fn support() -> Plane {
    Plane {
        origin: Vec3::new(13., -4., 7.), x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0.6, 0.8), normal: Vec3::new(0., -0.8, 0.6),
    }
}

fn edge_on() -> Plane {
    let p = support();
    Plane { y_axis: p.normal, normal: -p.y_axis, ..p }
}

fn at(degrees: f64) -> Vec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    support().point_at(4. * c, 4. * s)
}

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut q: Value) -> Value {
    q["protocolVersion"] = json!(2);
    q["documentId"] = json!(doc);
    let input = q.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_TILTED_TRIM_WITNESS").is_some() {
        println!("TILTED_TRIM_WIRE {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn run(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    rpc(r, doc, json!({"op":"execute","expectedRevision":rev,"command":command}))
}

fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = rpc(r, doc, json!({"op":"checkpoint","expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}

fn trim(chart: Plane, pick: [f64; 2], extras: &[[f64; 2]], world: &[Vec3]) -> Value {
    let mut edit = json!({"operation":"trim_picked","curve":"rail","cutters":["knife"],"chart":chart,
        "pick":pick,"additional_picks":extras,"output_prefix":"keep"});
    if !world.is_empty() {
        edit["world_picks"] = json!(world);
    }
    json!({"type":"curve_edit","edits":[edit]})
}

fn expect_arc(session: &KernelSessionV2, id: &str, want: [f64; 2]) {
    let Some(KernelEntityV2::Curve { curve: Curve3D::Arc { frame, radius, angles }, .. }) =
        session.entity(&EntityIdV2(id.into())) else { panic!("expected analytic arc {id}") };
    assert_eq!(*frame, support());
    assert_eq!(*radius, 4.);
    for (x, y) in [angles.min, angles.max].into_iter().zip(want) {
        assert!((x - y).abs() * radius < 1e-9);
    }
}

#[test]
fn tilted_arc_trim_previews_finite_survivor_and_retains_walls_in_one_cold_transaction() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-trim-arc";
    assert_eq!(rpc(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(run(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":WALLS,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["ok"], true);
    assert_eq!(run(&mut r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":WALLS,"object_id":"00000000-0000-0000-0000-000000000011","geometry":{
            "type":"arc","id":"rail","placement":support(),"radius":4.,
            "angles":{"min":17_f64.to_radians(),"max":155_f64.to_radians()}
    }}}}))["ok"], true);
    let knife = json!({"type":"line","id":"knife","start":support().point_at(-5.,3.2),"end":support().point_at(5.,3.2)});
    assert_eq!(run(&mut r, doc, 2, knife)["ok"], true);
    let before = checkpoint(&mut r, doc, 3);
    let old = KernelSessionV2::import_checkpoint_json("tilted-trim-original", &before).unwrap();

    let ambiguous = trim(support(), [2.4,3.2], &[], &[support().point_at(2.4,3.2)]);
    assert_eq!(run(&mut r, doc, 3, ambiguous)["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 3), before);
    let selection = trim(edge_on(), [0.,0.], &[[4.*25_f64.to_radians().cos(),0.]], &[at(90.),at(25.)]);
    let preview = run(&mut r, doc, 3, json!({"type":"preview","owner":"trim-tilted","base_revision":3,"edit":selection}));
    assert_eq!(preview["ok"], true, "{preview}");
    let staged = &preview["result"]["reply"]["output"];
    assert_eq!(staged["change"]["removed"], json!(["rail"]));
    assert_eq!(staged["change"]["upserted"], json!(["keep:1"]));
    let read = rpc(&mut r, doc, json!({"op":"read","expectedRevision":3,"chordTolerance":0.001,
        "entityIds":["keep:1"],"previewLease":staged["lease"]}));
    assert_eq!(read["result"]["views"][0]["display"]["representation"], "conic_polyline", "{read}");
    assert_eq!(checkpoint(&mut r, doc, 3), before);
    assert_eq!(run(&mut r, doc, 3, json!({"type":"commit_preview","lease":staged["lease"]}))["revision"], 4);

    let archive = checkpoint(&mut r, doc, 4);
    let mut cold = KernelSessionV2::import_checkpoint_json("tilted-trim-cold", &archive).unwrap();
    let cut = (3.2_f64 / 4.).asin();
    let kept = [std::f64::consts::PI - cut, 155_f64.to_radians()];
    expect_arc(&cold, "keep:1", kept);
    let graph = cold.document_graph().unwrap().clone();
    let survivor = graph.objects.iter().find(|row|
        matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if id.0 == "keep:1")
    ).expect("retained arc must have a document binding");
    assert_eq!(survivor.layer.0, WALLS);
    let knife = EntityIdV2("knife".into());
    assert_eq!(cold.entity(&knife), old.entity(&knife));
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(), old.document_graph());
    assert_eq!(cold.entity(&EntityIdV2("rail".into())), old.entity(&EntityIdV2("rail".into())));
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
    expect_arc(&cold, "keep:1", kept);
}

#[test]
fn identical_edge_on_circle_uv_picks_keep_opposite_native_intervals() {
    for (doc, y) in [("tilted-trim-front", 4.), ("tilted-trim-back", -4.)] {
        let mut r = KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r, doc, json!({"op":"open"}))["ok"], true);
        assert_eq!(run(&mut r, doc, 0, json!({"type":"circle","id":"rail","placement":support(),"radius":4.}))["ok"], true);
        let start = support().point_at(-5.,3.2);
        let end = support().point_at(5.,3.2);
        assert_eq!(run(&mut r, doc, 1, json!({"type":"line","id":"knife","start":start,"end":end}))["ok"], true);
        let reply = run(&mut r, doc, 2, trim(edge_on(), [0.,0.], &[], &[support().point_at(0.,y)]));
        assert_eq!(reply["revision"], 3, "{reply}");
        let saved = KernelSessionV2::import_checkpoint_json("circle-trim-cold", &checkpoint(&mut r, doc, 3)).unwrap();
        let a = (3.2_f64 / 4.).asin();
        let b = std::f64::consts::PI - a;
        let ends = if y > 0. { [b, a + std::f64::consts::TAU] } else { [a,b] };
        expect_arc(&saved, "rail", ends);
        assert!(saved.entity(&EntityIdV2("keep:1".into())).is_none());
    }
}
