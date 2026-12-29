//! Reviewed source-curve references from the real whole-file DWG decoder.
//! No display-polyline approximation, model-space completeness or original
//! object semantics are claimed. Host owns source fingerprint and selection.
use super::parse_dwg_internal;
use crate::model::{CadEntity, CadError, CadLayer, CadUnits};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::KernelSessionV2,
    ParameterRange, RigidPlacement,
};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DwgSourceCurve {
    Line {
        start: [f64; 3],
        end: [f64; 3],
    },
    Circle {
        center: [f64; 3],
        radius: f64,
    },
    Arc {
        center: [f64; 3],
        radius: f64,
        start_rad: f64,
        end_rad: f64,
    },
    Polyline {
        points: Vec<[f64; 3]>,
        closed: bool,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DwgSourceCurveRow {
    pub source_ordinal: usize,
    pub source_handle: u64,
    pub source_handle_hex: String,
    pub source_layer: String,
    pub kind: String,
    /// Original curve parameters, in source units (not display tessellation).
    pub curve: Option<DwgSourceCurve>,
}
pub(super) fn dwg_kind(e: &CadEntity) -> &'static str {
    match e {
        CadEntity::Line { .. } => "line",
        CadEntity::Circle { .. } => "circle",
        CadEntity::Arc { .. } => "arc",
        CadEntity::Polyline { .. } => "polyline",
        CadEntity::Ellipse { .. } => "ellipse",
        CadEntity::Spline { .. } => "spline",
        CadEntity::Point { .. } => "point",
        CadEntity::Text { .. } => "text",
        CadEntity::Face3D { .. } => "face3d",
        CadEntity::Insert { .. } => "insert",
        CadEntity::Hatch { .. } => "hatch",
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct DwgReferenceInspection {
    pub source_version: String,
    pub source_units: CadUnits,
    pub resolved_units: Option<CadUnits>,
    pub layers: Vec<CadLayer>,
    pub rows: Vec<DwgSourceCurveRow>,
    pub parser_warnings: Vec<String>,
    pub block_definition_count: usize,
    pub block_content_entity_count: usize,
    pub source_group_count: usize,
    pub whole_file_imported: bool,
    pub selection_required: bool,
}
fn invalid(message: impl Into<String>) -> CadError {
    CadError::InvalidDxf(message.into())
}
/// One immutable decoded source, its original references and evidence index.
/// The caller chooses the source bytes once; presentation and evidence reads
/// reuse exactly this decoded document without a cache or a second file read.
pub struct DwgSourceView {
    document: crate::model::CadDocument,
    inspection: DwgReferenceInspection,
    graph: super::evidence::SourceGraph,
}

impl DwgSourceView {
    pub fn parse(bytes: &[u8], explicit_units: Option<CadUnits>) -> Result<Self, CadError> {
        let (document, rows, graph) = parse_dwg_internal(bytes, true)?;
        if explicit_units == Some(CadUnits::Unitless) {
            return Err(invalid("explicit physical DWG reference units required"));
        }
        let resolved =
            explicit_units.or((document.units != CadUnits::Unitless).then_some(document.units));
        let inspection = DwgReferenceInspection {
            source_version: document.acad_version.clone(),
            source_units: document.units,
            resolved_units: resolved,
            layers: document.layers.clone(),
            rows,
            parser_warnings: document.warnings.clone(),
            block_definition_count: document.blocks.len(),
            block_content_entity_count: document.blocks.values().map(|b| b.entities.len()).sum(),
            source_group_count: document.groups.len(),
            whole_file_imported: false,
            selection_required: true,
        };
        Ok(Self {
            document,
            inspection,
            graph,
        })
    }

    pub fn inspection(&self) -> &DwgReferenceInspection {
        &self.inspection
    }

    pub fn document(&self) -> &crate::model::CadDocument {
        &self.document
    }

    pub fn query_source_evidence(
        &self,
        region: Option<[f64; 4]>,
        layer: Option<&str>,
        root_handle: Option<u64>,
        kind: super::DwgEvidenceKind,
        offset: usize,
        limit: usize,
    ) -> Result<super::DwgEvidencePage, CadError> {
        self.query_source_evidence_with_text(region, layer, root_handle, kind, offset, limit, None)
    }

    /// Filter located annotations before pagination without re-decoding the source.
    pub fn query_source_evidence_with_text(
        &self,
        region: Option<[f64; 4]>,
        layer: Option<&str>,
        root_handle: Option<u64>,
        kind: super::DwgEvidenceKind,
        offset: usize,
        limit: usize,
        annotation_text_filter: Option<&str>,
    ) -> Result<super::DwgEvidencePage, CadError> {
        super::evidence::query_dwg_source_evidence_from_decoded(
            &self.document,
            &self.inspection.rows,
            &self.graph,
            region,
            layer,
            root_handle,
            kind,
            offset,
            limit,
            annotation_text_filter,
        )
    }
}

pub fn inspect_dwg_references(
    bytes: &[u8],
    explicit_units: Option<CadUnits>,
) -> Result<DwgReferenceInspection, CadError> {
    Ok(DwgSourceView::parse(bytes, explicit_units)?.inspection)
}

#[derive(Debug, Clone, Serialize)]
pub struct DwgReferenceBinding {
    pub source_handle: u64,
    pub source_handle_hex: String,
    pub source_ordinal: usize,
    pub source_layer: String,
    pub entity_id: EntityIdV2,
}
#[derive(Debug, Serialize)]
pub struct DwgReferenceImport {
    pub schema: &'static str,
    pub revision: u64,
    pub inspection: DwgReferenceInspection,
    pub bindings: Vec<DwgReferenceBinding>,
    pub unselected_or_unsupported_source_count: usize,
    pub native_geometry_only: bool,
    pub whole_file_imported: bool,
    pub checkpoint: String,
}
fn command(
    curve: &DwgSourceCurve,
    id: EntityIdV2,
    factor: f64,
) -> Result<KernelCommandV2, CadError> {
    let p = |a: [f64; 3]| Vec3::new(a[0] * factor, a[1] * factor, a[2] * factor);
    let frame = |center: [f64; 3]| {
        RigidPlacement::try_from(Plane {
            origin: p(center),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        })
        .map_err(|e| invalid(e.to_string()))
    };
    Ok(match curve {
        DwgSourceCurve::Line { start, end } => KernelCommandV2::Line {
            id,
            start: p(*start),
            end: p(*end),
        },
        DwgSourceCurve::Circle { center, radius } => KernelCommandV2::Circle {
            id,
            placement: frame(*center)?,
            radius: radius * factor,
        },
        DwgSourceCurve::Arc {
            center,
            radius,
            start_rad,
            end_rad,
        } => {
            if !start_rad.is_finite() || !end_rad.is_finite() || *start_rad == *end_rad {
                return Err(invalid("degenerate DWG reference arc"));
            }
            let end = if end_rad < start_rad {
                end_rad + std::f64::consts::TAU
            } else {
                *end_rad
            };
            KernelCommandV2::Arc {
                id,
                placement: frame(*center)?,
                radius: radius * factor,
                angles: ParameterRange {
                    min: *start_rad,
                    max: end,
                },
            }
        }
        DwgSourceCurve::Polyline { points, closed } => KernelCommandV2::Polyline {
            id,
            points: points.iter().copied().map(p).collect(),
            closed: *closed,
        },
    })
}
/// Existing application/IPC transaction budget; the local file CLI opts
/// into the larger and still atomic native geometry transaction below.
pub const MAX_DWG_REFERENCE_IMPORT_HANDLES: usize = 4096;
/// The same limit as one exact kernel import transaction.
pub const MAX_DWG_LOCAL_REFERENCE_IMPORT_HANDLES: usize = 32_768;

/// Explicitly select exact decoded model-space reference curves; prepare
/// in a private native session and publish one new atomic curve checkpoint.
/// Caller still owns project permission, source pin, and output publication.
pub fn import_dwg_references(
    bytes: &[u8],
    explicit_units: Option<CadUnits>,
    selected_handles: &[u64],
) -> Result<DwgReferenceImport, CadError> {
    DwgSourceView::parse(bytes, explicit_units)?.import_selected_references(selected_handles)
}

/// Headless local file counterpart; does not enlarge the existing shared
/// desktop/WASM import carrier. Every supplied handle is still required.
pub fn import_dwg_local_file_references(
    bytes: &[u8],
    explicit_units: Option<CadUnits>,
    selected_handles: &[u64],
) -> Result<DwgReferenceImport, CadError> {
    DwgSourceView::parse(bytes, explicit_units)?.import_selected_references_with_limit(
        selected_handles,
        MAX_DWG_LOCAL_REFERENCE_IMPORT_HANDLES,
    )
}

impl DwgSourceView {
    pub fn import_selected_references(
        self,
        selected_handles: &[u64],
    ) -> Result<DwgReferenceImport, CadError> {
        self.import_selected_references_with_limit(
            selected_handles,
            MAX_DWG_REFERENCE_IMPORT_HANDLES,
        )
    }

    fn import_selected_references_with_limit(
        self,
        selected_handles: &[u64],
        limit: usize,
    ) -> Result<DwgReferenceImport, CadError> {
        let inspection = self.inspection;
        let factor = inspection
            .resolved_units
            .ok_or_else(|| invalid("DWG physical units unknown; explicit units required"))?
            .to_meters_factor();
        let selected: BTreeSet<_> = selected_handles.iter().copied().collect();
        if selected.is_empty() || selected.len() != selected_handles.len() || selected.len() > limit
        {
            return Err(invalid(format!(
                "select 1..{limit} distinct DWG source handles per native atomic import"
            )));
        }
        let mut scratch = KernelSessionV2::new("dwg-source-curve-preparation")
            .map_err(|e| invalid(e.to_string()))?;
        let mut bindings = Vec::with_capacity(selected.len());
        let mut entities = Vec::with_capacity(selected.len());
        let mut rows_by_handle = BTreeMap::new();
        for row in &inspection.rows {
            if selected.contains(&row.source_handle)
                && rows_by_handle.insert(row.source_handle, row).is_some()
            {
                return Err(invalid("ambiguous selected DWG handle"));
            }
        }
        for handle in selected {
            let row = rows_by_handle
                .get(&handle)
                .ok_or_else(|| invalid("selected DWG handle absent"))?;
            let curve = row.curve.as_ref().ok_or_else(|| {
                invalid(format!(
                "DWG {} handle {} lacks exact curve source provenance; display-only/unsupported",
                row.kind, handle
            ))
            })?;
            let id = EntityIdV2(format!("dwg-reference-{handle:x}"));
            // Reuse the canonical command preparation, including exact
            // polyline knots, but never commit a scratch history per curve.
            let staged = scratch
                .execute(KernelCommandV2::Preview {
                    owner: "dwg-reference".into(),
                    base_revision: 0,
                    edit: Box::new(command(curve, id.clone(), factor)?),
                })
                .map_err(|e| invalid(e.to_string()))?;
            let KernelOutputV2::Preview { lease, .. } = staged.output else {
                return Err(invalid(
                    "DWG native curve preparation did not create a preview",
                ));
            };
            let entity = scratch
                .preview_entity(&lease, &id)
                .map_err(|e| invalid(e.to_string()))?
                .ok_or_else(|| {
                    invalid("DWG native curve preparation omitted the selected entity")
                })?;
            entities.push(entity.clone());
            bindings.push(DwgReferenceBinding {
                source_handle: handle,
                source_handle_hex: format!("{handle:x}"),
                source_ordinal: row.source_ordinal,
                source_layer: row.source_layer.clone(),
                entity_id: id,
            });
        }
        drop(scratch);
        let mut session =
            KernelSessionV2::new("dwg-native-reference").map_err(|e| invalid(e.to_string()))?;
        session
            .import_entities_atomic_at(0, entities)
            .map_err(|e| invalid(e.to_string()))?;
        let checkpoint = session
            .export_checkpoint_json()
            .map_err(|e| invalid(e.to_string()))?;
        let cold =
            KernelSessionV2::import_checkpoint_json("dwg-native-reference-cold", &checkpoint)
                .map_err(|e| invalid(e.to_string()))?;
        if cold.entities().ne(session.entities())
            || cold
                .export_checkpoint_json()
                .map_err(|e| invalid(e.to_string()))?
                != checkpoint
        {
            return Err(invalid("DWG exact reference cold mismatch"));
        }
        Ok(DwgReferenceImport {
            schema: "tomo.dwg-native-reference/1",
            revision: session.revision(),
            unselected_or_unsupported_source_count: inspection.rows.len() - bindings.len(),
            inspection,
            bindings,
            native_geometry_only: true,
            whole_file_imported: false,
            checkpoint,
        })
    }
}
