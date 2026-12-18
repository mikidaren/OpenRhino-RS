use super::super::{
    migrate::migrate_solid,
    step_io::{read_step, write_step, StepSchema},
};
use super::*;
use crate::brep::{BrepFace, BrepSolid};
use crate::{ControlPoint, NurbsSurface};
fn sheet_with_holes(flipped: bool, extra_hole: bool) -> BrepBodyV2 {
    let points = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64 + 2. * j as f64,
                        3. * j as f64,
                        0.5 + 4. * j as f64,
                    ),
                    1.25,
                )
            })
        })
        .collect();
    let s = NurbsSurface::new(
        2,
        2,
        vec![2., 2., 2., 6., 6., 6.],
        vec![-3., -3., -3., 5., 5., 5.],
        3,
        3,
        points,
    )
    .unwrap();
    let mut uv = vec![
        vec![[2., -3.], [6., -3.], [6., 5.], [2., 5.]],
        vec![[3., -1.], [3., 2.], [5., 3.], [4., -1.]],
    ];
    if extra_hole {
        uv.push(vec![[5., 3.5], [5., 4.5], [5.5, 4.5], [5.5, 3.5]]);
    }
    let f = BrepFace::from_uv_loops(s, uv, flipped).unwrap();
    let old = BrepSolid {
        name: "skew plate with cutout".into(),
        faces: vec![f],
        closed: false,
    };
    migrate_solid(BodyId("skew plate".into()), &old)
        .unwrap()
        .body
}

fn sheet(flipped: bool) -> BrepBodyV2 {
    sheet_with_holes(flipped, false)
}
fn proof(b: &BrepBodyV2, area: f64, center: [f64; 3]) {
    let r = affine_sheet_bounds(b, 1e-9, 1e-6, 1e-6).unwrap();
    let r0 = spline_area_bounds(b, 1e-9, 1e-6).unwrap();
    assert!(r.area.lower <= area && area <= r.area.upper && r0.lower <= area && area <= r0.upper);
    assert!(r.area.upper - r.area.lower <= 1e-6 && r0.upper - r0.lower <= 1e-6);
    for (k, q) in center.into_iter().enumerate() {
        assert!(r.centroid_lower[k] <= q && q <= r.centroid_upper[k]);
        assert!(r.centroid_upper[k] - r.centroid_lower[k] <= 1e-6);
    }
    assert!(volume_centroid(b, 1e-9).is_err());
}

#[test]
fn affine_sheet_moments_certify_area_centroid_on_skew_support_and_both_senses() {
    let c = [985. / 162., 325. / 108., 731. / 162.];
    for flipped in [false, true] {
        let b = sheet(flipped);
        proof(&b, 67.5, c);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, schema).unwrap();
            assert!(s.contains("RATIONAL_B_SPLINE_SURFACE("));
            let p = read_step(&s).unwrap();
            assert_eq!(p, b);
            proof(&p, 67.5, c);
        }
        let mut p = b;
        p.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(10., 20., 30.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        })
        .unwrap();
        proof(&p, 67.5, [10. + c[2], 20. + c[0], 30. + c[1]]);
    }
}

#[test]
fn affine_sheet_moments_isolate_world_centroid_precision_from_local_area() {
    let mut double = sheet_with_holes(false, true);
    let local = [955. / 159., 629. / 212., 1417. / 318.];
    proof(&double, 66.25, local);
    double.faces[0].inner_loops.reverse();
    proof(&double, 66.25, local);
    let raw = include_str!("fixtures/affine_quad_cutout_mm.stp");
    let mut b = read_step(raw).unwrap();
    proof(&b, 40.5, [110. / 27., 325. / 108., 0.5]);
    assert!(matches!(
        affine_sheet_bounds(&b, 1e-9, 1e-18, 1e-18),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "affine_sheet",
            ..
        })
    ));
    let mut near = b.clone();
    let snapped = near
        .coedges
        .iter_mut()
        .find_map(|c| match &mut c.pcurve {
            PCurve2D::Line { start, end, .. } if *start == [3., -1.] && *end == [3., 2.] => {
                Some(end)
            }
            _ => None,
        })
        .unwrap();
    snapped[0] += 2f64.powi(-34);
    super::super::validate::validate(&near, 1e-9).unwrap();
    assert!(matches!(affine_sheet_bounds(&near,1e-9,1e-6,1e-6),
        Err(BrepV2Error::UnsupportedGeometry{operation:"affine_sheet",reason}) if reason.contains("not exactly closed")));
    assert!(matches!(spline_area_bounds(&near,1e-9,1e-6),
        Err(BrepV2Error::UnsupportedGeometry{operation:"affine_sheet",reason}) if reason.contains("not exactly closed")));
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(2f64.powi(55), 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    let a = spline_area_bounds(&b, 1e-9, 1e-6).unwrap();
    assert!(a.lower <= 40.5 && 40.5 <= a.upper);
    assert!(matches!(
        affine_sheet_bounds(&b, 1e-9, 1e-6, 1e-6),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "affine_sheet",
            ..
        })
    ));
}
