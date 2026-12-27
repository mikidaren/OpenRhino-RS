//! Native surface witnesses. Rays and silhouettes use authored faces in metres.
use super::*;
use crate::brep::v2::{
    primitives::{create_cone, create_cylinder, create_sphere},
    BodyId, RigidPlacement,
};
const I: DrawingTransform = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
fn at_origin() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn mid_line_bounds(mut ev: Vec<f64>) -> Vec<f64> {
    ev.retain(|x| *x > 0. && *x < 1.);
    ev.sort_by(f64::total_cmp);
    ev.dedup_by(|a, b| (*a - *b).abs() < 1e-8);
    ev
}
#[test]
fn translated_scaled_sphere_hides_behind_its_actual_elliptical_contour() {
    let body = create_sphere(BodyId("dome".into()), at_origin(), 2.).unwrap();
    let mut m = I;
    m[0][0] = 2.;
    m[0][3] = 10.;
    let mask = CurvedFace::new(&body, &body.faces[0], m, DrawingCamera::top(), None).unwrap();
    assert!(mask.occludes(Vec3::new(10., 0., -4.)));
    assert!(!mask.occludes(Vec3::new(10., 0., 3.)));
    assert!(!mask.occludes(Vec3::new(14.1, 0., -4.)));
    let mut ev = vec![];
    mask.events(Vec3::new(5., 0., -4.), Vec3::new(15., 0., -4.), &mut ev);
    let ts = mid_line_bounds(ev);
    assert!(ts.iter().any(|t| (t - 0.1).abs() < 1e-9));
    assert!(ts.iter().any(|t| (t - 0.9).abs() < 1e-9));
    let pts = mask.contours().into_iter().flatten().collect::<Vec<_>>();
    assert!(pts.len() > 12);
    for p in pts {
        assert!((((p.x - 10.) / 4.).powi(2) + (p.y / 2.).powi(2) - 1.).abs() < 1e-7);
    }
}
#[test]
fn perspective_dome_outline_is_shifted_toward_the_eye() {
    let b = create_sphere(BodyId("globe".into()), at_origin(), 2.).unwrap();
    let camera = DrawingCamera {
        focal_distance: Some(10.),
        ..DrawingCamera::top()
    };
    let m = CurvedFace::new(&b, &b.faces[0], I, camera, None).unwrap();
    let pts = m.contours().into_iter().flatten().collect::<Vec<_>>();
    assert!(pts.len() > 16);
    for p in pts {
        assert!((p.z - 0.4).abs() < 1e-7);
        assert!((p.length() - 2.).abs() < 1e-7);
    }
}
#[test]
fn cylinder_gives_two_true_generator_lines_and_real_section() {
    let b = create_cylinder(BodyId("column".into()), at_origin(), 1., 3.).unwrap();
    let section = Some(Plane {
        origin: Vec3::new(0., 0., 1.2),
        ..Plane::xy()
    });
    let m = CurvedFace::new(&b, &b.faces[0], I, DrawingCamera::front(), section).unwrap();
    assert!(m.occludes(Vec3::new(0., 2., 1.)));
    assert!(!m.occludes(Vec3::new(0., 2., 2.)));
    let pts = m.contours().into_iter().flatten().collect::<Vec<_>>();
    assert!(
        pts.iter().any(|x| (x.x - 1.).abs() < 1e-8) && pts.iter().any(|x| (x.x + 1.).abs() < 1e-8)
    );
    let cut = m.sections().into_iter().flatten().collect::<Vec<_>>();
    assert!(cut.len() > 12);
    for p in cut {
        assert!((p.z - 1.2).abs() < 1e-9);
        assert!((p.x.hypot(p.y) - 1.).abs() < 1e-8);
    }
}
#[test]
fn conical_sides_stop_at_the_apex_and_expand_toward_the_base() {
    let b = create_cone(BodyId("roof".into()), at_origin(), 2., 4.).unwrap();
    let m = CurvedFace::new(&b, &b.faces[0], I, DrawingCamera::front(), None).unwrap();
    assert!(m.occludes(Vec3::new(0.9, 3., 2.)));
    assert!(!m.occludes(Vec3::new(1.1, 3., 2.)));
    assert!(!m.occludes(Vec3::new(0., 3., 4.5)));
}
#[test]
fn native_torus_preserves_the_centre_hole_and_both_outline_radii() {
    use crate::brep::v2::primitives::create_torus;
    let b = create_torus(BodyId("atrium".into()), at_origin(), 3., 0.5).unwrap();
    let mask = CurvedFace::new(&b, &b.faces[0], I, DrawingCamera::top(), None).unwrap();
    assert!(!mask.occludes(Vec3::new(0., 0., -2.)));
    assert!(mask.occludes(Vec3::new(2.92, 0.27, -2.)));
    let pts = mask.contours().into_iter().flatten().collect::<Vec<_>>();
    assert!(pts.iter().any(|p| (p.x.hypot(p.y) - 2.5).abs() < 1e-7));
    assert!(pts.iter().any(|p| (p.x.hypot(p.y) - 3.5).abs() < 1e-7));
}
#[test]
fn rational_canopy_hides_a_rail_below_the_evaluated_surface_not_its_corner_plane() {
    use crate::brep::v2::sweep_extrude::create_loft;
    use crate::{ControlPoint, NurbsCurve};
    let wires: Vec<_> = [[4., 3., 4.], [3., 2., 3.], [4., 3., 4.]]
        .into_iter()
        .enumerate()
        .map(|(j, z)| {
            NurbsCurve::new(
                2,
                vec![0., 0., 0., 1., 1., 1.],
                (0..3)
                    .map(|i| {
                        ControlPoint::new(
                            Vec3::new(2. * i as f64, 2. * j as f64, z[i]),
                            [1., 0.75, 1.][i],
                        )
                    })
                    .collect(),
                false,
            )
            .unwrap()
        })
        .collect();
    let b = create_loft(BodyId("canopy".into()), &wires, 1e-8).unwrap();
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("expected native exact tensor roof")
    };
    let w = surface.evaluate(0.4, 0.65);
    let mask = CurvedFace::new(&b, &b.faces[0], I, DrawingCamera::top(), None).unwrap();
    let below = w - Vec3::unit_z() * 0.2;
    let above = w + Vec3::unit_z() * 0.2;
    assert!(mask.occludes(below));
    assert!(!mask.occludes(above));
    let mut roots = vec![];
    mask.events(below, above, &mut roots);
    assert!(roots.iter().any(|x| (x - 0.5).abs() < 1e-7));
}
#[test]
fn exported_globe_occludes_a_dimensional_datum_only_inside_its_projected_width() {
    let b = create_sphere(BodyId("globe".into()), at_origin(), 2.).unwrap();
    let line = Curve3D::Line {
        start: Vec3::new(-3., 0., -3.),
        end: Vec3::new(3., 0., -3.),
    };
    let view = project_scene(
        "top",
        DrawingCamera::top(),
        &[&b],
        &[("datum", &line)],
        None,
    )
    .unwrap();
    let spans: Vec<_> = view
        .strokes
        .iter()
        .filter(|s| s.source == "datum")
        .collect();
    assert_eq!(spans.len(), 3);
    for (segment, (expected, lo, hi)) in spans.iter().zip([
        (DrawingLayer::Visible, -3., -2.),
        (DrawingLayer::Hidden, -2., 2.),
        (DrawingLayer::Visible, 2., 3.),
    ]) {
        assert_eq!(segment.layer, expected);
        assert!((segment.points[0][0] - lo).abs() < 1e-7);
        assert!((segment.points.last().unwrap()[0] - hi).abs() < 1e-7);
    }
}
