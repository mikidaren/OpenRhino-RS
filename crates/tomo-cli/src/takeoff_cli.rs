//! Read-only quantity reporting from a validated, cold-opened exact checkpoint.
//! JSON is the lossless machine contract. CSV includes analytic values and
//! independent certified bounds in separate columns; unavailable is not zero.
use crate::exact_io::{load_checkpoint, publish_new};
use crate::scene::CliResult;
use crate::takeoff::{takeoff_report, TakeoffOptions, TakeoffReport};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

const USAGE: &str = "usage: tomo3d takeoff|mass-props CHECKPOINT [--entity-id ID ...] [--curtain-entity-id ID ...] [--area-error-m2 M2] [--bounds-error-m M] [--require-complete] [--format json|csv] [--out NEW.json|NEW.csv]; CSV requires --out; incomplete reports exit 2";

fn positive(s: &str) -> CliResult<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x > 0.)
        .ok_or_else(|| format!("expected a positive finite tolerance, got {s:?}"))
}

fn push_id(ids: &mut Vec<String>, value: &str) -> CliResult<()> {
    if value.trim().is_empty() || ids.iter().any(|id| id == value) {
        return Err("expected a nonempty, unique selection ID".into());
    }
    ids.push(value.to_owned());
    Ok(())
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    if args.iter().any(|arg|arg=="--workbench") {return crate::workbench_quantity_cli::run(args,"takeoff");}
    let (input, flags) = args
        .split_first()
        .filter(|(path, _)| !path.is_empty() && !path.starts_with("--"))
        .ok_or_else(|| USAGE.to_string())?;
    let mut options = TakeoffOptions::default();
    let (mut output, mut requested_format) = (None, None);
    let mut seen = BTreeSet::new();
    let mut it = flags.iter().map(String::as_str);
    while let Some(flag) = it.next() {
        if !matches!(flag, "--entity-id" | "--curtain-entity-id") && !seen.insert(flag) {
            return Err(format!("duplicate flag: {flag}"));
        }
        if flag == "--require-complete" {
            options.require_complete = true;
            continue;
        }
        if !matches!(
            flag,
            "--entity-id"
                | "--curtain-entity-id"
                | "--area-error-m2"
                | "--bounds-error-m"
                | "--out"
                | "--format"
        ) {
            return Err(format!("unknown takeoff argument {flag:?}; {USAGE}"));
        }
        let value = it
            .next()
            .filter(|v| !v.is_empty() && !v.starts_with("--"))
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--entity-id" => push_id(&mut options.entity_ids, value)?,
            "--curtain-entity-id" => push_id(&mut options.curtain_entity_ids, value)?,
            "--area-error-m2" => options.area_error_m2 = positive(value)?,
            "--bounds-error-m" => options.bounds_error_m = positive(value)?,
            "--out" => output = Some(Path::new(value)),
            "--format" if matches!(value, "json" | "csv") => requested_format = Some(value),
            "--format" => return Err("takeoff --format must be json or csv".into()),
            _ => unreachable!("flag validated above"),
        }
    }
    let suffix = if let Some(path) = output {
        match path.extension().and_then(|s| s.to_str()) {
            Some(s) if s.eq_ignore_ascii_case("json") => Some("json"),
            Some(s) if s.eq_ignore_ascii_case("csv") => Some("csv"),
            _ => return Err("--out must name a new .json or .csv file".into()),
        }
    } else {
        None
    };
    if requested_format.zip(suffix).is_some_and(|(a, b)| a != b) {
        return Err("--format conflicts with --out file extension".into());
    }
    let format = requested_format.or(suffix).unwrap_or("json");
    if format == "csv" && output.is_none() {
        return Err("takeoff --format csv requires --out NEW.csv; stdout is JSON".into());
    }
    let session = load_checkpoint(Path::new(input))?;
    let report = takeoff_report(&session, &options)?;
    if let Some(path) = output {
        let bytes = if format == "csv" {
            report_csv(&report)?.into_bytes()
        } else {
            let value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
            let mut bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            bytes
        };
        publish_new(path, &bytes)?;
        return Ok(
            json!({"ok": true, "command": "takeoff", "complete": report.complete,
            "format": format, "output": path, "entities": report.rows.len(), "groups": report.groups.len()}),
        );
    }
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

fn csv_cell(out: &mut String, value: &str) {
    if value.contains([',', '"', '\r', '\n']) {
        out.push('"');
        for c in value.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        out.push('"');
    } else {
        out.push_str(value);
    }
}

pub(crate) fn record(out: &mut String, cells: &[String]) {
    for (i, cell) in cells.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        csv_cell(out, cell);
    }
    out.push_str("\r\n");
}

fn metric(value: Option<f64>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

pub(crate) fn label(input: Option<&str>) -> String {
    // A spreadsheet must not treat external layer/material names as formulas.
    // record_json below preserves the verbatim original, even for these IDs.
    let t = input.unwrap_or_default();
    let first = t.trim_start().chars().next();
    if matches!(first, Some('=' | '+' | '-' | '@')) || t.starts_with(['\t', '\n', '\r']) {
        format!("'{t}")
    } else {
        t.to_owned()
    }
}

fn compact<T: serde::Serialize>(v: &T) -> CliResult<String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

// Report, entity and group records share columns. Complete source rows/notes
// are retained so that CSV never conceals an omission or split uncertainty.
pub(crate) fn report_csv(report: &TakeoffReport) -> CliResult<String> {
    const HEADER: &str = "record_kind,entity_id,layer_id,layer_name,material_id,material_name,volume_m3,surface_analytic_m2,surface_lower_m2,surface_upper_m2,curtain_analytic_m2,curtain_lower_m2,curtain_upper_m2,centroid_m_json,bounds_m_json,report_or_group_complete,record_json";
    let mut out = String::new();
    write!(&mut out, "{HEADER}\r\n").expect("writing to String");
    let mut summary = vec![String::new(); 17];
    summary[0] = "report".into();
    summary[15] = report.complete.to_string();
    summary[16] = compact(
        &json!({"schema": report.schema, "complete": report.complete, "notes": report.notes}),
    )?;
    record(&mut out, &summary);
    for r in &report.rows {
        record(
            &mut out,
            &[
                "entity".into(),
                label(Some(&r.entity_id)),
                label(r.layer_id.as_deref()),
                label(r.layer_name.as_deref()),
                label(r.material_id.as_deref()),
                label(r.material_name.as_deref()),
                metric(r.volume_m3),
                metric(r.surface_area_m2.value),
                metric(r.surface_area_m2.lower),
                metric(r.surface_area_m2.upper),
                metric(r.curtain_area_m2.value),
                metric(r.curtain_area_m2.lower),
                metric(r.curtain_area_m2.upper),
                if r.centroid_m.is_some() {
                    compact(&r.centroid_m)?
                } else {
                    String::new()
                },
                if r.bounds_m.is_some() {
                    compact(&r.bounds_m)?
                } else {
                    String::new()
                },
                String::new(),
                compact(r)?,
            ],
        );
    }
    for g in &report.groups {
        record(
            &mut out,
            &[
                "group".into(),
                String::new(),
                label(g.layer_id.as_deref()),
                label(g.layer_name.as_deref()),
                label(g.material_id.as_deref()),
                label(g.material_name.as_deref()),
                metric(g.volume_m3),
                metric(g.surface_area_analytic_m2),
                metric(g.surface_area_bounded_m2.lower),
                metric(g.surface_area_bounded_m2.upper),
                metric(g.curtain_area_analytic_m2),
                metric(g.curtain_area_bounded_m2.lower),
                metric(g.curtain_area_bounded_m2.upper),
                String::new(),
                String::new(),
                g.complete.to_string(),
                compact(g)?,
            ],
        );
    }
    Ok(out)
}
