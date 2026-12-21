use super::*;
use crate::brep::ShellCheck;
use std::collections::{BTreeMap, BTreeSet};

const L: [[f64; 2]; 6] = [[0., 0.], [10., 0.], [10., 3.], [4., 3.], [4., 8.], [0., 8.]];

fn verify(slab: &ProfilePrism, volume: f64) -> BTreeSet<String> {
    let t = slab.topology();
    let solid = slab.solid();
    assert_eq!(solid.check_shell(1e-9), ShellCheck::Valid { volume });
    assert_eq!(solid.volume(), volume);
    assert_eq!(solid.faces.len(), 8);
    assert_eq!(t.faces.len(), 8);
    let mut keys = BTreeSet::from([t.shell_id.clone()]);
    let mut shared = BTreeMap::<String, Vec<_>>::new();
    for (i, (face, ids)) in solid.faces.iter().zip(&t.faces).enumerate() {
        assert!(keys.insert(ids.face_id.clone()));
        assert!(keys.insert(ids.loop_id.clone()));
        assert_eq!(face.loops.len(), 1);
        assert!(face.loops[0].closed);
        assert_eq!(ids.edge_ids.len(), if i < 2 { 6 } else { 4 });
        assert_eq!(face.loops[0].edges.len(), ids.edge_ids.len());
        if i < 2 {
            assert_eq!(face.uv_loops.len(), 1);
            assert_eq!(face.uv_loops[0].len(), 6);
            assert!(crate::planar_display_trim::uv_signed_area(&face.uv_loops[0]) > 0.);
        }
        for (edge, id) in face.loops[0].edges.iter().zip(&ids.edge_ids) {
            shared
                .entry(id.clone())
                .or_default()
                .push((edge.start(), edge.end()));
        }
    }
    assert_eq!(shared.len(), 18);
    for (id, uses) in shared {
        assert_eq!(uses.len(), 2);
        assert_eq!(uses[0], (uses[1].1, uses[1].0));
        assert!(keys.insert(id));
    }
    assert_eq!(keys.len(), 35);
    keys
}

#[test]
fn l_slab_has_two_single_trimmed_caps_and_persistent_shared_edges() {
    let slab = ProfilePrism::create("slab", &L, 0.2).unwrap();
    let ids = verify(&slab, 10.);
    let top = "slab/face/z+";
    assert!(ids.contains(top));
    let next = slab.resize_top(top, -0.05).unwrap();
    let saved = serde_json::to_vec(&next).unwrap();
    let reopened: ProfilePrism = serde_json::from_slice(&saved).unwrap();
    assert_eq!(verify(&reopened, 50. * (0.2 - 0.05)), ids);
    assert_eq!(verify(&reopened.resize_top(top, 0.05).unwrap(), 10.), ids);
    assert_eq!(verify(&slab, 10.), ids);
    let mut cw = L.to_vec();
    cw.reverse();
    cw.rotate_left(2);
    cw.push(cw[0]);
    let other = ProfilePrism::create("slab", &cw, 0.2).unwrap();
    assert_eq!(
        serde_json::to_vec(&slab).unwrap(),
        serde_json::to_vec(&other).unwrap()
    );
}

#[test]
fn reject_crossings_touches_and_collapse_before_replace() {
    for ring in [
        vec![[0., 0.], [5., 4.], [0., 3.], [4., 0.]],
        vec![[0., 0.], [2., 0.], [4., 0.]],
        vec![[0., 0.], [4., 0.], [4., 4.], [2., 0.], [0., 4.]],
        vec![[0., 0.], [2., 0.], [0., f64::NAN]],
    ] {
        assert!(ProfilePrism::create("slab", &ring, 0.2).is_err());
    }
    let slab = ProfilePrism::create("slab", &L, 0.2).unwrap();
    for d in [-0.2, -0.21, 0., f64::NAN] {
        assert!(slab.resize_top("slab/face/z+", d).is_err());
    }
    assert!(slab.resize_top("other/face/z+", 0.1).is_err());
    assert!(slab.resize_top("slab/face/z-", 0.1).is_err());
    assert_eq!(slab.solid().volume(), 10.);
}

#[test]
fn neither_stale_closed_flag_nor_plausible_volume_can_hide_damaged_topology() {
    for mutation in 0..4 {
        let slab = ProfilePrism::create("slab", &L, 0.2).unwrap();
        let mut forged = slab.solid().clone();
        match mutation {
            0 => {
                forged.faces[2].loops[0].edges[0].curve.control_points[0]
                    .pos
                    .x += 1e-12
            }
            1 => forged.faces[0].uv_loops[0][2][1] += 1e-12,
            2 => forged.faces[3].surface.control_points[0].pos.z += 1e-12,
            _ => forged.faces[0].loops.push(TrimLoop::new(vec![])),
        }
        assert!(!matches!(
            forged.check_shell(1e-9),
            ShellCheck::Valid { .. }
        ));
        assert!(!BrepSolid::join(forged.faces.clone(), "malformed").closed);
        let mut json = serde_json::to_value(&slab).unwrap();
        json["solid"] = serde_json::to_value(forged).unwrap();
        assert!(serde_json::from_value::<ProfilePrism>(json).is_err());
    }
}

#[test]
fn derived_cap_mesh_excludes_the_thirty_square_metre_notch() {
    let slab = ProfilePrism::create("slab", &L, 0.2).unwrap();
    for cap in &slab.solid().faces[..2] {
        for (uv, edge) in cap.uv_loops[0].iter().zip(&cap.loops[0].edges) {
            assert!(cap.surface.evaluate(uv[0], uv[1]).distance(edge.start()) < 1e-12);
        }
        let view = cap.tessellate(1, 1, "cap");
        let stats = crate::brep_analysis::tri_mesh_mass_properties(&view);
        assert!((stats.area - 50.).abs() < 1e-6);
        for tri in view.indices.chunks_exact(3) {
            let p = |i: usize| Vec3::from_f32(view.positions[tri[i] as usize]);
            let c = (p(0) + p(1) + p(2)) * (1. / 3.);
            assert!(c.x <= 4. || c.y <= 3.);
        }
    }
}

#[test]
fn alternate_notch_and_non_orthogonal_profiles_use_the_same_certificate() {
    let u = [
        [0., 0.],
        [10., 0.],
        [10., 8.],
        [7., 8.],
        [7., 2.],
        [3., 2.],
        [3., 8.],
        [-0., 8.],
    ];
    let slab = ProfilePrism::create("u", &u, 0.25).unwrap();
    assert_eq!(slab.solid().volume(), 14.);
    let tri = ProfilePrism::create("triangle", &[[0., 0.], [4., 0.], [1., 3.]], 1.5).unwrap();
    assert_eq!(
        tri.solid().check_shell(TOL),
        ShellCheck::Valid { volume: 9. }
    );
}
