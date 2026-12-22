use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_candidate::{
        prepare_dxf_attributed_review, prepare_reviewed_dxf_with_source_evidence,
    },
    exact_dxf_profile::{read_exact_dxf_geometry, ExactDxfProfileError},
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{command::KernelEntityV2, session::KernelSessionV2, Curve3D};
const U: ExactDxfUnitPolicy = ExactDxfUnitPolicy::RequireInsunits;

// Independently authored ASCII DXF, not a report fixture. A nonzero BLOCK
// base, 1 mm declared units and a signed model-space placement exercise the parser.
fn drawing(attrib_owner: &str, table_block_handle: &str, y_scale: &str) -> String {
    let mut out = String::new();
    let mut row = |kind: &str, fields: &[(i32, &str)]| {
        use std::fmt::Write;
        writeln!(out, "0\n{kind}").unwrap();
        for &(k, v) in fields {
            writeln!(out, "{k}\n{v}").unwrap();
        }
    };
    row(
        "SECTION",
        &[
            (2, "HEADER"),
            (9, "$ACADVER"),
            (1, "AC1032"),
            (9, "$INSUNITS"),
            (70, "4"),
        ],
    );
    row("ENDSEC", &[]);
    row("SECTION", &[(2, "TABLES")]);
    row(
        "TABLE",
        &[
            (2, "BLOCK_RECORD"),
            (5, "9"),
            (330, "0"),
            (100, "AcDbSymbolTable"),
            (70, "2"),
        ],
    );
    row(
        "BLOCK_RECORD",
        &[
            (5, "20"),
            (330, "9"),
            (100, "AcDbSymbolTableRecord"),
            (100, "AcDbBlockTableRecord"),
            (2, "*Model_Space"),
            (70, "0"),
        ],
    );
    row(
        "BLOCK_RECORD",
        &[
            (5, table_block_handle),
            (330, "9"),
            (100, "AcDbSymbolTableRecord"),
            (100, "AcDbBlockTableRecord"),
            (2, "TEST_SYMBOL"),
            (70, "0"),
        ],
    );
    row("ENDTAB", &[]);
    row("ENDSEC", &[]);
    row("SECTION", &[(2, "BLOCKS")]);
    row(
        "BLOCK",
        &[
            (5, "21"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockBegin"),
            (2, "*Model_Space"),
            (70, "0"),
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (3, "*Model_Space"),
            (1, ""),
        ],
    );
    row(
        "ENDBLK",
        &[
            (5, "22"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockEnd"),
        ],
    );
    row(
        "BLOCK",
        &[
            (5, "31"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockBegin"),
            (2, "TEST_SYMBOL"),
            (70, "2"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (3, "TEST_SYMBOL"),
            (1, ""),
        ],
    );
    row(
        "LINE",
        &[
            (5, "32"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbLine"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (11, "2000"),
            (21, "1000"),
            (31, "0"),
        ],
    );
    row(
        "ARC",
        &[
            (5, "33"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbCircle"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (40, "1000"),
            (100, "AcDbArc"),
            (50, "0"),
            (51, "90"),
        ],
    );
    row(
        "ATTDEF",
        &[
            (5, "34"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "1000"),
            (20, "1000"),
            (30, "0"),
            (40, "100"),
            (1, "DEFAULT"),
            (100, "AcDbAttributeDefinition"),
            (3, "Identifier"),
            (2, "MARK"),
            (70, "0"),
        ],
    );
    row(
        "ENDBLK",
        &[
            (5, "35"),
            (330, "30"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockEnd"),
        ],
    );
    row("ENDSEC", &[]);
    row("SECTION", &[(2, "ENTITIES")]);
    row(
        "LINE",
        &[
            (5, "40"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbLine"),
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (11, "0"),
            (21, "1000"),
            (31, "0"),
        ],
    );
    row(
        "INSERT",
        &[
            (5, "41"),
            (330, "20"),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbBlockReference"),
            (66, "1"),
            (2, "TEST_SYMBOL"),
            (10, "6000"),
            (20, "7000"),
            (30, "0"),
            (41, "1"),
            (42, y_scale),
            (43, "1"),
            (50, "0"),
            (70, "1"),
            (71, "1"),
        ],
    );
    row(
        "ATTRIB",
        &[
            (5, "42"),
            (330, attrib_owner),
            (100, "AcDbEntity"),
            (8, "0"),
            (100, "AcDbText"),
            (10, "6000"),
            (20, "7000"),
            (30, "0"),
            (40, "100"),
            (1, "K-7"),
            (100, "AcDbAttribute"),
            (2, "MARK"),
            (70, "0"),
        ],
    );
    row(
        "SEQEND",
        &[(5, "43"), (330, "41"), (100, "AcDbEntity"), (8, "0")],
    );
    row("ENDSEC", &[]);
    row("EOF", &[]);
    out
}
#[test]
fn p4_small_drawing_cold_native_curves_and_attributed_source() {
    let dxf = drawing("20", "30", "-1");
    let before = prepare_reviewed_dxf_with_source_evidence(dxf.as_bytes(), U).unwrap();
    let new = prepare_dxf_attributed_review(dxf.as_bytes(), U).unwrap();
    assert_eq!(new.source_utf8.as_bytes(), dxf.as_bytes());
    assert_eq!(new.candidate.source_insunits, Some(4));
    assert_eq!(new.candidate.metres_per_source_unit, 0.001);
    assert!(!new.candidate.complete_drawing && !new.exact_traversal_complete);
    assert_eq!(new.candidate.source_records.len(), 7);
    assert!(new.candidate.session_omissions.is_empty());
    assert_eq!(new.source_bindings.len(), 3);
    assert_eq!(before.source_bindings.len(), 1);
    let stable = &new.source_bindings[0];
    assert_eq!(stable.entity, before.source_bindings[0].entity);
    assert_eq!(stable.handle.as_deref(), Some("40"));
    let a = &new.source_audit.attributed_root_inserts[0];
    assert_eq!(
        (a.source.handle.as_str(), a.seqend.handle.as_str()),
        ("41", "43")
    );
    assert_eq!(a.attributes.len(), 1);
    let tag = &a.attributes[0];
    assert_eq!(
        (
            tag.source.handle.as_str(),
            tag.raw_owner.as_deref(),
            tag.tag.as_str(),
            tag.raw_value.as_str()
        ),
        ("42", Some("20"), "MARK", "K-7")
    );
    for handle in ["34", "42", "43"] {
        let s = new
            .candidate
            .source_records
            .iter()
            .find(|s| s.handle.as_deref() == Some(handle))
            .unwrap();
        assert_eq!(
            (s.disposition.as_str(), s.accepted_segments),
            ("omitted", 0)
        );
    }
    let cold =
        KernelSessionV2::import_checkpoint_json("p4-fixture-cold", &new.candidate.checkpoint)
            .unwrap();
    assert_eq!(cold.entities().count(), 3);
    assert_eq!(
        cold.export_checkpoint_json().unwrap(),
        new.candidate.checkpoint
    );
    let binding = |h| {
        let e = new
            .source_bindings
            .iter()
            .find(|v| v.handle.as_deref() == Some(h))
            .unwrap();
        assert_eq!(e.occurrence_path.len(), 1);
        assert_eq!(e.occurrence_path[0].handle.as_deref(), Some("41"));
        &e.entity
    };
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::Line { start, end },
        ..
    }) = cold.entity(binding("32"))
    else {
        panic!("missing native block line")
    };
    assert_eq!(
        (*start, *end),
        (Vec3::new(6., 7., 0.), Vec3::new(7., 7., 0.))
    );
    let Some(KernelEntityV2::Curve {
        curve: Curve3D::Arc {
            frame,
            radius,
            angles,
        },
        ..
    }) = cold.entity(binding("33"))
    else {
        panic!("missing native block arc")
    };
    assert_eq!(
        (
            frame.origin,
            frame.x_axis,
            frame.y_axis,
            frame.normal,
            *radius,
            angles.min,
            angles.max
        ),
        (
            Vec3::new(6., 7., 0.),
            Vec3::unit_x(),
            -Vec3::unit_y(),
            -Vec3::unit_z(),
            1.,
            0.,
            std::f64::consts::FRAC_PI_2
        )
    );
    assert!(matches!(
        read_exact_dxf_geometry(dxf.as_bytes(), U),
        Err(ExactDxfProfileError::Incomplete(3))
    ));
}
#[test]
fn p4_small_drawing_rejects_bad_owner_and_keeps_unsupported_scale_partial() {
    assert!(prepare_dxf_attributed_review(drawing("999", "30", "-1").as_bytes(), U).is_err());
    for (definition_owner, y_scale) in [("55", "-1"), ("30", "-2")] {
        let dxf = drawing("20", definition_owner, y_scale);
        let r = prepare_dxf_attributed_review(dxf.as_bytes(), U).unwrap();
        assert_eq!(r.source_bindings.len(), 1);
        assert_eq!(r.source_bindings[0].handle.as_deref(), Some("40"));
        assert_eq!(
            r.source_audit.attributed_root_inserts[0].attributes[0].raw_value,
            "K-7"
        );
        let root = r
            .candidate
            .source_records
            .iter()
            .find(|s| s.handle.as_deref() == Some("41"))
            .unwrap();
        assert_eq!(root.disposition, "omitted");
        assert!(root.reason.is_some());
        assert!(!r.candidate.complete_drawing);
    }
}

#[test]
fn p4_layout_named_block_never_becomes_model_geometry() {
    let input = drawing("20", "30", "-1").replace("TEST_SYMBOL", "*Paper_Space0");
    let old = prepare_reviewed_dxf_with_source_evidence(input.as_bytes(), U).unwrap();
    let r = prepare_dxf_attributed_review(input.as_bytes(), U).unwrap();
    assert_eq!(r.source_bindings.len(), 1);
    assert_eq!(r.source_bindings[0].entity, old.source_bindings[0].entity);
    let root = r
        .candidate
        .source_records
        .iter()
        .find(|x| x.handle.as_deref() == Some("41"))
        .unwrap();
    assert_eq!(root.disposition, "omitted");
    assert!(root.reason.is_some());
    assert!(!r.candidate.complete_drawing);
}
