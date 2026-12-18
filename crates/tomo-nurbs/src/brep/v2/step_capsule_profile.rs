//! Exact admission for a hole-free, tangent two-semicircle capsule.
use super::*;
use crate::brep::v2::step_rounded_void_cert::{line, local, swept_chart, Corner};
use std::f64::consts::{PI, TAU};

type Uses<'a> = Vec<(&'a Coedge, &'a Edge)>;
type Cap<'a> = ([Corner; 2], [&'a Edge; 4], [&'a VertexId; 4], Plane);

fn need(x: bool) -> Option<()> {
    x.then_some(())
}

// TwoSum: a round-trip equality after addition is not enough to establish
// tangency in the stored geometric model. Reject a hidden nonzero residual.
fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    if !s.is_finite() {
        return None;
    }
    let bv = s - a;
    let err = (a - (s - bv)) + (b - bv);
    (err == 0.).then_some(s)
}

fn cap<'a>(face: &Face, frame: Plane, uses: &[(&'a Coedge, &'a Edge)]) -> Option<Cap<'a>> {
    need(uses.len() == 4)?;
    // The canonical support frame is independent of the face's winding.
    need(
        frame.x_axis == Vec3::unit_x()
            && frame.y_axis == Vec3::unit_y()
            && frame.normal == Vec3::unit_z()
            && frame.origin.x == 0.
            && frame.origin.y == 0.,
    )?;
    let top = face.orientation == Orientation::Forward;
    let mut corners = [None; 2];
    let mut edges = [None; 4];
    let mut vertices = [None; 4];
    for &(c, e) in uses {
        if let PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } = c.pcurve
        {
            let i = if angles == (ParameterRange { min: PI, max: TAU }) {
                0
            } else if angles == (ParameterRange { min: 0., max: PI }) {
                1
            } else {
                return None;
            };
            let expected = Curve3D::Arc {
                frame: Plane {
                    origin: frame.point_at(center[0], center[1]),
                    ..frame
                },
                radius,
                angles,
            };
            need(
                radius > 0.
                    && c.orientation == face.orientation
                    && reversed != top
                    && e.curve == expected
                    && e.domain == angles,
            )?;
            need(
                corners[i]
                    .replace(Corner {
                        center,
                        radius,
                        u: angles,
                    })
                    .is_none(),
            )?;
            edges[i * 2] = Some(e);
        }
    }
    let cs = [corners[0]?, corners[1]?];
    let [x, south] = cs[0].center;
    let [nx, north] = cs[1].center;
    let r = cs[0].radius;
    need(x == nx && south < north && r == cs[1].radius)?;
    // Phase slots 0 and 2π name distinct chart endpoints at the same XY.
    let west = exact_sum(x, -r)?;
    let east = exact_sum(x, r)?;
    let ymin = exact_sum(south, -r)?;
    let ymax = exact_sum(north, r)?;
    let point = [[west, south], [east, south], [east, north], [west, north]];
    need(
        point[0][0] < point[1][0]
            && face.domain
                == (SurfaceDomain {
                    u: ParameterRange {
                        min: west,
                        max: east,
                    },
                    v: ParameterRange {
                        min: ymin,
                        max: ymax,
                    },
                }),
    )?;
    for &(c, e) in uses {
        let i = if edges[0].is_some_and(|a| a.id == e.id) {
            0
        } else if edges[2].is_some_and(|a| a.id == e.id) {
            2
        } else {
            let (a, z) = line(c, e)?;
            let k = [1, 3].into_iter().find(|&k| {
                let j = (k + 1) % 4;
                if top {
                    a == point[k] && z == point[j]
                } else {
                    a == point[j] && z == point[k]
                }
            })?;
            need(edges[k].replace(e).is_none() && c.orientation == face.orientation)?;
            let Curve3D::Line { start, end } = e.curve else {
                return None;
            };
            let p = point[k];
            let q = point[(k + 1) % 4];
            need(start == frame.point_at(p[0], p[1]) && end == frame.point_at(q[0], q[1]))?;
            k
        };
        for (j, v) in [(i, &e.start), ((i + 1) % 4, &e.end)] {
            need(vertices[j].is_none_or(|id| id == v))?;
            vertices[j] = Some(v);
        }
    }
    Some((
        cs,
        [edges[0]?, edges[1]?, edges[2]?, edges[3]?],
        [vertices[0]?, vertices[1]?, vertices[2]?, vertices[3]?],
        frame,
    ))
}

pub(super) fn certify(b: &BrepBodyV2) -> Option<()> {
    let [shell] = b.shells.as_slice() else {
        return None;
    };
    need(
        shell.kind == ShellKind::Outer
            && (
                b.faces.len(),
                b.loops.len(),
                b.coedges.len(),
                b.edges.len(),
                b.vertices.len(),
            ) == (6, 6, 24, 12, 8)
            && b.vertices.iter().all(|v| local(v.position)),
    )?;
    let loops: HashMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: HashMap<_, _> = b.coedges.iter().map(|e| (&e.id, e)).collect();
    let edges: HashMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let vertices: HashMap<_, _> = b.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let uses = |f: &Face| -> Option<Uses<'_>> {
        need(f.inner_loops.is_empty())?;
        let l = loops.get(f.outer_loop.as_ref()?)?;
        need(l.coedges.len() == 4)?;
        l.coedges
            .iter()
            .map(|id| {
                let &c = coedges.get(id)?;
                Some((c, *edges.get(&c.edge)?))
            })
            .collect()
    };
    let mut caps = [None; 2];
    let mut walls = Vec::with_capacity(4);
    for f in &b.faces {
        let u = uses(f)?;
        if let Surface3D::Plane { frame } = f.surface {
            if frame.normal == Vec3::unit_z() {
                let i = usize::from(f.orientation == Orientation::Forward);
                need(caps[i].replace(cap(f, frame, &u)?).is_none())?;
                continue;
            }
        }
        walls.push((f, u));
    }
    let [Some(lo), Some(hi)] = caps else {
        return None;
    };
    certify_caps(lo, hi, &walls, &vertices)
}

pub(in crate::brep::v2) struct CapsuleCap<'a, 'w> {
    pub face: &'a Face,
    pub frame: Plane,
    pub uses: &'w [(&'a Coedge, &'a Edge)],
}

pub(in crate::brep::v2) fn certify_outer<'a>(
    base: CapsuleCap<'a, '_>,
    top: CapsuleCap<'a, '_>,
    walls: &[(&'a Face, Uses<'a>)],
    vertices: &HashMap<&'a VertexId, Vec3>,
) -> Option<()> {
    need(
        base.face.orientation == Orientation::Reversed
            && top.face.orientation == Orientation::Forward,
    )?;
    certify_caps(
        cap(base.face, base.frame, base.uses)?,
        cap(top.face, top.frame, top.uses)?,
        walls,
        vertices,
    )
}

fn certify_caps<'a>(
    lo: Cap<'a>,
    hi: Cap<'a>,
    walls: &[(&'a Face, Uses<'a>)],
    vertices: &HashMap<&'a VertexId, Vec3>,
) -> Option<()> {
    let d = Vec3::new(0., 0., exact_sum(hi.3.origin.z, -lo.3.origin.z)?);
    need(lo.0 == hi.0 && d.z > 0. && walls.len() == 4)?;
    for e in lo.1.iter().chain(&hi.1) {
        if let Curve3D::Line { start, end } = e.curve {
            need(&start == vertices.get(&e.start)? && &end == vertices.get(&e.end)?)?;
        }
    }
    for i in 0..4 {
        let p = *vertices.get(lo.2[i])?;
        need(p + d == *vertices.get(hi.2[i])?)?;
    }
    let mut seen = [false; 4];
    let mut rails = [None; 4];
    let mut rail_counts = [0; 4];
    for &(f, ref u) in walls {
        need(u.len() == 4)?;
        let mut level = [None; 2];
        let mut rs = Vec::with_capacity(2);
        for (j, &(c, e)) in u.iter().enumerate() {
            if let Some(i) = lo.1.iter().position(|a| a.id == e.id) {
                need(level[0].replace((i, j, c)).is_none())?;
            } else if let Some(i) = hi.1.iter().position(|a| a.id == e.id) {
                need(level[1].replace((i, j, c)).is_none())?;
            } else {
                let k = (0..4).find(|&k| &e.start == lo.2[k] && &e.end == hi.2[k])?;
                let start = *vertices.get(lo.2[k])?;
                let end = *vertices.get(hi.2[k])?;
                need(e.curve == (Curve3D::Line { start, end }) && e.domain == UNIT)?;
                need(rails[k].is_none_or(|x| x == &e.id))?;
                rails[k] = Some(&e.id);
                rail_counts[k] += 1;
                rs.push((k, c));
            }
        }
        let [Some((i, j, base)), Some((k, l, top))] = level else {
            return None;
        };
        need(i == k && (j + 2) % 4 == l && !std::mem::replace(&mut seen[i], true))?;
        let next = (i + 1) % 4;
        need(rs.len() == 2 && rs.iter().any(|r| r.0 == i) && rs.iter().any(|r| r.0 == next))?;
        if i % 2 == 0 {
            swept_chart(f, u, lo.3, d, lo.0[i / 2])?;
            let a = lo.0[i / 2].u;
            let check = |c: &Coedge, start: [f64; 2], end: [f64; 2]| {
                let (start, end) = if c.orientation == Orientation::Forward {
                    (start, end)
                } else {
                    (end, start)
                };
                need(
                    c.pcurve
                        == (PCurve2D::Line {
                            start,
                            end,
                            domain: UNIT,
                        }),
                )
            };
            // No reflected chart, nor equivalent +2π edge parameters.
            check(base, [a.min, 0.], [a.max, 0.])?;
            check(top, [a.min, 1.], [a.max, 1.])?;
            for (k, c) in rs {
                let x = if k == i { a.min } else { a.max };
                check(c, [x, 0.], [x, 1.])?;
            }
        } else {
            let Surface3D::Plane { frame } = f.surface else {
                return None;
            };
            let side = if i == 1 { 1. } else { -1. };
            let p = *vertices.get(lo.2[i])?;
            need(
                f.orientation == Orientation::Forward
                    && frame.normal == Vec3::unit_x() * side
                    && frame.x_axis == Vec3::unit_y() * side
                    && frame.y_axis == Vec3::unit_z()
                    && frame.origin.x == p.x,
            )?;
        }
    }
    need(seen == [true; 4] && rail_counts == [2; 4])
}

#[cfg(test)]
#[path = "step_capsule_profile_tests.rs"]
mod tests;
