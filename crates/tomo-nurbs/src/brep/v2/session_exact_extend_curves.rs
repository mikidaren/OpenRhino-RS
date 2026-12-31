//! Analytic continuation in the native support; only a forward contact with
//! a finite boundary can change the selected endpoint.
use super::*;
use crate::brep::v2::{projection::Dyadic, session::session_exact_replace::forward_spline_contacts};

pub(in crate::brep::v2::session) fn extend_analytic(
    source: &Curve3D,
    cutters: &[&Curve3D],
    chart: KernelLocalPlaneV2,
    pick: [f64; 2],
    world_pick: Option<Vec3>,
) -> Result<Curve3D> {
    let chart = rigid_plane(chart)?.frame();
    match *source {
        Curve3D::Arc { frame, radius, angles: range } => {
            let support = CircularSupport::new(source)?;
            let local = support.local_pick(chart, pick, world_pick)?;
            let point = |t| {
                let (s, c) = angles::sin_cos(t);
                Vec3::new(radius * c, radius * s, 0.)
            };
            let local = Vec3::new(local.x, local.y, 0.);
            let start = nearer_start(local, point(range.min), point(range.max))?;
            // Continue into the complement of the authored interval, not
            // through the opposite retained end or onto a second turn.
            let bounds = if start {
                [angles::add_turns(range.max, -1.), range.min]
            } else {
                [range.max, angles::add_turns(range.min, 1.)]
            };
            let extension = CircularSupport { bounds, ..support };
            let mut stops = Vec::with_capacity(2 * cutters.len());
            for cutter in cutters {
                extension.knife_cuts(cutter, &mut stops)?;
            }
            let phase = (if start {
                stops.into_iter().max_by(f64::total_cmp)
            } else {
                stops.into_iter().min_by(f64::total_cmp)
            }).ok_or_else(|| invalid("no forward intersection with a finite boundary"))?;
            let angles = if start {
                ParameterRange { min: phase, max: range.max }
            } else {
                ParameterRange { min: range.min, max: phase }
            };
            Ok(Curve3D::Arc { frame, radius, angles })
        }
        Curve3D::Line { start, end } => {
            let at_start = if let Some(world) = world_pick {
                nearer_start(world, start, end)?
            } else {
                let place = RigidPlacement::try_from(chart).map_err(BrepV2Error::from)?;
                let flatten = |p| -> Result<Vec3> {
                    let q = place.local_point(p).map_err(BrepV2Error::from)?;
                    Ok(Vec3::new(q.x, q.y, 0.))
                };
                nearer_start(Vec3::new(pick[0], pick[1], 0.), flatten(start)?, flatten(end)?)?
            };
            let (origin, inside) = if at_start { (start, end) } else { (end, start) };
            let forward = origin - inside;
            let direction = divided(forward, norm(forward));
            let mut best = None;
            for cutter in cutters {
                match **cutter {
                    Curve3D::Line { start, end } => {
                        match exact_terminal(origin, inside, start, end) {
                            Some(LineTerminal::Isolated(p)) => {
                                // Use the finite cutter's actual point even when a
                                // rounded intersection falls within its interval.
                                let d = (p - origin).dot(direction);
                                if d.is_finite() && d > 0. && best.as_ref().is_none_or(|(t, _)| d < *t) {
                                    best = Some((d, Ok(p)));
                                }
                            }
                            Some(LineTerminal::Overlap) => {}
                            None => {
                                if let Some(p) = line_intersection(origin, direction, start, end, 0.) {
                                    consider(origin, direction, p, &mut best, |_| Ok(true))?;
                                }
                            }
                        }
                    }
                    Curve3D::NurbsCurve { ref curve } if curve.degree == 1 =>
                        line_to_linear_spline(origin, direction, curve, &mut best)?,
                    Curve3D::NurbsCurve { ref curve } => {
                        for point in forward_spline_contacts(curve, inside, origin)? {
                            // A certified forward visit must not disappear
                            // when its native point is materialized.
                            let station = (point - origin).dot(direction);
                            if !(station.is_finite() && station > 0.) {
                                return Err(unsupported("extension endpoint cannot preserve its support at model precision"));
                            }
                            consider(origin, direction, point, &mut best, |_| Ok(true))?;
                        }
                    }
                    _ => line_to_circle(origin, direction, CircularSupport::new(cutter)?, &mut best)?,
                }
            }
            let (_, stop) = best.ok_or_else(|| invalid("no forward intersection with a finite boundary"))?;
            let stop = stop?;
            Ok(if at_start { Curve3D::Line { start: stop, end } } else { Curve3D::Line { start, end: stop } })
        }
        _ => Err(unsupported("Extend needs an open native line or circular arc")),
    }
}

fn divided(v: Vec3, len: f64) -> Vec3 {
    Vec3::new(v.x / len, v.y / len, v.z / len)
}

fn norm(v: Vec3) -> f64 {
    angles::radial_distance(angles::radial_distance(v.x, v.y), v.z)
}

fn nearer_start(p: Vec3, start: Vec3, end: Vec3) -> Result<bool> {
    let (a, b) = (norm(p - start), norm(p - end));
    if !a.is_finite() || !b.is_finite() || (a - b).abs() <= 8. * f64::EPSILON * a.max(b) {
        return Err(invalid("ambiguous endpoint: pick closer to one end"));
    }
    Ok(a < b)
}

enum LineTerminal {
    Isolated(Vec3),
    Overlap,
}

/// Recover an actual authored endpoint on the represented source line.
/// Two matching endpoints describe overlap, not an isolated stop.
fn exact_terminal(o: Vec3, inside: Vec3, start: Vec3, end: Vec3) -> Option<LineTerminal> {
    let xyz = |p: Vec3| [p.x, p.y, p.z];
    let (o, inside) = (xyz(o), xyz(inside));
    let axis = (0..3).find(|&i| o[i] != inside[i])?;
    let diff = |a, b| Dyadic::from_f64(a).ok()?.sub(Dyadic::from_f64(b).ok()?).ok();
    let length = diff(o[axis], inside[axis])?;
    let on_line = |p| {
        let p = xyz(p);
        let step = diff(p[axis], o[axis])?;
        for i in (0..3).filter(|&i| i != axis) {
            let a = diff(p[i], o[i])?.mul(length).ok()?;
            let b = diff(o[i], inside[i])?.mul(step).ok()?;
            if a.sub(b).ok()?.significand != 0 {
                return Some(false);
            }
        }
        Some(true)
    };
    match (on_line(start)?, on_line(end)?) {
        (true, false) => Some(LineTerminal::Isolated(start)),
        (false, true) => Some(LineTerminal::Isolated(end)),
        (true, true) => Some(LineTerminal::Overlap),
        (false, false) => None,
    }
}

/// Intersect the ray's spatial support with a finite segment. The common
/// normal gives the cutter parameter; a spatial residual rejects skew lines.
fn line_intersection(o: Vec3, dir: Vec3, start: Vec3, end: Vec3, endpoint_tol: f64) -> Option<Vec3> {
    let delta = end - start;
    let len = norm(delta);
    let cross = dir.cross(divided(delta, len));
    let denominator = norm(cross);
    if denominator == 0. {
        return None; // parallel or overlapping: no isolated intersection
    }
    let n = divided(cross, denominator);
    let t = ((start - o).cross(dir).dot(n) / len) / denominator;
    let finite_t = t.clamp(0., 1.);
    // Admit a rounded knot endpoint only if the finite and infinite
    // solutions agree in model distance. No enlargement along the ray.
    if !t.is_finite() || (t - finite_t).abs() * len > endpoint_tol {
        return None;
    }
    let p = line_at(start, end, finite_t);
    let q = p - o;
    (norm(q.cross(dir)) <= GEOMETRY_TOLERANCE).then_some(p)
}

type Stop = Option<(f64, Result<Vec3>)>;

fn consider(o: Vec3, dir: Vec3, p: Vec3, best: &mut Stop, on_boundary: impl FnOnce(Vec3) -> Result<bool>) -> Result<()> {
    let distance = (p - o).dot(dir);
    if distance > 0. && best.as_ref().is_none_or(|(t, _)| distance < *t) {
        let delta = dir * distance;
        let at = o + delta;
        let stop = if at != o && norm((at - o) - delta) <= GEOMETRY_TOLERANCE
            && norm(at - p) <= GEOMETRY_TOLERANCE && on_boundary(at)?
        {
            Ok(at)
        } else {
            Err(unsupported("extension endpoint cannot preserve its support at model precision"))
        };
        *best = Some((distance, stop));
    }
    Ok(())
}

fn line_to_linear_spline(o: Vec3, dir: Vec3, curve: &NurbsCurve, best: &mut Stop) -> Result<()> {
    let mut hits = Vec::new();
    let mut overlaps = Vec::new();
    for (i, poles) in curve.control_points.windows(2).enumerate() {
        if curve.knots[i + 1] == curve.knots[i + 2] {
            continue;
        }
        // Positive rational weights do not change the locus of a linear span.
        let (a, b) = (poles[0].pos, poles[1].pos);
        let (qa, qb) = (a - o, b - o);
        let (ua, ub) = (qa.dot(dir), qb.dot(dir));
        let (on_a, on_b) = (norm(qa.cross(dir)) <= GEOMETRY_TOLERANCE,
                            norm(qb.cross(dir)) <= GEOMETRY_TOLERANCE);
        let hit = match (on_a, on_b) {
            (true, true) if ua != ub => {
                overlaps.push([ua.min(ub), ua.max(ub)]);
                None
            }
            (true, true) if a == b => Some(a),
            _ => line_intersection(o, dir, a, b, GEOMETRY_TOLERANCE),
        };
        if let Some(hit) = hit {
            let station = (hit - o).dot(dir);
            if station > 0. {
                hits.push((station, hit));
            }
        }
    }

    // A neighboring piece can meet at the end of an overlapping span, but
    // that contact is not isolated in the authored spline. Prefix maxima
    // also handle overlaps from disjoint parameter spans in O(n log n).
    overlaps.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut furthest = f64::NEG_INFINITY;
    for interval in &mut overlaps {
        furthest = furthest.max(interval[1]);
        interval[1] = furthest;
    }
    if let Some((_, p)) = hits.into_iter().filter(|&(t, _)| {
        let i = overlaps.partition_point(|interval| interval[0] <= t);
        i == 0 || overlaps[i - 1][1] < t
    }).min_by(|a, b| a.0.total_cmp(&b.0)) {
        consider(o, dir, p, best, |_| Ok(true))?;
    }
    Ok(())
}

fn line_to_circle(o: Vec3, dir: Vec3, cutter: CircularSupport, best: &mut Stop) -> Result<()> {
    let frame = cutter.placement.frame();
    let p = cutter.local(o)?;
    let d = Vec3::new(dir.dot(frame.x_axis), dir.dot(frame.y_axis), dir.dot(frame.normal));
    let in_plane = angles::radial_distance(d.x, d.y);
    let offer = |world: Vec3, best: &mut Stop| -> Result<()> {
        let q = cutter.local(world)?;
        if cutter.contains(q) {
            if let Some(phase) = cutter.phase(q).or_else(|| cutter.endpoint(q)) {
                cutter.check_point(phase, world)?;
                consider(o, dir, world, best, |at| {
                    let q = cutter.local(at)?;
                    Ok(cutter.contains(q)
                        && cutter.phase(q).or_else(|| cutter.endpoint(q)).is_some_and(|phase|
                            norm(cutter.at(phase) - at) <= GEOMETRY_TOLERANCE))
                })?;
            }
        }
        Ok(())
    };
    if in_plane > 0. {
        let (x, y) = (d.x / in_plane, d.y / in_plane);
        let foot = -(p.x * x + p.y * y);
        if d.z.mul_add(foot / in_plane, p.z).abs() + cutter.radius * (d.z / in_plane).abs() <= GEOMETRY_TOLERANCE {
            let center = [x.mul_add(foot, p.x), y.mul_add(foot, p.y)];
            // Every possible circle root is within r of the perpendicular
            // foot. Use a covering segment with room for finite-end rounding.
            let width = 2. * cutter.radius;
            let line = Curve2D::Line {
                start: [x.mul_add(-width, center[0]), y.mul_add(-width, center[1])],
                end: [x.mul_add(width, center[0]), y.mul_add(width, center[1])],
            };
            let circle = Curve2D::Circle { center: [0.,0.], radius: cutter.radius, sense: CurveSense2D::Forward };
            if let PairEvents::Points(events) = intersect_curves(line, circle)? {
                for event in events {
                    offer(frame.point_at(event.point[0], event.point[1]), best)?;
                }
            }
            return Ok(());
        }
    }
    // A transverse ray only meets the boundary plane once.
    if d.z != 0. {
        let t = -p.z / d.z;
        if t > 0. && t.is_finite() {
            offer(o + dir * t, best)?;
        }
    }
    Ok(())
}
