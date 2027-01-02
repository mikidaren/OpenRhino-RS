//! SI quantities on the original B-Rep masters and native occurrence transforms.
//! Numerical curve integrals are explicitly distinct from certified intervals.
use super::super::{
    command::KernelEntityV2, measure, BrepBodyV2, Curve3D, Edge, Face, PCurve2D, ParameterRange,
    ShellKind, Surface3D,
};
use crate::{ControlPoint, NurbsCurve};
use serde::Serialize;
use std::f64::consts::TAU;
use tomo_geom::Vec3;

pub type Matrix = [[f64; 4]; 4];

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Quantity {
    AnalyticNumeric { value: f64 },
    NumericIntegral { value: f64 },
    CertifiedInterval { lower: f64, upper: f64 },
    NotApplicable,
    Unavailable,
}
impl Quantity {
    fn scalar(value: f64, integral: bool) -> Self {
        if !value.is_finite() || value < 0. {
            Self::Unavailable
        } else if integral {
            Self::NumericIntegral { value }
        } else {
            Self::AnalyticNumeric { value }
        }
    }
    fn optional(value: Option<f64>, integral: bool) -> Self {
        value
            .map(|v| Self::scalar(v, integral))
            .unwrap_or(Self::Unavailable)
    }
}
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub area_m2: Quantity,
    pub volume_m3: Quantity,
    pub perimeter_m: Quantity,
    pub length_m: Quantity,
    pub centroid_m: Option<[f64; 3]>,
}
impl Default for Metrics {
    fn default() -> Self {
        Self {
            area_m2: Quantity::NotApplicable,
            volume_m3: Quantity::NotApplicable,
            perimeter_m: Quantity::NotApplicable,
            length_m: Quantity::NotApplicable,
            centroid_m: None,
        }
    }
}
#[derive(Clone, Copy)]
pub enum Part<'a> {
    Face(&'a str),
    Edge(&'a str),
}
fn vector(m: Matrix, p: Vec3) -> Vec3 {
    let at = |i: usize| m[i][0] * p.x + m[i][1] * p.y + m[i][2] * p.z;
    Vec3::new(at(0), at(1), at(2))
}
fn point(m: Matrix, p: Vec3) -> Vec3 {
    vector(m, p) + Vec3::new(m[0][3], m[1][3], m[2][3])
}
fn norm(v: Vec3) -> f64 {
    v.x.hypot(v.y).hypot(v.z)
}
fn columns(m: Matrix) -> [Vec3; 3] {
    std::array::from_fn(|i| Vec3::new(m[0][i], m[1][i], m[2][i]))
}
// Squared stretch bounds of the affine map (Gershgorin on A^T A).
// A true uniform scale/rigid transform gives equal bounds; round-off is
// allowed in the analytical scalar and interval endpoints are widened.
fn stretch(m: Matrix) -> (f64, f64) {
    let c = columns(m);
    let mut lo = f64::INFINITY;
    let mut hi: f64 = 0.;
    for i in 0..3 {
        let d = c[i].dot(c[i]);
        let r: f64 = (0..3)
            .filter(|j| *j != i)
            .map(|j| c[i].dot(c[j]).abs())
            .sum();
        lo = lo.min(d - r);
        hi = hi.max(d + r);
    }
    (lo.max(0.), hi)
}
fn similarity(m: Matrix) -> Option<f64> {
    let (lo, hi) = stretch(m);
    (hi > 0. && hi - lo <= hi * 1e-12).then_some((lo + hi) * 0.5)
}

// Interior-node Gauss-Legendre quadrature avoids evaluating a spline's
// derivative on the wrong side of a multiple knot. Integrate each knot span
// separately. This is a converged native integral, not interval certification.
fn quad(f: &impl Fn(f64) -> f64, a: f64, b: f64, depth: u8) -> Option<f64> {
    const X: [f64; 4] = [
        0.1834346424956498,
        0.525532409916329,
        0.7966664774136267,
        0.9602898564975363,
    ];
    const W: [f64; 4] = [
        0.362683783378362,
        0.3137066458778873,
        0.2223810344533745,
        0.1012285362903763,
    ];
    let g = |a: f64, b: f64| {
        let h = (b - a) * 0.5;
        let mid = a + h;
        h * X
            .iter()
            .zip(W)
            .map(|(&x, w)| w * (f(mid - h * x) + f(mid + h * x)))
            .sum::<f64>()
    };
    let mid = a + (b - a) * 0.5;
    let full = g(a, b);
    let split = g(a, mid) + g(mid, b);
    if !full.is_finite() || !split.is_finite() {
        return None;
    }
    if (split - full).abs() <= 1e-11 * (1. + split.abs()) {
        Some(split)
    } else if depth == 0 {
        None
    } else {
        Some(quad(f, a, mid, depth - 1)? + quad(f, mid, b, depth - 1)?)
    }
}
fn integrate(f: impl Fn(f64) -> f64, range: ParameterRange, knots: &[f64]) -> Option<f64> {
    let mut ts = vec![range.min];
    ts.extend(
        knots
            .iter()
            .copied()
            .filter(|k| *k > range.min && *k < range.max),
    );
    ts.push(range.max);
    ts.dedup();
    ts.windows(2)
        .try_fold(0., |sum, w| Some(sum + quad(&f, w[0], w[1], 16)?))
}
fn domain(c: &Curve3D) -> ParameterRange {
    let (min, max) = match c {
        Curve3D::Line { .. } => (0., 1.),
        Curve3D::Arc { angles, .. } => (angles.min, angles.max),
        Curve3D::NurbsCurve { curve } => curve.domain(),
        _ => (0., TAU),
    };
    ParameterRange { min, max }
}
fn curve_length(c: &Curve3D, d: ParameterRange, m: Matrix) -> Quantity {
    match c {
        Curve3D::Line { start, end } => {
            Quantity::scalar(norm(vector(m, *end - *start)) * (d.max - d.min), false)
        }
        Curve3D::Arc { frame, radius, .. } | Curve3D::Circle { frame, radius } => {
            let x = vector(m, frame.x_axis) * *radius;
            let y = vector(m, frame.y_axis) * *radius;
            ellipse_length(x, y, d)
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => ellipse_length(
            vector(m, frame.x_axis) * *radius_x,
            vector(m, frame.y_axis) * *radius_y,
            d,
        ),
        Curve3D::NurbsCurve { curve } => {
            // A degree-one rational span lies along the straight segment
            // between its native span endpoints even when weights are unequal.
            if curve.degree == 1 {
                let mut ts = vec![d.min];
                ts.extend(
                    curve
                        .knots
                        .iter()
                        .copied()
                        .filter(|k| *k > d.min && *k < d.max),
                );
                ts.push(d.max);
                ts.dedup();
                return Quantity::scalar(
                    ts.windows(2)
                        .map(|w| norm(vector(m, curve.evaluate(w[1]) - curve.evaluate(w[0]))))
                        .sum(),
                    false,
                );
            }
            Quantity::optional(
                integrate(|t| norm(vector(m, curve.derivative(t))), d, &curve.knots),
                true,
            )
        }
    }
}
fn ellipse_length(x: Vec3, y: Vec3, d: ParameterRange) -> Quantity {
    let a = norm(x);
    let b = norm(y);
    if (a - b).abs() <= 1e-12 * a.max(b) && x.dot(y).abs() <= 1e-12 * a * b {
        return Quantity::scalar(a * (d.max - d.min), false);
    }
    let knots = [TAU * 0.25, TAU * 0.5, TAU * 0.75];
    Quantity::optional(
        integrate(
            |t| {
                let (s, c) = t.sin_cos();
                norm(x * (-s) + y * c)
            },
            d,
            &knots,
        ),
        true,
    )
}
fn edge_length(e: &Edge, m: Matrix) -> Quantity {
    curve_length(&e.curve, e.domain, m)
}
fn sum(values: impl IntoIterator<Item = Quantity>) -> Quantity {
    let mut total = 0.;
    let mut interval = None::<(f64, f64)>;
    let mut integral = false;
    for q in values {
        match q {
            Quantity::AnalyticNumeric { value } => total += value,
            Quantity::NumericIntegral { value } => {
                total += value;
                integral = true
            }
            Quantity::CertifiedInterval { lower, upper } => {
                let (l, h) = interval.unwrap_or((0., 0.));
                interval = Some(((l + lower).next_down(), (h + upper).next_up()));
            }
            Quantity::Unavailable | Quantity::NotApplicable => return Quantity::Unavailable,
        }
    }
    if let Some((l, h)) = interval {
        // A numeric quadrature error is not an interval certificate.
        if integral {
            Quantity::Unavailable
        } else {
            Quantity::CertifiedInterval {
                lower: (total + l).next_down().max(0.),
                upper: (total + h).next_up(),
            }
        }
    } else {
        Quantity::scalar(total, integral)
    }
}

fn trim_start(c: &PCurve2D) -> [f64; 2] {
    match c {
        PCurve2D::Line { start, .. } => *start,
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let t = if *reversed { angles.max } else { angles.min };
            [center[0] + radius * t.cos(), center[1] + radius * t.sin()]
        }
        PCurve2D::NurbsCurve { control_points, .. } => control_points[0].position,
    }
}
fn uv_integral(c: &PCurve2D, anchor: [f64; 2]) -> Option<(f64, bool)> {
    let [x, y] = anchor;
    match c {
        PCurve2D::Line {
            start: a, end: b, ..
        } => Some((
            ((a[0] - x) * (b[1] - y) - (a[1] - y) * (b[0] - x)) * 0.5,
            false,
        )),
        PCurve2D::Arc {
            center,
            radius: r,
            angles,
            reversed,
        } => {
            let (t0, t1) = if *reversed {
                (angles.max, angles.min)
            } else {
                (angles.min, angles.max)
            };
            Some((
                0.5 * (r * (center[0] - x) * (t1.sin() - t0.sin())
                    - r * (center[1] - y) * (t1.cos() - t0.cos())
                    + r * r * (t1 - t0)),
                false,
            ))
        }
        PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } => {
            let curve = NurbsCurve::new(
                *degree,
                knots.clone(),
                control_points
                    .iter()
                    .map(|c| {
                        ControlPoint::new(
                            Vec3::new(c.position[0] - x, c.position[1] - y, 0.),
                            c.weight,
                        )
                    })
                    .collect(),
                false,
            )
            .ok()?;
            Some((
                0.5 * integrate(
                    |t| curve.evaluate(t).cross(curve.derivative(t)).z,
                    *domain,
                    knots,
                )?,
                true,
            ))
        }
    }
}
fn planar_face(b: &BrepBodyV2, f: &Face, m: Matrix) -> Option<Quantity> {
    let Surface3D::Plane { frame } = f.surface else {
        return None;
    };
    let rings = measure::trims(b, f).ok()?;
    let scale = norm(vector(m, frame.x_axis).cross(vector(m, frame.y_axis)));
    let mut a = 0.;
    let mut integral = false;
    for (i, ring) in rings.iter().enumerate() {
        let anchor = trim_start(ring.first()?);
        let mut signed = 0.;
        for c in ring {
            let (area, num) = uv_integral(c, anchor)?;
            signed += area;
            integral |= num;
        }
        a += if i == 0 { signed.abs() } else { -signed.abs() };
    }
    Some(Quantity::scalar(a * scale, integral))
}
fn face_perimeter(b: &BrepBodyV2, f: &Face, m: Matrix) -> Quantity {
    let loops = f.outer_loop.iter().chain(&f.inner_loops);
    let mut coedges = Vec::new();
    for id in loops {
        let Some(l) = b.loops.iter().find(|l| l.id == *id) else {
            return Quantity::Unavailable;
        };
        coedges.extend(l.coedges.iter());
    }
    let mut edges = Vec::new();
    for id in &coedges {
        let Some(c) = b.coedges.iter().find(|c| &c.id == *id) else {
            return Quantity::Unavailable;
        };
        // A periodic chart seam has its twin on this same face and is not a
        // physical boundary of the face (e.g. the cylinder's generator).
        if c.twin.as_ref().is_some_and(|t| coedges.contains(&t)) {
            continue;
        }
        let Some(e) = b.edges.iter().find(|e| e.id == c.edge) else {
            return Quantity::Unavailable;
        };
        edges.push(edge_length(e, m));
    }
    sum(edges)
}
fn face_area(b: &BrepBodyV2, f: &Face, m: Matrix) -> Quantity {
    if let Some(q) = planar_face(b, f, m) {
        return q;
    }
    // Natural sphere faces, complete cylindrical side surfaces, and full
    // rectangular parameter charts may be integrated in their native domain.
    let u = f.domain.u;
    let v = f.domain.v;
    if !f.inner_loops.is_empty() {
        return Quantity::Unavailable;
    }
    if f.outer_loop.is_some() {
        let Ok(rings) = measure::trims(b, f) else {
            return Quantity::Unavailable;
        };
        // A closed straight boundary on the four sides of the recorded
        // rectangle has exactly that domain, not an inferred tessellation.
        let [ring] = rings.as_slice() else {
            return Quantity::Unavailable;
        };
        let mut a = 0.;
        for c in ring {
            let PCurve2D::Line { start, end, .. } = c else {
                return Quantity::Unavailable;
            };
            if [start, end].iter().any(|p| {
                p[0] < u.min - 1e-9
                    || p[0] > u.max + 1e-9
                    || p[1] < v.min - 1e-9
                    || p[1] > v.max + 1e-9
            }) {
                return Quantity::Unavailable;
            }
            if !((start[0] - end[0]).abs() <= 1e-9
                && ((start[0] - u.min).abs() <= 1e-9 || (start[0] - u.max).abs() <= 1e-9)
                || (start[1] - end[1]).abs() <= 1e-9
                    && ((start[1] - v.min).abs() <= 1e-9 || (start[1] - v.max).abs() <= 1e-9))
            {
                return Quantity::Unavailable;
            }
            a += (start[0] - u.min) * (end[1] - v.min) - (start[1] - v.min) * (end[0] - u.min);
        }
        let hemisphere = matches!(f.surface, Surface3D::Sphere { .. })
            && (u.max - u.min - TAU).abs() <= 1e-9
            && ((v.min == 0. && (v.max - TAU / 4.).abs() <= 1e-9)
                || (v.max == 0. && (v.min + TAU / 4.).abs() <= 1e-9))
            && matches!(ring.as_slice(), [PCurve2D::Line{start,end,..}]
                if start[1]==0. && end[1]==0. && ((start[0]-end[0]).abs()-TAU).abs()<=1e-9);
        if !hemisphere && (a.abs() * 0.5 - (u.max - u.min) * (v.max - v.min)).abs() > 1e-9 {
            return Quantity::Unavailable;
        }
    }
    let jac = |u: f64, v: f64| -> f64 {
        let (du, dv) = match &f.surface {
            Surface3D::Cylinder { frame, radius } => {
                let (s, c) = u.sin_cos();
                (
                    (frame.y_axis * c - frame.x_axis * s) * *radius,
                    frame.normal,
                )
            }
            Surface3D::Sphere { frame, radius } => {
                let (s, c) = u.sin_cos();
                let (sv, cv) = v.sin_cos();
                (
                    (frame.y_axis * c - frame.x_axis * s) * (*radius * cv),
                    (frame.normal * cv - (frame.x_axis * c + frame.y_axis * s) * sv) * *radius,
                )
            }
            Surface3D::Cone {
                apex_frame: frame,
                semi_angle,
            } => {
                let (s, c) = u.sin_cos();
                let r = semi_angle.tan();
                (
                    (frame.y_axis * c - frame.x_axis * s) * (v * r),
                    frame.normal + (frame.x_axis * c + frame.y_axis * s) * r,
                )
            }
            Surface3D::ExtrudedSurface {
                profile,
                displacement,
            } => {
                let d = match profile {
                    Curve3D::Line { start, end } => *end - *start,
                    Curve3D::NurbsCurve { curve } => curve.derivative(u),
                    Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
                        let (s, c) = u.sin_cos();
                        (frame.y_axis * c - frame.x_axis * s) * *radius
                    }
                    Curve3D::Ellipse {
                        frame,
                        radius_x,
                        radius_y,
                    } => {
                        let (s, c) = u.sin_cos();
                        frame.y_axis * (c * radius_y) - frame.x_axis * (s * radius_x)
                    }
                };
                (d, *displacement)
            }
            Surface3D::Torus {
                frame,
                major_radius,
                minor_radius,
            } => {
                let (s, c) = u.sin_cos();
                let (sv, cv) = v.sin_cos();
                let radial = frame.x_axis * c + frame.y_axis * s;
                (
                    (frame.y_axis * c - frame.x_axis * s) * (major_radius + minor_radius * cv),
                    (frame.normal * cv - radial * sv) * *minor_radius,
                )
            }
            Surface3D::NurbsSurface { surface } => {
                let (_, du, dv) = surface.derivatives(u, v);
                (du, dv)
            }
            _ => return f64::NAN,
        };
        norm(vector(m, du).cross(vector(m, dv)))
    };
    let u_knots = match &f.surface {
        Surface3D::ExtrudedSurface {
            profile: Curve3D::NurbsCurve { curve },
            ..
        } => curve.knots.as_slice(),
        Surface3D::NurbsSurface { surface } => surface.knots_u.as_slice(),
        _ => &[][..],
    };
    let v_knots = match &f.surface {
        Surface3D::NurbsSurface { surface } => surface.knots_v.as_slice(),
        _ => &[][..],
    };
    Quantity::optional(
        integrate(
            |x| integrate(|y| jac(x, y), v, v_knots).unwrap_or(f64::NAN),
            u,
            u_knots,
        ),
        true,
    )
}
fn body_area(b: &BrepBodyV2, m: Matrix, outer: Matrix) -> Quantity {
    if b.faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
    {
        return sum(b.faces.iter().map(|f| face_area(b, f, m)));
    }
    let spline = b.faces.iter().any(|f| {
        matches!(
            &f.surface,
            Surface3D::NurbsSurface { .. }
                | Surface3D::RevolvedSurface { .. }
                | Surface3D::ExtrudedSurface {
                    profile: Curve3D::NurbsCurve { .. },
                    ..
                }
        )
    }) || b
        .edges
        .iter()
        .any(|e| matches!(&e.curve, Curve3D::NurbsCurve { .. }));
    if let Some(s2) = similarity(outer) {
        if !spline || super::super::revolved_sector_solid::candidate(b) {
            if let Ok(q) = measure::measure(b) {
                return Quantity::scalar(q.area * s2, false);
            }
        }
        if let Ok(q) = measure::spline_area_bounds(b, 1e-9, 0.025) {
            let (lo, hi) = stretch(outer);
            return Quantity::CertifiedInterval {
                lower: (q.lower * lo * (1. - 8. * f64::EPSILON))
                    .next_down()
                    .max(0.),
                upper: (q.upper * hi * (1. + 8. * f64::EPSILON)).next_up(),
            };
        }
    }
    sum(b.faces.iter().map(|f| face_area(b, f, m)))
}
fn closed_curve_area(c: &Curve3D, m: Matrix) -> Quantity {
    match c {
        Curve3D::Circle { frame, radius } => Quantity::scalar(
            std::f64::consts::PI
                * radius
                * radius
                * norm(vector(m, frame.x_axis).cross(vector(m, frame.y_axis))),
            false,
        ),
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => Quantity::scalar(
            std::f64::consts::PI
                * radius_x
                * radius_y
                * norm(vector(m, frame.x_axis).cross(vector(m, frame.y_axis))),
            false,
        ),
        Curve3D::NurbsCurve { curve } if curve.closed => {
            let d = domain(c);
            let anchor = curve.evaluate(d.min);
            if norm(curve.evaluate(d.max) - anchor) > 1e-9 {
                return Quantity::Unavailable;
            }
            let mut axis = Vec3::zero();
            let mut normal = Vec3::zero();
            for p in &curve.control_points {
                let v = p.pos - anchor;
                if norm(axis) == 0. && norm(v) > 0. {
                    axis = v
                }
                let n = axis.cross(v);
                if norm(n) > norm(normal) {
                    normal = n
                }
            }
            let len = norm(normal);
            if len == 0. {
                return Quantity::Unavailable;
            }
            let n = normal * (1. / len);
            if curve
                .control_points
                .iter()
                .any(|p| ((p.pos - anchor).dot(n)).abs() > 1e-9)
            {
                return Quantity::NotApplicable;
            }
            let an = vector(m, axis);
            let wn = an.cross(vector(m, n.cross(axis)));
            let len = norm(wn);
            if len == 0. {
                return Quantity::Unavailable;
            }
            let wn = wn * (1. / len);
            if curve.degree == 1 {
                let points: Vec<_> = curve
                    .control_points
                    .iter()
                    .map(|p| vector(m, p.pos - anchor))
                    .collect();
                return Quantity::scalar(
                    0.5 * points
                        .windows(2)
                        .map(|p| p[0].cross(p[1]).dot(wn))
                        .sum::<f64>()
                        .abs(),
                    false,
                );
            }
            Quantity::optional(
                integrate(
                    |t| {
                        vector(m, curve.evaluate(t) - anchor)
                            .cross(vector(m, curve.derivative(t)))
                            .dot(wn)
                    },
                    d,
                    &curve.knots,
                )
                .map(|v| v.abs() * 0.5),
                true,
            )
        }
        _ => Quantity::NotApplicable,
    }
}

pub fn metrics(
    entity: &KernelEntityV2,
    geometry_to_world: Matrix,
    definition_to_world: Matrix,
    part: Option<Part<'_>>,
) -> Metrics {
    let m = geometry_to_world;
    let mut r = Metrics::default();
    if let KernelEntityV2::Body {body}=entity {
        if super::super::native_subd::candidate(body) {
            let Ok(q)=super::super::native_subd::limit_quantities(body,|p|point(m,p)) else {
                r.area_m2=Quantity::Unavailable;r.volume_m3=Quantity::Unavailable;return r;
            };
            match part {
                None=>{
                    r.area_m2=Quantity::scalar(q.mass.area,true);
                    r.perimeter_m=Quantity::scalar(q.edge_lengths.iter().sum(),true);
                    if body.shells.iter().any(|s|s.kind==ShellKind::Outer) {
                        r.volume_m3=Quantity::scalar(q.mass.volume,true);
                        let p=q.mass.centroid;r.centroid_m=Some([p.x,p.y,p.z]);
                    }
                },
                Some(Part::Edge(id))=>r.length_m=Quantity::optional(body.edges.iter().position(|e|e.id.0==id).map(|i|q.edge_lengths[i]),true),
                Some(Part::Face(id))=>{
                    if let Some(i)=body.faces.iter().position(|f|f.id.0==id){
                        r.area_m2=Quantity::scalar(q.face_areas[i],true);
                        let edge_ids=body.faces[i].outer_loop.as_ref().and_then(|id|body.loops.iter().find(|l|&l.id==id));
                        r.perimeter_m=Quantity::optional(edge_ids.map(|l|l.coedges.iter().filter_map(|id|body.coedges.iter().find(|c|&c.id==id))
                            .filter_map(|c|body.edges.iter().position(|e|e.id==c.edge)).map(|i|q.edge_lengths[i]).sum()),true);
                    }else{r.area_m2=Quantity::Unavailable;r.perimeter_m=Quantity::Unavailable;}
                }
            }
            return r;
        }
    }
    match (entity, part) {
        (KernelEntityV2::Curve { curve, .. }, None) => {
            r.length_m = curve_length(curve, domain(curve), m);
            r.area_m2 = closed_curve_area(curve, m);
            if matches!(curve, Curve3D::Circle { .. } | Curve3D::Ellipse { .. })
                || matches!(curve,Curve3D::NurbsCurve{curve} if curve.closed)
            {
                r.perimeter_m = r.length_m
            }
        }
        (KernelEntityV2::Body { body }, Some(Part::Face(id))) => {
            if let Some(f) = body.faces.iter().find(|f| f.id.0 == id) {
                r.area_m2 = if body.faces.len() == 1 {
                    // For a one-face trimmed sheet, its native certified
                    // whole-body area is also precisely the selected face area.
                    body_area(body, m, definition_to_world)
                } else {
                    face_area(body, f, m)
                };
                r.perimeter_m = face_perimeter(body, f, m);
            } else {
                r.area_m2 = Quantity::Unavailable;
                r.perimeter_m = Quantity::Unavailable
            }
        }
        (KernelEntityV2::Body { body }, Some(Part::Edge(id))) => {
            r.length_m = body
                .edges
                .iter()
                .find(|e| e.id.0 == id)
                .map(|e| edge_length(e, m))
                .unwrap_or(Quantity::Unavailable);
        }
        (KernelEntityV2::Body { body }, None) => {
            r.area_m2 = body_area(body, m, definition_to_world);
            let solid = body.shells.iter().any(|s| s.kind == ShellKind::Outer)
                && !body.shells.iter().any(|s| s.kind == ShellKind::Open);
            if solid {
                r.volume_m3 = Quantity::Unavailable;
                if let Ok(q) = measure::volume_centroid(body, 1e-9) {
                    let [a, b, c] = columns(definition_to_world);
                    r.volume_m3 = Quantity::scalar(q.volume * a.cross(b).dot(c).abs(), false);
                    let p = point(definition_to_world, q.centroid);
                    if [p.x, p.y, p.z].into_iter().all(f64::is_finite) {
                        r.centroid_m = Some([p.x, p.y, p.z])
                    }
                }
            }
            // A body has no single projected footprint. Report the sum of its
            // unique native topological edges (one occurrence each), as named
            // in the report metadata; no triangle/display diagonals.
            r.perimeter_m = sum(body.edges.iter().map(|e| edge_length(e, m)));
        }
        _ => {}
    }
    r
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
        BodyId, RigidPlacement,
    };
    use super::*;
    use tomo_geom::Plane;
    const ID: Matrix = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    fn val(q: Quantity) -> f64 {
        match q {
            Quantity::AnalyticNumeric { value } | Quantity::NumericIntegral { value } => value,
            _ => panic!("{q:?}"),
        }
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-8, "{a} != {b}");
    }
    #[test]
    fn box_affine_volume_area_and_component_metrics() {
        let mut s = KernelSessionV2::new("quantity").unwrap();
        s.execute(KernelCommandV2::Box {
            id: BodyId("b".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 2.,
            depth: 3.,
            height: 4.,
        })
        .unwrap();
        let entity = s.entity(&EntityIdV2("b".into())).unwrap();
        let b = entity.body().unwrap();
        let r = metrics(entity, ID, ID, None);
        near(val(r.area_m2), 52.);
        near(val(r.volume_m3), 24.);
        let m = [
            [2., 0., 0., 10.],
            [0., 3., 0., 20.],
            [0., 0., 1., 30.],
            [0., 0., 0., 1.],
        ];
        let r = metrics(entity, m, m, None);
        near(val(r.area_m2), 176.);
        near(val(r.volume_m3), 144.);
        assert_eq!(r.centroid_m, Some([12., 24.5, 32.]));
        let face = b
            .faces
            .iter()
            .find(|f| matches!(&f.surface,Surface3D::Plane{frame} if frame.normal.z.abs()>0.99))
            .unwrap();
        let r = metrics(entity, m, m, Some(Part::Face(&face.id.0)));
        near(val(r.area_m2), 36.);
        near(val(r.perimeter_m), 26.);
        let edge = b
            .edges
            .iter()
            .find(|e| matches!(&e.curve,Curve3D::Line{start,end} if (start.y-end.y).abs()>2.9))
            .unwrap();
        near(
            val(metrics(entity, m, m, Some(Part::Edge(&edge.id.0))).length_m),
            9.,
        );
    }
    #[test]
    fn round_cylinder_face_preserves_native_circle_boundaries() {
        let mut s = KernelSessionV2::new("quantity-cylinder").unwrap();
        s.execute(KernelCommandV2::Cylinder {
            id: BodyId("c".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            radius: 2.,
            height: 3.,
        })
        .unwrap();
        let entity = s.entity(&EntityIdV2("c".into())).unwrap();
        let b = entity.body().unwrap();
        let r = metrics(entity, ID, ID, None);
        near(val(r.volume_m3), 12. * std::f64::consts::PI);
        near(val(r.area_m2), 20. * std::f64::consts::PI);
        let side = b
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
            .unwrap();
        let r = metrics(entity, ID, ID, Some(Part::Face(&side.id.0)));
        near(val(r.area_m2), 12. * std::f64::consts::PI);
        near(val(r.perimeter_m), 8. * std::f64::consts::PI);
    }

    #[test]
    fn curves_and_closed_area_from_master_geometry() {
        let ent = |curve| KernelEntityV2::Curve {
            id: EntityIdV2("curve".into()),
            curve,
        };
        let line = ent(Curve3D::Line {
            start: Vec3::zero(),
            end: Vec3::new(3., 4., 12.),
        });
        near(val(metrics(&line, ID, ID, None).length_m), 13.);
        let rect = ent(Curve3D::NurbsCurve {
            curve: NurbsCurve::from_polyline(
                &[
                    Vec3::zero(),
                    Vec3::new(3., 0., 0.),
                    Vec3::new(3., 4., 0.),
                    Vec3::new(0., 4., 0.),
                ],
                true,
            ),
        });
        let r = metrics(&rect, ID, ID, None);
        near(val(r.length_m), 14.);
        near(val(r.area_m2), 12.);
        let c = ent(Curve3D::Ellipse {
            frame: Plane::xy(),
            radius_x: 2.,
            radius_y: 1.,
        });
        let r = metrics(&c, ID, ID, None);
        near(val(r.length_m), 9.688448220547675);
        near(val(r.area_m2), TAU);
        let q = ent(Curve3D::NurbsCurve {
            curve: NurbsCurve::from_points(
                &[Vec3::zero(), Vec3::new(1., 1., 1.), Vec3::new(2., 0., 2.)],
                2,
                false,
            )
            .unwrap(),
        });
        near(
            val(metrics(&q, ID, ID, None).length_m),
            3f64.sqrt() + 2. * (1. / 2f64.sqrt()).asinh(),
        );
    }
}
