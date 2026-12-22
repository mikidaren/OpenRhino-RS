//! Source-level native curve inspection and atomic geometry-only import.
use super::ToolArgs;
use crate::exact_io::{publish_new, read_limited_bytes, MAX_EXACT_READ_BYTES};
use crate::scene::CliResult;
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_profile::{
        inspect_exact_dxf_for_review, inspect_exact_dxf_geometry, read_exact_dxf_geometry,
        ExactDxfProfileCurve,
    },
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
pub(crate) fn inspect(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units"],
        &[],
        "kernel dxf-inspect-exact <drawing.dxf> [--units declared|mm|cm|m|in|ft]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let bytes = read_limited_bytes(a.path, MAX_EXACT_READ_BYTES)?;
    let r = inspect_exact_dxf_geometry(&bytes, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    let result = json!({"inspection_only":true,"profile":"exact_curve_geometry","report":r});
    if serde_json::to_vec(&result)
        .map_err(|e| e.to_string())?
        .len()
        > MAX_EXACT_READ_BYTES
    {
        return Err("DXF diagnostic report exceeds budget".into());
    }
    Ok(result)
}
const REVIEWED_SCHEMA: &str = "tomo.dxf-reviewed-import/1";

fn native_omission(c: &ExactDxfProfileCurve) -> Option<&'static str> {
    let bounds = match &c.curve {
        Curve3D::Ellipse { .. } => {
            return Some("exact ellipse session representation unavailable; source domain retained")
        }
        Curve3D::Line { .. } => (0., 1.),
        Curve3D::Circle { .. } => (0., std::f64::consts::TAU),
        Curve3D::Arc { angles, .. } => (angles.min, angles.max),
        Curve3D::NurbsCurve { curve } => curve.domain(),
    };
    (bounds != (c.domain.min, c.domain.max))
        .then_some("separately trimmed source domain cannot be stored as a standalone exact curve")
}

pub(crate) fn import(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units", "--checkpoint-out", "--reviewed-partial-out"],
        &[],
        "kernel dxf-import-exact <drawing.dxf> (--checkpoint-out NEW.json | --reviewed-partial-out NEW.json) [--units declared|mm|cm|m|in|ft]",
    )?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let reviewed = a.flag("--reviewed-partial-out");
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
    let bytes = read_limited_bytes(a.path, MAX_EXACT_READ_BYTES)?;
    let units = units(a.get("--units", "declared"))?;
    let (report, excluded_blocks) = if reviewed {
        inspect_exact_dxf_for_review(&bytes, units)
    } else {
        read_exact_dxf_geometry(&bytes, units).map(|report| (report, Vec::new()))
    }
    .map_err(|e| e.to_string())?;

    let mut entities = Vec::new();
    let mut ids = Vec::new();
    let mut session_omissions = Vec::new();
    for c in &report.curves {
        if reviewed {
            if let Some(reason) = native_omission(c) {
                session_omissions.push(json!({
                    "source_record": c.source_record, "segment": c.segment,
                    "reason": reason, "domain": c.domain, "boundary": c.boundary,
                }));
                continue;
            }
        } else if matches!(c.curve, Curve3D::Ellipse { .. }) {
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
        return Err(if reviewed {
            "reviewed DXF cold checkpoint mismatch"
        } else {
            "DXF strict cold checkpoint mismatch"
        }
        .into());
    }
    if reviewed {
        let omitted = report
            .source_records
            .iter()
            .filter(|row| row.reason.is_some())
            .count();
        let result = json!({
            "ok": true, "schema": REVIEWED_SCHEMA, "reviewed_partial_out": out,
            "geometry_only": true, "complete_drawing": false, "revision": session.revision(),
            "source_records": report.source_records.len(), "omitted_source_records": omitted,
            "omitted_session_segments": session_omissions.len(), "admitted_segments": ids.len(),
            "excluded_block_records": excluded_blocks.iter().map(|block| block.records.len()).sum::<usize>(),
        });
        let bundle = json!({
            "schema": REVIEWED_SCHEMA, "geometry_only": true, "complete_drawing": false,
            "revision": session.revision(), "source_bytes": bytes.len(),
            "source_insunits": report.source_insunits, "resolved_units": report.resolved_units,
            "metres_per_source_unit": report.metres_per_source_unit,
            "exact_profile_complete": report.complete && session_omissions.is_empty(),
            "source_scope": "Source records cover ENTITIES and certified reachable block expansion; accepted_segments are geometry-profile counts before session omissions. Unexpanded block rows are inventoried separately. The checkpoint has metre geometry only, not drawing tables, annotation, HATCH fill, layout placement, block identity, or raw attributes.",
            "source_records": report.source_records, "excluded_blocks": excluded_blocks,
            "session_omissions": session_omissions, "entity_ids": ids,
            "unreferenced_blocks": report.unreferenced_blocks, "checkpoint": cp,
        });
        let wire = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
        if wire.len() > MAX_EXACT_READ_BYTES {
            return Err("reviewed partial DXF bundle exceeds output budget".into());
        }
        // One exclusive atomic publication; there is no orphan checkpoint
        // without the evidence, even if staging or publication fails.
        publish_new(out, &wire)?;
        return Ok(result);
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
