//! Exact directed corner edits and bounded ordered joining. There is no
//! tolerance-driven endpoint movement, fitting or implicit extension.
use super::*;
use tomo_geom::Vec3;

const JOIN: &str = "join_curves_2d";
const CORNERS: &str = "fillet_corners_2d";
const MAX_PIECES: usize = 128;

fn endpoints(c: &ExactCurve2D) -> R<Option<[End; 2]>> {
    match c {
        ExactCurve2D::Primitive(p) => {
            validate(*p, JOIN)?;
            ends(*p, JOIN)
        }
        ExactCurve2D::Nurbs(n) => Ok(Some(n.exact_endpoints().map(End::Point))),
    }
}

fn within_exact_gap(a: End, b: End, tolerance: f64) -> R<bool> {
    let (End::Point(a), End::Point(b)) = (a, b) else {
        return Ok(false);
    };
    use crate::brep::v2::projection::Dyadic;
    let d = Dyadic::from_f64;
    let dx = d(a[0])?.sub(d(b[0])?)?;
    let dy = d(a[1])?.sub(d(b[1])?)?;
    let radius = d(tolerance)?;
    Ok(dx
        .mul(dx)?
        .add(dy.mul(dy)?)?
        .sub(radius.mul(radius)?)?
        .significand
        <= 0)
}

/// Preserve input ordering; optionally reverse individual components to obtain
/// a unique exact G0 chain. Tolerance diagnoses gaps, never changes coordinates.
/// A nonzero gap, including one inside tolerance, is not an exact joined curve.
pub fn join_ordered_exact_2d(
    curves: &[ExactCurve2D],
    closed: bool,
    allow_reverse: bool,
    tolerance: f64,
) -> R<Vec<ExactCurve2D>> {
    if curves.is_empty() || curves.len() > MAX_PIECES {
        return Err(invalid("curves", "expected bounded nonempty ordered chain"));
    }
    if !tolerance.is_finite() || tolerance < 0. {
        return Err(invalid(
            "tolerance",
            "expected finite nonnegative tolerance",
        ));
    }
    // The established exact directed path wins without changing orientation.
    if let Ok(chain) = join_exact_curves_2d(curves, closed) {
        return Ok(chain);
    }
    let e = curves.iter().map(endpoints).collect::<R<Vec<_>>>()?;
    if e.iter().any(Option::is_none) {
        return Err(no(JOIN, "a full circle cannot join an ordered chain"));
    }
    let e = e.into_iter().map(Option::unwrap).collect::<Vec<_>>();
    let mut admitted = Vec::new();
    let mut near = false;
    for reverse_first in [false, true] {
        if reverse_first && !allow_reverse {
            continue;
        }
        let [a, b] = e[0];
        let (first, mut last) = if reverse_first { (b, a) } else { (a, b) };
        let mut result = vec![if reverse_first {
            curves[0].reversed()?
        } else {
            curves[0].clone()
        }];
        let mut complete = true;
        for (curve, [a, b]) in curves.iter().zip(&e).skip(1) {
            if last == *a {
                result.push(curve.clone());
                last = *b;
            } else if allow_reverse && last == *b {
                result.push(curve.reversed()?);
                last = *a;
            } else {
                near |= within_exact_gap(last, *a, tolerance).unwrap_or(false)
                    || (allow_reverse && within_exact_gap(last, *b, tolerance).unwrap_or(false));
                complete = false;
                break;
            }
        }
        if complete && closed && last != first {
            near |= within_exact_gap(last, first, tolerance).unwrap_or(false);
            complete = false;
        }
        if complete {
            join_exact_curves_2d(&result, closed)?;
            admitted.push(result);
        }
    }
    match admitted.len() {
        1 => Ok(admitted.pop().unwrap()),
        0 if near => Err(deg(
            JOIN,
            "endpoint gap is within tolerance but exact join cannot move source geometry",
        )),
        0 => Err(no(JOIN, "ordered endpoints lack exact identity")),
        _ => Err(deg(JOIN, "ambiguous directed join")),
    }
}

/// Find a perpendicular intersection of the two authored directed line
/// supports. Extension is never implicit. The original far endpoints are
/// retained; a corner behind either directed far endpoint is unsupported.
fn directed_support_corner(
    a: Curve2D,
    b: Curve2D,
    extend: bool,
    op: &'static str,
) -> R<(Curve2D, Curve2D)> {
    validate(a, op)?;
    validate(b, op)?;
    let (Curve2D::Line { start: x, end: p }, Curve2D::Line { start: q, end: y }) = (a, b) else {
        return Err(no(op, "requires two directed lines"));
    };
    let enter = direction(x, p).ok_or_else(|| no(op, "incoming line is not cardinal"))?;
    let leave = direction(q, y).ok_or_else(|| no(op, "outgoing line is not cardinal"))?;
    if enter[0] * leave[0] + enter[1] * leave[1] != 0. {
        return Err(no(op, "line supports are not perpendicular"));
    }
    let c = if enter[0] != 0. {
        [q[0], p[1]]
    } else {
        [p[0], q[1]]
    };
    if direction(x, c) != Some(enter) || direction(c, y) != Some(leave) {
        return Err(deg(
            op,
            "intersection reverses or collapses a directed line",
        ));
    }
    if !extend
        && ((c != p && direction(c, p) != Some(enter))
            || (c != q && direction(q, c) != Some(leave)))
    {
        return Err(no(op, "intersection requires explicit extension"));
    }
    Ok((
        Curve2D::Line { start: x, end: c },
        Curve2D::Line { start: c, end: y },
    ))
}

pub fn fillet_directed_lines_2d(
    a: Curve2D,
    b: Curve2D,
    radius: f64,
    extend: bool,
) -> R<CornerEdit2D> {
    let (a, b) = directed_support_corner(a, b, extend, "fillet_curve_2d")?;
    fillet_curve_2d(a, b, radius)
}
pub fn chamfer_directed_lines_2d(
    a: Curve2D,
    b: Curve2D,
    d0: f64,
    d1: f64,
    extend: bool,
) -> R<CornerEdit2D> {
    if super::has_oblique_support(a, b) {
        return super::oblique_chamfer::chamfer(a, b, d0, d1, extend, false);
    }
    let (a, b) = directed_support_corner(a, b, extend, "chamfer_curve_2d")?;
    chamfer_curve_2d(a, b, d0, d1)
}

/// Fillet every internal (and, for a closed path, closing) corner from the
/// original line chain. Both setbacks on each source line must leave a
/// nonzero directed remainder. No sequential edit can hide overlap.
pub fn fillet_corners_2d(curves: &[Curve2D], radius: f64, closed: bool) -> R<Vec<Curve2D>> {
    let n = curves.len();
    if n < if closed { 3 } else { 2 } || n > MAX_PIECES {
        return Err(invalid("curves", "bounded directed polyline required"));
    }
    join_curves_2d(curves, closed)?;
    let mut starts = Vec::with_capacity(n);
    let mut ends = Vec::with_capacity(n);
    let mut directions = Vec::with_capacity(n);
    for &c in curves {
        let Curve2D::Line { start, end } = c else {
            return Err(no(CORNERS, "only cardinal line corners are certified"));
        };
        starts.push(start);
        ends.push(end);
        directions
            .push(direction(start, end).ok_or_else(|| no(CORNERS, "noncardinal source line"))?);
    }
    let mut connectors = vec![None; n];
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        // Preserve an already straight continuation; a reversing corner
        // is not a fillet with a unique tangent arc.
        if directions[i] == directions[j] {
            continue;
        }
        let edit = fillet_curve_2d(curves[i], curves[j], radius)?;
        let (Curve2D::Line { end, .. }, Curve2D::Line { start, .. }) =
            (edit.incoming, edit.outgoing)
        else {
            unreachable!()
        };
        ends[i] = end;
        starts[j] = start;
        connectors[i] = Some(edit.connector);
    }
    if !radius.is_finite() || radius <= 0. {
        return Err(invalid("radius", "expected finite positive radius"));
    }
    let mut result = Vec::with_capacity(2 * n);
    for i in 0..n {
        if direction(starts[i], ends[i]) != Some(directions[i]) {
            return Err(deg(
                CORNERS,
                "adjacent corner setbacks consume or reverse the source line",
            ));
        }
        result.push(Curve2D::Line {
            start: starts[i],
            end: ends[i],
        });
        if let Some(c) = connectors[i] {
            result.push(c)
        }
    }
    join_curves_2d(&result, closed)
}

/// One spatial corner: the two original legs determine its arc plane.
/// Endpoints are allocated per edge so consecutive fillets can share an
/// identical tangent point when no straight remainder is left.
#[derive(Clone, Copy)]
pub(in crate::brep::v2) struct PolylineFillet {
    pub vertex: Vec3,
    pub incoming: Vec3,
    pub normal: Vec3,
    pub turn: f64,
    setback: f64,
}

pub(in crate::brep::v2) struct RoundedPolyline {
    pub lines: Vec<[Vec3; 2]>,
    pub after: Vec<Option<PolylineFillet>>,
}

pub(in crate::brep::v2) fn fillet_polyline(
    points: &[Vec3],
    radius: f64,
    closed: bool,
    tolerance: f64,
) -> R<RoundedPolyline> {
    if !radius.is_finite() || radius <= 0. {
        return Err(invalid("radius", "expected finite positive radius"));
    }
    let n = points.len().saturating_sub(1);
    if n < if closed { 3 } else { 2 } {
        return Err(invalid("curves", "expected a polyline with corners"));
    }
    let mut spans = Vec::with_capacity(n);
    for p in points.windows(2) {
        let delta = p[1] - p[0];
        let length = delta.length();
        if !length.is_finite() || length <= tolerance {
            return Err(deg(CORNERS, "collapsed or unrepresentable source edge"));
        }
        spans.push((delta * (1. / length), length));
    }
    let mut after = vec![None; n];
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        let (u, v) = (spans[i].0, spans[j].0);
        let cross = u.cross(v);
        let sin = cross.length();
        let cos = u.dot(v);
        if sin == 0. {
            if cos > 0. {
                continue;
            }
            return Err(deg(CORNERS, "a reversing edge has no tangent fillet"));
        }
        let turn = sin.atan2(cos);
        // Stable forms for tan(turn/2) near 0 and near pi.
        let setback = radius
            * if cos >= 0. {
                sin / (1. + cos)
            } else {
                (1. - cos) / sin
            };
        if !setback.is_finite() {
            return Err(deg(CORNERS, "radius exceeds the length of an incident edge"));
        }
        if setback <= tolerance && cos > 0. {
            continue;
        }
        after[i] = Some(PolylineFillet {
            vertex: points[i + 1],
            incoming: u,
            normal: cross * (1. / sin),
            turn,
            setback,
        });
    }
    if after.iter().all(Option::is_none) {
        return Err(deg(CORNERS, "polyline has no corners to fillet at this radius"));
    }

    let mut lines = Vec::with_capacity(n);
    for (i, &(dir, length)) in spans.iter().enumerate() {
        let start = if i > 0 || closed {
            after[(i + n - 1) % n].map_or(0., |r| r.setback)
        } else {
            0.
        };
        let end = after[i].map_or(0., |r| r.setback);
        let remainder = length - start - end;
        if remainder < -tolerance {
            return Err(deg(CORNERS, "adjacent fillets overlap; use a smaller radius"));
        }
        let base = points[i];
        let tip = points[i + 1];
        let a = if start == 0. { base } else { base + dir * start };
        let b = if end == 0. { tip } else { tip - dir * end };
        // At exact fit there is no line to emit. Preserve a terminal endpoint
        // if only the opposite corner consumes this edge.
        let (a, b) = if remainder.abs() <= tolerance {
            let shared = if start == 0. {
                base
            } else if end == 0. {
                tip
            } else {
                a + (b - a) * 0.5
            };
            (shared, shared)
        } else {
            (a, b)
        };
        if !((a - base).distance(dir * start) <= tolerance
            && (tip - b).distance(dir * end) <= tolerance
            && (a == b || (b - a).dot(dir) > 0.))
        {
            return Err(deg(CORNERS, "fillet endpoints cannot be represented at model precision"));
        }
        lines.push([a, b]);
    }
    Ok(RoundedPolyline { lines, after })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(a: Point2, b: Point2) -> Curve2D {
        Curve2D::Line { start: a, end: b }
    }
    #[test]
    fn ordered_reverse_exact_and_nonzero_tolerance_gap_refused() {
        let a = line([0., 0.], [4., 0.]);
        let b = line([4., 3.], [4., 0.]);
        let p = vec![a.into(), b.into()];
        assert!(join_ordered_exact_2d(&p, false, false, 0.).is_err());
        let r = join_ordered_exact_2d(&p, false, true, 0.).unwrap();
        assert_eq!(r, vec![a.into(), b.reversed().into()]);
        let gap = vec![a.into(), line([4., 0.125], [4., 3.]).into()];
        assert!(matches!(
            join_ordered_exact_2d(&gap, false, true, 0.25),
            Err(BrepV2Error::UnsupportedDegeneracy { .. })
        ));
        assert!(join_ordered_exact_2d(&gap, false, true, 0.01).is_err());
        assert!(join_ordered_exact_2d(&p, false, true, f64::NAN).is_err());
    }
    #[test]
    fn directed_support_extension_is_explicit() {
        let a = line([0., 0.], [3., 0.]);
        let b = line([4., 1.], [4., 5.]);
        assert!(fillet_directed_lines_2d(a, b, 0.5, false).is_err());
        let e = fillet_directed_lines_2d(a, b, 0.5, true).unwrap();
        assert_eq!(e.incoming, line([0., 0.], [3.5, 0.]));
        assert_eq!(e.outgoing, line([4., 0.5], [4., 5.]));
        assert!(matches!(e.connector, Curve2D::Arc { radius: 0.5, .. }));
        let e = chamfer_directed_lines_2d(a, b, 0.5, 1., true).unwrap();
        assert_eq!(e.connector, line([3.5, 0.], [4., 1.]));
    }
    #[test]
    fn spatial_corner_setbacks_share_the_same_endpoints_and_reject_overlaps() {
        let p = |x,y,z| Vec3::new(x,y,z);
        // A sharp turn followed by another turn in a different plane.
        let points = [p(0.,0.,0.), p(8.,0.,0.), p(4.,4.,0.), p(4.,4.,6.)];
        let rounded = fillet_polyline(&points, 1., false, 1e-9).unwrap();
        let first = rounded.after[0].unwrap();
        let second = rounded.after[1].unwrap();
        assert!((first.turn - 3. * std::f64::consts::FRAC_PI_4).abs() < 1e-12);
        assert!((first.setback - (1. + 2_f64.sqrt())).abs() < 1e-12);
        assert!(first.normal.dot(second.normal).abs() < 1e-12);
        assert_eq!(rounded.lines[0][0], points[0]);
        assert_eq!(rounded.lines[2][1], points[3]);
        assert!(fillet_polyline(&points, 2., false, 1e-9).is_err()); // sum of setbacks, not either alone
        assert!(fillet_polyline(&[points[0], points[1], points[0]], 1., false, 1e-9).is_err());
        let straight = [points[0], p(4.,0.,0.), points[1], points[2]];
        assert!(fillet_polyline(&straight, 1., false, 1e-9).unwrap().after[0].is_none());
    }
    #[test]
    fn maximal_fit_reuses_one_point_for_both_tangencies() {
        let p = |x,y| Vec3::new(x,y,0.);
        let points = [p(0.,0.), p(2.,0.), p(2.,2.), p(0.,2.), p(0.,0.)];
        let rounded = fillet_polyline(&points, 1., true, 1e-9).unwrap();
        assert_eq!(rounded.lines, [
            [p(1.,0.); 2], [p(2.,1.); 2], [p(1.,2.); 2], [p(0.,1.); 2],
        ]);
        assert!(fillet_polyline(&points, 1.01, true, 1e-9).is_err());
    }

    #[test]
    fn closed_and_open_corners_are_simultaneous() {
        let p = [
            line([0., 0.], [6., 0.]),
            line([6., 0.], [6., 4.]),
            line([6., 4.], [0., 4.]),
            line([0., 4.], [0., 0.]),
        ];
        let r = fillet_corners_2d(&p, 1., true).unwrap();
        assert_eq!(r.len(), 8);
        assert_eq!(r[0], line([1., 0.], [5., 0.]));
        assert_eq!(
            r.iter()
                .filter(|c| matches!(c, Curve2D::Arc { radius: 1., .. }))
                .count(),
            4
        );
        let open = fillet_corners_2d(&p[..3], 1., false).unwrap();
        assert_eq!(open.len(), 5);
        assert_eq!(open[0], line([0., 0.], [5., 0.]));
        assert!(fillet_corners_2d(&p, 2., true).is_err());
        assert!(fillet_corners_2d(&p, 3., true).is_err());
    }
}
