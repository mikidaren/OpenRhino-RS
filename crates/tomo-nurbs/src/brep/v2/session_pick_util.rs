//! Exact bounded picked curve operations. No sampling, fitting or endpoint snapping.
use super::super::projection::Dyadic as D;
use super::session_pick_types::PickDivideV2;
use super::*;
use crate::brep::v2::{FaceId, Orientation, PCurve2D, Surface3D};
use crate::{ControlPoint, NurbsCurve};

const MAX_POINTS: usize = 4096;
fn refuse(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "picked curve utility",
        reason: s.into(),
    }
    .into()
}
fn point(p: [D; 3]) -> Result<Vec3> {
    Ok(Vec3::new(p[0].to_f64()?, p[1].to_f64()?, p[2].to_f64()?))
}
fn vecd(p: Vec3) -> Result<[D; 3]> {
    Ok([D::from_f64(p.x)?, D::from_f64(p.y)?, D::from_f64(p.z)?])
}
fn diff(a: Vec3, b: Vec3) -> Result<[D; 3]> {
    let a = vecd(a)?;
    let b = vecd(b)?;
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?, a[2].sub(b[2])?])
}
fn dot(a: [D; 3], b: [D; 3]) -> Result<D> {
    Ok(a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)?)
}
fn clamped(c: &NurbsCurve) -> bool {
    let (a, b) = c.domain();
    c.knots[..=c.degree].iter().all(|&k| k == a)
        && c.knots[c.control_points.len()..].iter().all(|&k| k == b)
}
fn line_points(curve: &Curve3D) -> Result<Vec<Vec3>> {
    checked_import_curve(curve)?;
    match curve {
        Curve3D::Line { start, end } => Ok(vec![*start, *end]),
        Curve3D::NurbsCurve { curve: c }
            if c.degree == 1
                && clamped(c)
                && c.control_points.len() <= MAX_POINTS
                && c.control_points.iter().all(|p| p.weight == 1.)
                && c.knots[1..c.knots.len() - 1]
                    .windows(2)
                    .all(|w| w[0] < w[1]) =>
        {
            Ok(c.control_points.iter().map(|p| p.pos).collect())
        }
        _ => Err(refuse(
            "requires a line or clamped unit-weight degree-one chain",
        )),
    }
}
fn polyline(points: Vec<Vec3>, closed: bool) -> Result<Curve3D> {
    if points.len() < 2 || points.len() > MAX_POINTS || points.windows(2).any(|w| w[0] == w[1]) {
        return Err(refuse("collapsed or oversized line chain"));
    }
    let n = points.len() - 1;
    let knots = std::iter::once(0.)
        .chain((0..=n).map(|i| i as f64))
        .chain(std::iter::once(n as f64))
        .collect();
    let curve = Curve3D::NurbsCurve {
        curve: NurbsCurve::new(
            1,
            knots,
            points
                .into_iter()
                .map(|p| ControlPoint::new(p, 1.))
                .collect(),
            closed,
        )
        .map_err(BrepV2Error::from)?,
    };
    checked_import_curve(&curve)?;
    Ok(curve)
}

pub(super) fn close_pick_curve(curve: &Curve3D) -> Result<Curve3D> {
    checked_import_curve(curve)?;
    let Curve3D::NurbsCurve { curve: c } = curve else {
        return if matches!(curve, Curve3D::Circle { .. }) {
            Ok(curve.clone())
        } else {
            Err(refuse(
                "closing requires an exact clamped chain or coincident seam",
            ))
        };
    };
    if c.closed {
        return Ok(curve.clone());
    }
    if !clamped(c) {
        return Err(refuse("open unclamped seam is not certified"));
    }
    let mut n = c.clone();
    if n.control_points.first().unwrap().pos == n.control_points.last().unwrap().pos {
        n.closed = true;
    } else {
        let ps = line_points(curve)?;
        if ps.len() < 3 || ps.len() >= MAX_POINTS {
            return Err(refuse("closing requires a nondegenerate degree-one chain"));
        }
        let first = ps[0];
        let dir = diff(ps[1], first)?;
        let mut transverse = false;
        for p in ps.iter().skip(2) {
            let v = diff(*p, first)?;
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                transverse |= dir[i].mul(v[j])?.sub(dir[j].mul(v[i])?)?.significand != 0;
            }
        }
        if !transverse {
            return Err(refuse("closed chain would be collinear"));
        }
        let end = n.domain().1;
        let next = D::from_f64(end)?.add(D::from_f64(1.)?)?.to_f64()?;
        n.control_points.push(n.control_points[0]);
        n.knots.pop();
        n.knots.extend([next, next]);
        n.closed = true;
    }
    let out = Curve3D::NurbsCurve { curve: n };
    checked_import_curve(&out)?;
    Ok(out)
}

pub(super) fn simplify_pick_curve(curve: &Curve3D) -> Result<Curve3D> {
    checked_import_curve(curve)?;
    if !matches!(curve, Curve3D::NurbsCurve { .. }) {
        return Ok(curve.clone());
    }
    let pts = line_points(curve)?;
    let closed = matches!(curve,Curve3D::NurbsCurve{curve:c} if c.closed);
    let mut out = Vec::with_capacity(pts.len());
    for p in pts.iter().copied() {
        while out.len() >= 2 {
            let a = diff(out[out.len() - 1], out[out.len() - 2])?;
            let b = diff(p, out[out.len() - 1])?;
            if dot(a, b)?.significand <= 0
                || [(0, 1), (1, 2), (2, 0)].into_iter().any(|(i, j)| {
                    a[i].mul(b[j])
                        .and_then(|v| v.sub(a[j].mul(b[i])?))
                        .map_or(true, |v| v.significand != 0)
                })
            {
                break;
            }
            out.pop();
        }
        out.push(p);
    }
    if !closed && out.len() == 2 {
        return Ok(Curve3D::Line {
            start: out[0],
            end: out[1],
        });
    }
    if out == pts {
        return Ok(curve.clone());
    }
    polyline(out, closed)
}
fn interpolate(a: Vec3, b: Vec3, n: D, den: D) -> Result<Vec3> {
    let a = vecd(a)?;
    let b = vecd(b)?;
    let mut p = [D::ZERO; 3];
    for i in 0..3 {
        p[i] = a[i]
            .mul(den)?
            .add(b[i].sub(a[i])?.mul(n)?)?
            .div_exact(den)?;
    }
    point(p)
}
pub(super) fn divide_pick_curve(curve: &Curve3D, mode: &PickDivideV2) -> Result<Vec<Vec3>> {
    if matches!(curve, Curve3D::Circle { .. } | Curve3D::Arc { .. }) {
        checked_import_curve(curve)?;
        let PickDivideV2::Count { count } = mode else {
            return Err(refuse("numeric conic arclength is not exactly certified"));
        };
        let phases = [
            0.,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
            3. * std::f64::consts::FRAC_PI_2,
            std::f64::consts::TAU,
        ];
        let (frame, radius, a, b) = match curve {
            Curve3D::Circle { frame, radius } => (frame, *radius, 0, 4),
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let a = phases
                    .iter()
                    .position(|&v| v == angles.min)
                    .ok_or_else(|| refuse("noncardinal arc start"))?;
                let b = phases
                    .iter()
                    .position(|&v| v == angles.max)
                    .ok_or_else(|| refuse("noncardinal arc end"))?;
                (frame, *radius, a, b)
            }
            _ => unreachable!(),
        };
        if b <= a || *count == 0 || (b - a) % *count != 0 {
            return Err(refuse("requires exact cardinal conic stations"));
        }
        let origin = vecd(frame.origin)?;
        let x = vecd(frame.x_axis)?;
        let y = vecd(frame.y_axis)?;
        let r = D::from_f64(radius)?;
        return (0..=*count)
            .map(|i| {
                let (axis, sign) = match (a + i * (b - a) / count) % 4 {
                    0 => (x, 1.),
                    1 => (y, 1.),
                    2 => (x, -1.),
                    _ => (y, -1.),
                };
                let mut q = origin;
                for j in 0..3 {
                    q[j] = q[j].add(axis[j].mul(r)?.mul(D::from_f64(sign)?)?)?;
                }
                point(q)
            })
            .collect();
    }
    let ps = line_points(curve)?;
    if let PickDivideV2::Count { count } = mode {
        if *count == 0 || *count >= MAX_POINTS {
            return Err(refuse("divide count outside budget"));
        }
        if ps.len() == 2 {
            let den = D::from_f64(*count as f64)?;
            return (0..=*count)
                .map(|i| interpolate(ps[0], ps[1], D::from_f64(i as f64)?, den))
                .collect();
        }
    }
    let mut lengths = Vec::new();
    let mut total = D::ZERO;
    for w in ps.windows(2) {
        let v = diff(w[1], w[0])?;
        let l = dot(v, v)?.sqrt_exact()?;
        if l.significand <= 0 {
            return Err(refuse("zero length segment"));
        }
        lengths.push(l);
        total = total.add(l)?;
    }
    let (numerator, den) = match mode {
        PickDivideV2::Count { count } => (total, D::from_f64(*count as f64)?),
        PickDivideV2::Length { length } => {
            let l = D::from_f64(*length)?;
            if l.significand <= 0 {
                return Err(refuse("positive length required"));
            }
            (l, D::from_f64(1.)?)
        }
    };
    let total_scaled = total.mul(den)?;
    let mut result = vec![ps[0]];
    let mut seg = 0;
    let mut consumed = D::ZERO;
    for i in 1..MAX_POINTS {
        let station = numerator.mul(D::from_f64(i as f64)?)?;
        if station.sub(total_scaled)?.significand >= 0 {
            result.push(*ps.last().unwrap());
            return Ok(result);
        }
        while station
            .sub(consumed.add(lengths[seg])?.mul(den)?)?
            .significand
            > 0
        {
            consumed = consumed.add(lengths[seg])?;
            seg += 1;
        }
        let p = interpolate(
            ps[seg],
            ps[seg + 1],
            station.sub(consumed.mul(den)?)?,
            lengths[seg].mul(den)?,
        )?;
        if result.last() == Some(&p) {
            return Err(refuse("duplicate division station"));
        }
        result.push(p);
    }
    Err(refuse("division exceeds point budget"))
}

fn project_point(p: Vec3, origin: Vec3, n: [D; 3], dir: [D; 3]) -> Result<Vec3> {
    let den = dot(n, dir)?;
    if den.significand == 0 {
        return Err(refuse("projection direction tangent to plane"));
    }
    let t = dot(diff(origin, p)?, n)?;
    let mut q = vecd(p)?;
    for i in 0..3 {
        q[i] = q[i].mul(den)?.add(dir[i].mul(t)?)?.div_exact(den)?;
    }
    let q = point(q)?;
    if dot(diff(q, origin)?, n)?.significand != 0 {
        return Err(refuse("projected point not on target plane"));
    }
    Ok(q)
}
pub(super) fn project_pick_curve(curve: &Curve3D, origin: Vec3, normal: Vec3) -> Result<Curve3D> {
    checked_import_curve(curve)?;
    let n = vecd(normal)?;
    let f = |p| project_point(p, origin, n, n);
    let out = match curve {
        Curve3D::Line { start, end } => Curve3D::Line {
            start: f(*start)?,
            end: f(*end)?,
        },
        Curve3D::NurbsCurve { curve: c } => {
            let mut c = c.clone();
            for p in &mut c.control_points {
                p.pos = f(p.pos)?;
            }
            Curve3D::NurbsCurve { curve: c }
        }
        Curve3D::Arc { frame, .. } | Curve3D::Circle { frame, .. } => {
            if dot(vecd(frame.x_axis)?, n)?.significand != 0
                || dot(vecd(frame.y_axis)?, n)?.significand != 0
            {
                return Err(refuse(
                    "oblique conic projection requires certified exact ellipse support",
                ));
            }
            let mut c = curve.clone();
            match &mut c {
                Curve3D::Arc { frame, .. } | Curve3D::Circle { frame, .. } => {
                    frame.origin = f(frame.origin)?
                }
                _ => unreachable!(),
            }
            c
        }
        _ => return Err(refuse("unsupported projection support")),
    };
    checked_import_curve(&out)?;
    Ok(out)
}

fn cross(a: [D; 3], b: [D; 3]) -> Result<[D; 3]> {
    Ok([
        a[1].mul(b[2])?.sub(a[2].mul(b[1])?)?,
        a[2].mul(b[0])?.sub(a[0].mul(b[2])?)?,
        a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?,
    ])
}
fn side(a: Vec3, b: Vec3, q: Vec3, n: [D; 3]) -> Result<i128> {
    Ok(dot(cross(diff(b, a)?, diff(q, a)?)?, n)?
        .significand
        .signum())
}
fn lift(frame: tomo_geom::Plane, uv: [f64; 2]) -> Result<Vec3> {
    let mut p = vecd(frame.origin)?;
    let x = vecd(frame.x_axis)?;
    let y = vecd(frame.y_axis)?;
    for i in 0..3 {
        p[i] = p[i]
            .add(x[i].mul(D::from_f64(uv[0])?)?)?
            .add(y[i].mul(D::from_f64(uv[1])?)?)?;
    }
    point(p)
}
/// Directional projection to one actual planar convex, unholed face.
/// Positive-weight control hull containment proves the whole projected curve
/// stays strictly inside the selected trim. No extension of the target.
pub(super) fn project_pick_face(
    curve: &Curve3D,
    body: &BrepBodyV2,
    face: &FaceId,
    direction: Vec3,
) -> Result<Curve3D> {
    checked_import_curve(curve)?;
    validate::validate(body, GEOMETRY_TOLERANCE)?;
    if body.placement
        != RigidPlacement::try_from(tomo_geom::Plane::xy()).map_err(BrepV2Error::from)?
    {
        return Err(refuse("target face placement outside exact common frame"));
    }
    let f = body
        .faces
        .iter()
        .find(|f| &f.id == face)
        .ok_or_else(|| refuse("target face not found"))?;
    let Surface3D::Plane { frame } = f.surface else {
        return Err(refuse("target support is not a plane"));
    };
    if !f.inner_loops.is_empty() {
        return Err(refuse("target face has inner trims"));
    }
    let ring = body
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .ok_or_else(|| refuse("missing target loop"))?;
    if !(3..=64).contains(&ring.coedges.len()) {
        return Err(refuse("target polygon outside bounded convex profile"));
    }
    let n = vecd(frame.normal)?;
    let dir = vecd(direction)?;
    let den = dot(n, dir)?;
    if den.significand == 0 {
        return Err(refuse("projection tangent to target"));
    }
    let mut edges = Vec::new();
    for id in &ring.coedges {
        let c = body
            .coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| refuse("missing coedge"))?;
        let edge = body
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| refuse("missing master"))?;
        let Curve3D::Line { start, end } = edge.curve else {
            return Err(refuse("target boundary is nonlinear"));
        };
        let PCurve2D::Line {
            start: u,
            end: v,
            domain,
        } = c.pcurve
        else {
            return Err(refuse("target chart trim is nonlinear"));
        };
        if domain.min != 0.
            || domain.max != 1.
            || edge.domain.min != 0.
            || edge.domain.max != 1.
            || body
                .vertices
                .iter()
                .find(|v| v.id == edge.start)
                .map(|v| v.position)
                != Some(start)
            || body
                .vertices
                .iter()
                .find(|v| v.id == edge.end)
                .map(|v| v.position)
                != Some(end)
        {
            return Err(refuse(
                "target master interval or vertex identity is not exact",
            ));
        }
        let (a, b) = if c.orientation == Orientation::Forward {
            (start, end)
        } else {
            (end, start)
        };
        if lift(frame, u)? != a
            || lift(frame, v)? != b
            || a == b
            || dot(diff(a, frame.origin)?, n)?.significand != 0
        {
            return Err(refuse("target edge lift is not exact"));
        }
        edges.push((a, b));
    }
    let len = edges.len();
    let winding = side(edges[0].0, edges[0].1, edges[2].0, n)?;
    if winding == 0 {
        return Err(refuse("target has collinear corner"));
    }
    for (i, &(a, b)) in edges.iter().enumerate() {
        if b != edges[(i + 1) % len].0 {
            return Err(refuse("target ring is not closed"));
        }
        for (j, &(q, _)) in edges.iter().enumerate() {
            if j != i && j != (i + 1) % len && side(a, b, q, n)? != winding {
                return Err(refuse("target polygon is not strictly convex"));
            }
        }
    }
    let project = |p: Vec3| -> Result<Vec3> {
        let t = dot(diff(frame.origin, p)?, n)?;
        if t.significand != 0 && t.significand.signum() != den.significand.signum() {
            return Err(refuse("target is behind projection ray"));
        }
        let q = project_point(p, frame.origin, n, dir)?;
        for &(a, b) in &edges {
            if side(a, b, q, n)? != winding {
                return Err(refuse("projected control escapes target face trim"));
            }
        }
        Ok(q)
    };
    let out = match curve {
        Curve3D::Line { start, end } => Curve3D::Line {
            start: project(*start)?,
            end: project(*end)?,
        },
        Curve3D::NurbsCurve { curve: c } => {
            let mut c = c.clone();
            for p in &mut c.control_points {
                p.pos = project(p.pos)?;
            }
            Curve3D::NurbsCurve { curve: c }
        }
        _ => {
            return Err(refuse(
                "bounded face projection requires a line or rational NURBS control hull",
            ))
        }
    };
    checked_import_curve(&out)?;
    Ok(out)
}

#[cfg(test)]
#[path = "session_pick_util_tests.rs"]
mod tests;
