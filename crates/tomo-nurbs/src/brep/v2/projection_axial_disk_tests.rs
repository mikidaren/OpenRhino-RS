use super::*;
use crate::brep::v2::{
    primitives::create_cylinder,
    projection::{project_body_edges_exact, ProjectionView},
    RigidPlacement, VertexId,
};

fn cylinder() -> BrepBodyV2 {
    create_cylinder(
        BodyId("column".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        4.,
    )
    .unwrap()
}
fn line(start: [f64; 3], end: [f64; 3]) -> ProjectedEdge {
    ProjectedEdge {
        body: BodyId("trace".into()),
        edge: EdgeId("line".into()),
        start: VertexId("a".into()),
        end: VertexId("b".into()),
        domain: ParameterRange { min: 0., max: 1. },
        curve: ProjectedCurve::Line { start, end },
    }
}
fn top() -> ProjectionFrame {
    ProjectionFrame::new(ProjectionView::Top).unwrap()
}

#[test]
fn axial_disk_all_covering_caps_and_tangency() {
    let col = cylinder();
    for (z, owners) in [(-1., 2), (0., 1), (2., 1), (4., 0), (5., 0)] {
        let edge = line([-4., 0., z], [4., 0., z]);
        let rows =
            classify_projected_edges(&[edge], std::slice::from_ref(&col), &top(), 1e-9).unwrap();
        if owners == 0 {
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].visibility, Visibility::Visible);
            continue;
        }
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows.iter()
                .map(|s| (s.interval.min, s.interval.max, s.occluders.len()))
                .collect::<Vec<_>>(),
            [(0., 0.25, 0), (0.25, 0.75, owners), (0.75, 1., 0)]
        );
        assert!(rows[1].occluders.iter().all(|o| o.body == col.id
            && col
                .faces
                .iter()
                .any(|f| f.id == o.face && matches!(f.surface, Surface3D::Plane { .. }))));
    }
    let rows =
        classify_projected_edges(&[line([-4., 2., -1.], [4., 2., -1.])], &[col], &top(), 1e-9)
            .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].visibility, Visibility::Visible);
}
#[test]
fn axial_disk_refuses_nonrepresentable_roots_not_irrelevant_intersections() {
    let col = cylinder();
    let c = std::slice::from_ref(&col);
    assert!(matches!(
        classify_projected_edges(&[line([-4., 1., -1.], [4., 1., -1.])], c, &top(), 1e-9),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    assert!(matches!(
        classify_projected_edges(&[line([-3., 0., -1.], [3., 0., -1.])], c, &top(), 1e-9),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let entirely_inside =
        classify_projected_edges(&[line([-1., 1., -1.], [1., 1., -1.])], c, &top(), 1e-9).unwrap();
    assert_eq!(entirely_inside.len(), 1);
    assert_eq!(entirely_inside[0].visibility, Visibility::Hidden);
    // Intersections exist in xy but the source stays in front.
    let front =
        classify_projected_edges(&[line([-4., 1., 6.], [4., 1., 5.])], c, &top(), 1e-9).unwrap();
    assert_eq!(front.len(), 1);
    assert_eq!(front[0].visibility, Visibility::Visible);
}
#[test]
fn axial_disk_own_rims_keep_master_ids_and_stable_depth_ownership() {
    let col = cylinder();
    let v = top();
    let rims = project_body_edges_exact(&col, &v, 1e-9)
        .unwrap()
        .into_iter()
        .filter(|e| matches!(e.curve, ProjectedCurve::Conic { .. }))
        .collect::<Vec<_>>();
    assert_eq!(rims.len(), 2);
    let rows = classify_projected_edges(&rims, std::slice::from_ref(&col), &v, 1e-9).unwrap();
    assert_eq!(rows.len(), 2);
    for e in rims {
        let ProjectedCurve::Conic { center, .. } = e.curve else {
            unreachable!()
        };
        let s = rows.iter().find(|s| s.edge == e.edge).unwrap();
        assert_eq!(s.interval, e.domain);
        assert_eq!(s.occluders.len(), usize::from(center[2] == 0.));
    }
}
