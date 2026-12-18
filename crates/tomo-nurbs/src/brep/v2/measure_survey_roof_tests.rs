use super::*;
use crate::brep::v2::step_io::read_step;

#[test]
fn survey_roof_encloses_signed_permutation_and_oblique_world_extrema() {
    let mut body = read_step(include_str!("fixtures/unequal-rational-roof-214.stp")).unwrap();
    let q = 2f64.powi(30);
    for (axes, world_min, world_max, budget) in [
        (
            [
                Vec3::new(0., 1., 0.),
                Vec3::new(0., 0., -1.),
                Vec3::new(-1., 0., 0.),
            ],
            [q - 3.25, -q, q - 4.],
            [q, -q + 6., q],
            1e-6,
        ),
        (
            [
                Vec3::new(0.8, 0., -0.6),
                Vec3::new(0., 1., 0.),
                Vec3::new(0.6, 0., 0.8),
            ],
            [q, -q, q - 3.6],
            [q + 6.6, -q + 4., q + 2.4],
            1e-4,
        ),
    ] {
        body.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(q, -q, q),
            x_axis: axes[0],
            y_axis: axes[1],
            normal: axes[2],
        })
        .unwrap();
        let k = spline_bounds(&body, 1e-8, budget).unwrap();
        for i in 0..3 {
            assert!(k.min_lo[i] <= world_min[i] && world_min[i] <= k.min_hi[i]);
            assert!(k.max_lo[i] <= world_max[i] && world_max[i] <= k.max_hi[i]);
            assert!(k.min_hi[i] - k.min_lo[i] <= budget && k.max_hi[i] - k.max_lo[i] <= budget);
        }
        if budget == 1e-6 {
            assert!(spline_bounds_in_frame(&body, body.placement.frame(), budget).is_err());
        } else {
            assert!(5. * (k.max_lo[0] - q) <= 33. && 33. <= 5. * (k.max_hi[0] - q));
            assert!(5. * (k.min_lo[2] - q) <= -18. && -18. <= 5. * (k.min_hi[2] - q));
            assert!(5. * (k.max_lo[2] - q) <= 12. && 12. <= 5. * (k.max_hi[2] - q));
            let nearest = q + 6.6;
            let (a, z) = if 5. * (nearest - q) < 33. {
                (nearest, nearest.next_up())
            } else {
                (nearest.next_down(), nearest)
            };
            assert!(5. * (a - q) < 33. && 33. < 5. * (z - q));
            assert!(z - a > 1e-9);
            let local_frame = Plane {
                origin: Vec3::new(0., 0., 0.),
                ..body.placement.frame()
            };
            spline_bounds_in_frame(&body, local_frame, 0.5e-9).unwrap();
            assert!(matches!(
                spline_bounds(&body, 1e-8, 1e-9),
                Err(BrepV2Error::UnsupportedGeometry { operation: "spline_bounds", reason })
                    if reason == "world extrema not representable within requested precision"
            ));
        }
    }
}

#[test]
fn survey_roof_rounds_ties_outward_without_spurious_width() {
    let q = 1.5 * 2f64.powi(30);
    let ulp = q.next_up() - q;
    assert_eq!(translated_extremum(0., 0., q, ulp).unwrap(), (q, q));
    assert_eq!(
        translated_extremum(ulp / 2., ulp / 2., q, ulp).unwrap(),
        (q, q.next_up())
    );
    assert_eq!(
        translated_extremum(-ulp / 2., -ulp / 2., q, ulp).unwrap(),
        (q.next_down(), q)
    );
    assert!(translated_extremum(ulp / 2., ulp / 2., q, ulp / 2.).is_err());
    assert!(translated_extremum(-2f64.powi(-54), 1., 0., 1.).is_err());
    assert!(translated_extremum(2f64.powi(-54), 1., 0., 1.).is_ok());
    assert!(translated_extremum(1e292, 1e292, f64::MAX, 1e293).is_err());
}
// Append to measure_survey_roof_tests.rs (which already imports super::* and read_step).
#[test]
fn survey_roof_does_not_retry_a_tolerance_accepted_planar_uv_gap() {
    const TOL: f64 = 1e-8;
    const BUDGET: f64 = 1e-6;
    let mut body = read_step(include_str!("fixtures/unequal-rational-roof-214.stp")).unwrap();
    let q = 2f64.powi(30);
    let origin = Vec3::new(q, -q, q);
    body.placement = RigidPlacement::try_from(Plane {
        origin,
        x_axis: Vec3::new(0., 1., 0.),
        y_axis: Vec3::new(0., 0., -1.),
        normal: Vec3::new(-1., 0., 0.),
    })
    .unwrap();
    let pose = body.placement.frame();

    assert!(closed_survey_roof(&body, TOL));
    let Err(BrepV2Error::UnsupportedGeometry {
        operation: "spline_bounds",
        reason: direct_reason,
    }) = spline_bounds_in_frame(&body, pose, BUDGET)
    else {
        panic!("fixture must require the survey retry at this pose and budget");
    };
    assert!(matches!(
        direct_reason.as_str(),
        "extremum enclosure did not reach requested precision"
            | "world extrema not representable within requested precision"
    ));
    assert!(spline_bounds(&body, TOL, BUDGET).is_ok());

    // AP214 face #107, loop #105: c4 (#104) ends at the same UV corner
    // that c1 (#101) starts at. Change only c4's final authored UV.
    let c1 = body.coedges.iter().find(|c| c.id.0 == "c1").unwrap();
    assert!(matches!(&c1.pcurve, PCurve2D::Line { start, .. } if *start == [0., 0.]));
    let c4 = body.coedges.iter_mut().find(|c| c.id.0 == "c4").unwrap();
    let PCurve2D::Line { end, .. } = &mut c4.pcurve else {
        panic!("bottom trim c4 must be linear");
    };
    assert_eq!(*end, [0., 0.]);
    end[0] = -2f64.powi(-33);

    crate::brep::v2::validate::validate(&body, TOL).unwrap();
    assert!(matches!(
        crate::brep::v2::validate::validate(&body, 1e-11),
        Err(BrepV2Error::InvalidGeometry { .. })
    ));
    assert!(!closed_survey_roof(&body, TOL));
    assert!(matches!(
        spline_bounds(&body, TOL, BUDGET),
        Err(BrepV2Error::UnsupportedGeometry { operation: "spline_bounds", reason })
            if reason == direct_reason
    ));
}
