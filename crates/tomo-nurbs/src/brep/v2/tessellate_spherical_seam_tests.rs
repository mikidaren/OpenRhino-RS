use super::*;
use crate::brep::v2::{
    fillet::edge_chain::fillet_edge_chain,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, EdgeId, FaceId, RigidPlacement,
};
use std::collections::{BTreeMap, BTreeSet};

fn model(r: f64, l: f64, h: f64, placed: bool) -> BrepBodyV2 {
    let line = |start, end| ProfileSegment::Line { start, end };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            line([0., 0.], [l, 0.]),
            ProfileSegment::Arc {
                center: [l, r],
                radius: r,
                start_angle: -Q,
                sweep_angle: Q,
            },
            line([l + r, r], [0., r]),
            line([0., r], [0., 0.]),
        ],
        holes: vec![],
    };
    let mut body = create_extrude_profile(
        BodyId("view-actual-edge-trim".into()),
        &profile,
        Vec3::new(0., 0., h),
        1e-8,
    )
    .unwrap();
    if placed {
        body.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(34., -21., 80.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        })
        .unwrap();
    }
    let a = body
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve,Curve3D::Line{start,end}
        if start==Vec3::new(0.,0.,h) && end==Vec3::new(l,0.,h))
        })
        .unwrap();
    let c = body
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve,Curve3D::Arc{frame,..}
        if frame.origin==Vec3::new(l,r,h))
        })
        .unwrap();
    fillet_edge_chain(
        &body,
        &[a.id.clone(), c.id.clone()],
        r,
        FaceId("actual-view-blend".into()),
        1e-8,
    )
    .unwrap()
    .body
}

type Key = [u32; 3];
fn undirected(a: Key, b: Key) -> (Key, Key) {
    (a.min(b), a.max(b))
}
fn normals_on_support(f: &Face, p: Vec3) -> (Vec3, f64) {
    let radial = |fr: Plane, p: Vec3, r: f64| {
        let d = p - fr.origin;
        let q = d - fr.normal * d.dot(fr.normal);
        (q.normalize(), (q.length() - r).abs())
    };
    match f.surface {
        Surface3D::Plane { frame } => {
            let n = if f.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            };
            (n, (p - frame.origin).dot(n).abs())
        }
        Surface3D::Sphere { frame, radius } => {
            let d = p - frame.origin;
            (d.normalize(), (d.length() - radius).abs())
        }
        Surface3D::Cylinder { frame, radius } => radial(frame, p, radius),
        Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, radius, .. },
            ..
        } => radial(frame, p, radius),
        _ => panic!("nonanalytic view support"),
    }
}

#[test]
fn wave_b_spherical_seam_view_closes_actual_command_with_true_picking_and_unique_pole() {
    for (r, l, h, placed, tol) in [(1., 4., 3., false, 0.002), (0.5, 2.5, 1.75, true, 0.001)] {
        let b = model(r, l, h, placed);
        let d = super::super::tessellate(&b, tol).unwrap();
        assert_eq!(d.placement, b.placement);
        assert_eq!(d.mesh.positions.len(), d.mesh.normals.len());
        assert_eq!(d.mesh.indices.len() / 3, d.triangle_face_ids.len());
        assert_eq!(
            d.triangle_face_ids.iter().cloned().collect::<BTreeSet<_>>(),
            b.faces.iter().map(|f| f.id.clone()).collect()
        );
        let faces = b
            .faces
            .iter()
            .map(|f| (&f.id, f))
            .collect::<BTreeMap<_, _>>();
        let mut welded = BTreeMap::<_, Vec<(&FaceId, bool, u32, u32)>>::new();
        let sphere = b
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Sphere { .. }))
            .unwrap();
        let pole = packed_key(Vec3::new(l, r, h).to_f32());
        let mut pole_draw_ids = BTreeSet::new();
        for (tri, id) in d.mesh.indices.chunks_exact(3).zip(&d.triangle_face_ids) {
            let xyz = std::array::from_fn::<_, 3, _>(|i| d.mesh.positions[tri[i] as usize]);
            let key = xyz.map(packed_key);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                welded.entry(undirected(key[i], key[j])).or_default().push((
                    id,
                    key[i] < key[j],
                    tri[i],
                    tri[j],
                ));
            }
            let p = xyz.map(Vec3::from_f32);
            let f = faces[id];
            for (k, p) in p.iter().enumerate() {
                let n = Vec3::from_f32(d.mesh.normals[tri[k] as usize]);
                let (expected, err) = normals_on_support(f, *p);
                assert!(n.dot(expected) > 0.99999);
                assert!(err < tol * 0.25);
                if *id == sphere.id && key[k] == pole {
                    pole_draw_ids.insert(tri[k]);
                }
            }
            // Interior barycentric samples bound radial/planar deviation.
            for (a, c) in [
                (0.33, 0.33),
                (0.15, 0.15),
                (0.8, 0.1),
                (0.1, 0.8),
                (0.49, 0.49),
            ] {
                let q = p[0] * (1. - a - c) + p[1] * a + p[2] * c;
                assert!(normals_on_support(f, q).1 < tol * 0.5);
            }
        }
        assert_eq!(pole_draw_ids.len(), 1);
        assert!(welded.values().all(|s| s.len() == 2 && s[0].1 != s[1].1));
        let mut expected = BTreeMap::<&EdgeId, BTreeSet<&FaceId>>::new();
        for f in &b.faces {
            for c in face_coedges(&b, f).unwrap() {
                expected.entry(&c.edge).or_default().insert(&f.id);
            }
        }
        let mut authored_segments = BTreeSet::new();
        assert_eq!(d.mesh.edges.len(), d.edge_segment_ids.len() * 2);
        for (coords, id) in d.mesh.edges.chunks_exact(2).zip(&d.edge_segment_ids) {
            let key = undirected(packed_key(coords[0]), packed_key(coords[1]));
            assert!(authored_segments.insert(key));
            let pair = &welded[&key];
            assert_eq!(
                pair.iter().map(|(f, _, _, _)| *f).collect::<BTreeSet<_>>(),
                expected[id]
            );
            if pair.iter().any(|(f, _, _, _)| **f == sphere.id)
                && pair
                    .iter()
                    .all(|(f, _, _, _)| !matches!(faces[*f].surface, Surface3D::Plane { .. }))
            {
                assert!(
                    pair[0].2 == pair[1].3 && pair[0].3 == pair[1].2,
                    "G1 seam did not reuse the packed drawing vertices"
                );
            }
        }
        assert_eq!(
            authored_segments,
            welded
                .into_iter()
                .filter_map(|(k, uses)| (uses[0].0 != uses[1].0).then_some(k))
                .collect()
        );
        let twice = super::super::tessellate(&b, tol).unwrap();
        assert_eq!(d.mesh.indices, twice.mesh.indices);
        assert_eq!(d.mesh.positions, twice.mesh.positions);
        assert_eq!(d.triangle_face_ids, twice.triangle_face_ids);
        assert_eq!(d.edge_segment_ids, twice.edge_segment_ids);
    }
}

#[test]
fn wave_b_spherical_seam_view_excessive_resolution_and_packed_alias_fail_closed() {
    let b = model(1., 4., 3., false);
    assert!(matches!(
        super::super::tessellate(&b, 1e-9),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "tessellate",
            ..
        })
    ));
    let mut view = View::new(&b, 1e-3);
    view.unique(Vec3::new(4., 1., 3.)).unwrap();
    assert!(view.unique(Vec3::new(4. + 1e-12, 1., 3.)).is_err());
    // Display does not imply mass-property support (and cannot silently
    // convert the bounded sphere face into a full spherical primitive).
    assert!(matches!(
        crate::brep::v2::measure::measure(&b),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "measure",
            ..
        })
    ));
}
