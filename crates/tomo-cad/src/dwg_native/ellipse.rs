//! Open Design Specification for .dwg files §20, ELLIPSE (type 35).
//! The record contains WCS vectors, *not* OCS coordinates or DXF text.
//! Only ordinary plain model-space records reach this module.
use super::{norm2, Bad, Bits, Curve3D, DwgUnits, Plane, Uns, Vec3, R};
use std::f64::consts::TAU;

#[derive(Debug, PartialEq)]
pub struct DwgEllipse {
    pub center: [f64; 3],
    pub major_axis: [f64; 3],
    pub extrusion: [f64; 3],
    pub minor_major_ratio: f64,
    pub start_param: f64,
    pub end_param: f64,
}

pub(super) fn read(r: &mut Bits<'_>) -> R<DwgEllipse> {
    let mut vector = || -> R<[f64; 3]> { Ok([r.bd()?, r.bd()?, r.bd()?]) };
    let center = vector()?;
    let major_axis = vector()?;
    let extrusion = vector()?;
    Ok(DwgEllipse {
        center,
        major_axis,
        extrusion,
        minor_major_ratio: r.bd()?,
        start_param: r.bd()?,
        end_param: r.bd()?,
    })
}

fn length(p: Vec3) -> f64 {
    norm2(norm2(p.x, p.y), p.z)
}

fn direction(v: Vec3) -> R<Vec3> {
    // Normalization is independent of drawing units. Rescale first so a
    // large finite normal or a tiny major vector does not overflow/underflow.
    let m = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if m == 0.0 {
        return Err(Bad("zero ELLIPSE major axis or extrusion"));
    }
    let scaled = Vec3::new(v.x / m, v.y / m, v.z / m);
    let unit = scaled * (1.0 / length(scaled));
    if [(v.x, unit.x), (v.y, unit.y), (v.z, unit.z)]
        .iter()
        .any(|&(raw, n)| raw != 0.0 && n == 0.0)
    {
        return Err(Uns("ELLIPSE direction not representable"));
    }
    Ok(unit)
}

pub(super) fn exact(e: &DwgEllipse, units: DwgUnits) -> R<Curve3D> {
    let origin = units.point(e.center)?;
    let major = units.point(e.major_axis)?;
    let x_axis = direction(major)?;
    let n = e.extrusion;
    let normal = direction(Vec3::new(n[0], n[1], n[2]))?;
    if x_axis.dot(normal).abs() > 32.0 * f64::EPSILON {
        return Err(Bad("ELLIPSE major axis is not in its plane"));
    }
    let y_axis = direction(normal.cross(x_axis))?;
    if e.minor_major_ratio <= 0.0 || e.minor_major_ratio > 1.0 {
        return Err(Bad("ELLIPSE radius ratio outside (0,1]"));
    }
    let radius_x = length(major);
    let radius_y = radius_x * e.minor_major_ratio;
    if !radius_x.is_finite() || radius_y == 0.0 {
        return Err(Uns("ELLIPSE radii not representable"));
    }
    // Check extent per *world* dimension; a vertical ellipse has a
    // legitimately constant X or Y. Never treat a collapsed outline as valid.
    for (c, x, y) in [
        (origin.x, x_axis.x, y_axis.x),
        (origin.y, x_axis.y, y_axis.y),
        (origin.z, x_axis.z, y_axis.z),
    ] {
        let extent = norm2(radius_x * x, radius_y * y);
        if (x != 0. || y != 0.)
            && (!(c - extent).is_finite()
                || !(c + extent).is_finite()
                || c - extent >= c
                || c + extent <= c)
        {
            return Err(Uns("ELLIPSE extrema collapse or overflow"));
        }
    }
    // Combined axis-aligned extents alone can hide a tiny minor axis when a
    // long diagonal major axis dominates all the same coordinates.
    for (axis, radius) in [(x_axis, radius_x), (y_axis, radius_y)] {
        let delta = axis * radius;
        if origin + delta == origin || origin - delta == origin {
            return Err(Uns(
                "ELLIPSE axis endpoints collapse at drawing coordinates",
            ));
        }
    }
    if !(0.0..=TAU).contains(&e.start_param) || !(0.0..=TAU).contains(&e.end_param) {
        return Err(Uns("ELLIPSE parameters outside canonical turn"));
    }
    if e.start_param == e.end_param || (e.start_param == TAU && e.end_param == 0.0) {
        return Err(Bad("coincident ELLIPSE parameters"));
    }
    // This public API returns curves without a separate domain. Publishing
    // Curve3D::Ellipse for a trim would turn an arc into a closed outline.
    if e.start_param != 0.0 || e.end_param != TAU {
        return Err(Uns("trimmed native ELLIPSE not admitted as a full ellipse"));
    }
    Ok(Curve3D::Ellipse {
        frame: Plane {
            origin,
            x_axis,
            y_axis,
            normal,
        },
        radius_x,
        radius_y,
    })
}
