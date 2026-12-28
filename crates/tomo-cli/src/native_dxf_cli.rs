//! Source-level native curve inspection and atomic geometry-only import.
use super::ToolArgs;
use crate::exact_io::{publish_new, read_limited_bytes, MAX_EXACT_READ_BYTES};
use crate::scene::CliResult;
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_candidate::{prepare_dxf_attributed_review, prepare_reviewed_dxf, prepare_reviewed_dxf_with_source_evidence},
    exact_dxf_profile::{inspect_exact_dxf_geometry, read_exact_dxf_geometry},
    CadUnits,
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};
fn units(s: &str) -> CliResult<ExactDxfUnitPolicy> {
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
// The exact DXF profile already admits up to 32 MiB; retain its separate
// record/geometry bounds and do not enlarge ordinary diagnostic JSON.
const MAX_DXF_INSPECTION_SOURCE_BYTES: usize = 32 * 1024 * 1024;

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
    let bytes = read_limited_bytes(a.path, if paged { MAX_DXF_INSPECTION_SOURCE_BYTES } else { MAX_EXACT_READ_BYTES })?;
    let r = inspect_exact_dxf_geometry(&bytes, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    let result = if paged {
        let offset = |name| a.get(name,"0").parse::<usize>().map_err(|_|"invalid DXF page offset");
        let ro = offset("--record-offset")?;
        let co = offset("--curve-offset")?;
        let limit = a.get("--limit","128").parse::<usize>().map_err(|_|"invalid DXF page limit")?;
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
        json!({"schema":"tomo.dxf-exact-inspection-page/1","inspection_only":true,"profile":"exact_curve_geometry",
            "whole_report_returned":ro==0 && co==0 && records.len()==nr && curves.len()==nc,
            "source_record_page":page(ro,records.len(),nr),"curve_page":page(co,curves.len(),nc),
            "report":{"source_insunits":r.source_insunits,"resolved_units":r.resolved_units,
                "metres_per_source_unit":r.metres_per_source_unit,"complete":r.complete,
                "source_records":records,"curves":curves,"unreferenced_block_count":r.unreferenced_blocks.len()}})
    } else {
        json!({"inspection_only":true,"profile":"exact_curve_geometry","report":r})
    };
    if serde_json::to_vec(&result)
        .map_err(|e| e.to_string())?
        .len()
        > MAX_EXACT_READ_BYTES
    {
        return Err("DXF diagnostic report exceeds budget".into());
    }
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
    let source = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let offset = a.get("--offset", "0").parse::<usize>().map_err(|_| "invalid label offset")?;
    let limit = a.get("--limit", "128").parse::<usize>().map_err(|_| "invalid label limit")?;
    let result = tomo_cad::exact_dxf_profile::label_locator::inspect_dxf_label_locators(
        &source, units(a.get("--units", "declared"))?, offset, limit,
    ).map_err(|e| e.to_string())?;
    let result = serde_json::to_value(result).map_err(|e| e.to_string())?;
    if serde_json::to_vec(&result).map_err(|e| e.to_string())?.len() > MAX_EXACT_READ_BYTES {
        return Err("DXF label page exceeds response budget; request fewer rows".into());
    }
    Ok(result)
}

pub(crate) fn source_audit(args: &[String]) -> CliResult<Value> {
    use tomo_cad::exact_dxf_profile::source_audit::{
        inspect_dxf_source_audit, paper_space::inspect_paper_space,
    };
    let a = ToolArgs::new(
        args,
        &["--units"],
        &["--paper-space"],
        "kernel dxf-source-audit <drawing.dxf> [--paper-space] [--units declared|mm|cm|m|in|ft]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let bytes = read_limited_bytes(a.path, 2 * 1024 * 1024)?;
    let policy = units(a.get("--units", "declared"))?;
    let result = if a.flag("--paper-space") {
        serde_json::to_value(inspect_paper_space(&bytes, policy).map_err(|e| e.to_string())?)
    } else {
        serde_json::to_value(inspect_dxf_source_audit(&bytes, policy).map_err(|e| e.to_string())?)
    }
    .map_err(|e| e.to_string())?;
    const MAX_OUTPUT: usize = 8 * 1024 * 1024;
    if a.flag("--paper-space") {
        // Count exactly what main writes (pretty JSON and its trailing LF),
        // before exposing any partial report on stdout.
        crate::write_json_line(OutputBudget(MAX_OUTPUT), &result).map_err(|e| e.to_string())?;
    } else if serde_json::to_vec(&result).map_err(|e| e.to_string())?.len() > MAX_OUTPUT {
        return Err("DXF source audit output exceeds budget".into());
    }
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
    let bytes = read_limited_bytes(a.path, 2 * 1024 * 1024)?;
    let (report, excluded_blocks, source_audit) =
        tomo_cad::exact_dxf_profile::source_audit::inspect_reviewed_attributed_with_source_evidence(
            &bytes, units(a.get("--units", "declared"))?,
        ).map_err(|e| e.to_string())?;
    let result = json!({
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
    if serde_json::to_vec_pretty(&result).map_err(|e|e.to_string())?.len() >= MAX_EXACT_READ_BYTES {
        return Err("attributed DXF inspection exceeds output budget".into());
    }
    Ok(result)
}
pub(crate) fn attributed_review(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(args, &["--units", "--out"], &[],
        "kernel dxf-prepare-attributed-review <drawing.dxf> --out NEW.json [--units declared|mm|cm|m|in|ft]")?;
    if crate::scene::extension(a.path) != "dxf" { return Err("native .dxf input required".into()); }
    let out = Path::new(a.required("--out")?);
    if crate::scene::extension(out) != "json" { return Err("attributed DXF review bundle must end in .json".into()); }
    let source = read_limited_bytes(a.path, 2 * 1024 * 1024)?;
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
    let bytes = read_limited_bytes(a.path, if source_evidence{2*1024*1024}else{MAX_EXACT_READ_BYTES})?;
    let units = units(a.get("--units", "declared"))?;
    if reviewed {
        return publish_reviewed(&bytes, units, out, if source_evidence { ReviewMode::SourceEvidence } else { ReviewMode::GeometryOnly });
    }

    let report = read_exact_dxf_geometry(&bytes, units).map_err(|e| e.to_string())?;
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
    if cp.len() > MAX_EXACT_READ_BYTES {
        return Err("DXF checkpoint exceeds output budget".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("native-dxf-cold", &cp)
        .map_err(|e| e.to_string())?;
    if cold.entities().ne(session.entities())
        || cold.export_checkpoint_json().map_err(|e| e.to_string())? != cp
    {
        return Err("DXF strict cold checkpoint mismatch".into());
    }
    let result = json!({"ok":true,"geometry_only":true,"revision":session.revision(),"checkpoint_out":out,"source_records":report.source_records,"source_insunits":report.source_insunits,"resolved_units":report.resolved_units,"entity_ids":ids,"unreferenced_blocks":report.unreferenced_blocks});
    if serde_json::to_vec(&result)
        .map_err(|e| e.to_string())?
        .len()
        > MAX_EXACT_READ_BYTES
    {
        return Err("DXF import receipt exceeds output budget".into());
    }
    publish_new(out, cp.as_bytes())?;
    Ok(result)
}

fn publish_reviewed(
    bytes: &[u8],
    units: ExactDxfUnitPolicy,
    out: &Path,
    mode: ReviewMode,
) -> CliResult<Value> {
    let evidence = match mode {
        ReviewMode::Attributed => Some(prepare_dxf_attributed_review(bytes, units).map_err(|e| e.to_string())?),
        ReviewMode::SourceEvidence => Some(prepare_reviewed_dxf_with_source_evidence(bytes, units).map_err(|e| e.to_string())?),
        ReviewMode::GeometryOnly => None,
    };
    let candidate;
    let (geometry, schema) = match &evidence {
        Some(evidence) => (&evidence.candidate, if mode == ReviewMode::Attributed { ATTRIBUTED_REVIEW_SCHEMA } else { REVIEWED_EVIDENCE_SCHEMA }),
        None => {
            candidate = prepare_reviewed_dxf(bytes, units).map_err(|e| e.to_string())?;
            (&candidate, candidate.schema)
        }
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
    let mut bundle = serde_json::to_value(geometry).map_err(|e| e.to_string())?;
    if let Some(evidence) = &evidence {
        // Explicit local opt-in: the byte-preserved source and lineage are
        // not on the geometry-only product candidate path.
        bundle["schema"] = json!(schema);
        bundle["source_utf8"] = json!(evidence.source_utf8);
        bundle["source_identity"] = json!("original_utf8_bytes_preserved_local_bundle");
        bundle["source_audit"] = json!(evidence.source_audit);
        bundle["exact_traversal_complete"] = json!(evidence.exact_traversal_complete);
        bundle["native_session_segments_complete"] = json!(geometry.session_omissions.is_empty());
        bundle["source_bindings"] = json!(evidence.source_bindings);
    }
    if mode == ReviewMode::Attributed {
        for value in [&mut result, &mut bundle] {
            value["review_candidate_only"] = json!(true);
            value["project_committed"] = json!(false);
            value["user_confirmation_required"] = json!(true);
            value["native_geometry_profile"] = json!("attributed_insert_cardinal_v1");
        }
    }
    let wire = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
    if wire.len() > MAX_EXACT_READ_BYTES {
        return Err("reviewed partial DXF bundle exceeds output budget".into());
    }
    // Preserve one no-clobber atomic publication.
    publish_new(out, &wire)?;
    Ok(result)
}
