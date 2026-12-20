//! Stored-control SPLINE payload of a public, already-plain DWG object.
//! ODA Open Design Specification for .dwg files, §20.4.40; the conditional
//! per-control BD weight and R2013+ mode tags agree with the LibreDWG SPLINE
//! record description. This module never reconstructs a fit-point spline.
use super::{Bits, DwgNativeError, DwgUnits, DwgVersion, Uns, R};
use tomo_nurbs::brep::v2::Curve3D;
use tomo_nurbs::{ControlPoint, NurbsCurve};

const MAX_DEGREE: usize = 16;
const MAX_CONTROLS: usize = 4096;

/// The original stored control representation. Knots and weights are
/// dimensionless parameters, not drawing distances. All XYZ controls and
/// tolerance metadata retain their original values in the source record.
#[derive(Debug, PartialEq)]
pub struct DwgSpline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub controls: Vec<[f64; 3]>,
    /// None precisely when the source weighted flag was not set.
    pub weights: Option<Vec<f64>>,
    pub closed: bool,
    pub rational: bool,
    /// Scenario 1 is the only admitted representation; periodic is always
    /// false and no fit point data is synthesized.
    pub spline_flags: Option<u32>,
    pub knot_parameter: Option<u32>,
    pub knot_tolerance: f64,
    pub control_tolerance: f64,
}

pub(super) fn read(
    r: &mut Bits<'_>,
    version: DwgVersion,
    array_budget: &mut usize,
) -> R<DwgSpline> {
    let scenario = r.bl()?;
    let (flags, knot_parameter) = if version == DwgVersion::R2010 {
        (None, None)
    } else {
        (Some(r.bl()?), Some(r.bl()?))
    };
    if scenario == 2 || flags.is_some_and(|f| f & 1 != 0) {
        return Err(Uns(
            "SPLINE fit-point representation has no stored control net",
        ));
    }
    if scenario != 1 || flags.is_some_and(|f| f & !15 != 0) {
        return Err(Uns("SPLINE unknown authored scenario or flags"));
    }
    if knot_parameter.is_some_and(|k| k != 15) {
        return Err(Uns("SPLINE requires the custom authored knot mode"));
    }
    let degree = usize::try_from(r.bl()?).map_err(|_| DwgNativeError::ResourceLimit)?;
    if !(1..=MAX_DEGREE).contains(&degree) {
        return Err(Uns("SPLINE degree outside supported control-net range"));
    }
    let rational = r.take(1)? != 0;
    let closed = r.take(1)? != 0;
    if r.take(1)? != 0 {
        return Err(Uns("SPLINE periodic control net"));
    }
    if flags.is_some_and(|f| (f & 4 != 0) != closed) {
        return Err(Uns("SPLINE inconsistent authored closure flags"));
    }
    let knot_tolerance = r.bd()?;
    let control_tolerance = r.bd()?;
    if knot_tolerance < 0. || control_tolerance < 0. {
        return Err(Uns("SPLINE invalid authored tolerance"));
    }
    let knots_len = usize::try_from(r.bl()?).map_err(|_| DwgNativeError::ResourceLimit)?;
    let controls_len = usize::try_from(r.bl()?).map_err(|_| DwgNativeError::ResourceLimit)?;
    let weighted = r.take(1)? != 0;
    if rational != weighted {
        return Err(Uns("SPLINE rational and stored-weight flags disagree"));
    }
    if controls_len > MAX_CONTROLS {
        return Err(DwgNativeError::ResourceLimit);
    }
    if controls_len <= degree || knots_len != controls_len + degree + 1 {
        return Err(Uns("SPLINE degree, knot and control counts disagree"));
    }
    // Every BD costs at least two bits, interleaved XYZ(+W) follows the knots.
    let cost = knots_len + controls_len * (3 + usize::from(weighted));
    if cost > *array_budget {
        return Err(DwgNativeError::ResourceLimit);
    }
    if cost * 2 > r.end - r.i {
        return Err(DwgNativeError::Malformed("truncated SPLINE arrays"));
    }
    *array_budget -= cost;
    let knots: Vec<_> = (0..knots_len).map(|_| r.bd()).collect::<R<_>>()?;
    certify_knots(&knots, degree, controls_len)?;
    let mut controls = Vec::with_capacity(controls_len);
    let mut weights = weighted.then(|| Vec::with_capacity(controls_len));
    for _ in 0..controls_len {
        controls.push([r.bd()?, r.bd()?, r.bd()?]);
        if let Some(weights) = &mut weights {
            let w = r.bd()?;
            if w <= 0. {
                return Err(Uns("SPLINE nonpositive authored rational weight"));
            }
            weights.push(w);
        }
    }
    if (controls.first() == controls.last()) != closed {
        return Err(Uns("SPLINE closure flags disagree with clamped endpoints"));
    }
    for i in degree..controls_len {
        if knots[i] != knots[i + 1] {
            let local = &controls[i - degree..=i];
            if local.iter().all(|p| *p == local[0]) {
                return Err(Uns("SPLINE constant active control span"));
            }
        }
    }
    Ok(DwgSpline {
        degree,
        knots,
        controls,
        weights,
        closed,
        rational,
        spline_flags: flags,
        knot_parameter,
        knot_tolerance,
        control_tolerance,
    })
}

fn certify_knots(knots: &[f64], p: usize, n: usize) -> R<()> {
    let (min, max) = (knots[p], knots[n]);
    if !(min < max && (max - min).is_finite())
        || knots[..=p].iter().any(|&u| u != min)
        || knots[n..].iter().any(|&u| u != max)
        || knots[p + 1] <= min
        || knots[n - 1] >= max
    {
        return Err(Uns("SPLINE requires exactly clamped, nonempty knot domain"));
    }
    let mut multi = 1;
    for pair in knots[p..=n].windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if b < a {
            return Err(Uns("SPLINE knot vector descends"));
        }
        if b == a {
            multi += 1;
            if multi > p {
                return Err(Uns("SPLINE excessive interior multiplicity"));
            }
        } else {
            multi = 1;
            // Reject distinct values that cannot be safely evaluated by
            // the existing knot basis without a reciprocal overflow.
            let gap = b - a;
            let mid = a + gap * 0.5;
            if !gap.recip().is_finite() || !(a < mid && mid < b) {
                return Err(Uns("SPLINE knot span outside stable evaluation range"));
            }
        }
    }
    Ok(())
}

pub(super) fn exact(raw: &DwgSpline, units: DwgUnits) -> R<Curve3D> {
    let controls = raw
        .controls
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let xyz = units.point(p)?;
            let weight = raw.weights.as_ref().map_or(1., |w| w[i]);
            // Conservative binary64 guard for the existing rational evaluator:
            // positive denominator above its near-zero fallback, and safe
            // homogeneous sums/product limits. Coordinates are reversible
            // under the same unit policy as the other native curve entities.
            if !(1e-100..=1e100).contains(&weight)
                || [xyz.x, xyz.y, xyz.z]
                    .into_iter()
                    .any(|x| x.abs() > 1e100 || (x != 0. && (x * weight).abs() < f64::MIN_POSITIVE))
            {
                return Err(Uns(
                    "SPLINE homogeneous control outside stable evaluation range",
                ));
            }
            Ok(ControlPoint::new(xyz, weight))
        })
        .collect::<R<Vec<_>>>()?;
    // No reduction, remapping of knots, normalization of weights, or sampled fit.
    let curve = NurbsCurve::new(raw.degree, raw.knots.clone(), controls, raw.closed)
        .map_err(|_| Uns("SPLINE control net rejected by exact NURBS kernel"))?;
    Ok(Curve3D::NurbsCurve { curve })
}
