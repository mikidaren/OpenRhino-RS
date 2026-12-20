//! Complete circular SSI certificate for a bounded coaxial revolution slice.
//!
//! A meridian is a single positive-weight Bezier curve in local (radius, 0,
//! axial-height) coordinates. Both supports cover a complete revolution. A
//! homogeneous radius-minus-support polynomial is subdivided exactly until
//! all open intervals have zero Bernstein sign variations. Only exactly
//! representable transverse dyadic roots are admitted; no sampled trace, tolerance snapping, closed solid, or face validation
//! is implied. A cone is supplied by its exact slope, not a rounded tan(angle).
use crate::brep::v2::{BrepV2Error, Curve3D, PCurve2D, ParameterRange, RigidPlacement};
use crate::NurbsCurve;
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};

const OP: &str = "boolean.coaxial_meridian";
const MAX_DEGREE: usize = 8;
const MAX_BISECTIONS: usize = 48;
const MAX_SUBDIVISION_NODES: usize = 4096;
type Result<T> = std::result::Result<T, BrepV2Error>;
fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn degenerate(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}
fn precision() -> BrepV2Error {
    unsupported("exact arithmetic or dyadic root budget exceeded")
}
fn add(a: f64, b: f64) -> Result<f64> {
    let s = a + b;
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    if a.is_finite() && b.is_finite() && s.is_finite() && small - (s - large) == 0. {
        Ok(s)
    } else {
        Err(precision())
    }
}
fn mul(a: f64, b: f64) -> Result<f64> {
    let p = a * b;
    if !a.is_finite() || !b.is_finite() || !p.is_finite() {
        return Err(precision());
    }
    if a == 0. || b == 0. {
        return Ok(0.);
    }
    // Residual underflow cannot be used as evidence of exact multiplication.
    if p.abs() < f64::MIN_POSITIVE * 18_014_398_509_481_984. || a.mul_add(b, -p) != 0. {
        Err(precision())
    } else {
        Ok(p)
    }
}
fn div(a: f64, b: f64) -> Result<f64> {
    if !a.is_finite() || !b.is_finite() || b == 0. {
        return Err(precision());
    }
    let q = a / b;
    if q.is_finite() && mul(q, b)? == a {
        Ok(q)
    } else {
        Err(precision())
    }
}
fn bezier(values: &[f64], t: f64) -> Result<f64> {
    let mut row = values.to_vec();
    let one_minus = add(1., -t)?;
    for n in (1..row.len()).rev() {
        for i in 0..n {
            row[i] = add(mul(one_minus, row[i])?, mul(t, row[i + 1])?)?;
        }
    }
    Ok(row[0])
}

/// An exact radius law in the common frame. Cone axial coordinates are *not*
/// the slant coordinate of an existing `Surface3D::Cone` chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CoaxialRadiusLaw {
    Cylinder {
        radius: f64,
    },
    Cone {
        apex_height: f64,
        radius_per_height: f64,
    },
}
impl CoaxialRadiusLaw {
    fn validate(self) -> Result<()> {
        match self {
            Self::Cylinder { radius } if radius.is_finite() && radius > 0. => Ok(()),
            Self::Cone {
                apex_height,
                radius_per_height,
            } if apex_height.is_finite()
                && radius_per_height.is_finite()
                && radius_per_height > 0. =>
            {
                Ok(())
            }
            _ => Err(unsupported(
                "support requires finite positive radius or cone slope",
            )),
        }
    }
    fn signed_radius(self, radius: f64, height: f64) -> Result<f64> {
        match self {
            Self::Cylinder { radius: target } => add(radius, -target),
            Self::Cone {
                apex_height,
                radius_per_height,
            } => add(radius, -mul(radius_per_height, add(height, -apex_height)?)?),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoaxialCrossing {
    InsideToOutside,
    OutsideToInside,
}

/// Fields are private: downstream code cannot forge a certificate by editing
/// its master or parameters. This certifies support intersection, not topology.
#[derive(Clone, Debug, PartialEq)]
pub struct CoaxialCircleSection {
    master: Curve3D,
    source_domain: ParameterRange,
    source_parameter: f64,
    normalized_parameter: f64,
    axial_height: f64,
    radius: f64,
    support: CoaxialRadiusLaw,
    crossing: CoaxialCrossing,
}
impl CoaxialCircleSection {
    pub fn master(&self) -> &Curve3D {
        &self.master
    }
    pub fn source_domain(&self) -> ParameterRange {
        self.source_domain
    }
    pub fn source_parameter(&self) -> f64 {
        self.source_parameter
    }
    pub fn normalized_parameter(&self) -> f64 {
        self.normalized_parameter
    }
    pub fn axial_height(&self) -> f64 {
        self.axial_height
    }
    pub fn radius(&self) -> f64 {
        self.radius
    }
    pub fn support(&self) -> CoaxialRadiusLaw {
        self.support
    }
    pub fn crossing(&self) -> CoaxialCrossing {
        self.crossing
    }
    /// Fixed meridian u, full revolution v. This is the revolution chart, not
    /// a claim about arbitrary rational tensor surface angular parameters.
    pub fn revolution_pcurve(&self) -> PCurve2D {
        PCurve2D::Line {
            start: [self.source_parameter, 0.],
            end: [self.source_parameter, TAU],
            domain: ParameterRange { min: 0., max: TAU },
        }
    }
}

fn frame_check(frame: Plane) -> Result<()> {
    RigidPlacement::try_from(frame)?;
    let mut used = [false; 3];
    for v in [frame.x_axis, frame.y_axis, frame.normal] {
        let a = [v.x, v.y, v.z];
        let Some(i) = (0..3).find(|&i| a[i].abs() == 1.) else {
            return Err(unsupported("requires an exact cardinal rigid frame"));
        };
        if used[i] || (0..3).any(|j| j != i && a[j] != 0.) {
            return Err(unsupported("requires an exact cardinal rigid frame"));
        }
        used[i] = true;
    }
    if frame.x_axis.cross(frame.y_axis) != frame.normal {
        return Err(unsupported("requires a right-handed frame"));
    }
    Ok(())
}

// Bernstein variation bound: ignoring zero coefficients, zero sign changes
// proves no roots in the open interval. A midpoint root is recorded once;
// its zero endpoint in each child is ignored by the variation count. Recursive
// exhaustion of all open child intervals proves no roots were dropped. No
// floating sign tolerance is used. A nonzero original derivative proves a
// recorded root is transverse. Non-dyadic or unresolved roots fail the budget.
fn variations(row: &[f64]) -> usize {
    let mut previous = None;
    let mut count = 0;
    for &value in row {
        if value == 0. {
            continue;
        }
        let positive = value > 0.;
        if previous.is_some_and(|p| p != positive) {
            count += 1;
        }
        previous = Some(positive);
    }
    count
}
fn bisect_coefficients(row: &[f64]) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut scratch = row.to_vec();
    let mut left = vec![scratch[0]];
    let mut right = vec![*scratch.last().unwrap()];
    for n in (1..row.len()).rev() {
        for i in 0..n {
            scratch[i] = mul(add(scratch[i], scratch[i + 1])?, 0.5)?;
        }
        left.push(scratch[0]);
        right.push(scratch[n - 1]);
    }
    right.reverse();
    Ok((left, right))
}
fn complete_transverse_roots(row: &[f64]) -> Result<Vec<(f64, bool)>> {
    if row.iter().all(|&x| x == 0.) {
        return Err(degenerate("coincident supports"));
    }
    if row[0] == 0. || *row.last().unwrap() == 0. {
        return Err(degenerate("meridian boundary contact"));
    }
    let derivative = row
        .windows(2)
        .map(|p| mul((row.len() - 1) as f64, add(p[1], -p[0])?))
        .collect::<Result<Vec<_>>>()?;
    let mut pending = vec![(row.to_vec(), 0., 1., 0usize)];
    let mut roots = Vec::new();
    let mut nodes = 0;
    while let Some((coefficients, lo, hi, depth)) = pending.pop() {
        nodes += 1;
        if nodes > MAX_SUBDIVISION_NODES {
            return Err(precision());
        }
        if variations(&coefficients) == 0 {
            continue;
        }
        if depth >= MAX_BISECTIONS {
            return Err(precision());
        }
        let t = mul(add(lo, hi)?, 0.5)?;
        if t <= lo || t >= hi {
            return Err(precision());
        }
        let (left, right) = bisect_coefficients(&coefficients)?;
        if *left.last().unwrap() == 0. {
            let d = bezier(&derivative, t)?;
            if d == 0. {
                return Err(degenerate("tangent meridian section"));
            }
            if bezier(row, t)? != 0. {
                return Err(precision());
            }
            roots.push((t, d > 0.));
            if roots.len() > row.len() - 1 {
                return Err(precision());
            }
        }
        pending.push((right, t, hi, depth + 1));
        pending.push((left, lo, t, depth + 1));
    }
    roots.sort_by(|a, b| a.0.total_cmp(&b.0));
    if roots.windows(2).any(|p| p[0].0 == p[1].0) {
        return Err(precision());
    }
    Ok(roots)
}

/// Compatibility entry requiring no more than one admitted complete circle.
/// Use `intersect_coaxial_meridian_all` when multiple circles are expected.
pub fn intersect_coaxial_meridian(
    meridian: &NurbsCurve,
    frame: Plane,
    support: CoaxialRadiusLaw,
    axial_domain: ParameterRange,
) -> Result<Option<CoaxialCircleSection>> {
    let mut sections = intersect_coaxial_meridian_all(meridian, frame, support, axial_domain)?;
    if sections.len() > 1 {
        return Err(unsupported(
            "multiple circles require the all-sections interface",
        ));
    }
    Ok(sections.pop())
}

/// Return every transverse complete-circle intersection, ordered in the authored
/// meridian parameter. Success certifies completeness on the whole source span,
/// then restricts results to the finite open axial interval. Unresolved roots,
/// tangencies or unrepresentable sections reject the entire operation.
pub fn intersect_coaxial_meridian_all(
    meridian: &NurbsCurve,
    frame: Plane,
    support: CoaxialRadiusLaw,
    axial_domain: ParameterRange,
) -> Result<Vec<CoaxialCircleSection>> {
    frame_check(frame)?;
    support.validate()?;
    if !axial_domain.min.is_finite()
        || !axial_domain.max.is_finite()
        || axial_domain.min >= axial_domain.max
    {
        return Err(unsupported("invalid finite axial domain"));
    }
    let n = meridian.degree;
    if meridian.closed
        || !(1..=MAX_DEGREE).contains(&n)
        || meridian.control_points.len() != n + 1
        || meridian.knots.len() != 2 * (n + 1)
    {
        return Err(unsupported("requires one bounded clamped Bezier meridian"));
    }
    let domain = ParameterRange {
        min: meridian.knots[0],
        max: meridian.knots[n + 1],
    };
    if !domain.min.is_finite()
        || !domain.max.is_finite()
        || domain.min >= domain.max
        || meridian.knots[..=n].iter().any(|&x| x != domain.min)
        || meridian.knots[n + 1..].iter().any(|&x| x != domain.max)
    {
        return Err(unsupported("invalid authored meridian domain"));
    }
    let mut numerator = Vec::with_capacity(n + 1);
    let mut weights = Vec::with_capacity(n + 1);
    let mut radii = Vec::with_capacity(n + 1);
    let mut heights = Vec::with_capacity(n + 1);
    for p in &meridian.control_points {
        if !p.weight.is_finite()
            || p.weight <= 0.
            || !p.pos.x.is_finite()
            || p.pos.x <= 0.
            || p.pos.y != 0.
            || !p.pos.z.is_finite()
        {
            return Err(unsupported(
                "requires positive radius and weight controls in the radial plane",
            ));
        }
        weights.push(p.weight);
        radii.push(mul(p.weight, p.pos.x)?);
        heights.push(mul(p.weight, p.pos.z)?);
        numerator.push(mul(p.weight, support.signed_radius(p.pos.x, p.pos.z)?)?);
    }
    let roots = complete_transverse_roots(&numerator)?;
    let mut sections = Vec::with_capacity(roots.len());
    for (t, increasing) in roots {
        let weight = bezier(&weights, t)?;
        let radius = div(bezier(&radii, t)?, weight)?;
        let height = div(bezier(&heights, t)?, weight)?;
        if radius <= 0. || support.signed_radius(radius, height)? != 0. {
            return Err(precision());
        }
        if height == axial_domain.min || height == axial_domain.max {
            return Err(degenerate("analytic axial boundary contact"));
        }
        if height < axial_domain.min || height > axial_domain.max {
            continue;
        }
        let u = add(domain.min, mul(t, add(domain.max, -domain.min)?)?)?;
        if u <= domain.min || u >= domain.max {
            return Err(precision());
        }
        let o = frame.origin;
        let a = frame.normal;
        let center = Vec3::new(
            add(o.x, mul(a.x, height)?)?,
            add(o.y, mul(a.y, height)?)?,
            add(o.z, mul(a.z, height)?)?,
        );
        let circle_frame = Plane {
            origin: center,
            ..frame
        };
        sections.push(CoaxialCircleSection {
            master: Curve3D::Circle {
                frame: circle_frame,
                radius,
            },
            source_domain: domain,
            source_parameter: u,
            normalized_parameter: t,
            axial_height: height,
            radius,
            support,
            crossing: if increasing {
                CoaxialCrossing::InsideToOutside
            } else {
                CoaxialCrossing::OutsideToInside
            },
        });
    }
    Ok(sections)
}

#[cfg(test)]
#[path = "coaxial_meridian_tests.rs"]
mod tests;
