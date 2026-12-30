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
        Surface3D::ExtrudedSurface { profile, displacement } => {
            // The full master curve hull plus the full occupied V sweep
            // bounds a trimmed wall, including a reversed reveal surface.
            let curve = curve_box(profile, budget)?;
            let offset = chart_range(f.domain.v, t)?;
            let d = xyz(*displacement);
            let component = |i: usize| curve[i].add(Interval::point(d[i])?.mul(offset)?);
            Some([component(0)?, component(1)?, component(2)?])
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
    if super::super::section_sweep::factored(b) {
        let aabb = super::super::spatial_bounds::factored_section_enclosure(b, t)?;
        return Some(std::array::from_fn(|i| Interval { lo: aabb.min[i], hi: aabb.max[i] }));
    }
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
    let arc_sweep = |body: &BrepBodyV2| body.faces.iter().any(|f| {
        matches!(f.surface, Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { .. } | Curve3D::Circle { .. }, ..
        })
    });
    let factored = super::super::section_sweep::factored(a) || super::super::section_sweep::factored(b);
    if !(factored || nurbs(a) && analytic(b) || nurbs(b) && analytic(a) || arc_sweep(a) || arc_sweep(b)) {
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

// Unlike the broad phase's intentionally inflated intervals, use an
// error-free residual for finite sums in this same-placement exact proof.
// Tangent bounds may coincide; no model-tolerance comparison is used.
fn add_exact_bounds(a: f64, b: f64) -> Option<Interval> {
    let sum = a + b;
    let from_b = sum - a;
    let error = (a - (sum - from_b)) + (b - from_b);
    if !error.is_finite() {
        return None;
    }
    Interval::new(
        if error < 0. { sum.next_down() } else { sum },
        if error > 0. { sum.next_up() } else { sum },
    )
}

fn sum_bounds(a: Interval, b: Interval) -> Option<Interval> {
    Interval::new(
        add_exact_bounds(a.lo, b.lo)?.lo,
        add_exact_bounds(a.hi, b.hi)?.hi,
    )
}

fn axis_scale(a: Interval, x: f64) -> Option<Interval> {
    match x {
        1. => Some(a),
        -1. => Interval::new(-a.hi, -a.lo),
        0. => Interval::point(0.),
        _ => {
            let endpoint = |v: f64| {
                if v == 0. {
                    return Interval::point(0.);
                }
                let q = v * x;
                Interval::new(q.next_down(), q.next_up())
            };
            Some(endpoint(a.lo)?.hull(endpoint(a.hi)?))
        }
    }
}

fn projected_trim(
    c: &super::super::PCurve2D,
    coord: usize,
) -> Option<Interval> {
    use super::super::PCurve2D::{Arc, Line, NurbsCurve};
    match c {
        Line { start, end, .. } => Interval::new(
            start[coord].min(end[coord]),
            start[coord].max(end[coord]),
        ),
        Arc { center, radius, .. } => {
            sum_bounds(Interval::point(center[coord])?, radial_range(*radius)?)
        }
        NurbsCurve { control_points, .. } => {
            let mut out: Option<Interval> = None;
            for cp in control_points {
                if !(cp.weight.is_finite() && cp.weight > 0.) {
                    return None;
                }
                let bound = Interval::point(cp.position[coord])?;
                out = Some(out.map_or(bound, |a| a.hull(bound)));
            }
            out
        }
    }
}

fn trim_span(
    face: &Face,
    rings: &[Vec<&super::super::PCurve2D>],
    coord: usize,
) -> Option<Interval> {
    let range = [face.domain.u, face.domain.v][coord];
    let mut domain = Interval::new(range.min, range.max)?;
    for c in rings.iter().flatten() {
        domain = domain.hull(projected_trim(c, coord)?);
    }
    Some(domain)
}

fn radial_axis(frame: Plane, axis: usize) -> Option<f64> {
    let n = xyz(frame.normal)[axis];
    (xyz(frame.x_axis)[axis] == 0. && xyz(frame.y_axis)[axis] == 0. && n.abs() == 1.)
        .then_some(n)
}

fn radial_projection(frame: Plane, axis: usize, radius: f64) -> Option<Interval> {
    let u = xyz(frame.x_axis)[axis].abs();
    let v = xyz(frame.y_axis)[axis].abs();
    match (u, v) {
        (0., 0.) => Interval::point(0.),
        (1., 0.) | (0., 1.) => radial_range(radius),
        _ => None,
    }
}

fn exact_axis_enclosure(body: &BrepBodyV2, axis: usize) -> Option<Interval> {
    if !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || body.faces.is_empty()
    {
        return None;
    }
    let mut hull: Option<Interval> = None;
    let mut add = |v: Interval| {
        hull = Some(hull.map_or(v, |old| old.hull(v)));
    };
    for f in &body.faces {
        // Include the *actual trim ranges*, not simply the declared face
        // domain. Read the directed curves from their authoritative owners.
        let rings = super::super::measure::trims(body, f).ok()?;
        let projected = match f.surface {
            Surface3D::Plane { frame } if f.outer_loop.is_some() => sum_bounds(
                sum_bounds(
                    Interval::point(xyz(frame.origin)[axis])?,
                    axis_scale(trim_span(f, &rings, 0)?, xyz(frame.x_axis)[axis])?,
                )?,
                axis_scale(trim_span(f, &rings, 1)?, xyz(frame.y_axis)[axis])?,
            )?,
            Surface3D::Cylinder { frame, radius } => sum_bounds(
                sum_bounds(
                    Interval::point(xyz(frame.origin)[axis])?,
                    radial_projection(frame, axis, radius)?,
                )?,
                axis_scale(trim_span(f, &rings, 1)?, xyz(frame.normal)[axis])?,
            )?,
            Surface3D::Cone { apex_frame: frame, .. } => sum_bounds(
                Interval::point(xyz(frame.origin)[axis])?,
                axis_scale(trim_span(f, &rings, 1)?, radial_axis(frame, axis)?)?,
            )?,
            Surface3D::Sphere { frame, radius } => {
                // Projection onto the sphere's local axial direction is
                // z0 + r sin(v), bounded independently of angular trims.
                radial_axis(frame, axis)?;
                sum_bounds(Interval::point(xyz(frame.origin)[axis])?, radial_range(radius)?)?
            }
            _ => return None,
        };
        add(projected);
    }

    // An accepted B-Rep owns model-space rails and vertices independently.
    // Including both prevents a tolerance-level discrepancy from being
    // mistaken for a separating plane at a contact.
    for e in &body.edges {
        let projected = match &e.curve {
            Curve3D::Line { start, end } => {
                Interval::point(xyz(*start)[axis])?.hull(Interval::point(xyz(*end)[axis])?)
            }
            Curve3D::Arc { frame, radius, .. } | Curve3D::Circle { frame, radius } => {
                sum_bounds(
                    Interval::point(xyz(frame.origin)[axis])?,
                    radial_projection(*frame, axis, *radius)?,
                )?
            }
            Curve3D::NurbsCurve { curve } => {
                let mut out: Option<Interval> = None;
                for c in &curve.control_points {
                    if !(c.weight.is_finite() && c.weight > 0.) {
                        return None;
                    }
                    let p = Interval::point(xyz(c.pos)[axis])?;
                    out = Some(out.map_or(p, |old| old.hull(p)));
                }
                out?
            }
            _ => return None,
        };
        add(projected);
    }
    for v in &body.vertices {
        add(Interval::point(xyz(v.position)[axis])?);
    }
    hull
}

/// For regularized Intersection and Difference, a shared exterior support
/// may contain boundary contact but never shared interior or removed mass.
/// The certificate is body-local, so a common world rotation/translation
/// cannot move the two independently rounded bounds across one another.
/// This is not a Union certificate: joining touching shells requires an
/// explicit seam/topology operation.
pub(super) fn certify_curved_disjoint_interiors(
    a: &BrepBodyV2,
    b: &BrepBodyV2,
    tolerance: f64,
) -> Result<bool, BrepV2Error> {
    let is_round = |body: &BrepBodyV2| {
        body.faces.iter().any(|f| {
            matches!(
                f.surface,
                Surface3D::Cylinder { .. } | Surface3D::Cone { .. } | Surface3D::Sphere { .. }
            )
        })
    };
    if a.placement != b.placement
        || !(is_round(a) || is_round(b))
        || [a, b].iter().any(|x| x.faces.len() > MAX_FACES || x.edges.len() > MAX_EDGES)
    {
        return Ok(false);
    }
    let separated = (0..3).any(|axis| {
        exact_axis_enclosure(a, axis)
            .zip(exact_axis_enclosure(b, axis))
            .is_some_and(|(l, r)| l.hi <= r.lo || r.hi <= l.lo)
    });
    if separated {
        validate::validate(a, tolerance)?;
        validate::validate(b, tolerance)?;
    }
    Ok(separated)
}

#[cfg(test)]
#[path = "mixed_separation_tests.rs"]
mod tests;
