use super::*;
use crate::brep::body::split::{Entity, Half, Origin, Successors};

pub(super) fn all_ids(a: &Archive) -> BTreeMap<String, Entity> {
    let mut out = BTreeMap::from([(a.shell.id.clone(), Entity::Shell)]);
    out.extend(a.vertices.iter().map(|v| (v.id.clone(), Entity::Vertex)));
    out.extend(a.edges.iter().map(|e| (e.id.clone(), Entity::Edge)));
    out.extend(a.coedges.iter().map(|c| (c.id.clone(), Entity::Coedge)));
    out.extend(a.loops.iter().map(|r| (r.id.clone(), Entity::Loop)));
    out.extend(a.faces.iter().map(|f| (f.id.clone(), Entity::Face)));
    out
}

fn edges(a: &Archive, face: &str) -> BTreeSet<Id> {
    let f = a.faces.iter().find(|f| f.id == face).unwrap();
    let mut ids = BTreeSet::new();
    for lid in &f.loops {
        let start = &a.loops.iter().find(|r| r.id == *lid).unwrap().first;
        let mut current = start;
        loop {
            let c = a.coedges.iter().find(|c| c.id == *current).unwrap();
            assert!(ids.insert(c.edge.clone()));
            current = &c.next;
            if current == start {
                break;
            }
        }
    }
    ids
}

#[test]
fn split_double_slab_tracks_every_occurrence_after_reordering_and_reopening() {
    let (s, c) = 37_f64.to_radians().sin_cos();
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e8, -1e8, 1e6),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::unit_z(),
        normal: Vec3::new(s, -c, 0.),
    })
    .unwrap();
    let body = BrepBody::create_profile_rings(
        "school",
        &[
            [0., 0.],
            [8., 0.],
            [8., 6.],
            [5., 6.],
            [5., 2.],
            [3., 2.],
            [3., 6.],
            [0., 6.],
        ],
        &[
            &[[1., 1.], [2., 1.], [2., 3.], [1., 3.]],
            &[[6., 2.], [7., 2.], [7., 5.], [6., 5.]],
        ],
        0.2,
        pose,
    )
    .unwrap();
    let mut raw = json!(body);
    let ids = all_ids(&body.0)
        .into_keys()
        .enumerate()
        .map(|(i, id)| (id, format!("opaque:{i}")))
        .collect();
    rename(&mut raw, &ids);
    let original: BrepBody = from_value(raw.clone()).unwrap();
    let expected = original.split_at_height(0.08, "lo", "hi").unwrap().history;
    for k in ["vertices", "edges", "coedges", "loops", "faces"] {
        raw[k].as_array_mut().unwrap().reverse();
    }
    raw["shell"]["faces"].as_array_mut().unwrap().rotate_left(1);
    for face in raw["faces"].as_array_mut().unwrap() {
        face["loops"].as_array_mut().unwrap().reverse();
    }
    for r in raw["loops"].as_array_mut().unwrap() {
        let c = original
            .0
            .coedges
            .iter()
            .find(|c| c.id == r["first"].as_str().unwrap())
            .unwrap();
        r["first"] = json!(c.next);
    }
    let input: BrepBody = from_value(raw.clone()).unwrap();
    let result = input.split_at_height(0.08, "lo", "hi").unwrap();
    assert_eq!(json!(input), raw);
    let h = &result.history;
    assert_eq!(*h, expected);
    assert_eq!((h.before.len(), h.after.len()), (217, 434));
    assert_eq!(
        h.before[input.shell_id()],
        Successors::Split {
            lower: "lo".into(),
            upper: "hi".into()
        }
    );
    assert_eq!(
        h.before[input.top_face_id()],
        Successors::Preserved(Half::Upper)
    );
    assert_eq!(result.upper.top_face_id(), input.top_face_id());
    let base = &input
        .0
        .faces
        .iter()
        .find(|f| f.id != input.top_face_id() && f.loops.len() == 3)
        .unwrap()
        .id;
    assert_eq!(h.before[base], Successors::Preserved(Half::Lower));
    let mut walls = 0;
    for (old, kind) in all_ids(&input.0) {
        match &h.before[&old] {
            Successors::Preserved(side) => {
                assert_eq!(h.after[&old], (*side, kind, Origin::Preserved))
            }
            Successors::Split { lower, upper } => {
                assert!(!h.after.contains_key(&old));
                for (side, new, part) in [
                    (Half::Lower, lower, &result.lower),
                    (Half::Upper, upper, &result.upper),
                ] {
                    assert_eq!(
                        h.after[new],
                        (
                            side,
                            kind,
                            Origin::Fragment {
                                source: old.clone()
                            }
                        )
                    );
                    if kind == Entity::Face {
                        // Same wall (including openings), not just any pair of new faces.
                        let rim = edges(&input.0, &old);
                        let child = edges(&part.0, new);
                        assert_eq!(rim.intersection(&child).count(), 1);
                        for e in rim {
                            if let Successors::Split { lower, upper } = &h.before[&e] {
                                assert!(child.contains(if side == Half::Lower {
                                    lower
                                } else {
                                    upper
                                }));
                            }
                        }
                        assert_eq!(
                            part.resize_face(&old, 0.01).unwrap_err(),
                            PrismError::UnknownFace
                        );
                    }
                }
                if kind == Entity::Face {
                    walls += 1;
                }
            }
        }
    }
    assert_eq!(walls, 16);
    let source = input.display().unwrap();
    let mut cuts = BTreeSet::new();
    for (part, side, volume, normal) in [
        (&result.lower, Half::Lower, 2.8, 1.),
        (&result.upper, Half::Upper, 4.2, -1.),
    ] {
        let reopened: BrepBody =
            serde_json::from_str(&serde_json::to_string(part).unwrap()).unwrap();
        let display = reopened.display().unwrap();
        assert!((display.volume - volume).abs() < 1e-12);
        assert_eq!(display.triangle_face_ids.len(), 68);
        let mut created = 0;
        let mut cut = None;
        for (id, kind) in all_ids(&reopened.0) {
            let (child, k, origin) = &h.after[&id];
            assert_eq!((*child, *k), (side, kind));
            if *origin == Origin::Created {
                assert!(!h.before.contains_key(&id));
                created += 1;
                if kind == Entity::Face {
                    assert!(cut.replace(id).is_none());
                }
            }
        }
        assert_eq!(created, 68);
        let cap = cut.unwrap();
        assert!(cuts.insert(cap.clone()));
        assert_eq!(edges(&reopened.0, &cap).len(), 16);
        // Use the original trimmed footprint as a display regression oracle
        // only. Both holes and the notch must survive, not just the net area.
        let footprint = |d: &PlacedDisplay, id: &str| {
            d.local_mesh
                .indices
                .chunks_exact(3)
                .zip(&d.triangle_face_ids)
                .filter(|(_, owner)| *owner == id)
                .flat_map(|(t, _)| {
                    t.iter().map(|&i| {
                        let [x, y, _] = d.local_mesh.positions[i as usize];
                        [x, y]
                    })
                })
                .collect::<Vec<_>>()
        };
        let reference = if side == Half::Lower {
            input.top_face_id()
        } else {
            base
        };
        assert_eq!(footprint(&display, &cap), footprint(&source, reference));
        let mut area = 0.;
        let mut triangles = 0;
        let mesh = display.local_mesh;
        for (t, id) in mesh.indices.chunks_exact(3).zip(&display.triangle_face_ids) {
            if *id != cap {
                continue;
            }
            triangles += 1;
            let [a, b, c] = std::array::from_fn(|i| Vec3::from_f32(mesh.positions[t[i] as usize]));
            area += (b - a).cross(c - a).z / 2.;
            for p in [a, b, c] {
                let expected = pose.world_point(Vec3::new(p.x, p.y, 0.08)).unwrap();
                assert!(
                    reopened
                        .placement()
                        .world_point(p)
                        .unwrap()
                        .distance(expected)
                        < 3e-8
                );
            }
        }
        assert_eq!((triangles, area), (18, normal * 35.));
        assert!(reopened.resize_face(reopened.top_face_id(), 0.01).is_ok());
    }
}

#[test]
fn reject_collisions_collapse_and_unrepresentable_cut_without_touching_input() {
    let b = BrepBody::create_box("box", [1.; 3], frame()).unwrap();
    let original = json!(b);
    for z in [f64::NAN, f64::INFINITY, -0.2, 0., 1e-10, 1. - 1e-10, 1., 2.] {
        assert!(b.split_at_height(z, "a", "b").is_err());
    }
    for (a, c) in [("box", "b"), ("a", "a"), ("a", ""), ("a", "b/id")] {
        assert_eq!(
            b.split_at_height(0.5, a, c).unwrap_err(),
            PrismError::InvalidShellId
        );
    }
    let mut raw = original.clone();
    rename(
        &mut raw,
        &BTreeMap::from([(b.top_face_id().to_owned(), "a/cut/42".into())]),
    );
    let other: BrepBody = from_value(raw).unwrap();
    assert_eq!(
        other.split_at_height(0.5, "a", "b").unwrap_err(),
        PrismError::InvalidShellId
    );
    let far = b.translated(Vec3::new(0., 0., 1e8)).unwrap();
    assert_eq!(
        far.split_at_height(1e-5, "a", "b").unwrap_err(),
        PrecisionLoss
    );
    let split = b.split_at_height(0.25, "a", "b").unwrap();
    assert_eq!(
        (split.lower.volume().unwrap(), split.upper.volume().unwrap()),
        (0.25, 0.75)
    );
    assert!(split.upper.split_at_height(0.25, "c", "d").is_ok());
    assert_eq!(json!(b), original);
}
