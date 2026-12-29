//! Standalone read-only IFC quality inspection; never publishes or edits a model.
use crate::{exact_io::read_limited_utf8, scene::CliResult};
use serde_json::{json, Value};
use std::{
    io::{self, Write},
    path::Path,
};
use tomo_cad::ifc4::{lint_ifc, MAX_IFC4_SPF_BYTES};

fn invalid_input(code: &str, message: &str) -> Value {
    json!({
        "status":"invalid","schema":null,"rows":0,"length_scale_m":null,
        "class_counts":{},"level_counts":{},"levels":[],"bbox_m":null,"products":[],
        "issues":[{"severity":"invalid","row":null,"code":code,"message":message}]
    })
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let path = match args {
        [path] if !path.starts_with('-') => path,
        [path, option] if !path.starts_with('-') && option == "--json" => path,
        _ => {
            return Ok(invalid_input(
                "arguments",
                "usage: tomo3d lint-ifc <path.ifc> [--json]",
            ))
        }
    };
    if crate::scene::extension(Path::new(path)) != "ifc" {
        return Ok(invalid_input(
            "input_format",
            "lint-ifc requires an .ifc source file",
        ));
    }
    let source = match read_limited_utf8(Path::new(path), MAX_IFC4_SPF_BYTES) {
        Ok(source) => source,
        Err(message) => return Ok(invalid_input("input_read", &message)),
    };
    let report = lint_ifc(&source);
    serde_json::to_value(report).map_err(|e| format!("cannot serialize IFC lint report: {e}"))
}

/// Bound human-readable output independently of source size. The JSON report
/// is always complete, and tells automation precisely which row failed.
pub(crate) fn write_text(mut out: impl Write, report: &Value) -> io::Result<()> {
    let show = |v: &Value| {
        v.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| v.to_string())
    };
    writeln!(out, "IFC lint: {}", show(&report["status"]))?;
    writeln!(
        out,
        "Schema: {} | Rows: {} | Metres per length unit: {}",
        show(&report["schema"]),
        report["rows"],
        report["length_scale_m"]
    )?;
    if let Some(counts) = report["class_counts"].as_object() {
        writeln!(out, "Class counts: {}", Value::Object(counts.clone()))?;
    }
    if let Some(levels) = report["level_counts"].as_object() {
        writeln!(
            out,
            "Level counts (source row): {}",
            Value::Object(levels.clone())
        )?;
    }
    if let Some(levels) = report["levels"].as_array() {
        for level in levels.iter().take(20) {
            writeln!(
                out,
                "  Level #{} {} | world z (m)={} | declared elevation (m)={} | bodies={}",
                level["row"],
                show(&level["name"]),
                level["world_origin_z_m"],
                level["declared_elevation_m"],
                level["physical_body_count"]
            )?;
        }
    }
    if let Some(bounds) = report.get("bbox_m").filter(|v| !v.is_null()) {
        writeln!(out, "Building bounds (m): {bounds}")?;
    }
    let products = report["products"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    writeln!(out, "Products: {}", products.len())?;
    for row in products.iter().take(20) {
        writeln!(
            out,
            "  #{} {} {} | level={} | geometry={}",
            row["row"],
            show(&row["class"]),
            show(&row["name"]),
            show(&row["level"]),
            row["geometry"]
        )?;
    }
    let issues = report["issues"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    writeln!(out, "Issues: {}", issues.len())?;
    for issue in issues.iter().take(20) {
        writeln!(
            out,
            "  {} {} row={} {}",
            show(&issue["severity"]),
            show(&issue["code"]),
            issue["row"],
            show(&issue["message"])
        )?;
    }
    if products.len() > 20 || issues.len() > 20 {
        writeln!(out, "Human summary shows the first 20 products and issues; use --json for complete inventory.")?;
    }
    out.flush()
}
