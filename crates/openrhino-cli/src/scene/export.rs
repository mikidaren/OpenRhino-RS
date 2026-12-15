//! Loading, inspection, conversion and CAD/JSON export for `SceneDoc`.

use std::collections::HashMap;
use std::path::Path;

use openrhino_blueprint::{evaluate_graph, BlueprintGraph, NodeInstance, PinValue};
use openrhino_geom::{io, mesh_volume_and_area, Curve, CurveKind, TriMesh, Vec3};
use openrhino_nurbs::{ControlPoint, NurbsSurface};
use serde_json::{json, Value};

use super::{bbox_value, ensure_parent, extension, CliResult, LayerState, SceneDoc};

impl SceneDoc {
    /// Export by file extension: `.step/.stp`, `.iges/.igs`, `.obj`, `.stl`
    /// (binary), `.dxf`, `.gltf`, `.glb`, `.ply`, `.off`, `.dae`, `.x3d`,
    /// `.svg`, `.pdf`, `.3dm` or `.json` (the scene document itself).
    /// `.svg`/`.pdf` write the Top-view Make2D drafting projection.
    pub fn export_to(&self, path: &Path) -> CliResult<()> {
        ensure_parent(path)?;
        match extension(path).as_str() {
            "step" | "stp" => {
                if !self.nurbs_solids.is_empty() || !self.nurbs_curves.is_empty() {
                    openrhino_nurbs::export_brep_step_nurbs(
                        &self.nurbs_solids,
                        &self.nurbs_curves,
                        path,
                    )
                    .map_err(|e| format!("failed to export STEP {}: {e}", path.display()))
                } else {
                    io::export_step_ap214(&self.meshes, &self.curves, path)
                        .map_err(|e| format!("failed to export STEP {}: {e}", path.display()))
                }
            }
            "iges" | "igs" => io::export_iges(&self.meshes, &self.curves, path)
                .map_err(|e| format!("failed to export IGES {}: {e}", path.display())),
            "obj" => io::export_obj(&self.meshes, path)
                .map_err(|e| format!("failed to export OBJ {}: {e}", path.display())),
            "stl" => io::export_stl_binary(&self.meshes, path)
                .map_err(|e| format!("failed to export STL {}: {e}", path.display())),
            "dxf" => io::export_dxf(&self.meshes, &self.curves, path)
                .map_err(|e| format!("failed to export DXF {}: {e}", path.display())),
            "gltf" => io::export_gltf(&self.meshes, path)
                .map_err(|e| format!("failed to export glTF {}: {e}", path.display())),
            "glb" => io::export_glb(&self.meshes, path)
                .map_err(|e| format!("failed to export GLB {}: {e}", path.display())),
            "ply" => io::export_ply(&self.meshes, path)
                .map_err(|e| format!("failed to export PLY {}: {e}", path.display())),
            "off" => io::export_off(&self.meshes, path)
                .map_err(|e| format!("failed to export OFF {}: {e}", path.display())),
            "dae" => io::export_dae(&self.meshes, path)
                .map_err(|e| format!("failed to export COLLADA {}: {e}", path.display())),
            "x3d" => io::export_x3d(&self.meshes, path)
                .map_err(|e| format!("failed to export X3D {}: {e}", path.display())),
            "svg" => io::export_svg_2d(
                &self.meshes,
                &self.curves,
                openrhino_geom::drafting_r6::Make2DView::Top,
                false,
                path,
            )
            .map_err(|e| format!("failed to export SVG {}: {e}", path.display())),
            "pdf" => io::export_pdf_2d(
                &self.meshes,
                &self.curves,
                openrhino_geom::drafting_r6::Make2DView::Top,
                false,
                path,
            )
            .map_err(|e| format!("failed to export PDF {}: {e}", path.display())),
            "3dm" => io::export_3dm(&self.meshes, &self.curves, path)
                .map_err(|e| format!("failed to export 3DM {}: {e}", path.display())),
            "json" => self.save(path),
            other => Err(format!(
                "unsupported output format '.{other}' for {}; supported: step, iges, obj, stl, dxf, gltf, glb, ply, off, dae, x3d, svg, pdf, 3dm, json",
                path.display()
            )),
        }
    }
}

pub fn load_blueprint(path: &Path) -> CliResult<BlueprintGraph> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse blueprint JSON {}: {e}", path.display()))
}

/// Evaluate a blueprint graph into a scene document; any error-severity
/// diagnostic fails the evaluation. The exact B-Rep solids and NURBS
/// curves produced by the graph are carried onto the document so
/// `.step` export writes true NURBS B-reps (see [`SceneDoc::export_to`])
/// and the summary stats report them.
pub fn eval_blueprint_graph(graph: &BlueprintGraph) -> CliResult<SceneDoc> {
    let result = evaluate_graph(graph);
    let errors: Vec<&str> = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == "error")
        .map(|d| d.message.as_str())
        .collect();
    if !errors.is_empty() {
        return Err(format!(
            "blueprint evaluation failed: {}",
            errors.join("; ")
        ));
    }
    let mut doc = SceneDoc::from_parts(result.meshes, result.curves);
    doc.nurbs_solids = result.nurbs_solids;
    doc.nurbs_curves = result.nurbs_curves;
    Ok(doc)
}

/// Build a scene from a JSON value: a blueprint graph (optionally wrapped
/// under `graph`/`blueprint`) is evaluated, anything else is read as a
/// [`SceneDoc`].
pub fn doc_from_json_value(value: &Value) -> CliResult<SceneDoc> {
    if let Value::Object(map) = value {
        if map.contains_key("nodes") {
            let graph: BlueprintGraph = serde_json::from_value(value.clone())
                .map_err(|e| format!("failed to parse blueprint graph: {e}"))?;
            return eval_blueprint_graph(&graph);
        }
        for key in ["graph", "blueprint"] {
            if let Some(inner) = map.get(key) {
                return doc_from_json_value(inner);
            }
        }
    }
    serde_json::from_value(value.clone())
        .map_err(|e| format!("failed to parse scene JSON: {e}"))
}

/// Build a scene from a JSON value, applying `--param` overrides to the
/// blueprint graph first. Returns the document plus the applied overrides.
pub fn doc_from_json_value_with_params(
    value: &Value,
    params: &[(String, String)],
) -> CliResult<(SceneDoc, Vec<Value>)> {
    if let Value::Object(map) = value {
        if map.contains_key("nodes") {
            let mut graph: BlueprintGraph = serde_json::from_value(value.clone())
                .map_err(|e| format!("failed to parse blueprint graph: {e}"))?;
            let applied = apply_param_overrides(&mut graph, params)?;
            return Ok((eval_blueprint_graph(&graph)?, applied));
        }
        for key in ["graph", "blueprint"] {
            if let Some(inner) = map.get(key) {
                return doc_from_json_value_with_params(inner, params);
            }
        }
    }
    if params.is_empty() {
        Ok((doc_from_json_value(value)?, Vec::new()))
    } else {
        Err("--param overrides only apply to blueprint graphs".to_string())
    }
}

fn parse_bool_override(raw: &str, key: &str) -> CliResult<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err(format!(
            "--param '{key}': expected true/false/1/0, got '{raw}'"
        )),
    }
}

fn parse_int_override(raw: &str, key: &str) -> CliResult<i64> {
    let trimmed = raw.trim();
    if let Ok(value) = trimmed.parse::<i64>() {
        return Ok(value);
    }
    if let Ok(value) = trimmed.parse::<f64>() {
        return Ok(value as i64);
    }
    Err(format!("--param '{key}': expected an integer, got '{raw}'"))
}

fn parse_float_override(raw: &str, key: &str) -> CliResult<f64> {
    raw.trim()
        .parse::<f64>()
        .map_err(|_| format!("--param '{key}': expected a number, got '{raw}'"))
}

fn slider_value(kind: &str, raw: &str, key: &str) -> Option<CliResult<PinValue>> {
    match kind {
        "input.float_slider" => Some(parse_float_override(raw, key).map(PinValue::Float)),
        "input.int_slider" => Some(parse_int_override(raw, key).map(PinValue::Int)),
        "input.bool_toggle" => Some(parse_bool_override(raw, key).map(PinValue::Bool)),
        _ => None,
    }
}

fn override_from_existing(existing: &PinValue, raw: &str, key: &str) -> CliResult<PinValue> {
    match existing {
        PinValue::Float(_) => parse_float_override(raw, key).map(PinValue::Float),
        PinValue::Int(_) => parse_int_override(raw, key).map(PinValue::Int),
        PinValue::Bool(_) => parse_bool_override(raw, key).map(PinValue::Bool),
        PinValue::String(_) => Ok(PinValue::String(raw.to_string())),
        PinValue::Vec3(_) => {
            let parts: Vec<&str> = raw.split(',').collect();
            if parts.len() != 3 {
                return Err(format!(
                    "--param '{key}': expected a vector 'x,y,z', got '{raw}'"
                ));
            }
            let mut coords = [0.0; 3];
            for (slot, part) in coords.iter_mut().zip(parts.iter()) {
                *slot = parse_float_override(part.trim(), key)?;
            }
            Ok(PinValue::Vec3(Vec3::new(coords[0], coords[1], coords[2])))
        }
        other => Err(format!(
            "--param '{key}': cannot override a {:?} parameter from text",
            other.pin_type()
        )),
    }
}

fn inferred_override(raw: &str) -> PinValue {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "true" => return PinValue::Bool(true),
        "false" => return PinValue::Bool(false),
        _ => {}
    }
    if let Ok(value) = trimmed.parse::<f64>() {
        return PinValue::Float(value);
    }
    PinValue::String(raw.to_string())
}

fn pin_value_json(value: &PinValue) -> Value {
    match value {
        PinValue::Float(v) => json!(v),
        PinValue::Int(v) => json!(v),
        PinValue::Bool(v) => json!(v),
        PinValue::String(v) => json!(v),
        PinValue::Vec3(v) => json!([v.x, v.y, v.z]),
        _ => Value::Null,
    }
}

fn find_param_key(node: &NodeInstance, wanted: &str) -> Option<String> {
    node.params
        .keys()
        .find(|existing| existing.eq_ignore_ascii_case(wanted))
        .cloned()
}

fn node_matches(node: &NodeInstance, key: &str) -> bool {
    node.id.eq_ignore_ascii_case(key)
        || node
            .label
            .as_deref()
            .is_some_and(|label| label.eq_ignore_ascii_case(key))
}

fn applied_entry(key: &str, node: &NodeInstance, param: &str, value: &PinValue) -> Value {
    json!({
        "key": key,
        "node_id": node.id,
        "param": param,
        "value": pin_value_json(value),
    })
}

/// Apply `--param key=value` overrides to a blueprint graph in place.
///
/// A bare `key` matches nodes whose id or label equals `key`
/// (case-insensitive); slider nodes take the value in their `"value"`
/// param, typed by slider kind. The dotted form `<node>.<param>=value`
/// overrides any node's float/int/bool/string (or vec3) parameter,
/// preserving the existing parameter's type when one is present.
/// Returns one `applied_params` entry per affected node.
pub fn apply_param_overrides(
    graph: &mut BlueprintGraph,
    params: &[(String, String)],
) -> CliResult<Vec<Value>> {
    let mut applied = Vec::new();
    for (key, raw) in params {
        if let Some((node_key, param_key)) = key.split_once('.') {
            if param_key.is_empty() {
                return Err(format!("--param '{key}': missing parameter name after '.'"));
            }
            let node_index = graph
                .nodes
                .iter()
                .position(|node| node_matches(node, node_key))
                .ok_or_else(|| {
                    format!("--param '{key}': no node matches '{node_key}' by id or label")
                })?;
            let node = &mut graph.nodes[node_index];
            let existing_key = find_param_key(node, param_key);
            let canonical = existing_key.clone().unwrap_or_else(|| param_key.to_string());
            let new_value = if canonical.eq_ignore_ascii_case("value") {
                match slider_value(&node.kind, raw, key).transpose()? {
                    Some(value) => value,
                    None => match existing_key.as_deref() {
                        Some(existing_name) => {
                            let existing = node.params[existing_name].clone();
                            override_from_existing(&existing, raw, key)?
                        }
                        None => inferred_override(raw),
                    },
                }
            } else {
                match existing_key.as_deref() {
                    Some(existing_name) => {
                        let existing = node.params[existing_name].clone();
                        override_from_existing(&existing, raw, key)?
                    }
                    None => inferred_override(raw),
                }
            };
            node.params.insert(canonical.clone(), new_value.clone());
            applied.push(applied_entry(key, node, &canonical, &new_value));
        } else {
            let indices: Vec<usize> = graph
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node_matches(node, key))
                .map(|(index, _)| index)
                .collect();
            if indices.is_empty() {
                return Err(format!(
                    "--param '{key}': no node matches by id or label"
                ));
            }
            for index in indices {
                let node = &mut graph.nodes[index];
                let existing_key = find_param_key(node, "value");
                let new_value = match slider_value(&node.kind, raw, key).transpose()? {
                    Some(value) => value,
                    None => match existing_key.as_deref() {
                        Some(existing_name) => {
                            let existing = node.params[existing_name].clone();
                            override_from_existing(&existing, raw, key)?
                        }
                        None => {
                            return Err(format!(
                                "--param '{key}': node '{}' ({}) is not a slider and has no \
                                 'value' param; use --param {}.<param>=<value>",
                                node.id, node.kind, node.id
                            ))
                        }
                    },
                };
                let canonical = existing_key.unwrap_or_else(|| "value".to_string());
                node.params.insert(canonical.clone(), new_value.clone());
                applied.push(applied_entry(key, node, &canonical, &new_value));
            }
        }
    }
    Ok(applied)
}

/// Parse a comma-separated list of Z heights for `inspect --sections`.
pub fn parse_section_heights(text: &str) -> CliResult<Vec<f64>> {
    let mut heights = Vec::new();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let value: f64 = part
            .parse()
            .map_err(|_| format!("--sections: expected a number, got '{part}'"))?;
        if !value.is_finite() {
            return Err(format!("--sections: height must be finite, got '{part}'"));
        }
        heights.push(value);
    }
    if heights.is_empty() {
        return Err("--sections needs at least one Z height".to_string());
    }
    Ok(heights)
}

fn push_unique_point(points: &mut Vec<(f64, f64)>, x: f64, y: f64) {
    let duplicate = points
        .iter()
        .any(|(px, py)| (px - x).abs() <= 1e-6 && (py - y).abs() <= 1e-6);
    if !duplicate {
        points.push((x, y));
    }
}

/// Cross-section silhouettes of a document at the given Z heights: for
/// each height, the unique edge-plane intersection points (plus vertices
/// within 1e-3 of the plane) over all mesh triangles, with their XY extents.
pub fn section_silhouettes(doc: &SceneDoc, heights: &[f64]) -> Vec<Value> {
    heights
        .iter()
        .map(|&z| {
            let mut points: Vec<(f64, f64)> = Vec::new();
            for mesh in &doc.meshes {
                for tri in mesh.indices.chunks_exact(3) {
                    let indices = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                    if indices.iter().any(|&i| i >= mesh.positions.len()) {
                        continue;
                    }
                    let verts = [
                        Vec3::from_f32(mesh.positions[indices[0]]),
                        Vec3::from_f32(mesh.positions[indices[1]]),
                        Vec3::from_f32(mesh.positions[indices[2]]),
                    ];
                    let min_z = verts.iter().map(|v| v.z).fold(f64::INFINITY, f64::min);
                    let max_z =
                        verts.iter().map(|v| v.z).fold(f64::NEG_INFINITY, f64::max);
                    if z < min_z - 1e-3 || z > max_z + 1e-3 {
                        continue;
                    }
                    for vertex in &verts {
                        if (vertex.z - z).abs() <= 1e-3 {
                            push_unique_point(&mut points, vertex.x, vertex.y);
                        }
                    }
                    for (a, b) in [
                        (verts[0], verts[1]),
                        (verts[1], verts[2]),
                        (verts[2], verts[0]),
                    ] {
                        if (a.z - z) * (b.z - z) < 0.0 {
                            let t = (z - a.z) / (b.z - a.z);
                            let hit = a.lerp(b, t);
                            push_unique_point(&mut points, hit.x, hit.y);
                        }
                    }
                }
            }
            if points.is_empty() {
                json!({
                    "z": z,
                    "hit_points": 0,
                    "points": [],
                    "min_x": null,
                    "max_x": null,
                    "min_y": null,
                    "max_y": null,
                    "width_x": null,
                    "width_y": null,
                })
            } else {
                let min_x = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
                let max_x =
                    points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
                let min_y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
                let max_y =
                    points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
                json!({
                    "z": z,
                    "hit_points": points.len(),
                    "points": points.iter().map(|(x, y)| json!([x, y, z])).collect::<Vec<_>>(),
                    "min_x": min_x,
                    "max_x": max_x,
                    "min_y": min_y,
                    "max_y": max_y,
                    "width_x": max_x - min_x,
                    "width_y": max_y - min_y,
                })
            }
        })
        .collect()
}

pub fn load_any_json(path: &Path) -> CliResult<SceneDoc> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse JSON {}: {e}", path.display()))?;
    doc_from_json_value(&value)
}

/// Read native SKP geometry with the same decoder and metre/Z-up contract as
/// the library. Keep the report separate from the existing SceneDoc schema.
fn load_skp_scene(path: &Path, include_hidden_layers: bool) -> CliResult<(SceneDoc, Value)> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let metadata = tomo_skp::inspect_skp_bytes(&bytes)
        .map_err(|e| format!("failed to inspect SKP {}: {e}", path.display()))?;
    let opts = tomo_skp::SkpImportOptions { include_hidden_layers, ..Default::default() };
    let payload = tomo_skp::import_skp_bytes(&bytes, &opts).map_err(|e| {
        format!("failed to import SKP {}: {e}; metadata={}", path.display(), json!(metadata))
    })?;
    let mut skipped = payload.skipped;
    let mut warnings = payload.warnings;
    let mut meshes = Vec::new();
    let mut curves = Vec::new();
    let mut curve_layers = Vec::new();
    for source in payload.meshes {
        // A primitive can survive decoding with no nondegenerate faces.
        // Such vertices alone are not a successful mesh import.
        if source.indices.is_empty() {
            let reason = "no valid triangles remain in primitive".to_string();
            warnings.push(format!("SKP mesh {}: {reason}", source.name));
            skipped.push(tomo_skp::SkpSkippedItem {
                kind: "emptyMesh".into(), name: source.name, reason,
            });
            continue;
        }
        let mut mesh = TriMesh::new(source.name);
        mesh.layer = source.layer;
        mesh.color = source.color;
        mesh.opacity = source.opacity as f32;
        // These positions have already passed the native Float32 guard.
        // No recentering or second unit conversion.
        mesh.positions = source.positions.into_iter().map(|p| p.map(|x| x as f32)).collect();
        mesh.normals = source.normals.into_iter().map(|p| p.map(|x| x as f32)).collect();
        mesh.indices = source.indices;
        mesh.edges = source.edges.into_iter().map(|p| p.map(|x| x as f32)).collect();
        meshes.push(mesh);
    }
    for source in payload.curves {
        if source.points.len() < 2 || source.points.iter().all(|p| *p == source.points[0]) {
            let reason = "curve has fewer than two distinct points".to_string();
            warnings.push(format!("SKP curve {}: {reason}", source.name));
            skipped.push(tomo_skp::SkpSkippedItem {
                kind: "emptyCurve".into(), name: source.name, reason,
            });
            continue;
        }
        curve_layers.push(json!({"index": curves.len(), "layer": source.layer, "name": source.name}));
        curves.push(Curve {
            points: source.points.into_iter().map(|p| Vec3::new(p[0],p[1],p[2])).collect(),
            closed: source.closed,
            kind: CurveKind::Polyline,
        });
    }
    let mut doc = SceneDoc::from_parts(meshes, curves);
    doc.layers = payload.layers.into_iter().map(|layer| LayerState {
        name: layer.name, visible: layer.visible, locked: false, color: Some(layer.color),
    }).collect();
    let report = json!({
        "metadata": metadata,
        "units": "metres",
        "up_axis": "Z",
        "include_hidden_layers": include_hidden_layers,
        "skipped_count": skipped.len(),
        "skipped_count_unit": "diagnostic records (not unique objects)",
        "skipped": skipped,
        "warnings": warnings,
        // SceneDoc Curve has no layer field; retain source association in the CLI report.
        "curve_layers": curve_layers,
    });
    if doc.meshes.is_empty() && doc.curves.is_empty() {
        return Err(format!("SKP import rejected: no usable geometry in {}; skp={report}", path.display()));
    }
    Ok((doc, report))
}

fn load_any_with_skp_report(path: &Path, include_hidden_layers: bool) -> CliResult<(SceneDoc, Option<Value>)> {
    if extension(path) == "skp" {
        let (doc, report) = load_skp_scene(path, include_hidden_layers)?;
        Ok((doc, Some(report)))
    } else if include_hidden_layers {
        Err("--include-hidden-layers applies only to SKP inputs".into())
    } else {
        Ok((load_any(path, None)?, None))
    }
}

/// Load a scene from any supported input: `.json` (scene or blueprint),
/// `.step`/`.stp`, `.obj`, `.stl`, `.off`, `.dxf`, `.gltf`/`.glb`,
/// `.ply`, `.3dm`, `.svg` (curves), `.iges`/`.igs` (native IGES), `.skp`.
///
/// The `_legacy` parameter is retained for call-site arity compatibility
/// and is ignored; all import/export here is native.
pub fn load_any(path: &Path, _legacy: Option<&str>) -> CliResult<SceneDoc> {
    match extension(path).as_str() {
        "json" => load_any_json(path),
        "skp" => {
            let (doc, report) = load_skp_scene(path, false)?;
            if report["skipped_count"] != 0 || report["warnings"].as_array().is_some_and(|a| !a.is_empty()) {
                eprintln!("{}", json!({"skp": report}));
            }
            Ok(doc)
        }
        "obj" => {
            let meshes = io::import_obj(path)
                .map_err(|e| format!("failed to import OBJ {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        "step" | "stp" => {
            // Prefer the exact NURBS importer: it recovers B-Rep
            // solids, surfaces and curves from B-spline entities.
            if let Ok(imported) = openrhino_nurbs::import_step_nurbs(path) {
                if !imported.solids.is_empty()
                    || !imported.surfaces.is_empty()
                    || !imported.curves.is_empty()
                {
                    let mut meshes: Vec<TriMesh> = Vec::new();
                    for solid in &imported.solids {
                        let mesh = solid.tessellate(16, 16);
                        if mesh.triangle_count() > 0 {
                            meshes.push(mesh);
                        }
                    }
                    if meshes.is_empty() {
                        let mut mesh = TriMesh::new("STEP NURBS");
                        for surface in &imported.surfaces {
                            mesh.merge(&surface.tessellate(16, 16, "STEP NURBS"));
                        }
                        if mesh.triangle_count() > 0 {
                            meshes.push(mesh);
                        }
                    }
                    let curves: Vec<openrhino_geom::Curve> = imported
                        .curves
                        .iter()
                        .map(|curve| curve.to_polyline_curve(64))
                        .collect();
                    let mut doc = SceneDoc::from_parts(meshes, curves);
                    doc.nurbs_solids = imported.solids;
                    doc.nurbs_curves = imported.curves;
                    return Ok(doc);
                }
            }
            // No NURBS entities: fall back to the faceted reader.
            let (mut meshes, curves) = io::import_step_basic(path)
                .map_err(|e| format!("failed to import STEP {}: {e}", path.display()))?;
            if meshes.is_empty() {
                // The faceted reader cannot tessellate the true NURBS
                // STEP written from B-Rep solids; fall back to parsing
                // its B-spline surfaces directly.
                let nurbs_meshes = nurbs_step_meshes(path);
                if !nurbs_meshes.is_empty() {
                    meshes = nurbs_meshes;
                }
            }
            Ok(SceneDoc::from_parts(meshes, curves))
        }
        "iges" | "igs" => io::import_iges(path)
            .map(|(meshes, curves)| SceneDoc::from_parts(meshes, curves))
            .map_err(|e| format!("failed to import IGES {}: {e}", path.display())),
        "dxf" => {
            let (meshes, curves) = io::import_dxf(path)
                .map_err(|e| format!("failed to import DXF {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, curves))
        }
        "gltf" | "glb" => {
            let meshes = io::import_gltf_or_glb(path)
                .map_err(|e| format!("failed to import glTF/GLB {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        "ply" => {
            let meshes = io::import_ply(path)
                .map_err(|e| format!("failed to import PLY {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        "3dm" => {
            let (meshes, curves) = io::import_3dm(path)
                .map_err(|e| format!("failed to import 3DM {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, curves))
        }
        "stl" => {
            let meshes = io::import_stl(path)
                .map_err(|e| format!("failed to import STL {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        "off" => {
            let meshes = io::import_off(path)
                .map_err(|e| format!("failed to import OFF {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        "svg" => {
            let curves = io::import_svg(path)
                .map_err(|e| format!("failed to import SVG {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(Vec::new(), curves))
        }
        other => Err(format!(
            "unsupported input format '.{other}' for {}; supported: json, step, stp, iges, igs, obj, stl, off, dxf, gltf, glb, ply, svg, 3dm, skp",
            path.display()
        )),
    }
}

/// Detailed inspection of a file: top-level summary plus per-object rows.
#[cfg(test)]
pub fn inspect_path(path: &Path, _legacy: Option<&str>) -> CliResult<Value> {
    inspect_path_with_sections(path, None, None)
}

/// Like [`inspect_path`], additionally reporting cross-section
/// silhouettes (`"sections"`) when Z heights are supplied.
pub fn inspect_path_with_sections(
    path: &Path,
    _legacy: Option<&str>,
    sections: Option<&[f64]>,
) -> CliResult<Value> {
    inspect_with_preview(path, None, sections)
}

pub fn inspect_with_preview(
    path: &Path,
    height: Option<f64>,
    sections: Option<&[f64]>,
) -> CliResult<Value> {
    inspect_with_skp_options(path, height, sections, false)
}

pub fn inspect_with_skp_options(
    path: &Path,
    height: Option<f64>,
    sections: Option<&[f64]>,
    include_hidden_layers: bool,
) -> CliResult<Value> {
    let (doc, report) = load_any_with_skp_report(path, include_hidden_layers)?;
    let mut objects: Vec<Value> = Vec::new();
    for (index, mesh) in doc.meshes.iter().enumerate() {
        let (volume, area) = mesh_volume_and_area(mesh);
        objects.push(json!({
            "index": index,
            "type": "mesh",
            "name": mesh.name,
            "vertices": mesh.vertex_count(),
            "vertex_count": mesh.vertex_count(),
            "triangles": mesh.triangle_count(),
            "triangle_count": mesh.triangle_count(),
            "bbox": bbox_value(&mesh.bounding_box()),
            "volume": volume.abs(),
            "area": area,
            "surface_area": area,
        }));
    }
    for (index, curve) in doc.curves.iter().enumerate() {
        objects.push(json!({
            "index": index,
            "type": "curve",
            "kind": format!("{:?}", curve.kind),
            "points": curve.points.len(),
            "closed": curve.closed,
            "length": curve.length(),
            "bbox": bbox_value(&curve.bounding_box()),
            "volume": 0.0,
            "area": 0.0,
            "surface_area": 0.0,
        }));
    }
    let mut value = doc.summary();
    if let Value::Object(map) = &mut value {
        map.insert("path".to_string(), json!(path.display().to_string()));
        map.insert("format".to_string(), json!(extension(path)));
        map.insert("objects".to_string(), json!(objects));
        if let Some(report) = report { map.insert("skp".into(), report); }
        if let Some(h) = height {
            let report = super::extrusion::preview(&doc.curves, h)?;
            map.insert("extrusion_preview".to_string(), report);
        }
        if let Some(heights) = sections {
            map.insert(
                "sections".to_string(),
                json!(section_silhouettes(&doc, heights)),
            );
        }
    }
    Ok(value)
}

/// Convert any supported input file to any supported output extension.
pub fn convert_file(
    input: &Path,
    output: &Path,
    _legacy: Option<&str>,
) -> CliResult<Value> {
    convert_file_with_skp_options(input, output, false)
}

pub fn convert_file_with_skp_options(
    input: &Path,
    output: &Path,
    include_hidden_layers: bool,
) -> CliResult<Value> {
    let (doc, report) = load_any_with_skp_report(input, include_hidden_layers)?;
    if let Some(ref report) = report {
        // The existing writers for these formats receive meshes only.
        // Do not report a conversion as successful if they would drop curves.
        if !doc.curves.is_empty() && matches!(extension(output).as_str(),
            "obj" | "stl" | "gltf" | "glb" | "ply" | "off" | "dae" | "x3d") {
            return Err(format!("SKP conversion refused: output format .{} would omit {} curves; use .json to retain both meshes and curves; skp={report}",
                extension(output), doc.curves.len()));
        }
    }
    doc.export_to(output)?;
    let mut value = doc.summary();
    if let Value::Object(map) = &mut value {
        if let Some(report) = report { map.insert("skp".into(), report); }
        map.insert("input".to_string(), json!(input.display().to_string()));
        map.insert("output".to_string(), json!(output.display().to_string()));
        map.insert(
            "input_format".to_string(),
            json!(extension(input)),
        );
        map.insert(
            "output_format".to_string(),
            json!(extension(output)),
        );
    }
    Ok(value)
}

// ---------------------------------------------------------------------------
// Best-effort import of true NURBS STEP files (`B_SPLINE_SURFACE_WITH_KNOTS`
// complex entities as written by `openrhino_nurbs::export_brep_step_nurbs`):
// parse each surface's control net / knots / weights and tessellate it,
// grouping faces by their `*_SHELL`. Anything unparseable is skipped, so a
// malformed file simply yields no meshes (same as the faceted reader).
// ---------------------------------------------------------------------------

fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            current.push(c);
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    current.push(chars.next().unwrap());
                } else {
                    in_string = false;
                }
            }
            continue;
        }
        match c {
            '\'' => {
                in_string = true;
                current.push(c);
            }
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() || !parts.is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn matching_paren(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    for (index, c) in text.char_indices() {
        if index < open {
            continue;
        }
        match c {
            '\'' => in_string = !in_string,
            '(' if !in_string => depth += 1,
            ')' if !in_string => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip_outer_parens(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('(') && trimmed.ends_with(')') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn parse_f64_list(text: &str) -> Option<Vec<f64>> {
    let inner = strip_outer_parens(text);
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| part.trim().parse::<f64>().ok())
        .collect()
}

fn parse_usize_list(text: &str) -> Option<Vec<usize>> {
    let inner = strip_outer_parens(text);
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|part| part.trim().parse::<usize>().ok())
        .collect()
}

fn expand_knots(multiplicities: &[usize], values: &[f64]) -> Option<Vec<f64>> {
    if multiplicities.len() != values.len() {
        return None;
    }
    let mut knots = Vec::new();
    for (&count, &value) in multiplicities.iter().zip(values.iter()) {
        for _ in 0..count {
            knots.push(value);
        }
    }
    Some(knots)
}

fn step_ref_ids(text: &str) -> Vec<usize> {
    let mut refs = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            let mut digits = String::new();
            while let Some(&next) = chars.peek() {
                if next.is_ascii_digit() {
                    digits.push(chars.next().unwrap());
                } else {
                    break;
                }
            }
            if let Ok(id) = digits.parse::<usize>() {
                refs.push(id);
            }
        }
    }
    refs
}

fn parse_cartesian_point(body: &str) -> Option<Vec3> {
    let open = body.find('(')?;
    let close = matching_paren(body, open)?;
    let args = split_top_level(&body[open + 1..close]);
    let coords = strip_outer_parens(args.get(1)?);
    let parts: Vec<f64> = coords
        .split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect();
    if parts.len() != 3 {
        return None;
    }
    Some(Vec3::new(parts[0], parts[1], parts[2]))
}

fn parse_weight_rows(body: &str) -> Option<Vec<Vec<f64>>> {
    let key = "RATIONAL_B_SPLINE_SURFACE";
    let start = body.find(key)? + key.len();
    let open = body[start..].find('(')? + start;
    let close = matching_paren(body, open)?;
    let outer = strip_outer_parens(&body[open + 1..close]);
    split_top_level(outer)
        .iter()
        .map(|row| parse_f64_list(row))
        .collect()
}

fn parse_nurbs_surface(body: &str, points: &HashMap<usize, Vec3>) -> Option<NurbsSurface> {
    let key = "B_SPLINE_SURFACE_WITH_KNOTS";
    let start = body.find(key)? + key.len();
    let open = body[start..].find('(')? + start;
    let close = matching_paren(body, open)?;
    let args = split_top_level(&body[open + 1..close]);
    if args.len() < 12 {
        return None;
    }
    let degree_u: usize = args[1].trim().parse().ok()?;
    let degree_v: usize = args[2].trim().parse().ok()?;
    let row_groups = split_top_level(strip_outer_parens(&args[3]));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for group in &row_groups {
        rows.push(step_ref_ids(group));
    }
    let num_u = rows.len();
    let num_v = rows.first().map(|row| row.len()).unwrap_or(0);
    if num_u == 0 || num_v == 0 || rows.iter().any(|row| row.len() != num_v) {
        return None;
    }
    let knots_u = expand_knots(&parse_usize_list(&args[8])?, &parse_f64_list(&args[9])?)?;
    let knots_v = expand_knots(&parse_usize_list(&args[10])?, &parse_f64_list(&args[11])?)?;
    let weights = parse_weight_rows(body).unwrap_or_default();
    let mut control_points = Vec::with_capacity(num_u * num_v);
    for (iu, row) in rows.iter().enumerate() {
        for (iv, id) in row.iter().enumerate() {
            let pos = *points.get(id)?;
            let weight = weights
                .get(iu)
                .and_then(|weights_row| weights_row.get(iv))
                .copied()
                .unwrap_or(1.0);
            control_points.push(ControlPoint { pos, weight });
        }
    }
    NurbsSurface::new(
        degree_u,
        degree_v,
        knots_u,
        knots_v,
        num_u,
        num_v,
        control_points,
    )
    .ok()
}

fn nurbs_step_meshes(path: &Path) -> Vec<TriMesh> {
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    if !content.contains("B_SPLINE_SURFACE_WITH_KNOTS") {
        return Vec::new();
    }
    let mut entities: HashMap<usize, String> = HashMap::new();
    for chunk in content.split(';') {
        let chunk = chunk.trim();
        let Some(rest) = chunk.strip_prefix('#') else {
            continue;
        };
        let Some((id_text, body)) = rest.split_once('=') else {
            continue;
        };
        if let Ok(id) = id_text.trim().parse::<usize>() {
            entities.insert(id, body.trim().to_string());
        }
    }
    let mut points: HashMap<usize, Vec3> = HashMap::new();
    for (id, body) in &entities {
        if body.starts_with("CARTESIAN_POINT") {
            if let Some(point) = parse_cartesian_point(body) {
                points.insert(*id, point);
            }
        }
    }
    let mut surfaces: HashMap<usize, NurbsSurface> = HashMap::new();
    for (id, body) in &entities {
        if body.contains("B_SPLINE_SURFACE_WITH_KNOTS") {
            if let Some(surface) = parse_nurbs_surface(body, &points) {
                surfaces.insert(*id, surface);
            }
        }
    }
    if surfaces.is_empty() {
        return Vec::new();
    }
    let mut face_surface: HashMap<usize, usize> = HashMap::new();
    for (id, body) in &entities {
        if body.starts_with("ADVANCED_FACE") {
            if let Some(surface_id) = step_ref_ids(body).last().copied() {
                face_surface.insert(*id, surface_id);
            }
        }
    }
    let mut meshes: Vec<TriMesh> = Vec::new();
    for body in entities.values() {
        if !(body.starts_with("CLOSED_SHELL") || body.starts_with("OPEN_SHELL")) {
            continue;
        }
        let mut mesh = TriMesh::new(format!("STEPMesh{}", meshes.len() + 1));
        for face_id in step_ref_ids(body) {
            if let Some(surface_id) = face_surface.get(&face_id) {
                if let Some(surface) = surfaces.get(surface_id) {
                    let part = surface.tessellate(12, 12, "STEP");
                    mesh.merge(&part);
                }
            }
        }
        if !mesh.positions.is_empty() {
            mesh.compute_flat_normals();
            meshes.push(mesh);
        }
    }
    if meshes.is_empty() {
        let mut mesh = TriMesh::new("STEPMesh1");
        for surface in surfaces.values() {
            let part = surface.tessellate(12, 12, "STEP");
            mesh.merge(&part);
        }
        if !mesh.positions.is_empty() {
            mesh.compute_flat_normals();
            meshes.push(mesh);
        }
    }
    meshes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn slider_graph() -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "param-test".to_string(),
            description: String::new(),
            nodes: vec![
                NodeInstance {
                    id: "count".to_string(),
                    kind: "input.int_slider".to_string(),
                    position: [0.0, 0.0],
                    label: Some("Count".to_string()),
                    params: HashMap::from([("value".to_string(), PinValue::Int(1))]),
                },
                NodeInstance {
                    id: "flag".to_string(),
                    kind: "input.bool_toggle".to_string(),
                    position: [0.0, 0.0],
                    label: None,
                    params: HashMap::from([("value".to_string(), PinValue::Bool(false))]),
                },
                NodeInstance {
                    id: "box".to_string(),
                    kind: "solid.box".to_string(),
                    position: [0.0, 0.0],
                    label: None,
                    params: HashMap::from([("name".to_string(), PinValue::String("B".to_string()))]),
                },
            ],
            wires: Vec::new(),
        }
    }

    #[test]
    fn param_overrides_slider_kinds_and_dotted_params() {
        let mut graph = slider_graph();
        let applied = apply_param_overrides(
            &mut graph,
            &[
                ("Count".to_string(), "42".to_string()),
                ("flag".to_string(), "true".to_string()),
                ("box.name".to_string(), "Tower".to_string()),
            ],
        )
        .unwrap();
        assert_eq!(applied.len(), 3);
        assert_eq!(graph.nodes[0].params["value"], PinValue::Int(42));
        assert_eq!(graph.nodes[1].params["value"], PinValue::Bool(true));
        assert_eq!(
            graph.nodes[2].params["name"],
            PinValue::String("Tower".to_string())
        );
        assert_eq!(applied[0]["value"], json!(42));
        assert_eq!(applied[0]["param"], json!("value"));
        assert_eq!(applied[2]["param"], json!("name"));

        // Dotted form on a slider keeps the slider's typed parse.
        let applied = apply_param_overrides(
            &mut graph,
            &[("count.value".to_string(), "7".to_string())],
        )
        .unwrap();
        assert_eq!(graph.nodes[0].params["value"], PinValue::Int(7));
        assert_eq!(applied[0]["node_id"], json!("count"));

        assert!(apply_param_overrides(&mut graph, &[("nope".to_string(), "1".to_string())]).is_err());
        assert!(apply_param_overrides(&mut graph, &[("flag".to_string(), "maybe".to_string())]).is_err());
    }

    #[test]
    fn blueprint_eval_carries_nurbs_solids_onto_document() {
        // A viewport fed an exact B-Rep solid pushes both the tessellated
        // mesh and the exact solid; `eval_blueprint_graph` must carry the
        // solid onto `doc.nurbs_solids` so STEP export and stats see it.
        use openrhino_blueprint::NodeInstance;
        let solid = openrhino_nurbs::BrepSolid::cylinder(Vec3::zero(), 1.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "brep".to_string(),
            description: String::new(),
            nodes: vec![NodeInstance {
                id: "vp".to_string(),
                kind: "output.viewport".to_string(),
                position: [0.0, 0.0],
                params: HashMap::from([("geometry".to_string(), PinValue::Brep(solid))]),
                label: None,
            }],
            wires: Vec::new(),
        };
        let doc = eval_blueprint_graph(&graph).unwrap();
        assert_eq!(doc.nurbs_solids.len(), 1);
        assert_eq!(doc.meshes.len(), 1, "tessellated mesh still present");
        let summary = doc.summary();
        assert_eq!(summary["nurbs_solid_count"], json!(1));
        assert_eq!(summary["nurbs_face_count"], json!(3));
        assert_eq!(summary["step_mode"], json!("nurbs_brep"));

        // STEP export uses the exact B-rep writer, not the mesh facets.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let step_path = std::env::temp_dir().join(format!(
            "openrhino_cli_export_brep_{}_{}.step",
            std::process::id(),
            stamp
        ));
        doc.export_to(&step_path).unwrap();
        let text = std::fs::read_to_string(&step_path).unwrap();
        assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
        assert!(text.contains("ADVANCED_FACE"));
        let _ = std::fs::remove_file(&step_path);
    }

    #[test]
    fn step_nurbs_roundtrip_loads_real_solids() {
        // Export an exact B-Rep box, then load the `.step` back through
        // `load_any`: the NURBS importer must recover the solid, carry it
        // onto the document and tessellate a display mesh.
        let solid = openrhino_nurbs::BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let path = r66c_temp_path("nurbs_box", "step");
        openrhino_nurbs::export_brep_step_nurbs(&[solid], &[], &path).unwrap();
        let doc = load_any(&path, None).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(doc.nurbs_solids.len(), 1, "exact solid not recovered");
        assert_eq!(doc.nurbs_solids[0].faces.len(), 6);
        assert!(!doc.meshes.is_empty(), "no display mesh tessellated");
        assert!(
            doc.meshes.iter().map(|m| m.triangle_count()).sum::<usize>() > 0,
            "display mesh has no triangles"
        );
        assert!(
            (doc.volume() - 8.0).abs() < 1e-2,
            "tessellated volume {} != 8",
            doc.volume()
        );
        assert_eq!(doc.step_mode(), "nurbs_brep");
    }

    #[test]
    fn section_heights_parse_and_silhouette() {
        let heights = parse_section_heights("0, 5.75,11.5,27.6").unwrap();
        assert_eq!(heights, vec![0.0, 5.75, 11.5, 27.6]);
        assert!(parse_section_heights("").is_err());
        assert!(parse_section_heights("1,oops").is_err());

        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 4 2").unwrap();
        let sections = section_silhouettes(&doc, &[0.0, 5.0]);
        assert_eq!(sections.len(), 2);
        let mid = &sections[0];
        assert_eq!(mid["z"], json!(0.0));
        assert!(mid["hit_points"].as_u64().unwrap() > 0);
        assert!((mid["min_x"].as_f64().unwrap() - -1.0).abs() < 1e-4);
        assert!((mid["max_x"].as_f64().unwrap() - 1.0).abs() < 1e-4);
        assert!((mid["width_x"].as_f64().unwrap() - 2.0).abs() < 1e-4);
        assert!((mid["width_y"].as_f64().unwrap() - 4.0).abs() < 1e-4);
        assert_eq!(sections[1]["hit_points"], json!(0));
        assert!(sections[1]["min_x"].is_null());
    }

    // --- Wave R6-6C multi-format I/O roundtrips (DXF/glTF/GLB/PLY/SVG/PDF/3DM) ---

    fn r66c_temp_path(name: &str, extension: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_cli_r66c_{}_{}_{}.{}",
            std::process::id(),
            name,
            n,
            extension
        ))
    }

    fn r66c_box_doc() -> SceneDoc {
        let mut doc = SceneDoc::new();
        doc.apply_command("Box 2 2 2").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        assert!((doc.volume() - 8.0).abs() < 1e-4, "box volume {}", doc.volume());
        doc
    }

    fn r66c_assert_box_roundtrip(loaded: &SceneDoc) {
        assert_eq!(loaded.meshes.len(), 1, "expected one mesh after roundtrip");
        assert_eq!(loaded.meshes[0].triangle_count(), 12);
        assert!(
            (loaded.volume() - 8.0).abs() < 1e-3,
            "roundtripped volume {} != 8",
            loaded.volume()
        );
    }

    #[test]
    fn r66c_dxf_export_load_any_roundtrip() {
        let doc = r66c_box_doc();
        let path = r66c_temp_path("box", "dxf");
        doc.export_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("3DFACE"), "missing 3DFACE in DXF:\n{text}");
        assert!(text.contains("EOF"), "missing EOF in DXF:\n{text}");
        let loaded = load_any(&path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_gltf_export_load_any_roundtrip() {
        let doc = r66c_box_doc();
        let path = r66c_temp_path("box", "gltf");
        doc.export_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["asset"]["version"], json!("2.0"));
        let loaded = load_any(&path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_glb_export_load_any_roundtrip() {
        let doc = r66c_box_doc();
        let path = r66c_temp_path("box", "glb");
        doc.export_to(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"glTF", "bad GLB magic");
        let loaded = load_any(&path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_ply_export_load_any_roundtrip() {
        let doc = r66c_box_doc();
        let path = r66c_temp_path("box", "ply");
        doc.export_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("ply\nformat ascii 1.0\n"), "{text}");
        assert!(text.contains("element face 12"), "{text}");
        let loaded = load_any(&path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_svg_export_top_view() {
        let doc = r66c_box_doc();
        let path = r66c_temp_path("box", "svg");
        doc.export_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("<?xml"), "{text}");
        assert!(text.contains("<svg"), "{text}");
        assert!(text.contains("<line"), "expected visible Top-view lines:\n{text}");
        assert!(text.trim_end().ends_with("</svg>"), "{text}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_pdf_export_top_view() {
        let doc = r66c_box_doc();
        let path = r66c_temp_path("box", "pdf");
        doc.export_to(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..8], b"%PDF-1.4", "bad PDF header");
        assert!(
            bytes.windows(5).any(|w| w == b"%%EOF"),
            "missing %%EOF trailer"
        );
        assert!(
            bytes.windows(9).any(|w| w == b"/MediaBox"),
            "missing /MediaBox"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_3dm_export_load_any_roundtrip() {
        let mut doc = r66c_box_doc();
        doc.apply_command("Rectangle 4 2").unwrap();
        let path = r66c_temp_path("box", "3dm");
        doc.export_to(&path).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > 0);
        let loaded = load_any(&path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);
        assert!(!loaded.curves.is_empty(), "curve should survive 3DM roundtrip");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn r66c_convert_file_across_new_formats() {
        let doc = r66c_box_doc();
        let json_path = r66c_temp_path("box", "json");
        doc.export_to(&json_path).unwrap();

        // json -> ply -> glb via convert_file (load_any + export_to).
        let ply_path = r66c_temp_path("converted", "ply");
        let converted = convert_file(&json_path, &ply_path, None).unwrap();
        assert_eq!(converted["input_format"], json!("json"));
        assert_eq!(converted["output_format"], json!("ply"));
        let from_ply = load_any(&ply_path, None).unwrap();
        r66c_assert_box_roundtrip(&from_ply);

        let glb_path = r66c_temp_path("converted", "glb");
        let converted = convert_file(&ply_path, &glb_path, None).unwrap();
        assert_eq!(converted["output_format"], json!("glb"));
        let from_glb = load_any(&glb_path, None).unwrap();
        r66c_assert_box_roundtrip(&from_glb);

        // json -> svg / pdf via convert_file.
        let svg_path = r66c_temp_path("converted", "svg");
        convert_file(&json_path, &svg_path, None).unwrap();
        assert!(std::fs::read_to_string(&svg_path).unwrap().contains("<svg"));

        let pdf_path = r66c_temp_path("converted", "pdf");
        convert_file(&json_path, &pdf_path, None).unwrap();
        let bytes = std::fs::read(&pdf_path).unwrap();
        assert_eq!(&bytes[0..8], b"%PDF-1.4");

        for path in [&json_path, &ply_path, &glb_path, &svg_path, &pdf_path] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn q6a_stl_off_dae_x3d_svg_iges_wiring() {
        let doc = r66c_box_doc();

        // Binary STL write + native read round-trip.
        let stl_path = r66c_temp_path("q6a", "stl");
        doc.export_to(&stl_path).unwrap();
        let bytes = std::fs::read(&stl_path).unwrap();
        assert_eq!(bytes.len(), 84 + 12 * 50);
        let loaded = load_any(&stl_path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);

        // OFF write + read round-trip.
        let off_path = r66c_temp_path("q6a", "off");
        doc.export_to(&off_path).unwrap();
        assert!(std::fs::read_to_string(&off_path).unwrap().contains("\nOFF\n"));
        let loaded = load_any(&off_path, None).unwrap();
        r66c_assert_box_roundtrip(&loaded);

        // COLLADA / X3D write-only formats.
        let dae_path = r66c_temp_path("q6a", "dae");
        doc.export_to(&dae_path).unwrap();
        let text = std::fs::read_to_string(&dae_path).unwrap();
        assert!(text.contains("version=\"1.4.1\""), "{text}");
        assert!(text.contains("<geometry "), "{text}");
        assert!(text.contains("<triangles count=\"12\">"), "{text}");

        let x3d_path = r66c_temp_path("q6a", "x3d");
        doc.export_to(&x3d_path).unwrap();
        let text = std::fs::read_to_string(&x3d_path).unwrap();
        assert!(text.contains("<X3D "), "{text}");
        assert!(text.contains("<IndexedFaceSet"), "{text}");

        // SVG read back as curves.
        let svg_path = r66c_temp_path("q6a", "svg");
        doc.export_to(&svg_path).unwrap();
        let loaded = load_any(&svg_path, None).unwrap();
        assert!(loaded.meshes.is_empty());
        assert!(!loaded.curves.is_empty(), "SVG lines should import as curves");

        // Native IGES read: triangles + edge lines.
        let iges_path = r66c_temp_path("q6a", "iges");
        doc.export_to(&iges_path).unwrap();
        let loaded = load_any(&iges_path, None).unwrap();
        assert_eq!(loaded.meshes.len(), 1);
        assert_eq!(loaded.meshes[0].triangle_count(), 12);
        assert!(!loaded.curves.is_empty(), "box edges should import as IGES lines");

        for path in [
            &stl_path, &off_path, &dae_path, &x3d_path, &svg_path, &iges_path,
        ] {
            let _ = std::fs::remove_file(path);
        }
    }
}
