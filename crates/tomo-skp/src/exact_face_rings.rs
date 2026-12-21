//! Certificates for authored, straight-edged, planar SKP faces. Loop zero is the
//! source outer loop; holes must already be oppositely wound, strictly inside,
//! and mutually disjoint. No sorting, healing, winding reversal or mesh fallback.
//! This is a face-local proof, not a shell certificate or an occurrence transform.
use crate::{SkpDirectedEdge, SkpExactDefinition, SkpSourceId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Bounds the quadratic segment checks before allocating any geometry.
pub const MAX_SKP_FACE_COEDGES: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkpCertifiedRing {
    pub source_loop: usize,
    /// Source start vertex of each directed coedge; no extra closing vertex.
    pub vertices: Vec<SkpSourceId>,
    pub coedges: Vec<SkpDirectedEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkpCertifiedFaceRings {
    pub face_id: SkpSourceId,
    pub outer: SkpCertifiedRing,
    pub holes: Vec<SkpCertifiedRing>,
    /// Twice the signed area vector of the outer loop in squared lattice units.
    pub normal: [i128; 3],
    /// Dominant axis omitted in orientation/containment predicates.
    pub drop_axis: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkpFaceRingIssue {
    MissingFace,
    MissingOuter,
    CoedgeBudget,
    TooFewCoedges,
    MissingEdge,
    NonlinearEdge,
    MissingVertex,
    OffLattice,
    BrokenCycle,
    RepeatedEdge,
    RepeatedPoint,
    ZeroArea,
    NonCoplanar,
    SelfIntersection,
    BoundariesMeet,
    HoleOutside,
    NestedHoles,
    HoleWinding,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("SKP face {face_id} loop {source_loop:?} edge {edge_id:?}: {issue:?}")]
pub struct SkpFaceRingError {
    pub face_id: SkpSourceId,
    pub source_loop: Option<usize>,
    pub edge_id: Option<SkpSourceId>,
    pub vertex_id: Option<SkpSourceId>,
    pub other_loop: Option<usize>,
    pub other_edge: Option<SkpSourceId>,
    pub issue: SkpFaceRingIssue,
}

type P3 = [i128; 3];
type P2 = [i128; 2];

fn lattice(p: [f64; 3]) -> Option<P3> {
    // Same exact, bounded dyadic chart used by the convex source certificate.
    // A difference is <= 2^25; a cross component <= 2^51. Even the
    // accumulated outer area dotted with a 3D difference fits safely in i128.
    let q = p.map(|n| n * 4096.);
    q.iter()
        .all(|n| n.is_finite() && n.abs() <= (1 << 24) as f64 && n.fract() == 0.)
        .then(|| q.map(|n| n as i128))
}

fn project(p: P3, drop: usize) -> P2 {
    [p[(drop + 1) % 3], p[(drop + 2) % 3]]
}
fn orient(a: P2, b: P2, c: P2) -> i128 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn in_box(a: P2, b: P2, p: P2) -> bool {
    (0..2).all(|i| (a[i].min(b[i])..=a[i].max(b[i])).contains(&p[i]))
}
fn meet(a: P2, b: P2, c: P2, d: P2) -> bool {
    let (u, v, w, x) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    (u == 0 && in_box(a, b, c))
        || (v == 0 && in_box(a, b, d))
        || (w == 0 && in_box(c, d, a))
        || (x == 0 && in_box(c, d, b))
        || (u.signum() * v.signum() == -1 && w.signum() * x.signum() == -1)
}
fn area(points: &[P3], axis: usize) -> i128 {
    (0..points.len())
        .map(|i| {
            orient(
                [0; 2],
                project(points[i], axis),
                project(points[(i + 1) % points.len()], axis),
            )
        })
        .sum()
}
/// Boundary intersections have already been excluded. Half-open crossings
/// count a vertex at ray height exactly once, without division or epsilon.
fn inside(points: &[P2], p: P2) -> bool {
    let mut inside = false;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && (orient(a, b, p) > 0) == (b[1] > a[1]) {
            inside = !inside;
        }
    }
    inside
}

pub fn certify_skp_face_rings(
    def: &SkpExactDefinition,
    face_id: SkpSourceId,
) -> Result<SkpCertifiedFaceRings, SkpFaceRingError> {
    use SkpFaceRingIssue::*;
    let err = |issue, source_loop, edge_id| SkpFaceRingError {
        face_id,
        source_loop,
        edge_id,
        vertex_id: None,
        other_loop: None,
        other_edge: None,
        issue,
    };
    let face = def
        .faces
        .get(&face_id)
        .ok_or_else(|| err(MissingFace, None, None))?;
    if face.loops.is_empty() {
        return Err(err(MissingOuter, None, None));
    }
    if face.loops.len() > MAX_SKP_FACE_COEDGES / 3
        || !face
            .loops
            .iter()
            .try_fold(0usize, |n, r| n.checked_add(r.len()))
            .is_some_and(|n| n <= MAX_SKP_FACE_COEDGES)
    {
        return Err(err(CoedgeBudget, None, None));
    }
    let mut rings = Vec::new();
    let mut coords = Vec::new();
    for (ri, coedges) in face.loops.iter().enumerate() {
        if coedges.len() < 3 {
            return Err(err(TooFewCoedges, Some(ri), None));
        }
        let mut vertices = Vec::new();
        let mut points = Vec::new();
        let mut used = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut previous_end = None;
        for c in coedges {
            let loc = |kind| err(kind, Some(ri), Some(c.edge));
            let e = def.edges.get(&c.edge).ok_or_else(|| loc(MissingEdge))?;
            if e.curve_id.is_some() {
                return Err(loc(NonlinearEdge));
            }
            if !used.insert(c.edge) {
                return Err(loc(RepeatedEdge));
            }
            let [a, b] = if c.forward {
                e.vertices
            } else {
                [e.vertices[1], e.vertices[0]]
            };
            if previous_end.is_some_and(|id| id != a) {
                return Err(loc(BrokenCycle));
            }
            previous_end = Some(b);
            let vertex_err = |issue| SkpFaceRingError {
                vertex_id: Some(a),
                ..loc(issue)
            };
            let p = def
                .vertices_in
                .get(&a)
                .ok_or_else(|| vertex_err(MissingVertex))?;
            let p = lattice(*p).ok_or_else(|| vertex_err(OffLattice))?;
            if !seen.insert(p) {
                return Err(vertex_err(RepeatedPoint));
            }
            vertices.push(a);
            points.push(p);
        }
        if previous_end != vertices.first().copied() {
            return Err(err(BrokenCycle, Some(ri), coedges.last().map(|c| c.edge)));
        }
        rings.push(SkpCertifiedRing {
            source_loop: ri,
            vertices,
            coedges: coedges.clone(),
        });
        coords.push(points);
    }
    let normal: P3 = std::array::from_fn(|k| area(&coords[0], k));
    if normal == [0; 3] {
        return Err(err(ZeroArea, Some(0), None));
    }
    let mut axis = 0;
    for k in 1..3 {
        if normal[k].abs() > normal[axis].abs() {
            axis = k;
        }
    }
    let origin = coords[0][0];
    let mut projected = Vec::new();
    for (ri, points) in coords.iter().enumerate() {
        for (vi, p) in points.iter().enumerate() {
            if (0..3).map(|k| normal[k] * (p[k] - origin[k])).sum::<i128>() != 0 {
                return Err(SkpFaceRingError {
                    vertex_id: Some(rings[ri].vertices[vi]),
                    ..err(NonCoplanar, Some(ri), Some(rings[ri].coedges[vi].edge))
                });
            }
        }
        if area(points, axis) == 0 {
            return Err(err(ZeroArea, Some(ri), None));
        }
        projected.push(points.iter().map(|&p| project(p, axis)).collect::<Vec<_>>());
    }
    for (r, a) in projected.iter().enumerate() {
        for i in 0..a.len() {
            let j = (i + 1) % a.len();
            for (s, b) in projected.iter().enumerate().skip(r) {
                for k in (if s == r { i + 1 } else { 0 })..b.len() {
                    let l = (k + 1) % b.len();
                    // Adjacent coedges must share only the authored endpoint:
                    // collinear continuation is valid; retracing is not.
                    let crossed = if r == s && j == k {
                        orient(a[i], a[j], b[l]) == 0
                            && (in_box(a[i], a[j], b[l]) || in_box(a[j], b[l], a[i]))
                    } else if r == s && l == i {
                        orient(b[k], b[l], a[j]) == 0
                            && (in_box(b[k], b[l], a[j]) || in_box(b[l], a[j], b[k]))
                    } else {
                        meet(a[i], a[j], b[k], b[l])
                    };
                    if crossed {
                        return Err(SkpFaceRingError {
                            other_loop: Some(s),
                            other_edge: Some(rings[s].coedges[k].edge),
                            ..err(
                                if r == s {
                                    SelfIntersection
                                } else {
                                    BoundariesMeet
                                },
                                Some(r),
                                Some(rings[r].coedges[i].edge),
                            )
                        });
                    }
                }
            }
        }
    }
    for r in 1..projected.len() {
        if !inside(&projected[0], projected[r][0]) {
            return Err(err(HoleOutside, Some(r), None));
        }
        if area(&coords[r], axis).signum() == normal[axis].signum() {
            return Err(err(HoleWinding, Some(r), None));
        }
        for s in 1..r {
            if inside(&projected[r], projected[s][0]) || inside(&projected[s], projected[r][0]) {
                return Err(SkpFaceRingError {
                    other_loop: Some(s),
                    ..err(NestedHoles, Some(r), None)
                });
            }
        }
    }
    let mut rings = rings.into_iter();
    let outer = rings.next().ok_or_else(|| err(MissingOuter, None, None))?;
    Ok(SkpCertifiedFaceRings {
        face_id,
        outer,
        holes: rings.collect(),
        normal,
        drop_axis: axis,
    })
}

#[cfg(test)]
#[path = "exact_face_rings_tests.rs"]
mod tests;
