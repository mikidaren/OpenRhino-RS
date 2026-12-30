//! Source-traced architecture hypotheses and explicit native repaired regions.
use super::{
    native_dxf_cli::{attach_evidence_identity, raw_sha256, units, MAX_DXF_INSPECTION_SOURCE_BYTES},
    ToolArgs,
};
use crate::{
    exact_io::{publish_new, read_limited_bytes},
    scene::CliResult,
};
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    dxf_architectural_evidence::{architectural_evidence, ArchitecturalEvidenceOptions},
    dxf_line_loops::{extrude_loop_region, recover_line_loops},
    exact_dxf_profile::{
        decode_local_dxf, decode_local_dxf_evidence, inspect_exact_dxf_geometry_local, inspect_exact_dxf_source_pages_evidence,
    },
};
use tomo_nurbs::brep::v2::{measure, session::KernelSessionV2, BodyId};
fn identity(raw: &[u8], encoding: &str) -> Value {
    json!({"source_bytes":raw.len(),"source_sha256":raw_sha256(raw),"source_encoding":encoding})
}
fn preflight(a: &ToolArgs) -> CliResult<()> {
    if a.flag("--out") {
        let out = Path::new(a.required("--out")?);
        if crate::scene::extension(out) != "json" || out.exists() {
            return Err("source evidence output must be a new .json file".into());
        }
    }
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    Ok(())
}
fn result_or_file(report: Value, out: Option<&str>, mut summary: Value) -> CliResult<Value> {
    if let Some(name) = out {
        let path = Path::new(name);
        crate::arch_paths::publish_new_file_with(path, |file| {
            let mut writer = std::io::BufWriter::new(file);
            serde_json::to_writer(&mut writer, &report).map_err(std::io::Error::other)?;
            std::io::Write::flush(&mut writer)
        })
        .map_err(crate::arch_paths::publication_message)?;
        summary["report_out"] = json!(path);
        Ok(summary)
    } else {
        Ok(report)
    }
}
/// Complete read-only drawing candidate report. The large file route streams
/// the typed report instead of constructing a second JSON tree for publication.
pub(crate) fn building_evidence(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args, &["--units", "--out", "--tolerance-mm", "--page-size", "--expect-source-sha256"],
        &["--include-ordinary-attributed"],
        "kernel dxf-building-evidence <drawing.dxf> [--out NEW.json] [--units declared|mm|cm|m|in|ft] [--tolerance-mm 5] [--page-size 256]",
    )?;
    preflight(&a)?;
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let decoded = decode_local_dxf_evidence(&bytes).map_err(|e| e.to_string())?;
    let mut source = identity(&bytes, decoded.source_encoding());
    attach_evidence_identity(&mut source, &decoded);
    if a.flag("--expect-source-sha256")
        && source["source_sha256"] != a.required("--expect-source-sha256")?
    {
        return Err("DXF source SHA-256 mismatch".into());
    }
    let tolerance = a.positive("--tolerance-mm", "5")? * 0.001;
    let page_size = a.get("--page-size", "256").parse::<usize>()
        .map_err(|_| "invalid DXF source page size")?;
    if !(1..=256).contains(&page_size) {
        return Err("DXF source page size must be 1..256".into());
    }
    let attributed = a.flag("--include-ordinary-attributed");
    let (geometry, labels) = tomo_cad::exact_dxf_profile::inspect_exact_dxf_source_pages_evidence(
        &decoded, units(a.get("--units", "declared"))?, attributed,
    ).map_err(|e| e.to_string())?;
    let report = tomo_cad::dxf_building_evidence::building_evidence(&geometry, &labels, tolerance, page_size)
        .map_err(|e| e.to_string())?;
    #[derive(serde::Serialize)]
    struct Envelope<'a, 'b> {
        inspection_only: bool,
        source: &'a Value,
        source_occurrence_geometry: bool,
        report: &'a tomo_cad::dxf_building_evidence::BuildingEvidenceReport<'b>,
    }
    let payload = Envelope { inspection_only: true, source: &source, source_occurrence_geometry: attributed, report: &report };
    if a.flag("--out") {
        let path = Path::new(a.required("--out")?);
        crate::arch_paths::publish_new_file_with(path, |file| {
            let mut writer = std::io::BufWriter::new(file);
            serde_json::to_writer(&mut writer, &payload).map_err(std::io::Error::other)?;
            std::io::Write::flush(&mut writer)
        }).map_err(crate::arch_paths::publication_message)?;
        Ok(json!({"inspection_only": true, "source": source, "report_out": path,
            "window_count": report.windows.len(), "stair_count": report.stairs.len(),
            "axis_family_count": report.axis_grid.families.len(), "geometry_complete": report.geometry_complete}))
    } else {
        serde_json::to_value(payload).map_err(|e| e.to_string())
    }
}

pub(crate) fn source_evidence(args: &[String]) -> CliResult<Value> {
    let a=ToolArgs::new(args,&["--units","--out","--min-x","--min-y","--max-x","--max-y","--tolerance-m","--label-proximity-m","--expect-source-sha256"],&[],
        "kernel dxf-architectural-evidence <drawing.dxf> [--out NEW.json] [--min-x X --min-y Y --max-x X --max-y Y]")?;
    preflight(&a)?;
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let decoded = decode_local_dxf_evidence(&bytes).map_err(|e| e.to_string())?;
    let mut source = identity(&bytes, decoded.source_encoding());
    attach_evidence_identity(&mut source, &decoded);
    if a.flag("--expect-source-sha256")
        && source["source_sha256"] != a.required("--expect-source-sha256")?
    {
        return Err("DXF source SHA-256 mismatch".into());
    }
    let policy = units(a.get("--units", "declared"))?;
    let (profile, labels) = inspect_exact_dxf_source_pages_evidence(&decoded, policy, false)
        .map_err(|e| e.to_string())?;
    let mut options = ArchitecturalEvidenceOptions::default();
    let keys = ["--min-x", "--min-y", "--max-x", "--max-y"];
    if keys.iter().any(|k| a.flag(k)) {
        let mut window = [0.; 4];
        for (i, k) in keys.iter().enumerate() {
            window[i] = a
                .required(k)?
                .parse::<f64>()
                .map_err(|_| "invalid metre XY window")?;
        }
        options.window_m = Some(window);
    }
    if a.flag("--tolerance-m") {
        options.tolerance_m = a.positive("--tolerance-m", "0.000001")?;
    }
    if a.flag("--label-proximity-m") {
        options.label_proximity_m = a.positive("--label-proximity-m", "0.35")?;
    }
    let report = serde_json::to_value(
        architectural_evidence(&profile, &labels, options).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    result_or_file(
        json!({"inspection_only":true,"source":source,"report":report}),
        a.flag("--out").then(|| a.get("--out", "")),
        json!({"inspection_only":true,"source":source,"complete":report["complete"],"candidate_source_geometry_only":true}),
    )
}
pub(crate) fn line_loops(args: &[String]) -> CliResult<Value> {
    let a=ToolArgs::new(args,&["--units","--tolerance-mm","--layers","--out","--region","--height-m","--checkpoint-out","--expect-source-sha256"],&[],
    "kernel dxf-line-loops <drawing.dxf> [--tolerance-mm 1..5] [--layers A,B] [--region N --height-m H --checkpoint-out NEW.json]")?;
    preflight(&a)?;
    let bytes = read_limited_bytes(a.path, MAX_DXF_INSPECTION_SOURCE_BYTES)?;
    let decoded = decode_local_dxf(&bytes).map_err(|e| e.to_string())?;
    let source = identity(&bytes, decoded.source_encoding());
    if a.flag("--expect-source-sha256")
        && source["source_sha256"] != a.required("--expect-source-sha256")?
    {
        return Err("DXF source SHA-256 mismatch".into());
    }
    let policy = units(a.get("--units", "declared"))?;
    let profile = inspect_exact_dxf_geometry_local(&decoded, policy).map_err(|e| e.to_string())?;
    let tolerance = a
        .get("--tolerance-mm", "2")
        .parse::<f64>()
        .map_err(|_| "invalid tolerance in mm")?;
    let layers = a
        .get("--layers", "")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let report = recover_line_loops(&profile, tolerance, &layers).map_err(|e| e.to_string())?;
    let mut native = None;
    if a.flag("--region") || a.flag("--height-m") || a.flag("--checkpoint-out") {
        let region_index = a
            .required("--region")?
            .parse::<usize>()
            .map_err(|_| "invalid region index")?;
        let height = a
            .required("--height-m")?
            .parse::<f64>()
            .map_err(|_| "height in metres")?;
        let out = Path::new(a.required("--checkpoint-out")?);
        if crate::scene::extension(out) != "json" || out.exists() {
            return Err("native checkpoint must be new .json".into());
        }
        if a.flag("--out") && Path::new(a.required("--out")?) == out {
            return Err("checkpoint and evidence require different files".into());
        }
        let region = report
            .regions
            .get(region_index)
            .ok_or("inspect valid closed regions first")?;
        let id = BodyId(format!("dxf-repaired-region-{region_index}"));
        let body = extrude_loop_region(region, id.clone(), height).map_err(|e| e.to_string())?;
        let volume = measure::measure(&body).map_err(|e| e.to_string())?.volume;
        let mut session = KernelSessionV2::new("native-dxf-region").map_err(|e| e.to_string())?;
        session
            .import_bodies_atomic_at(0, vec![body])
            .map_err(|e| e.to_string())?;
        let cp = session
            .export_checkpoint_json()
            .map_err(|e| e.to_string())?;
        let cold = KernelSessionV2::import_checkpoint_json("native-dxf-region-cold", &cp)
            .map_err(|e| e.to_string())?;
        if cold.export_checkpoint_json().map_err(|e| e.to_string())? != cp {
            return Err("cold checkpoint mismatch".into());
        }
        publish_new(out, cp.as_bytes())?;
        native = Some(
            json!({"body_id":id,"source_region":region_index,"height_m":height,"volume_m3":volume,"checkpoint_out":out,"revision":session.revision(),"checkpoint_sha256":raw_sha256(cp.as_bytes())}),
        );
    }
    let summary = json!({"inspection_only":native.is_none(),"source":source,"source_count":report.sources.len(),"component_count":report.components.len(),"region_count":report.regions.len(),"native":native});
    result_or_file(
        json!({"inspection_only":native.is_none(),"source":source,"report":report,"native":native}),
        a.flag("--out").then(|| a.get("--out", "")),
        summary,
    )
}
