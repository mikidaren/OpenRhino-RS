//! Equal *length*, never equal NURBS parameter or equal render-chord length.
//! Keep the historical linear/circular formulas. Other rational supports
//! integrate the native parametric speed and invert physical, not parametric,
//! distance. Numerical error estimates are not an algebraic length proof.
use super::*;
use crate::{basis::ders_basis_funs, brep::v2::stable_angle, curve::ControlPoint};
use std::f64::consts::{FRAC_PI_2, TAU};
use tomo_geom::Plane;

enum Support<'a> {
    Chain(Vec<Vec3>, Vec<f64>),
    Integrated(Vec<ParamSpan<'a>>, Vec<DistancePanel>),
    Circular {
        frame: Plane,
        radius: f64,
        lo: f64,
        hi: f64,
    },
}
fn max_coord(p: Vec3) -> f64 {
    p.x.abs().max(p.y.abs()).max(p.z.abs())
}
fn err_bound(scale: f64, ops: usize) -> Result<()> {
    if !scale.is_finite() || scale * (ops as f64) * f64::EPSILON > GEOMETRY_TOLERANCE {
        return Err(unsupported(
            "Divide coordinate or length precision is outside the model tolerance",
        ));
    }
    Ok(())
}
fn extent(v: Vec3) -> f64 {
    let s = max_coord(v);
    if s == 0. {
        return 0.;
    }
    let (x, y, z) = (v.x / s, v.y / s, v.z / s);
    s * (x * x + y * y + z * z).sqrt()
}
fn linear_chain(p: Vec<Vec3>, closed: bool) -> Result<(Support<'static>, f64, bool)> {
    let mut sum = 0.;
    let mut correction = 0.;
    let mut ends = Vec::with_capacity(p.len());
    for pair in p.windows(2) {
        let n = extent(pair[1] - pair[0]);
        if !n.is_finite() || n <= GEOMETRY_TOLERANCE {
            return Err(bad("invalid or collapsed division span"));
        }
        let y = n - correction;
        let next = sum + y;
        correction = (next - sum) - y;
        if !next.is_finite() || next <= sum {
            return Err(bad("unrepresentable cumulative length"));
        }
        sum = next;
        ends.push(sum);
    }
    Ok((Support::Chain(p, ends), sum, closed))
}
fn support<'a>(c: &'a Curve3D, work: &mut Work) -> Result<(Support<'a>, f64, bool)> {
    match c{
        Curve3D::Line{start,end}=>linear_chain(vec![*start,*end],false),
        Curve3D::NurbsCurve{curve:n} if check_poly(n)=>linear_chain(n.control_points.iter().map(|p|p.pos).collect(),n.closed),
        Curve3D::Arc{..}|Curve3D::Circle{..}=>{
            let (frame,radius,lo,hi,closed)=match c{
                Curve3D::Arc{frame,radius,angles} => (*frame,*radius,angles.min,angles.max,false),
                Curve3D::Circle{frame,radius} =>(*frame,*radius,0.,TAU,true),
                _=>return Err(bad("unreachable circular support"))
            };
            let sweep = hi - lo;
            let len = sweep * radius;
            if !(0. < sweep && sweep <= TAU && len.is_finite() && len > GEOMETRY_TOLERANCE) {
                return Err(bad("invalid circular support length"));
            }
            Ok((Support::Circular{frame,radius,lo,hi},len,closed||sweep==TAU))
        }
        Curve3D::NurbsCurve { curve } => {
            let p = curve.degree;
            let mut spans = Vec::new();
            for i in p..curve.control_points.len() {
                if curve.knots[i] >= curve.knots[i + 1] {
                    continue;
                }
                let knots = &curve.knots[i - p..=i + p + 1];
                let controls = &curve.control_points[i - p..=i];
                spans.push(ParamSpan::rational(knots, controls, false)?);
                spans.push(ParamSpan::rational(knots, controls, true)?);
            }
            integrated(spans, curve.closed, work)
        }
        Curve3D::Ellipse { frame, radius_x, radius_y } => integrated(
            (0..4).map(|quarter| ParamSpan::Ellipse {
                frame: *frame, rx: *radius_x, ry: *radius_y, quarter,
            }).collect(),
            true,
            work,
        ),
    }
}
/// Deterministic sin/cos on at most two principal turns. Range reduction puts
/// |x| <= pi/4; after 12 Taylor terms the omitted term is < 2e-29. The
/// canonical circle quadrants retain exact axes; placed stations are checked
/// after evaluation.
fn unit_angle(a: f64) -> (f64, f64) {
    let i = (a / FRAC_PI_2).round() as i32;
    let x = a - i as f64 * FRAC_PI_2;
    let (mut sin, mut cos, mut st, mut ct) = (x, 1., x, 1.);
    let neg = -x * x;
    for k in 1..=12 {
        let n = 2. * (k as f64);
        st *= neg / (n * (n + 1.));
        ct *= neg / ((n - 1.) * n);
        sin += st;
        cos += ct;
    }
    match i.rem_euclid(4) {
        0 => (cos, sin),
        1 => (-sin, cos),
        2 => (-cos, -sin),
        _ => (sin, -cos),
    }
}
/// Reduce the authored phase with the low part of mathematical 2π. A
/// plain remainder by its rounded binary64 value drifts at large phases.
fn circular_phase(angle: f64) -> (f64, f64) {
    const TAU_TAIL: f64 = 2.4492935982947064e-16;
    let turns = (angle / TAU).round();
    let reduced = (-turns).mul_add(TAU_TAIL, (-turns).mul_add(TAU, angle));
    let (s, c) = stable_angle::sin_cos(reduced);
    (c, s)
}

fn circular_point(frame: Plane, radius: f64, lo: f64, hi: f64, at: f64, total: f64) -> Result<Vec3> {
    let advance = (hi - lo) * (at / total);
    let (x, y) = if lo == 0. && hi == TAU {
        unit_angle(advance)
    } else if at == 0. {
        circular_phase(lo)
    } else if at == total {
        circular_phase(hi)
    } else {
        // The station is a physical advance on the authored support. Adding
        // it to a large absolute phase first can swallow several whole nodes.
        let (c, s) = circular_phase(lo);
        let (dy, dx) = stable_angle::sin_cos(advance);
        (c.mul_add(dx, -s * dy), s.mul_add(dx, c * dy))
    };
    let x = frame.x_axis * (radius * x);
    let y = frame.y_axis * (radius * y);
    let shifted = frame.origin + x;
    let world = shifted + y;
    let lost = |a: Vec3, b: Vec3, sum: Vec3| {
        let tail = sum - a;
        (a - (sum - tail)) + (b - tail)
    };
    let residual = lost(frame.origin, x, shifted) + lost(shifted, y, world);
    // Test the actual written point. Translation alone is not evidence
    // of lost precision, and a swallowed offset fails even at a cardinal.
    if !(extent(residual) <= GEOMETRY_TOLERANCE
        && (extent(world - frame.origin) - radius).abs() <= GEOMETRY_TOLERANCE)
    {
        return Err(unsupported("Divide circular station cannot be represented at this location"));
    }
    Ok(world)
}

fn point(s: &Support<'_>, at: f64, total: f64, work: &mut Work) -> Result<Vec3> {
    let p = match s {
        Support::Chain(p, ends) => {
            if at == 0. {
                return Ok(p[0]);
            }
            if at == total {
                return Ok(*p.last().ok_or_else(|| bad("empty divide chain"))?);
            }
            let i = ends.partition_point(|&v| v < at);
            let next = ends.get(i).ok_or_else(|| bad("division beyond curve"))?;
            if *next == at {
                return Ok(p[i + 1]);
            }
            let prev = if i == 0 { 0. } else { ends[i - 1] };
            let station = at - prev;
            let u = station / (*next - prev);
            let anchor = p[i];
            let offset = (p[i + 1] - anchor) * u;
            let world = anchor + offset;
            let placed = world - anchor;
            // Translation is harmless when the actual station round-trips.
            // Check displacement and physical length, not world magnitude.
            if !(extent(placed - offset) <= GEOMETRY_TOLERANCE
                && (extent(placed) - station).abs() <= GEOMETRY_TOLERANCE)
            {
                return Err(unsupported("Divide station cannot be represented at this location"));
            }
            world
        }
        Support::Integrated(spans, panels) => {
            let i = panels.partition_point(|p| p.end < at);
            let panel = &panels[i];
            let prev = if i == 0 { 0. } else { panels[i - 1].end };
            let span = &spans[panel.span];
            let reversed = span.reflected();
            let t = if at == prev {
                if reversed { panel.hi } else { panel.lo }
            } else if at == panel.end {
                if reversed { panel.lo } else { panel.hi }
            } else {
                let local_distance = if reversed { panel.end - at } else { at - prev };
                parameter_at(span, panel, local_distance, panel.end - prev, work)?
            };
            span.position(t)?
        }
        Support::Circular { frame, radius, lo, hi } =>
            circular_point(*frame, *radius, *lo, *hi, at, total)?,
    };
    checked_point(p)?;
    Ok(p)
}
struct StationBudget {
    remaining: usize,
    max_segments: Option<u32>,
    exhausted: &'static str,
}

impl Curve3D {
    /// Measure the authored curve in metres without sampling any display chords.
    /// Linear/circular supports use formulas; other rational supports use the
    /// same model-tolerance derivative integral and budget as native Divide.
    pub fn station_arc_length(&self) -> Result<f64> {
        if let Self::NurbsCurve { curve } = self {
            curve.validate().map_err(|error| bad(&error.to_string()))?;
            let n = curve.control_points.len();
            // A continuous clamped degree-one rational span covers the
            // straight segment once for any positive endpoint weights. Its
            // knots and rational parameter speed do not affect that length.
            if curve.degree == 1
                && curve.knots[0] == curve.knots[1]
                && curve.knots[n] == curve.knots[n+1]
                && curve.knots[1..=n].windows(2).all(|pair| pair[0] < pair[1])
                && (!curve.closed || curve.control_points[0].pos == curve.control_points[n-1].pos)
            {
                let mut sum = CompensatedSum::default();
                for pair in curve.control_points.windows(2) {
                    sum.add(extent(pair[1].pos - pair[0].pos));
                }
                if sum.value.is_finite() && sum.value > 0. {
                    return Ok(sum.value);
                }
                return Err(bad("curve length is zero or not representable in metres"));
            }
        } else if let Self::Arc { frame, .. } | Self::Circle { frame, .. } | Self::Ellipse { frame, .. } = self {
            RigidPlacement::try_from(*frame).map_err(BrepV2Error::from)?;
        }
        support(self, &mut Work(2_000_000)).map(|(_, metres, _)| metres)
    }

    /// Divide the authored support into equal arc-length segments without
    /// using a display curve, assigning entity IDs, or changing a document.
    /// Open curves include both endpoints when requested; a closed curve
    /// emits its seam once. The caller chooses its data budget independently
    /// of the CAD point-batch write limit.
    pub fn divide_points_by_count(
        &self,
        segments: u32,
        include_ends: bool,
        max_stations: usize,
    ) -> Result<Vec<Vec3>> {
        if let Self::NurbsCurve { curve } = self {
            curve.validate().map_err(|error| bad(&error.to_string()))?;
        }
        stations(
            self,
            &ArchitectDivisionV2::Count { segments },
            include_ends,
            StationBudget {
                remaining: max_stations,
                max_segments: None,
                exhausted: "Divide exceeds the requested station budget",
            },
        )
    }
}

pub(super) fn nodes(
    curve: &Curve3D,
    division: &ArchitectDivisionV2,
    mark: bool,
    remaining: usize,
) -> Result<Vec<Vec3>> {
    stations(
        curve,
        division,
        mark,
        StationBudget {
            remaining,
            max_segments: Some(257),
            exhausted: "Divide cannot generate more than 256 points in one batch",
        },
    )
}

fn stations(
    curve: &Curve3D,
    division: &ArchitectDivisionV2,
    mark: bool,
    budget: StationBudget,
) -> Result<Vec<Vec3>> {
    let mut work = Work(2_000_000);
    let (s, total, closed) = support(curve, &mut work)?;
    let mut stations = Vec::with_capacity(budget.remaining.min(32));
    let mut add = |x: f64| -> Result<()> {
        if stations.len() >= budget.remaining {
            return Err(bad(budget.exhausted));
        }
        if stations
            .last()
            .is_some_and(|p: &f64| x - *p <= GEOMETRY_TOLERANCE)
        {
            return Err(bad("adjacent division stations are below model tolerance"));
        }
        stations.push(x);
        Ok(())
    };
    if mark {
        add(0.)?;
    }
    match *division {
        ArchitectDivisionV2::Count { segments: n } => {
            if n == 0 || budget.max_segments.is_some_and(|max| n > max)
                || total / (n as f64) <= GEOMETRY_TOLERANCE
            {
                return Err(bad("unsupported count or sub-tolerance segment length"));
            }
            for j in 1..n {
                add(total * (j as f64 / n as f64))?;
            }
        }
        ArchitectDivisionV2::Length { spacing } => {
            if !spacing.is_finite() || spacing <= GEOMETRY_TOLERANCE {
                return Err(bad("expected positive spacing above model tolerance"));
            }
            // Compare in station space, and never emit a second periodic seam.
            // A near-coincident last station is the endpoint, not an extra node.
            for j in 1..=257 {
                let d = spacing * j as f64;
                if d >= total || total - d <= GEOMETRY_TOLERANCE {
                    break;
                }
                add(d)?;
            }
        }
    }
    if mark && !closed {
        add(total)?;
    }
    stations.into_iter().map(|t| point(&s, t, total, &mut work)).collect()
}

// Reserve the remainder of the 1 nm model budget for accumulated length,
// inversion, and rounding the resulting station back to world coordinates.
const LENGTH_TOL: f64 = GEOMETRY_TOLERANCE / 16.;

struct Work(usize);
impl Work {
    fn sample(&mut self, span: &ParamSpan<'_>, t: f64) -> Result<Sample> {
        self.0 = self.0.checked_sub(1).ok_or_else(|| unsupported(
            "Divide arc-length integration did not converge within the evaluation budget",
        ))?;
        span.sample(t)
    }
}

enum ParamSpan<'a> {
    Rational {
        knots: Vec<f64>,
        controls: &'a [ControlPoint],
        origin: Vec3,
        weight_scale: f64,
        reflected: bool,
    },
    Ellipse { frame: Plane, rx: f64, ry: f64, quarter: usize },
}

struct Sample {
    point: Vec3, // relative to the span anchor
    speed: f64,
    w: f64,
}

impl<'a> ParamSpan<'a> {
    fn rational(knots: &[f64], controls: &'a [ControlPoint], reflected: bool) -> Result<Self> {
        let p = controls.len() - 1;
        let left = knots[p];
        let right = knots[p + 1];
        let width = right - left;
        // Evaluate each half from its nearest original endpoint. For the
        // second half, reflect the knot/control basis itself, not the sampled
        // parameter: 1 - t would again lose resolution near the far knot.
        let knots: Vec<_> = if reflected {
            knots.iter().rev().map(|&k| (right - k) / width).collect()
        } else {
            knots.iter().map(|&k| (k - left) / width).collect()
        };
        if !knots.iter().all(|k| k.is_finite()) {
            return Err(unsupported("Divide knot spacing is not representable at model precision"));
        }
        let weight_scale = controls.iter().map(|p| p.weight).fold(0., f64::max);
        let origin = controls[if reflected { p } else { 0 }].pos;
        Ok(Self::Rational { knots, controls, origin, weight_scale, reflected })
    }

    fn reflected(&self) -> bool {
        matches!(self, Self::Rational { reflected: true, .. })
    }

    fn limit(&self) -> f64 {
        match self {
            Self::Rational { .. } => 0.5,
            Self::Ellipse { .. } => 1.,
        }
    }

    fn authored_ends(&self) -> [f64; 2] {
        if self.reflected() { [self.limit(), 0.] } else { [0., self.limit()] }
    }

    fn sample(&self, t: f64) -> Result<Sample> {
        let sample = match self {
            Self::Rational { knots, controls, origin, weight_scale, reflected } => {
                let p = controls.len() - 1;
                let basis = ders_basis_funs(p, t, p, 1, knots);
                let pole = |i| &controls[if *reflected { p - i } else { i }];
                let mut w = 0.;
                let mut numerator = Vec3::zero();
                for (i, &n) in basis[0].iter().enumerate() {
                    let cp = pole(i);
                    let q = n * (cp.weight / weight_scale);
                    w += q;
                    numerator = numerator + (cp.pos - *origin) * q;
                }
                if !(w > 0. && w.is_finite()) {
                    return Err(unsupported("Divide rational denominator is not representable"));
                }
                let point = numerator * (1. / w);
                let mut derivative = Vec3::zero();
                for (i, &n) in basis[1].iter().enumerate() {
                    let cp = pole(i);
                    // Quotient rule, centered on the evaluated point: this
                    // avoids subtracting two large homogeneous derivatives.
                    derivative = derivative + ((cp.pos - *origin) - point) * (n * (cp.weight / weight_scale));
                }
                Sample { point, speed: extent(derivative * (1. / w)), w }
            }
            Self::Ellipse { frame, rx, ry, quarter } => {
                let (x,y) = unit_angle((*quarter as f64 + t) * FRAC_PI_2);
                Sample {
                    point: frame.x_axis * (rx * x) + frame.y_axis * (ry * y),
                    speed: FRAC_PI_2 * (rx * y).hypot(ry * x),
                    w: 1.,
                }
            }
        };
        checked_point(sample.point)?;
        if !sample.speed.is_finite() {
            return Err(unsupported("Divide parametric speed is not representable"));
        }
        Ok(sample)
    }

    fn origin(&self) -> Vec3 {
        match self {
            Self::Rational { origin, .. } => *origin,
            Self::Ellipse { frame, .. } => frame.origin,
        }
    }

    fn position(&self, t: f64) -> Result<Vec3> {
        let origin = self.origin();
        let local = self.sample(t)?.point;
        let world = origin + local;
        if !(extent((world - origin) - local) <= GEOMETRY_TOLERANCE / 4.) {
            return Err(unsupported("Divide station cannot be represented at this location"));
        }
        Ok(world)
    }

    fn initial_panels(&self) -> usize {
        // Higher polynomial degrees get independent interior estimates even
        // if one quadrature pair happens to agree on the entire knot span.
        match self {
            Self::Rational { controls, .. } => controls.len().div_ceil(16),
            Self::Ellipse { .. } => 1,
        }
    }
}

// Embedded Gauss (7) and Kronrod (15) rules, abscissae/weights from
// QUADPACK DQK15. Integration is over analytic speed, not display chords.
const ABSCISSAE: [f64; 8] = [
    0.9914553711208126, 0.9491079123427585, 0.8648644233597691, 0.7415311855993945,
    0.5860872354676911, 0.4058451513773972, 0.20778495500789847, 0.,
];
const KRONROD: [f64; 8] = [
    0.022935322010529224, 0.06309209262997855, 0.10479001032225018, 0.14065325971552592,
    0.1690047266392679, 0.1903505780647854, 0.20443294007529889, 0.20948214108472782,
];
const GAUSS: [f64; 4] = [0.1294849661688697, 0.27970539148927667, 0.3818300505051189, 0.4179591836734694];

#[derive(Clone, Copy)]
struct Estimate {
    length: f64,
    error: f64,
    resolved_weight: bool,
}

fn estimate(span: &ParamSpan<'_>, a: f64, b: f64, work: &mut Work) -> Result<Estimate> {
    let half = (b - a) * 0.5;
    let mid = a + half;
    let begin = work.sample(span, a)?;
    let end = work.sample(span, b)?;
    let middle = work.sample(span, mid)?;
    let mut min_w = begin.w.min(end.w).min(middle.w);
    let mut max_w = begin.w.max(end.w).max(middle.w);
    let mut k = middle.speed * KRONROD[7];
    let mut g = middle.speed * GAUSS[3];
    let mut speeds = [[0.; 2]; 7];
    for i in 0..7 {
        let dt = ABSCISSAE[i] * half;
        let left = work.sample(span, mid - dt)?;
        let right = work.sample(span, mid + dt)?;
        min_w = min_w.min(left.w).min(right.w);
        max_w = max_w.max(left.w).max(right.w);
        speeds[i] = [left.speed, right.speed];
        let pair = left.speed + right.speed;
        k += KRONROD[i] * pair;
        if i % 2 == 1 {
            g += GAUSS[i / 2] * pair;
        }
    }
    let mean = k * 0.5;
    let mut variation = KRONROD[7] * (middle.speed - mean).abs();
    for (i, [left, right]) in speeds.into_iter().enumerate() {
        variation += KRONROD[i] * ((left - mean).abs() + (right - mean).abs());
    }
    let length = k * half;
    let difference = (k - g).abs() * half;
    let variation = variation * half;
    let adjusted = if variation > 0. && difference > 0. {
        let ratio = 200. * (difference / variation);
        variation * (ratio * ratio.sqrt()).min(1.)
    } else { 0. };
    let chord = extent(end.point - begin.point);
    let error = difference.max(adjusted).max(chord - length);
    if !length.is_finite() || !error.is_finite() {
        return Err(unsupported("Divide arc length is not representable"));
    }
    // A high endpoint weight contrast can hide a narrow rational boundary
    // layer from both interior rules. Refine it rather than declaring
    // convergence from their agreement.
    Ok(Estimate { length, error, resolved_weight: max_w <= 8. * min_w })
}

fn integrate(
    span: &ParamSpan<'_>,
    lo: f64,
    hi: f64,
    tolerance: f64,
    work: &mut Work,
    mut accept: impl FnMut(f64, f64, f64),
) -> Result<()> {
    let n = span.initial_panels();
    let mut stack = Vec::with_capacity(n);
    for j in (0..n).rev() {
        let a = lo + (hi - lo) * (j as f64 / n as f64);
        let b = if j + 1 == n { hi } else { lo + (hi - lo) * ((j + 1) as f64 / n as f64) };
        stack.push((a, b, tolerance / n as f64, estimate(span, a, b, work)?));
    }
    while let Some((a, b, tol, current)) = stack.pop() {
        if current.resolved_weight && current.error <= tol {
            accept(a, b, current.length);
            continue;
        }
        let mid = a + (b - a) * 0.5;
        if !(a < mid && mid < b) {
            return Err(unsupported("Divide arc length is unresolved at parameter precision"));
        }
        let left = estimate(span, a, mid, work)?;
        let right = estimate(span, mid, b, work)?;
        let sum = left.length + right.length;
        // Allocate most of the remaining error to the child that carries
        // most arc length, rather than penalize a short parameter interval.
        let fraction = if sum > 0. { (left.length / sum).clamp(0.01, 0.99) } else { 0.5 };
        let left_tol = tol * fraction;
        stack.push((mid, b, tol - left_tol, right));
        stack.push((a, mid, left_tol, left));
    }
    Ok(())
}

struct DistancePanel {
    span: usize,
    lo: f64,
    hi: f64,
    end: f64,
}

#[derive(Default)]
struct CompensatedSum {
    value: f64,
    correction: f64,
}
impl CompensatedSum {
    fn add(&mut self, value: f64) {
        let term = value - self.correction;
        let next = self.value + term;
        self.correction = (next - self.value) - term;
        self.value = next;
    }
}

fn integrated<'a>(spans: Vec<ParamSpan<'a>>, closed: bool, work: &mut Work) -> Result<(Support<'a>, f64, bool)> {
    let joins = spans.iter().zip(spans.iter().skip(1));
    for (a, b) in joins.chain(spans.last().zip(spans.first()).filter(|_| closed)) {
        let end = work.sample(a, a.authored_ends()[1])?.point;
        let start = work.sample(b, b.authored_ends()[0])?.point;
        if !(extent((a.origin() - b.origin()) + (end - start)) <= GEOMETRY_TOLERANCE) {
            return Err(unsupported("Divide requires a continuous curve"));
        }
    }
    let tolerance = LENGTH_TOL / spans.len().max(1) as f64;
    let mut panels: Vec<DistancePanel> = Vec::with_capacity(spans.len());
    let mut total = CompensatedSum::default();
    let mut reflected_panels = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        let mut record = |lo, hi, length| {
            total.add(length);
            if total.value > panels.last().map_or(0., |p| p.end) {
                panels.push(DistancePanel { span: i, lo, hi, end: total.value });
            }
        };
        if span.reflected() {
            // The integrator visits increasing local parameters. The caller
            // still travels from the authored start to the authored end.
            integrate(span, 0., span.limit(), tolerance, work, |lo, hi, length| {
                reflected_panels.push((lo, hi, length));
            })?;
            for (lo, hi, length) in reflected_panels.drain(..).rev() {
                record(lo, hi, length);
            }
        } else {
            integrate(span, 0., span.limit(), tolerance, work, record)?;
        }
    }
    // Binary64 accumulation must leave room for the integration and
    // inversion budgets, even on very long curves.
    err_bound(total.value, 8)?;
    if total.value <= GEOMETRY_TOLERANCE {
        return Err(bad("Divide requires a noncollapsed curve"));
    }
    Ok((Support::Integrated(spans, panels), total.value, closed))
}

fn parameter_at(span: &ParamSpan<'_>, panel: &DistancePanel, target: f64, span_length: f64, work: &mut Work) -> Result<f64> {
    let (mut lo, mut hi) = (panel.lo, panel.hi);
    let (mut below, mut above) = (0., span_length);
    loop {
        let mid = lo + (hi - lo) * 0.5;
        if above - below <= 4. * LENGTH_TOL {
            return Ok(mid);
        }
        if !(lo < mid && mid < hi) {
            return Err(unsupported("Divide station cannot be resolved at parameter precision"));
        }
        // Reuse accepted panels and integrate only the remaining local
        // length from this panel's left endpoint. No reintegration of old
        // spans or boundary layers for every station.
        let mut length = CompensatedSum::default();
        integrate(span, panel.lo, mid, LENGTH_TOL, work, |_, _, value| length.add(value))?;
        let at = length.value;
        if (at - target).abs() <= LENGTH_TOL {
            return Ok(mid);
        }
        if at < target { lo = mid; below = at; } else { hi = mid; above = at; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn p(x: f64) -> Vec3 {
        Vec3::new(x, 0., 0.)
    }

    #[test]
    fn measure_native_weighted_nonuniform_line_spans_independent_of_parameters() {
        let curve = crate::NurbsCurve::new(
            1, vec![2.,2.,3.,7.,7.],
            vec![
                ControlPoint::new(Vec3::zero(),2.),
                ControlPoint::new(Vec3::new(3.,0.,0.),3.),
                ControlPoint::new(Vec3::new(3.,4.,0.),5.),
            ],
            false,
        ).unwrap();
        assert_eq!((Curve3D::NurbsCurve {curve: curve.clone()}).station_arc_length().unwrap(),7.);
        assert_eq!((Curve3D::NurbsCurve {curve: curve.reverse()}).station_arc_length().unwrap(),7.);
    }

    #[test]
    fn measure_native_linear_curve_ignores_a_zero_span_but_not_a_collapsed_entity() {
        let corner = Vec3::new(3.,0.,0.);
        let end = Vec3::new(3.,4.,0.);
        let make = |points: [Vec3; 4]| Curve3D::NurbsCurve {
            curve: crate::NurbsCurve::new(1, vec![2.,2.,3.,4.,9.,9.],
                points.into_iter().zip([1.,2.,3.,5.]).map(|(p,w)| ControlPoint::new(p,w)).collect(),
                false,
            ).unwrap()
        };
        assert_eq!(make([Vec3::zero(),corner,corner,end]).station_arc_length().unwrap(),7.);
        assert!(make([corner;4]).station_arc_length().unwrap_err().to_string().contains("zero"));
    }

    #[test]
    fn measure_authored_rational_quarter_circle_uses_its_geometry_not_its_display() {
        let curve = crate::NurbsCurve::new(
            2, vec![2.,2.,2.,7.,7.,7.],
            vec![
                ControlPoint::new(Vec3::new(2.,0.,0.),1.),
                ControlPoint::new(Vec3::new(2.,2.,0.),std::f64::consts::FRAC_1_SQRT_2),
                ControlPoint::new(Vec3::new(0.,2.,0.),1.),
            ],
            false,
        ).unwrap();
        for curve in [curve.clone(),curve.reverse()] {
            let metres = (Curve3D::NurbsCurve {curve}).station_arc_length().unwrap();
            assert!((metres-std::f64::consts::PI).abs() <= GEOMETRY_TOLERANCE);
        }
    }

    #[test]
    fn divide_analytic_arc_uses_local_sweep_at_unwrapped_phases() {
        use crate::brep::v2::ParameterRange;
        let frame = Plane {
            origin: Vec3::new(13., -4., 7.),
            x_axis: Vec3::new(1., 0., 0.),
            y_axis: Vec3::new(0., 0.6, 0.8),
            normal: Vec3::new(0., -0.8, 0.6),
        };
        for (lo, sweep, count) in [(TAU + 1., 1., 4), (1e15 + 0.125, 0.125, 4),
                                   (-1e15 - 0.125, 0.125, 4)] {
            let arc = Curve3D::Arc { frame, radius: 4., angles: ParameterRange { min:lo, max:lo+sweep } };
            let (s, c) = lo.sin_cos();
            let at = |delta: f64| {
                let (sy, cx) = delta.sin_cos();
                frame.point_at(4. * (c * cx - s * sy), 4. * (s * cx + c * sy))
            };
            let pts = nodes(&arc, &ArchitectDivisionV2::Count { segments:count }, true, 256).unwrap();
            assert_eq!(pts.len(), count as usize + 1);
            for (i, &actual) in pts.iter().enumerate() {
                let expected = at(sweep * (i as f64 / count as f64));
                assert!(actual.distance(expected) <= GEOMETRY_TOLERANCE, "{actual:?} != {expected:?}");
            }
            assert!(pts.windows(2).all(|pair| pair[0] != pair[1]));
        }
        let lo = TAU + 1.;
        let arc = Curve3D::Arc { frame, radius: 4., angles: ParameterRange { min:lo, max:lo+1. } };
        let pts = nodes(&arc, &ArchitectDivisionV2::Length { spacing:0.7 }, true, 256).unwrap();
        assert_eq!(pts.len(),7);
        for (i, actual) in pts.into_iter().enumerate() {
            let angle = lo + (0.7 * i as f64 / 4.).min(1.);
            let (s, c) = angle.sin_cos();
            assert!(actual.distance(frame.point_at(4.*c,4.*s)) <= GEOMETRY_TOLERANCE);
        }
    }

    #[test]
    fn divide_analytic_circle_checks_written_stations_not_origin_size() {
        let count = ArchitectDivisionV2::Count { segments:4 };
        for x in [2_000_000., 2_f64.powi(53)] {
            let frame = Plane { origin:p(x), ..Plane::xy() };
            let circle = Curve3D::Circle { frame, radius:4. };
            assert_eq!(nodes(&circle, &count, true, 256).unwrap(), [
                p(x+4.), Vec3::new(x,4.,0.), p(x-4.), Vec3::new(x,-4.,0.),
            ]);
        }
        let x = 2_f64.powi(53);
        let circle = Curve3D::Circle { frame:Plane { origin:p(x), ..Plane::xy() }, radius:3. };
        assert_eq!((x+3.)-x,4.);
        assert!(matches!(nodes(&circle, &count, true, 256),
            Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))));
    }

    #[test]
    fn public_count_stations_match_stock_truss_exact_points_and_live_count() {
        // McNeel Simple Truss original 8ae74f32…: literal Panels 10 and 2
        // feed Multiply then Divide Curve.N. The stored fallback N=10 is inactive.
        let start = Vec3::new(14.3, 2.1, 0.);
        let end = Vec3::new(78.2, 2.09999999999999, 0.);
        let curve = Curve3D::Line { start, end };
        for runs in [10, 5] {
            let segments = runs * 2;
            let out = curve.divide_points_by_count(segments, true, 64).unwrap();
            assert_eq!(out.len(), segments as usize + 1);
            assert_eq!(out[0], start);
            assert_eq!(out[out.len() - 1], end);
            assert_eq!(out, nodes(&curve, &ArchitectDivisionV2::Count { segments }, true, 256).unwrap());
            for (i, point) in out.iter().enumerate() {
                let expected = start + (end - start) * (i as f64 / segments as f64);
                assert!(point.distance(expected) < 1e-12);
            }
        }
    }

    #[test]
    fn public_count_stations_keep_the_caller_budget_separate_from_batch_writes() {
        let curve = Curve3D::Line { start: p(0.), end: p(100.) };
        let division = ArchitectDivisionV2::Count { segments: 300 };
        let open = curve.divide_points_by_count(300, true, 301).unwrap();
        assert_eq!(open.len(), 301);
        assert_eq!(open[0], p(0.));
        assert_eq!(open[150], p(50.));
        assert_eq!(open[300], p(100.));
        let interior = curve.divide_points_by_count(300, false, 299).unwrap();
        assert_eq!(interior, open[1..300]);
        assert!(curve.divide_points_by_count(300, true, 300).is_err());
        assert!(curve.divide_points_by_count(0, true, 301).is_err());
        assert!(curve.divide_points_by_count(1, false, 0).unwrap().is_empty());
        assert!(nodes(&curve, &division, true, 256).is_err());
    }

    #[test]
    fn public_count_matches_readonly_cad_preparation_for_the_stock_line() {
        use crate::brep::v2::command::{EntityIdV2, KernelCommandV2};

        let mut session = KernelSessionV2::new("stock-truss-divide-parity").unwrap();
        let id = EntityIdV2("authored-line".to_owned());
        let start = Vec3::new(14.3, 2.1, 0.);
        let end = Vec3::new(78.2, 2.09999999999999, 0.);
        session.execute(KernelCommandV2::Line { id: id.clone(), start, end }).unwrap();
        let revision = session.revision();
        let checkpoint = session.export_checkpoint_json().unwrap();
        let support = Curve3D::Line { start, end };

        for segments in [20, 10, 1] {
            let command = session.prepare_divide_stations_at(
                revision,
                std::slice::from_ref(&id),
                "truss",
                &ArchitectDivisionV2::Count { segments },
                true,
            ).unwrap();
            let KernelCommandV2::PointBatch { points } = command else { panic!("expected native point batch") };
            let points: Vec<_> = points.into_iter().map(|row| row.point).collect();
            let pure = support.divide_points_by_count(segments, true, 512).unwrap();
            let bits = |point: &Vec3| [point.x.to_bits(), point.y.to_bits(), point.z.to_bits()];
            assert_eq!(points.iter().map(bits).collect::<Vec<_>>(), pure.iter().map(bits).collect::<Vec<_>>());
            assert_eq!(pure.len(), segments as usize + 1);
        }

        // The full downstream list may exceed the CAD author's batch cap.
        let pure = support.divide_points_by_count(256, true, 257).unwrap();
        assert_eq!(pure.len(), 257);
        assert_eq!(pure.iter().step_by(2).count(), 129);
        assert!(session.prepare_divide_stations_at(
            revision,
            &[id],
            "truss",
            &ArchitectDivisionV2::Count { segments: 256 },
            true,
        ).is_err());
        assert_eq!(session.revision(), revision);
        assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    }

    #[test]
    fn public_count_reads_native_periodic_data_without_clamping_the_seam() {
        let spline = NurbsCurve::from_control_points(&[
            Vec3::new(0., 0., 0.),
            Vec3::new(4., 0., 0.),
            Vec3::new(4., 2., 0.),
            Vec3::new(0., 2., 0.),
        ], 2, true).unwrap();
        let parameters = spline.domain();
        let seam = spline.evaluate(parameters.0);
        let support = Curve3D::NurbsCurve { curve: spline };
        let end_points = support.divide_points_by_count(4, true, 4).unwrap();
        assert_eq!(end_points.len(), 4);
        assert!(end_points[0].distance(seam) < GEOMETRY_TOLERANCE);
        assert!(end_points[0].distance(end_points[3]) > 0.5);
        let Curve3D::NurbsCurve { mut curve } = support else { unreachable!() };
        curve.knots.pop();
        assert!(Curve3D::NurbsCurve { curve }.divide_points_by_count(4, true, 4).is_err());
    }

    #[test]
    fn divide_weighted_arc_matches_known_arc_length_not_parameter_or_chord() {
        let radius = 3.;
        let authored = NurbsCurve::arc_on_plane(Plane::xy(), radius, 17., 107.).unwrap();
        let curve = Curve3D::NurbsCurve { curve: authored };
        let pts = nodes(&curve, &ArchitectDivisionV2::Count { segments: 7 }, true, 256).unwrap();
        assert_eq!(pts, curve.divide_points_by_count(7, true, 8).unwrap());
        assert_eq!(pts.len(), 8);
        for (i, point) in pts.iter().enumerate() {
            let angle = (17. + 90. * i as f64 / 7.).to_radians();
            let expected = Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.);
            assert!(point.distance(expected) < GEOMETRY_TOLERANCE, "{point:?} != {expected:?}");
        }
        let length = ArchitectDivisionV2::Length { spacing: 0.75 };
        let pts = nodes(&curve, &length, false, 256).unwrap();
        assert_eq!(pts.len(), 6);
        for (i, point) in pts.iter().enumerate() {
            let angle = 17_f64.to_radians() + (i + 1) as f64 * 0.75 / radius;
            assert!(point.distance(Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.)) < GEOMETRY_TOLERANCE);
        }
    }

    #[test]
    fn divide_rational_speed_resolves_both_directions_at_a_concentrated_endpoint() {
        for weight in [1e-7, 1e-8] {
            let curve = NurbsCurve::new(
                2, vec![0., 0., 0., 1., 1., 1.],
                vec![ControlPoint::new(p(0.), weight), ControlPoint::unweighted(p(1.)), ControlPoint::unweighted(p(2.))],
                false,
            ).unwrap();
            let division = ArchitectDivisionV2::Count { segments: 4 };
            let reverse = nodes(&Curve3D::NurbsCurve { curve: curve.reverse() }, &division, true, 256).unwrap();
            let forward = nodes(&Curve3D::NurbsCurve { curve }, &division, true, 256).unwrap();
            // Monotone collinear rational Bezier: physical distances are
            // trivial, but the first half metre lies near the small-weight
            // endpoint rather than at a quarter of the parameter domain.
            assert_eq!(forward.len(), 5);
            assert_eq!(reverse.len(), 5);
            for (i, (a, b)) in forward.iter().zip(reverse.iter().rev()).enumerate() {
                assert!(a.distance(p(i as f64 * 0.5)) < GEOMETRY_TOLERANCE, "{a:?}");
                assert!(a.distance(*b) < GEOMETRY_TOLERANCE, "{a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn divide_reflected_rational_arc_keeps_the_remainder_at_the_authored_end() {
        let radius = 2.;
        let mut curve = NurbsCurve::arc_on_plane(Plane::xy(), radius, 0., 90.).unwrap();
        // Positive geometric progression in the three homogeneous weights
        // reparameterizes the same rational quadratic circle span.
        let k = 0.0001;
        curve.control_points[1].weight *= k;
        curve.control_points[2].weight *= k * k;
        let rule = ArchitectDivisionV2::Length { spacing: 0.78 };
        for (c, start, sign) in [(curve.clone(), 0., 1.), (curve.reverse(), FRAC_PI_2, -1.)] {
            let pts = nodes(&Curve3D::NurbsCurve { curve: c }, &rule, true, 256).unwrap();
            assert_eq!(pts.len(), 6);
            for (i, point) in pts.into_iter().enumerate() {
                let angle = start + sign * (i as f64 * 0.78 / radius).min(FRAC_PI_2);
                let expected = Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.);
                assert!(point.distance(expected) < GEOMETRY_TOLERANCE, "{point:?} vs {expected:?}");
            }
        }
    }

    #[test]
    fn divide_reflected_rational_circle_preserves_the_closed_seam() {
        let mut curve = NurbsCurve::arc_on_plane(Plane::xy(), 2., 0., 360.).unwrap();
        curve.control_points[8].pos = curve.control_points[0].pos;
        // Reparameterize each exact quarter independently, with matching
        // weights at the shared endpoint and sharp weight contrast on both
        // sides of the circle seam.
        let weights = [1e-8_f64, 1., 1e-8, 1., 1e-8];
        for i in 0..4 {
            curve.control_points[2 * i].weight = weights[i];
            curve.control_points[2 * i + 1].weight *= (weights[i] * weights[i + 1]).sqrt();
        }
        curve.control_points[8].weight = weights[4];
        assert!(curve.closed);
        let rule = ArchitectDivisionV2::Count { segments: 8 };
        for (basis, sign) in [(curve.clone(), 1.), (curve.reverse(), -1.)] {
            let support = Curve3D::NurbsCurve { curve: basis };
            let pts = nodes(&support, &rule, true, 256).unwrap();
            assert_eq!(pts, support.divide_points_by_count(8, true, 8).unwrap());
            assert_eq!(pts.len(), 8);
            assert_eq!(pts[0], p(2.));
            for (i, point) in pts.into_iter().enumerate().skip(1) {
                let angle = sign * TAU * i as f64 / 8.;
                let expected = Vec3::new(2. * angle.cos(), 2. * angle.sin(), 0.);
                assert!(point.distance(expected) < GEOMETRY_TOLERANCE, "{point:?} vs {expected:?}");
            }
        }
    }

    #[test]
    fn divide_ellipse_count_has_one_periodic_seam() {
        let curve = Curve3D::Ellipse { frame: Plane::xy(), radius_x: 2., radius_y: 1. };
        let pts = nodes(&curve, &ArchitectDivisionV2::Count { segments: 4 }, true, 256).unwrap();
        let expect = [p(2.), Vec3::new(0., 1., 0.), p(-2.), Vec3::new(0., -1., 0.)];
        assert_eq!(pts.len(), expect.len());
        for (point, expect) in pts.into_iter().zip(expect) {
            assert!(point.distance(expect) < GEOMETRY_TOLERANCE);
        }
    }

    #[test]
    fn divide_nonuniform_knot_spans_matches_parabola_arc_length() {
        let authored = NurbsCurve::new(
            2, vec![0., 0., 0., 1., 1., 1.],
            vec![ControlPoint::unweighted(p(0.)), ControlPoint::unweighted(p(0.5)),
                ControlPoint::unweighted(Vec3::new(1., 1., 0.))],
            false,
        ).unwrap().insert_knot(0.125).unwrap();
        let curve = Curve3D::NurbsCurve { curve: NurbsCurve {
            knots: authored.knots.iter().map(|k| k + 1e8).collect(),
            ..authored
        } };
        let pts = nodes(&curve, &ArchitectDivisionV2::Count { segments: 5 }, true, 256).unwrap();
        assert_eq!(pts, curve.divide_points_by_count(5, true, 6).unwrap());
        let length = |t: f64| t * (1. + 4. * t * t).sqrt() / 2. + (2. * t).asinh() / 4.;
        assert_eq!(pts.len(), 6);
        for (i, point) in pts.iter().enumerate() {
            assert!((point.y - point.x * point.x).abs() < 1e-12);
            assert!((length(point.x) - length(1.) * i as f64 / 5.).abs() < GEOMETRY_TOLERANCE);
        }
    }

    #[test]
    fn divide_authored_nonuniform_spline_publishes_and_undoes_real_stations() {
        let o = Vec3::new(120., -20., 5.);
        let across = Vec3::new(0., 0.6, 0.8);
        let authored = NurbsCurve::new(
            2, vec![0., 0., 0., 1., 1., 1.],
            [o, o + p(0.5), o + p(1.) + across].into_iter().map(ControlPoint::unweighted).collect(),
            false,
        ).unwrap().insert_knot(0.125).unwrap();
        let points = authored.control_points.iter().map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight]).collect::<Vec<_>>();
        let knots = authored.knots.iter().map(|k| k + 1e8).collect::<Vec<_>>();
        let mut s = KernelSessionV2::new("rational-divide").unwrap();
        s.execute(serde_json::from_value(json!({"type":"nurbs_curve","id":"source",
            "degree":2,"knots":knots,"controls":points,"closed":false})).unwrap()).unwrap();
        let source = EntityIdV2("source".into());
        let saved_source = s.entity(&source).unwrap().clone();
        let rev = s.revision();
        s.execute(serde_json::from_value(json!({"type":"divide_curve","sources":["source"],
            "output_prefix":"point","division":{"mode":"length","spacing":0.26},"mark_ends":false})).unwrap()).unwrap();
        assert_eq!(s.revision(), rev + 1);
        let checkpoint = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("rational-divide-cold", &checkpoint).unwrap();
        let length = |t: f64| t * (1. + 4. * t * t).sqrt() / 2. + (2. * t).asinh() / 4.;
        for i in 1..=5 {
            let id = EntityIdV2(format!("point:{i}"));
            let Some(KernelEntityV2::Point { point, .. }) = cold.entity(&id) else { panic!("missing station {i}"); };
            let t = point.x - o.x;
            assert!(point.distance(o + p(t) + across * (t * t)) < 1e-11);
            assert!((length(t) - i as f64 * 0.26).abs() < GEOMETRY_TOLERANCE);
        }
        assert!(cold.entity(&EntityIdV2("point:6".into())).is_none());
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&EntityIdV2("point:1".into())).is_none());
        assert_eq!(cold.entity(&source), Some(&saved_source));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.entity(&EntityIdV2("point:5".into())), s.entity(&EntityIdV2("point:5".into())));
    }

    #[test]
    fn divide_line_checks_the_actual_translated_station_not_the_world_coordinate() {
        let origin = 1_000_000.;
        let line = Curve3D::Line { start: p(origin), end: p(origin + 6.) };
        assert_eq!(nodes(&line, &ArchitectDivisionV2::Count { segments: 2 }, false, 256).unwrap(),
            [p(origin + 3.)]);
        assert_eq!(nodes(&line, &ArchitectDivisionV2::Length { spacing: 2. }, false, 256).unwrap(),
            [p(origin + 2.), p(origin + 4.)]);

        let far = 1_000_000_000.;
        let line = Curve3D::Line { start: p(far), end: p(far + 1.) };
        // This midpoint is exactly representable even farther from the origin.
        assert_eq!(nodes(&line, &ArchitectDivisionV2::Count { segments: 2 }, false, 256).unwrap(),
            [p(far + 0.5)]);
        // The nearest binary64 world coordinate is >1 nm from the 1/3 node.
        let rounded = (far + 1. / 3.) - far;
        assert!((rounded - 1. / 3.).abs() > GEOMETRY_TOLERANCE);
        assert!(matches!(nodes(&line, &ArchitectDivisionV2::Count { segments: 3 }, false, 256),
            Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))));
    }

    #[test]
    fn divide_line_far_unrepresentable_station_leaves_no_partial_batch() {
        let mut s = KernelSessionV2::new("translated-divide").unwrap();
        for (id, x, length) in [("local", 1e6, 6.), ("far", 1e9, 1.)] {
            s.execute(serde_json::from_value(json!({"type":"line", "id":id, "start":p(x), "end":p(x + length)})).unwrap()).unwrap();
        }
        let command = |sources: &[&str]| serde_json::from_value(json!({
            "type":"divide_curve","sources":sources,"output_prefix":"p",
            "division":{"mode":"count","segments":3},"mark_ends":false,
        })).unwrap();
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(command(&["local","far"])).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let revision = s.revision();
        s.execute(command(&["local"])).unwrap();
        assert_eq!(s.revision(), revision + 1);
        let first = EntityIdV2("p:1".into());
        assert!(matches!(s.entity(&first), Some(KernelEntityV2::Point { point, .. }) if *point == p(1e6 + 2.)));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(s.entity(&first).is_none());
        assert!(s.entity(&EntityIdV2("local".into())).is_some());
    }

    #[test]
    fn divide_length_counts_only_emitted_interior_nodes_against_the_limit() {
        let curve = Curve3D::Line { start: p(0.), end: p(257. + 2e-10) };
        let spacing = ArchitectDivisionV2::Length { spacing: 1. };
        let pts = nodes(&curve, &spacing, false, 256).unwrap();
        assert_eq!(pts.len(), 256);
        assert!(pts[255].distance(p(256.)) < 1e-12);
        let longer = Curve3D::Line { start: p(0.), end: p(257.125) };
        assert!(nodes(&longer, &spacing, false, 256).is_err());
    }

    #[test]
    fn divide_length_skips_short_sources_without_reserving_ids_or_changing_sources() {
        let mut s = KernelSessionV2::new("divide-case").unwrap();
        for (id, from, to) in [("short", 0., 1.), ("reverse", 10., 2.)] {
            s.execute(serde_json::from_value(json!({"type":"line","id":id,"start":p(from),"end":p(to)})).unwrap()).unwrap();
        }
        let short = EntityIdV2("short".into());
        let reverse = EntityIdV2("reverse".into());
        let old_short = s.entity(&short).cloned();
        let old_reverse = s.entity(&reverse).cloned();
        let cmd = |sources: &[&str]| serde_json::from_value(json!({"type":"divide_curve","sources":sources,
            "output_prefix":"stations","division":{"mode":"length","spacing":3.},"mark_ends":false})).unwrap();
        let before = s.export_checkpoint_json().unwrap();
        assert!(s.execute(cmd(&["short"])).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let revision = s.revision();
        s.execute(cmd(&["short","reverse"])).unwrap();
        assert_eq!(s.revision(), revision + 1);
        let first = EntityIdV2("stations:1".into());
        let second = EntityIdV2("stations:2".into());
        let checkpoint = s.export_checkpoint_json().unwrap();
        let mut reopened = KernelSessionV2::import_checkpoint_json("divide-cold", &checkpoint).unwrap();
        for (id, at) in [(&first, 7.), (&second, 4.)] {
            assert!(matches!(reopened.entity(id), Some(KernelEntityV2::Point { point, .. }) if point.distance(p(at)) < 1e-12));
        }
        assert!(reopened.entity(&EntityIdV2("stations:3".into())).is_none());
        assert_eq!(reopened.entity(&short), old_short.as_ref());
        assert_eq!(reopened.entity(&reverse), old_reverse.as_ref());
        reopened.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(reopened.entity(&first).is_none() && reopened.entity(&second).is_none());
        assert_eq!(reopened.entity(&short), old_short.as_ref());
        assert_eq!(reopened.entity(&reverse), old_reverse.as_ref());
        reopened.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(reopened.entity(&first), s.entity(&first));
        assert_eq!(reopened.entity(&second), s.entity(&second));
    }
}
