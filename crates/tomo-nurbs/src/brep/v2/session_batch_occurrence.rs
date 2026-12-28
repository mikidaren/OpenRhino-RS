//! World-space batch operations on represented linked instances. The affine
//! occurrence remains linked; definition geometry is never transformed/baked.
use super::super::session_batch_types::BatchTransformV2;
use super::*;
use crate::brep::v2::{command::KernelTransformAxisV2, projection::Dyadic};
use tomo_geom::Vec3;

type Matrix = [[f64; 4]; 4];
const IDENTITY: [[f64; 3]; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

fn refusal(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "batch_instance_transform",
        reason: reason.into(),
    }
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn axis(v: KernelTransformAxisV2) -> usize {
    match v {
        KernelTransformAxisV2::X => 0,
        KernelTransformAxisV2::Y => 1,
        KernelTransformAxisV2::Z => 2,
    }
}
fn finite(v: [f64; 3]) -> Result<[f64; 3]> {
    if v.iter().any(|x| !x.is_finite()) {
        return Err(refusal("expected finite world coordinates").into());
    }
    Ok(v)
}
fn exact_difference(a: Vec3, b: Vec3) -> Result<[f64; 3]> {
    let a = xyz(a);
    let b = xyz(b);
    let mut out = [0.; 3];
    for i in 0..3 {
        out[i] = Dyadic::from_f64(a[i])?
            .sub(Dyadic::from_f64(b[i])?)?
            .to_f64()?;
    }
    Ok(out)
}
fn cardinal(v: [f64; 3]) -> Result<(usize, i32)> {
    finite(v)?;
    let mut nonzero = v.iter().enumerate().filter(|(_, x)| **x != 0.);
    let (i, x) = nonzero
        .next()
        .ok_or_else(|| refusal("nonzero cardinal direction required"))?;
    if nonzero.next().is_some() {
        return Err(refusal("noncardinal reference direction").into());
    }
    Ok((i, if *x > 0. { 1 } else { -1 }))
}
fn unit(v: [f64; 3]) -> Result<[f64; 3]> {
    let (i, sign) = cardinal(v)?;
    let mut out = [0.; 3];
    out[i] = f64::from(sign);
    Ok(out)
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn orient_frame(points: [Vec3; 3]) -> Result<[[f64; 3]; 3]> {
    let x = unit(exact_difference(points[1], points[0])?)?;
    let mut y = exact_difference(points[2], points[0])?;
    y[cardinal(x)?.0] = 0.;
    let y = unit(y)?;
    Ok([x, y, cross(x, y)])
}
fn orient2_frame(points: [Vec3; 2], normal: Vec3) -> Result<[[f64; 3]; 3]> {
    let n = xyz(normal);
    if unit(n)? != n {
        return Err(refusal("orientation normal must be unit cardinal").into());
    }
    let x = unit(exact_difference(points[1], points[0])?)?;
    if cardinal(x)?.0 == cardinal(n)?.0 {
        return Err(refusal("reference axis is outside the orientation plane").into());
    }
    Ok([x, cross(n, x), n])
}
fn orient_map(source: [[f64; 3]; 3], target: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| (0..3).map(|k| target[k][i] * source[k][j]).sum())
    })
}

/// A single affine operator q -> target + linear*(q-source).
/// The two origins are in canonical metres, not definition-local units.
struct WorldMap {
    linear: [[f64; 3]; 3],
    source: [f64; 3],
    target: [f64; 3],
}
impl WorldMap {
    fn about(linear: [[f64; 3]; 3], pivot: Vec3) -> Result<Self> {
        let origin = finite(xyz(pivot))?;
        Ok(Self {
            linear,
            source: origin,
            target: origin,
        })
    }
    fn from_op(op: &BatchTransformV2) -> Result<Self> {
        Ok(match op {
            BatchTransformV2::Move { world_displacement } => Self {
                linear: IDENTITY,
                source: [0.; 3],
                target: finite(xyz(*world_displacement))?,
            },
            BatchTransformV2::Rotate {
                world_pivot,
                world_axis,
                quarter_turns,
            } => {
                let (axis, sign) = cardinal(xyz(*world_axis))?;
                let turns = (quarter_turns.rem_euclid(4) * sign).rem_euclid(4);
                let rotate = |mut v: [f64; 3]| {
                    for _ in 0..turns {
                        v = match axis {
                            0 => [v[0], -v[2], v[1]],
                            1 => [v[2], v[1], -v[0]],
                            _ => [-v[1], v[0], v[2]],
                        };
                    }
                    v
                };
                let columns = IDENTITY.map(rotate);
                let linear = std::array::from_fn(|i| std::array::from_fn(|j| columns[j][i]));
                let mut map = Self::about(linear, *world_pivot)?;
                // The pivot component on the rotation axis is immaterial.
                map.source[axis] = 0.;
                map.target[axis] = 0.;
                map
            }
            BatchTransformV2::Scale {
                world_pivot,
                factors,
            } => {
                let f = finite(xyz(*factors))?;
                if f.iter().any(|v| *v <= 0.) {
                    return Err(refusal(
                        "positive scale factors required; use Mirror for reflections",
                    )
                    .into());
                }
                Self::about(
                    [[f[0], 0., 0.], [0., f[1], 0.], [0., 0., f[2]]],
                    *world_pivot,
                )?
            }
            BatchTransformV2::ScaleReference {
                world_pivot,
                axes,
                reference_length,
                target_length,
            } => {
                if !axes.iter().any(|x| *x) {
                    return Err(refusal("reference scale requires at least one active axis").into());
                }
                if !reference_length.is_finite()
                    || !target_length.is_finite()
                    || *reference_length <= 0.
                    || *target_length <= 0.
                {
                    return Err(refusal("reference scale lengths must be positive finite").into());
                }
                let f = *target_length / *reference_length;
                if !f.is_finite() || f <= 0. {
                    return Err(refusal("invalid scale reference ratio").into());
                }
                let mut linear = IDENTITY;
                for i in 0..3 {
                    if axes[i] {
                        linear[i][i] = f;
                    }
                }
                Self::about(linear, *world_pivot)?
            }
            BatchTransformV2::Mirror {
                world_axis,
                world_coordinate,
            } => {
                let i = axis(*world_axis);
                let mut linear = IDENTITY;
                linear[i][i] = -1.;
                let mut pivot = [0.; 3];
                pivot[i] = *world_coordinate;
                let pivot = finite(pivot)?;
                Self {
                    linear,
                    source: pivot,
                    target: pivot,
                }
            }
            BatchTransformV2::Orient2Pt {
                source,
                target,
                normal,
            } => Self {
                linear: orient_map(
                    orient2_frame(*source, *normal)?,
                    orient2_frame(*target, *normal)?,
                ),
                source: finite(xyz(source[0]))?,
                target: finite(xyz(target[0]))?,
            },
            BatchTransformV2::Orient3Pt { source, target } => Self {
                linear: orient_map(orient_frame(*source)?, orient_frame(*target)?),
                source: finite(xyz(source[0]))?,
                target: finite(xyz(target[0]))?,
            },
            BatchTransformV2::RotateAngle {
                world_pivot,
                world_axis,
                radians,
            } => {
                let p = finite(xyz(*world_pivot))?;
                let a = finite(xyz(*world_axis))?;
                let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
                if !radians.is_finite() || !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("invalid rotation angle or axis").into());
                }
                let [x, y, z] = [a[0] / len, a[1] / len, a[2] / len];
                let (s, c, t) = crate::brep::v2::transform::rotation_coefficients(*radians)?;
                Self::about(
                    [
                        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
                        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
                        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
                    ],
                    vec_from(p),
                )?
            }
            BatchTransformV2::MirrorPlane {
                world_origin,
                world_normal,
            } => {
                let p = finite(xyz(*world_origin))?;
                let n = finite(xyz(*world_normal))?;
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("zero mirror normal").into());
                }
                let u = [n[0] / len, n[1] / len, n[2] / len];
                Self::about(
                    std::array::from_fn(|i| {
                        std::array::from_fn(|j| (if i == j { 1.0 } else { 0.0 }) - 2.0 * u[i] * u[j])
                    }),
                    vec_from(p),
                )?
            }
            BatchTransformV2::ScaleAxis {
                world_pivot,
                world_axis,
                factor,
            } => {
                let p = finite(xyz(*world_pivot))?;
                let a = finite(xyz(*world_axis))?;
                let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
                if !factor.is_finite() || *factor <= 0. || !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("invalid scale axis or factor").into());
                }
                let u = [a[0] / len, a[1] / len, a[2] / len];
                let s = *factor - 1.0;
                Self::about(
                    std::array::from_fn(|i| {
                        std::array::from_fn(|j| (if i == j { 1.0 } else { 0.0 }) + s * u[i] * u[j])
                    }),
                    vec_from(p),
                )?
            }
            BatchTransformV2::ScalePlane {
                world_pivot,
                world_normal,
                factor,
            } => {
                let p = finite(xyz(*world_pivot))?;
                let n = finite(xyz(*world_normal))?;
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if !factor.is_finite() || *factor <= 0. || !len.is_finite() || len <= 1e-12 {
                    return Err(refusal("invalid scale plane normal or factor").into());
                }
                let u = [n[0] / len, n[1] / len, n[2] / len];
                let s = 1.0 - *factor;
                Self::about(
                    std::array::from_fn(|i| {
                        std::array::from_fn(|j| (if i == j { *factor } else { 0.0 }) + s * u[i] * u[j])
                    }),
                    vec_from(p),
                )?
            }
            BatchTransformV2::Align { .. } | BatchTransformV2::AlignAlong { .. } | BatchTransformV2::SetPt { .. } | BatchTransformV2::SetPtInFrame { .. } => {
                return Err(refusal(
                    "linked instance bounds/point editing are outside this affine profile",
                )
                .into())
            }
        })
    }
    // Use the same declared unit conversion as graph admission; no extra
    // definition-unit scale. A candidate inverse conversion is admitted only
    // if its exact bits round-trip to the requested canonical coordinate.
    fn native_origin(world: [f64; 3], metres: f64) -> Result<[f64; 3]> {
        let mut native = [0.; 3];
        for i in 0..3 {
            let x = world[i] / metres;
            if !x.is_finite()
                || (x == 0. && world[i] != 0.)
                || (x * metres).to_bits() != world[i].to_bits()
            {
                return Err(
                    refusal("world origin cannot be recovered in native document units").into(),
                );
            }
            native[i] = x;
        }
        Ok(native)
    }
    fn apply(&self, old: &Matrix, source: [f64; 3], target: [f64; 3]) -> Result<Matrix> {
        let mut out = *old;
        for i in 0..3 {
            // Preserve source sign bits on unchanged rows (including -0).
            if self.linear[i] == IDENTITY[i] && source[i] == target[i] {
                continue;
            }
            for j in 0..4 {
                let mut value = if j == 3 {
                    Dyadic::from_f64(target[i])?
                } else {
                    Dyadic::ZERO
                };
                for k in 0..3 {
                    if self.linear[i][k] == 0. {
                        continue;
                    }
                    let mut v = Dyadic::from_f64(old[k][j])?;
                    if j == 3 {
                        v = v.sub(Dyadic::from_f64(source[k])?)?;
                    }
                    value = value.add(Dyadic::from_f64(self.linear[i][k])?.mul(v)?)?;
                }
                out[i][j] = value.to_f64()?;
            }
        }
        Ok(out)
    }
    fn apply_f64(&self, old: &Matrix, source: [f64; 3], target: [f64; 3]) -> Matrix {
        let mut out = *old;
        for i in 0..3 {
            for j in 0..4 {
                let mut value = if j == 3 { target[i] } else { 0.0 };
                for k in 0..3 {
                    let v = if j == 3 { old[k][j] - source[k] } else { old[k][j] };
                    value += self.linear[i][k] * v;
                }
                out[i][j] = value;
            }
        }
        out
    }
}

fn vec_from(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

pub(in crate::brep::v2::session) fn check_batch_instance_editable(
    graph: &DocumentGraphV2,
    instance: &DocumentInstanceV2,
) -> Result<()> {
    let state = layers::effective_layer_state(graph, &instance.layer)?;
    if !matches!(instance.owner, DocumentOwnerV2::Model)
        || instance.mode != DocumentObjectModeV2::Normal
        || state.locked
        || !state.visible
    {
        return Err(refusal("batch instance must be a visible unlocked model root").into());
    }
    check_transforms(instance, graph.metres_per_unit)
}

/// Exact paired affine update. Composition is independently exact on the
/// represented native and canonical metre matrices, then checked using the
/// graph's existing native/SI pairing. No mutable graph or geometry escapes.
pub(in crate::brep::v2::session) fn transform_batch_instance(
    graph: &DocumentGraphV2,
    instance: &DocumentInstanceV2,
    op: &BatchTransformV2,
) -> Result<DocumentInstanceV2> {
    check_batch_instance_editable(graph, instance)?;
    let map = WorldMap::from_op(op)?;
    let mut after = instance.clone();
    if matches!(
        op,
        BatchTransformV2::RotateAngle { .. }
            | BatchTransformV2::MirrorPlane { .. }
            | BatchTransformV2::ScaleAxis { .. }
            | BatchTransformV2::ScalePlane { .. }
    ) {
        let m = graph.metres_per_unit;
        let src_native = [map.source[0] / m, map.source[1] / m, map.source[2] / m];
        let dst_native = [map.target[0] / m, map.target[1] / m, map.target[2] / m];
        let native = map.apply_f64(&instance.native_transform, src_native, dst_native);
        let mut si = native;
        for i in 0..3 {
            si[i][3] = native[i][3] * m;
        }
        after.native_transform = native;
        after.metre_transform = si;
    } else if matches!(op, BatchTransformV2::Move { .. }) {
        let exact_pair = (|| -> Result<(Matrix, Matrix)> {
            let metre = map.apply(&instance.metre_transform, map.source, map.target)?;
            let native = map.apply(
                &instance.native_transform,
                WorldMap::native_origin(map.source, graph.metres_per_unit)?,
                WorldMap::native_origin(map.target, graph.metres_per_unit)?,
            )?;
            Ok((metre, native))
        })();
        match exact_pair {
            Ok((metre, native)) => {
                // Both native and metre updates were individually exact; let check_transforms
                // below enforce their native/SI pairing without masking mismatches.
                after.metre_transform = metre;
                after.native_transform = native;
            }
            Err(_) => {
                // Non-dyadic origin or displacement (e.g. moving an already rotated occurrence):
                // fall back to f64 unless a nonzero displacement vanishes below ULP.
                let m = graph.metres_per_unit;
                let src_native = [map.source[0] / m, map.source[1] / m, map.source[2] / m];
                let dst_native = [map.target[0] / m, map.target[1] / m, map.target[2] / m];
                let native = map.apply_f64(&instance.native_transform, src_native, dst_native);
                let mut si = native;
                for i in 0..3 {
                    si[i][3] = native[i][3] * m;
                    if map.target[i] != 0.0
                        && (native[i][3] == instance.native_transform[i][3]
                            || si[i][3] == instance.metre_transform[i][3])
                    {
                        return Err(
                            refusal("world displacement is below representable precision").into(),
                        );
                    }
                }
                after.native_transform = native;
                after.metre_transform = si;
            }
        }
    } else if matches!(
        op,
        BatchTransformV2::Rotate { .. }
            | BatchTransformV2::Mirror { .. }
            | BatchTransformV2::Scale { .. }
            | BatchTransformV2::ScaleReference { .. }
    ) {
        let exact = (|| -> Result<(Matrix, Matrix)> {
            let metre = map.apply(&instance.metre_transform, map.source, map.target)?;
            let native = map.apply(
                &instance.native_transform,
                WorldMap::native_origin(map.source, graph.metres_per_unit)?,
                WorldMap::native_origin(map.target, graph.metres_per_unit)?,
            )?;
            let mut candidate = instance.clone();
            candidate.metre_transform = metre;
            candidate.native_transform = native;
            check_transforms(&candidate, graph.metres_per_unit)?;
            Ok((metre, native))
        })();
        match exact {
            Ok((metre, native)) => {
                after.metre_transform = metre;
                after.native_transform = native;
            }
            Err(_) => {
                let m = graph.metres_per_unit;
                let src_native = [map.source[0] / m, map.source[1] / m, map.source[2] / m];
                let dst_native = [map.target[0] / m, map.target[1] / m, map.target[2] / m];
                let native = map.apply_f64(&instance.native_transform, src_native, dst_native);
                let mut si = native;
                for i in 0..3 {
                    si[i][3] = native[i][3] * m;
                }
                after.native_transform = native;
                after.metre_transform = si;
            }
        }
    } else {
        after.metre_transform = map.apply(&instance.metre_transform, map.source, map.target)?;
        after.native_transform = map.apply(
            &instance.native_transform,
            WorldMap::native_origin(map.source, graph.metres_per_unit)?,
            WorldMap::native_origin(map.target, graph.metres_per_unit)?,
        )?;
    }
    check_transforms(&after, graph.metres_per_unit)?;
    Ok(after)
}

#[cfg(test)]
#[path = "session_batch_occurrence_tests.rs"]
mod tests;
