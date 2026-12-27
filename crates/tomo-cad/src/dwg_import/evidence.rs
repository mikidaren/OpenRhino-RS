//! Source-identity evidence for decoded model-space/block presentation.
//! The anonymous DIMENSION block is graphical annotation, not a decoded
//! dimension definition or a verified real-world measurement.
use super::{
    mul_affine, parse_dwg_internal, transform_pt, DwgSourceCurve, DwgSourceCurveRow,
    IDENTITY_AFFINE,
};
use crate::model::{CadDocument, CadEntity, CadError, CadUnits};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

type Affine = [[f64; 4]; 3];
type Bounds = [f64; 4];

#[derive(Debug, Clone, Copy)]
pub(super) struct DimensionLink {
    pub(super) kind: u16,
    pub(super) dimstyle: u64,
    pub(super) anonymous_block: u64,
}

#[derive(Clone, Serialize)]
pub(super) struct DynamicClassEvidence {
    pub(super) object_type_code: u16,
    pub(super) dxf_class_name: Option<String>,
    pub(super) is_graphical_entity: Option<bool>,
    /// A mapped decoder is not a completeness or measurement claim.
    pub(super) decoder_dispatch_available: bool,
    pub(super) indexed_source_records: usize,
    pub(super) decoded_graphical_source_handles: usize,
}

#[derive(Clone, Serialize)]
pub(super) struct ElevationSource {
    pub(super) label: String,
    pub(super) suffix: Option<String>,
}

/// Actual decoded label without an admitted source coordinate. This is
/// deliberately not an EvidenceRow or a region/occurrence claim.
#[derive(Clone, Serialize)]
pub(super) struct UnlocatedElevation {
    pub(super) source_handle_hex: String,
    pub(super) source_entity_type_code: u16,
    pub(super) source_dxf_class_name: &'static str,
    pub(super) source_layer_handle_hex: String,
    pub(super) source_layer: Option<String>,
    pub(super) source_owner_handle_hex: Option<String>,
    pub(super) source_entity_mode_code: u8,
    pub(super) elevation_source: ElevationSource,
    pub(super) source_world_anchor: Option<[f64; 3]>,
    pub(super) anchor_status: &'static str,
}

#[derive(Serialize)]
pub(super) struct UnlocatedElevationPage {
    pub(super) eligible_source_rows: usize,
    pub(super) returned: usize,
    pub(super) next_offset: Option<usize>,
    pub(super) rows: Vec<UnlocatedElevation>,
}

#[derive(Default)]
pub(super) struct SourceGraph {
    pub(super) header_insunits_code: Option<u16>,
    pub(super) indexed_object_records: usize,
    pub(super) unreadable_object_headers: usize,
    pub(super) decoded_class_table_entries: usize,
    pub(super) object_types: HashMap<u64, u16>,
    pub(super) dynamic_classes: BTreeMap<u16, DynamicClassEvidence>,
    pub(super) elevations: HashMap<u64, ElevationSource>,
    pub(super) unlocated_elevations: BTreeMap<u64, UnlocatedElevation>,
    pub(super) dimensions: HashMap<u64, DimensionLink>,
    pub(super) block_handles: HashMap<String, u64>,
    pub(super) members: HashMap<u64, Vec<u64>>,
    pub(super) member_curves: HashMap<u64, DwgSourceCurve>,
}

#[derive(Clone, Serialize)]
pub(super) struct InsertFactor {
    pub(super) insert_handle_hex: String,
    pub(super) block_handle_hex: String,
    pub(super) source_layer: String,
    pub(super) block_name: String,
    pub(super) local_to_parent: Affine,
    pub(super) dimension: Option<DimensionEvidence>,
}

#[derive(Clone, Serialize)]
pub(super) struct DimensionEvidence {
    pub(super) source_entity_type_code: u16,
    pub(super) subtype: &'static str,
    pub(super) dimension_style_handle_hex: String,
    pub(super) anonymous_block_handle_hex: String,
    pub(super) actual_measurement_decoded: bool,
}

impl From<DimensionLink> for DimensionEvidence {
    fn from(d: DimensionLink) -> Self {
        Self {
            source_entity_type_code: d.kind,
            subtype: match d.kind {
                20 => "ordinate",
                21 => "linear",
                22 => "aligned",
                23 => "angular_three_point",
                24 => "angular_two_line",
                25 => "radius",
                26 => "diameter",
                _ => "unknown",
            },
            dimension_style_handle_hex: format!("{:x}", d.dimstyle),
            anonymous_block_handle_hex: format!("{:x}", d.anonymous_block),
            actual_measurement_decoded: false,
        }
    }
}

#[derive(Serialize)]
pub(super) struct Annotation {
    pub(super) decoded_display_text: String,
    /// Native decoded TCH_ELEVATION label and suffix, not a certified metric elevation.
    pub(super) elevation_source: Option<ElevationSource>,
    pub(super) source_local_anchor: [f64; 3],
    pub(super) source_world_anchor: [f64; 3],
    pub(super) source_local_height: f64,
    pub(super) source_local_rotation_deg: f64,
}

#[derive(Serialize)]
pub(super) struct EvidenceRow {
    pub(super) root_handle_hex: String,
    pub(super) member_handle_hex: String,
    pub(super) source_entity_type_code: Option<u16>,
    pub(super) source_dxf_class_name: Option<String>,
    /// Root-to-leaf original decoded INSERT handles, then member handle.
    pub(super) source_handle_path_hex: Vec<String>,
    pub(super) source_layer: String,
    pub(super) effective_layer: String,
    /// Root-to-leaf factors; apply in order by matrix product to leaf column vectors.
    pub(super) insert_factors: Vec<InsertFactor>,
    pub(super) source_local_curve: Option<DwgSourceCurve>,
    pub(super) decoded_annotation: Option<Annotation>,
    pub(super) bounds_xy: Bounds,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DwgEvidenceKind {
    All,
    Curves,
    Annotations,
    Elevations,
    UnlocatedElevations,
    Dimension,
}

#[derive(Serialize)]
pub struct DwgEvidencePage {
    pub(super) schema: &'static str,
    pub(super) source_units: CadUnits,
    pub(super) indexed_object_records: usize,
    pub(super) unreadable_object_headers: usize,
    pub(super) decoded_class_table_entries: usize,
    pub(super) header_insunits_code: Option<u16>,
    pub(super) indexed_builtin_dimension_records: usize,
    pub(super) decoded_builtin_dimension_graph_links: usize,
    pub(super) dynamic_classes: Vec<DynamicClassEvidence>,
    pub(super) unlocated_elevation_label_count: usize,
    pub(super) unlocated_elevation_page: Option<UnlocatedElevationPage>,
    /// Display configuration only, not source scale or a per-entity dimension measurement.
    pub(super) header_dimlfac: Option<f64>,
    pub(super) header_dimpost: Option<String>,
    pub(super) native_dimension_measurements_decoded: bool,
    pub(super) region_xy: Option<Bounds>,
    pub(super) selected_root_handle_hex: Option<String>,
    pub(super) layer_filter: Option<String>,
    pub(super) kind_filter: DwgEvidenceKind,
    /// Literal Unicode-lowercased substring of decoded, located annotation text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) annotation_text_filter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) eligible_annotation_rows_before_text_filter: Option<usize>,
    pub(super) coordinates: &'static str,
    pub(super) region_relation: &'static str,
    pub(super) visibility_policy: &'static str,
    pub(super) returned: usize,
    pub(super) eligible_region_rows: usize,
    pub(super) next_offset: Option<usize>,
    pub(super) omitted_unsupported_leaves: usize,
    pub(super) omitted_insert_branches: usize,
    pub(super) rows: Vec<EvidenceRow>,
}

fn bound_points(points: impl IntoIterator<Item = [f64; 3]>, matrix: &Affine) -> Option<Bounds> {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in points {
        let p = transform_pt(p, matrix);
        if !p.iter().all(|v| v.is_finite()) {
            return None;
        }
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b.iter().all(|v| v.is_finite()).then_some(b)
}

fn curve_bounds(c: &DwgSourceCurve, m: &Affine) -> Option<Bounds> {
    match c {
        DwgSourceCurve::Line { start, end } => bound_points([*start, *end], m),
        DwgSourceCurve::Polyline { points, .. } => bound_points(points.iter().copied(), m),
        // Full local circle square is conservative even under nonuniform scaling.
        // A source arc retains its actual original endpoints/angles in the row.
        DwgSourceCurve::Circle { center, radius } | DwgSourceCurve::Arc { center, radius, .. } => {
            bound_points(
                [-1., 1.].into_iter().flat_map(|x| {
                    [-1., 1.]
                        .into_iter()
                        .map(move |y| [center[0] + x * radius, center[1] + y * radius, center[2]])
                }),
                m,
            )
        }
    }
}

fn intersects(a: Bounds, b: Bounds) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

struct Query<'a> {
    doc: &'a CadDocument,
    graph: &'a SourceGraph,
    region: Option<Bounds>,
    layer: Option<&'a str>,
    kind: DwgEvidenceKind,
    text_filter: Option<String>,
    eligible_before_text_filter: usize,
    offset: usize,
    limit: usize,
    rows: Vec<EvidenceRow>,
    eligible: usize,
    omitted_leaves: usize,
    omitted_branches: usize,
    visited: usize,
}

impl Query<'_> {
    fn walk(
        &mut self,
        root: u64,
        handle: u64,
        entity: &CadEntity,
        raw_curve: Option<&DwgSourceCurve>,
        parent_layer: &str,
        matrix: Affine,
        factors: &mut Vec<InsertFactor>,
    ) -> Result<(), CadError> {
        self.visited += 1;
        if self.visited > 500_000 {
            return Err(CadError::InvalidDxf(
                "source evidence expanded row budget exceeded; select one root handle".into(),
            ));
        }
        let layer = entity.layer();
        let effective = if layer == "0" { parent_layer } else { layer };
        if let CadEntity::Insert {
            block_name,
            insertion,
            scale,
            rotation_deg,
            insert_array,
            ..
        } = entity
        {
            let Some(block) = self.doc.blocks.get(block_name) else {
                self.omitted_branches += 1;
                return Ok(());
            };
            let Some(&block_handle) = self.graph.block_handles.get(block_name) else {
                self.omitted_branches += 1;
                return Ok(());
            };
            // Do not approximate MINSERT array placement or follow XREFs.
            if block.flags & 12 != 0
                || insert_array.is_some()
                || factors.len() >= 16
                || factors
                    .iter()
                    .any(|f| f.block_handle_hex == format!("{block_handle:x}"))
            {
                self.omitted_branches += 1;
                return Ok(());
            }
            let Some(handles) = self.graph.members.get(&block_handle) else {
                self.omitted_branches += 1;
                return Ok(());
            };
            if handles.len() != block.entities.len() {
                return Err(CadError::InvalidDxf(
                    "DWG source block membership mismatch".into(),
                ));
            }
            let (s, c) = rotation_deg.to_radians().sin_cos();
            let [sx, sy, sz] = *scale;
            let [bx, by, bz] = block.base_point;
            let local = [
                [
                    c * sx,
                    -s * sy,
                    0.,
                    insertion[0] - (c * sx * bx - s * sy * by),
                ],
                [
                    s * sx,
                    c * sy,
                    0.,
                    insertion[1] - (s * sx * bx + c * sy * by),
                ],
                [0., 0., sz, insertion[2] - sz * bz],
            ];
            if !local.iter().flatten().all(|v| v.is_finite()) {
                self.omitted_branches += 1;
                return Ok(());
            }
            factors.push(InsertFactor {
                insert_handle_hex: format!("{handle:x}"),
                block_handle_hex: format!("{block_handle:x}"),
                source_layer: layer.to_owned(),
                block_name: block_name.clone(),
                local_to_parent: local,
                dimension: self.graph.dimensions.get(&handle).copied().map(Into::into),
            });
            let next = mul_affine(&matrix, &local);
            for (&child_handle, child) in handles.iter().zip(&block.entities) {
                self.walk(
                    root,
                    child_handle,
                    child,
                    self.graph.member_curves.get(&child_handle),
                    effective,
                    next,
                    factors,
                )?;
            }
            factors.pop();
            return Ok(());
        }
        if self.layer.is_some_and(|l| l != effective) {
            return Ok(());
        }
        if match self.kind {
            DwgEvidenceKind::All => false,
            DwgEvidenceKind::Curves => raw_curve.is_none(),
            DwgEvidenceKind::Annotations => !matches!(entity, CadEntity::Text { .. }),
            DwgEvidenceKind::Elevations => !self.graph.elevations.contains_key(&handle),
            DwgEvidenceKind::UnlocatedElevations => true,
            DwgEvidenceKind::Dimension => !factors.iter().any(|f| f.dimension.is_some()),
        } {
            return Ok(());
        }
        let (b, annotation) = if let Some(curve) = raw_curve {
            (curve_bounds(curve, &matrix), None)
        } else if let CadEntity::Text {
            position,
            text,
            height,
            rotation_deg,
            ..
        } = entity
        {
            (
                bound_points([*position], &matrix),
                Some(Annotation {
                    decoded_display_text: text.clone(),
                    elevation_source: self.graph.elevations.get(&handle).cloned(),
                    source_local_anchor: *position,
                    source_world_anchor: transform_pt(*position, &matrix),
                    source_local_height: *height,
                    source_local_rotation_deg: *rotation_deg,
                }),
            )
        } else {
            self.omitted_leaves += 1;
            return Ok(());
        };
        let Some(b) = b else {
            self.omitted_leaves += 1;
            return Ok(());
        };
        if self.region.is_some_and(|r| !intersects(r, b)) {
            return Ok(());
        }
        if let Some(filter) = &self.text_filter {
            self.eligible_before_text_filter += 1;
            if !annotation.as_ref().is_some_and(|a| {
                a.decoded_display_text.to_lowercase().contains(filter)
            }) {
                return Ok(());
            }
        }
        self.eligible += 1;
        if self.eligible <= self.offset || self.rows.len() == self.limit {
            return Ok(());
        }
        let mut path: Vec<_> = factors
            .iter()
            .map(|f| f.insert_handle_hex.clone())
            .collect();
        path.push(format!("{handle:x}"));
        let source_entity_type_code = self.graph.object_types.get(&handle).copied();
        self.rows.push(EvidenceRow {
            root_handle_hex: format!("{root:x}"),
            member_handle_hex: format!("{handle:x}"),
            source_entity_type_code,
            source_dxf_class_name: source_entity_type_code
                .and_then(|k| self.graph.dynamic_classes.get(&k))
                .and_then(|c| c.dxf_class_name.clone()),
            source_handle_path_hex: path,
            source_layer: layer.to_owned(),
            effective_layer: effective.to_owned(),
            insert_factors: factors.clone(),
            source_local_curve: raw_curve.cloned(),
            decoded_annotation: annotation,
            bounds_xy: b,
        });
        Ok(())
    }
}

/// Read-only paginated evidence. Coordinates are raw source units; neither
/// DIMENSION graphics nor apparent text values certify physical scale.
pub fn query_dwg_source_evidence(
    bytes: &[u8],
    region: Option<Bounds>,
    layer: Option<&str>,
    root_handle: Option<u64>,
    kind: DwgEvidenceKind,
    offset: usize,
    limit: usize,
) -> Result<DwgEvidencePage, CadError> {
    if !(1..=256).contains(&limit)
        || region.is_some_and(|r| !r.iter().all(|v| v.is_finite()) || r[0] > r[2] || r[1] > r[3])
    {
        return Err(CadError::InvalidDxf(
            "invalid DWG source evidence region or page".into(),
        ));
    }
    let (doc, source, graph) = parse_dwg_internal(bytes, true)?;
    query_dwg_source_evidence_from_decoded(
        &doc,
        &source,
        &graph,
        region,
        layer,
        root_handle,
        kind,
        offset,
        limit,
        None,
    )
}

pub(super) fn query_dwg_source_evidence_from_decoded(
    doc: &CadDocument,
    source: &[DwgSourceCurveRow],
    graph: &SourceGraph,
    region: Option<Bounds>,
    layer: Option<&str>,
    root_handle: Option<u64>,
    kind: DwgEvidenceKind,
    offset: usize,
    limit: usize,
    annotation_text_filter: Option<&str>,
) -> Result<DwgEvidencePage, CadError> {
    if !(1..=256).contains(&limit)
        || region.is_some_and(|r| !r.iter().all(|v| v.is_finite()) || r[0] > r[2] || r[1] > r[3])
    {
        return Err(CadError::InvalidDxf(
            "invalid DWG source evidence region or page".into(),
        ));
    }
    if annotation_text_filter.is_some_and(|t| t.is_empty() || t.len() > 4096)
        || (annotation_text_filter.is_some() && !matches!(kind, DwgEvidenceKind::Annotations))
    {
        return Err(CadError::InvalidDxf(
            "nonempty annotation text filter requires evidence kind annotations".into(),
        ));
    }
    let unlocated = matches!(kind, DwgEvidenceKind::UnlocatedElevations);
    if unlocated && (region.is_some() || root_handle.is_some()) {
        return Err(CadError::InvalidDxf(
            "unlocated elevation labels cannot be filtered by region or occurrence root".into(),
        ));
    }
    let unlocated_page = if unlocated {
        let eligible: Vec<_> = graph
            .unlocated_elevations
            .values()
            .filter(|r| layer.is_none_or(|l| r.source_layer.as_deref() == Some(l)))
            .collect();
        if offset > eligible.len() {
            return Err(CadError::InvalidDxf(
                "invalid unlocated elevation page offset".into(),
            ));
        }
        let rows: Vec<_> = eligible
            .iter()
            .skip(offset)
            .take(limit)
            .map(|r| (**r).clone())
            .collect();
        Some(UnlocatedElevationPage {
            eligible_source_rows: eligible.len(),
            returned: rows.len(),
            next_offset: (offset + rows.len() < eligible.len()).then_some(offset + rows.len()),
            rows,
        })
    } else {
        None
    };
    let mut q = Query {
        doc,
        graph,
        region,
        layer,
        kind,
        text_filter: annotation_text_filter.map(str::to_lowercase),
        eligible_before_text_filter: 0,
        offset,
        limit,
        rows: Vec::new(),
        eligible: 0,
        omitted_leaves: 0,
        omitted_branches: 0,
        visited: 0,
    };
    let mut found = root_handle.is_none();
    for (row, entity) in source.iter().zip(&doc.entities).filter(|_| !unlocated) {
        if root_handle.is_some_and(|h| h != row.source_handle) {
            continue;
        }
        found = true;
        q.walk(
            row.source_handle,
            row.source_handle,
            entity,
            row.curve.as_ref(),
            "0",
            IDENTITY_AFFINE,
            &mut Vec::new(),
        )?;
    }
    if !found || (!unlocated && offset > q.eligible) {
        return Err(CadError::InvalidDxf(
            "unknown DWG evidence root or page offset".into(),
        ));
    }
    Ok(DwgEvidencePage {
        schema: "tomo.dwg-source-evidence/1",
        source_units: doc.units,
        indexed_object_records: graph.indexed_object_records,
        unreadable_object_headers: graph.unreadable_object_headers,
        decoded_class_table_entries: graph.decoded_class_table_entries,
        header_insunits_code: graph.header_insunits_code,
        indexed_builtin_dimension_records: graph.object_types.values().filter(|&&k| (20..=26).contains(&k)).count(),
        decoded_builtin_dimension_graph_links: graph.dimensions.len(),
        dynamic_classes: graph.dynamic_classes.values().cloned().collect(),
        unlocated_elevation_label_count:graph.unlocated_elevations.len(),
        unlocated_elevation_page:unlocated_page,
        header_dimlfac: doc.dim_scale_factor,
        header_dimpost: doc.dim_post.clone(),
        native_dimension_measurements_decoded: false,
        region_xy: region,
        selected_root_handle_hex: root_handle.map(|h| format!("{h:x}")),
        layer_filter: layer.map(str::to_owned),
        kind_filter: kind,
        annotation_text_filter: annotation_text_filter.map(str::to_owned),
        eligible_annotation_rows_before_text_filter: annotation_text_filter.map(|_| q.eligible_before_text_filter),
        coordinates: "raw_source_units; no physical scale inferred",
        region_relation: if unlocated { "no spatial region admitted for these labels" } else { "conservative transformed curve bounds or decoded annotation anchor, not certified dimension endpoints" },
        visibility_policy: "decoded model-space and local block members including hidden layers; filter effective layer",
        returned: q.rows.len(),
        eligible_region_rows: q.eligible,
        next_offset: if unlocated {None} else {(offset + q.rows.len() < q.eligible).then_some(offset + q.rows.len())},
        omitted_unsupported_leaves: q.omitted_leaves,
        omitted_insert_branches: q.omitted_branches,
        rows: q.rows,
    })
}
