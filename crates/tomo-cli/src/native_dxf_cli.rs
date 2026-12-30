//! Source-level native curve inspection and atomic geometry-only import.
use super::ToolArgs;
use crate::exact_io::{publish_new, read_limited_bytes, MAX_EXACT_READ_BYTES, MAX_NATIVE_CHECKPOINT_BYTES};
use crate::scene::CliResult;
use serde::{Serialize, ser::{SerializeMap, SerializeSeq, Error as _}};
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_candidate::{prepare_dxf_attributed_review_local_decoded, prepare_reviewed_dxf_local_decoded, prepare_reviewed_dxf_with_source_evidence_local_decoded, ReviewedDxfCandidate, ReviewedDxfSourceEvidence},
    exact_dxf_profile::{inspect_exact_dxf_geometry_local, read_exact_dxf_geometry_local, decode_local_dxf, decode_local_dxf_evidence, LocalDxfText, LocalDxfEvidence},
    CadUnits,
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};
pub(super) fn units(s: &str) -> CliResult<ExactDxfUnitPolicy> {
    Ok(match s {
        "declared" => ExactDxfUnitPolicy::RequireInsunits,
        "mm" => ExactDxfUnitPolicy::Explicit(CadUnits::Millimeters),
        "cm" => ExactDxfUnitPolicy::Explicit(CadUnits::Centimeters),
        "m" => ExactDxfUnitPolicy::Explicit(CadUnits::Meters),
        "in" => ExactDxfUnitPolicy::Explicit(CadUnits::Inches),
        "ft" => ExactDxfUnitPolicy::Explicit(CadUnits::Feet),
        _ => return Err("units must be declared|mm|cm|m|in|ft".into()),
    })
}
// Native local file source capacity is independent of small paged responses.
// Full local receipts and bundles have their own larger carrier limits.
pub(super) const MAX_DXF_INSPECTION_SOURCE_BYTES: usize =
    tomo_cad::exact_dxf_profile::MAX_EXACT_DXF_SOURCE_BYTES;
// Source-only CAD2BIM reads a regular file in chunks, with fallible
// allocation instead of the strict editable input's fixed byte ceiling.
pub(super) fn read_source_evidence_bytes(path: &Path) -> CliResult<Vec<u8>> {
    use std::{fs::File, io::Read};
    let mut file = File::open(path).map_err(|e| format!("cannot open DXF source: {e}"))?;
    if !file.metadata().map_err(|e| format!("cannot describe DXF source: {e}"))?.is_file() {
        return Err("DXF source must be a regular file".into());
    }
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut chunk).map_err(|e| format!("cannot read DXF source: {e}"))?;
        if n == 0 { break; }
        bytes.try_reserve(n).map_err(|_| "DXF source allocation failed")?;
        bytes.extend_from_slice(&chunk[..n]);
    }
    Ok(bytes)
}
const MAX_LOCAL_DXF_RECEIPT_BYTES: usize = 256 * 1024 * 1024;
const MAX_LOCAL_DXF_BUNDLE_BYTES: usize = 512 * 1024 * 1024;

pub(super) fn raw_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn attach_legacy_identity(value: &mut Value, source: &LocalDxfText<'_>) {
    if source.is_transcoded() {
        value["source_bytes"] = json!(source.original_bytes().len());
        value["source_encoding"] = json!(source.source_encoding());
        if value.get("source_sha256").is_none() {
            value["source_sha256"] = json!(raw_sha256(source.original_bytes()));
        }
    }
}


// Evidence decoding is intentionally separate from strict local import.
// Preserve the clean-source packet wire unchanged; mixed encodings are
// explicit, and original byte identity always comes from the raw input.
pub(super) fn attach_evidence_identity(value: &mut Value, source: &LocalDxfEvidence<'_>) {
    if source.is_transcoded() {
        value["source_bytes"] = json!(source.original_bytes().len());
        value["source_encoding"] = json!(source.source_encoding());
        if value.get("source_sha256").is_none() {
            value["source_sha256"] = json!(raw_sha256(source.original_bytes()));
        }
    }
    if source.legacy_decoded_text_count() != 0 || source.lossy_text_count() != 0 {
        value["legacy_decoded_text_count"] = json!(source.legacy_decoded_text_count());
        value["lossy_text_count"] = json!(source.lossy_text_count());
        value["uncertified_text_count"] = json!(source.uncertified_text_count());
        value["text_decode_policy"] = json!("local_evidence_text_only");
    }
}


pub(crate) fn inspect(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units", "--record-offset", "--curve-offset", "--limit"],
        &[],
        "kernel dxf-inspect-exact <drawing.dxf> [--units declared|mm|cm|m|in|ft] [--record-offset N --curve-offset N --limit N]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let paged = a.flag("--record-offset") || a.flag("--curve-offset") || a.flag("--limit");
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let source = decode_local_dxf(&bytes).map_err(|e| e.to_string())?;
    let r = inspect_exact_dxf_geometry_local(&source, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    let mut result = if paged {
        let offset = |name| a.get(name,"0").parse::<usize>().map_err(|_|"invalid DXF page offset");
        let ro = offset("--record-offset")?;
        let co = offset("--curve-offset")?;
        let limit = a.get("--limit","128").parse::<usize>().map_err(|_|"invalid DXF page limit")?;
        geometry_page(&r, ro, co, limit, "exact_curve_geometry")?
    } else {
        json!({"inspection_only":true,"profile":"exact_curve_geometry","report":r})
    };
    attach_legacy_identity(&mut result, &source);
    crate::write_json_line(DxfLocalOutput::counting(if paged { MAX_EXACT_READ_BYTES } else { MAX_LOCAL_DXF_RECEIPT_BYTES }), &result)
        .map_err(|_| "DXF diagnostic output exceeds carrier budget; use dxf-prepare-source-pages or a smaller page")?;
    Ok(result)
}
fn geometry_page(
    r: &tomo_cad::exact_dxf_profile::ExactDxfProfileReport,
    ro: usize,
    co: usize,
    limit: usize,
    profile: &str,
) -> CliResult<Value> {
        let nr = r.source_records.len();
        let nc = r.curves.len();
        if !(1..=256).contains(&limit) || ro > nr || co > nc {
            return Err("invalid DXF inspection page".into());
        }
        let records = &r.source_records[ro..ro.saturating_add(limit).min(nr)];
        let curves = &r.curves[co..co.saturating_add(limit).min(nc)];
        let page = |offset:usize, returned:usize, total:usize| json!({
            "offset":offset,"limit":limit,"returned":returned,"eligible":total,
            "next_offset":(offset+returned<total).then_some(offset+returned)
        });
        Ok(json!({"schema":"tomo.dxf-exact-inspection-page/1","inspection_only":true,"profile":profile,
            "whole_report_returned":ro==0 && co==0 && records.len()==nr && curves.len()==nc,
            "source_record_page":page(ro,records.len(),nr),"curve_page":page(co,curves.len(),nc),
            "report":{"source_insunits":r.source_insunits,"resolved_units":r.resolved_units,
                "metres_per_source_unit":r.metres_per_source_unit,"complete":r.complete,
                "source_records":records,"curves":curves,"unreferenced_block_count":r.unreferenced_blocks.len()}}))
}

/// Publish source evidence, not geometry import. The immutable source bytes
/// share bounded source framing while retaining independent native evidence traversals.
pub(crate) fn prepare_source_pages(args: &[String]) -> CliResult<Value> {
    use tomo_cad::exact_dxf_profile::inspect_exact_dxf_source_pages_evidence;
    let a = ToolArgs::new(
        args,
        &["--units", "--out", "--limit", "--expect-source-sha256"],
        &["--include-ordinary-attributed"],
        "kernel dxf-prepare-source-pages <drawing.dxf> --out NEW_DIRECTORY [--units declared|mm|cm|m|in|ft] [--limit N] [--expect-source-sha256 HEX] [--include-ordinary-attributed]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let out = Path::new(a.required("--out")?);
    let limit = a.get("--limit", "256").parse::<usize>().map_err(|_| "invalid DXF page limit")?;
    if !(1..=256).contains(&limit) {
        return Err("invalid DXF page limit".into());
    }
    let bytes = read_source_evidence_bytes(a.path)?;
    let source = decode_local_dxf_evidence(&bytes).map_err(|e| e.to_string())?;
    let source_sha256 = raw_sha256(&bytes);
    if a.flag("--expect-source-sha256") && source_sha256 != a.required("--expect-source-sha256")? {
        return Err("DXF source SHA256 mismatch".into());
    }
    let policy = units(a.get("--units", "declared"))?;
    let source_occurrence_geometry=a.flag("--include-ordinary-attributed");
    let (geometry,mut labels)=inspect_exact_dxf_source_pages_evidence(&source,policy,source_occurrence_geometry)
        .map_err(|e|e.to_string())?;
    let profile=if source_occurrence_geometry {"source_occurrence_geometry"} else {"exact_curve_geometry"};
    let nr = geometry.source_records.len();
    let nc = geometry.curves.len();
    let nl = labels.eligible;
    // Source identity and both traversal reports are validated before any publication.
    // Keep only the current encoded page; the manifest is the sole commit marker.
    crate::arch_paths::reserve_packet_directory(out).map_err(|e|e.to_string())?;
    let mut geometry_pages = Vec::new();
    let mut label_pages = Vec::new();
    let mut packet_bytes = 0usize;
    let mut add = |name: String, page: Value| -> CliResult<Value> {
        let data = serde_json::to_vec(&page).map_err(|e| e.to_string())?;
        let sha = raw_sha256(&data);
        packet_bytes = packet_bytes.checked_add(data.len()).ok_or("DXF packet byte count overflow")?;
        let entry = json!({"relative_path":name,"sha256":sha,"bytes":data.len()});
        crate::arch_paths::publish_packet_part(out, &name, &data).map_err(|e|e.to_string())?;
        Ok(entry)
    };
    for offset in (0..nr.max(nc).max(1)).step_by(limit) {
        let ro = offset.min(nr);
        let co = offset.min(nc);
        let page = geometry_page(&geometry, ro, co, limit, profile)?;
        let mut entry = add(format!("geometry-{:06}.json",geometry_pages.len()), page)?;
        entry["record_offset"] = json!(ro);
        entry["curve_offset"] = json!(co);
        geometry_pages.push(entry);
    }
    let mut rows = std::mem::take(&mut labels.rows).into_iter();
    for offset in (0..nl.max(1)).step_by(limit) {
        let end = (offset + limit).min(nl);
        labels.page_offset = offset;
        labels.page_limit = limit;
        labels.next_offset = (end < nl).then_some(end);
        labels.rows = rows.by_ref().take(end-offset).collect();
        let page = serde_json::to_value(&labels).map_err(|e| e.to_string())?;
        let mut entry = add(format!("labels-{:06}.json",label_pages.len()), page)?;
        entry["offset"] = json!(offset);
        label_pages.push(entry);
    }
    let mut index = json!({
        "schema":"tomo.dxf-source-pages/1", "inspection_only":true,
        "profile":profile,"source_occurrence_geometry":source_occurrence_geometry,
        "source_sha256":source_sha256, "source_bytes":bytes.len(),
        "source_insunits":geometry.source_insunits, "resolved_units":geometry.resolved_units,
        "metres_per_source_unit":geometry.metres_per_source_unit, "complete_geometry":geometry.complete,
        "source_record_count":nr,"curve_count":nc,"label_count":nl,
        "unreferenced_block_count":geometry.unreferenced_blocks.len(),
        "omitted_or_unexpanded_label_branches":labels.omitted_or_unexpanded_branches,
        "page_limit":limit, "page_bytes":packet_bytes,
        "geometry_pages":geometry_pages,"label_pages":label_pages
    });
    attach_evidence_identity(&mut index, &source);
    let manifest = serde_json::to_vec(&index).map_err(|e| e.to_string())?;
    let manifest_sha256=raw_sha256(&manifest);
    crate::arch_paths::publish_packet_part(out, "index.json", &manifest).map_err(|e|e.to_string())?;
    let mut result = json!({"schema":"tomo.dxf-source-pages-result/1","inspection_only":true,
        "profile":profile,"source_occurrence_geometry":source_occurrence_geometry,
        "source_sha256":source_sha256,"index_sha256":manifest_sha256,"index":"index.json",
        "source_record_count":nr,"curve_count":nc,"label_count":nl,
        "geometry_page_count":geometry_pages.len(),"label_page_count":label_pages.len(),
        "page_bytes":packet_bytes});
    attach_evidence_identity(&mut result, &source);
    Ok(result)
}

pub(crate) fn label_locators(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units", "--offset", "--limit"],
        &[],
        "kernel dxf-label-locators <drawing.dxf> [--units declared|mm|cm|m|in|ft] [--offset N --limit N]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let bytes = read_source_evidence_bytes(a.path)?;
    let source = decode_local_dxf_evidence(&bytes).map_err(|e| e.to_string())?;
    let offset = a.get("--offset", "0").parse::<usize>().map_err(|_| "invalid label offset")?;
    let limit = a.get("--limit", "128").parse::<usize>().map_err(|_| "invalid label limit")?;
    let result = tomo_cad::exact_dxf_profile::label_locator::inspect_dxf_label_locators_evidence(
        &source, units(a.get("--units", "declared"))?, offset, limit,
    ).map_err(|e| e.to_string())?;
    let mut result = serde_json::to_value(result).map_err(|e| e.to_string())?;
    attach_evidence_identity(&mut result, &source);
    if serde_json::to_vec(&result).map_err(|e| e.to_string())?.len() > MAX_EXACT_READ_BYTES {
        return Err("DXF label page exceeds response budget; request fewer rows".into());
    }
    Ok(result)
}

pub(crate) fn source_audit(args: &[String]) -> CliResult<Value> {
    use tomo_cad::exact_dxf_profile::source_audit::{
        inspect_dxf_source_audit_local, inspect_dxf_source_audit_page_local,
        paper_space::{inspect_paper_space_local, inspect_paper_space_page_local},
    };
    let a = ToolArgs::new(
        args,
        &["--units", "--offset", "--limit", "--expect-source-sha256"],
        &["--paper-space"],
        "kernel dxf-source-audit <drawing.dxf> [--paper-space] [--units declared|mm|cm|m|in|ft] [--offset N --limit N --expect-source-sha256 HEX]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let source = decode_local_dxf(&bytes).map_err(|e| e.to_string())?;
    let policy = units(a.get("--units", "declared"))?;
    let paper = a.flag("--paper-space");
    let paged = a.flag("--offset") || a.flag("--limit");
    let source_sha256 = (paged || a.flag("--expect-source-sha256"))
        .then(|| raw_sha256(&bytes));
    if a.flag("--expect-source-sha256")
        && source_sha256.as_deref() != Some(a.required("--expect-source-sha256")?)
    {
        return Err("DXF source SHA-256 mismatch".into());
    }
    let mut result = if paged {
        let offset = a.get("--offset", "0").parse::<usize>()
            .map_err(|_| "invalid source audit offset")?;
        let limit = a.get("--limit", "128").parse::<usize>()
            .map_err(|_| "invalid source audit limit")?;
        if paper {
            serde_json::to_value(
                inspect_paper_space_page_local(&source, policy, offset, limit).map_err(|e| e.to_string())?,
            )
        } else {
            serde_json::to_value(
                inspect_dxf_source_audit_page_local(&source, policy, offset, limit)
                    .map_err(|e| e.to_string())?,
            )
        }
    } else if paper {
        serde_json::to_value(inspect_paper_space_local(&source, policy).map_err(|e| e.to_string())?)
    } else {
        serde_json::to_value(inspect_dxf_source_audit_local(&source, policy).map_err(|e| e.to_string())?)
    }.map_err(|e| e.to_string())?;
    if paged {
        result["source_sha256"] = json!(source_sha256);
    }
    attach_legacy_identity(&mut result, &source);
    // Count the actual pretty stdout before exposing any partial report.
    // Bounded response packets do not limit the whole drawing's evidence.
    crate::write_json_line(OutputBudget(8 * 1024 * 1024), &result).map_err(|e| {
        format!("{e}; request fewer rows with --offset and --limit")
    })?;
    Ok(result)
}
struct OutputBudget(usize);
impl std::io::Write for OutputBudget {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.checked_sub(bytes.len())
            .ok_or_else(|| std::io::Error::other("DXF source audit output exceeds budget"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

const REVIEWED_EVIDENCE_SCHEMA: &str = "tomo.dxf-reviewed-import/2";
const ATTRIBUTED_REVIEW_SCHEMA: &str = "tomo.dxf-attributed-review/1";

#[derive(Copy, Clone, PartialEq, Eq)]
enum ReviewMode {
    GeometryOnly,
    SourceEvidence,
    Attributed,
}
pub(crate) fn inspect_attributed_review(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(args, &["--units"], &[],
        "kernel dxf-inspect-attributed-review <drawing.dxf> [--units declared|mm|cm|m|in|ft]")?;
    if crate::scene::extension(a.path) != "dxf" { return Err("native .dxf input required".into()); }
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let source = decode_local_dxf(&bytes).map_err(|e| e.to_string())?;
    let (report, excluded_blocks, source_audit) =
        tomo_cad::exact_dxf_profile::source_audit::inspect_reviewed_attributed_with_source_evidence_local(
            &source, units(a.get("--units", "declared"))?,
        ).map_err(|e| e.to_string())?;
    let mut result = json!({
        "schema":"tomo.dxf-attributed-inspection/1",
        "inspection_only":true,
        "native_geometry_profile":"attributed_insert_cardinal_v1",
        "review_candidate_only":true,
        "complete_drawing":false,
        "project_committed":false,
        "diagnostic":{"inspection_only":true,"profile":"exact_curve_geometry","report":report},
        "source_audit":source_audit,
        "excluded_blocks":excluded_blocks
    });
    attach_legacy_identity(&mut result, &source);
    crate::write_json_line(DxfLocalOutput::counting(MAX_LOCAL_DXF_RECEIPT_BYTES), &result)
        .map_err(|_| "attributed DXF diagnostic output exceeds carrier budget; use the local review bundle")?;
    Ok(result)
}
pub(crate) fn attributed_review(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(args, &["--units", "--out"], &[],
        "kernel dxf-prepare-attributed-review <drawing.dxf> --out NEW.json [--units declared|mm|cm|m|in|ft]")?;
    if crate::scene::extension(a.path) != "dxf" { return Err("native .dxf input required".into()); }
    let out = Path::new(a.required("--out")?);
    if crate::scene::extension(out) != "json" { return Err("attributed DXF review bundle must end in .json".into()); }
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let source = decode_local_dxf(&bytes).map_err(|e| e.to_string())?;
    publish_reviewed(&source, units(a.get("--units", "declared"))?, out, ReviewMode::Attributed)
}


pub(crate) fn import(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units", "--checkpoint-out", "--reviewed-partial-out"],
        &["--with-source-evidence"],
        "kernel dxf-import-exact <drawing.dxf> (--checkpoint-out NEW.json | --reviewed-partial-out NEW.json [--with-source-evidence]) [--units declared|mm|cm|m|in|ft]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let reviewed = a.flag("--reviewed-partial-out");
    let source_evidence=a.flag("--with-source-evidence");
    if source_evidence&&!reviewed{return Err("--with-source-evidence requires explicitly reviewed partial output".into());}
    if reviewed && a.flag("--checkpoint-out") {
        return Err("--checkpoint-out and --reviewed-partial-out are mutually exclusive".into());
    }
    let out = Path::new(a.required(if reviewed {
        "--reviewed-partial-out"
    } else {
        "--checkpoint-out"
    })?);
    if crate::scene::extension(out) != "json" {
        return Err(if reviewed {
            "reviewed partial DXF bundle must end in .json"
        } else {
            "exact checkpoint must end in .json"
        }
        .into());
    }
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let source = decode_local_dxf(&bytes).map_err(|e| e.to_string())?;
    let units = units(a.get("--units", "declared"))?;
    if reviewed {
        return publish_reviewed(&source, units, out, if source_evidence { ReviewMode::SourceEvidence } else { ReviewMode::GeometryOnly });
    }

    let report = read_exact_dxf_geometry_local(&source, units).map_err(|e| e.to_string())?;
    let mut entities = Vec::new();
    let mut ids = Vec::new();
    for c in &report.curves {
        if matches!(c.curve, Curve3D::Ellipse { .. }) {
            // Preserve strict behavior for otherwise-certifiable ellipses.
            return Err("exact ellipse session representation unavailable; inspect report retains original support/domain".into());
        }
        let id = EntityIdV2(format!("dxf-{}-{}", c.source_record, c.segment));
        ids.push(json!({"entity":id,"source_record":c.source_record,"segment":c.segment}));
        entities.push(KernelEntityV2::Curve {
            id,
            curve: c.curve.clone(),
        });
    }
    if entities.is_empty() {
        return Err("no admitted exact curves".into());
    }
    let mut session = KernelSessionV2::new("native-dxf").map_err(|e| e.to_string())?;
    session
        .import_entities_atomic_at(0, entities)
        .map_err(|e| e.to_string())?;
    let cp = session
        .export_checkpoint_json()
        .map_err(|e| e.to_string())?;
    if cp.len() > MAX_NATIVE_CHECKPOINT_BYTES {
        return Err("DXF checkpoint exceeds output budget".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("native-dxf-cold", &cp)
        .map_err(|e| e.to_string())?;
    if cold.entities().ne(session.entities())
        || cold.export_checkpoint_json().map_err(|e| e.to_string())? != cp
    {
        return Err("DXF strict cold checkpoint mismatch".into());
    }
    let mut result = json!({"ok":true,"geometry_only":true,"revision":session.revision(),"checkpoint_out":out,"source_records":report.source_records,"source_insunits":report.source_insunits,"resolved_units":report.resolved_units,"entity_ids":ids,"unreferenced_blocks":report.unreferenced_blocks});
    attach_legacy_identity(&mut result, &source);
    crate::write_json_line(DxfLocalOutput::counting(MAX_LOCAL_DXF_RECEIPT_BYTES), &result)
        .map_err(|_| "DXF import receipt exceeds local carrier budget")?;
    publish_new(out, cp.as_bytes())?;
    Ok(result)
}

fn publish_reviewed(
    source: &LocalDxfText<'_>,
    units: ExactDxfUnitPolicy,
    out: &Path,
    mode: ReviewMode,
) -> CliResult<Value> {
    let evidence = match mode {
        ReviewMode::Attributed => Some(prepare_dxf_attributed_review_local_decoded(source, units).map_err(|e| e.to_string())?),
        ReviewMode::SourceEvidence => Some(prepare_reviewed_dxf_with_source_evidence_local_decoded(source, units).map_err(|e| e.to_string())?),
        ReviewMode::GeometryOnly => None,
    };
    let candidate;
    let (geometry, schema) = match &evidence {
        Some(evidence) => (&evidence.candidate, if mode == ReviewMode::Attributed { ATTRIBUTED_REVIEW_SCHEMA } else { REVIEWED_EVIDENCE_SCHEMA }),
        None => {
            candidate = prepare_reviewed_dxf_local_decoded(source, units).map_err(|e| e.to_string())?;
            (&candidate, candidate.schema)
        }
    };
    let schema = match (source.is_transcoded(), mode) {
        (true, ReviewMode::Attributed) => "tomo.dxf-attributed-review/2",
        (true, ReviewMode::SourceEvidence) => "tomo.dxf-reviewed-import/3",
        _ => schema,
    };
    let mut result = json!({
        "ok": true, "schema": schema, "reviewed_partial_out": out,
        "geometry_only": geometry.geometry_only, "complete_drawing": geometry.complete_drawing,
        "revision": geometry.revision, "source_records": geometry.source_records.len(),
        "omitted_source_records": geometry.source_records.iter().filter(|row| row.reason.is_some()).count(),
        "omitted_session_segments": geometry.session_omissions.len(),
        "admitted_segments": geometry.entity_ids.len(),
        "excluded_block_records": geometry.excluded_blocks.iter().map(|block| block.records.len()).sum::<usize>(),
    });
    if mode == ReviewMode::Attributed {
        result["review_candidate_only"] = json!(true);
        result["project_committed"] = json!(false);
        result["user_confirmation_required"] = json!(true);
        result["native_geometry_profile"] = json!("attributed_insert_cardinal_v1");
    }
    attach_legacy_identity(&mut result, source);
    // Write from borrowed native evidence straight to an atomic sibling file.
    // A 96 MiB source no longer creates a duplicate Value plus a complete JSON Vec.
    crate::arch_paths::publish_new_file_with(out, |file| {
        let mut writer = std::io::BufWriter::new(file);
        let mut bounded = DxfLocalOutput { remaining: MAX_LOCAL_DXF_BUNDLE_BYTES, writer: &mut writer };
        let written = serde_json::to_writer(&mut bounded, &LocalReviewBundle {
            geometry, evidence: evidence.as_ref(), schema, attributed: mode == ReviewMode::Attributed
        });
        written.map_err(std::io::Error::other)?;
        std::io::Write::flush(&mut writer)
    }).map_err(crate::arch_paths::publication_message)?;
    Ok(result)
}

struct DxfLocalOutput<W> {
    remaining: usize,
    writer: W,
}
impl DxfLocalOutput<std::io::Sink> {
    fn counting(remaining: usize) -> Self {
        Self { remaining, writer: std::io::sink() }
    }
}
impl<W: std::io::Write> std::io::Write for DxfLocalOutput<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.remaining {
            return Err(std::io::Error::other("DXF local output exceeds carrier budget"));
        }
        let n = self.writer.write(bytes)?;
        self.remaining -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> { self.writer.flush() }
}

/// Keep historical serde_json::Value canonical key order without cloning
/// the source, checkpoint or complete inventory tree. Canonicalize one row
/// at a time so large reviewed drawings preserve the existing wire contract.
struct CanonicalRows<'a, T>(&'a [T]);
impl<T: Serialize> Serialize for CanonicalRows<'_, T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut rows = serializer.serialize_seq(Some(self.0.len()))?;
        for row in self.0 {
            let canonical = serde_json::to_value(row).map_err(S::Error::custom)?;
            rows.serialize_element(&canonical)?;
        }
        rows.end()
    }
}

struct CanonicalAudit<'a>(&'a tomo_cad::exact_dxf_profile::source_audit::DxfSourceAuditV1);
impl Serialize for CanonicalAudit<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let a = self.0;
        let mut m = serializer.serialize_map(None)?;
        m.serialize_entry("attributed_root_inserts", &CanonicalRows(&a.attributed_root_inserts))?;
        m.serialize_entry("coverage", &a.coverage)?;
        m.serialize_entry("exact_omitted", &a.exact_omitted)?;
        m.serialize_entry("exact_profile_complete", &a.exact_profile_complete)?;
        m.serialize_entry("metres_per_source_unit", &a.metres_per_source_unit)?;
        m.serialize_entry("other_model_seqend_count", &a.other_model_seqend_count)?;
        m.serialize_entry("reachable_model_annotations", &CanonicalRows(&a.reachable_model_annotations))?;
        m.serialize_entry("resolved_units", &a.resolved_units)?;
        m.serialize_entry("schema", &a.schema)?;
        m.serialize_entry("source_bytes", &a.source_bytes)?;
        m.serialize_entry("source_insunits", &a.source_insunits)?;
        m.end()
    }
}

/// Stream original bytes as a JSON string without allocating another complete source buffer.
struct RawBase64<'a>(&'a [u8]);
impl Serialize for RawBase64<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
impl std::fmt::Display for RawBase64<'_> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut buffer = [0u8; 4096];
        for block in self.0.chunks(3072) {
            for (i, bytes) in block.chunks(3).enumerate() {
                let a = bytes[0];
                let b = *bytes.get(1).unwrap_or(&0);
                let c = *bytes.get(2).unwrap_or(&0);
                buffer[4*i] = DIGITS[(a >> 2) as usize];
                buffer[4*i+1] = DIGITS[(((a & 3) << 4) | (b >> 4)) as usize];
                buffer[4*i+2] = if bytes.len() >= 2 { DIGITS[(((b & 15) << 2) | (c >> 6)) as usize] } else { b'=' };
                buffer[4*i+3] = if bytes.len() == 3 { DIGITS[(c & 63) as usize] } else { b'=' };
            }
            out.write_str(std::str::from_utf8(&buffer[..4 * block.len().div_ceil(3)]).map_err(|_| std::fmt::Error)?)?;
        }
        Ok(())
    }
}

struct LocalReviewBundle<'a, 'source> {
    geometry: &'a ReviewedDxfCandidate,
    evidence: Option<&'a ReviewedDxfSourceEvidence<'source>>,
    schema: &'a str,
    attributed: bool,
}
impl Serialize for LocalReviewBundle<'_, '_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let g = self.geometry;
        let mut m = serializer.serialize_map(None)?;
        m.serialize_entry("checkpoint", &g.checkpoint)?;
        m.serialize_entry("complete_drawing", &g.complete_drawing)?;
        m.serialize_entry("entity_ids", &CanonicalRows(&g.entity_ids))?;
        m.serialize_entry("exact_profile_complete", &g.exact_profile_complete)?;
        if let Some(e) = self.evidence {
            m.serialize_entry("exact_traversal_complete", &e.exact_traversal_complete)?;
        }
        m.serialize_entry("excluded_blocks", &CanonicalRows(&g.excluded_blocks))?;
        m.serialize_entry("geometry_only", &g.geometry_only)?;
        m.serialize_entry("metres_per_source_unit", &g.metres_per_source_unit)?;
        if self.attributed {
            m.serialize_entry("native_geometry_profile", "attributed_insert_cardinal_v1")?;
        }
        if self.evidence.is_some() {
            m.serialize_entry("native_session_segments_complete", &g.session_omissions.is_empty())?;
        }
        if self.attributed {
            m.serialize_entry("project_committed", &false)?;
        }
        m.serialize_entry("resolved_units", &g.resolved_units)?;
        if self.attributed {
            m.serialize_entry("review_candidate_only", &true)?;
        }
        m.serialize_entry("revision", &g.revision)?;
        m.serialize_entry("schema", self.schema)?;
        m.serialize_entry("session_omissions", &CanonicalRows(&g.session_omissions))?;
        if let Some(e) = self.evidence {
            m.serialize_entry("source_audit", &CanonicalAudit(&e.source_audit))?;
            m.serialize_entry("source_bindings", &CanonicalRows(&e.source_bindings))?;
        }
        m.serialize_entry("source_bytes", &g.source_bytes)?;
        let legacy = self.evidence.filter(|e| e.source_transcoded);
        if let Some(e) = legacy {
            m.serialize_entry("source_encoding", e.source_encoding)?;
            m.serialize_entry("source_identity", "original_bytes_preserved_with_explicit_codepage_decode")?;
        } else if self.evidence.is_some() {
            m.serialize_entry("source_identity", "original_utf8_bytes_preserved_local_bundle")?;
        }
        m.serialize_entry("source_insunits", &g.source_insunits)?;
        if let Some(e) = legacy {
            m.serialize_entry("source_original_base64", &RawBase64(e.original_source_bytes))?;
        }
        m.serialize_entry("source_records", &CanonicalRows(&g.source_records))?;
        m.serialize_entry("source_scope", &g.source_scope)?;
        if let Some(e) = legacy {
            m.serialize_entry("source_sha256", &raw_sha256(e.original_source_bytes))?;
            m.serialize_entry("source_text_utf8", e.source_utf8)?;
        } else if let Some(e) = self.evidence {
            m.serialize_entry("source_utf8", e.source_utf8)?;
        }
        m.serialize_entry("unreferenced_blocks", &g.unreferenced_blocks)?;
        if self.attributed {
            m.serialize_entry("user_confirmation_required", &true)?;
        }
        m.end()
    }
}

#[cfg(test)]
mod carrier_tests {
    use super::*;
    #[test]
    fn streamed_dxf_candidate_preserves_canonical_value_wire() {
        let input = b"0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n5\nA0\n8\n0\n10\n1\n20\n2\n11\n3\n21\n4\n0\nTEXT\n5\nB0\n8\n0\n10\n1\n20\n1\n40\n1\n1\nRoom\n0\nENDSEC\n0\nEOF\n";
        let e = tomo_cad::exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence_local_file(input, ExactDxfUnitPolicy::RequireInsunits).unwrap();
        let g = &e.candidate;
        let geometry = LocalReviewBundle {geometry:g,evidence:None,schema:g.schema,attributed:false};
        assert_eq!(serde_json::to_vec(&geometry).unwrap(),serde_json::to_vec(&serde_json::to_value(g).unwrap()).unwrap());
        let mut expected = serde_json::to_value(g).unwrap();
        expected["schema"] = json!(REVIEWED_EVIDENCE_SCHEMA);
        expected["source_utf8"] = json!(e.source_utf8);
        expected["source_identity"] = json!("original_utf8_bytes_preserved_local_bundle");
        expected["source_audit"] = json!(e.source_audit);
        expected["exact_traversal_complete"] = json!(e.exact_traversal_complete);
        expected["native_session_segments_complete"] = json!(g.session_omissions.is_empty());
        expected["source_bindings"] = json!(e.source_bindings);
        let evidence = LocalReviewBundle {geometry:g,evidence:Some(&e),schema:REVIEWED_EVIDENCE_SCHEMA,attributed:false};
        assert_eq!(serde_json::to_vec(&evidence).unwrap(),serde_json::to_vec(&expected).unwrap());
    }
}
