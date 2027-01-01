//! Read-only architectural candidate extraction over a complete source-page
//! traversal. Indices in candidates reference the arrays below; page offsets
//! refer to the *unfiltered* geometry and locator traversals, never a guessed
//! physical sheet number. No candidate constitutes construction approval.
use crate::{
    dxf_architectural_evidence::{
        ArchitecturalEvidenceError, ArchitecturalLabel, ArchitecturalLine,
    },
    dxf_axis_chain_evidence::{
        axis_chain_evidence, AxisChainEvidence, AxisChainOptions, AxisCircle, AxisDimension,
    },
    dxf_parallel_window_evidence::{
        parallel_window_evidence, ParallelWindowCandidate, ParallelWindowEvidenceOptions,
    },
    dxf_stair_evidence::{stair_evidence, StairFlightEvidence},
    exact_dxf_profile::{
        label_locator::{DxfLabelLocator, DxfLabelLocatorPage},
        ExactDxfProfileReport, SourceDisposition,
    },
};
use serde::Serialize;
use tomo_nurbs::brep::v2::Curve3D;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct GeometryPageRef {
    pub record_page: usize,
    pub curve_page: usize,
    pub record_index: usize,
    pub curve_index: usize,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct LocatorPageRef {
    pub locator_page: usize,
    pub locator_index: usize,
}

#[derive(Debug, Serialize)]
pub struct CircleWitness<'a> {
    pub center_m: [f64; 3],
    pub radius_m: f64,
    pub source: &'a SourceDisposition,
    pub segment: usize,
    pub page: GeometryPageRef,
}

#[derive(Debug, Serialize)]
pub struct DimensionWitness<'a> {
    pub extension_points_m: [[f64; 3]; 2],
    pub baseline_direction: [f64; 3],
    pub nominal_m: Option<f64>,
    pub source: &'a DxfLabelLocator,
    pub page: LocatorPageRef,
}

#[derive(Debug, Serialize)]
pub struct BuildingEvidenceReport<'a> {
    pub schema: &'static str,
    pub measurement_verified: bool,
    pub construction_approved: bool,
    pub geometry_complete: bool,
    pub omitted_or_unexpanded_label_branches: usize,
    pub source_record_count: usize,
    pub source_curve_count: usize,
    pub source_locator_count: usize,
    pub metres_per_source_unit: f64,
    pub tolerance_m: f64,
    pub page_size: usize,
    pub lines: Vec<ArchitecturalLine>,
    pub line_pages: Vec<GeometryPageRef>,
    pub labels: Vec<ArchitecturalLabel>,
    pub label_pages: Vec<LocatorPageRef>,
    pub circles: Vec<CircleWitness<'a>>,
    pub dimensions: Vec<DimensionWitness<'a>>,
    pub windows: Vec<ParallelWindowCandidate>,
    pub stairs: Vec<StairFlightEvidence>,
    pub axis_grid: AxisChainEvidence,
}

// Bare decimal text is in declared source length units. Explicit units override
// that convention. Placeholders, tolerances and compound text stay unresolved.
fn nominal_length(text: &str, scale: f64) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    let (number, factor) = [
        ("mm", 0.001),
        ("cm", 0.01),
        ("ft", 0.3048),
        ("in", 0.0254),
        ("m", 1.0),
    ]
    .iter()
    .find_map(|(suffix, factor)| text.strip_suffix(suffix).map(|n| (n.trim(), *factor)))
    .unwrap_or((text.as_str(), scale));
    if !number.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let value = number.parse::<f64>().ok()? * factor;
    (value.is_finite() && value > 0.0).then_some(value)
}

pub fn building_evidence<'a>(
    profile: &'a ExactDxfProfileReport,
    locators: &'a DxfLabelLocatorPage,
    tolerance_m: f64,
    page_size: usize,
) -> Result<BuildingEvidenceReport<'a>, ArchitecturalEvidenceError> {
    if !tolerance_m.is_finite() || tolerance_m <= 0.0 || !(1..=256).contains(&page_size) {
        return Err(ArchitecturalEvidenceError::Options);
    }
    let scale = profile.metres_per_source_unit;
    if Some(scale) != locators.metres_per_source_unit || !scale.is_finite() || scale <= 0.0 {
        return Err(ArchitecturalEvidenceError::Units);
    }
    // Only complete locator traversals are allowed: an empty or partial
    // page is not evidence of absent labels.
    if locators.page_offset != 0
        || locators.rows.len() != locators.eligible
        || locators.next_offset.is_some()
    {
        return Err(ArchitecturalEvidenceError::Options);
    }
    let mut lines = Vec::new();
    let mut line_pages = Vec::new();
    let mut circles = Vec::new();
    let mut circle_inputs = Vec::new();
    for (curve_index, c) in profile.curves.iter().enumerate() {
        // Source ordinals are one based. The source report is ordered by
        // traversal, including omitted and expanded records.
        let Some(record_index) = c.source_record.checked_sub(1) else {
            continue;
        };
        let Some(source) = profile
            .source_records
            .get(record_index)
            .filter(|s| s.ordinal == c.source_record)
        else {
            continue;
        };
        let page = GeometryPageRef {
            record_page: record_index / page_size,
            curve_page: curve_index / page_size,
            record_index,
            curve_index,
        };
        match &c.curve {
            Curve3D::Line { start, end } => {
                lines.push(ArchitecturalLine {
                    ordinal: source.ordinal,
                    source_line: source.line,
                    handle: source.handle.clone(),
                    source_kind: source.kind.clone(),
                    occurrence_path: source.occurrence_path.clone(),
                    array_cells: source.array_cells.clone(),
                    segment: c.segment,
                    endpoints_m: [[start.x, start.y, start.z], [end.x, end.y, end.z]],
                });
                line_pages.push(page);
            }
            Curve3D::Circle { frame, radius } if frame.normal.z.abs() > 1.0 - 1e-8 => {
                let center_m = [frame.origin.x, frame.origin.y, frame.origin.z];
                circle_inputs.push(AxisCircle {
                    center_m,
                    radius_m: *radius,
                });
                circles.push(CircleWitness {
                    center_m,
                    radius_m: *radius,
                    source,
                    segment: c.segment,
                    page,
                });
            }
            _ => {}
        }
    }
    let mut labels = Vec::new();
    let mut label_pages = Vec::new();
    let mut dimensions = Vec::new();
    let mut dimension_inputs = Vec::new();
    for (locator_index, row) in locators.rows.iter().enumerate() {
        let page = LocatorPageRef {
            locator_page: locator_index / page_size,
            locator_index,
        };
        if let Some(d) = &row.dimension_evidence {
            if let (Some(a), Some(b), Some(baseline_direction)) = (
                d.world_extension_point_13,
                d.world_extension_point_14,
                d.world_dimension_line_direction,
            ) {
                let extension_points_m = [a.map(|v| v * scale), b.map(|v| v * scale)];
                if extension_points_m.iter().flatten().all(|v| v.is_finite()) {
                    let nominal_m = row
                        .display_text
                        .as_deref()
                        .and_then(|text| nominal_length(text, scale));
                    dimension_inputs.push(AxisDimension {
                        extension_points_m,
                        baseline_direction,
                        nominal_m,
                    });
                    dimensions.push(DimensionWitness {
                        extension_points_m,
                        baseline_direction,
                        nominal_m,
                        source: row,
                        page,
                    });
                }
            }
        } else if let (Some(anchor_m), Some(raw)) = (row.nominal_world_anchor_metres, &row.raw_text)
        {
            labels.push(ArchitecturalLabel {
                source: row.source.clone(),
                occurrence_path: row.occurrence_path.clone(),
                raw_text: raw.clone(),
                display_text: row.display_text.clone().unwrap_or_else(|| raw.clone()),
                text_encoding:row.text_encoding.clone(),
                anchor_m,
            });
            label_pages.push(page);
        }
    }
    let mut window_options = ParallelWindowEvidenceOptions::default();
    window_options.tolerance_m = tolerance_m;
    let windows = parallel_window_evidence(&lines, &labels, window_options)?;
    let stairs = stair_evidence(&lines, &labels, tolerance_m);
    let mut axis_options = AxisChainOptions::default();
    axis_options.tolerance_m = tolerance_m;
    let axis_grid = axis_chain_evidence(
        &lines,
        &labels,
        &circle_inputs,
        &dimension_inputs,
        axis_options,
    )?;
    Ok(BuildingEvidenceReport {
        schema: "tomo.dxf-building-evidence/1",
        measurement_verified: false,
        construction_approved: false,
        geometry_complete: profile.complete,
        omitted_or_unexpanded_label_branches: locators.omitted_or_unexpanded_branches,
        source_record_count: profile.source_records.len(),
        source_curve_count: profile.curves.len(),
        source_locator_count: locators.rows.len(),
        metres_per_source_unit: scale,
        tolerance_m,
        page_size,
        lines,
        line_pages,
        labels,
        label_pages,
        circles,
        dimensions,
        windows,
        stairs,
        axis_grid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declared_and_explicit_dimension_units() {
        assert_eq!(nominal_length("5000", 0.001), Some(5.0));
        assert_eq!(nominal_length("5m", 0.001), Some(5.0));
        assert_eq!(nominal_length("500 cm", 1.0), Some(5.0));
        assert!(nominal_length("12 in", 1.0).is_some_and(|v| (v - 0.3048).abs() < 1e-12));
        assert_eq!(nominal_length("<>", 0.001), None);
        assert_eq!(nominal_length("5±1", 0.001), None);
    }
}
