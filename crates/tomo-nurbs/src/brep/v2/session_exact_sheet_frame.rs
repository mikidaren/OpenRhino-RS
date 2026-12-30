//! Re-express an already-certified planar sheet without rounding a master.
//! World-cardinal frames use the original exact translation path. Other
//! frames can differ by an exact signed axis permutation and an exactly
//! reconstructed dyadic translation in the destination basis.
use super::{invalid, Result};
use crate::brep::v2::{projection::Dyadic, BrepBodyV2, Curve3D, RigidPlacement, Surface3D};
use std::borrow::Cow;
use tomo_geom::{Plane, Vec3};
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn axes(p: Plane) -> Result<[(usize, f64); 3]> {
    let mut a = [(0, 0.); 3];
    for (i, x) in [p.x_axis, p.y_axis, p.normal].into_iter().enumerate() {
        let v = xyz(x);
        let j = (0..3)
            .find(|&j| v[j].abs() == 1. && (0..3).all(|k| k == j || v[k] == 0.))
            .ok_or_else(|| invalid("placement rotation is not a signed cardinal permutation"))?;
        a[i] = (j, v[j]);
    }
    if a[0].0 == a[1].0 || a[1].0 == a[2].0 || a[0].0 == a[2].0 {
        return Err(invalid("invalid placement axes"));
    }
    Ok(a)
}
type AxisMap = [(usize, f64); 3];

fn relative_axes(source: Plane, target: Plane) -> Result<AxisMap> {
    let basis = [target.x_axis, target.y_axis, target.normal];
    let mut map = [(0, 0.); 3];
    let mut seen = [false; 3];
    for (i, column) in [source.x_axis, source.y_axis, source.normal]
        .into_iter()
        .enumerate()
    {
        let (j, sign) = basis
            .iter()
            .enumerate()
            .find_map(|(j, &axis)| {
                if axis == column {
                    Some((j, 1.))
                } else if axis * -1. == column {
                    Some((j, -1.))
                } else {
                    None
                }
            })
            .ok_or_else(|| invalid("placements do not share an exact signed axis permutation"))?;
        if seen[j] {
            return Err(invalid("invalid relative placement axes"));
        }
        seen[j] = true;
        map[i] = (j, sign);
    }
    Ok(map)
}

fn relative_offset(source: Plane, target: Plane) -> Result<[Dyadic; 3]> {
    let mut delta = [Dyadic::ZERO; 3];
    for (i, (s, d)) in xyz(source.origin)
        .into_iter()
        .zip(xyz(target.origin))
        .enumerate()
    {
        delta[i] = Dyadic::from_f64(s)?.sub(Dyadic::from_f64(d)?)?;
    }
    if delta.iter().all(|d| d.significand == 0) {
        return Ok(delta);
    }
    let basis = [target.x_axis, target.y_axis, target.normal];
    for (j, axis) in basis.into_iter().enumerate() {
        let axis = xyz(axis);
        let k = axis
            .iter()
            .position(|&x| x != 0.)
            .ok_or_else(|| invalid("invalid relative placement axes"))?;
        if delta[k].significand == 0 {
            continue;
        }
        let Ok(distance) = delta[k].div_exact(Dyadic::from_f64(axis[k])?) else {
            continue;
        };
        let mut matches = true;
        for (a, d) in axis.into_iter().zip(delta) {
            // Verify all components against the encoded destination column.
            // A floating transpose or dot-product test cannot prove equality.
            if !matches!(Dyadic::from_f64(a)?.mul(distance).and_then(|x| x.sub(d)), Ok(x) if x.significand == 0) {
                matches = false;
                break;
            }
        }
        if matches {
            let mut offset = [Dyadic::ZERO; 3];
            offset[j] = distance;
            return Ok(offset);
        }
    }
    // The stored frame columns are not assumed exactly orthonormal over
    // the dyadics. Solve the encoded basis itself (not its transpose).
    type DVec = [Dyadic; 3];
    let dyadic = |v: Vec3| -> Result<DVec> {
        Ok([Dyadic::from_f64(v.x)?, Dyadic::from_f64(v.y)?, Dyadic::from_f64(v.z)?])
    };
    let cross = |a: DVec, b: DVec| -> Result<DVec> {
        Ok([
            a[1].mul(b[2])?.sub(a[2].mul(b[1])?)?,
            a[2].mul(b[0])?.sub(a[0].mul(b[2])?)?,
            a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?,
        ])
    };
    let dot = |a: DVec, b: DVec| -> Result<Dyadic> {
        a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)
    };
    let [a, b, c] = basis.map(dyadic);
    let (a, b, c) = (a?, b?, c?);
    let bc = cross(b, c)?;
    let det = dot(a, bc)?;
    let offset = [
        dot(delta, bc)?.div_exact(det)?,
        dot(delta, cross(c, a)?)?.div_exact(det)?,
        dot(delta, cross(a, b)?)?.div_exact(det)?,
    ];
    for i in 0..3 {
        if dot([a[i], b[i], c[i]], offset)?.sub(delta[i])?.significand != 0 {
            return Err(invalid("placement shift cannot reconstruct the encoded origin"));
        }
    }
    Ok(offset)
}

pub(in crate::brep::v2) fn in_frame<'a>(
    b: &'a BrepBodyV2,
    dest: RigidPlacement,
) -> Result<Cow<'a, BrepBodyV2>> {
    if b.placement == dest {
        return Ok(Cow::Borrowed(b));
    }
    // Bound work before any full body clone (caller only admits bounded single planar faces).
    if b.faces.len() != 1
        || !(3..=256).contains(&b.vertices.len())
        || b.edges.len() != b.vertices.len()
        || b.coedges.len() != b.edges.len()
        || b.loops.len() != 1
        || b.shells.len() != 1
    {
        return Err(invalid("reframing requires a bounded single planar sheet"));
    }
    let source = b.placement.frame();
    let target = dest.frame();
    let cardinal = axes(source).ok().zip(axes(target).ok());
    let relative = if cardinal.is_none() {
        Some((
            relative_axes(source, target)?,
            relative_offset(source, target)?,
        ))
    } else {
        None
    };
    let convert = |v: Vec3, is_point: bool| -> Result<Vec3> {
        if let Some((axes, shift)) = relative {
            let mut out = [0.; 3];
            for ((j, sign), value) in axes.into_iter().zip(xyz(v)) {
                let mut local = Dyadic::from_f64(sign * value)?;
                if is_point {
                    local = local.add(shift[j])?;
                }
                out[j] = local.to_f64()?;
            }
            return Ok(Vec3::new(out[0], out[1], out[2]));
        }
        let (from, to) = cardinal.ok_or_else(|| invalid("missing exact placement change"))?;
        let mut world = [Dyadic::ZERO; 3];
        let mut out = [0.; 3];
        for (j, value) in xyz(v).into_iter().enumerate() {
            let (k, sgn) = from[j];
            world[k] = Dyadic::from_f64(value * sgn)?;
            if is_point {
                world[k] = world[k]
                    .add(Dyadic::from_f64(xyz(source.origin)[k])?)?
                    .sub(Dyadic::from_f64(xyz(target.origin)[k])?)?
            }
        }
        for (j, &(k, sgn)) in to.iter().enumerate() {
            out[j] = world[k].to_f64()? * sgn
        }
        Ok(Vec3::new(out[0], out[1], out[2]))
    };
    let mut out = b.clone();
    out.placement = dest;
    for v in &mut out.vertices {
        v.position = convert(v.position, true)?
    }
    for e in &mut out.edges {
        let Curve3D::Line { start, end } = &mut e.curve else {
            return Err(invalid("reframing requires straight sheet edges"));
        };
        *start = convert(*start, true)?;
        *end = convert(*end, true)?;
    }
    for face in &mut out.faces {
        let Surface3D::Plane { frame } = &mut face.surface else {
            return Err(invalid("reframing requires planar surface"));
        };
        frame.origin = convert(frame.origin, true)?;
        frame.x_axis = convert(frame.x_axis, false)?;
        frame.y_axis = convert(frame.y_axis, false)?;
        frame.normal = convert(frame.normal, false)?;
    }
    Ok(Cow::Owned(out))
}
