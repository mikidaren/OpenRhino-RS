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
pub(crate) fn source_audit(args: &[String]) -> CliResult<Value> {
    let a=ToolArgs::new(args,&["--units"],&[],"kernel dxf-source-audit <drawing.dxf> [--units declared|mm|cm|m|in|ft]")?;
    if crate::scene::extension(a.path)!="dxf" {return Err("native .dxf input required".into());}
    let bytes=read_limited_bytes(a.path,2*1024*1024)?;
    let report=tomo_cad::exact_dxf_profile::source_audit::inspect_dxf_source_audit(&bytes,units(a.get("--units","declared"))?).map_err(|e|e.to_string())?;
    let result=serde_json::to_value(report).map_err(|e|e.to_string())?;
    if serde_json::to_vec(&result).map_err(|e|e.to_string())?.len()>8*1024*1024 {
        return Err("DXF source audit output exceeds budget".into());
    }
    Ok(result)
}
const REVIEWED_SCHEMA: &str = "tomo.dxf-reviewed-import/1";
const REVIEWED_EVIDENCE_SCHEMA:&str="tomo.dxf-reviewed-import/2";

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
    let (report, excluded_blocks, audit) = if source_evidence {
        let (report,excluded,audit)=tomo_cad::exact_dxf_profile::source_audit::inspect_reviewed_with_source_evidence(&bytes,units).map_err(|e|e.to_string())?;
        (report,excluded,Some(audit))
    }else if reviewed{
        let (report,excluded)=inspect_exact_dxf_for_review(&bytes,units).map_err(|e|e.to_string())?;
        (report,excluded,None)
    }else{
        (read_exact_dxf_geometry(&bytes,units).map_err(|e|e.to_string())?,Vec::new(),None)
    };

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
        let schema=if source_evidence{REVIEWED_EVIDENCE_SCHEMA}else{REVIEWED_SCHEMA};
        let result = json!({
            "ok": true, "schema": schema, "reviewed_partial_out": out,
            "geometry_only": true, "complete_drawing": false, "revision": session.revision(),
            "source_records": report.source_records.len(), "omitted_source_records": omitted,
            "omitted_session_segments": session_omissions.len(), "admitted_segments": ids.len(),
            "excluded_block_records": excluded_blocks.iter().map(|block| block.records.len()).sum::<usize>(),
        });
        let mut bundle = json!({
            "schema": schema, "geometry_only": true, "complete_drawing": false,
            "revision": session.revision(), "source_bytes": bytes.len(),
            "source_insunits": report.source_insunits, "resolved_units": report.resolved_units,
            "metres_per_source_unit": report.metres_per_source_unit,
            "exact_profile_complete": report.complete && session_omissions.is_empty(),
            "source_scope": "Source records cover ENTITIES and certified reachable block expansion; accepted_segments are geometry-profile counts before session omissions. Unexpanded block rows are inventoried separately. The checkpoint has metre geometry only, not drawing tables, annotation, HATCH fill, layout placement, block identity, or raw attributes.",
            "source_records": report.source_records, "excluded_blocks": excluded_blocks,
            "session_omissions": session_omissions, "entity_ids": ids,
            "unreferenced_blocks": report.unreferenced_blocks, "checkpoint": cp,
        });
        if let Some(audit)=audit {
            // Explicit local opt-in preserves the certified UTF-8 source
            // bytes, not just byte count. TOMOAI can hash these bytes using
            // its existing source-receipt contract; no new dependency.
            let text=std::str::from_utf8(&bytes).map_err(|_|"source bytes lost certified UTF-8")?;
            bundle["source_utf8"]=json!(text);
            bundle["source_identity"]=json!("original_utf8_bytes_preserved_local_bundle");
            bundle["source_audit"]=json!(audit);
            bundle["exact_traversal_complete"]=json!(report.complete);
            bundle["native_session_segments_complete"]=json!(session_omissions.is_empty());
            let bindings=report.curves.iter().filter(|curve|native_omission(curve).is_none()).map(|curve|{
                let source=curve.source_record.checked_sub(1).and_then(|i|report.source_records.get(i)).ok_or("invalid source ordinal")?;
                if source.ordinal!=curve.source_record{return Err("source ordinal mismatch");}
                let path=source.occurrence_path.iter().map(|ord|{
                    let row=ord.checked_sub(1).and_then(|i|report.source_records.get(i)).ok_or("missing occurrence parent")?;
                    if row.ordinal!=*ord||row.kind!="INSERT"{return Err("invalid occurrence parent");}
                    Ok(json!({"ordinal":row.ordinal,"physical_line":row.line,"handle":row.handle}))
                }).collect::<Result<Vec<_>,&str>>()?;
                let entity=EntityIdV2(format!("dxf-{}-{}",curve.source_record,curve.segment));
                let Some(KernelEntityV2::Curve{curve:actual,..})=cold.entity(&entity)else{return Err("source fragment has no native curve");};
                if actual!=&curve.curve{return Err("source fragment differs from native curve");}
                Ok(json!({"entity":entity,"source_record":source.ordinal,"segment":curve.segment,"physical_line":source.line,
                    "handle":source.handle,"effective_layer":source.layer,"source_kind":source.kind,"occurrence_path":path}))
            }).collect::<Result<Vec<_>,&str>>().map_err(str::to_string)?;
            if bindings.len()!=ids.len()||bindings.len()!=cold.entities().count(){return Err("source binding inventory inconsistent".into());}
            bundle["source_bindings"]=json!(bindings);
        }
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
