//! Finite, picked line–arc and arc–arc fillets in the authored arc plane.
//! The two retained masters preserve direction; display samples are not inputs.
use super::{deg, invalid, no, R, LINE_EDIT_TOLERANCE as TOL, TAU};
use crate::brep::v2::{Curve3D, ParameterRange, RigidPlacement, deterministic_curve_angles as angles_math};
use tomo_geom::{Plane, Vec3};

const OP: &str = "picked_fillet";

#[derive(Debug)]
pub struct PickedFillet {
    pub first: Curve3D,
    pub second: Curve3D,
    pub connector: Curve3D,
}

#[derive(Clone, Copy)]
enum Locus {
    Line { point: Vec3, along: Vec3, source_point: Vec3 },
    Circle { center: Vec3, radius: f64, contact_sign: f64 },
}

impl Locus {
    fn contact(self, center: Vec3, original: &Curve3D) -> Vec3 {
        match self {
            Self::Line { source_point, along, .. } => source_point + along * (center - source_point).dot(along),
            Self::Circle { center: origin, contact_sign, .. } => {
                let Curve3D::Arc { radius, .. } = original else { unreachable!() };
                origin + (center - origin).normalize() * (*radius * contact_sign)
            }
        }
    }
}

fn local(plane: RigidPlacement, p: Vec3) -> R<Vec3> {
    let p = plane.local_point(p).map_err(|_| no(OP, "unrepresentable local point"))?;
    if p.z.abs() > TOL {
        return Err(no(OP, "source curves must be coplanar"));
    }
    Ok(Vec3::new(p.x, p.y, 0.))
}

fn offsets(plane: RigidPlacement, c: &Curve3D, r: f64) -> R<Vec<Locus>> {
    Ok(match c {
        Curve3D::Line { start, end } => {
            let a = local(plane, *start)?;
            let direction = local(plane, *end)? - a;
            if direction.length() <= TOL {
                return Err(deg(OP, "collapsed line"));
            }
            let along = direction.normalize();
            let shift = Vec3::unit_z().cross(along) * r;
            [a + shift, a - shift].map(|point| Locus::Line { point, along, source_point: a }).into()
        }
        Curve3D::Arc { frame, radius, angles } => {
            RigidPlacement::try_from(*frame)?;
            if !radius.is_finite() || *radius <= TOL || !angles.min.is_finite()
                || !(angles.min < angles.max && angles.max - angles.min < TAU)
            {
                return Err(invalid("arc", "expected a finite open circular arc"));
            }
            let center = local(plane, frame.origin)?;
            if plane.frame().normal.cross(frame.normal).length() * *radius > TOL {
                return Err(no(OP, "source curves must be coplanar"));
            }
            [(radius + r, 1.), ((radius - r).abs(), (radius - r).signum())]
                .into_iter()
                .filter(|(distance, _)| *distance > 0.)
                .map(|(radius, contact_sign)| Locus::Circle { center, radius, contact_sign })
                .collect()
        }
        _ => return Err(no(OP, "expected a straight line or an open circular arc")),
    })
}

fn center_candidates(a: Locus, b: Locus) -> Vec<Vec3> {
    match (a, b) {
        (Locus::Line { point, along, .. }, Locus::Circle { center, radius, .. })
        | (Locus::Circle { center, radius, .. }, Locus::Line { point, along, .. }) => {
            let normal = Vec3::unit_z().cross(along);
            let distance = (point - center).dot(normal);
            let gap = radius - distance.abs();
            if gap < 0. { return vec![]; }
            let foot = center + normal * distance;
            let height = gap.sqrt() * radius.sqrt() * (1. + distance.abs() / radius).sqrt();
            if height == 0. { vec![foot] }
            else { vec![foot + along * height, foot - along * height] }
        }
        (Locus::Circle { center: a, radius: ra, .. }, Locus::Circle { center: b, radius: rb, .. }) => {
            let delta = b - a;
            let d = delta.length();
            let sum = ra + rb;
            let dif = (ra - rb).abs();
            if d == 0. || d < dif || d > sum { return vec![]; }
            let along = delta * (1. / d);
            let x = (d + ((ra - rb) / d) * sum) * 0.5;
            // Heron factored about both kinds of circle tangency.
            let h = ((sum - d).sqrt() * (sum + d).sqrt())
                * (((d - dif) / d).sqrt() * (1. + dif / d).sqrt()) * 0.5;
            let foot = a + along * x;
            if h == 0. { vec![foot] }
            else {
                let side = Vec3::unit_z().cross(along) * h;
                vec![foot + side, foot - side]
            }
        }
        _ => vec![],
    }
}

fn angular_position(frame: Plane, angles: ParameterRange, p: Vec3) -> f64 {
    let d = p - frame.origin;
    let angle = angles_math::bearing(d.dot(frame.x_axis), d.dot(frame.y_axis));
    let middle = angles.min + (angles.max - angles.min) * 0.5;
    angles_math::add_turns(angle, ((middle - angle) / TAU).round())
}

/// Preserve the side containing the pick and return its tangent away from contact.
fn retain(c: &Curve3D, at: Vec3, pick: Vec3) -> Option<(Curve3D, Vec3)> {
    match c {
        Curve3D::Line { start, end } => {
            let u = (*end - *start).normalize();
            let t = (at - *start).dot(u);
            let length = start.distance(*end);
            let side = (pick - at).dot(u);
            if t < -TOL || t > length + TOL || side.abs() <= TOL
                || (at - *start).cross(u).length() > TOL
            { return None; }
            if side < 0. && t > TOL {
                Some((Curve3D::Line { start: *start, end: at }, -u))
            } else if side > 0. && length - t > TOL {
                Some((Curve3D::Line { start: at, end: *end }, u))
            } else { None }
        }
        Curve3D::Arc { frame, radius, angles } => {
            let t = angular_position(*frame, *angles, at);
            let selected = angular_position(*frame, *angles, pick);
            let tol = TOL / *radius;
            if t < angles.min - tol || t > angles.max + tol || (selected - t).abs() <= tol {
                return None;
            }
            let t = t.clamp(angles.min, angles.max);
            let (s, c) = angles_math::sin_cos(t);
            if frame.point_at(*radius * c, *radius * s).distance(at) > TOL { return None; }
            let forward = frame.y_axis * c - frame.x_axis * s;
            let (lo, hi, tangent) = if selected < t {
                (angles.min, t, -forward)
            } else {
                (t, angles.max, forward)
            };
            (hi - lo > tol).then_some((Curve3D::Arc {
                frame: *frame, radius: *radius, angles: ParameterRange { min: lo, max: hi },
            }, tangent))
        }
        _ => None,
    }
}

/// Given world-space pick hints, trim two finite rails and build a true
/// tangent connector. A line may be either operand; at least one is an Arc.
pub fn fillet_picked_arcs(
    first: &Curve3D,
    second: &Curve3D,
    picks: [Vec3; 2],
    radius: f64,
) -> R<PickedFillet> {
    if !radius.is_finite() || radius <= TOL || !picks.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
        return Err(invalid("fillet", "expected finite picks and positive radius"));
    }
    let frame = match (first, second) {
        (Curve3D::Arc { frame, .. }, _) | (_, Curve3D::Arc { frame, .. }) => *frame,
        _ => return Err(no(OP, "expected at least one open circular arc")),
    };
    let plane = RigidPlacement::try_from(frame)?;
    let a = offsets(plane, first, radius)?;
    let b = offsets(plane, second, radius)?;
    let mut candidates = Vec::new();
    for left in a {
        for &right in &b {
            for center in center_candidates(left, right) {
                let a = left.contact(center, first);
                let b = right.contact(center, second);
                let Ok(world) = plane.world_point(center) else { continue };
                let (Ok(p), Ok(q)) = (plane.world_point(a), plane.world_point(b)) else { continue };
                let (Some((first, ta)), Some((second, tb))) = (
                    retain(first, p, picks[0]), retain(second, q, picks[1]),
                ) else { continue };
                let Ok(x) = plane.world_vector((a - center).normalize()) else { continue };
                let Ok(end) = plane.world_vector((b - center).normalize()) else { continue };
                let positive = frame.normal.cross(x);
                let (y, normal) = if positive.dot(-ta) > 0. {
                    (positive, frame.normal)
                } else { (-positive, -frame.normal) };
                let turn = angles_math::bearing(end.dot(x), end.dot(y)).rem_euclid(TAU);
                let (sn, cs) = angles_math::sin_cos(turn);
                let target = world + (x * cs + y * sn) * radius;
                let tangent = y * cs - x * sn;
                if !(turn > 0. && turn < TAU)
                    || world.distance(p) < TOL || p.distance(q) <= TOL
                    || (world + x * radius).distance(p) > TOL
                    || target.distance(q) > TOL
                    || y.distance(-ta) > TOL || tangent.distance(tb) > TOL
                { continue; }
                let connector_frame = Plane { origin: world, x_axis: x, y_axis: y, normal };
                if RigidPlacement::try_from(connector_frame).is_err() { continue; }
                let connector = Curve3D::Arc {
                    frame: connector_frame,
                    radius, angles: ParameterRange { min: 0., max: turn },
                };
                let score = picks[0].distance(p) + picks[1].distance(q);
                candidates.push((score, turn, PickedFillet { first, second, connector }));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    candidates.into_iter().next().map(|(_, _, result)| result)
        .ok_or_else(|| deg(OP, "no tangent fillet fits the picked finite sides"))
}

#[cfg(test)]
#[path = "picked_fillet_tests.rs"]
mod tests;
