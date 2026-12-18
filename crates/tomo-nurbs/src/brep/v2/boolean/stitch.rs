//! Stitching boundary for already-selected analytic Boolean fragments.
//! First admitted profile: one closed shell of single-loop planar faces
//! and complete straight coedges. No classification, proximity sewing,
//! tessellation, geometry repair, or curved/periodic admission here.
use crate::brep::v2::*;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

const OP: &str = "boolean_stitch";
const LIMIT: usize = 16_384;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Debug, Clone)]
pub struct StitchVertex {
    /// Canonical upstream identity in the stitch operation, not a proximity bucket.
    pub key: String,
    pub position: Vec3,
    pub sources: Vec<TopologyRef>,
}

#[derive(Debug, Clone)]
pub struct StitchRail {
    /// Stable identity of one shared, already-split analytic rail.
    pub key: String,
    pub start: StitchVertex,
    pub end: StitchVertex,
    pub curve: Curve3D,
    pub domain: ParameterRange,
    pub sources: Vec<TopologyRef>,
}

#[derive(Debug, Clone)]
pub struct StitchUse {
    pub rail: StitchRail,
    /// Traversal relative to the provided rail, which may be given in either order.
    pub orientation: Orientation,
    /// Explicit trim in face traversal order, not the underlying rail's order.
    pub pcurve: PCurve2D,
    pub sources: Vec<TopologyRef>,
}

#[derive(Debug, Clone)]
pub struct StitchFace {
    pub key: String,
    pub surface: Surface3D,
    pub domain: SurfaceDomain,
    pub orientation: Orientation,
    pub boundary: Vec<StitchUse>,
    pub sources: Vec<TopologyRef>,
    pub loop_sources: Vec<TopologyRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StitchLineage {
    pub output: TopologyRef,
    /// May include e.g. both source faces for a newly intersected edge.
    /// Retained as the rich relation; not inferred as one-to-one identity.
    pub sources: Vec<TopologyRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StitchedShell {
    pub body: BrepBodyV2,
    pub lineage: Vec<StitchLineage>,
}

fn unsupported(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn topology(entity: TopologyId, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidTopology {
        entity,
        reason: reason.into(),
    }
}
fn geometry(entity: TopologyId, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidGeometry {
        entity,
        reason: reason.into(),
    }
}
fn key(k: &str) -> Result<(), BrepV2Error> {
    if k.is_empty() || k.len() > 256 {
        return Err(unsupported(
            "expected a nonempty bounded canonical fragment key",
        ));
    }
    Ok(())
}
fn vertex_id(k: &str) -> VertexId {
    VertexId(format!("stitch-v:{k}"))
}
fn edge_id(k: &str) -> EdgeId {
    EdgeId(format!("stitch-e:{k}"))
}
fn face_id(k: &str) -> FaceId {
    FaceId(format!("stitch-f:{k}"))
}
fn loop_id(k: &str) -> LoopId {
    LoopId(format!("stitch-l:{k}"))
}
fn coedge_id(f: &str, e: &str) -> CoedgeId {
    CoedgeId(format!("stitch-c:{}:{f}:{e}", f.len()))
}

fn source_order(a: &TopologyRef, b: &TopologyRef) -> std::cmp::Ordering {
    a.body.cmp(&b.body).then(a.entity.cmp(&b.entity))
}
fn sources_ok(s: &[TopologyRef]) -> Result<(), BrepV2Error> {
    if s.len() > 64
        || s.iter()
            .any(|r| r.body.0.is_empty() || r.body.0.len() > 256)
    {
        return Err(unsupported(
            "source lineage exceeds bounded body-qualified receipt",
        ));
    }
    Ok(())
}
fn merge_sources(dst: &mut Vec<TopologyRef>, other: &[TopologyRef]) -> Result<(), BrepV2Error> {
    sources_ok(other)?;
    dst.extend(other.iter().cloned());
    dst.sort_by(source_order);
    dst.dedup();
    sources_ok(dst)
}

fn normalized(x: f64) -> f64 {
    if x == 0. { 0. } else { x }
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn canonical_point(p: Vec3) -> Result<Vec3, BrepV2Error> {
    let [x, y, z] = xyz(p).map(normalized);
    if ![x, y, z].into_iter().all(f64::is_finite) {
        return Err(unsupported("non-finite source rail point"));
    }
    Ok(Vec3::new(x, y, z))
}

#[derive(Clone, Copy)]
struct Dyadic {
    m: i128,
    e: i32,
}

fn dyadic(x: f64) -> Option<Dyadic> {
    if x == 0. {
        return Some(Dyadic { m: 0, e: 0 });
    }
    let b = x.to_bits();
    let exp = ((b >> 52) & 0x7ff) as i32;
    if exp == 0x7ff {
        return None;
    }
    let fraction = b & ((1u64 << 52) - 1);
    let m = if exp == 0 {
        fraction
    } else {
        fraction | (1u64 << 52)
    };
    let zeros = m.trailing_zeros();
    let r = i128::from(m >> zeros);
    let e = if exp == 0 { -1074 } else { exp - 1023 - 52 };
    Some(Dyadic {
        m: if b >> 63 == 0 { r } else { -r },
        e: e + zeros as i32,
    })
}
fn product(a: f64, b: f64) -> Option<Dyadic> {
    let [a, b] = [dyadic(a)?, dyadic(b)?];
    // At most 53×53 significand bits, so the product fits in signed i128.
    Some(Dyadic {
        m: a.m * b.m,
        e: a.e + b.e,
    })
}
fn zero_sum(a: [Dyadic; 4]) -> Option<bool> {
    let origin = a
        .iter()
        .filter(|p| p.m != 0)
        .map(|p| p.e)
        .min()
        .unwrap_or(0);
    let mut sum = 0i128;
    for p in a.into_iter().filter(|p| p.m != 0) {
        let s = u32::try_from(p.e - origin).ok()?;
        if s >= 127 {
            return None;
        }
        let m = p.m.checked_mul(1i128 << s)?;
        sum = sum.checked_add(m)?;
    }
    Some(sum == 0)
}
/// Test exact equality in the source dyadic values, not equality after a
/// rounded world/face evaluation. Both endpoint lifts imply the entire
/// affine rail and trim agree, including the interior.
fn lift(frame: Plane, uv: [f64; 2], p: Vec3) -> Option<bool> {
    let o = xyz(frame.origin);
    let a = xyz(frame.x_axis);
    let b = xyz(frame.y_axis);
    let p = xyz(p);
    for j in 0..3 {
        let target = dyadic(p[j])?;
        if !zero_sum([
            dyadic(o[j])?,
            product(a[j], uv[0])?,
            product(b[j], uv[1])?,
            Dyadic {
                m: -target.m,
                e: target.e,
            },
        ])? {
            return Some(false);
        }
    }
    Some(true)
}

#[derive(Clone)]
struct StoredVertex {
    point: Vec3,
    sources: Vec<TopologyRef>,
}
#[derive(Clone)]
struct StoredEdge {
    a: String,
    b: String,
    pa: Vec3,
    pb: Vec3,
    uses: Vec<(usize, Orientation)>,
    sources: Vec<TopologyRef>,
}

fn register_vertex(
    v: &StitchVertex,
    vertices: &mut BTreeMap<String, StoredVertex>,
    physical: &mut BTreeMap<[u64; 3], String>,
) -> Result<Vec3, BrepV2Error> {
    key(&v.key)?;
    let point = canonical_point(v.position)?;
    let bits = xyz(point).map(f64::to_bits);
    if let Some(other) = physical.get(&bits) {
        if other != &v.key {
            return Err(topology(
                TopologyId::Vertex(vertex_id(&v.key)),
                "coincident positions have different vertex keys; refusing to weld",
            ));
        }
    } else {
        physical.insert(bits, v.key.clone());
    }
    let stored = vertices.entry(v.key.clone()).or_insert(StoredVertex {
        point,
        sources: Vec::new(),
    });
    if stored.point != point {
        return Err(geometry(
            TopologyId::Vertex(vertex_id(&v.key)),
            "canonical vertex key disagrees in exact source coordinates",
        ));
    }
    merge_sources(&mut stored.sources, &v.sources)?;
    Ok(point)
}

struct Receipt {
    output: BodyId,
    lineage: Vec<StitchLineage>,
}
impl Receipt {
    fn add(&mut self, entity: TopologyId, sources: &[TopologyRef]) -> Result<(), BrepV2Error> {
        let mut s = Vec::new();
        merge_sources(&mut s, sources)?;
        self.lineage.push(StitchLineage {
            output: TopologyRef {
                body: self.output.clone(),
                entity,
            },
            sources: s,
        });
        Ok(())
    }
}

/// Stitch exact selected patches already expressed in one body-local frame.
/// The routine does not label Boolean regions or infer a shared curve from
/// closeness. Inputs outside the proved planar affine class fail closed.
pub fn stitch_selected_shell(
    output: BodyId,
    placement: RigidPlacement,
    fragments: &[StitchFace],
    geometry_tol: f64,
) -> Result<StitchedShell, BrepV2Error> {
    key(&output.0)?;
    if !geometry_tol.is_finite() || geometry_tol <= 0. || geometry_tol > 1e-8 {
        return Err(BrepV2Error::InvalidParameter {
            field: "geometry_tol",
            reason: "expected positive finite tolerance at most 1e-8 m".into(),
        });
    }
    if !(4..=LIMIT).contains(&fragments.len()) {
        return Err(unsupported("closed fragment count outside bounded profile"));
    }
    let mut ordered = BTreeMap::new();
    let mut uses_count = 0usize;
    for f in fragments {
        key(&f.key)?;
        if ordered.insert(f.key.as_str(), f).is_some() {
            return Err(BrepV2Error::DuplicateId(TopologyId::Face(face_id(&f.key))));
        }
        if f.boundary.len() < 3 {
            return Err(topology(
                TopologyId::Face(face_id(&f.key)),
                "expected one simple directed boundary",
            ));
        }
        uses_count = uses_count
            .checked_add(f.boundary.len())
            .filter(|n| *n <= LIMIT)
            .ok_or_else(|| unsupported("fragment incidence exceeds bounded profile"))?;
    }
    let mut receipt = Receipt {
        output: output.clone(),
        lineage: Vec::new(),
    };
    let mut vertices = BTreeMap::new();
    let mut coordinates = BTreeMap::new();
    let mut edges = BTreeMap::<String, StoredEdge>::new();
    let mut faces = Vec::with_capacity(fragments.len());
    let mut loops = Vec::with_capacity(fragments.len());
    let mut coedges = Vec::with_capacity(uses_count);
    for f in ordered.values() {
        let id = face_id(&f.key);
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported(
                "curved or periodic face needs a separate complete lift certificate",
            ));
        };
        let lid = loop_id(&f.key);
        let first = f
            .boundary
            .iter()
            .enumerate()
            .min_by_key(|(_, u)| u.rail.key.as_str())
            .unwrap()
            .0;
        let mut seen = BTreeSet::new();
        let mut members = Vec::with_capacity(f.boundary.len());
        let mut first_start = None;
        let mut previous = None;
        for j in 0..f.boundary.len() {
            let u = &f.boundary[(first + j) % f.boundary.len()];
            let r = &u.rail;
            key(&r.key)?;
            if !seen.insert(r.key.as_str()) {
                return Err(topology(
                    TopologyId::Face(id.clone()),
                    "one edge repeats on a planar fragment",
                ));
            }
            let eid = edge_id(&r.key);
            let pa = register_vertex(&r.start, &mut vertices, &mut coordinates)?;
            let pb = register_vertex(&r.end, &mut vertices, &mut coordinates)?;
            let Curve3D::Line { start, end } = r.curve else {
                return Err(unsupported(
                    "nonlinear 3D rail requires a separate complete lift certificate",
                ));
            };
            if canonical_point(start)? != pa
                || canonical_point(end)? != pb
                || r.domain != UNIT
                || pa == pb
            {
                return Err(geometry(
                    TopologyId::Edge(eid.clone()),
                    "authored line and canonical endpoint/parameter contract disagree",
                ));
            }
            let PCurve2D::Line { start, end, domain } = u.pcurve else {
                return Err(unsupported(
                    "nonlinear trim requires its own complete lift certificate",
                ));
            };
            let start = start.map(normalized);
            let end = end.map(normalized);
            if domain != UNIT || !start.into_iter().chain(end).all(f64::is_finite) || start == end {
                return Err(geometry(
                    TopologyId::Face(id.clone()),
                    "invalid finite affine trim parameter contract",
                ));
            }
            let (a, b, p, q) = if u.orientation == Orientation::Forward {
                (&r.start.key, &r.end.key, pa, pb)
            } else {
                (&r.end.key, &r.start.key, pb, pa)
            };
            if previous.is_some_and(|x| x != (a.as_str(), start)) {
                return Err(topology(
                    TopologyId::Face(id.clone()),
                    "successive directed vertex or UV endpoints do not close exactly",
                ));
            }
            first_start.get_or_insert((a.as_str(), start));
            previous = Some((b.as_str(), end));
            for (uv, point) in [(start, p), (end, q)] {
                match lift(frame, uv, point) {
                    Some(true) => {}
                    Some(false) => {
                        return Err(geometry(
                            TopologyId::Face(id.clone()),
                            "affine trim does not exactly lift to the authored rail endpoint",
                        ));
                    }
                    None => {
                        return Err(unsupported(
                            "exact dyadic support proof exceeds arithmetic bounds",
                        ));
                    }
                }
            }
            let (ka, kb, cp, cq) = if r.start.key < r.end.key {
                (&r.start.key, &r.end.key, pa, pb)
            } else {
                (&r.end.key, &r.start.key, pb, pa)
            };
            let direction = if a == ka {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            let edge = edges.entry(r.key.clone()).or_insert(StoredEdge {
                a: ka.clone(),
                b: kb.clone(),
                pa: cp,
                pb: cq,
                uses: Vec::with_capacity(2),
                sources: Vec::new(),
            });
            if edge.a != *ka || edge.b != *kb || edge.pa != cp || edge.pb != cq {
                return Err(topology(
                    TopologyId::Edge(eid.clone()),
                    "shared rail key disagrees in exact canonical endpoints",
                ));
            }
            if edge.uses.len() >= 2 || edge.uses.first().is_some_and(|(_, o)| *o == direction) {
                return Err(topology(
                    TopologyId::Edge(eid.clone()),
                    "shared rail must have exactly two opposite uses",
                ));
            }
            merge_sources(&mut edge.sources, &r.sources)?;
            let cid = coedge_id(&f.key, &r.key);
            receipt.add(TopologyId::Coedge(cid.clone()), &u.sources)?;
            edge.uses.push((coedges.len(), direction));
            coedges.push(Coedge {
                id: cid.clone(),
                edge: eid,
                twin: None,
                orientation: direction,
                pcurve: PCurve2D::Line { start, end, domain },
            });
            members.push(cid);
        }
        if first_start != previous {
            return Err(topology(
                TopologyId::Face(id.clone()),
                "directed boundary leaves an exact vertex or UV gap",
            ));
        }
        receipt.add(TopologyId::Face(id.clone()), &f.sources)?;
        receipt.add(TopologyId::Loop(lid.clone()), &f.loop_sources)?;
        faces.push(Face {
            id,
            surface: f.surface.clone(),
            domain: f.domain,
            orientation: f.orientation,
            outer_loop: Some(lid.clone()),
            inner_loops: Vec::new(),
        });
        loops.push(Loop {
            id: lid,
            coedges: members,
        });
    }

    let mut edge_records = Vec::with_capacity(edges.len());
    for (k, s) in edges {
        let id = edge_id(&k);
        let &[(a, _), (b, _)] = s.uses.as_slice() else {
            return Err(topology(
                TopologyId::Edge(id),
                "open rail: no second exact owner",
            ));
        };
        coedges[a].twin = Some(coedges[b].id.clone());
        coedges[b].twin = Some(coedges[a].id.clone());
        receipt.add(TopologyId::Edge(id.clone()), &s.sources)?;
        edge_records.push(Edge {
            id,
            start: vertex_id(&s.a),
            end: vertex_id(&s.b),
            curve: Curve3D::Line {
                start: s.pa,
                end: s.pb,
            },
            domain: UNIT,
        });
    }
    let mut vertex_records = Vec::with_capacity(vertices.len());
    for (k, v) in vertices {
        let id = vertex_id(&k);
        receipt.add(TopologyId::Vertex(id.clone()), &v.sources)?;
        vertex_records.push(Vertex {
            id,
            position: v.point,
        });
    }
    let shell = Shell {
        id: ShellId("stitch-shell:0".into()),
        kind: ShellKind::Outer,
        faces: faces.iter().map(|f| f.id.clone()).collect(),
    };
    receipt.add(TopologyId::Shell(shell.id.clone()), &[])?;
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id: output,
        placement,
        shells: vec![shell],
        faces,
        loops,
        coedges,
        edges: edge_records,
        vertices: vertex_records,
    };
    validate::validate(&body, geometry_tol)?;
    receipt
        .lineage
        .sort_by(|a, b| source_order(&a.output, &b.output));
    Ok(StitchedShell {
        body,
        lineage: receipt.lineage,
    })
}

#[cfg(test)]
#[path = "stitch_tests.rs"]
mod tests;
