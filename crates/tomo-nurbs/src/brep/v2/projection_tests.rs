use super::*;
use crate::{
    brep::v2::primitives::{create_box, create_cylinder},
    ControlPoint, NurbsCurve,
};
use std::f64::consts::TAU;

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn world() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn frame(view: ProjectionView) -> ProjectionFrame {
    ProjectionFrame::new(view).unwrap()
}
fn prove_unsupported(result: Result<impl std::fmt::Debug>, expected: &str) {
    let error = result.unwrap_err();
    assert!(matches!(error, BrepV2Error::UnsupportedGeometry { operation: OP, ref reason } if reason.contains(expected)), "{error:?}");
}

#[test]
fn wave_d_projection_cardinal_iso_and_exact_custom_camera_frames() {
    let pt = p(2., 3., 5.);
    for (view, want) in [
        (ProjectionView::Front, [2., 5., -3.]),
        (ProjectionView::Top, [2., 3., 5.]),
        (ProjectionView::Right, [3., 5., 2.]),
        (ProjectionView::Back, [-2., 5., 3.]),
        (ProjectionView::Bottom, [2., -3., -5.]),
        (ProjectionView::Left, [-3., 5., -2.]),
        (ProjectionView::Isometric, [1., 5., 10.]),
    ] {
        let f = frame(view);
        assert_eq!(f.project_point(pt).unwrap(), want);
        assert_eq!(f.project_local_point(&world(), pt).unwrap(), want);
        let metric = if view == ProjectionView::Isometric { [2., 6., 3.] } else { [1.; 3] };
        assert_eq!(f.axis_length_squared(), metric);
    }

    let f = frame(ProjectionView::Custom {
        origin: p(1., -1., 2.),
        right: p(1., 1., 0.),
        up: p(0., 0., 2.),
        toward_viewer: p(1., -1., 0.),
    });
    assert_eq!(f.project_point(pt).unwrap(), [5., 6., -3.]);
    assert_eq!(f.axis_length_squared(), [2., 4., 2.]);
    assert_eq!(f.origin(), p(1., -1., 2.));
    assert_eq!(f.right(), p(1., 1., 0.));
    assert_eq!(f.up(), p(0., 0., 2.));
    assert_eq!(f.toward_viewer(), p(1., -1., 0.));
}

#[test]
fn wave_d_projection_opposite_cardinal_views_reverse_depth_without_reversing_source_parameter() {
    let placement = RigidPlacement::try_from(Plane {
        origin: p(-8., 11., 3.),
        x_axis: p(0., 1., 0.),
        y_axis: p(-1., 0., 0.),
        normal: p(0., 0., 1.),
    })
    .unwrap();
    let body = create_cylinder(BodyId("opposed-camera".into()), placement, 2., 4.).unwrap();

    for (view, opposite, signs) in [
        (ProjectionView::Front, ProjectionView::Back, [-1., 1., -1.]),
        (ProjectionView::Top, ProjectionView::Bottom, [1., -1., -1.]),
        (ProjectionView::Right, ProjectionView::Left, [-1., 1., -1.]),
    ] {
        let view = frame(view);
        let opposite = frame(opposite);
        assert_eq!(opposite.toward_viewer(), -view.toward_viewer());
        assert_eq!(view.axis_length_squared(), [1.; 3]);
        assert_eq!(opposite.axis_length_squared(), [1.; 3]);
        assert_eq!(view.right().cross(view.up()), view.toward_viewer());
        assert_eq!(opposite.right().cross(opposite.up()), opposite.toward_viewer());

        let a = project_body_edges_exact(&body, &view, 1e-9).unwrap();
        let b = project_body_edges_exact(&body, &opposite, 1e-9).unwrap();
        assert_eq!(a.len(), 3);
        assert_eq!(a.len(), b.len());
        let flip = |v: [f64; 3]| [v[0] * signs[0], v[1] * signs[1], v[2] * signs[2]];
        let mut counts = [0; 2];
        for (first, reverse) in a.iter().zip(&b) {
            assert_eq!(reverse.body, first.body);
            assert_eq!(reverse.edge, first.edge);
            assert_eq!(reverse.start, first.start);
            assert_eq!(reverse.end, first.end);
            assert_eq!(reverse.domain, first.domain);
            let expect = match first.curve {
                ProjectedCurve::Line { start, end } => {
                    counts[0] += 1;
                    ProjectedCurve::Line { start: flip(start), end: flip(end) }
                }
                ProjectedCurve::Conic { center, cosine, sine } => {
                    counts[1] += 1;
                    ProjectedCurve::Conic {
                        center: flip(center), cosine: flip(cosine), sine: flip(sine),
                    }
                }
                _ => panic!("expected exact line seam and circular rim masters"),
            };
            assert_eq!(reverse.curve, expect);
        }
        assert_eq!(counts, [1, 2]);
    }
}

#[test]
fn wave_d_projection_makes_no_rounded_world_intermediate_for_local_precision() {
    let origin = p(100_000_000., 100_000_000., 0.);
    let place = RigidPlacement::try_from(Plane {
        origin,
        x_axis: p(0., 1., 0.),
        y_axis: p(-1., 0., 0.),
        normal: p(0., 0., 1.),
    }).unwrap();
    let near = frame(ProjectionView::Custom {
        origin,
        right: p(1., 0., 0.),
        up: p(0., 1., 0.),
        toward_viewer: p(0., 0., 1.),
    });
    let local = p(0.005, 4.0, 2.0);
    let actual = near.project_local_point(&place, local).unwrap();
    assert_eq!(actual, [-4., 0.005, 2.]);
    assert_eq!(actual[1].to_bits(), local.x.to_bits());
    prove_unsupported(
        frame(ProjectionView::Top).project_local_point(&place, local),
        "not exactly representable",
    );
}

#[test]
fn wave_d_projection_projected_analytic_conics_retain_original_cos_sin_and_depth() {
    let mut q = Plane::xy();
    q.origin = p(3., 5., 7.);
    let arc = Curve3D::Arc {
        frame: q,
        radius: 2.,
        angles: ParameterRange { min: 0.25, max: 1.5 },
    };
    let iso = frame(ProjectionView::Isometric);
    assert_eq!(
        project_curve_exact(&arc, &world(), &iso).unwrap(),
        ProjectedCurve::Conic { center: [2., 6., 15.], cosine: [-2., -2., 2.], sine: [2., -2., 2.] },
    );
    // The same circle viewed edge-on is *not* replaced by a line with
    // different angle or depth. Its A coefficient retains a depth component.
    let right = frame(ProjectionView::Right);
    assert_eq!(
        project_curve_exact(&Curve3D::Circle { frame: q, radius: 2. }, &world(), &right).unwrap(),
        ProjectedCurve::Conic { center: [5., 7., 3.], cosine: [0., 0., 2.], sine: [2., 0., 0.] },
    );
    assert_eq!(
        project_curve_exact(&Curve3D::Ellipse { frame: q, radius_x: 3., radius_y: 1. }, &world(), &iso).unwrap(),
        ProjectedCurve::Conic { center: [2., 6., 15.], cosine: [-3., -3., 3.], sine: [1., -1., 1.] },
    );
    let ProjectedCurve::Line { start, end } = project_curve_exact(
        &Curve3D::Line { start: p(2., 3., 0.), end: p(2., 3., 6.) },
        &world(), &frame(ProjectionView::Top),
    ).unwrap() else { panic!("expected line"); };
    assert_eq!((start, end), ([2., 3., 0.], [2., 3., 6.]));
}

#[test]
fn wave_d_projection_rational_master_control_net_keeps_degree_knots_weights() {
    let model = NurbsCurve::new(
        2, vec![2., 2., 2., 6., 6., 6.],
        vec![ControlPoint::new(p(0., 0., 0.), 1.),
             ControlPoint::new(p(3., 6., 3.), 2.),
             ControlPoint::new(p(6., 0., 0.), 1.)],
        false,
    ).unwrap();
    let projected = project_curve_exact(
        &Curve3D::NurbsCurve { curve: model.clone() },
        &world(), &frame(ProjectionView::Isometric),
    ).unwrap();
    let ProjectedCurve::Nurbs { degree, knots, controls } = projected else {
        panic!("nonanalytic projected spline");
    };
    assert_eq!(degree, 2);
    assert_eq!(knots.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
               model.knots.iter().map(|x| x.to_bits()).collect::<Vec<_>>());
    assert_eq!(controls, [
        ProjectedControl { position: [0., 0., 0.], weight: 1. },
        ProjectedControl { position: [3., -3., 12.], weight: 2. },
        ProjectedControl { position: [-6., -6., 6.], weight: 1. },
    ]);
    let drawing = NurbsCurve::new(
        degree, knots,
        controls.iter().map(|q| {
            let [a,b,c] = q.position;
            ControlPoint::new(p(a,b,c), q.weight)
        }).collect(), false,
    ).unwrap();
    assert_eq!(drawing.domain(), model.domain());
    assert_eq!(drawing.evaluate(4.), p(1., -3., 9.));
    assert_eq!(model.evaluate(4.), p(3., 4., 2.));
}

#[test]
fn wave_d_projection_named_edge_provenance_survives_twins_order_and_nonunit_domain() {
    let mut b = create_box(BodyId("stable-box".into()), world(), 4., 2., 6.).unwrap();
    let e = &mut b.edges[0];
    let id = e.id.clone();
    let Curve3D::Line { start, end } = e.curve else { panic!("expected box line"); };
    let d = end - start;
    let a = start - d * 0.5;
    let z = end + d * 0.5;
    e.curve = Curve3D::Line { start: a, end: z };
    let domain = ParameterRange { min: 0.25, max: 0.75 };
    e.domain = domain;
    let f = frame(ProjectionView::Top);
    let drawing = project_body_edges_exact(&b, &f, 1e-9).unwrap();
    assert_eq!(drawing.len(), b.edges.len());
    assert!(drawing.windows(2).all(|w| w[0].edge < w[1].edge));
    for out in &drawing {
        let model = b.edges.iter().find(|e| e.id == out.edge).unwrap();
        assert_eq!(out.body, b.id);
        assert_eq!(out.start, model.start);
        assert_eq!(out.end, model.end);
        assert_eq!(out.domain, model.domain);
    }
    let row = drawing.iter().find(|e| e.edge == id).unwrap();
    assert_eq!(row.domain, domain);
    assert_eq!(row.curve, ProjectedCurve::Line { start:[a.x,a.y,a.z], end:[z.x,z.y,z.z] });
    b.edges.reverse();
    b.coedges.reverse();
    assert_eq!(project_body_edges_exact(&b, &f, 1e-9).unwrap(), drawing);

    let cylinder = create_cylinder(BodyId("analytic-cylinder".into()), world(), 1., 3.).unwrap();
    let round = project_body_edges_exact(&cylinder, &frame(ProjectionView::Isometric), 1e-9).unwrap();
    let rings: Vec<_> = round.iter()
        .filter(|e| matches!(e.curve, ProjectedCurve::Conic { .. })).collect();
    assert_eq!(rings.len(), 2);
    assert!(rings.iter().all(|e| e.domain == (ParameterRange { min: 0., max: TAU })));
}

#[test]
fn wave_d_projection_exact_predicates_refuse_false_view_invalid_body_and_budgets() {
    let zero = p(0., 0., 0.);
    for (r,u,d) in [
        (p(1.,0.,0.),p(f64::EPSILON,1.,0.),p(0.,0.,1.)),
        (p(1.,0.,0.),p(0.,1.,0.),p(0.,0.,-1.)),
        (p(1.,0.,0.),zero,p(0.,0.,1.)),
        (p(f64::NAN,0.,0.),p(0.,1.,0.),p(0.,0.,1.)),
    ] {
        assert!(matches!(
            ProjectionFrame::new(ProjectionView::Custom { origin:zero, right:r, up:u, toward_viewer:d }),
            Err(BrepV2Error::InvalidParameter { field:"projection_frame", .. })
        ));
    }

    let f = frame(ProjectionView::Top);
    assert_eq!(f.project_point(p(f64::from_bits(1), -f64::from_bits(1), 0.)).unwrap(),
        [f64::from_bits(1), -f64::from_bits(1), 0.]);
    let huge_spread = frame(ProjectionView::Isometric);
    prove_unsupported(
        huge_spread.project_point(p(1., f64::from_bits(1), 2.)),
        "bounded exact dyadic",
    );

    let mut model = create_box(BodyId("over-budget".into()), world(), 4., 2., 6.).unwrap();
    let old = model.edges[0].clone();
    model.edges.push(old.clone());
    assert!(matches!(
        project_body_edges_exact(&model, &f, 1e-9),
        Err(BrepV2Error::DuplicateId(_))
    ));
    model.edges.resize(MAX_EDGES+1, old);
    prove_unsupported(project_body_edges_exact(&model,&f,1e-9), "topology row budget");
}
