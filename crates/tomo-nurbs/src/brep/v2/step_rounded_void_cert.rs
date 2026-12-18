//! Admission for one axis-aligned rounded rectangular opening in a normal
//! rectangular slab. Preserve structural IDs and charts; validate the global
//! shell separately before accepting interchange.
use super::*;
use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2 as Q, PI, TAU};
use tomo_geom::{Plane, Vec3};

const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type Uv = [f64; 2];
type Uses<'a> = Vec<(&'a Coedge, &'a Edge)>;

fn need(condition: bool) -> Option<()> {
    condition.then_some(())
}

pub(super) fn local(p: Vec3) -> bool {
    [p.x, p.y, p.z].into_iter().all(|x| {
        let x = x.abs();
        x.is_finite() && x.next_up() - x <= 1e-9
    })
}

fn same_uv(a: Uv, b: Uv) -> bool {
    // Compare a tangent endpoint to center +/- radius without assuming
    // that independent mm-to-m conversion and subtraction round the same way.
    (0..2).all(|i| {
        let bound = (32. * f64::EPSILON * a[i].abs().max(b[i].abs()).max(1.)).min(1e-9);
        (a[i] - b[i]).abs() <= bound
    })
}

pub(super) fn line(c: &Coedge, e: &Edge) -> Option<(Uv, Uv)> {
    if let PCurve2D::Line { start, end, domain } = c.pcurve {
        need(domain == UNIT && e.domain == UNIT && matches!(e.curve, Curve3D::Line { .. }))?;
        Some((start, end))
    } else {
        None
    }
}

pub(super) fn outer_rectangle(uses: &Uses<'_>, domain: SurfaceDomain) -> Option<()> {
    let [a, b, c, d] = &uses[..] else { return None };
    let u = domain.u;
    let v = domain.v;
    need(u.min < u.max && v.min < v.max)?;
    let corners = [
        [u.min, v.min],
        [u.max, v.min],
        [u.max, v.max],
        [u.min, v.max],
    ];
    let mut sides = [false; 4];
    for (c, e) in [a, b, c, d].map(|pair| *pair) {
        let (p, q) = line(c, e)?;
        let a = corners.iter().position(|x| *x == p)?;
        let b = corners.iter().position(|x| *x == q)?;
        let side = if (a + 1) % 4 == b {
            a
        } else if (b + 1) % 4 == a {
            b
        } else {
            return None;
        };
        need(!std::mem::replace(&mut sides[side], true))?;
    }
    Some(())
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Corner {
    pub(super) center: Uv,
    pub(super) radius: f64,
    pub(super) u: ParameterRange,
}

fn cap_opening(l: &Uses<'_>, cap: &Face) -> Option<[Corner; 4]> {
    need(l.len() == 8)?;
    let mut straight = Vec::with_capacity(4);
    let mut arcs = Vec::with_capacity(4);
    for (i, &(c, e)) in l.iter().enumerate() {
        if let PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } = c.pcurve
        {
            need(
                matches!(e.curve, Curve3D::Arc { .. })
                    && radius.is_finite()
                    && radius > 0.
                    && center.into_iter().all(f64::is_finite)
                    && reversed == (cap.orientation == Orientation::Forward)
                    && !matches!(l[(i + 1) % 8].0.pcurve, PCurve2D::Arc { .. }),
            )?;
            arcs.push(Corner {
                center,
                radius,
                u: angles,
            });
        } else {
            straight.push(line(c, e)?);
        }
    }
    let &[a, b, c, d] = arcs.as_slice() else {
        return None;
    };
    let [xmin, ymin, xmax, ymax] = arcs.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[xmin, ymin, xmax, ymax], c| {
            [
                xmin.min(c.center[0]),
                ymin.min(c.center[1]),
                xmax.max(c.center[0]),
                ymax.max(c.center[1]),
            ]
        },
    );
    need(xmin < xmax && ymin < ymax)?;
    let expected = [
        ([xmin, ymin], PI, 3. * Q),
        ([xmax, ymin], 3. * Q, TAU),
        ([xmax, ymax], 0., Q),
        ([xmin, ymax], Q, PI),
    ];
    let mut ordered = [None; 4];
    for c in [a, b, c, d] {
        let i = expected.iter().position(|&(center, min, max)| {
            center == c.center && c.u.min == min && c.u.max == max && c.radius == a.radius
        })?;
        need(ordered[i].replace(c).is_none())?;
    }
    let r = a.radius;
    let tangents = [
        ([xmin, ymin - r], [xmax, ymin - r]),
        ([xmax + r, ymin], [xmax + r, ymax]),
        ([xmax, ymax + r], [xmin, ymax + r]),
        ([xmin - r, ymax], [xmin - r, ymin]),
    ];
    let mut seen = [false; 4];
    for (p, q) in straight {
        need(p[0] == q[0] || p[1] == q[1])?;
        let i = tangents.iter().position(|&(a, b)| {
            (same_uv(p, a) && same_uv(q, b)) || (same_uv(p, b) && same_uv(q, a))
        })?;
        need(!std::mem::replace(&mut seen[i], true))?;
    }
    let [Some(a), Some(b), Some(c), Some(d)] = ordered else {
        return None;
    };
    need(seen.into_iter().all(|x| x))?;
    Some([a, b, c, d])
}

#[derive(Clone, Copy)]
struct Boundary {
    level: usize,
    inner: bool,
    corner: Option<Corner>,
}

struct Wall<'a> {
    inner: bool,
    curved: bool,
    rails: [&'a EdgeId; 2],
}

pub(super) fn swept_chart(
    f: &Face,
    uses: &Uses<'_>,
    frame: Plane,
    d: Vec3,
    expected: Corner,
) -> Option<()> {
    let Surface3D::ExtrudedSurface {
        profile:
            Curve3D::Arc {
                frame: circle,
                radius,
                angles,
            },
        displacement,
    } = f.surface
    else {
        return None;
    };
    let center = frame.point_at(expected.center[0], expected.center[1]);
    let reflected = angles.min < 0.;
    let sign = if reflected { -1. } else { 1. };
    let u = if reflected {
        ParameterRange {
            min: -expected.u.max,
            max: -expected.u.min,
        }
    } else {
        expected.u
    };
    need(
        circle.origin == center
            && circle.x_axis == frame.x_axis
            && circle.y_axis == frame.y_axis * sign
            && circle.normal == frame.normal * sign
            && radius == expected.radius
            && angles == u
            && d == displacement
            && f.domain.u == u
            && f.domain.v == UNIT,
    )?;
    let corners = [[u.min, 0.], [u.max, 0.], [u.max, 1.], [u.min, 1.]];
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let mut seen = [false; 4];
    for &(c, e) in uses {
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            return None;
        };
        let i = corners.iter().position(|p| *p == start)?;
        let j = (i + step) % 4;
        need(end == corners[j] && domain == UNIT && !std::mem::replace(&mut seen[i], true))?;
        need(if start[1] != end[1] {
            matches!(e.curve, Curve3D::Line { .. })
        } else {
            matches!(e.curve, Curve3D::Arc { .. })
        })?;
    }
    Some(())
}

fn certify(b: &BrepBodyV2) -> Option<()> {
    let [s] = &b.shells[..] else { return None };
    need(
        s.kind == ShellKind::Outer
            && (
                s.faces.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len(),
                b.edges.len(),
                b.vertices.len(),
            ) == (14, 14, 16, 72, 36, 24),
    )?;
    need(b.vertices.iter().all(|v| local(v.position)))?;
    let face_ids = b.faces.iter().map(|f| &f.id).collect::<HashSet<_>>();
    need(face_ids.len() == 14 && s.faces.iter().collect::<HashSet<_>>() == face_ids)?;

    let loops: HashMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: HashMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: HashMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    need((loops.len(), coedges.len(), edges.len()) == (16, 72, 36))?;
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
    let d = b.faces.iter().find_map(|f| match f.surface {
        Surface3D::ExtrudedSurface { displacement, .. } => Some(displacement),
        _ => None,
    })?;
    let mut caps = b.faces.iter().filter(|f| !f.inner_loops.is_empty());
    let [a, z] = [caps.next()?, caps.next()?];
    need(caps.next().is_none())?;
    let planar = |f: &Face| match f.surface {
        Surface3D::Plane { frame } if local(frame.origin) => Some(frame),
        _ => None,
    };
    let (fa, fz) = (planar(a)?, planar(z)?);
    let (cap, top, base, upper) = if fa.origin + d == fz.origin {
        (a, z, fa, fz)
    } else if fz.origin + d == fa.origin {
        (z, a, fz, fa)
    } else {
        return None;
    };
    let h = d.dot(base.normal);
    need(
        h.is_finite()
            && h != 0.
            && d == base.normal * h
            && base.x_axis == upper.x_axis
            && base.y_axis == upper.y_axis
            && base.normal == upper.normal
            && cap.orientation != top.orientation
            && cap.domain == top.domain,
    )?;
    let mut boundary = HashMap::with_capacity(24);
    let mut profile = None;
    for (level, f) in [cap, top].into_iter().enumerate() {
        let outer = uses(f.outer_loop.as_ref()?)?;
        outer_rectangle(&outer, f.domain)?;
        for (_, e) in outer {
            need(
                boundary
                    .insert(
                        &e.id,
                        Boundary {
                            level,
                            inner: false,
                            corner: None,
                        },
                    )
                    .is_none(),
            )?;
        }
        let [inner] = &f.inner_loops[..] else {
            return None;
        };
        let inner = uses(inner)?;
        let ring = cap_opening(&inner, f)?;
        need(profile.replace(ring).is_none_or(|prev| prev == ring))?;
        for (c, e) in inner {
            let corner = if let PCurve2D::Arc { center, .. } = c.pcurve {
                Some(*ring.iter().find(|v| v.center == center)?)
            } else {
                None
            };
            need(
                boundary
                    .insert(
                        &e.id,
                        Boundary {
                            level,
                            inner: true,
                            corner,
                        },
                    )
                    .is_none(),
            )?;
        }
    }

    let mut claimed = HashSet::with_capacity(24);
    let mut walls = Vec::with_capacity(12);
    let mut owners = HashMap::with_capacity(12);
    for f in b.faces.iter().filter(|f| f.inner_loops.is_empty()) {
        let u = uses(f.outer_loop.as_ref()?)?;
        need(u.len() == 4)?;
        let mut ends = [None; 2];
        let mut rails = [None; 2];
        for (i, &(_, e)) in u.iter().enumerate() {
            if let Some(&bound) = boundary.get(&e.id) {
                need(ends[bound.level].replace((i, bound, e)).is_none() && claimed.insert(&e.id))?;
            } else {
                let Curve3D::Line { start, end } = e.curve else {
                    return None;
                };
                let delta = end - start;
                need(e.domain == UNIT && (delta == d || delta == d * (-1.)))?;
                let slot = usize::from(rails[0].is_some());
                need(rails[slot].replace(e).is_none())?;
            }
        }
        let [Some((i, a, bottom)), Some((j, b, top))] = ends else {
            return None;
        };
        let [Some(l), Some(r)] = rails else {
            return None;
        };
        need((i + 2) % 4 == j && l.id != r.id && a.inner == b.inner && a.corner == b.corner)?;
        let mut joined = HashSet::with_capacity(2);
        for rail in [l, r] {
            let Curve3D::Line { start, end } = rail.curve else {
                return None;
            };
            let (p, q) = if end - start == d {
                (&rail.start, &rail.end)
            } else {
                (&rail.end, &rail.start)
            };
            // Match the actual lower/upper cap vertices, not only a degree
            // pattern or parallel rail geometry. Cyclic permutations of
            // the same graph cannot silently cross-connect cap corners.
            need(
                (&bottom.start == p || &bottom.end == p)
                    && (&top.start == q || &top.end == q)
                    && joined.insert(p),
            )?;
        }
        if let Some(c) = a.corner {
            need(a.inner)?;
            swept_chart(f, &u, base, d, c)?;
        } else {
            planar(f)?;
            need(u.iter().all(|&(c, e)| line(c, e).is_some()))?;
        }
        for rail in [l, r] {
            let k = walls.len();
            match owners.entry(&rail.id) {
                Entry::Vacant(o) => {
                    o.insert((k, None));
                }
                Entry::Occupied(mut o) => {
                    let (first, second) = o.get_mut();
                    need(*first != k && second.replace(k).is_none())?;
                }
            }
        }
        walls.push(Wall {
            inner: a.inner,
            curved: a.corner.is_some(),
            rails: [&l.id, &r.id],
        });
    }
    need(claimed.len() == 24 && walls.len() == 12 && owners.len() == 12)?;
    let mut graph = Vec::with_capacity(12);
    for (i, w) in walls.iter().enumerate() {
        let near = w.rails.map(|r| {
            let &(a, Some(b)) = owners.get(r)? else {
                return None;
            };
            if a == i {
                Some(b)
            } else if b == i {
                Some(a)
            } else {
                None
            }
        });
        let [Some(a), Some(b)] = near else {
            return None;
        };
        need(
            a != b
                && [a, b].into_iter().all(|j| {
                    walls[j].inner == w.inner && (!w.inner || walls[j].curved != w.curved)
                }),
        )?;
        graph.push([a, b]);
    }
    for (inner, len) in [(false, 4), (true, 8)] {
        let seed = walls.iter().position(|w| w.inner == inner)?;
        let mut seen = HashSet::from([seed]);
        let (mut previous, mut next) = (seed, graph[seed][0]);
        while next != seed {
            need(seen.insert(next))?;
            let [a, b] = graph[next];
            (previous, next) = (
                next,
                if a == previous {
                    b
                } else if b == previous {
                    a
                } else {
                    return None;
                },
            );
        }
        need(seen.len() == len)?;
    }
    Some(())
}

pub(super) fn rounded_void_profile(b: &BrepBodyV2) -> bool {
    certify(b).is_some()
}
