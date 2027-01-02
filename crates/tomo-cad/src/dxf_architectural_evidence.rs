//! Read-only finite line and authored text evidence, not measured BIM facts.
use crate::exact_dxf_profile::{
    label_locator::{DxfLabelLocatorPage, LabelSourceKey},
    ExactDxfProfileReport,DxfTextEncodingEvidence,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_nurbs::brep::v2::Curve3D;

const MAX_LINES: usize = 2048;
const MAX_LABELS: usize = 4096;
const MAX_CROSSINGS: usize = 50_000;
const MAX_CELLS: usize = 25_000;
type Point = [f64; 3];

#[derive(Debug, Clone, Copy)]
pub struct ArchitecturalEvidenceOptions {
    pub window_m: Option<[f64; 4]>,
    pub tolerance_m: f64,
    pub label_proximity_m: f64,
    pub angular_tolerance: f64,
}
impl Default for ArchitecturalEvidenceOptions {
    fn default() -> Self {
        Self {
            window_m: None,
            tolerance_m: 1e-6,
            label_proximity_m: 0.35,
            angular_tolerance: 1e-6,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ArchitecturalLine {
    pub ordinal: usize,
    pub source_line: usize,
    pub handle: Option<String>,
    pub source_kind: String,
    pub occurrence_path: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub array_cells: Vec<crate::exact_dxf_profile::ArraySourceCell>,
    pub segment: usize,
    pub endpoints_m: [Point; 2],
}
#[derive(Debug, Clone, Serialize)]
pub struct ArchitecturalLabel {
    pub source: LabelSourceKey,
    pub occurrence_path: Vec<LabelSourceKey>,
    pub raw_text: String,
    pub display_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_encoding:Option<DxfTextEncodingEvidence>,
    pub anchor_m: Point,
}
impl ArchitecturalLabel {
    pub(crate) fn semantic_text_certified(&self)->bool {
        !self.text_encoding.as_ref().is_some_and(|e|e.uncertified)
    }
}
#[derive(Debug, Serialize)]
pub struct AxisCandidate {
    pub line: usize,
    pub endpoint_labels: [Vec<(usize, f64)>; 2],
}
#[derive(Debug, Serialize)]
pub struct GridCrossing {
    pub lines: [usize; 2],
    pub position_m: Point,
    /// Each line has at least one endpoint label distinct from the other line’s.
    /// A shared nearby annotation alone (e.g. an elevation marker) is insufficient.
    pub labeled_axis_candidate: bool,
}
#[derive(Debug, Serialize)]
pub struct ElevationCandidate {
    pub label: usize,
    pub nominal_text_value: f64,
    pub nearby_endpoints: Vec<(usize, usize, f64)>,
}
#[derive(Debug, Serialize)]
pub struct TableCellCandidate {
    pub boundary_lines: [usize; 4],
    pub corners_m: [Point; 4],
    pub labels: Vec<usize>,
}
#[derive(Debug, Serialize)]
pub struct ArchitecturalEvidenceReport {
    pub schema: &'static str,
    pub measurement_verified: bool,
    pub complete: bool,
    pub window_m: Option<[f64; 4]>,
    pub tolerance_m: f64,
    pub label_proximity_m: f64,
    pub angular_tolerance: f64,
    pub scoped_line_count: usize,
    pub scoped_label_count: usize,
    pub omitted_line_count: usize,
    pub omitted_label_count: usize,
    pub omitted_source_records: usize,
    pub omitted_or_unexpanded_branches: usize,
    pub crossing_limit_reached: bool,
    pub cell_limit_reached: bool,
    pub lines: Vec<ArchitecturalLine>,
    pub labels: Vec<ArchitecturalLabel>,
    pub axis_candidates: Vec<AxisCandidate>,
    pub grid_crossings: Vec<GridCrossing>,
    pub elevation_candidates: Vec<ElevationCandidate>,
    pub table_cells: Vec<TableCellCandidate>,
}
#[derive(Debug, thiserror::Error)]
pub enum ArchitecturalEvidenceError {
    #[error("evidence needs finite ordered XY metre bounds and positive tolerances")]
    Options,
    #[error("geometry and text must use the same admitted source length unit")]
    Units,
}
fn vec(a: Point, b: Point) -> Point {
    [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
}
fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dist(a: Point, b: Point) -> f64 {
    let d = vec(a, b);
    d[0].hypot(d[1]).hypot(d[2])
}
fn project(a: Point, d: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + d[i] * t)
}
fn inside(p: Point, w: Option<[f64; 4]>) -> bool {
    w.is_none_or(|w| p[0] >= w[0] && p[0] <= w[2] && p[1] >= w[1] && p[1] <= w[3])
}
fn touches([a, b]: [Point; 2], w: Option<[f64; 4]>) -> bool {
    w.is_none_or(|w| {
        a[0].min(b[0]) <= w[2]
            && a[0].max(b[0]) >= w[0]
            && a[1].min(b[1]) <= w[3]
            && a[1].max(b[1]) >= w[1]
    })
}
fn intersect(
    [a, b]: [Point; 2],
    [c, d]: [Point; 2],
    o: ArchitecturalEvidenceOptions,
) -> Option<(Point, f64, f64)> {
    let (u, v) = (vec(a, b), vec(c, d));
    let (ul, vl) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
    if ul <= o.tolerance_m
        || vl <= o.tolerance_m
        || ((u[0] / ul) * (v[0] / vl) + (u[1] / ul) * (v[1] / vl)).abs() > o.angular_tolerance
    {
        return None;
    }
    let delta = vec(a, c);
    let det = cross(u, v);
    let (s, t) = (cross(delta, v) / det, cross(delta, u) / det);
    if !s.is_finite()
        || !t.is_finite()
        || s < -o.tolerance_m / ul
        || s > 1. + o.tolerance_m / ul
        || t < -o.tolerance_m / vl
        || t > 1. + o.tolerance_m / vl
    {
        return None;
    }
    let p = project(a, u, s);
    let q = project(c, v, t);
    (dist(p, q) <= o.tolerance_m && inside(p, o.window_m)).then_some((p, s, t))
}
fn nominal(s: &str) -> Option<f64> {
    let s = s.trim();
    let suffix = s
        .strip_prefix('±')
        .or_else(|| s.strip_prefix('+'))
        .or_else(|| s.strip_prefix('-'))
        .or_else(|| s.strip_prefix('−'))?;
    if suffix.is_empty() || !suffix.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let n = suffix.parse::<f64>().ok()?;
    (n.is_finite() && (!s.starts_with('±') || n == 0.)).then_some(
        if s.starts_with('-') || s.starts_with('−') {
            -n
        } else {
            n
        },
    )
}
fn point_in_cell(p: Point, c: [Point; 4], t: f64) -> bool {
    if (p[2] - c[0][2]).abs() > t {
        return false;
    }
    let q: [f64; 4] = std::array::from_fn(|i| {
        let d = vec(c[i], c[(i + 1) % 4]);
        cross(d, vec(c[i], p)) / d[0].hypot(d[1])
    });
    q.iter().all(|v| *v > t) || q.iter().all(|v| *v < -t)
}
pub fn architectural_evidence(
    profile: &ExactDxfProfileReport,
    locators: &DxfLabelLocatorPage,
    o: ArchitecturalEvidenceOptions,
) -> Result<ArchitecturalEvidenceReport, ArchitecturalEvidenceError> {
    if !o.tolerance_m.is_finite()
        || o.tolerance_m <= 0.
        || !o.label_proximity_m.is_finite()
        || o.label_proximity_m <= 0.
        || !(0. ..0.1).contains(&o.angular_tolerance)
        || o.window_m
            .is_some_and(|w| !w.iter().all(|x| x.is_finite()) || w[0] > w[2] || w[1] > w[3])
    {
        return Err(ArchitecturalEvidenceError::Options);
    }
    if Some(profile.metres_per_source_unit) != locators.metres_per_source_unit {
        return Err(ArchitecturalEvidenceError::Units);
    }
    let by_ordinal: BTreeMap<_, _> = profile
        .source_records
        .iter()
        .map(|r| (r.ordinal, r))
        .collect();
    let mut lines = Vec::new();
    let mut scoped_line_count = 0;
    for c in &profile.curves {
        let Curve3D::Line { start, end } = c.curve else {
            continue;
        };
        let endpoints = [[start.x, start.y, start.z], [end.x, end.y, end.z]];
        if !touches(endpoints, o.window_m) {
            continue;
        }
        let Some(s) = by_ordinal.get(&c.source_record) else {
            continue;
        };
        scoped_line_count += 1;
        if lines.len() < MAX_LINES {
            lines.push(ArchitecturalLine {
                ordinal: s.ordinal,
                source_line: s.line,
                handle: s.handle.clone(),
                source_kind: s.kind.clone(),
                occurrence_path: s.occurrence_path.clone(),
                array_cells: s.array_cells.clone(),
                segment: c.segment,
                endpoints_m: endpoints,
            });
        }
    }
    let mut labels = Vec::new();
    let mut scoped_label_count = 0;
    for row in &locators.rows {
        let (Some(p), Some(raw)) = (row.nominal_world_anchor_metres, &row.raw_text) else {
            continue;
        };
        if !inside(p, o.window_m) {
            continue;
        }
        scoped_label_count += 1;
        if labels.len() < MAX_LABELS {
            labels.push(ArchitecturalLabel {
                source: row.source.clone(),
                occurrence_path: row.occurrence_path.clone(),
                raw_text: raw.clone(),
                display_text: row.display_text.clone().unwrap_or_else(|| raw.clone()),
                text_encoding:row.text_encoding.clone(),
                anchor_m: p,
            });
        }
    }
    let mut axis_candidates = Vec::new();
    let mut label_ids = vec![BTreeSet::<usize>::new(); lines.len()];
    for (line, s) in lines.iter().enumerate() {
        let endpoint_labels = s.endpoints_m.map(|p| {
            labels
                .iter()
                .enumerate()
                .filter_map(|(i, l)| {
                    let d = dist(p, l.anchor_m);
                    (l.semantic_text_certified() && d <= o.label_proximity_m).then_some((i, d))
                })
                .collect::<Vec<_>>()
        });
        label_ids[line].extend(endpoint_labels.iter().flatten().map(|(i, _)| *i));
        if !label_ids[line].is_empty() {
            axis_candidates.push(AxisCandidate {
                line,
                endpoint_labels,
            });
        }
    }
    let mut grid_crossings = Vec::new();
    let mut ordered = vec![Vec::<(f64, usize, usize)>::new(); lines.len()];
    let mut crossing_limit_reached = false;
    'outer: for j in 0..lines.len() {
        for i in 0..j {
            if let Some((p, u, v)) = intersect(lines[i].endpoints_m, lines[j].endpoints_m, o) {
                if grid_crossings.len() == MAX_CROSSINGS {
                    crossing_limit_reached = true;
                    break 'outer;
                }
                let k = grid_crossings.len();
                grid_crossings.push(GridCrossing {
                    lines: [i, j],
                    position_m: p,
                    labeled_axis_candidate: label_ids[i]
                        .iter()
                        .any(|a| label_ids[j].iter().any(|b| a != b)),
                });
                ordered[i].push((u, k, j));
                ordered[j].push((v, k, i));
            }
        }
    }
    let mut connections = vec![Vec::<(usize, usize)>::new(); grid_crossings.len()];
    let mut ambiguous = BTreeSet::new();
    for (i, entries) in ordered.iter_mut().enumerate() {
        entries.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for p in entries.windows(2) {
            let (a, b) = (p[0].1, p[1].1);
            if dist(grid_crossings[a].position_m, grid_crossings[b].position_m) <= o.tolerance_m {
                ambiguous.extend([a, b]);
                continue;
            }
            connections[a].push((b, i));
            connections[b].push((a, i));
        }
    }
    let mut table_cells = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cell_limit_reached = false;
    'cells: for a in 0..connections.len() {
        for &(b, ab) in &connections[a] {
            for &(c, bc) in &connections[b] {
                if bc == ab || c == a {
                    continue;
                }
                for &(d, cd) in &connections[c] {
                    if cd == bc || d == b || d == a {
                        continue;
                    }
                    let Some(&(_, da)) = connections[d]
                        .iter()
                        .find(|&&(q, l)| q == a && l != ab && l != cd && l != bc)
                    else {
                        continue;
                    };
                    if [a, b, c, d].iter().any(|q| ambiguous.contains(q)) {
                        continue;
                    }
                    let mut key = [a, b, c, d];
                    key.sort_unstable();
                    if !seen.insert(key) {
                        continue;
                    }
                    let corners = [a, b, c, d].map(|k| grid_crossings[k].position_m);
                    if corners
                        .iter()
                        .any(|p| (p[2] - corners[0][2]).abs() > o.tolerance_m)
                    {
                        continue;
                    }
                    if table_cells.len() == MAX_CELLS {
                        cell_limit_reached = true;
                        break 'cells;
                    }
                    let labels = labels
                        .iter()
                        .enumerate()
                        .filter_map(|(i, l)| {
                            point_in_cell(l.anchor_m, corners, o.tolerance_m).then_some(i)
                        })
                        .collect();
                    table_cells.push(TableCellCandidate {
                        boundary_lines: [ab, bc, cd, da],
                        corners_m: corners,
                        labels,
                    });
                }
            }
        }
    }
    let elevation_candidates = labels
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let nominal_text_value = nominal(&l.display_text)?;
            let nearby_endpoints = lines
                .iter()
                .enumerate()
                .flat_map(|(j, s)| {
                    s.endpoints_m.iter().enumerate().filter_map(move |(k, &p)| {
                        let d = dist(p, l.anchor_m);
                        (d <= o.label_proximity_m).then_some((j, k, d))
                    })
                })
                .collect::<Vec<_>>();
            (!nearby_endpoints.is_empty()).then_some(ElevationCandidate {
                label: i,
                nominal_text_value,
                nearby_endpoints,
            })
        })
        .collect();
    let (omitted_line_count, omitted_label_count) = (
        scoped_line_count - lines.len(),
        scoped_label_count - labels.len(),
    );
    let omitted_source_records = profile
        .source_records
        .iter()
        .filter(|r| r.disposition == "omitted")
        .count();
    Ok(ArchitecturalEvidenceReport {
        schema: "tomo.dxf-architectural-evidence/1",
        measurement_verified: false,
        complete: omitted_line_count == 0
            && omitted_label_count == 0
            && !crossing_limit_reached
            && !cell_limit_reached
            && locators.next_offset.is_none()
            && locators.page_offset == 0
            && locators.omitted_or_unexpanded_branches == 0
            && !profile
                .source_records
                .iter()
                .any(|r| r.kind == "LINE" && r.disposition == "omitted"),
        window_m: o.window_m,
        tolerance_m: o.tolerance_m,
        label_proximity_m: o.label_proximity_m,
        angular_tolerance: o.angular_tolerance,
        scoped_line_count,
        scoped_label_count,
        omitted_line_count,
        omitted_label_count,
        omitted_source_records,
        omitted_or_unexpanded_branches: locators.omitted_or_unexpanded_branches,
        crossing_limit_reached,
        cell_limit_reached,
        lines,
        labels,
        axis_candidates,
        grid_crossings,
        elevation_candidates,
        table_cells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        exact_curves::ExactDxfUnitPolicy,
        exact_dxf_profile::{
            inspect_exact_dxf_geometry, label_locator::collect_all_dxf_label_locators,
        },
    };
    const SOURCE: &[u8] =
        include_bytes!("../../tomo-cli/tests/fixtures/dxf-architecture/architecture-utf8.dxf");

    fn evidence(o: ArchitecturalEvidenceOptions) -> ArchitecturalEvidenceReport {
        let policy = ExactDxfUnitPolicy::RequireInsunits;
        architectural_evidence(
            &inspect_exact_dxf_geometry(SOURCE, policy).unwrap(),
            &collect_all_dxf_label_locators(SOURCE, policy).unwrap(),
            o,
        )
        .unwrap()
    }
    #[test]
    fn actual_finite_rotated_grid_and_two_authored_tables() {
        let r = evidence(Default::default());
        assert_eq!((r.lines.len(), r.labels.len()), (34, 33));
        assert_eq!(
            r.grid_crossings
                .iter()
                .filter(|x| x.labeled_axis_candidate)
                .count(),
            12
        );
        // The three source elevation markers intersect finite lines too, but
        // one shared signed annotation is not evidence of two independent axes.
        for (a, b) in [("60", "61"), ("64", "65"), ("68", "69")] {
            let crossing = r
                .grid_crossings
                .iter()
                .find(|x| x.lines.map(|i| r.lines[i].handle.as_deref().unwrap()) == [a, b])
                .unwrap();
            assert!(!crossing.labeled_axis_candidate);
        }
        assert!(r.table_cells.iter().filter(|c| c.labels.len() == 1).count() >= 18);
        assert!(r
            .elevation_candidates
            .iter()
            .any(|e| e.nominal_text_value == 3.25));
        assert!(r
            .elevation_candidates
            .iter()
            .any(|e| e.nominal_text_value == -0.125));
        assert!(!r.measurement_verified);
        assert!(r
            .lines
            .iter()
            .all(|l| l.handle.is_some() && l.source_line > 0));
    }
    #[test]
    fn actual_world_window_filters_associations_without_moving_source() {
        let r = evidence(ArchitecturalEvidenceOptions {
            window_m: Some([115., -36., 126., -26.]),
            ..Default::default()
        });
        assert_eq!(r.lines.len(), 7);
        assert_eq!(r.grid_crossings.len(), 12);
        assert!(r.elevation_candidates.is_empty());
        assert!(r.grid_crossings.iter().all(|g| g.position_m[0] >= 115.));
    }
}
