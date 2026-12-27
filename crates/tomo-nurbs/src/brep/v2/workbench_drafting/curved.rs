//! Projection on native face supports. Analytic quadrics use ray and tangent-cone
//! roots; other parametric faces are evaluated in their own trimmed UV domain.
//! The sampled polylines are drawing output only, never replacement B-Rep faces.
use super::super::{
    stable_angle::{atan2, sin_cos},
    Face, PCurve2D,
};
use super::*;
use geometry::world;
use std::f64::consts::TAU;
type UV = [f64; 2];
#[cfg(test)]
#[path = "curved_tests.rs"]
mod tests;

// Column basis in world metres, including the definition and authored placement.
#[derive(Clone, Copy)]
struct Basis {
    o: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
    rx: Vec3,
    ry: Vec3,
    rz: Vec3,
}
fn linear(m: &DrawingTransform, p: Vec3) -> Vec3 {
    let a = |i: usize| m[i][0] * p.x + m[i][1] * p.y + m[i][2] * p.z;
    Vec3::new(a(0), a(1), a(2))
}
impl Basis {
    fn new(m: &DrawingTransform, f: Plane) -> R<Self> {
        let (x, y, z) = (
            linear(m, f.x_axis),
            linear(m, f.y_axis),
            linear(m, f.normal),
        );
        let d = x.dot(y.cross(z));
        if d == 0. || !d.is_finite() {
            return Err(BrepV2Error::InvalidParameter {
                field: "Make2D",
                reason: "A singular occurrence cannot place this face.".into(),
            });
        }
        Ok(Self {
            o: world(m, f.origin),
            x,
            y,
            z,
            rx: y.cross(z) * (1. / d),
            ry: z.cross(x) * (1. / d),
            rz: x.cross(y) * (1. / d),
        })
    }
    fn p(&self, a: Vec3) -> Vec3 {
        self.o + self.x * a.x + self.y * a.y + self.z * a.z
    }
    fn dir(&self, a: Vec3) -> Vec3 {
        Vec3::new(a.dot(self.rx), a.dot(self.ry), a.dot(self.rz))
    }
    fn local(&self, a: Vec3) -> Vec3 {
        self.dir(a - self.o)
    }
}
#[derive(Clone, Copy)]
enum Quad {
    Sphere(f64),
    Cylinder(f64),
    Cone(f64),
}
impl Quad {
    fn weights(self) -> (f64, f64) {
        match self {
            Self::Sphere(r) => (1., r * r),
            Self::Cylinder(r) => (0., r * r),
            Self::Cone(k) => (-k * k, 0.),
        }
    }
    fn dot(self, a: Vec3, b: Vec3) -> f64 {
        let (z, _) = self.weights();
        a.x * b.x + a.y * b.y + z * a.z * b.z
    }
    fn value(self, p: Vec3) -> f64 {
        self.dot(p, p) - self.weights().1
    }
}
fn roots(a: f64, b: f64, c: f64) -> Vec<f64> {
    // a t² + b t + c; keep scales independent of the units of t.
    if a == 0. {
        return if b == 0. { vec![] } else { vec![-c / b] };
    }
    let d = b * b - 4. * a * c;
    let bound = 32. * f64::EPSILON * (b * b + (4. * a * c).abs());
    if d < -bound {
        return vec![];
    }
    if d.abs() <= bound {
        return vec![-b / (2. * a)];
    }
    let q = -0.5 * (b + d.sqrt().copysign(b));
    if q == 0. {
        vec![0.]
    } else {
        vec![q / a, c / q]
    }
}
fn poly_ring(body: &BrepBodyV2, id: &super::super::LoopId) -> Vec<UV> {
    let mut p = vec![];
    if let Some(r) = body.loops.iter().find(|x| x.id == *id) {
        for id in &r.coedges {
            if let Some(c) = body.coedges.iter().find(|x| x.id == *id) {
                match &c.pcurve {
                    PCurve2D::Line { start, end, .. } => {
                        p.push(*start);
                        p.push(*end);
                    }
                    PCurve2D::Arc {
                        center,
                        radius,
                        angles,
                        reversed,
                    } => {
                        let n = (((angles.max - angles.min).abs() / 0.04).ceil() as usize).max(4);
                        for j in 0..=n {
                            let t = j as f64 / n as f64;
                            let a = if *reversed {
                                angles.max + (angles.min - angles.max) * t
                            } else {
                                angles.min + (angles.max - angles.min) * t
                            };
                            let (s, c) = sin_cos(a);
                            p.push([center[0] + radius * c, center[1] + radius * s]);
                        }
                    }
                    PCurve2D::NurbsCurve {
                        knots,
                        control_points,
                        degree,
                        domain,
                    } => {
                        let poly = crate::NurbsCurve {
                            degree: *degree,
                            knots: knots.clone(),
                            control_points: control_points
                                .iter()
                                .map(|w| {
                                    crate::ControlPoint::new(
                                        Vec3::new(w.position[0], w.position[1], 0.),
                                        w.weight,
                                    )
                                })
                                .collect(),
                            closed: false,
                        };
                        let n = control_points.len().saturating_mul(8).max(32);
                        for j in 0..=n {
                            let z = poly.evaluate(
                                domain.min + (domain.max - domain.min) * j as f64 / n as f64,
                            );
                            p.push([z.x, z.y]);
                        }
                    }
                }
            }
        }
    }
    p.dedup();
    if p.len() > 1 && p.first() == p.last() {
        p.pop();
    }
    p
}
fn in_poly(p: UV, r: &[UV]) -> bool {
    if r.len() < 3 {
        return true;
    }
    let mut inside = false;
    for (a, b) in r.iter().zip(r.iter().cycle().skip(1)).take(r.len()) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let (px, py) = (p[0] - a[0], p[1] - a[1]);
        if (dx * py - dy * px).abs() <= 1e-9 * (dx.abs() + dy.abs())
            && px * (p[0] - b[0]) + py * (p[1] - b[1]) <= 1e-16
        {
            return true;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + dx * py / dy {
            inside = !inside
        }
    }
    inside
}
fn angle_at(u: f64, d: ParameterRange) -> f64 {
    if u >= d.min - 1e-9 && u <= d.max + 1e-9 {
        u
    } else {
        u + TAU * ((0.5 * (d.min + d.max) - u) / TAU).round()
    }
}
fn range(t: f64, d: ParameterRange) -> bool {
    t >= d.min - 1e-9 && t <= d.max + 1e-9
}
fn axes(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.z.abs() < 0.8 {
        Vec3::unit_z()
    } else {
        Vec3::unit_y()
    };
    let x = a.cross(n).normalize();
    (x, n.cross(x))
}
fn visible_side(s: Option<Plane>, p: Vec3) -> bool {
    s.is_none_or(|c| (p - c.origin).dot(c.normal) <= 1e-9)
}
// For quadric event construction use the ray toward the camera in local coordinates.
pub(super) struct CurvedFace<'a> {
    f: &'a Face,
    m: DrawingTransform,
    base: Basis,
    q: Option<Quad>,
    camera: DrawingCamera,
    section: Option<Plane>,
    outer: Vec<UV>,
    holes: Vec<Vec<UV>>,
    cells: Vec<Cell>,
}
#[derive(Clone, Copy)]
struct Cell {
    a: UV,
    b: UV,
    lo: [f64; 2],
    hi: [f64; 2],
}
impl<'a> CurvedFace<'a> {
    pub(super) fn new(
        body: &'a BrepBodyV2,
        f: &'a Face,
        m: DrawingTransform,
        camera: DrawingCamera,
        section: Option<Plane>,
    ) -> R<Self> {
        let (s, q) = match f.surface {
            Surface3D::Sphere { frame, radius } => (frame, Some(Quad::Sphere(radius))),
            Surface3D::Cylinder { frame, radius } => (frame, Some(Quad::Cylinder(radius))),
            Surface3D::Torus { frame, .. } => (frame, None),
            Surface3D::Cone {
                apex_frame,
                semi_angle,
            } => {
                let (s, c) = sin_cos(semi_angle);
                (apex_frame, Some(Quad::Cone(s / c)))
            }
            _ => (Plane::xy(), None),
        };
        let mut this = Self {
            f,
            m,
            base: Basis::new(&m, s)?,
            q,
            camera,
            section,
            outer: f
                .outer_loop
                .as_ref()
                .map_or_else(Vec::new, |r| poly_ring(body, r)),
            holes: f.inner_loops.iter().map(|r| poly_ring(body, r)).collect(),
            cells: vec![],
        };
        if q.is_none() {
            this.cells = this.param_cells();
        }
        Ok(this)
    }
    fn trimmed(&self, p: UV) -> bool {
        let d = self.f.domain;
        range(p[0], d.u)
            && range(p[1], d.v)
            && in_poly(p, &self.outer)
            && !self.holes.iter().any(|r| in_poly(p, r))
    }
    fn quad_uv(&self, q: Quad, p: Vec3) -> UV {
        let v = match q {
            Quad::Sphere(_) => atan2(p.z, (p.x * p.x + p.y * p.y).sqrt()),
            _ => p.z,
        };
        [angle_at(atan2(p.y, p.x), self.f.domain.u), v]
    }
    fn quad_trim(&self, q: Quad, p: Vec3) -> bool {
        self.trimmed(self.quad_uv(q, p))
    }
    fn eye(&self) -> Option<Vec3> {
        self.camera
            .focal_distance
            .map(|f| self.camera.origin + self.camera.toward_viewer * f)
    }
    fn ray(&self, p: Vec3) -> (Vec3, f64) {
        let v = self.eye().map_or(self.camera.toward_viewer, |e| e - p);
        (
            v.normalize(),
            if self.eye().is_some() {
                v.length()
            } else {
                f64::INFINITY
            },
        )
    }
    pub(super) fn occludes(&self, p: Vec3) -> bool {
        let (dir, end) = self.ray(p);
        if dir.length() == 0. {
            return false;
        }
        if let Surface3D::Torus {
            major_radius: r,
            minor_radius: t,
            ..
        } = self.f.surface
        {
            let o = self.base.local(p);
            let d = self.base.dir(dir);
            return torus_roots(o, d, r, t).into_iter().any(|x| {
                let w = o + d * x;
                let uv = [
                    angle_at(atan2(w.y, w.x), self.f.domain.u),
                    angle_at(
                        atan2(w.z, (w.x * w.x + w.y * w.y).sqrt() - r),
                        self.f.domain.v,
                    ),
                ];
                x > 1e-8 && x < end && self.trimmed(uv) && visible_side(self.section, p + dir * x)
            });
        }
        if let Some(q) = self.q {
            let h = self.base.local(p);
            let d = self.base.dir(dir);
            return roots(q.dot(d, d), 2. * q.dot(h, d), q.value(h))
                .into_iter()
                .any(|t| {
                    // A tangent root at the origin of the ray is not an occluder.
                    t > 1e-8
                        && t < end
                        && self.quad_trim(q, h + d * t)
                        && visible_side(self.section, p + dir * t)
                });
        }
        self.param_hit(p, dir, end)
    }
    pub(super) fn events(&self, a: Vec3, b: Vec3, ev: &mut Vec<f64>) {
        if let Surface3D::Torus {
            major_radius: r,
            minor_radius: t,
            ..
        } = self.f.surface
        {
            ev.extend(
                torus_roots(self.base.local(a), self.base.dir(b - a), r, t)
                    .into_iter()
                    .filter(|t| *t > 0. && *t < 1.),
            );
            return;
        }
        if let Some(q) = self.q {
            let aa = self.base.local(a);
            let v = self.base.dir(b - a);
            let mut add = |ts: Vec<f64>| ev.extend(ts.into_iter().filter(|t| *t > 0. && *t < 1.));
            add(roots(q.dot(v, v), 2. * q.dot(aa, v), q.value(aa)));
            // Silhouette tangencies: the discriminant is quadratic in segment parameter
            // even in perspective when the fixed camera is the common ray origin.
            let (p, d, k, c) = if let Some(e) = self.eye() {
                let o = self.base.local(e);
                let p = aa - o;
                (p, o, q.value(o), q.dot(p, p))
            } else {
                let d = self.base.dir(self.camera.toward_viewer);
                (aa, d, q.dot(d, d), q.value(aa))
            };
            let (l0, l1) = (q.dot(p, d), q.dot(v, d));
            add(roots(
                l1 * l1 - k * q.dot(v, v),
                2. * (l0 * l1 - k * q.dot(p, v)),
                l0 * l0 - k * c,
            ));
        } else {
            // Find 3-D source/face crossings (depth changes can occur strictly
            // inside a projected silhouette). Intersect the finite source segment.
            let d = b - a;
            let length = d.length();
            if length <= 0. {
                return;
            }
            self.param_intersections(
                a,
                d * (1. / length),
                |t, _| {
                    if t > 0. && t < length {
                        ev.push(t / length)
                    }
                    false
                },
                if self.camera.near_margin(a) > 0. && self.camera.near_margin(b) > 0. {
                    Some((self.camera.project(a), self.camera.project(b)))
                } else {
                    None
                },
            );
        }
    }
    fn ring(&self, centre: Vec3, x: Vec3, y: Vec3, q: Quad) -> Vec<Vec<Vec3>> {
        let radius = (self.base.p(centre + x) - self.base.p(centre))
            .length()
            .max((self.base.p(centre + y) - self.base.p(centre)).length());
        let n = ((std::f64::consts::PI * (radius / (2. * 0.00005)).sqrt()).ceil() as usize)
            .clamp(64, 4096);
        let pt = |t: f64| {
            let (s, c) = sin_cos(t);
            centre + x * c + y * s
        };
        self.sample_spans(n, 0., TAU, pt, q)
    }
    fn sample_spans(
        &self,
        n: usize,
        lo: f64,
        hi: f64,
        pt: impl Fn(f64) -> Vec3,
        q: Quad,
    ) -> Vec<Vec<Vec3>> {
        let ok = |v: Vec3| self.quad_trim(q, v);
        let mut groups = vec![];
        let mut current = vec![];
        let mut a = lo;
        let mut v = pt(a);
        let mut yes = ok(v);
        if yes {
            current.push(self.base.p(v));
        }
        for i in 1..=n {
            let b = lo + (hi - lo) * i as f64 / n as f64;
            let w = pt(b);
            let now = ok(w);
            if now != yes {
                let (mut l, mut r) = (a, b);
                for _ in 0..36 {
                    let h = (l + r) * 0.5;
                    if ok(pt(h)) == yes {
                        l = h
                    } else {
                        r = h
                    }
                }
                let edge = self.base.p(pt((l + r) * 0.5));
                current.push(edge);
                if yes && current.len() > 1 {
                    groups.push(std::mem::take(&mut current))
                }
            }
            if now {
                current.push(self.base.p(w))
            }
            a = b;
            v = w;
            yes = ok(v);
        }
        if current.len() > 1 {
            groups.push(current)
        }
        groups
    }
    pub(super) fn contours(&self) -> Vec<Vec<Vec3>> {
        let Some(q) = self.q else {
            return self.param_isolines(false);
        };
        let eye = self.eye().map(|e| self.base.local(e));
        let direction = self.base.dir(self.camera.toward_viewer);
        let n = eye.unwrap_or(direction);
        match q {
            Quad::Sphere(r) => {
                let distance = n.length();
                if distance == 0. || eye.is_some() && distance <= r {
                    return vec![];
                }
                let w = n.normalize();
                let h = if eye.is_some() { r * r / distance } else { 0. };
                let rad = (r * r - h * h).max(0.).sqrt();
                let (x, y) = axes(w);
                self.ring(w * h, x * rad, y * rad, q)
            }
            Quad::Cylinder(r) | Quad::Cone(r) => {
                let l = (n.x * n.x + n.y * n.y).sqrt();
                if l == 0. {
                    return vec![];
                }
                let h = match q {
                    Quad::Cylinder(_) => {
                        if eye.is_some() {
                            r
                        } else {
                            0.
                        }
                    }
                    Quad::Cone(k) => k * n.z,
                    _ => unreachable!(),
                };
                if h.abs() > l {
                    return vec![];
                }
                let c = h / l;
                let s = (1. - c * c).max(0.).sqrt();
                let (x, y) = (n.x / l, n.y / l);
                [-1., 1.]
                    .into_iter()
                    .flat_map(|sign| {
                        let (x, y) = (x * c - sign * y * s, y * c + sign * x * s);
                        let d = self.f.domain.v;
                        let radial = |v| if matches!(q, Quad::Cone(_)) { r * v } else { r };
                        self.sample_spans(
                            if self.outer.len() <= 4 && self.holes.is_empty() {
                                1
                            } else {
                                64
                            },
                            d.min,
                            d.max,
                            |v| Vec3::new(x * radial(v), y * radial(v), v),
                            q,
                        )
                    })
                    .collect()
            }
        }
    }
    pub(super) fn sections(&self) -> Vec<Vec<Vec3>> {
        let Some(s) = self.section else { return vec![] };
        let Some(q) = self.q else {
            return self.param_isolines(true);
        };
        let n = Vec3::new(
            self.base.x.dot(s.normal),
            self.base.y.dot(s.normal),
            self.base.z.dot(s.normal),
        );
        let h = (s.origin - self.base.o).dot(s.normal);
        match q {
            Quad::Sphere(r) => {
                let len = n.length();
                let d = h / len;
                if d.abs() >= r {
                    return vec![];
                };
                let norm = n * (1. / len);
                let (x, y) = axes(norm);
                let rad = (r * r - d * d).sqrt();
                self.ring(norm * d, x * rad, y * rad, q)
            }
            Quad::Cylinder(r) if n.z.abs() > 1e-14 * n.length() => self.sample_spans(
                512,
                0.,
                TAU,
                |u| {
                    let (si, co) = sin_cos(u);
                    let (x, y) = (r * co, r * si);
                    Vec3::new(x, y, (h - x * n.x - y * n.y) / n.z)
                },
                q,
            ),
            Quad::Cylinder(r) => {
                let l = (n.x * n.x + n.y * n.y).sqrt();
                if l == 0. || h.abs() > r * l {
                    return vec![];
                };
                let c = h / (r * l);
                let d = (1. - c * c).max(0.).sqrt();
                [-1., 1.]
                    .into_iter()
                    .flat_map(|sign| {
                        let x = r * (n.x * c - sign * n.y * d) / l;
                        let y = r * (n.y * c + sign * n.x * d) / l;
                        self.sample_spans(
                            32,
                            self.f.domain.v.min,
                            self.f.domain.v.max,
                            |v| Vec3::new(x, y, v),
                            q,
                        )
                    })
                    .collect()
            }
            _ => self.param_isolines(true),
        }
    }
    // Position and both first partials evaluated on the exact native support.
    fn at(&self, uv: UV) -> (Vec3, Vec3, Vec3) {
        let (u, v) = (uv[0], uv[1]);
        let (sc, cc) = sin_cos(u);
        let (p, du, dv) = match &self.f.surface {
            Surface3D::NurbsSurface { surface } => surface.derivatives(u, v),
            Surface3D::ExtrudedSurface {
                profile,
                displacement,
            } => (
                geometry::eval(profile, u) + *displacement * v,
                derivative(profile, u),
                *displacement,
            ),
            Surface3D::RevolvedSurface {
                profile,
                axis_origin,
                axis_direction,
            } => {
                let axis = axis_direction.normalize();
                let rot = |r: Vec3| {
                    let (s, c) = sin_cos(v);
                    r * c + axis.cross(r) * s + axis * (axis.dot(r) * (1. - c))
                };
                let r = rot(geometry::eval(profile, u) - *axis_origin);
                (*axis_origin + r, rot(derivative(profile, u)), axis.cross(r))
            }
            Surface3D::Torus {
                frame,
                major_radius,
                minor_radius,
            } => {
                let (s, c) = sin_cos(v);
                let radial = frame.x_axis * cc + frame.y_axis * sc;
                let tangent = frame.y_axis * cc - frame.x_axis * sc;
                (
                    frame.origin
                        + radial * (major_radius + minor_radius * c)
                        + frame.normal * (minor_radius * s),
                    tangent * (major_radius + minor_radius * c),
                    (-radial * s + frame.normal * c) * *minor_radius,
                )
            }
            Surface3D::Cone {
                apex_frame: f,
                semi_angle,
            } => {
                let (s, c) = sin_cos(*semi_angle);
                let k = s / c;
                let dir = (f.x_axis * cc + f.y_axis * sc) * k + f.normal;
                (
                    f.origin + dir * v,
                    (f.y_axis * cc - f.x_axis * sc) * (k * v),
                    dir,
                )
            }
            _ => unreachable!("analytic sphere and cylinder handled directly"),
        };
        (world(&self.m, p), linear(&self.m, du), linear(&self.m, dv))
    }
    fn param_cells(&self) -> Vec<Cell> {
        let d = self.f.domain;
        let split = |d: ParameterRange, knots: &[f64]| {
            let mut breaks = vec![d.min, d.max];
            breaks.extend(knots.iter().filter(|k| **k > d.min && **k < d.max).copied());
            breaks.sort_by(f64::total_cmp);
            breaks.dedup();
            let mut out = vec![d.min];
            for w in breaks.windows(2) {
                let n = (32. * (w[1] - w[0]) / (d.max - d.min)).ceil().max(2.) as usize;
                for i in 1..=n {
                    out.push(w[0] + (w[1] - w[0]) * i as f64 / n as f64)
                }
            }
            out
        };
        let (ku, kv): (&[f64], &[f64]) = match &self.f.surface {
            Surface3D::NurbsSurface { surface } => (&surface.knots_u, &surface.knots_v),
            Surface3D::ExtrudedSurface {
                profile: Curve3D::NurbsCurve { curve },
                ..
            }
            | Surface3D::RevolvedSurface {
                profile: Curve3D::NurbsCurve { curve },
                ..
            } => (&curve.knots, &[]),
            _ => (&[], &[]),
        };
        let us = split(d.u, ku);
        let vs = split(d.v, kv);
        let mut cells = vec![];
        for u in us.windows(2) {
            for v in vs.windows(2) {
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for uu in [u[0], (u[0] + u[1]) * 0.5, u[1]] {
                    for vv in [v[0], (v[0] + v[1]) * 0.5, v[1]] {
                        let p = self.at([uu, vv]).0;
                        if self.eye().is_some()
                            && (p - self.eye().unwrap()).dot(self.camera.toward_viewer) >= -1e-8
                        {
                            lo = [f64::NEG_INFINITY; 2];
                            hi = [f64::INFINITY; 2];
                            continue;
                        }
                        let s = self.camera.project(p);
                        for i in 0..2 {
                            lo[i] = lo[i].min(s[i]);
                            hi[i] = hi[i].max(s[i]);
                        }
                    }
                }
                // Drawing-chart broadphase only; accepted intersections always satisfy
                // the unmeshed native surface equation and trim at the refined UV.
                for i in 0..2 {
                    let extra = (hi[i] - lo[i]).abs() * 0.25 + 1e-8;
                    lo[i] -= extra;
                    hi[i] += extra;
                }
                cells.push(Cell {
                    a: [u[0], v[0]],
                    b: [u[1], v[1]],
                    lo,
                    hi,
                })
            }
        }
        cells
    }
    fn param_hit(&self, p: Vec3, d: Vec3, end: f64) -> bool {
        let q = self.camera.project(p);
        self.param_intersections(
            p,
            d,
            |t, w| t > 1e-8 && t < end && visible_side(self.section, w),
            Some((q, q)),
        )
    }
    fn param_intersections(
        &self,
        p: Vec3,
        ray: Vec3,
        mut accept: impl FnMut(f64, Vec3) -> bool,
        screen: Option<(P, P)>,
    ) -> bool {
        let (e, n) = axes(ray);
        for c in &self.cells {
            if let Some((a, b)) = screen {
                if (0..2).any(|i| a[i].max(b[i]) < c.lo[i] || a[i].min(b[i]) > c.hi[i]) {
                    continue;
                }
            }
            let mut uv = [(c.a[0] + c.b[0]) * 0.5, (c.a[1] + c.b[1]) * 0.5];
            for _ in 0..14 {
                let (w, du, dv) = self.at(uv);
                let delta = w - p;
                let (x, y) = (e.dot(delta), n.dot(delta));
                if x.abs() + y.abs() < 1e-9 {
                    if self.trimmed(uv) && accept(delta.dot(ray), w) {
                        return true;
                    }
                    break;
                }
                let (a, b, c1, d) = (e.dot(du), e.dot(dv), n.dot(du), n.dot(dv));
                let det = a * d - b * c1;
                if det == 0. || !det.is_finite() {
                    break;
                }
                uv[0] -= (d * x - b * y) / det;
                uv[1] -= (a * y - c1 * x) / det;
                if (0..2).any(|i| {
                    !uv[i].is_finite()
                        || uv[i] < c.a[i] - (c.b[i] - c.a[i]) * 0.1
                        || uv[i] > c.b[i] + (c.b[i] - c.a[i]) * 0.1
                }) {
                    break;
                }
            }
        }
        false
    }
    fn param_isolines(&self, is_section: bool) -> Vec<Vec<Vec3>> {
        let field = |uv: UV| {
            let (p, du, dv) = self.at(uv);
            if is_section {
                let s = self.section.unwrap();
                (p - s.origin).dot(s.normal)
            } else {
                du.cross(dv).normalize().dot(self.ray(p).0)
            }
        };
        let contour = |a: UV, b: UV, va: f64, vb: f64| {
            if va == 0. {
                return a;
            }
            if vb == 0. {
                return b;
            }
            let (mut l, mut r) = (a, b);
            for _ in 0..30 {
                let m = [(l[0] + r[0]) * 0.5, (l[1] + r[1]) * 0.5];
                if (field(m) > 0.) == (va > 0.) {
                    l = m
                } else {
                    r = m
                }
            }
            [(l[0] + r[0]) * 0.5, (l[1] + r[1]) * 0.5]
        };
        let other;
        let cells = if self.cells.is_empty() {
            other = self.param_cells();
            &other
        } else {
            &self.cells
        };
        let mut out = vec![];
        for c in cells {
            let p = [c.a, [c.b[0], c.a[1]], c.b, [c.a[0], c.b[1]]];
            let v = p.map(field);
            if v.iter().all(|x| x.abs() < 1e-14) {
                continue;
            }
            let mut roots = vec![];
            for j in 0..4 {
                let k = (j + 1) % 4;
                if (v[j] > 0.) != (v[k] > 0.) {
                    roots.push(contour(p[j], p[k], v[j], v[k]))
                }
            }
            if roots.len() == 4 {
                let vc = field([(c.a[0] + c.b[0]) * 0.5, (c.a[1] + c.b[1]) * 0.5]);
                if (vc > 0.) != (v[0] > 0.) {
                    roots.rotate_left(1)
                }
            }
            for pair in roots.chunks_exact(2) {
                let uv = [
                    (pair[0][0] + pair[1][0]) * 0.5,
                    (pair[0][1] + pair[1][1]) * 0.5,
                ];
                if self.trimmed(uv) {
                    let a = self.at(pair[0]).0;
                    let b = self.at(pair[1]).0;
                    if a.distance(b) > 1e-10 {
                        out.push(vec![a, b]);
                    }
                }
            }
        }
        out
    }
}
// Ring-torus support has a quartic ray equation. The enclosing sphere restricts
// the ray to a finite interval. Translate-and-scale that interval to [-1,1]
// before expanding so survey coordinates or long eye distances do not
// dominate the coefficients. Derivative roots isolate monotone intervals.
fn torus_roots(o: Vec3, d: Vec3, r: f64, t: f64) -> Vec<f64> {
    let dd = d.dot(d);
    if dd == 0. {
        return vec![];
    }
    let tau = -o.dot(d) / dd;
    let centre = o + d * tau;
    let span2 = ((r + t) * (r + t) - centre.dot(centre)) / dd;
    if span2 < 0. {
        return vec![];
    }
    let span = span2.sqrt();
    let delta = d * span;
    let a = delta.dot(delta);
    let b = 2. * centre.dot(delta);
    let c = centre.dot(centre) + r * r - t * t;
    let f = 4. * r * r;
    let coeff = [
        c * c - f * (centre.x * centre.x + centre.y * centre.y),
        2. * b * c - 2. * f * (centre.x * delta.x + centre.y * delta.y),
        b * b + 2. * a * c - f * (delta.x * delta.x + delta.y * delta.y),
        2. * a * b,
        a * a,
    ];
    poly_roots(&coeff)
        .into_iter()
        .map(|s| tau + s * span)
        .collect()
}
fn poly_roots(co: &[f64]) -> Vec<f64> {
    let mut n = co.len();
    while n > 0 && co[n - 1] == 0. {
        n -= 1
    }
    if n <= 1 {
        return vec![];
    }
    if n == 2 {
        let x = -co[0] / co[1];
        return if (-1. ..=1.).contains(&x) {
            vec![x]
        } else {
            vec![]
        };
    }
    let d: Vec<_> = (1..n).map(|i| co[i] * i as f64).collect();
    let mut cuts = vec![-1.];
    cuts.extend(poly_roots(&d));
    cuts.push(1.);
    cuts.sort_by(f64::total_cmp);
    let val = |x: f64| co[..n].iter().rev().fold(0., |s, c| s * x + c);
    let tol = 48. * f64::EPSILON * co[..n].iter().map(|x| x.abs()).sum::<f64>();
    let mut out = vec![];
    for &x in &cuts {
        if val(x).abs() <= tol {
            out.push(x)
        }
    }
    for w in cuts.windows(2) {
        let (mut lo, mut hi) = (w[0], w[1]);
        let f0 = val(lo);
        let f1 = val(hi);
        if f0.abs() <= tol || f1.abs() <= tol || (f0 > 0.) == (f1 > 0.) {
            continue;
        }
        for _ in 0..56 {
            let m = (lo + hi) * 0.5;
            let fm = val(m);
            if fm == 0. {
                lo = m;
                hi = m;
                break;
            }
            if (fm > 0.) == (f0 > 0.) {
                lo = m
            } else {
                hi = m
            }
        }
        out.push((lo + hi) * 0.5);
    }
    out
}
fn derivative(c: &Curve3D, t: f64) -> Vec3 {
    match c {
        Curve3D::Line { start, end } => *end - *start,
        Curve3D::NurbsCurve { curve } => curve.derivative(t),
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            let (s, c) = sin_cos(t);
            (frame.y_axis * c - frame.x_axis * s) * *radius
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => {
            let (s, c) = sin_cos(t);
            frame.y_axis * (radius_y * c) - frame.x_axis * (radius_x * s)
        }
    }
}
