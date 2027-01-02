//! Bounded whole-body exact edits. Rigid world edits leave local B-Rep
//! records intact; local affine edits never replace a support with a mesh.
use super::measure::{interval_norm, Iv};
use super::*;
use std::{
    collections::BTreeMap,
    f64::consts::{FRAC_PI_2, PI, TAU},
};
use tomo_geom::{Plane, Vec3};

type EditResult<T> = Result<T, BrepV2Error>;
pub mod orient_exact;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformAxis {
    X,
    Y,
    Z,
}

impl TransformAxis {
    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransformResult {
    pub body: BrepBodyV2,
    pub evolution: TopologyEvolution,
}

fn invalid(field: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

fn unsupported(operation: &'static str, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation,
        reason: reason.into(),
    }
}

fn precision(operation: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation,
        reason: "exact affine coordinate or parameter is not representable in binary64".into(),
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

/// FastTwoSum, ordered by magnitude. For finite results with IEEE gradual
/// underflow, zero residual is a proof of exact addition, not a tolerance.
fn exact_add(a: f64, b: f64) -> Option<f64> {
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
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (sum.is_finite() && small - (sum - large) == 0.).then_some(sum)
}

/// Compare the exact rounded-product residual via IEEE FMA. In the admitted
/// exponent range the low significand product is representable, so it
/// cannot vanish merely by underflow. Leave one exponent of headroom
/// when a rounded product lies on a power-of-two bin boundary.
fn exact_mul(a: f64, b: f64) -> Option<f64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    if b == 1. {
        return Some(a);
    }
    if a == 0. || b == 0. {
        return Some(a * b);
    }
    let product = a * b;
    (product.is_finite()
        && product.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -product) == 0.)
        .then_some(product)
}

pub(super) fn exact_vector_sum(a: Vec3, b: Vec3) -> Option<Vec3> {
    Some(Vec3::new(
        exact_add(a.x, b.x)?,
        exact_add(a.y, b.y)?,
        exact_add(a.z, b.z)?,
    ))
}

fn topology(body: &BrepBodyV2) -> Vec<TopologyRef> {
    let mut ids = vec![TopologyId::Body(body.id.clone())];
    ids.extend(body.shells.iter().map(|x| TopologyId::Shell(x.id.clone())));
    ids.extend(body.faces.iter().map(|x| TopologyId::Face(x.id.clone())));
    ids.extend(body.loops.iter().map(|x| TopologyId::Loop(x.id.clone())));
    ids.extend(
        body.coedges
            .iter()
            .map(|x| TopologyId::Coedge(x.id.clone())),
    );
    ids.extend(body.edges.iter().map(|x| TopologyId::Edge(x.id.clone())));
    ids.extend(
        body.vertices
            .iter()
            .map(|x| TopologyId::Vertex(x.id.clone())),
    );
    ids.into_iter()
        .map(|entity| TopologyRef {
            body: body.id.clone(),
            entity,
        })
        .collect()
}

fn outcome(before: &BrepBodyV2, after: BrepBodyV2) -> TransformResult {
    let preserved = topology(before)
        .into_iter()
        .zip(topology(&after))
        .map(|(from, to)| PreservedTopology { from, to })
        .collect();
    TransformResult {
        body: after,
        evolution: TopologyEvolution {
            preserved,
            ..TopologyEvolution::default()
        },
    }
}

fn check_result(body: &BrepBodyV2, tol: f64, operation: &'static str) -> EditResult<()> {
    super::validate::validate(body, tol).map_err(|e| {
        unsupported(
            operation,
            format!("edited body is outside the exact native validation scope: {e}"),
        )
    })
}

/// Translate the placement in world coordinates. Authoritative body-local
/// geometry, UV charts, topology, and all persistent IDs remain unchanged.
pub fn move_body(
    body: &BrepBodyV2,
    world_displacement: Vec3,
    tolerance: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "move";
    if !finite(world_displacement) {
        return Err(invalid("displacement", "expected a finite world vector"));
    }
    super::validate::validate(body, tolerance)?;
    let mut after = body.clone();
    after.placement = translated_validated_placement(body, world_displacement)?;
    Ok(outcome(body, after))
}

/// Only call for an already certified, unchanged body-local geometry.
pub(super) fn translated_validated_placement(
    body: &BrepBodyV2,
    world_displacement: Vec3,
) -> EditResult<RigidPlacement> {
    const OP: &str = "move";
    if !finite(world_displacement) {
        return Err(invalid("displacement", "expected a finite world vector"));
    }
    let mut frame = body.placement.frame();
    frame.origin = if super::native_subd::candidate(body) {
        // Catmull-Clark commutes with a rigid placement. Ordinary decimal
        // coordinates are legal for a native cage, without exact B-Rep dyadics.
        frame.origin + world_displacement
    } else {
        exact_vector_sum(frame.origin, world_displacement).ok_or_else(|| precision(OP))?
    };
    Ok(RigidPlacement::try_from(frame)?)
}

pub(super) fn move_body_mm(
    body: &BrepBodyV2,
    displacement_mm: [i64; 3],
    tolerance: f64,
) -> EditResult<TransformResult> {
    let placement = super::architectural_mm::moved_placement(body, displacement_mm, tolerance)?;
    let mut after = body.clone();
    after.placement = placement;
    Ok(outcome(body, after))
}

fn axis_of(v: Vec3) -> Option<(TransformAxis, i32)> {
    let v = xyz(v);
    let index = v.iter().position(|x| *x != 0.)?;
    if v.iter().enumerate().any(|(i, x)| i != index && *x != 0.) || !v[index].is_finite() {
        return None;
    }
    let axis = [TransformAxis::X, TransformAxis::Y, TransformAxis::Z][index];
    Some((axis, if v[index] > 0. { 1 } else { -1 }))
}

fn quarter(mut v: Vec3, axis: TransformAxis, turns: i32) -> Vec3 {
    for _ in 0..turns.rem_euclid(4) {
        v = match axis {
            TransformAxis::X => Vec3::new(v.x, -v.z, v.y),
            TransformAxis::Y => Vec3::new(v.z, v.y, -v.x),
            TransformAxis::Z => Vec3::new(-v.y, v.x, v.z),
        };
    }
    v
}

type RotationBox = [Iv; 3];

fn rotation_precision(reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: "rotate",
        reason: reason.into(),
    }
}

fn rneg(a: Iv) -> Iv {
    Iv {
        lo: -a.hi,
        hi: -a.lo,
    }
}

fn radd(a: Iv, b: Iv) -> Iv {
    if a.lo == a.hi && b.lo == b.hi {
        if let Some(x) = exact_add(a.lo, b.lo) {
            return Iv::exact(x);
        }
    }
    if a.lo == 0. && a.hi == 0. {
        return b;
    }
    if b.lo == 0. && b.hi == 0. {
        return a;
    }
    a.plus(b)
}

fn rsub(a: Iv, b: Iv) -> Iv {
    radd(a, rneg(b))
}

fn rmul(a: Iv, b: Iv) -> Iv {
    if a.lo == a.hi {
        match a.lo {
            0. => return Iv::exact(0.),
            1. => return b,
            -1. => return rneg(b),
            _ => {}
        }
    }
    if b.lo == b.hi {
        match b.lo {
            0. => return Iv::exact(0.),
            1. => return a,
            -1. => return rneg(a),
            _ => {}
        }
    }
    a.times(b)
}

fn rdivide(a: Iv, b: Iv) -> EditResult<Iv> {
    a.deweight(b)
        .map_err(|_| rotation_precision("rotation interval division is not finite"))
}

fn rbox(v: Vec3) -> RotationBox {
    xyz(v).map(Iv::exact)
}

fn rcross(a: RotationBox, b: RotationBox) -> RotationBox {
    std::array::from_fn(|i| {
        rsub(
            rmul(a[(i + 1) % 3], b[(i + 2) % 3]),
            rmul(a[(i + 2) % 3], b[(i + 1) % 3]),
        )
    })
}

fn rdot(a: RotationBox, b: RotationBox) -> Iv {
    (0..3).fold(Iv::exact(0.), |s, i| radd(s, rmul(a[i], b[i])))
}

fn rabs(a: Iv) -> f64 {
    if !a.lo.is_finite() || !a.hi.is_finite() || a.lo > a.hi {
        return f64::INFINITY;
    }
    a.lo.abs().max(a.hi.abs())
}

fn representative(a: Iv, budget: f64) -> Option<f64> {
    if !rabs(a).is_finite() {
        return None;
    }
    if a.lo == a.hi {
        return Some(a.lo);
    }
    let x = a.lo + (a.hi - a.lo) * 0.5;
    let error = rabs(rsub(Iv::exact(x), a));
    (x.is_finite() && error <= budget).then_some(x)
}

fn representative_vec(p: RotationBox, budget: f64) -> Option<Vec3> {
    Some(Vec3::new(
        representative(p[0], budget)?,
        representative(p[1], budget)?,
        representative(p[2], budget)?,
    ))
}

fn rotation_axis(axis: Vec3) -> EditResult<RotationBox> {
    if let Some((a, sign)) = axis_of(axis) {
        let mut u = [Iv::exact(0.); 3];
        u[a.index()] = Iv::exact(f64::from(sign));
        return Ok(u);
    }
    // Normalize on a max-component scale, so a finite axis remains valid
    // even when its unscaled squared norm overflows or underflows.
    let v = xyz(axis);
    let m = v.into_iter().map(f64::abs).fold(0., f64::max);
    let mut u = [Iv::exact(0.); 3];
    for (x, a) in u.iter_mut().zip(v) {
        *x = if a.abs() == m {
            Iv::exact(a.signum())
        } else if a == 0. {
            Iv::exact(a)
        } else {
            rdivide(Iv::exact(a), Iv::exact(m))?
        };
    }
    let norm = interval_norm(u);
    for x in &mut u {
        if x.lo != 0. || x.hi != 0. {
            *x = rdivide(*x, norm)?;
        }
    }
    Ok(u)
}

// Taylor remainder for sin(r) or 1-cos(r), after nine retained terms.
// |r| <= 4/5: alternating terms decrease, so the first omitted term
// bounds the error. In particular a tiny residue gets a tiny remainder.
fn reduced_series(r: Iv, order: u32) -> EditResult<Iv> {
    let x2 = rmul(r, r);
    let mut term = if order == 1 {
        r
    } else {
        rmul(x2, Iv::exact(0.5))
    };
    let mut sum = Iv::exact(0.);
    for i in 0..9 {
        sum = if i % 2 == 0 {
            radd(sum, term)
        } else {
            rsub(sum, term)
        };
        let k = order + 2 * i;
        term = rdivide(rmul(term, x2), Iv::exact(f64::from((k + 1) * (k + 2))))?;
    }
    let tail = rabs(term);
    Ok(radd(
        sum,
        Iv {
            lo: -tail,
            hi: tail,
        },
    ))
}

fn rotation_trig(angle: f64) -> EditResult<(Iv, Iv)> {
    let q = (angle / FRAC_PI_2).round() as i32;
    // The consecutive binary64 numbers here bracket mathematical pi/2:
    // 1.57079632679489655799... < pi/2 < 1.57079632679489678004...
    let half_pi = Iv {
        lo: FRAC_PI_2,
        hi: FRAC_PI_2.next_up(),
    };
    let r = rsub(Iv::exact(angle), rmul(half_pi, Iv::exact(f64::from(q))));
    if rabs(r) > 0.8 {
        return Err(rotation_precision(
            "rotation angle reduction did not certify its residue",
        ));
    }
    let sn = reduced_series(r, 1)?;
    let omc = reduced_series(r, 2)?;
    let one = Iv::exact(1.);
    // Return sin(theta), 1-cos(theta). Preserve the small 1-cos value near
    // zero rather than subtracting two nearly equal binary64 numbers.
    Ok(match q.rem_euclid(4) {
        0 => (sn, omc),
        1 => (rsub(one, omc), radd(one, sn)),
        2 => (rneg(sn), rsub(Iv::exact(2.), omc)),
        _ => (rsub(omc, one), rsub(one, sn)),
    })
}

/// Deterministic coefficients for represented rotation matrices. Use the
/// same enclosed trig as body placements, not target-specific libm sine.
pub(super) fn rotation_coefficients(radians: f64) -> EditResult<(f64, f64, f64)> {
    if !radians.is_finite() {
        return Err(invalid("angle", "expected a finite angle"));
    }
    // Match the general-angle body command's canonical turn.
    let mut angle = radians % TAU;
    if angle > PI {
        angle -= TAU;
    } else if angle < -PI {
        angle += TAU;
    }
    let (sn, omc) = rotation_trig(angle)?;
    // The coefficient uncertainty may not exceed the existing basis budget.
    let coefficient = |iv| representative(iv, 1. / 4_398_046_511_104.)
        .ok_or_else(|| rotation_precision("rotation coefficient exceeds its precision"));
    Ok((coefficient(sn)?, coefficient(rsub(Iv::exact(1.), omc))?, coefficient(omc)?))
}

fn rotation_delta(axis: RotationBox, v: RotationBox, sn: Iv, omc: Iv) -> RotationBox {
    let w = rcross(axis, v);
    let w2 = rcross(axis, w);
    std::array::from_fn(|i| radd(rmul(sn, w[i]), rmul(omc, w2[i])))
}

fn certify_rotation_frame(columns: [Vec3; 3]) -> EditResult<()> {
    let g = columns.map(rbox);
    // ||A^T A-I||_inf <= 3 * 2^-39 gives a strict positive lower
    // singular-value bound; det>1/2 separately retains handedness.
    const GRAM_ERROR: f64 = 1. / 549_755_813_888.;
    for i in 0..3 {
        for j in i..3 {
            let target = Iv::exact(if i == j { 1. } else { 0. });
            if rabs(rsub(rdot(g[i], g[j]), target)) > GRAM_ERROR {
                return Err(rotation_precision(
                    "rotated basis is not certified near orthonormal",
                ));
            }
        }
    }
    let det = rdot(g[0], rcross(g[1], g[2]));
    if !rabs(det).is_finite() || det.lo <= 0.5 {
        return Err(rotation_precision(
            "rotated basis is not certified right handed",
        ));
    }
    Ok(())
}

fn approximate_rotation(
    frame: Plane,
    pivot: Vec3,
    world_axis: Vec3,
    radians: f64,
    tolerance: f64,
) -> EditResult<RigidPlacement> {
    const BASIS_ERROR: f64 = 1. / 4_398_046_511_104.;
    let axis = rotation_axis(world_axis)?;
    let (sn, omc) = rotation_trig(radians)?;
    let o = rbox(frame.origin);
    let mut p = rbox(pivot);
    if let Some((a, _)) = axis_of(world_axis) {
        p[a.index()] = o[a.index()];
    }
    let d = rotation_delta(axis, std::array::from_fn(|i| rsub(o[i], p[i])), sn, omc);
    // Each output component gets at most tol/2, so the simultaneous
    // Euclidean placement-origin error is below tol.
    let origin = representative_vec(
        std::array::from_fn(|i| radd(o[i], d[i])),
        (tolerance * 0.5).next_down().max(0.),
    )
    .ok_or_else(|| rotation_precision("rotation origin exceeds the requested world precision"))?;
    let mut columns = [frame.x_axis, frame.y_axis, frame.normal];
    for column in &mut columns {
        let v = rbox(*column);
        let d = rotation_delta(axis, v, sn, omc);
        *column = representative_vec(std::array::from_fn(|i| radd(v[i], d[i])), BASIS_ERROR)
            .ok_or_else(|| {
                rotation_precision("rotation basis exceeds its coefficient precision")
            })?;
    }
    if columns == [frame.x_axis, frame.y_axis, frame.normal] && origin == frame.origin {
        return Err(rotation_precision(
            "nonzero rotation is indistinguishable in the stored placement",
        ));
    }
    if certify_rotation_frame(columns).is_err() {
        let mut x = columns[0];
        let lx = x.length();
        if !finite(x) || !lx.is_finite() || lx <= 1e-12 {
            return Err(rotation_precision("rotated basis is not certified near orthonormal"));
        }
        x = x * (1. / lx);
        let y_raw = columns[1] - x * columns[1].dot(x);
        let ly = y_raw.length();
        if !finite(y_raw) || !ly.is_finite() || ly <= 1e-12 {
            return Err(rotation_precision("rotated basis is not certified near orthonormal"));
        }
        let y = y_raw * (1. / ly);
        let z = x.cross(y);
        let lz = z.length();
        if !finite(z) || !lz.is_finite() || lz <= 1e-12 {
            return Err(rotation_precision("rotated basis is not certified right handed"));
        }
        columns = [x, y, z * (1. / lz)];
        certify_rotation_frame(columns)?;
    }
    let [x_axis, y_axis, normal] = columns;
    RigidPlacement::try_from(Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    })
    .map_err(Into::into)
}

/// Rotate the world placement about a nonzero world axis and a finite pivot.
/// Exact cardinal quarter-turn tokens keep their prior signed-permutation
/// behavior. Other angles in [-TAU, TAU] enclose the real Rodrigues result;
/// they round only the placement, never local topology or support geometry.
/// For these angles the stored origin is within `tolerance` metres of the
/// ideal origin, each basis coefficient within 2^-42 of its ideal value, and
/// the stored frame is certified nonsingular and right handed. Thus for a
/// local point x the analytic placed error is bounded by
/// `tolerance + sqrt(3)*2^-42*(|x.x|+|x.y|+|x.z|)`, before any later
/// world-point evaluation or display rounding.
pub fn rotate_body(
    body: &BrepBodyV2,
    world_pivot: Vec3,
    world_axis: Vec3,
    radians: f64,
    tolerance: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "rotate";
    if !finite(world_pivot) || !finite(world_axis) || !radians.is_finite() {
        return Err(invalid(
            "rotation",
            "expected finite pivot, axis and radians",
        ));
    }
    if world_axis == Vec3::zero() {
        return Err(invalid("axis", "zero rotation axis"));
    }
    let angle = radians.abs();
    if angle > TAU {
        return Err(unsupported(
            OP,
            "deterministic rotation angle exceeds one full turn",
        ));
    }
    super::validate::validate(body, tolerance)?;
    let mut after = body.clone();
    if angle == 0. {
        return Ok(outcome(body, after));
    }
    let turns = if angle == TAU {
        Some(0)
    } else if angle == FRAC_PI_2 {
        Some(1)
    } else if angle == PI {
        Some(2)
    } else if angle == 3. * FRAC_PI_2 {
        Some(3)
    } else {
        None
    };
    let f = body.placement.frame();
    if let (Some(turns), Some((axis, sign))) = (turns, axis_of(world_axis)) {
        if turns != 0 {
            let turns = turns * sign * if radians < 0. { -1 } else { 1 };
            // A pivot's coordinate along the rotation axis is immaterial.
            // Do not subtract a huge unrelated datum on the invariant axis.
            let mut pivot = xyz(world_pivot);
            pivot[axis.index()] = 0.;
            let pivot = vec(pivot);
            let origin = match exact_vector_sum(f.origin, -pivot)
                .and_then(|offset| exact_vector_sum(pivot, quarter(offset, axis, turns)))
            {
                Some(origin) => origin,
                None => {
                    let rotated = quarter(f.origin - pivot, axis, turns);
                    let candidate = pivot + rotated;
                    let err = ((candidate - pivot) - rotated).length();
                    if !finite(candidate) || !err.is_finite() || err > tolerance {
                        return Err(precision(OP));
                    }
                    candidate
                }
            };
            after.placement = RigidPlacement::try_from(Plane {
                origin,
                x_axis: quarter(f.x_axis, axis, turns),
                y_axis: quarter(f.y_axis, axis, turns),
                normal: quarter(f.normal, axis, turns),
            })?;
        }
    } else {
        after.placement = approximate_rotation(f, world_pivot, world_axis, radians, tolerance)?;
    }
    Ok(outcome(body, after))
}

fn require_planar_lines(body: &BrepBodyV2, operation: &'static str) -> EditResult<()> {
    if body
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        && body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        && body
            .coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        Ok(())
    } else {
        Err(unsupported(
            operation,
            "bounded local affine edits require planar faces, lines and straight UV trims",
        ))
    }
}

fn scale_point(p: Vec3, pivot: [f64; 3], factor: [f64; 3], op: &'static str) -> EditResult<Vec3> {
    let mut q = xyz(p);
    for i in 0..3 {
        if factor[i] != 1. {
            q[i] = exact_add(q[i], -pivot[i])
                .and_then(|d| exact_mul(d, factor[i]))
                .and_then(|d| exact_add(pivot[i], d))
                .ok_or_else(|| precision(op))?;
        }
    }
    Ok(vec(q))
}

fn scale_uv(p: [f64; 2], f: [f64; 2], op: &'static str) -> EditResult<[f64; 2]> {
    Ok([
        exact_mul(p[0], f[0]).ok_or_else(|| precision(op))?,
        exact_mul(p[1], f[1]).ok_or_else(|| precision(op))?,
    ])
}

fn scale_planar(
    body: &BrepBodyV2,
    local_pivot: Vec3,
    factor: [f64; 3],
    tolerance: f64,
    operation: &'static str,
) -> EditResult<TransformResult> {
    if !finite(local_pivot) {
        return Err(invalid("pivot", "expected a finite body-local pivot"));
    }
    if !factor.iter().all(|f| f.is_finite() && *f > 0.) {
        return Err(invalid("scale", "expected positive finite scale factors"));
    }
    super::validate::validate(body, tolerance)?;
    if factor == [1.; 3] {
        return Ok(outcome(body, body.clone()));
    }
    if super::native_subd::candidate(body) {
        return affine_scale_body(body,local_pivot,[
            [factor[0],0.,0.],[0.,factor[1],0.],[0.,0.,factor[2]]
        ],tolerance);
    }
    if let Some((axis, k)) = single_axial_factor(factor) {
        if let Some(after) = super::edit::scale_axial_mixed_prism(
            body, local_pivot, axis, k, tolerance, operation,
        )? {
            return Ok(outcome(body, after));
        }
    }
    require_planar_lines(body, operation)?;
    let uniform = factor[0] == factor[1] && factor[1] == factor[2];
    let pivot = xyz(local_pivot);
    let mut after = body.clone();
    let mut loop_scale = BTreeMap::new();
    for face in &mut after.faces {
        let Surface3D::Plane { frame } = &mut face.surface else {
            return Err(unsupported(operation, "nonplanar face"));
        };
        let chart = if uniform {
            [factor[0]; 2]
        } else {
            let ((u, _), (v, _)) = axis_of(frame.x_axis)
                .zip(axis_of(frame.y_axis))
                .ok_or_else(|| {
                    unsupported(
                        operation,
                        "anisotropic scale requires cardinal plane charts",
                    )
                })?;
            [factor[u.index()], factor[v.index()]]
        };
        frame.origin = scale_point(frame.origin, pivot, factor, operation)?;
        let [u0, v0] = scale_uv([face.domain.u.min, face.domain.v.min], chart, operation)?;
        let [u1, v1] = scale_uv([face.domain.u.max, face.domain.v.max], chart, operation)?;
        face.domain.u = ParameterRange { min: u0, max: u1 };
        face.domain.v = ParameterRange { min: v0, max: v1 };
        for id in face.outer_loop.iter().chain(&face.inner_loops) {
            loop_scale.insert(id.clone(), chart);
        }
    }
    let mut coedge_scale = BTreeMap::new();
    for ring in &after.loops {
        let f = *loop_scale.get(&ring.id).ok_or_else(|| {
            unsupported(
                operation,
                "missing original face owner for a scaled UV loop",
            )
        })?;
        for id in &ring.coedges {
            coedge_scale.insert(id.clone(), f);
        }
    }
    for c in &mut after.coedges {
        let f = *coedge_scale.get(&c.id).ok_or_else(|| {
            unsupported(
                operation,
                "missing original loop owner for a scaled UV trim",
            )
        })?;
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            return Err(unsupported(operation, "nonlinear planar trim"));
        };
        *start = scale_uv(*start, f, operation)?;
        *end = scale_uv(*end, f, operation)?;
    }
    for e in &mut after.edges {
        let Curve3D::Line { start, end } = &mut e.curve else {
            return Err(unsupported(operation, "nonlinear edge"));
        };
        *start = scale_point(*start, pivot, factor, operation)?;
        *end = scale_point(*end, pivot, factor, operation)?;
    }
    for v in &mut after.vertices {
        v.position = scale_point(v.position, pivot, factor, operation)?;
    }
    check_result(&after, tolerance, operation)?;
    Ok(outcome(body, after))
}

fn single_axial_factor(factors: [f64; 3]) -> Option<(Vec3, f64)> {
    match factors {
        [f, 1., 1.] if f != 1. => Some((Vec3::unit_x(), f)),
        [1., f, 1.] if f != 1. => Some((Vec3::unit_y(), f)),
        [1., 1., f] if f != 1. => Some((Vec3::unit_z(), f)),
        _ => None,
    }
}

/// Scale one body-local coordinate about a body-local pivot.
pub fn scale_1d(
    body: &BrepBodyV2,
    local_pivot: Vec3,
    axis: TransformAxis,
    factor: f64,
    tolerance: f64,
) -> EditResult<TransformResult> {
    let mut factors = [1.; 3];
    factors[axis.index()] = factor;
    scale_planar(body, local_pivot, factors, tolerance, "scale1d")
}

/// Scale two distinct body-local coordinates about a body-local pivot.
pub fn scale_2d(
    body: &BrepBodyV2,
    local_pivot: Vec3,
    axes: [TransformAxis; 2],
    factors: [f64; 2],
    tolerance: f64,
) -> EditResult<TransformResult> {
    if axes[0] == axes[1] {
        return Err(invalid("axes", "scale2d requires two distinct axes"));
    }
    let mut f = [1.; 3];
    f[axes[0].index()] = factors[0];
    f[axes[1].index()] = factors[1];
    scale_planar(body, local_pivot, f, tolerance, "scale2d")
}

/// Scale all three body-local coordinates about a body-local pivot.
pub fn scale_3d(
    body: &BrepBodyV2,
    local_pivot: Vec3,
    factors: Vec3,
    tolerance: f64,
) -> EditResult<TransformResult> {
    scale_planar(body, local_pivot, xyz(factors), tolerance, "scale3d")
}

fn mat3_mul_vec(m: [[f64; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

fn mat3_det(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn mat3_inv_transpose(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = mat3_det(m);
    if !det.is_finite() || det.abs() <= 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv,
            -(m[1][0] * m[2][2] - m[1][2] * m[2][0]) * inv,
            (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv,
        ],
        [
            -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
            -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv,
        ],
        [
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
            -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
        ],
    ])
}

fn analytic_frame_scale(linear: [[f64; 3]; 3], frame: Plane) -> Option<(f64, f64, Plane)> {
    let lx = mat3_mul_vec(linear, frame.x_axis);
    let ly = mat3_mul_vec(linear, frame.y_axis);
    let ln = mat3_mul_vec(linear, frame.normal);
    let sx = lx.length();
    let sy = ly.length();
    let sz = ln.length();
    if !sx.is_finite()
        || !sy.is_finite()
        || !sz.is_finite()
        || sx <= 1e-12
        || sy <= 1e-12
        || sz <= 1e-12
    {
        return None;
    }
    if lx.dot(ly).abs() > 1e-9 * sx * sy
        || lx.dot(ln).abs() > 1e-9 * sx * sz
        || ly.dot(ln).abs() > 1e-9 * sy * sz
    {
        return None;
    }
    if lx.cross(ly).dot(ln) <= 0. {
        return None;
    }
    if (sx - sy).abs() > 1e-9 * sx.max(sy) {
        return None;
    }
    let sr = 0.5 * (sx + sy);
    let x_axis = lx * (1.0 / sx);
    let y_raw = ly - x_axis * ly.dot(x_axis);
    let y_len = y_raw.length();
    if !y_len.is_finite() || y_len <= 1e-12 {
        return None;
    }
    let y_axis = y_raw * (1.0 / y_len);
    let normal = x_axis.cross(y_axis).normalize();
    Some((
        sr,
        sz,
        Plane {
            origin: frame.origin,
            x_axis,
            y_axis,
            normal,
        },
    ))
}

fn affine_scale_analytic_body(
    body: &BrepBodyV2,
    local_pivot: Vec3,
    linear: [[f64; 3]; 3],
    tolerance: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "affine_scale";
    let map_pt = |p: Vec3| local_pivot + mat3_mul_vec(linear, p - local_pivot);
    let is_uniform = |sr: f64, sz: f64| (sr - sz).abs() <= 1e-9 * sr.max(sz);

    let mut has_sphere_or_torus = false;
    let mut primary_sr = None;
    let mut primary_sz = None;
    for face in &body.faces {
        match face.surface {
            Surface3D::Sphere { frame, .. } | Surface3D::Torus { frame, .. } => {
                has_sphere_or_torus = true;
                let (sr, sz, _) = analytic_frame_scale(linear, frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                if !is_uniform(sr, sz) {
                    return Err(unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    ));
                }
                primary_sr = Some(sr);
                primary_sz = Some(sz);
            }
            Surface3D::Cylinder { frame, .. }
            | Surface3D::Cone {
                apex_frame: frame, ..
            } => {
                let (sr, sz, _) = analytic_frame_scale(linear, frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                primary_sr = Some(sr);
                primary_sz = Some(sz);
            }
            Surface3D::Plane { .. } => {}
            _ => {
                return Err(unsupported(
                    OP,
                    "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                ));
            }
        }
    }
    if has_sphere_or_torus
        && primary_sr.zip(primary_sz).is_some_and(|(sr, sz)| !is_uniform(sr, sz))
    {
        return Err(unsupported(
            OP,
            "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
        ));
    }

    let is_hemisphere = super::validate::hemisphere_support(body).is_some();
    let mut after = body.clone();
    let loop_map: BTreeMap<_, _> = after
        .loops
        .iter()
        .map(|l| (l.id.clone(), l.coedges.clone()))
        .collect();
    let mut coedge_v_scale: BTreeMap<CoedgeId, f64> = BTreeMap::new();
    let mut coedge_arc_scale: BTreeMap<CoedgeId, f64> = BTreeMap::new();
    let mut hemi_equator: Option<(Plane, f64)> = None;

    for face in &mut after.faces {
        match &mut face.surface {
            Surface3D::Cylinder { frame, radius } => {
                let (sr, sz, axes) = analytic_frame_scale(linear, *frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                *frame = Plane {
                    origin: map_pt(frame.origin),
                    ..axes
                };
                *radius *= sr;
                face.domain.v = ParameterRange {
                    min: face.domain.v.min * sz,
                    max: face.domain.v.max * sz,
                };
                for lid in face.outer_loop.iter().chain(&face.inner_loops) {
                    if let Some(cids) = loop_map.get(lid) {
                        for cid in cids {
                            coedge_v_scale.insert(cid.clone(), sz);
                        }
                    }
                }
            }
            Surface3D::Cone {
                apex_frame,
                semi_angle,
            } => {
                let (sr, sz, axes) =
                    analytic_frame_scale(linear, *apex_frame).ok_or_else(|| {
                        unsupported(
                            OP,
                            "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                        )
                    })?;
                let next_angle = ((sr / sz) * semi_angle.tan()).atan();
                if !next_angle.is_finite() || !(next_angle > 0. && next_angle < FRAC_PI_2) {
                    return Err(unsupported(OP, "scaled cone semi-angle is outside valid bounds"));
                }
                *apex_frame = Plane {
                    origin: map_pt(apex_frame.origin),
                    ..axes
                };
                *semi_angle = next_angle;
                face.domain.v = ParameterRange {
                    min: face.domain.v.min * sz,
                    max: face.domain.v.max * sz,
                };
                for lid in face.outer_loop.iter().chain(&face.inner_loops) {
                    if let Some(cids) = loop_map.get(lid) {
                        for cid in cids {
                            coedge_v_scale.insert(cid.clone(), sz);
                        }
                    }
                }
            }
            Surface3D::Sphere { frame, radius } => {
                let (sr, sz, axes) = analytic_frame_scale(linear, *frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                if !is_uniform(sr, sz) {
                    return Err(unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    ));
                }
                let s = 0.5 * (sr + sz);
                *frame = Plane {
                    origin: map_pt(frame.origin),
                    ..axes
                };
                *radius *= s;
                if is_hemisphere {
                    hemi_equator = Some((*frame, *radius));
                }
            }
            Surface3D::Torus {
                frame,
                major_radius,
                minor_radius,
            } => {
                let (sr, sz, axes) = analytic_frame_scale(linear, *frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                if !is_uniform(sr, sz) {
                    return Err(unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    ));
                }
                let s = 0.5 * (sr + sz);
                *frame = Plane {
                    origin: map_pt(frame.origin),
                    ..axes
                };
                *major_radius *= s;
                *minor_radius *= s;
            }
            Surface3D::Plane { frame } => {
                let (sr, _, axes) = analytic_frame_scale(linear, *frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                *frame = Plane {
                    origin: map_pt(frame.origin),
                    ..axes
                };
                face.domain.u = ParameterRange {
                    min: face.domain.u.min * sr,
                    max: face.domain.u.max * sr,
                };
                face.domain.v = ParameterRange {
                    min: face.domain.v.min * sr,
                    max: face.domain.v.max * sr,
                };
                for lid in face.outer_loop.iter().chain(&face.inner_loops) {
                    if let Some(cids) = loop_map.get(lid) {
                        for cid in cids {
                            coedge_arc_scale.insert(cid.clone(), sr);
                        }
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    OP,
                    "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                ));
            }
        }
    }

    for c in &mut after.coedges {
        if let Some(&sz) = coedge_v_scale.get(&c.id) {
            if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
                start[1] *= sz;
                end[1] *= sz;
            }
        }
        if let Some(&sr) = coedge_arc_scale.get(&c.id) {
            if let PCurve2D::Arc { center, radius, .. } = &mut c.pcurve {
                center[0] *= sr;
                center[1] *= sr;
                *radius *= sr;
            }
        }
    }

    for e in &mut after.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => {
                *start = map_pt(*start);
                *end = map_pt(*end);
            }
            Curve3D::Circle { frame, radius } => {
                let (sr, _, axes) = analytic_frame_scale(linear, *frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                *frame = Plane {
                    origin: map_pt(frame.origin),
                    ..axes
                };
                *radius *= sr;
            }
            Curve3D::Arc { frame, radius, .. } => {
                let (sr, _, axes) = analytic_frame_scale(linear, *frame).ok_or_else(|| {
                    unsupported(
                        OP,
                        "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                    )
                })?;
                *frame = Plane {
                    origin: map_pt(frame.origin),
                    ..axes
                };
                *radius *= sr;
            }
            _ => {
                return Err(unsupported(
                    OP,
                    "axial or uniform scaling is supported on analytic Cylinder/Cone/Sphere/Torus bodies",
                ));
            }
        }
    }

    for v in &mut after.vertices {
        if let Some((frame, radius)) = hemi_equator {
            v.position = frame.origin + frame.x_axis * radius;
        } else {
            v.position = map_pt(v.position);
        }
    }

    check_result(&after, tolerance, OP)?;
    Ok(outcome(body, after))
}

/// Apply an orientation-preserving general 3×3 affine scale/shear in body-local
/// coordinates (`p -> local_pivot + linear * (p - local_pivot)`). Supports
/// planar, NURBS, linear-extrusion, and analytic Cylinder/Cone/Sphere/Torus faces.
pub fn affine_scale_body(
    body: &BrepBodyV2,
    local_pivot: Vec3,
    linear: [[f64; 3]; 3],
    tolerance: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "affine_scale";
    if !finite(local_pivot) || !linear.iter().flatten().all(|x| x.is_finite()) {
        return Err(invalid("affine_scale", "expected finite pivot and matrix"));
    }
    let det = mat3_det(linear);
    if !det.is_finite() || det <= 1e-12 {
        return Err(invalid(
            "affine_scale",
            "expected orientation-preserving positive linear map",
        ));
    }
    let inv_t = mat3_inv_transpose(linear)
        .ok_or_else(|| invalid("affine_scale", "singular linear transform"))?;
    super::validate::validate(body, tolerance)?;
    if let BrepSchemaV2::SubD(meta)=&body.schema {
        let mut cage=super::native_subd::to_cage(body)?;
        for p in &mut cage.vertices{*p=local_pivot+mat3_mul_vec(linear,*p-local_pivot);}
        let after=super::native_subd::rebuild_same_topology(body,&cage,meta.mode)?;
        return Ok(outcome(body,after));
    }
    if let [[x, 0., 0.], [0., y, 0.], [0., 0., z]] = linear {
        if let Some((axis, factor)) = single_axial_factor([x, y, z]) {
            if let Some(after) = super::edit::scale_axial_mixed_prism(
                body, local_pivot, axis, factor, tolerance, OP,
            )? {
                return Ok(outcome(body, after));
            }
        }
    }
    if body.faces.iter().any(|f| {
        matches!(
            f.surface,
            Surface3D::Cylinder { .. }
                | Surface3D::Cone { .. }
                | Surface3D::Sphere { .. }
                | Surface3D::Torus { .. }
        )
    }) {
        return affine_scale_analytic_body(body, local_pivot, linear, tolerance);
    }
    let map_pt = |p: Vec3| local_pivot + mat3_mul_vec(linear, p - local_pivot);
    let mut after = body.clone();
    for v in &mut after.vertices {
        v.position = map_pt(v.position);
    }
    for e in &mut after.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => {
                *start = map_pt(*start);
                *end = map_pt(*end);
            }
            Curve3D::NurbsCurve { curve } => {
                for cp in &mut curve.control_points {
                    cp.pos = map_pt(cp.pos);
                }
            }
            _ => {
                return Err(unsupported(
                    OP,
                    "general affine scaling supports line and NURBS edges",
                ))
            }
        }
    }
    let verts: BTreeMap<_, _> = after
        .vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect();
    let edge_ends: BTreeMap<_, _> = after
        .edges
        .iter()
        .map(|e| (e.id.clone(), (e.start.clone(), e.end.clone())))
        .collect();
    let loop_map: BTreeMap<_, _> = after
        .loops
        .iter()
        .map(|l| (l.id.clone(), l.coedges.clone()))
        .collect();
    let mut coedge_plane: BTreeMap<CoedgeId, Plane> = BTreeMap::new();
    for face in &mut after.faces {
        match &mut face.surface {
            Surface3D::Plane { frame } => {
                let o = map_pt(frame.origin);
                let n = mat3_mul_vec(inv_t, frame.normal).normalize();
                let x_raw = mat3_mul_vec(linear, frame.x_axis);
                let x_proj = x_raw - n * x_raw.dot(n);
                let x = if x_proj.length() > 1e-12 {
                    x_proj.normalize()
                } else {
                    let seed = if n.x.abs() < 0.9 {
                        Vec3::unit_x()
                    } else {
                        Vec3::unit_y()
                    };
                    seed.cross(n).normalize()
                };
                let y = n.cross(x).normalize();
                *frame = Plane {
                    origin: o,
                    x_axis: x,
                    y_axis: y,
                    normal: n,
                };
                for lid in face.outer_loop.iter().chain(&face.inner_loops) {
                    if let Some(cids) = loop_map.get(lid) {
                        for cid in cids {
                            coedge_plane.insert(cid.clone(), *frame);
                        }
                    }
                }
            }
            Surface3D::NurbsSurface { surface } => {
                for cp in &mut surface.control_points {
                    cp.pos = map_pt(cp.pos);
                }
            }
            Surface3D::ExtrudedSurface {
                profile,
                displacement,
            } => {
                match profile {
                    Curve3D::Line { start, end } => {
                        *start = map_pt(*start);
                        *end = map_pt(*end);
                    }
                    Curve3D::NurbsCurve { curve } => {
                        for cp in &mut curve.control_points {
                            cp.pos = map_pt(cp.pos);
                        }
                    }
                    _ => {
                        return Err(unsupported(
                            OP,
                            "general affine scaling supports line and NURBS extrusion profiles",
                        ))
                    }
                }
                *displacement = mat3_mul_vec(linear, *displacement);
            }
            _ => {
                return Err(unsupported(
                    OP,
                    "general affine scaling supports planar, NURBS, and extruded faces",
                ))
            }
        }
    }
    let mut face_uv_bounds: BTreeMap<CoedgeId, [f64; 4]> = BTreeMap::new();
    for c in &mut after.coedges {
        if let Some(frame) = coedge_plane.get(&c.id) {
            if let PCurve2D::Line { start, end, .. } = &mut c.pcurve {
                if let Some((es, ee)) = edge_ends.get(&c.edge) {
                    let (a_id, b_id) = if c.orientation == Orientation::Forward {
                        (es, ee)
                    } else {
                        (ee, es)
                    };
                    if let (Some(&pa), Some(&pb)) = (verts.get(a_id), verts.get(b_id)) {
                        let uv = |p: Vec3| {
                            let d = p - frame.origin;
                            [d.dot(frame.x_axis), d.dot(frame.y_axis)]
                        };
                        *start = uv(pa);
                        *end = uv(pb);
                        face_uv_bounds.insert(
                            c.id.clone(),
                            [
                                start[0].min(end[0]),
                                start[0].max(end[0]),
                                start[1].min(end[1]),
                                start[1].max(end[1]),
                            ],
                        );
                    }
                }
            }
        }
    }
    for face in &mut after.faces {
        if matches!(face.surface, Surface3D::Plane { .. }) {
            let (mut u0, mut u1, mut v0, mut v1) = (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            );
            for lid in face.outer_loop.iter().chain(&face.inner_loops) {
                if let Some(cids) = loop_map.get(lid) {
                    for cid in cids {
                        if let Some(&[a, b, c, d]) = face_uv_bounds.get(cid) {
                            u0 = u0.min(a);
                            u1 = u1.max(b);
                            v0 = v0.min(c);
                            v1 = v1.max(d);
                        }
                    }
                }
            }
            if u0.is_finite() && u1.is_finite() && v0.is_finite() && v1.is_finite() {
                face.domain.u = ParameterRange { min: u0, max: u1 };
                face.domain.v = ParameterRange { min: v0, max: v1 };
            }
        }
    }
    check_result(&after, tolerance, OP)?;
    Ok(outcome(body, after))
}

/// Reflect a planar-line body or native SubD cage in a cardinal body-local
/// plane. Boundary winding and trims are rewritten, preserving geometry
/// representation, topology IDs and right-handed local support charts.
pub fn mirror_body(
    body: &BrepBodyV2,
    local_axis: TransformAxis,
    local_plane_coordinate: f64,
    tolerance: f64,
) -> EditResult<TransformResult> {
    const OP: &str = "mirror";
    if !local_plane_coordinate.is_finite() {
        return Err(invalid(
            "plane",
            "expected a finite body-local plane coordinate",
        ));
    }
    super::validate::validate(body, tolerance)?;
    let axis = local_axis.index();
    let point = |p: Vec3| {
        let mut p = xyz(p);
        p[axis] = exact_add(local_plane_coordinate, -p[axis])
            .and_then(|d| exact_add(local_plane_coordinate, d))
            .ok_or_else(|| precision(OP))?;
        Ok::<_, BrepV2Error>(vec(p))
    };
    if super::native_subd::candidate(body) {
        return Ok(outcome(body, super::native_subd::mirror_cage(body, point)?));
    }
    require_planar_lines(body, OP)?;
    let reflect_vector = |v: Vec3| {
        let mut v = xyz(v);
        v[axis] = -v[axis];
        vec(v)
    };
    let mut after = body.clone();
    for face in &mut after.faces {
        let Surface3D::Plane { frame } = &mut face.surface else {
            return Err(unsupported(OP, "nonplanar face"));
        };
        // For reflection A, (Ax) × (-Ay) = A n. Use this new chart
        // frame and reflect its V parameter, so face orientation stays.
        frame.origin = point(frame.origin)?;
        frame.x_axis = reflect_vector(frame.x_axis);
        frame.y_axis = -reflect_vector(frame.y_axis);
        frame.normal = reflect_vector(frame.normal);
        let v = face.domain.v;
        face.domain.v = ParameterRange {
            min: -v.max,
            max: -v.min,
        };
    }
    for ring in &mut after.loops {
        ring.coedges.reverse();
    }
    for c in &mut after.coedges {
        c.orientation = match c.orientation {
            Orientation::Forward => Orientation::Reversed,
            Orientation::Reversed => Orientation::Forward,
        };
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            return Err(unsupported(OP, "nonlinear planar trim"));
        };
        start[1] = -start[1];
        end[1] = -end[1];
        std::mem::swap(start, end);
    }
    for e in &mut after.edges {
        let Curve3D::Line { start, end } = &mut e.curve else {
            return Err(unsupported(OP, "nonlinear edge"));
        };
        *start = point(*start)?;
        *end = point(*end)?;
    }
    for v in &mut after.vertices {
        v.position = point(v.position)?;
    }
    check_result(&after, tolerance, OP)?;
    Ok(outcome(body, after))
}

/// Independent copy with deterministic, fresh child IDs. The caller must
/// reserve the new body ID in its scene. All new handles have a source
/// counterpart, hence body-qualified preserved lineage rather than
/// lineage-free creates. The source body remains untouched.
pub fn copy_body(
    body: &BrepBodyV2,
    new_body_id: BodyId,
    tolerance: f64,
) -> EditResult<TransformResult> {
    if new_body_id.0.trim().is_empty() || new_body_id == body.id {
        return Err(invalid("body_id", "expected a fresh nonempty copy body ID"));
    }
    super::validate::validate(body, tolerance)?;
    let after = copy_validated_body_ids(body, new_body_id)?;
    check_result(&after, tolerance, "copy")?;
    Ok(outcome(body, after))
}

/// The source is an immutable certified resident. A fresh body ID plus an
/// injective prefix on every child key and reference preserves this proof.
pub(super) fn copy_validated_body_ids(
    body: &BrepBodyV2,
    new_body_id: BodyId,
) -> EditResult<BrepBodyV2> {
    if new_body_id.0.trim().is_empty() || new_body_id == body.id {
        return Err(invalid("body_id", "expected a fresh nonempty copy body ID"));
    }
    let mut prefix = format!("copy:{}:{}:", new_body_id.0.len(), new_body_id.0);
    let same_prefix = |p: &str| body.id.0.starts_with(p)
        || body.shells.iter().any(|r| r.id.0.starts_with(p))
        || body.faces.iter().any(|r| r.id.0.starts_with(p))
        || body.loops.iter().any(|r| r.id.0.starts_with(p))
        || body.coedges.iter().any(|r| r.id.0.starts_with(p))
        || body.edges.iter().any(|r| r.id.0.starts_with(p))
        || body.vertices.iter().any(|r| r.id.0.starts_with(p));
    while same_prefix(&prefix) {
        prefix.push(':');
    }
    let rename = |s: &mut String| s.insert_str(0, &prefix);
    let mut after = body.clone();
    after.id = new_body_id;
    for shell in &mut after.shells {
        rename(&mut shell.id.0);
        for face in &mut shell.faces {
            rename(&mut face.0);
        }
    }
    for face in &mut after.faces {
        rename(&mut face.id.0);
        if let Some(id) = &mut face.outer_loop {
            rename(&mut id.0);
        }
        for id in &mut face.inner_loops {
            rename(&mut id.0);
        }
    }
    for ring in &mut after.loops {
        rename(&mut ring.id.0);
        for id in &mut ring.coedges {
            rename(&mut id.0);
        }
    }
    for c in &mut after.coedges {
        rename(&mut c.id.0);
        rename(&mut c.edge.0);
        if let Some(twin) = &mut c.twin {
            rename(&mut twin.0);
        }
    }
    for e in &mut after.edges {
        rename(&mut e.id.0);
        rename(&mut e.start.0);
        rename(&mut e.end.0);
    }
    for v in &mut after.vertices {
        rename(&mut v.id.0);
    }
    Ok(after)
}

#[cfg(test)]
#[path = "transform_tests.rs"]
mod tests;
