//! Exact intersection of horizontal chart lattice with certified planar rings.
use super::{bad, chart, SectionResult, D, R, UNIT};
use crate::brep::v2::{BodyId, Curve3D, FaceId};
use serde::Serialize;
const MAX_ROWS: i64 = 4096;
const MAX_STROKES: usize = 32768;
const MAX_EDGES: usize = 4096;
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HatchEndpoint {
    pub loop_index: usize,
    pub segment_index: usize,
    pub face: FaceId,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HatchSegment {
    pub body: BodyId,
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub source_start: HatchEndpoint,
    pub source_end: HatchEndpoint,
}
fn bounded(x: f64) -> bool {
    x == 0. || (2f64.powi(-100)..=2f64.powi(100)).contains(&x.abs())
}
fn add(a: f64, b: f64) -> R<f64> {
    D::from_f64(a)?.add(D::from_f64(b)?)?.to_f64()
}
fn mul(a: f64, b: f64) -> R<f64> {
    D::from_f64(a)?.mul(D::from_f64(b)?)?.to_f64()
}
fn div(a: f64, b: f64) -> R<f64> {
    if b == 0. || !bounded(a) || !bounded(b) {
        return Err(bad("hatch division range"));
    }
    let q = a / b;
    if mul(q, b)? == a {
        Ok(q)
    } else {
        Err(bad("nonrepresentable hatch intersection"))
    }
}
fn station(k: i64, spacing: f64, phase: f64) -> R<f64> {
    if k.unsigned_abs() > 1_000_000 {
        return Err(bad("hatch lattice index budget"));
    }
    add(phase, mul(k as f64, spacing)?)
}
/// Horizontal chart hatch on open material interiors. Global extreme rows
/// are excluded; interior vertex or coincident rows and curved rings are refused.
pub fn hatch_section(s: &SectionResult, spacing: f64, phase: f64) -> R<Vec<HatchSegment>> {
    if s.affine_conic().is_some()
        || s.loops()
            .iter()
            .flat_map(|r| r.segments())
            .any(|e| matches!(e.curve(), Curve3D::Circle { .. } | Curve3D::Arc { .. }))
    {
        return hatch_with_direction(
            s,
            HatchDirection {
                spacing_m: spacing,
                phase_m: phase,
                direction: [1., 0.],
                cross: false,
            },
        );
    }
    if spacing <= 0. || !bounded(spacing) || !bounded(phase) {
        return Err(bad("invalid finite hatch spacing or phase"));
    }
    let chart = chart(s.plane)?;
    if chart.axis_length_squared() != [1.; 3] {
        return Err(bad("hatch requires exact unit section chart"));
    }
    let mut edges = vec![];
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for (li, l) in s.loops.iter().enumerate() {
        for (si, seg) in l.segments.iter().enumerate() {
            if edges.len() >= MAX_EDGES {
                return Err(bad("hatch edge budget"));
            }
            if seg.domain != UNIT {
                return Err(bad("unsupported section line domain"));
            }
            let Curve3D::Line { start, end } = &seg.curve else {
                return Err(bad("curved hatch clipping unsupported"));
            };
            let a = chart.project_point(*start)?;
            let b = chart.project_point(*end)?;
            if a[2] != 0. || b[2] != 0. || a == b || !a.into_iter().chain(b).all(bounded) {
                return Err(bad("uncertified planar hatch endpoint"));
            }
            ymin = ymin.min(a[1]).min(b[1]);
            ymax = ymax.max(a[1]).max(b[1]);
            edges.push((
                a,
                b,
                HatchEndpoint {
                    loop_index: li,
                    segment_index: si,
                    face: seg.face.clone(),
                },
            ));
        }
    }
    if edges.is_empty() {
        return Ok(vec![]);
    }
    let guess = ((ymin - phase) / spacing).floor();
    if !guess.is_finite() || guess.abs() > 999_998. {
        return Err(bad("hatch index budget"));
    }
    let mut k = guess as i64;
    if station(k, spacing, phase)? > ymin {
        k -= 1;
    } else if station(k + 1, spacing, phase)? <= ymin {
        k += 1;
    }
    if station(k, spacing, phase)? > ymin || station(k + 1, spacing, phase)? <= ymin {
        return Err(bad("unproved first hatch row"));
    }
    k += 1;
    let mut out = vec![];
    let mut prior = ymin;
    for _ in 0..MAX_ROWS {
        let y = station(k, spacing, phase)?;
        if y <= prior {
            return Err(bad("hatch station order"));
        }
        if y >= ymax {
            return Ok(out);
        }
        let mut hits = vec![];
        for (a, b, owner) in &edges {
            if y == a[1] || y == b[1] {
                return Err(bad("hatch row meets section vertex"));
            }
            if y > a[1].min(b[1]) && y < a[1].max(b[1]) {
                let dx = add(b[0], -a[0])?;
                let dy = add(b[1], -a[1])?;
                let off = add(y, -a[1])?;
                let x = add(a[0], div(mul(dx, off)?, dy)?)?;
                hits.push((x, owner.clone()));
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        if hits.len() % 2 != 0 || hits.windows(2).any(|w| w[0].0 >= w[1].0) {
            return Err(bad("ambiguous hatch crossings"));
        }
        for pair in hits.chunks_exact(2) {
            if out.len() >= MAX_STROKES {
                return Err(bad("hatch stroke budget"));
            }
            out.push(HatchSegment {
                body: s.body.clone(),
                start: [pair[0].0, y],
                end: [pair[1].0, y],
                source_start: pair[0].1.clone(),
                source_end: pair[1].1.clone(),
            });
        }
        prior = y;
        k += 1;
    }
    Err(bad("hatch row budget"))
}
/// Cardinal hatch angles in the original chart; the physical spacing is unchanged.
/// Non-cardinal directions are intentionally unsupported, never rounded to an axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HatchSpec {
    pub spacing_m: f64,
    pub phase_m: f64,
    pub angle_deg: i32,
    pub cross: bool,
}
pub fn hatch_with_spec(s: &SectionResult, spec: HatchSpec) -> R<Vec<HatchSegment>> {
    let a = spec.angle_deg.rem_euclid(180);
    if a != 0 && a != 90 {
        return Err(bad("non-cardinal hatch angle is not certified"));
    }
    let single = |angle: i32| -> R<Vec<HatchSegment>> {
        if angle == 0 {
            return hatch_section(s, spec.spacing_m, spec.phase_m);
        }
        let mut r = s.clone();
        let p = r.plane;
        r.plane.x_axis = p.y_axis;
        r.plane.y_axis = -p.x_axis;
        let mut strokes = hatch_section(&r, spec.spacing_m, spec.phase_m)?;
        for h in &mut strokes {
            h.start = [-h.start[1], h.start[0]];
            h.end = [-h.end[1], h.end[0]];
        }
        Ok(strokes)
    };
    let mut out = single(a)?;
    if spec.cross {
        out.extend(single((a + 90) % 180)?);
    }
    if out.len() > MAX_STROKES {
        return Err(bad("combined hatch stroke budget"));
    }
    Ok(out)
}

/// Exact direction vector in the physical paper metric; no trigonometric
/// rounding of a degree angle. Both pitch and phase are metres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HatchDirection {
    pub spacing_m: f64,
    pub phase_m: f64,
    pub direction: [f64; 2],
    pub cross: bool,
}
pub fn hatch_with_direction(s: &SectionResult, spec: HatchDirection) -> R<Vec<HatchSegment>> {
    super::directional_hatch::run(s, spec)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HatchQuery {
    Cardinal(HatchSpec),
    Direction(HatchDirection),
}
pub fn hatch_query(s: &SectionResult, q: HatchQuery) -> R<Vec<HatchSegment>> {
    match q {
        HatchQuery::Cardinal(h) => hatch_with_spec(s, h),
        HatchQuery::Direction(h) => hatch_with_direction(s, h),
    }
}
