//! Drawing broad phase from the complete native supporting surface. An
//! outline or trim's sampled screen bounds cannot enclose the projection
//! when the eye is inside the solid or the support crosses the eye plane.
use super::*;
fn corners(frame: Plane, rx: f64, ry: f64, z0: f64, z1: f64) -> Vec<Vec3> {
    let mut pts = Vec::with_capacity(8);
    for x in [-rx, rx] {
        for y in [-ry, ry] {
            for z in [z0, z1] {
                pts.push(frame.origin + frame.x_axis * x + frame.y_axis * y + frame.normal * z);
            }
        }
    }
    pts
}
pub(super) fn projected(face: &Face, m: &DrawingTransform, cam: DrawingCamera) -> Option<Bounds> {
    let local = match &face.surface {
        Surface3D::Sphere { frame, radius } => {
            corners(*frame, *radius, *radius, -radius, radius.abs())
        }
        Surface3D::Cylinder { frame, radius } => corners(
            *frame,
            *radius,
            *radius,
            face.domain.v.min,
            face.domain.v.max,
        ),
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => {
            let (s, c) = super::super::stable_angle::sin_cos(*semi_angle);
            let d = face.domain.v;
            let r = (s / c).abs() * d.min.abs().max(d.max.abs());
            corners(*apex_frame, r, r, d.min, d.max)
        }
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } => corners(
            *frame,
            major_radius + minor_radius,
            major_radius + minor_radius,
            -minor_radius,
            *minor_radius,
        ),
        Surface3D::NurbsSurface { surface }
            if surface
                .control_points
                .iter()
                .all(|p| p.weight.is_finite() && p.weight > 0.) =>
        {
            surface.control_points.iter().map(|p| p.pos).collect()
        }
        // No finite conservative master enclosure requested for this support:
        // keep it in candidate tests instead of treating it as transparent.
        _ => return None,
    };
    if local.is_empty() {
        return None;
    }
    let mut paper = Vec::with_capacity(local.len());
    for p in local {
        let q = world(m, p);
        if !finite3(q) || cam.near_margin(q) <= 0. {
            return None;
        }
        let uv = cam.project(q);
        if !uv.into_iter().all(f64::is_finite) {
            return None;
        }
        paper.push(uv);
    }
    Some(Bounds::from(paper.into_iter()))
}
