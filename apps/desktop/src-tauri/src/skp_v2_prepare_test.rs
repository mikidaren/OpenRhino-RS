use super::*;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{command::KernelCommandV2, migrate::decode_v2_json};
use tomo_skp::{export_skp_bytes, SkpMeshOut};

#[test]
fn skp_prepare_returns_one_strict_import_without_writing_the_live_session() {
    let host = kernel_session_v2_host::NativeKernelSessionV2::default();
    let send = |request: Value| -> Value {
        serde_json::from_str(&host.dispatch(&request.to_string()).unwrap()).unwrap()
    };
    let read = |revision| {
        send(json!({"protocolVersion":2,"op":"read","documentId":"skp-window",
            "expectedRevision":revision,"chordTolerance":0.001}))
    };
    assert_eq!(send(json!({"protocolVersion":2,"op":"open","documentId":"skp-window"}))["ok"], true);
    let before = read(0);
    assert_eq!(before["result"]["views"], json!([]));
    assert!(cad_prepare_skp_v2(b"bad sketchup".to_vec(), "invalid".into()).is_err());
    assert!(cad_prepare_skp_v2(vec![], "invalid".into()).is_err());
    assert_eq!(cad_prepare_skp_v2(vec![], "bad\0id".into()).unwrap_err(), "Invalid exact SKP import namespace.");
    assert_eq!(read(0), before);

    // A tetrahedron needs no merging of coplanar triangles and uses outward
    // winding in 4 native SKP face records, with shared vertices/edges.
    let tetrahedron = SkpMeshOut {
        id: "tetrahedron".into(),
        name: "Tetrahedron".into(),
        layer: String::new(),
        color: [50, 100, 150],
        opacity: 1.0,
        positions: vec![[0., 0., 0.], [0.254, 0., 0.], [0., 0.254, 0.], [0., 0., 0.254]],
        normals: vec![],
        indices: vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3],
        edges: vec![],
    };
    let bytes = export_skp_bytes(&[tetrahedron], &[], &[], &Default::default()).unwrap();
    let candidate = cad_prepare_skp_v2(bytes, "skp-canonical".into()).unwrap();
    let command = serde_json::to_value(&candidate).unwrap();
    let KernelCommandV2::ImportBrepBatch { archives } = candidate else { panic!("not exact import_brep_batch") };
    assert_eq!(command, json!({"type":"import_brep_batch","archives":archives}));
    assert_eq!(archives.len(), 1);
    let body = decode_v2_json(&archives[0]).unwrap();
    assert_eq!(body.id.0, "skp:13:skp-canonical");
    assert_eq!((body.vertices.len(), body.edges.len(), body.faces.len()), (4, 6, 4));
    assert_eq!(read(0), before, "preparation must not increment revision or publish geometry");

    let request = |expected_revision| json!({"protocolVersion":2,"op":"execute","documentId":"skp-window",
        "expectedRevision":expected_revision,"command":command});
    assert_eq!(send(request(1))["ok"], false, "wrong lease may not write");
    assert_eq!(read(0), before);
    assert_eq!(send(request(0))["revision"], 1);
    let committed = read(1);
    assert_eq!(committed["result"]["undoDepth"], 1);
    assert_eq!(committed["result"]["views"][0]["entityId"], body.id.0);
    assert_eq!(send(request(0))["ok"], false, "same request may not write twice");
    assert_eq!(read(1), committed);
}
