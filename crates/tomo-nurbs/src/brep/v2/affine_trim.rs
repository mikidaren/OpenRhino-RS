//! Separate certificate for an open polygon-trimmed, degree-elevated affine surface.
//! No reconstructed surface or planar coordinate system is persisted by this module.
use super::{BrepBodyV2, Face, PCurve2D, ParameterRange, RigidPlacement, ShellKind, Surface3D};
use crate::NurbsSurface;
use tomo_geom::{Plane, Vec3};

pub(super) struct Chart {
    pub(super) frame: Plane,
    u: ParameterRange,
    v: ParameterRange,
    pub(super) du: Vec3,
    pub(super) dv: Vec3,
}

impl Chart {
    pub(super) fn exact_lift(&self, uv: [f64; 2]) -> Option<Vec3> {
        let fraction = |p: f64, r: ParameterRange| {
            let n = exact_sum(p, -r.min)?;
            let d = exact_sum(r.max, -r.min)?;
            let t = n / d;
            (exact_product(t, d)? == n).then_some(t)
        };
        let [u, v] = [fraction(uv[0], self.u)?, fraction(uv[1], self.v)?];
        let origin = parts(self.frame.origin);
        let du = parts(self.du);
        let dv = parts(self.dv);
        let lift = |i: usize| {
            exact_sum(
                exact_sum(origin[i], exact_product(u, du[i])?)?,
                exact_product(v, dv[i])?,
            )
        };
        Some(Vec3::new(lift(0)?, lift(1)?, lift(2)?))
    }

    pub(super) fn local(&self, q: [f64; 2]) -> [f64; 2] {
        let d = self.du * ((q[0] - self.u.min) / (self.u.max - self.u.min))
            + self.dv * ((q[1] - self.v.min) / (self.v.max - self.v.min));
        [d.dot(self.frame.x_axis), d.dot(self.frame.y_axis)]
    }
}

fn parts(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

// Compare the rounded sum *and* its exact residual. Merely comparing a
// rounded midpoint can silently admit half-ULP departures from affinity.
fn sum(a: f64, b: f64) -> Option<(f64, f64)> {
    let s = a + b;
    let t = s - a;
    let e = (a - (s - t)) + (b - t);
    (s.is_finite() && e.is_finite()).then_some((s, e))
}

fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let (s, e) = sum(a, b)?;
    (e == 0.).then_some(s)
}

fn exact_product(a: f64, b: f64) -> Option<f64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    if a == 0. || b == 0. {
        return Some(0.);
    }
    let p = a * b;
    // A product of binary64 significands can have 106 bits. Keep its
    // residual lattice above subnormal underflow before relying on FMA.
    let floor = f64::MIN_POSITIVE * 72_057_594_037_927_936.;
    (p.is_finite() && p.abs() >= floor && a.mul_add(b, -p) == 0.).then_some(p)
}

fn equal_sums(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> bool {
    let a = parts(a);
    let b = parts(b);
    let c = parts(c);
    let d = parts(d);
    (0..3).all(|i| sum(a[i], b[i]).is_some_and(|s| Some(s) == sum(c[i], d[i])))
}

fn exact_difference(a: Vec3, b: Vec3) -> Option<Vec3> {
    let a = parts(a);
    let b = parts(b);
    let (x, ex) = sum(a[0], -b[0])?;
    let (y, ey) = sum(a[1], -b[1])?;
    let (z, ez) = sum(a[2], -b[2])?;
    (ex == 0. && ey == 0. && ez == 0.).then_some(Vec3::new(x, y, z))
}

pub(super) fn quadratic(surface: &NurbsSurface) -> Option<Chart> {
    let s = surface;
    if (s.degree_u, s.num_u, s.degree_v, s.num_v) != (2, 3, 2, 3) || s.control_points.len() != 9 {
        return None;
    }
    let knots = |k: &[f64]| {
        let [a, b, c, d, e, f] = k else {
            return None;
        };
        (a == b && b == c && d == e && e == f && a < d && (d - a).is_finite())
            .then_some(ParameterRange { min: *a, max: *d })
    };
    let (u, v) = (knots(&s.knots_u)?, knots(&s.knots_v)?);
    let p = &s.control_points;
    let w = p[0].weight;
    if !(1e-250..=1e250).contains(&w)
        || p.iter().any(|q| {
            q.weight != w
                || !parts(q.pos).iter().all(|x| x.is_finite())
                || parts(q.pos * w)
                    .iter()
                    .any(|x| !x.is_finite() || x.abs() > f64::MAX / 16.)
        })
    {
        return None;
    }
    let at = |i: usize, j: usize| p[i * 3 + j].pos;
    for i in 0..3 {
        if !equal_sums(at(i, 0), at(i, 2), at(i, 1), at(i, 1))
            || !equal_sums(at(0, i), at(2, i), at(1, i), at(1, i))
        {
            return None;
        }
    }
    if !equal_sums(at(0, 0), at(2, 2), at(2, 0), at(0, 2)) {
        return None;
    }
    let origin = at(0, 0);
    let du = exact_difference(at(2, 0), origin)?;
    let dv = exact_difference(at(0, 2), origin)?;
    let x = du.normalize();
    let n = x.cross(dv).normalize();
    let frame = Plane {
        origin,
        x_axis: x,
        y_axis: n.cross(x),
        normal: n,
    };
    RigidPlacement::try_from(frame).ok()?;
    Some(Chart {
        frame,
        u,
        v,
        du,
        dv,
    })
}

pub(super) fn open_with_hole(b: &BrepBodyV2, f: &Face) -> Option<Chart> {
    if b.shells.len() != 1
        || b.faces.len() != 1
        || b.shells[0].kind != ShellKind::Open
        || f.inner_loops.is_empty()
        || b.coedges
            .iter()
            .any(|c| !matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        return None;
    }
    let Surface3D::NurbsSurface { surface } = &f.surface else {
        return None;
    };
    let plane = quadratic(surface)?;
    (f.domain.u == plane.u && f.domain.v == plane.v).then_some(plane)
}
