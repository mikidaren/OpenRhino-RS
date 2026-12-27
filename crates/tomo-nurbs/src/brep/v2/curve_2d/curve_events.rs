//! Pair events and exact-support spans for finite planar primitives.
//! The common chart is in model metres. No curve or root is tessellated.
use super::split_extend::line_cross;
use crate::brep::v2::{deterministic_curve_angles as angles, projection::Dyadic};
use std::cmp::Ordering;
use super::{cardinal, deg, finite, invalid, rounded_add, trim_line_point, Curve2D,
    CurveSense2D, Point2, R, LINE_EDIT_TOLERANCE as TOL, TAU};

const OP: &str = "planar_curve_events";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Intersection {
    pub point: Point2,
    /// Authored parameters, independent of traversal direction.
    pub parameters: [f64; 2],
    pub tangent: bool,
    /// Circles have a parameter seam, but no finite endpoint.
    pub at_endpoint: [bool; 2],
}

#[derive(Debug, PartialEq)]
pub enum PairEvents {
    Points(Vec<Intersection>),
    /// Identical infinite supports. The caller must compare finite domains
    /// before excluding or merging any overlap.
    SharedSupport,
}

#[derive(Debug, PartialEq)]
pub struct CurveSpan {
    pub curve: Curve2D,
    /// Native parameter interval, always increasing even for reversed arcs.
    pub interval: [f64; 2],
}

pub(super) fn domain(c: Curve2D) -> [f64; 2] {
    match c {
        Curve2D::Line { .. } => [0., 1.],
        Curve2D::Circle { .. } => [0., TAU],
        Curve2D::Arc { min, max, .. } => [min, max],
    }
}

fn circle(c: Curve2D) -> Option<(Point2, f64)> {
    match c {
        Curve2D::Circle { center, radius, .. } | Curve2D::Arc { center, radius, .. } => Some((center, radius)),
        _ => None,
    }
}

fn check(c: Curve2D) -> R<()> {
    let good = match c {
        Curve2D::Line { start, end } => finite(start) && finite(end) && start != end,
        _ => {
            let (center, radius) = circle(c).unwrap();
            let [a, b] = domain(c);
            finite(center) && radius.is_finite() && radius > 0. && 0. <= a && a < b && b <= TAU
        }
    };
    if good { Ok(()) } else { Err(invalid("curve", "invalid finite planar support")) }
}

fn delta(a: Point2, b: Point2) -> Point2 { [a[0] - b[0], a[1] - b[1]] }
// Keep sqrt deterministic across native/Wasm without gratuitously rounding
// ordinary finite squared lengths through a separate normalization.
fn norm(x: f64, y: f64) -> f64 {
    let square = x * x + y * y;
    if square.is_normal() { square.sqrt() } else { angles::radial_distance(x, y) }
}
fn distance(a: Point2, b: Point2) -> f64 {
    let p = delta(a, b);
    norm(p[0], p[1])
}
fn dif(a: Point2, b: Point2) -> [Point2; 2] {
    std::array::from_fn(|i| {
        let (hi, lo) = rounded_add(a[i], -b[i]);
        [lo, hi]
    })
}

fn square(x: Dyadic) -> R<Dyadic> { x.mul(x) }

fn exact_circle_contact(p: Point2, q: Point2, r: f64, s: f64, internal: bool) -> R<Ordering> {
    let d = Dyadic::from_f64;
    let (x, y) = (d(q[0])?.sub(d(p[0])?)?, d(q[1])?.sub(d(p[1])?)?);
    let radius = if internal { d(r)?.sub(d(s)?)? } else { d(r)?.add(d(s)?)? };
    let (major, minor) = if (q[0] - p[0]).abs() >= (q[1] - p[1]).abs() { (x, y) } else { (y, x) };
    Ok(square(major)?.sub(square(radius)?)?.add(square(minor)?)?.significand.cmp(&0))
}

fn exact_line_circle_sign(start: Point2, end: Point2, center: Point2, radius: f64) -> R<Ordering> {
    let d = Dyadic::from_f64;
    let (x, y) = (d(end[0])?.sub(d(start[0])?)?, d(end[1])?.sub(d(start[1])?)?);
    let (u, v) = (d(start[0])?.sub(d(center[0])?)?, d(start[1])?.sub(d(center[1])?)?);
    let cross = x.mul(v)?.sub(y.mul(u)?)?;
    let criterion = square(d(radius)?)?.mul(square(x)?.add(square(y)?)?)?.sub(square(cross)?)?;
    Ok(criterion.significand.cmp(&0))
}

fn compare_circle_contact(
    p: Point2, q: Point2, r: f64, s: f64, d: f64, bound: f64, internal: bool,
) -> R<Ordering> {
    if (d - bound).abs() > 8. * f64::EPSILON * d.max(bound) {
        return Ok(d.total_cmp(&bound));
    }
    exact_circle_contact(p, q, r, s, internal)
        .map_err(|_| deg(OP, "cannot certify near-tangent circle topology"))
}

pub(super) fn eval(c: Curve2D, t: f64) -> R<Point2> {
    if let Curve2D::Line { start, end } = c {
        return trim_line_point(start, end, t, OP);
    }
    let (center, radius) = circle(c).unwrap();
    let [x, y] = cardinal(t).unwrap_or_else(|| {
        let (s, c) = angles::sin_cos(t);
        [c, s]
    });
    let out = [radius.mul_add(x, center[0]), radius.mul_add(y, center[1])];
    if finite(out) { Ok(out) } else { Err(deg(OP, "unrepresentable circular point")) }
}

pub(super) fn angular(c: Curve2D, p: Point2) -> Option<f64> {
    let (center, _) = circle(c)?;
    let [x, y] = delta(p, center);
    let t = angles::bearing(x, y).rem_euclid(TAU);
    if matches!(c, Curve2D::Circle { .. }) { return Some(if t == TAU { 0. } else { t }); }
    let [lo, hi] = domain(c);
    // Compare circular phase at the seam, retaining the authored endpoint token
    // only for normal evaluation roundoff, not as a modelling-tolerance weld.
    let eps = 8. * f64::EPSILON * TAU;
    for at in [lo, hi] {
        let gap = (t - at).abs();
        if gap.min(TAU - gap) <= eps { return Some(at); }
    }
    (lo <= t && t <= hi).then_some(t)
}

fn event(a: Curve2D, b: Curve2D, p: Point2, t: f64, u: f64, tangent: bool) -> R<Intersection> {
    let (pa, pb) = (eval(a,t)?, eval(b,u)?);
    if !finite(p) || !(distance(pa, p) <= TOL && distance(pb, p) <= TOL) {
        return Err(deg(OP, "intersection lies outside model precision"));
    }
    let endpoint = |c, t| !matches!(c, Curve2D::Circle { .. }) && domain(c).contains(&t);
    let at_endpoint = [endpoint(a,t), endpoint(b,u)];
    let point = if at_endpoint[0] { pa } else if at_endpoint[1] { pb } else { p };
    if distance(pa, point) > TOL || distance(pb, point) > TOL {
        return Err(deg(OP, "source endpoints do not agree at model precision"));
    }
    Ok(Intersection { point, parameters: [t, u], tangent, at_endpoint })
}

fn append_circles(a: Curve2D, b: Curve2D, out: &mut Vec<Intersection>, p: Point2, tangent: bool) -> R<()> {
    if let (Some(t), Some(u)) = (angular(a, p), angular(b, p)) {
        out.push(event(a, b, p, t, u, tangent)?);
    }
    Ok(())
}

fn line_circle(line: Curve2D, conic: Curve2D) -> R<Vec<Intersection>> {
    let Curve2D::Line { start, end } = line else { unreachable!() };
    let (center, radius) = circle(conic).unwrap();
    let d = delta(end, start);
    let length = norm(d[0], d[1]);
    let u = [d[0] / length, d[1] / length];
    let offset = delta(start, center);
    let side = line_cross(dif(end, start), dif(start, center)) / length;
    let gap = radius - side.abs();
    if !gap.is_finite() { return Err(deg(OP, "unrepresentable line–circle discriminant")); }
    let order = if gap.abs() > 8. * f64::EPSILON * radius.max(side.abs()) {
        gap.total_cmp(&0.)
    } else {
        exact_line_circle_sign(start, end, center, radius)
            .map_err(|_| deg(OP, "cannot certify near-tangent line–circle topology"))?
    };
    if order == Ordering::Less { return Ok(vec![]); }
    let tangent = order == Ordering::Equal;
    let foot = [-u[1] * side, u[0] * side];
    let height = gap.sqrt() * radius.sqrt() * (1. + side.abs() / radius).sqrt();
    if !tangent && !(height > 0. && height.is_finite()) {
        return Err(deg(OP, "line–circle intersections collapse at model precision"));
    }
    let shifts = if tangent { vec![0.] } else { vec![-height, height] };
    let mut out = Vec::new();
    for shift in shifts {
        let t = (shift - u[0].mul_add(offset[0], u[1] * offset[1])) / length;
        if !(0. ..=1.).contains(&t) { continue; }
        let p = [center[0] + u[0].mul_add(shift, foot[0]), center[1] + u[1].mul_add(shift, foot[1])];
        if let Some(s) = angular(conic, p) {
            out.push(event(line, conic, p, t, s, tangent)?);
        }
    }
    Ok(out)
}

/// Intersect two finite analytic primitives without discarding tangent or
/// endpoint events. Shared-support pairs remain explicit for overlap handling.
pub fn intersect_curves(a: Curve2D, b: Curve2D) -> R<PairEvents> {
    check(a)?;
    check(b)?;
    use Curve2D::Line;
    let mut out = match (a, b) {
        (Line { start: p, end: q }, Line { start: r, end: s }) => {
            let (d, e, z) = (dif(q, p), dif(s, r), dif(r, p));
            let (den, t, u) = (line_cross(d, e), line_cross(z, e), line_cross(z, d));
            if ![den,t,u].iter().all(|v| v.is_finite()) {
                return Err(deg(OP, "unrepresentable line intersection"));
            }
            if den == 0. {
                return Ok(if u == 0. { PairEvents::SharedSupport } else { PairEvents::Points(vec![]) });
            }
            let (t, u) = (t / den, u / den);
            if (0. ..=1.).contains(&t) && (0. ..=1.).contains(&u) {
                vec![event(a, b, eval(a,t)?, t, u, false)?]
            } else { vec![] }
        }
        (Line { .. }, _) => line_circle(a,b)?,
        (_, Line { .. }) => line_circle(b,a)?.into_iter().map(|mut hit| {
            hit.parameters.swap(0,1);
            hit.at_endpoint.swap(0,1);
            hit
        }).collect(),
        _ => {
            let ((p, r), (q, s)) = (circle(a).unwrap(), circle(b).unwrap());
            if p == q {
                return Ok(if r == s { PairEvents::SharedSupport } else { PairEvents::Points(vec![]) });
            }
            let v = delta(q, p);
            let d = norm(v[0], v[1]);
            let (sum, dif) = (r + s, (r - s).abs());
            if !d.is_finite() || !sum.is_finite() {
                return Err(deg(OP, "unrepresentable circle intersection"));
            }
            let outer = compare_circle_contact(p, q, r, s, d, sum, false)?;
            let inner = compare_circle_contact(p, q, r, s, d, dif, true)?;
            if outer == Ordering::Greater || inner == Ordering::Less {
                return Ok(PairEvents::Points(vec![]));
            }
            let tangent = outer == Ordering::Equal || inner == Ordering::Equal;
            let u = [v[0] / d, v[1] / d];
            let base = (d + ((r - s) / d) * sum) * 0.5;
            let h = ((sum - d).sqrt() * (sum + d).sqrt())
                * (((d - dif) / d).sqrt() * (1. + dif / d).sqrt()) * 0.5;
            let origin = [u[0].mul_add(base, p[0]), u[1].mul_add(base, p[1])];
            let mut out = Vec::new();
            if !tangent && !(h > 0. && h.is_finite()) {
                return Err(deg(OP, "circle intersections collapse at model precision"));
            }
            let offsets = if tangent { vec![0.] } else { vec![-h, h] };
            for v in offsets {
                append_circles(a, b, &mut out, [(-u[1]).mul_add(v, origin[0]), u[0].mul_add(v, origin[1])], tangent)?;
            }
            out
        }
    };
    out.sort_by(|a, b| a.parameters[0].total_cmp(&b.parameters[0]));
    if out.len() == 2 && (out[0].point == out[1].point || out[0].parameters[0] == out[1].parameters[0]
        || out[0].parameters[1] == out[1].parameters[1]) {
        return Err(deg(OP, "two intersection events cannot be distinguished"));
    }
    Ok(PairEvents::Points(out))
}

/// Split at the original support parameters, not at raster/display vertices.
/// Circles use the authored zero-angle seam; reversed spans are returned in traversal order.
pub fn split_spans(curve: Curve2D, cuts: &[f64]) -> R<Vec<CurveSpan>> {
    check(curve)?;
    let [lo, hi] = domain(curve);
    if cuts.iter().any(|&t| !(lo <= t && t <= hi)) {
        return Err(invalid("cuts", "parameter outside the finite source"));
    }
    let mut stops = Vec::from(cuts);
    stops.extend([lo, hi]);
    stops.sort_by(f64::total_cmp);
    stops.dedup();
    let mut spans = Vec::new();
    for w in stops.windows(2) {
        let [from, to] = [w[0], w[1]];
        let piece = if [from,to] == [lo,hi] { curve } else {
            match curve {
                Curve2D::Line { .. } => {
                    let (start,end) = (eval(curve,from)?,eval(curve,to)?);
                    if start == end { return Err(deg(OP, "split span collapses at model precision")); }
                    Curve2D::Line { start,end }
                }
                Curve2D::Circle { center,radius,sense } | Curve2D::Arc { center,radius,sense,.. } =>
                    Curve2D::Arc { center,radius,min:from,max:to,sense },
            }
        };
        spans.push(CurveSpan { curve: piece, interval: [from,to] });
    }
    if matches!(curve, Curve2D::Arc { sense: CurveSense2D::Reversed, .. } | Curve2D::Circle { sense: CurveSense2D::Reversed, .. }) {
        spans.reverse();
    }
    Ok(spans)
}

#[cfg(test)]
#[path = "curve_events_tests.rs"]
mod tests;
