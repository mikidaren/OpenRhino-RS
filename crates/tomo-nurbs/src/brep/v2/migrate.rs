//! Exact, explicit readers for legacy bodies. No mesh/display representation is consulted.
use super::*;
use crate::brep::{body::BrepBody, BrepSolid};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

type Result<T> = std::result::Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn invalid(msg: impl Into<String>) -> BrepV2Error {
    BrepV2Error::UnsupportedInterchange(msg.into())
}

// Parse the original stream first: decoding a Value first would erase duplicate
// known fields. Compare the shape after serialization: nested external types
// may use ordinary serde derives which otherwise silently discard unknown keys.
fn strict<T: DeserializeOwned + Serialize>(src: &str) -> Result<T> {
    use serde_json::Value;
    fn shape(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| shape(v, w)))
            }
            (Value::Array(x), Value::Array(y)) => {
                x.len() == y.len() && x.iter().zip(y).all(|(a, b)| shape(a, b))
            }
            (Value::Number(_), Value::Number(_)) => true,
            _ => a == b,
        }
    }
    let decoded: T = serde_json::from_str(src)?;
    if !shape(
        &serde_json::from_str(src)?,
        &serde_json::to_value(&decoded)?,
    ) {
        return Err(invalid("archive contains unknown or missing fields"));
    }
    Ok(decoded)
}

#[path = "strict_stream_v2.rs"]
pub(super) mod strict_stream_v2;

/// Structural, strict wire reader for named v2 JSON records. Geometry
/// certification is a separate operation. Neither v1 nor BrepSolid archives
/// dispatch through this entry point.
pub fn decode_v2_json(src: &str) -> Result<BrepBodyV2> {
    strict_stream_v2::decode_stream_v2_json(src)
}

// Test oracle only. It must never retry a rejected production v2 decode.
#[cfg(test)]
pub(super) fn decode_v2_json_value_oracle(src: &str) -> Result<BrepBodyV2> {
    strict(src)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    format: String,
    placement: RigidPlacement,
    shell: OldShell,
    vertices: Vec<OldVertex>,
    edges: Vec<OldEdge>,
    coedges: Vec<OldUse>,
    loops: Vec<OldLoop>,
    faces: Vec<OldFace>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OldShell {
    id: ShellId,
    faces: Vec<FaceId>,
    top_face: FaceId,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldVertex {
    id: VertexId,
    point: [f64; 3],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldEdge {
    id: EdgeId,
    start: VertexId,
    end: VertexId,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldUse {
    id: CoedgeId,
    edge: EdgeId,
    reversed: bool,
    next: CoedgeId,
    twin: CoedgeId,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldLoop {
    id: LoopId,
    inner: bool,
    first: CoedgeId,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldFace {
    id: FaceId,
    loops: Vec<LoopId>,
}

/// v1's designated prism top is not a universal B-Rep concept. Preserve that
/// application handle explicitly instead of inferring it from names or normals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigratedV1 {
    pub body: BrepBodyV2,
    pub top_face_id: FaceId,
}

/// Read a persisted migration envelope without losing the legacy top-face
/// handle. The body uses the same streaming schema as `decode_v2_json`.
/// The handle must name a unique face in the one outer shell; this does
/// not infer a top from geometry or substitute for geometric validation.
pub fn decode_migrated_v1_json(src: &str) -> Result<MigratedV1> {
    let m = strict_stream_v2::decode_stream_migrated_v1_json(src)?;
    let handle = &m.top_face_id;
    let entity = || TopologyId::Face(handle.clone());
    let body_failure = || BrepV2Error::InvalidTopology {
        entity: TopologyId::Body(m.body.id.clone()),
        reason: "migrated v1 envelope requires exactly one outer shell".into(),
    };
    let [shell] = m.body.shells.as_slice() else {
        return Err(body_failure());
    };
    if shell.kind != ShellKind::Outer {
        return Err(body_failure());
    }
    if handle.0.trim().is_empty() {
        return Err(BrepV2Error::InvalidTopology {
            entity: entity(),
            reason: "empty legacy top-face handle".into(),
        });
    }
    let mut selected = m.body.faces.iter().filter(|f| &f.id == handle);
    if selected.next().is_none() {
        return Err(BrepV2Error::MissingReference(entity()));
    }
    if selected.next().is_some() {
        return Err(BrepV2Error::DuplicateId(entity()));
    }
    if shell.faces.iter().filter(|f| *f == handle).count() != 1 {
        return Err(BrepV2Error::InvalidTopology {
            entity: entity(),
            reason: "legacy top face must be owned once by the outer shell".into(),
        });
    }
    Ok(m)
}

pub fn migrate_v1_json(body_id: BodyId, src: &str) -> Result<MigratedV1> {
    let old = BrepBody::from_archive_json(src)
        .map_err(|e| invalid(format!("invalid v1 archive: {e}")))?;
    migrate_v1(body_id, &old)
}

pub fn migrate_v1(body_id: BodyId, src: &BrepBody) -> Result<MigratedV1> {
    let a: Archive = serde_json::from_slice(&serde_json::to_vec(src)?)?;
    if a.format != "tomo.brep/1" || body_id.0.is_empty() {
        return Err(invalid("invalid v1 schema or empty destination ID"));
    }
    let verts: BTreeMap<_, _> = a
        .vertices
        .iter()
        .map(|v| (&v.id, Vec3::new(v.point[0], v.point[1], v.point[2])))
        .collect();
    let pt = |id: &VertexId| {
        verts
            .get(id)
            .copied()
            .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Vertex(id.clone())))
    };
    let edges: BTreeMap<_, _> = a.edges.iter().map(|e| (&e.id, e)).collect();
    let uses: BTreeMap<_, _> = a.coedges.iter().map(|c| (&c.id, c)).collect();
    let loops: BTreeMap<_, _> = a.loops.iter().map(|l| (&l.id, l)).collect();
    let mut used = BTreeSet::new();
    let mut faces = vec![];
    let mut out_loops = vec![];
    let mut coedges = vec![];
    for face in &a.faces {
        let mut rings = vec![];
        for lid in &face.loops {
            let ring = loops
                .get(lid)
                .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Loop(lid.clone())))?;
            let mut sequence = vec![];
            let mut next = &ring.first;
            loop {
                if !used.insert(next) {
                    return Err(invalid("repeated v1 coedge"));
                }
                let c = *uses.get(next).ok_or_else(|| {
                    BrepV2Error::MissingReference(TopologyId::Coedge(next.clone()))
                })?;
                let e = edges.get(&c.edge).ok_or_else(|| {
                    BrepV2Error::MissingReference(TopologyId::Edge(c.edge.clone()))
                })?;
                let (a, b) = if c.reversed {
                    (&e.end, &e.start)
                } else {
                    (&e.start, &e.end)
                };
                sequence.push((c, pt(a)?, pt(b)?));
                next = &c.next;
                if *next == ring.first {
                    break;
                }
            }
            rings.push((*ring, sequence));
        }
        let outer = rings
            .iter()
            .find(|(rim, _)| !rim.inner)
            .ok_or_else(|| invalid("missing outer ring"))?;
        let origin = outer
            .1
            .first()
            .ok_or_else(|| invalid("empty outer ring"))?
            .1;
        let area = outer.1.iter().fold(Vec3::zero(), |acc, (_, a, b)| {
            acc + (*a - origin).cross(*b - origin)
        });
        if !area.length().is_finite() || area.length() == 0. {
            return Err(invalid("degenerate v1 plane"));
        }
        // Normalize the oriented area vector to choose a local, right-handed frame.
        let frame = Plane::from_origin_normal(origin, area * (1. / area.length()));
        let uv = |p: Vec3| {
            [
                (p - origin).dot(frame.x_axis),
                (p - origin).dot(frame.y_axis),
            ]
        };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut inner = vec![];
        let outer_id = outer.0.id.clone();
        for (rim, seq) in rings {
            let mut ids = vec![];
            for (c, a, b) in seq {
                let start = uv(a);
                let end = uv(b);
                for k in 0..2 {
                    lo[k] = lo[k].min(start[k]);
                    hi[k] = hi[k].max(start[k]);
                }
                ids.push(c.id.clone());
                coedges.push(Coedge {
                    id: c.id.clone(),
                    edge: c.edge.clone(),
                    twin: Some(c.twin.clone()),
                    orientation: orientation(c.reversed),
                    pcurve: PCurve2D::Line {
                        start,
                        end,
                        domain: UNIT,
                    },
                });
            }
            if rim.inner {
                inner.push(rim.id.clone());
            }
            out_loops.push(Loop {
                id: rim.id.clone(),
                coedges: ids,
            });
        }
        faces.push(Face {
            id: face.id.clone(),
            surface: Surface3D::Plane { frame },
            domain: SurfaceDomain {
                u: range(lo[0], hi[0]),
                v: range(lo[1], hi[1]),
            },
            orientation: Orientation::Forward,
            outer_loop: Some(outer_id),
            inner_loops: inner,
        });
    }
    let out_edges = a
        .edges
        .iter()
        .map(|e| {
            Ok(Edge {
                id: e.id.clone(),
                start: e.start.clone(),
                end: e.end.clone(),
                domain: UNIT,
                curve: Curve3D::Line {
                    start: pt(&e.start)?,
                    end: pt(&e.end)?,
                },
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let vertices = a
        .vertices
        .iter()
        .map(|v| Vertex {
            id: v.id.clone(),
            position: verts[&v.id],
        })
        .collect();
    Ok(MigratedV1 {
        top_face_id: a.shell.top_face,
        body: BrepBodyV2 {
            schema: BrepSchemaV2::V2,
            id: body_id,
            placement: a.placement,
            shells: vec![Shell {
                id: a.shell.id,
                kind: ShellKind::Outer,
                faces: a.shell.faces,
            }],
            faces,
            loops: out_loops,
            coedges,
            edges: out_edges,
            vertices,
        },
    })
}
fn orientation(reversed: bool) -> Orientation {
    if reversed {
        Orientation::Reversed
    } else {
        Orientation::Forward
    }
}
fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}

#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigratedSolid {
    pub name: String,
    /// Upper bound on the distance between the two source isocurves
    /// identified by any shared edge and the maximum vertex displacement, in metres.
    /// Zero means exact.
    pub seam_deviation_bound: f64,
    pub body: BrepBodyV2,
}

fn unsupported(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "migrate_solid",
        reason: reason.into(),
    }
}

use crate::brep::{BrepEdge, BrepFace};
use crate::{NurbsCurve, NurbsSurface};

type Uv = [f64; 2];
type UseSpec<'a> = (&'a BrepEdge, Uv, Uv);

fn validate_surface(surface: &NurbsSurface) -> Result<()> {
    if surface.num_u.checked_mul(surface.num_v) != Some(surface.control_points.len()) {
        return Err(invalid("surface net dimensions do not match"));
    }
    crate::basis::validate_knots(surface.num_u, surface.degree_u, &surface.knots_u)?;
    crate::basis::validate_knots(surface.num_v, surface.degree_v, &surface.knots_v)?;
    if surface.control_points.iter().any(|c| {
        ![c.pos.x, c.pos.y, c.pos.z, c.weight]
            .iter()
            .all(|x| x.is_finite())
            || c.weight <= 0.
    }) {
        return Err(invalid("non-finite or nonpositive surface control"));
    }
    Ok(())
}
fn clamped(knots: &[f64], degree: usize) -> bool {
    knots[..=degree].iter().all(|x| *x == knots[0])
        && knots[knots.len() - degree - 1..]
            .iter()
            .all(|x| *x == knots[knots.len() - 1])
}
fn affine_plane(s: &NurbsSurface) -> bool {
    if (s.num_u, s.num_v, s.degree_u, s.degree_v) != (2, 2, 1, 1) {
        return false;
    }
    let p = &s.control_points;
    p.iter().all(|c| c.weight == p[0].weight)
        && p[3].pos - p[2].pos == p[1].pos - p[0].pos
        && (p[1].pos - p[0].pos).cross(p[2].pos - p[0].pos).length() > 0.
}

/// In the legacy format exact boundary curves and sampled UV witnesses can
/// coexist. Never promote the samples to p-curves. Certify an exact natural
/// isocurve, or an affine planar polygon edge; otherwise explicitly refuse.
fn face_uses<'a>(
    face: &'a BrepFace,
    certified_quadratic: Option<&super::affine_trim::Chart>,
) -> Result<Vec<Vec<UseSpec<'a>>>> {
    let s = &face.surface;
    validate_surface(s)?;
    if !clamped(&s.knots_u, s.degree_u) || !clamped(&s.knots_v, s.degree_v) {
        return Err(unsupported(
            "unclamped surface boundary needs exact iso extraction",
        ));
    }
    let (u0, u1) = s.domain_u();
    let (v0, v1) = s.domain_v();
    if face.loops.is_empty() || face.loops.iter().any(|l| !l.closed || l.edges.is_empty()) {
        return Err(invalid("empty or open legacy trim loop"));
    }
    for trim in &face.loops {
        for e in &trim.edges {
            e.curve.validate()?;
        }
    }
    if face.uv_loops.is_empty() {
        if face.loops.len() != 1 {
            return Err(unsupported("missing parameter-space data for trimmed face"));
        }
        let candidates = [
            (
                crate::brep::surface_u_curve(s, 0),
                false,
                [u0, v0],
                [u1, v0],
            ),
            (
                crate::brep::surface_v_curve(s, s.num_u - 1),
                false,
                [u1, v0],
                [u1, v1],
            ),
            (
                crate::brep::surface_u_curve(s, s.num_v - 1),
                true,
                [u1, v1],
                [u0, v1],
            ),
            (crate::brep::surface_v_curve(s, 0), true, [u0, v1], [u0, v0]),
        ];
        let mut out = vec![];
        let mut edges = face.loops[0].edges.iter();
        for (iso, reversed, start, end) in candidates {
            // Only a mathematically constant isocurve is a removable pole.
            if iso
                .control_points
                .iter()
                .all(|p| p.pos == iso.control_points[0].pos)
            {
                continue;
            }
            let e = edges
                .next()
                .ok_or_else(|| unsupported("legacy omitted nonconstant isocurve"))?;
            if e.curve != iso || e.reversed != reversed {
                return Err(unsupported("non-natural trim without certified p-curve"));
            }
            out.push((e, start, end));
        }
        if edges.next().is_some() || out.is_empty() {
            return Err(unsupported("unmatched natural boundary"));
        }
        return Ok(vec![out]);
    }
    if face.loops.len() != face.uv_loops.len() {
        return Err(invalid("legacy 3D and UV loop counts differ"));
    }
    if !affine_plane(s) && certified_quadratic.is_none() {
        return Err(unsupported(
            "non-affine explicit UV trim needs exact pullback",
        ));
    }
    face.loops
        .iter()
        .zip(&face.uv_loops)
        .map(|(l, uv)| {
            if uv.len() != l.edges.len() || uv.len() < 3 {
                return Err(unsupported("UV samples are not exact polygon corners"));
            }
            l.edges
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let a = uv[i];
                    let b = uv[(i + 1) % uv.len()];
                    for [u, v] in [a, b] {
                        if !(u0..=u1).contains(&u) || !(v0..=v1).contains(&v) {
                            return Err(invalid("trim corner outside surface domain"));
                        }
                    }
                    let lift = |q: Uv| match certified_quadratic {
                        Some(chart) => chart.exact_lift(q),
                        None => Some(s.evaluate(q[0], q[1])),
                    };
                    let cp = &e.curve.control_points;
                    if e.curve.degree != 1
                        || cp.len() != 2
                        || cp[0].weight != cp[1].weight
                        || !clamped(&e.curve.knots, 1)
                        || Some(e.start()) != lift(a)
                        || Some(e.end()) != lift(b)
                    {
                        return Err(unsupported(
                            "legacy 3D trim and planar UV segment are not the same exact curve",
                        ));
                    }
                    Ok((e, a, b))
                })
                .collect()
        })
        .collect()
}

// A corner belongs to one face loop at first. Join corners only by a
// matched topological edge, never by spatial proximity or coordinate hash.
struct Unions(Vec<usize>);
impl Unions {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let a = self.root(a);
        let b = self.root(b);
        self.0[b] = a;
    }
}
struct OldRim<'a> {
    curve: &'a NurbsCurve,
    rev: bool,
    a: usize,
    b: usize,
    owner: usize,
}
// For identical positive weights and basis, the pointwise difference is a
// convex combination of paired control differences at every parameter. This
// bounds a whole rational edge, unlike endpoint or midpoint distance tests.
// Only natural isocurves qualify for the roundoff case: both source edges
// remain *exactly* recoverable from the two unchanged source surface nets.
fn norm_delta(p: Vec3, q: Vec3) -> f64 {
    (p.x - q.x).hypot(p.y - q.y).hypot(p.z - q.z)
}
fn control_bound(a: &NurbsCurve, b: &NurbsCurve, limit: f64) -> Option<f64> {
    if a == b {
        return Some(0.);
    }
    if limit <= 0.
        || a.degree != b.degree
        || a.knots != b.knots
        || a.closed != b.closed
        || a.control_points.len() != b.control_points.len()
    {
        return None;
    }
    let mut max = 0f64;
    for (p, q) in a.control_points.iter().zip(&b.control_points) {
        if p.weight != q.weight {
            return None;
        }
        let d = norm_delta(p.pos, q.pos);
        if !d.is_finite() || d > limit {
            return None;
        }
        max = max.max(d);
    }
    Some(max)
}
fn roundoff_budget(c: &NurbsCurve) -> f64 {
    let a = c.control_points[0].pos;
    let span = c
        .control_points
        .iter()
        .map(|p| norm_delta(p.pos, a))
        .fold(0., f64::max);
    if !span.is_finite() {
        return 0.;
    }
    // Independent of model/world origin; cannot weld a gap merely because
    // the document is far from zero. A one-nanometre ceiling also applies.
    (32. * f64::EPSILON * span).min(1e-9)
}
fn indexed(i: usize) -> String {
    i.to_string()
}

/// Read a strictly named legacy BrepSolid JSON document (no auto-detection).
pub fn migrate_solid_json(id: BodyId, src: &str) -> Result<MigratedSolid> {
    migrate_solid(id, &strict(src)?)
}

/// Lossless migration of supported legacy solids. Unlike v1 these had no
/// persistent topology handles: deterministic table indices supply new ones.
/// Exact curve/face control nets and the original solid name are preserved.
pub fn migrate_solid(id: BodyId, old: &BrepSolid) -> Result<MigratedSolid> {
    if id.0.is_empty() || old.faces.is_empty() {
        return Err(invalid("empty destination ID or solid"));
    }
    let mut out = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(Plane::xy())?,
        shells: vec![],
        faces: vec![],
        loops: vec![],
        coedges: vec![],
        edges: vec![],
        vertices: vec![],
    };
    let mut pts = vec![];
    let mut uses = vec![];
    let certified_quadratic =
        if !old.closed && old.faces.len() == 1 && old.faces[0].uv_loops.len() > 1 {
            super::affine_trim::quadratic(&old.faces[0].surface)
        } else {
            None
        };
    for (fi, f) in old.faces.iter().enumerate() {
        let s = &f.surface;
        let all = face_uses(f, certified_quadratic.as_ref())?;
        let mut lids = vec![];
        for mut seq in all {
            if f.reversed {
                seq.reverse();
            }
            let start = pts.len();
            let n = seq.len();
            let mut ids = vec![];
            for (i, &(e, uv0, uv1)) in seq.iter().enumerate() {
                let flipped = e.reversed ^ f.reversed;
                let (p, q) = if f.reversed {
                    (e.end(), e.start())
                } else {
                    (e.start(), e.end())
                };
                let next = seq[(i + 1) % n].0;
                if q != if f.reversed { next.end() } else { next.start() } {
                    return Err(unsupported("loop endpoints do not coincide exactly"));
                }
                let cid = CoedgeId(indexed(out.coedges.len()));
                ids.push(cid.clone());
                pts.push(p);
                uses.push(OldRim {
                    curve: &e.curve,
                    rev: flipped,
                    a: start + i,
                    b: start + (i + 1) % n,
                    owner: fi,
                });
                let (u, v) = e.curve.domain();
                let (start, end) = if f.reversed { (uv1, uv0) } else { (uv0, uv1) };
                out.coedges.push(Coedge {
                    id: cid,
                    edge: EdgeId(indexed(uses.len() - 1)),
                    orientation: orientation(flipped),
                    twin: None,
                    pcurve: PCurve2D::Line {
                        start,
                        end,
                        domain: range(u, v),
                    },
                });
            }
            let lid = LoopId(indexed(out.loops.len()));
            lids.push(lid.clone());
            out.loops.push(Loop {
                id: lid,
                coedges: ids,
            });
        }
        let (u0, u1) = s.domain_u();
        let (v0, v1) = s.domain_v();
        out.faces.push(Face {
            id: FaceId(indexed(fi)),
            surface: Surface3D::NurbsSurface { surface: s.clone() },
            domain: SurfaceDomain {
                u: range(u0, u1),
                v: range(v0, v1),
            },
            orientation: orientation(f.reversed),
            outer_loop: Some(lids.remove(0)),
            inner_loops: lids,
        });
    }
    let mut corners = Unions((0..pts.len()).collect());
    let mut groups = Unions((0..out.faces.len()).collect());
    // Compare full rational curves, not just endpoints. Distinct curved
    // arcs may have the same endpoints, or coincident endpoints on a seam.
    // Sorted one-axis broad phase; exact rational-curve tests below decide,
    // never this coordinate sort. Identical loops at a seam are allowed.
    let budgets: Vec<_> = uses
        .iter()
        .map(|u| {
            if old.closed && old.faces[u.owner].uv_loops.is_empty() {
                roundoff_budget(u.curve)
            } else {
                0.
            }
        })
        .collect();
    let keys: Vec<_> = uses.iter().map(|u| pts[u.a].x.min(pts[u.b].x)).collect();
    let mut sorted: Vec<_> = (0..uses.len()).collect();
    sorted.sort_by(|i, j| keys[*i].total_cmp(&keys[*j]));
    let mut seam_deviation_bound = 0f64;
    let mut assignments = vec![None; uses.len()];
    let mut representatives = vec![];
    for i in 0..uses.len() {
        if assignments[i].is_some() {
            continue;
        }
        let u = &uses[i];
        let reversed = u.curve.reverse();
        let mut twin = None;
        let lo = sorted.partition_point(|j| keys[*j] < keys[i] - budgets[i]);
        let hi = sorted.partition_point(|j| keys[*j] <= keys[i] + budgets[i]);
        for &j in &sorted[lo..hi] {
            if i == j {
                continue;
            }
            let v = &uses[j];
            let limit = budgets[i].min(budgets[j]);
            let (inverse, bound) = match (
                control_bound(u.curve, v.curve, limit),
                control_bound(&reversed, v.curve, limit),
            ) {
                (None, None) => continue,
                (Some(d), None) => (false, d),
                (None, Some(d)) => (true, d),
                (Some(_), Some(_)) => {
                    return Err(unsupported("ambiguous symmetric or degenerate legacy edge"))
                }
            };
            let vrev = v.rev ^ inverse;
            if vrev == u.rev || assignments[j].is_some() || twin.replace((j, vrev, bound)).is_some()
            {
                return Err(unsupported("inconsistent or non-manifold legacy edge uses"));
            }
        }
        let eid = EdgeId(indexed(representatives.len()));
        representatives.push(i);
        assignments[i] = Some((eid.clone(), u.rev));
        if let Some((j, rev, bound)) = twin {
            seam_deviation_bound = seam_deviation_bound.max(bound);
            let v = &uses[j];
            if norm_delta(pts[u.a], pts[v.b]) > bound || norm_delta(pts[u.b], pts[v.a]) > bound {
                return Err(invalid("opposite edge endpoints do not match"));
            }
            assignments[j] = Some((eid, rev));
            corners.join(u.a, v.b);
            corners.join(u.b, v.a);
            groups.join(u.owner, v.owner);
            out.coedges[i].twin = Some(out.coedges[j].id.clone());
            out.coedges[j].twin = Some(out.coedges[i].id.clone());
        } else if old.closed {
            return Err(unsupported(
                "legacy closed shell boundary has no exact twin",
            ));
        }
    }
    let mut vmap = BTreeMap::new();
    let mut vids = vec![];
    for (i, &position) in pts.iter().enumerate() {
        let root = corners.root(i);
        let index = *vmap.entry(root).or_insert_with(|| {
            let index = out.vertices.len();
            out.vertices.push(Vertex {
                id: VertexId(indexed(index)),
                position,
            });
            index
        });
        let vertex = &out.vertices[index];
        let delta = norm_delta(position, vertex.position);
        if !delta.is_finite() || delta > budgets[i] {
            return Err(unsupported(
                "chain of corner matches exceeds local edge budget",
            ));
        }
        seam_deviation_bound = seam_deviation_bound.max(delta);
        vids.push(vertex.id.clone());
    }
    for (i, rep) in representatives.into_iter().enumerate() {
        let u = &uses[rep];
        let (a, b) = if u.rev { (u.b, u.a) } else { (u.a, u.b) };
        let (min, max) = u.curve.domain();
        out.edges.push(Edge {
            id: EdgeId(indexed(i)),
            start: vids[a].clone(),
            end: vids[b].clone(),
            curve: Curve3D::NurbsCurve {
                curve: u.curve.clone(),
            },
            domain: range(min, max),
        });
    }
    for (c, assignment) in out.coedges.iter_mut().zip(assignments) {
        let (id, reversed) = assignment.ok_or_else(|| invalid("unassigned edge"))?;
        c.edge = id;
        c.orientation = orientation(reversed);
    }
    let mut shells: BTreeMap<_, Vec<FaceId>> = BTreeMap::new();
    for (i, f) in out.faces.iter().enumerate() {
        shells.entry(groups.root(i)).or_default().push(f.id.clone());
    }
    if shells.len() != 1 {
        return Err(unsupported(
            "disconnected shells need material/void classification",
        ));
    }
    let faces = shells
        .into_values()
        .next()
        .ok_or_else(|| invalid("no connected faces"))?;
    let free = out.coedges.iter().any(|c| c.twin.is_none());
    if free == old.closed {
        return Err(invalid("legacy closed flag contradicts edge uses"));
    }
    out.shells.push(Shell {
        id: ShellId("0".into()),
        kind: if free {
            ShellKind::Open
        } else {
            ShellKind::Outer
        },
        faces,
    });
    if certified_quadratic.is_some() {
        super::validate::validate(&out, 1e-9)?;
    }
    Ok(MigratedSolid {
        name: old.name.clone(),
        seam_deviation_bound,
        body: out,
    })
}

#[cfg(test)]
#[path = "migrate_envelope_tests.rs"]
mod envelope_tests;
