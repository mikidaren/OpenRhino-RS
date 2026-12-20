//! Broad phase for distinct, certified curved solids. These are outward
//! enclosures, not their tight mass-property bounds. Disjoint enclosures prove
//! a Boolean identity; intersecting enclosures say nothing about the solids.
use super::super::{
    validate, BrepBodyV2, BrepV2Error, Curve3D, Face, ParameterRange, ShellKind, Surface3D,
};
use tomo_geom::{Plane, Vec3};

type Box3 = [Interval; 3];
const MAX_FACES: usize = 256;
const MAX_EDGES: usize = 4096;
const MAX_POINTS: usize = 65_536;

#[derive(Copy, Clone)]
struct Interval {
    lo: f64,
    hi: f64,
}

impl Interval {
    fn point(x: f64) -> Option<Self> {
        Self::new(x, x)
    }

    fn new(lo: f64, hi: f64) -> Option<Self> {
        (lo.is_finite() && hi.is_finite() && lo <= hi).then_some(Self { lo, hi })
    }

    fn add(self, b: Self) -> Option<Self> {
        // Handle exact zero directly, including zero frame components.
        if self.lo == 0. && self.hi == 0. {
            return Some(b);
        }
        if b.lo == 0. && b.hi == 0. {
            return Some(self);
        }
        Self::new((self.lo + b.lo).next_down(), (self.hi + b.hi).next_up())
    }

    fn mul(self, b: Self) -> Option<Self> {
        if self.lo == 0. && self.hi == 0. || b.lo == 0. && b.hi == 0. {
            return Self::point(0.);
        }
        let products = [
            self.lo * b.lo,
            self.lo * b.hi,
            self.hi * b.lo,
            self.hi * b.hi,
        ];
        if !products.into_iter().all(f64::is_finite) {
            return None;
        }
        Self::new(
            products
                .into_iter()
                .fold(f64::INFINITY, f64::min)
                .next_down(),
            products
                .into_iter()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        )
    }

    fn hull(self, b: Self) -> Self {
        Self {
            lo: self.lo.min(b.lo),
            hi: self.hi.max(b.hi),
        }
    }
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn point_box(p: Vec3) -> Option<Box3> {
    Some([
        Interval::point(p.x)?,
        Interval::point(p.y)?,
        Interval::point(p.z)?,
    ])
}

fn enclose(a: &mut Option<Box3>, b: Box3) {
    *a = Some(a.map_or(b, |old| std::array::from_fn(|i| old[i].hull(b[i]))));
}

fn hull_with_budget(ps: impl Iterator<Item = (Vec3, f64)>, budget: &mut usize) -> Option<Box3> {
    let mut out = None;
    for (p, weight) in ps {
        *budget = budget.checked_sub(1)?;
        if !weight.is_finite() || weight <= 0. {
            return None;
        }
        enclose(&mut out, point_box(p)?);
    }
    out
}

fn transform(frame: Plane, local: Box3) -> Option<Box3> {
    let mut out = point_box(frame.origin)?;
    let [x, y, z] = [frame.x_axis, frame.y_axis, frame.normal].map(xyz);
    for (i, row) in out.iter_mut().enumerate() {
        *row = row
            .add(local[0].mul(Interval::point(x[i])?)?)?
            .add(local[1].mul(Interval::point(y[i])?)?)?
            .add(local[2].mul(Interval::point(z[i])?)?)?;
    }
    Some(out)
}

fn chart_range(r: ParameterRange, t: f64) -> Option<Interval> {
    // Include the validator's permitted fit margin. Separating a chart
    // domain alone is not our final proof: the authoritative rails and
    // vertices are independently enclosed as well.
    if r.min >= r.max {
        return None;
    }
    Interval::new(r.min, r.max)?.add(Interval::new(-t, t)?)
}

fn radial_range(radius: f64) -> Option<Interval> {
    if radius <= 0. {
        return None;
    }
    Interval::new(-radius, radius)
}

fn surface_box(f: &Face, t: f64, budget: &mut usize) -> Option<Box3> {
    let zero = Interval::point(0.)?;
    match &f.surface {
        Surface3D::Plane { frame } => transform(
            *frame,
            [
                chart_range(f.domain.u, t)?,
                chart_range(f.domain.v, t)?,
                zero,
            ],
        ),
        Surface3D::Cylinder { frame, radius } => {
            let r = radial_range(*radius)?;
            transform(*frame, [r, r, chart_range(f.domain.v, t)?])
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } => {
            // On 0 < a <= 1 rad, sin(a) <= a and cos(a) >= 1-a²/2 >= 1/2.
            // Therefore 2a is an upper bound on tan(a), without trusting a
            // rounded transcendental at a separating tangency.
            if !(*semi_angle > 0. && *semi_angle <= 1.) {
                return None;
            }
            let z = chart_range(f.domain.v, t)?;
            let slope = Interval::point(*semi_angle)?.mul(Interval::point(2.)?)?;
            let extent = slope.mul(Interval::point(z.lo.abs().max(z.hi.abs()))?)?.hi;
            let r = radial_range(extent)?;
            transform(*apex_frame, [r, r, z])
        }
        Surface3D::NurbsSurface { surface } => {
            // Nonnegative basis × positive weights normalized by their sum:
            // every point is in the Euclidean control hull, even if trimmed.
            hull_with_budget(
                surface.control_points.iter().map(|c| (c.pos, c.weight)),
                budget,
            )
        }
        _ => None,
    }
}

fn curve_box(curve: &Curve3D, budget: &mut usize) -> Option<Box3> {
    let zero = Interval::point(0.)?;
    match curve {
        Curve3D::Line { start, end } => {
            hull_with_budget([(*start, 1.), (*end, 1.)].into_iter(), budget)
        }
        Curve3D::Arc { frame, radius, .. } | Curve3D::Circle { frame, radius } => {
            let r = radial_range(*radius)?;
            transform(*frame, [r, r, zero])
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => transform(
            *frame,
            [radial_range(*radius_x)?, radial_range(*radius_y)?, zero],
        ),
        Curve3D::NurbsCurve { curve } => hull_with_budget(
            curve.control_points.iter().map(|c| (c.pos, c.weight)),
            budget,
        ),
    }
}

fn enclosure(b: &BrepBodyV2, t: f64) -> Option<Box3> {
    if b.faces.is_empty()
        || b.faces.len() > MAX_FACES
        || b.edges.len() > MAX_EDGES
        || !matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer)
    {
        return None;
    }
    let mut budget = MAX_POINTS.checked_sub(b.vertices.len())?;
    let mut local = None;
    for f in &b.faces {
        enclose(&mut local, surface_box(f, t, &mut budget)?);
    }
    for e in &b.edges {
        enclose(&mut local, curve_box(&e.curve, &mut budget)?);
    }
    for v in &b.vertices {
        enclose(&mut local, point_box(v.position)?);
    }
    transform(b.placement.frame(), local?)
}

/// Strictly separated analytic and NURBS operands can retain identity on all
/// three Boolean operations, even in different placements. Unavailable
/// enclosures, touching/overlap candidates, and unsupported support families
/// return false. An apparent gap in a malformed body is never sufficient.
pub(super) fn certify_mixed_separation(
    a: &BrepBodyV2,
    b: &BrepBodyV2,
    tolerance: f64,
) -> Result<bool, BrepV2Error> {
    if !tolerance.is_finite()
        || tolerance <= 0.
        || a.faces.len() > MAX_FACES
        || b.faces.len() > MAX_FACES
    {
        return Ok(false);
    }
    fn nurbs(body: &BrepBodyV2) -> bool {
        body.faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
    }
    fn analytic(body: &BrepBodyV2) -> bool {
        body.faces.iter().any(|f| {
            matches!(
                f.surface,
                Surface3D::Cylinder { .. } | Surface3D::Cone { .. }
            )
        })
    }
    if !(nurbs(a) && analytic(b) || nurbs(b) && analytic(a)) {
        return Ok(false);
    }
    let (Some(pa), Some(pb)) = (enclosure(a, tolerance), enclosure(b, tolerance)) else {
        return Ok(false);
    };
    // A bounded solid lies inside the coordinate enclosure of its whole
    // boundary. Testing the lower gap (rounded down) cannot turn a tangent
    // or overlap into separation. An unrepresentable gap is not certified.
    let separated = pa.into_iter().zip(pb).any(|(x, y)| {
        let gap = (x.lo - y.hi).next_down().max((y.lo - x.hi).next_down());
        gap.is_finite() && gap > tolerance
    });
    if !separated {
        return Ok(false);
    }
    validate::validate(a, tolerance)?;
    validate::validate(b, tolerance)?;
    Ok(true)
}

#[cfg(test)]
#[path = "mixed_separation_tests.rs"]
mod tests;
