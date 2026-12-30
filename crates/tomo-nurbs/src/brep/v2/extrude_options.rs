//! Exact bounded extrusion options on actual planar analytic profiles.
//! Uses the existing capped translation builder, never a mesh or union seam.
use super::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use super::*;
use tomo_geom::{Plane, Vec3};
type R<T> = Result<T, BrepV2Error>;
fn e(s: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "extrude options",
        reason: s.into(),
    }
}
fn sum(a: f64, b: f64) -> R<f64> {
    let s = a + b;
    let (x, y) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    if s.is_finite() && y - (s - x) == 0. {
        Ok(s)
    } else {
        Err(e("inexact coordinate sum"))
    }
}
fn mul(a: f64, b: f64) -> R<f64> {
    let p = a * b;
    if p.is_finite()
        && ((a == 0. || b == 0. || a.abs() == 1. || b.abs() == 1.)
            || (p.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984. && a.mul_add(b, -p) == 0.))
    {
        Ok(p)
    } else {
        Err(e("inexact coordinate product"))
    }
}
fn div(a: f64, b: f64) -> R<f64> {
    let q = a / b;
    if q.is_finite() && mul(q, b)? == a {
        Ok(q)
    } else {
        Err(e("inexact coordinate quotient"))
    }
}
fn add(a: Vec3, b: Vec3) -> R<Vec3> {
    Ok(Vec3::new(sum(a.x, b.x)?, sum(a.y, b.y)?, sum(a.z, b.z)?))
}
fn scale(a: Vec3, t: f64) -> R<Vec3> {
    Ok(Vec3::new(mul(a.x, t)?, mul(a.y, t)?, mul(a.z, t)?))
}
fn dot(a: Vec3, b: Vec3) -> R<f64> {
    sum(sum(mul(a.x, b.x)?, mul(a.y, b.y)?)?, mul(a.z, b.z)?)
}
fn axis(a: Vec3) -> bool {
    let q = [a.x, a.y, a.z];
    q.iter().all(|x| *x == 0. || x.abs() == 1.) && q.iter().filter(|x| x.abs() == 1.).count() == 1
}
fn cardinal(f: Plane) -> bool {
    axis(f.x_axis)
        && axis(f.y_axis)
        && axis(f.normal)
        && f.x_axis.cross(f.y_axis) == f.normal
        && [f.origin.x, f.origin.y, f.origin.z]
            .iter()
            .all(|x| x.is_finite())
}
fn lift(f: Plane, p: [f64; 2]) -> R<Vec3> {
    add(
        add(f.origin, scale(f.x_axis, p[0])?)?,
        scale(f.y_axis, p[1])?,
    )
}
fn distance_delta(dir: Vec3, d: f64) -> R<Vec3> {
    let l2 = dot(dir, dir)?;
    let l = l2.sqrt();
    if l <= 0. || mul(l, l)? != l2 || !d.is_finite() || d == 0. {
        return Err(e("unrepresentable metric direction"));
    }
    Ok(Vec3::new(
        div(mul(dir.x, d)?, l)?,
        div(mul(dir.y, d)?, l)?,
        div(mul(dir.z, d)?, l)?,
    ))
}
fn source_points(p: &PlanarProfile) -> R<Vec<[f64; 2]>> {
    if !cardinal(p.frame) {
        return Err(e("noncardinal source frame"));
    }
    use std::f64::consts::FRAC_PI_2;
    // In cardinal profile charts, each quarter-turn of a circular arc is
    // monotone in both coordinates. The quarter stations therefore certify
    // the entire translated footprint against a rectangular target, including
    // extrema between the authored endpoints. No chord sampling or angle snap.
    let quarter = |a: f64| -> R<i32> {
        (-4..=4)
            .find(|&i| a == f64::from(i) * FRAC_PI_2)
            .ok_or_else(|| e("arc phase outside exact cardinal-angle certificate"))
    };
    let mut out = vec![];
    let mut count = 0;
    for ring in std::iter::once(&p.outer).chain(p.holes.iter()) {
        count += ring.len();
        if count > 256 || ring.is_empty() {
            return Err(e("empty ring or profile budget exceeded"));
        }
        let mut first = None;
        let mut previous = None;
        for &segment in ring {
            let (a, b) = match segment {
                ProfileSegment::Line { start, end } => {
                    if start == end || start.iter().chain(end.iter()).any(|x| !x.is_finite()) {
                        return Err(e("collapsed or nonfinite profile line"));
                    }
                    out.push(start);
                    (start, end)
                }
                ProfileSegment::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep_angle,
                } => {
                    let start = quarter(start_angle)?;
                    let span = quarter(sweep_angle)?;
                    if !radius.is_finite()
                        || radius <= 0.
                        || span == 0
                        || (span.abs() == 4 && (ring.len() != 1 || start != 0))
                    {
                        return Err(e("invalid arc or unsupported whole-circle seam"));
                    }
                    let point = |k: i32| -> R<[f64; 2]> {
                        let (x, y) = match k.rem_euclid(4) {
                            0 => (radius, 0.),
                            1 => (0., radius),
                            2 => (-radius, 0.),
                            _ => (0., -radius),
                        };
                        Ok([sum(center[0], x)?, sum(center[1], y)?])
                    };
                    for i in 0..=span.abs() {
                        out.push(point(start + i * span.signum())?);
                    }
                    (point(start)?, point(start + span)?)
                }
            };
            if previous.is_some_and(|q| q != a) {
                return Err(e("profile ring not exactly joined"));
            }
            first.get_or_insert(a);
            previous = Some(b);
        }
        if first != previous {
            return Err(e("profile ring not exactly closed"));
        }
    }
    Ok(out)
}
fn build_options(
    id: BodyId,
    profile: &PlanarProfile,
    d: Vec3,
    both: bool,
    tol: f64,
) -> R<BrepBodyV2> {
    if !tol.is_finite() || tol <= 0. || dot(d, profile.frame.normal)?.abs() <= tol {
        return Err(e("nontransverse or invalid extrusion"));
    }
    let points = source_points(profile)?;
    let mut p = profile.clone();
    let delta = if both {
        p.frame.origin = add(p.frame.origin, -d)?;
        scale(d, 2.)?
    } else {
        d
    };
    let cap = Plane {
        origin: add(p.frame.origin, delta)?,
        ..p.frame
    };
    for uv in points {
        let s = lift(profile.frame, uv)?;
        let a = lift(p.frame, uv)?;
        let b = add(a, delta)?;
        if b != add(s, d)? || a != if both { add(s, -d)? } else { s } || lift(cap, uv)? != b {
            return Err(e("endpoint translation mismatch"));
        }
    }
    let body = create_extrude_profile(id, &p, delta, tol)?;
    validate::validate(&body, tol)?;
    Ok(body)
}
/// Direction is a finite vector; distance is physical signed length. Both
/// sides extend by the specified distance on each side, with no middle seam.
pub fn extrude_direction(
    id: BodyId,
    profile: &PlanarProfile,
    direction: Vec3,
    distance: f64,
    both_sides: bool,
    tol: f64,
) -> R<BrepBodyV2> {
    if let Ok(body) = distance_delta(direction, distance)
        .and_then(|delta| build_options(id.clone(), profile, delta, both_sides, tol))
    {
        return Ok(body);
    }

    // A physical direction generally has an irrational length. Resolve
    // that direction once in the profile's rigid chart; never require an
    // exact IEEE square root or add each local corner to a world origin.
    let f = profile.frame;
    let pose = RigidPlacement::try_from(f)?;
    let components = [direction.x, direction.y, direction.z];
    let m = components.into_iter().map(f64::abs).fold(0., f64::max);
    if components.into_iter().any(|v| !v.is_finite())
        || m == 0. || !distance.is_finite() || distance == 0.
    {
        return Err(e("expected a nonzero direction and finite signed distance"));
    }
    let q = Vec3::new(direction.x / m, direction.y / m, direction.z / m);
    let unit = q * (1. / q.x.hypot(q.y).hypot(q.z));
    let local_direction = if direction == f.normal {
        Vec3::unit_z()
    } else if direction == -f.normal {
        -Vec3::unit_z()
    } else {
        Vec3::new(unit.dot(f.x_axis), unit.dot(f.y_axis), unit.dot(f.normal))
    };
    let d = local_direction * distance;
    if !tol.is_finite() || tol <= 0. || d.z.abs() <= tol {
        return Err(e("the extrusion direction must cross the profile plane"));
    }
    let mut local = PlanarProfile { frame: Plane::xy(), ..profile.clone() };
    let curved_points = if local.outer.iter().chain(local.holes.iter().flatten())
        .any(|part| matches!(part, ProfileSegment::Arc { .. }))
    {
        // Preserve the circular ring's authored phase and exact local
        // incidence checks; the rigid world frame is not part of them.
        source_points(&local)?
    } else {
        vec![]
    };
    let delta = if both_sides {
        local.frame.origin = -d;
        d * 2.
    } else {
        d
    };
    let mut body = create_extrude_profile(id, &local, delta, tol)?;
    let check_world = |p: Vec3| -> R<()> {
        if pose.local_point(pose.world_point(p)?)?.distance(p) > tol {
            return Err(e("the placed extrusion exceeds model precision"));
        }
        Ok(())
    };
    for v in &body.vertices {
        check_world(v.position)?;
    }
    for [u, v] in curved_points {
        let base = local.frame.point_at(u, v);
        check_world(base)?;
        check_world(base + delta)?;
    }
    body.placement = pose;
    validate::validate(&body, tol)?;
    Ok(body)
}
fn rectangle_face(body: &BrepBodyV2, id: &FaceId, tol: f64) -> R<(Plane, SurfaceDomain)> {
    validate::validate(body, tol)?;
    if body.placement != RigidPlacement::try_from(Plane::xy())? {
        return Err(e("target placement outside common local frame"));
    }
    let f = body
        .faces
        .iter()
        .find(|x| &x.id == id)
        .ok_or_else(|| e("target face missing"))?;
    let Surface3D::Plane { frame } = f.surface else {
        return Err(e("nonplanar target"));
    };
    if !cardinal(frame) || !f.inner_loops.is_empty() {
        return Err(e("target is not unholed cardinal rectangle"));
    }
    let lid = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| e("missing target boundary"))?;
    let ring = body
        .loops
        .iter()
        .find(|x| &x.id == lid)
        .ok_or_else(|| e("missing target loop"))?;
    if ring.coedges.len() != 4 {
        return Err(e("target is not four-edge rectangle"));
    }
    let d = f.domain;
    if !(d.u.min < d.u.max && d.v.min < d.v.max) {
        return Err(e("invalid target extent"));
    }
    let bit = |p: [f64; 2]| -> R<u8> {
        let x = if p[0] == d.u.min {
            0
        } else if p[0] == d.u.max {
            1
        } else {
            return Err(e("not rectangle corner"));
        };
        let y = if p[1] == d.v.min {
            0
        } else if p[1] == d.v.max {
            2
        } else {
            return Err(e("not rectangle corner"));
        };
        Ok(x | y)
    };
    let mut pairs = vec![];
    let mut mask = 0u8;
    for cid in &ring.coedges {
        let c = body
            .coedges
            .iter()
            .find(|x| &x.id == cid)
            .ok_or_else(|| e("missing owner"))?;
        let PCurve2D::Line {
            start: a,
            end: b,
            domain: pd,
        } = c.pcurve
        else {
            return Err(e("nonlinear trim"));
        };
        let edge = body
            .edges
            .iter()
            .find(|x| x.id == c.edge)
            .ok_or_else(|| e("missing master"))?;
        let Curve3D::Line { start: x, end: y } = edge.curve else {
            return Err(e("nonlinear master"));
        };
        let v0 = body
            .vertices
            .iter()
            .find(|v| v.id == edge.start)
            .ok_or_else(|| e("missing master start"))?;
        let v1 = body
            .vertices
            .iter()
            .find(|v| v.id == edge.end)
            .ok_or_else(|| e("missing master end"))?;
        if v0.position != x
            || v1.position != y
            || pd.min != 0.
            || pd.max != 1.
            || edge.domain.min != 0.
            || edge.domain.max != 1.
        {
            return Err(e("nonexact target master/domain"));
        }
        let (a3, b3) = if c.orientation == Orientation::Forward {
            (x, y)
        } else {
            (y, x)
        };
        if lift(frame, a)? != a3 || lift(frame, b)? != b3 {
            return Err(e("nonexact target trim lift"));
        }
        let p = bit(a)?;
        let q = bit(b)?;
        if !matches!(p ^ q, 1 | 2) || mask & (1u8 << p) != 0 {
            return Err(e("nonrectangle ring"));
        }
        mask |= 1u8 << p;
        pairs.push((p, q));
    }
    if mask != 15 || (0..4).any(|i| pairs[i].1 != pairs[(i + 1) % 4].0) {
        return Err(e("nonclosed target ring"));
    }
    Ok((frame, d))
}
/// Stop at an actual owned finite rectangular target face, not an infinite
/// supporting plane. Only a strictly contained translated footprint is admitted.
pub fn extrude_to_boundary(
    id: BodyId,
    profile: &PlanarProfile,
    direction: Vec3,
    target: &BrepBodyV2,
    target_face: &FaceId,
    tol: f64,
) -> R<BrepBodyV2> {
    let (f, d) = rectangle_face(target, target_face, tol)?;
    if !cardinal(profile.frame)
        || f.x_axis != profile.frame.x_axis
        || f.y_axis != profile.frame.y_axis
        || f.normal != profile.frame.normal
    {
        return Err(e("target chart not exact parallel source chart"));
    }
    let h = dot(add(f.origin, -profile.frame.origin)?, profile.frame.normal)?;
    let den = dot(direction, profile.frame.normal)?;
    if h.abs() <= tol || den == 0. || h.signum() != den.signum() {
        return Err(e("no forward transverse target"));
    }
    let delta = Vec3::new(
        div(mul(direction.x, h)?, den)?,
        div(mul(direction.y, h)?, den)?,
        div(mul(direction.z, h)?, den)?,
    );
    if dot(delta, profile.frame.normal)? != h {
        return Err(e("uncertified target station"));
    }
    for p in source_points(profile)? {
        let q = add(add(lift(profile.frame, p)?, delta)?, -f.origin)?;
        let u = dot(q, f.x_axis)?;
        let v = dot(q, f.y_axis)?;
        if dot(q, f.normal)? != 0.
            || [
                sum(u, -d.u.min)?,
                sum(d.u.max, -u)?,
                sum(v, -d.v.min)?,
                sum(d.v.max, -v)?,
            ]
            .iter()
            .any(|gap| *gap <= tol)
        {
            return Err(e("translated profile escapes target trim"));
        }
    }
    build_options(id, profile, delta, false, tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: f64 = 1e-8;
    fn rect(frame: Plane, x0: f64, y0: f64, x1: f64, y1: f64) -> PlanarProfile {
        let points = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        PlanarProfile {
            frame,
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: points[i],
                    end: points[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        }
    }
    #[test]
    fn actual_direction_and_both_sides_exact_closed_prisms() {
        let profile = rect(Plane::xy(), 0., 0., 4., 2.);
        for (both, v, want) in [
            (false, 32., Vec3::new(3.5, 1., 2.)),
            (true, 64., Vec3::new(2., 1., 0.)),
        ] {
            let b = extrude_direction(
                BodyId("prism".into()),
                &profile,
                Vec3::new(3., 0., 4.),
                5.,
                both,
                T,
            )
            .unwrap();
            let m = measure::volume_centroid(&b, T).unwrap();
            assert!((m.volume - v).abs() < T);
            assert!(m.centroid.distance(want) < T);
            assert!(validate::validate(&b, T).is_ok());
            assert_eq!(
                migrate::decode_v2_json(&serde_json::to_string(&b).unwrap()).unwrap(),
                b
            );
        }
        let diagonal = extrude_direction(
            BodyId("diagonal".into()),
            &profile,
            Vec3::new(1., 1., 1.),
            3.,
            true,
            T
        )
        .unwrap();
        let m = measure::volume_centroid(&diagonal, T).unwrap();
        assert!((m.volume - 16. * 3f64.sqrt()).abs() < T);
        assert!(m.centroid.distance(Vec3::new(2., 1., 0.)) < T);
        assert!(
            extrude_direction(BodyId("bad".into()), &profile, Vec3::unit_x(), 1., false, T)
                .is_err()
        );
    }
    #[test]
    fn actual_finite_target_surface_not_infinite_plane() {
        let p = rect(Plane::xy(), 0., 0., 4., 2.);
        let frame = Plane {
            origin: Vec3::new(0., 0., 4.),
            ..Plane::xy()
        };
        let target = sweep_extrude::create_planar_srf(
            BodyId("target".into()),
            &rect(frame, -1., -1., 9., 4.),
            T,
        )
        .unwrap();
        let b = extrude_to_boundary(
            BodyId("extrusion".into()),
            &p,
            Vec3::new(3., 0., 4.),
            &target,
            &target.faces[0].id,
            T,
        )
        .unwrap();
        assert!((measure::volume_centroid(&b, T).unwrap().volume - 32.).abs() < T);
        let small = sweep_extrude::create_planar_srf(
            BodyId("small".into()),
            &rect(frame, -1., -1., 6., 4.),
            T,
        )
        .unwrap();
        assert!(extrude_to_boundary(
            BodyId("outside".into()),
            &p,
            Vec3::new(3., 0., 4.),
            &small,
            &small.faces[0].id,
            T
        )
        .is_err());
        assert!(extrude_to_boundary(
            BodyId("tangent".into()),
            &p,
            Vec3::unit_x(),
            &target,
            &target.faces[0].id,
            T
        )
        .is_err());
        assert!(extrude_to_boundary(
            BodyId("behind".into()),
            &p,
            -Vec3::unit_z(),
            &target,
            &target.faces[0].id,
            T
        )
        .is_err());
    }
}
