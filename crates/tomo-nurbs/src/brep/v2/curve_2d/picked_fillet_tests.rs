use super::*;
use std::f64::consts::{FRAC_PI_2, PI};

fn arc(frame: Plane, radius: f64, min: f64, max: f64) -> Curve3D {
    Curve3D::Arc { frame, radius, angles: ParameterRange { min, max } }
}

fn arc_end(c: &Curve3D, end: bool) -> (Vec3, Vec3) {
    let Curve3D::Arc { frame, radius, angles } = c else { panic!("expected native arc") };
    let (s, c) = if end { angles.max } else { angles.min }.sin_cos();
    (frame.point_at(radius * c, radius * s), frame.y_axis * c - frame.x_axis * s)
}

fn near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) <= TOL, "{a:?} != {b:?}");
}

#[test]
fn line_arc_retains_the_picked_sides_on_a_tilted_plane() {
    let frame = Plane {
        origin: Vec3::new(12., -7., 5.),
        x_axis: Vec3::new(0.6, 0.8, 0.),
        y_axis: Vec3::new(-0.48, 0.36, 0.8),
        normal: Vec3::new(0.64, -0.48, 0.6),
    };
    let cframe = Plane { origin: frame.point_at(4., 0.), ..frame };
    let source = arc(cframe, 4., FRAC_PI_2, PI);
    let line = Curve3D::Line { start: frame.point_at(-8., 0.), end: frame.origin };
    let pick = [frame.point_at(-4., 0.), cframe.point_at(-2., 12_f64.sqrt())];
    let result = fillet_picked_arcs(&line, &source, pick, 1.).unwrap();
    let Curve3D::Line { start, end } = result.first else { panic!("expected retained line") };
    assert_eq!(start, frame.point_at(-8., 0.));
    near(end, frame.point_at(4. - 24_f64.sqrt(), 0.));
    assert!(matches!(result.second, Curve3D::Arc { frame, radius: 4., angles }
        if frame == cframe && angles.min == FRAC_PI_2 && angles.max < PI));
    let (a, ta) = arc_end(&result.connector, false);
    let (b, tb) = arc_end(&result.connector, true);
    near(a, end);
    near(ta, frame.x_axis);
    let (end_arc, tangent_arc) = arc_end(&result.second, true);
    near(b, end_arc);
    near(tb, -tangent_arc);
    let rev = fillet_picked_arcs(&source, &line, [pick[1], pick[0]], 1.).unwrap();
    near(arc_end(&rev.connector, false).0, b);
    near(arc_end(&rev.connector, true).0, a);

    let above = Curve3D::Line { start: start + frame.normal * 0.01, end };
    assert!(fillet_picked_arcs(&above, &source, pick, 1.).is_err());
}

#[test]
fn arc_arc_preserves_original_frames_and_true_contact_tangents() {
    let a = Plane { origin: Vec3::new(-3.,0.,7.), ..Plane::xy() };
    let b = Plane { origin: Vec3::new(4.,0.,7.), ..Plane::xy() };
    let a_source = arc(a, 4., 0., FRAC_PI_2);
    let b_source = arc(b, 4., FRAC_PI_2, PI);
    let result = fillet_picked_arcs(&a_source, &b_source, [a.point_at(0., 4.), b.point_at(0., 4.)], 1.).unwrap();
    assert!(matches!(result.first, Curve3D::Arc { frame, radius: 4., angles }
        if frame == a && angles.min > 0. && angles.max == FRAC_PI_2));
    assert!(matches!(result.second, Curve3D::Arc { frame, radius: 4., angles }
        if frame == b && angles.min == FRAC_PI_2 && angles.max < PI));
    let (p, t) = arc_end(&result.first, false);
    let (q, u) = arc_end(&result.second, true);
    near(arc_end(&result.connector, false).0, p);
    near(arc_end(&result.connector, false).1, -t);
    near(arc_end(&result.connector, true).0, q);
    near(arc_end(&result.connector, true).1, -u);
    assert!(matches!(result.connector, Curve3D::Arc { frame, radius: 1., .. }
        if frame.origin.distance(Vec3::new(0.5, 12.75_f64.sqrt(), 7.)) <= TOL));
}

#[test]
fn opposite_authored_normal_describes_the_same_world_fillet() {
    let a = Plane { origin: Vec3::new(-3., 0., 7.), ..Plane::xy() };
    let b = Plane {
        origin: Vec3::new(4., 0., 7.),
        y_axis: -Vec3::unit_y(),
        normal: -Vec3::unit_z(),
        ..Plane::xy()
    };
    let result = fillet_picked_arcs(
        &arc(a, 4., 0., FRAC_PI_2),
        &arc(b, 4., -PI, -FRAC_PI_2),
        [a.point_at(0., 4.), b.point_at(0., -4.)],
        1.,
    ).unwrap();
    assert!(matches!(result.second, Curve3D::Arc { frame, radius: 4., angles }
        if frame == b && angles.min > -PI && angles.max == -FRAC_PI_2));
    let (p, tangent) = arc_end(&result.second, false);
    near(arc_end(&result.connector, true).0, p);
    near(arc_end(&result.connector, true).1, tangent);
}
