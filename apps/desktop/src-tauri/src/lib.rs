//! Tauri v2 desktop backend for OpenRhino-RS.
//!
//! Thin command layer over the pure-Rust crates: `openrhino-blueprint`
//! (catalog / presets / graph evaluation), `openrhino-geom` (STEP / IGES /
//! OBJ IO) and `openrhino-freecad` (FreeCAD detection, live sync, CAD import
//! and macro installation). All geometry work stays in those crates; this
//! module only marshals arguments, resolves export paths and maps errors to
//! strings the TypeScript bridge can display.

use std::path::{Path, PathBuf};

use openrhino_blueprint::{
    evaluate_graph, node_catalog, preset_blueprints, BlueprintGraph, EvaluationResult, NodeSpec,
};
use openrhino_freecad::{
    detect_freecad, import_via_freecad, install_live_sync_macro, sync_to_freecad, FreeCadInstall,
    SyncReport,
};
use openrhino_geom::{io, push_pull_face_region, Curve, TriMesh};

/// Normalize an optional string argument from the frontend: blank or
/// whitespace-only values become `None`.
fn optional_str(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty())
}

/// Resolve an export destination requested by the frontend.
///
/// * Blank paths become `openrhino_export.<default_ext>` and relative paths
///   are placed inside `%TEMP%\openrhino_rs\exports` (preserving any
///   sub-directories), so the default UI export names never scatter files
///   into the application working directory.
/// * Absolute paths are used as-is.
/// * The extension is appended when the file name has none.
/// * Parent directories are created as needed.
///
/// The returned path is absolute (temp-dir based or already absolute).
fn resolve_export_path(path: &str, default_ext: &str) -> Result<PathBuf, String> {
    let ext = default_ext.trim().trim_start_matches('.');
    let trimmed = path.trim();

    let exports_dir = std::env::temp_dir().join("openrhino_rs").join("exports");
    let mut resolved = if trimmed.is_empty() {
        exports_dir.join("openrhino_export")
    } else {
        let candidate = PathBuf::from(trimmed);
        if candidate.is_absolute() {
            candidate
        } else {
            exports_dir.join(candidate)
        }
    };

    let has_extension = resolved.extension().map(|e| !e.is_empty()).unwrap_or(false);
    if !has_extension && !ext.is_empty() {
        resolved.set_extension(ext);
    }

    if let Some(parent) = resolved.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create export directory {}: {e}",
                    parent.display()
                )
            })?;
        }
    }

    Ok(resolved)
}

#[tauri::command]
fn get_catalog() -> Vec<NodeSpec> {
    node_catalog()
}

#[tauri::command]
fn get_presets() -> Vec<BlueprintGraph> {
    preset_blueprints()
}

#[tauri::command]
fn evaluate_blueprint(graph: BlueprintGraph) -> EvaluationResult {
    evaluate_graph(&graph)
}

#[tauri::command]
fn export_step(meshes: Vec<TriMesh>, curves: Vec<Curve>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "step")?;
    io::export_step_ap214(&meshes, &curves, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_iges(meshes: Vec<TriMesh>, curves: Vec<Curve>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "iges")?;
    io::export_iges(&meshes, &curves, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_obj(meshes: Vec<TriMesh>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "obj")?;
    io::export_obj(&meshes, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_stl(meshes: Vec<TriMesh>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "stl")?;
    io::export_stl_ascii(&meshes, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn import_cad(path: String, custom_freecad_path: Option<String>) -> Result<Vec<TriMesh>, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Import path is empty.".to_string());
    }
    let custom = optional_str(custom_freecad_path);
    import_via_freecad(Path::new(trimmed), custom.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn freecad_status(custom_path: Option<String>) -> FreeCadInstall {
    let custom = optional_str(custom_path);
    detect_freecad(custom.as_deref())
}

#[tauri::command]
fn freecad_sync(
    meshes: Vec<TriMesh>,
    curves: Vec<Curve>,
    custom_path: Option<String>,
    launch_gui: bool,
) -> SyncReport {
    let custom = optional_str(custom_path);
    sync_to_freecad(&meshes, &curves, custom.as_deref(), launch_gui)
}

#[tauri::command]
fn freecad_boolean(
    op: openrhino_freecad::BooleanOp,
    a: TriMesh,
    b: TriMesh,
    custom_path: Option<String>,
) -> Result<TriMesh, String> {
    let custom = optional_str(custom_path);
    openrhino_freecad::boolean_via_freecad(op, &a, &b, custom.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn push_pull_mesh(
    mesh: TriMesh,
    triangle_indices: Vec<usize>,
    distance: f64,
    extrude_walls: bool,
) -> TriMesh {
    push_pull_face_region(&mesh, &triangle_indices, distance, extrude_walls)
}

#[tauri::command]
fn install_freecad_macro(custom_macro_dir: Option<String>) -> Result<String, String> {
    let custom = optional_str(custom_macro_dir);
    let installed = install_live_sync_macro(custom.as_deref()).map_err(|e| e.to_string())?;
    Ok(installed.to_string_lossy().into_owned())
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_catalog,
            get_presets,
            evaluate_blueprint,
            export_step,
            export_iges,
            export_obj,
            export_stl,
            import_cad,
            freecad_status,
            freecad_sync,
            freecad_boolean,
            install_freecad_macro,
            push_pull_mesh
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenRhino-RS");
}
