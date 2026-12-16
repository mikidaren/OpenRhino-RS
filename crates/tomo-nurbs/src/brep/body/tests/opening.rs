use super::split_history::all_ids;
use super::*;

fn facade() -> BrepBody {
    let (s, c) = 37_f64.to_radians().sin_cos();
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e8, -1e8, 3.),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::unit_z(),
        normal: Vec3::new(s, -c, 0.),
    })
    .unwrap();
    BrepBody::create_profile(
        "wall",
        &[[0., 0.], [6., 0.], [6., 3.3], [0., 3.3]],
        None,
        0.2,
        pose,
    )
    .unwrap()
}

// Local +Z ray from below both caps, equivalent to the placed world normal.
// Count even hits on triangle edges; ignore faces parallel to the ray.
fn hits(mesh: &tomo_geom::TriMesh, x: f64, y: f64) -> usize {
    mesh.indices
        .chunks_exact(3)
        .filter(|t| {
            let p = |i: usize| Vec3::from_f32(mesh.positions[t[i] as usize]);
            let q = Vec3::new(x, y, -1.);
            let d = [0, 1, 2].map(|i| (p(i) - q).cross(p((i + 1) % 3) - q).z);
            d.iter().sum::<f64>().abs() > 1e-12
                && (d.iter().all(|&v| v >= 0.) || d.iter().all(|&v| v <= 0.))
        })
        .count()
}

#[test]
fn opening_preserves_opaque_handles_reopens_and_resizes_on_a_world_facade() {
    let source = facade();
    let mut raw = json!(source);
    let mut rename_map: BTreeMap<_, _> = all_ids(&source.0)
        .into_keys()
        .filter(|id| id != "wall")
        .enumerate()
        .map(|(i, id)| (id, format!("opaque:{i}")))
        .collect();
    // Deliberately occupy a name in the minting namespace.
    rename_map.insert(source.top_face_id().to_owned(), "wall/opening/0".to_owned());
    rename(&mut raw, &rename_map);
    let normal: BrepBody = from_value(raw.clone()).unwrap();
    let top = normal.top_face_id();
    let cut = |b: &BrepBody| b.open_rect_through(top, [2., 1.], [4., 2.]).unwrap();
    let expected = cut(&normal);
    for k in ["vertices", "edges", "coedges", "loops", "faces"] {
        raw[k].as_array_mut().unwrap().reverse();
    }
    raw["shell"]["faces"].as_array_mut().unwrap().rotate_left(1);
    for r in raw["loops"].as_array_mut().unwrap() {
        let c = normal
            .0
            .coedges
            .iter()
            .find(|c| c.id == r["first"])
            .unwrap();
        r["first"] = json!(c.next);
    }
    let wall: BrepBody = from_value(raw.clone()).unwrap();
    let opened = cut(&wall);
    assert_eq!(json!(wall), raw);
    assert!((wall.volume().unwrap() - 3.96).abs() < 1e-12);
    let before = all_ids(&wall.0);
    let after = all_ids(&opened.0);
    assert_eq!((before.len(), after.len()), (57, 111));
    for (id, kind) in &before {
        assert_eq!(after.get(id), Some(kind));
    }
    assert_eq!(opened.top_face_id(), top);
    assert_eq!(opened.placement(), wall.placement());
    assert_eq!(opened.0.faces.len(), 10);
    assert_eq!(opened.0.loops.len(), 12);
    assert_eq!(
        opened.0.faces.iter().filter(|f| f.loops.len() == 2).count(),
        2
    );
    for k in ["vertices", "edges", "coedges", "loops", "faces"] {
        let value = json!(opened);
        let original = raw[k].as_array().unwrap();
        let rows = value[k].as_array().unwrap();
        if k != "faces" {
            assert_eq!(&rows[..original.len()], original);
        } else {
            for (old, new) in original.iter().zip(rows) {
                assert_eq!(old["id"], new["id"]);
                assert_eq!(old["loops"][0], new["loops"][0]);
            }
        }
        // New rows must match even after shuffling old tables and loop seams.
        assert_eq!(
            &rows[original.len()..],
            &json!(expected)[k].as_array().unwrap()[original.len()..]
        );
    }
    let loaded: BrepBody = serde_json::from_str(&serde_json::to_string(&opened).unwrap()).unwrap();
    let thicker = loaded.resize_face(top, 0.05).unwrap();
    for (body, volume) in [(loaded, 3.56), (thicker, 4.45)] {
        assert_eq!(all_ids(&body.0), after);
        let view = body.display().unwrap();
        assert!((view.volume - volume).abs() < 1e-12);
        assert_eq!(view.triangle_face_ids.len(), 32);
        assert_eq!(
            view.triangle_face_ids
                .iter()
                .filter(|id| *id == top)
                .count(),
            8
        );
        for x in [2.01, 3., 3.99] {
            for y in [1.01, 1.5, 1.99] {
                assert_eq!(hits(&view.local_mesh, x, y), 0);
            }
        }
        assert_eq!(hits(&view.local_mesh, 0.8, 1.37), 2);
    }
}

#[test]
fn reject_wrong_support_bad_rectangle_or_contact_with_an_opening_without_mutation() {
    let wall = facade();
    let top = wall.top_face_id();
    let before = json!(wall);
    assert_eq!(
        wall.open_rect_through("absent", [1., 1.], [2., 2.])
            .unwrap_err(),
        PrismError::UnknownFace
    );
    for f in wall.0.faces.iter().filter(|f| f.id != top) {
        assert_eq!(
            wall.open_rect_through(&f.id, [1., 1.], [2., 2.])
                .unwrap_err(),
            UnsupportedGeometry
        );
    }
    for (lo, hi) in [
        ([0., 1.], [2., 2.]),
        ([-1., 1.], [1., 2.]),
        ([8., 1.], [9., 2.]),
        ([1., 1.], [1., 2.]),
        ([2., 1.], [1., 2.]),
        ([1., 1.], [2., 1. + 1e-12]),
        ([f64::NAN, 1.], [2., 2.]),
        ([1., 1.], [2., f64::INFINITY]),
    ] {
        assert!(wall.open_rect_through(top, lo, hi).is_err());
    }
    let once = wall.open_rect_through(top, [1., 1.], [2., 2.]).unwrap();
    let snapshot = json!(once);
    for (lo, hi) in [
        ([2., 1.], [3., 2.]),       // touches the first window
        ([1.5, 1.5], [2.5, 2.5]),  // overlaps the first window
        ([1.25, 1.25], [1.75, 1.75]), // wholly inside the first window
    ] {
        assert!(once.open_rect_through(top, lo, hi).is_err());
        assert_eq!(json!(once), snapshot);
    }
    assert_eq!(json!(once), snapshot);
    assert_eq!(json!(wall), before);
}

#[test]
fn reject_concave_crossing_and_valid_exact_cut_that_collapses_on_display() {
    let wall = BrepBody::create_profile(
        "notch",
        &[
            [0., 0.],
            [6., 0.],
            [6., 3.],
            [4., 3.],
            [4., 1.],
            [2., 1.],
            [2., 3.],
            [0., 3.],
        ],
        None,
        0.2,
        frame(),
    )
    .unwrap();
    // All four corners are inside material, but the slot crosses the notch.
    assert!(wall
        .open_rect_through(wall.top_face_id(), [1., 1.5], [5., 2.5])
        .is_err());

    let outer = [[0., 0.], [6., 0.], [6., 3.], [0., 3.]];
    let x = 6. - 1e-7;
    let inner = [[2., 1.], [x, 1.], [x, 2.], [2., 2.]];
    // The local f64 shell certifies, but the display would merge the
    // right edge of the opening with the exterior.
    let exact = PiercedPrism::create("proof", &outer, &inner, 0.2).unwrap();
    assert!((LocalSolid::from(&exact).certify().unwrap().volume - 2.80000002).abs() < 1e-12);
    assert_eq!(x as f32, 6.0);
    let solid = BrepBody::create_profile("solid", &outer, None, 0.2, frame()).unwrap();
    assert_eq!(
        solid
            .open_rect_through(solid.top_face_id(), inner[0], inner[2])
            .unwrap_err(),
        PrecisionLoss
    );
}

#[test]
fn a_separate_second_window_preserves_the_first_after_reopen() {
    let body = facade();
    let top = body.top_face_id();
    let first = body.open_rect_through(top, [3., 1.], [4., 2.]).unwrap();
    let mut snapshot = json!(first);
    for table in ["vertices", "edges", "coedges", "loops", "faces"] {
        snapshot[table].as_array_mut().unwrap().reverse();
    }
    let first: BrepBody = from_value(snapshot.clone()).unwrap();
    let two = first.open_rect_through(top, [1., 1.], [2., 2.]).unwrap();
    assert_eq!(json!(first), snapshot);
    assert_eq!(two.top_face_id(), top);
    assert_eq!(two.placement(), first.placement());
    assert_eq!(two.0.faces.len(), 14);
    assert_eq!(
        two.0.faces.iter().filter(|face| face.loops.len() == 3).count(),
        2
    );
    let next = json!(two);
    for table in ["vertices", "edges", "coedges", "loops"] {
        let saved = snapshot[table].as_array().unwrap();
        assert_eq!(&next[table].as_array().unwrap()[..saved.len()], saved);
    }
    let ids = all_ids(&two.0);
    assert_eq!(ids.len(), 165);
    for (id, kind) in all_ids(&first.0) {
        assert_eq!(ids.get(&id), Some(&kind));
    }
    for face in &first.0.faces {
        let after = two.0.faces.iter().find(|f| f.id == face.id).unwrap();
        assert!(after.loops.starts_with(&face.loops));
    }
    let reopened = BrepBody::from_archive_json(&next.to_string()).unwrap();
    assert_eq!(json!(reopened), next);
    let resized = reopened.resize_face(top, 0.05).unwrap();
    for (solid, volume) in [(reopened, 3.56), (resized, 4.45)] {
        let view = solid.display().unwrap();
        assert!((view.volume - volume).abs() < 1e-12);
        assert_eq!(all_ids(&solid.0), ids);
        assert_eq!(hits(&view.local_mesh, 1.5, 1.5), 0);
        assert_eq!(hits(&view.local_mesh, 3.5, 1.5), 0);
        assert_eq!(hits(&view.local_mesh, 2.46, 1.37), 2);
    }
    assert_eq!(
        two.open_rect_through(top, [4.5, 1.], [5.5, 2.]).unwrap_err(),
        UnsupportedGeometry,
    );
    assert_eq!(json!(two), next);
}
