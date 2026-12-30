//! Shell a certified convex plane/line cell through selected face regions.
//! For adjacent openings, cancel the shared middle rail, not the material
//! endpoints. No tessellation, proximity sewing, or supporting-plane repair.
//! A finite local chart-lift bound certifies engineering-sized oblique rails;
//! the strict analytic SSI API itself remains unchanged.
use super::shell_offset::offset_material_supports;
use crate::brep::v2::{
    edit::{frame, parameter, same_ids, unstable, unsupported, EditedBody, Graph},
    *,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

#[path = "shell_annular_opening.rs"]
mod annular;

const OP: &str = "shell_openings";
const LIMIT: usize = 4096;
type R<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];

fn ambiguous() -> BrepV2Error {
    unstable(OP, "selected aperture contact or rim is not certified")
}
fn invert(o: Orientation) -> Orientation {
    match o {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn trim(c: &Coedge) -> R<(Uv, Uv, ParameterRange)> {
    if let PCurve2D::Line { start, end, domain } = c.pcurve {
        Ok((start, end, domain))
    } else {
        Err(unsupported(OP, "nonlinear opening trim"))
    }
}

struct Index<'a> {
    faces: BTreeMap<FaceId, &'a Face>,
    loops: BTreeMap<LoopId, &'a Loop>,
    uses: BTreeMap<CoedgeId, &'a Coedge>,
    edges: BTreeMap<EdgeId, &'a Edge>,
    vertices: BTreeMap<VertexId, Vec3>,
}
impl<'a> Index<'a> {
    fn new(b: &'a BrepBodyV2) -> Self {
        Self {
            faces: b.faces.iter().map(|r| (r.id.clone(), r)).collect(),
            loops: b.loops.iter().map(|r| (r.id.clone(), r)).collect(),
            uses: b.coedges.iter().map(|r| (r.id.clone(), r)).collect(),
            edges: b.edges.iter().map(|r| (r.id.clone(), r)).collect(),
            vertices: b
                .vertices
                .iter()
                .map(|r| (r.id.clone(), r.position))
                .collect(),
        }
    }
    fn face_loop(&self, f: &Face) -> R<&'a Loop> {
        f.outer_loop
            .as_ref()
            .and_then(|id| self.loops.get(id))
            .copied()
            .ok_or_else(|| unsupported(OP, "opening face has no outer loop"))
    }
    fn endpoint(&self, c: &Coedge) -> (&VertexId, &VertexId) {
        let e = self.edges[&c.edge];
        if c.orientation == Orientation::Forward {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        }
    }
}

// The two planes are actual retained supports, already certified by the
// convex support solver and native graph validator. A common owned edge and
// transverse local frames determine their line; an independently rounded
// exact-rational SSI of those same supports is not required for shelling.
fn plane_contact(b: &Index<'_>, a: &FaceId, z: &FaceId) -> R<([Plane; 2], Vec3)> {
    let charts = [frame(b.faces[a], OP)?, frame(b.faces[z], OP)?];
    let d = charts[0].normal.cross(charts[1].normal);
    let length = d.length();
    if !length.is_finite() || length <= 64. * f64::EPSILON {
        return Err(ambiguous());
    }
    Ok((charts, d * (1. / length)))
}

// Relative length residual plus a bound on the arithmetic in the body
// chart. No world-coordinate scaling and no point or chart modification.
fn local_residual(a: Vec3, b: Vec3, scale: f64, tolerance: f64) -> bool {
    let d = a - b;
    let bound = d.length().next_up() + (32. * f64::EPSILON * scale).next_up();
    bound.is_finite() && bound <= tolerance
}

fn lies_on_chart(chart: Plane, point: Vec3, tolerance: f64) -> bool {
    let d = point - chart.origin;
    let u = d.dot(chart.x_axis);
    let v = d.dot(chart.y_axis);
    let lifted = chart.x_axis * u + chart.y_axis * v;
    local_residual(d, lifted, d.length() + u.abs() + v.abs(), tolerance)
}

fn check_chart(b: &Index<'_>, f: &Face, chart: Plane, tolerance: f64) -> R<()> {
    for id in &b.face_loop(f)?.coedges {
        let c = b.uses[id];
        let (a, z) = b.endpoint(c);
        let (u, v, _) = trim(c)?;
        for (point, uv) in [(b.vertices[a], u), (b.vertices[z], v)] {
            let local = point - chart.origin;
            let lifted = chart.x_axis * uv[0] + chart.y_axis * uv[1];
            if !local_residual(
                local,
                lifted,
                local.length() + uv[0].abs() + uv[1].abs(),
                tolerance,
            ) {
                return Err(ambiguous());
            }
        }
    }
    Ok(())
}

fn label(prefix: &str, kind: &str, id: &str) -> String {
    format!("{prefix}{kind}:{id}")
}
fn fresh_prefix(body: &BrepBodyV2, name: &str) -> String {
    let used: BTreeSet<_> = same_ids(body)
        .preserved
        .into_iter()
        .filter_map(|r| match r.from.entity {
            TopologyId::Shell(x) => Some(x.0),
            TopologyId::Face(x) => Some(x.0),
            TopologyId::Loop(x) => Some(x.0),
            TopologyId::Coedge(x) => Some(x.0),
            TopologyId::Edge(x) => Some(x.0),
            TopologyId::Vertex(x) => Some(x.0),
            TopologyId::Body(_) => None,
        })
        .collect();
    let mut prefix = name.to_owned();
    while used
        .range(prefix.clone()..)
        .next()
        .is_some_and(|id| id.starts_with(&prefix))
    {
        prefix.push(':');
    }
    prefix
}
fn inner_vertex(prefix: &str, v: &VertexId) -> VertexId {
    VertexId(label(prefix, "inner-v", &v.0))
}
fn inner_edge(prefix: &str, e: &EdgeId) -> EdgeId {
    EdgeId(label(prefix, "inner-e", &e.0))
}
fn edge_part(prefix: &str, e: &EdgeId, at_end: bool) -> EdgeId {
    EdgeId(label(
        prefix,
        if at_end { "rail-end" } else { "rail-start" },
        &e.0,
    ))
}
fn branch_label(id: &str, branch: usize) -> String {
    format!("{}:{id}:{branch}", id.len())
}
fn put_line(
    id: EdgeId,
    start: VertexId,
    end: VertexId,
    points: &BTreeMap<VertexId, Vec3>,
    domain: ParameterRange,
) -> Edge {
    Edge {
        id,
        curve: Curve3D::Line {
            start: points[&start],
            end: points[&end],
        },
        start,
        end,
        domain,
    }
}

fn cycle_indices(cs: &[Coedge], edges: &BTreeMap<EdgeId, &Edge>) -> R<Vec<Vec<usize>>> {
    let mut from = BTreeMap::new();
    let mut to = BTreeSet::new();
    let mut next = Vec::with_capacity(cs.len());
    for (i, coedge) in cs.iter().enumerate() {
        let e = *edges.get(&coedge.edge).ok_or_else(ambiguous)?;
        let (a, b) = if coedge.orientation == Orientation::Forward {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        };
        if a == b || from.insert(a, i).is_some() || !to.insert(b) {
            return Err(ambiguous());
        }
        next.push(b);
    }
    if cs.is_empty() || from.keys().any(|k| !to.contains(k)) {
        return Err(ambiguous());
    }
    let mut seen = BTreeSet::new();
    let mut rings = Vec::new();
    // Stable vertex keys determine the canonical first use of each piece.
    for &start in from.values() {
        if seen.contains(&start) {
            continue;
        }
        let mut i = start;
        let mut ring = Vec::new();
        while seen.insert(i) {
            ring.push(i);
            i = *from.get(next[i]).ok_or_else(ambiguous)?;
        }
        if i != start || ring.len() < 3 {
            return Err(ambiguous());
        }
        rings.push(ring);
    }
    Ok(rings)
}

fn tight_domain<'a>(cs: impl IntoIterator<Item = &'a Coedge>) -> R<SurfaceDomain> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for c in cs {
        let (u, v, _) = trim(c)?;
        for k in 0..2 {
            lo[k] = lo[k].min(u[k]).min(v[k]);
            hi[k] = hi[k].max(u[k]).max(v[k]);
        }
    }
    if (0..2).any(|k| !(lo[k].is_finite() && hi[k].is_finite() && hi[k] > lo[k])) {
        return Err(ambiguous());
    }
    Ok(SurfaceDomain {
        u: ParameterRange {
            min: lo[0],
            max: hi[0],
        },
        v: ParameterRange {
            min: lo[1],
            max: hi[1],
        },
    })
}

fn reverse_inner(c: &Coedge, prefix: &str) -> R<Coedge> {
    let (start, end, domain) = trim(c)?;
    Ok(Coedge {
        id: CoedgeId(label(prefix, "inner-c", &c.id.0)),
        edge: inner_edge(prefix, &c.edge),
        twin: None,
        orientation: invert(c.orientation),
        pcurve: PCurve2D::Line {
            start: end,
            end: start,
            domain,
        },
    })
}

type Children = BTreeMap<TopologyId, Vec<TopologyId>>;
fn split_c(
    c: &Coedge,
    q: &Coedge,
    prefix: &str,
    splits: &mut Children,
    discard_start: bool,
    discard_end: bool,
) -> R<Vec<Coedge>> {
    let (u, v, domain) = trim(c)?;
    let (x, y, _) = trim(q)?;
    if c.orientation != q.orientation {
        return Err(ambiguous());
    }
    let reversed = c.orientation == Orientation::Reversed;
    let part = |tail, start, end| Coedge {
        id: CoedgeId(label(
            prefix,
            if tail { "use-end" } else { "use-start" },
            &c.id.0,
        )),
        edge: edge_part(prefix, &c.edge, tail),
        twin: None,
        orientation: c.orientation,
        pcurve: PCurve2D::Line { start, end, domain },
    };
    let discarded = if reversed {
        [discard_end, discard_start]
    } else {
        [discard_start, discard_end]
    };
    let mut out = vec![];
    if !discarded[0] {
        out.push(part(reversed, u, x));
    }
    if !discarded[1] {
        out.push(part(!reversed, y, v));
    }
    if out.len() < 2 {
        if let Some(p) = out.first_mut() {
            p.id = c.id.clone();
            p.edge = c.edge.clone();
        }
        return Ok(out);
    }
    splits.insert(
        TopologyId::Coedge(c.id.clone()),
        out.iter()
            .map(|p| TopologyId::Coedge(p.id.clone()))
            .collect(),
    );
    Ok(out)
}

struct Faces {
    faces: Vec<Face>,
    loops: Vec<Loop>,
    coedges: Vec<Coedge>,
}
impl Faces {
    fn add_loop(&mut self, id: LoopId, cs: impl IntoIterator<Item = Coedge>) {
        let cs: Vec<_> = cs.into_iter().collect();
        self.loops.push(Loop {
            id,
            coedges: cs.iter().map(|c| c.id.clone()).collect(),
        });
        self.coedges.extend(cs);
    }
    fn sew(&mut self, edges: &BTreeMap<EdgeId, &Edge>) -> R<()> {
        let mut owners = BTreeMap::<&EdgeId, Vec<usize>>::new();
        for (i, c) in self.coedges.iter().enumerate() {
            owners.entry(&c.edge).or_default().push(i);
        }
        if owners.len() != edges.len() {
            return Err(ambiguous());
        }
        let pairs = owners
            .values()
            .map(|ids| {
                let [l, r] = **ids else {
                    return Err(ambiguous());
                };
                if self.coedges[l].orientation == self.coedges[r].orientation {
                    return Err(ambiguous());
                }
                Ok((l, r))
            })
            .collect::<R<Vec<_>>>()?;
        drop(owners);
        for (a, b) in pairs {
            self.coedges[a].twin = Some(self.coedges[b].id.clone());
            self.coedges[b].twin = Some(self.coedges[a].id.clone());
        }
        Ok(())
    }
}

fn topology_evolution(
    old: &BrepBodyV2,
    new: &BrepBodyV2,
    splits: Children,
) -> R<TopologyEvolution> {
    let prior: BTreeSet<_> = same_ids(old)
        .preserved
        .into_iter()
        .map(|r| r.from.entity)
        .collect();
    let present: BTreeSet<_> = same_ids(new)
        .preserved
        .into_iter()
        .map(|r| r.from.entity)
        .collect();
    let outputs: BTreeSet<_> = splits.values().flatten().cloned().collect();
    if !outputs.is_subset(&present)
        || outputs.len() != splits.values().map(Vec::len).sum::<usize>()
        || splits
            .keys()
            .any(|id| !prior.contains(id) || present.contains(id))
    {
        return Err(ambiguous());
    }
    let wrap = |entity: TopologyId| TopologyRef {
        body: old.id.clone(),
        entity,
    };
    let mut e = TopologyEvolution::default();
    for id in &prior {
        let from = wrap(id.clone());
        if let Some(children) = splits.get(id) {
            e.split.push(SplitTopology {
                from,
                into: children.iter().cloned().map(wrap).collect(),
            });
        } else if present.contains(id) {
            e.preserved.push(PreservedTopology {
                to: from.clone(),
                from,
            });
        } else {
            e.deleted.push(from);
        }
    }
    e.created = present
        .difference(&prior)
        .filter(|id| !outputs.contains(*id))
        .cloned()
        .map(wrap)
        .collect();
    Ok(e)
}

/// Hollow a fixed-incidence convex polyhedron without independently drilling
/// annuli into faces that share a rim edge. The shared middle rail is removed,
/// while its surviving end spans become one pair of correctly twinned edges
/// per end. Split rim components have their own face/loop lineage. Exact
/// isolated openings use the established certified shell-opening path.
pub fn shell_openings(
    body: &BrepBodyV2,
    opening_faces: &[FaceId],
    inward_thickness: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if !inward_thickness.is_finite()
        || inward_thickness <= tolerance
        || !tolerance.is_finite()
        || tolerance <= 0.
    {
        return Err(parameter(
            "inward_thickness",
            "expected positive thickness above a positive finite tolerance",
        ));
    }
    if opening_faces.is_empty()
        || opening_faces.len() >= body.faces.len()
        || body.coedges.len() > LIMIT
    {
        return Err(parameter(
            "opening_faces",
            "select some but not all faces of a bounded shell",
        ));
    }
    let selected: BTreeSet<_> = opening_faces.iter().cloned().collect();
    if selected.len() != opening_faces.len() {
        return Err(parameter("opening_faces", "duplicate opening face"));
    }
    let inner = offset_material_supports(body, &selected, -inward_thickness, tolerance)?.body;
    sew_prepared_openings(body, inner, &selected, tolerance)
}

/// Both hulls come from the same certified convex incidence; aperture
/// supports retain the exact source charts. This step never offsets a hull.
pub(super) fn sew_prepared_openings(
    body: &BrepBodyV2,
    inner_body: BrepBodyV2,
    selected: &BTreeSet<FaceId>,
    tolerance: f64,
) -> R<EditedBody> {
    let graph = Graph::build(body, tolerance)?;
    graph.require_planar_closed(body, OP)?;
    let outer = Index::new(body);
    if let Some(id) = selected.iter().find(|id| !outer.faces.contains_key(*id)) {
        return Err(BrepV2Error::MissingReference(TopologyId::Face(id.clone())));
    }
    if selected.len() == 1 && body.faces.iter().any(|f| !f.inner_loops.is_empty()) {
        return annular::sew(body, inner_body, selected, tolerance);
    }
    let mut owners = BTreeMap::<EdgeId, Vec<FaceId>>::new();
    for f in &body.faces {
        if !f.inner_loops.is_empty() {
            return Err(unsupported(OP, "requires singly bounded source faces"));
        }
        for id in &outer.face_loop(f)?.coedges {
            owners
                .entry(outer.uses[id].edge.clone())
                .or_default()
                .push(f.id.clone());
        }
    }
    let joined: BTreeMap<_, _> = owners
        .iter()
        .filter(|(_, fs)| fs.len() == 2 && fs.iter().all(|f| selected.contains(f)))
        .map(|(e, fs)| (e.clone(), fs))
        .collect();
    if joined.is_empty() {
        return super::shell_open_faces::sew_open_faces(body, inner_body, selected, tolerance);
    }
    if graph.vertex_faces.values().any(|fs| {
        let count = fs.iter().filter(|f| selected.contains(*f)).count();
        count != 0 && fs.len() != 3
    }) {
        return Err(unsupported(
            OP,
            "adjacent apertures require trihedral incident supports",
        ));
    }
    let inner = Index::new(&inner_body);
    // At a vertex with three stationary aperture supports the two hulls
    // contain the exact same point. It is removed with the aperture union,
    // not welded into the resulting material boundary.
    let discarded: BTreeSet<_> = graph
        .vertex_faces
        .iter()
        .filter(|(_, fs)| fs.len() == 3 && fs.iter().all(|f| selected.contains(f)))
        .map(|(id, _)| id.clone())
        .collect();
    if discarded
        .iter()
        .any(|v| outer.vertices.get(v) != inner.vertices.get(v))
    {
        return Err(ambiguous());
    }
    super::shell_open_faces::certify_open_clearance(body, &inner_body, selected, tolerance)?;
    for f in &body.faces {
        if selected.contains(&f.id) && f.surface != inner.faces[&f.id].surface {
            return Err(ambiguous());
        }
    }

    let mut checked = BTreeSet::new();
    for (eid, fs) in &joined {
        let (charts, axis) = plane_contact(&outer, &fs[0], &fs[1])?;
        for (id, chart) in fs.iter().zip(charts) {
            if checked.insert(id) {
                check_chart(&outer, outer.faces[id], chart, tolerance)?;
                check_chart(&inner, inner.faces[id], chart, tolerance)?;
            }
        }
        let e = outer.edges[eid];
        let q = inner.edges[eid];
        if e.start != q.start || e.end != q.end {
            return Err(ambiguous());
        }
        let p = [
            outer.vertices[&e.start],
            inner.vertices[&q.start],
            inner.vertices[&q.end],
            outer.vertices[&e.end],
        ];
        if e.curve
            != (Curve3D::Line {
                start: p[0],
                end: p[3],
            })
            || q.curve
                != (Curve3D::Line {
                    start: p[1],
                    end: p[2],
                })
        {
            return Err(ambiguous());
        }
        if !p.into_iter().all(|p| {
            charts
                .into_iter()
                .all(|chart| lies_on_chart(chart, p, tolerance))
        }) {
            return Err(ambiguous());
        }
        // Relative rail coordinates avoid catastrophic cancellation for
        // surveyed models. Each of the four points must actually lie on
        // one line within the tolerance, not just share two face labels.
        let along = p.map(|point| {
            let d = point - p[0];
            (d, d.dot(axis))
        });
        if !along
            .iter()
            .all(|&(d, x)| local_residual(d, axis * x, d.length() + x.abs(), tolerance))
        {
            return Err(ambiguous());
        }
        let x = along.map(|(_, x)| x);
        let direction = if x[3] > x[0] { 1. } else { -1. };
        let allowed = [
            discarded.contains(&e.start),
            false,
            discarded.contains(&e.end),
        ];
        if !x.windows(2).zip(allowed).all(|(w, removed)| {
            let gap = (w[1] - w[0]) * direction;
            if removed {
                gap == 0.
            } else {
                gap.is_finite() && gap.next_down() > tolerance
            }
        }) {
            return Err(unstable(
                OP,
                "contact rail would touch or collapse an endpoint",
            ));
        }
    }

    let prefix = fresh_prefix(body, "shell:joined:");
    let mut vertices: Vec<_> = body
        .vertices
        .iter()
        .filter(|v| !discarded.contains(&v.id))
        .cloned()
        .collect();
    vertices.extend(
        inner_body
            .vertices
            .iter()
            .filter(|v| !discarded.contains(&v.id))
            .map(|v| Vertex {
                id: inner_vertex(&prefix, &v.id),
                position: v.position,
            }),
    );
    let mut physical = BTreeSet::new();
    if vertices
        .iter()
        .any(|v| !physical.insert(xyz(v.position).map(|x| if x == 0. { 0 } else { x.to_bits() })))
    {
        return Err(unstable(
            OP,
            "distinct source and displaced vertices coincide",
        ));
    }
    let points: BTreeMap<_, _> = vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect();
    let mut edges = Vec::new();
    let mut splits = Children::new();
    for e in &body.edges {
        if joined.contains_key(&e.id) {
            let start = !discarded.contains(&e.start);
            let end = !discarded.contains(&e.end);
            let a = if end {
                edge_part(&prefix, &e.id, false)
            } else {
                e.id.clone()
            };
            let z = if start {
                edge_part(&prefix, &e.id, true)
            } else {
                e.id.clone()
            };
            if start {
                edges.push(put_line(
                    a.clone(),
                    e.start.clone(),
                    inner_vertex(&prefix, &e.start),
                    &points,
                    e.domain,
                ));
            }
            if end {
                edges.push(put_line(
                    z.clone(),
                    inner_vertex(&prefix, &e.end),
                    e.end.clone(),
                    &points,
                    e.domain,
                ));
            }
            if start && end {
                splits.insert(
                    TopologyId::Edge(e.id.clone()),
                    vec![TopologyId::Edge(a), TopologyId::Edge(z)],
                );
            }
        } else {
            if discarded.contains(&e.start) || discarded.contains(&e.end) {
                return Err(ambiguous());
            }
            edges.push(e.clone());
        }
    }
    for e in &inner_body.edges {
        if !joined.contains_key(&e.id) {
            let mut edge = e.clone();
            edge.id = inner_edge(&prefix, &e.id);
            edge.start = inner_vertex(&prefix, &e.start);
            edge.end = inner_vertex(&prefix, &e.end);
            edges.push(edge);
        }
    }
    let ends = edges.iter().map(|e| (e.id.clone(), e)).collect();
    let mut out = Faces {
        faces: Vec::new(),
        loops: Vec::new(),
        coedges: Vec::new(),
    };
    for f in &body.faces {
        let ring = outer.face_loop(f)?;
        let mut face = f.clone();
        let mut boundary = Vec::new();
        let mut touches = false;
        for id in &ring.coedges {
            let c = outer.uses[id];
            if joined.contains_key(&c.edge) {
                touches = true;
                let e = outer.edges[&c.edge];
                boundary.extend(split_c(
                    c,
                    inner.uses[id],
                    &prefix,
                    &mut splits,
                    discarded.contains(&e.start),
                    discarded.contains(&e.end),
                )?);
            } else {
                boundary.push(c.clone());
            }
        }
        if !selected.contains(&f.id) {
            out.add_loop(ring.id.clone(), boundary);
            out.faces.push(face);
            continue;
        }
        let cavity = inner.face_loop(inner.faces[&f.id])?;
        let aperture = cavity
            .coedges
            .iter()
            .rev()
            .map(|id| inner.uses[id])
            .filter(|c| !joined.contains_key(&c.edge))
            .map(|c| reverse_inner(c, &prefix))
            .collect::<R<Vec<_>>>()?;
        if !touches {
            let id = LoopId(label(&prefix, "inner-l", &cavity.id.0));
            out.add_loop(ring.id.clone(), boundary);
            out.add_loop(id.clone(), aperture);
            face.inner_loops.push(id);
            out.faces.push(face);
            continue;
        }
        boundary.extend(aperture);
        let rings = cycle_indices(&boundary, &ends)?;
        let mut face_children = Vec::new();
        let mut loop_children = Vec::new();
        for (i, piece) in rings.iter().enumerate() {
            let mut f = face.clone();
            let mut id = ring.id.clone();
            if rings.len() > 1 {
                f.id = FaceId(label(&prefix, "rim-f", &branch_label(&f.id.0, i)));
                id = LoopId(label(&prefix, "rim-l", &branch_label(&ring.id.0, i)));
                face_children.push(TopologyId::Face(f.id.clone()));
                loop_children.push(TopologyId::Loop(id.clone()));
            }
            f.outer_loop = Some(id.clone());
            f.domain = tight_domain(piece.iter().map(|&i| &boundary[i]))?;
            out.add_loop(id, piece.iter().map(|&k| boundary[k].clone()));
            out.faces.push(f);
        }
        if rings.len() > 1 {
            splits.insert(TopologyId::Face(face.id.clone()), face_children);
            splits.insert(TopologyId::Loop(ring.id.clone()), loop_children);
        }
    }
    for f in &inner_body.faces {
        if selected.contains(&f.id) {
            continue;
        }
        let ring = inner.face_loop(f)?;
        let id = LoopId(label(&prefix, "inner-l", &ring.id.0));
        let mut face = f.clone();
        face.id = FaceId(label(&prefix, "inner-f", &f.id.0));
        face.orientation = invert(f.orientation);
        face.outer_loop = Some(id.clone());
        out.add_loop(
            id,
            ring.coedges
                .iter()
                .rev()
                .map(|id| reverse_inner(inner.uses[id], &prefix))
                .collect::<R<Vec<_>>>()?,
        );
        out.faces.push(face);
    }
    out.sew(&ends)?;
    let mut new = body.clone();
    new.shells[0].faces = out.faces.iter().map(|f| f.id.clone()).collect();
    new.faces = out.faces;
    new.loops = out.loops;
    new.coedges = out.coedges;
    new.edges = edges;
    new.vertices = vertices;
    validate::validate(&new, tolerance)?;
    let evolution = topology_evolution(body, &new, splits)?;
    Ok(EditedBody {
        body: new,
        evolution,
    })
}

#[cfg(test)]
use crate::brep::v2::edit::normal;
#[cfg(test)]
#[path = "shell_openings_tests.rs"]
mod tests;
