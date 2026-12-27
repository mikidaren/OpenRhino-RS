//! Duplicate oriented B-Rep boundary cycles as independent exact authored curves.
use super::duplicate_edge::{circle_placement, trimmed_nurbs, world_controls};
use std::{collections::{BTreeMap, BTreeSet}, f64::consts::TAU};
use tomo_geom::Vec3;
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::KernelSessionV2,
        session_document::{AuthoredLayerCreateBatchV2, AuthoredLayerObjectV2, AuthoredPrimitiveV2, DocumentEditV2, DocumentIdV2},
        BrepBodyV2, Coedge, CoedgeId, Edge, Curve3D, FaceId, Orientation,
    },
    curve_ops_r6::nurbs_change_degree, ControlPoint, NurbsCurve,
};

pub(super) fn prepare(
    session: &KernelSessionV2, prefix: &str, source: &EntityIdV2, face: Option<&FaceId>,
    layer: &DocumentIdV2, object_ids: &[DocumentIdV2],
) -> Result<KernelCommandV2, String> {
    let Some(KernelEntityV2::Body { body }) = session.entity(source) else {
        return Err("Pick a live exact body or face.".into());
    };
    let rings = boundary(body, face)?;
    if rings.is_empty() {
        return Err("The selected body or face has no boundary.".into());
    }
    if rings.len() != object_ids.len() {
        return Err(format!("Supply one destination object ID per boundary ({}).", rings.len()));
    }
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let objects = rings.into_iter().zip(object_ids).enumerate().map(|(i, (ring, object_id))| {
        let id = EntityIdV2(format!("{prefix}:{}", i + 1));
        let ring = ring.into_iter().map(|c| (edges[&c.edge], c.orientation == Orientation::Reversed)).collect::<Vec<_>>();
        Ok(AuthoredLayerObjectV2 { object_id: object_id.clone(), geometry: exact_ring(body, id, &ring)? })
    }).collect::<Result<_, String>>()?;
    Ok(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 { layer: layer.clone(), objects }),
    })
}

fn boundary<'a>(body: &'a BrepBodyV2, face: Option<&FaceId>) -> Result<Vec<Vec<&'a Coedge>>, String> {
    // The session validates B-Rep incidence before publishing a body.
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let selected = if let Some(id) = face {
        let face = body.faces.iter().find(|face| &face.id == id)
            .ok_or("The exact face is no longer present on this body.")?;
        let loops: BTreeMap<_, _> = body.loops.iter().map(|ring| (&ring.id, ring)).collect();
        face.outer_loop.iter().chain(&face.inner_loops)
            .flat_map(|id| &loops[id].coedges).collect::<Vec<_>>()
    } else {
        body.coedges.iter().map(|c| &c.id).collect()
    };
    let included: BTreeSet<_> = selected.iter().copied().collect();
    let internal_twin = |id: &CoedgeId| coedges[id].twin.as_ref().filter(|t| included.contains(t));
    // Cross twins inside the selection instead of duplicating manifold joins
    // or counting a periodic face's own seam as a border.
    let next: BTreeMap<_, _> = body.loops.iter().flat_map(|r| {
        r.coedges.iter().zip(r.coedges.iter().cycle().skip(1))
    }).collect();
    let mut free: BTreeSet<_> = selected.iter().copied().filter(|id| internal_twin(id).is_none()).collect();
    let mut rings = Vec::new();
    for first in selected {
        if !free.contains(first) { continue; }
        let mut id = first;
        let mut ring = Vec::new();
        loop {
            if !free.remove(id) {
                return Err("The selection has a non-cyclic free boundary.".into());
            }
            ring.push(coedges[id]);
            id = next[id];
            while let Some(twin) = internal_twin(id) {
                id = next[twin];
            }
            if id == first { break; }
        }
        rings.push(ring);
    }
    Ok(rings)
}

fn exact_ring(body: &BrepBodyV2, id: EntityIdV2, ring: &[(&Edge, bool)]) -> Result<AuthoredPrimitiveV2, String> {
    if let [(edge, reversed)] = ring {
        if let Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } = &edge.curve {
            let dt = edge.domain.max - edge.domain.min;
            if (dt - TAU).abs() <= 8. * f64::EPSILON * TAU {
                let phase = if *reversed { edge.domain.max } else { edge.domain.min };
                return Ok(AuthoredPrimitiveV2::Circle {
                    id, placement: circle_placement(body, *frame, phase, *reversed)?, radius: *radius,
                });
            }
        }
    }
    let pieces = ring.iter().map(|(edge, reversed)| {
        let curve = trimmed_nurbs(edge)?;
        // Do not invoke the degree-elevation routine's interpolation branch.
        if !clamped_continuous(&curve) {
            return Err("An unclamped or discontinuous edge cannot form an exact closed spline boundary.".into());
        }
        Ok(if *reversed { curve.reverse() } else { curve })
    }).collect::<Result<Vec<_>, String>>()?;
    let curve = join_ring(pieces)?;
    let controls = world_controls(body, &curve)?;
    Ok(AuthoredPrimitiveV2::NurbsCurve { id, degree: curve.degree, knots: curve.knots, controls, closed: true })
}

fn clamped_continuous(curve: &NurbsCurve) -> bool {
    let (a, b) = curve.domain();
    let p = curve.degree;
    if p == 0 || !curve.knots[..=p].iter().all(|&u| u == a)
        || !curve.knots[curve.control_points.len()..].iter().all(|&u| u == b)
    {
        return false;
    }
    let internal = &curve.knots[p+1..curve.control_points.len()];
    !internal.windows(p+1).any(|w| w[0] == w[p])
}

fn same_corner(a: Vec3, b: Vec3, scale: f64) -> bool {
    // Topology supplies the intended common vertex. Only coalesce binary
    // roundoff from evaluating supports (e.g. sin(pi)), never a model gap.
    a.distance(b) <= 64. * f64::EPSILON * scale
}

fn join_ring(pieces: Vec<NurbsCurve>) -> Result<NurbsCurve, String> {
    let degree = pieces.iter().map(|c| c.degree).max().ok_or("Empty boundary loop.")?;
    let scale = pieces.iter().flat_map(|c| &c.control_points)
        .fold(0_f64, |s, p| s.max(p.pos.x.abs()).max(p.pos.y.abs()).max(p.pos.z.abs()));
    let mut controls: Vec<ControlPoint> = Vec::new();
    let mut knots = vec![0.; degree + 1];
    let end = pieces.len() as f64;
    for (i, c) in pieces.into_iter().enumerate() {
        let c = nurbs_change_degree(&c, degree).map_err(|e| e.to_string())?;
        let (a, b) = c.domain();
        let t = i as f64;
        if let Some(last) = controls.last() {
            if !same_corner(last.pos, c.control_points[0].pos, scale) {
                return Err("The edge supports do not meet at an exact spline corner.".into());
            }
            // Homogeneous controls admit one common scaling per piece.
            // Equal endpoint weights let two spans share one control at C0.
            let w = last.weight / c.control_points[0].weight;
            controls.extend(c.control_points.iter().skip(1).map(|p| ControlPoint::new(p.pos, p.weight * w)));
        } else {
            controls.extend_from_slice(&c.control_points);
        }
        knots.extend(c.knots[degree+1..c.control_points.len()].iter().map(|u| t + (u-a)/(b-a)));
        knots.extend(std::iter::repeat_n(t + 1., degree));
    }
    if !same_corner(controls[0].pos, controls.last().unwrap().pos, scale) {
        return Err("The edge supports do not meet at the boundary seam.".into());
    }
    let seam = controls[0].pos;
    controls.last_mut().unwrap().pos = seam;
    knots.push(end);
    NurbsCurve::new(degree, knots, controls, true).map_err(|e| e.to_string())
}
