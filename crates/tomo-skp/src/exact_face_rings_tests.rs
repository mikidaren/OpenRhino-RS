use super::*;
use crate::{SkpImportOptions, import_skp_exact_model};
use openskp::model::{CoEdge, Edge, Face, SkpModel, Vertex};

const FACE: i64 = 800_000;
type XY = [i32; 2];
fn source(rows: &[&[XY]]) -> SkpExactDefinition {
    let mut model = SkpModel::default();
    let def = model.root_mut();
    let mut loops = Vec::new();
    for (r, points) in rows.iter().enumerate() {
        let base = (r * 1000) as i64;
        for (v, &[x, y]) in points.iter().enumerate() {
            let id = base + v as i64;
            def.vertices.insert(
                id,
                Vertex {
                    id,
                    x: x.into(),
                    y: y.into(),
                    z: 0.,
                },
            );
        }
        let mut loop_ = Vec::new();
        for i in 0..points.len() {
            let a = base + i as i64;
            let b = base + ((i + 1) % points.len()) as i64;
            let id = 50_000 + a;
            let (v1_id, v2_id, orientation) = if i % 2 == 0 { (a, b, 1) } else { (b, a, -1) };
            def.edges.insert(
                id,
                Edge {
                    id,
                    v1_id,
                    v2_id,
                    ..Default::default()
                },
            );
            loop_.push(CoEdge {
                edge_id: id,
                orientation,
            });
        }
        loops.push(loop_);
    }
    def.faces.insert(
        FACE,
        Face {
            id: FACE,
            loops,
            ..Default::default()
        },
    );
    import_skp_exact_model(&model, &SkpImportOptions::default())
        .unwrap()
        .root
}
const OUTER: &[XY] = &[[0, 0], [12, 0], [12, 12], [0, 12]];
const WINDOW: &[XY] = &[[2, 2], [2, 5], [5, 5], [5, 2]];
const SECOND: &[XY] = &[[8, 7], [8, 11], [10, 11], [10, 7]];
fn check(def: &SkpExactDefinition) -> Result<SkpCertifiedFaceRings, SkpFaceRingError> {
    certify_skp_face_rings(def, FACE)
}

#[test]
fn wall_and_sloped_roof_keep_directed_apertures_and_source_ids() {
    for wall in [true, false] {
        let mut def = source(&[OUTER, WINDOW, SECOND]);
        for p in def.vertices_in.values_mut() {
            let [x, y, _] = *p;
            *p = if wall { [0., x, y] } else { [x, y, x + y] };
        }
        let c = check(&def).unwrap();
        assert_eq!(c.face_id, FACE);
        assert_eq!(c.outer.source_loop, 0);
        assert_eq!(c.outer.vertices, [0, 1, 2, 3]);
        assert_eq!(c.holes.len(), 2);
        for r in 0..3 {
            let ring = if r == 0 { &c.outer } else { &c.holes[r - 1] };
            assert_eq!(ring.source_loop, r);
            assert_eq!(ring.coedges, def.faces[&FACE].loops[r]);
            assert_eq!(
                ring.vertices,
                (0..4).map(|i| (1000 * r + i) as i64).collect::<Vec<_>>()
            );
        }
        let nz = 288 * 4096i128.pow(2);
        assert_eq!(c.normal, if wall { [nz, 0, 0] } else { [-nz, -nz, nz] });
    }
}

#[test]
fn concave_wall_door_notch_and_separate_window_remain_authored() {
    // Door opening onto the bottom edge is a notch of the OUTER contour,
    // not a hole that happens to touch the exterior.
    let door = &[
        [0, 0],
        [3, 0],
        [3, 6],
        [6, 6],
        [6, 0],
        [9, 0],
        [12, 0],
        [12, 10],
        [0, 10],
    ];
    let window = &[[8, 3], [8, 6], [10, 6], [10, 3]];
    let c = check(&source(&[door, window])).unwrap();
    assert_eq!(c.outer.vertices.len(), 9);
    assert_eq!(c.holes.len(), 1);
    let in_door_notch = &[[4, 2], [4, 4], [5, 4], [5, 2]];
    assert_eq!(
        check(&source(&[door, in_door_notch])).unwrap_err().issue,
        SkpFaceRingIssue::HoleOutside
    );
}

#[test]
fn touching_crossing_overlapping_and_nested_holes_are_not_voids() {
    let touching = &[[0, 1], [0, 2], [1, 2], [1, 1]];
    let crossing = &[[11, 2], [11, 4], [13, 4], [13, 2]];
    let corner = &[[5, 5], [5, 7], [7, 7], [7, 5]];
    let overlap = &[[4, 3], [4, 7], [7, 7], [7, 3]];
    for rows in [
        vec![OUTER, touching],
        vec![OUTER, crossing],
        vec![OUTER, WINDOW, corner],
        vec![OUTER, WINDOW, overlap],
    ] {
        let err = check(&source(&rows)).unwrap_err();
        assert_eq!(err.issue, SkpFaceRingIssue::BoundariesMeet);
        assert_eq!(err.face_id, FACE);
        assert!(err.edge_id.is_some() && err.other_edge.is_some());
        assert_ne!(err.source_loop, err.other_loop);
    }
    let nested = &[[3, 3], [3, 4], [4, 4], [4, 3]];
    for rows in [vec![OUTER, WINDOW, nested], vec![OUTER, nested, WINDOW]] {
        assert_eq!(
            check(&source(&rows)).unwrap_err().issue,
            SkpFaceRingIssue::NestedHoles
        );
    }
}

#[test]
fn wrong_winding_and_nonplanar_holes_are_located_not_repaired() {
    let reversed = WINDOW.iter().copied().rev().collect::<Vec<_>>();
    let err = check(&source(&[OUTER, &reversed])).unwrap_err();
    assert_eq!(
        (err.issue, err.source_loop),
        (SkpFaceRingIssue::HoleWinding, Some(1))
    );
    let mut def = source(&[OUTER, WINDOW]);
    def.vertices_in.get_mut(&1001).unwrap()[2] = 1. / 4096.;
    let err = check(&def).unwrap_err();
    assert_eq!(
        (err.issue, err.vertex_id),
        (SkpFaceRingIssue::NonCoplanar, Some(1001))
    );
}

#[test]
fn self_crossing_nonzero_area_and_adjacent_retrace_are_refused() {
    let crossing = &[[0, 0], [8, 0], [1, 6], [1, -2], [9, 9], [0, 9]];
    let retrace = &[[0, 0], [6, 0], [4, 0], [4, 4], [0, 4]];
    let wrap_retrace = &[[4, 0], [4, 4], [0, 4], [0, 0], [6, 0]];
    for row in [crossing.as_slice(), retrace, wrap_retrace] {
        let err = check(&source(&[row])).unwrap_err();
        assert_eq!(err.issue, SkpFaceRingIssue::SelfIntersection);
        assert_eq!(err.source_loop, err.other_loop);
    }
    let collinear = &[[0, 0], [3, 0], [6, 0]];
    assert_eq!(
        check(&source(&[collinear])).unwrap_err().issue,
        SkpFaceRingIssue::ZeroArea
    );
}

#[test]
fn coordinate_alias_open_chain_curved_edge_and_unknown_vertex_fail_closed() {
    let original = source(&[OUTER]);
    let mut def = original.clone();
    def.vertices_in.insert(2, def.vertices_in[&0]);
    assert_eq!(
        check(&def).unwrap_err().issue,
        SkpFaceRingIssue::RepeatedPoint
    );
    let mut def = original.clone();
    def.faces.get_mut(&FACE).unwrap().loops[0][1].forward = true;
    assert_eq!(
        check(&def).unwrap_err().issue,
        SkpFaceRingIssue::BrokenCycle
    );
    let mut def = original.clone();
    def.edges.get_mut(&50000).unwrap().curve_id = Some(77);
    assert_eq!(
        check(&def).unwrap_err().issue,
        SkpFaceRingIssue::NonlinearEdge
    );
    let mut def = original;
    def.vertices_in.remove(&1);
    let e = check(&def).unwrap_err();
    assert_eq!(
        (e.issue, e.vertex_id),
        (SkpFaceRingIssue::MissingVertex, Some(1))
    );
}

#[test]
fn precision_and_work_limits_are_rejections_not_quantization() {
    let mut def = source(&[OUTER]);
    for v in [1. / 8192., 4097., f64::NAN, f64::INFINITY] {
        def.vertices_in.get_mut(&1).unwrap()[0] = v;
        assert_eq!(check(&def).unwrap_err().issue, SkpFaceRingIssue::OffLattice);
    }
    let c = def.faces[&FACE].loops[0][0];
    def.faces.get_mut(&FACE).unwrap().loops[0] = vec![c; MAX_SKP_FACE_COEDGES + 1];
    assert_eq!(
        check(&def).unwrap_err().issue,
        SkpFaceRingIssue::CoedgeBudget
    );
}

#[test]
fn mirrored_courtyard_at_the_lattice_limit_keeps_a_one_tick_ligament() {
    let outer = &[[0, 0], [20, 0], [20, 20], [0, 20]];
    let courtyard = &[[1, 1], [1, 19], [19, 19], [19, 1]];
    let mut def = source(&[outer, courtyard]);
    // Reflection reverses both source windings together; do not "repair" the
    // resulting clockwise outer. Every boundary is exactly one lattice tick apart.
    for p in def.vertices_in.values_mut() {
        *p = [4096. - p[0] / 4096., -4096. + p[1] / 4096., 4096.];
    }
    let c = check(&def).unwrap();
    assert_eq!(c.normal, [0, 0, -800]);
    assert_eq!(c.drop_axis, 2);
    assert_eq!(c.holes[0].coedges, def.faces[&FACE].loops[1]);
}
