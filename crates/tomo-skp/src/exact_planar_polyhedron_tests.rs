use super::*;
use crate::{SkpDirectedEdge, SkpExactEdge, SkpExactFace};
use tomo_nurbs::brep::v2::measure::measure;

fn authored(points: Vec<P>, fs: Vec<Vec<Vec<usize>>>) -> SkpExactDefinition {
    let mut def = SkpExactDefinition {
        name: "architectural fixture".into(),
        guid: "local".into(),
        is_group: false,
        vertices_in: BTreeMap::new(),
        vertices_m: BTreeMap::new(),
        edges: BTreeMap::new(),
        faces: BTreeMap::new(),
        instances: vec![],
        complete_source_geometry: true,
    };
    for (i, p) in points.iter().enumerate() {
        let r = p.map(|x| x as f64);
        def.vertices_in.insert(i as Id, r);
        def.vertices_m
            .insert(i as Id, r.map(|x| x * METRES_PER_INCH));
    }
    let mut ends = BTreeMap::new();
    for (idx, rs) in fs.iter().enumerate() {
        let mut loops = vec![];
        for r in rs {
            let mut row = vec![];
            for i in 0..r.len() {
                let (a, b) = (r[i] as Id, r[(i + 1) % r.len()] as Id);
                let pair = [a.min(b), a.max(b)];
                let next = 1000 + ends.len() as Id;
                let eid = *ends.entry(pair).or_insert(next);
                def.edges.entry(eid).or_insert(SkpExactEdge {
                    vertices: pair,
                    curve_id: None,
                    persistent_id: 0,
                    hidden: false,
                });
                row.push(SkpDirectedEdge {
                    edge: eid,
                    forward: a < b,
                });
            }
            loops.push(row);
        }
        def.faces.insert(
            2000 + idx as Id,
            SkpExactFace {
                loops,
                persistent_id: 0,
                layer: "墙".into(),
                hidden: false,
            },
        );
    }
    def
}
fn extrusion(profile: &[&[[i128; 2]]], height: i128, run: i128) -> SkpExactDefinition {
    let mut p = vec![];
    let mut bottom = vec![];
    for r in profile {
        let first = p.len();
        p.extend(r.iter().map(|&[x, y]| [x, y, 0]));
        bottom.push((first..p.len()).collect::<Vec<_>>());
    }
    let n = p.len();
    let mut fs = vec![
        bottom
            .iter()
            .map(|r| r.iter().rev().copied().collect())
            .collect(),
        bottom
            .iter()
            .map(|r| r.iter().map(|v| v + n).collect())
            .collect(),
    ];
    for r in bottom {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            fs.push(vec![vec![a, b, b + n, a + n]]);
        }
    }
    p.extend(
        (0..n)
            .map(|i| {
                let [x, y, z] = p[i];
                [x + run, y, z + height]
            })
            .collect::<Vec<_>>(),
    );
    authored(p, fs)
}
fn promote(d: &SkpExactDefinition) -> Result<SkpPromotedConvexPolyhedron> {
    promote_skp_exact_planar(d, BodyId("building".into()), 1e-9)
}
fn volume(d: &SkpExactDefinition, inch3: f64) -> SkpPromotedConvexPolyhedron {
    let out = promote(d).unwrap();
    assert_eq!(out.faces.len(), d.faces.len());
    assert_eq!(out.edges.len(), d.edges.len());
    assert_eq!(out.vertices.len(), d.vertices_in.len());
    assert_eq!(out.body.coedges.len(), 2 * d.edges.len());
    let expected = inch3 * METRES_PER_INCH.powi(3);
    let actual = measure(&out.body).unwrap().volume;
    assert!(
        (actual - expected).abs() < 1e-10 * expected,
        "{actual} != {expected}"
    );
    out
}
#[test]
fn concave_l_section_oblique_prism_preserves_source_and_exact_mass() {
    let d = extrusion(&[&[[0, 0], [6, 0], [6, 2], [2, 2], [2, 6], [0, 6]]], 7, 2);
    assert!(crate::promote_skp_exact_convex_planar(&d, BodyId("convex".into()), 1e-9).is_err());
    volume(&d, 20. * 7.);
}
#[test]
fn holed_wall_retains_both_trim_loops_and_net_volume() {
    let d = extrusion(
        &[
            &[[0, 0], [10, 0], [10, 9], [0, 9]],
            &[[2, 2], [2, 7], [8, 7], [8, 2]],
        ],
        3,
        0,
    );
    let out = volume(&d, (90. - 30.) * 3.);
    assert_eq!(
        out.body
            .faces
            .iter()
            .filter(|f| f.inner_loops.len() == 1)
            .count(),
        2
    );
    assert_eq!(out.body.loops.len(), 12);
}
#[test]
fn pitched_roof_profile_and_inclined_cut_wall_have_analytic_volume() {
    let mut d = extrusion(&[&[[0, 0], [8, 0], [8, 3], [4, 6], [0, 3]]], 10, 0);
    // Cyclic coordinate change stands the gable upright; positive orientation.
    for (k, p) in d.vertices_in.iter_mut() {
        *p = [p[2], p[0], p[1]];
        d.vertices_m.insert(*k, p.map(|x| x * METRES_PER_INCH));
    }
    volume(&d, 360.);
    let mut wall = extrusion(&[&[[0, 0], [10, 0], [10, 2], [0, 2]]], 5, 0);
    for (k, p) in wall.vertices_in.iter_mut() {
        if p[2] > 0. {
            p[2] += p[0] * 0.5;
        }
        wall.vertices_m.insert(*k, p.map(|x| x * METRES_PER_INCH));
    }
    volume(&wall, 150.);
}
#[test]
fn open_overowned_and_inward_shells_refuse_without_repair() {
    let d = extrusion(&[&[[0, 0], [5, 0], [5, 4], [0, 4]]], 3, 0);
    let mut open = d.clone();
    open.faces.remove(&2000);
    let e = promote(&open).unwrap_err();
    assert_eq!(e.code, "edgeOwnership");
    assert!(e.edge.is_some() && e.face.is_some());
    let mut over = d.clone();
    over.faces.insert(2099, over.faces[&2000].clone());
    let e = promote(&over).unwrap_err();
    assert_eq!(e.code, "edgeOwnership");
    assert!(e.edge.is_some());
    let mut inward = d;
    for f in inward.faces.values_mut() {
        for r in &mut f.loops {
            r.reverse();
            for c in r {
                c.forward = !c.forward;
            }
        }
    }
    assert_eq!(promote(&inward).unwrap_err().code, "nonpositiveVolume");
}
#[test]
fn nonlocal_crossing_of_closed_manifold_triangles_has_source_face_pair() {
    // Two pyramid apices project to opposite sides, both above the equator.
    // This is an abstract sphere with perfect twin ownership but its side
    // faces cross. Euler, signed volume alone, and vertex fans cannot detect it.
    let points = vec![
        [-2, -2, 0],
        [2, -2, 0],
        [2, 2, 0],
        [-2, 2, 0],
        [4, 0, 3],
        [-4, 0, 2],
    ];
    let mut fs = vec![];
    for a in 0..4 {
        let b = (a + 1) % 4;
        fs.push(vec![vec![a, b, 4]]);
        fs.push(vec![vec![b, a, 5]]);
    }
    let e = promote(&authored(points, fs)).unwrap_err();
    assert_eq!(e.code, "faceIntersection");
    assert_ne!(e.face, e.other_face);
    assert!(e.face.is_some() && e.other_face.is_some());
}

#[test]
fn pinched_vertex_and_disconnected_closed_sheets_identify_source() {
    let tetra = |vs: [usize; 4]| {
        let [a, b, c, d] = vs;
        vec![
            vec![vec![a, c, b]],
            vec![vec![a, b, d]],
            vec![vec![b, c, d]],
            vec![vec![c, a, d]],
        ]
    };
    let p = vec![
        [0, 0, 0],
        [3, 0, 0],
        [0, 3, 0],
        [0, 0, 3],
        [-3, 0, 0],
        [0, -3, 0],
        [0, 0, -3],
    ];
    let mut fs = tetra([0, 1, 2, 3]);
    fs.extend(tetra([0, 4, 5, 6]));
    let e = promote(&authored(p, fs)).unwrap_err();
    assert_eq!(e.code, "vertexLink");
    assert_eq!(e.vertex, Some(0));

    let mut p = vec![[0, 0, 0], [3, 0, 0], [0, 3, 0], [0, 0, 3]];
    p.extend_from_slice(&[[10, 0, 0], [13, 0, 0], [10, 3, 0], [10, 0, 3]]);
    let mut fs = tetra([0, 1, 2, 3]);
    fs.extend(tetra([4, 5, 6, 7]));
    let e = promote(&authored(p, fs)).unwrap_err();
    assert_eq!(e.code, "disconnectedShell");
    assert!(e.face.is_some());
}

#[test]
fn two_shared_vertices_are_not_a_shared_diagonal() {
    // No nonincident boundary edge pierces a face interior. The overlap
    // exists strictly *between* two legitimate common vertex events.
    let d = authored(
        vec![
            [0, 0, 0],
            [4, 0, 0],
            [4, 4, 0],
            [0, 4, 0],
            [2, 2, 2],
            [2, 2, -2],
        ],
        vec![vec![vec![0, 1, 2, 3]], vec![vec![0, 4, 2, 5]]],
    );
    let p = d
        .vertices_in
        .iter()
        .map(|(&k, &q)| (k, coord(q).unwrap()))
        .collect();
    let make = |k| Patch::new(certify_skp_face_rings(&d, k).unwrap(), &p);
    let e = check_pair(&make(2000), &make(2001), &p).unwrap_err();
    assert_eq!(e.code, "faceIntersection");
    assert_eq!((e.face, e.other_face), (Some(2000), Some(2001)));
}
