//! Structural admission for a single normal, circular through-hole. This is an
//! interchange profile, not a replacement for the geometric shell validator.
use super::*;
use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

// Reject a body-local chart whose representable spacing is already larger
// than the metre tolerance used by the complete STEP validation. A separate
// world placement does not enter any local intersection or curve evaluation.
fn locally_resolvable(p: tomo_geom::Vec3) -> bool {
    [p.x, p.y, p.z].into_iter().all(|component| {
        let a = component.abs();
        a.is_finite() && a.next_up() - a <= 1e-9
    })
}

/// Used on both sides of STEP exchange; the complete body must also pass
/// `validate`, including cap nesting/orientation, UV/3D trace agreement and
/// the translated-cap certificate. Nothing here relies on the spelling of IDs.
pub(super) fn round_void_profile(b: &BrepBodyV2) -> bool {
    let [shell] = &b.shells[..] else { return false };
    if shell.kind != ShellKind::Outer
        || (
            b.faces.len(),
            b.loops.len(),
            b.coedges.len(),
            b.edges.len(),
            b.vertices.len(),
        ) != (8, 10, 36, 18, 12)
    {
        return false;
    }

    if !b.vertices.iter().all(|v| locally_resolvable(v.position)) {
        return false;
    }
    let mut caps = 0;
    let mut wall_intervals = Vec::new();
    let mut circle = None;
    let mut cap_edges = BTreeSet::new();
    let mut wall_edges = BTreeSet::new();
    let mut rails = None;
    let get_loop = |id: &LoopId| b.loops.iter().find(|l| l.id == *id);
    let edge_use = |id: &CoedgeId| {
        let c = b.coedges.iter().find(|c| c.id == *id)?;
        Some((c, b.edges.iter().find(|e| e.id == c.edge)?))
    };
    for f in &b.faces {
        let Some(outer) = f.outer_loop.as_ref().and_then(get_loop) else {
            return false;
        };
        if outer.coedges.len() != 4 {
            return false;
        }
        match &f.surface {
            Surface3D::Plane { frame } => {
                if !locally_resolvable(frame.origin) {
                    return false;
                }
                if !outer.coedges.iter().all(|id| {
                    matches!(
                        edge_use(id),
                        Some((
                            _,
                            Edge {
                                curve: Curve3D::Line { .. },
                                ..
                            }
                        ))
                    )
                }) {
                    return false;
                }
                if f.inner_loops.is_empty() {
                    continue;
                }
                let [h] = &f.inner_loops[..] else {
                    return false;
                };
                let Some(hole) = get_loop(h) else {
                    return false;
                };
                if hole.coedges.len() != 2 {
                    return false;
                }
                caps += 1;
                for id in &hole.coedges {
                    let Some((c, e)) = edge_use(id) else {
                        return false;
                    };
                    if !matches!(c.pcurve, PCurve2D::Arc { .. })
                        || !matches!(e.curve, Curve3D::Arc { .. })
                        || !cap_edges.insert(&e.id)
                    {
                        return false;
                    }
                }
            }
            Surface3D::ExtrudedSurface {
                profile:
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    },
                displacement,
            } => {
                let signed_height = displacement.dot(frame.normal);
                if !locally_resolvable(frame.origin)
                    || !f.inner_loops.is_empty()
                    || !radius.is_finite()
                    || *radius <= 0.
                    || !signed_height.is_finite()
                    || signed_height == 0.
                    || *displacement != frame.normal * signed_height
                    || f.domain.u != *angles
                    || f.domain.v != UNIT
                {
                    return false;
                }
                let support = (frame, radius, displacement);
                if circle
                    .replace(support)
                    .is_some_and(|other| other != support)
                {
                    return false;
                }
                wall_intervals.push(*angles);
                let mut own_rails = BTreeSet::new();
                let mut corners = BTreeSet::new();
                let uv = [
                    [angles.min, 0.],
                    [angles.max, 0.],
                    [angles.max, 1.],
                    [angles.min, 1.],
                ];
                let step = if f.orientation == Orientation::Forward {
                    1
                } else {
                    3
                };
                let mut sequence = Vec::new();
                for id in &outer.coedges {
                    let Some((c, e)) = edge_use(id) else {
                        return false;
                    };
                    let PCurve2D::Line { start, end, domain } = c.pcurve else {
                        return false;
                    };
                    let Some(k) = uv.iter().position(|p| *p == start) else {
                        return false;
                    };
                    if end != uv[(k + step) % 4] || domain != UNIT || !corners.insert(k) {
                        return false;
                    }
                    sequence.push(k);
                    if start[1] == end[1] {
                        if !matches!(e.curve, Curve3D::Arc { .. }) || !wall_edges.insert(&e.id) {
                            return false;
                        }
                    } else if !matches!(e.curve, Curve3D::Line { .. }) || !own_rails.insert(&e.id) {
                        return false;
                    }
                }
                if (0..4).any(|k| sequence[(k + 1) % 4] != (sequence[k] + step) % 4)
                    || own_rails.len() != 2
                    || rails
                        .replace(own_rails.clone())
                        .is_some_and(|r| r != own_rails)
                {
                    return false;
                }
            }
            _ => return false,
        }
    }
    if caps != 2 || cap_edges.len() != 4 || cap_edges != wall_edges || wall_intervals.len() != 2 {
        return false;
    }
    wall_intervals.sort_by(|a, b| a.min.total_cmp(&b.min));
    let (a, b) = (wall_intervals[0], wall_intervals[1]);
    a.max == b.min
        && ((a.min == -TAU && a.max == -PI && b.max == 0.)
            || (a.min == 0. && a.max == PI && b.max == TAU))
}
