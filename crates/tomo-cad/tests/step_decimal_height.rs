//! The original native authored stations are identical after STEP cold read.
//! A represented 1 ULP difference in the top-minus-bottom height at grade
//! changes is not a gap, self-intersection, or geometric degeneracy.
use tomo_cad::native_building_linear::{
    build_linear_building, LinearBuildingPath, LinearBuildingRecipe,
};
use tomo_nurbs::brep::v2::{measure::measure, step_io::{read_step, write_step, StepSchema}};

#[test]
fn continuous_decimal_sloped_railing_roundtrips_exact_native_charts() {
    let railing = build_linear_building(&LinearBuildingRecipe {
        id: "decimal-railing".into(),
        path: LinearBuildingPath::Polyline { points: vec![
            [35.15, 0.23, 0.125], [38.15, 0.23, 1.32], [38.15, 2.23, 1.32],
        ] },
        thickness: 0.065,
        height: 1.1,
    }).unwrap();
    let expected = measure(&railing).unwrap();
    assert!((expected.volume - 0.3575).abs() < 1e-9);
    let text = write_step(&railing, StepSchema::Ap242).unwrap();
    let restored = read_step(&text).unwrap();
    assert_eq!(restored, railing);
    assert_eq!(measure(&restored).unwrap(), expected);
    assert_eq!(write_step(&restored,StepSchema::Ap242).unwrap(),text);
}
