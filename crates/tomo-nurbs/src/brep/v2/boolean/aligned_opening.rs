//! Booleans of aligned owned boxes where one crosses a single host face.
//!
//! Topology is selected by the exact order of the source support stations.
//! A crossing from outside to the strict interior is a blind pocket, not a
//! through opening even when its back lies inside the model fit tolerance of
//! the opposite face. Represent selected stations once in the host's local
//! binary64 chart; planar masters and lifted trims share those same values.
use super::super::{primitives::Builder, *};
use super::{
    classify::{aligned_box_stations, AlignedBoxStations},
    ops::{finish_with_splits, unused_prefix, BooleanOpV2, BooleanResultV2},
};
use std::{cmp::Ordering::{Greater, Less}, collections::BTreeMap};
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};

type R<T> = Result<T, BrepV2Error>;
type Bounds = [[f64; 3]; 2];
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const SIDES: [Side; 6] = [(0, false), (0, true), (1, false), (1, true), (2, false), (2, true)];
type Side = (usize, bool);

fn point(a: [f64; 3]) -> Vec3 { Vec3::new(a[0], a[1], a[2]) }
fn axis(i: usize) -> Vec3 {
    let mut a = [0.; 3];
    a[i] = 1.;
    point(a)
}
fn corners(bounds: Bounds) -> [Vec3; 8] {
    std::array::from_fn(|i| point(std::array::from_fn(|a| bounds[usize::from(i & (1 << a) != 0)][a])))
}
fn ring((n, high): Side, base: usize, invert: bool) -> [usize; 4] {
    let fixed = usize::from(high) << n;
    let (u, v) = (1 << ((n + 1) % 3), 1 << ((n + 2) % 3));
    let mut r = [fixed, fixed | u, fixed | u | v, fixed | v].map(|k| base + k);
    if high == invert { r.reverse(); }
    r
}
fn chart((n, high): Side, station: f64, invert: bool) -> Plane {
    // No tangent translation: a trim endpoint lifts exactly, by cardinal
    // sign/permutation rather than by subtraction then rounded addition.
    let a = axis((n + 1) % 3);
    let b = axis((n + 2) % 3) * if high == invert { -1. } else { 1. };
    Plane { origin: axis(n) * station, x_axis: a, y_axis: b, normal: a.cross(b) }
}
struct Boundary {
    builder: Builder,
    points: Vec<Vec3>,
    lines: BTreeMap<(usize, usize), usize>,
}
impl Boundary {
    fn new(id: BodyId, placement: RigidPlacement, points: Vec<Vec3>) -> R<Self> {
        let mut builder = Builder::new(id, placement)?;
        for &p in &points { builder.vertex(p); }
        Ok(Self { builder, points, lines: BTreeMap::new() })
    }
    fn uv(&self, frame: Plane, ring: [usize; 4]) -> [[f64; 2]; 4] {
        ring.map(|i| {
            let p = self.points[i];
            [p.dot(frame.x_axis), p.dot(frame.y_axis)]
        })
    }
    fn uses(&mut self, ring: [usize; 4], uv: [[f64; 2]; 4]) -> [(usize, Orientation, PCurve2D); 4] {
        std::array::from_fn(|i| {
            let j = (i + 1) % 4;
            let (a, b) = (ring[i], ring[j]);
            let k = (a.min(b), a.max(b));
            let edge = *self.lines.entry(k).or_insert_with(|| self.builder.line(k.0, k.1));
            (edge, if a < b { Forward } else { Reversed }, PCurve2D::Line { start: uv[i], end: uv[j], domain: UNIT })
        })
    }
    fn face(&mut self, frame: Plane, ring: [usize; 4]) {
        let uv = self.uv(frame, ring);
        let rect = |i: usize| ParameterRange {
            min: uv.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min),
            max: uv.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max),
        };
        let uses = self.uses(ring, uv);
        self.builder.face(Surface3D::Plane { frame }, SurfaceDomain { u: rect(0), v: rect(1) }, Forward, uses);
    }
    fn entrance_hole(&mut self, frame: Plane, rim: [usize; 4]) {
        let uses = self.uses(rim, self.uv(frame, rim));
        self.builder.sheet_hole(uses.into_iter().collect());
    }
}

struct Opening {
    host: Bounds,
    cutter: AlignedBoxStations,
    side: Side,
}
impl Opening {
    fn from_inputs(host: &BrepBodyV2, cutter: &BrepBodyV2, tol: f64) -> Option<Self> {
        let a = validate::cardinal_outer_box_bounds(host, tol)?;
        let b = validate::cardinal_outer_box_bounds(cutter, tol)?;
        let proof = aligned_box_stations(host.placement.frame(), cutter.placement.frame(), a, b).ok()??;
        let order = proof.order;
        let side = SIDES.into_iter().find(|&(n, high)| {
            (0..3).filter(|&i| i != n).all(|i| order[i] == [[Greater, Less]; 2])
                && order[n] == if high { [[Greater, Less], [Greater, Greater]] }
                    else { [[Less, Less], [Greater, Less]] }
        })?;
        Some(Self { host: a, cutter: proof, side })
    }
}

fn support(body: &BrepBodyV2, (n, high): Side) -> R<TopologyRef> {
    let dir = axis(n) * if high { 1. } else { -1. };
    let face = body.faces.iter().find(|face| matches!(face.surface, Surface3D::Plane { frame }
        if frame.normal * if face.orientation == Forward { 1. } else { -1. } == dir));
    face.map(|f| TopologyRef { body: body.id.clone(), entity: TopologyId::Face(f.id.clone()) })
        .ok_or(BrepV2Error::InvalidParameter { field: "boolean_face", reason: "missing owned box support".into() })
}
fn body_ref(body: &BrepBodyV2) -> TopologyRef {
    TopologyRef { body: body.id.clone(), entity: TopologyId::Body(body.id.clone()) }
}
fn named_shell(body: &BrepBodyV2, shell: &Shell) -> TopologyRef {
    TopologyRef { body: body.id.clone(), entity: TopologyId::Shell(shell.id.clone()) }
}

fn host_skeleton(host: &BrepBodyV2, out: &BrepBodyV2) -> R<Vec<PreservedTopology>> {
    let mut vertices = BTreeMap::new();
    let mut links = Vec::new();
    let mapped = |a, b| PreservedTopology {
        from: TopologyRef { body: host.id.clone(), entity: a },
        to: TopologyRef { body: out.id.clone(), entity: b },
    };
    for v in &host.vertices {
        let dst = out.vertices.iter().find(|p| p.position == v.position)
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Vertex(v.id.clone())))?;
        vertices.insert(&v.id, &dst.id);
        links.push(mapped(TopologyId::Vertex(v.id.clone()), TopologyId::Vertex(dst.id.clone())));
    }
    for e in &host.edges {
        let end = |id: &VertexId| vertices.get(id).copied()
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Vertex(id.clone())));
        let (start, end) = (end(&e.start)?, end(&e.end)?);
        let dst = out.edges.iter().find(|p| {
            (&p.start == start && &p.end == end) || (&p.start == end && &p.end == start)
        }).ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(e.id.clone())))?;
        links.push(mapped(TopologyId::Edge(e.id.clone()), TopologyId::Edge(dst.id.clone())));
    }
    Ok(links)
}

pub(super) fn try_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    operation: BooleanOpV2,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    if left.id == right.id { return None; }
    let (host, tool, opening) = match Opening::from_inputs(left, right, tol) {
        Some(opening) => (left, right, opening),
        None if operation != BooleanOpV2::Difference => (right, left, Opening::from_inputs(right, left, tol)?),
        None => return None,
    };
    Some(build(left, right, host, tool, opening, operation, tol))
}

fn build(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    host: &BrepBodyV2,
    tool: &BrepBodyV2,
    Opening { host: a, cutter, side }: Opening,
    operation: BooleanOpV2,
    tol: f64,
) -> R<BooleanResultV2> {
    use BooleanOpV2::{Difference, Intersection, Union};
    let (n, high) = side;
    let entrance = a[usize::from(high)][n];
    let graft_high = high ^ (operation == Union);
    let graft = (n, graft_high);
    let b = cutter.represented(a, (n, usize::from(graft_high), entrance), operation != Intersection)?;
    let mut sources = Vec::new();
    let mut shell = if operation == Intersection {
        let mut shell = Boundary::new(left.id.clone(), host.placement, corners(b).into())?;
        for s in SIDES {
            shell.face(chart(s, b[usize::from(s.1)][s.0], false), ring(s, 0, false));
            sources.push(support(if s == graft { host } else { tool }, s)?);
        }
        shell
    } else {
        let inward = operation == Difference;
        let pts = corners(a).into_iter().chain(corners(b)).collect();
        let mut shell = Boundary::new(left.id.clone(), host.placement, pts)?;
        let entry = chart(side, entrance, false);
        shell.face(entry, ring(side, 0, false));
        shell.entrance_hole(entry, ring(graft, 8, inward));
        sources.push(support(host, side)?);
        for s in SIDES.into_iter().filter(|s| *s != side) {
            shell.face(chart(s, a[usize::from(s.1)][s.0], false), ring(s, 0, false));
            sources.push(support(host, s)?);
        }
        for s in SIDES.into_iter().filter(|s| *s != graft) {
            shell.face(chart(s, b[usize::from(s.1)][s.0], inward), ring(s, 8, inward));
            sources.push(support(tool, s)?);
        }
        shell
    }.builder.finish()?;
    super::level_graph_cylinder::rename(&mut shell, &unused_prefix(left, "aligned-opening", &right.id.0));
    let mut preserved: Vec<_> = sources.into_iter().zip(&shell.faces).map(|(from, f)| PreservedTopology {
        from, to: TopologyRef { body: shell.id.clone(), entity: TopologyId::Face(f.id.clone()) },
    }).collect();
    if operation != Intersection {
        preserved.extend(host_skeleton(host, &shell)?);
    }
    let mut merged = Vec::new();
    let shell_ref = named_shell(&shell, &shell.shells[0]);
    if operation == Difference {
        preserved.push(PreservedTopology { from: body_ref(left), to: body_ref(&shell) });
        preserved.push(PreservedTopology { from: named_shell(left, &left.shells[0]), to: shell_ref });
    } else {
        merged.push(MergedTopology { from: vec![body_ref(left), body_ref(right)], into: body_ref(&shell) });
        merged.push(MergedTopology { from: vec![named_shell(left, &left.shells[0]), named_shell(right, &right.shells[0])], into: shell_ref });
    }
    finish_with_splits(left, right, vec![shell], preserved, vec![], merged, tol)
}

#[cfg(test)]
#[path = "aligned_opening_tests.rs"]
mod tests;
