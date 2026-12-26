use serde_json::{json, Value};
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D},
    ControlPoint, NurbsCurve,
};

fn rpc(reg: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw = request.to_string();
    let reply = run_session_command_v2(reg, &raw);
    if std::env::var_os("TOMO_SPIRAL_CURVE_WITNESS").is_some() {
        println!("SPIRAL_CURVE_WIRE {}", json!([raw, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn execute(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    let reply = rpc(reg, doc, "execute", json!({"expectedRevision":rev,"command":command}));
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], rev + 1);
    reply
}

fn read(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    let reply = rpc(reg, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.005}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}

fn spline(command: &Value) -> NurbsCurve {
    assert_eq!(command["type"], "nurbs_curve");
    assert_eq!(command["degree"], 5);
    assert_eq!(command["closed"], false);
    let poles: Vec<[f64; 4]> = serde_json::from_value(command["controls"].clone()).unwrap();
    NurbsCurve::new(
        5,
        serde_json::from_value(command["knots"].clone()).unwrap(),
        poles.into_iter().map(|[x, y, z, w]| ControlPoint::new(Vec3::new(x, y, z), w)).collect(),
        false,
    ).unwrap()
}

#[test]
fn tilted_helix_and_reversed_flat_spiral_match_requested_tolerance_and_history() {
    let mut reg = KernelDocumentRegistryV2::default();
    let frame = Plane::from_origin_normal(Vec3::new(21., -35., 13.), Vec3::new(-2., 3., 5.));
    let layer = "00000000-0000-0000-0000-000000000010";
    let object = "00000000-0000-0000-0000-000000000011";
    for (doc, start, end, height, turns, tolerance) in [
        ("tilted-native-helix", 4., 4., 7., 2.25, 1e-7),
        ("flat-native-spiral", 0., 5., 0., -1.375, 1e-6),
    ] {
        assert_eq!(rpc(&mut reg, doc, "open", json!({}))["revision"], 0);
        execute(&mut reg, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"Drawings","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
        }}}));
        let before = read(&mut reg, doc, 1);
        let prepared = rpc(&mut reg, doc, "prepare_surface_feature", json!({"expectedRevision":1,
            "feature":{"type":"spiral_curve","bodyId":doc,"frame":frame,
            "radiusStart":start,"radiusEnd":end,"height":height,"turns":turns,"tolerance":tolerance}
        }));
        assert_eq!(prepared["ok"], true, "{prepared}");
        assert_eq!(prepared["revision"], 1);
        assert_eq!(read(&mut reg, doc, 1), before);
        let command = &prepared["result"]["command"];
        assert_eq!(command["id"], doc);
        let curve = spline(command);
        let truth = |t: f64| {
            let (s, c) = (TAU * turns * t).sin_cos();
            let r = start + (end - start) * t;
            frame.point_at(r * c, r * s) + frame.normal * (height * t)
        };
        let velocity = |t: f64| {
            let (s, c) = (TAU * turns * t).sin_cos();
            let radial = frame.x_axis * c + frame.y_axis * s;
            let tangential = frame.y_axis * c - frame.x_axis * s;
            radial * (end - start) + tangential * (TAU * turns * (start + (end - start) * t))
                + frame.normal * height
        };
        for t in [0., 1.] {
            assert!(curve.evaluate(t).distance(truth(t)) < 1e-10);
            assert!(curve.derivative(t).distance(velocity(t)) < 1e-8);
        }
        for i in 0..=4_096 {
            let t = f64::from(i) / 4_096.;
            let error = curve.evaluate(t).distance(truth(t));
            assert!(error <= tolerance, "{doc}: t={t} error={error} tolerance={tolerance}");
        }
        execute(&mut reg, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":object,"geometry":command
        }}}));
        let after = read(&mut reg, doc, 2);
        assert_eq!(after["documentGraph"]["objects"][0]["layer"], layer);
        assert_eq!(after["views"][0]["display"]["status"], "ready", "{after}");
        assert_eq!(after["views"][0]["entityId"], doc);
        let checkpoint = rpc(&mut reg, doc, "checkpoint", json!({"expectedRevision":2}));
        let archive = checkpoint["result"]["archive"].as_str().unwrap();
        let native = KernelSessionV2::import_checkpoint_json("spiral-native-cold", archive).unwrap();
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve: stored }, .. }) =
            native.entity(&EntityIdV2(doc.into()))
        else { panic!("cold checkpoint lost spiral spline") };
        assert_eq!(stored, &curve);
        let cold = format!("{doc}-cold");
        assert_eq!(rpc(&mut reg, &cold, "stage_open", json!({"archive":archive}))["revision"], 2);
        assert_eq!(read(&mut reg, &cold, 2), after);
        execute(&mut reg, &cold, 2, json!({"type":"undo"}));
        let undo = read(&mut reg, &cold, 3);
        assert_eq!(undo["views"], before["views"]);
        assert_eq!(undo["documentGraph"], before["documentGraph"]);
        execute(&mut reg, &cold, 3, json!({"type":"redo"}));
        assert_eq!(read(&mut reg, &cold, 4), after);
    }
}

#[test]
fn spiral_refuses_zero_winding_and_unrepresentable_accuracy_without_writing() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "invalid-spiral";
    assert_eq!(rpc(&mut reg, doc, "open", json!({}))["ok"], true);
    for (start, end, turns, tolerance) in [
        (0., 0., 2., 1e-6),
        (2., 2., 0., 1e-6),
        (2., -1., 2., 1e-6),
        (2., 2., 2., 1e-20),
        (2., 2., 2., 0.),
    ] {
        let reply = rpc(&mut reg, doc, "prepare_surface_feature", json!({"expectedRevision":0,
            "feature":{"type":"spiral_curve","bodyId":doc,"frame":Plane::xy(),"height":3.,
            "radiusStart":start,"radiusEnd":end,"turns":turns,"tolerance":tolerance}
        }));
        assert_eq!(reply["error"]["code"], "surfaceFeatureRejected", "{reply}");
        assert_eq!(reply["revision"], 0);
    }
    let blank = read(&mut reg, doc, 0);
    assert_eq!(blank["views"], json!([]));
    assert_eq!(blank["undoDepth"], 0);
}
