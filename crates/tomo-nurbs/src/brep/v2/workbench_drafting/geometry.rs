use super::*;
pub(super) const ID: DrawingTransform = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
pub(super) fn from_pose(p: Plane) -> DrawingTransform {
    let (x, y, z, o) = (p.x_axis, p.y_axis, p.normal, p.origin);
    [
        [x.x, y.x, z.x, o.x],
        [x.y, y.y, z.y, o.y],
        [x.z, y.z, z.z, o.z],
        [0., 0., 0., 1.],
    ]
}
pub(super) fn world(m: &DrawingTransform, p: Vec3) -> Vec3 {
    let at = |r: usize| m[r][0] * p.x + m[r][1] * p.y + m[r][2] * p.z + m[r][3];
    Vec3::new(at(0), at(1), at(2))
}
pub(super) fn domain(c: &Curve3D) -> ParameterRange {
    let (min, max) = match c {
        Curve3D::Line { .. } => (0., 1.),
        Curve3D::Arc { angles, .. } => (angles.min, angles.max),
        Curve3D::NurbsCurve { curve } => curve.domain(),
        _ => (0., std::f64::consts::TAU),
    };
    ParameterRange { min, max }
}
pub(super) fn eval(c: &Curve3D, t: f64) -> Vec3 {
    match c {
        Curve3D::Line { start, end } => start.lerp(*end, t),
        Curve3D::NurbsCurve { curve } => curve.evaluate(t),
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            let (s, c) = super::super::stable_angle::sin_cos(t);
            frame.origin + frame.x_axis * (*radius * c) + frame.y_axis * (*radius * s)
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => {
            let (s, c) = super::super::stable_angle::sin_cos(t);
            frame.origin + frame.x_axis * (*radius_x * c) + frame.y_axis * (*radius_y * s)
        }
    }
}
// Derived vector stroke only, never a substitute for an editable source.
// All subdivision knots are evaluated on the original master in native f64.
pub(super) fn curve_points(c: &Curve3D, d: ParameterRange, m: &DrawingTransform) -> Vec<Vec3> {
    curve_samples(c, d, m).into_iter().map(|(_, p)| p).collect()
}
pub(super) fn curve_samples(
    c: &Curve3D,
    d: ParameterRange,
    m: &DrawingTransform,
) -> Vec<(f64, Vec3)> {
    let f = |t| world(m, eval(c, t));
    if matches!(c, Curve3D::Line { .. }) {
        return vec![(d.min, f(d.min)), (d.max, f(d.max))];
    }
    if let Curve3D::NurbsCurve { curve } = c {
        return super::nurbs_stroke::samples(curve, d, m);
    }
    let mut ts = vec![d.min, d.max];
    let steps = ((d.max - d.min).abs() / std::f64::consts::FRAC_PI_4).ceil() as usize;
    for i in 1..steps {
        ts.push(d.min + (d.max - d.min) * i as f64 / steps as f64);
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup();
    fn refine(
        f: &impl Fn(f64) -> Vec3,
        a: f64,
        b: f64,
        p: Vec3,
        q: Vec3,
        depth: u8,
        out: &mut Vec<(f64, Vec3)>,
    ) {
        let h = (a + b) * 0.5;
        let r = f(h);
        let d = q - p;
        let dd = d.dot(d);
        let dev = |v: Vec3| {
            v.distance(if dd == 0. {
                p
            } else {
                p + d * ((v - p).dot(d) / dd).clamp(0., 1.)
            })
        };
        let e = dev(r)
            .max(dev(f((3. * a + b) * 0.25)))
            .max(dev(f((a + 3. * b) * 0.25)));
        if e <= 0.00005 || depth == 16 {
            out.push((b, q))
        } else {
            refine(f, a, h, p, r, depth + 1, out);
            refine(f, h, b, r, q, depth + 1, out);
        }
    }
    let mut pts = vec![(d.min, f(d.min))];
    for w in ts.windows(2) {
        let (a, b) = (w[0], w[1]);
        refine(&f, a, b, f(a), f(b), 0, &mut pts);
    }
    pts
}
pub(super) fn loop_points(
    b: &BrepBodyV2,
    id: &super::super::LoopId,
    edges: &std::collections::BTreeMap<&str, Vec<Vec3>>,
) -> R<Vec<Vec3>> {
    let l = b
        .loops
        .iter()
        .find(|l| &l.id == id)
        .ok_or_else(|| invalid("face loop refers to missing topology"))?;
    let mut pts = vec![];
    for co in &l.coedges {
        let c = b
            .coedges
            .iter()
            .find(|c| &c.id == co)
            .ok_or_else(|| invalid("face loop refers to a missing coedge"))?;
        let e = edges
            .get(c.edge.0.as_str())
            .ok_or_else(|| invalid("coedge has no source edge"))?;
        if c.orientation == Orientation::Forward {
            pts.extend(e.iter().copied().take(e.len().saturating_sub(1)))
        } else {
            pts.extend(e.iter().copied().rev().take(e.len().saturating_sub(1)))
        }
    }
    Ok(pts)
}
pub(super) fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
pub(super) fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub(super) fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub(super) fn mix(a: P, b: P, t: f64) -> P {
    if t == 0. {
        return a;
    }
    if t == 1. {
        return b;
    }
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    lo: P,
    hi: P,
}
impl Bounds {
    pub(super) fn from(pts: impl Iterator<Item = P>) -> Self {
        let mut a = Self {
            lo: [f64::INFINITY; 2],
            hi: [f64::NEG_INFINITY; 2],
        };
        for p in pts {
            for i in 0..2 {
                a.lo[i] = a.lo[i].min(p[i]);
                a.hi[i] = a.hi[i].max(p[i]);
            }
        }
        a
    }
    pub(super) fn intersects(&self, b: &Self) -> bool {
        (0..2).all(|i| self.lo[i] <= b.hi[i] + EPS && b.lo[i] <= self.hi[i] + EPS)
    }
    pub(super) fn has(&self, p: P) -> bool {
        (0..2).all(|i| p[i] >= self.lo[i] - EPS && p[i] <= self.hi[i] + EPS)
    }
}
pub(super) fn contains(rings: &[Vec<P>], p: P) -> bool {
    let mut inside = false;
    for r in rings {
        for (a, b) in r.iter().zip(r.iter().cycle().skip(1)).take(r.len()) {
            let d = sub(*b, *a);
            let q = sub(p, *a);
            let dd = dot(d, d);
            if dd > 0.
                && cross(d, q).abs() <= EPS * dd.sqrt()
                && dot(q, d) >= -EPS * dd.sqrt()
                && dot(sub(p, *b), d) <= EPS * dd.sqrt()
            {
                return true;
            }
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
        }
    }
    inside
}
pub(super) fn line_crossings(a: P, b: P, c: P, d: P, events: &mut Vec<f64>) {
    let r = sub(b, a);
    let s = sub(d, c);
    let h = cross(r, s);
    let q = sub(c, a);
    let rr = dot(r, r);
    let ss = dot(s, s);
    if rr == 0. || ss == 0. {
        return;
    }
    let add = |t: f64, v: &mut Vec<f64>| {
        if t > 0. && t < 1. {
            v.push(t)
        }
    };
    if h.abs() <= 16. * f64::EPSILON * (rr * ss).sqrt() {
        if cross(q, r).abs() <= EPS * rr.sqrt() {
            add(dot(q, r) / rr, events);
            add(dot(sub(d, a), r) / rr, events);
        }
        return;
    }
    let u = cross(q, r) / h;
    if (-1e-12..=1. + 1e-12).contains(&u) {
        add(cross(q, s) / h, events);
    }
}
pub(super) fn clip_segment(
    a: Vec3,
    b: Vec3,
    mut d: impl FnMut(Vec3) -> f64,
) -> Option<(Vec3, Vec3)> {
    let (u, v) = (d(a), d(b));
    match (u >= 0., v >= 0.) {
        (true, true) => Some((a, b)),
        (false, false) => None,
        (true, false) => Some((a, a.lerp(b, u / (u - v)))),
        (false, true) => Some((a.lerp(b, u / (u - v)), b)),
    }
}
pub(super) fn clip_ring(v: &[Vec3], d: impl Fn(Vec3) -> f64) -> Vec<Vec3> {
    let mut out = vec![];
    for (a, b) in v.iter().zip(v.iter().cycle().skip(1)).take(v.len()) {
        let (u, w) = (d(*a), d(*b));
        if u >= 0. {
            out.push(*a)
        }
        if (u > 0. && w < 0.) || (u < 0. && w > 0.) {
            out.push(a.lerp(*b, u / (u - w)));
        }
    }
    out
}
