//! Attach existing Blueprint shape nodes to the exact CAD command builders.
use super::*;
use tomo_nurbs::brep::v2::extra_primitives::{
    create_ellipsoid, create_paraboloid, create_pipe_along_curve, create_pyramid,
    create_truncated_cone, create_tube, PipeCapV2,
};

pub(super) fn evaluate(
    r: &mut Resolution<'_>,
    n: &NodeInstance,
    id: BodyId,
) -> Result<Option<BrepBodyV2>> {
    let body = match n.kind.as_str() {
        "solid.tube" => create_tube(
            id,
            translation(r.point(n, "base")?)?,
            r.dim(n, "outer_radius")?,
            r.dim(n, "inner_radius")?,
            r.dim(n, "height")?,
            1e-9,
        )?,
        "solid.tcone" => create_truncated_cone(
            id,
            translation(r.point(n, "base")?)?,
            r.dim(n, "bottom_radius")?,
            r.finite_scalar(n, "top_radius")?,
            r.dim(n, "height")?,
        )?,
        "solid.pyramid" | "solid.truncated_pyramid" => {
            let (base, sides, top_radius) = if n.kind == "solid.pyramid" {
                ("base", "sides", "top_radius")
            } else {
                // Reuse the shipped Truncated Pyramid node's parameter names.
                ("origin", "count", "distance")
            };
            let face_count = r
                .input(n, sides, PinType::Int)?
                .as_i64()
                .and_then(|count| u32::try_from(count).ok())
                .ok_or_else(|| bad(&n.id, format!("{sides} must be a positive integer")))?;
            let origin = r.point(n, base)?;
            let angle = if n.kind == "solid.truncated_pyramid" {
                r.finite_scalar(n, "rotation_deg")?
                    .rem_euclid(360.)
                    .to_radians()
            } else {
                0.
            };
            let (sin, cos) = angle.sin_cos();
            let placement = if angle == 0. {
                translation(origin)?
            } else {
                RigidPlacement::try_from(Plane {
                    origin,
                    x_axis: Vec3::new(cos, sin, 0.),
                    y_axis: Vec3::new(-sin, cos, 0.),
                    normal: Vec3::unit_z(),
                })
                .map_err(BrepV2Error::from)?
            };
            create_pyramid(
                id,
                placement,
                face_count,
                r.dim(n, "radius")?,
                r.dim(n, "height")?,
                r.finite_scalar(n, top_radius)?,
            )?
        }
        "solid.ellipsoid" => create_ellipsoid(
            id,
            translation(r.point(n, "center")?)?,
            r.dim(n, "rx")?,
            r.dim(n, "ry")?,
            r.dim(n, "rz")?,
        )?,
        "solid.paraboloid" => create_paraboloid(
            id,
            translation(r.point(n, "origin")?)?,
            r.dim(n, "radius")?,
            r.dim(n, "height")?,
        )?,
        _ => return Ok(None),
    };
    validate::validate(&body, 1e-9)?;
    Ok(Some(body))
}

pub(super) fn circular_pipe(
    r: &mut Resolution<'_>,
    n: &NodeInstance,
    source: &NodeInstance,
    id: &BodyId,
) -> Result<Option<BrepBodyV2>> {
    let frame = match source.kind.as_str() {
        "curve.circle" => Plane {
            origin: r.point(source, "center")?,
            ..Plane::xy()
        },
        "curve.circle_plane" => *r
            .input(source, "plane", PinType::Plane)?
            .as_plane()
            .ok_or_else(|| bad(&source.id, "Pipe expects a valid circle plane"))?,
        _ => return Ok(None),
    };
    let rail = Curve3D::Circle {
        frame,
        radius: r.dim(source, "radius")?,
    };
    let radius = r.dim(n, "radius")?;
    Ok(Some(create_pipe_along_curve(
        id.clone(),
        &rail,
        radius,
        radius,
        PipeCapV2::Flat,
    )?))
}
