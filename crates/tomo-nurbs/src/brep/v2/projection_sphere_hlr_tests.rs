use super::*;
use crate::brep::v2::{
    primitives::create_sphere,
    projection::{ProjectedCurve, ProjectedEdge, ProjectionView},
    RigidPlacement, VertexId,
};

fn ball(r: f64) -> BrepBodyV2 {
    create_sphere(
        BodyId("sphere".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        r,
    )
    .unwrap()
}
fn line(start: [f64; 3], end: [f64; 3]) -> ProjectedEdge {
    ProjectedEdge {
        body: BodyId("trace".into()),
        edge: EdgeId("line".into()),
        start: VertexId("a".into()),
        end: VertexId("b".into()),
        domain: UNIT,
        curve: ProjectedCurve::Line { start, end },
    }
}
fn view(v: ProjectionView) -> ProjectionFrame {
    ProjectionFrame::new(v).unwrap()
}
fn classify(
    body: &BrepBodyV2,
    edge: &ProjectedEdge,
    frame: &ProjectionFrame,
) -> R<Vec<VisibilitySpan>> {
    classify_projected_edges(
        std::slice::from_ref(edge),
        std::slice::from_ref(body),
        frame,
        1e-9,
    )
}
fn intervals(spans: &[VisibilitySpan]) -> Vec<(f64, f64, usize)> {
    spans
        .iter()
        .map(|s| (s.interval.min, s.interval.max, s.occluders.len()))
        .collect()
}
fn face(body: &BrepBodyV2, band: ParameterRange) -> FaceId {
    body.faces
        .iter()
        .find(|f| f.domain.v == band)
        .unwrap()
        .id
        .clone()
}

#[test]
fn analytic_sphere_front_and_back_have_real_hemisphere_owners() {
    let body = ball(2.);
    let top = view(ProjectionView::Top);
    let behind = line([-4., 0., -3.], [4., 0., -3.]);
    let spans = classify(&body, &behind, &top).unwrap();
    assert_eq!(
        intervals(&spans),
        [(0., 0.25, 0), (0.25, 0.75, 2), (0.75, 1., 0)]
    );
    let mut want = vec![face(&body, UPPER), face(&body, LOWER)];
    want.sort();
    assert_eq!(
        spans[1]
            .occluders
            .iter()
            .map(|o| o.face.clone())
            .collect::<Vec<_>>(),
        want
    );
    assert!(spans[1].occluders.iter().all(|o| o.body == body.id));
    assert!(spans
        .iter()
        .all(|s| s.body == behind.body && s.edge == behind.edge));
    let equatorial = line([-4., 0., 0.], [4., 0., 0.]);
    let spans = classify(&body, &equatorial, &top).unwrap();
    assert_eq!(
        intervals(&spans),
        [(0., 0.25, 0), (0.25, 0.75, 1), (0.75, 1., 0)]
    );
    assert_eq!(spans[1].occluders[0].face, face(&body, UPPER));
    let bottom = view(ProjectionView::Bottom);
    let spans = classify(&body, &equatorial, &bottom).unwrap();
    assert_eq!(spans[1].occluders[0].face, face(&body, LOWER));

    let mut reorder = body.clone();
    reorder.faces.reverse();
    assert_eq!(
        classify(&reorder, &equatorial, &top).unwrap(),
        classify(&body, &equatorial, &top).unwrap()
    );
}

#[test]
fn analytic_sphere_depth_crossings_not_just_screen_radius() {
    let top = view(ProjectionView::Top);
    let body = ball(2.);
    // The segment crosses the front sphere at t=1/2 although its entire
    // screen projection is inside the footprint. Qxyz=8*t*t-2.
    let crossing = line([-1., 0., 1.], [1., 0., 3.]);
    let spans = classify(&body, &crossing, &top).unwrap();
    assert_eq!(intervals(&spans), [(0., 0.5, 1), (0.5, 1., 0)]);
    assert_eq!(spans[0].occluders[0].face, face(&body, UPPER));
    let far_cross = line([-1., 0., -1.], [1., 0., -3.]);
    let spans = classify(&body, &far_cross, &top).unwrap();
    assert_eq!(intervals(&spans), [(0., 0.5, 1), (0.5, 1., 2)]);
    // Radius 5, z=3 -> exact depth crossing at x=±4: this is independent
    // of the larger screen-radius ±5 and uses only the actual near face.
    let body = ball(5.);
    let trace = line([-8., 0., 3.], [8., 0., 3.]);
    let rows = classify(&body, &trace, &top).unwrap();
    assert_eq!(
        intervals(&rows),
        [(0., 0.25, 0), (0.25, 0.75, 1), (0.75, 1., 0)]
    );
    assert_eq!(rows[1].occluders[0].face, face(&body, UPPER));
}

#[test]
fn analytic_sphere_side_view_uses_polar_half_plane_not_fake_faces() {
    let body = ball(5.);
    let front = view(ProjectionView::Front);
    for (screen_y, band) in [(-3., LOWER), (3., UPPER)] {
        let edge = line([-8., screen_y, -6.], [8., screen_y, -6.]);
        let spans = classify(&body, &edge, &front).unwrap();
        assert_eq!(
            intervals(&spans),
            [(0., 0.25, 0), (0.25, 0.75, 1), (0.75, 1., 0)]
        );
        assert_eq!(spans[1].occluders[0].face, face(&body, band));
    }
}

#[test]
fn analytic_sphere_tangency_and_unrepresentable_boundaries_fail_closed() {
    let body = ball(2.);
    let top = view(ProjectionView::Top);
    let tangent = line([-4., 2., -3.], [4., 2., -3.]);
    assert_eq!(
        intervals(&classify(&body, &tangent, &top).unwrap()),
        [(0., 1., 0)]
    );
    let depth_tangent = line([-4., 0., 2.], [4., 0., 2.]);
    assert_eq!(
        intervals(&classify(&body, &depth_tangent, &top).unwrap()),
        [(0., 1., 0)]
    );
    let non_dyadic = line([-4., 1., -3.], [4., 1., -3.]);
    assert!(matches!(
        classify(&body, &non_dyadic, &top),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    // The irrational screen-radius roots do not matter for a trace wholly
    // in front. Depth polynomial has no roots here, so keep visible.
    let front = line([-4., 1., 3.], [4., 1., 3.]);
    assert_eq!(
        intervals(&classify(&body, &front, &top).unwrap()),
        [(0., 1., 0)]
    );
    let mut broken = body.clone();
    if let Surface3D::Sphere { radius, .. } = &mut broken.faces[1].surface {
        *radius = radius.next_up();
    }
    assert!(classify(&broken, &front, &top).is_err());
}

#[test]
fn natural_sphere_keeps_its_single_actual_face_and_no_silhouette_id() {
    let mut body = ball(2.);
    body.faces.truncate(1);
    body.faces[0].domain.v = ParameterRange { min: -Q, max: Q };
    body.faces[0].outer_loop = None;
    body.shells[0].faces = vec![body.faces[0].id.clone()];
    body.vertices.clear();
    body.edges.clear();
    body.coedges.clear();
    body.loops.clear();
    validate(&body, 1e-9).unwrap();
    let top = view(ProjectionView::Top);
    let edge = line([-4., 0., -3.], [4., 0., -3.]);
    let spans = classify(&body, &edge, &top).unwrap();
    assert_eq!(
        intervals(&spans),
        [(0., 0.25, 0), (0.25, 0.75, 1), (0.75, 1., 0)]
    );
    assert_eq!(spans[1].occluders[0].face, body.faces[0].id);
    let masters =
        super::super::super::projection::project_body_edges_exact(&body, &top, 1e-9).unwrap();
    assert!(masters.is_empty());
}

// The source master is extracted from genuine persistent cylinder B-Rep
// incidence; the test never constructs a synthetic projected curve ID.
fn actual_rim(
    center: Vec3,
    plane: Plane,
    radius: f64,
    frame: &ProjectionFrame,
) -> (BrepBodyV2, ProjectedEdge) {
    let source = crate::brep::v2::primitives::create_cylinder(
        BodyId("actual circular source".into()),
        RigidPlacement::try_from(Plane {
            origin: center,
            ..plane
        })
        .unwrap(),
        radius,
        1.,
    )
    .unwrap();
    let target = frame.project_point(center).unwrap();
    let edge = crate::brep::v2::projection::project_body_edges_exact(&source, frame, 1e-9)
        .unwrap()
        .into_iter()
        .find(|e| matches!(e.curve,ProjectedCurve::Conic{center,..} if center==target))
        .expect("canonical source body owns the exact lower circular rim");
    assert!(source
        .edges
        .iter()
        .any(|e| e.id == edge.edge && matches!(e.curve, Curve3D::Circle { .. })));
    (source, edge)
}

#[test]
fn sphere_certified_actual_circular_master_has_exact_cardinal_crossings() {
    let top = view(ProjectionView::Top);
    let body = ball(5.);
    let (source, edge) = actual_rim(Vec3::new(4., 0., 0.), Plane::xy(), 3., &top);
    let rows = classify(&body, &edge, &top).unwrap();
    // (4+3cos t)^2 + (3sin t)^2 - 25 = 24 cos t.
    assert_eq!(
        intervals(&rows),
        [(0., Q, 0), (Q, 3. * Q, 1), (3. * Q, TAU, 0)]
    );
    assert_eq!(rows[1].occluders[0].face, face(&body, UPPER));
    assert!(rows
        .iter()
        .all(|s| s.body == source.id && s.edge == edge.edge));
    assert_eq!(edge.domain, FULL);
    let (_, interior) = actual_rim(Vec3::new(0., 0., 3.), Plane::xy(), 3., &top);
    assert_eq!(
        intervals(&classify(&body, &interior, &top).unwrap()),
        [(0., TAU, 1)]
    );
    let (_, on_depth) = actual_rim(Vec3::new(0., 0., 3.), Plane::xy(), 4., &top);
    assert_eq!(
        intervals(&classify(&body, &on_depth, &top).unwrap()),
        [(0., TAU, 0)]
    );
}

#[test]
fn sphere_certified_actual_open_sheet_arc_keeps_authored_domain() {
    use crate::brep::v2::sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment};
    let top = view(ProjectionView::Top);
    let body = ball(5.);
    let source = create_planar_srf(
        BodyId("actual arc source".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: vec![
                ProfileSegment::Arc {
                    center: [4., 0.],
                    radius: 3.,
                    start_angle: 0.,
                    sweep_angle: PI,
                },
                ProfileSegment::Line {
                    start: [1., 0.],
                    end: [7., 0.],
                },
            ],
            holes: vec![],
        },
        1e-9,
    )
    .unwrap();
    let edge = crate::brep::v2::projection::project_body_edges_exact(&source, &top, 1e-9)
        .unwrap()
        .into_iter()
        .find(|e| matches!(e.curve, ProjectedCurve::Conic { .. }))
        .unwrap();
    assert!(source
        .edges
        .iter()
        .any(|e| e.id == edge.edge && matches!(e.curve, Curve3D::Arc { .. })));
    assert_eq!(edge.domain, ParameterRange { min: 0., max: PI });
    let rows = classify(&body, &edge, &top).unwrap();
    assert_eq!(intervals(&rows), [(0., Q, 0), (Q, PI, 1)]);
    assert!(rows
        .iter()
        .all(|s| s.body == source.id && s.edge == edge.edge));
}

#[test]
fn sphere_certified_circle_polar_event_and_noncardinal_refusal() {
    let body = ball(5.);
    let top = view(ProjectionView::Top);
    let (_, noncardinal) = actual_rim(Vec3::new(3., 0., 0.), Plane::xy(), 3., &top);
    assert!(matches!(
        classify(&body, &noncardinal, &top),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let (_, safely_front) = actual_rim(Vec3::new(3., 0., 6.), Plane::xy(), 3., &top);
    assert_eq!(
        intervals(&classify(&body, &safely_front, &top).unwrap()),
        [(0., TAU, 0)]
    );

    let front = view(ProjectionView::Front);
    let (_, side) = actual_rim(Vec3::new(0., 0., 0.), Plane::xz(), 3., &front);
    let rows = classify(&body, &side, &front).unwrap();
    assert_eq!(intervals(&rows), [(0., PI, 1), (PI, TAU, 1)]);
    assert_eq!(rows[0].occluders[0].face, face(&body, UPPER));
    assert_eq!(rows[1].occluders[0].face, face(&body, LOWER));
    let (_, varying_depth) = actual_rim(Vec3::new(0., 0., 0.), Plane::xy(), 3., &front);
    assert!(matches!(
        classify(&body, &varying_depth, &front),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}
