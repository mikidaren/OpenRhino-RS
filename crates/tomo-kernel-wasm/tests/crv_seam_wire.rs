//! A changed periodic seam is visible and pickable through the same
//! origin-relative wire as a clamped standalone curve.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{ControlPoint, NurbsCurve};

fn call(
    registry: &mut KernelDocumentRegistryV2,
    document: &str,
    op: &str,
    fields: Value,
    rev: u64,
) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":document,"op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let reply: Value =
        serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], rev, "{reply}");
    reply["result"].clone()
}

fn seam_view(view: &Value, expected: Vec3) {
    let rows = view["views"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{view}");
    assert_eq!(rows[0]["entityId"], "loop");
    let shown = &rows[0]["display"];
    assert_eq!(shown["status"], "ready", "{shown}");
    assert_eq!(shown["representation"], "nurbs_polyline");
    assert_eq!(shown["positions"][0], json!([0., 0., 0.]));
    assert!(shown["positions"].as_array().unwrap().len() > 8);
    let origin: Vec3 = serde_json::from_value(shown["placement"]["origin"].clone()).unwrap();
    assert!(
        origin.distance(expected) < 1e-9,
        "{origin:?} != {expected:?}"
    );
}

#[test]
fn periodic_seam_preview_commit_cold_and_undo_keep_the_native_display_start() {
    let anchor = Vec3::new(115_150.125, -38_115.25, 7.125);
    let points = [
        (1., 0., 0.1, 1.),
        (4., 0., 1., 0.7),
        (5., 2., 4., 1.3),
        (3., 4., 1., 0.9),
        (-1., 2., -2., 1.8),
    ]
    .map(|(x, y, z, w)| ControlPoint::new(anchor + Vec3::new(x, y, z), w));
    let source = NurbsCurve::from_weighted_control_points(&points, 3, true).unwrap();
    let controls: Vec<_> = source
        .control_points
        .iter()
        .map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight])
        .collect();
    let mut registry = KernelDocumentRegistryV2::default();
    let doc = "crv-seam-periodic";
    call(&mut registry, doc, "open", json!({}), 0);
    call(
        &mut registry,
        doc,
        "execute",
        json!({"expectedRevision":0,"command":{
            "type":"nurbs_curve","id":"loop","degree":3,"knots":source.knots,"controls":controls,"closed":true,
        }}),
        1,
    );
    let saved_before = call(
        &mut registry,
        doc,
        "checkpoint",
        json!({"expectedRevision":1}),
        1,
    );
    let read = |rev| json!({"expectedRevision":rev,"chordTolerance":0.001});
    let before = call(&mut registry, doc, "read", read(1), 1);
    seam_view(&before, source.start_point());
    let edit = json!({"type":"extra_curve_op","output_prefix":"unused","op":{
        "op":"crv_seam","source":"loop","fraction":0.37,
    }});
    let stage = call(
        &mut registry,
        doc,
        "execute",
        json!({"expectedRevision":1,"command":{
            "type":"preview","owner":"seam","base_revision":1,"edit":edit,
        }}),
        1,
    );
    let lease = &stage["reply"]["output"]["lease"];
    assert_eq!(
        stage["reply"]["output"]["change"]["upserted"],
        json!(["loop"])
    );
    let tentative = call(
        &mut registry,
        doc,
        "read",
        json!({"expectedRevision":1,"previewLease":lease,
        "entityId":"loop","chordTolerance":0.001}),
        1,
    );
    seam_view(&tentative, source.evaluate(0.37));
    assert_eq!(
        call(
            &mut registry,
            doc,
            "checkpoint",
            json!({"expectedRevision":1}),
            1
        ),
        saved_before
    );
    call(
        &mut registry,
        doc,
        "execute",
        json!({"expectedRevision":1,"command":{"type":"commit_preview","lease":lease}}),
        2,
    );
    let committed = call(&mut registry, doc, "read", read(2), 2);
    assert_eq!(committed["views"], tentative["views"]);
    let saved = call(
        &mut registry,
        doc,
        "checkpoint",
        json!({"expectedRevision":2}),
        2,
    );
    let cold = "crv-seam-cold";
    call(
        &mut registry,
        cold,
        "stage_open",
        json!({"archive":saved["archive"]}),
        2,
    );
    assert_eq!(
        call(&mut registry, cold, "read", read(2), 2)["views"],
        committed["views"]
    );
    call(
        &mut registry,
        cold,
        "execute",
        json!({"expectedRevision":2,"command":{"type":"undo"}}),
        3,
    );
    assert_eq!(
        call(&mut registry, cold, "read", read(3), 3)["views"],
        before["views"]
    );
}
