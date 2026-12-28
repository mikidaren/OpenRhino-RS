use super::*;
use crate::{ControlPoint, NurbsCurve};
use std::f64::consts::PI;
use tomo_geom::Plane;

#[test]
fn pack4_revolve_tilted_full_seam_and_partial_signed_sweep_are_native_quads() {
    let origin = Vec3::new(0.15, 0.23, 0.7);
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let axis = Vec3::new(0., q, q);
    let a = origin + Vec3::unit_x() * 2.;
    let profile = Curve3D::Line {
        start: a,
        end: a + axis * 3.,
    };
    let cage = revolve(&profile, origin, origin + axis, 0., TAU, 2, 12).unwrap();
    assert_eq!((cage.vertex_count(), cage.face_count()), (36, 24));
    assert!(!cage.is_closed()); // uncapped annulus rather than solid impostor
    for point in &cage.vertices {
        let delta = *point - origin;
        assert!(((delta - axis * delta.dot(axis)).length() - 2.).abs() < 1e-9);
    }
    let partial = revolve(&profile, origin, origin + axis, 0.37, -PI, 2, 8).unwrap();
    assert_eq!((partial.vertex_count(), partial.face_count()), (27, 16));
    assert_ne!(partial.vertices[0], partial.vertices[8]);
}

#[test]
fn pack4_revolve_open_profile_poles_are_welded_and_quad_only() {
    let frame = Plane {
        origin: Vec3::new(0.15, 0.23, 0.),
        x_axis: Vec3::unit_z(),
        y_axis: Vec3::unit_x(),
        normal: Vec3::unit_y(),
    };
    let arc = Curve3D::Arc {
        frame,
        radius: 2.,
        angles: super::super::ParameterRange { min: 0., max: PI },
    };
    let cage = revolve(
        &arc,
        frame.origin,
        frame.origin + Vec3::unit_z(),
        0.,
        TAU,
        6,
        8,
    )
    .unwrap();
    assert!(cage.is_closed());
    assert!(cage.faces.iter().all(|face| face.len() == 4));
    assert_eq!(
        cage.vertex_count() as isize - cage.edge_count() as isize + cage.face_count() as isize,
        2
    );
    for sign in [-1., 1.] {
        let pole = frame.origin + Vec3::unit_z() * 2. * sign;
        assert_eq!(
            cage.vertices
                .iter()
                .filter(|p| p.distance(pole) < 1e-9)
                .count(),
            1
        );
    }
}
#[test]
fn pack4_closed_profile_revolve_welds_both_seams() {
    let frame = Plane {
        origin: Vec3::new(4.15, 0., 0.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    let profile = Curve3D::Circle { frame, radius: 1.2 };
    let cage = revolve(&profile, Vec3::zero(), Vec3::unit_z(), 0., TAU, 8, 12).unwrap();
    assert_eq!((cage.vertex_count(), cage.face_count()), (96, 96));
    assert!(cage.is_closed());
    assert_eq!(
        cage.vertex_count() as isize - cage.edge_count() as isize + cage.face_count() as isize,
        0
    );
}
fn spline(z: f64, closed: bool) -> Curve3D {
    let points = [
        (0.15, 0.23, 1.),
        (2., 0.2, 0.7),
        (2.2, 2.4, 1.3),
        (0., 2.5, 0.9),
        (-0.4, 1., 1.2),
    ]
    .map(|(x, y, w)| ControlPoint::new(Vec3::new(x, y, z), w));
    Curve3D::NurbsCurve {
        curve: NurbsCurve::from_weighted_control_points(&points, 3, closed).unwrap(),
    }
}
#[test]
fn pack4_loft_preserves_order_actual_weighted_stations_and_user_seams() {
    let a = spline(0., false);
    let b = spline(3., false);
    let c = spline(5., false);
    let mesh = loft(
        &[(&a, 0., false), (&b, 0., true), (&c, 0., false)],
        7,
        false,
    )
    .unwrap();
    assert_eq!((mesh.vertex_count(), mesh.face_count()), (24, 14));
    assert!(mesh.vertices[8 + 3].distance(station(&b, 1. - 3. / 7.)) < 1e-9);
    let a = spline(0., true);
    let b = spline(3., true);
    let mesh = loft(&[(&a, 0.17, false), (&b, 0.29, true)], 8, false).unwrap();
    assert_eq!((mesh.vertex_count(), mesh.face_count()), (16, 8));
    assert!(mesh.vertices[0].distance(station(&a, 0.17)) < 1e-9);
    assert!(mesh.vertices[9].distance(station(&b, 0.29 - 1. / 8.)) < 1e-9);
}
#[test]
fn pack4_rail_samples_native_curve_and_keeps_polyline_corners() {
    let c = spline(1.2, false);
    let points = sample_rail(&c, 0.25).unwrap();
    assert!(points.len() > 4);
    assert_eq!(points[0], station(&c, 0.));
    assert_eq!(*points.last().unwrap(), station(&c, 1.));
    let line = Curve3D::Line {
        start: Vec3::zero(),
        end: Vec3::new(3.15, 4.23, 5.),
    };
    assert_eq!(sample_rail(&line, 0.1).unwrap().len(), 2);
    let source = NurbsCurve::from_control_points(
        &[Vec3::zero(), Vec3::unit_x(), Vec3::new(1., 2., 3.)],
        1,
        false,
    )
    .unwrap();
    let points = sample_rail(
        &Curve3D::NurbsCurve {
            curve: source.clone(),
        },
        0.2,
    )
    .unwrap();
    assert_eq!(
        points,
        source
            .control_points
            .iter()
            .map(|p| p.pos)
            .collect::<Vec<_>>()
    );
}

#[test]
fn pack4_loft_closes_section_direction_only_when_explicitly_requested() {
    let profiles = [
        Vec3::new(2., 0., 0.),
        Vec3::new(0., 2., 0.),
        Vec3::new(-2., -1., 0.),
    ]
    .map(|a| Curve3D::Line {
        start: a,
        end: a + Vec3::unit_z() * 3.,
    });
    let ordered = profiles.iter().map(|c| (c, 0., false)).collect::<Vec<_>>();
    let open = loft(&ordered, 2, false).unwrap();
    let closed = loft(&ordered, 2, true).unwrap();
    assert_eq!((open.vertex_count(), open.face_count()), (9, 4));
    assert_eq!((closed.vertex_count(), closed.face_count()), (9, 6));
    assert_eq!(closed.vertices, open.vertices);
    assert_eq!(&closed.faces[..4], &open.faces);
}
