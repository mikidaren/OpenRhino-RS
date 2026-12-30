//! Exact support edits of a complete analytic right cylinder, or of its
//! already-certified bounded single open chart. No new topology is minted.
use super::{
    edit::{check_distance, same_ids, unstable, EditedBody},
    *,
};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;

fn cap(body: &BrepBodyV2, rail: &Coedge) -> Option<(usize, usize)> {
    let ci = body
        .coedges
        .iter()
        .position(|c| Some(&c.id) == rail.twin.as_ref())?;
    let ring = body
        .loops
        .iter()
        .find(|ring| ring.coedges.as_slice() == std::slice::from_ref(&body.coedges[ci].id))?;
    let fi = body
        .faces
        .iter()
        .position(|f| f.outer_loop.as_ref() == Some(&ring.id))?;
    (matches!(body.faces[fi].surface, Surface3D::Plane { .. })
        && matches!(body.coedges[ci].pcurve, PCurve2D::Arc { .. }))
    .then_some((fi, ci))
}

fn circular_point(frame: Plane, radius: f64, angle: f64) -> Vec3 {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    // The exact authored cardinal chart stations are symbolic quadrants.
    // Other genuine phases keep their original angle and use the native/
    // WASM deterministic evaluator, not a snap to the nearest quadrant.
    let (sin, cos) = if angle == 0. || angle == TAU {
        (0., 1.)
    } else if angle == FRAC_PI_2 {
        (1., 0.)
    } else if angle == PI {
        (0., -1.)
    } else if angle == PI + FRAC_PI_2 {
        (-1., 0.)
    } else {
        stable_angle::sin_cos(angle)
    };
    frame.point_at(radius * cos, radius * sin)
}

fn shifted(value: f64, delta: f64, tol: f64, op: &'static str) -> R<f64> {
    if delta == 0. {
        return Ok(value);
    }
    let sum = value + delta;
    let hi = sum - value;
    let residual = (value - (sum - hi)) + (delta - hi);
    if !sum.is_finite() || residual.abs() > tol {
        return Err(unstable(
            op,
            "cylinder support offset cannot be represented within tolerance",
        ));
    }
    Ok(sum)
}

pub(super) fn offset(
    body: &BrepBodyV2,
    target: Option<&FaceId>,
    distance: f64,
    tol: f64,
    op: &'static str,
) -> R<Option<EditedBody>> {
    let open = validate::finite_open_cylinder(body);
    if !open
        && !(matches!(body.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer)
            && body.faces.len() == 3
            && body.edges.len() == 3
            && body.vertices.len() == 2)
    {
        return Ok(None);
    }
    let Some((wi, wall)) = body
        .faces
        .iter()
        .enumerate()
        .find(|(_, f)| matches!(f.surface, Surface3D::Cylinder { .. }))
    else {
        return Ok(None);
    };
    let Surface3D::Cylinder { frame, radius } = wall.surface else {
        unreachable!()
    };
    validate::validate(body, tol)?;
    let Some(ring) = body
        .loops
        .iter()
        .find(|r| Some(&r.id) == wall.outer_loop.as_ref())
    else {
        return Ok(None);
    };
    let SurfaceDomain { u, v } = wall.domain;
    let corners = [
        [u.min, v.min],
        [u.max, v.min],
        [u.max, v.max],
        [u.min, v.max],
    ];
    let side = |i: usize| -> Option<(usize, usize)> {
        let c = body.coedges.iter().position(|c| {
            ring.coedges.contains(&c.id)
                && matches!(c.pcurve, PCurve2D::Line { start, end, .. }
                    if start == corners[i] && end == corners[(i + 1) % 4])
        })?;
        let e = body
            .edges
            .iter()
            .position(|e| e.id == body.coedges[c].edge)?;
        Some((c, e))
    };
    let [Some((low, lower)), Some((up, generator)), Some((high, upper)), Some((down, other))] =
        std::array::from_fn(side)
    else {
        return Ok(None);
    };
    let caps = if open {
        [None, None]
    } else {
        if generator != other || body.coedges[up].twin.as_ref() != Some(&body.coedges[down].id) {
            return Ok(None);
        }
        let (Some(bottom), Some(top)) = (
            cap(body, &body.coedges[low]),
            cap(body, &body.coedges[high]),
        ) else {
            return Ok(None);
        };
        if bottom.0 == top.0 {
            return Ok(None);
        }
        [Some(bottom), Some(top)]
    };
    let (dr, dz0, dz1) = match target {
        None if open => (distance, 0., 0.),
        None => (distance, -distance, distance),
        Some(f) if f == &wall.id => (distance, 0., 0.),
        Some(f) if caps[0].is_some_and(|(i, _)| f == &body.faces[i].id) => (0., -distance, 0.),
        Some(f) if caps[1].is_some_and(|(i, _)| f == &body.faces[i].id) => (0., 0., distance),
        Some(_) => return Ok(None),
    };
    check_distance(distance, tol)?;
    let r = shifted(radius, dr, tol, op)?;
    let [v0, v1] = [shifted(v.min, dz0, tol, op)?, shifted(v.max, dz1, tol, op)?];
    let h = v1 - v0;
    if !r.is_finite()
        || r <= tol
        || !h.is_finite()
        || h <= tol
        || (dr != 0. && r == radius)
        || (dz0 != 0. && v0 == v.min)
        || (dz1 != 0. && v1 == v.max)
    {
        return Err(unstable(
            op,
            "offset cylinder has no resolvable positive radius and height",
        ));
    }
    let mut out = body.clone();
    out.faces[wi].surface = Surface3D::Cylinder { frame, radius: r };
    out.faces[wi].domain.v = ParameterRange { min: v0, max: v1 };
    for ci in [low, up, high, down] {
        if let PCurve2D::Line { start, end, .. } = &mut out.coedges[ci].pcurve {
            let station = |x| if x == v.min { v0 } else { v1 };
            start[1] = station(start[1]);
            end[1] = station(end[1]);
        }
    }
    for (ei, owned_cap, dz) in [(lower, caps[0], v0 - v.min), (upper, caps[1], v1 - v.max)] {
        if dr == 0. && dz == 0. {
            continue;
        }
        let step = frame.normal * dz;
        let e = &mut out.edges[ei];
        let circular_frame = match &mut e.curve {
            Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
                frame.origin = frame.origin + step;
                *radius = r;
                *frame
            }
            _ => return Ok(None),
        };
        for vertex in &mut out.vertices {
            let angle = if vertex.id == e.start {
                e.domain.min
            } else if vertex.id == e.end {
                e.domain.max
            } else {
                continue;
            };
            vertex.position = circular_point(circular_frame, r, angle);
        }
        if let Some((fi, ci)) = owned_cap {
            let f = &mut out.faces[fi];
            if let Surface3D::Plane { frame } = &mut f.surface {
                frame.origin = frame.origin + step;
            }
            if let PCurve2D::Arc { radius, .. } = &mut out.coedges[ci].pcurve {
                // Preserve the original chart's finite margins around the
                // disk, rather than assuming the UV center is the origin.
                let growth = r - *radius;
                for range in [&mut f.domain.u, &mut f.domain.v] {
                    range.min -= growth;
                    range.max += growth;
                }
                *radius = r;
            }
        }
    }
    for ei in [Some(generator), open.then_some(other)]
        .into_iter()
        .flatten()
    {
        let e = &mut out.edges[ei];
        if !matches!(e.curve, Curve3D::Line { .. }) {
            return Ok(None);
        }
        let vertex = |id: &VertexId| {
            out.vertices
                .iter()
                .find(|v| &v.id == id)
                .map(|v| v.position)
        };
        let (Some(a), Some(b)) = (vertex(&e.start), vertex(&e.end)) else {
            return Ok(None);
        };
        let length = e.domain.max - e.domain.min;
        let q = b - a;
        let d = Vec3::new(q.x / length, q.y / length, q.z / length);
        // The used segment retains its original line parameter interval
        // (including a cropped carrier after an axial Boolean).
        e.curve = Curve3D::Line {
            start: a - d * e.domain.min,
            end: b + d * (1. - e.domain.max),
        };
    }
    validate::validate(&out, tol)?;
    Ok(Some(EditedBody {
        body: out,
        evolution: same_ids(body),
    }))
}
