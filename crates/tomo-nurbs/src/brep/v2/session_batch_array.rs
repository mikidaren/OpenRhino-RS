//! Certified station transforms for mixed explicit-destination arrays.
//! Stations exclude the source and do not reserve entity or document IDs.
use super::*;
use super::super::projection::Dyadic;
use super::session_batch_types::{BatchArrayPatternV2, BatchTargetV2, BatchTransformV2, MAX_BATCH_OUTPUTS, MAX_ROOT_COPY_OUTPUTS};
use super::session_document::DocumentInstanceV2;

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
    if !(1..=MAX_ROOT_COPY_OUTPUTS).contains(&steps.len()) {
        return Err(refuse("translation station count outside root output capacity"));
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

type Shift = [Dyadic; 3];
type PositionKey = [u64; 3];

fn position_key(p: Vec3) -> PositionKey {
    xyz(p).map(|v| if v == 0. { 0 } else { v.to_bits() })
}

/// Round a dyadic ratio directly to binary64, with ties to even. In
/// particular, do not round the numerator before dividing in native units.
fn nearest_ratio(n: Dyadic, d: Dyadic) -> Result<f64> {
    if d.significand <= 0 { return Err(refuse("invalid translation units")); }
    let sig = n.significand.unsigned_abs();
    if sig == 0 { return Ok(0.); }
    let den = d.significand as u128;
    let k = n.exponent() - d.exponent();
    let bit_diff = den.leading_zeros() as i32 - sig.leading_zeros() as i32;
    let lo = if bit_diff >= 0 { sig < (den << bit_diff) } else { (sig << -bit_diff) < den };
    let high = k + bit_diff - i32::from(lo);
    if high < -1075 { return Ok(if n.significand < 0 { -0. } else { 0. }); }
    if high > 1023 { return Err(refuse("rounded array coordinate overflows binary64")); }
    let exponent = (high - 52).max(-1074);
    let scale = k - exponent;
    let shift = |v: u128, i: i32| {
        if i > v.leading_zeros() as i32 { Err(refuse("array ratio exceeds exact arithmetic bounds")) }
        else { Ok(v << i) }
    };
    let (top, bot) = if scale >= 0 { (shift(sig, scale)?, den) } else { (sig, shift(den, -scale)?) };
    let (q, r) = (top / bot, top % bot);
    let rounded = q + u128::from(r > bot - r || (r == bot - r && q % 2 == 1));
    let unit_bits = if exponent >= -1022 { ((exponent + 1023) as u64) << 52 } else { 1 << (exponent + 1074) };
    let value = rounded as f64 * f64::from_bits(unit_bits);
    if !value.is_finite() { return Err(refuse("rounded array coordinate overflows binary64")); }
    Ok(if n.significand < 0 { -value } else { value })
}

fn binade(d: Dyadic) -> i32 {
    d.exponent() + (127 - d.significand.unsigned_abs().leading_zeros() as i32)
}

fn neg(v: Dyadic) -> Result<Dyadic> { Ok(Dyadic::ZERO.sub(v)?) }

/// Compare at most four terms without forcing their full exponent span into
/// i128. If the largest two binades are within two bits they fit comfortably
/// together (inputs have at most 106 significant bits). Otherwise one term
/// already dominates all three smaller terms. Cancellation is always exact.
fn sum_sign(mut words: [Dyadic; 4]) -> Result<std::cmp::Ordering> {
    while words.iter().any(|w| w.significand != 0) {
        words.sort_unstable_by_key(|w| if w.significand == 0 { i32::MIN } else { binade(*w) });
        let [_, _, b, a] = words;
        if b.significand == 0 || binade(a) - binade(b) >= 3 {
            return Ok(a.significand.cmp(&0));
        }
        words[3] = a.add(b)?;
        words[2] = Dyadic::ZERO;
    }
    Ok(std::cmp::Ordering::Equal)
}

/// Check the original complete translation, not a rounded difference of
/// positions or two independent intermediate error budgets.
fn displacement_fits(after: Dyadic, before: Dyadic, step: Dyadic) -> Result<bool> {
    let before = neg(before)?;
    let step = neg(step)?;
    let tol = Dyadic::from_f64(GEOMETRY_TOLERANCE)?;
    Ok(!sum_sign([after, before, step, neg(tol)?])?.is_gt()
        && !sum_sign([after, before, step, tol])?.is_lt())
}

fn order_key(x: f64) -> u64 {
    let bits = x.to_bits();
    if x.is_sign_negative() { !bits } else { bits ^ (1 << 63) }
}
fn ordered_float(key: u64) -> f64 {
    f64::from_bits(if key & (1 << 63) == 0 { !key } else { key ^ (1 << 63) })
}

/// Neighbors of an exact target using exact comparisons. A quick local
/// bracket covers ordinary arithmetic; widely separated terms/cancellation
/// can use the bounded binary64 lattice search. Outside it, keep the nearest
/// finite endpoint for the same displacement bound to decide.
fn around(guess: f64, cmp: impl Fn(f64) -> Result<std::cmp::Ordering>) -> Result<[f64; 2]> {
    let mut low = order_key(-f64::MAX);
    let mut high = order_key(f64::MAX);
    if guess.is_finite() {
        match cmp(guess)? {
            std::cmp::Ordering::Equal => return Ok([guess; 2]),
            std::cmp::Ordering::Less => {
                let next = guess.next_up();
                if next.is_finite() {
                    let order = cmp(next)?;
                    if order.is_eq() { return Ok([next; 2]); }
                    if order.is_gt() { return Ok([guess, next]); }
                }
                low = order_key(guess);
            }
            std::cmp::Ordering::Greater => {
                let next = guess.next_down();
                if next.is_finite() {
                    let order = cmp(next)?;
                    if order.is_eq() { return Ok([next; 2]); }
                    if order.is_lt() { return Ok([next, guess]); }
                }
                high = order_key(guess);
            }
        }
    }
    if cmp(ordered_float(low))?.is_ge() { return Ok([ordered_float(low); 2]); }
    if cmp(ordered_float(high))?.is_le() { return Ok([ordered_float(high); 2]); }
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        match cmp(ordered_float(mid))? {
            std::cmp::Ordering::Less => low = mid,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => return Ok([ordered_float(mid); 2]),
        }
    }
    Ok([ordered_float(low), ordered_float(high)])
}

/// Choose the nearer of two monotone represented coordinates to base+step.
fn nearer(a: f64, b: f64, base: Dyadic, step: Dyadic) -> Result<bool> {
    let two = Dyadic::from_f64(-2.)?;
    Ok(match sum_sign([Dyadic::from_f64(a)?, Dyadic::from_f64(b)?, base.mul(two)?, step.mul(two)?])? {
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Equal => a.to_bits() & 1 == 0,
    })
}

fn translated(a: f64, step: Dyadic) -> Result<f64> {
    if step.significand == 0 { return Ok(a); }
    let origin = Dyadic::from_f64(a)?;
    let one = Dyadic::from_f64(1.)?;
    let value = match origin.add(step).ok().and_then(|ideal| nearest_ratio(ideal, one).ok()) {
        Some(v) => v,
        None => {
            let approx = nearest_ratio(step, one).unwrap_or(f64::NAN);
            let [lo, hi] = around(a + approx, |x| {
                sum_sign([Dyadic::from_f64(x)?, neg(origin)?, neg(step)?, Dyadic::ZERO])
            })?;
            if nearer(lo, hi, origin, step)? { lo } else { hi }
        }
    };
    if !displacement_fits(Dyadic::from_f64(value)?, origin, step)? {
        return Err(refuse("nearest array coordinate exceeds engineering tolerance"));
    }
    Ok(value)
}

// Search every potentially winning paired placement, without representing the
// absolute native origin, indexed shift and 1nm as one wide aligned dyadic.
fn instance_coordinate(native: f64, metres: f64, units: f64, step: Dyadic) -> Result<(f64, f64)> {
    if step.significand == 0 { return Ok((native, metres)); }
    let d = Dyadic::from_f64;
    let u = d(units)?;
    let original = d(native)?.mul(u)?;
    let si_original = d(metres)?;
    let tol = d(GEOMETRY_TOLERANCE)?;
    let si_step = nearest_ratio(step, d(1.)?).unwrap_or(f64::NAN);
    let approx = native + si_step / units;
    let compare = |x: f64, origin: Dyadic, margin: Dyadic| -> Result<std::cmp::Ordering> {
        sum_sign([d(x)?.mul(u)?, neg(origin)?, neg(step)?, margin])
    };
    let [_, lo] = around(approx - GEOMETRY_TOLERANCE / units, |x| compare(x, original, tol))?;
    let [hi, _] = around(approx + GEOMETRY_TOLERANCE / units, |x| compare(x, original, neg(tol)?))?;
    if lo > hi { return Err(refuse("nearest native array placement exceeds engineering tolerance")); }
    let [a, b] = around((metres + si_step) / units, |x| compare(x, si_original, Dyadic::ZERO))?;
    let candidate = |x: f64| -> Result<Option<(f64, f64)>> {
        let x = x.clamp(lo, hi);
        let si = x * units;
        if !si.is_finite() || (x != 0. && si == 0.)
            || !displacement_fits(d(x)?.mul(u)?, original, step)?
            || !displacement_fits(d(si)?, si_original, step)?
        { return Ok(None); }
        Ok(Some((x, si)))
    };
    match (candidate(a)?, candidate(b)?) {
        (Some(a), Some(b)) => Ok(if nearer(a.1, b.1, si_original, step)? { a } else { b }),
        (Some(x), None) | (None, Some(x)) => Ok(x),
        // In the subnormal SI range a nonzero native coefficient can
        // round to zero, which pairing intentionally disallows. Zero itself
        // may still be the valid paired coordinate within both bounds.
        (None, None) => candidate(0.)?.ok_or_else(|| refuse("nearest paired array placement exceeds engineering tolerance")),
    }
}

/// In-memory position plan. Only used once exact Linear station coefficients
/// cannot all fit the intermediate Vec3; historical exact stations keep the
/// old command, encoding and copy/preview path.
pub(super) struct DirectLinearStations {
    shifts: Vec<Shift>,
    seen: BTreeMap<BatchTargetV2, BTreeSet<Vec<PositionKey>>>,
}
impl DirectLinearStations {
    fn record(&mut self, source: &BatchTargetV2, key: Vec<PositionKey>) -> Result<()> {
        if !self.seen.entry(source.clone()).or_default().insert(key) {
            return Err(refuse("rounded array stations coincide at a source"));
        }
        Ok(())
    }

    pub(super) fn entity(&mut self, index: usize, source: &BatchTargetV2, record: KernelEntityV2) -> Result<KernelEntityV2> {
        let [x, y, z] = self.shifts[index];
        let mut key = Vec::new();
        let mut moved = false;
        let mut point = |p: Vec3| -> Result<Vec3> {
            let q = Vec3::new(translated(p.x, x)?, translated(p.y, y)?, translated(p.z, z)?);
            key.push(position_key(q));
            moved |= p != q;
            Ok(q)
        };
        let record = match record {
            KernelEntityV2::Point { id, point: p } => KernelEntityV2::Point { id, point: point(p)? },
            KernelEntityV2::Curve { id, curve } => {
                let curve = session_batch_curve::map_move_curve(&curve, &mut point)?;
                checked_import_curve(&curve)?;
                KernelEntityV2::Curve { id, curve }
            }
            KernelEntityV2::Body { body } => {
                let mut frame = body.placement.frame();
                frame.origin = point(frame.origin)?;
                let body = session_batch_body::install_frame(body, frame)?;
                KernelEntityV2::Body { body }
            }
        };
        if !moved { return Err(refuse("array displacement is below representable precision")); }
        self.record(source, key)?;
        Ok(record)
    }

    pub(super) fn instance(&mut self, index: usize, source: &BatchTargetV2, instance: &DocumentInstanceV2, metres_per_unit: f64) -> Result<DocumentInstanceV2> {
        let mut after = instance.clone();
        for (i, step) in self.shifts[index].into_iter().enumerate() {
            let (native, si) = instance_coordinate(instance.native_transform[i][3], instance.metre_transform[i][3], metres_per_unit, step)?;
            after.native_transform[i][3] = native;
            after.metre_transform[i][3] = si;
        }
        if after.metre_transform == instance.metre_transform {
            return Err(refuse("array instance displacement is below representable precision"));
        }
        let [x, y, z] = [0, 1, 2].map(|i| after.metre_transform[i][3]);
        self.record(source, vec![position_key(Vec3::new(x, y, z))])?;
        Ok(after)
    }
}

pub(super) fn plan_array_stations(
    session: &KernelSessionV2,
    pattern: &BatchArrayPatternV2,
) -> Result<(Vec<Option<BatchTransformV2>>, Option<DirectLinearStations>)> {
    let BatchArrayPatternV2::Linear { world_step: step, copies } = *pattern else {
        return Ok((array_stations(session, pattern)?.into_iter().map(Some).collect(), None));
    };
    if copies == 0 || copies as usize > MAX_BATCH_OUTPUTS || !finite(step) || step == Vec3::zero() {
        return Err(refuse("invalid linear station count or step"));
    }
    let source = [Dyadic::from_f64(step.x)?, Dyadic::from_f64(step.y)?, Dyadic::from_f64(step.z)?];
    let shifts = (1..=copies).map(|n| {
        let scale = Dyadic::from_f64(f64::from(n))?;
        Ok([source[0].mul(scale)?, source[1].mul(scale)?, source[2].mul(scale)?])
    }).collect::<Result<Vec<_>>>()?;
    let exact = shifts.iter().map(|[x, y, z]| {
        Ok(Some(BatchTransformV2::Move { world_displacement: Vec3::new(x.to_f64()?, y.to_f64()?, z.to_f64()?) }))
    }).collect::<Result<Vec<_>>>();
    match exact {
        Ok(ops) => Ok((ops, None)),
        Err(_) => Ok((vec![None; shifts.len()], Some(DirectLinearStations { shifts, seen: BTreeMap::new() }))),
    }
}

#[cfg(test)]
#[path = "session_batch_array_tests.rs"]
mod tests;
