use super::*;
use crate::brep::v2::{
    primitives::create_box,
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<ProfileSegment> {
    let p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}
fn pose(p: Vec3) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: p,
        ..Plane::xy()
    })
    .unwrap()
}
fn wall() -> BrepBodyV2 {
    create_planar_srf(
        BodyId("wall".into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., 2.),
                ..Plane::xy()
            },
            outer: rect(0., 0., 6., 4.),
            holes: vec![rect(2., 1., 4., 3.)],
        },
        1e-9,
    )
    .unwrap()
}

#[test]
fn window_preserves_opening_in_planar_hlr() {
    let w = wall();
    let rail = Curve3D::Line {
        start: Vec3::new(-1., 2., 0.),
        end: Vec3::new(7., 2., 0.),
    };
    let view = project_scene("top", DrawingCamera::top(), &[&w], &[("rail", &rail)], None).unwrap();
    let spans: Vec<_> = view
        .strokes
        .iter()
        .filter(|s| s.source == "rail")
        .map(|s| (s.layer, s.points[0][0], s.points.last().unwrap()[0]))
        .collect();
    assert_eq!(
        spans,
        vec![
            (DrawingLayer::Visible, -1., 0.),
            (DrawingLayer::Hidden, 0., 2.),
            (DrawingLayer::Visible, 2., 4.),
            (DrawingLayer::Hidden, 4., 6.),
            (DrawingLayer::Visible, 6., 7.)
        ]
    );
}
#[test]
fn perspective_scales_by_depth_and_cuts_crossing_strokes() {
    let rail = Curve3D::Line {
        start: Vec3::new(1., 0., 0.),
        end: Vec3::new(1., 2., 5.),
    };
    let v = project_scene(
        "current",
        DrawingCamera {
            focal_distance: Some(10.),
            ..DrawingCamera::top()
        },
        &[],
        &[("rail", &rail)],
        None,
    )
    .unwrap();
    assert_eq!(v.strokes[0].points, vec![[1., 0.], [2., 4.]]);
}
#[test]
fn shifted_sixty_box_building_draws_three_layers() {
    let boxes: Vec<_> = (0..60)
        .map(|i| {
            create_box(
                BodyId(format!("bay-{i}")),
                pose(Vec3::new(
                    3. * (i % 10) as f64 + 0.15,
                    3. * (i / 10) as f64 + 0.23,
                    0.,
                )),
                2.,
                2.,
                3.,
            )
            .unwrap()
        })
        .collect();
    let refs = boxes.iter().collect::<Vec<_>>();
    let v = project_scene(
        "iso",
        DrawingCamera::isometric(),
        &refs,
        &[],
        Some(Plane {
            origin: Vec3::new(0., 0., 1.5),
            ..Plane::xy()
        }),
    )
    .unwrap();
    for role in [
        DrawingLayer::Visible,
        DrawingLayer::Hidden,
        DrawingLayer::Section,
    ] {
        assert!(v.strokes.iter().any(|s| s.layer == role), "{role:?}");
    }
    assert_eq!(
        v.strokes
            .iter()
            .filter(|s| s.layer == DrawingLayer::Section)
            .count(),
        240
    );
}

#[test]
fn hidden_line_changes_at_interior_depth_crossing() {
    let roof = create_planar_srf(
        BodyId("roof".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: rect(-4., -2., 4., 2.),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap();
    let r = Curve3D::Line {
        start: Vec3::new(-2., 0., -1.),
        end: Vec3::new(2., 0., 1.),
    };
    let v = project_scene("top", DrawingCamera::top(), &[&roof], &[("r", &r)], None).unwrap();
    let spans: Vec<_> = v
        .strokes
        .iter()
        .filter(|s| s.source == "r")
        .map(|s| (s.layer, s.points.clone()))
        .collect();
    assert_eq!(
        spans,
        vec![
            (DrawingLayer::Hidden, vec![[-2., 0.], [0., 0.]]),
            (DrawingLayer::Visible, vec![[0., 0.], [2., 0.]])
        ]
    );
}
#[test]
fn perspective_near_eye_clips_line_instead_of_flipping_its_far_endpoint() {
    let cam = DrawingCamera {
        focal_distance: Some(5.),
        ..DrawingCamera::top()
    };
    let r = Curve3D::Line {
        start: Vec3::new(1., 0., 0.),
        end: Vec3::new(1., 0., 7.),
    };
    let v = project_scene("current", cam, &[], &[("r", &r)], None).unwrap();
    assert_eq!(v.strokes.len(), 1);
    assert_eq!(v.strokes[0].points[0], [1., 0.]);
    assert!(v.strokes[0].points[1][0] > 1000. && v.strokes[0].points[1][0].is_finite());
}
#[test]
fn coplanar_roof_cut_does_not_duplicate_its_four_outline_segments() {
    let b = create_box(BodyId("box".into()), pose(Vec3::zero()), 3., 2., 1.).unwrap();
    let v = project_scene(
        "top",
        DrawingCamera::top(),
        &[&b],
        &[],
        Some(Plane {
            origin: Vec3::new(0., 0., 1.),
            ..Plane::xy()
        }),
    )
    .unwrap();
    assert_eq!(
        v.strokes
            .iter()
            .filter(|s| s.layer == DrawingLayer::Section)
            .count(),
        4
    );
}

#[test]
fn axial_cylinder_front_and_back_rims_retain_different_ink_and_no_seam() {
    use crate::brep::v2::primitives::create_cylinder;
    let b = create_cylinder(BodyId("column".into()), pose(Vec3::zero()), 2., 4.).unwrap();
    let v = project_scene("top", DrawingCamera::top(), &[&b], &[], None).unwrap();
    let count = |layer| v.strokes.iter().filter(|s| s.layer == layer).count();
    assert_eq!(count(DrawingLayer::Visible), 1);
    assert_eq!(count(DrawingLayer::Hidden), 1);
    for s in v.strokes {
        assert!(s.points.len() > 32);
        assert!(s.points[0][0].hypot(s.points[0][1]) > 1.999999);
    }
}
#[test]
fn sphere_top_has_one_physical_outline_not_equator_seam_or_hidden_chord() {
    use crate::brep::v2::primitives::create_sphere;
    let b = create_sphere(BodyId("dome".into()), pose(Vec3::zero()), 2.).unwrap();
    let v = project_scene("top", DrawingCamera::top(), &[&b], &[], None).unwrap();
    assert_eq!(
        v.strokes.len(),
        1,
        "outline(s): {:?}",
        v.strokes
            .iter()
            .map(|s| (s.layer, s.edge.as_ref(), s.points.len()))
            .collect::<Vec<_>>()
    );
    assert_eq!(v.strokes[0].layer, DrawingLayer::Visible);
}

#[test]
fn spatial_spline_that_crosses_chord_at_all_quarters_keeps_its_real_excursions() {
    // y=100 * t(t-1/4)(t-1/2)(t-3/4)(t-1), written as quintic Bernstein
    // control ordinates: regular midpoint and quarter probes would all read zero.
    let c = Curve3D::NurbsCurve {
        curve: crate::NurbsCurve {
            degree: 5,
            knots: [vec![0.; 6], vec![1.; 6]].concat(),
            closed: false,
            control_points: [0., 1.875, -4.0625, 4.0625, -1.875, 0.]
                .into_iter()
                .enumerate()
                .map(|(i, y)| crate::ControlPoint::new(Vec3::new(i as f64 / 5., y, 0.), 1.))
                .collect(),
        },
    };
    let view = project_scene("top", DrawingCamera::top(), &[], &[("ridge", &c)], None).unwrap();
    assert_eq!(view.strokes.len(), 1);
    let pts = &view.strokes[0].points;
    assert!(pts.len() > 20);
    assert!(pts.iter().map(|p| p[1].abs()).fold(0., f64::max) > 0.3);
}

#[test]
fn tangent_switch_preserves_the_shared_native_sphere_equator_on_request() {
    use crate::brep::v2::primitives::create_sphere;
    let b = create_sphere(BodyId("dome".into()), pose(Vec3::zero()), 2.).unwrap();
    let views = |on| {
        project_placed_scene_with_options(
            "front",
            DrawingCamera::front(),
            &[("dome", &b, geometry::ID)],
            &[],
            None,
            on,
        )
        .unwrap()
    };
    let edge = b.edges[0].id.0.as_str();
    assert!(!views(false)
        .strokes
        .iter()
        .any(|s| s.edge.as_deref() == Some(edge)));
    assert!(views(true)
        .strokes
        .iter()
        .any(|s| s.edge.as_deref() == Some(edge)));
}

#[test]
fn from_inside_a_dome_the_wall_hides_an_exterior_datum_beyond_the_equator_projection() {
    use crate::brep::v2::primitives::create_sphere;
    let b = create_sphere(BodyId("dome".into()), pose(Vec3::zero()), 2.).unwrap();
    let rail = Curve3D::Line {
        start: Vec3::new(8., 0., -1.),
        end: Vec3::new(10., 0., -1.),
    };
    let camera = DrawingCamera {
        focal_distance: Some(1.),
        ..DrawingCamera::top()
    };
    let v = project_scene("interior", camera, &[&b], &[("outside", &rail)], None).unwrap();
    let spans = v
        .strokes
        .iter()
        .filter(|s| s.source == "outside")
        .collect::<Vec<_>>();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].layer, DrawingLayer::Hidden);
}
