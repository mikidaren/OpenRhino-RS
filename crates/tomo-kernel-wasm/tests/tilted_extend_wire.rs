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

fn point(degrees: f64) -> Vec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    plane().point_at(4. * c, 4. * s)
}

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut q: Value) -> Value {
    q["protocolVersion"] = json!(2);
    q["documentId"] = json!(doc);
    let input = q.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_TILTED_EXTEND_WITNESS").is_some() {
        println!("TILTED_EXTEND_WIRE {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, cmd: Value) -> Value {
    rpc(r, doc, json!({"op":"execute","expectedRevision":rev,"command":cmd}))
}

fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = rpc(r, doc, json!({"op":"checkpoint","expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}

fn extend(chart: Plane, cuts: &[&str], pick: [f64; 2], world: Vec3) -> Value {
    json!({"type":"curve_edit","edits":[{"operation":"extend_picked","curve":"rail",
        "cutters":cuts,"chart":chart,"pick":pick,"world_pick":world}]})
}

fn curve<'a>(s: &'a KernelSessionV2, id: &str) -> &'a Curve3D {
    let Some(KernelEntityV2::Curve { curve, .. }) = s.entity(&EntityIdV2(id.into()))
        else { panic!("expected actual curve {id}") };
    curve
}

#[test]
fn tilted_arc_extend_uses_the_clicked_end_and_nearest_finite_boundary_with_one_cold_undo() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-arc-extend";
    let p = plane();
    let chart = Plane { y_axis:p.normal, normal:-p.y_axis, ..p };
    assert_eq!(rpc(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":WALLS,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":WALLS,"object_id":"00000000-0000-0000-0000-000000000011","geometry":{
            "type":"arc","id":"rail","placement":p,"radius":4.,
            "angles":{"min":300_f64.to_radians(),"max":420_f64.to_radians()}
    }}}}))["ok"], true);
    for (i, (id, y, from, to)) in [
        ("far", 3.95, 0., 3.), ("false", 3.6, 2.5, 3.), ("near", 3.8, 0.4, 3.), ("back", -3.8, 0.4, 3.),
    ].into_iter().enumerate() {
        assert_eq!(execute(&mut r, doc, i as u64 + 2, json!({"type":"line","id":id,
            "start":p.point_at(from,y),"end":p.point_at(to,y)}))["ok"], true);
    }
    let before = checkpoint(&mut r, doc, 6);
    let original = KernelSessionV2::import_checkpoint_json("before-extend", &before).unwrap();
    let rejected = execute(&mut r, doc, 6, extend(chart,&["false"],[2.,0.],point(60.)));
    assert_eq!(rejected["ok"], false, "{rejected}");
    assert_eq!(checkpoint(&mut r, doc, 6), before);

    // These endpoints have the same UV in this edge-on CPlane. Their true
    // 3D picks select opposite ends of the immutable authored arc.
    for (doc, click, at_start) in [(doc, point(60.), false), ("tilted-arc-other-end", point(300.), true)] {
        if at_start {
            assert_eq!(rpc(&mut r, doc, json!({"op":"stage_open","archive":before}))["ok"], true);
        }
        let cmd = extend(chart,&["far","false","near","back"],[2.,0.],click);
        let report = execute(&mut r, doc, 6, cmd);
        assert_eq!(report["revision"], 7, "{report}");
        assert_eq!(report["result"]["reply"]["output"]["change"]["upserted"], json!(["rail"]));
        assert_eq!(report["result"]["reply"]["output"]["change"]["removed"], json!([]));
        let archive = checkpoint(&mut r, doc, 7);
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-extend", &archive).unwrap();
        let a = (3.8_f64 / 4.).asin();
        let tau = std::f64::consts::TAU;
        let [lo,hi] = if at_start { [tau-a,420_f64.to_radians()] } else { [300_f64.to_radians(),tau+a] };
        let Curve3D::Arc { frame, radius, angles } = curve(&cold,"rail") else { panic!() };
        assert_eq!(*frame,p);
        assert_eq!(*radius,4.);
        if at_start {
            assert_eq!(angles.max,420_f64.to_radians());
        } else {
            assert_eq!(angles.min,300_f64.to_radians());
        }
        assert!((angles.min-lo).abs()*radius < 1e-9);
        assert!((angles.max-hi).abs()*radius < 1e-9);
        assert_eq!(cold.document_graph(), original.document_graph());
        for knife in ["far","false","near","back"] { assert_eq!(curve(&cold,knife),curve(&original,knife)); }
        let result = curve(&cold,"rail").clone();
        cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
        assert_eq!(curve(&cold,"rail"),curve(&original,"rail"));
        cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
        assert_eq!(curve(&cold,"rail"),&result);
    }
}

#[test]
fn tilted_line_extends_to_finite_arc_not_its_backside_or_a_skew_segment() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-line-extend";
    let p = plane();
    let at = |x| p.point_at(x,3.2);
    let chart = Plane { y_axis:p.normal, normal:-p.y_axis, ..p };
    assert_eq!(rpc(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"line","id":"rail","start":at(-6.),"end":at(-5.)}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 1, json!({"type":"arc","id":"arc-knife","placement":p,"radius":4.,
        "angles":{"min":30_f64.to_radians(),"max":70_f64.to_radians()}}))["ok"], true);
    let skew = |y| p.point_at(-4.,y) + p.normal * 0.05;
    assert_eq!(execute(&mut r, doc, 2, json!({"type":"line","id":"skew","start":skew(2.),"end":skew(4.)}))["ok"], true);
    let before = checkpoint(&mut r, doc, 3);
    let possible = ["arc-knife","skew"];
    // Keep legacy UV at the forward end in both cases: the second request
    // deliberately conflicts with it, so the actual 3D hit must select the start.
    for (knives, pick) in [(&["skew"][..],at(-5.)), (&possible[..],at(-6.))] {
        let result = execute(&mut r, doc, 3, extend(chart,knives,[-5.,0.],pick));
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(checkpoint(&mut r, doc, 3), before);
    }
    let report = execute(&mut r, doc, 3, extend(chart,&possible,[-5.,0.],at(-5.)));
    assert_eq!(report["revision"], 4, "{report}");
    let saved = checkpoint(&mut r, doc, 4);
    let cold = KernelSessionV2::import_checkpoint_json("line-extend-cold", &saved).unwrap();
    let Curve3D::Line { start, end } = curve(&cold,"rail") else { panic!() };
    assert_eq!(*start,at(-6.));
    // The nearer infinite-circle root at x=-2.4 is outside the cutter's 30°..70° interval.
    assert!(end.distance(at(2.4)) <= 1e-9);
}
