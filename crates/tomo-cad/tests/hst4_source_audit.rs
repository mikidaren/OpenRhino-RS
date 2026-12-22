use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_profile::{inspect_exact_dxf_geometry, source_audit::inspect_dxf_source_audit},
    CadAnnotationData,
};

const RAW: &[u8] = include_bytes!("fixtures/hst4/house-plan.dxf");
#[test]
fn real_source_audit_does_not_promote_omitted_geometry() {
    let exact = inspect_exact_dxf_geometry(RAW, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    let audit = inspect_dxf_source_audit(RAW, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(audit.source_bytes, 86949);
    assert_eq!(audit.exact_omitted, 67);
    assert!(!audit.exact_profile_complete);
    assert_eq!(exact.source_records.len(), 278);
    assert_eq!(exact.curves.len(), 442);
    assert_eq!(audit.attributed_root_inserts.len(), 15);
    assert_eq!(audit.reachable_model_annotations.len(), 21);
    let by_handle = |h: &str| {
        audit
            .attributed_root_inserts
            .iter()
            .find(|r| r.source.handle == h)
            .unwrap()
    };
    let door = by_handle("FD");
    assert_eq!(door.seqend.handle, "FE");
    let only = &door.attributes[0];
    assert_eq!(only.source.handle, "FF");
    assert_eq!(only.raw_value, "D-101");
    assert_eq!(only.layer, "A-ANNO");
    let level = by_handle("200");
    assert_eq!(level.seqend.handle, "201");
    assert_eq!(level.attributes[0].source.handle, "202");
    assert_eq!(level.attributes[0].tag, "H");
    let dimensions: Vec<_> = audit
        .reachable_model_annotations
        .iter()
        .filter_map(|a| match &a.annotation.data {
            CadAnnotationData::Dimension {
                actual_measurement,
                text_override,
                ..
            } => Some((actual_measurement, text_override)),
            _ => None,
        })
        .collect();
    assert_eq!(dimensions.len(), 10);
    for (measurement, override_text) in dimensions {
        assert!(measurement.is_none());
        assert_eq!(override_text.as_deref(), Some("<>"));
    }
    assert_eq!(exact.source_records[199].handle.as_deref(), Some("12C"));
    let again = inspect_exact_dxf_geometry(RAW, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(again, exact);
}

#[test]
fn real_attributed_insert_corruption_and_canonical_duplicate_are_refused() {
    let original = std::str::from_utf8(RAW).unwrap();
    // Locate the actual raw record declaration, independent of the production parser.
    let mut lines: Vec<&str> = original.lines().collect();
    let attr = lines
        .chunks_exact(2)
        .enumerate()
        .find(|(_, r)| r[0].trim() == "5" && r[1].trim() == "FF")
        .unwrap()
        .0
        * 2;
    assert_eq!(lines[attr - 1].trim(), "ATTRIB");
    let seqend = lines
        .chunks_exact(2)
        .enumerate()
        .find(|(_, r)| r[0].trim() == "5" && r[1].trim() == "FE")
        .unwrap()
        .0
        * 2;
    assert_eq!(lines[seqend - 1].trim(), "SEQEND");
    // Existing FF and differently padded duplicate FF have the same canonical identity.
    let mut duplicate = lines.clone();
    duplicate[seqend + 1] = "0ff";
    let duplicate = duplicate.join("\n");
    assert!(
        inspect_dxf_source_audit(duplicate.as_bytes(), ExactDxfUnitPolicy::RequireInsunits)
            .is_err()
    );
    lines[seqend - 1] = "LINE";
    let broken = lines.join("\n");
    assert!(
        inspect_dxf_source_audit(broken.as_bytes(), ExactDxfUnitPolicy::RequireInsunits).is_err()
    );
}

#[test]
fn real_attribute_whitespace_retained_and_paper_terminator_refuses() {
    let source = std::str::from_utf8(RAW).unwrap();
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let pair = |lines: &[String], handle: &str| {
        lines
            .chunks_exact(2)
            .enumerate()
            .find(|(_, r)| r[0].trim() == "5" && r[1].trim() == handle)
            .unwrap()
            .0
            * 2
    };
    let attr = pair(&lines, "FF");
    let end = (attr + 2..lines.len())
        .step_by(2)
        .find(|&i| lines[i].trim() == "0")
        .unwrap();
    let value = (attr + 2..end)
        .step_by(2)
        .find(|&i| lines[i].trim() == "1")
        .unwrap();
    lines[value + 1] = "  D-101  ".into();
    let changed = lines.join("\n");
    let audit =
        inspect_dxf_source_audit(changed.as_bytes(), ExactDxfUnitPolicy::RequireInsunits).unwrap();
    let attr = &audit
        .attributed_root_inserts
        .iter()
        .find(|r| r.source.handle == "FD")
        .unwrap()
        .attributes[0];
    assert_eq!(attr.raw_value, "  D-101  ");
    let end = pair(&lines, "FE");
    let next = (end + 2..lines.len())
        .step_by(2)
        .find(|&i| lines[i].trim() == "0")
        .unwrap();
    let existing = (end + 2..next)
        .step_by(2)
        .find(|&i| lines[i].trim() == "67");
    if let Some(i) = existing {
        lines[i + 1] = "1".into();
    } else {
        lines.splice(next..next, ["67".into(), "1".into()]);
    }
    assert!(matches!(
        inspect_dxf_source_audit(
            lines.join("\n").as_bytes(),
            ExactDxfUnitPolicy::RequireInsunits
        ),
        Err(
            tomo_cad::exact_dxf_profile::source_audit::DxfSourceAuditError::Invalid {
                reason: "SEQEND scope differs from root INSERT",
                ..
            }
        )
    ));
}
