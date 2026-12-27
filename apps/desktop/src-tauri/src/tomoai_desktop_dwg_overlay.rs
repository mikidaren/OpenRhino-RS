//! Detached native DWG XY presentation, never an authored document operation.
use super::*;
use tomo_cad::{
    dwg_import::{DwgSourceView, MAX_DWG_REFERENCE_IMPORT_HANDLES},
    try_cad_document_to_scene, CadImportOptions, CadUnits,
};

type LayerBatch = BTreeMap<(String, [u8; 3]), Vec<u8>>;
fn add_segment(
    batches: &mut LayerBatch,
    layer: &str,
    color: [u8; 3],
    a: [f64; 3],
    b: [f64; 3],
    origin: [f64; 2],
    scale: f64,
) -> Result<(), String> {
    let bytes = batches.entry((layer.to_owned(), color)).or_default();
    for p in [a, b] {
        for v in [(p[0] - origin[0]) * scale, (p[1] - origin[1]) * scale, 0.0] {
            let d = v as f32;
            if !d.is_finite() {
                return Err("DWG display coordinate overflow".into());
            }
            bytes.extend_from_slice(&d.to_le_bytes());
        }
    }
    Ok(())
}
impl TomoAiDesktopHost {
    pub(crate) fn read_dwg_overlay(&self, attachment_id: &str) -> Result<Value, String> {
        let (source, pin) = {
            let state = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let stored = state
                .attachments
                .get(attachment_id)
                .ok_or("Unknown attached drawing")?;
            if stored.description.kind != AttachmentKind::Dwg {
                return Err("Select an attached DWG".into());
            }
            (stored.path.clone(), stored.description.sha256.clone())
        };
        let raw = checked(&source, &pin, DWG_SOURCE_CAP)?;
        let source_view = DwgSourceView::parse(&raw, None)
            .map_err(|e| format!("Native DWG source reading unavailable: {e}"))?;
        let doc = source_view.document();
        let declared = doc.units;
        // Same native CAD presentation as dwg-project-references: flatten visible
        // INSERTs on the original source XY plane without rewriting source data.
        let scene = try_cad_document_to_scene(
            doc,
            &CadImportOptions {
                unit_scale_override: Some(1.0),
                center_to_origin: false,
                include_layers: Some(
                    doc.layers
                        .iter()
                        .filter(|l| l.visible && !l.frozen)
                        .map(|l| l.name.clone())
                        .collect(),
                ),
                curve_segments: 64,
            },
        )
        .map_err(|e| format!("Native drawing presentation unavailable: {e}"))?;
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in scene
            .curves
            .iter()
            .flat_map(|c| c.points.iter())
            .chain(scene.meshes.iter().flat_map(|m| m.vertices.iter()))
        {
            if !p[0].is_finite() || !p[1].is_finite() {
                return Err("Invalid native drawing coordinate".into());
            }
            bounds[0] = bounds[0].min(p[0]);
            bounds[1] = bounds[1].min(p[1]);
            bounds[2] = bounds[2].max(p[0]);
            bounds[3] = bounds[3].max(p[1]);
        }
        if !bounds.iter().all(|v| v.is_finite()) {
            return Err("No visible native DWG linework".into());
        }
        let raw_origin = [
            bounds[0] + (bounds[2] - bounds[0]) * 0.5,
            bounds[1] + (bounds[3] - bounds[1]) * 0.5,
        ];
        // Unitless is shown in raw drawing display units, not assumed millimeters
        // or measured metres. Declared physical units use the native conversion.
        let scale = declared.to_meters_factor();
        let mut batches = LayerBatch::new();
        for c in &scene.curves {
            for w in c.points.windows(2) {
                add_segment(
                    &mut batches,
                    &c.layer,
                    c.color,
                    w[0],
                    w[1],
                    raw_origin,
                    scale,
                )?;
            }
            if c.closed && c.points.len() > 1 {
                add_segment(
                    &mut batches,
                    &c.layer,
                    c.color,
                    *c.points.last().unwrap(),
                    c.points[0],
                    raw_origin,
                    scale,
                )?;
            }
        }
        for m in &scene.meshes {
            for &[a, b, c] in &m.faces {
                for (i, j) in [(a, b), (b, c), (c, a)] {
                    add_segment(
                        &mut batches,
                        &m.layer,
                        m.color,
                        m.vertices[i],
                        m.vertices[j],
                        raw_origin,
                        scale,
                    )?;
                }
            }
        }
        let mut segment_count = 0usize;
        let groups=batches.into_iter().filter(|(_,b)|!b.is_empty()).map(|((layer,color),b)| { let count=b.len()/24;segment_count+=count;json!({"source_layer":layer,"rgb":color,"segment_count":count,"positions_f32le_base64":STANDARD.encode(b)}) }).collect::<Vec<_>>();
        if segment_count == 0 {
            return Err("No native DWG segments displayed".into());
        }
        verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
        let state = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        if !state.attachments.contains_key(attachment_id) {
            return Err("Drawing attachment removed".into());
        }
        let mut counts = BTreeMap::<String, (usize, usize)>::new();
        for row in &source_view.inspection().rows {
            let entry = counts.entry(row.source_layer.clone()).or_default();
            if row.curve.is_some() {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
        let source_layers=counts.into_iter().map(|(layer,(exact,omitted))|json!({"layer":layer,"exact_curve_count":exact,"display_only_or_unsupported_count":omitted})).collect::<Vec<_>>();
        Ok(
            json!({"schema":"tomoai.native-dwg-reference-overlay/1","attachment_id":attachment_id,"source_sha256":pin,"source_units":declared,"physical_scale_verified":false,"unitless_display_only":declared==CadUnits::Unitless,"display_scale":scale,"source_bounds_xy":bounds,"raw_origin_xy":raw_origin,"projection":"native_visible_source_xy","groups":groups,"segment_count":segment_count,"native_display_curve_count":scene.curves.len(),"native_display_mesh_count":scene.meshes.len(),"source_layer_count":doc.layers.len(),"source_block_definition_count":doc.blocks.len(),"decoded_annotation_count":scene.texts.len(),"text_glyphs_rendered":false,"source_layers":source_layers,"parser_warnings":doc.warnings,"max_editable_copy_curves":MAX_DWG_REFERENCE_IMPORT_HANDLES,"source_unchanged":true,"provider_calls":0,"project_writes":0}),
        )
    }

    /// Local explicit copy only. Source attachment and live document are never modified.
    pub(crate) fn copy_dwg_layer(
        &self,
        attachment_id: &str,
        layer: &str,
        units: Option<&str>,
    ) -> Result<Value, String> {
        let (source, pin) = {
            let state = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let a = state
                .attachments
                .get(attachment_id)
                .ok_or("Unknown attached drawing")?;
            if a.description.kind != AttachmentKind::Dwg {
                return Err("Select an attached DWG".into());
            }
            (a.path.clone(), a.description.sha256.clone())
        };
        let units = match units {
            None => None,
            Some("mm") => Some(CadUnits::Millimeters),
            Some("cm") => Some(CadUnits::Centimeters),
            Some("m") => Some(CadUnits::Meters),
            Some("in") => Some(CadUnits::Inches),
            Some("ft") => Some(CadUnits::Feet),
            _ => return Err("Choose source units".into()),
        };
        let raw = checked(&source, &pin, DWG_SOURCE_CAP)?;
        let view = DwgSourceView::parse(&raw, units).map_err(|e| e.to_string())?;
        if view.inspection().source_units != CadUnits::Unitless && units.is_some() {
            return Err("Declared DWG units cannot be overridden".into());
        }
        let handles = view
            .inspection()
            .rows
            .iter()
            .filter(|r| r.source_layer == layer && r.curve.is_some())
            .map(|r| r.source_handle)
            .collect::<Vec<_>>();
        let selected_omitted = view
            .inspection()
            .rows
            .iter()
            .filter(|r| r.source_layer == layer && r.curve.is_none())
            .count();
        if handles.is_empty() {
            return Err("This source layer has no admitted exact model-space curves".into());
        }
        if handles.len() > MAX_DWG_REFERENCE_IMPORT_HANDLES {
            return Err(format!("Layer has {} exact curves; native one-transaction copy supports up to {}. Select a smaller source scope.",handles.len(),MAX_DWG_REFERENCE_IMPORT_HANDLES));
        }
        let copied = view
            .import_selected_references(&handles)
            .map_err(|e| format!("Native editable copy unavailable: {e}"))?;
        verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
        Ok(
            json!({"schema":"tomoai.dwg-editable-layer-copy/1","attachment_id":attachment_id,"source_sha256":pin,"source_layer":layer,"source_units":copied.inspection.source_units,"resolved_units":copied.inspection.resolved_units,"revision":copied.revision,"checkpoint":copied.checkpoint,"imported":copied.bindings.len(),"selected_omitted":selected_omitted,"source_unchanged":true,"project_writes":0,"provider_calls":0,"whole_file_imported":false}),
        )
    }
}
