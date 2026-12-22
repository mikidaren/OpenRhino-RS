use tomo_cad::exact_curves::ExactDxfUnitPolicy;
use tomo_cad::exact_dxf_candidate::{prepare_reviewed_dxf, MAX_REVIEWED_DXF_BYTES};
use tomo_kernel_wasm::prepare_reviewed_dxf_v2;
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
};

const DRAWING: &[u8] = b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\nA0\n10\n1000\n20\n2000\n11\n3000\n21\n4000\n0\nTEXT\n5\nB0\n10\n1\n20\n1\n40\n1\n1\nUnpublished note\n0\nENDSEC\n0\nEOF\n";

#[test]
fn native_and_browser_entry_points_return_one_exact_candidate_and_ledger() {
    let native = prepare_reviewed_dxf(DRAWING, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    let rpc: serde_json::Value = serde_json::from_str(&prepare_reviewed_dxf_v2(DRAWING)).unwrap();
    assert_eq!(rpc["ok"], true);
    assert_eq!(rpc["candidate"], serde_json::to_value(&native).unwrap());
    assert!(!native.complete_drawing);
    assert_eq!(native.entity_ids.len(), 1);
    assert_eq!(
        native
            .source_records
            .iter()
            .filter(|r| r.reason.is_some())
            .count(),
        1
    );
    assert_eq!(native.source_records[1].handle.as_deref(), Some("B0"));
    assert!(!rpc.to_string().contains("Unpublished note"));

    let mut opened =
        KernelSessionV2::import_checkpoint_json("test-dxf-open", &native.checkpoint).unwrap();
    assert_eq!(opened.revision(), 1);
    let (id, e) = opened.entities().next().unwrap();
    assert_eq!(id, &native.entity_ids[0].entity);
    let KernelEntityV2::Curve { curve, .. } = e else {
        panic!("expected exact curve")
    };
    assert!(
        matches!(curve, tomo_nurbs::brep::v2::Curve3D::Line {start,end}
        if start.x==1. && start.y==2. && end.x==3. && end.y==4.)
    );
    opened.execute_at(1, KernelCommandV2::Undo {}).unwrap();
    assert_eq!(opened.entities().count(), 0);
    opened.execute_at(2, KernelCommandV2::Redo {}).unwrap();
    assert_eq!(opened.entities().count(), 1);
}

#[test]
fn review_never_publishes_bad_or_oversized_input() {
    for wire in [
        b"not a drawing".to_vec(),
        vec![0; MAX_REVIEWED_DXF_BYTES + 1],
    ] {
        let result: serde_json::Value =
            serde_json::from_str(&prepare_reviewed_dxf_v2(&wire)).unwrap();
        assert_eq!(result["ok"], false);
        assert!(result.get("candidate").is_none());
        assert_eq!(result["error"]["code"], "reviewedDxfRejected");
    }
}

#[test]
fn explicit_source_evidence_and_product_candidate_share_admission_without_leaking_text() {
    use tomo_cad::exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence;

    let plain = prepare_reviewed_dxf(DRAWING, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    let extended =
        prepare_reviewed_dxf_with_source_evidence(DRAWING, ExactDxfUnitPolicy::RequireInsunits)
            .unwrap();
    assert_eq!(
        serde_json::to_value(plain).unwrap(),
        serde_json::to_value(&extended.candidate).unwrap()
    );
    assert_eq!(extended.source_utf8.as_bytes(), DRAWING);
    assert_eq!(extended.source_bindings.len(), 1);
    assert_eq!(
        extended.source_bindings[0].entity,
        extended.candidate.entity_ids[0].entity
    );
    assert_eq!(extended.source_bindings[0].handle.as_deref(), Some("A0"));
    assert!(extended.source_bindings[0].occurrence_path.is_empty());
    assert!(serde_json::to_string(&extended.source_audit)
        .unwrap()
        .contains("Unpublished note"));
    assert!(!serde_json::to_string(&extended.candidate)
        .unwrap()
        .contains("Unpublished note"));
}
