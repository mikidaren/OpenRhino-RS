use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D},
    NurbsCurve,
};

fn call(r: &mut KernelDocumentRegistryV2, d: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(d);
    let input = req.to_string();
    let reply = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([input, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}
fn exec(rev: u64, command: Value) -> Value {
    json!({"op":"execute","expectedRevision":rev,"command":command})
}
fn checkpoint(rev: u64) -> Value {
    json!({"op":"checkpoint","expectedRevision":rev})
}
fn read(rev: u64) -> Value {
    json!({"op":"read","expectedRevision":rev,"chordTolerance":0.01})
}
fn archive(v: &Value) -> &str {
    v["result"]["archive"].as_str().unwrap()
}
fn spline(s: &KernelSessionV2) -> &NurbsCurve {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        s.entity(&EntityIdV2("path".into())) else { panic!("missing authored spline") };
    curve
}
fn move_pole(index: usize, point: Vec3) -> Value {
    json!({"type":"curve_edit","edits":[{"operation":"move_curve_control","curve":"path","index":index,"point":point}]})
}

#[test]
fn native_authored_pole_preview_commit_and_cold_undo_keep_binding_and_basis() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "move-native-weighted-pole";
    let l = "00000000-0000-4000-8000-000000000021";
    let o = "00000000-0000-4000-8000-000000000022";
    let q = |r: &mut KernelDocumentRegistryV2, v| call(r, doc, v);
    assert_eq!(q(&mut r,json!({"op":"open"}))["ok"], true);
    assert_eq!(q(&mut r,exec(0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":l,"name":"Curves","parent":null,"material":null,"color":[0,0,0,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
    }}})))["ok"], true);
    let author = q(&mut r,exec(1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":l,"object_id":o,"geometry":{"type":"nurbs_curve","id":"path","degree":2,
        "knots":[0.,0.,0.,0.375,1.,1.,1.],"controls":[[0.,0.,0.,1.5],[1.,2.,3.,0.75],[3.,2.,1.,2.],[4.,0.,1.,1.]],
        "closed":false}
    }}})));
    assert_eq!(author["ok"], true, "{author}");
    let before = q(&mut r,checkpoint(2));
    let old_view = q(&mut r,read(2));
    let original = KernelSessionV2::import_checkpoint_json("original",archive(&before)).unwrap();
    let destination = Vec3::new(1.125,-2.,4.25);
    let cmd = move_pole(1,destination);
    assert_eq!(q(&mut r,exec(2,move_pole(99,destination)))["ok"],false);
    assert_eq!(q(&mut r,checkpoint(2)),before);
    let staged = q(&mut r,exec(2,json!({"type":"preview","owner":"points","base_revision":2,"edit":cmd})));
    assert_eq!(staged["ok"],true,"{staged}");
    let state = &staged["result"]["reply"]["output"];
    assert_eq!(state["change"]["upserted"],json!(["path"]));
    assert_eq!(state["change"]["removed"],json!([]));
    let lease = &state["lease"];
    let ghost = q(&mut r,json!({"op":"read","expectedRevision":2,"chordTolerance":0.01,
        "entityIds":["path"],"previewLease":lease}));
    assert_eq!(ghost["result"]["views"][0]["display"]["status"],"ready","{ghost}");
    assert_ne!(ghost["result"]["views"],old_view["result"]["views"]);
    assert_eq!(q(&mut r,checkpoint(2)),before);
    let done = q(&mut r,exec(2,json!({"type":"commit_preview","lease":lease})));
    assert_eq!(done["revision"],3,"{done}");
    let new_view = q(&mut r,read(3));
    assert_eq!(new_view["result"]["views"],ghost["result"]["views"]);
    assert_eq!(new_view["result"]["documentGraph"],old_view["result"]["documentGraph"]);
    assert_eq!(new_view["result"]["documentGraph"]["objects"][0]["id"],o);
    assert_eq!(q(&mut r,exec(3,cmd))["revision"],3); // same world target is not a second edit
    let saved = q(&mut r,checkpoint(3));
    let restored = KernelSessionV2::import_checkpoint_json("restored",archive(&saved)).unwrap();
    let mut expected = spline(&original).clone();
    expected.control_points[1].pos = destination;
    assert_eq!(spline(&restored),&expected);
    assert!(expected.evaluate(0.5).distance(spline(&original).evaluate(0.5)) > 0.1);
    let cold = "cold-pole-history";
    assert_eq!(call(&mut r,cold,json!({"op":"stage_open","archive":archive(&saved)}))["ok"],true);
    assert_eq!(call(&mut r,cold,exec(3,json!({"type":"undo"})))["ok"],true);
    let undo = call(&mut r,cold,read(4));
    assert_eq!(undo["result"]["views"],old_view["result"]["views"]);
    assert_eq!(undo["result"]["documentGraph"],old_view["result"]["documentGraph"]);
    assert_eq!(call(&mut r,cold,exec(4,json!({"type":"redo"})))["ok"],true);
    let redo = call(&mut r,cold,read(5));
    assert_eq!(redo["result"]["views"],new_view["result"]["views"]);
}

#[test]
fn moving_the_clamped_closure_control_preserves_both_seam_aliases() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "move-closed-control-seam";
    assert_eq!(call(&mut r,doc,json!({"op":"open"}))["ok"],true);
    let authored = call(&mut r,doc,exec(0,json!({"type":"nurbs_curve","id":"path","degree":2,"closed":true,
        "knots":[0.,0.,0.,1.,1.,2.,2.,2.],
        "controls":[[0.,0.,0.,1.],[1.,0.,0.,2.],[3.,3.,0.,3.],[0.,2.,1.,2.],[0.,0.,0.,0.75]]
    })));
    assert_eq!(authored["ok"],true,"{authored}");
    let to = Vec3::new(-1.,-0.5,0.125);
    let done = call(&mut r,doc,exec(1,move_pole(4,to)));
    assert_eq!(done["ok"],true,"{done}");
    let saved = call(&mut r,doc,checkpoint(2));
    let cold = KernelSessionV2::import_checkpoint_json("closed-restored",archive(&saved)).unwrap();
    let c = spline(&cold);
    assert!(c.closed);
    assert_eq!(c.control_points[0].pos,to);
    assert_eq!(c.control_points[4].pos,to);
    assert_eq!(c.control_points[0].weight,1.);
    assert_eq!(c.control_points[4].weight,0.75);
    assert!(c.evaluate(0.).distance(c.evaluate(2.))<1e-12);
}
