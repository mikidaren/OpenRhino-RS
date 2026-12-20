//! Bounded certificate for an analytic sphere-pole seam between orthogonal
//! circular cylinders. No constructor metadata, display geometry, or point
//! sampling is part of this proof.
use super::*;
use std::f64::consts::FRAC_PI_2 as Q;

const ANGLE: ParameterRange = ParameterRange { min: 0., max: Q };
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        && b.faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Sphere { .. }))
        && b.faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Boundary {
    Line(Vec3, Vec3),
    Quarter {
        center: Vec3,
        first: Vec3,
        last: Vec3,
        radius: f64,
    },
}
impl Boundary {
    fn rev(self) -> Self {
        match self {
            Self::Line(a, b) => Self::Line(b, a),
            Self::Quarter {
                center,
                first,
                last,
                radius,
            } => Self::Quarter {
                center,
                first: last,
                last: first,
                radius,
            },
        }
    }
    fn ends(self) -> Option<(Vec3, Vec3)> {
        match self {
            Self::Line(a, b) => (finite(a) && finite(b) && a != b).then_some((a, b)),
            Self::Quarter {
                center,
                first,
                last,
                radius,
            } => Some((plus(center, first * radius)?, plus(center, last * radius)?)),
        }
    }
}

// Every authored coordinate is a binary64 dyadic. An error-free TwoSum
// rejects a rounded sum rather than "verifying" geometry after translation
// erased a sliver. All scale factors below multiply signed basis vectors.
fn add(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let q = s - a;
    let e = (a - (s - q)) + (b - q);
    (s.is_finite() && e == 0.).then_some(s)
}
fn plus(a: Vec3, b: Vec3) -> Option<Vec3> {
    Some(Vec3::new(add(a.x, b.x)?, add(a.y, b.y)?, add(a.z, b.z)?))
}
fn basis(p: Vec3) -> bool {
    [p.x.abs(), p.y.abs(), p.z.abs()]
        .iter()
        .filter(|&&x| x == 1.)
        .count()
        == 1
        && [p.x, p.y, p.z].iter().all(|&x| matches!(x, -1. | 0. | 1.))
}
fn chart(f: Plane) -> bool {
    finite(f.origin)
        && basis(f.x_axis)
        && basis(f.y_axis)
        && basis(f.normal)
        && f.x_axis.cross(f.y_axis) == f.normal
}
fn angle(a: f64) -> Option<i32> {
    (-8..=8).find(|&i| a == f64::from(i) * Q)
}
fn axis(x: Vec3, y: Vec3, i: i32) -> Vec3 {
    [x, y, -x, -y][i.rem_euclid(4) as usize]
}
fn quarter(c: Vec3, x: Vec3, y: Vec3, r: f64, a: f64, b: f64) -> Option<Boundary> {
    let (i, j) = (angle(a)?, angle(b)?);
    ((i - j).abs() == 1 && r.is_finite() && r > 0.).then_some(Boundary::Quarter {
        center: c,
        first: axis(x, y, i),
        last: axis(x, y, j),
        radius: r,
    })
}
fn master(e: &Edge, direction: Orientation) -> Option<Boundary> {
    let tr = match e.curve {
        Curve3D::Line { start, end } if e.domain == UNIT => Boundary::Line(start, end),
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } if e.domain == angles && chart(frame) && range(angles) => quarter(
            frame.origin,
            frame.x_axis,
            frame.y_axis,
            radius,
            angles.min,
            angles.max,
        )?,
        _ => return None,
    };
    Some(if direction == Orientation::Forward {
        tr
    } else {
        tr.rev()
    })
}
fn linear(pc: &PCurve2D) -> Option<(Uv, Uv)> {
    match *pc {
        PCurve2D::Line { start, end, domain } if domain == UNIT && start != end => {
            Some((start, end))
        }
        _ => None,
    }
}

fn within(f: &Face, p: Uv) -> bool {
    in_d(p[0], f.domain.u, 0.) && in_d(p[1], f.domain.v, 0.)
}
fn plane_at(p: Plane, uv: Uv) -> Option<Vec3> {
    plus(plus(p.origin, p.x_axis * uv[0])?, p.y_axis * uv[1])
}
fn planar_trace(f: &Face, fr: Plane, pc: &PCurve2D) -> Option<Boundary> {
    if let Some((a, b)) = linear(pc) {
        return (within(f, a) && within(f, b))
            .then(|| Some(Boundary::Line(plane_at(fr, a)?, plane_at(fr, b)?)))?;
    }
    let PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    } = *pc
    else {
        return None;
    };
    if !range(angles) {
        return None;
    }
    let (a, b) = if reversed {
        (angles.max, angles.min)
    } else {
        (angles.min, angles.max)
    };
    // A cardinal quarter's extrema in both plane axes are its endpoints.
    let cx = Vec3::new(1., 0., 0.);
    let cy = Vec3::new(0., 1., 0.);
    for i in [angle(a)?, angle(b)?] {
        let x = axis(cx, cy, i) * radius;
        if !within(f, [add(center[0], x.x)?, add(center[1], x.y)?]) {
            return None;
        }
    }
    quarter(plane_at(fr, center)?, fr.x_axis, fr.y_axis, radius, a, b)
}
fn cylinder_trace(f: &Face, fr: Plane, r: f64, step: Vec3, pc: &PCurve2D) -> Option<Boundary> {
    let (a, b) = linear(pc)?;
    if !(within(f, a) && within(f, b)) {
        return None;
    }
    let at = |v: f64| plus(fr.origin, step * v);
    if a[0] == b[0]
        && [0., Q].contains(&a[0])
        && [f.domain.v.min, f.domain.v.max].contains(&a[1])
        && [f.domain.v.min, f.domain.v.max].contains(&b[1])
    {
        let d = axis(fr.x_axis, fr.y_axis, angle(a[0])?) * r;
        Some(Boundary::Line(plus(at(a[1])?, d)?, plus(at(b[1])?, d)?))
    } else if a[1] == b[1] && [f.domain.v.min, f.domain.v.max].contains(&a[1]) {
        quarter(at(a[1])?, fr.x_axis, fr.y_axis, r, a[0], b[0])
    } else {
        None
    }
}
fn sphere_trace(f: &Face, fr: Plane, r: f64, pc: &PCurve2D) -> Option<Boundary> {
    let (a, b) = linear(pc)?;
    if !(within(f, a) && within(f, b)) {
        return None;
    }
    if a[0] == b[0] && [0., Q].contains(&a[0]) {
        quarter(
            fr.origin,
            axis(fr.x_axis, fr.y_axis, angle(a[0])?),
            fr.normal,
            r,
            a[1],
            b[1],
        )
    } else if a[1] == 0. && b[1] == 0. {
        quarter(fr.origin, fr.x_axis, fr.y_axis, r, a[0], b[0])
    } else {
        // A nontrivial UV run along v=pi/2 represents a point, never a
        // physical edge. Only the two meridians may incidentally reach it.
        None
    }
}
fn same_cycle(given: &[Boundary], expected: &[Boundary]) -> bool {
    given.len() == expected.len()
        && (0..given.len()).any(|j| {
            given
                .iter()
                .enumerate()
                .all(|(i, e)| *e == expected[(i + j) % given.len()])
        })
}

pub(super) fn certify(b: &BrepBodyV2, ln: &Links, t: f64) -> Check<()> {
    let not =
        || unsupported("finite spherical blend lacks an exact closed support and seam certificate");
    proof(b, ln, t).ok_or_else(not)
}

fn proof(b: &BrepBodyV2, ln: &Links, t: f64) -> Option<()> {
    if (
        b.faces.len(),
        b.edges.len(),
        b.coedges.len(),
        b.vertices.len(),
    ) != (7, 14, 28, 9)
    {
        return None;
    }
    let mut spheres = b.faces.iter().filter_map(|f| match f.surface {
        Surface3D::Sphere { frame, radius } => Some((f, frame, radius)),
        _ => None,
    });
    let (sf, s, r) = spheres.next()?;
    if spheres.next().is_some()
        || !chart(s)
        || !r.is_finite()
        || r <= t
        || sf.domain.u != ANGLE
        || sf.domain.v != ANGLE
        || sf.orientation != Orientation::Forward
    {
        return None;
    }
    let (q, x, z) = (s.x_axis, s.y_axis, s.normal);
    let mut cs = b.faces.iter().filter_map(|f| match f.surface {
        Surface3D::Cylinder { frame, radius } => Some((f, frame, radius)),
        _ => None,
    });
    let (vf, v, vr) = cs.next()?;
    let u = vf.domain.v.max;
    if cs.next().is_some()
        || vr != r
        || !u.is_finite()
        || u <= t
        || !chart(v)
        || [v.x_axis, v.y_axis, v.normal] != [q, x, z]
        || vf.domain.u != ANGLE
        || vf.domain.v.min != 0.
        || vf.orientation != Orientation::Forward
        || plus(v.origin, z * u)? != s.origin
    {
        return None;
    }
    let mut hs = b.faces.iter().filter_map(|f| match &f.surface {
        Surface3D::ExtrudedSurface {
            profile:
                Curve3D::Arc {
                    frame,
                    radius,
                    angles,
                },
            displacement,
        } => Some((f, *frame, *radius, *angles, *displacement)),
        _ => None,
    });
    let (hf, h, hr, ha, disp) = hs.next()?;
    let l = -disp.dot(x);
    if hs.next().is_some()
        || hr != r
        || !l.is_finite()
        || l <= t
        || disp != -x * l
        || !chart(h)
        || [h.x_axis, h.y_axis, h.normal] != [q, z, -x]
        || h.origin != s.origin
        || ha != ANGLE
        || hf.domain.u != ANGLE
        || hf.domain.v != UNIT
        || hf.orientation != Orientation::Forward
    {
        return None;
    }

    // In this signed orthogonal chart, x,z are axial directions and q
    // points away from a planar support. The material is exactly
    // { x>=0, z>=0, q>=0, q^2+max(0,x-L)^2+max(0,z-U)^2<=R^2 }.
    // It is connected, convex, and contains an open rectangular interior.
    // Every inequality piece below is checked once with outward winding;
    // normals on the two G1 seams are identical cylinder/sphere radial
    // vectors over their full arcs, not just at the poles or sample points.
    let c = s.origin;
    let a = plus(v.origin, disp)?;
    let a1 = plus(c, disp)?;
    let p = [
        plus(a, q * r)?,
        plus(v.origin, q * r)?,
        plus(v.origin, x * r)?,
        a,
        plus(a1, q * r)?,
        plus(c, q * r)?,
        plus(c, x * r)?,
        plus(a1, z * r)?,
        plus(c, z * r)?,
    ];
    for (i, &pos) in p.iter().enumerate() {
        if p[..i].contains(&pos) || b.vertices.iter().filter(|v| v.position == pos).count() != 1 {
            return None;
        }
    }
    let line = |i: usize, j: usize| Boundary::Line(p[i], p[j]);
    let arc = |center, first, last| Boundary::Quarter {
        center,
        first,
        last,
        radius: r,
    };
    let e = [
        line(0, 1),
        arc(v.origin, q, x),
        line(2, 3),
        line(3, 0),
        line(0, 4),
        line(1, 5),
        line(2, 6),
        line(3, 7),
        line(4, 5),
        arc(c, q, x),
        arc(a1, q, z),
        arc(c, q, z),
        arc(c, x, z),
        line(8, 7),
    ];
    let l0 = [e[3].rev(), e[2].rev(), e[1].rev(), e[0].rev()];
    let l1 = [e[4], e[10], e[7].rev(), e[3]];
    let l2 = [e[0], e[5], e[8].rev(), e[4].rev()];
    let l3 = [e[7], e[13].rev(), e[12].rev(), e[6].rev(), e[2]];
    let l4 = [e[1], e[6], e[9].rev(), e[5].rev()];
    let l5 = [e[8], e[11], e[13], e[10].rev()];
    let l6 = [e[9], e[12], e[11].rev()];
    let mut seen = [false; 7];
    for (i, f) in b.faces.iter().enumerate() {
        let [li] = ln.face_rings[i].as_slice() else {
            return None;
        };
        if !f.inner_loops.is_empty() {
            return None;
        }
        let (role, by): (usize, &[Boundary]) = match f.surface {
            Surface3D::Plane { frame } if chart(frame) => {
                let n = if f.orientation == Orientation::Forward {
                    frame.normal
                } else {
                    -frame.normal
                };
                let relevant = |d: Vec3, o: Vec3| {
                    if n == d {
                        plus(frame.origin, -o).is_some_and(|a| a.dot(n) == 0.)
                    } else {
                        false
                    }
                };
                if relevant(-z, v.origin) {
                    (0, &l0)
                } else if relevant(-x, a) {
                    (1, &l1)
                } else if relevant(q, p[0]) {
                    (2, &l2)
                } else if relevant(-q, v.origin) {
                    (3, &l3)
                } else {
                    return None;
                }
            }
            Surface3D::Cylinder { .. } => (4, &l4),
            Surface3D::ExtrudedSurface { .. } => (5, &l5),
            Surface3D::Sphere { .. } => (6, &l6),
            _ => return None,
        };
        if std::mem::replace(&mut seen[role], true) || ln.rings[*li].len() != by.len() {
            return None;
        }
        let mut actual = Vec::with_capacity(by.len());
        for &ci in &ln.rings[*li] {
            let co = &b.coedges[ci];
            let ed = &b.edges[ln.edge_of[ci]];
            let tr = match f.surface {
                Surface3D::Plane { frame } => planar_trace(f, frame, &co.pcurve),
                Surface3D::Cylinder { .. } => cylinder_trace(f, v, r, z, &co.pcurve),
                Surface3D::ExtrudedSurface { .. } => {
                    let (s, e) = linear(&co.pcurve)?;
                    // With unit displacement parameters there is no free
                    // non-cardinal multiplication in an admitted boundary.
                    if ![0., 1.].contains(&s[1]) || ![0., 1.].contains(&e[1]) {
                        return None;
                    }
                    cylinder_trace(f, h, r, disp, &co.pcurve)
                }
                Surface3D::Sphere { .. } => sphere_trace(f, s, r, &co.pcurve),
                _ => None,
            }?;
            let (start, end) = ln.directed(b, ci);
            if master(ed, co.orientation)? != tr
                || tr.ends()? != (b.vertices[start].position, b.vertices[end].position)
            {
                return None;
            }
            actual.push(tr);
        }
        if !same_cycle(&actual, by) {
            return None;
        }
    }
    let volume = (u * (l * r + Q * r * r * 0.5)) + Q * l * r * r * 0.5 + Q * r * r * r / 3.;
    (seen.into_iter().all(|v| v) && volume.is_finite() && volume > 0.).then_some(())
}

#[cfg(test)]
#[path = "sphere_seam_tests.rs"]
mod tests;
