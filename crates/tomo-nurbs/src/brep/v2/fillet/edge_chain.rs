//! Native rolling blends on ordered, owned B-Rep edges. A straight convex
//! run uses one roll on its planar supports; a complete planar rim uses the
//! same exact mitered rolls as the multi-edge feature.
use super::{
    edge_chamfer::lineage,
    edge_fillet::{fillet_edge, fillet_edges},
};
use crate::brep::v2::{edit::EditedBody, *};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

#[path = "edge_chain_seam.rs"]
mod seam;

const OP: &str = "fillet_edge_chain";
pub(in crate::brep::v2) const MAX_CHAIN_EDGES: usize = 4096;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type ResultV2<T> = Result<T, BrepV2Error>;

fn unsupported(reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn degeneracy(reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}
fn checked_span(delta: Vec3, axis: Vec3, tolerance: f64) -> ResultV2<()> {
    let length = delta.dot(axis);
    if !length.is_finite() || length <= tolerance {
        return Err(degeneracy(
            "chain reverses direction or has a sub-tolerance span",
        ));
    }
    if delta != axis * length {
        return Err(unsupported("edge direction changes at the tangent station; a turning corner transition is required"));
    }
    Ok(())
}

/// Same-axis, forward common rolling-chart join. A directional corner must
/// instead own a separately certified transition surface and two trims.
pub(super) fn certify_tangent_station(
    previous: Vec3,
    station: Vec3,
    next: Vec3,
    axis: Vec3,
    tolerance: f64,
) -> ResultV2<()> {
    checked_span(station - previous, axis, tolerance)?;
    checked_span(next - station, axis, tolerance)
}

struct Supports {
    plane: Plane,
    outward: Vec3,
    loop_id: LoopId,
}

struct TrimSplice {
    loop_id: LoopId,
    kept: CoedgeId,
    anchor: usize,
    orientation: Orientation,
    pcurve: PCurve2D,
}

struct JoinedRail {
    rail: Edge,
    retired_vertices: BTreeSet<VertexId>,
    splices: [TrimSplice; 2],
    canonical_order: bool,
}

/// Owned straight-rail evidence for a feature which preserves individual
/// station patches rather than publishing the joined master.
pub(super) struct OwnedStraightRun {
    pub rail: Edge,
    pub order: Vec<EdgeId>,
    pub stations: BTreeSet<VertexId>,
    pub owner_loops: [LoopId; 2],
}

pub(super) fn certify_unordered_straight_run(
    body: &BrepBodyV2,
    selected: &BTreeSet<EdgeId>,
    tolerance: f64,
) -> ResultV2<OwnedStraightRun> {
    let mut uses = BTreeMap::<&VertexId, Vec<&Edge>>::new();
    for e in body.edges.iter().filter(|e| selected.contains(&e.id)) {
        uses.entry(&e.start).or_default().push(e);
        uses.entry(&e.end).or_default().push(e);
    }
    let mut current = *uses.iter().find(|(_, e)| e.len() == 1)
        .ok_or_else(|| unsupported("selected rails have no open endpoint"))?.0;
    let mut visited = BTreeSet::new();
    let mut order = Vec::with_capacity(selected.len());
    while let Some(e) = uses[current].iter().find(|e| !visited.contains(&e.id)) {
        visited.insert(e.id.clone());
        order.push(e.id.clone());
        current = other_endpoint(e, current).ok_or_else(|| degeneracy("collapsed rail"))?;
    }
    if order.len() != selected.len() {
        return Err(unsupported("selected rails are not one connected open run"));
    }
    let JoinedRail { rail, retired_vertices, splices, .. } =
        certify_join(body, &order, tolerance)?;
    Ok(OwnedStraightRun {
        rail,
        order,
        stations: retired_vertices,
        owner_loops: splices.map(|s| s.loop_id),
    })
}

fn planar_support(b: &BrepBodyV2, lid: &LoopId) -> ResultV2<Supports> {
    let f = b
        .faces
        .iter()
        .find(|f| f.outer_loop.as_ref() == Some(lid))
        .ok_or_else(|| unsupported("selected chain must belong to outer face trims"))?;
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported(
            "selected chain requires two perpendicular planar supports",
        ));
    };
    let outward = if f.orientation == Orientation::Forward {
        frame.normal
    } else {
        -frame.normal
    };
    if outward.dot(outward) != 1. {
        return Err(unsupported("support normal has no exact unit chart"));
    }
    Ok(Supports {
        plane: frame,
        outward,
        loop_id: lid.clone(),
    })
}

fn other_endpoint<'a>(e: &'a Edge, from: &VertexId) -> Option<&'a VertexId> {
    if e.start == *from && e.end != *from {
        Some(&e.end)
    } else if e.end == *from && e.start != *from {
        Some(&e.start)
    } else {
        None
    }
}

fn trim_splice(
    ring: &Loop,
    plane: Plane,
    rows: &BTreeMap<&CoedgeId, &Coedge>,
    members: &BTreeMap<&EdgeId, &Edge>,
    vertices: &BTreeMap<&VertexId, Vec3>,
    authored_order: &[EdgeId],
    rail: &Edge,
    tolerance: f64,
) -> ResultV2<TrimSplice> {
    let uses: Vec<_> = ring.coedges.iter().map(|id| rows[id]).collect();
    let len = uses.len();
    if len <= members.len() {
        return Err(degeneracy("chain would replace a whole closing trim"));
    }
    let anchors: Vec<_> = (0..len)
        .filter(|&i| {
            members.contains_key(&uses[i].edge)
                && !members.contains_key(&uses[(i + len - 1) % len].edge)
        })
        .collect();
    let [anchor] = anchors.as_slice() else {
        return Err(unsupported(
            "chain is not a single consecutive directed run on both support trims",
        ));
    };
    let run = (0..members.len())
        .map(|i| uses[(*anchor + i) % len])
        .collect::<Vec<_>>();
    let order = run.iter().map(|c| &c.edge);
    if !order.clone().eq(authored_order) && !order.eq(authored_order.iter().rev()) {
        return Err(unsupported(
            "support trim order disagrees with the requested ordered chain",
        ));
    }
    let ends = |c: &Coedge| {
        let e = members[&c.edge];
        if c.orientation == Orientation::Forward {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        }
    };
    let from = ends(run[0]).0;
    let to = ends(run[run.len() - 1]).1;
    let orientation = if from == &rail.start && to == &rail.end {
        Orientation::Forward
    } else if from == &rail.end && to == &rail.start {
        Orientation::Reversed
    } else {
        return Err(unsupported(
            "directed trim has a different endpoint pair from the rolling chart",
        ));
    };
    let mut start_uv = [0.; 2];
    let mut end_uv = [0.; 2];
    for (i, c) in run.iter().enumerate() {
        let (a, z) = ends(c);
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return Err(unsupported("support trim must be an affine line"));
        };
        // In a planar chart the lifted trace is affine, so verifying both
        // directed endpoints bounds the whole segment. Use the actual
        // authored endpoints; a UV reprojection need not be bit-identical.
        if domain != UNIT
            || !(plane.point_at(start[0], start[1]).distance(vertices[a]) <= tolerance)
            || !(plane.point_at(end[0], end[1]).distance(vertices[z]) <= tolerance)
        {
            return Err(unsupported(
                "support trim does not preserve the full directed line trace",
            ));
        }
        if i == 0 {
            start_uv = start;
        }
        end_uv = end;
    }
    let retained = run
        .iter()
        .find(|c| c.edge == rail.id)
        .ok_or_else(|| unsupported("selected trim does not own the canonical master"))?;
    Ok(TrimSplice {
        loop_id: ring.id.clone(),
        kept: retained.id.clone(),
        anchor: *anchor,
        orientation,
        pcurve: PCurve2D::Line {
            start: start_uv,
            end: end_uv,
            domain: UNIT,
        },
    })
}

fn certify_join(b: &BrepBodyV2, order: &[EdgeId], tolerance: f64) -> ResultV2<JoinedRail> {
    let distinct: BTreeSet<_> = order.iter().collect();
    if distinct.len() != order.len() {
        return Err(degeneracy("an ordered chain cannot repeat an edge"));
    }
    let edge_rows: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let vertices: BTreeMap<_, _> = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let members: BTreeMap<_, _> = distinct
        .into_iter()
        .map(|id| {
            let e = edge_rows
                .get(id)
                .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(id.clone())))?;
            if e.curve
                != (Curve3D::Line {
                    start: vertices[&e.start],
                    end: vertices[&e.end],
                })
                || e.domain != UNIT
            {
                return Err(unsupported(
                    "chain edges must carry their full authored analytic line masters",
                ));
            }
            Ok((id, *e))
        })
        .collect::<ResultV2<_>>()?;
    let a = members[&order[0]];
    let b1 = members[&order[1]];
    let shared = [&a.start, &a.end]
        .into_iter()
        .filter(|v| other_endpoint(b1, v).is_some())
        .collect::<Vec<_>>();
    let [station] = shared.as_slice() else {
        return Err(unsupported(
            "ordered edges must share exactly one persistent endpoint",
        ));
    };
    let Some(first) = other_endpoint(a, station) else {
        return Err(degeneracy("collapsed first edge"));
    };
    let mut path = vec![first];
    for id in order {
        let current = path[path.len() - 1];
        path.push(
            other_endpoint(members[id], current)
                .ok_or_else(|| unsupported("ordered edges break at a persistent endpoint"))?,
        );
    }
    if path.iter().copied().collect::<BTreeSet<_>>().len() != path.len() {
        return Err(degeneracy("chain returns to a previously used vertex"));
    }
    let stations: BTreeSet<_> = path[1..path.len() - 1].iter().copied().collect();
    // An extra authored edge at a station would make it a true junction.
    let mut degrees = BTreeMap::<&VertexId, usize>::new();
    for e in &b.edges {
        for id in [&e.start, &e.end] {
            *degrees.entry(id).or_default() += 1;
        }
    }
    if stations.iter().any(|id| degrees[id] != 2) {
        return Err(unsupported(
            "chain has a branch or a corner star at an interior station",
        ));
    }
    let end_stars = [path[0], path[path.len() - 1]];
    if end_stars.iter().any(|id| degrees[id] != 3) {
        return Err(unsupported(
            "partial tangent runs and non-three-face endpoint stars cannot be rounded",
        ));
    }

    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut loops = BTreeMap::<&LoopId, (&Loop, usize)>::new();
    for l in &b.loops {
        let n = l
            .coedges
            .iter()
            .filter(|cid| members.contains_key(&coedges[*cid].edge))
            .count();
        if n != 0 {
            loops.insert(&l.id, (l, n));
        }
    }
    if loops.len() != 2 {
        return Err(unsupported(
            "each span must have the same two owning support trims",
        ));
    }
    let (a_loop, (l1, n1)) = loops
        .pop_first()
        .ok_or_else(|| unsupported("missing first support trim"))?;
    let (b_loop, (l2, n2)) = loops
        .pop_first()
        .ok_or_else(|| unsupported("missing second support trim"))?;
    if n1 != members.len() || n2 != members.len() {
        return Err(unsupported("chain changes its owning support trim pair"));
    }
    let [sa, sb] = [planar_support(b, a_loop)?, planar_support(b, b_loop)?];
    if sa.loop_id == sb.loop_id || sa.outward.dot(sb.outward) != 0. {
        return Err(unsupported(
            "the same two orthogonal oriented support planes must bound the chain",
        ));
    }
    let axis = sa.outward.cross(sb.outward);
    if axis.dot(axis) != 1. {
        return Err(unsupported(
            "normal cross product has no exact unit rolling axis",
        ));
    }
    let p = vertices[path[0]];
    let z = vertices[path[path.len() - 1]];
    let axis = if (z - p).dot(axis) > 0. { axis } else { -axis };
    checked_span(z - p, axis, tolerance)?;
    for w in path.windows(3) {
        certify_tangent_station(
            vertices[w[0]],
            vertices[w[1]],
            vertices[w[2]],
            axis,
            tolerance,
        )?;
    }

    // Reversing the caller's list retains the same master and direction. No
    // orientation or persistent name is chosen by the representation's order.
    let representative = members
        .values()
        .next()
        .ok_or_else(|| unsupported("no canonical rail to join"))?;
    let canonical_order =
        (vertices[&representative.end] - vertices[&representative.start]).dot(axis) > 0.;
    let (start, end) = if canonical_order {
        (path[0], path[path.len() - 1])
    } else {
        (path[path.len() - 1], path[0])
    };
    let rail = Edge {
        id: representative.id.clone(),
        start: start.clone(),
        end: end.clone(),
        curve: Curve3D::Line {
            start: vertices[start],
            end: vertices[end],
        },
        domain: UNIT,
    };
    let splices = [
        trim_splice(
            l1, sa.plane, &coedges, &members, &vertices, order, &rail, tolerance,
        )?,
        trim_splice(
            l2, sb.plane, &coedges, &members, &vertices, order, &rail, tolerance,
        )?,
    ];
    let c0 = coedges[&splices[0].kept];
    let c1 = coedges[&splices[1].kept];
    if c0.twin.as_ref() != Some(&c1.id)
        || c1.twin.as_ref() != Some(&c0.id)
        || splices[0].orientation == splices[1].orientation
    {
        return Err(unsupported(
            "splice must preserve opposed manifold coedge twins",
        ));
    }
    Ok(JoinedRail {
        rail,
        retired_vertices: stations.into_iter().cloned().collect(),
        splices,
        canonical_order,
    })
}

fn is_ordered_rim(body: &BrepBodyV2, edges: &[EdgeId]) -> bool {
    if edges.len() < 3 {
        return false;
    }
    let uses: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, &c.edge)).collect();
    body.faces.iter().any(|face| {
        if !matches!(face.surface, Surface3D::Plane { .. }) || !face.inner_loops.is_empty() {
            return false;
        }
        let Some(ring) = body
            .loops
            .iter()
            .find(|l| face.outer_loop.as_ref() == Some(&l.id))
        else {
            return false;
        };
        let n = ring.coedges.len();
        n == edges.len()
            && ring
                .coedges
                .iter()
                .position(|id| uses[id] == &edges[0])
                .is_some_and(|first| {
                    [1, n - 1].into_iter().any(|step| {
                        edges
                            .iter()
                            .enumerate()
                            .all(|(i, edge)| uses[&ring.coedges[(first + i * step) % n]] == edge)
                    })
                })
    })
}

fn fillet_ordered_rim(
    body: &BrepBodyV2,
    edges: &[EdgeId],
    radius: f64,
    new_face: FaceId,
    tolerance: f64,
) -> ResultV2<EditedBody> {
    // A cyclic change of start or direction must not change which source
    // rails get which persistent face IDs or change any other generated ID.
    let mut rails = edges.to_vec();
    rails.sort_unstable();
    let mut used: BTreeSet<_> = body.faces.iter().map(|f| f.id.clone()).collect();
    used.insert(new_face.clone());
    let mut slot = 1;
    let mut members = Vec::with_capacity(rails.len());
    for (i, id) in rails.into_iter().enumerate() {
        let face = if i == 0 {
            new_face.clone()
        } else {
            loop {
                let candidate = FaceId(format!("{}/rim-face/{slot}", new_face.0));
                slot += 1;
                if used.insert(candidate.clone()) {
                    break candidate;
                }
            }
        };
        members.push((id, radius, face));
    }
    fillet_edges(body, &members, tolerance)
}

/// Roll an ordered chain; either direction is equivalent. Straight tangent
/// spans share one roll after removing artificial stations. A full cap rim
/// uses a separate exact rolling face per original rail, with shared miters.
pub fn fillet_edge_chain(
    body: &BrepBodyV2,
    edges: &[EdgeId],
    radius: f64,
    new_face: FaceId,
    tolerance: f64,
) -> ResultV2<EditedBody> {
    if !(2..=MAX_CHAIN_EDGES).contains(&edges.len()) {
        return Err(BrepV2Error::InvalidParameter {
            field: "edges",
            reason: format!(
                "expected 2 to {MAX_CHAIN_EDGES} ordered edge IDs; use fillet_edge for one"
            ),
        });
    }
    if !tolerance.is_finite() || tolerance <= 0. || !radius.is_finite() || radius <= tolerance {
        return Err(BrepV2Error::InvalidParameter {
            field: "radius/tolerance",
            reason: "expected positive finite tolerance and a larger finite radius".into(),
        });
    }
    validate::validate(body, tolerance)?;
    if !matches!(body.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer) {
        return Err(unsupported("requires one manifold closed outer shell"));
    }
    if super::spherical_star::picked_star(body, edges) {
        return super::spherical_star::roll(body, edges, radius, new_face, tolerance);
    }
    if seam::picked_mixed(body, edges) {
        return seam::roll(body, edges, radius, new_face, tolerance);
    }
    if is_ordered_rim(body, edges) {
        return fillet_ordered_rim(body, edges, radius, new_face, tolerance);
    }
    let joined = certify_join(body, edges, tolerance)?;
    let members: BTreeSet<_> = edges.iter().collect();
    let removed_uses: BTreeSet<_> = body
        .coedges
        .iter()
        .filter(|c| members.contains(&c.edge) && joined.splices.iter().all(|s| s.kept != c.id))
        .map(|c| c.id.clone())
        .collect();
    let selected_uses: BTreeSet<_> = body
        .coedges
        .iter()
        .filter(|c| members.contains(&c.edge))
        .map(|c| &c.id)
        .collect();
    let mut view = body.clone();
    view.edges
        .retain(|e| !members.contains(&e.id) || e.id == joined.rail.id);
    if let Some(rail) = view.edges.iter_mut().find(|e| e.id == joined.rail.id) {
        *rail = joined.rail.clone();
    } else {
        return Err(unsupported("canonical rolling rail is no longer live"));
    }
    view.vertices
        .retain(|v| !joined.retired_vertices.contains(&v.id));
    view.coedges.retain(|c| !removed_uses.contains(&c.id));
    for splice in joined.splices {
        let coedge = view
            .coedges
            .iter_mut()
            .find(|c| c.id == splice.kept)
            .ok_or_else(|| unsupported("the canonical owner use could not be spliced"))?;
        coedge.orientation = splice.orientation;
        coedge.pcurve = splice.pcurve;
        let ring = view
            .loops
            .iter_mut()
            .find(|l| l.id == splice.loop_id)
            .ok_or_else(|| unsupported("the canonical owner loop could not be spliced"))?;
        ring.coedges = ring
            .coedges
            .iter()
            .enumerate()
            .filter_map(|(i, cid)| {
                if i == splice.anchor {
                    Some(splice.kept.clone())
                } else if selected_uses.contains(cid) {
                    None
                } else {
                    Some(cid.clone())
                }
            })
            .collect();
    }

    // One radius solve against the common original supports and two terminal
    // end stars, not one solve per input edge. No half-fillets are constructed.
    let mut rounded = fillet_edge(&view, &joined.rail.id, radius, new_face.clone(), tolerance)?;
    let after = &rounded.body;
    if after.edges.iter().any(|e| members.contains(&e.id))
        || after
            .vertices
            .iter()
            .any(|v| joined.retired_vertices.contains(&v.id))
        || after.coedges.iter().any(|c| selected_uses.contains(&c.id))
    {
        return Err(degeneracy(
            "analytic output would reuse a retired chain topology identifier",
        ));
    }

    let face = after
        .faces
        .iter()
        .find(|f| f.id == new_face)
        .ok_or_else(|| unsupported("rolling operation did not retain its single common face"))?;
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { radius: r, .. },
        displacement,
    } = face.surface
    else {
        return Err(unsupported(
            "chain did not produce an actual rolling cylinder",
        ));
    };
    if r != radius
        || !matches!(joined.rail.curve, Curve3D::Line{start,end} if displacement == end - start)
    {
        return Err(unsupported(
            "analytic cylinder does not cover the full directed spine",
        ));
    }
    let ring = face
        .outer_loop
        .as_ref()
        .and_then(|id| after.loops.iter().find(|l| &l.id == id))
        .ok_or_else(|| unsupported("rolling-cylinder trim is not closed"))?;
    let new_refs = |kind| TopologyRef {
        body: body.id.clone(),
        entity: kind,
    };
    let mut generators = BTreeSet::new();
    for cid in &ring.coedges {
        let control = after
            .coedges
            .iter()
            .find(|c| &c.id == cid)
            .ok_or_else(|| unsupported("rolling-cylinder trim use could not be found"))?;
        let edge = after
            .edges
            .iter()
            .find(|e| e.id == control.edge)
            .ok_or_else(|| unsupported("rolling-cylinder trim edge could not be found"))?;
        if matches!(edge.curve, Curve3D::Line{start,end} if end-start == displacement || start-end == displacement)
        {
            generators.insert(edge.id.clone());
        }
    }
    if generators.len() != 2 {
        return Err(unsupported(
            "rolling cylinder must have two continuous tangent generators",
        ));
    }
    let descendant =
        new_refs(TopologyId::Edge(generators.pop_first().ok_or_else(
            || unsupported("no deterministic descendant for retired rail"),
        )?));
    let mut evolution = lineage(body, after);
    let canonical_edges = if joined.canonical_order {
        edges.iter().collect::<Vec<_>>()
    } else {
        edges.iter().rev().collect::<Vec<_>>()
    };
    let sources: Vec<_> = canonical_edges
        .into_iter()
        .map(|e| new_refs(TopologyId::Edge(e.clone())))
        .collect();
    if !evolution.created.contains(&descendant)
        || sources.iter().any(|s| !evolution.deleted.contains(s))
    {
        return Err(degeneracy(
            "durable lineage cannot reserve the joined rail descendant",
        ));
    }
    evolution.created.retain(|e| e != &descendant);
    evolution.deleted.retain(|e| !sources.contains(e));
    evolution.merged.push(MergedTopology {
        from: sources,
        into: descendant,
    });
    rounded.evolution = evolution;
    Ok(rounded)
}

#[cfg(test)]
#[path = "edge_chain_tests.rs"]
mod tests;
