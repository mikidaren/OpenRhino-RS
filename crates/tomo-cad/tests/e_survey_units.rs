use tomo_cad::exact_curves::{ExactDxfUnitPolicy, read_exact_dxf_document};
use tomo_cad::model::CadUnits;
use tomo_nurbs::brep::v2::Curve3D;

fn drawing(code: i32) -> String {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{code}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n10\n0\n20\n0\n30\n0\n40\n3937\n0\nENDSEC\n0\nEOF\n"
    )
}

#[test]
fn distinguishes_legacy_survey_and_international_feet_in_native_circle() {
    for (code, meters) in [(21, 1200.0), (2, 1199.9976)] {
        let doc = read_exact_dxf_document(&drawing(code), ExactDxfUnitPolicy::default()).unwrap();
        assert_eq!(doc.source_insunits, Some(code));
        assert_eq!(doc.resolved_units.to_insunits(), code);
        let Curve3D::Circle { radius, .. } = &doc.curves[0].geometry.curve else {
            panic!("lost native circle identity");
        };
        assert!((*radius - meters).abs() < 1e-10);
    }
}

#[test]
fn no_unit_guess_or_silent_foot_substitution() {
    assert!(
        read_exact_dxf_document(&drawing(21), ExactDxfUnitPolicy::Explicit(CadUnits::Feet))
            .is_err()
    );
    for code in [0, 25] {
        assert!(read_exact_dxf_document(&drawing(code), ExactDxfUnitPolicy::default()).is_err());
    }
}
