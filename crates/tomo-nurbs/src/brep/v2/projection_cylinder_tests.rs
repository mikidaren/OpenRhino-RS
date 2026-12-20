use super::*;
use crate::brep::v2::{primitives::create_cylinder, projection::ProjectionView, RigidPlacement};
use tomo_geom::Plane;

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn sample() -> BrepBodyV2 {
    create_cylinder(
        BodyId("cylinder".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        4.,
    )
    .unwrap()
}

fn frame(view: ProjectionView) -> ProjectionFrame {
    ProjectionFrame::new(view).unwrap()
}

fn draw(body: &BrepBodyV2, view: ProjectionView) -> IsolatedCylinderDrawing {
    make_2d_isolated_cylinder(std::slice::from_ref(body), &frame(view), 1e-9).unwrap()
}

#[test]
fn wave_d_projection_cylinder_side_uses_true_generators_and_omits_periodic_seam() {
    let model = sample();
    let seam = model
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Line { .. }))
        .unwrap();
    let actual = draw(&model, ProjectionView::Front);
    assert_eq!(actual.body, model.id);
    let wall = model
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap();
    assert_eq!(actual.wall, wall.id);
    assert_eq!(actual.pieces.len(), 6);
    for (i, sign, branch) in [
        (0, -1., GeneratorBranch::LowerTransverse),
        (1, 1., GeneratorBranch::UpperTransverse),
    ] {
        let p = &actual.pieces[i];
        assert_eq!(
            p.source,
            CylinderDrawingSource::WallSilhouette {
                face: wall.id.clone(),
                branch,
                source_v: range(0., 4.),
            }
        );
        assert_eq!(p.visibility, Visibility::Visible);
        assert_eq!(p.occluding_face, None);
        assert_eq!(p.domain, range(0., 1.));
        assert_eq!(
            p.curve,
            ProjectedCurve::Line {
                start: [sign * 2., 0., 0.],
                end: [sign * 2., 4., 0.],
            }
        );
    }

    for (i, caps) in actual.pieces[2..].chunks_exact(2).enumerate() {
        let c = [0., 4. * i as f64, 0.];
        assert!(matches!(&caps[0].source, CylinderDrawingSource::Rim(id) if *id != seam.id));
        assert_eq!(caps[0].source, caps[1].source);
        for cap in caps {
            assert_eq!(
                cap.curve,
                ProjectedCurve::Conic {
                    center: c,
                    cosine: [2., 0., 0.],
                    sine: [0., 0., -2.],
                }
            );
        }
        assert_eq!(
            (caps[0].domain, caps[0].visibility),
            (range(0., PI), Visibility::Hidden)
        );
        assert_eq!(caps[0].occluding_face.as_ref(), Some(&wall.id));
        assert_eq!(
            (caps[1].domain, caps[1].visibility),
            (range(PI, TAU), Visibility::Visible)
        );
    }

    let mut reordered = model;
    reordered.faces.reverse();
    reordered.edges.reverse();
    reordered.loops.reverse();
    reordered.coedges.reverse();
    reordered.vertices.reverse();
    assert_eq!(draw(&reordered, ProjectionView::Front), actual);
}

#[test]
fn wave_d_projection_cylinder_side_different_phase_keeps_wrapped_rim_spans() {
    let actual = draw(&sample(), ProjectionView::Right);
    assert_eq!(actual.pieces.len(), 8);
    for caps in actual.pieces[2..].chunks_exact(3) {
        assert_eq!(caps[0].visibility, Visibility::Visible);
        assert_eq!(caps[0].domain, range(0., FRAC_PI_2));
        assert_eq!(caps[1].visibility, Visibility::Hidden);
        assert_eq!(caps[1].domain, range(FRAC_PI_2, 3. * FRAC_PI_2));
        assert_eq!(caps[2].visibility, Visibility::Visible);
        assert_eq!(caps[2].domain, range(3. * FRAC_PI_2, TAU));
        assert_eq!(caps[0].source, caps[1].source);
        assert_eq!(caps[0].source, caps[2].source);
    }
    let ProjectedCurve::Line { start, end } = actual.pieces[1].curve else {
        panic!("generator");
    };
    assert_eq!((start, end), ([2., 0., 0.], [2., 4., 0.]));
}

#[test]
fn wave_d_projection_cylinder_axial_keeps_exactly_one_visible_circle_and_real_rim_ids() {
    let model = sample();
    let near = |height: f64| {
        model
            .edges
            .iter()
            .find(|e| matches!(e.curve, Curve3D::Circle { frame, .. } if frame.origin.z == height))
            .unwrap()
            .id
            .clone()
    };
    let front = draw(&model, ProjectionView::Top);
    assert_eq!(front.pieces.len(), 2);
    assert_eq!(front.pieces[0].source, CylinderDrawingSource::Rim(near(4.)));
    assert_eq!(front.pieces[0].visibility, Visibility::Visible);
    assert_eq!(
        front.pieces[0].curve,
        ProjectedCurve::Conic {
            center: [0., 0., 4.],
            cosine: [2., 0., 0.],
            sine: [0., 2., 0.],
        }
    );
    assert_eq!(front.pieces[1].source, CylinderDrawingSource::Rim(near(0.)));
    assert_eq!(front.pieces[1].visibility, Visibility::Hidden);
    assert!(front.pieces.iter().all(|p| p.domain == range(0., TAU)));
    let back = draw(
        &model,
        ProjectionView::Custom {
            origin: p(0., 0., 0.),
            right: p(1., 0., 0.),
            up: p(0., -1., 0.),
            toward_viewer: p(0., 0., -1.),
        },
    );
    assert_eq!(back.pieces[0].source, CylinderDrawingSource::Rim(near(0.)));
    assert_eq!(back.pieces[1].source, CylinderDrawingSource::Rim(near(4.)));
    assert_eq!(back.pieces[1].visibility, Visibility::Hidden);
}

#[test]
fn wave_d_projection_cylinder_cardinal_placement_and_closed_scope_are_enforced() {
    let mut model = sample();
    model.placement = RigidPlacement::try_from(Plane {
        origin: p(10., 20., 30.),
        x_axis: p(0., 1., 0.),
        y_axis: p(0., 0., 1.),
        normal: p(1., 0., 0.),
    })
    .unwrap();
    let view = draw(&model, ProjectionView::Right);
    assert_eq!(
        view.pieces[0].curve,
        ProjectedCurve::Conic {
            center: [20., 30., 14.],
            cosine: [2., 0., 0.],
            sine: [0., 2., 0.],
        }
    );
    assert_eq!(view.pieces[1].visibility, Visibility::Hidden);

    let extra = sample();
    let top = frame(ProjectionView::Top);
    assert!(matches!(
        make_2d_isolated_cylinder(&[model.clone(), extra], &top, 1e-9),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    assert!(matches!(
        make_2d_isolated_cylinder(
            std::slice::from_ref(&model),
            &frame(ProjectionView::Isometric),
            1e-9
        ),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, .. })
    ));
    model.coedges.pop();
    assert!(make_2d_isolated_cylinder(&[model], &top, 1e-9).is_err());
}

fn opposite<'a>(d: &'a CylinderDrawing2D, current: &CylinderStroke2D) -> &'a CylinderStroke2D {
    let p = current
        .coincident_opposite
        .as_ref()
        .expect("proved opposite stroke");
    let other = d
        .strokes
        .iter()
        .find(|s| s.source == p.source && s.source_interval == p.source_interval)
        .unwrap();
    assert_ne!(other.visibility, current.visibility);
    assert!(same_locus(&other.geometry, &current.geometry));
    assert_eq!(
        other.coincident_opposite,
        Some(CylinderCoincidentStroke {
            source: current.source.clone(),
            source_interval: current.source_interval,
        })
    );
    other
}

#[test]
fn wave_d_projection_cylinder_strokes_side_proves_same_rim_opposite_coincidence() {
    let body = sample();
    let d = draw(&body, ProjectionView::Front).to_strokes_2d().unwrap();
    assert_eq!(d.body, body.id);
    assert_eq!(d.strokes.len(), 6);
    let [left, right, b_hidden, b_visible, t_hidden, t_visible] = d.strokes.as_slice() else {
        panic!("expected two generators and two pairs of rim strokes");
    };
    for (s, branch, x) in [
        (left, GeneratorBranch::LowerTransverse, -2.),
        (right, GeneratorBranch::UpperTransverse, 2.),
    ] {
        assert_eq!(
            s.source,
            CylinderDrawingSource::WallSilhouette {
                face: d.wall.clone(),
                branch,
                source_v: range(0., 4.),
            }
        );
        assert_eq!(
            s.geometry,
            CylinderStrokeGeometry2D::Segment {
                start: [x, 0.],
                end: [x, 4.]
            }
        );
        assert_eq!(s.source_interval, range(0., 1.));
        assert_eq!(s.coincident_opposite, None);
        assert_eq!(s.visibility, Visibility::Visible);
    }
    for (hidden, visible, z) in [(b_hidden, b_visible, 0.), (t_hidden, t_visible, 4.)] {
        assert_eq!(hidden.visibility, Visibility::Hidden);
        assert_eq!(hidden.source, visible.source);
        assert_eq!(hidden.source_interval, range(0., PI));
        assert_eq!(visible.source_interval, range(PI, TAU));
        assert_eq!(
            hidden.geometry,
            CylinderStrokeGeometry2D::Segment {
                start: [2., z],
                end: [-2., z]
            }
        );
        assert_eq!(
            visible.geometry,
            CylinderStrokeGeometry2D::Segment {
                start: [-2., z],
                end: [2., z]
            }
        );
        assert_eq!(opposite(&d, hidden), visible);
    }
}

#[test]
fn wave_d_projection_cylinder_strokes_transverse_seam_break_has_bijective_partners() {
    let d = draw(&sample(), ProjectionView::Right)
        .to_strokes_2d()
        .unwrap();
    assert_eq!(d.strokes.len(), 10);
    for (i, strokes) in d.strokes[2..].chunks_exact(4).enumerate() {
        let y = 4. * i as f64;
        for (j, (domain, ends, visibility, partner)) in [
            (range(0., FRAC_PI_2), [0., 2.], Visibility::Visible, 1),
            (range(FRAC_PI_2, PI), [2., 0.], Visibility::Hidden, 0),
            (range(PI, 3. * FRAC_PI_2), [0., -2.], Visibility::Hidden, 3),
            (
                range(3. * FRAC_PI_2, TAU),
                [-2., 0.],
                Visibility::Visible,
                2,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let s = &strokes[j];
            assert_eq!(s.source_interval, domain);
            assert_eq!(s.visibility, visibility);
            assert_eq!(
                s.geometry,
                CylinderStrokeGeometry2D::Segment {
                    start: [ends[0], y],
                    end: [ends[1], y],
                }
            );
            assert_eq!(opposite(&d, s), &strokes[partner]);
        }
    }
}

#[test]
fn wave_d_projection_cylinder_strokes_axial_circle_is_not_deduplicated_by_kernel() {
    let d = draw(&sample(), ProjectionView::Top)
        .to_strokes_2d()
        .unwrap();
    let [near, far] = d.strokes.as_slice() else {
        panic!("two real circular rims");
    };
    assert_ne!(near.source, far.source);
    assert_eq!(near.visibility, Visibility::Visible);
    assert_eq!(far.visibility, Visibility::Hidden);
    assert_eq!(
        near.geometry,
        CylinderStrokeGeometry2D::Circle {
            center: [0., 0.],
            cosine: [2., 0.],
            sine: [0., 2.],
        }
    );
    assert_eq!(far.geometry, near.geometry);
    assert_eq!(opposite(&d, near), far);
    assert_eq!(opposite(&d, far), near);
}

#[test]
fn wave_d_projection_cylinder_strokes_refuses_unproved_cross_turn_and_locus() {
    let mut turn = draw(&sample(), ProjectionView::Right);
    turn.pieces[2].domain = range(0., PI);
    assert!(matches!(
        turn.to_strokes_2d(),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason.contains("interior reversal")
    ));

    let mut missing = draw(&sample(), ProjectionView::Top);
    missing.pieces.pop();
    assert!(matches!(
        missing.to_strokes_2d(),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason.contains("no exactly coincident")
    ));
    let mut partial = draw(&sample(), ProjectionView::Front);
    partial.pieces[2].domain.min = FRAC_PI_2.next_up();
    assert!(matches!(
        partial.to_strokes_2d(),
        Err(BrepV2Error::UnsupportedGeometry { operation: OP, reason }) if reason.contains("exact cardinal")
    ));
}
