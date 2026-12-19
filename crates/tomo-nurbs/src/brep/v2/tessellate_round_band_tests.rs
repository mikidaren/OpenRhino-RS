use super::*;
use crate::brep::v2::{fillet::edge_fillet::fillet_edge, primitives::create_cylinder};
use std::collections::{BTreeMap, BTreeSet};

fn model(lo: f64, hi: f64) -> BrepBodyV2 {
    let mut body = create_cylinder(
        BodyId("pipe".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        5.,
    )
    .unwrap();
    for (r, z, id) in [(lo, 0., "lo blend"), (hi, 5., "hi blend")] {
        if r > 0. {
            let e = body
                .edges
                .iter()
                .find(|e| matches!(e.curve, Curve3D::Circle {frame,..} if frame.origin.z==z))
                .unwrap();
            body = fillet_edge(&body, &e.id, r, FaceId(id.into()), 1e-9)
                .unwrap()
                .body;
        }
    }
    body
}
fn point_key(p: [f32; 3]) -> [u32; 3] {
    p.map(|v| if v == 0. { 0 } else { v.to_bits() })
}

#[test]
fn round_display_all_faces_true_extreme_disks_and_crack_free_analytic_seams() {
    for (lo, hi) in [(0., 0.25), (0.375, 0.), (0.375, 0.25), (0.005, 0.005)] {
        let mut body = model(lo, hi);
        // No dependency on face/edge table ordering or accidental IDs.
        body.faces.rotate_left(2);
        body.edges.reverse();
        let d = crate::brep::v2::tessellate::tessellate(&body, 1e-3).unwrap();
        let m = &d.mesh;
        assert_eq!(
            d.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            body.faces.iter().map(|f| &f.id).collect()
        );
        assert_eq!(
            d.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            body.edges.iter().map(|e| &e.id).collect()
        );
        assert_eq!(d.triangle_face_ids.len() * 3, m.indices.len());
        assert_eq!(d.edge_segment_ids.len() * 2, m.edges.len());
        check_draw_triangles(m).unwrap();

        // Welding includes edge sampling, not just face/cap triangulation.
        let mut edges = BTreeMap::<_, usize>::new();
        let mut owner_indices = BTreeMap::<_, BTreeSet<_>>::new();
        for (q, owner) in m.indices.chunks_exact(3).zip(&d.triangle_face_ids) {
            let points = [q[0], q[1], q[2]].map(|i| point_key(m.positions[i as usize]));
            owner_indices
                .entry(owner)
                .or_default()
                .extend(q.iter().copied());
            for i in 0..3 {
                let mut pair = [points[i], points[(i + 1) % 3]];
                pair.sort();
                *edges.entry(pair).or_default() += 1;
            }
        }
        assert!(
            edges.values().all(|&count| count == 2),
            "{lo},{hi}: open or non-manifold displayed edge"
        );
        for w in m.edges.chunks_exact(2) {
            let mut pair = [point_key(w[0]), point_key(w[1])];
            pair.sort();
            assert_eq!(
                edges.get(&pair),
                Some(&2),
                "{lo},{hi}: wire doesn't match surface vertices"
            );
        }
        let cy = body
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
            .unwrap();
        for (r, z, top) in [(lo, 0., false), (hi, 5., true)] {
            let cap = body
                .faces
                .iter()
                .find(|f| matches!(f.surface,Surface3D::Plane{frame} if frame.origin.z==z))
                .unwrap();
            let c = &owner_indices[&cap.id];
            let points: Vec<_> = c.iter().map(|&i| m.positions[i as usize]).collect();
            assert!(points.iter().all(|p| p[2] == z as f32));
            let max = points.iter().fold(0f32, |m, p| m.max(p[0]));
            assert_eq!(max, (2. - r) as f32);
            if r > 0. {
                let face = body
                    .faces
                    .iter()
                    .find(|f| {
                        matches!(f.surface, Surface3D::Torus { .. }) && (f.domain.v.max > 0.) == top
                    })
                    .unwrap();
                let ids = &owner_indices[&face.id];
                assert!(ids.intersection(c).count() >= 4);
                assert!(ids.intersection(&owner_indices[&cy.id]).count() >= 4);
                assert!(ids
                    .iter()
                    .any(|&i| m.positions[i as usize][2].abs() != z as f32
                        && m.normals[i as usize][2].abs() > 0.01));
            }
        }
    }
}
#[test]
fn round_display_rejects_bad_inputs_budgets_and_refines_both_parameter_axes() {
    let body = model(0.375, 0.25);
    let coarse = crate::brep::v2::tessellate::tessellate(&body, 0.02).unwrap();
    let fine = crate::brep::v2::tessellate::tessellate(&body, 0.001).unwrap();
    assert!(fine.mesh.indices.len() > coarse.mesh.indices.len());
    let seam = body
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Arc { .. }))
        .unwrap();
    let count = |d: BodyDisplay| {
        d.edge_segment_ids
            .iter()
            .filter(|id| **id == seam.id)
            .count()
    };
    assert!(count(fine) > count(coarse));
    assert!(
        matches!(crate::brep::v2::tessellate::tessellate(&body,1e-13),Err(BrepV2Error::UnsupportedDegeneracy{reason,..}) if reason.contains("budget"))
    );
    assert!(matches!(
        crate::brep::v2::tessellate::tessellate(&body, f64::NAN),
        Err(BrepV2Error::InvalidParameter { .. })
    ));
    let mut invalid = body;
    invalid
        .faces
        .iter_mut()
        .find(|f| matches!(f.surface, Surface3D::Torus { .. }))
        .unwrap()
        .orientation = Orientation::Reversed;
    assert!(crate::brep::v2::tessellate::tessellate(&invalid, 0.02).is_err());
}
