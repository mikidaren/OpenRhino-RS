use super::*;
use tomo_geom::Plane;
fn p(x: f64, y: f64, z: f64, w: f64) -> ControlPoint {
    ControlPoint::new(Vec3::new(x, y, z), w)
}
fn fixture(closed: bool) -> NurbsCurve {
    NurbsCurve::from_weighted_control_points(
        &[
            p(0.15, 0.23, 0.2, 1.),
            p(2.2, 0.4, 1.3, 0.75),
            p(4., 2., 1.2, 1.3),
            p(2., 3., 3., 2.),
            p(-1., 1., 2., 0.9),
        ],
        3,
        closed,
    )
    .unwrap()
}
fn insert_u(value: f64) -> ControlEditActionV2 {
    ControlEditActionV2::Insert {
        direction: ControlDirectionV2::U,
        parameter: value,
    }
}
fn move_to(index: usize, point: Vec3, edit_points: bool) -> ControlEditActionV2 {
    ControlEditActionV2::Move {
        points: vec![ControlPointEditV2 { index, point }],
        edit_points,
    }
}
fn edit(c: &NurbsCurve, a: ControlEditActionV2) -> NurbsCurve {
    curve_controls(&edit_curve(&Curve3D::NurbsCurve { curve: c.clone() }, &a).unwrap()).unwrap()
}
fn same_lap(before: &NurbsCurve, after: &NurbsCurve) {
    assert_eq!(before.domain(), after.domain());
    let (a, b) = before.domain();
    for i in 0..=250 {
        let u = a + (b - a) * i as f64 / 250.;
        assert!(
            before.evaluate(u).distance(after.evaluate(u)) < 1e-9,
            "station {u}"
        );
    }
}
#[test]
fn pack3_periodic_insert_moves_no_geometry_and_preserves_basis_aliases() {
    let old = fixture(true);
    let after = edit(&old, insert_u(0.37));
    assert_eq!(after.control_points.len(), old.control_points.len() + 1);
    let stride = periodic_stride(&after).unwrap();
    assert_eq!(
        &after.control_points[..after.degree],
        &after.control_points[stride..]
    );
    same_lap(&old, &after);
    let target = Vec3::new(2.4, 6.1, 2.2);
    let moved = edit(&after, move_to(stride + 1, target, false));
    assert_eq!(moved.control_points[1].pos, target);
    assert_eq!(moved.control_points[stride + 1].pos, target);
    assert_eq!(moved.knots, after.knots);
    assert!(moved.start_point().distance(moved.end_point()) < 1e-9);
}

#[test]
fn pack3_weighted_edit_points_hit_actual_world_target_and_keep_weights() {
    for closed in [false, true] {
        let old = fixture(closed);
        let index = 1;
        let station = greville_parameter(&old, index);
        let target = old.evaluate(station) + Vec3::new(0.35, -0.61, 0.7);
        let after = edit(&old, move_to(index, target, true));
        assert!(after.evaluate(station).distance(target) < 1e-9);
        assert_eq!(after.knots, old.knots);
        assert_eq!(
            after
                .control_points
                .iter()
                .map(|c| c.weight)
                .collect::<Vec<_>>(),
            old.control_points
                .iter()
                .map(|c| c.weight)
                .collect::<Vec<_>>()
        );
        if closed {
            assert!(after.start_point().distance(after.end_point()) < 1e-9);
            assert!(periodic_stride(&after).is_some());
        }
    }
}

#[test]
fn pack3_analytic_circle_and_line_control_conversion_preserve_shape_on_insert() {
    let frame = Plane {
        origin: Vec3::new(3.15, 4.23, 5.),
        ..Plane::xy()
    };
    let circle = Curve3D::Circle { frame, radius: 2. };
    let old = curve_controls(&circle).unwrap();
    let changed = curve_controls(&edit_curve(&circle, &insert_u(0.37)).unwrap()).unwrap();
    same_lap(&old, &changed);
    assert_eq!(changed.control_points.len(), old.control_points.len() + 1);
    for i in 0..=20 {
        let (a, b) = changed.domain();
        assert!(
            ((changed.evaluate(a + (b - a) * i as f64 / 20.) - frame.origin).length() - 2.).abs()
                < 1e-9
        );
    }
    let line = Curve3D::Line {
        start: Vec3::new(0.0, 0., 0.),
        end: Vec3::new(3.15, 4.23, 5.),
    };
    let old = curve_controls(&line).unwrap();
    let moved = curve_controls(&edit_curve(&line, &insert_u(0.37)).unwrap()).unwrap();
    same_lap(&old, &moved);
    assert_eq!(moved.control_points.len(), 3);
}

#[test]
fn pack3_remove_new_line_knot_recovers_exact_source_and_weighted_remove_keeps_closure() {
    let old = NurbsCurve::line(Vec3::zero(), Vec3::new(3.15, 4.23, 5.));
    let inserted = edit(&old, insert_u(0.37));
    let remove = |index| ControlEditActionV2::Remove {
        direction: ControlDirectionV2::U,
        index,
    };
    let reduced = edit(&inserted, remove(1));
    assert_eq!(reduced.control_points.len(), old.control_points.len());
    same_lap(&old, &reduced);
    let periodic = fixture(true);
    let smaller = edit(&periodic, remove(2));
    assert_eq!(
        smaller.control_points.len() + 1,
        periodic.control_points.len()
    );
    assert!(periodic_stride(&smaller).is_some());
    assert!(smaller.start_point().distance(smaller.end_point()) < 1e-9);
}

#[test]
fn picked_insert_preserves_periodic_curve_aliases_at_each_side_of_the_seam() {
    let before = fixture(true);
    let (a,b) = before.domain();
    for fraction in [0.03, 0.37, 0.97] {
        let u = a + fraction * (b-a);
        let point = before.evaluate(u) + Vec3::new(0.012, -0.016, 0.014);
        let after = edit(&before, ControlEditActionV2::InsertPicked { direction: ControlDirectionV2::U, point });
        assert_eq!(after.domain(), before.domain());
        assert_eq!(after.control_points.len(), before.control_points.len()+1);
        assert!(after.control_points.iter().any(|c| c.pos==point));
        let stride=periodic_stride(&after).expect("picked edit retains the canonical periodic lattice");
        assert_eq!(&after.control_points[..after.degree], &after.control_points[stride..]);
        assert!(after.start_point().distance(after.end_point())<1e-9);
        assert!((0..25).any(|j| {
            let t=a+(b-a)*j as f64/24.;
            before.evaluate(t).distance(after.evaluate(t))>1e-4
        }));
    }
}
