//! Independent analytic acceptance witnesses. No tessellator, Boolean
//! classifier, history builder, or production clipping routines are oracles.
use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Coedge, CoedgeId, Curve3D, EdgeId, FaceId, LoopId,
    Orientation, RigidPlacement, ShellKind, Surface3D, TopologyEvolution, TopologyId, TopologyRef,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

const TOL: f64 = 1e-9;
const CHECK: f64 = 2e-9;

fn prism(id: &str, xy: &[[f64; 2]], z0: f64, z1: f64) -> BrepBodyV2 {
    assert!(z1 > z0);
    let plane = Plane {
        origin: Vec3::new(0., 0., z0),
        ..Plane::xy()
    };
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: plane,
            outer: xy
                .iter()
                .zip(xy.iter().cycle().skip(1))
                .map(|(&start, &end)| ProfileSegment::Line { start, end })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., z1 - z0),
        TOL,
    )
    .unwrap()
}

fn rect(id: &str, mins: [f64; 3], maxs: [f64; 3]) -> BrepBodyV2 {
    let ([x0, y0, z0], [x1, y1, z1]) = (mins, maxs);
    prism(id, &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], z0, z1)
}

fn near(got: f64, expect: f64) {
    assert!((got - expect).abs() <= CHECK, "{got:.17e} != {expect:.17e}");
}

fn near_point(got: Vec3, expect: [f64; 3]) {
    for (got, expect) in [got.x, got.y, got.z].into_iter().zip(expect) {
        near(got, expect);
    }
}

fn world_vector(placement: RigidPlacement, p: Vec3) -> Vec3 {
    let f = placement.frame();
    f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z
}

fn world_point(placement: RigidPlacement, p: Vec3) -> Vec3 {
    placement.frame().origin + world_vector(placement, p)
}

fn find_coedge<'a>(body: &'a BrepBodyV2, id: &CoedgeId) -> &'a Coedge {
    body.coedges.iter().find(|c| &c.id == id).expect("coedge")
}

fn ring_points(body: &BrepBodyV2, id: &LoopId) -> Vec<Vec3> {
    let ring = body.loops.iter().find(|l| &l.id == id).expect("face ring");
    ring.coedges
        .iter()
        .map(|id| {
            let coedge = find_coedge(body, id);
            let edge = body
                .edges
                .iter()
                .find(|e| e.id == coedge.edge)
                .expect("model edge");
            assert!(
                matches!(&edge.curve, Curve3D::Line { .. }),
                "not a planar linear witness"
            );
            let id = match coedge.orientation {
                Orientation::Forward => &edge.start,
                Orientation::Reversed => &edge.end,
            };
            let v = body
                .vertices
                .iter()
                .find(|v| &v.id == id)
                .expect("edge vertex");
            world_point(body.placement, v.position)
        })
        .collect()
}

fn in_ring(p: [f64; 2], v: &[[f64; 2]]) -> bool {
    let [x, y] = p;
    let mut inside = false;
    for (&[ax, ay], &[bx, by]) in v.iter().zip(v.iter().cycle().skip(1)) {
        let cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax);
        assert!(
            cross.abs() > CHECK
                || x < ax.min(bx) - CHECK
                || x > ax.max(bx) + CHECK
                || y < ay.min(by) - CHECK
                || y > ay.max(by) + CHECK,
            "ray runs through a model edge; use a strict witness or check only exterior faces"
        );
        if (ay > y) != (by > y) {
            inside ^= x < ax + (y - ay) * (bx - ax) / (by - ay);
        }
    }
    inside
}

// Uses actual world model edge vertices to build each face polygon. Neither
// output pcurve fitting assumptions nor inferred box/volume enter the witness.
fn crossings(
    body: &BrepBodyV2,
    ray_origin: Vec3,
    axis: Vec3,
) -> Vec<(f64, f64, ShellKind, FaceId)> {
    let mut hits = vec![];
    for face in &body.faces {
        let Surface3D::Plane { frame } = face.surface else {
            panic!("planar ray witness received a nonplanar face");
        };
        let base = world_point(body.placement, frame.origin);
        let ux = world_vector(body.placement, frame.x_axis);
        let uy = world_vector(body.placement, frame.y_axis);
        let n = world_vector(body.placement, frame.normal);
        let nd = n.dot(axis);
        if nd.abs() <= CHECK {
            continue;
        }
        let t = n.dot(base - ray_origin) / nd;
        let uv = |p: Vec3| [(p - base).dot(ux), (p - base).dot(uy)];
        let test = uv(ray_origin + axis * t);
        let inside = |r: &LoopId| {
            in_ring(
                test,
                &ring_points(body, r).into_iter().map(uv).collect::<Vec<_>>(),
            )
        };
        if !inside(face.outer_loop.as_ref().expect("finite planar face"))
            || face.inner_loops.iter().any(inside)
        {
            continue;
        }
        let q = if face.orientation == Orientation::Forward {
            nd
        } else {
            -nd
        };
        let mut owners = body.shells.iter().filter(|s| s.faces.contains(&face.id));
        let owner = owners.next().expect("unowned boundary");
        assert!(owners.next().is_none(), "multiple solid owners");
        assert_ne!(owner.kind, ShellKind::Open, "body exposed an open shell");
        hits.push((t, q.signum(), owner.kind, face.id.clone()));
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    hits
}

fn material_intervals(body: &BrepBodyV2, ray_origin: Vec3, axis: Vec3) -> Vec<[f64; 2]> {
    let hits = crossings(body, ray_origin, axis);
    assert_eq!(hits.len() % 2, 0, "odd number of crossings: {hits:?}");
    hits.chunks_exact(2)
        .map(|p| {
            assert_eq!(
                (p[0].1, p[1].1),
                (-1., 1.),
                "wrong material-side crossings: {p:?}"
            );
            assert!(
                p[0].0 + CHECK < p[1].0,
                "collapsed or doubly owned interval"
            );
            [p[0].0, p[1].0]
        })
        .collect()
}

fn intervals(got: &[[f64; 2]], expected: &[[f64; 2]]) {
    assert_eq!(got.len(), expected.len(), "{got:?} != {expected:?}");
    for (a, b) in got.iter().zip(expected) {
        near(a[0], b[0]);
        near(a[1], b[1]);
    }
}

fn moments(body: &BrepBodyV2, v: f64, center: [f64; 3]) {
    validate(body, TOL).unwrap();
    let m = measure(body).unwrap();
    near(m.volume, v);
    near_point(m.centroid, center);
}

fn archive<T>(data: &T) -> String
where
    T: serde::Serialize,
{
    serde_json::to_string(data).unwrap()
}

fn assert_round_trip(body: &BrepBodyV2) {
    let text = archive(body);
    let reopened = decode_v2_json(&text).expect("strict v2 archive");
    assert_eq!(archive(&reopened), text);
    validate(&reopened, TOL).unwrap();
}

fn assert_closed_use_integrity(body: &BrepBodyV2) {
    let mut owners = BTreeMap::<EdgeId, usize>::new();
    let mut use_face = BTreeMap::new();
    let mut face_shell = BTreeMap::<FaceId, usize>::new();
    let all_face_ids: BTreeSet<_> = body.faces.iter().map(|f| &f.id).collect();
    for shell in &body.shells {
        assert_ne!(shell.kind, ShellKind::Open);
        for id in &shell.faces {
            assert!(all_face_ids.contains(id), "shell owns missing face");
            *face_shell.entry(id.clone()).or_default() += 1;
        }
    }
    assert_eq!(face_shell.len(), body.faces.len());
    assert!(face_shell.values().all(|&n| n == 1));
    for f in &body.faces {
        for id in f.outer_loop.iter().chain(&f.inner_loops) {
            let ring = body
                .loops
                .iter()
                .find(|ring| &ring.id == id)
                .expect("missing loop");
            for cid in &ring.coedges {
                assert!(
                    use_face.insert(cid, &f.id).is_none(),
                    "coedge with multiple owners"
                );
            }
        }
    }
    assert_eq!(use_face.len(), body.coedges.len());
    for c in &body.coedges {
        let twin = find_coedge(body, c.twin.as_ref().expect("closed twin"));
        assert_eq!(twin.twin.as_ref(), Some(&c.id));
        assert_eq!(twin.edge, c.edge);
        assert_ne!(twin.orientation, c.orientation);
        *owners.entry(c.edge.clone()).or_default() += 1;
    }
    assert_eq!(owners.len(), body.edges.len(), "orphaned edge");
    assert!(owners.values().all(|&n| n == 2));
}

fn body_ids(b: &BrepBodyV2) -> BTreeSet<TopologyId> {
    let mut ids = BTreeSet::from([TopologyId::Body(b.id.clone())]);
    ids.extend(b.shells.iter().map(|x| TopologyId::Shell(x.id.clone())));
    ids.extend(b.faces.iter().map(|x| TopologyId::Face(x.id.clone())));
    ids.extend(b.loops.iter().map(|x| TopologyId::Loop(x.id.clone())));
    ids.extend(b.coedges.iter().map(|x| TopologyId::Coedge(x.id.clone())));
    ids.extend(b.edges.iter().map(|x| TopologyId::Edge(x.id.clone())));
    ids.extend(b.vertices.iter().map(|x| TopologyId::Vertex(x.id.clone())));
    ids
}

fn id_index(bodies: &[&BrepBodyV2]) -> BTreeMap<BodyId, BTreeSet<TopologyId>> {
    let map: BTreeMap<_, _> = bodies.iter().map(|b| (b.id.clone(), body_ids(b))).collect();
    assert_eq!(map.len(), bodies.len(), "duplicate BodyId");
    map
}

fn assert_lineage_links(e: &TopologyEvolution, before: &[&BrepBodyV2], after: &[&BrepBodyV2]) {
    let input = id_index(before);
    let output = id_index(after);
    let resolved = |map: &BTreeMap<_, _>, r: &TopologyRef| {
        assert!(
            map.get(&r.body)
                .is_some_and(|set: &BTreeSet<_>| set.contains(&r.entity)),
            "unresolved lineage: {r:?}"
        );
    };
    let associated = |from: &TopologyRef, to: &TopologyRef| {
        resolved(&input, from);
        resolved(&output, to);
        assert_eq!(
            std::mem::discriminant(&from.entity),
            std::mem::discriminant(&to.entity)
        );
    };
    for p in &e.preserved {
        associated(&p.from, &p.to);
    }
    for s in &e.split {
        assert!(s.into.len() >= 2, "fake split provenance");
        for dest in &s.into {
            associated(&s.from, dest);
        }
    }
    for m in &e.merged {
        assert!(m.from.len() >= 2, "fake merge provenance");
        for src in &m.from {
            associated(src, &m.into);
        }
    }
    for r in &e.created {
        resolved(&output, r);
        assert!(!e.preserved.iter().any(|p| &p.to == r));
        assert!(!e.split.iter().any(|p| p.into.contains(r)));
        assert!(!e.merged.iter().any(|p| &p.into == r));
    }
    for r in &e.deleted {
        resolved(&input, r);
        assert!(!e.preserved.iter().any(|p| &p.from == r));
        assert!(!e.split.iter().any(|p| &p.from == r));
        assert!(!e.merged.iter().any(|p| p.from.contains(r)));
    }
    let identity = |r: &TopologyRef| (r.body.clone(), r.entity.clone());
    let expected = |map: &BTreeMap<BodyId, BTreeSet<TopologyId>>| {
        map.iter()
            .flat_map(|(body, ids)| ids.iter().map(|id| (body.clone(), id.clone())))
            .collect::<BTreeSet<_>>()
    };
    let covered_input = e
        .preserved
        .iter()
        .map(|p| &p.from)
        .chain(e.split.iter().map(|p| &p.from))
        .chain(e.merged.iter().flat_map(|p| &p.from))
        .chain(&e.deleted)
        .map(identity)
        .collect::<BTreeSet<_>>();
    let covered_output = e
        .preserved
        .iter()
        .map(|p| &p.to)
        .chain(e.split.iter().flat_map(|p| &p.into))
        .chain(e.merged.iter().map(|p| &p.into))
        .chain(&e.created)
        .map(identity)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        covered_input,
        expected(&input),
        "incomplete or invented source lineage"
    );
    assert_eq!(
        covered_output,
        expected(&output),
        "incomplete or invented destination lineage"
    );
}

// Exact affine chart for the one slanted wall of an independently
// authored triangular prism. Receiver must already represent the same raw
// 3D geometry; no vertices, master curves, edge IDs, or coedges are altered.
fn exact_ruled_oblique_chart(mut body: BrepBodyV2, width: f64) -> BrepBodyV2 {
    let mut found = body.faces.iter().enumerate().filter_map(|(i, face)| {
        let Surface3D::Plane { frame } = face.surface else {
            return None;
        };
        (frame.x_axis.x != 0. && frame.x_axis.y != 0.).then_some((i, frame))
    });
    let (index, old) = found.next().expect("diagonal support face");
    assert!(found.next().is_none());
    let q = FRAC_1_SQRT_2;
    let x_axis = Vec3::new(old.x_axis.x.signum() * q, old.x_axis.y.signum() * q, 0.);
    let y_axis = Vec3::unit_z();
    let base = old.origin;
    let end = base + x_axis * width;
    let ring_id = body.faces[index].outer_loop.clone().unwrap();
    let ring = body
        .loops
        .iter()
        .find(|l| l.id == ring_id)
        .unwrap()
        .coedges
        .clone();
    let mut authored = vec![];
    let mut height: f64 = 0.;
    for id in ring {
        let c = find_coedge(&body, &id);
        let e = body.edges.iter().find(|e| e.id == c.edge).unwrap();
        let get_uv = |id: &crate::brep::v2::VertexId| {
            let p = body.vertices.iter().find(|v| &v.id == id).unwrap().position;
            let u = if (p.x, p.y) == (base.x, base.y) {
                0.
            } else {
                assert_eq!((p.x, p.y), (end.x, end.y), "wrong diagonal wall owner");
                width
            };
            [u, p.z - base.z]
        };
        let (start, end) = if c.orientation == Orientation::Forward {
            (get_uv(&e.start), get_uv(&e.end))
        } else {
            (get_uv(&e.end), get_uv(&e.start))
        };
        height = height.max(start[1]).max(end[1]);
        let PCurve2D::Line { domain, .. } = c.pcurve else {
            panic!("should be a line");
        };
        authored.push((id, PCurve2D::Line { start, end, domain }));
    }
    assert!(height > 0.);
    let face = &mut body.faces[index];
    face.surface = Surface3D::Plane {
        frame: Plane {
            origin: base,
            x_axis,
            y_axis,
            normal: x_axis.cross(y_axis),
        },
    };
    face.domain.u.min = 0.;
    face.domain.u.max = width;
    face.domain.v.min = 0.;
    face.domain.v.max = height;
    for (id, pcurve) in authored {
        body.coedges.iter_mut().find(|c| c.id == id).unwrap().pcurve = pcurve;
    }
    validate(&body, TOL).unwrap();
    body
}

fn disjoint_oblique_pair() -> (BrepBodyV2, BrepBodyV2) {
    let d = 8. * FRAC_1_SQRT_2;
    // Overlapping AABBs, actual XY sets x+y <= d ≈ 5.65685 vs x+y >= 6.
    (
        exact_ruled_oblique_chart(
            prism("disjoint:A", &[[0., 0.], [d, 0.], [0., d]], 0., 1.5),
            8.,
        ),
        exact_ruled_oblique_chart(
            prism(
                "disjoint:B",
                &[[4., 2.], [4., 2. + d], [4. - d, 2. + d]],
                0.25,
                1.75,
            ),
            8.,
        ),
    )
}

use super::ops::{boolean_op, BooleanOpV2, BooleanResultV2};

fn run(a: &BrepBodyV2, b: &BrepBodyV2, op: BooleanOpV2) -> BooleanResultV2 {
    let inputs = [archive(a), archive(b)];
    let q = boolean_op(a, b, op, TOL).expect("certified Boolean case");
    assert_eq!([archive(a), archive(b)], inputs, "source records mutated");
    let outputs: Vec<_> = q.bodies.iter().collect();
    assert_lineage_links(&q.evolution, &[a, b], &outputs);
    for body in &q.bodies {
        assert_closed_use_integrity(body);
        assert_round_trip(body);
    }
    q
}

#[test]
fn golden_boolean_disjoint_oblique_support_not_aabb_despite_box_overlap() {
    let (a, b) = disjoint_oblique_pair();
    let d = 8. * FRAC_1_SQRT_2;
    let v = d * d * 0.75;
    moments(&a, v, [d / 3., d / 3., 0.75]);
    moments(&b, v, [4. - d / 3., 2. + 2. * d / 3., 1.]);
    let (ma, mb) = (measure(&a).unwrap(), measure(&b).unwrap());
    assert!(mb.bounds.min.x < ma.bounds.max.x);
    assert!(mb.bounds.min.y < ma.bounds.max.y);
    assert!(mb.bounds.min.z < ma.bounds.max.z);

    let union = run(&a, &b, BooleanOpV2::Union);
    assert_eq!(union.bodies, [a.clone(), b.clone()]);
    let replay = run(&a, &b, BooleanOpV2::Union);
    assert_eq!(archive(&replay.bodies), archive(&union.bodies));
    assert_eq!(archive(&replay.evolution), archive(&union.evolution));
    let intersection = run(&a, &b, BooleanOpV2::Intersection);
    assert!(intersection.bodies.is_empty());
    let difference = run(&a, &b, BooleanOpV2::Difference);
    assert_eq!(difference.bodies, [a.clone()]);
    let switched = run(&b, &a, BooleanOpV2::Union);
    assert_eq!(switched.bodies, [b, a]);
}

#[test]
fn golden_boolean_strict_containment_keeps_source_or_builds_an_inverted_void() {
    let a = rect("nest:host", [0., 0., 0.], [6., 5., 4.]);
    let b = rect("nest:cavity", [1., 1., 1.], [3., 2., 3.]);
    let union = run(&a, &b, BooleanOpV2::Union);
    assert_eq!(union.bodies, [a.clone()]);
    let intersection = run(&a, &b, BooleanOpV2::Intersection);
    assert_eq!(intersection.bodies, [b.clone()]);
    let reverse = run(&b, &a, BooleanOpV2::Difference);
    assert!(reverse.bodies.is_empty());

    let d = run(&a, &b, BooleanOpV2::Difference);
    let [q] = d.bodies.as_slice() else {
        panic!("expected one sealed solid");
    };
    assert_eq!(
        q.shells
            .iter()
            .filter(|s| s.kind == ShellKind::Outer)
            .count(),
        1
    );
    assert_eq!(
        q.shells
            .iter()
            .filter(|s| s.kind == ShellKind::Void)
            .count(),
        1
    );
    assert_eq!(q.shells.len(), 2);
    moments(q, 116., [88. / 29., 147. / 58., 2.]);
    let origin = Vec3::new(2., 1.5, 0.);
    let hits = crossings(q, origin, Vec3::unit_z());
    assert_eq!(
        hits.iter().map(|p| (p.1, p.2)).collect::<Vec<_>>(),
        [
            (-1., ShellKind::Outer),
            (1., ShellKind::Void),
            (-1., ShellKind::Void),
            (1., ShellKind::Outer)
        ]
    );
    assert_eq!(hits.iter().map(|p| &p.3).collect::<BTreeSet<_>>().len(), 4);
    intervals(
        &material_intervals(q, origin, Vec3::unit_z()),
        &[[0., 1.], [3., 4.]],
    );
    intervals(
        &material_intervals(q, Vec3::new(0.5, 1.5, 0.), Vec3::unit_z()),
        &[[0., 4.]],
    );
    let again = run(&a, &b, BooleanOpV2::Difference);
    assert_eq!(archive(&again.bodies), archive(&d.bodies));
    assert_eq!(archive(&again.evolution), archive(&d.evolution));
}

#[test]
fn golden_boolean_never_turns_contact_or_coincidence_into_material() {
    let a = rect("contact:A", [0., 0., 0.], [2., 2., 2.]);
    for (case, lo, hi) in [
        ("face", [2., 0., 0.], [4., 2., 2.]),
        ("edge", [2., 2., 0.], [4., 4., 2.]),
        ("point", [2., 2., 2.], [4., 4., 4.]),
        ("coincident", [0., 0., 0.], [2., 2., 2.]),
    ] {
        let rhs = rect(case, lo, hi);
        for op in [
            BooleanOpV2::Union,
            BooleanOpV2::Intersection,
            BooleanOpV2::Difference,
        ] {
            let answer = boolean_op(&a, &rhs, op, TOL);
            assert!(
                matches!(
                    answer,
                    Err(BrepV2Error::UnsupportedGeometry {
                        operation: "boolean_v2",
                        ..
                    }) | Err(BrepV2Error::UnsupportedDegeneracy { .. })
                ),
                "non-transverse {case} input must be a typed refusal, got {answer:?}"
            );
        }
    }
}

fn cardinal_cut_with_oblique_tool() -> (BrepBodyV2, BrepBodyV2) {
    let d = 16. * FRAC_1_SQRT_2;
    (
        rect("single-cut:source", [0., 0., 0.], [6., 5., 4.]),
        // The nonbox triangular tool has x>=4, y>=-4, x+y<=d and
        // -1<=z<=5. Its diagonal x+y=d is strictly outside the host's
        // maximum x+y=11. Only the independently witnessed x=4 cuts it.
        exact_ruled_oblique_chart(
            prism(
                "single-cut:tool",
                &[[4., -4.], [4. + d, -4.], [4., d - 4.]],
                -1.,
                5.,
            ),
            16.,
        ),
    )
}

fn cut_support_faces(
    body: &BrepBodyV2,
    normal: Vec3,
    offset: f64,
) -> Vec<(&crate::brep::v2::Face, f64)> {
    let mut out = Vec::new();
    for f in &body.faces {
        if let Surface3D::Plane { frame } = f.surface {
            let n = world_vector(body.placement, frame.normal);
            if n.cross(normal).length() > CHECK {
                continue;
            }
            let points = ring_points(body, f.outer_loop.as_ref().unwrap());
            if points
                .iter()
                .all(|p| (normal.dot(*p) - offset).abs() <= CHECK)
            {
                let oriented = n.dot(normal)
                    * if f.orientation == Orientation::Forward {
                        1.
                    } else {
                        -1.
                    };
                out.push((f, oriented.signum()));
            }
        }
    }
    out
}

fn links_cap(e: &TopologyEvolution, tool: &TopologyRef, cap: &TopologyRef) -> bool {
    e.preserved.iter().any(|v| &v.from == tool && &v.to == cap)
        || e.split
            .iter()
            .any(|v| &v.from == tool && v.into.contains(cap))
        || e.merged
            .iter()
            .any(|v| v.from.contains(tool) && &v.into == cap)
}

#[test]
fn golden_boolean_one_cardinal_cut_of_oblique_tool_keeps_complement_and_cut_owner() {
    let (a, b) = cardinal_cut_with_oblique_tool();
    let normal = Vec3::unit_x();
    let input = cut_support_faces(&b, normal, 4.);
    let [(tool_face, direction)] = input.as_slice() else {
        panic!("missing authored RHS cutter support");
    };
    assert_eq!(*direction, -1.);
    let tool = support_owner(&b, &tool_face.id);

    let i = run(&a, &b, BooleanOpV2::Intersection);
    let swapped = run(&b, &a, BooleanOpV2::Intersection);
    let d = run(&a, &b, BooleanOpV2::Difference);
    let [left] = i.bodies.as_slice() else {
        panic!("intersection should cap one solid");
    };
    let [right] = d.bodies.as_slice() else {
        panic!("difference should cap one solid");
    };
    assert_eq!(
        swapped.bodies, i.bodies,
        "swapping operands must not rename the actual source solid or its cap"
    );
    for (body, history, v, center, interval, sign) in [
        (left, &i.evolution, 40., [5., 2.5, 2.], [4., 6.], -1.),
        (left, &swapped.evolution, 40., [5., 2.5, 2.], [4., 6.], -1.),
        (right, &d.evolution, 80., [2., 2.5, 2.], [0., 4.], 1.),
    ] {
        assert_eq!(body.id, a.id);
        moments(body, v, center);
        intervals(
            &material_intervals(body, Vec3::new(0., 3., 2.), normal),
            &[interval],
        );
        let caps = cut_support_faces(body, normal, 4.);
        let [(cap_face, direction)] = caps.as_slice() else {
            panic!("missing or duplicated Boolean cap");
        };
        assert_eq!(*direction, sign);
        assert!(
            links_cap(history, &tool, &support_owner(body, &cap_face.id)),
            "cap must name the real B face"
        );
    }
    let actual_i = measure(left).unwrap();
    let actual_d = measure(right).unwrap();
    near(actual_i.volume + actual_d.volume, 120.);
    near_point(
        actual_i.centroid * actual_i.volume + actual_d.centroid * actual_d.volume,
        [360., 300., 240.],
    );
}

#[test]
fn golden_boolean_nondyadic_oblique_output_chart_fails_closed() {
    let d = 16. * FRAC_1_SQRT_2;
    let a = rect("uncertifiable-cap:source", [0., 0., 0.], [6., 5., 4.]);
    // Exact authored input wall at x+y=7. Its physical corner exits A
    // on integer lattice points (6,1) and (2,5), but the authoring chart
    // and exact output-lift can differ; first scope must not round/snap.
    let b = exact_ruled_oblique_chart(
        prism(
            "uncertifiable-cap:tool",
            &[[-4., 11. - d], [-4. + d, 11. - d], [-4., 11.]],
            -1.,
            5.,
        ),
        16.,
    );
    for op in [BooleanOpV2::Intersection, BooleanOpV2::Difference] {
        let q = boolean_op(&a, &b, op, TOL);
        assert!(
            matches!(
                q,
                Err(BrepV2Error::UnsupportedGeometry { .. })
                    | Err(BrepV2Error::UnsupportedDegeneracy { .. })
            ),
            "no unproven approximate output cap: {q:?}"
        );
    }
}

use super::ssi_analytic::{
    intersect_supports, SsiConicKind, SsiCurve, SsiParameterMap, SupportIntersection,
};
use crate::brep::v2::{primitives::create_cylinder, sweep_extrude::create_planar_srf, PCurve2D};
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

fn plane_sheet(id: &str, frame: Plane) -> BrepBodyV2 {
    let corners = [[-7., -7.], [7., -7.], [7., 7.], [-7., 7.]];
    let b = create_planar_srf(
        BodyId(id.into()),
        &PlanarProfile {
            frame,
            outer: corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&start, &end)| ProfileSegment::Line { start, end })
                .collect(),
            holes: vec![],
        },
        TOL,
    )
    .unwrap();
    assert_eq!(b.faces.len(), 1);
    b
}

fn cylinder_fixture() -> (BrepBodyV2, FaceId) {
    let cylinder = create_cylinder(
        BodyId("golden:periodic-cylinder".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        5.,
        16.,
    )
    .unwrap();
    validate(&cylinder, TOL).unwrap();
    let wall = cylinder
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .unwrap()
        .id
        .clone();
    (cylinder, wall)
}

fn support_owner(b: &BrepBodyV2, f: &FaceId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity: TopologyId::Face(f.clone()),
    }
}

#[test]
fn golden_boolean_ssi_circle_ellipse_and_reversed_plane_lift_a_periodic_seam() {
    let (cyl, wall) = cylinder_fixture();
    let a = FRAC_1_SQRT_2;
    let oblique = Plane {
        origin: Vec3::new(0., 0., 8.),
        x_axis: Vec3::new(a, 0., a),
        y_axis: Vec3::unit_y(),
        normal: Vec3::new(-a, 0., a),
    };
    let reversed = Plane {
        y_axis: -oblique.y_axis,
        normal: -oblique.normal,
        ..oblique
    };
    let flat = Plane {
        origin: oblique.origin,
        ..Plane::xy()
    };
    for (name, chart, kind, axial_amplitude) in [
        ("horizontal", flat, SsiConicKind::Circle, 0.),
        ("oblique", oblique, SsiConicKind::Ellipse, 5.),
        ("oblique-reversed", reversed, SsiConicKind::Ellipse, 5.),
    ] {
        let plane = plane_sheet(name, chart);
        let source_face = &plane.faces[0].id;
        let answer = intersect_supports(&plane, source_face, &cyl, &wall).unwrap();
        let SupportIntersection::Transverse(branches) = answer else {
            panic!("expected analytic conic");
        };
        let [branch] = branches.as_slice() else {
            panic!("expected one closed branch");
        };
        let SsiCurve::Conic {
            kind: actual_kind,
            center,
            cosine,
            sine,
        } = branch.curve
        else {
            panic!("lost analytic conic");
        };
        assert_eq!(actual_kind, kind);
        assert_eq!(center, Vec3::new(0., 0., 8.));
        assert_eq!(cosine, Vec3::new(5., 0., axial_amplitude));
        assert_eq!(sine, Vec3::new(0., 5., 0.));
        assert_eq!(branch.charts[0].owner, support_owner(&plane, source_face));
        assert_eq!(branch.charts[1].owner, support_owner(&cyl, &wall));
        let SsiParameterMap::Plane(map) = branch.charts[0].map else {
            panic!("missing plane chart");
        };
        assert_eq!(map.chart(), chart);
        let SsiParameterMap::CylinderAngular { axial } = branch.charts[1].map else {
            panic!("missing source-cylinder angular chart");
        };
        assert_eq!(axial, [8., axial_amplitude, 0.]);
        for (u, expected) in [
            (0., [5., 0., 8. + axial_amplitude]),
            (FRAC_PI_2, [0., 5., 8.]),
            (PI, [-5., 0., 8. - axial_amplitude]),
            (3. * FRAC_PI_2, [0., -5., 8.]),
            (TAU, [5., 0., 8. + axial_amplitude]),
        ] {
            let p = center + cosine * u.cos() + sine * u.sin();
            near_point(p, expected);
            near(p.x * p.x + p.y * p.y, 25.);
            near(p.z, 8. + (axial_amplitude / 5.) * p.x);
            let lifted = Vec3::new(5. * u.cos(), 5. * u.sin(), axial[0] + axial[1] * u.cos());
            near_point(lifted, [p.x, p.y, p.z]);
        }
        let authored_point = Vec3::new(0., 5., 8.);
        assert_eq!(
            map.exact_uv(authored_point).unwrap(),
            [0., 5. * chart.y_axis.y]
        );
        let swapped = intersect_supports(&cyl, &wall, &plane, source_face).unwrap();
        let SupportIntersection::Transverse(swapped) = swapped else {
            panic!("lost swapped conic");
        };
        assert_eq!(swapped[0].curve, branch.curve);
        assert_eq!(
            swapped[0].charts,
            [branch.charts[1].clone(), branch.charts[0].clone()]
        );
    }
}

#[test]
fn golden_boolean_ssi_distinguishes_generators_tangency_and_disjoint_supports() {
    let (cyl, wall) = cylinder_fixture();
    let section = |name, x| {
        plane_sheet(
            name,
            Plane {
                origin: Vec3::new(x, 0., 0.),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x(),
            },
        )
    };
    let secant = section("secant:3-4-5", 3.);
    let SupportIntersection::Transverse(branches) =
        intersect_supports(&secant, &secant.faces[0].id, &cyl, &wall).unwrap()
    else {
        panic!("x=3 must cross r=5 in two generators");
    };
    assert_eq!(branches.len(), 2);
    let mut ys = vec![];
    for b in branches {
        let SsiCurve::Line { origin, direction } = b.curve else {
            panic!("not a generator");
        };
        assert_eq!(direction, Vec3::unit_z());
        assert_eq!(origin.x, 3.);
        assert_eq!(origin.z, 0.);
        ys.push(origin.y);
        assert_eq!(
            b.charts[1].map,
            SsiParameterMap::CylinderGenerator {
                radial: [3., origin.y]
            }
        );
        let q = b.plane_line_map(0).unwrap();
        assert_eq!(q.origin, [origin.y, 0.]);
        assert_eq!(q.direction, [0., 1.]);
    }
    ys.sort_by(f64::total_cmp);
    assert_eq!(ys, [-4., 4.]);

    let tangent = section("tangent:seam", 5.);
    let SupportIntersection::Tangent(b) =
        intersect_supports(&tangent, &tangent.faces[0].id, &cyl, &wall).unwrap()
    else {
        panic!("x=R is tangent, neither empty nor transverse");
    };
    assert_eq!(
        b.charts[1].map,
        SsiParameterMap::CylinderGenerator { radial: [5., 0.] }
    );
    let face = cyl.faces.iter().find(|f| f.id == wall).unwrap();
    let ring = cyl
        .loops
        .iter()
        .find(|l| Some(&l.id) == face.outer_loop.as_ref())
        .unwrap();
    let seam: Vec<_> = ring
        .coedges
        .iter()
        .map(|id| find_coedge(&cyl, id))
        .filter_map(|c| {
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                panic!("cylinder charts must be explicit");
            };
            (start[0] == end[0]).then_some((c, start, end))
        })
        .collect();
    let [(a, sa, ea), (b, sb, eb)] = seam.as_slice() else {
        panic!("expected two directed uses of a single model seam");
    };
    assert_eq!(a.edge, b.edge);
    assert_ne!(a.orientation, b.orientation);
    assert_eq!(a.twin.as_ref(), Some(&b.id));
    assert_eq!(b.twin.as_ref(), Some(&a.id));
    near((sa[0] - sb[0]).abs(), TAU);
    assert_eq!(sa[1], eb[1]);
    assert_eq!(sb[1], ea[1]);
    let distant = section("disjoint", 5.25);
    assert_eq!(
        intersect_supports(&distant, &distant.faces[0].id, &cyl, &wall).unwrap(),
        SupportIntersection::Disjoint
    );
}

#[test]
fn golden_boolean_one_ulp_positive_sliver_is_not_disjoint() {
    let a = rect("sliver:A", [0., 0., 0.], [6., 5., 4.]);
    let min_x = f64::from_bits(6.0_f64.to_bits() - 1);
    assert_eq!(6. - min_x, 2_f64.powi(-50));
    let b = rect("sliver:B", [min_x, -1., -1.], [8., 6., 5.]);
    assert!(20. * (6. - min_x) > 0.);
    for op in [BooleanOpV2::Intersection, BooleanOpV2::Difference] {
        let result = boolean_op(&a, &b, op, TOL);
        assert!(
            matches!(
                result,
                Err(BrepV2Error::UnsupportedGeometry { .. }) | Err(BrepV2Error::UnsupportedDegeneracy { .. })
            ),
            "the strictly positive sliver is below the topology tolerance, not ordinary disjoint geometry: {result:?}"
        );
    }
}

#[test]
fn golden_boolean_common_rotation_places_the_cap_and_rays_once() {
    let (mut a, mut b) = cardinal_cut_with_oblique_tool();
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(11., -7., 13.),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    a.placement = pose;
    b.placement = pose;
    // Local x=4 becomes world y=-3 and local (0,3,2) becomes (8,-7,15).
    let normal = Vec3::unit_y();
    let tool = cut_support_faces(&b, normal, -3.);
    let [(tool_face, tool_direction)] = tool.as_slice() else {
        panic!("one actual posed tool face");
    };
    assert_eq!(*tool_direction, -1.);
    for (op, v, world_center, expected_interval, sign) in [
        (
            BooleanOpV2::Intersection,
            40.,
            [8.5, -2., 15.],
            [4., 6.],
            -1.,
        ),
        (BooleanOpV2::Difference, 80., [8.5, -5., 15.], [0., 4.], 1.),
    ] {
        let q = run(&a, &b, op);
        let [body] = q.bodies.as_slice() else {
            panic!("single posed result");
        };
        assert_eq!(body.placement, pose);
        moments(body, v, world_center);
        intervals(
            &material_intervals(body, Vec3::new(8., -7., 15.), normal),
            &[expected_interval],
        );
        let caps = cut_support_faces(body, normal, -3.);
        let [(cap, direction)] = caps.as_slice() else {
            panic!("one transformed cap");
        };
        assert_eq!(*direction, sign);
        assert!(links_cap(
            &q.evolution,
            &support_owner(&b, &tool_face.id),
            &support_owner(body, &cap.id)
        ));
    }
}

fn assert_identity_receipts(
    result: &BooleanResultV2,
    operands: &[&BrepBodyV2],
    carried: &[&BrepBodyV2],
) {
    let refs = |bodies: &[&BrepBodyV2]| {
        bodies
            .iter()
            .flat_map(|b| body_ids(b).into_iter().map(|id| (b.id.clone(), id)))
            .collect::<BTreeSet<_>>()
    };
    let actual_from_ref = |r: &TopologyRef| (r.body.clone(), r.entity.clone());
    let expected_preserved = refs(carried);
    assert_eq!(result.evolution.preserved.len(), expected_preserved.len());
    let found_preserved = result
        .evolution
        .preserved
        .iter()
        .map(|p| {
            assert_eq!(
                p.from, p.to,
                "identity result cannot rename or cross-wire like-named source entities"
            );
            actual_from_ref(&p.from)
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(found_preserved, expected_preserved);
    let original = refs(operands);
    let expected_deleted = original
        .difference(&expected_preserved)
        .cloned()
        .collect::<BTreeSet<_>>();
    let found_deleted = result
        .evolution
        .deleted
        .iter()
        .map(actual_from_ref)
        .collect::<BTreeSet<_>>();
    assert_eq!(found_deleted, expected_deleted);
    assert_eq!(result.evolution.deleted.len(), expected_deleted.len());
    assert!(result.evolution.created.is_empty());
    assert!(result.evolution.split.is_empty());
    assert!(result.evolution.merged.is_empty());
}

#[test]
fn golden_boolean_identity_receipts_do_not_swap_repeated_local_ids() {
    let a = rect("receipt:A", [0., 0., 0.], [6., 5., 4.]);
    let b = rect("receipt:B", [8., 0., 0.], [10., 2., 2.]);
    let interior = rect("receipt:contained", [1., 1., 1.], [3., 3., 3.]);
    // Generated face/loop/edge/vertex names overlap by design; BodyId must
    // qualify their actual owner rather than imply a matching short name.
    assert!(body_ids(&a)
        .intersection(&body_ids(&b))
        .any(|id| matches!(id, TopologyId::Face(_))));
    for (left, right, op, carried) in [
        (&a, &b, BooleanOpV2::Union, vec![&a, &b]),
        (&a, &b, BooleanOpV2::Intersection, vec![]),
        (&a, &b, BooleanOpV2::Difference, vec![&a]),
        (&a, &interior, BooleanOpV2::Union, vec![&a]),
        (&a, &interior, BooleanOpV2::Intersection, vec![&interior]),
        (&interior, &a, BooleanOpV2::Difference, vec![]),
    ] {
        let output = run(left, right, op);
        assert_identity_receipts(&output, &[left, right], &carried);
    }
}

#[path = "exact_multi_support_acceptance.rs"]
mod exact_multi_support_acceptance;
