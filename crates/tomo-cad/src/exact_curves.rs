//! Bounded raw DXF curve adapter. Do not go through the display CadEntity:
//! it intentionally drops extrusion axes, spline knots and spline weights.
//! Positions/radii cross the unit boundary once; trims/weights/knots do not.
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{Curve3D, ParameterRange, RigidPlacement};
use tomo_nurbs::{ControlPoint, NurbsCurve};

#[derive(Debug, Clone, PartialEq)]
pub struct ExactDxfCurve {
    pub curve: Curve3D,
    pub domain: ParameterRange,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ExactCurveError {
    #[error("missing DXF group {0}")]
    MissingGroup(i32),
    #[error("duplicate DXF group {0}")]
    DuplicateGroup(i32),
    #[error("invalid DXF group {0}")]
    InvalidGroup(i32),
    #[error("invalid analytic DXF geometry: {0}")]
    InvalidGeometry(&'static str),
    #[error("unsupported exact DXF curve: {0}")]
    Unsupported(&'static str),
    #[error("invalid DXF spline: {0}")]
    InvalidSpline(String),
}

type R<T> = Result<T, ExactCurveError>;
type Field = (i32, String);

fn scalar(fields: &[Field], code: i32) -> R<Option<&str>> {
    let mut values = fields.iter().filter(|(k, _)| *k == code);
    let first = values.next().map(|(_, s)| s.trim());
    if values.next().is_some() {
        return Err(ExactCurveError::DuplicateGroup(code));
    }
    Ok(first)
}

fn number(s: &str, code: i32) -> R<f64> {
    let v = s
        .trim()
        .parse::<f64>()
        .map_err(|_| ExactCurveError::InvalidGroup(code))?;
    if !v.is_finite() {
        return Err(ExactCurveError::InvalidGroup(code));
    }
    // Decimal underflow is not a newly authored exact zero.
    if v == 0.
        && s.trim()
            .split(['e', 'E'])
            .next()
            .unwrap_or("")
            .bytes()
            .any(|c| (b'1'..=b'9').contains(&c))
    {
        return Err(ExactCurveError::InvalidGroup(code));
    }
    Ok(v)
}

fn real(fields: &[Field], code: i32) -> R<f64> {
    number(
        scalar(fields, code)?.ok_or(ExactCurveError::MissingGroup(code))?,
        code,
    )
}

fn integer(fields: &[Field], code: i32, default: Option<usize>) -> R<usize> {
    match scalar(fields, code)? {
        Some(s) => s
            .parse::<usize>()
            .map_err(|_| ExactCurveError::InvalidGroup(code)),
        None => default.ok_or(ExactCurveError::MissingGroup(code)),
    }
}

fn raw_vector(fields: &[Field], code: i32) -> R<Vec3> {
    Ok(Vec3::new(
        real(fields, code)?,
        real(fields, code + 10)?,
        real(fields, code + 20)?,
    ))
}

fn oriented_normal(fields: &[Field]) -> R<Vec3> {
    let codes = [210, 220, 230];
    let vals = codes.map(|c| scalar(fields, c));
    if vals.iter().all(|v| matches!(v, Ok(None))) {
        return Ok(Vec3::unit_z());
    }
    normalized(raw_vector(fields, 210)?)
        .ok_or(ExactCurveError::InvalidGeometry("zero extrusion direction"))
}

fn components(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn vector([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}

fn vector_length(p: Vec3) -> f64 {
    p.x.hypot(p.y).hypot(p.z)
}

fn normalized(p: Vec3) -> Option<Vec3> {
    let m = p.x.abs().max(p.y.abs()).max(p.z.abs());
    if !m.is_finite() || m == 0. {
        return None;
    }
    let q = vector(components(p).map(|x| x / m));
    let l = vector_length(q);
    let n = vector(components(q).map(|x| x / l));
    // Decline a direction whose nonzero component was lost while scaling.
    (components(n)
        .iter()
        .zip(components(p))
        .all(|(&x, raw)| raw == 0. || x != 0.))
    .then_some(n)
}

fn metric(x: f64, scale: f64) -> R<f64> {
    let v = x * scale;
    if !v.is_finite() || (x != 0. && v == 0.) {
        return Err(ExactCurveError::InvalidGeometry(
            "unit conversion is not representable",
        ));
    }
    Ok(v)
}

fn metric_point(p: Vec3, scale: f64) -> R<Vec3> {
    Ok(Vec3::new(
        metric(p.x, scale)?,
        metric(p.y, scale)?,
        metric(p.z, scale)?,
    ))
}

fn frame_from_parts(origin: Vec3, x_axis: Vec3, y_axis: Vec3, normal: Vec3) -> R<Plane> {
    RigidPlacement::try_from(Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    })
    .map(|p| p.frame())
    .map_err(|_| ExactCurveError::InvalidGeometry("non-orthonormal curve frame"))
}

fn ocs_frame(fields: &[Field], scale: f64) -> R<Plane> {
    let n = oriented_normal(fields)?;
    // Autodesk DXF arbitrary axis algorithm: choose World Y close to the
    // WCS Z poles, otherwise World Z. OCS and WCS share their origin.
    let help = if n.x.abs() < 1. / 64. && n.y.abs() < 1. / 64. {
        Vec3::unit_y()
    } else {
        Vec3::unit_z()
    };
    let x = normalized(help.cross(n))
        .ok_or(ExactCurveError::InvalidGeometry("indeterminate OCS X axis"))?;
    let y = n.cross(x);
    let p = raw_vector(fields, 10)?;
    let c = metric_point(p, scale)?;
    frame_from_parts(x * c.x + y * c.y + n * c.z, x, y, n)
}

fn positive(v: f64, reason: &'static str) -> R<f64> {
    if v.is_finite() && v > 0. {
        Ok(v)
    } else {
        Err(ExactCurveError::InvalidGeometry(reason))
    }
}

fn no_thickness(fields: &[Field]) -> R<()> {
    if let Some(v) = scalar(fields, 39)? {
        if number(v, 39)? != 0. {
            return Err(ExactCurveError::Unsupported("nonzero entity thickness"));
        }
    }
    Ok(())
}

/// Authored positive orientation with at most one crossing of the cut.
/// Keep the supplied start; never permute endpoints or reinterpret equal
/// parameters as a full turn.
fn wrapped(start: f64, end: f64, period: f64, full_turn: bool) -> R<ParameterRange> {
    if !(0. ..=period).contains(&start) || !(0. ..=period).contains(&end) {
        return Err(ExactCurveError::Unsupported(
            "angular parameters outside one authored turn",
        ));
    }
    let hi = if end < start { end + period } else { end };
    if hi <= start || (!full_turn && hi - start >= period) {
        return Err(ExactCurveError::InvalidGeometry(
            "zero or inadmissible full-turn trim",
        ));
    }
    Ok(ParameterRange {
        min: start,
        max: hi,
    })
}

fn repeat_numbers(fields: &[Field], code: i32) -> R<Vec<f64>> {
    fields
        .iter()
        .filter(|(k, _)| *k == code)
        .map(|(_, s)| number(s, code))
        .collect()
}

/// Match complete coordinate triplets without zero-filling, truncating, or
/// independently zipping disordered/missing components.
fn point_series(fields: &[Field], code: i32) -> R<Vec<Vec3>> {
    let mut out = Vec::new();
    let mut pending = [0.; 3];
    let mut slot = 0;
    for (k, s) in fields {
        if ![code, code + 10, code + 20].contains(k) {
            continue;
        }
        if *k != code + 10 * slot as i32 {
            return Err(ExactCurveError::InvalidGroup(*k));
        }
        pending[slot] = number(s, *k)?;
        slot += 1;
        if slot == 3 {
            out.push(vector(pending));
            slot = 0;
        }
    }
    if slot != 0 {
        return Err(ExactCurveError::MissingGroup(code + 10 * slot as i32));
    }
    Ok(out)
}

fn spline(fields: &[Field], scale: f64) -> R<ExactDxfCurve> {
    let flags = integer(fields, 70, Some(0))?;
    if flags & !31 != 0 {
        return Err(ExactCurveError::Unsupported("unknown spline flags"));
    }
    let periodic = flags & 2 != 0;
    if periodic && flags & 1 == 0 {
        return Err(ExactCurveError::Unsupported(
            "periodic spline must explicitly declare closure",
        ));
    }
    let degree = integer(fields, 71, None)?;
    let knot_count = integer(fields, 72, None)?;
    let pole_count = integer(fields, 73, None)?;
    let fit_count = integer(fields, 74, Some(0))?;
    if pole_count == 0 {
        return Err(ExactCurveError::Unsupported(
            "fit-only spline has no authored control net",
        ));
    }
    let fits = point_series(fields, 11)?;
    if fits.len() != fit_count {
        return Err(ExactCurveError::InvalidGroup(74));
    }
    let knots = repeat_numbers(fields, 40)?;
    let mut weights = repeat_numbers(fields, 41)?;
    let raw = point_series(fields, 10)?;
    if raw.len() != pole_count {
        return Err(ExactCurveError::InvalidGroup(73));
    }
    if knots.len() != knot_count {
        return Err(ExactCurveError::InvalidGroup(72));
    }
    if degree == 0
        || degree >= pole_count
        || degree
            .checked_add(pole_count)
            .and_then(|n| n.checked_add(1))
            != Some(knot_count)
    {
        return Err(ExactCurveError::InvalidGeometry(
            "spline degree/control/knot counts disagree",
        ));
    }
    if weights.is_empty() {
        weights.resize(pole_count, 1.);
    }
    if weights.len() != pole_count || weights.iter().any(|&w| w <= 0.) {
        return Err(ExactCurveError::InvalidGroup(41));
    }
    if flags & 4 == 0 && weights.iter().any(|&w| w != 1.) {
        return Err(ExactCurveError::InvalidGeometry(
            "nonunit spline weights without rational flag",
        ));
    }

    let closed = flags & 1 != 0;
    let (a, b) = (knots[degree], knots[pole_count]);
    if !(a < b && (b - a).is_finite()) {
        return Err(ExactCurveError::InvalidGeometry(
            "nonfinite or collapsed spline domain",
        ));
    }
    if periodic {
        // Accept only an authored periodic representation. Do not invent wrapped
        // controls or extrapolate the extra knots. Equality of the repeated
        // homogeneous poles and period-shifted knots gives the same basis on
        // both sides of the seam, not just nearby evaluated samples.
        let unique = pole_count - degree;
        if unique <= degree
            || raw[..degree] != raw[unique..]
            || weights[..degree] != weights[unique..]
            || knots.windows(2).any(|k| k[0] >= k[1])
            || knots
                .iter()
                .zip(knots.iter().skip(unique))
                .any(|(k, q)| q - k != b - a)
        {
            return Err(ExactCurveError::Unsupported(
                "periodic spline lacks certified repeated weighted controls and periodic knots",
            ));
        }
    } else if closed
        && (raw.first() != raw.last()
            || knots[..=degree].iter().any(|&x| x != a)
            || knots[pole_count..].iter().any(|&x| x != b))
    {
        return Err(ExactCurveError::Unsupported(
            "closed spline requires an explicit clamped seam",
        ));
    }
    let start = raw[0];
    if raw.iter().all(|p| *p == start) {
        return Err(ExactCurveError::InvalidGeometry("coincident spline poles"));
    }
    // Exact retention is not a permission to collapse distinct raw poles
    // to the same metric coordinate. This also catches loss of a 1-ULP
    // source bend without relying on post-conversion coincidence of poles.
    for axis in 0..3 {
        let mut levels = raw.iter().map(|&p| components(p)[axis]).collect::<Vec<_>>();
        levels.sort_by(f64::total_cmp);
        for pair in levels.windows(2) {
            if pair[0] != pair[1] && metric(pair[0], scale)? == metric(pair[1], scale)? {
                return Err(ExactCurveError::InvalidGeometry(
                    "distinct spline coordinates collapse during unit conversion",
                ));
            }
        }
    }
    let mut controls = Vec::with_capacity(pole_count);
    for (p, w) in raw.into_iter().zip(weights) {
        let pos = metric_point(p, scale)?;
        for x in components(pos) {
            let y = x * w;
            if !y.is_finite() || (x != 0. && y == 0.) {
                return Err(ExactCurveError::InvalidGeometry(
                    "spline homogeneous pole is not representable",
                ));
            }
        }
        controls.push(ControlPoint::new(pos, w));
    }
    let curve = NurbsCurve::new(degree, knots, controls, closed)
        .map_err(|e| ExactCurveError::InvalidSpline(e.to_string()))?;
    let (min, max) = curve.domain();
    Ok(ExactDxfCurve {
        curve: Curve3D::NurbsCurve { curve },
        domain: ParameterRange { min, max },
    })
}

/// Parse one raw DXF entity. Exact curve data is returned independently of
/// display/preview. Unrelated entity kinds return `Ok(None)`. The caller
/// resolves the document units and owns block/INSERT placement separately.
pub fn read_exact_dxf_curve(
    kind: &str,
    fields: &[(i32, String)],
    metres_per_unit: f64,
) -> Result<Option<ExactDxfCurve>, ExactCurveError> {
    if !matches!(kind, "ARC" | "CIRCLE" | "ELLIPSE" | "SPLINE") {
        return Ok(None);
    }
    let sanitized = raw_geometry_fields(fields)?;
    let fields = sanitized.as_ref();
    let scale = positive(metres_per_unit, "expected finite positive metre scale")?;
    let out = match kind {
        "ARC" | "CIRCLE" => {
            no_thickness(fields)?;
            let radius = metric(
                positive(real(fields, 40)?, "nonpositive circle radius")?,
                scale,
            )?;
            let frame = ocs_frame(fields, scale)?;
            if kind == "ARC" {
                let deg = wrapped(real(fields, 50)?, real(fields, 51)?, 360., false)?;
                let angles = ParameterRange {
                    min: deg.min.to_radians(),
                    max: deg.max.to_radians(),
                };
                if angles.min >= angles.max {
                    return Err(ExactCurveError::InvalidGeometry(
                        "arc radians collapse the trim",
                    ));
                }
                ExactDxfCurve {
                    curve: Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    },
                    domain: angles,
                }
            } else {
                ExactDxfCurve {
                    curve: Curve3D::Circle { frame, radius },
                    domain: ParameterRange { min: 0., max: TAU },
                }
            }
        }
        "ELLIPSE" => {
            let center = metric_point(raw_vector(fields, 10)?, scale)?;
            let major = raw_vector(fields, 11)?;
            let x = normalized(major)
                .ok_or(ExactCurveError::InvalidGeometry("zero ellipse major axis"))?;
            let n = oriented_normal(fields)?;
            if x.dot(n).abs() > 64. * f64::EPSILON {
                return Err(ExactCurveError::InvalidGeometry(
                    "ellipse major axis is not perpendicular to its normal",
                ));
            }
            let y = normalized(n.cross(x)).ok_or(ExactCurveError::InvalidGeometry(
                "indeterminate ellipse minor axis",
            ))?;
            let frame = frame_from_parts(center, x, y, n)?;
            let ratio = real(fields, 40)?;
            if !(ratio > 0. && ratio <= 1.) {
                return Err(ExactCurveError::InvalidGeometry(
                    "ellipse minor/major ratio outside (0,1]",
                ));
            }
            // Scale before computing the metric length; a source norm that
            // would overflow can still have a perfectly representable length.
            let rx = positive(
                vector_length(metric_point(major, scale)?),
                "ellipse major radius is unrepresentable",
            )?;
            let ry = metric(rx, ratio)?;
            let domain = wrapped(real(fields, 41)?, real(fields, 42)?, TAU, true)?;
            ExactDxfCurve {
                curve: Curve3D::Ellipse {
                    frame,
                    radius_x: rx,
                    radius_y: ry,
                },
                domain,
            }
        }
        "SPLINE" => spline(fields, scale)?,
        _ => unreachable!(),
    };
    Ok(Some(out))
}

/// How to obtain physical units for an exact DXF document. No implicit
/// metre default or legacy unitless hint is used.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ExactDxfUnitPolicy {
    #[default]
    RequireInsunits,
    /// Interpret missing/unitless source units explicitly. If the document
    /// already declares physical units, this must match the declaration.
    Explicit(crate::model::CadUnits),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExactDxfDocument {
    /// Raw source declaration: absent, explicit unitless (0), or a known code.
    pub source_insunits: Option<i32>,
    /// Physical source units used to convert all model-space positions to metres.
    pub resolved_units: crate::model::CadUnits,
    pub metres_per_source_unit: f64,
    pub curves: Vec<ExactDxfEntity>,
    /// Counts of other top-level records, not a claim of exact coverage for
    /// those kinds. Child POLYLINE records and unused BLOCKS are not emitted.
    pub other_entity_counts: std::collections::BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExactDxfEntity {
    /// Zero-based path and segment. HATCH loops are never conflated.
    pub path: usize,
    pub segment: usize,
    pub hatch_flags: Option<usize>,
    /// One-based top-level entity ordinal in source order, including other kinds.
    pub ordinal: usize,
    /// One-based line of the code 0 starting this entity.
    pub line: usize,
    pub kind: String,
    pub geometry: ExactDxfCurve,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ExactDxfDocumentError {
    #[error("invalid DXF document at line {line}: {reason}")]
    Syntax { line: usize, reason: &'static str },
    #[error("exact DXF exceeds its {limit} indexed group-pair budget")]
    GroupBudget { limit: usize },
    #[error("exact DXF group index allocation failed")]
    GroupAllocation,
    #[error("missing or unitless DXF $INSUNITS; provide explicit physical units")]
    UnitsRequired,
    #[error("invalid DXF $INSUNITS: {0}")]
    InvalidInsunits(#[source] ExactCurveError),
    #[error("unsupported DXF $INSUNITS value {0}")]
    UnsupportedInsunits(i32),
    #[error("explicit physical units do not match DXF $INSUNITS ({declared} vs {explicit})")]
    ConflictingUnits { declared: i32, explicit: i32 },
    #[error("exact DXF block insertion is not supported: {kind} #{ordinal} at line {line}")]
    UnsupportedInsert {
        kind: String,
        ordinal: usize,
        line: usize,
    },
    #[error("invalid exact DXF entity {kind} #{ordinal} at line {line}: {source}")]
    Entity {
        kind: String,
        ordinal: usize,
        line: usize,
        #[source]
        source: ExactCurveError,
    },
}

type DocResult<T> = Result<T, ExactDxfDocumentError>;

struct TextPair<'a> {
    code: i32,
    value: &'a str,
    line: usize,
}

fn syntax(line: usize, reason: &'static str) -> ExactDxfDocumentError {
    ExactDxfDocumentError::Syntax { line, reason }
}

// The legacy parser deliberately drops bad code lines and odd terminal pairs.
// The exact reader uses a separate framed view, without changing that behavior.
fn exact_text_pairs(input: &str) -> DocResult<Vec<TextPair<'_>>> {
    exact_text_pairs_bounded(input, usize::MAX)
}

fn exact_text_pairs_bounded(input: &str, limit: usize) -> DocResult<Vec<TextPair<'_>>> {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut lines = input.lines().enumerate();
    let mut pairs = Vec::new();
    while let Some((i, code_line)) = lines.next() {
        let line = i + 1;
        let code = code_line
            .trim()
            .parse::<i32>()
            .map_err(|_| syntax(line, "invalid group code"))?;
        let (_, value) = lines
            .next()
            .ok_or_else(|| syntax(line, "missing group value"))?;
        if value.contains('\0') {
            return Err(syntax(line + 1, "NUL in text DXF value"));
        }
        // Comment records do not delimit sections, variables, or entities.
        if code != 999 {
            if pairs.len() == limit {
                return Err(ExactDxfDocumentError::GroupBudget { limit });
            }
            pairs.try_reserve(1).map_err(|_| ExactDxfDocumentError::GroupAllocation)?;
            pairs.push(TextPair {
                code,
                value: value.trim(),
                line,
            });
        }
    }
    Ok(pairs)
}

fn section_marker(pair: &TextPair<'_>, keyword: &str) -> bool {
    pair.code == 0 && pair.value == keyword
}

fn exact_sections<'a, 'b>(
    pairs: &'a [TextPair<'b>],
) -> DocResult<(Option<&'a [TextPair<'b>]>, &'a [TextPair<'b>])> {
    let mut header = None;
    let mut entities = None;
    let mut index = 0;
    let last_line = pairs.last().map_or(1, |p| p.line + 2);
    loop {
        let first = pairs
            .get(index)
            .ok_or_else(|| syntax(last_line, "missing EOF record"))?;
        if section_marker(first, "EOF") {
            if let Some(extra) = pairs.get(index + 1) {
                return Err(syntax(extra.line, "record after EOF"));
            }
            return Ok((
                header,
                entities.ok_or_else(|| syntax(first.line, "missing ENTITIES section"))?,
            ));
        }
        if !section_marker(first, "SECTION") {
            return Err(syntax(first.line, "expected SECTION or EOF"));
        }
        let name = pairs
            .get(index + 1)
            .filter(|p| p.code == 2 && !p.value.is_empty())
            .ok_or_else(|| syntax(first.line, "missing section name"))?;
        let start = index + 2;
        index = start;
        loop {
            let item = pairs
                .get(index)
                .ok_or_else(|| syntax(last_line, "missing ENDSEC record"))?;
            if section_marker(item, "ENDSEC") {
                break;
            }
            if section_marker(item, "SECTION") || section_marker(item, "EOF") {
                return Err(syntax(item.line, "missing ENDSEC record"));
            }
            index += 1;
        }
        let slot = match name.value {
            "HEADER" => Some(&mut header),
            "ENTITIES" => Some(&mut entities),
            _ => None,
        };
        if let Some(slot) = slot {
            if slot.replace(&pairs[start..index]).is_some() {
                return Err(syntax(name.line, "duplicate HEADER or ENTITIES section"));
            }
        }
        index += 1;
    }
}

fn document_insunits(header: &[TextPair<'_>]) -> DocResult<Option<i32>> {
    use ExactDxfDocumentError::InvalidInsunits;
    let mut found = None;
    for (index, pair) in header.iter().enumerate() {
        if pair.code != 9 || pair.value != "$INSUNITS" {
            continue;
        }
        if found.is_some() {
            return Err(syntax(pair.line, "duplicate $INSUNITS declaration"));
        }
        let mut values = header[index + 1..].iter().take_while(|p| p.code != 9);
        let value = values
            .next()
            .ok_or(InvalidInsunits(ExactCurveError::MissingGroup(70)))?;
        if value.code != 70 {
            return Err(InvalidInsunits(ExactCurveError::MissingGroup(70)));
        }
        if let Some(extra) = values.next() {
            return Err(InvalidInsunits(if extra.code == 70 {
                ExactCurveError::DuplicateGroup(70)
            } else {
                ExactCurveError::InvalidGroup(extra.code)
            }));
        }
        found = Some(
            value
                .value
                .parse::<i32>()
                .map_err(|_| InvalidInsunits(ExactCurveError::InvalidGroup(70)))?,
        );
    }
    Ok(found)
}

fn resolve_document_units(
    raw: Option<i32>,
    policy: ExactDxfUnitPolicy,
) -> DocResult<crate::model::CadUnits> {
    use crate::model::CadUnits;
    let declared = match raw {
        None | Some(0) => None,
        Some(1..=7 | 21) => raw.map(CadUnits::from_insunits),
        Some(other) => return Err(ExactDxfDocumentError::UnsupportedInsunits(other)),
    };
    match (declared, policy) {
        (Some(units), ExactDxfUnitPolicy::RequireInsunits) => Ok(units),
        (_, ExactDxfUnitPolicy::Explicit(CadUnits::Unitless))
        | (None, ExactDxfUnitPolicy::RequireInsunits) => Err(ExactDxfDocumentError::UnitsRequired),
        (Some(units), ExactDxfUnitPolicy::Explicit(explicit)) if units != explicit => {
            Err(ExactDxfDocumentError::ConflictingUnits {
                declared: units.to_insunits(),
                explicit: explicit.to_insunits(),
            })
        }
        (_, ExactDxfUnitPolicy::Explicit(explicit)) => Ok(explicit),
    }
}

fn entity_geometry_fields(raw: &[TextPair<'_>]) -> R<Vec<Field>> {
    let mut fields = Vec::with_capacity(raw.len());
    let mut control_depth = 0_usize;
    for p in raw {
        if p.code == 102 {
            match p.value.as_bytes().first() {
                Some(b'{') if p.value.len() > 1 => control_depth += 1,
                Some(b'}') if p.value == "}" && control_depth != 0 => control_depth -= 1,
                _ => return Err(ExactCurveError::InvalidGroup(102)),
            }
        } else if control_depth == 0 {
            fields.push((p.code, p.value.to_owned()));
        }
    }
    if control_depth != 0 {
        return Err(ExactCurveError::InvalidGroup(102));
    }
    Ok(fields)
}

// Raw entity callers do not necessarily come via the document scanner. Apply
// precisely the same 102 handling there without allocating on ordinary rows.
fn raw_geometry_fields(fields: &[Field]) -> R<std::borrow::Cow<'_, [Field]>> {
    if !fields.iter().any(|p| p.0 == 102) {
        return Ok(std::borrow::Cow::Borrowed(fields));
    }
    let rows = fields
        .iter()
        .map(|(code, value)| TextPair {
            code: *code,
            value: value.trim(),
            line: 0,
        })
        .collect::<Vec<_>>();
    Ok(std::borrow::Cow::Owned(entity_geometry_fields(&rows)?))
}

fn require_model_space(fields: &[Field]) -> R<()> {
    let paper_space = integer(fields, 67, Some(0))?;
    if paper_space > 1 {
        return Err(ExactCurveError::InvalidGroup(67));
    }
    if paper_space == 1
        || scalar(fields, 410)?.is_some_and(|name| !name.eq_ignore_ascii_case("Model"))
    {
        return Err(ExactCurveError::Unsupported(
            "paper-space DXF geometry has no certified model-unit placement",
        ));
    }
    Ok(())
}

/// Strict ASCII DXF document entry point for analytic ARC, CIRCLE, ELLIPSE,
/// control-defined SPLINE, LWPOLYLINE, and HATCH boundary paths. Consumes original ENTITIES groups before any
/// display import. On any malformed recognized entity, returns its source
/// location and reason instead of partial success. Other entity kinds are
/// counted, not translated. Recognized paper-space curves are refused.
/// BLOCKS are definitions only; any top-level
/// INSERT/MINSERT is refused, even if the placement looks like identity.
/// The legacy DXF/display route is unaffected.
pub fn read_exact_dxf_document(
    input: &str,
    unit_policy: ExactDxfUnitPolicy,
) -> DocResult<ExactDxfDocument> {
    let pairs = exact_text_pairs(input)?;
    let (header, entities) = exact_sections(&pairs)?;
    let source_insunits = document_insunits(header.unwrap_or_default())?;
    let resolved_units = resolve_document_units(source_insunits, unit_policy)?;
    let metres_per_source_unit = resolved_units.to_meters_factor();
    let mut out = ExactDxfDocument {
        source_insunits,
        resolved_units,
        metres_per_source_unit,
        curves: Vec::new(),
        other_entity_counts: std::collections::BTreeMap::new(),
    };
    let mut start = 0;
    let mut ordinal = 0;
    let mut polyline = None;
    while let Some(record) = entities.get(start) {
        if record.code != 0 || record.value.is_empty() {
            return Err(syntax(record.line, "expected top-level entity marker"));
        }
        let end = entities[start + 1..]
            .iter()
            .position(|p| p.code == 0)
            .map_or(entities.len(), |offset| start + 1 + offset);
        let raw = &entities[start + 1..end];
        start = end;
        let kind = record.value.to_ascii_uppercase();
        if polyline.is_some() {
            match kind.as_str() {
                "VERTEX" => continue,
                "SEQEND" => {
                    polyline = None;
                    continue;
                }
                _ => return Err(syntax(record.line, "POLYLINE without SEQEND")),
            }
        }
        ordinal += 1;
        let line = record.line;
        match kind.as_str() {
            "INSERT" | "MINSERT" => {
                return Err(ExactDxfDocumentError::UnsupportedInsert {
                    kind,
                    ordinal,
                    line,
                });
            }
            "BLOCK" | "ENDBLK" | "VERTEX" | "SEQEND" | "ATTRIB" => {
                return Err(syntax(line, "orphaned child or definition in ENTITIES"));
            }
            "LWPOLYLINE" | "HATCH" | "ARC" | "CIRCLE" | "ELLIPSE" | "SPLINE" => {
                let paths = entity_geometry_fields(raw)
                    .and_then(|fields| {
                        require_model_space(&fields)?;
                        read_exact_dxf_paths(&kind, &fields, metres_per_source_unit)?.ok_or(
                            ExactCurveError::Unsupported("unavailable recognized exact DXF path"),
                        )
                    })
                    .map_err(|source| ExactDxfDocumentError::Entity {
                        kind: kind.clone(),
                        ordinal,
                        line,
                        source,
                    })?;
                for (path, data) in paths.into_iter().enumerate() {
                    for (segment, geometry) in data.segments.into_iter().enumerate() {
                        out.curves.push(ExactDxfEntity {
                            ordinal,
                            line,
                            kind: kind.clone(),
                            path,
                            segment,
                            hatch_flags: data.hatch_flags,
                            geometry,
                        });
                    }
                }
            }
            _ => {
                if kind == "POLYLINE" {
                    polyline = Some(line);
                }
                *out.other_entity_counts.entry(kind).or_insert(0) += 1;
            }
        }
    }
    if let Some(line) = polyline {
        return Err(syntax(line, "POLYLINE without SEQEND"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(raw: &[(i32, &str)]) -> Vec<Field> {
        raw.iter().map(|&(k, v)| (k, v.into())).collect()
    }

    fn read(kind: &str, raw: &[(i32, &str)], scale: f64) -> ExactDxfCurve {
        read_exact_dxf_curve(kind, &fields(raw), scale)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn exact_curves_wrapped_arc_keeps_authored_ocs_and_directed_trim() {
        let got = read(
            "ARC",
            &[
                (10, "10"),
                (20, "20"),
                (30, "30"),
                (40, "2"),
                (50, "350"),
                (51, "10"),
                (210, "0"),
                (220, "1"),
                (230, "0"),
            ],
            0.001,
        );
        let expect = ParameterRange {
            min: 350f64.to_radians(),
            max: 370f64.to_radians(),
        };
        assert_eq!(got.domain, expect);
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = got.curve
        else {
            panic!("analytic arc lost")
        };
        assert_eq!(angles, expect);
        assert_eq!(radius, 0.002);
        assert_eq!(frame.origin, Vec3::new(-0.01, 0.03, 0.02));
        assert_eq!(frame.x_axis, -Vec3::unit_x());
        assert_eq!(frame.y_axis, Vec3::unit_z());
        assert_eq!(frame.normal, Vec3::unit_y());
        assert!(
            frame
                .point_at(radius * angles.min.cos(), radius * angles.min.sin())
                .z
                < frame.origin.z
        );
        assert!(
            frame
                .point_at(radius * angles.max.cos(), radius * angles.max.sin())
                .z
                > frame.origin.z
        );
    }

    #[test]
    fn exact_curves_circle_and_partial_ellipse_do_not_share_a_coordinate_system() {
        let circle = read(
            "CIRCLE",
            &[
                (10, "2"),
                (20, "3"),
                (30, "4"),
                (40, "5"),
                (210, "0"),
                (220, "0"),
                (230, "-1"),
            ],
            0.001,
        );
        assert_eq!(circle.domain, ParameterRange { min: 0., max: TAU });
        let Curve3D::Circle { frame, radius } = circle.curve else {
            panic!("analytic circle lost")
        };
        assert_eq!(frame.origin, Vec3::new(-0.002, 0.003, -0.004));
        assert_eq!(frame.normal, -Vec3::unit_z());
        assert_eq!(radius, 0.005);

        let ellipse = read(
            "ELLIPSE",
            &[
                (10, "2"),
                (20, "3"),
                (30, "4"),
                (11, "0"),
                (21, "0"),
                (31, "6"),
                (40, "0.5"),
                (41, "0.3"),
                (42, "1.7"),
                (210, "0"),
                (220, "1"),
                (230, "0"),
            ],
            0.001,
        );
        assert_eq!(ellipse.domain, ParameterRange { min: 0.3, max: 1.7 });
        let Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } = ellipse.curve
        else {
            panic!("analytic ellipse lost")
        };
        assert_eq!(frame.origin, Vec3::new(0.002, 0.003, 0.004)); // WCS, not OCS
        assert_eq!(frame.x_axis, Vec3::unit_z());
        assert_eq!(frame.y_axis, Vec3::unit_x());
        assert_eq!(frame.normal, Vec3::unit_y());
        assert_eq!((radius_x, radius_y), (0.006, 0.003));
    }

    fn authored_spline() -> Vec<Field> {
        fields(&[
            (70, "4"),
            (71, "2"),
            (72, "6"),
            (73, "3"),
            (74, "0"),
            (40, "2"),
            (40, "2"),
            (40, "2"),
            (40, "5"),
            (40, "5"),
            (40, "5"),
            (41, "1"),
            (41, "2"),
            (41, "1"),
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (10, "1000"),
            (20, "2000"),
            (30, "1000"),
            (10, "4000"),
            (20, "0"),
            (30, "0"),
        ])
    }

    #[test]
    fn exact_curves_spline_keeps_homogeneous_poles_and_absolute_knot_domain() {
        let out = read_exact_dxf_curve("SPLINE", &authored_spline(), 0.001)
            .unwrap()
            .unwrap();
        assert_eq!(out.domain, ParameterRange { min: 2., max: 5. });
        let Curve3D::NurbsCurve { curve } = out.curve else {
            panic!("spline was flattened")
        };
        assert_eq!(curve.degree, 2);
        assert_eq!(curve.knots, [2., 2., 2., 5., 5., 5.]);
        assert_eq!(
            curve.control_points,
            [
                ControlPoint::new(Vec3::zero(), 1.),
                ControlPoint::new(Vec3::new(1., 2., 1.), 2.),
                ControlPoint::new(Vec3::new(4., 0., 0.), 1.),
            ]
        );
        let expected = Vec3::new(4. / 3., 4. / 3., 2. / 3.);
        assert!(curve.evaluate(3.5).distance(expected) < 1e-14);

        let mut multi = authored_spline();
        multi.iter_mut().find(|(c, _)| *c == 72).unwrap().1 = "7".into();
        multi.iter_mut().find(|(c, _)| *c == 73).unwrap().1 = "4".into();
        let i = multi
            .iter()
            .position(|(k, v)| *k == 40 && v == "5")
            .unwrap();
        multi.insert(i, (40, "3.75".into()));
        multi.push((41, "3".into()));
        multi.extend(fields(&[(10, "6000"), (20, "3000"), (30, "4000")]));
        let out = read_exact_dxf_curve("SPLINE", &multi, 0.001)
            .unwrap()
            .unwrap();
        let Curve3D::NurbsCurve { curve } = out.curve else {
            panic!("multispan spline lost")
        };
        assert_eq!(curve.knots, [2., 2., 2., 3.75, 5., 5., 5.]);
        assert_eq!(
            curve.control_points[3],
            ControlPoint::new(Vec3::new(6., 3., 4.), 3.)
        );
    }

    #[test]
    fn exact_curves_refuse_source_ulp_that_disappears_in_metric_space() {
        let a = 16_777_216_000.000_002_f64;
        let b = 16_777_216_000.000_004_f64;
        assert_eq!(a.next_up(), b);
        assert_eq!(a * 0.001, b * 0.001);
        let mut raw = authored_spline();
        for ((_, p), stable) in raw.iter_mut().filter(|(k, _)| *k == 20).zip([a, b, a]) {
            *p = stable.to_string();
        }
        assert_eq!(
            read_exact_dxf_curve("SPLINE", &raw, 0.001),
            Err(ExactCurveError::InvalidGeometry(
                "distinct spline coordinates collapse during unit conversion"
            )),
        );
    }

    #[test]
    fn exact_curves_refuse_malformed_or_unsupported_evidence_without_a_substitute() {
        let base = fields(&[
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (40, "2"),
            (50, "15"),
            (51, "15"),
        ]);
        assert!(matches!(
            read_exact_dxf_curve("ARC", &base, 1.),
            Err(ExactCurveError::InvalidGeometry(_))
        ));
        let mut duplicate = base.clone();
        duplicate.push((40, "3".into()));
        assert_eq!(
            read_exact_dxf_curve("CIRCLE", &duplicate, 1.),
            Err(ExactCurveError::DuplicateGroup(40))
        );
        let mut partial = base.clone();
        partial.push((210, "1".into()));
        assert_eq!(
            read_exact_dxf_curve("CIRCLE", &partial, 1.),
            Err(ExactCurveError::MissingGroup(220))
        );
        let mut thick = base.clone();
        thick.push((39, "5".into()));
        assert_eq!(
            read_exact_dxf_curve("CIRCLE", &thick, 1.),
            Err(ExactCurveError::Unsupported("nonzero entity thickness"))
        );
        assert!(matches!(
            read_exact_dxf_curve("CIRCLE", &base, f64::NAN),
            Err(ExactCurveError::InvalidGeometry(_))
        ));
        assert!(read_exact_dxf_curve("LINE", &base, 1.).unwrap().is_none());

        let mut bad = authored_spline();
        bad.retain(|(k, _)| *k != 30);
        assert!(matches!(
            read_exact_dxf_curve("SPLINE", &bad, 0.001),
            Err(ExactCurveError::InvalidGroup(_))
        ));
        let mut bad = authored_spline();
        bad.iter_mut().find(|(k, _)| *k == 41).unwrap().1 = "0".into();
        assert_eq!(
            read_exact_dxf_curve("SPLINE", &bad, 0.001),
            Err(ExactCurveError::InvalidGroup(41))
        );
        let mut periodic = authored_spline();
        periodic.iter_mut().find(|(k, _)| *k == 70).unwrap().1 = "7".into();
        assert!(matches!(
            read_exact_dxf_curve("SPLINE", &periodic, 0.001),
            Err(ExactCurveError::Unsupported(_))
        ));
        let mut short = authored_spline();
        short.remove(short.iter().rposition(|(k, _)| *k == 40).unwrap());
        assert_eq!(
            read_exact_dxf_curve("SPLINE", &short, 0.001),
            Err(ExactCurveError::InvalidGroup(72))
        );
    }

    fn real_document(header: &str, blocks: &str, entities: &str) -> String {
        format!("  0\nSECTION\n  2\nHEADER\n9\n$ACADVER\n1\nAC1027\n{header}  0\nENDSEC\n  0\nSECTION\n  2\nBLOCKS\n{blocks}  0\nENDSEC\n  0\nSECTION\n  2\nENTITIES\n{entities}  0\nENDSEC\n  0\nEOF\n")
    }

    const MM: &str = "  9\n$INSUNITS\n 70\n4\n";
    const ARC: &str = "0\nARC\n5\nA1\n100\nAcDbEntity\n8\nCurves\n100\nAcDbCircle\n10\n2\n20\n3\n30\n4\n40\n5\n210\n0\n220\n1\n230\n0\n100\nAcDbArc\n50\n350\n51\n10\n";
    const LINE: &str = "0\nLINE\n8\nOther\n10\n0\n20\n0\n30\n0\n11\n2\n21\n0\n31\n0\n";
    const CIRCLE: &str = "0\nCIRCLE\n100\nAcDbEntity\n8\nCurves\n100\nAcDbCircle\n10\n2\n20\n3\n30\n4\n40\n5\n210\n0\n220\n0\n230\n-1\n";
    const ELLIPSE: &str = "0\nELLIPSE\n100\nAcDbEntity\n8\nCurves\n100\nAcDbEllipse\n10\n2\n20\n3\n30\n4\n11\n0\n21\n0\n31\n6\n210\n0\n220\n1\n230\n0\n40\n0.5\n41\n0.3\n42\n1.7\n";
    const SPLINE: &str = "0\nSPLINE\n100\nAcDbEntity\n8\nCurves\n100\nAcDbSpline\n70\n4\n71\n2\n72\n6\n73\n3\n74\n0\n40\n2\n40\n2\n40\n2\n40\n5\n40\n5\n40\n5\n41\n1\n41\n2\n41\n1\n10\n0\n20\n0\n30\n0\n10\n1000\n20\n2000\n30\n1000\n10\n4000\n20\n0\n30\n0\n";
    const UNUSED_BLOCK: &str = "0\nBLOCK\n2\nDETAIL\n70\n0\n10\n0\n20\n0\n30\n0\n0\nCIRCLE\n10\n0\n20\n0\n30\n0\n40\n9\n0\nENDBLK\n";

    #[test]
    fn exact_curves_document_reads_all_four_analytic_kinds_before_legacy() {
        let entities = [ARC, LINE, CIRCLE, ELLIPSE, SPLINE].concat();
        // UTF-8 BOM and Windows line endings occur in ASCII DXF text files.
        let text = "\u{feff}".to_owned()
            + &real_document(MM, UNUSED_BLOCK, &entities).replace('\n', "\r\n");
        let doc = read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()).unwrap();
        assert_eq!(doc.source_insunits, Some(4));
        assert_eq!(doc.resolved_units, crate::model::CadUnits::Millimeters);
        assert_eq!(doc.metres_per_source_unit, 0.001);
        assert_eq!(doc.other_entity_counts, [("LINE".into(), 1)].into());
        assert_eq!(
            doc.curves
                .iter()
                .map(|r| (r.ordinal, r.kind.as_str()))
                .collect::<Vec<_>>(),
            [(1, "ARC"), (3, "CIRCLE"), (4, "ELLIPSE"), (5, "SPLINE")],
        );
        for r in &doc.curves {
            assert_eq!(text.lines().nth(r.line).unwrap(), r.kind);
        }
        let [arc, circle, ellipse, spline] = doc.curves.as_slice() else {
            panic!("expected four curves");
        };
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = &arc.geometry.curve
        else {
            panic!("lost the analytic arc");
        };
        assert_eq!(frame.origin, Vec3::new(-0.002, 0.004, 0.003));
        assert_eq!(frame.normal, Vec3::unit_y());
        assert_eq!(*radius, 0.005);
        assert_eq!(
            *angles,
            ParameterRange {
                min: 350_f64.to_radians(),
                max: 370_f64.to_radians()
            }
        );
        assert_eq!(arc.geometry.domain, *angles);
        let Curve3D::Circle { frame, radius } = &circle.geometry.curve else {
            panic!("lost the analytic circle");
        };
        assert_eq!(frame.origin, Vec3::new(-0.002, 0.003, -0.004));
        assert_eq!(*radius, 0.005);
        assert_eq!(circle.geometry.domain, ParameterRange { min: 0., max: TAU });
        let Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } = &ellipse.geometry.curve
        else {
            panic!("lost the analytic ellipse");
        };
        assert_eq!(frame.origin, Vec3::new(0.002, 0.003, 0.004));
        assert_eq!((*radius_x, *radius_y), (0.006, 0.003));
        assert_eq!(
            ellipse.geometry.domain,
            ParameterRange { min: 0.3, max: 1.7 }
        );
        let Curve3D::NurbsCurve { curve } = &spline.geometry.curve else {
            panic!("lost the exact spline");
        };
        assert_eq!(curve.knots, [2., 2., 2., 5., 5., 5.]);
        assert_eq!(
            curve.control_points[1],
            ControlPoint::new(Vec3::new(1., 2., 1.), 2.)
        );
        assert_eq!(spline.geometry.domain, ParameterRange { min: 2., max: 5. });
    }

    #[test]
    fn exact_curves_document_units_require_evidence_and_convert_only_positions() {
        use crate::model::CadUnits::{Inches, Millimeters, Unitless};
        let entities = [CIRCLE, SPLINE].concat();
        for header in ["", "9\n$INSUNITS\n70\n0\n"] {
            let text = real_document(header, "", &entities);
            let parse = |p| read_exact_dxf_document(&text, p);
            assert_eq!(
                parse(ExactDxfUnitPolicy::default()),
                Err(ExactDxfDocumentError::UnitsRequired)
            );
            assert_eq!(
                parse(ExactDxfUnitPolicy::Explicit(Unitless)),
                Err(ExactDxfDocumentError::UnitsRequired)
            );
            let doc = parse(ExactDxfUnitPolicy::Explicit(Inches)).unwrap();
            assert_eq!(doc.source_insunits, (!header.is_empty()).then_some(0));
            assert_eq!(doc.metres_per_source_unit, 0.0254);
            let Curve3D::Circle { radius, .. } = doc.curves[0].geometry.curve else {
                panic!("expected circle");
            };
            assert_eq!(radius, 5. * 0.0254);
            assert_eq!(
                doc.curves[1].geometry.domain,
                ParameterRange { min: 2., max: 5. }
            );
        }
        let text = real_document(MM, "", &entities);
        assert!(read_exact_dxf_document(&text, ExactDxfUnitPolicy::Explicit(Millimeters)).is_ok());
        assert_eq!(
            read_exact_dxf_document(&text, ExactDxfUnitPolicy::Explicit(Inches)),
            Err(ExactDxfDocumentError::ConflictingUnits {
                declared: 4,
                explicit: 1
            })
        );
        let text = real_document("9\n$INSUNITS\n70\n8\n", "", CIRCLE);
        assert_eq!(
            read_exact_dxf_document(&text, ExactDxfUnitPolicy::Explicit(Inches)),
            Err(ExactDxfDocumentError::UnsupportedInsunits(8))
        );
        let text = real_document("9\n$INSUNITS\n70\n4\n70\n6\n", "", CIRCLE);
        assert_eq!(
            read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()),
            Err(ExactDxfDocumentError::InvalidInsunits(
                ExactCurveError::DuplicateGroup(70)
            ))
        );
    }

    #[test]
    fn exact_curves_document_refuses_recognized_errors_and_unresolved_inserts() {
        let entities = [LINE, CIRCLE, &SPLINE.replace("41\n2\n", "41\n-2\n")].concat();
        let text = real_document(MM, "", &entities);
        assert!(matches!(
            read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()),
            Err(ExactDxfDocumentError::Entity { kind, ordinal: 3, line, source: ExactCurveError::InvalidGroup(41) })
                if kind == "SPLINE" && text.lines().nth(line) == Some("SPLINE")
        ));
        let text = real_document(MM, "", &ARC.replace("40\n5\n", ""));
        assert!(matches!(
            read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()),
            Err(ExactDxfDocumentError::Entity { kind, ordinal: 1, source: ExactCurveError::MissingGroup(40), .. }) if kind == "ARC"
        ));
        for raw in [
            CIRCLE.replace("8\nCurves\n", "8\nCurves\n67\n1\n"),
            CIRCLE.replace("8\nCurves\n", "8\nCurves\n410\nLayout1\n"),
        ] {
            let text = real_document(MM, "", &raw);
            assert!(matches!(
                read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()),
                Err(ExactDxfDocumentError::Entity {
                    ordinal: 1,
                    source: ExactCurveError::Unsupported(
                        "paper-space DXF geometry has no certified model-unit placement"
                    ),
                    ..
                })
            ));
        }
        for kind in ["INSERT", "MINSERT"] {
            let entities = format!(
                "{LINE}0\n{kind}\n2\nDETAIL\n10\n0\n20\n0\n30\n0\n41\n1\n42\n1\n43\n1\n50\n0\n"
            );
            let text = real_document(MM, UNUSED_BLOCK, &entities);
            assert!(matches!(
                read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()),
                Err(ExactDxfDocumentError::UnsupportedInsert { kind: k, ordinal: 2, line }) if k == kind && text.lines().nth(line) == Some(kind)
            ));
        }
    }

    #[test]
    fn exact_curves_document_does_not_use_application_metadata_as_geometry() {
        let legitimate = read_exact_dxf_document(
            &real_document(MM, "", CIRCLE),
            ExactDxfUnitPolicy::default(),
        )
        .unwrap();
        let harmless = CIRCLE.replace(
            "100\nAcDbCircle\n",
            "102\n{APP\n40\n999\n102\n}\n100\nAcDbCircle\n",
        );
        let doc = read_exact_dxf_document(
            &real_document(MM, "", &harmless),
            ExactDxfUnitPolicy::default(),
        )
        .unwrap();
        assert_eq!(doc.curves[0].geometry, legitimate.curves[0].geometry);
        for (text, expected) in [
            (
                CIRCLE.replace("40\n5\n", "102\n{APP\n40\n5\n102\n}\n"),
                ExactCurveError::MissingGroup(40),
            ),
            (
                CIRCLE.replace("40\n5\n", "102\n{APP\n40\n5\n"),
                ExactCurveError::InvalidGroup(102),
            ),
        ] {
            assert!(
                matches!(read_exact_dxf_document(&real_document(MM, "", &text), ExactDxfUnitPolicy::default()),
                Err(ExactDxfDocumentError::Entity { ordinal: 1, source, .. }) if source == expected)
            );
        }
    }

    #[test]
    fn exact_curves_document_checks_text_framing_not_the_tolerant_scanner() {
        let good = real_document(MM, "", CIRCLE);
        assert!(read_exact_dxf_document(&good, ExactDxfUnitPolicy::default()).is_ok());
        for bad in [
            good.replace("40\n5\n", "not a group\n5\n"),
            good.replace("  0\nEOF\n", "  0\nEOF\n10\n"),
            good.replace("  0\nEOF\n", "  0\nEOF\n0\nDATA\n"),
            good.replace("  0\nENDSEC\n  0\nEOF\n", "  0\nEOF\n"),
            good.replace("  2\nENTITIES\n", "  2\nOTHER\n"),
            real_document(MM, "", &format!("0\nPOLYLINE\n0\nVERTEX\n{CIRCLE}")),
        ] {
            assert!(
                matches!(
                    read_exact_dxf_document(&bad, ExactDxfUnitPolicy::default()),
                    Err(ExactDxfDocumentError::Syntax { .. })
                ),
                "{bad:?}"
            );
        }
        let polyline =
            format!("0\nPOLYLINE\n999\nA comment\n0\nVERTEX\n10\n0\n20\n0\n0\nSEQEND\n{CIRCLE}");
        let text = real_document(MM, "", &polyline);
        let doc = read_exact_dxf_document(&text, ExactDxfUnitPolicy::default()).unwrap();
        assert_eq!(doc.other_entity_counts, [("POLYLINE".into(), 1)].into());
        assert_eq!(doc.curves[0].ordinal, 2);
    }
}

#[path = "exact_dxf_profile.rs"]
pub mod exact_dxf_profile;

#[path = "exact_dxf_paths.rs"]
mod paths;
pub use paths::{read_exact_dxf_paths, ExactDxfPath, RawWidePolyline, RawWidePolylineVertex, RawHatchLineEdge};
