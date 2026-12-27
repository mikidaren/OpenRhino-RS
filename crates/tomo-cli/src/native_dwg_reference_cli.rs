//! Reviewed native DWG source references. Whole-file decoder metadata remains
//! visible; only explicitly selected analytically retained curves are written.
use super::ToolArgs;
use crate::{
    exact_io::{publish_new, read_limited_bytes, MAX_EXACT_READ_BYTES},
    scene::CliResult,
};
use serde_json::{json, Value};
use std::path::Path;
use tomo_cad::{
    dwg_import::{import_dwg_references, inspect_dwg_references},
    CadUnits,
};

fn units(s: &str) -> CliResult<Option<CadUnits>> {
    Ok(match s {
        "declared" => None,
        "mm" => Some(CadUnits::Millimeters),
        "cm" => Some(CadUnits::Centimeters),
        "m" => Some(CadUnits::Meters),
        "in" => Some(CadUnits::Inches),
        "ft" => Some(CadUnits::Feet),
        _ => return Err("units must be declared|mm|cm|m|in|ft".into()),
    })
}
// Drawing intake is independent of the bounded JSON receipt and generic exact
// command limits. The underlying DWG decoder retains its section/object/work
// limits; evidence pages remain bounded separately.
const MAX_DWG_SOURCE_BYTES: usize = 64 * 1024 * 1024;

fn source(path: &Path) -> CliResult<Vec<u8>> {
    if crate::scene::extension(path) != "dwg" {
        return Err("native .dwg source required".into());
    }
    read_limited_bytes(path, MAX_DWG_SOURCE_BYTES)
}
fn bounded(value: Value) -> CliResult<Value> {
    if serde_json::to_vec(&value).map_err(|e| e.to_string())?.len() > MAX_EXACT_READ_BYTES {
        return Err("DWG source reference report exceeds budget".into());
    }
    Ok(value)
}
pub(crate) fn inspect(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units"],
        &[],
        "kernel dwg-inspect-references <drawing.dwg> [--units declared|mm|cm|m|in|ft]",
    )?;
    let raw = source(a.path)?;
    let report = inspect_dwg_references(&raw, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    bounded(
        json!({"schema":"tomo.dwg-reference-inspection/1","inspection_only":true,"report":report}),
    )
}
pub(crate) fn import(args: &[String]) -> CliResult<Value> {
    let a=ToolArgs::new(args,&["--units","--handles","--checkpoint-out"],&[],"kernel dwg-import-references <drawing.dwg> --handles HEX,HEX --checkpoint-out NEW.json [--units declared|mm|cm|m|in|ft]")?;
    let raw = source(a.path)?;
    let out = Path::new(a.required("--checkpoint-out")?);
    if crate::scene::extension(out) != "json" {
        return Err("native checkpoint must end in .json".into());
    }
    let handles = a
        .required("--handles")?
        .split(',')
        .map(|s| {
            if s.is_empty()
                || s.len() > 16
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return Err("canonical lowercase hexadecimal DWG handle required".to_string());
            }
            let n = u64::from_str_radix(s, 16).map_err(|_| "invalid DWG handle".to_string())?;
            if format!("{n:x}") != s {
                return Err("canonical lowercase hexadecimal DWG handle required".to_string());
            }
            Ok(n)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let result = import_dwg_references(&raw, units(a.get("--units", "declared"))?, &handles)
        .map_err(|e| e.to_string())?;
    if result.checkpoint.len() > MAX_EXACT_READ_BYTES {
        return Err("DWG reference checkpoint exceeds output budget".into());
    }
    let receipt = bounded(
        json!({"ok":true,"schema":result.schema,"revision":result.revision,"checkpoint_out":out,"inspection":result.inspection,"bindings":result.bindings,
        "native_geometry_only":true,"whole_file_imported":false,"unselected_or_unsupported_source_count":result.unselected_or_unsupported_source_count}),
    )?;
    publish_new(out, result.checkpoint.as_bytes())?;
    Ok(receipt)
}

#[path = "native_dwg_projection.rs"]
mod projection;
pub(crate) use projection::project;
