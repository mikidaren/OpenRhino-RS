//! `openrhino make2d <input> --out <out.svg|out.dxf>` — hidden-line
//! drafting projection of a scene/blueprint input to SVG or DXF.
//!
//! The argument parser is local to this module (rather than reusing the
//! shared parser in `main.rs`) because `--width-mm`/`--height-mm` and
//! `--hidden` are specific to this subcommand.

use std::path::Path;

use openrhino_geom::drafting_r6::{
    export_make2d_dxf, export_make2d_svg, make_2d_projection, Make2DView,
};
use serde_json::{json, Value};

use crate::scene::{doc_from_json_value_with_params, load_any, CliResult};

#[derive(Debug)]
struct Make2dArgs {
    input: Option<String>,
    output: Option<String>,
    views: String,
    hidden: bool,
    width_mm: f64,
    height_mm: f64,
    params: Vec<(String, String)>,
    #[allow(dead_code)]
    json: bool,
}

impl Default for Make2dArgs {
    fn default() -> Self {
        Self {
            input: None,
            output: None,
            views: "4view".to_string(),
            hidden: false,
            width_mm: 297.0,
            height_mm: 210.0,
            params: Vec::new(),
            json: false,
        }
    }
}

/// Map a `--views` word to the canonical view and its report name.
fn parse_view(raw: &str) -> CliResult<(Make2DView, &'static str)> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "top" => Ok((Make2DView::Top, "top")),
        "front" => Ok((Make2DView::Front, "front")),
        "right" => Ok((Make2DView::Right, "right")),
        "perspective" | "persp" | "3d" => Ok((Make2DView::Perspective, "perspective")),
        "4view" | "quad" | "4" => Ok((Make2DView::FourView, "4view")),
        other => Err(format!(
            "--views '{other}': expected 4view|top|front|right|perspective"
        )),
    }
}

fn parse_positive_mm(raw: &str, flag: &str) -> CliResult<f64> {
    let value: f64 = raw
        .parse()
        .map_err(|_| format!("--{flag} '{raw}': expected a number"))?;
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("--{flag} {value}: expected a positive number"));
    }
    Ok(value)
}

fn parse_make2d_args(tokens: &[String]) -> CliResult<Make2dArgs> {
    let mut parsed = Make2dArgs::default();
    let mut index = 0usize;
    while index < tokens.len() {
        let token = &tokens[index];
        // `-o <path>` / `-o=<path>`
        if token == "-o" {
            index += 1;
            parsed.output = Some(
                tokens
                    .get(index)
                    .cloned()
                    .ok_or_else(|| "--out needs a value".to_string())?,
            );
            index += 1;
            continue;
        }
        if let Some(value) = token.strip_prefix("-o=") {
            if value.is_empty() {
                return Err("--out needs a value".to_string());
            }
            parsed.output = Some(value.to_string());
            index += 1;
            continue;
        }
        if token == "--hidden" {
            parsed.hidden = true;
            index += 1;
            continue;
        }
        if token == "--json" {
            parsed.json = true;
            index += 1;
            continue;
        }
        if let Some(rest) = token.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((key, value)) => (key, Some(value.to_string())),
                None => (rest, None),
            };
            match key {
                "out" | "views" | "view" | "width-mm" | "height-mm" | "param" | "hidden"
                | "json" => {}
                other => return Err(format!("unknown option '--{other}'")),
            }
            if key == "hidden" || key == "json" {
                if inline.is_some() && key == "json" {
                    return Err("--json does not take a value".to_string());
                }
                if key == "hidden" {
                    match inline.as_deref() {
                        None | Some("true") | Some("1") => parsed.hidden = true,
                        Some("false") | Some("0") => parsed.hidden = false,
                        Some(other) => {
                            return Err(format!(
                                "--hidden '{other}': expected true/false/1/0"
                            ));
                        }
                    }
                } else {
                    parsed.json = true;
                }
                index += 1;
                continue;
            }
            let value = match inline {
                Some(value) => value,
                None => {
                    index += 1;
                    tokens
                        .get(index)
                        .cloned()
                        .ok_or_else(|| format!("--{key} needs a value"))?
                }
            };
            match key {
                "out" => parsed.output = Some(value),
                "views" | "view" => parsed.views = value,
                "width-mm" => parsed.width_mm = parse_positive_mm(&value, "width-mm")?,
                "height-mm" => parsed.height_mm = parse_positive_mm(&value, "height-mm")?,
                "param" => {
                    let (param_key, param_value) =
                        value.split_once('=').ok_or_else(|| {
                            format!("--param '{value}': expected key=value")
                        })?;
                    let param_key = param_key.trim();
                    if param_key.is_empty() {
                        return Err(format!("--param '{value}': expected key=value"));
                    }
                    parsed
                        .params
                        .push((param_key.to_string(), param_value.to_string()));
                }
                _ => unreachable!("option keys are validated above"),
            }
            index += 1;
            continue;
        }
        if token.starts_with('-')
            && token.len() > 1
            && !token[1..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || c == '.')
        {
            return Err(format!("unknown option '{token}'"));
        }
        if parsed.input.is_some() {
            return Err("make2d takes exactly one input path".to_string());
        }
        parsed.input = Some(token.clone());
        index += 1;
    }
    Ok(parsed)
}

/// Run the `make2d` subcommand: project `input` into a drafting drawing
/// and write it as SVG or DXF (chosen by the `--out` extension).
pub(crate) fn run_make2d(args: &[String]) -> CliResult<Value> {
    let parsed = parse_make2d_args(args)?;
    let input = parsed
        .input
        .clone()
        .ok_or_else(|| "make2d needs an input path".to_string())?;
    let output = parsed
        .output
        .clone()
        .ok_or_else(|| "make2d needs --out <out.svg|out.dxf>".to_string())?;
    let (view, view_name) = parse_view(&parsed.views)?;

    let input_path = Path::new(&input);
    let (doc, applied_params) = if parsed.params.is_empty() {
        (load_any(input_path, None)?, Vec::new())
    } else {
        let is_json = input_path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        if !is_json {
            return Err("--param overrides only apply to blueprint .json inputs".to_string());
        }
        let text = std::fs::read_to_string(input_path)
            .map_err(|e| format!("failed to read {}: {e}", input_path.display()))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| format!("failed to parse JSON {}: {e}", input_path.display()))?;
        doc_from_json_value_with_params(&value, &parsed.params)?
    };

    let result = make_2d_projection(&doc.meshes, &doc.curves, view, parsed.hidden);
    let visible_segments = result.segments.iter().filter(|seg| !seg.hidden).count();
    let hidden_segments = result.segments.len() - visible_segments;

    let out_path = Path::new(&output);
    let extension = out_path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .unwrap_or_default();
    let (format, content) = match extension.as_str() {
        "svg" => (
            "svg",
            export_make2d_svg(&result, parsed.width_mm, parsed.height_mm),
        ),
        "dxf" => ("dxf", export_make2d_dxf(&result)),
        other => {
            return Err(format!(
                "make2d --out must end in .svg or .dxf, got '{other}'"
            ));
        }
    };
    std::fs::write(out_path, &content)
        .map_err(|e| format!("failed to write {}: {e}", out_path.display()))?;

    Ok(json!({
        "ok": true,
        "command": "make2d",
        "input": input,
        "output": output,
        "format": format,
        "view": view_name,
        "hidden": parsed.hidden,
        "width_mm": parsed.width_mm,
        "height_mm": parsed.height_mm,
        "visible_segments": visible_segments,
        "hidden_segments": hidden_segments,
        "segment_count": result.segments.len(),
        "bounds": {
            "min": result.bounds_min,
            "max": result.bounds_max,
        },
        "applied_params": applied_params,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::SceneDoc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    fn args(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| (*s).to_string()).collect()
    }

    fn temp_path(name: &str, extension: &str) -> std::path::PathBuf {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_cli_make2d_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn box_scene(name: &str) -> std::path::PathBuf {
        let path = temp_path(name, "json");
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.save(&path).unwrap();
        path
    }

    fn slider_blueprint() -> String {
        r#"{
          "version": "1.0", "name": "make2d-param-test", "description": "",
          "nodes": [
            {"id":"width_slider","kind":"input.float_slider","position":[0,0],
             "label":"Width",
             "params":{"value":{"kind":"Float","value":2.0},
                       "min":{"kind":"Float","value":0.0},
                       "max":{"kind":"Float","value":10.0}}},
            {"id":"box","kind":"solid.box","position":[0,0],
             "params":{"depth":{"kind":"Float","value":3.0},
                       "height":{"kind":"Float","value":4.0}},
             "label":null},
            {"id":"vp","kind":"output.viewport","position":[0,0],
             "params":{"name":{"kind":"String","value":"B"}},"label":null}
          ],
          "wires": [
            {"id":"w1","from_node":"width_slider","from_pin":"value",
             "to_node":"box","to_pin":"width"},
            {"id":"w2","from_node":"box","from_pin":"geometry",
             "to_node":"vp","to_pin":"geometry"}
          ]
        }"#
        .to_string()
    }

    #[test]
    fn make2d_svg_output() {
        let input = box_scene("svg_input");
        let out = temp_path("svg_out", "svg");
        let value = run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--views",
            "top",
            "--width-mm",
            "100",
            "--height-mm",
            "50",
            "--json",
        ]))
        .unwrap();
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["command"], json!("make2d"));
        assert_eq!(value["format"], json!("svg"));
        assert_eq!(value["view"], json!("top"));
        assert_eq!(value["width_mm"], json!(100.0));
        assert_eq!(value["height_mm"], json!(50.0));
        assert!(value["visible_segments"].as_u64().unwrap() > 0);
        assert_eq!(value["hidden_segments"], json!(0));
        assert!(value["bounds"]["max"][0].as_f64().unwrap() > 0.0);
        let svg = std::fs::read_to_string(&out).unwrap();
        assert!(svg.contains("<svg"), "missing svg root: {svg}");
        assert!(svg.contains("Make2D-Visible"), "missing visible group");
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn make2d_dxf_output() {
        let input = box_scene("dxf_input");
        let out = temp_path("dxf_out", "dxf");
        let value = run_make2d(&args(&[
            input.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
            "--views",
            "front",
        ]))
        .unwrap();
        assert_eq!(value["format"], json!("dxf"));
        assert_eq!(value["view"], json!("front"));
        assert!(value["visible_segments"].as_u64().unwrap() > 0);
        let dxf = std::fs::read_to_string(&out).unwrap();
        assert!(dxf.contains("ENTITIES"), "missing DXF entities section");
        assert!(dxf.contains("Make2D_Visible"), "missing visible layer");
        assert!(dxf.contains("LINE"), "missing LINE entities");
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn make2d_views_4view() {
        let input = box_scene("four_input");
        let out = temp_path("four_out", "svg");
        let value = run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--views",
            "4view",
        ]))
        .unwrap();
        assert_eq!(value["view"], json!("4view"));
        // Four views of a box produce far more segments than one view.
        assert!(value["visible_segments"].as_u64().unwrap() > 16);
        let max_x = value["bounds"]["max"][0].as_f64().unwrap();
        let max_y = value["bounds"]["max"][1].as_f64().unwrap();
        assert!(max_x > 2.0 && max_y > 2.0, "2x2 layout bounds {max_x} x {max_y}");
        assert!(std::fs::read_to_string(&out).unwrap().contains("<line"));
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn make2d_hidden_flag_includes_hidden_segments() {
        let input = box_scene("hidden_input");
        let plain_out = temp_path("hidden_plain", "svg");
        let hidden_out = temp_path("hidden_flag", "svg");

        let plain = run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            plain_out.to_str().unwrap(),
            "--views",
            "top",
        ]))
        .unwrap();
        assert_eq!(plain["hidden"], json!(false));
        assert_eq!(plain["hidden_segments"], json!(0));

        let with_hidden = run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            hidden_out.to_str().unwrap(),
            "--views",
            "top",
            "--hidden",
        ]))
        .unwrap();
        assert_eq!(with_hidden["hidden"], json!(true));
        // The underside of the closed box is occluded from the top.
        assert!(
            with_hidden["hidden_segments"].as_u64().unwrap() > 0,
            "expected hidden segments with --hidden: {with_hidden}"
        );
        assert!(
            with_hidden["segment_count"].as_u64().unwrap()
                > plain["segment_count"].as_u64().unwrap()
        );
        let svg = std::fs::read_to_string(&hidden_out).unwrap();
        assert!(svg.contains("Make2D-Hidden"), "missing hidden group");
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&plain_out);
        let _ = std::fs::remove_file(&hidden_out);
    }

    #[test]
    fn make2d_param_override_on_blueprint_json() {
        let input = temp_path("param_input", "json");
        std::fs::write(&input, slider_blueprint()).unwrap();
        let out = temp_path("param_out", "svg");
        let value = run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--views",
            "top",
            "--param",
            "Width=5",
        ]))
        .unwrap();
        assert_eq!(value["view"], json!("top"));
        let applied = value["applied_params"].as_array().unwrap();
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0]["node_id"], json!("width_slider"));
        // Width 5 -> top view spans x in [-2.5, 2.5].
        let bounds = &value["bounds"];
        assert!((bounds["min"][0].as_f64().unwrap() + 2.5).abs() < 1e-6);
        assert!((bounds["max"][0].as_f64().unwrap() - 2.5).abs() < 1e-6);
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn make2d_invalid_args_are_errors() {
        let input = box_scene("invalid_input");
        let out = temp_path("invalid_out", "svg");

        // Missing input.
        assert!(run_make2d(&args(&["--out", out.to_str().unwrap()])).is_err());
        // Missing --out.
        assert!(run_make2d(&args(&[input.to_str().unwrap()])).is_err());
        // Bogus view.
        assert!(run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--views",
            "bogus",
        ]))
        .is_err());
        // Unsupported output extension.
        let png = temp_path("invalid_out", "png");
        assert!(run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            png.to_str().unwrap(),
        ]))
        .is_err());
        // Non-positive paper size and malformed --param.
        assert!(run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--width-mm",
            "0",
        ]))
        .is_err());
        assert!(run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--param",
            "noequals",
        ]))
        .is_err());
        // Unknown option.
        assert!(run_make2d(&args(&[
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--bogus",
        ]))
        .is_err());

        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_file(&png);
    }
}
