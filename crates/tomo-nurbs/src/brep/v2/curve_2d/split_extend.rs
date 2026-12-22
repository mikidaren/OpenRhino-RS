//! Bounded multi-cutter operations. Intersection parameters are exact dyadics
//! or exact cardinal angle tokens; no fitting or tolerance snapping.
use super::*;
const OP: &str = "split_extend_2d";
const CAP: usize = 64;
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPiece2D {
    /// Increasing source support parameters. A circle may wrap beyond TAU.
    pub from: f64,
    pub to: f64,
    /// In source traversal direction; a wrapped interval owns two arcs.
    pub curves: Vec<Curve2D>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendEnd2D {
    Start,
    End,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendMode2D {
    Line,
    Arc,
    Smooth,
}
fn add(a: f64, b: f64) -> R<f64> {
    sum(a, b, OP)
}
fn sub(a: f64, b: f64) -> R<f64> {
    add(a, -b)
}
fn mul(a: f64, b: f64) -> R<f64> {
    product(a, b, OP)
}
fn div(a: f64, b: f64) -> R<f64> {
    if b == 0. {
        return Err(deg(OP, "zero intersection divisor"));
    }
    let q = a / b;
    if mul(q, b)? == a {
        Ok(q)
    } else {
        Err(no(OP, "intersection quotient not exactly representable"))
    }
}
fn plus(a: Point2, b: Point2) -> R<Point2> {
    Ok([add(a[0], b[0])?, add(a[1], b[1])?])
}
fn minus(a: Point2, b: Point2) -> R<Point2> {
    Ok([sub(a[0], b[0])?, sub(a[1], b[1])?])
}
fn scale(a: Point2, t: f64) -> R<Point2> {
    Ok([mul(a[0], t)?, mul(a[1], t)?])
}
fn cross(a: Point2, b: Point2) -> R<f64> {
    sub(mul(a[0], b[1])?, mul(a[1], b[0])?)
}
fn dot(a: Point2, b: Point2) -> R<f64> {
    add(mul(a[0], b[0])?, mul(a[1], b[1])?)
}
fn sqrt_exact(x: f64) -> R<f64> {
    let s = x.sqrt();
    if mul(s, s)? == x {
        Ok(s)
    } else {
        Err(no(OP, "nonrepresentable exact intersection root"))
    }
}
fn primitive(c: &ExactCurve2D) -> R<Curve2D> {
    let ExactCurve2D::Primitive(c) = c else {
        return Err(no(OP, "NURBS cutter intersection/extension not certified"));
    };
    validate(*c, OP)?;
    Ok(*c)
}
fn circle(c: Curve2D) -> Option<(Point2, f64)> {
    match c {
        Curve2D::Circle { center, radius, .. } | Curve2D::Arc { center, radius, .. } => {
            Some((center, radius))
        }
        _ => None,
    }
}
fn line(c: Curve2D) -> Option<(Point2, Point2)> {
    match c {
        Curve2D::Line { start, end } => Some((start, end)),
        _ => None,
    }
}
fn limits(c: Curve2D) -> (f64, f64) {
    match c {
        Curve2D::Line { .. } => (0., 1.),
        Curve2D::Circle { .. } => (0., TAU),
        Curve2D::Arc { min, max, .. } => (min, max),
    }
}
fn is_reversed(c: Curve2D) -> bool {
    matches!(
        c,
        Curve2D::Arc {
            sense: CurveSense2D::Reversed,
            ..
        } | Curve2D::Circle {
            sense: CurveSense2D::Reversed,
            ..
        }
    )
}
fn line_circle(o: Point2, d: Point2, c: Point2, r: f64) -> R<Vec<Point2>> {
    let q = minus(o, c)?;
    let a = dot(d, d)?;
    if a <= 0. {
        return Err(deg(OP, "zero support line"));
    }
    let b = dot(q, d)?;
    let c0 = sub(dot(q, q)?, mul(r, r)?)?;
    let discriminant = sub(mul(b, b)?, mul(a, c0)?)?;
    if discriminant < 0. {
        return Ok(vec![]);
    }
    if discriminant == 0. {
        return Err(deg(OP, "tangent cutter"));
    }
    let h = sqrt_exact(discriminant)?;
    let mut out = vec![];
    for v in [-h, h] {
        // The cutter parameter itself is not an output. Cross-multiply
        // before division so an exact Cartesian intersection may survive a
        // non-dyadic cutter parameter (target parameter is checked later).
        let num = add(-b, v)?;
        let p = plus(o, [div(mul(d[0], num)?, a)?, div(mul(d[1], num)?, a)?])?;
        if dot(minus(p, c)?, minus(p, c)?)? != mul(r, r)? {
            return Err(no(OP, "unproved line/circle point"));
        }
        out.push(p)
    }
    Ok(out)
}
/// All infinite-support transverse intersections; exact roots are required
/// before filtering finite domains. Collinear/coincident and tangencies refuse.
fn supports(a: Curve2D, b: Curve2D) -> R<Vec<Point2>> {
    match (line(a), line(b), circle(a), circle(b)) {
        (Some((p, q)), Some((r, s)), _, _) => {
            let d = minus(q, p)?;
            let e = minus(s, r)?;
            let z = minus(r, p)?;
            let den = cross(d, e)?;
            if den == 0. {
                if cross(z, d)? == 0. {
                    return Err(deg(OP, "collinear cutter support"));
                }
                return Ok(vec![]);
            }
            let num = cross(z, e)?;
            let x = plus(p, [div(mul(d[0], num)?, den)?, div(mul(d[1], num)?, den)?])?;
            if cross(minus(x, r)?, e)? != 0. {
                return Err(no(OP, "line supports disagree"));
            }
            Ok(vec![x])
        }
        (Some((p, q)), _, _, Some((c, r))) => line_circle(p, minus(q, p)?, c, r),
        (_, Some((p, q)), Some((c, r)), _) => line_circle(p, minus(q, p)?, c, r),
        (_, _, Some((a, r)), Some((b, s))) => {
            let d = minus(b, a)?;
            let d2 = dot(d, d)?;
            if d2 == 0. {
                return if r == s {
                    Err(deg(OP, "coincident circle supports"))
                } else {
                    Ok(vec![])
                };
            }
            let rhs = add(sub(mul(r, r)?, mul(s, s)?)?, d2)?;
            let t = div(rhs, mul(2., d2)?)?;
            let o = plus(a, scale(d, t)?)?;
            let points = line_circle(o, [-d[1], d[0]], a, r)?;
            for p in &points {
                let q = minus(*p, b)?;
                if dot(q, q)? != mul(s, s)? {
                    return Err(no(OP, "circle supports disagree"));
                }
            }
            Ok(points)
        }
        _ => Err(no(OP, "unsupported support pair")),
    }
}
fn line_parameter(a: Point2, b: Point2, p: Point2) -> R<f64> {
    let d = minus(b, a)?;
    let k = usize::from(d[0] == 0.);
    let t = div(sub(p[k], a[k])?, d[k])?;
    if plus(a, scale(d, t)?)? != p {
        return Err(no(OP, "point not exactly on support"));
    }
    Ok(t)
}
fn angular_parameter(c: Point2, r: f64, p: Point2) -> R<f64> {
    let q = minus(p, c)?;
    if q == [r, 0.] {
        Ok(0.)
    } else if q == [0., r] {
        Ok(Q)
    } else if q == [-r, 0.] {
        Ok(PI)
    } else if q == [0., -r] {
        Ok(Q3)
    } else {
        Err(no(
            OP,
            "noncardinal angular intersection has no exact angle token",
        ))
    }
}
fn parameter(c: Curve2D, p: Point2) -> R<f64> {
    if let Some((a, b)) = line(c) {
        return line_parameter(a, b, p);
    }
    let (o, r) = circle(c).unwrap();
    let mut t = angular_parameter(o, r, p)?;
    if t == 0. && matches!(c,Curve2D::Arc{min,max,..}if min>0. && max==TAU) {
        t = TAU
    }
    Ok(t)
}
fn on_finite(c: Curve2D, p: Point2) -> R<bool> {
    if let Some((a, b)) = line(c) {
        // Only the target needs a retained exact source parameter. A finite
        // cutter's membership is a Cartesian support and bounds predicate.
        if cross(minus(b, a)?, minus(p, a)?)? != 0. {
            return Err(no(OP, "cutter support mismatch"));
        }
        if p == a || p == b {
            return Err(deg(OP, "cutter endpoint contact"));
        }
        return Ok((0..2).all(|i| p[i] >= a[i].min(b[i]) && p[i] <= a[i].max(b[i])));
    }
    if matches!(c, Curve2D::Circle { .. }) {
        return Ok(true);
    }
    let t = parameter(c, p)?;
    let (lo, hi) = limits(c);
    if t == lo || t == hi {
        return Err(deg(OP, "cutter endpoint contact"));
    }
    Ok(lo < t && t < hi)
}
fn cuts(target: Curve2D, cutters: &[ExactCurve2D]) -> R<Vec<f64>> {
    if cutters.is_empty() || cutters.len() > CAP {
        return Err(invalid("cutters", "expected 1..64 cutters"));
    }
    let mut ts = vec![];
    let (lo, hi) = limits(target);
    for c in cutters {
        let c = primitive(c)?;
        for p in supports(target, c)? {
            if !on_finite(c, p)? {
                continue;
            }
            let t = parameter(target, p)?;
            if !matches!(target, Curve2D::Circle { .. }) && (t == lo || t == hi) {
                return Err(deg(OP, "target endpoint contact"));
            }
            if t >= lo && t < hi {
                ts.push(t)
            }
        }
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| *a == *b);
    if ts.is_empty() {
        return Err(deg(OP, "no interior intersection"));
    }
    Ok(ts)
}
fn piece(c: Curve2D, a: f64, b: f64) -> R<SplitPiece2D> {
    let mut curves = if b > TAU && matches!(c, Curve2D::Circle { .. }) {
        vec![
            trim_curve_2d(c, a, TAU)?,
            trim_curve_2d(c, 0., sub(b, TAU)?)?,
        ]
    } else {
        vec![trim_curve_2d(c, a, b)?]
    };
    if is_reversed(c) {
        curves.reverse()
    }
    Ok(SplitPiece2D {
        from: a,
        to: b,
        curves,
    })
}
/// Split a finite target at the distinct intersections with all cutters.
pub fn split_by_cutters_2d(
    target: &ExactCurve2D,
    cutters: &[ExactCurve2D],
) -> R<Vec<SplitPiece2D>> {
    split_by_cutters_and_points_2d(target, cutters, &[])
}
/// Preserve authored point cuts along with finite cutter intersections. A
/// point is evidence only on the exact finite support, never a nearest snap.
pub(crate) fn split_by_cutters_and_points_2d(
    target: &ExactCurve2D,
    cutters: &[ExactCurve2D],
    points: &[Point2],
) -> R<Vec<SplitPiece2D>> {
    let c = primitive(target)?;
    if points.len() + cutters.len() == 0 || points.len() + cutters.len() > CAP {
        return Err(invalid("cutters", "expected 1..64 cutters and points"));
    }
    let mut ts = if cutters.is_empty() {
        vec![]
    } else {
        cuts(c, cutters)?
    };
    let (lo, hi) = limits(c);
    for &p in points {
        let t = parameter(c, p)?;
        if !matches!(c, Curve2D::Circle { .. }) && !(lo < t && t < hi) {
            return Err(deg(OP, "point does not lie inside the finite target"));
        }
        ts.push(t);
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| *a == *b);
    let mut out = vec![];
    if matches!(c, Curve2D::Circle { .. }) {
        if ts.len() < 2 {
            return Err(deg(
                OP,
                "a single circular split cannot produce proper distinct pieces",
            ));
        }
        ts.push(add(ts[0], TAU)?);
    } else {
        let (lo, hi) = limits(c);
        ts.insert(0, lo);
        ts.push(hi)
    }
    for ab in ts.windows(2) {
        out.push(piece(c, ab[0], ab[1])?)
    }
    if is_reversed(c) {
        out.reverse()
    }
    Ok(out)
}
/// Delete the selected source interval; picking at a split node is ambiguous.
pub fn trim_by_cutters_2d(
    target: &ExactCurve2D,
    cutters: &[ExactCurve2D],
    remove_at: f64,
) -> R<Vec<SplitPiece2D>> {
    let c = primitive(target)?;
    let (lo, hi) = limits(c);
    if !remove_at.is_finite() || remove_at < lo || remove_at > hi {
        return Err(invalid("remove_at", "outside source support interval"));
    }
    let mut p = split_by_cutters_2d(target, cutters)?;
    let mut selected = vec![];
    for (i, x) in p.iter().enumerate() {
        let mut t = remove_at;
        if matches!(c, Curve2D::Circle { .. }) && x.to > TAU && t < x.from {
            t = add(t, TAU)?
        }
        if t == x.from || t == x.to {
            return Err(deg(OP, "selection on split node"));
        }
        if x.from < t && t < x.to {
            selected.push(i)
        }
    }
    let [i] = selected.as_slice() else {
        return Err(deg(OP, "ambiguous trim selection"));
    };
    p.remove(*i);
    Ok(p)
}
fn extension_mode(c: Curve2D, mode: ExtendMode2D) -> R<()> {
    if matches!(c, Curve2D::Circle { .. })
        || matches!(
            (c, mode),
            (Curve2D::Line { .. }, ExtendMode2D::Arc) | (Curve2D::Arc { .. }, ExtendMode2D::Line)
        )
    {
        return Err(no(OP, "requires matching analytic continuation mode"));
    }
    Ok(())
}
fn low_end(c: Curve2D, end: ExtendEnd2D) -> bool {
    (end == ExtendEnd2D::Start) != is_reversed(c)
}
fn extend_parameter(c: Curve2D, end: ExtendEnd2D, t: f64) -> R<Curve2D> {
    let low = low_end(c, end);
    let (a, b) = limits(c);
    if !(if low { t < a } else { t > b }) {
        return Err(deg(OP, "extension must increase curve length"));
    }
    let out = match c {
        Curve2D::Line { start, end } => {
            let p = plus(start, scale(minus(end, start)?, t)?)?;
            if low {
                Curve2D::Line { start: p, end }
            } else {
                Curve2D::Line { start, end: p }
            }
        }
        Curve2D::Arc {
            center,
            radius,
            min,
            max,
            sense,
        } => Curve2D::Arc {
            center,
            radius,
            min: if low { t } else { min },
            max: if low { max } else { t },
            sense,
        },
        _ => return Err(no(OP, "cannot extend closed curve")),
    };
    validate(out, OP)?;
    Ok(out)
}
/// Exact extension by physical length; Smooth is the same analytic support
/// continuation for a line or circular arc, not fitted NURBS extrapolation.
pub fn extend_2d(
    curve: &ExactCurve2D,
    end: ExtendEnd2D,
    mode: ExtendMode2D,
    distance: f64,
) -> R<Curve2D> {
    let c = primitive(curve)?;
    extension_mode(c, mode)?;
    if !distance.is_finite() || distance <= 0. {
        return Err(invalid("distance", "positive finite length required"));
    }
    if let Some((a, b)) = line(c) {
        // Extension owns metric displacement, not a source interval. Avoid
        // requiring distance/segment_length itself to fit binary64 (6m + 2m
        // has exact endpoints even though its relative parameter is 1/3).
        let displacement = if let Some(unit) = direction(a, b) {
            scale(unit, distance)?
        } else {
            let d = minus(b, a)?;
            let length = sqrt_exact(dot(d, d)?)?;
            [
                div(mul(d[0], distance)?, length)?,
                div(mul(d[1], distance)?, length)?,
            ]
        };
        let out = if end == ExtendEnd2D::Start {
            Curve2D::Line {
                start: minus(a, displacement)?,
                end: b,
            }
        } else {
            Curve2D::Line {
                start: a,
                end: plus(b, displacement)?,
            }
        };
        validate(out, OP)?;
        return Ok(out);
    }
    let delta = div(distance, circle(c).unwrap().1)?;
    let (a, b) = limits(c);
    let t = if low_end(c, end) {
        sub(a, delta)?
    } else {
        add(b, delta)?
    };
    extend_parameter(c, end, t)
}
/// Extend along the same support to the nearest eligible finite cutter.
pub fn extend_to_cutters_2d(
    curve: &ExactCurve2D,
    end: ExtendEnd2D,
    mode: ExtendMode2D,
    cutters: &[ExactCurve2D],
) -> R<Curve2D> {
    let c = primitive(curve)?;
    extension_mode(c, mode)?;
    if cutters.is_empty() || cutters.len() > CAP {
        return Err(invalid("cutters", "expected 1..64 cutters"));
    }
    if let Some((a, b)) = line(c) {
        if let Some(axis) = direction(a, b) {
            // Rebase the infinite Cartesian support at the selected endpoint
            // with a signed unit direction; boundary location need not have
            // a representable relative parameter on the original span.
            let (o, d) = if end == ExtendEnd2D::Start {
                (a, [-axis[0], -axis[1]])
            } else {
                (b, axis)
            };
            let ray = Curve2D::Line {
                start: o,
                end: plus(o, d)?,
            };
            let mut best: Option<(f64, Point2)> = None;
            for cutter in cutters {
                let cutter = primitive(cutter)?;
                for p in supports(ray, cutter)? {
                    if !on_finite(cutter, p)? {
                        continue;
                    }
                    let t = dot(minus(p, o)?, d)?;
                    if t > 0. && best.is_none_or(|q| t < q.0) {
                        best = Some((t, p));
                    }
                }
            }
            let (_, p) = best.ok_or_else(|| deg(OP, "no eligible forward boundary"))?;
            let out = if end == ExtendEnd2D::Start {
                Curve2D::Line { start: p, end: b }
            } else {
                Curve2D::Line { start: a, end: p }
            };
            validate(out, OP)?;
            return Ok(out);
        }
    }
    let low = low_end(c, end);
    let (lo, hi) = limits(c);
    let mut best = None;
    for cutter in cutters {
        let cutter = primitive(cutter)?;
        for p in supports(c, cutter)? {
            if !on_finite(cutter, p)? {
                continue;
            }
            let mut t = parameter(c, p)?;
            if matches!(c, Curve2D::Arc { .. }) && !low && t == 0. {
                t = TAU
            }
            if (low && t < lo) || (!low && t > hi) {
                if best.is_none_or(|q| if low { t > q } else { t < q }) {
                    best = Some(t)
                }
            }
        }
    }
    extend_parameter(
        c,
        end,
        best.ok_or_else(|| deg(OP, "no eligible forward boundary"))?,
    )
}

#[cfg(test)]
#[path = "split_extend_tests.rs"]
mod tests;
