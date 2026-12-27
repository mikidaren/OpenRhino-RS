//! Local drawing descriptors and typed, explicitly approved source options.
//! Geometry recognition and model requests remain native CAD/TOMOAI operations.
use super::{AttachmentKind, AttachmentRef, InstallConfig, StoredAttachment};
use serde::Serialize;
use std::path::Path;
use tomoai_core::{
    desktop_agent_embedded::{
        DesktopAttachmentKind, DesktopDwgReferenceOptions, DesktopDxfReferenceOptions,
        DesktopPdfPageOptions,
    },
    local_pdf_drawing::inspect_pdf_page_count,
};

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DrawingRecognition {
    pub(super) page_count: Option<u32>,
    pub(super) source_units: Option<String>,
    pub(super) recognized_rows: Option<usize>,
    pub(super) unsupported_rows: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) source_insunits: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) omitted_source_records: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) omitted_session_segments: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) excluded_block_records: Option<usize>,
    pub(super) message: Option<String>,
}
pub(super) fn recognize(
    kind: AttachmentKind,
    path: &Path,
    pin: &str,
    raw: &[u8],
    config: Option<&InstallConfig>,
) -> (&'static str, DrawingRecognition) {
    let mut r = DrawingRecognition::default();
    match kind {
        AttachmentKind::Image => ("local", r),
        AttachmentKind::Pdf => {
            let info = config.and_then(|c| c.pdf_info.as_ref().zip(c.pdf_info_sha256.as_ref()));
            match info {
                Some((tool, sha)) => match inspect_pdf_page_count(path, pin, tool, sha) {
                    Ok(n) if n > 0 => {
                        r.page_count = Some(n);
                        ("recognized", r)
                    }
                    Ok(_) => {
                        r.message = Some("PDF page count unavailable.".into());
                        ("needs_local_recognition", r)
                    }
                    Err(e) => {
                        r.message = Some(format!("Local PDF page count unavailable: {e:?}"));
                        ("needs_local_recognition", r)
                    }
                },
                None => {
                    r.message=Some("Trusted local PDF page-count tool not configured; choose a page explicitly.".into());
                    ("needs_local_recognition", r)
                }
            }
        }
        AttachmentKind::Dwg => match tomo_cad::dwg_import::inspect_dwg_references(raw, None) {
            Ok(i) => {
                r.source_units = serde_json::to_value(i.source_units)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned));
                let count = i.rows.iter().filter(|r| r.curve.is_some()).count();
                r.recognized_rows = Some(count);
                r.unsupported_rows = Some(i.rows.len() - count);
                r.message=Some("Native model-space reference inventory; source blocks and omitted rows are not full 3D geometry.".into());
                ("recognized", r)
            }
            Err(e) => {
                r.message = Some(format!("Native DWG reference recognition unavailable: {e}"));
                ("needs_local_recognition", r)
            }
        },
        AttachmentKind::Dxf => {
            use tomo_cad::{
                exact_curves::{ExactDxfDocumentError, ExactDxfUnitPolicy},
                exact_dxf_candidate::{prepare_reviewed_dxf, ReviewedDxfError},
                exact_dxf_profile::ExactDxfProfileError,
            };
            match prepare_reviewed_dxf(raw, ExactDxfUnitPolicy::RequireInsunits) {
                Ok(candidate) => {
                    r.source_units = serde_json::to_value(candidate.resolved_units)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned));
                    r.source_insunits = candidate.source_insunits;
                    r.recognized_rows = Some(candidate.entity_ids.len());
                    let omitted = candidate
                        .source_records
                        .iter()
                        .filter(|row| row.reason.is_some())
                        .count();
                    r.omitted_source_records = Some(omitted);
                    r.omitted_session_segments = Some(candidate.session_omissions.len());
                    r.unsupported_rows = Some(omitted + candidate.session_omissions.len());
                    r.excluded_block_records = Some(
                        candidate
                            .excluded_blocks
                            .iter()
                            .map(|b| b.records.len())
                            .sum(),
                    );
                    r.message=Some("Native reviewed curve fragments only; source records and session omissions are distinct. The complete drawing is not imported.".into());
                    ("recognized", r)
                }
                Err(ReviewedDxfError::Profile(ExactDxfProfileError::Document(
                    ExactDxfDocumentError::UnitsRequired,
                ))) => {
                    // Only the actual native missing/unitless header is known.
                    // No guessed physical coordinates or native count before approval.
                    r.source_units = Some("Unitless".into());
                    r.message=Some("Missing or unitless DXF $INSUNITS. Choose physical source units before native curve recognition.".into());
                    ("recognized", r)
                }
                Err(e) => {
                    r.message = Some(format!("Native DXF reference recognition unavailable: {e}"));
                    ("needs_local_recognition", r)
                }
            }
        }
    }
}
pub(super) fn to_kind(
    c: &InstallConfig,
    stored: &StoredAttachment,
    a: &AttachmentRef,
    derived_text: bool,
    dwg_architecture: bool,
) -> Result<DesktopAttachmentKind, String> {
    let r = &stored.description.drawing;
    if a.kind == AttachmentKind::Image {
        if a.page.is_some() || a.scale.is_some() || a.units.is_some() {
            return Err("Drawing options cannot be applied to an image.".into());
        }
        return Ok(DesktopAttachmentKind::Image);
    }
    if !derived_text {
        return Err("Approve local derived drawing observations for the selected model; the original file remains local.".into());
    }
    match a.kind {
        AttachmentKind::Pdf => {
            if a.units.is_some() {
                return Err("PDF accepts page and optional nominal scale, not DWG units.".into());
            }
            let page = a
                .page
                .or_else(|| (r.page_count == Some(1)).then_some(1))
                .filter(|p| *p > 0 && r.page_count.is_none_or(|n| *p <= n))
                .ok_or_else(|| "Select a valid original PDF page.".to_owned())?;
            let scale = a.scale;
            if scale.is_some_and(|n| !(1..=100000).contains(&n)) {
                return Err("PDF scale must be a positive 1:N nominal denominator.".into());
            }
            let (cairo, cairo_sha) = c
                .pdf_cairo
                .clone()
                .zip(c.pdf_cairo_sha256.clone())
                .ok_or_else(|| "Trusted PDF vector tool not configured.".to_owned())?;
            let (text, text_sha) = c
                .pdf_text
                .clone()
                .zip(c.pdf_text_sha256.clone())
                .ok_or_else(|| "Trusted PDF text tool not configured.".to_owned())?;
            Ok(DesktopAttachmentKind::PdfPage(DesktopPdfPageOptions {
                page,
                scale,
                allow_derived_text: true,
                cairo,
                cairo_sha,
                text,
                text_sha,
            }))
        }
        AttachmentKind::Dwg | AttachmentKind::Dxf => {
            if a.page.is_some() || a.scale.is_some() {
                return Err("DWG/DXF uses original declared units, not PDF page/scale.".into());
            }
            let declared = r
                .source_units
                .as_deref()
                .ok_or_else(|| "Native DWG/DXF source recognition unavailable.".to_owned())?;
            let explicit_units = if declared == "Unitless" {
                if a.units.is_none() && dwg_architecture && a.kind == AttachmentKind::Dwg {
                    // The approved derived visual route may model a nominal concept
                    // in unknown units. Never silently assume a physical source scale.
                    None
                } else {
                    Some(
                        a.units
                            .as_ref()
                            .filter(|u| matches!(u.as_str(), "mm" | "cm" | "m" | "in" | "ft"))
                            .ok_or_else(|| {
                                "Unitless DWG/DXF: choose physical source units.".to_owned()
                            })?
                            .clone(),
                    )
                }
            } else {
                if a.units.is_some() {
                    return Err("DWG/DXF has declared units; no implicit override.".into());
                }
                None
            };
            if a.kind == AttachmentKind::Dxf {
                Ok(DesktopAttachmentKind::DxfReference(
                    DesktopDxfReferenceOptions {
                        explicit_units,
                        allow_derived_text: true,
                    },
                ))
            } else {
                Ok(DesktopAttachmentKind::DwgReference(
                    DesktopDwgReferenceOptions {
                        explicit_units,
                        allow_derived_text: true,
                    },
                ))
            }
        }
        _ => {
            Err("Selected drawing format does not have an embedded AI reference route yet.".into())
        }
    }
}
