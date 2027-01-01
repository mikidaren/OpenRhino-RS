use tomo_cad::exact_curves::ExactDxfUnitPolicy;
use tomo_cad::exact_dxf_profile::label_locator::inspect_dxf_label_locators;
use tomo_cad::exact_dxf_profile::{inspect_exact_dxf_geometry, read_exact_dxf_geometry};
use tomo_cad::{CadEntity, CadImportOptions, import_dxf_to_scene, inspect_dxf};
use tomo_nurbs::brep::v2::Curve3D;

const LINE: &str = "0\nLINE\n5\n11\n8\n0\n10\n1\n20\n2\n30\n0\n11\n3\n21\n2\n31\n0\n";
const LABEL: &str = "0\nMTEXT\n5\n12\n8\n0\n10\n1\n20\n2\n30\n0\n40\n1\n1\nlabel\n";
fn drawing(block_body: &str, insert_fields: &str) -> String {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n5\n10\n8\n0\n2\nGridPart\n10\n1\n20\n2\n30\n0\n{block_body}0\nENDBLK\n5\n13\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n5\n20\n8\n0\n2\nGridPart\n10\n10\n20\n20\n30\n0\n50\n90\n41\n-2\n42\n3\n43\n1\n{insert_fields}0\nENDSEC\n0\nEOF\n"
    )
}
fn same(a: [f64; 3], b: [f64; 3]) {
    for (x, y) in a.into_iter().zip(b) {
        assert!((x - y).abs() < 1e-9, "{a:?} != {b:?}");
    }
}
const POLICY: ExactDxfUnitPolicy = ExactDxfUnitPolicy::RequireInsunits;
#[test]
fn six_array_cells_preserve_unscaled_spacing_reflection_and_source_identity() {
    let grid_fields = "70\n3\n71\n2\n44\n7\n45\n5\n";
    let dxf = drawing(&(LINE.to_owned() + LABEL), grid_fields);
    let doc = inspect_dxf(&dxf).unwrap();
    let CadEntity::Insert {
        insert_array: Some(grid),
        ..
    } = &doc.entities[0]
    else {
        panic!("expected array")
    };
    assert_eq!(
        (
            grid.rows,
            grid.columns,
            grid.row_spacing,
            grid.column_spacing
        ),
        (2, 3, 5., 7.)
    );
    let preview = import_dxf_to_scene(&dxf, &CadImportOptions::default()).unwrap();
    let labels = inspect_dxf_label_locators(dxf.as_bytes(), POLICY, 0, 64).unwrap();
    let profile = inspect_exact_dxf_geometry(dxf.as_bytes(), POLICY).unwrap();
    assert_eq!(profile.curves.len(), 6);
    assert_eq!(
        profile.source_records[0]
            .source_insert_array
            .as_ref()
            .unwrap(),
        grid
    );
    assert_eq!(labels.rows[0].source_insert_array.as_ref().unwrap(), grid);
    assert_eq!(preview.curves.len(), 6);
    assert_eq!(preview.texts.len(), 6);
    let labels: Vec<_> = labels.rows.iter().filter(|l| l.kind == "MTEXT").collect();
    assert_eq!(labels.len(), 6);
    for (index, (curve, label)) in profile.curves.iter().zip(labels).enumerate() {
        let row = index / 3;
        let column = index % 3;
        let anchor = [10. - row as f64 * 5., 20. + column as f64 * 7., 0.];
        let end = [anchor[0], anchor[1] - 4., 0.];
        let Curve3D::Line { start, end: finish } = &curve.curve else {
            panic!("expected exact line")
        };
        same([start.x, start.y, start.z], anchor.map(|n| n * 0.001));
        same([finish.x, finish.y, finish.z], end.map(|n| n * 0.001));
        same(label.source_world_anchor_xyz.unwrap(), anchor);
        same(preview.curves[index].points[0], anchor.map(|n| n * 0.001));
        same(preview.curves[index].points[1], end.map(|n| n * 0.001));
        same(preview.texts[index].position, anchor.map(|n| n * 0.001));
        let cell = label.occurrence_path.last().unwrap().array_cell.unwrap();
        assert_eq!((cell.row, cell.column), (row as u32, column as u32));
        let source = &profile.source_records[curve.source_record - 1];
        assert_eq!(source.array_cells.len(), 1);
        assert_eq!(source.array_cells[0].cell, cell);
        assert_eq!(source.handle.as_deref(), Some("11"));
    }
    let audited = tomo_cad::exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence(
        dxf.as_bytes(),
        POLICY,
    )
    .unwrap();
    assert_eq!(audited.source_bindings.len(), 6);
    assert_eq!(audited.source_audit.reachable_model_annotations.len(), 6);
    for (index, annotation) in audited
        .source_audit
        .reachable_model_annotations
        .iter()
        .enumerate()
    {
        let cell = annotation
            .occurrence_path
            .last()
            .unwrap()
            .array_cell
            .unwrap();
        assert_eq!(
            (cell.row, cell.column),
            ((index / 3) as u32, (index % 3) as u32)
        );
    }
    // Ordinary exact native curve import can accept the same grid when every
    // leaf is geometry; source-only labels remain source evidence.
    let curves_only = drawing(LINE, grid_fields);
    let strict = read_exact_dxf_geometry(curves_only.as_bytes(), POLICY).unwrap();
    assert_eq!(strict.curves.len(), 6);
    let native = tomo_cad::exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence(
        curves_only.as_bytes(),
        POLICY,
    )
    .unwrap();
    assert_eq!(native.source_bindings.len(), 6);
    let unique = native
        .source_bindings
        .iter()
        .map(|b| b.source_record)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique.len(), 6);
    for (index, b) in native.source_bindings.iter().enumerate() {
        let cell = b.occurrence_path.last().unwrap().array_cell.unwrap();
        assert_eq!(
            (cell.row, cell.column),
            ((index / 3) as u32, (index % 3) as u32)
        );
    }
}
#[test]
fn zero_spacing_collapses_duplicate_cells_and_ordinary_insert_ids_are_unchanged() {
    let grid = drawing(LINE, "70\n3\n71\n2\n44\n0\n45\n5\n");
    assert_eq!(
        read_exact_dxf_geometry(grid.as_bytes(), POLICY)
            .unwrap()
            .curves
            .len(),
        2
    );
    let root = read_exact_dxf_geometry(grid.as_bytes(), POLICY).unwrap();
    let declared = root.source_records[0].source_insert_array.as_ref().unwrap();
    assert_eq!(
        (
            declared.rows,
            declared.columns,
            declared.row_spacing,
            declared.column_spacing
        ),
        (2, 3, 5., 0.)
    );
    assert_eq!(
        inspect_dxf_label_locators(grid.as_bytes(), POLICY, 0, 64)
            .unwrap()
            .rows[0]
            .source_insert_array
            .as_ref()
            .unwrap(),
        declared
    );
    let ordinary = drawing(LINE, "");
    let a = read_exact_dxf_geometry(ordinary.as_bytes(), POLICY).unwrap();
    let b = read_exact_dxf_geometry(drawing(LINE, "70\n1\n71\n1\n").as_bytes(), POLICY).unwrap();
    assert_eq!(a.curves, b.curves);
    assert_eq!(a.source_records, b.source_records);
    assert!(a.source_records.iter().all(|s| s.array_cells.is_empty()));
}
#[test]
fn invalid_count_and_real_expanded_record_capacity_fail_without_partial_native_import() {
    for bad in ["70\n0\n", "71\n-1\n", "70\n9999999999999999999\n"] {
        let d = drawing(LINE, bad);
        assert!(inspect_dxf(&d).is_err());
        assert!(read_exact_dxf_geometry(d.as_bytes(), POLICY).is_err());
    }
    let too_many = drawing(LINE, "70\n1000\n71\n1000\n44\n7\n45\n5\n");
    assert!(read_exact_dxf_geometry(too_many.as_bytes(), POLICY).is_err());
}

#[test]
fn nested_regular_insert_preserves_path_and_only_array_step_has_cell_identity() {
    let inner = "0\nINSERT\n5\n14\n8\n0\n2\nLeaf\n10\n1\n20\n2\n30\n0\n70\n2\n71\n1\n44\n7\n";
    let leaf =
        format!("0\nBLOCK\n5\n40\n8\n0\n2\nLeaf\n10\n1\n20\n2\n30\n0\n{LINE}0\nENDBLK\n5\n41\n");
    let source = drawing(inner, "").replace(
        "0\nENDBLK\n5\n13\n0\nENDSEC",
        &format!("0\nENDBLK\n5\n13\n{leaf}0\nENDSEC"),
    );
    let report = read_exact_dxf_geometry(source.as_bytes(), POLICY).unwrap();
    assert_eq!(report.curves.len(), 2);
    let native = tomo_cad::exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence(
        source.as_bytes(),
        POLICY,
    )
    .unwrap();
    for (index, b) in native.source_bindings.iter().enumerate() {
        assert_eq!(b.occurrence_path.len(), 2);
        assert_eq!(b.occurrence_path[0].handle.as_deref(), Some("20"));
        assert!(b.occurrence_path[0].array_cell.is_none());
        assert_eq!(b.occurrence_path[1].handle.as_deref(), Some("14"));
        assert_eq!(
            b.occurrence_path[1].array_cell.unwrap().column,
            index as u32
        );
    }
}

#[test]
fn inactive_spacing_tags_preserve_ordinary_geometry_and_real_float_collapse_refuses_grid_atomically()
 {
    let ordinary = drawing(LINE, "");
    let noisy = drawing(LINE, "70\n1\n71\n1\n44\n7\n44\n99\n45\n4\n45\n8\n");
    let a = read_exact_dxf_geometry(ordinary.as_bytes(), POLICY).unwrap();
    let b = read_exact_dxf_geometry(noisy.as_bytes(), POLICY).unwrap();
    // Physical source lines of the same geometry remain valid; ordinary
    // identity has no cell metadata even with redundant inactive tags.
    assert_eq!(a.curves, b.curves);
    assert!(b.source_records.iter().all(|s| s.array_cells.is_empty()));
    assert!(inspect_dxf(&noisy).is_ok());
    let collapse = drawing(&(LINE.to_owned() + LABEL), "70\n4\n71\n1\n44\n0.75\n").replace(
        "10\n10\n20\n20\n30\n0\n50\n90\n",
        "10\n4503599627370496\n20\n20\n30\n0\n50\n0\n",
    );
    let report = inspect_exact_dxf_geometry(collapse.as_bytes(), POLICY).unwrap();
    assert!(report.curves.is_empty());
    assert!(
        report.source_records[0]
            .reason
            .as_deref()
            .unwrap()
            .contains("collapse")
    );
    let labels = inspect_dxf_label_locators(collapse.as_bytes(), POLICY, 0, 64).unwrap();
    assert_eq!(labels.rows.len(), 1);
    assert_eq!(
        labels.rows[0].expansion_state,
        Some("definition_expansion_unavailable")
    );
    assert!(inspect_dxf(&collapse).is_err());
}
#[test]
fn attributed_array_remains_explicitly_unadmitted_without_fabricated_attributes() {
    let source=drawing(LINE,"70\n2\n71\n1\n44\n7\n66\n1\n")
        .replace("66\n1\n0\nENDSEC","66\n1\n0\nATTRIB\n5\n21\n330\n20\n8\n0\n2\nTAG\n1\nActual\n10\n10\n20\n20\n30\n0\n0\nSEQEND\n5\n22\n330\n20\n0\nENDSEC");
    assert!(inspect_dxf(&source).is_err());
    let report = inspect_exact_dxf_geometry(source.as_bytes(), POLICY).unwrap();
    assert!(report.curves.is_empty());
    assert!(read_exact_dxf_geometry(source.as_bytes(), POLICY).is_err());
    let labels = inspect_dxf_label_locators(source.as_bytes(), POLICY, 0, 64).unwrap();
    assert!(labels.rows.iter().filter(|r| r.kind == "ATTRIB").count() <= 1);
    assert!(
        labels
            .rows
            .iter()
            .all(|r| r.occurrence_path.iter().all(|s| s.array_cell.is_none()))
    );
}

#[test]
fn empty_array_definition_never_enumerates_huge_precision_risk_grid() {
    let source = drawing("", "70\n1000000000\n71\n1\n44\n0.00000000001\n");
    let labels = inspect_dxf_label_locators(source.as_bytes(), POLICY, 0, 64).unwrap();
    assert_eq!(labels.rows.len(), 1);
    assert_eq!(
        labels.rows[0].expansion_state,
        Some("definition_expansion_unavailable")
    );
}

#[test]
fn nested_world_rounding_cannot_publish_duplicate_array_cells_or_hide_healthy_sibling() {
    let inner = "0\nINSERT\n5\n14\n8\n0\n2\nLeaf\n10\n1\n20\n2\n30\n0\n70\n4\n71\n1\n44\n0.75\n";
    let vertical = LINE.replace("11\n3\n21\n2\n", "11\n1\n21\n6\n");
    let leaf = format!(
        "0\nBLOCK\n5\n40\n8\n0\n2\nLeaf\n10\n1\n20\n2\n30\n0\n{vertical}{LABEL}0\nENDBLK\n5\n41\n"
    );
    let source = drawing(inner, "")
        .replace("$INSUNITS\n70\n4\n", "$INSUNITS\n70\n6\n")
        .replace(
            "0\nENDBLK\n5\n13\n0\nENDSEC",
            &format!("0\nENDBLK\n5\n13\n{leaf}0\nENDSEC"),
        )
        .replace(
            "10\n10\n20\n20\n30\n0\n50\n90\n41\n-2\n42\n3\n43\n1\n",
            "10\n4503599627370496\n20\n0\n30\n0\n50\n0\n41\n1\n42\n1\n43\n1\n",
        )
        .replace(
            "0\nENDSEC\n0\nEOF\n",
            &format!("{}0\nENDSEC\n0\nEOF\n", LINE.replace("5\n11\n", "5\n99\n")),
        );
    let report = inspect_exact_dxf_geometry(source.as_bytes(), POLICY).unwrap();
    assert_eq!(report.curves.len(), 1);
    assert_eq!(
        report.source_records[report.curves[0].source_record - 1]
            .handle
            .as_deref(),
        Some("99")
    );
    let inner = report
        .source_records
        .iter()
        .find(|r| r.handle.as_deref() == Some("14"))
        .unwrap();
    assert!(inner.reason.as_deref().unwrap().contains("collapse"));
    let labels = inspect_dxf_label_locators(source.as_bytes(), POLICY, 0, 64).unwrap();
    assert!(!labels.rows.iter().any(|r| r.kind == "MTEXT"));
    assert_eq!(
        labels
            .rows
            .iter()
            .find(|r| r.source.handle.as_deref() == Some("14"))
            .unwrap()
            .expansion_state,
        Some("definition_expansion_unavailable")
    );
    assert!(inspect_dxf(&source).is_err());
}
