//! Re-express an already-certified planar sheet in another exact cardinal
//! body frame. Translation is kept dyadic until source and destination origins
//! cancel, so large survey coordinates never silently erase local offsets.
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
pub(in crate::brep::v2) fn in_frame<'a>(b: &'a BrepBodyV2, dest: RigidPlacement) -> Result<Cow<'a, BrepBodyV2>> {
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
    let from = axes(source)?;
    let to = axes(target)?;
    let convert = |v: Vec3, is_point: bool| -> Result<Vec3> {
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
