//! Structural admission for bounded normal circular through-holes.
//! This is an interchange profile, not a replacement for the shell validator.
use super::*;
use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use tomo_geom::{Plane, Vec3};

/// Bound the initial analytic STEP profile, not the native modelling kernel.
pub(super) const MAX_ROUND_VOID_HOLES: usize = 16;

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn require(condition: bool) -> Option<()> {
    condition.then_some(())
}

// Reject a body-local chart whose representable spacing is already larger
// than the metre tolerance used by the complete STEP validation. A separate
// world placement does not enter any local intersection or curve evaluation.
fn locally_resolvable(p: Vec3) -> bool {
    [p.x, p.y, p.z].into_iter().all(|component| {
        let a = component.abs();
        a.is_finite() && a.next_up() - a <= 1e-9
    })
}

struct Wall<'a> {
    frame: Plane,
    radius: f64,
    displacement: Vec3,
    u: ParameterRange,
    arcs: [&'a EdgeId; 2],
    rails: [&'a EdgeId; 2],
}

fn wall_uses<'a>(
    frame: Plane,
    radius: f64,
    u: ParameterRange,
    displacement: Vec3,
    f: &Face,
    uses: [(&Coedge, &'a Edge); 4],
) -> Option<Wall<'a>> {
    let height = displacement.dot(frame.normal);
    require(
        locally_resolvable(frame.origin)
            && f.inner_loops.is_empty()
            && radius.is_finite()
            && radius > 0.
            && height.is_finite()
            && height != 0.
            && displacement == frame.normal * height
            && f.domain.u == u
            && f.domain.v == UNIT,
    )?;
    let corners = [[u.min, 0.], [u.max, 0.], [u.max, 1.], [u.min, 1.]];
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let mut ordered = [0; 4];
    let mut ids = [None; 4];
    for (i, (c, edge)) in uses.into_iter().enumerate() {
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return None;
        };
        let k = corners.iter().position(|p| *p == start)?;
        let next = (k + step) % 4;
        require(end == corners[next] && domain == UNIT)?;
        // Use the corner index of this side for CCW traversal, independent
        // of face sense, and independent of where the edge loop starts.
        let side = if step == 1 { k } else { next };
        require(ids[side].replace(&edge.id).is_none())?;
        require(if side % 2 == 0 {
            matches!(edge.curve, Curve3D::Arc { .. })
        } else {
            matches!(edge.curve, Curve3D::Line { .. })
        })?;
        ordered[i] = k;
    }
    require((0..4).all(|i| ordered[(i + 1) % 4] == (ordered[i] + step) % 4))?;
    let [Some(base), Some(right), Some(top), Some(left)] = ids else {
        return None;
    };
    require(base != top && right != left)?;
    Some(Wall {
        frame,
        radius,
        displacement,
        u,
        arcs: [base, top],
        rails: [right, left],
    })
}

fn complementary(a: ParameterRange, b: ParameterRange) -> bool {
    let (a, b) = if a.min < b.min { (a, b) } else { (b, a) };
    a.max == b.min
        && ((a.min == -TAU && a.max == -PI && b.max == 0.)
            || (a.min == 0. && a.max == PI && b.max == TAU))
}

/// Used on both sides of STEP exchange; the complete body must also pass
/// `validate`, including cap nesting/orientation, UV/3D trace agreement and
/// the translated-cap certificate. Shape admission never depends on ID
/// spelling, adjacency-list order, or proximity of equal-radius holes.
pub(super) fn round_void_profile(b: &BrepBodyV2) -> bool {
    certified_profile(b).is_some()
}

fn certified_profile(b: &BrepBodyV2) -> Option<()> {
    let [shell] = &b.shells[..] else { return None };
    let walls_count = b.faces.len().checked_sub(6)?;
    let holes = walls_count / 2;
    require(walls_count % 2 == 0 && (1..=MAX_ROUND_VOID_HOLES).contains(&holes))?;
    require(shell.kind == ShellKind::Outer && shell.faces.len() == b.faces.len())?;
    require(
        (
            b.loops.len(),
            b.coedges.len(),
            b.edges.len(),
            b.vertices.len(),
        ) == (
            6 + 4 * holes,
            24 + 12 * holes,
            12 + 6 * holes,
            8 + 4 * holes,
        ),
    )?;
    require(b.vertices.iter().all(|v| locally_resolvable(v.position)))?;

    let loops: HashMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: HashMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: HashMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    require(
        loops.len() == b.loops.len()
            && coedges.len() == b.coedges.len()
            && edges.len() == b.edges.len(),
    )?;
    let edge_use = |id: &CoedgeId| {
        let &c = coedges.get(id)?;
        Some((c, *edges.get(&c.edge)?))
    };

    let mut caps = HashSet::new();
    let mut cap_holes = HashMap::new();
    let mut walls = Vec::with_capacity(2 * holes);
    for f in &b.faces {
        let outer = loops.get(f.outer_loop.as_ref()?)?;
        let [a, b, c, d] = &outer.coedges[..] else {
            return None;
        };
        let uses = [edge_use(a)?, edge_use(b)?, edge_use(c)?, edge_use(d)?];
        match f.surface {
            Surface3D::Plane { frame } => {
                require(
                    locally_resolvable(frame.origin)
                        && uses
                            .iter()
                            .all(|(_, e)| matches!(e.curve, Curve3D::Line { .. })),
                )?;
                if f.inner_loops.is_empty() {
                    continue;
                }
                require(f.inner_loops.len() == holes && caps.insert(&f.id))?;
                for h in &f.inner_loops {
                    let [arc_a, arc_b] = &loops.get(h)?.coedges[..] else {
                        return None;
                    };
                    for arc in [arc_a, arc_b] {
                        let (c, e) = edge_use(arc)?;
                        require(
                            matches!(c.pcurve, PCurve2D::Arc { .. })
                                && matches!(e.curve, Curve3D::Arc { .. })
                                && cap_holes.insert(&e.id, (&f.id, h)).is_none(),
                        )?;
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
            } => walls.push(wall_uses(frame, radius, angles, displacement, f, uses)?),
            _ => return None,
        }
    }
    require(caps.len() == 2 && cap_holes.len() == 4 * holes && walls.len() == 2 * holes)?;
    // A pair of true hole walls owns the same two rail EdgeIds. A degree-two
    // graph alone would also admit a four-cycle linking distinct bores.
    // These maps are lookup-only (no iteration controls output/order)
    // so chart certification is expected linear in the input entities.
    let mut owners = HashMap::with_capacity(2 * holes);
    for (i, w) in walls.iter().enumerate() {
        for rail in w.rails {
            match owners.entry(rail) {
                Entry::Vacant(e) => {
                    e.insert((i, None));
                }
                Entry::Occupied(mut e) => {
                    let (first, second) = e.get_mut();
                    require(*first != i && second.replace(i).is_none())?;
                }
            }
        }
    }
    require(owners.len() == 2 * holes)?;
    let neighbor = |i, rail| {
        let &(a, Some(b)) = owners.get(rail)? else {
            return None;
        };
        if a == i {
            Some(b)
        } else if b == i {
            Some(a)
        } else {
            None
        }
    };
    let mut consumed = HashSet::new();
    let mut cap_levels = None;
    let mut common_displacement = None;
    for (i, w) in walls.iter().enumerate() {
        let j = neighbor(i, w.rails[0])?;
        require(neighbor(i, w.rails[1])? == j)?;
        if i > j {
            continue;
        }
        let mate = &walls[j];
        require(
            w.frame == mate.frame
                && w.radius == mate.radius
                && w.displacement == mate.displacement
                && complementary(w.u, mate.u),
        )?;
        require(
            common_displacement
                .replace(w.displacement)
                .is_none_or(|d| d == w.displacement),
        )?;
        let levels = [0, 1].map(|level| {
            let (a, b) = (w.arcs[level], mate.arcs[level]);
            let &owner = cap_holes.get(a)?;
            require(a != b && cap_holes.get(b) == Some(&owner) && consumed.insert(owner.1))?;
            Some(owner.0)
        });
        let [Some(base), Some(top)] = levels else {
            return None;
        };
        require(
            base != top
                && cap_levels
                    .replace((base, top))
                    .is_none_or(|old| old == (base, top)),
        )?;
    }
    // No declared cap loop or swept component may float unowned.
    require(consumed.len() == 2 * holes)
}
