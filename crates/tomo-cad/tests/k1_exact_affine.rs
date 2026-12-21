use tomo_cad::exact_curves::ExactDxfUnitPolicy::RequireInsunits;
use tomo_cad::exact_dxf_profile::{inspect_exact_dxf_geometry, read_exact_dxf_geometry};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;

const PLACED: &str = concat!(
    "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n",
    "0\nSECTION\n2\nBLOCKS\n",
    "0\nBLOCK\n2\nleaf\n10\n1\n20\n2\n30\n0\n",
    "0\nCIRCLE\n10\n1\n20\n2\n30\n0\n40\n2\n",
    "0\nARC\n10\n1\n20\n2\n30\n0\n40\n2\n50\n0\n51\n90\n",
    "0\nLINE\n10\n1\n20\n2\n11\n4\n21\n3\n",
    "0\nENDBLK\n",
    "0\nBLOCK\n2\nparent\n10\n-1\n20\n2\n30\n0\n",
    "0\nINSERT\n2\nleaf\n10\n3\n20\n7\n41\n1.5\n42\n2\n50\n40\n",
    "0\nENDBLK\n0\nENDSEC\n",
    "0\nSECTION\n2\nENTITIES\n",
    "0\nINSERT\n2\nparent\n10\n10\n20\n20\n30\n5\n41\n-2\n42\n3\n50\n30\n",
    "0\nENDSEC\n0\nEOF\n"
);

fn near(actual: Vec3, expected: Vec3) {
    assert!(
        actual.distance(expected) < 1e-10,
        "actual {actual:?}, expected {expected:?}"
    );
}
fn rotate(x: f64, y: f64, degrees: f64) -> (f64, f64) {
    let theta = degrees.to_radians();
    (
        theta.cos() * x - theta.sin() * y,
        theta.sin() * x + theta.cos() * y,
    )
}
fn reference(x: f64, y: f64) -> Vec3 {
    let (u, v) = rotate(1.5 * (x - 1.), 2. * (y - 2.), 40.);
    let (u, v) = rotate(-2. * (u + 3. + 1.), 3. * (v + 7. - 2.), 30.);
    Vec3::new(u + 10., v + 20., 5.)
}

#[test]
fn nested_mirror_rotation_nonuniform_scale_place_line_and_rational_conics() {
    let report = read_exact_dxf_geometry(PLACED.as_bytes(), RequireInsunits).unwrap();
    assert_eq!(report.curves.len(), 3);
    assert_eq!(report.source_records[4].occurrence_path, [1, 2]);
    let Curve3D::NurbsCurve { ref curve } = report.curves[0].curve else {
        panic!("affine circle must remain an exact rational conic");
    };
    assert!(curve.closed);
    assert_eq!(curve.degree, 2);
    assert_eq!(curve.domain(), (0., 4.));
    for index in 0..=8 {
        let t = index as f64 * 0.5;
        let angle = t * std::f64::consts::FRAC_PI_2;
        near(
            curve.evaluate(t),
            reference(1. + 2. * angle.cos(), 2. + 2. * angle.sin()),
        );
    }
    let Curve3D::NurbsCurve { ref curve } = report.curves[1].curve else {
        panic!("the affine trim must stay rational");
    };
    assert!(!curve.closed);
    assert_eq!(curve.domain(), (0., 1.));
    near(curve.evaluate(0.), reference(3., 2.));
    near(
        curve.evaluate(0.5),
        reference(1. + 2f64.sqrt(), 2. + 2f64.sqrt()),
    );
    near(curve.evaluate(1.), reference(1., 4.));
    let Curve3D::Line { start, end } = report.curves[2].curve else {
        panic!("affine line must remain a line");
    };
    near(start, reference(1., 2.));
    near(end, reference(4., 3.));
}

#[test]
fn singular_insert_returns_diagnostic_and_no_partial_profile() {
    let data = PLACED.replace("41\n-2\n42\n3", "41\n0\n42\n3");
    let audit = inspect_exact_dxf_geometry(data.as_bytes(), RequireInsunits).unwrap();
    assert!(!audit.complete);
    assert!(audit.curves.is_empty());
    assert!(
        audit.source_records[0]
            .reason
            .as_ref()
            .unwrap()
            .contains("singular")
    );
    assert!(read_exact_dxf_geometry(data.as_bytes(), RequireInsunits).is_err());
}

#[test]
fn negative_ocs_z_changes_insertion_and_axes_not_just_the_normal() {
    let data = PLACED.replace(
        "41\n-2\n42\n3\n50\n30",
        "41\n-2\n42\n3\n50\n30\n210\n0\n220\n0\n230\n-1",
    );
    let report = read_exact_dxf_geometry(data.as_bytes(), RequireInsunits).unwrap();
    let Curve3D::Line { start, end } = report.curves[2].curve else {
        panic!("missing affine line");
    };
    let ocs = |p: Vec3| Vec3::new(-p.x, p.y, -p.z);
    near(start, ocs(reference(1., 2.)));
    near(end, ocs(reference(4., 3.)));
}

#[test]
fn escaped_chinese_layer_is_resolved_through_nested_block_layer_zero() {
    let data = PLACED.replace(
        "0\nSECTION\n2\nBLOCKS",
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\n墙体\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS",
    ).replace(
        "0\nINSERT\n2\nparent\n10",
        "0\nINSERT\n2\nparent\n8\n\\U+5899\\U+4F53\n10",
    );
    let report = read_exact_dxf_geometry(data.as_bytes(), RequireInsunits).unwrap();
    assert_eq!(report.curves.len(), 3);
    assert!(
        report
            .source_records
            .iter()
            .all(|record| record.layer == "墙体")
    );
}

#[test]
fn exact_insert_subtracts_large_definition_base_before_nonuniform_scale() {
    let drawing = concat!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n",
        "0\nSECTION\n2\nBLOCKS\n",
        "0\nBLOCK\n2\nfar\n10\n1000000000000000\n20\n0\n",
        "0\nLINE\n10\n1000000000000000\n20\n0\n11\n1000000000000001\n21\n0\n",
        "0\nENDBLK\n0\nENDSEC\n",
        "0\nSECTION\n2\nENTITIES\n",
        "0\nINSERT\n2\nfar\n10\n0\n20\n0\n41\n0.1\n",
        "0\nENDSEC\n0\nEOF\n"
    );
    let report = read_exact_dxf_geometry(drawing.as_bytes(), RequireInsunits).unwrap();
    let Curve3D::Line { start, end } = report.curves[0].curve else {
        panic!("missing translated exact line");
    };
    assert_eq!(start, Vec3::zero());
    assert_eq!(end, Vec3::new(0.1, 0., 0.));
}

#[test]
fn cached_external_block_is_not_accepted_as_local_exact_geometry() {
    for marker in ["70\n4\n", "1\nunavailable-reference.dwg\n"] {
        let drawing = PLACED.replace("2\nleaf\n10\n1", &format!("2\nleaf\n{marker}10\n1"));
        let audit = inspect_exact_dxf_geometry(drawing.as_bytes(), RequireInsunits).unwrap();
        assert!(!audit.complete && audit.curves.is_empty());
        assert!(audit.source_records.iter().any(|r| {
            r.reason
                .as_deref()
                .is_some_and(|why| why.contains("external or dependent"))
        }));
        assert!(read_exact_dxf_geometry(drawing.as_bytes(), RequireInsunits).is_err());
    }
}

#[test]
fn individually_invertible_placements_can_form_uncertifiable_nested_shear() {
    let drawing = PLACED
        .replace("41\n1.5\n42\n2\n50\n40", "41\n1000000\n42\n1\n50\n45")
        .replace("41\n-2\n42\n3\n50\n30", "41\n500000\n42\n0.000001\n50\n0");
    let audit = inspect_exact_dxf_geometry(drawing.as_bytes(), RequireInsunits).unwrap();
    assert_eq!(audit.source_records[0].disposition, "expanded");
    assert!(
        audit.source_records[1]
            .reason
            .as_deref()
            .unwrap()
            .contains("ill-conditioned")
    );
    assert!(!audit.complete && audit.curves.is_empty());
}

#[test]
fn translated_geometry_below_coordinate_resolution_is_omitted() {
    let drawing = PLACED.replace("2\nparent\n10\n10\n20\n20", "2\nparent\n10\n1e20\n20\n20");
    let audit = inspect_exact_dxf_geometry(drawing.as_bytes(), RequireInsunits).unwrap();
    assert!(!audit.complete && audit.curves.is_empty());
    assert!(audit.source_records.iter().any(|r| {
        r.reason
            .as_deref()
            .is_some_and(|why| why.contains("drawing scale"))
    }));
    assert!(read_exact_dxf_geometry(drawing.as_bytes(), RequireInsunits).is_err());
}
