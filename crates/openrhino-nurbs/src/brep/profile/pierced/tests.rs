use super::*;
use crate::brep::{prism_command_json, ShellCheck};
use serde_json::json;
use std::collections::BTreeMap;

const OUTER: [XY; 4] = [[0., 0.], [6., 0.], [6., 4.], [0., 4.]];
const INNER: [XY; 4] = [[2., 1.], [4., 1.], [4., 2.], [2., 2.]];
const TOP: &str = "slab/face/z+";

fn slab() -> PiercedPrism {
    PiercedPrism::create("slab", &OUTER, &INNER, 0.2).unwrap()
}

fn verify(slab: &PiercedPrism, h: f64) -> PiercedTopology {
    let solid = slab.solid();
    let ShellCheck::Valid { volume } = solid.check_shell(TOL) else {
        panic!()
    };
    assert!((volume - 22. * h).abs() < 1e-12);
    let topo = slab.topology();
    assert_eq!(topo.faces.len(), 10);
    assert_eq!(solid.faces.len(), 10);
    let mut ids = BTreeSet::from([&topo.shell_id]);
    let mut seams = BTreeMap::<_, Vec<_>>::new();
    for (i, (face, info)) in solid.faces.iter().zip(&topo.faces).enumerate() {
        assert!(ids.insert(&info.face_id));
        assert_eq!(info.loops.len(), if i < 2 { 2 } else { 1 });
        assert_eq!(face.loops.len(), info.loops.len());
        for (ring, keys) in face.loops.iter().zip(&info.loops) {
            assert!(ids.insert(&keys.loop_id));
            assert!(ring.closed);
            assert_eq!(keys.edge_ids.len(), 4);
            for (e, id) in ring.edges.iter().zip(&keys.edge_ids) {
                seams.entry(id).or_default().push((e.start(), e.end()));
            }
        }
        if i < 2 {
            assert_eq!(face.uv_loops.len(), 2);
            assert!(
                uv_signed_area(&face.uv_loops[0]) > 0. && uv_signed_area(&face.uv_loops[1]) < 0.
            );
            let corners: Vec<_> = face
                .loops
                .iter()
                .flat_map(|l| l.edges.iter().map(|e| e.start()))
                .collect();
            let tris = slab.cap_triangles(&info.face_id).unwrap();
            assert_eq!(tris.len(), 8);
            let mut area = 0.;
            for t in tris {
                let [a, b, c] = t.map(|i| corners[i]);
                let p = (a + b + c) * (1. / 3.);
                assert!(p.x <= 2. || p.x >= 4. || p.y <= 1. || p.y >= 2.);
                let z = (b - a).cross(c - a).z;
                assert_eq!(z > 0., i == 0);
                area += z / 2.;
            }
            assert_eq!(area.abs(), 22.);
        } else if i >= 6 {
            let e = &face.loops[0].edges;
            let normal = (e[0].end() - e[0].start()).cross(e[1].end() - e[1].start());
            assert!(normal.dot(Vec3::new(3., 1.5, h / 2.) - e[0].start()) > 0.);
        }
    }
    assert_eq!(seams.len(), 24);
    for (key, uses) in seams {
        assert!(ids.insert(key));
        assert_eq!(uses.len(), 2);
        assert_eq!(uses[0], (uses[1].1, uses[1].0));
    }
    assert_eq!(ids.len(), 47);
    topo
}

#[test]
fn opening_survives_height_edit_and_reopen() {
    let first = slab();
    let ids = verify(&first, 0.2);
    let lower = first.resize_top(TOP, -0.05).unwrap();
    let reopened: PiercedPrism =
        serde_json::from_slice(&serde_json::to_vec(&lower).unwrap()).unwrap();
    assert_eq!(verify(&reopened, 0.15), ids);
    assert_eq!(verify(&reopened.resize_top(TOP, 0.05).unwrap(), 0.2), ids);
    assert!(first.resize_top(TOP, -0.2).is_err());
    assert!(first.resize_top("slab/hole/face/wall/0", 0.1).is_err());
    let read = json!({"version":3,"unit":"m","op":"read","body":first});
    let rejected: serde_json::Value =
        serde_json::from_str(&prism_command_json(&read.to_string())).unwrap();
    assert_eq!(rejected["error"], "invalidBody");
}

#[test]
fn reject_touch_crossing_overlap_bowtie_and_outside() {
    for hole in [
        [[0., 1.], [2., 1.], [2., 2.], [0., 2.]],
        [[0., 1.], [2., 0.5], [2., 2.], [1., 2.]],
        [[1e-10, 1.], [2., 1.], [2., 2.], [1e-10, 2.]],
        [[-1., 1.], [2., 1.], [2., 2.], [-1., 2.]],
        [[1., 1.], [4., 2.], [2., 2.], [4., 1.]],
        [[7., 1.], [8., 1.], [8., 2.], [7., 2.]],
        OUTER,
    ] {
        assert!(PiercedPrism::create("s", &OUTER, &hole, 0.2).is_err());
    }
}

#[test]
fn no_rectangle_shortcut_or_vertex_only_containment() {
    let u = [
        [0., 0.],
        [8., 0.],
        [8., 6.],
        [5., 6.],
        [5., 2.],
        [3., 2.],
        [3., 6.],
        [0., 6.],
    ];
    let spans_notch = [[1., 4.], [7., 4.], [4., 1.]];
    assert!(PiercedPrism::create("s", &u, &spans_notch, 0.2).is_err());
    let triangle = [[1., 1.], [2., 1.], [1., 3.]];
    let body = PiercedPrism::create("s", &u, &triangle, 1.).unwrap();
    assert_eq!(body.solid().volume(), 39.);
    for cap in ["s/face/z+", "s/face/z-"] {
        assert_eq!(body.cap_triangles(cap).unwrap().len(), 11);
    }
}

#[test]
fn stale_closed_flag_cannot_hide_a_missing_wall_or_forged_trim() {
    for k in 0..4 {
        let mut body = slab();
        let faces = &mut body.solid.faces;
        match k {
            0 => {
                faces.pop();
            }
            1 => faces[0].uv_loops[1][0][0] += 1e-12,
            2 => faces[6].loops[0].edges[0].reversed = true,
            _ => faces[0].loops[1].closed = false,
        }
        assert!(!matches!(
            body.solid.check_shell(TOL),
            ShellCheck::Valid { .. }
        ));
        assert!(serde_json::from_value::<PiercedPrism>(json!(body)).is_err());
    }
}

#[test]
fn crossing_bridge_through_the_u_notch_never_yields_a_cap() {
    let outer = vec![
        [0., 0.],
        [8., 0.],
        [8., 6.],
        [5., 6.],
        [5., 2.],
        [3., 2.],
        [3., 6.],
        [0., 6.],
    ];
    let left = vec![[1., 1.], [1., 3.], [2., 3.], [2., 1.]];
    let right = vec![[6., 2.], [6., 5.], [7., 5.], [7., 2.]];
    let body = PiercedPrism::from_rings("slab", &outer, &[&left, &right], 0.2).unwrap();
    // This temporary construction is not a new kind of v4 input.
    assert!(serde_json::from_value::<PiercedPrism>(json!(body)).is_err());
    let mut merged = outer.clone();
    merge_hole(&mut merged, &right, 7, 1);
    merge_hole(&mut merged, &left, 0, 0);
    let loops = [outer, left, right];
    assert!(triangulate_candidate(&loops, &merged).is_none());
    assert_eq!(strict_triangles(&loops).unwrap().len(), 18);
}
