//! Native drawing exchange for exact, already-classified Make2D fragments.
//! No scan conversion, polyline fitting, or use of a display mesh.
//!
//! DXF entity/header contract: Autodesk DXF Reference (R2000 group records).
//! SVG native path commands: https://www.w3.org/TR/SVG2/paths.html

use crate::model::CadUnits;
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::{Display, Write};
use tomo_nurbs::brep::v2::{
    curve_2d::ExactCurve2D,
    projection::{ProjectedCurve, ProjectedEdge, ProjectionFrame},
    projection_hlr::{Visibility, VisibilitySpan},
    PCurve2D, ParameterRange, WeightedUv,
};

const VISIBLE: &str = "Make2D_Visible";
const HIDDEN: &str = "Make2D_Hidden";
const MAX_PIECES: usize = 16_384;
const MAX_SOURCE_POLES: usize = 65_536;
const MAX_TEXT: usize = 16 * 1024 * 1024;
const MAX_VALUE: f64 = 1.0e55; // leaves arithmetic headroom for support tests.

type Point = [f64; 2];
type R<T> = Result<T, ExactDrawingError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingFormat {
    Svg,
    Dxf,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExactDrawingError {
    #[error("drawing proof is invalid: {0}")]
    InvalidProof(&'static str),
    #[error("drawing coordinates cannot be preserved: {0}")]
    Precision(&'static str),
    #[error("{format:?} cannot preserve this exact drawing primitive: {reason}")]
    Unsupported {
        format: DrawingFormat,
        reason: &'static str,
    },
    #[error("drawing exceeds the resource budget")]
    ResourceLimit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawingBounds {
    /// Conservative certified content bounds in metric drawing coordinates.
    /// For NURBS these enclose the positive-weight control hull.
    pub min: Point,
    pub max: Point,
}

/// Opt-in for an analytic SVG with bounded rounding of the paper metric.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvgMetricOptions {
    /// Hard limit on each authored centreline coordinate error, in metres.
    /// This is not a bound on viewer rasterization or ink placement.
    pub max_coordinate_error_m: f64,
}

/// Physical metric proof for an SVG whose analytic supports and exact
/// master intervals were preserved but whose chart scales were rounded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundedSvgMetric {
    pub axis_length_squared: [f64; 2],
    pub svg_axis_scale: [f64; 2],
    /// Each pair is the lower/upper bound on the true positive axis scale.
    pub true_axis_scale_enclosure: [[f64; 2]; 2],
    pub coordinate_error_bound_m: [f64; 2],
    pub true_content_bounds_m: DrawingBounds,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoundedMetricSvg {
    pub svg: String,
    pub metric: BoundedSvgMetric,
}

/// Opt-in engineering DXF coordinate-error limit in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DxfMetricOptions {
    pub max_coordinate_error_m: f64,
}

/// Proof for the emitted coordinates, in native DXF entities. Knot/weight
/// values in admitted splines have exact decimal encodings and are not part
/// of the coordinate-error budget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundedDxfMetric {
    pub units: CadUnits,
    pub axis_length_squared: [f64; 2],
    pub true_axis_scale_enclosure: [[f64; 2]; 2],
    pub coordinate_error_bound_m: [f64; 2],
    pub true_content_bounds_m: DrawingBounds,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoundedMetricDxf {
    pub dxf: String,
    pub metric: BoundedDxfMetric,
}

struct Piece {
    hidden: bool,
    geometry: Geometry,
}

enum Geometry {
    Line(Point, Point),
    Conic {
        center: Point,
        a: Point,
        b: Point,
        start: i32,
        end: i32,
    },
    Spline {
        degree: usize,
        knots: Vec<f64>,
        poles: Vec<WeightedUv>,
    },
}

fn unsupported(format: DrawingFormat, reason: &'static str) -> ExactDrawingError {
    ExactDrawingError::Unsupported { format, reason }
}

fn bounded(x: f64) -> bool {
    x.is_finite() && x.abs() <= MAX_VALUE
}
fn xy(x: [f64; 3]) -> R<Point> {
    if x.into_iter().all(bounded) {
        Ok([x[0], x[1]])
    } else {
        Err(ExactDrawingError::Precision(
            "nonfinite or out-of-range projected coordinate",
        ))
    }
}

fn valid_range(r: ParameterRange) -> bool {
    bounded(r.min) && bounded(r.max) && r.min < r.max
}

// Exact binary64 addition of two finite dyadic values. Operands here
// have bounded exponents; cancellation cannot conceal an omitted offset.
fn sum(a: f64, b: f64) -> R<f64> {
    let s = a + b;
    let z = s - a;
    if bounded(s) && (a - (s - z)) + (b - z) == 0. {
        Ok(s)
    } else {
        Err(ExactDrawingError::Precision(
            "drawing coordinate sum would round",
        ))
    }
}

fn exact_mul(a: f64, b: f64, wanted: f64) -> bool {
    let m = a * b;
    m == wanted && bounded(m) && (a == 0. || b == 0. || m.is_normal()) && a.mul_add(b, -m) == 0.
}

fn point_on_segment(a: Point, b: Point, t: f64) -> R<Point> {
    // Projected LINE stores the source support at t=0 and t=1, not
    // endpoints reparameterized to the clipped master.
    if t == 0. {
        return Ok(a);
    }
    if t == 1. {
        return Ok(b);
    }
    let f = t;
    let mut p = a;
    for i in 0..2 {
        let d = sum(b[i], -a[i])?;
        let v = d * f;
        if !exact_mul(d, f, v) {
            return Err(ExactDrawingError::Precision(
                "trimmed line coordinate would round",
            ));
        }
        p[i] = sum(a[i], v)?;
    }
    Ok(p)
}

fn quarter(angle: f64, format: DrawingFormat) -> R<i32> {
    let q = (angle / FRAC_PI_2).round();
    if !(-16. ..=16.).contains(&q) || angle != q * FRAC_PI_2 {
        Err(unsupported(
            format,
            "conic trim is outside the certified cardinal angle set",
        ))
    } else {
        Ok(q as i32)
    }
}

fn unit(q: i32) -> Point {
    match q.rem_euclid(4) {
        0 => [1., 0.],
        1 => [0., 1.],
        2 => [-1., 0.],
        _ => [0., -1.],
    }
}

fn conic_offset(a: Point, b: Point, q: i32) -> Point {
    match q.rem_euclid(4) {
        0 => a,
        1 => b,
        2 => a.map(|x| -x),
        _ => b.map(|x| -x),
    }
}

// We need a genuine rank-two affine image for native conic commands.
// Directed product enclosures avoid classifying a rounded determinant as exact.
fn has_area(a: Point, b: Point) -> bool {
    let p = a[0] * b[1];
    let q = a[1] * b[0];
    p.next_down() > q.next_up() || q.next_down() > p.next_up()
}

fn geom(edge: &ProjectedEdge, t: ParameterRange, format: DrawingFormat) -> R<Option<Geometry>> {
    geom_curve(&edge.curve, t, format)
}

fn geom_curve(
    curve: &ProjectedCurve,
    t: ParameterRange,
    format: DrawingFormat,
) -> R<Option<Geometry>> {
    match curve {
        ProjectedCurve::Line { start, end } => {
            let a = xy(*start)?;
            let b = xy(*end)?;
            // An exact rank-zero LINE is a point in the drawing plane and
            // has no stroke. Retain its visibility accounting, not a fake line.
            if a == b {
                return Ok(None);
            }
            let a2 = point_on_segment(a, b, t.min)?;
            let b2 = point_on_segment(a, b, t.max)?;
            if a2 == b2 {
                return Err(unsupported(
                    format,
                    "projected line fragment is point-sized",
                ));
            }
            Ok(Some(Geometry::Line(a2, b2)))
        }
        ProjectedCurve::Conic {
            center,
            cosine,
            sine,
        } => {
            let (center, a, b) = (xy(*center)?, xy(*cosine)?, xy(*sine)?);
            if !has_area(a, b) {
                return Err(unsupported(
                    format,
                    "rank-deficient or uncertifiable conic image",
                ));
            }
            let (start, end) = (quarter(t.min, format)?, quarter(t.max, format)?);
            if !(1..=4).contains(&(end - start)) {
                return Err(unsupported(
                    format,
                    "conic fragment must cover at most one turn",
                ));
            }
            Ok(Some(Geometry::Conic {
                center,
                a,
                b,
                start,
                end,
            }))
        }
        ProjectedCurve::Nurbs {
            degree,
            knots,
            controls,
        } => {
            let n = controls.len();
            if *degree == 0
                || *degree >= n
                || knots.len() != n.checked_add(*degree + 1).unwrap_or(0)
                || knots.iter().any(|&k| !bounded(k))
                || controls
                    .iter()
                    .any(|p| !bounded(p.weight) || p.weight <= 0.)
            {
                return Err(ExactDrawingError::InvalidProof(
                    "malformed projected NURBS control net",
                ));
            }
            let domain = ParameterRange {
                min: knots[*degree],
                max: knots[n],
            };
            if !valid_range(domain) || t.min < domain.min || t.max > domain.max {
                return Err(ExactDrawingError::InvalidProof(
                    "projected spline domain is inconsistent",
                ));
            }
            let poles = controls
                .iter()
                .map(|p| {
                    Ok(WeightedUv {
                        position: xy(p.position)?,
                        weight: p.weight,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            let dto = PCurve2D::NurbsCurve {
                degree: *degree,
                knots: knots.clone(),
                control_points: poles,
                domain,
            };
            let exact = ExactCurve2D::try_from(dto)
                .and_then(|c| c.trim(t.min, t.max))
                .and_then(|c| c.to_pcurve())
                .map_err(|_| {
                    unsupported(format, "spline fragment lacks an exact clamped control net")
                })?;
            if let PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points: poles,
                ..
            } = exact
            {
                Ok(Some(Geometry::Spline {
                    degree,
                    knots,
                    poles,
                }))
            } else {
                Err(ExactDrawingError::InvalidProof(
                    "spline lost its native support",
                ))
            }
        }
    }
}

fn require_unit_chart(frame: &ProjectionFrame, format: DrawingFormat) -> R<()> {
    if frame.axis_length_squared()[..2] != [1., 1.] {
        return Err(unsupported(
            format,
            "drawing chart axes are not certified unit metre axes",
        ));
    }
    Ok(())
}

fn prepared(
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
    format: DrawingFormat,
) -> R<Vec<Piece>> {
    if edges.len().max(spans.len()) > MAX_PIECES {
        return Err(ExactDrawingError::ResourceLimit);
    }
    let mut masters = BTreeMap::new();
    for edge in edges {
        let key = (&edge.body, &edge.edge);
        if !valid_range(edge.domain) || masters.insert(key, (edge, Vec::new())).is_some() {
            return Err(ExactDrawingError::InvalidProof(
                "invalid or duplicate drawing master",
            ));
        }
    }
    for span in spans {
        let Some((edge, parts)) = masters.get_mut(&(&span.body, &span.edge)) else {
            return Err(ExactDrawingError::InvalidProof(
                "visibility does not refer to a projected master",
            ));
        };
        let t = span.interval;
        if matches!(span.visibility, Visibility::Hidden) == span.occluders.is_empty() {
            return Err(ExactDrawingError::InvalidProof(
                "visibility class and its covering faces disagree",
            ));
        }
        if !valid_range(t) || t.min < edge.domain.min || t.max > edge.domain.max {
            return Err(ExactDrawingError::InvalidProof(
                "visibility interval is outside its projected master",
            ));
        }
        parts.push(span);
    }
    let mut source_poles = 0usize;
    let mut pieces = Vec::with_capacity(spans.len());
    for (edge, mut parts) in masters.into_values() {
        parts.sort_by(|a, b| a.interval.min.total_cmp(&b.interval.min));
        let mut from = edge.domain.min;
        for span in parts {
            if span.interval.min != from {
                return Err(ExactDrawingError::InvalidProof(
                    "visibility intervals have a gap or overlap",
                ));
            }
            if let ProjectedCurve::Nurbs {
                controls, knots, ..
            } = &edge.curve
            {
                source_poles = source_poles
                    .checked_add(controls.len())
                    .and_then(|n| n.checked_add(knots.len()))
                    .filter(|&n| n <= MAX_SOURCE_POLES)
                    .ok_or(ExactDrawingError::ResourceLimit)?;
            }
            if let Some(geometry) = geom(edge, span.interval, format)? {
                pieces.push(Piece {
                    hidden: matches!(span.visibility, Visibility::Hidden),
                    geometry,
                });
            }
            from = span.interval.max;
        }
        if from != edge.domain.max {
            return Err(ExactDrawingError::InvalidProof(
                "visibility intervals do not cover their lead master",
            ));
        }
    }
    if pieces.is_empty() {
        return Err(ExactDrawingError::InvalidProof("drawing is empty"));
    }
    Ok(pieces)
}

// Compare the integer significands and exponents of |x*y| and |z|.
// A floating residual can itself underflow; a zero residual is not a
// certificate near the subnormal boundary. The product needs only 106 bits.
fn equal_magnitudes(x: f64, y: f64, z: f64) -> bool {
    fn parts(x: f64) -> (u128, i32) {
        let bits = x.to_bits();
        let encoded_exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = u128::from(bits & ((1_u64 << 52) - 1));
        if encoded_exponent == 0 {
            (fraction, -1074)
        } else {
            ((1_u128 << 52) | fraction, encoded_exponent - 1075)
        }
    }
    fn reduced(n: u128, exp: i32) -> (u128, i32) {
        let zeros = n.trailing_zeros();
        (n >> zeros, exp + zeros as i32)
    }
    if ![x, y, z].into_iter().all(f64::is_finite) {
        return false;
    }
    if x == 0. || y == 0. || z == 0. {
        return (x == 0. || y == 0.) && z == 0.;
    }
    let (a, ae) = parts(x);
    let (b, be) = parts(y);
    let (c, ce) = parts(z);
    reduced(a * b, ae + be) == reduced(c, ce)
}

fn exact_chart_lengths(frame: &ProjectionFrame, format: DrawingFormat) -> R<Point> {
    let [x2, y2, _] = frame.axis_length_squared();
    let mut result = [0.; 2];
    for (length, squared) in result.iter_mut().zip([x2, y2]) {
        let n = squared.sqrt();
        if n <= 0. || !equal_magnitudes(n, n, squared) {
            return Err(unsupported(
                format,
                "drawing chart axis length is not exactly representable",
            ));
        }
        *length = n;
    }
    Ok(result)
}

fn normalise_exact_pieces(pieces: &mut [Piece], lengths: Point, format: DrawingFormat) -> R<()> {
    let point = |p: &mut Point| -> R<()> {
        for (x, length) in p.iter_mut().zip(lengths) {
            let q = *x / length;
            if !bounded(q) || !equal_magnitudes(q, length, *x) {
                return Err(ExactDrawingError::Precision(
                    "drawing chart coordinate cannot be divided exactly into metres",
                ));
            }
            *x = q;
        }
        Ok(())
    };
    for p in pieces {
        match &mut p.geometry {
            Geometry::Line(a, b) => {
                point(a)?;
                point(b)?;
            }
            Geometry::Conic { center, a, b, .. } => {
                point(center)?;
                point(a)?;
                point(b)?;
                if !has_area(*a, *b) {
                    return Err(unsupported(
                        format,
                        "metric conic image is rank-deficient or uncertifiable",
                    ));
                }
            }
            Geometry::Spline { poles, .. } => {
                for p in poles {
                    point(&mut p.position)?;
                }
            }
        }
    }
    Ok(())
}

fn exact_metric_pieces(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
    format: DrawingFormat,
) -> R<Vec<Piece>> {
    let lengths = exact_chart_lengths(frame, format)?;
    let mut pieces = prepared(edges, spans, format)?;
    if lengths != [1., 1.] {
        normalise_exact_pieces(&mut pieces, lengths, format)?;
    }
    Ok(pieces)
}

impl DrawingBounds {
    fn new() -> Self {
        Self {
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        }
    }
    fn expand(&mut self, p: Point) {
        for (j, x) in p.into_iter().enumerate() {
            self.min[j] = self.min[j].min(x);
            self.max[j] = self.max[j].max(x);
        }
    }
    fn quartile(a: f64, b: f64) -> Option<i32> {
        if a == 0. || b == 0. {
            None
        } else {
            Some(match (a > 0., b > 0.) {
                (true, true) => 0,
                (false, true) => 1,
                (false, false) => 2,
                (true, false) => 3,
            })
        }
    }
    fn geometry(&mut self, g: &Geometry) -> R<()> {
        match g {
            Geometry::Line(a, b) => {
                self.expand(*a);
                self.expand(*b);
            }
            Geometry::Spline { poles, .. } => {
                for p in poles {
                    self.expand(p.position);
                }
            }
            Geometry::Conic {
                center,
                a,
                b,
                start,
                end,
            } => {
                for q in *start..=*end {
                    let off = conic_offset(*a, *b, q);
                    let p = [sum(center[0], off[0])?, sum(center[1], off[1])?];
                    self.expand(p);
                }
                // A true conic extremum can lie strictly inside a quadrant.
                // Use an outward radius bound, not the hull of endpoints.
                for j in 0..2 {
                    let r = ((a[j] * a[j]).next_up() + (b[j] * b[j]).next_up())
                        .next_up()
                        .sqrt()
                        .next_up();
                    for (x, y, positive) in [(a[j], b[j], true), (-a[j], -b[j], false)] {
                        if let Some(q) = Self::quartile(x, y) {
                            if (*start..*end).any(|k| k.rem_euclid(4) == q) {
                                if positive {
                                    self.max[j] = self.max[j].max((center[j] + r).next_up());
                                } else {
                                    self.min[j] = self.min[j].min((center[j] - r).next_down());
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
fn bounds(pieces: &[Piece]) -> R<DrawingBounds> {
    let mut b = DrawingBounds::new();
    for p in pieces {
        b.geometry(&p.geometry)?;
    }
    if b.min.into_iter().chain(b.max).all(bounded) {
        Ok(b)
    } else {
        Err(ExactDrawingError::Precision(
            "content bounds are not finite",
        ))
    }
}

fn scale(x: f64, factor: f64) -> R<f64> {
    let p = x * factor;
    if bounded(p) && p / factor == x {
        Ok(if p == 0. { 0. } else { p })
    } else {
        Err(ExactDrawingError::Precision(
            "drawing units cannot roundtrip a coordinate",
        ))
    }
}

fn iso_scale(squared: f64) -> (f64, [f64; 2]) {
    let root = squared.sqrt();
    (
        1. / root,
        [
            (1. / root.next_up()).next_down(),
            (1. / root.next_down()).next_up(),
        ],
    )
}

// A shortest roundtripping decimal token lies inside the neighbours of
// its binary64 source. The enclosure is valid for real SVG arithmetic,
// not dependent on the particular renderer rounding it back to binary64.
fn svg_decimal_error(x: f64) -> f64 {
    if x == 0. {
        0.
    } else {
        (x.next_up() - x).max(x - x.next_down())
    }
}

fn svg_chart_error(pieces: &[Piece], axis: usize) -> f64 {
    let error = |p: Point| svg_decimal_error(p[axis]);
    pieces.iter().fold(0_f64, |acc, p| {
        let e = match &p.geometry {
            Geometry::Line(a, b) => error(*a).max(error(*b)),
            Geometry::Conic { center, a, b, .. } => {
                // Unit-cardinal arc endpoints and radius are exact tokens;
                // the centre and the two affine basis entries are all that
                // can perturb this analytic conic at any master parameter.
                ((error(*center) + error(*a)).next_up() + error(*b)).next_up()
            }
            Geometry::Spline { poles, .. } => {
                poles.iter().map(|p| error(p.position)).fold(0., f64::max)
            }
        };
        acc.max(e)
    })
}

fn mapped_axis_bound(min: f64, max: f64, scale: [f64; 2]) -> [f64; 2] {
    let [lo, hi] = scale;
    let low = min * if min < 0. { hi } else { lo };
    let high = max * if max > 0. { hi } else { lo };
    [low.next_down(), high.next_up()]
}

fn verified_iso_rows(frame: &ProjectionFrame, format: DrawingFormat) -> R<Point> {
    let [x2, y2, z2] = frame.axis_length_squared();
    let r = frame.right();
    let u = frame.up();
    let d = frame.toward_viewer();
    if [x2, y2, z2] != [2., 6., 3.]
        || [r.x, r.y, r.z] != [-1., 1., 0.]
        || [u.x, u.y, u.z] != [-1., -1., 2.]
        || [d.x, d.y, d.z] != [1., 1., 1.]
    {
        return Err(unsupported(
            format,
            "bounded drawing metric requires the verified built-in isometric chart",
        ));
    }
    Ok([x2, y2])
}

fn bounded_iso_metric(
    frame: &ProjectionFrame,
    pieces: &[Piece],
    options: SvgMetricOptions,
) -> R<BoundedSvgMetric> {
    if !options.max_coordinate_error_m.is_finite() || options.max_coordinate_error_m <= 0. {
        return Err(ExactDrawingError::InvalidProof(
            "SVG metric tolerance must be finite and strictly positive",
        ));
    }
    let [x2, y2] = verified_iso_rows(frame, DrawingFormat::Svg)?;
    let chart = bounds(pieces)?;
    let mut metric = BoundedSvgMetric {
        axis_length_squared: [x2, y2],
        svg_axis_scale: [0.; 2],
        true_axis_scale_enclosure: [[0.; 2]; 2],
        coordinate_error_bound_m: [0.; 2],
        true_content_bounds_m: DrawingBounds::new(),
    };
    for axis in 0..2 {
        let (written, [lo, hi]) = iso_scale(metric.axis_length_squared[axis]);
        let [text_lo, text_hi] = [written.next_down(), written.next_up()];
        let scale_error = (text_hi - lo).abs().max((hi - text_lo).abs()).next_up();
        let size = chart.min[axis].abs().max(chart.max[axis].abs());
        let centreline_error = ((size * scale_error).next_up()
            + (text_hi * svg_chart_error(pieces, axis)).next_up())
        .next_up();
        if !centreline_error.is_finite()
            || centreline_error.next_up().next_up() > options.max_coordinate_error_m.next_down()
        {
            return Err(ExactDrawingError::Precision(
                "isometric SVG physical metric cannot meet the requested coordinate tolerance",
            ));
        }
        let [true_min, true_max] = mapped_axis_bound(chart.min[axis], chart.max[axis], [lo, hi]);
        metric.svg_axis_scale[axis] = written;
        metric.true_axis_scale_enclosure[axis] = [lo, hi];
        metric.coordinate_error_bound_m[axis] = centreline_error;
        metric.true_content_bounds_m.min[axis] = true_min;
        metric.true_content_bounds_m.max[axis] = true_max;
    }
    Ok(metric)
}

fn text_budget(s: &str) -> R<()> {
    if s.len() > MAX_TEXT {
        Err(ExactDrawingError::ResourceLimit)
    } else {
        Ok(())
    }
}

// Ensures bounded short real-number tokens with binary64 round-trip precision.
struct Number(f64);
impl Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0 == 0. {
            f.write_str("0")
        } else {
            write!(f, "{:e}", self.0)
        }
    }
}
fn fmt_err(_: std::fmt::Error) -> ExactDrawingError {
    ExactDrawingError::ResourceLimit
}

// Root viewBox coordinates are metres and the page width/height are 1:1
// physical sizes. Bare user-space style lengths portably describe drawing
// ink. A CSS mm suffix would be interpreted in local viewBox units by
// readers that do not support vector-effect, swelling a 0.25mm line.
const STROKE_M: f64 = 0.00025;
const HIDDEN_DASH_M: f64 = 0.003;
const HIDDEN_GAP_M: f64 = 0.002;

// The conic's transform changes stroke and dash widths in SVG. Bound
// the linear transform by its largest absolute row or column sum (an
// upper bound on the Euclidean operator norm), so scaling the style
// down cannot magnify the drawing-space ink beyond its preset width.
// For a cardinal uniform scale this is the exact stroke multiplier;
// shear/nonuniform scale may make ink thinner, never alter the centreline.
fn conic_ink(a: Point, b: Point, hidden: bool) -> R<String> {
    let gain = (a[0].abs() + b[0].abs())
        .max(a[1].abs() + b[1].abs())
        .max(a[0].abs() + a[1].abs())
        .max(b[0].abs() + b[1].abs())
        .next_up();
    let length = |x: f64| -> R<Number> {
        let v = (x / gain).next_down();
        if v.is_finite() && v > 0. {
            Ok(Number(v))
        } else {
            Err(ExactDrawingError::Precision(
                "affine conic SVG ink is not representable",
            ))
        }
    };
    let width = length(STROKE_M)?;
    if hidden {
        Ok(format!(
            r#"stroke-width="{width}" stroke-dasharray="{} {}""#,
            length(HIDDEN_DASH_M)?,
            length(HIDDEN_GAP_M)?
        ))
    } else {
        Ok(format!(r#"stroke-width="{width}""#))
    }
}

fn svg_piece(out: &mut String, g: &Geometry, hidden: bool) -> R<()> {
    match g {
        Geometry::Line([x, y], [u, v]) => writeln!(
            out,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
            Number(*x),
            Number(*y),
            Number(*u),
            Number(*v)
        )
        .map_err(fmt_err)?,
        Geometry::Conic {
            center: [x, y],
            a: [ax, ay],
            b: [bx, by],
            start,
            end,
        } => {
            let map = format!(
                "matrix({} {} {} {} {} {})",
                Number(*ax),
                Number(*ay),
                Number(*bx),
                Number(*by),
                Number(*x),
                Number(*y)
            );
            let ink = conic_ink([*ax, *ay], [*bx, *by], hidden)?;
            if end - start == 4 {
                // An affine image of a unit circle is an exact full conic,
                // including a sheared parameter chart; this is not a fit.
                writeln!(
                    out,
                    r#"<circle cx="0" cy="0" r="1" transform="{map}" {ink}/>"#
                )
                .map_err(fmt_err)?;
            } else {
                let [u, v] = unit(*start);
                let [s, t] = unit(*end);
                let major = u8::from(end - start > 2);
                writeln!(
                    out,
                    r#"<path d="M {} {} A 1 1 0 {major} 1 {} {}" transform="{map}" {ink}/>"#,
                    Number(u),
                    Number(v),
                    Number(s),
                    Number(t)
                )
                .map_err(fmt_err)?;
            }
        }
        Geometry::Spline {
            degree,
            knots,
            poles,
        } => {
            if !matches!(degree, 1..=3)
                || poles.len() != degree + 1
                || !poles.iter().all(|w| w.weight == poles[0].weight)
                || !knots[..=(*degree)].iter().all(|&k| k == knots[0])
                || !knots[degree + 1..].iter().all(|&k| k == knots[degree + 1])
            {
                return Err(unsupported(
                    DrawingFormat::Svg,
                    "SVG has no native representation for this rational or multi-span spline",
                ));
            }
            let op = match degree {
                1 => "L",
                2 => "Q",
                _ => "C",
            };
            write!(
                out,
                r#"<path d="M {} {} {op}"#,
                Number(poles[0].position[0]),
                Number(poles[0].position[1])
            )
            .map_err(fmt_err)?;
            for p in &poles[1..] {
                write!(out, " {} {}", Number(p.position[0]), Number(p.position[1]))
                    .map_err(fmt_err)?;
            }
            out.push_str("\"/>\n");
        }
    }
    text_budget(out)
}

/// Exact SVG centreline geometry with a page sized in physical millimetres.
/// No raster payload and no SVG fallback for unsupported native curves.
pub fn export_exact_make2d_svg(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
) -> R<String> {
    require_unit_chart(frame, DrawingFormat::Svg)?;
    let pieces = prepared(edges, spans, DrawingFormat::Svg)?;
    render_make2d_svg(&pieces)
}

/// Opt in to an exactly representable physical metric for a non-unit chart.
/// Each paper axis is corrected independently; unsupported row lengths and
/// nonrepresentable coordinates are refused rather than rounded.
pub fn export_exact_make2d_svg_with_metric(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
) -> R<String> {
    let pieces = exact_metric_pieces(frame, edges, spans, DrawingFormat::Svg)?;
    render_make2d_svg(&pieces)
}

/// Preserve native SVG analytic curve classes and original HLR cuts while
/// applying independently certified right/up metric scales for Isometric.
/// This explicit opt-in may round that physical map only; it does not allow
/// rational SVG, sampled arcs, altered visibility, or approximate DXF.
pub fn export_make2d_svg_with_bounded_metric(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
    options: SvgMetricOptions,
) -> R<BoundedMetricSvg> {
    let pieces = prepared(edges, spans, DrawingFormat::Svg)?;
    let metric = bounded_iso_metric(frame, &pieces, options)?;
    let mut paper = metric.true_content_bounds_m;
    for i in 0..2 {
        let e = metric.coordinate_error_bound_m[i];
        paper.min[i] = (paper.min[i] - e).next_down();
        paper.max[i] = (paper.max[i] + e).next_up();
    }
    let svg = render_make2d_svg_page(&pieces, paper, Some((metric, options)))?;
    Ok(BoundedMetricSvg { svg, metric })
}

fn write_svg_metric(out: &mut String, metric: BoundedSvgMetric, opts: SvgMetricOptions) -> R<()> {
    let [sx, sy] = metric.svg_axis_scale;
    let [x2, y2] = metric.axis_length_squared;
    let [ex, ey] = metric.coordinate_error_bound_m;
    let [[xlo, xhi], [ylo, yhi]] = metric.true_axis_scale_enclosure;
    let [min_x, min_y] = metric.true_content_bounds_m.min;
    let [max_x, max_y] = metric.true_content_bounds_m.max;
    // The typed result is authoritative binary64. Write interval endpoints
    // one more outward ULP so their decimal spelling is conservative too.
    writeln!(
        out,
        concat!(
            "<metadata><tomo:metric xmlns:tomo=\"urn:tomo:make2d:bounded-physical-metric:1\" ",
            "mode=\"bounded-physical-metric\" axis-length-squared=\"{} {}\" ",
            "svg-axis-scale=\"{} {}\" true-right-scale-enclosure=\"{} {}\" ",
            "true-up-scale-enclosure=\"{} {}\" max-coordinate-error-m=\"{} {}\" ",
            "requested-limit-m=\"{}\" true-content-bounds-m=\"{} {} {} {}\"/></metadata>"
        ),
        Number(x2),
        Number(y2),
        Number(sx),
        Number(sy),
        Number(xlo.next_down()),
        Number(xhi.next_up()),
        Number(ylo.next_down()),
        Number(yhi.next_up()),
        Number(ex.next_up()),
        Number(ey.next_up()),
        Number(opts.max_coordinate_error_m),
        Number(min_x.next_down()),
        Number(min_y.next_down()),
        Number(max_x.next_up()),
        Number(max_y.next_up()),
    )
    .map_err(fmt_err)
}

fn render_make2d_svg(pieces: &[Piece]) -> R<String> {
    render_make2d_svg_page(pieces, bounds(pieces)?, None)
}

fn render_make2d_svg_page(
    pieces: &[Piece],
    b: DrawingBounds,
    metric: Option<(BoundedSvgMetric, SvgMetricOptions)>,
) -> R<String> {
    let outer_min = b.min.map(|p| (p - 0.001).next_down());
    let outer_max = b.max.map(|p| (p + 0.001).next_up());
    let view_w = (outer_max[0] - outer_min[0]).next_up();
    let view_h = (outer_max[1] - outer_min[1]).next_up();
    let (width, height) = (view_w * 1000., view_h * 1000.);
    if !(bounded(width) && bounded(height) && width > 0. && height > 0.) {
        return Err(ExactDrawingError::Precision(
            "SVG viewport does not represent the drawing",
        ));
    }
    // Flip paper Y with a common transform, leaving every path's local
    // sweep sense and all authored model coordinates unchanged.
    let mut out = format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" ",
            "viewBox=\"{} {} {} {}\" fill=\"none\" stroke=\"black\" stroke-width=\"{}\">\n"
        ),
        Number(width),
        Number(height),
        Number(outer_min[0]),
        Number(-outer_max[1]),
        Number(view_w),
        Number(view_h),
        Number(STROKE_M)
    );
    if let Some((metric, options)) = metric {
        write_svg_metric(&mut out, metric, options)?;
        // Both verified ISO gains are <1, so inheriting the portable ink
        // presets cannot amplify line width, given the same viewBox metric.
        let [sx, sy] = metric.svg_axis_scale;
        writeln!(
            out,
            r#"<g transform="scale({},{})">"#,
            Number(sx),
            Number(-sy)
        )
        .map_err(fmt_err)?;
    } else {
        out.push_str("<g transform=\"scale(1,-1)\">\n");
    }
    for (name, hidden) in [(VISIBLE, false), (HIDDEN, true)] {
        if hidden {
            writeln!(
                out,
                r#"<g id="{name}" stroke-dasharray="{} {}">"#,
                Number(HIDDEN_DASH_M),
                Number(HIDDEN_GAP_M)
            )
            .map_err(fmt_err)?;
        } else {
            writeln!(out, r#"<g id="{name}">"#).map_err(fmt_err)?;
        }
        for p in pieces.iter().filter(|p| p.hidden == hidden) {
            svg_piece(&mut out, &p.geometry, p.hidden)?;
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n</svg>\n");
    text_budget(&out)?;
    Ok(out)
}

// A machine coefficient encodes a dyadic rational. Author the exact
// decimal for admitted knots/weights (rather than a shortest roundtrip
// decimal) so the metric error proof needs to account for coordinates only.
fn dxf_exact_decimal(x: f64) -> R<String> {
    if !bounded(x) {
        return Err(ExactDrawingError::InvalidProof(
            "nonfinite DXF spline parameter",
        ));
    }
    if x == 0. {
        return Ok("0".into());
    }
    let bits = x.to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    let fraction = u128::from(bits & ((1_u64 << 52) - 1));
    let (significand, exponent) = if exp_bits == 0 {
        (fraction, -1074)
    } else {
        ((1_u128 << 52) | fraction, exp_bits - 1075)
    };
    let zeros = significand.trailing_zeros();
    let n = significand >> zeros;
    let k = exponent + zeros as i32;
    let negative = if x.is_sign_negative() { "-" } else { "" };
    let token = if k >= 0 {
        1_u128
            .checked_shl(k as u32)
            .and_then(|factor| n.checked_mul(factor))
            .map(|integer| format!("{negative}{integer}"))
    } else {
        5_u128
            .checked_pow((-k) as u32)
            .and_then(|factor| n.checked_mul(factor))
            .map(|integer| format!("{negative}{integer}e{k}"))
    };
    token.ok_or_else(|| {
        unsupported(
            DrawingFormat::Dxf,
            "spline weight or knot lacks a bounded exact decimal encoding",
        )
    })
}

// Independent exact writer. The legacy writer serializes sampled scene
// points and cannot supply a B-Rep drafting exchange.
struct Dxf {
    out: String,
    next_handle: u32,
}
impl Dxf {
    fn new() -> Self {
        Self {
            out: String::new(),
            next_handle: 0x30,
        }
    }
    fn pair(&mut self, tag: u16, value: impl Display) -> R<()> {
        writeln!(self.out, "{tag}\n{value}").map_err(fmt_err)?;
        text_budget(&self.out)
    }
    fn handle(&mut self) -> String {
        let h = format!("{:X}", self.next_handle);
        self.next_handle += 1;
        h
    }
    fn record(&mut self, kind: &str, owner: &str) -> R<String> {
        self.pair(0, kind)?;
        let h = self.handle();
        self.pair(5, &h)?;
        self.pair(330, owner)?;
        Ok(h)
    }
    fn section(&mut self, name: &str) -> R<()> {
        self.pair(0, "SECTION")?;
        self.pair(2, name)
    }
    fn table(&mut self, name: &str, count: u16) -> R<String> {
        self.pair(0, "TABLE")?;
        self.pair(2, name)?;
        let h = self.handle();
        self.pair(5, &h)?;
        self.pair(330, "0")?;
        self.pair(100, "AcDbSymbolTable")?;
        self.pair(70, count)?;
        Ok(h)
    }
    fn symbol(&mut self, kind: &str, owner: &str, class: &str, name: &str) -> R<String> {
        let h = self.record(kind, owner)?;
        self.pair(100, "AcDbSymbolTableRecord")?;
        self.pair(100, class)?;
        self.pair(2, name)?;
        Ok(h)
    }
    fn entity(&mut self, kind: &str, owner: &str, layer: &str) -> R<()> {
        self.record(kind, owner)?;
        self.pair(100, "AcDbEntity")?;
        self.pair(8, layer)
    }
    fn point(&mut self, tag: u16, p: Point, f: f64) -> R<()> {
        self.pair(tag, Number(scale(p[0], f)?))?;
        self.pair(tag + 10, Number(scale(p[1], f)?))?;
        self.pair(tag + 20, 0)
    }
    fn extremum(&mut self, p: Point, f: f64, upper: bool) -> R<()> {
        for (tag, x) in [10, 20].into_iter().zip(p) {
            let y = x * f;
            let z = if exact_mul(x, f, y) {
                y
            } else if upper {
                y.next_up()
            } else {
                y.next_down()
            };
            if !bounded(z) {
                return Err(ExactDrawingError::Precision(
                    "scaled DXF extents are out of range",
                ));
            }
            self.real(tag, z)?;
        }
        self.pair(30, 0)
    }
    fn normal(&mut self, sign: i32) -> R<()> {
        self.pair(210, 0)?;
        self.pair(220, 0)?;
        self.pair(230, sign)
    }
    fn real(&mut self, tag: u16, x: f64) -> R<()> {
        self.pair(tag, Number(x))
    }

    fn standard_tables(&mut self, f: f64) -> R<[String; 2]> {
        self.drawing_tables(f, false)
    }
    fn drawing_tables(&mut self, f: f64, section: bool) -> R<[String; 2]> {
        let rows: &[(&str, i32, &str, i32)] = if section {
            &[
                ("0", 7, "CONTINUOUS", -3),
                ("SECTION_CUT", 7, "CONTINUOUS", 50),
                ("SECTION_HATCH", 7, "CONTINUOUS", 13),
                ("SECTION_VISIBLE", 7, "CONTINUOUS", 25),
                ("SECTION_HIDDEN", 8, "MAKE2D_DASH", 18),
            ]
        } else {
            &[
                ("0", 7, "CONTINUOUS", -3),
                (VISIBLE, 7, "CONTINUOUS", -3),
                (HIDDEN, 8, "MAKE2D_DASH", -3),
            ]
        };
        self.drawing_symbol_tables(f, rows, section)
    }
    fn drawing_symbol_tables(
        &mut self,
        f: f64,
        rows: &[(&str, i32, &str, i32)],
        weights: bool,
    ) -> R<[String; 2]> {
        self.section("TABLES")?;
        let types = self.table("LTYPE", 4)?;
        for (name, desc, hidden) in [
            ("BYBLOCK", "ByBlock", false),
            ("BYLAYER", "ByLayer", false),
            ("CONTINUOUS", "Solid line", false),
            ("MAKE2D_DASH", "Hidden detail", true),
        ] {
            self.symbol("LTYPE", &types, "AcDbLinetypeTableRecord", name)?;
            self.pair(70, 0)?;
            self.pair(3, desc)?;
            self.pair(72, 65)?;
            self.pair(73, if hidden { 2 } else { 0 })?;
            self.real(40, if hidden { scale(0.006, f)? } else { 0. })?;
            if hidden {
                self.real(49, scale(0.004, f)?)?;
                self.pair(74, 0)?;
                self.real(49, scale(-0.002, f)?)?;
                self.pair(74, 0)?;
            }
        }
        self.pair(0, "ENDTAB")?;
        let layer_count = rows.len().try_into().map_err(|_| ExactDrawingError::ResourceLimit)?;
        let layers = self.table("LAYER", layer_count)?;
        for &(name, aci, style, weight) in rows {
            self.symbol("LAYER", &layers, "AcDbLayerTableRecord", name)?;
            self.pair(70, 0)?;
            self.pair(62, aci)?;
            self.pair(6, style)?;
            self.pair(290, 1)?;
            if weights {
                self.pair(370, weight)?;
            }
        }
        self.pair(0, "ENDTAB")?;

        let styles = self.table("STYLE", 1)?;
        self.symbol("STYLE", &styles, "AcDbTextStyleTableRecord", "Standard")?;
        for (tag, value) in [(70, 0), (40, 0), (41, 1), (50, 0), (71, 0), (42, 1)] {
            self.pair(tag, value)?;
        }
        self.pair(3, "txt")?;
        self.pair(4, "")?;
        self.pair(0, "ENDTAB")?;

        let apps = self.table("APPID", 1)?;
        self.symbol("APPID", &apps, "AcDbRegAppTableRecord", "ACAD")?;
        self.pair(70, 0)?;
        self.pair(0, "ENDTAB")?;

        let blocks = self.table("BLOCK_RECORD", 2)?;
        let mut handles = [String::new(), String::new()];
        for (i, name) in ["*Model_Space", "*Paper_Space"].into_iter().enumerate() {
            handles[i] = self.symbol("BLOCK_RECORD", &blocks, "AcDbBlockTableRecord", name)?;
        }
        self.pair(0, "ENDTAB")?;
        self.pair(0, "ENDSEC")?;
        Ok(handles)
    }

    fn standard_blocks(&mut self, records: &[String; 2]) -> R<()> {
        self.section("BLOCKS")?;
        for (name, owner) in ["*Model_Space", "*Paper_Space"].into_iter().zip(records) {
            self.entity("BLOCK", owner, "0")?;
            self.pair(100, "AcDbBlockBegin")?;
            self.pair(2, name)?;
            self.pair(70, 0)?;
            self.point(10, [0., 0.], 1.)?;
            self.pair(3, name)?;
            self.pair(1, "")?;
            self.entity("ENDBLK", owner, "0")?;
            self.pair(100, "AcDbBlockEnd")?;
        }
        self.pair(0, "ENDSEC")
    }
}

struct DxfConic {
    major: Point,
    ratio: f64,
    normal: i32,
    start: i32,
    span: i32,
}

fn exact_minor(major: Point, minor: Point) -> Option<(f64, i32)> {
    let perp = [-major[1], major[0]];
    let p = usize::from(perp[1].abs() > perp[0].abs());
    if perp[p] == 0. {
        return None;
    }
    let slope = minor[p] / perp[p];
    let ratio = slope.abs();
    if !(0. < ratio && ratio <= 1.) || (0..2).any(|j| !exact_mul(perp[j], slope, minor[j])) {
        return None;
    }
    Some((ratio, if slope > 0. { 1 } else { -1 }))
}

fn dxf_conic(a: Point, b: Point, start: i32, end: i32) -> R<DxfConic> {
    let (major, ratio, normal, shift) = if let Some((ratio, sign)) = exact_minor(a, b) {
        (a, ratio, sign, 0)
    } else if let Some((ratio, sign)) = exact_minor(b, [-a[0], -a[1]]) {
        // b*cos(t-π/2) - a*sin(t-π/2) == a*cos(t)+b*sin(t).
        (b, ratio, sign, -1)
    } else {
        return Err(unsupported(
            DrawingFormat::Dxf,
            "projected conic lacks an exactly representable orthogonal DXF chart",
        ));
    };
    Ok(DxfConic {
        major,
        ratio,
        normal,
        start: (start + shift).rem_euclid(4),
        span: end - start,
    })
}

fn cardinal_axis(p: Point) -> Option<i32> {
    match p {
        [x, 0.] if x > 0. => Some(0),
        [0., y] if y > 0. => Some(1),
        [x, 0.] if x < 0. => Some(2),
        [0., y] if y < 0. => Some(3),
        _ => None,
    }
}

fn write_dxf_piece(
    w: &mut Dxf,
    p: &Piece,
    owner: &str,
    f: f64,
    exact_spline_parameters: bool,
) -> R<()> {
    let layer = if p.hidden { HIDDEN } else { VISIBLE };
    write_dxf_geometry(w, &p.geometry, owner, f, exact_spline_parameters, layer)
}
fn write_dxf_geometry(
    w: &mut Dxf,
    geometry: &Geometry,
    owner: &str,
    f: f64,
    exact_spline_parameters: bool,
    layer: &str,
) -> R<()> {
    match geometry {
        Geometry::Line(a, b) => {
            w.entity("LINE", owner, layer)?;
            w.pair(100, "AcDbLine")?;
            w.point(10, *a, f)?;
            w.point(11, *b, f)?;
        }
        Geometry::Conic {
            center,
            a,
            b,
            start,
            end,
        } => {
            let c = dxf_conic(*a, *b, *start, *end)?;
            let full = c.span == 4;
            let base = cardinal_axis([c.major[0] * f64::from(c.normal), c.major[1]]);
            if let Some(base) = base.filter(|_| c.ratio == 1.) {
                w.entity(if full { "CIRCLE" } else { "ARC" }, owner, layer)?;
                w.pair(100, "AcDbCircle")?;
                w.point(10, [center[0] * f64::from(c.normal), center[1]], f)?;
                let r = c.major[0].abs().max(c.major[1].abs());
                w.real(40, scale(r, f)?)?;
                w.normal(c.normal)?;
                if !full {
                    w.pair(100, "AcDbArc")?;
                    let d = (c.start + base).rem_euclid(4);
                    w.pair(50, d * 90)?;
                    w.pair(51, (d + c.span).rem_euclid(4) * 90)?;
                }
            } else {
                w.entity("ELLIPSE", owner, layer)?;
                w.pair(100, "AcDbEllipse")?;
                w.point(10, *center, f)?;
                w.point(11, c.major, f)?;
                w.normal(c.normal)?;
                w.real(40, c.ratio)?;
                w.real(
                    41,
                    if full {
                        0.
                    } else {
                        f64::from(c.start) * FRAC_PI_2
                    },
                )?;
                w.real(
                    42,
                    if full {
                        TAU
                    } else {
                        f64::from((c.start + c.span).rem_euclid(4)) * FRAC_PI_2
                    },
                )?;
            }
        }
        Geometry::Spline {
            degree,
            knots,
            poles,
        } => {
            w.entity("SPLINE", owner, layer)?;
            w.pair(100, "AcDbSpline")?;
            w.normal(1)?;
            w.pair(
                70,
                8 | if poles.iter().any(|p| p.weight != 1.) {
                    4
                } else {
                    0
                },
            )?;
            w.pair(71, degree)?;
            w.pair(72, knots.len())?;
            w.pair(73, poles.len())?;
            w.pair(74, 0)?;
            for &k in knots {
                if exact_spline_parameters {
                    w.pair(40, dxf_exact_decimal(k)?)?;
                } else {
                    w.real(40, k)?;
                }
            }
            for p in poles {
                if exact_spline_parameters {
                    w.pair(41, dxf_exact_decimal(p.weight)?)?;
                } else {
                    w.real(41, p.weight)?;
                }
            }
            for p in poles {
                w.point(10, p.position, f)?;
            }
        }
    }
    Ok(())
}

/// Export exact projected curves and HLR classification as ASCII AC1015 DXF.
pub fn export_exact_make2d_dxf(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
    units: CadUnits,
) -> R<String> {
    let f = drawing_unit_scale(units)?;
    require_unit_chart(frame, DrawingFormat::Dxf)?;
    let pieces = prepared(edges, spans, DrawingFormat::Dxf)?;
    render_make2d_dxf(&pieces, units, f)
}

/// Opt in to an exactly representable physical metric for a non-unit chart.
/// This applies the same native curve and unit restrictions as the strict
/// unit-chart DXF exporter; an irrational metric does not produce a DXF.
pub fn export_exact_make2d_dxf_with_metric(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
    units: CadUnits,
) -> R<String> {
    let f = drawing_unit_scale(units)?;
    let pieces = exact_metric_pieces(frame, edges, spans, DrawingFormat::Dxf)?;
    render_make2d_dxf(&pieces, units, f)
}

fn drawing_unit_scale(units: CadUnits) -> R<f64> {
    Ok(match units {
        CadUnits::Meters => 1.,
        CadUnits::Millimeters => 1000.,
        _ => {
            return Err(unsupported(
                DrawingFormat::Dxf,
                "exact drawing units must be metres or millimetres",
            ))
        }
    })
}

fn render_make2d_dxf(pieces: &[Piece], units: CadUnits, f: f64) -> R<String> {
    render_make2d_dxf_page(pieces, units, f, None)
}

fn render_make2d_dxf_page(
    pieces: &[Piece],
    units: CadUnits,
    unit_factor: f64,
    metric: Option<BoundedDxfMetric>,
) -> R<String> {
    let mut b = bounds(pieces)?;
    let coordinate_factor = if metric.is_some() {
        // Bounded pieces have already been explicitly converted to the
        // final model units. Outward bounds also cover decimal emission.
        b.min = b.min.map(f64::next_down);
        b.max = b.max.map(f64::next_up);
        1.
    } else {
        unit_factor
    };
    let mut w = Dxf::new();
    w.section("HEADER")?;
    w.pair(9, "$ACADVER")?;
    w.pair(1, "AC1015")?;
    w.pair(9, "$HANDSEED")?;
    w.pair(5, "100000")?;
    w.pair(9, "$INSUNITS")?;
    w.pair(70, units.to_insunits())?;
    w.pair(9, "$EXTMIN")?;
    w.extremum(b.min, coordinate_factor, false)?;
    w.pair(9, "$EXTMAX")?;
    w.extremum(b.max, coordinate_factor, true)?;
    if let Some(m) = metric {
        // DXF group 999 is a comment, never a fake geometry entity. Native
        // readers can ignore it; the typed artifact returns the same proof.
        let [x, y] = m.coordinate_error_bound_m.map(f64::next_up);
        w.pair(999, "tomo.make2d/bounded-isometric-dxf/1")?;
        w.pair(
            999,
            format_args!("coordinate-error-bound-metres {} {}", Number(x), Number(y)),
        )?;
    }
    w.pair(0, "ENDSEC")?;
    let records = w.standard_tables(unit_factor)?;
    w.standard_blocks(&records)?;
    w.section("ENTITIES")?;
    for p in pieces {
        write_dxf_piece(&mut w, p, &records[0], coordinate_factor, metric.is_some())?;
    }
    w.pair(0, "ENDSEC")?;
    w.pair(0, "EOF")?;
    Ok(w.out)
}

/// Opt-in bounded Isometric DXF, with native LINE and a certified subset
/// of SPLINE. It changes no trim/domain, weight, knot or visibility span:
/// the coordinate-only rounding is bounded in metres. Conics, multi-span
/// splines and curves lacking a representable monotone axis typed-refuse.
pub fn export_make2d_dxf_with_bounded_metric(
    frame: &ProjectionFrame,
    edges: &[ProjectedEdge],
    spans: &[VisibilitySpan],
    units: CadUnits,
    options: DxfMetricOptions,
) -> R<BoundedMetricDxf> {
    let f = drawing_unit_scale(units)?;
    if !options.max_coordinate_error_m.is_finite() || options.max_coordinate_error_m <= 0. {
        return Err(ExactDrawingError::InvalidProof(
            "DXF metric tolerance must be finite and strictly positive",
        ));
    }
    let squared = verified_iso_rows(frame, DrawingFormat::Dxf)?;
    let [(sx, ix), (sy, iy)] = squared.map(iso_scale);
    let scales = [sx, sy];
    let intervals = [ix, iy];
    let mut pieces = prepared(edges, spans, DrawingFormat::Dxf)?;
    let b = bounds(&pieces)?;
    let mut metric = BoundedDxfMetric {
        units,
        axis_length_squared: squared,
        true_axis_scale_enclosure: intervals,
        coordinate_error_bound_m: [0.; 2],
        true_content_bounds_m: DrawingBounds::new(),
    };
    for axis in 0..2 {
        let [lo, hi] = mapped_axis_bound(b.min[axis], b.max[axis], intervals[axis]);
        metric.true_content_bounds_m.min[axis] = lo;
        metric.true_content_bounds_m.max[axis] = hi;
    }
    let mut point = |p: &mut Point| -> R<()> {
        for (axis, x) in p.iter_mut().enumerate() {
            let q = (*x * scales[axis]) * f;
            if !bounded(q) {
                return Err(ExactDrawingError::Precision(
                    "DXF metric coordinate out of range",
                ));
            }
            // The binary64 value in the chosen CAD units is serialized as a
            // shortest roundtripping decimal. Bound that real decimal and
            // the lowering into metres independently of runtime rounding.
            let [out_lo, out_hi] = if q == 0. {
                [0., 0.]
            } else {
                [(q.next_down() / f).next_down(), (q.next_up() / f).next_up()]
            };
            let [real_lo, real_hi] = mapped_axis_bound(*x, *x, intervals[axis]);
            let e = (out_hi - real_lo)
                .abs()
                .max((real_hi - out_lo).abs())
                .next_up();
            if !e.is_finite() || e.next_up().next_up() > options.max_coordinate_error_m.next_down()
            {
                return Err(ExactDrawingError::Precision(
                    "isometric DXF physical metric cannot meet the requested coordinate tolerance",
                ));
            }
            metric.coordinate_error_bound_m[axis] = metric.coordinate_error_bound_m[axis].max(e);
            *x = q;
        }
        Ok(())
    };
    for p in &mut pieces {
        match &mut p.geometry {
            Geometry::Line(a, b) => {
                point(a)?;
                point(b)?;
                if a == b {
                    return Err(ExactDrawingError::Precision("isometric DXF line collapsed"));
                }
            }
            Geometry::Conic { .. } => {
                return Err(unsupported(
                    DrawingFormat::Dxf,
                    "native DXF conic not certified for the bounded isometric metric",
                ));
            }
            Geometry::Spline {
                degree,
                knots,
                poles,
            } => {
                if poles.len() != *degree + 1
                    || !knots[..=*degree].iter().all(|&k| k == knots[0])
                    || !knots[*degree + 1..]
                        .iter()
                        .all(|&k| k == knots[*degree + 1])
                {
                    return Err(unsupported(
                        DrawingFormat::Dxf,
                        "bounded isometric DXF needs a single clamped spline span",
                    ));
                }
                let before = spline_direction(poles);
                for p in &mut *poles {
                    point(&mut p.position)?;
                }
                let after = spline_direction(poles);
                // Positive weights and a strictly monotone rational Bézier
                // control axis imply strict monotonicity in that coordinate
                // throughout its span. Retaining the sign precludes a
                // collapsed support or a new loop/cusp from rounding.
                if !(0..2).any(|i| before[i] != 0 && before[i] == after[i]) {
                    return Err(unsupported(
                        DrawingFormat::Dxf,
                        "bounded isometric spline needs a preserved strict monotone axis",
                    ));
                }
            }
        }
    }
    // LINE interpolation and normalized positive spline basis functions
    // are convex combinations: the maximum authored point-error bounds
    // the full original interval without sampling or estimating from pixels.
    let dxf = render_make2d_dxf_page(&pieces, units, f, Some(metric))?;
    Ok(BoundedMetricDxf { dxf, metric })
}

fn spline_direction(poles: &[WeightedUv]) -> [i8; 2] {
    [0, 1].map(|axis| {
        if poles
            .windows(2)
            .all(|p| p[0].position[axis] < p[1].position[axis])
        {
            1
        } else if poles
            .windows(2)
            .all(|p| p[0].position[axis] > p[1].position[axis])
        {
            -1
        } else {
            0
        }
    })
}

#[cfg(test)]
#[path = "exact_drafting_export_tests.rs"]
mod tests;

#[path = "exact_drafting_cylinder.rs"]
mod cylinder;
pub use cylinder::{
    export_isolated_cylinder_dxf, export_isolated_cylinder_svg, CoincidentHiddenStrokes,
    CylinderDrawingExchangeError, IsolatedCylinderDrawingExchange,
};

#[path = "exact_section_export.rs"]
mod exact_section_export;
pub use exact_section_export::{export_exact_section_dxf, export_exact_section_svg,export_exact_section_dxf_query,export_exact_section_svg_query};

#[path = "drafting_vector.rs"]
pub mod drafting_vector;
