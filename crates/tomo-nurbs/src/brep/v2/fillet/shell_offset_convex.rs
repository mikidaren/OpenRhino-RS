//! Reconstruct a changed convex miter cell from its translated authored
//! supports. This is used when a valid convex cell loses/gains incidences,
//! such as an inward offset that removes a small chamfer. The unchanged
//! graph path remains the fast path for usual edits.
use super::*;

pub(super) fn rebuild(body: &BrepBodyV2, graph: &Graph, d: f64, t: f64) -> R<EditedBody> {
    // Only the convex source proof authorizes an intersection of every
    // material halfspace; doing so for concave material would erase it.
    certify(body, graph, t)?;
    let mut faces = body.faces.clone();
    faces.sort_by(|a, b| a.id.cmp(&b.id));
    let origin = body.vertices[0].position;
    let mut planes = Vec::new();
    for f in &mut faces {
        let mut p = frame(f, OFFSET)?;
        let n = normal(f, OFFSET)?;
        p.origin = p.origin + n * d;
        f.surface = Surface3D::Plane { frame: p };
        let h = (p.origin - origin).dot(n);
        if !h.is_finite() {
            return Err(unstable(OFFSET, "translated support is not representable"));
        }
        planes.push((n, h));
    }
    // Each true vertex of a full-dimensional bounded polyhedron is the
    // intersection of at least three linearly independent support planes.
    // Ownership is its complete set of incident supports, not nearest XYZ.
    let mut corners = BTreeMap::<BTreeSet<FaceId>, Vec3>::new();
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            for k in j + 1..planes.len() {
                let (a, u) = planes[i];
                let (b, v) = planes[j];
                let (c, w) = planes[k];
                let bc = b.cross(c);
                let ca = c.cross(a);
                let ab = a.cross(b);
                let det = a.dot(bc);
                if det.abs() <= 64. * f64::EPSILON {
                    continue;
                }
                let q = (bc * u + ca * v + ab * w) * (1. / det);
                let mut active = BTreeSet::new();
                let mut outside = false;
                for (index, &(n, h)) in planes.iter().enumerate() {
                    let r = q.dot(n) - h;
                    if !r.is_finite() || r > t {
                        outside = true;
                        break;
                    }
                    if r.abs() <= t {
                        active.insert(faces[index].id.clone());
                    }
                }
                if outside || ![i, j, k].iter().all(|&z| active.contains(&faces[z].id)) {
                    continue;
                }
                let q = origin + q;
                if let Some(prior) = corners.get(&active) {
                    if prior.distance(q) > t {
                        return Err(unstable(
                            OFFSET,
                            "translated incident supports do not meet at one vertex",
                        ));
                    }
                } else {
                    corners.insert(active, q);
                }
            }
        }
    }
    if corners.len() < 4 {
        return Err(unstable(
            OFFSET,
            "inward offset collapses the bounded material cell",
        ));
    }

    // A surviving face retains its actual original support ID. An old
    // vertex is retained only when its complete incident support-star is
    // identical; new corners/uses have independent names. No nearest point
    // or recycled primitive ordinal is treated as original topology.
    let mut result = body.clone();
    result.faces.clear();
    result.loops.clear();
    result.coedges.clear();
    result.edges.clear();
    result.vertices.clear();
    result.shells[0].faces.clear();
    let old_stars: BTreeMap<_, _> = graph.vertex_faces.iter().map(|(id, s)| (s, id)).collect();
    let mut prefix = String::from("offset-rebuild:");
    let used: BTreeSet<_> = body
        .vertices
        .iter()
        .map(|v| v.id.0.as_str())
        .chain(body.edges.iter().map(|e| e.id.0.as_str()))
        .chain(body.coedges.iter().map(|c| c.id.0.as_str()))
        .collect();
    while used.iter().any(|x| x.starts_with(&prefix)) {
        prefix.push(':');
    }
    let mut rings = Vec::new();
    for (index, f) in faces.iter().enumerate() {
        let fr = frame(f, OFFSET)?;
        let mut polygon = corners
            .iter()
            .filter(|(star, _)| star.contains(&f.id))
            .map(|(star, &position)| {
                let q = position - fr.origin;
                (star, position, [q.dot(fr.x_axis), q.dot(fr.y_axis)])
            })
            .collect::<Vec<_>>();
        if polygon.len() < 3 {
            continue;
        }
        let count = polygon.len() as f64;
        let center = polygon.iter().fold([0., 0.], |a, (_, _, p)| {
            [a[0] + p[0] / count, a[1] + p[1] / count]
        });
        let angle = |p: [f64; 2]| (p[1] - center[1]).atan2(p[0] - center[0]);
        polygon.sort_by(|a, b| angle(a.2).total_cmp(&angle(b.2)));
        let area2 = polygon
            .iter()
            .zip(polygon.iter().cycle().skip(1))
            .map(|(a, b)| {
                let a = [a.2[0] - center[0], a.2[1] - center[1]];
                let b = [b.2[0] - center[0], b.2[1] - center[1]];
                a[0] * b[1] - a[1] * b[0]
            })
            .sum::<f64>();
        if area2 <= t * t {
            continue;
        } // redundant support, not a boundary face.
        if f.orientation == Orientation::Reversed {
            polygon.reverse();
        }
        rings.push((index, polygon));
    }
    if rings.len() < 4 {
        return Err(unstable(
            OFFSET,
            "offset material has no closed three-dimensional boundary",
        ));
    }
    let surviving: BTreeSet<_> = rings.iter().map(|(i, _)| faces[*i].id.clone()).collect();
    // Drop redundant zero-area support labels when determining a final
    // physical vertex's actual incidence, but never weld distinct vertices.
    let mut vertices = BTreeMap::new();
    for (_, ring) in &rings {
        for (star, p, _) in ring {
            if vertices.contains_key(*star) {
                continue;
            }
            let actual: BTreeSet<_> = star.intersection(&surviving).cloned().collect();
            let id = old_stars
                .get(&actual)
                .map(|x| (*x).clone())
                .unwrap_or_else(|| VertexId(format!("{prefix}v{}", vertices.len())));
            if result.vertices.iter().any(|v| v.id == id) {
                return Err(unstable(
                    OFFSET,
                    "changed support incidence does not define distinct vertices",
                ));
            }
            result.vertices.push(Vertex {
                id: id.clone(),
                position: *p,
            });
            vertices.insert((*star).clone(), id);
        }
    }
    let key = |a: &VertexId, b: &VertexId| {
        if a < b {
            (a.clone(), b.clone())
        } else {
            (b.clone(), a.clone())
        }
    };
    let old_edges: BTreeMap<_, _> = body
        .edges
        .iter()
        .map(|e| (key(&e.start, &e.end), e))
        .collect();
    let mut edges = BTreeMap::<(VertexId, VertexId), usize>::new();
    let mut uses = BTreeMap::<EdgeId, Vec<usize>>::new();
    let unit = ParameterRange { min: 0., max: 1. };
    for (index, ring) in rings {
        let mut f = faces[index].clone();
        let lid = f.outer_loop.clone().unwrap();
        let mut boundary = Loop {
            id: lid,
            coedges: Vec::new(),
        };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let va = &vertices[a.0];
            let vb = &vertices[b.0];
            let pair = key(va, vb);
            let ei = if let Some(&i) = edges.get(&pair) {
                i
            } else {
                let (id, start, end) = if let Some(e) = old_edges.get(&pair) {
                    (e.id.clone(), e.start.clone(), e.end.clone())
                } else {
                    (
                        EdgeId(format!("{prefix}e{}", edges.len())),
                        va.clone(),
                        vb.clone(),
                    )
                };
                let (p, q) = if start == *va { (a.1, b.1) } else { (b.1, a.1) };
                let i = result.edges.len();
                result.edges.push(Edge {
                    id,
                    start,
                    end,
                    curve: Curve3D::Line { start: p, end: q },
                    domain: unit,
                });
                edges.insert(pair, i);
                i
            };
            let e = &result.edges[ei];
            let sense = if e.start == *va {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            let cid = CoedgeId(format!("{prefix}c{}", result.coedges.len()));
            boundary.coedges.push(cid.clone());
            uses.entry(e.id.clone())
                .or_default()
                .push(result.coedges.len());
            result.coedges.push(Coedge {
                id: cid,
                edge: e.id.clone(),
                twin: None,
                orientation: sense,
                pcurve: PCurve2D::Line {
                    start: a.2,
                    end: b.2,
                    domain: unit,
                },
            });
            for c in 0..2 {
                lo[c] = lo[c].min(a.2[c]);
                hi[c] = hi[c].max(a.2[c]);
            }
        }
        f.domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
        result.shells[0].faces.push(f.id.clone());
        result.loops.push(boundary);
        result.faces.push(f);
    }
    for pair in uses.values() {
        let [a, b] = pair.as_slice() else {
            return Err(unstable(OFFSET, "offset boundary has an unpaired edge"));
        };
        result.coedges[*a].twin = Some(result.coedges[*b].id.clone());
        result.coedges[*b].twin = Some(result.coedges[*a].id.clone());
    }
    // Full manifold, line lift, orientation, intersection and volume
    // validation of the actual B-Rep, not just the halfspace candidate set.
    crate::brep::v2::validate::validate(&result, t)?;
    let old = same_ids(body)
        .preserved
        .into_iter()
        .map(|r| r.to.entity)
        .collect::<BTreeSet<_>>();
    let new = same_ids(&result)
        .preserved
        .into_iter()
        .map(|r| r.to.entity)
        .collect::<BTreeSet<_>>();
    let qualify = |id: &TopologyId| TopologyRef {
        body: body.id.clone(),
        entity: id.clone(),
    };
    let evolution = TopologyEvolution {
        preserved: old
            .intersection(&new)
            .map(|id| PreservedTopology {
                from: qualify(id),
                to: qualify(id),
            })
            .collect(),
        deleted: old.difference(&new).map(qualify).collect(),
        created: new.difference(&old).map(qualify).collect(),
        ..Default::default()
    };
    Ok(EditedBody {
        body: result,
        evolution,
    })
}

/// Prove an eroding convex cavity has no point satisfying two shifted
/// supports. The remaining cavity is a subset of its original convex hull,
/// so the extrema of the sum of two signed distances lie at its vertices.
/// Reserve outward-rounded arithmetic and tolerance; no centroid or sampled
/// mesh estimates may authorize deleting a shell.
pub(super) fn retire_collapsed_voids(
    body: &BrepBodyV2,
    graph: &Graph,
    d: f64,
    t: f64,
) -> R<Option<BrepBodyV2>> {
    let mut discard = BTreeSet::new();
    let mut retired_faces = BTreeSet::new();
    for shell in body.shells.iter().filter(|s| s.kind == ShellKind::Void) {
        let ids: BTreeSet<_> = shell.faces.iter().cloned().collect();
        let vertices = body
            .vertices
            .iter()
            .filter(|v| graph.vertex_faces[&v.id].iter().any(|id| ids.contains(id)))
            .collect::<Vec<_>>();
        let faces = body
            .faces
            .iter()
            .filter(|f| ids.contains(&f.id))
            .collect::<Vec<_>>();
        if faces
            .iter()
            .any(|f| f.outer_loop.is_none() || !f.inner_loops.is_empty())
        {
            continue;
        }
        let mut supports = Vec::new();
        let mut proven_convex = true;
        for f in faces {
            let o = frame(f, OFFSET)?.origin;
            let n = normal(f, OFFSET)?;
            if vertices.iter().any(|v| {
                let hi = upper(o, -n, v.position);
                if graph.vertex_faces[&v.id].contains(&f.id) {
                    hi > t
                } else {
                    hi >= -t
                }
            }) {
                proven_convex = false;
                break;
            }
            supports.push((o, n));
        }
        if !proven_convex {
            continue;
        }
        'pair: for (i, &(a, n)) in supports.iter().enumerate() {
            for &(b, m) in &supports[i + 1..] {
                let max = vertices
                    .iter()
                    .map(|v| (upper(a, n, v.position) + upper(b, m, v.position)).next_up())
                    .fold(f64::NEG_INFINITY, f64::max);
                if max.is_finite() && max < (2. * d - t).next_down() {
                    discard.insert(shell.id.clone());
                    retired_faces.extend(ids);
                    break 'pair;
                }
            }
        }
    }
    if discard.is_empty() {
        return Ok(None);
    }
    let loops: BTreeSet<_> = body
        .faces
        .iter()
        .filter(|f| retired_faces.contains(&f.id))
        .flat_map(|f| f.outer_loop.iter().chain(&f.inner_loops))
        .cloned()
        .collect();
    let coedges: BTreeSet<_> = body
        .loops
        .iter()
        .filter(|l| loops.contains(&l.id))
        .flat_map(|l| l.coedges.iter())
        .cloned()
        .collect();
    let edges: BTreeSet<_> = body
        .coedges
        .iter()
        .filter(|c| coedges.contains(&c.id))
        .map(|c| c.edge.clone())
        .collect();
    let vertices: BTreeSet<_> = body
        .edges
        .iter()
        .filter(|e| edges.contains(&e.id))
        .flat_map(|e| [e.start.clone(), e.end.clone()])
        .collect();
    let mut base = body.clone();
    base.shells.retain(|s| !discard.contains(&s.id));
    base.faces.retain(|f| !retired_faces.contains(&f.id));
    base.loops.retain(|l| !loops.contains(&l.id));
    base.coedges.retain(|c| !coedges.contains(&c.id));
    base.edges.retain(|e| !edges.contains(&e.id));
    base.vertices.retain(|v| !vertices.contains(&v.id));
    crate::brep::v2::validate::validate(&base, t)?;
    Ok(Some(base))
}
