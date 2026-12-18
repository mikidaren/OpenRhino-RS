//! Scoped STEP ownership certificate for a normal D-outline slab with one
//! round bore and one rectangular shaft. The ordinary validator also
//! certifies the geometry, ring nesting, incidence, and solid orientation.
use super::step_rounded_void_cert::{line, local, outer_rectangle, swept_chart, Corner};
use super::*;
use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use tomo_geom::Vec3;

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type Uses<'a> = Vec<(&'a Coedge, &'a Edge)>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Ring {
    Outline,
    Bore,
    Shaft,
}

fn need(c: bool) -> Option<()> {
    c.then_some(())
}

fn arc(c: &Coedge, e: &Edge, reversed: bool) -> Option<Corner> {
    let PCurve2D::Arc {
        center,
        radius,
        angles: u,
        reversed: rev,
    } = c.pcurve
    else {
        return None;
    };
    need(
        rev == reversed
            && radius.is_finite()
            && radius > 0.
            && center.into_iter().all(f64::is_finite)
            && matches!(e.curve, Curve3D::Arc { .. }),
    )?;
    Some(Corner { center, radius, u })
}

fn outline_cap(uses: &Uses<'_>, face: &Face) -> Option<Corner> {
    need(uses.len() == 4)?;
    let mut segments = Vec::with_capacity(3);
    let mut top = None;
    for &(c, e) in uses {
        if matches!(c.pcurve, PCurve2D::Arc { .. }) {
            let a = arc(c, e, face.orientation == Orientation::Reversed)?;
            need(top.replace(a).is_none())?;
        } else {
            segments.push(line(c, e)?);
        }
    }
    let a = top?;
    let [x, y] = a.center;
    let r = a.radius;
    let floor = segments
        .iter()
        .flat_map(|(a, b)| [a[1], b[1]])
        .fold(f64::INFINITY, f64::min);
    need(a.u == (ParameterRange { min: 0., max: PI }) && floor < y)?;
    let corners = [[x - r, y], [x - r, floor], [x + r, floor], [x + r, y]];
    let mut used = [false; 3];
    for (p, q) in segments {
        let i = corners
            .windows(2)
            .position(|k| (k[0] == p && k[1] == q) || (k[0] == q && k[1] == p))?;
        need(!std::mem::replace(&mut used[i], true))?;
    }
    Some(a)
}

fn bore_cap(uses: &Uses<'_>, face: &Face) -> Option<([f64; 2], f64)> {
    let [first, second] = &uses[..] else {
        return None;
    };
    let rev = face.orientation == Orientation::Forward;
    let a = arc(first.0, first.1, rev)?;
    let b = arc(second.0, second.1, rev)?;
    let lo = ParameterRange { min: 0., max: PI };
    let hi = ParameterRange { min: PI, max: TAU };
    need(
        a.center == b.center
            && a.radius == b.radius
            && ((a.u == lo && b.u == hi) || (a.u == hi && b.u == lo)),
    )?;
    Some((a.center, a.radius))
}

fn rectangle(uses: &Uses<'_>) -> Option<SurfaceDomain> {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for &(c, e) in uses {
        let (p, q) = line(c, e)?;
        for i in 0..2 {
            min[i] = min[i].min(p[i]).min(q[i]);
            max[i] = max[i].max(p[i]).max(q[i]);
        }
    }
    let domain = SurfaceDomain {
        u: ParameterRange {
            min: min[0],
            max: max[0],
        },
        v: ParameterRange {
            min: min[1],
            max: max[1],
        },
    };
    outer_rectangle(uses, domain)?;
    Some(domain)
}

#[derive(Clone, Copy)]
struct Side {
    level: usize,
    ring: Ring,
    curve: Option<Corner>,
}

fn same_segment(a: &Edge, b: &Edge, d: Vec3) -> bool {
    let (Curve3D::Line { start: p, end: q }, Curve3D::Line { start: r, end: s }) =
        (a.curve.clone(), b.curve.clone())
    else {
        return false;
    };
    (p + d == r && q + d == s) || (p + d == s && q + d == r)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MixedOutline {
    D,
    Capsule,
}

fn certify(b: &BrepBodyV2, variant: MixedOutline) -> Option<()> {
    let [shell] = &b.shells[..] else { return None };
    need(
        shell.kind == ShellKind::Outer
            && (
                b.faces.len(),
                b.loops.len(),
                b.coedges.len(),
                b.edges.len(),
                b.vertices.len(),
            ) == (12, 16, 60, 30, 20)
            && b.vertices.iter().all(|v| local(v.position)),
    )?;
    let face_ids: HashSet<_> = b.faces.iter().map(|f| &f.id).collect();
    need(face_ids.len() == 12 && shell.faces.iter().collect::<HashSet<_>>() == face_ids)?;
    let loops: HashMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: HashMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: HashMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    need((loops.len(), coedges.len(), edges.len()) == (16, 60, 30))?;
    let uses = |id: &LoopId| -> Option<Uses<'_>> {
        loops
            .get(id)?
            .coedges
            .iter()
            .map(|id| {
                let &c = coedges.get(id)?;
                Some((c, *edges.get(&c.edge)?))
            })
            .collect()
    };
    let plane = |f: &Face| match f.surface {
        Surface3D::Plane { frame } if local(frame.origin) => Some(frame),
        _ => None,
    };
    let mut caps = b.faces.iter().filter(|f| !f.inner_loops.is_empty());
    let (a, z) = (caps.next()?, caps.next()?);
    need(caps.next().is_none())?;
    let (base, top) = if a.orientation == Orientation::Reversed {
        (a, z)
    } else {
        (z, a)
    };
    let (frame, upper) = (plane(base)?, plane(top)?);
    let d = upper.origin - frame.origin;
    need(
        top.orientation == Orientation::Forward
            && frame.x_axis == Vec3::unit_x()
            && frame.y_axis == Vec3::unit_y()
            && frame.normal == Vec3::unit_z()
            && frame.x_axis == upper.x_axis
            && frame.y_axis == upper.y_axis
            && frame.normal == upper.normal
            && local(d)
            && d.z > 1e-9
            && d.x.abs() + d.y.abs() <= 0.75 * d.z
            && base.domain == top.domain,
    )?;
    let capsule = variant == MixedOutline::Capsule;
    need(!capsule || (d.x == 0. && d.y == 0.))?;
    let mut cap_data = None;
    let mut outer_caps = Vec::new();
    let mut outer_walls = Vec::new();
    let mut edge_side = HashMap::with_capacity(20);
    for (level, f) in [base, top].into_iter().enumerate() {
        let outline = uses(f.outer_loop.as_ref()?)?;
        let arch = if capsule {
            let f_plane = plane(f)?;
            outer_caps.push((f, f_plane, outline.clone()));
            None
        } else {
            Some(outline_cap(&outline, f)?)
        };
        let [id_a, id_b] = &f.inner_loops[..] else {
            return None;
        };
        let (inner_a, inner_b) = (uses(id_a)?, uses(id_b)?);
        let (bore, shaft) = if inner_a.len() == 2 {
            (inner_a, inner_b)
        } else {
            (inner_b, inner_a)
        };
        let circle = bore_cap(&bore, f)?;
        let rect = rectangle(&shaft)?;
        let this = (arch, circle, rect);
        need(cap_data.replace(this).is_none_or(|old| old == this))?;
        for (ring, us) in [
            (Ring::Outline, outline),
            (Ring::Bore, bore),
            (Ring::Shaft, shaft),
        ] {
            for (c, e) in us {
                let curve = if matches!(c.pcurve, PCurve2D::Arc { .. }) {
                    Some(arc(
                        c,
                        e,
                        if ring == Ring::Outline {
                            f.orientation == Orientation::Reversed
                        } else {
                            f.orientation == Orientation::Forward
                        },
                    )?)
                } else {
                    None
                };
                need(
                    edge_side
                        .insert(&e.id, Side { level, ring, curve })
                        .is_none(),
                )?;
            }
        }
    }
    let mut claimed = HashSet::with_capacity(20);
    let mut rails: HashMap<_, Vec<(Ring, bool)>> = HashMap::with_capacity(10);
    let mut wall_counts = [0; 3];
    for f in b.faces.iter().filter(|f| f.inner_loops.is_empty()) {
        let u = uses(f.outer_loop.as_ref()?)?;
        need(u.len() == 4)?;
        let mut caps = [None; 2];
        let mut axial = vec![];
        for (i, &(_, e)) in u.iter().enumerate() {
            if let Some(&side) = edge_side.get(&e.id) {
                need(caps[side.level].replace((i, side, e)).is_none() && claimed.insert(&e.id))?;
            } else {
                let Curve3D::Line { start, end } = e.curve else {
                    return None;
                };
                let delta = end - start;
                need(e.domain == UNIT && (delta == d || delta == d * (-1.)))?;
                axial.push((e, delta == d));
            }
        }
        let [Some((i, a, lower)), Some((j, z, upper))] = caps else {
            return None;
        };
        let [r0, r1] = &axial[..] else { return None };
        need((i + 2) % 4 == j && r0.0.id != r1.0.id && a.ring == z.ring && a.curve == z.curve)?;
        let mut joined = HashSet::new();
        for &(e, forward) in &axial {
            let (p, q) = if forward {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            };
            need(
                (&lower.start == p || &lower.end == p)
                    && (&upper.start == q || &upper.end == q)
                    && joined.insert(p),
            )?;
            rails
                .entry(&e.id)
                .or_default()
                .push((a.ring, a.curve.is_some()));
        }
        if capsule && a.ring == Ring::Outline {
            outer_walls.push((f, u.clone()));
        }
        if let Some(c) = a.curve {
            need(a.ring != Ring::Shaft)?;
            if a.ring == Ring::Outline && !capsule {
                let Surface3D::ExtrudedSurface {
                    profile: Curve3D::Arc { angles, .. },
                    ..
                } = f.surface
                else {
                    return None;
                };
                need(angles.min == 0. && angles.max == PI)?;
            }
            swept_chart(f, &u, frame, d, c)?;
        } else {
            plane(f)?;
            need(same_segment(lower, upper, d) && u.iter().all(|&(c, e)| line(c, e).is_some()))?;
        }
        wall_counts[match a.ring {
            Ring::Outline => 0,
            Ring::Bore => 1,
            Ring::Shaft => 2,
        }] += 1;
    }
    need(claimed.len() == 20 && rails.len() == 10 && wall_counts == [4, 2, 4])?;
    let mut chart_counts = [0; 3];
    for owners in rails.values() {
        let [a, b] = owners.as_slice() else {
            return None;
        };
        need(a.0 == b.0)?;
        let n = usize::from(a.1) + usize::from(b.1);
        need(match a.0 {
            Ring::Outline => {
                if capsule {
                    n == 1
                } else {
                    n <= 1
                }
            }
            Ring::Bore => n == 2,
            Ring::Shaft => n == 0,
        })?;
        chart_counts[n] += 1;
    }
    need(chart_counts == if capsule { [4, 4, 2] } else { [6, 2, 2] })?;
    if capsule {
        use super::step_io::capsule_profile::{certify_outer, CapsuleCap};
        let [(base, base_plane, base_uses), (top, top_plane, top_uses)] = outer_caps.as_slice()
        else {
            return None;
        };
        let vertices = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
        certify_outer(
            CapsuleCap {
                face: base,
                frame: *base_plane,
                uses: base_uses,
            },
            CapsuleCap {
                face: top,
                frame: *top_plane,
                uses: top_uses,
            },
            &outer_walls,
            &vertices,
        )?;
    }
    Some(())
}

pub(super) fn d_void_profile(b: &BrepBodyV2) -> bool {
    certify(b, MixedOutline::D).is_some()
}

pub(super) fn capsule_mixed_profile(b: &BrepBodyV2) -> bool {
    certify(b, MixedOutline::Capsule).is_some()
}
