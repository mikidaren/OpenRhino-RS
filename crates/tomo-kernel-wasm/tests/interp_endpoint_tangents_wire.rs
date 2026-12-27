use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D};
use tomo_nurbs::{ControlPoint, NurbsCurve};

fn reply(reg: &mut KernelDocumentRegistryV2, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    let request = request.to_string();
    let response = run_session_command_v2(reg, &request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([request, response]));
    }
    serde_json::from_str(&response).unwrap()
}

fn call(reg: &mut KernelDocumentRegistryV2, request: Value) -> Value {
    let result = reply(reg, request);
    assert_eq!(result["ok"], true, "{result}");
    result
}

fn preview(input: &Value) -> Value {
    let request = input.to_string();
    let response = tomo_kernel_wasm::preview_point_curve_v2(&request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_PREVIEW_WIRE {}", json!([request, response]));
    }
    serde_json::from_str(&response).unwrap()
}

fn prepare_request(doc: &str, input: &Value) -> Value {
    let mut feature = input.clone();
    let object = feature.as_object_mut().unwrap();
    let explicit = ["knotStyle", "startTangent", "endTangent"].iter().any(|k| object.contains_key(*k));
    if explicit {
        object.remove("mode");
        object.remove("closed");
        object.remove("degree");
    }
    feature["type"] = json!(if explicit { "open_interp_curve" } else { "curve_points" });
    feature["bodyId"] = json!("interp");
    json!({"op":"prepare_surface_feature","documentId":doc,"expectedRevision":0,"feature":feature})
}

fn prepare(reg: &mut KernelDocumentRegistryV2, doc: &str, input: &Value) -> Value {
    let result = call(reg, prepare_request(doc, input));
    assert_eq!(result["revision"], 0);
    result["result"]["command"].clone()
}

fn as_curve(command: &Value) -> NurbsCurve {
    let controls: Vec<[f64; 4]> = serde_json::from_value(command["controls"].clone()).unwrap();
    NurbsCurve::new(
        command["degree"].as_u64().unwrap() as usize,
        serde_json::from_value(command["knots"].clone()).unwrap(),
        controls.into_iter().map(|[x,y,z,w]| ControlPoint::new(Vec3::new(x,y,z), w)).collect(),
        command["closed"].as_bool().unwrap(),
    ).unwrap()
}

fn near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 1e-10, "{a:?} != {b:?}");
}

fn check_preview(curve: &NurbsCurve, input: &Value) {
    let result = preview(input);
    assert_eq!(result["ok"], true, "{result}");
    let points: Vec<Vec3> = serde_json::from_value(result["points"].clone()).unwrap();
    assert_eq!(points.len(), 65);
    for (sample, canonical) in points.into_iter().zip(curve.to_polyline_curve(65).points) {
        near(sample, canonical);
    }
}

#[test]
fn two_pick_cubic_honors_both_directed_tangents_and_cold_history() {
    let doc = "interp-tangent-two-picks";
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"op":"open","documentId":doc}));
    let start = Vec3::zero();
    let end = Vec3::new(3., 0., 0.);
    let mut input = json!({"mode":"interpolate","points":[start,end],"closed":false});
    let legacy = prepare(&mut reg, doc, &input);
    assert_eq!(as_curve(&legacy).degree, 1);
    input["startTangent"] = Value::Null;
    input["endTangent"] = Value::Null;
    assert_eq!(prepare(&mut reg, doc, &input), legacy);
    input["startTangent"] = json!({"type":"direction","vector":Vec3::new(0., 0., 4.)});
    input["endTangent"] = json!({"type":"direction","vector":Vec3::new(0., -6., 0.)});
    let command = prepare(&mut reg, doc, &input);
    let curve = as_curve(&command);
    assert_eq!(curve.degree, 3);
    assert_eq!(curve.domain(), (0., 1.));
    near(curve.evaluate(0.), start);
    near(curve.evaluate(1.), end);
    near(curve.tangent(0.), Vec3::unit_z());
    near(curve.tangent(1.), Vec3::new(0., -1., 0.));
    near(curve.evaluate(0.5), Vec3::new(1.5, 0.375, 0.375));
    check_preview(&curve, &input);

    // Positive vector magnitude does not control derivative speed.
    input["startTangent"]["vector"] = json!(Vec3::new(0., 0., 4e-300));
    input["endTangent"]["vector"] = json!(Vec3::new(0., -6000., 0.));
    assert_eq!(prepare(&mut reg, doc, &input), command);

    call(&mut reg, json!({"op":"execute","documentId":doc,"expectedRevision":0,"command":command}));
    let saved = call(&mut reg, json!({"op":"checkpoint","documentId":doc,"expectedRevision":1}));
    let archive = saved["result"]["archive"].as_str().unwrap();
    let cold = "interp-tangent-two-picks-cold";
    let session = KernelSessionV2::import_checkpoint_json(cold, archive).unwrap();
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve {curve: stored}, .. }) =
        session.entity(&EntityIdV2("interp".into()))
    else {
        panic!("missing cold tangent curve");
    };
    assert_eq!(stored, &curve);
    call(&mut reg, json!({"op":"stage_open","documentId":cold,"archive":archive}));
    let read = |reg: &mut KernelDocumentRegistryV2, rev| call(reg,
        json!({"op":"read","documentId":cold,"expectedRevision":rev,"chordTolerance":0.001}));
    let ready = read(&mut reg, 1);
    assert_eq!(ready["result"]["views"][0]["display"]["status"], "ready");
    call(&mut reg, json!({"op":"execute","documentId":cold,"expectedRevision":1,"command":{"type":"undo"}}));
    assert_eq!(read(&mut reg, 2)["result"]["views"], json!([]));
    call(&mut reg, json!({"op":"execute","documentId":cold,"expectedRevision":2,"command":{"type":"redo"}}));
    assert_eq!(read(&mut reg, 3)["result"]["views"], ready["result"]["views"]);
}

#[test]
fn endpoint_chords_and_natural_other_end_share_the_exact_3d_through_parameters() {
    let doc = "interp-tangent-chord";
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"op":"open","documentId":doc}));
    let points = [Vec3::zero(), Vec3::unit_x(), Vec3::new(1., 4., 0.), Vec3::new(1., 4., 9.)];
    for (style, params) in [
        ("uniform", [0., 1. / 3., 2. / 3., 1.]),
        ("chord", [0., 1. / 14., 5. / 14., 1.]),
        ("sqrt_chord", [0., 1. / 6., 0.5, 1.]),
    ] {
        for field in ["startTangent", "endTangent"] {
            let mut input = json!({"mode":"interpolate","points":points,"closed":false,"knotStyle":style});
            input[field] = json!({"type":"chord"});
            let curve = as_curve(&prepare(&mut reg, doc, &input));
            for (u, point) in params.into_iter().zip(points) {
                near(curve.evaluate(u), point);
            }
            if field == "startTangent" {
                near(curve.tangent(0.), Vec3::unit_x());
                near(curve.second_derivative(1.), Vec3::zero());
            } else {
                near(curve.tangent(1.), Vec3::unit_z());
                near(curve.second_derivative(0.), Vec3::zero());
            }
            check_preview(&curve, &input);
        }
        let input = json!({
            "mode":"interpolate","points":points,"closed":false,"knotStyle":style,
            "startTangent":{"type":"direction","vector":Vec3::unit_y()},
            "endTangent":{"type":"chord"}
        });
        let curve = as_curve(&prepare(&mut reg, doc, &input));
        for (u, point) in params.into_iter().zip(points) {
            near(curve.evaluate(u), point);
        }
        near(curve.tangent(0.), Vec3::unit_y());
        near(curve.tangent(1.), Vec3::unit_z());
        check_preview(&curve, &input);
    }
}

#[test]
fn zero_or_collapsed_tangent_does_not_author_or_block_other_directions() {
    let doc = "interp-tangent-degeneracy";
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"op":"open","documentId":doc}));
    // Y's world ULP is larger than a 1 mm tangent handle, while X/Z
    // remain free to represent the same start and neighboring through-point.
    let points = [Vec3::new(0., 1e15, 0.), Vec3::new(0.003, 1e15, 0.)];
    let mut input = json!({"mode":"interpolate","points":points,"closed":false});
    for (direction, cause) in [
        (Vec3::zero(), "finite nonzero direction"),
        (Vec3::unit_y(), "unrepresentable at the authored point"),
    ] {
        input["startTangent"] = json!({"type":"direction","vector":direction});
        let ghost = preview(&input);
        assert_eq!(ghost["ok"], false, "{ghost}");
        assert!(ghost["message"].as_str().unwrap().contains(cause), "{ghost}");
        let rejected = reply(&mut reg, prepare_request(doc, &input));
        assert_eq!(rejected["revision"], 0);
        assert_eq!(rejected["error"]["code"], "surfaceFeatureRejected");
    }
    input["startTangent"]["vector"] = json!(Vec3::unit_z());
    let local = as_curve(&prepare(&mut reg, doc, &input)).translate(Vec3::zero() - points[0]);
    near(local.tangent(0.), Vec3::unit_z());
    near(local.evaluate(0.), Vec3::zero());
    near(local.evaluate(1.), points[1] - points[0]);

    input["closed"] = json!(true);
    input["points"] = json!([Vec3::zero(), Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]);
    let ghost = preview(&input);
    assert_eq!(ghost["ok"], false, "{ghost}");
    assert!(ghost["message"].as_str().unwrap().contains("open interpolated curves"));
    let document = call(&mut reg, json!({
        "op":"read","documentId":doc,"expectedRevision":0,"chordTolerance":0.001
    }));
    assert_eq!(document["result"]["views"], json!([]));
    assert_eq!(document["result"]["undoDepth"], 0);
}

#[test]
fn authored_tangent_through_points_at_survey_coordinates_round_trip_without_world_origin_error() {
    for (style, y, u) in [
        ("sqrt_chord", 1e7, 0.36934762147553063),
        ("chord", 1e8, 0.2553967929896867),
    ] {
        let doc = format!("interp-tangent-far-{style}");
        let mut reg = KernelDocumentRegistryV2::default();
        call(&mut reg, json!({"op":"open","documentId":doc}));
        let origin = Vec3::new(0., y, 0.);
        let points = [origin, Vec3::new(1., y, 1.), Vec3::new(5., y, 0.)];
        let input = json!({
            "mode":"interpolate","points":points,"closed":false,"knotStyle":style,
            "startTangent":{"type":"direction","vector":Vec3::unit_z()}
        });
        let command = prepare(&mut reg, &doc, &input);
        let curve = as_curve(&command);
        assert!(curve.control_points.iter().all(|p| p.pos.y==y));
        let local = curve.translate(-origin);
        near(local.tangent(0.), Vec3::unit_z());
        for (t, point) in [0.,u,1.].into_iter().zip(points) {
            near(local.evaluate(t), point-origin);
        }
        check_preview(&curve, &input);
        let before = call(&mut reg, json!({
            "op":"read","documentId":doc,"expectedRevision":0,"chordTolerance":0.001
        }));
        assert_eq!(before["result"]["views"], json!([]));
        assert_eq!(before["result"]["undoDepth"], 0);
        call(&mut reg,json!({"op":"execute","documentId":doc,"expectedRevision":0,"command":command}));

        let saved = call(&mut reg,json!({"op":"checkpoint","documentId":doc,"expectedRevision":1}));
        let archive = saved["result"]["archive"].as_str().unwrap();
        let cold = format!("{doc}-cold");
        let state = KernelSessionV2::import_checkpoint_json(&cold, archive).unwrap();
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve {curve: stored}, .. }) =
            state.entity(&EntityIdV2("interp".into()))
        else {
            panic!("missing the authored tangent curve");
        };
        assert_eq!(stored, &curve);
        call(&mut reg,json!({"op":"stage_open","documentId":cold,"archive":archive}));
        let read = |reg: &mut KernelDocumentRegistryV2, rev| call(reg,json!({
            "op":"read","documentId":cold,"expectedRevision":rev,"chordTolerance":0.001
        }));
        let ready = read(&mut reg,1);
        assert_eq!(ready["result"]["views"][0]["display"]["status"], "ready","{ready}");
        assert_eq!(ready["result"]["views"][0]["display"]["placement"]["origin"]["y"], y);
        call(&mut reg,json!({"op":"execute","documentId":cold,"expectedRevision":1,"command":{"type":"undo"}}));
        assert_eq!(read(&mut reg,2)["result"]["views"],json!([]));
        call(&mut reg,json!({"op":"execute","documentId":cold,"expectedRevision":2,"command":{"type":"redo"}}));
        assert_eq!(read(&mut reg,3)["result"]["views"],ready["result"]["views"]);
    }
}
