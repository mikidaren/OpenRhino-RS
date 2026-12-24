//! Certified station transforms for mixed explicit-destination arrays.
//! Stations exclude the source and do not reserve entity or document IDs.
use super::*;
use super::super::projection::Dyadic;
use super::session_batch_types::{BatchArrayPatternV2, BatchTransformV2, MAX_BATCH_OUTPUTS};

fn refuse(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "batch array",
        reason: reason.into(),
    }.into()
}

fn xyz(v: Vec3) -> [f64; 3] { [v.x, v.y, v.z] }
fn finite(v: Vec3) -> bool { xyz(v).into_iter().all(f64::is_finite) }

fn displacement(steps: [Vec3; 3], times: [u32; 3]) -> Result<Vec3> {
    let mut result = [0.; 3];
    for (axis, value) in result.iter_mut().enumerate() {
        let mut sum = Dyadic::ZERO;
        for (v, n) in steps.iter().zip(times) {
            sum = sum.add(Dyadic::from_f64(xyz(*v)[axis])?
                .mul(Dyadic::from_f64(n as f64)?)?)?;
        }
        *value = sum.to_f64()?;
    }
    Ok(Vec3::new(result[0], result[1], result[2]))
}

fn exact_dot(a: Vec3, b: Vec3) -> Result<Dyadic> {
    let mut sum = Dyadic::ZERO;
    for (x,y) in xyz(a).into_iter().zip(xyz(b)) {
        sum = sum.add(Dyadic::from_f64(x)?.mul(Dyadic::from_f64(y)?)?)?;
    }
    Ok(sum)
}

fn linear(step: Vec3, copies: u32) -> Result<Vec<BatchTransformV2>> {
    if copies == 0 || copies as usize > MAX_BATCH_OUTPUTS || !finite(step) || step == Vec3::zero() {
        return Err(refuse("invalid linear station count or step"));
    }
    (1..=copies).map(|n| Ok(BatchTransformV2::Move {
        world_displacement: displacement([step, Vec3::zero(), Vec3::zero()], [n,0,0])?
    })).collect()
}

/// Prepare bounded angle-axis rotations without accumulating transformed
/// geometry. Each station is derived from the original, never its neighbor.
fn polar_angles(pivot: Vec3, axis: Vec3, step: f64, copies: u32) -> Result<Vec<BatchTransformV2>> {
    use std::f64::consts::{PI, TAU};
    let len = axis.length();
    if !finite(pivot) || !finite(axis) || !len.is_finite() || len <= 1e-12 {
        return Err(refuse(
            "polar angle requires a finite pivot and nonzero rotation axis",
        ));
    }
    if copies == 0
        || copies as usize > MAX_BATCH_OUTPUTS
        || !step.is_finite()
        || step == 0.
        || step.abs() >= TAU
    {
        return Err(refuse(
            "polar angle requires a bounded copy count and a nonzero step below one turn",
        ));
    }
    // This family certifies one open sweep. Its total must be strictly
    // below a full turn, including the uncertainty of the binary64 tokens
    // and multiplication. Never drop a station or round to a quarter turn.
    let span = step.abs() * f64::from(copies);
    let margin = 8. * f64::EPSILON * TAU;
    if span >= TAU - margin || step.abs() <= margin {
        return Err(refuse(
            "polar angle stations must be distinct within one open turn",
        ));
    }
    Ok((1..=copies)
        .map(|i| {
            let mut angle = step * f64::from(i);
            if angle > PI {
                angle -= TAU;
            }
            if angle < -PI {
                angle += TAU;
            }
            BatchTransformV2::RotateAngle {
                world_pivot: pivot,
                world_axis: axis,
                radians: angle,
            }
        })
        .collect())
}

/// Preserve user ordering and exclude the source and repeated positions.
/// No geometric tolerance or overlap test is appropriate for a copy.
fn translations(steps: &[Vec3]) -> Result<Vec<BatchTransformV2>> {
    if !(1..=MAX_BATCH_OUTPUTS).contains(&steps.len()) {
        return Err(refuse("translation station count outside budget"));
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(steps.len());
    for &step in steps {
        if !finite(step) || step == Vec3::zero() {
            return Err(refuse("translation station must be finite and nonzero"));
        }
        let values = xyz(step).map(|v| if v == 0. { 0. } else { v });
        if !seen.insert(values.map(f64::to_bits)) {
            return Err(refuse("duplicate translation station"));
        }
        out.push(BatchTransformV2::Move {
            world_displacement: Vec3::new(values[0], values[1], values[2]),
        });
    }
    Ok(out)
}

/// Station-major ordering. Rectangular counts include source, with X index
/// fastest, then Y, then Z. Linear, polar and curve copies exclude source.
/// Straight-rail stations translate relative to the rail start, preserving
/// every selected entity's original offset; no alignment/orientation inference.
pub(super) fn array_stations(
    session: &KernelSessionV2,
    pattern: &BatchArrayPatternV2,
) -> Result<Vec<BatchTransformV2>> {
    match pattern {
        BatchArrayPatternV2::Linear { world_step, copies } => linear(*world_step,*copies),
        BatchArrayPatternV2::Translations { world_displacements } => translations(world_displacements),
        BatchArrayPatternV2::Curve { rail, copies } => {
            if *copies == 0 || *copies as usize > MAX_BATCH_OUTPUTS {
                return Err(refuse("invalid straight rail station count"));
            }
            let Some(KernelEntityV2::Curve {
                curve: Curve3D::Line { start, end }, ..
            }) = session.entity(rail) else {
                return Err(refuse("array curve requires an exact standalone line"));
            };
            let mut values=[0.;3];
            let den=Dyadic::from_f64(*copies as f64)?;
            for (i,(a,b)) in xyz(*start).into_iter().zip(xyz(*end)).enumerate() {
                values[i]=Dyadic::from_f64(b)?.sub(Dyadic::from_f64(a)?)?
                    .div_exact(den)?.to_f64()?;
            }
            linear(Vec3::new(values[0],values[1],values[2]),*copies)
        }
        BatchArrayPatternV2::Polar { world_pivot, world_axis, quarter_turn_step, copies } => {
            if !finite(*world_pivot) || !finite(*world_axis)
                || xyz(*world_axis).into_iter().filter(|x| *x != 0.).count()!=1
                || !matches!(*quarter_turn_step,-3..=-1 | 1..=3)
                || *copies == 0 || *copies > 3
                || (quarter_turn_step.abs()==2 && *copies>1)
            { return Err(refuse("polar stations require unique cardinal quarter turns")); }
            let a=xyz(*world_axis).map(|v| if v==0. {0.} else {v.signum()});
            let axis=Vec3::new(a[0],a[1],a[2]);
            Ok((1..=*copies).map(|i| BatchTransformV2::Rotate {
                world_pivot:*world_pivot,world_axis:axis,
                quarter_turns:(quarter_turn_step * i as i32).rem_euclid(4)
            }).collect())
        }
        BatchArrayPatternV2::PolarAngle { world_pivot, world_axis, radians_step, copies } =>
            polar_angles(*world_pivot, *world_axis, *radians_step, *copies),
        BatchArrayPatternV2::Rectangular { counts, world_steps } => {
            let total=counts.iter().try_fold(1usize,|n,&k| n.checked_mul(k as usize))
                .filter(|&n| n>1 && n<=MAX_BATCH_OUTPUTS+1)
                .ok_or_else(|| refuse("rectangular station count outside budget"))?;
            if counts.contains(&0) || world_steps.iter().any(|&v| !finite(v)) {
                return Err(refuse("invalid rectangular counts or nonfinite steps"));
            }
            for i in 0..3 {
                if counts[i]>1 {
                    if world_steps[i]==Vec3::zero() {
                        return Err(refuse("active rectangular step vanishes"));
                    }
                    for j in 0..i {
                        if counts[j]>1 && exact_dot(world_steps[i],world_steps[j])?.significand!=0 {
                            return Err(refuse("active rectangular steps must be exactly orthogonal"));
                        }
                    }
                }
            }
            let mut out=Vec::with_capacity(total-1);
            for z in 0..counts[2] {
                for y in 0..counts[1] {
                    for x in 0..counts[0] {
                        if x==0 && y==0 && z==0 { continue; }
                        let d=displacement(*world_steps,[x,y,z])?;
                        if d==Vec3::zero() {return Err(refuse("collapsed rectangular station"));}
                        out.push(BatchTransformV2::Move { world_displacement:d });
                    }
                }
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
#[path = "session_batch_array_tests.rs"]
mod tests;
