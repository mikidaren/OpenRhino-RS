use super::*;
use serde_json::json;

#[test]
fn drawing_inventory_keeps_unicode_layers_and_reports_missing_exact_units() {
    let no_units = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nA-Wall\n10\n0\n20\n0\n11\n2\n21\n0\n0\nENDSEC\n0\nEOF\n";
    let row = serde_json::to_value(inspect(AuditFormat::Dxf, no_units).unwrap()).unwrap();
    assert_eq!(row["format"], "dxf");
    assert!(row["exactCurveCount"].is_null());
    assert!(row["exactProfileRefusal"]
        .as_str()
        .unwrap()
        .contains("INSUNITS"));
    let declared = String::from_utf8(no_units.to_vec())
        .unwrap()
        .replacen(
            "0\nSECTION",
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n0\nSECTION",
            1,
        )
        .replace("A-Wall", "建筑")
        .replace(
            "0\nENDSEC\n0\nEOF",
            "0\nCIRCLE\n8\n建筑\n10\n2\n20\n3\n30\n0\n40\n5\n0\nENDSEC\n0\nEOF",
        );
    let row =
        serde_json::to_value(inspect(AuditFormat::Dxf, declared.as_bytes()).unwrap()).unwrap();
    assert_eq!(row["exactCurveCount"], 1);
    assert_eq!(row["outsideExactProfile"]["LINE"], 1);
    assert!(row["layers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["name"] == "建筑"));
    assert!(row["exactProfileRefusal"].is_null());
}

#[test]
fn rhino_metadata_fixture_reports_occurrence_and_unrepresented_source_tables() {
    let bytes = include_bytes!(
        "../../../../crates/tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm"
    );
    let row = serde_json::to_value(inspect(AuditFormat::ThreeDm, bytes).unwrap()).unwrap();
    assert_eq!(row["format"], "3dm");
    assert_eq!(row["definitionCount"], 1);
    assert_eq!(row["authoredInstanceCount"], 1);
    assert_eq!(row["repeatedAuthoredInstances"], 0);
    assert_eq!(row["materialCount"], 1);
    assert!(!row["layers"].as_array().unwrap().is_empty());
    assert!(row["omittedTables"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["byte_length"].as_u64().unwrap() > 0));
}

#[test]
fn real_vff_box_reports_reachable_placement_and_prepares_geometry_without_session() {
    use tomo_nurbs::brep::v2::{
        command::KernelCommandV2, migrate::decode_v2_json, primitives::create_box, BodyId,
        RigidPlacement,
    };
    let scale = tomo_skp::METRES_PER_INCH;
    let body = create_box(
        BodyId("source".into()),
        RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap(),
        4. * scale,
        7. * scale,
        5. * scale,
    )
    .unwrap();
    let bytes = tomo_skp::export_skp_exact_body_seeded(&body, 19).unwrap();
    let row = serde_json::to_value(inspect(AuditFormat::Skp, &bytes).unwrap()).unwrap();
    assert_eq!(row["certifiedBodyCount"], 1);
    let occ = &row["occurrences"];
    assert_eq!(
        occ["groupOccurrences"].as_u64().unwrap() + occ["componentOccurrences"].as_u64().unwrap(),
        1
    );
    assert_eq!(occ["reusedOccurrences"], 0);
    assert_eq!(row["definitionCount"], 1);
    let cmd = crate::skp_v2_exchange::prepare_architectural(&bytes, "plan").unwrap();
    let KernelCommandV2::ImportBrepBatch { archives } = cmd else {
        panic!("expected an atomic batch")
    };
    assert_eq!(archives.len(), 1);
    let exact = decode_v2_json(&archives[0]).unwrap();
    assert!(exact.id.0.starts_with("skp:4:plan/"));
    assert_eq!(
        (exact.vertices.len(), exact.edges.len(), exact.faces.len()),
        (8, 12, 6)
    );
    assert_eq!(
        crate::skp_v2_exchange::prepare_architectural(&bytes, " ")
            .unwrap_err()
            .code,
        "invalid_namespace"
    );
}

#[test]
fn malformed_whole_files_and_untrusted_logical_bytes_fail_without_geometry() {
    for (f, expected) in [
        (AuditFormat::Dxf, "dxf_refused"),
        (AuditFormat::ThreeDm, "3dm_refused"),
        (AuditFormat::Skp, "skp_architectural_refused"),
        (AuditFormat::Dwg, "whole_dwg_unsupported"),
    ] {
        assert_eq!(
            inspect(f, b"AC1032-not-geometry").unwrap_err().code,
            expected
        );
    }
    assert!(bounded(MAX_INPUT_BYTES).is_ok());
    assert_eq!(bounded(MAX_INPUT_BYTES + 1).unwrap_err().code, "input_size");
    assert_eq!(
        inspect(AuditFormat::Dxf, &[]).unwrap_err().code,
        "input_size"
    );
    let mut req: LogicalDwgInput=serde_json::from_value(json!({"admission":"unverified","version":"AC1027","sourceInsunits":4,"handles":[], "objects":[]})).unwrap();
    assert_eq!(inspect_logical(&req).unwrap_err().code, "unverified_input");
    req.admission = PublicAdmission::Protected;
    assert_eq!(inspect_logical(&req).unwrap_err().code, "protected_input");
    req.admission = PublicAdmission::VerifiedUnprotected;
    req.handles = b"AC1032-not-a-section".to_vec();
    assert_eq!(
        inspect_logical(&req).unwrap_err().code,
        "whole_dwg_unsupported"
    );
}

#[test]
fn supplied_public_logical_directory_has_real_layer_line_and_rejects_late_corruption() {
    // Already-clear fixed logical Handles/Objects from the independent F3 public fixture;
    // not an original DWG file nor evidence of archive access.
    let layer = [
        0x1e, 0, 0x4d, 0x0c, 0xc0, 0x44, 0x2a, 0x8f, 0, 0x34, 0x1c, 7, 0, 0, 0xc3, 0, 0x40, 0xa6,
        0x56, 0x10, 0x40, 0x0a, 0x80, 0x28, 0x20, 0x4a, 0x0a, 0x21, 0xea, 0x23, 0xaa, 0x22, 0xc0,
        0xfc, 0x2d,
    ];
    let line = [
        0x2c, 0, 0x16, 4, 0xc0, 0x4b, 0x25, 0x58, 0, 0, 0, 0, 0, 1, 0xe0, 0x7e, 0, 0, 0x87, 0x60,
        0, 0, 0, 0, 8, 0x11, 0xe8, 0x18, 0, 0, 0, 0, 3, 0x85, 0x3a, 0, 0, 0, 0, 0, 0, 0, 0, 1,
        0x94, 0x44, 0, 0x5c, 0xa9,
    ];
    let mut req = LogicalDwgInput {
        admission: PublicAdmission::VerifiedUnprotected,
        version: "AC1027".into(),
        source_insunits: 4,
        handles: vec![0, 6, 0x10, 0x35, 0x1c, 0x71, 0xea, 0x44, 0, 2, 1, 0xd0],
        objects: [&[0xca, 0x0d, 0, 0][..], &line, &layer].concat(),
    };
    let audit = inspect_logical(&req).unwrap();
    assert!(!audit.whole_file_supported);
    assert!(audit.complete_supplied_directory);
    assert_eq!(
        (
            audit.exact_entity_count,
            audit.exact_curve_count,
            audit.layers.len()
        ),
        (1, 1, 1)
    );
    assert_eq!(audit.layers[0].handle, "16");
    assert_eq!(audit.unindexed_object_bytes, 0);
    // Partial inventory: one ordinary unknown object and three genuinely unindexed bytes.
    req.objects.extend([
        0xf0, 0xf1, 0xf2, 4, 0, 6, 0x18, 0xc0, 0x4b, 0x40, 0x3d, 0x90,
    ]);
    req.handles.truncate(8);
    req.handles
        .extend([0, 5, 45, 219, 0, 228, 203, 0, 2, 1, 208]);
    let partial = inspect_logical(&req).unwrap();
    assert!(!partial.complete_supplied_directory);
    assert_eq!(partial.unindexed_ranges, [[88, 91]]);
    assert_eq!(
        (
            partial.excluded.len(),
            partial.excluded[0].handle.as_str(),
            partial.excluded[0].object_type
        ),
        (1, "45", 99)
    );
    *req.objects.last_mut().unwrap() ^= 1;
    assert_eq!(
        inspect_logical(&req).unwrap_err().code,
        "dwg_directory_refused"
    );
}

#[test]
fn concurrent_audit_refuses_a_second_job_and_releases_after_drop() {
    let first = AuditPermit::acquire().unwrap();
    assert_eq!(AuditPermit::acquire().err().unwrap().code, "audit_busy");
    drop(first);
    assert!(AuditPermit::acquire().is_ok());
}
