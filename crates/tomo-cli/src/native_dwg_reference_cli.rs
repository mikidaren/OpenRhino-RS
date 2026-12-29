//! Reviewed native DWG source references. Whole-file decoder metadata remains
//! visible; only explicitly selected analytically retained curves are written.
use super::ToolArgs;
use crate::{
    exact_io::{publish_new, read_limited_bytes, read_limited_utf8, MAX_EXACT_READ_BYTES},
    scene::CliResult,
};
use serde_json::{json, Value};
use std::{io, path::Path};
use tomo_cad::{
    dwg_import::{
        import_dwg_local_file_references, inspect_dwg_references, DwgReferenceInspection,
        MAX_DWG_LOCAL_REFERENCE_IMPORT_HANDLES,
    },
    dwg_native::MAX_DWG_SOURCE_BYTES,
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
// One admitted source row can itself include up to 200,000 authored vertices.
// A dedicated receipt budget leaves room to page that row, without widening
// unrelated exact-command or graphical projection responses.
const MAX_DWG_INSPECTION_JSON_BYTES: usize = 32 * 1024 * 1024;

fn source(path: &Path) -> CliResult<Vec<u8>> {
    if crate::scene::extension(path) != "dwg" {
        return Err("native .dwg source required".into());
    }
    read_limited_bytes(path, MAX_DWG_SOURCE_BYTES)
}
struct JsonSize {
    bytes: usize,
    limit: usize,
}

impl io::Write for JsonSize {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes = self
            .bytes
            .checked_add(buf.len())
            .filter(|&n| n <= self.limit)
            .ok_or_else(|| io::Error::other("DWG source reference report exceeds budget"))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn json_size(value: &impl serde::Serialize, limit: usize) -> CliResult<usize> {
    let mut size = JsonSize { bytes: 0, limit };
    serde_json::to_writer(&mut size, value).map_err(|err| err.to_string())?;
    Ok(size.bytes)
}

fn bounded(value: Value) -> CliResult<Value> {
    json_size(&value, MAX_EXACT_READ_BYTES)?;
    Ok(value)
}

fn inspection_reply(
    args: &ToolArgs<'_>,
    mut envelope: Value,
    key: &str,
    mut inspection: DwgReferenceInspection,
) -> CliResult<Value> {
    let explicit = args.flag("--offset") || args.flag("--limit");
    // Keep the existing full response shape for ordinary drawings. Count
    // without allocating their potentially much larger JSON encoding.
    let overhead = json_size(&envelope, MAX_DWG_INSPECTION_JSON_BYTES)? + 256;
    let full_budget = MAX_EXACT_READ_BYTES.saturating_sub(overhead);
    if !explicit && json_size(&inspection, full_budget).is_ok() {
        envelope[key] = serde_json::to_value(inspection).map_err(|err| err.to_string())?;
        return Ok(envelope);
    }

    let offset = args
        .get("--offset", "0")
        .parse::<usize>()
        .map_err(|_| "invalid DWG source row offset")?;
    let limit = args
        .get("--limit", "128")
        .parse::<usize>()
        .map_err(|_| "invalid DWG source row limit")?;
    let rows = std::mem::take(&mut inspection.rows);
    let total = rows.len();
    if offset > total || !(1..=256).contains(&limit) {
        return Err("DWG source row page requires offset within total and limit 1..256".into());
    }
    let byte_budget = MAX_DWG_INSPECTION_JSON_BYTES.saturating_sub(overhead);
    let mut remaining = byte_budget.saturating_sub(json_size(&inspection, byte_budget)?);
    for row in rows.into_iter().skip(offset).take(limit) {
        let bytes = match json_size(&row, remaining.saturating_sub(1)) {
            Ok(bytes) => bytes + 1,
            Err(err) if inspection.rows.is_empty() => return Err(err),
            Err(_) => break,
        };
        remaining -= bytes;
        inspection.rows.push(row);
    }
    let returned = inspection.rows.len();
    let next = offset + returned;
    envelope[key] = serde_json::to_value(inspection).map_err(|err| err.to_string())?;
    envelope["page"] = json!({
        "offset":offset,"limit":limit,"returned":returned,"total":total,
        "next_offset":(next < total).then_some(next)
    });
    json_size(&envelope, MAX_DWG_INSPECTION_JSON_BYTES)?;
    Ok(envelope)
}

pub(crate) fn inspect(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units", "--offset", "--limit"],
        &[],
        "kernel dwg-inspect-references <drawing.dwg> [--units declared|mm|cm|m|in|ft] [--offset N --limit N]",
    )?;
    let raw = source(a.path)?;
    let report = inspect_dwg_references(&raw, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    inspection_reply(
        &a,
        json!({"schema":"tomo.dwg-reference-inspection/1","inspection_only":true}),
        "report",
        report,
    )
}
fn handle_list<'a>(values: impl Iterator<Item = &'a str>) -> CliResult<Vec<u64>> {
    let mut handles = Vec::new();
    for s in values {
        if handles.len() == MAX_DWG_LOCAL_REFERENCE_IMPORT_HANDLES {
            return Err(format!(
                "select at most {MAX_DWG_LOCAL_REFERENCE_IMPORT_HANDLES} native DWG handles"
            ));
        }
        if s.is_empty()
            || s.len() > 16
            || !s
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("canonical lowercase hexadecimal DWG handle required".into());
        }
        let n = u64::from_str_radix(s, 16).map_err(|_| "invalid DWG handle".to_string())?;
        if n == 0 || format!("{n:x}") != s {
            return Err("canonical nonzero lowercase hexadecimal DWG handle required".into());
        }
        handles.push(n);
    }
    Ok(handles)
}

pub(crate) fn import(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &["--units", "--handles", "--handles-file", "--checkpoint-out", "--offset", "--limit"],
        &[],
        "kernel dwg-import-references <drawing.dwg> (--handles HEX,HEX | --handles-file PATH) --checkpoint-out NEW.json [--units declared|mm|cm|m|in|ft] [--offset N --limit N]",
    )?;
    let out = Path::new(a.required("--checkpoint-out")?);
    if crate::scene::extension(out) != "json" {
        return Err("native checkpoint must end in .json".into());
    }
    let handles = match (a.flag("--handles"), a.flag("--handles-file")) {
        (true, false) => handle_list(a.required("--handles")?.split(','))?,
        (false, true) => {
            // At most 16 hex digits plus a CRLF per handle; this also avoids
            // OS command-line length limits on actual industrial batches.
            let text = read_limited_utf8(
                Path::new(a.required("--handles-file")?),
                MAX_DWG_LOCAL_REFERENCE_IMPORT_HANDLES * 18,
            )?;
            handle_list(text.lines())?
        }
        _ => return Err("provide exactly one of --handles or --handles-file".into()),
    };
    let raw = source(a.path)?;
    let result =
        import_dwg_local_file_references(&raw, units(a.get("--units", "declared"))?, &handles)
            .map_err(|e| e.to_string())?;
    const MAX_LOCAL_REFERENCE_CHECKPOINT_BYTES: usize = 128 * 1024 * 1024;
    if result.checkpoint.len() > MAX_LOCAL_REFERENCE_CHECKPOINT_BYTES {
        return Err("DWG reference checkpoint exceeds 128 MiB local output budget".into());
    }
    let receipt = inspection_reply(
        &a,
        json!({"ok":true,"schema":result.schema,"revision":result.revision,"checkpoint_out":out,"bindings":result.bindings,
        "native_geometry_only":true,"whole_file_imported":false,"unselected_or_unsupported_source_count":result.unselected_or_unsupported_source_count}),
        "inspection",
        result.inspection,
    )?;
    publish_new(out, result.checkpoint.as_bytes())?;
    Ok(receipt)
}

#[path = "native_dwg_projection.rs"]
mod projection;
pub(crate) use projection::project;

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_cad::dwg_import::{DwgSourceCurve, DwgSourceCurveRow};

    fn fixture(row_count: usize) -> DwgReferenceInspection {
        DwgReferenceInspection {
            source_version: "AC1015".into(),
            source_units: CadUnits::Millimeters,
            resolved_units: Some(CadUnits::Millimeters),
            layers: vec![],
            rows: (0..row_count)
                .map(|i| DwgSourceCurveRow {
                    source_ordinal: i,
                    source_handle: (i + 16) as u64,
                    source_handle_hex: format!("{:x}", i + 16),
                    source_layer: "A-Grid".into(),
                    kind: "polyline".into(),
                    curve: Some(DwgSourceCurve::Polyline {
                        points: (0..1024)
                            .map(|j| [j as f64 + 0.125, i as f64 + 0.25, 0.])
                            .collect(),
                        closed: false,
                    }),
                })
                .collect(),
            parser_warnings: vec![],
            block_definition_count: 0,
            block_content_entity_count: 0,
            source_group_count: 0,
            whole_file_imported: false,
            selection_required: true,
        }
    }

    fn render(row_count: usize, flags: &[&str]) -> Value {
        let args = std::iter::once("generic.dwg")
            .chain(flags.iter().copied())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let args = ToolArgs::new(&args, &["--limit", "--offset"], &[], "").unwrap();
        inspection_reply(&args, json!({}), "report", fixture(row_count)).unwrap()
    }

    #[test]
    fn dwg_inspection_preserves_legacy_full_response_for_small_drawings() {
        let result = render(2, &[]);
        assert!(result.get("page").is_none());
        assert_eq!(result["report"]["rows"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn dwg_inspection_pages_oversize_source_without_losing_tail_rows() {
        let first = render(512, &[]);
        assert_eq!(first["page"]["total"], 512);
        assert_eq!(first["page"]["next_offset"], 128);
        assert_eq!(first["report"]["rows"][127]["source_ordinal"], 127);

        let last = render(512, &["--offset", "510", "--limit", "3"]);
        assert_eq!(last["page"]["returned"], 2);
        assert!(last["page"]["next_offset"].is_null());
        assert_eq!(last["report"]["rows"][1]["source_handle"], 527);
        assert_eq!(
            last["report"]["rows"][1]["curve"]["points"][1023][1],
            511.25
        );
    }
}
