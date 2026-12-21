//! Exact world-space transformations for staged batch body targets.
//! Existing local single-command meanings are deliberately unchanged.
use super::{
    session_batch_types::{BatchAlignAnchorV2, BatchTransformV2},
    Result, GEOMETRY_TOLERANCE,
};
use crate::brep::v2::{
    command::KernelTransformAxisV2, projection::Dyadic as D, transform, validate, BrepBodyV2,
    BrepV2Error, Curve3D, Orientation, PCurve2D, ParameterRange, RigidPlacement, ShellKind,
    Surface3D,
};
use std::{collections::BTreeMap, f64::consts::FRAC_PI_2};
use tomo_geom::{Plane, Vec3};

const OP: &str = "batch world body transform";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "batch world body transform",
        reason: reason.into(),
    }
}
fn precision() -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: "exact world affine coefficient is outside the admitted dyadic range".into(),
    }
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn vec(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}
fn finite(v: Vec3) -> bool {
    xyz(v).into_iter().all(f64::is_finite)
}
fn axis_index(a: KernelTransformAxisV2) -> usize {
    match a {
        KernelTransformAxisV2::X => 0,
        KernelTransformAxisV2::Y => 1,
        KernelTransformAxisV2::Z => 2,
    }
}
fn d(v: f64) -> std::result::Result<D, BrepV2Error> {
    D::from_f64(v).map_err(|_| precision())
}
fn exact_diff(a: f64, b: f64) -> Result<f64> {
    Ok(d(a)?
        .sub(d(b)?)
        .and_then(D::to_f64)
        .map_err(|_| precision())?)
}
fn exact_mid(a: f64, b: f64) -> Result<f64> {
    Ok(d(a)?
        .add(d(b)?)
        .and_then(|s| s.mul(D::from_f64(0.5)?))
        .and_then(D::to_f64)
        .map_err(|_| precision())?)
}
fn component(frame: Plane, p: Vec3, k: usize) -> Result<f64> {
    let [x, y, z] = xyz(p);
    let f = |a: f64, b: f64| d(a)?.mul(d(b)?);
    let o = d(xyz(frame.origin)[k])?;
    let a = f(xyz(frame.x_axis)[k], x)?;
    let b = f(xyz(frame.y_axis)[k], y)?;
    let c = f(xyz(frame.normal)[k], z)?;
    Ok(o.add(a)
        .and_then(|v| v.add(b))
        .and_then(|v| v.add(c))
        .and_then(D::to_f64)
        .map_err(|_| precision())?)
}

fn affine_component(origin: f64, pivot: f64, factor: f64) -> Result<f64> {
    if factor == 1. {
        return Ok(origin);
    }
    let p = d(pivot)?;
    Ok(d(origin)?
        .sub(p)
        .and_then(|v| v.mul(D::from_f64(factor)?))
        .and_then(|v| p.add(v))
        .and_then(D::to_f64)
        .map_err(|_| precision())?)
}

fn install_frame(mut body: BrepBodyV2, frame: Plane) -> Result<BrepBodyV2> {
    body.placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
    validate::validate(&body, GEOMETRY_TOLERANCE)?;
    Ok(body)
}

/// For world diagonal F, every placement column must be an eigenvector:
/// all its nonzero world coordinates receive the same factor. Then F R=R D
/// exactly (D diagonal in the local chart), even with a noncardinal pose
/// in an isotropic subspace. Scale local supports about zero and transform
/// the placement origin separately, avoiding a rounded world→local pivot.
fn world_scale(body: &BrepBodyV2, pivot: Vec3, factors: Vec3) -> Result<BrepBodyV2> {
    if !finite(pivot) || !xyz(factors).into_iter().all(|f| f.is_finite() && f > 0.) {
        return Err(invalid("expected finite pivot and strictly positive factors").into());
    }
    let frame = body.placement.frame();
    let f = xyz(factors);
    let mut local = [0.; 3];
    for (i, column) in [frame.x_axis, frame.y_axis, frame.normal]
        .into_iter()
        .enumerate()
    {
        let v = xyz(column);
        let Some(k) = v.iter().position(|x| *x != 0.) else {
            return Err(unsupported("zero placement axis").into());
        };
        if v.iter().enumerate().any(|(j, &x)| x != 0. && f[j] != f[k]) {
            return Err(unsupported("world scaling would shear the authored placement").into());
        }
        local[i] = f[k];
    }
    let o = xyz(frame.origin);
    let p = xyz(pivot);
    let mut origin = [0.; 3];
    for i in 0..3 {
        origin[i] = affine_component(o[i], p[i], f[i])?;
    }
    let after = transform::scale_3d(body, Vec3::zero(), vec(local), GEOMETRY_TOLERANCE)?.body;
    install_frame(
        after,
        Plane {
            origin: vec(origin),
            ..frame
        },
    )
}

/// A world reflection A is orientation reversing; use local reflection J
/// and the proper placement A R J. This identity is exact and does not
/// require the original placement axis to match the world mirror normal.
fn world_mirror(
    body: &BrepBodyV2,
    axis: KernelTransformAxisV2,
    coordinate: f64,
) -> Result<BrepBodyV2> {
    if !coordinate.is_finite() {
        return Err(invalid("nonfinite mirror coordinate").into());
    }
    let k = axis_index(axis);
    let frame = body.placement.frame();
    let mut origin = xyz(frame.origin);
    origin[k] = affine_component(origin[k], coordinate, -1.)?;
    let reflected = |p: Vec3| {
        let mut v = xyz(p);
        v[k] = -v[k];
        vec(v)
    };
    let after =
        transform::mirror_body(body, transform::TransformAxis::X, 0., GEOMETRY_TOLERANCE)?.body;
    install_frame(
        after,
        Plane {
            origin: vec(origin),
            x_axis: -reflected(frame.x_axis),
            y_axis: reflected(frame.y_axis),
            normal: reflected(frame.normal),
        },
    )
}

/// Admission for true vertex extrema, rather than a conservative BVH
/// envelope. Each face is exactly a bounded planar straight-trim region,
/// with line masters, endpoints and lifted directed UV endpoints identical.
fn exact_planar_master(body: &BrepBodyV2) -> Result<()> {
    validate::validate(body, GEOMETRY_TOLERANCE)?;
    let verts = body
        .vertices
        .iter()
        .map(|v| (&v.id, v.position))
        .collect::<BTreeMap<_, _>>();
    let edges = body
        .edges
        .iter()
        .map(|e| (&e.id, e))
        .collect::<BTreeMap<_, _>>();
    let loops = body
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let uses = body
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    for e in &body.edges {
        if e.domain != UNIT
            || !matches!(e.curve,Curve3D::Line{start,end} if verts.get(&e.start)==Some(&start)&&verts.get(&e.end)==Some(&end))
        {
            return Err(unsupported("true extrema require exact straight edge masters").into());
        }
    }
    for f in &body.faces {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported("true extrema of curved body not certified").into());
        };
        if f.outer_loop.is_none() {
            return Err(unsupported("unbounded plane").into());
        }
        for id in f.outer_loop.iter().chain(&f.inner_loops) {
            let l = loops
                .get(id)
                .ok_or_else(|| unsupported("missing owned trim loop"))?;
            for id in &l.coedges {
                let c = uses
                    .get(id)
                    .ok_or_else(|| unsupported("missing owned coedge"))?;
                let e = edges
                    .get(&c.edge)
                    .ok_or_else(|| unsupported("missing owned edge"))?;
                let (a, b) = if c.orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                let PCurve2D::Line { start, end, domain } = c.pcurve else {
                    return Err(unsupported("nonlinear planar trim").into());
                };
                if domain != UNIT {
                    return Err(unsupported("non-unit planar trim domain").into());
                }
                for (uv, v) in [(start, a), (end, b)] {
                    let p = vec([
                        component(frame, Vec3::new(uv[0], uv[1], 0.), 0)?,
                        component(frame, Vec3::new(uv[0], uv[1], 0.), 1)?,
                        component(frame, Vec3::new(uv[0], uv[1], 0.), 2)?,
                    ]);
                    if verts.get(v) != Some(&p) {
                        return Err(unsupported("lifted trim not exactly its edge endpoint").into());
                    }
                }
            }
        }
    }
    Ok(())
}
fn extrema(body: &BrepBodyV2, k: usize) -> Result<(f64, f64)> {
    let f = body.placement.frame();
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in &body.vertices {
        let p = component(f, v.position, k)?;
        lo = lo.min(p);
        hi = hi.max(p);
    }
    if !lo.is_finite() || !hi.is_finite() {
        return Err(unsupported("empty bounded planar region").into());
    }
    Ok((lo, hi))
}
fn align(
    body: &BrepBodyV2,
    a: KernelTransformAxisV2,
    anchor: BatchAlignAnchorV2,
    target: f64,
) -> Result<BrepBodyV2> {
    if !target.is_finite() {
        return Err(invalid("nonfinite alignment target").into());
    }
    exact_planar_master(body)?;
    let k = axis_index(a);
    let (lo, hi) = extrema(body, k)?;
    let reference = match anchor {
        BatchAlignAnchorV2::Min => lo,
        BatchAlignAnchorV2::Max => hi,
        BatchAlignAnchorV2::Center => exact_mid(lo, hi)?,
    };
    let mut delta = [0.; 3];
    delta[k] = exact_diff(target, reference)?;
    let after = transform::move_body(body, vec(delta), GEOMETRY_TOLERANCE)?.body;
    // Re-prove actual final extremum after placement arithmetic.
    let (a, b) = extrema(&after, k)?;
    let actual = match anchor {
        BatchAlignAnchorV2::Min => a,
        BatchAlignAnchorV2::Max => b,
        BatchAlignAnchorV2::Center => exact_mid(a, b)?,
    };
    if actual != target {
        return Err(precision().into());
    }
    Ok(after)
}
fn setpt(body: &BrepBodyV2, axes: [bool; 3], point: Vec3) -> Result<BrepBodyV2> {
    if !axes.into_iter().any(|x| x) || !finite(point) {
        return Err(invalid("SetPt requires selected axes and finite target").into());
    }
    if body.shells.iter().any(|s| s.kind != ShellKind::Open) {
        return Err(unsupported("SetPt cannot collapse a closed solid").into());
    }
    exact_planar_master(body)?;
    let mut delta = [0.; 3];
    let p = xyz(point);
    for k in 0..3 {
        if axes[k] {
            let (lo, hi) = extrema(body, k)?;
            if lo != hi {
                return Err(unsupported("SetPt varying sheet coordinates require a separate nondegenerate surface-edit proof").into());
            }
            delta[k] = exact_diff(p[k], lo)?;
        }
    }
    let after = transform::move_body(body, vec(delta), GEOMETRY_TOLERANCE)?.body;
    for k in 0..3 {
        if axes[k] && extrema(&after, k)? != (p[k], p[k]) {
            return Err(precision().into());
        }
    }
    Ok(after)
}

pub(super) fn transform_batch_body(body: &BrepBodyV2, op: &BatchTransformV2) -> Result<BrepBodyV2> {
    let t = GEOMETRY_TOLERANCE;
    match op {
        BatchTransformV2::Move { world_displacement } => {
            Ok(transform::move_body(body, *world_displacement, t)?.body)
        }
        BatchTransformV2::Rotate {
            world_pivot,
            world_axis,
            quarter_turns,
        } => {
            if !finite(*world_axis)
                || xyz(*world_axis).into_iter().filter(|x| *x != 0.).count() != 1
            {
                return Err(unsupported(
                    "quarter-turn requires a finite nonzero cardinal world axis",
                )
                .into());
            }
            Ok(transform::rotate_body(
                body,
                *world_pivot,
                *world_axis,
                quarter_turns.rem_euclid(4) as f64 * FRAC_PI_2,
                t,
            )?
            .body)
        }
        BatchTransformV2::Scale {
            world_pivot,
            factors,
        } => world_scale(body, *world_pivot, *factors),
        BatchTransformV2::ScaleReference {
            world_pivot,
            axes,
            reference_length,
            target_length,
        } => {
            if !axes.iter().any(|x| *x) {
                return Err(invalid("scale reference requires at least one axis").into());
            }
            let f =
                transform::orient_exact::reference_scale_factor(*reference_length, *target_length)?;
            world_scale(
                body,
                *world_pivot,
                vec(axes.map(|a| if a { f } else { 1. })),
            )
        }
        BatchTransformV2::Mirror {
            world_axis,
            world_coordinate,
        } => world_mirror(body, *world_axis, *world_coordinate),
        BatchTransformV2::Orient2Pt {
            source,
            target,
            normal,
        } => Ok(
            transform::orient_exact::orient_2pt_cardinal(body, *source, *target, *normal, t)?.body,
        ),
        BatchTransformV2::Orient3Pt { source, target } => {
            Ok(transform::orient_exact::orient_3pt_cardinal(body, *source, *target, t)?.body)
        }
        BatchTransformV2::Align {
            world_axis,
            anchor,
            world_coordinate,
        } => align(body, *world_axis, *anchor, *world_coordinate),
        BatchTransformV2::SetPt { axes, world_point } => setpt(body, *axes, *world_point),
    }
}

#[cfg(test)]
#[path = "session_batch_body_tests.rs"]
mod tests;
