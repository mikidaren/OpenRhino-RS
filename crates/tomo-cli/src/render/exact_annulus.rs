//! Narrow read-only display admission for a canonical full annular prism.
//! The native B-Rep remains authoritative; renderer admission only bounds
//! work before the existing kernel validator and tessellator.
use super::{bad, Admission, MAX_PLANAR_RING_WORK};
use crate::scene::CliResult;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    BrepBodyV2, Coedge, Curve3D, EdgeId, Orientation, PCurve2D, ParameterRange, Surface3D,
};
pub(super) fn admit_display_annulus(
    b: &BrepBodyV2,
    tol: f64,
    shell_work: usize,
) -> CliResult<Admission> {
    #[derive(Clone, Copy)]
    enum Role {
        Cap(bool),
        Wall {
            inner: bool,
            half: usize,
            radius: f64,
            u: ParameterRange,
        },
    }
    let refuse = || bad("only the canonical full coaxial annulus is admitted");
    let range = |r: ParameterRange, lo, hi| r.min == lo && r.max == hi;
    let x = Vec3::unit_x();
    let y = Vec3::unit_y();
    let z = Vec3::unit_z();
    let zero = Vec3::zero();
    if b.vertices.len() != 8 || b.coedges.len() != 24 || b.loops.len() != 8 {
        return Err(refuse());
    }
    let shell_faces: BTreeSet<_> = b.shells[0].faces.iter().collect();
    let actual_faces: BTreeSet<_> = b.faces.iter().map(|f| &f.id).collect();
    if shell_faces != actual_faces || actual_faces.len() != 6 || b.shells[0].faces.len() != 6 {
        return Err(refuse());
    }
    let mut bands = [[None; 2]; 2];
    let mut height = None;
    let mut roles = Vec::with_capacity(6);
    for f in &b.faces {
        match &f.surface {
            Surface3D::Plane { frame } => {
                if frame.x_axis != x
                    || frame.y_axis != y
                    || frame.normal != z
                    || frame.origin.x != 0.
                    || frame.origin.y != 0.
                    || !frame.origin.z.is_finite()
                    || f.inner_loops.len() != 1
                {
                    return Err(refuse());
                }
                roles.push(Role::Cap(f.orientation == Orientation::Forward));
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
                let h = displacement.z;
                let inner = frame.normal == -z;
                if f.orientation != Orientation::Forward
                    || !f.inner_loops.is_empty()
                    || frame.origin != zero
                    || frame.x_axis != x
                    || frame.y_axis != if inner { -y } else { y }
                    || frame.normal != if inner { -z } else { z }
                    || !h.is_finite()
                    || h <= 0.
                    || *displacement != z * h
                    || height.is_some_and(|p| p != h)
                    || !radius.is_finite()
                    || *radius <= 0.
                    || *angles != f.domain.u
                    || !range(f.domain.v, 0., 1.)
                {
                    return Err(refuse());
                }
                let spans = if inner {
                    [[-TAU, -PI], [-PI, 0.]]
                } else {
                    [[0., PI], [PI, TAU]]
                };
                let half = spans
                    .iter()
                    .position(|[lo, hi]| range(*angles, *lo, *hi))
                    .ok_or_else(refuse)?;
                if bands[usize::from(inner)][half].replace(*radius).is_some() {
                    return Err(refuse());
                }
                height = Some(h);
                roles.push(Role::Wall {
                    inner,
                    half,
                    radius: *radius,
                    u: *angles,
                });
            }
            _ => return Err(refuse()),
        }
    }
    let h = height.ok_or_else(refuse)?;
    let [[Some(ro), Some(ro2)], [Some(ri), Some(ri2)]] = bands else {
        return Err(refuse());
    };
    if ro != ro2 || ri != ri2 || ro <= ri || ro - ri <= 4. * tol || h <= 4. * tol {
        return Err(bad(
            "annular display needs positive resolvable thickness and height",
        ));
    }
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    if loops.len() != 8 || coedges.len() != 24 || edges.len() != 12 {
        return Err(refuse());
    }
    let mut owners: BTreeMap<&EdgeId, Vec<(Role, bool, &Coedge)>> = BTreeMap::new();
    let mut used_loops = BTreeSet::new();
    let mut used_coedges = BTreeSet::new();
    let mut cap_levels = [false; 2];
    for (f, &role) in b.faces.iter().zip(&roles) {
        let outer = f.outer_loop.as_ref().ok_or_else(refuse)?;
        if let (Role::Cap(top), Surface3D::Plane { frame }) = (role, &f.surface) {
            if frame.origin != if top { z * h } else { zero }
                || !range(f.domain.u, -ro, ro)
                || !range(f.domain.v, -ro, ro)
                || std::mem::replace(&mut cap_levels[usize::from(top)], true)
            {
                return Err(refuse());
            }
        }
        for (loop_index, id) in std::iter::once(outer).chain(&f.inner_loops).enumerate() {
            let l = loops.get(id).ok_or_else(refuse)?;
            let count = if matches!(role, Role::Cap(_)) { 2 } else { 4 };
            if l.coedges.len() != count || !used_loops.insert(id) {
                return Err(refuse());
            }
            for id in &l.coedges {
                let c = *coedges.get(id).ok_or_else(refuse)?;
                if !used_coedges.insert(id) || !edges.contains_key(&c.edge) {
                    return Err(refuse());
                }
                owners
                    .entry(&c.edge)
                    .or_default()
                    .push((role, loop_index == 1, c));
            }
        }
    }
    if cap_levels != [true, true]
        || owners.len() != 12
        || used_loops.len() != 8
        || used_coedges.len() != 24
    {
        return Err(refuse());
    }
    let mut rims = 0;
    let mut seams = 0;
    for (eid, pair) in owners {
        let [(ar, ai, a), (br, bi, c)] = pair.as_slice() else {
            return Err(refuse());
        };
        if a.id == c.id
            || a.twin.as_ref() != Some(&c.id)
            || c.twin.as_ref() != Some(&a.id)
            || a.orientation == c.orientation
        {
            return Err(refuse());
        }
        let edge = edges.get(eid).ok_or_else(refuse)?;
        let rim = match (*ar, *br) {
            (
                Role::Cap(top),
                Role::Wall {
                    inner, radius, u, ..
                },
            ) => Some((top, inner, radius, u, *ai, *a, *c)),
            (
                Role::Wall {
                    inner, radius, u, ..
                },
                Role::Cap(top),
            ) => Some((top, inner, radius, u, *bi, *c, *a)),
            _ => None,
        };
        if let Some((top, inner, radius, u, in_cap_hole, cap, wall)) = rim {
            let Curve3D::Arc {
                frame,
                radius: r,
                angles,
            } = &edge.curve
            else {
                return Err(refuse());
            };
            let PCurve2D::Arc {
                center,
                radius: pr,
                angles: pa,
                reversed,
            } = &cap.pcurve
            else {
                return Err(refuse());
            };
            let (lo, hi) = if inner {
                (-u.max, -u.min)
            } else {
                (u.min, u.max)
            };
            if inner != in_cap_hole
                || *r != radius
                || *pr != radius
                || *center != [0., 0.]
                || !range(*pa, lo, hi)
                || *reversed != (top == inner)
                || *angles != u
                || edge.domain != u
                || frame.origin != if top { z * h } else { zero }
                || frame.x_axis != x
                || frame.y_axis != if inner { -y } else { y }
                || frame.normal != if inner { -z } else { z }
                || !matches!(wall.pcurve, PCurve2D::Line { .. })
            {
                return Err(refuse());
            }
            rims += 1;
        } else if let (
            Role::Wall {
                inner: i,
                half: j,
                radius: r,
                ..
            },
            Role::Wall {
                inner: k,
                half: l,
                radius: s,
                ..
            },
            Curve3D::Line { start, end },
        ) = (*ar, *br, &edge.curve)
        {
            if i != k
                || j == l
                || r != s
                || !range(edge.domain, 0., 1.)
                || *end - *start != z * h
                || start.z != 0.
                || !matches!(a.pcurve, PCurve2D::Line { .. })
                || !matches!(c.pcurve, PCurve2D::Line { .. })
            {
                return Err(refuse());
            }
            seams += 1;
        } else {
            return Err(refuse());
        }
    }
    if rims != 8 || seams != 4 {
        return Err(refuse());
    }
    // Precharge directed worst-case ear clipping for both caps; no implicit tolerance change.
    let half = |r: f64| -> CliResult<usize> {
        let n = (PI / (4. * (tol / r)).sqrt().min(FRAC_PI_2)).ceil();
        if !n.is_finite() || !(1.0..=512.0).contains(&n) {
            return Err(bad("annulus chord budget exceeded"));
        }
        Ok(n as usize + 1)
    };
    let s = 2 * (half(ro)? + half(ri)?);
    let q = s + 2;
    let ear = (4..=q)
        .try_fold(0u128, |sum, k| sum.checked_add(k as u128 * (k - 3) as u128))
        .ok_or_else(|| bad("annulus cap budget overflow"))?;
    let ring_work = shell_work as u128 + 2 * (ear + 12 * q as u128 * q as u128);
    if ring_work > MAX_PLANAR_RING_WORK as u128 {
        return Err(bad(
            "annulus cap work budget exceeded at requested chord tolerance",
        ));
    }
    Ok(Admission {
        triangles: 6 * s,
        points: 4 * s + 8,
        wire_segments: 2 * s + 4,
        ring_work: ring_work as usize,
        annulus: true,
        arc_profile: false,
        rounded_loft: false,
        convex_quad: false,
    })
}
