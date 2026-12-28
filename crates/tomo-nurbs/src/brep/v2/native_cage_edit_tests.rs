use super::*;
use crate::brep::v2::{
    extra_surface_ops::build_exact_nurbs_sheet_body, validate::validate, BodyId, RigidPlacement,
    Surface3D,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Plane;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

#[test]
fn wave6_cage_affine_rotated_rational_curve_preserves_weights_and_knots() {
    let source = NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::new(v(0.15, 0.23, 0.4), 1.),
            ControlPoint::new(v(1.2, 1.7, 0.9), 0.72),
            ControlPoint::new(v(2.8, 2.21, 1.1), 1.3),
        ],
        false,
    )
    .unwrap();
    let offsets: Vec<_> = (0..2)
        .flat_map(|k| {
            (0..2).flat_map(move |j| {
                (0..2).map(move |i| v(i as f64 * 0.7, j as f64 * 0.4, k as f64 * -0.2))
            })
        })
        .collect();
    let output = cage_curve(
        &Curve3D::NurbsCurve {
            curve: source.clone(),
        },
        v(0., 0., 0.),
        v(3., 3., 3.),
        [2; 3],
        &offsets,
    )
    .unwrap();
    let Curve3D::NurbsCurve { curve } = output else {
        panic!("native NURBS");
    };
    assert_eq!(curve.knots, source.knots);
    for (actual, old) in curve.control_points.iter().zip(&source.control_points) {
        assert_eq!(actual.weight, old.weight);
    }
    for t in [0., 0.18, 0.53, 0.87, 1.] {
        let p = source.evaluate(t);
        let expected = p + v(p.x * 0.7 / 3., p.y * 0.4 / 3., -p.z * 0.2 / 3.);
        assert!((curve.evaluate(t) - expected).length() < 1e-10);
    }
}

#[test]
fn wave6_cage_cubic_interior_controls_curve_a_sparse_line() {
    let input = Curve3D::Line {
        start: v(0., 0., 0.),
        end: v(3., 0., 0.),
    };
    let offsets: Vec<_> = (0..64)
        .map(|i| {
            if i % 4 == 1 || i % 4 == 2 {
                v(0., 0.9, 0.)
            } else {
                Vec3::zero()
            }
        })
        .collect();
    let output = cage_curve(&input, v(0., 0., 0.), v(3., 0., 0.), [4; 3], &offsets).unwrap();
    let Curve3D::NurbsCurve { curve } = output else {
        panic!("expected curved native spline")
    };
    assert_eq!(curve.degree, 3);
    assert_eq!(curve.evaluate(0.), v(0., 0., 0.));
    assert_eq!(curve.evaluate(1.), v(3., 0., 0.));
    assert!(curve.evaluate(0.5).y > 0.4);
    assert!(curve
        .control_points
        .iter()
        .all(|p| (p.weight - 1.).abs() < 1e-12));
}

#[test]
fn wave6_cage_rotated_rational_sheet_preserves_native_chart_ids_and_boundaries() {
    let points = (0..4)
        .flat_map(|i| {
            (0..4).map(move |j| {
                ControlPoint::new(
                    v(i as f64 * 0.7, j as f64 * 0.9, 0.3 * ((i + j) % 3) as f64),
                    1. + (i + j) as f64 * 0.08,
                )
            })
        })
        .collect();
    let knots = vec![0., 0., 0., 0., 1., 1., 1., 1.];
    let surface = NurbsSurface::new(3, 3, knots.clone(), knots, 4, 4, points).unwrap();
    let mut body =
        build_exact_nurbs_sheet_body(BodyId("cage-sheet".into()), surface.clone(), false).unwrap();
    body.placement = RigidPlacement::try_from(Plane::from_origin_normal(
        v(0.15, 0.23, 0.41),
        v(1., 2., 3.),
    ))
    .unwrap();
    let offsets: Vec<_> = (0..64)
        .map(|i| {
            if i % 4 == 1 && (i / 4) % 4 == 1 {
                v(0.1, 0.2, 0.3)
            } else {
                Vec3::zero()
            }
        })
        .collect();
    let out = cage_surface(
        &body,
        &body.faces[0].id,
        v(-4., -4., -4.),
        v(4., 4., 4.),
        [4; 3],
        &offsets,
    )
    .unwrap();
    validate(&out, 1e-9).unwrap();
    assert_eq!(out.placement, body.placement);
    assert_eq!(out.id, body.id);
    assert_eq!(out.faces[0].id, body.faces[0].id);
    assert_eq!(
        out.edges
            .iter()
            .map(|e| &e.id)
            .collect::<std::collections::BTreeSet<_>>(),
        body.edges.iter().map(|e| &e.id).collect()
    );
    let Surface3D::NurbsSurface { surface: result } = &out.faces[0].surface else {
        panic!("native NURBS sheet")
    };
    assert!(result.evaluate(0.5, 0.5) != surface.evaluate(0.5, 0.5));
    assert_eq!(result.knots_u, surface.knots_u);
    for (old, new) in surface.control_points.iter().zip(&result.control_points) {
        assert_eq!(old.weight, new.weight);
    }
}

#[test]
fn wave6_cage_affine_line_stays_analytic_and_outside_object_unchanged() {
    let input = Curve3D::Line {
        start: v(0., 0., 0.),
        end: v(2., 0., 0.),
    };
    let offsets = vec![v(0.2, 0.3, 0.4); 8];
    let Curve3D::Line { start, end } =
        cage_curve(&input, v(-1., -1., -1.), v(3., 1., 1.), [2; 3], &offsets).unwrap()
    else {
        panic!("analytic line");
    };
    assert!((start - v(0.2, 0.3, 0.4)).length() < 1e-12);
    assert!((end - v(2.2, 0.3, 0.4)).length() < 1e-12);
    assert_eq!(
        cage_curve(&input, v(10., 10., 10.), v(11., 11., 11.), [2; 3], &offsets).unwrap(),
        input
    );
}

#[test]
fn wave6_cage_flat_quad_promotes_to_curved_native_sheet_with_same_face_and_edge_ids() {
    use crate::brep::v2::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};
    let corners = [[0., 0.], [3., 0.], [3., 3.], [0., 3.]];
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    };
    let original = create_planar_srf(BodyId("cage-flat".into()), &profile, 1e-9).unwrap();
    let offsets: Vec<_> = (0..64)
        .map(|l| {
            if l % 4 == 1 && (l / 4) % 4 == 1 {
                v(0., 0., 2.)
            } else {
                Vec3::zero()
            }
        })
        .collect();
    let edited = cage_surface(
        &original,
        &original.faces[0].id,
        v(0., 0., 0.),
        v(3., 3., 0.),
        [4; 3],
        &offsets,
    )
    .unwrap();
    assert_eq!(edited.faces[0].id, original.faces[0].id);
    assert!(edited
        .edges
        .iter()
        .all(|e| original.edges.iter().any(|old| old.id == e.id)));
    let Surface3D::NurbsSurface { surface } = &edited.faces[0].surface else {
        panic!("native curved NURBS sheet")
    };
    assert_eq!((surface.degree_u, surface.degree_v), (3, 3));
    assert!(surface.evaluate(0.5, 0.5).z > 0.05);
    assert!(edited.vertices.iter().all(|v| v.position.z.abs() < 1e-12));
    validate(&edited, 1e-9).unwrap();
}

#[test]
fn wave6_cage_analytic_circle_uses_exact_rational_carrier() {
    let circle = Curve3D::Circle {
        frame: Plane::xy(),
        radius: 1.2,
    };
    let before = curve_controls(&circle).unwrap();
    let offsets: Vec<_> = (0..8).map(|i| v((i % 2) as f64 * 0.4, 0., 0.)).collect();
    let Curve3D::NurbsCurve { curve } =
        cage_curve(&circle, v(-3., -3., -1.), v(3., 3., 1.), [2; 3], &offsets).unwrap()
    else {
        panic!("rational ellipse carrier")
    };
    assert!(curve.closed);
    assert_eq!(curve.knots, before.knots);
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>(),
        before
            .control_points
            .iter()
            .map(|p| p.weight)
            .collect::<Vec<_>>()
    );
    let (a, b) = before.domain();
    for f in [0., 0.13, 0.4, 0.73, 1.] {
        let t = a + (b - a) * f;
        let p = before.evaluate(t);
        assert!((curve.evaluate(t) - (p + v((p.x + 3.) * 0.4 / 6., 0., 0.))).length() < 1e-10);
    }
}

#[test]
fn wave6_cage_rotated_analytic_ellipse_exact_carrier_preserves_weights() {
    let frame = Plane::from_origin_normal(v(0.19, 0.23, 0.37), v(1., 2., 3.));
    let ellipse = Curve3D::Ellipse {
        frame,
        radius_x: 1.7,
        radius_y: 0.9,
    };
    let source = curve_controls(&ellipse).unwrap();
    let delta = v(0.13, -0.27, 0.41);
    let Curve3D::NurbsCurve { curve } = cage_curve(
        &ellipse,
        v(-4., -4., -4.),
        v(4., 4., 4.),
        [2; 3],
        &[delta; 8],
    )
    .unwrap() else {
        panic!("exact native ellipse")
    };
    assert!(curve.closed);
    assert_eq!(curve.knots, source.knots);
    for (a, b) in curve.control_points.iter().zip(&source.control_points) {
        assert_eq!(a.weight, b.weight);
    }
    let (a, b) = curve.domain();
    for f in [0., 0.13, 0.4, 0.73, 1.] {
        let p = curve.evaluate(a + (b - a) * f) - delta - frame.origin;
        let x = p.dot(frame.x_axis) / 1.7;
        let y = p.dot(frame.y_axis) / 0.9;
        assert!((x * x + y * y - 1.).abs() < 1e-10);
        assert!(p.dot(frame.normal).abs() < 1e-10);
    }
}

#[test]
fn wave6_cage_nonlinear_periodic_curve_keeps_actual_cyclic_aliases_and_weights() {
    let old = NurbsCurve::from_weighted_control_points(
        &[
            ControlPoint::new(v(0.2, 0.4, 0.3), 1.),
            ControlPoint::new(v(2.2, 0.5, 0.6), 0.8),
            ControlPoint::new(v(2.5, 2.4, 0.9), 1.3),
            ControlPoint::new(v(0.3, 2.1, 0.4), 0.9),
            ControlPoint::new(v(-0.7, 1.2, 0.2), 1.4),
        ],
        2,
        true,
    )
    .unwrap();
    let offsets: Vec<_> = (0..64)
        .map(|i| {
            if i % 4 == 1 && (i / 4) % 4 == 1 {
                v(0., 0., 0.8)
            } else {
                Vec3::zero()
            }
        })
        .collect();
    let Curve3D::NurbsCurve { curve } = cage_curve(
        &Curve3D::NurbsCurve { curve: old.clone() },
        v(-3., -3., -3.),
        v(4., 4., 4.),
        [4; 3],
        &offsets,
    )
    .unwrap() else {
        panic!("native periodic spline")
    };
    assert_eq!(curve.degree, old.degree);
    assert_eq!(curve.knots, old.knots);
    assert_eq!(curve.control_points.len(), old.control_points.len());
    let count = canonical_control_count(&curve);
    assert_eq!(
        &curve.control_points[..curve.degree],
        &curve.control_points[count..]
    );
    for (a, b) in curve.control_points.iter().zip(&old.control_points) {
        assert_eq!(a.weight, b.weight);
    }
    let (a, b) = curve.domain();
    assert!((curve.evaluate(a) - curve.evaluate(b)).length() < 1e-10);
    assert!((curve.evaluate((a + b) * 0.5) - old.evaluate((a + b) * 0.5)).length() > 0.01);
}

#[test]
fn wave6_cage_sparse_periodic_net_uses_cyclic_refinement_not_clamping() {
    let old = NurbsCurve::from_weighted_control_points(
        &[
            ControlPoint::new(v(0.2, 0.4, 0.3), 1.),
            ControlPoint::new(v(2.2, 0.5, 0.6), 0.8),
            ControlPoint::new(v(1.5, 2.4, 0.9), 1.3),
        ],
        2,
        true,
    )
    .unwrap();
    let offsets: Vec<_> = (0..64)
        .map(|i| {
            if i % 4 == 1 && (i / 4) % 4 == 1 {
                v(0., 0., 0.8)
            } else {
                Vec3::zero()
            }
        })
        .collect();
    let Curve3D::NurbsCurve { curve } = cage_curve(
        &Curve3D::NurbsCurve { curve: old.clone() },
        v(-3., -3., -3.),
        v(4., 4., 4.),
        [4; 3],
        &offsets,
    )
    .unwrap() else {
        panic!("native periodic spline")
    };
    let count = canonical_control_count(&curve);
    assert_eq!(curve.degree, old.degree);
    assert_eq!(count, 4);
    assert_eq!(
        &curve.control_points[..curve.degree],
        &curve.control_points[count..]
    );
    assert_eq!(curve.domain(), old.domain());
    let (a, b) = curve.domain();
    assert!((curve.evaluate(a) - curve.evaluate(b)).length() < 1e-10);
    assert!((curve.evaluate((a + b) * 0.5) - old.evaluate((a + b) * 0.5)).length() > 0.01);
}
