use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    edit::cap_all_planar_openings,
    session::KernelSessionV2,
};
use serde_json::json;
const T: f64 = 1e-9;

fn capped_cubic_with_profile(delta: Vec3, asym: bool, degree: usize) -> BrepBodyV2 {
    let mut s = KernelSessionV2::new("cubic-cap-mass").unwrap();
    let mut controls = [
        [2., 0., 0., 1.],
        [2., 0.5, 0., 1.],
        [0.5, 1.5, 0., 1.],
        [0., 1.5, 0., 1.],
        [-0.5, 1.5, 0., 1.],
        [-2., 0.5, 0., 1.],
        [-2., 0., 0., 1.],
        [-2., -0.5, 0., 1.],
        [-0.5, -1.5, 0., 1.],
        [0., -1.5, 0., 1.],
        [0.5, -1.5, 0., 1.],
        [2., -0.5, 0., 1.],
        [2., 0., 0., 1.],
    ];
    if asym {
        controls[1][1] = 0.75;
        controls[2][0] = 0.75;
    }
    // Exact polynomial degree elevation in real arithmetic; the degree
    // 9 and 32 fixtures take the same native source path as cubic curves.
    let mut elevated = Vec::<[f64; 4]>::new();
    for k in 0..4 {
        let mut points = controls[3 * k..=3 * k + 3].to_vec();
        while points.len() < degree + 1 {
            let n = points.len();
            let mut next = vec![points[0]];
            for j in 1..n {
                let a = j as f64 / n as f64;
                next.push(std::array::from_fn(|i| {
                    if i == 3 {
                        1.
                    } else {
                        a * points[j - 1][i] + (1. - a) * points[j][i]
                    }
                }));
            }
            next.push(points[n - 1]);
            points = next;
        }
        elevated.extend(points.into_iter().skip(usize::from(k != 0)));
    }
    let mut knots = vec![0.; degree + 1];
    for k in 1..4 {
        knots.extend(std::iter::repeat(k as f64).take(degree));
    }
    knots.extend(std::iter::repeat(4.).take(degree + 1));
    s.execute(
        serde_json::from_value::<KernelCommandV2>(json!({
            "type":"nurbs_curve","id":"profile","degree":degree,
            "knots":knots,"controls":elevated,"closed":true
        }))
        .unwrap(),
    )
    .unwrap();
    s.execute(serde_json::from_value::<KernelCommandV2>(json!({
        "type":"extrude_sources_batch","world_displacement":delta,"layer":null,
        "sources":[{"source":{"kind":"curve","id":"profile"},"entity_id":"wall","object_id":null}]
    })).unwrap()).unwrap();
    let wall = s.body(&EntityIdV2("wall".into())).unwrap();
    let cap = cap_all_planar_openings(wall, "mass-cap", T).unwrap().body;
    assert!(cap
        .edges
        .iter()
        .any(|e| matches!(&e.curve,Curve3D::NurbsCurve{curve} if curve.degree==degree)));
    cap
}

#[test]
fn actual_native_capped_cubic_volume_centroid_area_and_bounds() {
    for (delta, reference_area) in [
        (Vec3::new(0., 0., 2.), 36.69363043546268),
        (Vec3::new(0.5, 0.25, 2.), 37.03338104661254),
    ] {
        let body = capped_cubic_with_profile(delta, false, 3);
        let m = measure(&body).unwrap();
        // Exact Green profile area 159/20 × signed normal height 2.
        assert!((m.volume - 15.9).abs() < 1e-10);
        assert!(m.centroid.distance(delta * 0.5) < 1e-10);
        // Independent high-precision polynomial speed quadrature is an
        // oracle inside the rigorous Bezier length enclosure, not the
        // production mass algorithm.
        let a = spline_area_bounds(&body, T, 1e-6).unwrap();
        assert!(a.lower <= reference_area && reference_area <= a.upper);
        assert!(a.upper - a.lower <= 1e-6);
        assert!(a.lower <= m.area && m.area <= a.upper);
        let result = spline_bounds(&body, T, 1e-8).unwrap();
        let expected_lo = [-2., -1.5, 0.];
        let expected_hi = [2. + delta.x, 1.5 + delta.y, delta.z];
        for k in 0..3 {
            assert!(result.min_lo[k] <= expected_lo[k] && expected_lo[k] <= result.min_hi[k]);
            assert!(result.max_lo[k] <= expected_hi[k] && expected_hi[k] <= result.max_hi[k]);
        }
        let mut live = KernelSessionV2::new("cubic-cap-saved").unwrap();
        live.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&body).unwrap(),
        })
        .unwrap();
        let file = live.export_checkpoint_json().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("cubic-cap-cold", &file).unwrap();
        assert_eq!(body, *cold.body(&EntityIdV2(body.id.0.clone())).unwrap());
        assert_eq!(
            measure(cold.body(&EntityIdV2(body.id.0.clone())).unwrap()).unwrap(),
            m
        );
    }
}

#[test]
fn actual_asymmetric_cubic_first_moment_does_not_assume_symmetry() {
    let body = capped_cubic_with_profile(Vec3::new(0., 0., 2.), true, 3);
    let m = measure(&body).unwrap();
    // Independent exact rational power-basis Green integration of the four
    // authored cubic segments (the first quadrant alone has changed).
    assert!((m.volume - 2613. / 160.).abs() < 1e-10);
    assert!(
        m.centroid
            .distance(Vec3::new(4751. / 146328., 171. / 6968., 1.))
            < 1e-10
    );
}

#[test]
fn native_degree_elevation_keeps_cubic_solid_measurable_up_to_authoring_budget() {
    for degree in [9, 32] {
        let body = capped_cubic_with_profile(Vec3::new(0., 0., 2.), false, degree);
        let m = measure(&body).unwrap();
        assert!((m.volume - 15.9).abs() < 1e-10);
        assert!(m.centroid.distance(Vec3::new(0., 0., 1.)) < 1e-10);
        let area = spline_area_bounds(&body, T, 1e-6).unwrap();
        assert!(area.lower <= 36.69363043546268 && 36.69363043546268 <= area.upper);
    }
}
