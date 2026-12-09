//! Loading, inspection, conversion and CAD/JSON export for `SceneDoc`.

use std::path::Path;

use openrhino_blueprint::{evaluate_graph, BlueprintGraph};
use openrhino_geom::{io, mesh_volume_and_area};
use serde_json::{json, Value};

use super::{bbox_value, ensure_parent, extension, CliResult, SceneDoc};

impl SceneDoc {
    /// Export by file extension: `.step/.stp`, `.iges/.igs`, `.obj`, `.stl`
    /// or `.json` (the scene document itself).
    pub fn export_to(&self, path: &Path) -> CliResult<()> {
        ensure_parent(path)?;
        match extension(path).as_str() {
            "step" | "stp" => io::export_step_ap214(&self.meshes, &self.curves, path)
                .map_err(|e| format!("failed to export STEP {}: {e}", path.display())),
            "iges" | "igs" => io::export_iges(&self.meshes, &self.curves, path)
                .map_err(|e| format!("failed to export IGES {}: {e}", path.display())),
            "obj" => io::export_obj(&self.meshes, path)
                .map_err(|e| format!("failed to export OBJ {}: {e}", path.display())),
            "stl" => io::export_stl_ascii(&self.meshes, path)
                .map_err(|e| format!("failed to export STL {}: {e}", path.display())),
            "json" => self.save(path),
            other => Err(format!(
                "unsupported output format '.{other}' for {}; supported: step, iges, obj, stl, json",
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
/// diagnostic fails the evaluation.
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
    Ok(SceneDoc::from_parts(result.meshes, result.curves))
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

pub fn load_any_json(path: &Path) -> CliResult<SceneDoc> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("failed to parse JSON {}: {e}", path.display()))?;
    doc_from_json_value(&value)
}

/// Load a scene from any supported input: `.json` (scene or blueprint),
/// `.step`/`.stp`, `.obj`, `.iges`/`.igs` (via FreeCAD when available).
/// When `freecad_cmd` is `Some`, STEP import also goes through FreeCAD.
pub fn load_any(path: &Path, freecad_cmd: Option<&str>) -> CliResult<SceneDoc> {
    match extension(path).as_str() {
        "json" => load_any_json(path),
        "obj" => {
            let meshes = io::import_obj(path)
                .map_err(|e| format!("failed to import OBJ {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        "step" | "stp" => {
            if freecad_cmd.is_some() {
                let meshes = openrhino_freecad::import_via_freecad(path, freecad_cmd)
                    .map_err(|e| format!("failed to import STEP {}: {e}", path.display()))?;
                Ok(SceneDoc::from_parts(meshes, Vec::new()))
            } else {
                let (meshes, curves) = io::import_step_basic(path)
                    .map_err(|e| format!("failed to import STEP {}: {e}", path.display()))?;
                Ok(SceneDoc::from_parts(meshes, curves))
            }
        }
        "iges" | "igs" => {
            let meshes = openrhino_freecad::import_via_freecad(path, freecad_cmd)
                .map_err(|e| format!("failed to import IGES {}: {e}", path.display()))?;
            Ok(SceneDoc::from_parts(meshes, Vec::new()))
        }
        other => Err(format!(
            "unsupported input format '.{other}' for {}; supported: json, step, stp, iges, igs, obj",
            path.display()
        )),
    }
}

/// Detailed inspection of a file: top-level summary plus per-object rows.
pub fn inspect_path(path: &Path, freecad_cmd: Option<&str>) -> CliResult<Value> {
    let doc = load_any(path, freecad_cmd)?;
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
    }
    Ok(value)
}

/// Convert any supported input file to any supported output extension.
pub fn convert_file(
    input: &Path,
    output: &Path,
    freecad_cmd: Option<&str>,
) -> CliResult<Value> {
    let doc = load_any(input, freecad_cmd)?;
    doc.export_to(output)?;
    let mut value = doc.summary();
    if let Value::Object(map) = &mut value {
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
