use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{ControlPoint, NurbsCurve};

fn reply(reg: &mut KernelDocumentRegistryV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let request = request.to_string();
    let response = run_session_command_v2(reg, &request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([request, response]));
    }
    serde_json::from_str(&response).unwrap()
}

fn call(reg: &mut KernelDocumentRegistryV2, doc: &str, request: Value) -> Value {
    let result = reply(reg, doc, request);
    assert_eq!(result["ok"], true, "{result}");
    result
}

fn preview_reply(input: &Value) -> Value {
    let request = input.to_string();
    let response = tomo_kernel_wasm::preview_point_curve_v2(&request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_PREVIEW_WIRE {}", json!([request, response]));
    }
    serde_json::from_str(&response).unwrap()
}

fn preview(input: &Value) -> Vec<Vec3> {
    let result = preview_reply(input);
    assert_eq!(result["ok"], true, "{result}");
    serde_json::from_value(result["points"].clone()).unwrap()
}

fn as_curve(command: &Value) -> NurbsCurve {
    let controls: Vec<[f64; 4]> = serde_json::from_value(command["controls"].clone()).unwrap();
    NurbsCurve::new(
        command["degree"].as_u64().unwrap() as usize,
        serde_json::from_value(command["knots"].clone()).unwrap(),
        controls
            .into_iter()
            .map(|[x, y, z, w]| ControlPoint::new(Vec3::new(x, y, z), w))
            .collect(),
        command["closed"].as_bool().unwrap(),
    )
    .unwrap()
}

fn prepare(
    reg: &mut KernelDocumentRegistryV2,
    doc: &str,
    rev: u64,
    input: &Value,
) -> Value {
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
    let reply = call(reg, doc, json!({
        "op": "prepare_surface_feature", "expectedRevision": rev, "feature": feature
    }));
    assert_eq!(reply["revision"], rev);
    reply["result"]["command"].clone()
}

fn assert_near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 1e-10, "{a:?} != {b:?}");
}

fn check_preview(curve: &NurbsCurve, input: &Value) {
    let points = preview(input);
    assert_eq!(points.len(), 65);
    for (sample, canonical) in points.into_iter().zip(curve.to_polyline_curve(65).points) {
        assert_near(sample, canonical);
    }
}

#[test]
fn open_knot_styles_use_actual_through_parameters_in_preview_and_prepare() {
    let doc = "interp-open-knots";
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, doc, json!({"op": "open"}));
    let points = [
        Vec3::new(0., 0., 0.),
        Vec3::new(1., 0., 0.),
        Vec3::new(1., 4., 0.),
        Vec3::new(1., 4., 9.),
        Vec3::new(17., 4., 9.),
    ];
    let mut input = json!({"mode": "interpolate", "points": points, "closed": false});
    let legacy = prepare(&mut reg, doc, 0, &input);
    let mut loci = Vec::new();
    for (style, params) in [
        ("uniform", [0., 0.25, 0.5, 0.75, 1.]),
        ("chord", [0., 1. / 30., 5. / 30., 14. / 30., 1.]),
        ("sqrt_chord", [0., 0.1, 0.3, 0.6, 1.]),
    ] {
        input["knotStyle"] = json!(style);
        let command = prepare(&mut reg, doc, 0, &input);
        if style == "chord" {
            // Exactly representable axis-aligned chord lengths: the omitted
            // field uses the same original open chord-length construction.
            assert_eq!(command.to_string(), legacy.to_string());
        }
        let curve = as_curve(&command);
        assert_eq!(curve.degree, 3);
        assert_eq!(curve.domain(), (0., 1.));
        for (u, point) in params.into_iter().zip(points) {
            assert_near(curve.evaluate(u), point);
        }
        check_preview(&curve, &input);
        loci.push(curve.evaluate(0.375));
    }
    for (a, b) in [(0, 1), (1, 2), (0, 2)] {
        assert!(loci[a].distance(loci[b]) > 0.1);
    }
    let result = call(&mut reg, doc, json!({
        "op": "read", "expectedRevision": 0, "chordTolerance": 0.001
    }));
    assert_eq!(result["result"]["views"], json!([]));
    assert_eq!(result["result"]["undoDepth"], 0);
}
