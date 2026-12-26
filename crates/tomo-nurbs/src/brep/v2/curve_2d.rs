//! Bounded planar curve operations with no fitting, snapping, or mesh
//! fallback. Unsupported geometry and unrepresentable calculations fail closed.

use super::{BrepV2Error, PCurve2D, ParameterRange, WeightedUv};
use std::f64::consts::{FRAC_PI_2 as Q, PI, TAU};

pub mod regions;
pub mod line_arrangement;
pub mod curve_events;
pub mod curved_arrangement;
pub mod offset_extensions;
pub mod corner_join;
pub mod picked_fillet;
mod oblique_chamfer;
pub mod split_extend;
pub type Point2 = [f64; 2];
type R<T> = Result<T, BrepV2Error>;
const Q3: f64 = 3. * Q;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveSense2D {
    Forward,
    Reversed,
}

impl CurveSense2D {
    fn reverse(self) -> Self {
        match self {
            Self::Forward => Self::Reversed,
            Self::Reversed => Self::Forward,
        }
    }
    fn sign(self) -> f64 {
        if self == Self::Forward {
            1.
        } else {
            -1.
        }
    }
}

/// Forward circles and arcs are counterclockwise. Arc limits are in one
/// principal turn; wraparound is represented by joining separate true arcs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve2D {
    Line {
        start: Point2,
        end: Point2,
    },
    Circle {
        center: Point2,
        radius: f64,
        sense: CurveSense2D,
    },
    Arc {
        center: Point2,
        radius: f64,
        min: f64,
        max: f64,
        sense: CurveSense2D,
    },
}
impl Curve2D {
    pub fn reversed(self) -> Self {
        match self {
            Self::Line { start, end } => Self::Line {
                start: end,
                end: start,
            },
            Self::Circle {
                center,
                radius,
                sense,
            } => Self::Circle {
                center,
                radius,
                sense: sense.reverse(),
            },
            Self::Arc {
                center,
                radius,
                min,
                max,
                sense,
            } => Self::Arc {
                center,
                radius,
                min,
                max,
                sense: sense.reverse(),
            },
        }
    }
}

fn invalid(field: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}
fn no(operation: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation,
        reason: reason.into(),
    }
}
fn deg(operation: &'static str, reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation,
        reason: reason.into(),
    }
}
fn finite(a: Point2) -> bool {
    a.into_iter().all(f64::is_finite)
}

// TwoSum: a rounded coordinate or gap must not be accepted as exact.
fn sum(a: f64, b: f64, op: &'static str) -> R<f64> {
    let s = a + b;
    let v = s - a;
    if !s.is_finite() || (a - (s - v)) + (b - v) != 0. {
        return Err(no(op, "exact coordinate addition is not representable"));
    }
    Ok(if s == 0. { 0. } else { s })
}
fn product(a: f64, b: f64, op: &'static str) -> R<f64> {
    let p = a * b;
    // The exact residual must itself be representable, rather than
    // disappearing by underflow in mul_add.
    let safe_floor = f64::MIN_POSITIVE * (1_u64 << 54) as f64;
    if !p.is_finite() || (a != 0. && b != 0. && p.abs() < safe_floor) || a.mul_add(b, -p) != 0. {
        return Err(no(op, "exact coordinate product is not representable"));
    }
    Ok(p)
}
fn direction(a: Point2, b: Point2) -> Option<Point2> {
    match (a[0] == b[0], a[1] == b[1]) {
        (false, true) => Some([if b[0] > a[0] { 1. } else { -1. }, 0.]),
        (true, false) => Some([0., if b[1] > a[1] { 1. } else { -1. }]),
        _ => None,
    }
}
fn shift(a: Point2, axis: Point2, t: f64, op: &'static str) -> R<Point2> {
    Ok([sum(a[0], axis[0] * t, op)?, sum(a[1], axis[1] * t, op)?])
}
fn radial(center: Point2, r: f64, op: &'static str) -> R<(Point2, Point2)> {
    if !finite(center) || !r.is_finite() || r <= 0. {
        return Err(invalid(
            "circle",
            "expected finite center and strictly positive radius",
        ));
    }
    Ok((
        [sum(center[0], -r, op)?, sum(center[1], -r, op)?],
        [sum(center[0], r, op)?, sum(center[1], r, op)?],
    ))
}
fn validate(curve: Curve2D, op: &'static str) -> R<()> {
    match curve {
        Curve2D::Line { start, end } => {
            if !finite(start) || !finite(end) || start == end {
                return Err(invalid("line", "expected distinct finite endpoints"));
            }
        }
        Curve2D::Circle { center, radius, .. } => {
            radial(center, radius, op)?;
        }
        Curve2D::Arc {
            center,
            radius,
            min,
            max,
            ..
        } => {
            if !(0. <= min && min < max && max <= TAU) || (min == 0. && max == TAU) {
                return Err(invalid(
                    "arc",
                    "expected a proper nonwrapped interval inside one turn",
                ));
            }
            radial(center, radius, op)?;
        }
    }
    Ok(())
}

// Match the session's 1 nm model tolerance for authored line coordinates,
// without changing the exact arithmetic used for topology predicates.
const LINE_EDIT_TOLERANCE: f64 = 1e-9;

fn rounded_add(a: f64, b: f64) -> (f64, f64) {
    let value = a + b;
    let v = value - a;
    (value, (a - (value - v)) + (b - v))
}

fn line_result(point: Point2, residual: Point2, op: &'static str) -> R<Point2> {
    let error2 = residual[0] * residual[0] + residual[1] * residual[1];
    if !finite(point) || !(error2 <= LINE_EDIT_TOLERANCE * LINE_EDIT_TOLERANCE) {
        return Err(no(op, "line coordinates exceed model precision"));
    }
    Ok(point.map(|v| if v == 0. { 0. } else { v }))
}

fn offset_line_exact(start: Point2, end: Point2, distance: f64, op: &'static str) -> R<Curve2D> {
    if let Some(d) = direction(start, end) {
        let left = [-d[1], d[0]];
        return Ok(Curve2D::Line {
            start: shift(start, left, distance, op)?,
            end: shift(end, left, distance, op)?,
        });
    }
    // Preserve the original exact displacement and addition where possible.
    let dx = sum(end[0], -start[0], op)?;
    let dy = sum(end[1], -start[1], op)?;
    let norm2 = sum(product(dx, dx, op)?, product(dy, dy, op)?, op)?;
    let norm = norm2.sqrt();
    if norm == 0. || product(norm, norm, op)? != norm2 {
        return Err(no(op, "line normal has no exact representable length"));
    }
    // Certify the final displacement, not the intermediate distance/norm.
    // On parallel (3,4) and (15,20) supports a distance of 5 must give
    // the same (-4,3), even though 5/25 isn't a binary fraction.
    use super::projection::Dyadic;
    let d = Dyadic::from_f64(distance)?;
    let n = Dyadic::from_f64(norm)?;
    let component = |v: f64| -> R<f64> {
        Dyadic::from_f64(v)?
            .mul(d)?
            .div_exact(n)
            .and_then(Dyadic::to_f64)
            .map_err(|_| no(op, "line offset displacement is not exactly representable"))
    };
    let delta = [component(-dy)?, component(dx)?];
    let apply =
        |p: Point2| -> R<Point2> { Ok([sum(p[0], delta[0], op)?, sum(p[1], delta[1], op)?]) };
    Ok(Curve2D::Line {
        start: apply(start)?,
        end: apply(end)?,
    })
}

fn offset_line(start: Point2, end: Point2, distance: f64, op: &'static str) -> R<Curve2D> {
    // Authored Offset witnesses replay and compare the original geometry
    // byte-for-byte. Keep the former exact result whenever one exists.
    if let Ok(legacy_exact) = offset_line_exact(start, end, distance, op) {
        return Ok(legacy_exact);
    }
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    let scale = dx.abs().max(dy.abs());
    if !scale.is_finite() || scale == 0. {
        return Err(no(op, "line direction is not representable"));
    }
    let (x, y) = (dx / scale, dy / scale);
    let norm = (x * x + y * y).sqrt();
    let delta = [(-y / norm) * distance, (x / norm) * distance];
    let along = |v: Point2| x.mul_add(v[0], y * v[1]) / norm;
    let across = |v: Point2| x.mul_add(v[1], -y * v[0]) / norm;
    let parallel_error = along(delta);
    let distance_error = across(delta) - distance;
    let apply = |p: Point2| -> R<Point2> {
        let (qx, rx) = rounded_add(p[0], delta[0]);
        let (qy, ry) = rounded_add(p[1], delta[1]);
        // Account for both the computed normal and the actual rounded
        // endpoint translation in the source's tangent/normal basis.
        let rounding = [rx, ry];
        let q = line_result(
            [qx, qy],
            [parallel_error - along(rounding), distance_error - across(rounding)],
            op,
        )?;
        if q == p {
            return Err(no(op, "offset vanishes at a line endpoint"));
        }
        Ok(q)
    };
    let (a, b) = (apply(start)?, apply(end)?);
    if a == b {
        return Err(deg(op, "offset collapses the line"));
    }
    Ok(Curve2D::Line { start: a, end: b })
}

fn trim_line_point(start: Point2, end: Point2, t: f64, op: &'static str) -> R<Point2> {
    if t == 0. {
        return Ok(start);
    }
    if t == 1. {
        return Ok(end);
    }
    // Anchor at the nearer endpoint. Account for the actual roundoff of
    // the subtraction, scaled displacement, and world-coordinate addition.
    let (a, b, u) = if t <= 0.5 {
        (start, end, t)
    } else {
        (end, start, 1. - t)
    };
    let coordinate = |i: usize| {
        let (delta, delta_err) = rounded_add(b[i], -a[i]);
        let scaled = delta * u;
        let mul_err = delta.mul_add(u, -scaled);
        let (p, add_err) = rounded_add(a[i], scaled);
        rounded_add(p, (add_err + mul_err) + delta_err * u)
    };
    let (x, rx) = coordinate(0);
    let (y, ry) = coordinate(1);
    line_result([x, y], [rx, ry], op)
}

/// Positive distance is left-of-travel, inward for forward circles/arcs.
pub fn offset_curve_2d(curve: Curve2D, distance: f64) -> R<Curve2D> {
    const OP: &str = "offset_curve_2d";
    validate(curve, OP)?;
    if !distance.is_finite() {
        return Err(invalid("distance", "expected finite signed distance"));
    }
    if distance == 0. {
        return Ok(curve);
    }
    let radius = |r, s: CurveSense2D| -> R<f64> {
        let a = sum(r, -s.sign() * distance, OP)?;
        if a <= 0. {
            return Err(deg(OP, "circular offset collapses or crosses the center"));
        }
        Ok(a)
    };
    let out = match curve {
        Curve2D::Line { start, end } => offset_line(start, end, distance, OP)?,
        Curve2D::Circle {
            center,
            radius: r,
            sense,
        } => Curve2D::Circle {
            center,
            radius: radius(r, sense)?,
            sense,
        },
        Curve2D::Arc {
            center,
            radius: r,
            min,
            max,
            sense,
        } => Curve2D::Arc {
            center,
            radius: radius(r, sense)?,
            min,
            max,
            sense,
        },
    };
    validate(out, OP)?;
    Ok(out)
}

/// Keep an increasing subinterval of the existing support. Lines use [0,1]
/// from start to end, circles [0,2π], arcs their absolute angular interval.
pub fn trim_curve_2d(curve: Curve2D, from: f64, to: f64) -> R<Curve2D> {
    const OP: &str = "trim_curve_2d";
    validate(curve, OP)?;
    let (lo, hi) = match curve {
        Curve2D::Line { .. } => (0., 1.),
        Curve2D::Circle { .. } => (0., TAU),
        Curve2D::Arc { min, max, .. } => (min, max),
    };
    if !(lo <= from && from < to && to <= hi) {
        return Err(invalid(
            "interval",
            "trim must have positive length within the existing support",
        ));
    }
    if (lo, hi) == (from, to) {
        return Ok(curve);
    }
    match curve {
        Curve2D::Line { start, end } => {
            let a = trim_line_point(start, end, from, OP)?;
            let b = trim_line_point(start, end, to, OP)?;
            if a == b {
                return Err(deg(OP, "trim interval collapses at model precision"));
            }
            if a == start && b == end {
                return Err(no(OP, "trim has no representable endpoint change"));
            }
            Ok(Curve2D::Line { start: a, end: b })
        }
        Curve2D::Circle {
            center,
            radius,
            sense,
        }
        | Curve2D::Arc {
            center,
            radius,
            sense,
            ..
        } => Ok(Curve2D::Arc {
            center,
            radius,
            min: from,
            max: to,
            sense,
        }),
    }
}

fn cardinal(t: f64) -> Option<Point2> {
    if t == 0. || t == TAU {
        Some([1., 0.])
    } else if t == Q {
        Some([0., 1.])
    } else if t == PI {
        Some([-1., 0.])
    } else if t == Q3 {
        Some([0., -1.])
    } else {
        None
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Point(Point2),
    Circular {
        center: Point2,
        radius: f64,
        angle: f64,
    },
}
fn ends(curve: Curve2D, op: &'static str) -> R<Option<[End; 2]>> {
    match curve {
        Curve2D::Line { start, end } => Ok(Some([End::Point(start), End::Point(end)])),
        Curve2D::Circle { .. } => Ok(None),
        Curve2D::Arc {
            center,
            radius,
            min,
            max,
            sense,
        } => {
            let at = |angle| -> R<End> {
                if let Some(d) = cardinal(angle) {
                    Ok(End::Point(shift(center, d, radius, op)?))
                } else {
                    Ok(End::Circular {
                        center,
                        radius,
                        angle,
                    })
                }
            };
            let mut p = [at(min)?, at(max)?];
            if sense == CurveSense2D::Reversed {
                p.reverse();
            }
            Ok(Some(p))
        }
    }
}

/// Join an ordered directed chain without snapping or rearranging it.
/// Non-cardinal endpoints join symbolically on the same circle and parameter.
pub fn join_curves_2d(curves: &[Curve2D], closed: bool) -> R<Vec<Curve2D>> {
    const OP: &str = "join_curves_2d";
    if curves.is_empty() {
        return Err(invalid("curves", "expected a nonempty chain"));
    }
    let (mut first, mut last) = (None, None);
    for &curve in curves {
        validate(curve, OP)?;
        let Some([a, b]) = ends(curve, OP)? else {
            if curves.len() == 1 && closed {
                return Ok(curves.to_vec());
            }
            return Err(no(OP, "a full circle cannot join a directed chain"));
        };
        if last.is_some_and(|p| p != a) {
            return Err(no(OP, "adjacent endpoints lack an exact identity"));
        }
        first.get_or_insert(a);
        last = Some(b);
    }
    if closed && first != last {
        return Err(no(OP, "closed chain has a genuine endpoint gap"));
    }
    Ok(curves.to_vec())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerEdit2D {
    pub incoming: Curve2D,
    pub connector: Curve2D,
    pub outgoing: Curve2D,
}
struct Corner {
    a: Point2,
    b: Point2,
    p: Point2,
    enter: Point2,
    leave: Point2,
}
fn corner(a: Curve2D, b: Curve2D, op: &'static str) -> R<Corner> {
    validate(a, op)?;
    validate(b, op)?;
    let (Curve2D::Line { start: a, end: p }, Curve2D::Line { start: q, end: b }) = (a, b) else {
        return Err(no(op, "requires two directed lines"));
    };
    let enter = direction(a, p).ok_or_else(|| no(op, "incoming line is not cardinal"))?;
    let leave = direction(q, b).ok_or_else(|| no(op, "outgoing line is not cardinal"))?;
    if p != q || enter[0] * leave[0] + enter[1] * leave[1] != 0. {
        return Err(no(op, "requires a shared perpendicular corner"));
    }
    Ok(Corner {
        a,
        b,
        p,
        enter,
        leave,
    })
}
impl Corner {
    fn setbacks(&self, a: f64, b: f64, op: &'static str) -> R<(Point2, Point2)> {
        if !a.is_finite() || !b.is_finite() || a <= 0. || b <= 0. {
            return Err(invalid(
                "setback",
                "expected finite strictly positive setbacks",
            ));
        }
        let p = shift(self.p, self.enter, -a, op)?;
        let q = shift(self.p, self.leave, b, op)?;
        if direction(self.a, p) != Some(self.enter) || direction(q, self.b) != Some(self.leave) {
            return Err(deg(op, "setback consumes or reverses an incident line"));
        }
        Ok((p, q))
    }
    fn output(self, p: Point2, q: Point2, connector: Curve2D) -> CornerEdit2D {
        CornerEdit2D {
            incoming: Curve2D::Line {
                start: self.a,
                end: p,
            },
            connector,
            outgoing: Curve2D::Line {
                start: q,
                end: self.b,
            },
        }
    }
}

pub(super) fn has_oblique_support(a: Curve2D, b: Curve2D) -> bool {
    [a, b].into_iter().any(|curve| {
        matches!(curve, Curve2D::Line { start, end } if start[0] != end[0] && start[1] != end[1])
    })
}

/// Chamfer a shared directed line-line corner with exactly representable setbacks.
pub fn chamfer_curve_2d(a: Curve2D, b: Curve2D, d0: f64, d1: f64) -> R<CornerEdit2D> {
    const OP: &str = "chamfer_curve_2d";
    if has_oblique_support(a, b) {
        return oblique_chamfer::chamfer(a, b, d0, d1, false, true);
    }
    let c = corner(a, b, OP)?;
    let (p, q) = c.setbacks(d0, d1, OP)?;
    Ok(c.output(p, q, Curve2D::Line { start: p, end: q }))
}

/// Fillet a perpendicular cardinal line-line corner with a true quarter arc.
pub fn fillet_curve_2d(a: Curve2D, b: Curve2D, radius: f64) -> R<CornerEdit2D> {
    const OP: &str = "fillet_curve_2d";
    let c = corner(a, b, OP)?;
    let (p, q) = c.setbacks(radius, radius, OP)?;
    let center = shift(p, c.leave, radius, OP)?;
    let d0 = [-c.leave[0], -c.leave[1]];
    let d1 = c.enter;
    let ccw = c.enter[0] * c.leave[1] - c.enter[1] * c.leave[0] > 0.;
    let (first, last) = if ccw { (d0, d1) } else { (d1, d0) };
    let table = [0., Q, PI, Q3, TAU];
    let angle = table
        .windows(2)
        .find(|w| cardinal(w[0]) == Some(first) && cardinal(w[1]) == Some(last))
        .ok_or_else(|| no(OP, "no certified quarter-arc interval"))?;
    let sense = if ccw {
        CurveSense2D::Forward
    } else {
        CurveSense2D::Reversed
    };
    let arc = Curve2D::Arc {
        center,
        radius,
        min: angle[0],
        max: angle[1],
        sense,
    };
    validate(arc, OP)?;
    if ends(arc, OP)? != Some([End::Point(p), End::Point(q)]) {
        return Err(no(OP, "fillet would not meet its exact tangent endpoints"));
    }
    Ok(c.output(p, q, arc))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveBoolean2D {
    Union,
    Intersection,
    Difference,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CurveRegion2D {
    /// Counterclockwise analytical outer boundary.
    pub outer: Vec<Curve2D>,
    /// Clockwise analytical internal boundaries.
    pub holes: Vec<Vec<Curve2D>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Rect { lo: Point2, hi: Point2 },
    Disk { center: Point2, radius: f64 },
}
impl Shape {
    fn ring(self) -> Vec<Curve2D> {
        match self {
            Self::Disk { center, radius } => vec![Curve2D::Circle {
                center,
                radius,
                sense: CurveSense2D::Forward,
            }],
            Self::Rect { lo, hi } => {
                let p = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
                (0..4)
                    .map(|i| Curve2D::Line {
                        start: p[i],
                        end: p[(i + 1) % 4],
                    })
                    .collect()
            }
        }
    }
    fn section(self) -> CurveRegion2D {
        CurveRegion2D {
            outer: self.ring(),
            holes: Vec::new(),
        }
    }
    fn bounds(self, op: &'static str) -> R<(Point2, Point2)> {
        match self {
            Self::Rect { lo, hi } => Ok((lo, hi)),
            Self::Disk { center, radius } => radial(center, radius, op),
        }
    }
}
fn classify(curves: &[Curve2D], op: &'static str) -> R<Shape> {
    join_curves_2d(curves, true)?;
    if let [Curve2D::Circle { center, radius, .. }] = curves {
        return Ok(Shape::Disk {
            center: *center,
            radius: *radius,
        });
    }
    let &[a, b, c, d] = curves else {
        return Err(no(op, "requires one full circle or four rectangle sides"));
    };
    let mut pts = [[0.; 2]; 4];
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for (i, line) in [a, b, c, d].into_iter().enumerate() {
        let Curve2D::Line { start, end } = line else {
            return Err(no(op, "a rectangle cannot contain an arc"));
        };
        direction(start, end).ok_or_else(|| no(op, "rectangle sides must be cardinal"))?;
        pts[i] = start;
        for j in 0..2 {
            lo[j] = lo[j].min(start[j]);
            hi[j] = hi[j].max(start[j]);
        }
    }
    if !(lo[0] < hi[0] && lo[1] < hi[1])
        || pts
            .iter()
            .enumerate()
            .any(|(i, p)| pts[..i].contains(p) || (0..2).any(|k| p[k] != lo[k] && p[k] != hi[k]))
    {
        return Err(no(op, "line loop is not an exact full rectangle"));
    }
    Ok(Shape::Rect { lo, hi })
}
fn square(x: f64, op: &'static str) -> R<(f64, f64)> {
    if x == 0. {
        return Ok((0., 0.));
    }
    let y = x * x;
    if !y.next_up().is_finite() {
        return Err(no(op, "distance enclosure overflow"));
    }
    Ok((y.next_down().max(0.), y.next_up()))
}
fn distance(a: Point2, b: Point2, op: &'static str) -> R<(f64, f64)> {
    let x = square(sum(a[0], -b[0], op)?, op)?;
    let y = square(sum(a[1], -b[1], op)?, op)?;
    let hi = (x.1 + y.1).next_up();
    if !hi.is_finite() {
        return Err(no(op, "distance enclosure overflow"));
    }
    Ok(((x.0 + y.0).next_down().max(0.), hi))
}
fn nested(a: Shape, b: Shape, op: &'static str) -> R<bool> {
    match (a, b) {
        (_, Shape::Rect { lo, hi }) => {
            let (p, q) = a.bounds(op)?;
            Ok((0..2).all(|i| lo[i] < p[i] && q[i] < hi[i]))
        }
        (
            Shape::Disk {
                center: p,
                radius: r,
            },
            Shape::Disk {
                center: q,
                radius: s,
            },
        ) => {
            if r >= s {
                return Ok(false);
            }
            if p == q {
                return Ok(true);
            }
            Ok(distance(p, q, op)?.1 < square(sum(s, -r, op)?, op)?.0)
        }
        (Shape::Rect { lo, hi }, Shape::Disk { center, radius }) => {
            let lower = square(radius, op)?.0;
            for p in [lo, [lo[0], hi[1]], hi, [hi[0], lo[1]]] {
                if distance(center, p, op)?.1 >= lower {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }
}

fn crossing_rectangle_regions(
    (a_min, a_max): (Point2, Point2),
    (b_min, b_max): (Point2, Point2),
    operation: CurveBoolean2D,
) -> R<Vec<CurveRegion2D>> {
    // The input bounds partition the plane into cells. Classify whole cells
    // with bound comparisons, then emit only exposed, counterclockwise edges.
    let coordinates = |axis| {
        let mut values = vec![a_min[axis], a_max[axis], b_min[axis], b_max[axis]];
        values.sort_unstable_by(f64::total_cmp);
        values.dedup();
        values
    };
    let (xs, ys) = (coordinates(0), coordinates(1));
    // At most three cells per axis, with a one-cell empty border.
    let mut inside = [[false; 5]; 5];
    for (i, x) in xs.windows(2).enumerate() {
        for (j, y) in ys.windows(2).enumerate() {
            let in_bounds = |lo: Point2, hi: Point2| {
                lo[0] <= x[0] && x[1] <= hi[0] && lo[1] <= y[0] && y[1] <= hi[1]
            };
            let (a, b) = (in_bounds(a_min, a_max), in_bounds(b_min, b_max));
            let keep = match operation {
                CurveBoolean2D::Union => a || b,
                CurveBoolean2D::Difference => a && !b,
                CurveBoolean2D::Intersection => a && b,
            };
            inside[i + 1][j + 1] = keep;
        }
    }
    let mut edges = std::collections::BTreeMap::new();
    for i in 1..xs.len() {
        for j in 1..ys.len() {
            if !inside[i][j] {
                continue;
            }
            let (a, b, c, d) = ((i - 1, j - 1), (i, j - 1), (i, j), (i - 1, j));
            for (neighbor, start, end) in [
                (inside[i][j - 1], a, b),
                (inside[i + 1][j], b, c),
                (inside[i][j + 1], c, d),
                (inside[i - 1][j], d, a),
            ] {
                if !neighbor {
                    edges.insert(start, end);
                }
            }
        }
    }

    // Positive-area overlap, outside strict nesting, gives simple disjoint
    // outer rings (no holes or vertex-only contacts between kept cells).
    let mut regions = Vec::new();
    while let Some((start, mut next)) = edges.pop_first() {
        let mut vertices = vec![start];
        while next != start {
            vertices.push(next);
            next = edges.remove(&next).ok_or_else(|| {
                deg("curve_boolean_2d", "rectangle boundary is not a closed ring")
            })?;
        }
        let n = vertices.len();
        let corners = (0..n)
            .filter_map(|i| {
                let before = vertices[(i + n - 1) % n];
                let here = vertices[i];
                let after = vertices[(i + 1) % n];
                (before.0 != after.0 && before.1 != after.1)
                    .then(|| [xs[here.0], ys[here.1]])
            })
            .collect::<Vec<_>>();
        regions.push(CurveRegion2D {
            outer: corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&start, &end)| Curve2D::Line { start, end })
                .collect(),
            holes: Vec::new(),
        });
    }
    Ok(regions)
}

/// Boolean of two simple single-loop operands, not approximate clipping.
/// Supported: exact equal, strictly separated or strictly nested disks and
/// rectangles; axis-aligned rectangles with positive-area overlap. Tangency
/// and general crossings of curved boundaries are not supported.
pub fn curve_boolean_2d(
    a: &[Curve2D],
    b: &[Curve2D],
    operation: CurveBoolean2D,
) -> R<Vec<CurveRegion2D>> {
    use CurveBoolean2D::*;
    const OP: &str = "curve_boolean_2d";
    let (a, b) = (classify(a, OP)?, classify(b, OP)?);
    if a == b {
        return Ok(if operation == Difference {
            vec![]
        } else {
            vec![a.section()]
        });
    }
    let ((p, q), (r, s)) = (a.bounds(OP)?, b.bounds(OP)?);
    let mut separated = (0..2).any(|i| q[i] < r[i] || s[i] < p[i]);
    if !separated {
        if let (
            Shape::Disk {
                center: p,
                radius: r,
            },
            Shape::Disk {
                center: q,
                radius: s,
            },
        ) = (a, b)
        {
            if p != q {
                separated = distance(p, q, OP)?.0 > square(sum(r, s, OP)?, OP)?.1;
            }
        }
    }
    if separated {
        return Ok(match operation {
            Union => vec![a.section(), b.section()],
            Intersection => vec![],
            Difference => vec![a.section()],
        });
    }
    if nested(a, b, OP)? {
        return Ok(match operation {
            Union => vec![b.section()],
            Intersection => vec![a.section()],
            Difference => vec![],
        });
    }
    if nested(b, a, OP)? {
        return Ok(match operation {
            Union => vec![a.section()],
            Intersection => vec![b.section()],
            Difference => vec![CurveRegion2D {
                outer: a.ring(),
                holes: vec![b.ring().into_iter().rev().map(Curve2D::reversed).collect()],
            }],
        });
    }
    if matches!((a, b), (Shape::Rect { .. }, Shape::Rect { .. })) {
        let lo = [p[0].max(r[0]), p[1].max(r[1])];
        let hi = [q[0].min(s[0]), q[1].min(s[1])];
        if lo[0] < hi[0] && lo[1] < hi[1] {
            return crossing_rectangle_regions((p, q), (r, s), operation);
        }
    }
    Err(no(
        OP,
        "tangent or crossing boundaries outside the certified planar Boolean family",
    ))
}

#[cfg(test)]
#[path = "curve_2d_tests.rs"]
mod tests;

/// Positive-weight planar NURBS in the exact existing PCurve2D vocabulary.
/// This wrapper owns the original record without fitting, rescaling weights,
/// or normalizing its absolute domain. Its supported endpoints are clamped.
#[derive(Clone, Debug, PartialEq)]
pub struct NurbsCurve2D(PCurve2D);

const MAX_NURBS_2D_DEGREE: usize = 16;
const MAX_NURBS_2D_CONTROLS: usize = 1024;
const UNIT_2D: ParameterRange = ParameterRange { min: 0., max: 1. };

fn exact_quotient(a: f64, b: f64, op: &'static str) -> R<f64> {
    if b == 0. || !b.is_finite() || !a.is_finite() {
        return Err(no(op, "unrepresentable rational division"));
    }
    if a == 0. {
        return Ok(0.);
    }
    let q = a / b;
    if product(q, b, op)? != a {
        return Err(no(
            op,
            "rational quotient has no exact binary64 representation",
        ));
    }
    Ok(q)
}
type Homogeneous2D = [f64; 3];
fn homogeneous(p: &WeightedUv, op: &'static str) -> R<Homogeneous2D> {
    Ok([
        product(p.position[0], p.weight, op)?,
        product(p.position[1], p.weight, op)?,
        p.weight,
    ])
}
fn euclidean(p: Homogeneous2D, op: &'static str) -> R<WeightedUv> {
    if !(p[2].is_finite() && p[2] > 0.) {
        return Err(no(op, "subdivision has no representable positive weight"));
    }
    Ok(WeightedUv {
        position: [
            exact_quotient(p[0], p[2], op)?,
            exact_quotient(p[1], p[2], op)?,
        ],
        weight: p[2],
    })
}

impl NurbsCurve2D {
    pub fn try_from_pcurve(chart: PCurve2D) -> R<Self> {
        const OP: &str = "nurbs_curve_2d";
        let PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } = &chart
        else {
            return Err(invalid("chart", "expected a NURBS PCurve2D"));
        };
        let p = *degree;
        let n = control_points.len();
        if p == 0 || p > MAX_NURBS_2D_DEGREE || n < p + 1 || n > MAX_NURBS_2D_CONTROLS {
            return Err(no(
                OP,
                "requires a bounded nonconstant positive-degree NURBS",
            ));
        }
        if knots.len() != n + p + 1
            || !knots.iter().all(|k| k.is_finite())
            || knots.windows(2).any(|k| k[0] > k[1])
            || !(domain.min.is_finite() && domain.max.is_finite() && domain.min < domain.max)
            || !knots[..=p].iter().all(|&k| k == domain.min)
            || !knots[n..].iter().all(|&k| k == domain.max)
            || knots[p + 1..n]
                .iter()
                .any(|&k| k <= domain.min || k >= domain.max)
        {
            return Err(no(OP, "requires a complete exactly clamped knot domain"));
        }
        let mut repeat = 0;
        let mut previous = None;
        for &k in &knots[p + 1..n] {
            if previous == Some(k) {
                repeat += 1;
            } else {
                repeat = 1;
                previous = Some(k);
            }
            if repeat > p {
                return Err(no(
                    OP,
                    "interior knot multiplicity would make a discontinuous curve",
                ));
            }
        }
        if control_points
            .iter()
            .any(|q| !finite(q.position) || !q.weight.is_finite() || q.weight <= 0.)
        {
            return Err(invalid(
                "control_points",
                "NURBS controls require finite positions and strictly positive finite weights",
            ));
        }
        if control_points
            .iter()
            .all(|q| q.position == control_points[0].position)
        {
            return Err(deg(OP, "constant control net is not a curve"));
        }
        Ok(Self(chart))
    }

    pub fn as_pcurve(&self) -> &PCurve2D {
        &self.0
    }
    pub fn into_pcurve(self) -> PCurve2D {
        self.0
    }

    fn data(&self) -> (usize, &[f64], &[WeightedUv], ParameterRange) {
        let PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } = &self.0
        else {
            unreachable!("NurbsCurve2D's private constructor only stores NURBS");
        };
        (*degree, knots, control_points, *domain)
    }
    pub fn domain(&self) -> ParameterRange {
        self.data().3
    }

    pub fn exact_endpoints(&self) -> [Point2; 2] {
        let cp = self.data().2;
        [cp[0].position, cp[cp.len() - 1].position]
    }

    /// Reverse traversal without reparameterizing the absolute domain.
    /// Multi-span internal knots are reflected only when exactly representable.
    pub fn reversed(&self) -> R<Self> {
        const OP: &str = "reverse_nurbs_curve_2d";
        let (degree, knots, poles, domain) = self.data();
        let reflect = |u: f64| {
            if u == domain.min {
                Ok(domain.max)
            } else if u == domain.max {
                Ok(domain.min)
            } else {
                sum(domain.min, sum(domain.max, -u, OP)?, OP)
            }
        };
        let knots = knots
            .iter()
            .rev()
            .copied()
            .map(reflect)
            .collect::<R<Vec<_>>>()?;
        Self::try_from_pcurve(PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points: poles.iter().rev().copied().collect(),
            domain,
        })
    }

    // A degree-multiplicity interior knot already has one shared Bézier
    // endpoint. The final insertion is a literal copy of that pole, with no
    // geometric arithmetic: left and right both retain the same raw weight.
    fn split_complete_break(&self, at: f64) -> R<[Self; 2]> {
        const OP: &str = "trim_nurbs_curve_2d";
        let (degree, knots, poles, domain) = self.data();
        if !(domain.min < at && at < domain.max) {
            return Err(invalid(
                "split",
                "split parameter must be inside the absolute NURBS domain",
            ));
        }
        let first = knots.partition_point(|&k| k < at);
        let last = knots.partition_point(|&k| k <= at);
        if last - first != degree {
            return Err(no(
                OP,
                "multi-span trim requires a complete multiplicity-degree interior knot",
            ));
        }
        let mut left_knots = knots[..last].to_vec();
        left_knots.push(at);
        let mut right_knots = vec![at];
        right_knots.extend_from_slice(&knots[first..]);
        let left = Self::try_from_pcurve(PCurve2D::NurbsCurve {
            degree,
            knots: left_knots,
            control_points: poles[..first].to_vec(),
            domain: ParameterRange {
                min: domain.min,
                max: at,
            },
        })?;
        let right = Self::try_from_pcurve(PCurve2D::NurbsCurve {
            degree,
            knots: right_knots,
            control_points: poles[first - 1..].to_vec(),
            domain: ParameterRange {
                min: at,
                max: domain.max,
            },
        })?;
        Ok([left, right])
    }

    /// Exact homogeneous blossom restriction of a clamped rational Bézier
    /// span or a literal split at an existing complete multi-span break.
    /// Insufficient floating representation is a typed refusal. A no-op
    /// retains the original record; nothing is fitted or sampled.
    pub fn trim(&self, from: f64, to: f64) -> R<Self> {
        const OP: &str = "trim_nurbs_curve_2d";
        let (degree, _, poles, domain) = self.data();
        if !(domain.min <= from && from < to && to <= domain.max) {
            return Err(invalid(
                "interval",
                "trim must have positive length inside its absolute NURBS domain",
            ));
        }
        if (from, to) == (domain.min, domain.max) {
            return Ok(self.clone());
        }
        if poles.len() != degree + 1 {
            let selected = if from == domain.min {
                self.clone()
            } else {
                let [_, right] = self.split_complete_break(from)?;
                right
            };
            if to == domain.max {
                return Ok(selected);
            }
            let [left, _] = selected.split_complete_break(to)?;
            return Ok(left);
        }
        let span = sum(domain.max, -domain.min, OP)?;
        let normalized = |u| -> R<f64> {
            if u == domain.min {
                return Ok(0.);
            }
            if u == domain.max {
                return Ok(1.);
            }
            exact_quotient(sum(u, -domain.min, OP)?, span, OP)
        };
        let (a, b) = (normalized(from)?, normalized(to)?);
        let work = poles
            .iter()
            .map(|p| homogeneous(p, OP))
            .collect::<R<Vec<_>>>()?;
        let mut cp = Vec::with_capacity(degree + 1);
        // Q_i = blossom(a repeated p-i times, b repeated i times).
        // Work in homogeneous coordinates throughout: an intermediate
        // Euclidean control need not be representable even if the final one is.
        for i in 0..=degree {
            let mut row = work.clone();
            for stage in 0..degree {
                let t = if stage < degree - i { a } else { b };
                if t == 1. {
                    for j in 0..degree - stage {
                        row[j] = row[j + 1];
                    }
                } else if t != 0. {
                    let complement = sum(1., -t, OP)?;
                    for j in 0..degree - stage {
                        for k in 0..3 {
                            row[j][k] = sum(
                                product(row[j][k], complement, OP)?,
                                product(row[j + 1][k], t, OP)?,
                                OP,
                            )?;
                        }
                    }
                }
            }
            cp.push(euclidean(row[0], OP)?);
        }
        let mut knots = vec![from; degree + 1];
        knots.extend(std::iter::repeat_n(to, degree + 1));
        Self::try_from_pcurve(PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points: cp,
            domain: ParameterRange { min: from, max: to },
        })
    }

    /// Both children retain their own absolute parameter intervals. No
    /// mutation is applied if either restriction cannot be certified.
    pub fn subdivide(&self, at: f64) -> R<[Self; 2]> {
        let d = self.domain();
        Ok([self.trim(d.min, at)?, self.trim(at, d.max)?])
    }
}

impl TryFrom<PCurve2D> for NurbsCurve2D {
    type Error = BrepV2Error;
    fn try_from(chart: PCurve2D) -> R<Self> {
        Self::try_from_pcurve(chart)
    }
}
impl From<NurbsCurve2D> for PCurve2D {
    fn from(curve: NurbsCurve2D) -> Self {
        curve.into_pcurve()
    }
}

/// Owning contract for edit paths accepting either native analytic primitives
/// or a positive-weight NURBS. Existing primitive entry points remain usable.
#[derive(Clone, Debug, PartialEq)]
pub enum ExactCurve2D {
    Primitive(Curve2D),
    Nurbs(NurbsCurve2D),
}
impl From<Curve2D> for ExactCurve2D {
    fn from(curve: Curve2D) -> Self {
        Self::Primitive(curve)
    }
}
impl From<NurbsCurve2D> for ExactCurve2D {
    fn from(curve: NurbsCurve2D) -> Self {
        Self::Nurbs(curve)
    }
}
impl TryFrom<PCurve2D> for ExactCurve2D {
    type Error = BrepV2Error;
    fn try_from(chart: PCurve2D) -> R<Self> {
        const OP: &str = "exact_curve_2d_pcurve";
        let primitive = match chart {
            PCurve2D::Line { start, end, domain } => {
                if domain != UNIT_2D {
                    return Err(no(
                        OP,
                        "primitive line conversion cannot drop an absolute non-unit domain",
                    ));
                }
                Curve2D::Line { start, end }
            }
            PCurve2D::Arc {
                center,
                radius,
                angles,
                reversed,
            } => {
                let sense = if reversed {
                    CurveSense2D::Reversed
                } else {
                    CurveSense2D::Forward
                };
                if (angles.min, angles.max) == (0., TAU) {
                    Curve2D::Circle {
                        center,
                        radius,
                        sense,
                    }
                } else {
                    Curve2D::Arc {
                        center,
                        radius,
                        min: angles.min,
                        max: angles.max,
                        sense,
                    }
                }
            }
            curve @ PCurve2D::NurbsCurve { .. } => return Ok(Self::Nurbs(curve.try_into()?)),
        };
        validate(primitive, OP)?;
        Ok(Self::Primitive(primitive))
    }
}
impl ExactCurve2D {
    pub fn to_pcurve(&self) -> R<PCurve2D> {
        let Self::Primitive(primitive) = self else {
            let Self::Nurbs(curve) = self else {
                unreachable!()
            };
            return Ok(curve.as_pcurve().clone());
        };
        validate(*primitive, "exact_curve_2d_pcurve")?;
        Ok(match *primitive {
            Curve2D::Line { start, end } => PCurve2D::Line {
                start,
                end,
                domain: UNIT_2D,
            },
            Curve2D::Circle {
                center,
                radius,
                sense,
            } => PCurve2D::Arc {
                center,
                radius,
                angles: ParameterRange { min: 0., max: TAU },
                reversed: sense == CurveSense2D::Reversed,
            },
            Curve2D::Arc {
                center,
                radius,
                min,
                max,
                sense,
            } => PCurve2D::Arc {
                center,
                radius,
                angles: ParameterRange { min, max },
                reversed: sense == CurveSense2D::Reversed,
            },
        })
    }

    pub fn trim(&self, from: f64, to: f64) -> R<Self> {
        match self {
            Self::Primitive(curve) => Ok(trim_curve_2d(*curve, from, to)?.into()),
            Self::Nurbs(curve) => Ok(curve.trim(from, to)?.into()),
        }
    }

    pub fn reversed(&self) -> R<Self> {
        match self {
            Self::Primitive(curve) => {
                validate(*curve, "reverse_curve_2d")?;
                Ok(curve.reversed().into())
            }
            Self::Nurbs(curve) => Ok(curve.reversed()?.into()),
        }
    }

    pub fn offset(&self, distance: f64) -> R<Self> {
        match self {
            Self::Primitive(curve) => Ok(offset_curve_2d(*curve, distance)?.into()),
            Self::Nurbs(_) if !distance.is_finite() => {
                Err(invalid("distance", "expected finite signed distance"))
            }
            Self::Nurbs(_) if distance == 0. => Ok(self.clone()),
            Self::Nurbs(_) => Err(no(
                "offset_curve_2d",
                "nonzero NURBS offset lacks a certified exact support",
            )),
        }
    }
}

/// Ordered exact G0 join of mixed analytic primitives and clamped NURBS.
/// Returns original components with their domains intact, not a refit curve.
pub fn join_exact_curves_2d(curves: &[ExactCurve2D], closed: bool) -> R<Vec<ExactCurve2D>> {
    const OP: &str = "join_curves_2d";
    if curves.is_empty() {
        return Err(invalid("curves", "expected a nonempty chain"));
    }
    let (mut first, mut last) = (None, None);
    for c in curves {
        let endpoint = match c {
            ExactCurve2D::Primitive(p) => {
                validate(*p, OP)?;
                ends(*p, OP)?
            }
            ExactCurve2D::Nurbs(n) => Some(n.exact_endpoints().map(End::Point)),
        };
        let Some([a, b]) = endpoint else {
            if curves.len() == 1 && closed {
                return Ok(curves.to_vec());
            }
            return Err(no(OP, "a full circle cannot join a directed chain"));
        };
        if last.is_some_and(|p| p != a) {
            return Err(no(OP, "adjacent endpoints lack an exact identity"));
        }
        first.get_or_insert(a);
        last = Some(b);
    }
    if closed && first != last {
        return Err(no(OP, "closed chain has a genuine endpoint gap"));
    }
    Ok(curves.to_vec())
}

/// Dispatch the certified analytic Boolean family without ever sampling or
/// flattening unsupported exact NURBS operands.
pub fn exact_curve_boolean_2d(
    a: &[ExactCurve2D],
    b: &[ExactCurve2D],
    operation: CurveBoolean2D,
) -> R<Vec<CurveRegion2D>> {
    let primitives = |curves: &[ExactCurve2D]| -> R<Vec<Curve2D>> {
        curves
            .iter()
            .map(|curve| match curve {
                ExactCurve2D::Primitive(p) => Ok(*p),
                ExactCurve2D::Nurbs(_) => Err(no(
                    "curve_boolean_2d",
                    "NURBS Boolean exact intersections and arrangement are not certified",
                )),
            })
            .collect()
    };
    curve_boolean_2d(&primitives(a)?, &primitives(b)?, operation)
}
