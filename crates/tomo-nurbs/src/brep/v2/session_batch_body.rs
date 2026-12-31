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
use std::{collections::BTreeMap, f64::consts::{FRAC_PI_2, TAU}};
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

pub(super) fn install_frame(mut body: BrepBodyV2, frame: Plane) -> Result<BrepBodyV2> {
    body.placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
    validate::validate(&body, GEOMETRY_TOLERANCE)?;
    Ok(body)
}

/// For world diagonal F, every placement column must be an eigenvector:
/// all its nonzero world coordinates receive the same factor. Then F R=R D
/// exactly (D diagonal in the local chart), even with a noncardinal pose
/// in an isotropic subspace. Scale local supports about zero and transform
/// the placement origin separately, avoiding a rounded world→local pivot.
fn mat3_mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())
    })
}
fn mat3_mul_v(m: [[f64; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}
fn frame_cols(f: Plane) -> [[f64; 3]; 3] {
    [
        [f.x_axis.x, f.y_axis.x, f.normal.x],
        [f.x_axis.y, f.y_axis.y, f.normal.y],
        [f.x_axis.z, f.y_axis.z, f.normal.z],
    ]
}
fn frame_cols_t(f: Plane) -> [[f64; 3]; 3] {
    [
        [f.x_axis.x, f.x_axis.y, f.x_axis.z],
        [f.y_axis.x, f.y_axis.y, f.y_axis.z],
        [f.normal.x, f.normal.y, f.normal.z],
    ]
}
fn general_world_scale(body: &BrepBodyV2, pivot: Vec3, world_m: [[f64; 3]; 3]) -> Result<BrepBodyV2> {
    if !finite(pivot) || !world_m.iter().flatten().all(|x| x.is_finite()) {
        return Err(invalid("expected finite pivot and scale matrix").into());
    }
    let frame = body.placement.frame();
    let local_m = mat3_mul(frame_cols_t(frame), mat3_mul(world_m, frame_cols(frame)));
    let origin = pivot + mat3_mul_v(world_m, frame.origin - pivot);
    let after = transform::affine_scale_body(body, Vec3::zero(), local_m, GEOMETRY_TOLERANCE)?.body;
    install_frame(after, Plane { origin, ..frame })
}
fn world_scale(body: &BrepBodyV2, pivot: Vec3, factors: Vec3) -> Result<BrepBodyV2> {
    if !finite(pivot) || !xyz(factors).into_iter().all(|f| f.is_finite() && f > 0.) {
        return Err(invalid("expected finite pivot and strictly positive factors").into());
    }
    let frame = body.placement.frame();
    let f = xyz(factors);
    let mut local = [0.; 3];
    let mut exact_ok = true;
    for (i, column) in [frame.x_axis, frame.y_axis, frame.normal]
        .into_iter()
        .enumerate()
    {
        let v = xyz(column);
        let Some(k) = v.iter().position(|x| *x != 0.) else {
            return Err(unsupported("zero placement axis").into());
        };
        if v.iter().enumerate().any(|(j, &x)| x != 0. && f[j] != f[k]) {
            exact_ok = false;
            break;
        }
        local[i] = f[k];
    }
    if exact_ok {
        let o = xyz(frame.origin);
        let p = xyz(pivot);
        let mut origin = [0.; 3];
        let mut origin_ok = true;
        for i in 0..3 {
            match affine_component(o[i], p[i], f[i]) {
                Ok(v) => origin[i] = v,
                Err(_) => {
                    origin_ok = false;
                    break;
                }
            }
        }
        if origin_ok {
            if let Ok(scaled) = transform::scale_3d(body, Vec3::zero(), vec(local), GEOMETRY_TOLERANCE) {
                return install_frame(
                    scaled.body,
                    Plane {
                        origin: vec(origin),
                        ..frame
                    },
                );
            }
        }
    }
    general_world_scale(
        body,
        pivot,
        [[f[0], 0., 0.], [0., f[1], 0.], [0., 0., f[2]]],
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
#[path = "session_batch_align.rs"]
mod align_kernel;
use align_kernel::align;
#[path = "session_align_direction.rs"]
pub(super) mod align_direction;
#[path = "session_setpt_planar.rs"]
mod setpt_planar;

fn setpt_translate_constant(body: &BrepBodyV2, axes: [bool; 3], point: Vec3) -> Result<BrepBodyV2> {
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

fn setpt(body: &BrepBodyV2, axes: [bool; 3], point: Vec3, frame: Plane) -> Result<BrepBodyV2> {
    let projection = super::session_batch_curve::SetPtProjection::new(axes, point, frame)?;
    if let Some(world_axes) = projection.world_axes() {
        // Preserve existing accepted constant-coordinate translations and their
        // exact body placement representation.
        if let Ok(translated) = setpt_translate_constant(body, world_axes, point) {
            return Ok(translated);
        }
    }
    setpt_planar::project(body, projection)
}

pub(super) fn checked_move_coord(a: f64, b: f64) -> Option<f64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    if b == 0. {
        return Some(a);
    }
    if a == 0. {
        return Some(b);
    }
    let sum = a + b;
    if !sum.is_finite() {
        return None;
    }
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let err = (small - (sum - large)).abs();
    // Reject vanishing shifts (e.g. 1.0 + 2^-54 == 1.0) and catastrophic absorption
    // (e.g. 1.0 + 2^55 where rounding residual > GEOMETRY_TOLERANCE = 1e-9).
    // Allow normal IEEE-754 0.5-ULP rounding (~1e-16) on real world coordinates.
    if sum == a || err > GEOMETRY_TOLERANCE {
        return None;
    }
    Some(sum)
}

pub(super) fn checked_move_vec3(origin: Vec3, delta: Vec3) -> Option<Vec3> {
    // A picked world direction can have a sub-ULP residual on an otherwise
    // stationary axis. Admit this only within the existing model tolerance,
    // and only if the *complete* displacement actually moves the point.
    let coordinate = |a: f64, b: f64| {
        checked_move_coord(a, b).or_else(|| {
            (a.is_finite() && b.is_finite() && b.abs() <= GEOMETRY_TOLERANCE && a + b == a)
                .then_some(a)
        })
    };
    let moved = Vec3::new(
        coordinate(origin.x, delta.x)?,
        coordinate(origin.y, delta.y)?,
        coordinate(origin.z, delta.z)?,
    );
    (moved != origin || delta == Vec3::zero()).then_some(moved)
}

impl BrepBodyV2 {
    /// World placement used by the interactive Move, without editing a document.
    pub fn moved_in_world(&self, world_displacement: Vec3) -> Result<Self> {
        transform_batch_body(self, &BatchTransformV2::Move { world_displacement })
    }

    /// Apply the interactive Mirror's exact world-plane operation without a document edit.
    pub fn mirrored_in_world(&self, world_origin: Vec3, world_normal: Vec3) -> Result<Self> {
        transform_batch_body(self, &BatchTransformV2::MirrorPlane { world_origin, world_normal })
    }
}

pub(super) fn transform_batch_body(body: &BrepBodyV2, op: &BatchTransformV2) -> Result<BrepBodyV2> {
    let t = GEOMETRY_TOLERANCE;
    match op {
        BatchTransformV2::Move { world_displacement } => {
            match transform::move_body(body, *world_displacement, t) {
                Ok(out) => Ok(out.body),
                Err(err @ BrepV2Error::UnsupportedDegeneracy { operation: "move", .. }) => {
                    validate::validate(body, t)?;
                    let frame = body.placement.frame();
                    let origin =
                        checked_move_vec3(frame.origin, *world_displacement).ok_or(err)?;
                    install_frame(body.clone(), Plane { origin, ..frame })
                }
                Err(err) => Err(err.into()),
            }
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
        BatchTransformV2::RotateAngle {
            world_pivot,
            world_axis,
            radians,
        } => {
            if !finite(*world_pivot) || !finite(*world_axis) || !radians.is_finite() {
                return Err(invalid("expected finite pivot, axis and angle").into());
            }
            if world_axis.length() <= 1e-12 {
                return Err(invalid("zero rotation axis").into());
            }
            let mut r = *radians % TAU;
            if r > std::f64::consts::PI {
                r -= TAU;
            } else if r < -std::f64::consts::PI {
                r += TAU;
            }
            Ok(transform::rotate_body(body, *world_pivot, *world_axis, r, t)?.body)
        }
        BatchTransformV2::Scale {
            world_pivot,
            factors,
        } => world_scale(body, *world_pivot, *factors),
        BatchTransformV2::ScaleAxis {
            world_pivot,
            world_axis,
            factor,
        } => {
            if !finite(*world_pivot) || !finite(*world_axis) || !factor.is_finite() || *factor <= 0. {
                return Err(invalid("expected finite pivot, axis and positive factor").into());
            }
            let len = world_axis.length();
            if !len.is_finite() || len <= 1e-12 {
                return Err(invalid("zero scale axis").into());
            }
            let u = xyz(*world_axis * (1.0 / len));
            let s = *factor - 1.0;
            let m: [[f64; 3]; 3] = std::array::from_fn(|i| {
                std::array::from_fn(|j| (if i == j { 1.0 } else { 0.0 }) + s * u[i] * u[j])
            });
            general_world_scale(body, *world_pivot, m)
        }
        BatchTransformV2::ScalePlane {
            world_pivot,
            world_normal,
            factor,
        } => {
            if !finite(*world_pivot) || !finite(*world_normal) || !factor.is_finite() || *factor <= 0. {
                return Err(invalid("expected finite pivot, normal and positive factor").into());
            }
            let len = world_normal.length();
            if !len.is_finite() || len <= 1e-12 {
                return Err(invalid("zero scale plane normal").into());
            }
            let n = xyz(*world_normal * (1.0 / len));
            let s = 1.0 - *factor;
            let m: [[f64; 3]; 3] = std::array::from_fn(|i| {
                std::array::from_fn(|j| (if i == j { *factor } else { 0.0 }) + s * n[i] * n[j])
            });
            general_world_scale(body, *world_pivot, m)
        }
        BatchTransformV2::ScaleReference {
            world_pivot,
            axes,
            reference_length,
            target_length,
        } => {
            if !axes.iter().any(|x| *x) {
                return Err(invalid("scale reference requires at least one axis").into());
            }
            if !reference_length.is_finite()
                || !target_length.is_finite()
                || *reference_length <= 0.
                || *target_length <= 0.
            {
                return Err(invalid("scale reference lengths must be positive finite").into());
            }
            let f = *target_length / *reference_length;
            if !f.is_finite() || f <= 0. {
                return Err(invalid("invalid scale reference ratio").into());
            }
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
        BatchTransformV2::MirrorPlane {
            world_origin,
            world_normal,
        } => {
            if !finite(*world_origin) || !finite(*world_normal) {
                return Err(invalid("expected finite mirror origin and normal").into());
            }
            let len = world_normal.length();
            if !len.is_finite() || len <= 1e-12 {
                return Err(invalid("zero mirror plane normal").into());
            }
            let n = *world_normal * (1.0 / len);
            let reflect_v = |v: Vec3| v - n * (2.0 * v.dot(n));
            let frame = body.placement.frame();
            let origin = *world_origin + reflect_v(frame.origin - *world_origin);
            let x_axis = (-reflect_v(frame.x_axis)).normalize();
            let y_raw = reflect_v(frame.y_axis);
            let y_axis = (y_raw - x_axis * y_raw.dot(x_axis)).normalize();
            let normal = x_axis.cross(y_axis).normalize();
            let after =
                transform::mirror_body(body, transform::TransformAxis::X, 0., t)?.body;
            install_frame(
                after,
                Plane {
                    origin,
                    x_axis,
                    y_axis,
                    normal,
                },
            )
        }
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
        BatchTransformV2::AlignAlong {world_direction,world_reference,anchor} => align_direction::Direction::new(*world_direction,*world_reference)?.body(body,*anchor),
        BatchTransformV2::SetPt { axes, world_point } => setpt(body, *axes, *world_point, Plane::xy()),
        BatchTransformV2::SetPtInFrame { axes, world_point, frame } =>
            setpt(body, *axes, *world_point, *frame),
    }
}

#[cfg(test)]
#[path = "session_batch_body_tests.rs"]
mod tests;
