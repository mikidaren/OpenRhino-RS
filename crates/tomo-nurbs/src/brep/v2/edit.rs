//! Exact planar direct edits, in body-local metres. A successful edit repairs
//! no input and keeps the rigid placement separate from geometry.
//!
//! The support-edit family retains the shell incidence. It shifts authored
//! planes, intersects their actual incident trihedra, reconstructs line/UV
//! trims and validates the result. It never substitutes a display mesh.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const OFFSET: &str = "offset_face";
const PUSH_PULL: &str = "push_pull_face";
const MOVE_EDGE: &str = "move_edge";

#[path = "edit_open_planar_split.rs"]
mod open_planar_split;
pub use open_planar_split::{split_open_planar_sheet, SplitOpenSheet};

#[path = "wave5_face_boundary.rs"]
mod wave5_face_boundary;
pub(super) use wave5_face_boundary::move_face_to_boundary;

#[path = "edit_translated_cap.rs"]
mod translated_cap;
pub(super) use translated_cap::{scale_axial_mixed_prism, shorten_normal_end_layer};
#[path = "edit_translated_collar.rs"]
mod translated_collar;
pub(super) use translated_collar::try_extrude as try_extrude_translated_collar;

/// A new body revision and its body-qualified lineage. An error returns
/// neither and leaves the borrowed input untouched.
#[derive(Debug, Clone, PartialEq)]
pub struct EditedBody {
    pub body: BrepBodyV2,
    pub evolution: TopologyEvolution,
}

pub(super) fn unsupported(operation: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation,
        reason: reason.into(),
    }
}
pub(super) fn unstable(operation: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation,
        reason: reason.into(),
    }
}
pub(super) fn parameter(field: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}
fn finite(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.is_finite())
}
fn max_abs(p: Vec3) -> f64 {
    p.x.abs().max(p.y.abs()).max(p.z.abs())
}
fn close(p: Vec3, q: Vec3, t: f64) -> bool {
    let d = p - q;
    finite(d) && max_abs(d) <= t
}
fn dot(a: Vec3, b: Vec3) -> f64 {
    (a.x * b.x + a.y * b.y) + a.z * b.z
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}
fn dot_matches(a: Vec3, b: Vec3, want: f64, t: f64) -> bool {
    // Relative arithmetic in the body chart, not a tolerance proportional
    // to the world placement or absolute source coordinates. The slack
    // bounds three products, two sums and the final residual subtraction.
    let scale = (a.x * b.x).abs() + (a.y * b.y).abs() + (a.z * b.z).abs() + want.abs();
    let residual = (dot(a, b) - want).abs();
    let bound =
        (residual.next_up() + (16. * f64::EPSILON * scale + f64::MIN_POSITIVE).next_up()).next_up();
    bound.is_finite() && bound <= t
}
pub(super) fn frame(face: &Face, op: &'static str) -> R<Plane> {
    match face.surface {
        Surface3D::Plane { frame } => Ok(frame),
        _ => Err(unsupported(op, "requires planar face supports")),
    }
}
pub(super) fn normal(face: &Face, op: &'static str) -> R<Vec3> {
    let n = frame(face, op)?.normal;
    Ok(if face.orientation == Orientation::Forward {
        n
    } else {
        -n
    })
}
pub(super) fn check_distance(distance: f64, tolerance: f64) -> R<()> {
    if !distance.is_finite() || distance.abs() <= tolerance {
        return Err(parameter(
            "distance",
            "expected a finite signed length exceeding the edit tolerance",
        ));
    }
    Ok(())
}

pub(super) struct Graph {
    faces: BTreeMap<FaceId, usize>,
    edges: BTreeMap<EdgeId, usize>,
    loops: BTreeMap<LoopId, usize>,
    coedges: BTreeMap<CoedgeId, usize>,
    vertices: BTreeMap<VertexId, usize>,
    pub(super) vertex_faces: BTreeMap<VertexId, BTreeSet<FaceId>>,
    edge_faces: BTreeMap<EdgeId, BTreeSet<FaceId>>,
}

impl Graph {
    pub(super) fn build(body: &BrepBodyV2, tolerance: f64) -> R<Self> {
        super::validate::validate(body, tolerance)?;
        macro_rules! indices {
            ($field:ident) => {
                body.$field
                    .iter()
                    .enumerate()
                    .map(|(i, row)| (row.id.clone(), i))
                    .collect()
            };
        }
        let mut out = Self {
            faces: indices!(faces),
            edges: indices!(edges),
            loops: indices!(loops),
            coedges: indices!(coedges),
            vertices: indices!(vertices),
            vertex_faces: BTreeMap::new(),
            edge_faces: BTreeMap::new(),
        };
        // Every lookup below follows ownership which native validation has
        // already certified (including the exact opposite edge twins).
        for face in &body.faces {
            for lid in face.outer_loop.iter().chain(&face.inner_loops) {
                for cid in &body.loops[out.loops[lid]].coedges {
                    let c = &body.coedges[out.coedges[cid]];
                    let e = &body.edges[out.edges[&c.edge]];
                    out.edge_faces
                        .entry(e.id.clone())
                        .or_default()
                        .insert(face.id.clone());
                    for id in [&e.start, &e.end] {
                        out.vertex_faces
                            .entry(id.clone())
                            .or_default()
                            .insert(face.id.clone());
                    }
                }
            }
        }
        Ok(out)
    }

    fn face(&self, id: &FaceId) -> R<usize> {
        self.faces
            .get(id)
            .copied()
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Face(id.clone())))
    }

    fn edge(&self, id: &EdgeId) -> R<usize> {
        self.edges
            .get(id)
            .copied()
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(id.clone())))
    }

    pub(super) fn require_planar_closed(&self, body: &BrepBodyV2, op: &'static str) -> R<()> {
        if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
            || body
                .faces
                .iter()
                .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
            || body
                .edges
                .iter()
                .any(|e| e.domain != UNIT || !matches!(e.curve, Curve3D::Line { .. }))
            || body
                .coedges
                .iter()
                .any(|c| !matches!(c.pcurve, PCurve2D::Line { .. }))
        {
            return Err(unsupported(
                op,
                "requires one closed planar shell with finite line edges and line pcurves",
            ));
        }
        Ok(())
    }
}

pub(super) fn same_ids(body: &BrepBodyV2) -> TopologyEvolution {
    let mut ids = vec![TopologyId::Body(body.id.clone())];
    macro_rules! add {
        ($field:ident, $kind:ident) => {
            ids.extend(
                body.$field
                    .iter()
                    .map(|row| TopologyId::$kind(row.id.clone())),
            );
        };
    }
    add!(shells, Shell);
    add!(faces, Face);
    add!(loops, Loop);
    add!(coedges, Coedge);
    add!(edges, Edge);
    add!(vertices, Vertex);
    ids.sort();
    TopologyEvolution {
        preserved: ids
            .into_iter()
            .map(|entity| {
                let from = TopologyRef {
                    body: body.id.clone(),
                    entity,
                };
                PreservedTopology {
                    to: from.clone(),
                    from,
                }
            })
            .collect(),
        ..TopologyEvolution::default()
    }
}

fn intersection_delta(equations: [(Vec3, f64); 3], op: &'static str) -> R<Vec3> {
    let [(u, a), (v, b), (w, c)] = equations;
    let vw = cross(v, w);
    let wu = cross(w, u);
    let uv = cross(u, v);
    let det = dot(u, vw);
    // The native plane proof established unit-scale normals. Decline close
    // to the roundoff bound of the determinant instead of choosing a
    // nearest solution in a singular/ambiguous vertex star.
    if !det.is_finite() || det.abs() <= 64. * f64::EPSILON {
        return Err(unstable(
            op,
            "affected vertex has ill-conditioned plane incidence",
        ));
    }
    let delta = (vw * a + wu * b + uv * c) * (1. / det);
    if !finite(delta) {
        return Err(unstable(
            op,
            "incident plane intersection is not representable",
        ));
    }
    Ok(delta)
}

/// Owned planar edits may encounter authored partitions with
/// redundant coplanar owners (rank one), subdivided edges (rank two), or
/// more than three supports at a polyhedral corner. Solve an independent
/// basis, retaining tangential coordinates where unconstrained, then check
/// every original owned equation in the caller. This is not a least-squares
/// approximation of inconsistent constraints.
fn offset_incidence_delta(eq: &[(Vec3, f64)], op: &'static str) -> R<Vec3> {
    let Some(&(first, h)) = eq.first() else {
        return Err(unstable(op, "vertex has no material support"));
    };
    let mut pair = None;
    let mut area = 0.;
    for (i, (a, _)) in eq.iter().enumerate() {
        for (j, (b, _)) in eq.iter().enumerate().skip(i + 1) {
            let size = cross(*a, *b).length();
            if size > area {
                area = size;
                pair = Some((i, j));
            }
        }
    }
    if area <= 64. * f64::EPSILON {
        return Ok(first * (h / dot(first, first)));
    }
    let (i, j) = pair.unwrap();
    let (a, u) = eq[i];
    let (b, v) = eq[j];
    let ab = cross(a, b);
    let mut third = None;
    let mut det = 0.;
    for (k, (c, _)) in eq.iter().enumerate() {
        let q = dot(ab, *c).abs();
        if q > det {
            det = q;
            third = Some(k);
        }
    }
    if det > 64. * f64::EPSILON {
        return intersection_delta([eq[i], eq[j], eq[third.unwrap()]], op);
    }
    // Minimum displacement satisfying two independent normal equations.
    // Cross-product form avoids subtracting nearly equal Gram entries.
    let d = (cross(b, ab) * u + cross(ab, a) * v) * (1. / dot(ab, ab));
    if !finite(d) {
        return Err(unstable(op, "incident support displacement is not finite"));
    }
    Ok(d)
}

fn projected(frame: Plane, p: Vec3, tolerance: f64, op: &'static str) -> R<[f64; 2]> {
    let d = p - frame.origin;
    let uv = [dot(d, frame.x_axis), dot(d, frame.y_axis)];
    let lift = frame.x_axis * uv[0] + frame.y_axis * uv[1];
    if !dot_matches(d, frame.normal, 0., tolerance)
        || !close(lift, d, tolerance)
        || !close(frame.origin + lift, p, tolerance)
    {
        return Err(unstable(
            op,
            "edited line endpoint cannot be lifted from the owned face chart",
        ));
    }
    Ok(uv)
}

pub(super) fn displaced_supports(
    original: &BrepBodyV2,
    graph: &Graph,
    shifts: &BTreeMap<FaceId, f64>,
    rigid_targets: &BTreeSet<VertexId>,
    displacement: Vec3,
    t: f64,
    op: &'static str,
) -> R<EditedBody> {
    displaced_supports_impl(
        original,
        graph,
        shifts,
        rigid_targets,
        displacement,
        t,
        op,
        SupportIncidence::Trihedral,
    )
}

/// General rank-aware support solve for whole-material offset.
pub(super) fn displaced_material_supports(
    original: &BrepBodyV2,
    graph: &Graph,
    shifts: &BTreeMap<FaceId, f64>,
    t: f64,
    op: &'static str,
) -> R<EditedBody> {
    displaced_supports_impl(
        original,
        graph,
        shifts,
        &BTreeSet::new(),
        Vec3::zero(),
        t,
        op,
        SupportIncidence::Material,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SupportIncidence {
    Trihedral,
    Selected,
    Material,
}

fn displaced_supports_impl(
    original: &BrepBodyV2,
    graph: &Graph,
    shifts: &BTreeMap<FaceId, f64>,
    rigid_targets: &BTreeSet<VertexId>,
    displacement: Vec3,
    t: f64,
    op: &'static str,
    incidence: SupportIncidence,
) -> R<EditedBody> {
    let mut body = original.clone();
    let mut moved = BTreeSet::new();
    for (id, star) in &graph.vertex_faces {
        if !star.iter().any(|f| shifts.contains_key(f)) {
            continue;
        }
        if incidence == SupportIncidence::Trihedral && star.len() != 3 {
            return Err(unsupported(
                op,
                "affected vertices require exactly three distinct incident plane owners",
            ));
        }
        let mut eq = Vec::with_capacity(star.len());
        let vi = graph.vertices[id];
        let p = original.vertices[vi].position;
        // FaceId order determines the arithmetic, not source row order.
        for fid in star {
            let f = frame(&original.faces[graph.faces[fid]], op)?;
            if !dot_matches(p - f.origin, f.normal, 0., t) {
                return Err(unstable(
                    op,
                    "cannot certify vertex incidence on an authored plane",
                ));
            }
            eq.push((f.normal, shifts.get(fid).copied().unwrap_or(0.)));
        }

        // Solve for displacement relative to the authored vertex; no
        // world-origin rebase, projection of old geometry, or snapping.
        let delta = match eq.as_slice() {
            [a, b, c] if incidence != SupportIncidence::Trihedral => {
                intersection_delta([*a, *b, *c], op)
                    .or_else(|_| offset_incidence_delta(&eq, op))?
            }
            [a, b, c] => intersection_delta([*a, *b, *c], op)?,
            _ => offset_incidence_delta(&eq, op)?,
        };
        let q = p + delta;
        let actual = q - p;
        if !finite(q) || !eq.iter().all(|&(n, h)| dot_matches(actual, n, h, t)) {
            return Err(unstable(
                op,
                "edited vertex cannot retain its owned support constraints",
            ));
        }
        if rigid_targets.contains(id) && !close(actual, displacement, t) {
            return Err(unsupported(
                op,
                "requested rigid translation conflicts with adjacent support constraints",
            ));
        }
        if q != p {
            body.vertices[vi].position = q;
            moved.insert(id.clone());
        }
    }
    if moved.is_empty() {
        return Err(unstable(
            op,
            "edit has no representable vertex displacement",
        ));
    }

    for (id, &h) in shifts {
        let fi = graph.faces[id];
        let mut f = frame(&original.faces[fi], op)?;
        let d = f.normal * h;
        let old = f.origin;
        f.origin = old + d;
        if !close(f.origin - old, d, t) || !dot_matches(f.origin - old, f.normal, h, t) {
            return Err(unstable(
                op,
                "support plane translation loses authored displacement",
            ));
        }
        body.faces[fi].surface = Surface3D::Plane { frame: f };
    }
    retrim_planar_boundaries(
        &mut body,
        graph,
        &moved,
        shifts.keys().cloned().collect(),
        None,
        t,
        op,
    )?;
    super::validate::validate(&body, t)?;
    Ok(EditedBody {
        evolution: same_ids(original),
        body,
    })
}

/// Rebuild native line masters and linear UV trims from their retained
/// incidence. A replaced support can rotate its own edges; the other edges
/// still run along fixed support intersections and must not reverse.
fn retrim_planar_boundaries(
    body: &mut BrepBodyV2,
    graph: &Graph,
    moved: &BTreeSet<VertexId>,
    mut dirty_faces: BTreeSet<FaceId>,
    replaced_support: Option<&FaceId>,
    t: f64,
    op: &'static str,
) -> R<()> {
    for e in &mut body.edges {
        if !moved.contains(&e.start) && !moved.contains(&e.end) {
            continue;
        }
        let a = body.vertices[graph.vertices[&e.start]].position;
        let z = body.vertices[graph.vertices[&e.end]].position;
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported(op, "edited edge does not have a line master"));
        };
        let d = z - a;
        if !finite(d) || max_abs(d) == 0. {
            return Err(unstable(op, "edit collapses an owned edge"));
        }
        if !replaced_support.is_some_and(|id| graph.edge_faces[&e.id].contains(id)) {
            let alignment = dot(end - start, d);
            if !alignment.is_finite() || alignment <= 0. {
                return Err(unstable(op, "edit reverses an owned edge"));
            }
        }
        e.curve = Curve3D::Line { start: a, end: z };
        e.domain = UNIT;
        dirty_faces.extend(graph.edge_faces[&e.id].iter().cloned());
    }
    for id in dirty_faces {
        let fi = graph.faces[&id];
        let f = frame(&body.faces[fi], op)?;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for lid in body.faces[fi]
            .outer_loop
            .iter()
            .chain(&body.faces[fi].inner_loops)
        {
            for cid in &body.loops[graph.loops[lid]].coedges {
                let c = &mut body.coedges[graph.coedges[cid]];
                let e = &body.edges[graph.edges[&c.edge]];
                let (a, z) = if c.orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                let start = projected(f, body.vertices[graph.vertices[a]].position, t, op)?;
                let end = projected(f, body.vertices[graph.vertices[z]].position, t, op)?;
                let PCurve2D::Line { domain, .. } = c.pcurve else {
                    return Err(unsupported(op, "edited chart does not have a line pcurve"));
                };
                c.pcurve = PCurve2D::Line { start, end, domain };
                for k in 0..2 {
                    lo[k] = lo[k].min(start[k]).min(end[k]);
                    hi[k] = hi[k].max(start[k]).max(end[k]);
                }
            }
        }
        body.faces[fi].domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
    }

    Ok(())
}

fn edit_face(
    body: &BrepBodyV2,
    face: &FaceId,
    distance: f64,
    tolerance: f64,
    rigid: bool,
    op: &'static str,
) -> R<EditedBody> {
    let graph = Graph::build(body, tolerance)?;
    let face_record = &body.faces[graph.face(face)?];
    check_distance(distance, tolerance)?;
    graph.require_planar_closed(body, op)?;
    let f = frame(face_record, op)?;
    let d = normal(face_record, op)? * distance;
    let targets = if rigid {
        graph
            .vertex_faces
            .iter()
            .filter(|(_, star)| star.contains(face))
            .map(|(id, _)| id.clone())
            .collect()
    } else {
        BTreeSet::new()
    };
    displaced_supports_impl(
        body,
        &graph,
        &BTreeMap::from([(face.clone(), dot(d, f.normal))]),
        &targets,
        d,
        tolerance,
        op,
        if rigid {
            SupportIncidence::Trihedral
        } else {
            SupportIncidence::Selected
        },
    )
}

/// Offset one owned plane or the sole natural sphere face outwards.
/// Planar adjacent supports stay fixed; the sphere retains its center.
pub fn offset_face(
    body: &BrepBodyV2,
    face: &FaceId,
    signed_distance: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if matches!(body.faces.as_slice(), [f] if &f.id == face && matches!(f.surface, Surface3D::Sphere { .. })) {
        return super::fillet::shell_offset::offset_solid(body, signed_distance, tolerance);
    }
    if let Some(offset) =
        super::cylinder_offset::offset(body, Some(face), signed_distance, tolerance, OFFSET)?
    {
        return Ok(offset);
    }
    edit_face(body, face, signed_distance, tolerance, false, OFFSET)
}

/// Translate the selected face rigidly along its outward normal. Refuses
/// configurations requiring new walls or changing that face's in-plane shape.
pub fn push_pull_face(
    body: &BrepBodyV2,
    face: &FaceId,
    signed_distance: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if let Some(result) = translated_cap::pull(body, face, signed_distance, tolerance, false)? {
        return Ok(result);
    }
    push_pull_planar(body, face, signed_distance, tolerance)
}

/// The existing whole-face fallback for explicit Extrude. Do not silently
/// turn selected mixed-sweep Extrude into rigid cap relocation: a real
/// collar on oblique stock has different surfaces and an owned shoulder.
pub(super) fn push_pull_planar(
    body: &BrepBodyV2,
    face: &FaceId,
    signed_distance: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if let Some(result)=super::fillet::planar_wall_opening::try_push_pull_partition(body,face,signed_distance,tolerance)?{return Ok(result);}
    edit_face(body, face, signed_distance, tolerance, true, PUSH_PULL)
}

/// Explicit Extrude mode on a proved, already-owned planar partition.
pub fn push_pull_partition_extrude(body:&BrepBodyV2,face:&FaceId,signed_distance:f64,tolerance:f64)->R<EditedBody>{
    super::fillet::planar_wall_opening::try_push_pull_partition(body,face,signed_distance,tolerance)?
       .ok_or_else(||unsupported(PUSH_PULL,"Extrude mode requires a certified owned rectangular partition"))
}

/// Explicit Extend mode: shift the selected support and re-intersect adjacent
/// unchanged supports, rather than synthesizing vertical partition walls.
pub fn push_pull_extend(body:&BrepBodyV2,face:&FaceId,signed_distance:f64,tolerance:f64)->R<EditedBody>{
    if let Some(result) = translated_cap::pull(body, face, signed_distance, tolerance, true)? {
        return Ok(result);
    }
    edit_face(body,face,signed_distance,tolerance,false,"push_pull_extend")
}

/// Move an owned straight edge by a body-local translation. Translate its
/// two incident supports without rotating them, retrimming their neighborhood.
/// Both selected endpoints must travel by the requested displacement.
pub fn move_edge(
    body: &BrepBodyV2,
    edge_id: &EdgeId,
    displacement: Vec3,
    tolerance: f64,
) -> R<EditedBody> {
    let graph = Graph::build(body, tolerance)?;
    let edge = &body.edges[graph.edge(edge_id)?];
    graph.require_planar_closed(body, MOVE_EDGE)?;
    if !finite(displacement) || max_abs(displacement) <= tolerance {
        return Err(parameter(
            "displacement",
            "expected a finite local displacement exceeding the edit tolerance",
        ));
    }
    let mut shifts = BTreeMap::new();
    let owners = &graph.edge_faces[edge_id];
    if owners.len() != 2 {
        return Err(unsupported(
            MOVE_EDGE,
            "edge requires two distinct owned supports",
        ));
    }
    for id in owners {
        let h = dot(
            displacement,
            frame(&body.faces[graph.faces[id]], MOVE_EDGE)?.normal,
        );
        if !h.is_finite() {
            return Err(unstable(
                MOVE_EDGE,
                "edge translation has no finite support offsets",
            ));
        }
        if h != 0. {
            shifts.insert(id.clone(), h);
        }
    }
    if shifts.values().all(|h| h.abs() <= tolerance) {
        return Err(unsupported(
            MOVE_EDGE,
            "motion along the fixed support intersection does not move the edge",
        ));
    }
    displaced_supports(
        body,
        &graph,
        &shifts,
        &BTreeSet::from([edge.start.clone(), edge.end.clone()]),
        displacement,
        tolerance,
        MOVE_EDGE,
    )
}

#[path="edit_cap_all.rs"]
mod cap_all;
pub use cap_all::{cap_all_planar_openings,create_centered_curve_prism};
pub(super) use cap_all::{close_analytic_open,bezier_prism_candidate,certified_bezier_prism,BezierPrismProof,BezierPrismSpan};

const CAP: &str = "cap";

fn directed_edge(edge: &Edge, sense: Orientation) -> (&VertexId, &VertexId) {
    if sense == Orientation::Forward {
        (&edge.start, &edge.end)
    } else {
        (&edge.end, &edge.start)
    }
}

fn reverse(sense: Orientation) -> Orientation {
    match sense {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

fn cap_cycle(body: &BrepBodyV2, g: &Graph, seed: &EdgeId) -> R<Vec<usize>> {
    let mut outgoing = BTreeMap::new();
    let mut incoming = BTreeSet::new();
    let mut first = None;
    for (i, c) in body
        .coedges
        .iter()
        .enumerate()
        .filter(|(_, c)| c.twin.is_none())
    {
        let e = &body.edges[g.edges[&c.edge]];
        let (a, z) = directed_edge(e, reverse(c.orientation));
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported(
                CAP,
                "the selected boundary is not straight edged",
            ));
        };
        let (p, q) = if e.domain == UNIT {
            (start, end)
        } else {
            dyadic_line_extent(start, end, e.domain)?
        };
        if p != body.vertices[g.vertices[&e.start]].position
            || q != body.vertices[g.vertices[&e.end]].position
        {
            return Err(unstable(
                CAP,
                "a free edge master differs from its authored endpoints",
            ));
        }
        if &e.id == seed {
            first = Some(a);
        }
        if outgoing.insert(a, (z, i)).is_some() || !incoming.insert(z) {
            return Err(unsupported(
                CAP,
                "free edges do not own one unbranched cap cycle",
            ));
        }
    }
    let first =
        first.ok_or_else(|| unsupported(CAP, "the selected edge is not a free boundary"))?;
    let mut visited = BTreeSet::new();
    let mut ordered = vec![];
    let mut cursor = first;
    loop {
        let &(next, use_index) = outgoing
            .get(cursor)
            .ok_or_else(|| unsupported(CAP, "free boundary does not close"))?;
        if !visited.insert(use_index) {
            return Err(unsupported(CAP, "free boundary reuses a directed coedge"));
        }
        ordered.push(use_index);
        cursor = next;
        if cursor == first {
            break;
        }
    }
    if ordered.len() < 3 || ordered.len() != outgoing.len() {
        return Err(unsupported(
            CAP,
            "the selected cap must own every edge of one free cycle",
        ));
    }
    // Canonical loop start depends on actual coedge identity, not which one
    // of the same boundary's selectable edges served as the seed.
    let start = (0..ordered.len())
        .min_by_key(|&i| &body.coedges[ordered[i]].id)
        .unwrap();
    ordered.rotate_left(start);
    Ok(ordered)
}

// Error-free expansion arithmetic for an exact determinant over the input
// binary64 coordinates, separate from the rounded chart used by v2.
fn two_sum(a: f64, b: f64) -> [f64; 2] {
    let sum = a + b;
    let bv = sum - a;
    [sum, (a - (sum - bv)) + (b - bv)]
}

fn grow_expansion(expansion: &mut Vec<f64>, value: f64) {
    let mut carry = value;
    for term in expansion.iter_mut() {
        let [sum, error] = two_sum(carry, *term);
        carry = sum;
        *term = error;
    }
    expansion.retain(|&term| term != 0.);
    if carry != 0. {
        expansion.push(carry);
    }
}

fn exact_coplanar(origin: Vec3, a: Vec3, b: Vec3, p: Vec3) -> bool {
    // A nonzero coordinate in [2^-200, 2^200] has a dyadic quantum
    // >=2^-252. A difference triple product then has quantum >=2^-756;
    // neither a product nor its nonzero FMA residual can underflow, and
    // the largest determinant cannot overflow. The caller checks the band.
    let diff = |v: Vec3| {
        [
            two_sum(v.x, -origin.x),
            two_sum(v.y, -origin.y),
            two_sum(v.z, -origin.z),
        ]
    };
    let [u, v, w] = [diff(a), diff(b), diff(p)];
    let mut expansion = Vec::new();
    for (i, j, k, sign) in [
        (0, 1, 2, 1.),
        (1, 2, 0, 1.),
        (2, 0, 1, 1.),
        (2, 1, 0, -1.),
        (1, 0, 2, -1.),
        (0, 2, 1, -1.),
    ] {
        for x in u[i] {
            for y in v[j] {
                let xy = x * y;
                for z in w[k] {
                    for part in [xy, x.mul_add(y, -xy)] {
                        let product = part * z;
                        grow_expansion(&mut expansion, sign * part.mul_add(z, -product));
                        grow_expansion(&mut expansion, sign * product);
                    }
                }
            }
        }
    }
    expansion.is_empty()
}

fn unit(p: Vec3) -> Option<Vec3> {
    let s = max_abs(p);
    if !s.is_finite() || s == 0. {
        return None;
    }
    let r = p * (1. / s);
    let n = dot(r, r).sqrt();
    (n.is_finite() && n > 0.).then(|| r * (1. / n))
}

fn cap_chart(points: &[Vec3], tolerance: f64) -> R<(Plane, Vec<[f64; 2]>, SurfaceDomain)> {
    const MIN: f64 = f64::from_bits((1023 - 200) << 52);
    const MAX: f64 = f64::from_bits((1023 + 200) << 52);
    if !points.iter().all(|p| {
        [p.x, p.y, p.z]
            .iter()
            .all(|&x| x == 0. || (MIN..=MAX).contains(&x.abs()))
    }) {
        return Err(unstable(
            CAP,
            "free boundary is outside the exact determinant exponent range",
        ));
    }
    let p0 = points[0];
    let first_edge = points[1] - p0;
    let (point, direction) = points[2..]
        .iter()
        .copied()
        .map(|p| (p, cross(first_edge, p - p0)))
        .max_by(|(_, a), (_, b)| max_abs(*a).total_cmp(&max_abs(*b)))
        .unwrap();
    if max_abs(direction) <= 64. * f64::EPSILON * max_abs(first_edge) * max_abs(point - p0) {
        return Err(unstable(
            CAP,
            "free cycle does not determine an independent plane",
        ));
    }
    if !points
        .iter()
        .copied()
        .all(|p| exact_coplanar(p0, points[1], point, p))
    {
        return Err(unsupported(CAP, "one free cycle must be exactly coplanar"));
    }
    let x =
        unit(first_edge).ok_or_else(|| unstable(CAP, "cap reference edge cannot be normalized"))?;
    let n = unit(direction).ok_or_else(|| unstable(CAP, "cap normal cannot be normalized"))?;
    let y = unit(cross(n, x)).ok_or_else(|| unstable(CAP, "cap chart is ill-conditioned"))?;
    let mut frame = Plane {
        origin: p0,
        x_axis: x,
        y_axis: y,
        normal: cross(x, y),
    };
    let uv_of = |frame| {
        points
            .iter()
            .map(|&p| projected(frame, p, tolerance, CAP))
            .collect::<R<Vec<_>>>()
    };
    let mut uv = uv_of(frame)?;
    let twice_area: f64 = uv
        .iter()
        .zip(uv.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum();
    if !twice_area.is_finite() || twice_area == 0. {
        return Err(unstable(
            CAP,
            "free cycle does not determine a nonzero oriented region",
        ));
    }
    if twice_area < 0. {
        frame.y_axis = -frame.y_axis;
        frame.normal = -frame.normal;
        uv = uv_of(frame)?;
    }
    RigidPlacement::try_from(frame)?;
    let [u, v] = [0, 1].map(|k| ParameterRange {
        min: uv.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min),
        max: uv.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max),
    });
    Ok((frame, uv, SurfaceDomain { u, v }))
}

/// Cap the sole free boundary of a planar open shell, selected by one of
/// its edge IDs. The exact coplanarity and signed closed-body checks refuse
/// a nonplanar, intersecting or inward result; no existing curve is moved.
/// The caller names the new face while the new loop and coedges get
/// deterministic, collision-checked IDs within the existing body.
pub fn cap(
    body: &BrepBodyV2,
    free_edge: &EdgeId,
    new_face: FaceId,
    tolerance: f64,
) -> R<EditedBody> {
    cap_with_section_plane(body, free_edge, new_face, tolerance, None)
}

fn cap_with_section_plane(
    body: &BrepBodyV2,
    free_edge: &EdgeId,
    new_face: FaceId,
    tolerance: f64,
    section_plane: Option<Plane>,
) -> R<EditedBody> {
    let g = Graph::build(body, tolerance)?;
    g.edge(free_edge)?;
    if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Open)
        || body
            .faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || body
            .edges
            .iter()
            .any(|e| (section_plane.is_none() && e.domain != UNIT)
                || !matches!(e.curve, Curve3D::Line { .. }))
        || body
            .coedges
            .iter()
            .any(|c| !matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        return Err(unsupported(
            CAP,
            "requires one open planar shell with finite line edges",
        ));
    }
    if new_face.0.trim().is_empty() {
        return Err(parameter(
            "face_id",
            "expected a nonempty cap face identifier",
        ));
    }
    if g.faces.contains_key(&new_face) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Face(new_face)));
    }
    let ring = LoopId(format!("{}/cap-loop", new_face.0));
    if g.loops.contains_key(&ring) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Loop(ring)));
    }
    let cycle = cap_cycle(body, &g, free_edge)?;
    let points = cycle
        .iter()
        .map(|&i| {
            let c = &body.coedges[i];
            let e = &body.edges[g.edges[&c.edge]];
            let (a, _) = directed_edge(e, reverse(c.orientation));
            body.vertices[g.vertices[a]].position
        })
        .collect::<Vec<_>>();
    let (frame, uv, domain) = if let Some(frame) = section_plane {
        // The bevel already owns a mathematical support plane. Its shared
        // line/plane intersections have been certified against that plane.
        // Preserve the actual vertices and project only the cap chart.
        let uv = points.iter().map(|&p| projected(frame,p,tolerance,CAP)).collect::<R<Vec<_>>>()?;
        let area: f64 = uv.iter().zip(uv.iter().cycle().skip(1))
            .map(|(a,b)| a[0]*b[1]-b[0]*a[1]).sum();
        if !area.is_finite() || area <= 0. {
            return Err(unstable(CAP,"bevel section does not wind positively"));
        }
        let ranges = [0,1].map(|k| ParameterRange {
            min:uv.iter().map(|u|u[k]).fold(f64::INFINITY,f64::min),
            max:uv.iter().map(|u|u[k]).fold(f64::NEG_INFINITY,f64::max),
        });
        (frame,uv,SurfaceDomain{u:ranges[0],v:ranges[1]})
    } else { cap_chart(&points, tolerance)? };
    let caps = (0..cycle.len())
        .map(|i| CoedgeId(format!("{}/cap-use/{i}", new_face.0)))
        .collect::<Vec<_>>();
    if let Some(id) = caps.iter().find(|&id| g.coedges.contains_key(id)) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Coedge(id.clone())));
    }

    let mut out = body.clone();
    let mut evolution = same_ids(body);
    for (j, (&i, id)) in cycle.iter().zip(&caps).enumerate() {
        let c = &mut out.coedges[i];
        c.twin = Some(id.clone());
        let edge = c.edge.clone();
        let twin = Some(c.id.clone());
        let orientation = reverse(c.orientation);
        out.coedges.push(Coedge {
            id: id.clone(),
            edge,
            twin,
            orientation,
            pcurve: PCurve2D::Line {
                start: uv[j],
                end: uv[(j + 1) % uv.len()],
                domain: UNIT,
            },
        });
        evolution.created.push(TopologyRef {
            body: body.id.clone(),
            entity: TopologyId::Coedge(id.clone()),
        });
    }
    out.loops.push(Loop {
        id: ring.clone(),
        coedges: caps,
    });
    out.faces.push(Face {
        id: new_face.clone(),
        surface: Surface3D::Plane { frame },
        domain,
        orientation: Orientation::Forward,
        outer_loop: Some(ring.clone()),
        inner_loops: vec![],
    });
    out.shells[0].kind = ShellKind::Outer;
    out.shells[0].faces.push(new_face.clone());
    evolution.created.extend([
        TopologyRef {
            body: body.id.clone(),
            entity: TopologyId::Face(new_face),
        },
        TopologyRef {
            body: body.id.clone(),
            entity: TopologyId::Loop(ring),
        },
    ]);
    evolution.created.sort_by(|a, b| a.entity.cmp(&b.entity));
    super::validate::validate(&out, tolerance)?;
    Ok(EditedBody {
        body: out,
        evolution,
    })
}

const SPLIT: &str = "split_plane";
#[path = "edit_dyadic_trim.rs"]
mod dyadic_trim;

pub(super) fn dyadic_line_extent(start: Vec3, end: Vec3, domain: ParameterRange) -> R<(Vec3, Vec3)> {
    let at = |u| dyadic_trim::line_at(start, end, u).and_then(dyadic_trim::rounded_position);
    Ok((at(domain.min)?, at(domain.max)?))
}

/// Two closed bodies below and above the local plane's normal, respectively.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitBody {
    pub negative: BrepBodyV2,
    pub positive: BrepBodyV2,
    pub evolution: TopologyEvolution,
}

pub(super) fn bounded_dyadic(p: Vec3) -> bool {
    const MIN: f64 = f64::from_bits((1023 - 200) << 52);
    const MAX: f64 = f64::from_bits((1023 + 200) << 52);
    [p.x, p.y, p.z]
        .iter()
        .all(|&x| x == 0. || (MIN..=MAX).contains(&x.abs()))
}

fn expansion_product(out: &mut Vec<f64>, a: f64, b: f64, sign: f64) {
    let ab = a * b;
    grow_expansion(out, sign * a.mul_add(b, -ab));
    grow_expansion(out, sign * ab);
}

fn exact_plane_member(p: Vec3, cut: Plane) -> bool {
    let mut expansion = Vec::new();
    for (x, o, n) in [
        (p.x, cut.origin.x, cut.normal.x),
        (p.y, cut.origin.y, cut.normal.y),
        (p.z, cut.origin.z, cut.normal.z),
    ] {
        for part in two_sum(x, -o) {
            expansion_product(&mut expansion, part, n, 1.);
        }
    }
    expansion.is_empty()
}

fn exact_line_member(p: Vec3, a: Vec3, z: Vec3) -> bool {
    let diff = |q: Vec3| [two_sum(q.x, -a.x), two_sum(q.y, -a.y), two_sum(q.z, -a.z)];
    let (u, v) = (diff(z), diff(p));
    [(0, 1), (1, 2), (2, 0)].iter().all(|&(i, j)| {
        let mut e = Vec::new();
        for x in u[i] {
            for y in v[j] {
                expansion_product(&mut e, x, y, 1.);
            }
        }
        for x in u[j] {
            for y in v[i] {
                expansion_product(&mut e, x, y, -1.);
            }
        }
        e.is_empty()
    })
}

fn split_signed(p: Vec3, frame: Plane, t: f64) -> R<f64> {
    let q = p - frame.origin;
    let n = frame.normal;
    let d = dot(q, n);
    let scale = (q.x * n.x).abs() + (q.y * n.y).abs() + (q.z * n.z).abs();
    let e = (16. * f64::EPSILON * scale + f64::MIN_POSITIVE).next_up();
    if !d.is_finite() || !e.is_finite() || d.abs() <= (t + e).next_up() {
        return Err(unstable(
            SPLIT,
            "cut meets or is unresolved near an existing vertex",
        ));
    }
    Ok(d)
}

fn convex_shell_supports(body: &BrepBodyV2, g: &Graph, t: f64) -> R<()> {
    g.require_planar_closed(body, SPLIT)?;
    if body
        .faces
        .iter()
        .any(|f| f.outer_loop.is_none() || !f.inner_loops.is_empty())
    {
        return Err(unsupported(
            SPLIT,
            "requires one outer ring per convex face",
        ));
    }
    // Every non-owning corner must lie strictly behind every outward face.
    // This refuses concavity, coplanar face subdivisions and ambiguous
    // support layouts rather than clipping a merely local convex-looking rim.
    for f in &body.faces {
        let mut fr = frame(f, SPLIT)?;
        fr.normal = normal(f, SPLIT)?;
        for v in &body.vertices {
            if g.vertex_faces[&v.id].contains(&f.id) {
                if !dot_matches(v.position - fr.origin, fr.normal, 0., t) {
                    return Err(unstable(
                        SPLIT,
                        "cannot certify a source vertex on its owned face",
                    ));
                }
            } else if !split_signed(v.position, fr, t).is_ok_and(|d| d < 0.) {
                return Err(unsupported(
                    SPLIT,
                    "source shell is not strictly convex at an owned face",
                ));
            }
        }
    }
    Ok(())
}

fn convex_shell(body: &BrepBodyV2, g: &Graph, t: f64) -> R<()> {
    convex_shell_supports(body, g, t)?;
    for e in &body.edges {
        let a = body.vertices[g.vertices[&e.start]].position;
        let z = body.vertices[g.vertices[&e.end]].position;
        if e.curve != (Curve3D::Line { start: a, end: z }) {
            return Err(unstable(
                SPLIT,
                "source line master differs from its authored endpoints",
            ));
        }
    }
    Ok(())
}

fn rational_crossing_exact(a: Vec3, z: Vec3, cut: Plane) -> R<dyadic_trim::Point> {
    use super::projection::Dyadic as D;
    let coeffs = dyadic_trim::point;
    let [a, z, o, mut n] = [
        coeffs(a)?,
        coeffs(z)?,
        coeffs(cut.origin)?,
        coeffs(cut.normal)?,
    ];
    // In particular, ±1/√2 and ±1/√3 are identical dyadic scale
    // factors in the stored bevel normal. Cancel them before multiplying.
    if let Some(&scale) = n.iter().find(|d| d.significand != 0) {
        if let [Ok(x), Ok(y), Ok(z)] = n.map(|d| d.div_exact(scale)) {
            n = [x, y, z];
        }
    }
    let signed = |p: [D; 3]| -> R<D> {
        (0..3).try_fold(D::ZERO, |v, i| v.add(p[i].sub(o[i])?.mul(n[i])?))
    };
    let da = signed(a)?;
    let dz = signed(z)?;
    let den = da.sub(dz)?;
    if da.significand == 0
        || dz.significand == 0
        || da.significand.signum() == dz.significand.signum()
    {
        return Err(unstable(
            SPLIT,
            "crossing is not between the source endpoints",
        ));
    }
    // Each qᵢ can be binary64 even when the affine parameter da/den
    // is not dyadic. Divide the final coordinate numerator, not da.
    let q = |i: usize| {
        z[i].mul(da)?.sub(a[i].mul(dz)?)?.div_exact(den)
    };
    Ok([q(0)?, q(1)?, q(2)?])
}

pub(super) fn crossing_point(a: Vec3, z: Vec3, da: f64, dz: f64, cut: Plane) -> R<Vec3> {
    let dv = z - a;
    let earlier = da / (da - dz);
    let later = dz / (dz - da);
    // Try two numerically equivalent centered calculations; only an exact
    // binary64 witness on BOTH analytic supports can authorize a result.
    // A nearby floating candidate without both identities is not a snap.
    let certifies = |q: Vec3| {
        q != a
            && q != z
            && bounded_dyadic(q)
            && exact_plane_member(q, cut)
            && exact_line_member(q, a, z)
    };
    for (p, d, w) in [(a, dv, earlier), (z, -dv, later)] {
        for w in [w, w.next_down(), w.next_up()] {
            if !(0. < w && w < 1.) {
                continue;
            }
            let q = Vec3::new(
                d.x.mul_add(w, p.x),
                d.y.mul_add(w, p.y),
                d.z.mul_add(w, p.z),
            );
            if certifies(q) {
                return Ok(q);
            }
        }
    }
    if let Ok(q) = rational_crossing_exact(a, z, cut).and_then(dyadic_trim::cartesian) {
        if certifies(q) {
            return Ok(q);
        }
    }
    Err(unstable(
        SPLIT,
        "line/plane crossing has no certified exact binary64 witness",
    ))
}

#[derive(Clone)]
struct ClipUse {
    id: CoedgeId,
    edge: EdgeId,
    start: VertexId,
    end: VertexId,
    orientation: Orientation,
    // An actual source-table row for a retained or shortened coedge.
    // The sole new section use has no source trim.
    author: Option<usize>,
}

fn retain_face_uses(
    body: &BrepBodyV2,
    g: &Graph,
    face: &Face,
    kept: &BTreeSet<VertexId>,
    crossings: &BTreeMap<EdgeId, Vertex>,
    on: Option<&BTreeSet<VertexId>>,
) -> Vec<ClipUse> {
    let lid = face.outer_loop.as_ref().unwrap();
    body.loops[g.loops[lid]]
        .coedges
        .iter()
        .filter_map(|id| {
            let author = g.coedges[id];
            let c = &body.coedges[author];
            let e = &body.edges[g.edges[&c.edge]];
            let (a, z) = directed_edge(e, c.orientation);
            let (start, end) = match (kept.contains(a), kept.contains(z)) {
                (true, true) => (a, z),
                (true, false) => {
                    if on.is_some_and(|on| on.contains(a)) {
                        return None;
                    }
                    (a, &crossings[&e.id].id)
                }
                (false, true) => {
                    if on.is_some_and(|on| on.contains(z)) {
                        return None;
                    }
                    (&crossings[&e.id].id, z)
                }
                (false, false) => return None,
            };
            Some(ClipUse {
                id: id.clone(),
                edge: e.id.clone(),
                start: start.clone(),
                end: end.clone(),
                orientation: c.orientation,
                author: Some(author),
            })
        })
        .collect()
}

fn insert_section_use(
    ring: &mut Vec<ClipUse>,
    g: &Graph,
    face: &Face,
    section: &FaceId,
) -> R<Option<EdgeId>> {
    let mut gaps = (0..ring.len()).filter(|&i| ring[i].end != ring[(i + 1) % ring.len()].start);
    let Some(i) = gaps.next() else {
        return Ok(None);
    };
    if gaps.next().is_some() {
        return Err(unsupported(
            SPLIT,
            "clipped face has more than one section interval",
        ));
    }
    let edge = EdgeId(format!("{}/section-edge/{}", section.0, face.id.0));
    let id = CoedgeId(format!("{}/section-use/{}", section.0, face.id.0));
    if g.edges.contains_key(&edge) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Edge(edge)));
    }
    if g.coedges.contains_key(&id) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Coedge(id)));
    }
    let start = ring[i].end.clone();
    let end = ring[(i + 1) % ring.len()].start.clone();
    ring.insert(
        i + 1,
        ClipUse {
            id,
            edge: edge.clone(),
            start,
            end,
            orientation: Orientation::Forward,
            author: None,
        },
    );
    Ok(Some(edge))
}

fn clipped_trim_endpoints(trim: &PCurve2D) -> R<([f64; 2], [f64; 2])> {
    match trim {
        PCurve2D::Line { start, end, .. } => Ok((*start, *end)),
        _ => Err(unsupported(SPLIT, "requires the authored line trim")),
    }
}

fn clipped_trim_fits(frame: Plane, uv: [f64; 2], vertex: Vec3, t: f64) -> bool {
    let lift = frame.origin + frame.x_axis * uv[0] + frame.y_axis * uv[1];
    finite(lift) && lift.distance(vertex) <= t
}

fn clipped_trim_fraction(a: Vec3, z: Vec3, p: Vec3) -> R<f64> {
    let delta = z - a;
    // Exact crossing points were already certified on the 3D master.
    // The largest component gives a stable parameter for its UV trace.
    let (large, part) = [
        (delta.x, p.x - a.x),
        (delta.y, p.y - a.y),
        (delta.z, p.z - a.z),
    ]
    .into_iter()
    .max_by(|(a, _), (b, _)| a.abs().total_cmp(&b.abs()))
    .unwrap();
    let w = part / large;
    if 0. < w && w < 1. {
        Ok(w)
    } else {
        Err(unstable(
            SPLIT,
            "cannot parameterize the crossing on its authored trim",
        ))
    }
}

fn clip_trims(
    source: &BrepBodyV2,
    g: &Graph,
    positions: &BTreeMap<VertexId, Vec3>,
    ring: &[ClipUse],
    frame: Plane,
    t: f64,
    use_master: bool,
) -> R<Vec<PCurve2D>> {
    let source_position = |id: &VertexId| source.vertices[g.vertices[id]].position;
    let authored = ring
        .iter()
        .map(|c| {
            let Some(i) = c.author else {
                return Ok(None);
            };
            let old = &source.coedges[i];
            if c.id != old.id || c.edge != old.edge || c.orientation != old.orientation {
                return Err(unsupported(
                    SPLIT,
                    "clipped coedge does not own its source trim",
                ));
            }
            let edge = &source.edges[g.edges[&old.edge]];
            let (a, z) = directed_edge(edge, old.orientation);
            let (keep_a, keep_z) = (&c.start == a, &c.end == z);
            let PCurve2D::Line { start, end, domain } = old.pcurve else {
                return Err(unsupported(SPLIT, "requires the authored line trim"));
            };
            let pc = match (keep_a, keep_z) {
                (true, true) => old.pcurve.clone(),
                (false, false) => {
                    return Err(unsupported(
                        SPLIT,
                        "shortened trim has no retained endpoint",
                    ));
                }
                _ => {
                    let cross = if keep_a { &c.end } else { &c.start };
                    let (m0, m1) = if use_master {
                        let Curve3D::Line { start, end } = edge.curve else {
                            unreachable!()
                        };
                        if old.orientation == Orientation::Forward {
                            (start, end)
                        } else {
                            (end, start)
                        }
                    } else {
                        (source_position(a), source_position(z))
                    };
                    let w = clipped_trim_fraction(m0, m1, positions[cross])?;
                    let uv = [0, 1].map(|k| (end[k] - start[k]).mul_add(w, start[k]));
                    let (start, end) = if keep_a { (start, uv) } else { (uv, end) };
                    PCurve2D::Line { start, end, domain }
                }
            };
            Ok(Some(pc))
        })
        .collect::<R<Vec<_>>>()?;
    ring.iter()
        .enumerate()
        .map(|(i, c)| {
            let pcurve = if let Some(ref authored) = authored[i] {
                authored.clone()
            } else {
                // Join the two actual shortened trims in their old face
                // chart, not an independently reprojected section.
                let before = &authored[(i + ring.len() - 1) % ring.len()];
                let after = &authored[(i + 1) % ring.len()];
                let (Some(before), Some(after)) = (before, after) else {
                    return Err(unsupported(
                        SPLIT,
                        "section trim has no two authored neighbors",
                    ));
                };
                let (_, start) = clipped_trim_endpoints(before)?;
                let (end, _) = clipped_trim_endpoints(after)?;
                PCurve2D::Line {
                    start,
                    end,
                    domain: UNIT,
                }
            };
            let (start, end) = clipped_trim_endpoints(&pcurve)?;
            if !clipped_trim_fits(frame, start, positions[&c.start], t)
                || !clipped_trim_fits(frame, end, positions[&c.end], t)
            {
                return Err(unstable(
                    SPLIT,
                    "clipped authored trim cannot be lifted consistently",
                ));
            }
            Ok(pcurve)
        })
        .collect()
}

fn clip_half(
    source: &BrepBodyV2,
    g: &Graph,
    id: BodyId,
    kept: &BTreeSet<VertexId>,
    crossings: &BTreeMap<EdgeId, Vertex>,
    section: &FaceId,
    t: f64,
    on: Option<&BTreeSet<VertexId>>,
    section_plane: Option<Plane>,
    exact: &BTreeMap<VertexId, dyadic_trim::Point>,
) -> R<BrepBodyV2> {
    let vs: BTreeMap<_, _> = source
        .vertices
        .iter()
        .filter(|v| kept.contains(&v.id))
        .chain(crossings.values())
        .map(|v| (v.id.clone(), v.position))
        .collect();
    let mut out = BrepBodyV2 {
        schema: source.schema.clone(),
        id,
        placement: source.placement,
        shells: vec![Shell {
            id: source.shells[0].id.clone(),
            kind: ShellKind::Open,
            faces: vec![],
        }],
        vertices: vs
            .iter()
            .map(|(id, &position)| Vertex {
                id: id.clone(),
                position,
            })
            .collect(),
        edges: vec![],
        coedges: vec![],
        loops: vec![],
        faces: vec![],
    };
    let mut edges = BTreeMap::new();
    let mut uses: BTreeMap<EdgeId, Vec<usize>> = BTreeMap::new();
    let mut section_edges = BTreeSet::new();
    // IDs, rather than row storage order, control emitted cells and section
    // seed selection for durable replay.
    for (id, &fi) in &g.faces {
        let old = &source.faces[fi];
        let frame = frame(old, SPLIT)?;
        if let Some(on) = on {
            let lid = old.outer_loop.as_ref().unwrap();
            if !source.loops[g.loops[lid]].coedges.iter().any(|id| {
                let c = &source.coedges[g.coedges[id]];
                let e = &source.edges[g.edges[&c.edge]];
                [&e.start, &e.end]
                    .into_iter()
                    .any(|v| kept.contains(v) && !on.contains(v))
            }) {
                continue;
            }
        }
        let mut ring = retain_face_uses(source, g, old, kept, crossings, on);
        if ring.is_empty() {
            continue;
        }
        let added = insert_section_use(&mut ring, g, old, section)?;
        let is_cut = added.is_some();
        if let Some(edge) = added {
            section_edges.insert(edge);
        }
        if ring.len() < 3 {
            return Err(unstable(SPLIT, "clipping collapsed a face ring"));
        }
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut coedge_ids = Vec::with_capacity(ring.len());
        let use_master = section_plane.is_some();
        let trims = clip_trims(source, g, &vs, &ring, frame, t, use_master)?;
        for (c, pcurve) in ring.into_iter().zip(trims) {
            let a = vs[&c.start];
            let z = vs[&c.end];
            let (uv0, uv1) = clipped_trim_endpoints(&pcurve)?;
            for k in 0..2 {
                lo[k] = lo[k].min(uv0[k]).min(uv1[k]);
                hi[k] = hi[k].max(uv0[k]).max(uv1[k]);
            }
            let (start, end, mut p, mut q) = if c.orientation == Orientation::Forward {
                (c.start, c.end, a, z)
            } else {
                (c.end, c.start, z, a)
            };
            if let Some(i) = c.author.filter(|_| use_master) {
                // A retained endpoint belongs to the original analytic
                // master, not to the independently rounded topology vertex.
                let old = &source.edges[g.edges[&source.coedges[i].edge]];
                let Curve3D::Line { start: a, end: z } = old.curve else {
                    unreachable!()
                };
                if start == old.start {
                    p = a;
                }
                if end == old.end {
                    q = z;
                }
            }
            let (curve, domain) = if exact.contains_key(&start) || exact.contains_key(&end) {
                let point = |id: &VertexId| {
                    exact.get(id).copied().map_or_else(|| dyadic_trim::point(vs[id]), Ok)
                };
                let (a, z, domain) = dyadic_trim::line(point(&start)?, point(&end)?)?;
                for w in [a, z] {
                    let dw = dyadic_trim::point(w)?;
                    if !dyadic_trim::on_plane(dw, frame)? {
                        return Err(unstable(SPLIT, "dyadic trim leaves an owned plane"));
                    }
                    if let Some(i) = c.author {
                        let original = &source.edges[g.edges[&source.coedges[i].edge]];
                        if !matches!(original.curve, Curve3D::Line { start: a, end: z }
                            if exact_line_member(w, a, z))
                        {
                            return Err(unstable(SPLIT, "dyadic trim leaves its original master"));
                        }
                    } else {
                        let cut = section_plane.ok_or_else(|| unstable(SPLIT, "missing exact clipping plane"))?;
                        if !dyadic_trim::on_plane(dw, cut)? {
                            return Err(unstable(SPLIT, "dyadic boundary leaves its clipping plane"));
                        }
                    }
                }
                (Curve3D::Line { start: a, end: z }, domain)
            } else {
                (Curve3D::Line { start: p, end: q }, UNIT)
            };
            let e = Edge {
                id: c.edge.clone(),
                start,
                end,
                curve,
                domain,
            };
            if let Some(old) = edges.insert(e.id.clone(), e.clone()) {
                if e != old {
                    return Err(unsupported(
                        SPLIT,
                        "two clipped faces disagree on their shared line master",
                    ));
                }
            }
            uses.entry(c.edge.clone())
                .or_default()
                .push(out.coedges.len());
            coedge_ids.push(c.id.clone());
            out.coedges.push(Coedge {
                id: c.id,
                edge: c.edge,
                orientation: c.orientation,
                twin: None,
                pcurve,
            });
        }
        let lid = old.outer_loop.as_ref().unwrap().clone();
        let mut face = old.clone();
        if is_cut {
            face.domain = SurfaceDomain {
                u: ParameterRange {
                    min: lo[0],
                    max: hi[0],
                },
                v: ParameterRange {
                    min: lo[1],
                    max: hi[1],
                },
            };
        }
        out.loops.push(Loop {
            id: lid,
            coedges: coedge_ids,
        });
        out.shells[0].faces.push(id.clone());
        out.faces.push(face);
    }
    out.edges = edges.into_values().collect();
    if let Some(on) = on {
        let used: BTreeSet<_> = out
            .edges
            .iter()
            .flat_map(|e| [e.start.clone(), e.end.clone()])
            .collect();
        out.vertices.retain(|v| used.contains(&v.id));
        for e in &out.edges {
            if uses.get(&e.id).is_some_and(|u| u.len() == 1)
                && on.contains(&e.start)
                && on.contains(&e.end)
            {
                section_edges.insert(e.id.clone());
            }
        }
    }
    for (id, rows) in uses {
        match rows.as_slice() {
            [a, b]
                if !section_edges.contains(&id)
                    && out.coedges[*a].orientation != out.coedges[*b].orientation =>
            {
                let (i, j) = (out.coedges[*a].id.clone(), out.coedges[*b].id.clone());
                out.coedges[*a].twin = Some(j);
                out.coedges[*b].twin = Some(i);
            }
            [_] if section_edges.contains(&id) => {}
            _ => return Err(unsupported(SPLIT, "clipped edge ownership is not manifold")),
        }
    }
    let seed = section_edges
        .first()
        .ok_or_else(|| unsupported(SPLIT, "no closed section cycle"))?;
    // The proven cap adds only new section use records and checks positive
    // volume, closure, connectedness and the output analytic geometry.
    Ok(cap_with_section_plane(&out, seed, section.clone(), t, section_plane)?.body)
}

fn split_lineage(
    source: &BrepBodyV2,
    negative: &BrepBodyV2,
    positive: &BrepBodyV2,
) -> TopologyEvolution {
    let entities = |body: &BrepBodyV2| {
        same_ids(body)
            .preserved
            .into_iter()
            .map(|p| p.from.entity)
            .filter(|id| !matches!(id, TopologyId::Body(_)))
            .collect::<BTreeSet<_>>()
    };
    let old = entities(source);
    let (n, p) = (entities(negative), entities(positive));
    let qualify = |b: &BrepBodyV2, entity: TopologyId| TopologyRef {
        body: b.id.clone(),
        entity,
    };
    let mut evolution = TopologyEvolution::default();
    evolution.split.push(SplitTopology {
        from: qualify(source, TopologyId::Body(source.id.clone())),
        into: vec![
            qualify(negative, TopologyId::Body(negative.id.clone())),
            qualify(positive, TopologyId::Body(positive.id.clone())),
        ],
    });
    for id in &old {
        let from = qualify(source, id.clone());
        match (n.contains(id), p.contains(id)) {
            (true, false) => evolution.preserved.push(PreservedTopology {
                from,
                to: qualify(negative, id.clone()),
            }),
            (false, true) => evolution.preserved.push(PreservedTopology {
                from,
                to: qualify(positive, id.clone()),
            }),
            (true, true) => evolution.split.push(SplitTopology {
                from,
                into: vec![qualify(negative, id.clone()), qualify(positive, id.clone())],
            }),
            (false, false) => evolution.deleted.push(from),
        }
    }
    for (out, ids) in [(negative, n), (positive, p)] {
        evolution
            .created
            .extend(ids.difference(&old).map(|id| qualify(out, id.clone())));
    }
    evolution
}

/// Split one strictly convex planar shell by a body-local plane. No
/// existing vertex may be on the section, and all crossing points must
/// be exactly representable on both the old line and the requested plane.
/// Each closed output retains the unchanged placement. The caller names
/// the two output bodies and the cap face used independently in each.
pub fn split_plane(
    body: &BrepBodyV2,
    cut: Plane,
    negative_id: BodyId,
    positive_id: BodyId,
    section_face: FaceId,
    tolerance: f64,
) -> R<SplitBody> {
    let g = Graph::build(body, tolerance)?;
    if negative_id == positive_id
        || negative_id.0.trim().is_empty()
        || positive_id.0.trim().is_empty()
    {
        return Err(parameter(
            "output_ids",
            "expected two distinct nonempty split body identifiers",
        ));
    }
    if section_face.0.trim().is_empty() {
        return Err(parameter(
            "section_face",
            "expected a nonempty section face identifier",
        ));
    }
    if g.faces.contains_key(&section_face) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Face(section_face)));
    }
    let section_loop = LoopId(format!("{}/cap-loop", section_face.0));
    if g.loops.contains_key(&section_loop) {
        return Err(BrepV2Error::DuplicateId(TopologyId::Loop(section_loop)));
    }
    RigidPlacement::try_from(cut)?;
    if !bounded_dyadic(cut.origin)
        || !bounded_dyadic(cut.normal)
        || body.vertices.iter().any(|v| !bounded_dyadic(v.position))
    {
        return Err(unstable(
            SPLIT,
            "split data is outside the exact determinant exponent range",
        ));
    }
    convex_shell(body, &g, tolerance)?;

    let mut negative = BTreeSet::new();
    let mut positive = BTreeSet::new();
    let mut dist = BTreeMap::new();
    for v in &body.vertices {
        let d = split_signed(v.position, cut, tolerance)?;
        if d < 0. {
            negative.insert(v.id.clone());
        } else {
            positive.insert(v.id.clone());
        }
        dist.insert(v.id.clone(), d);
    }
    if negative.is_empty() || positive.is_empty() {
        return Err(unsupported(
            SPLIT,
            "cut does not strictly separate material into two sides",
        ));
    }
    let mut crossings = BTreeMap::new();
    for e in &body.edges {
        let (da, dz) = (dist[&e.start], dist[&e.end]);
        if da.signum() == dz.signum() {
            continue;
        }
        let id = VertexId(format!("{}/section-vertex/{}", section_face.0, e.id.0));
        if g.vertices.contains_key(&id) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Vertex(id)));
        }
        let (a, z) = (
            body.vertices[g.vertices[&e.start]].position,
            body.vertices[g.vertices[&e.end]].position,
        );
        crossings.insert(
            e.id.clone(),
            Vertex {
                id,
                position: crossing_point(a, z, da, dz, cut)?,
            },
        );
    }
    // Both caps derive n cut half-edges. Mark their reserved IDs before
    // clipping so an ID on the other half cannot masquerade as lineage.
    for i in 0..crossings.len() {
        let id = CoedgeId(format!("{}/cap-use/{i}", section_face.0));
        if g.coedges.contains_key(&id) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Coedge(id)));
        }
    }
    let negative = clip_half(
        body,
        &g,
        negative_id,
        &negative,
        &crossings,
        &section_face,
        tolerance,
        None,
        None,
        &BTreeMap::new(),
    )?;
    let positive = clip_half(
        body,
        &g,
        positive_id,
        &positive,
        &crossings,
        &section_face,
        tolerance,
        None,
        None,
        &BTreeMap::new(),
    )?;
    let evolution = split_lineage(body, &negative, &positive);
    Ok(SplitBody {
        negative,
        positive,
        evolution,
    })
}

/// Source-side exact plane/line incidence for convex staged clipping.
pub(super) fn certify_convex_owned_sources(b: &BrepBodyV2, t: f64) -> R<()> {
    let g = Graph::build(b, t)?;
    convex_shell(b, &g, t)?;
    if b.vertices.iter().any(|v| !bounded_dyadic(v.position)) {
        return Err(unstable(SPLIT, "source exceeds exact determinant range"));
    }
    for f in &b.faces {
        let fr = frame(f, SPLIT)?;
        if ![fr.origin, fr.normal, fr.x_axis, fr.y_axis]
            .into_iter()
            .all(bounded_dyadic)
        {
            return Err(unstable(
                SPLIT,
                "source chart exceeds exact determinant range",
            ));
        }
        // Prove chart orthogonality over dyadic inputs without requiring the
        // squared length of a legitimate irrational-normal chart to fit f64.
        use super::projection::Dyadic as D;
        let d = |v: Vec3| -> R<[D; 3]> {
            Ok([D::from_f64(v.x)?, D::from_f64(v.y)?, D::from_f64(v.z)?])
        };
        let [x, y, n] = [d(fr.x_axis)?, d(fr.y_axis)?, d(fr.normal)?];
        let dot = |a: [D; 3], b: [D; 3]| -> R<D> {
            a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)
        };
        let cross = [
            x[1].mul(y[2])?.sub(x[2].mul(y[1])?)?,
            x[2].mul(y[0])?.sub(x[0].mul(y[2])?)?,
            x[0].mul(y[1])?.sub(x[1].mul(y[0])?)?,
        ];
        if dot(x, y)?.significand != 0
            || dot(x, n)?.significand != 0
            || dot(y, n)?.significand != 0
            || dot(cross, n)?.significand <= 0
        {
            return Err(unstable(
                SPLIT,
                "source face chart lacks exact orthogonal supports",
            ));
        }
        for v in &b.vertices {
            if g.vertex_faces[&v.id].contains(&f.id) && !exact_plane_member(v.position, fr) {
                return Err(unstable(
                    SPLIT,
                    "source vertex has no exact owned support incidence",
                ));
            }
        }
    }
    Ok(())
}
/// Keep the negative half of a strict convex planar body, admitting existing
/// exact on-plane vertices/edges. Unlike split_plane this is a one-sided
/// operation; exact point/line contacts are not returned as a second body.
pub(super) fn clip_convex_owned_plane_allow_exact_contact(
    body: &BrepBodyV2,
    cut: Plane,
    section: FaceId,
    t: f64,
) -> R<BrepBodyV2> {
    clip_convex_owned_contact(body, cut, section, t, false)
}

/// The final three-rail bevel can carry an exact dyadic corner in its
/// directed line domains when an absolute Cartesian cache cannot do so.
pub(super) fn clip_convex_owned_plane_with_dyadic_trim(
    body: &BrepBodyV2,
    cut: Plane,
    section: FaceId,
    t: f64,
) -> R<BrepBodyV2> {
    clip_convex_owned_contact(body, cut, section, t, true)
}

fn clip_convex_owned_contact(
    body: &BrepBodyV2,
    cut: Plane,
    section: FaceId,
    t: f64,
    allow_dyadic_trim: bool,
) -> R<BrepBodyV2> {
    let g = Graph::build(body, t)?;
    if section.0.trim().is_empty()
        || g.faces.contains_key(&section)
        || g.loops
            .contains_key(&LoopId(format!("{}/cap-loop", section.0)))
    {
        return Err(parameter(
            "section_face",
            "fresh nonempty section identity required",
        ));
    }
    RigidPlacement::try_from(cut)?;
    if !bounded_dyadic(cut.origin)
        || !bounded_dyadic(cut.normal)
        || body.vertices.iter().any(|v| !bounded_dyadic(v.position))
    {
        return Err(unstable(SPLIT, "cut outside exact determinant range"));
    }
    convex_shell(body, &g, t)?;
    let mut on = BTreeSet::new();
    let mut negative = BTreeSet::new();
    let mut positive = BTreeSet::new();
    let mut distances = BTreeMap::new();
    for v in &body.vertices {
        if exact_plane_member(v.position, cut) {
            on.insert(v.id.clone());
            distances.insert(v.id.clone(), 0.);
        } else {
            let d = split_signed(v.position, cut, t)?;
            if d < 0. {
                negative.insert(v.id.clone());
            } else {
                positive.insert(v.id.clone());
            }
            distances.insert(v.id.clone(), d);
        }
    }
    if negative.is_empty() || positive.is_empty() {
        return Err(unsupported(SPLIT, "no strict material separation"));
    }
    let mut kept = negative;
    kept.extend(on.iter().cloned());
    let mut crossings = BTreeMap::new();
    let mut exact = BTreeMap::new();
    for e in &body.edges {
        let a = distances[&e.start];
        let z = distances[&e.end];
        if a == 0. || z == 0. || a.signum() == z.signum() {
            continue;
        }
        let id = VertexId(format!("{}/section-vertex/{}", section.0, e.id.0));
        if g.vertices.contains_key(&id) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Vertex(id)));
        }
        let start = body.vertices[g.vertices[&e.start]].position;
        let end = body.vertices[g.vertices[&e.end]].position;
        let p = match crossing_point(start, end, a, z, cut) {
            Ok(p) => p,
            Err(e) if allow_dyadic_trim => {
                let q = rational_crossing_exact(start, end, cut).map_err(|_| e)?;
                let p = dyadic_trim::rounded_position(q)?;
                exact.insert(id.clone(), q);
                p
            }
            Err(e) => return Err(e),
        };
        on.insert(id.clone());
        crossings.insert(e.id.clone(), Vertex { id, position: p });
    }
    for i in 0..body.edges.len() + crossings.len() {
        let id = CoedgeId(format!("{}/cap-use/{i}", section.0));
        if g.coedges.contains_key(&id) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Coedge(id)));
        }
    }
    clip_half(
        body,
        &g,
        body.id.clone(),
        &kept,
        &crossings,
        &section,
        t,
        Some(&on),
        (!exact.is_empty()).then_some(cut),
        &exact,
    )
}

/// Engineering feature only: clip an owned convex bevel against its
/// original support plane, with 1e-9-scale metric incidence. The strict
/// split and CAP protocols above retain their exact determinant contracts.
pub(super) fn clip_convex_owned_bevel(body: &BrepBodyV2, cut: Plane, section: FaceId, t: f64) -> R<BrepBodyV2> {
    let g = Graph::build(body,t)?;
    RigidPlacement::try_from(cut)?;
    convex_shell_supports(body,&g,t)?;
    if section.0.trim().is_empty() || g.faces.contains_key(&section)
        || g.loops.contains_key(&LoopId(format!("{}/cap-loop",section.0))) {
        return Err(parameter("section_face","fresh nonempty bevel face required"));
    }
    let mut on=BTreeSet::new();
    let mut kept=BTreeSet::new();
    let mut distances=BTreeMap::new();
    let mut positive=false;
    let mut negative=false;
    for v in &body.vertices {
        let delta=v.position-cut.origin;
        let d=dot(delta,cut.normal);
        if !d.is_finite() {return Err(unstable(SPLIT,"non-finite bevel incidence"));}
        if dot_matches(delta,cut.normal,0.,t) {
            on.insert(v.id.clone());
            kept.insert(v.id.clone());
            distances.insert(v.id.clone(),0.);
        }else {
            let d=split_signed(v.position,cut,t)?;
            if d<0. {kept.insert(v.id.clone());negative=true;} else {positive=true;}
            distances.insert(v.id.clone(),d);
        }
    }
    if !positive || !negative {return Err(unsupported(SPLIT,"bevel does not separate positive material"));}
    let mut crossings=BTreeMap::new();
    for e in &body.edges {
        let Curve3D::Line { start: a, end: z } = e.curve else {
            unreachable!()
        };
        let endpoint = |p: Vec3, vid: &VertexId| -> R<f64> {
            let d = distances[vid];
            let vertex = body.vertices[g.vertices[vid]].position;
            if p == vertex {
                return Ok(d);
            }
            // A straight line's affine deviation is bounded by its two
            // endpoint deviations. Certify the actual master and both
            // owned trim planes, rather than replace it with a vertex chord.
            let gap = [(p.x, vertex.x), (p.y, vertex.y), (p.z, vertex.z)]
                .into_iter()
                .fold(0_f64, |eps, (x, y)| {
                    let [hi, lo] = two_sum(x, -y);
                    (eps + (hi.abs() + lo.abs()).next_up()).next_up()
                });
            if !gap.is_finite() || gap > t {
                return Err(unstable(
                    SPLIT,
                    "bevel master endpoint is outside its source vertex tolerance",
                ));
            }
            for face in &g.edge_faces[&e.id] {
                let owner = frame(&body.faces[g.faces[face]], SPLIT)?;
                if !dot_matches(p - owner.origin, owner.normal, 0., t) {
                    return Err(unstable(SPLIT, "bevel master endpoint is outside an owned face"));
                }
            }
            if d == 0. && dot_matches(p - cut.origin, cut.normal, 0., t) {
                return Ok(0.);
            }
            if d != 0. {
                if let Ok(s) = split_signed(p, cut, t) {
                    if s.signum() == d.signum() {
                        return Ok(s);
                    }
                }
            }
            Err(unstable(SPLIT, "bevel master and source vertex disagree on the cut side"))
        };
        let da=endpoint(a,&e.start)?;
        let dz=endpoint(z,&e.end)?;
        if da==0. || dz==0. || da.signum()==dz.signum() {continue;}
        let dv=z-a;
        let w=da/(da-dz);
        if !w.is_finite() || !(0.<w && w<1.) {return Err(unstable(SPLIT,"invalid bevel crossing parameter"));}
        let q=Vec3::new(dv.x.mul_add(w,a.x),dv.y.mul_add(w,a.y),dv.z.mul_add(w,a.z));
        let axis=unit(dv).ok_or_else(||unstable(SPLIT,"collapsed bevel source line"))?;
        let offset=q-a;
        let line_residual=cross(offset,axis).length();
        let roundoff=64.*f64::EPSILON * max_abs(a).max(max_abs(z)).max(max_abs(q));
        if !finite(q) || !line_residual.is_finite() || line_residual+roundoff>t
            || q.distance(a)<=t || q.distance(z)<=t || !dot_matches(q-cut.origin,cut.normal,0.,t) {
            return Err(unstable(SPLIT,"bevel crossing cannot certify both owned supports"));
        }
        let id=VertexId(format!("{}/section-vertex/{}",section.0,e.id.0));
        if g.vertices.contains_key(&id) {return Err(BrepV2Error::DuplicateId(TopologyId::Vertex(id)));}
        on.insert(id.clone());
        crossings.insert(e.id.clone(),Vertex{id,position:q});
    }
    for i in 0..body.edges.len()+crossings.len() {
        let id=CoedgeId(format!("{}/cap-use/{i}",section.0));
        if g.coedges.contains_key(&id) {return Err(BrepV2Error::DuplicateId(TopologyId::Coedge(id)));}
    }
    clip_half(body,&g,body.id.clone(),&kept,&crossings,&section,t,Some(&on),Some(cut),&BTreeMap::new())
}

#[cfg(test)]
#[path = "edit_planar_support_tests.rs"]
mod tests;

#[path = "edit_wall_thickness.rs"]
mod wall_thickness;
pub(super) use wall_thickness::{resize_wall, certified_box_local_extents, inspect_wall_thickness};
pub use wall_thickness::{WallThicknessAxisV1, WallThicknessEditV1};
