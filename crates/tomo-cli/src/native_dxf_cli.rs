//! Source-level native curve inspection and atomic geometry-only import.
use super::ToolArgs;
use crate::exact_io::{publish_new, read_limited_bytes, MAX_EXACT_READ_BYTES};
use crate::scene::CliResult;
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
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
pub(crate) fn import(args: &[String]) -> CliResult<Value> {
    let a=ToolArgs::new(args,&["--units","--checkpoint-out"],&[],"kernel dxf-import-exact <drawing.dxf> --checkpoint-out NEW.json [--units declared|mm|cm|m|in|ft]")?;
    if crate::scene::extension(a.path) != "dxf" {
        return Err("native .dxf input required".into());
    }
    let out = Path::new(a.required("--checkpoint-out")?);
    if crate::scene::extension(out) != "json" {
        return Err("exact checkpoint must end in .json".into());
    }
    let bytes = read_limited_bytes(a.path, MAX_EXACT_READ_BYTES)?;
    let report = read_exact_dxf_geometry(&bytes, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    let mut entities = vec![];
    let mut ids = vec![];
    for c in &report.curves {
        // Ellipse support and its separately authored partial interval are
        // inspectable but cannot be durably represented as a standalone entity.
        if matches!(c.curve, Curve3D::Ellipse { .. }) {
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
