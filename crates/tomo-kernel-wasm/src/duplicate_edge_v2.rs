//! Read the authored support and trim directly from the selected B-Rep edge.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::KernelSessionV2,
        BrepBodyV2, Curve3D, Edge, EdgeId, ParameterRange, RigidPlacement,
    },
    NurbsCurve,
};

pub(super) fn prepare(
    session: &KernelSessionV2,
    id: EntityIdV2,
    source: &EntityIdV2,
    edge_id: &EdgeId,
) -> Result<KernelCommandV2, String> {
    let Some(KernelEntityV2::Body { body }) = session.entity(source) else {
        return Err("Pick an edge on a live exact body.".into());
    };
    let edge = body.edges.iter().find(|edge| &edge.id == edge_id)
        .ok_or("The exact edge is no longer present on this body.")?;
    let ParameterRange { min, max } = edge.domain;
    let at = |p| standalone_point(body, p);
    Ok(match &edge.curve {
        Curve3D::Line { start, end } => KernelCommandV2::Line {
            id, start: at(start.lerp(*end, min))?, end: at(start.lerp(*end, max))?,
        },
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            if edge.start == edge.end {
                KernelCommandV2::Circle {
                    id, radius: *radius,
                    placement: circle_placement(body, *frame, min, false)?,
                }
            } else {
                KernelCommandV2::Arc { id, placement: placement(body, *frame)?, radius: *radius, angles: edge.domain }
            }
        }
        Curve3D::NurbsCurve { .. } | Curve3D::Ellipse { .. } => {
            let mut curve = trimmed_nurbs(edge)?;
            let closed = edge.start == edge.end;
            if closed && matches!(&edge.curve, Curve3D::Ellipse { .. }) {
                let last = curve.control_points.len() - 1;
                curve.control_points[last].pos = curve.control_points[0].pos;
            }
            let controls = world_controls(body, &curve)?;
            KernelCommandV2::NurbsCurve { id, degree: curve.degree, knots: curve.knots, controls, closed }
        }
    })
}

/// Standalone line endpoints and poles bake the placement into doubles.
/// Measure the translation's discarded low part, not the magnitude of the
/// world coordinates. An exactly representable offset at any origin is OK.
fn standalone_point(body: &BrepBodyV2, point: Vec3) -> Result<Vec3, String> {
    const MODEL_TOL: f64 = 1e-9;
    let origin = body.placement.frame().origin;
    let delta = body.placement.world_vector(point).map_err(|e| e.to_string())?;
    let world = body.placement.world_point(point).map_err(|e| e.to_string())?;
    // FastTwoSum with the larger term first recovers the residual even if
    // the displacement is larger than the placement's origin.
    let residual = |a: f64, b: f64, s: f64| {
        if a.abs() >= b.abs() { b - (s - a) } else { a - (s - b) }
    };
    let error = residual(origin.x, delta.x, world.x)
        .hypot(residual(origin.y, delta.y, world.y))
        .hypot(residual(origin.z, delta.z, world.z));
    if error > MODEL_TOL {
        return Err("This placed edge cannot be duplicated in world coordinates without changing its geometry.".into());
    }
    Ok(world)
}

pub(super) fn placement(body: &BrepBodyV2, frame: Plane) -> Result<RigidPlacement, String> {
    let axis = |v| body.placement.world_vector(v).map_err(|e| e.to_string());
    RigidPlacement::try_from(Plane {
        origin: standalone_point(body, frame.origin)?,
        x_axis: axis(frame.x_axis)?,
        y_axis: axis(frame.y_axis)?,
        normal: axis(frame.normal)?,
    }).map_err(|e| e.to_string())
}

pub(super) fn circle_placement(
    body: &BrepBodyV2, frame: Plane, phase: f64, reversed: bool,
) -> Result<RigidPlacement, String> {
    let (s, c) = phase.sin_cos();
    let sense = if reversed { -1. } else { 1. };
    placement(body, Plane {
        x_axis: frame.x_axis * c + frame.y_axis * s,
        y_axis: (frame.y_axis * c - frame.x_axis * s) * sense,
        normal: frame.normal * sense,
        ..frame
    })
}

pub(super) fn world_controls(body: &BrepBodyV2, curve: &NurbsCurve) -> Result<Vec<[f64; 4]>, String> {
    curve.control_points.iter().map(|p| {
        let v = standalone_point(body, p.pos)?;
        Ok([v.x, v.y, v.z, p.weight])
    }).collect()
}

/// An oriented caller can reverse this increasing-parameter, exactly trimmed support.
pub(super) fn trimmed_nurbs(edge: &Edge) -> Result<NurbsCurve, String> {
    let ParameterRange { min, max } = edge.domain;
    let arc = |frame, radius| NurbsCurve::arc_on_plane(frame, radius, min.to_degrees(), max.to_degrees());
    Ok(match &edge.curve {
        Curve3D::Line { start, end } => NurbsCurve::line(start.lerp(*end, min), start.lerp(*end, max)),
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } =>
            arc(*frame, *radius).map_err(|e| e.to_string())?,
        Curve3D::NurbsCurve { curve } => curve.subcurve(min, max).map_err(|e| e.to_string())?,
        Curve3D::Ellipse { frame, radius_x, radius_y } => {
            // Affine rational arc, not a sampled fit.
            let mut curve = arc(Plane::xy(), 1.).map_err(|e| e.to_string())?;
            for p in &mut curve.control_points {
                p.pos = frame.point_at(p.pos.x * radius_x, p.pos.y * radius_y);
            }
            curve
        }
    })
}
