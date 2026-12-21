//! Original two-storey and courtyard plans, authored with ezdxf 1.4.5,
//! not with the importer under test. See fixtures/k1/provenance.txt.
use tomo_cad::{
    export_drawing_to_dxf, import_dxf_to_scene, inspect_dxf, CadError, CadImportOptions,
    CadSceneCurve, CadUnits, DxfExchangeDrawing,
};

const STOREYS: &str = include_str!("fixtures/k1/two-storey-openings.dxf");
const COURTYARD: &str = include_str!("fixtures/k1/courtyard.dxf");

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    a.into_iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

fn assert_line(lines: &[CadSceneCurve], layer: &str, rgb: [u8; 3], a: [f64; 3], b: [f64; 3]) {
    assert!(
        lines.iter().any(|line| {
            line.layer == layer
                && line.color == rgb
                && line.kind == "line"
                && line.points.len() == 2
                && near(line.points[0], a)
                && near(line.points[1], b)
        }),
        "missing {layer} {rgb:?} {a:?} → {b:?}; got {lines:?}"
    );
}

// Independently composed ezdxf insert matrices; expected coordinates in metres.
type ExpectedLine = (&'static str, [u8; 3], [f64; 3], [f64; 3]);
const STOREY_LINES: [ExpectedLine; 5] = [
    (
        "首层门",
        [0, 0, 255],
        [2., 1., 0.],
        [2.225, 0.6102885682970025, 0.],
    ),
    (
        "玻璃",
        [0, 255, 0],
        [2.346410161513775, 1.2, 0.],
        [4.424871130596428, 2.4, 0.],
    ),
    ("二层门", [255, 255, 0], [10., 1., 3.6], [10., 0.1, 3.6]),
    ("玻璃", [0, 255, 0], [9.8, 1., 3.6], [8.6, 1., 3.6]),
    ("轴网", [0, 255, 255], [0., 0., 0.], [10., 0., 0.]),
];

#[test]
fn nested_openings_match_independently_composed_world_points_on_both_floors() {
    let scene = import_dxf_to_scene(STOREYS, &Default::default()).unwrap();
    assert_eq!(
        scene.curves.len(),
        5,
        "two doors, two windows and a grid line"
    );
    for (layer, rgb, a, b) in STOREY_LINES {
        assert_line(&scene.curves, layer, rgb, a, b);
    }
    let label = scene
        .texts
        .iter()
        .find(|text| text.layer == "标注")
        .unwrap();
    assert_eq!(label.text, "大厅 1F");
    assert!(near(label.position, [1.6, 1.8, 0.]));
}

#[test]
fn layer_filter_counts_effective_instances_not_layer_zero_records() {
    for (name, expected) in [("玻璃", 2), ("二层门", 1), ("轴网", 1)] {
        let options = CadImportOptions {
            include_layers: Some(vec![name.to_string()]),
            ..Default::default()
        };
        let scene = import_dxf_to_scene(STOREYS, &options).unwrap();
        assert!(scene.texts.is_empty());
        assert_eq!(scene.curves.len(), expected);
        assert!(scene.curves.iter().all(|c| c.layer == name));
    }
}

#[test]
fn editing_then_writing_preserves_geometry_units_blocks_and_other_layer_properties() {
    for source in [STOREYS, COURTYARD] {
        let before = inspect_dxf(source).unwrap();
        let scene_before = import_dxf_to_scene(source, &Default::default()).unwrap();
        assert_eq!(before.units, CadUnits::Millimeters);
        let mut drawing = DxfExchangeDrawing::parse(source).unwrap();
        drawing.set_layer_state("轴网", true, false, false).unwrap();
        let exported = export_drawing_to_dxf(&drawing).unwrap();
        let after = inspect_dxf(&exported).unwrap();
        assert_eq!(after.units, before.units);
        assert_eq!(after.entities, before.entities);
        assert_eq!(after.blocks, before.blocks);
        assert_eq!(after.layers.len(), before.layers.len());
        for orig in before.layers {
            let written = after.layers.iter().find(|l| l.name == orig.name).unwrap();
            let mut expected = orig;
            if expected.name == "轴网" {
                assert!(expected.locked);
                expected.locked = false;
            }
            assert_eq!(*written, expected);
        }
        let scene_after = import_dxf_to_scene(&exported, &Default::default()).unwrap();
        assert_eq!(scene_before.curves, scene_after.curves);
        assert_eq!(scene_before.texts, scene_after.texts);
    }
}

#[test]
fn late_broken_reference_cannot_publish_a_partial_floor_plan() {
    // Corrupt only the second (upper-floor) occurrence; all earlier geometry is valid.
    let split = STOREYS.lines().collect::<Vec<_>>();
    let mut groups: Vec<(&str, &str)> = split.chunks_exact(2).map(|p| (p[0], p[1])).collect();
    let mut matches: Vec<_> = groups
        .iter_mut()
        .filter(|(code, value)| code.trim() == "2" && *value == "OPENINGS")
        .collect();
    let last = matches
        .pop()
        .expect("fixture must contain the upper floor INSERT");
    last.1 = "MISSING-UPPER-FLOOR";
    let invalid: String = groups
        .into_iter()
        .map(|(code, value)| format!("{code}\n{value}\n"))
        .collect();
    let err = import_dxf_to_scene(&invalid, &Default::default()).unwrap_err();
    assert!(matches!(err, CadError::InvalidDxf(reason) if reason.contains("MISSING-UPPER-FLOOR")));
}

#[test]
fn invalid_supplied_numeric_field_never_defaults_to_a_valid_point() {
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n5\n21\n0\n0\nLINE\n8\n0\n10\nnot-a-coordinate\n20\n0\n11\n2\n21\n3\n0\nENDSEC\n0\nEOF\n";
    assert!(matches!(
        import_dxf_to_scene(dxf, &Default::default()),
        Err(CadError::InvalidDxf(_))
    ));
}

#[test]
fn courtyard_exact_reader_preserves_both_signed_bulges_and_analytic_conics() {
    use tomo_cad::{
        exact_curves::ExactDxfUnitPolicy, exact_dxf_profile::inspect_exact_dxf_geometry,
    };
    use tomo_nurbs::brep::v2::Curve3D;
    let report =
        inspect_exact_dxf_geometry(COURTYARD.as_bytes(), ExactDxfUnitPolicy::RequireInsunits)
            .unwrap();
    let source = report
        .source_records
        .iter()
        .find(|record| record.kind == "LWPOLYLINE")
        .unwrap();
    assert_eq!(source.accepted_segments, 5, "{source:?}");
    assert_eq!(source.layer, "庭院");
    let arcs: Vec<_> = report
        .curves
        .iter()
        .filter(|curve| curve.source_record == source.ordinal)
        .filter_map(|curve| match &curve.curve {
            Curve3D::Arc { frame, radius, .. } => {
                Some((frame.normal.z, *radius, curve.domain.max - curve.domain.min))
            }
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 2);
    // Quarter-circle between (3,0) and (4,1); negative bulge on a four-metre chord.
    for (got, expected) in arcs.iter().zip([
        (1.0, 1.0, std::f64::consts::FRAC_PI_2),
        (-1.0, 4.25, 4.0 * 0.25_f64.atan()),
    ]) {
        assert!(
            near([got.0, got.1, got.2], [expected.0, expected.1, expected.2]),
            "{got:?}"
        );
    }
    assert!(report
        .curves
        .iter()
        .any(|g| matches!(&g.curve,Curve3D::Circle{radius,..} if (*radius - 0.3).abs() < 1e-10)));
    assert!(report.curves.iter().any(|g| matches!(&g.curve,Curve3D::Ellipse{radius_x,radius_y,..} if (*radius_x - 1.).abs() < 1e-10 && (*radius_y - 0.5).abs() < 1e-10)));
    // This reader represents geometry, not text. The independent layout retains the entry annotation.
    assert!(report
        .source_records
        .iter()
        .any(|record| record.kind == "TEXT" && record.accepted_segments == 0));
}

#[test]
fn exact_reader_matches_independent_mirrored_world_lines_per_occurrence() {
    use tomo_cad::{
        exact_curves::ExactDxfUnitPolicy, exact_dxf_profile::inspect_exact_dxf_geometry,
    };
    use tomo_nurbs::brep::v2::Curve3D;
    let report =
        inspect_exact_dxf_geometry(STOREYS.as_bytes(), ExactDxfUnitPolicy::RequireInsunits)
            .unwrap();
    assert_eq!(
        report
            .source_records
            .iter()
            .filter(|r| r.kind == "INSERT" && r.disposition == "expanded")
            .count(),
        6,
        "{:?}",
        report.source_records
    );
    assert_eq!(report.curves.len(), 5);
    for (layer, _, a, b) in STOREY_LINES {
        assert!(report.curves.iter().any(|g| {
            let r=&report.source_records[g.source_record-1];
            r.layer==layer && r.kind=="LINE" && r.disposition=="accepted" && matches!(&g.curve,Curve3D::Line{start,end} if near([start.x,start.y,start.z],a)&&near([end.x,end.y,end.z],b))
        }), "exact line absent on {layer}: {a:?} -> {b:?}");
    }
}
