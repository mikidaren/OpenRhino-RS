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
use openrhino_geom::drafting_r6::{export_make2d_svg, make_2d_projection, Make2DView};
use openrhino_geom::{io, push_pull_face_region, shrink_wrap_meshes, Curve, TriMesh};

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
fn export_dxf(meshes: Vec<TriMesh>, curves: Vec<Curve>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "dxf")?;
    io::export_dxf(&meshes, &curves, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_gltf(meshes: Vec<TriMesh>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "gltf")?;
    io::export_gltf(&meshes, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_glb(meshes: Vec<TriMesh>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "glb")?;
    io::export_glb(&meshes, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_ply(meshes: Vec<TriMesh>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "ply")?;
    io::export_ply(&meshes, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_svg(meshes: Vec<TriMesh>, curves: Vec<Curve>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "svg")?;
    io::export_svg_2d(&meshes, &curves, Make2DView::Top, false, &destination)
        .map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_pdf(meshes: Vec<TriMesh>, curves: Vec<Curve>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "pdf")?;
    io::export_pdf_2d(&meshes, &curves, Make2DView::Top, false, &destination)
        .map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn export_3dm(meshes: Vec<TriMesh>, curves: Vec<Curve>, path: String) -> Result<String, String> {
    let destination = resolve_export_path(&path, "3dm")?;
    io::export_3dm(&meshes, &curves, &destination).map_err(|e| e.to_string())?;
    Ok(destination.to_string_lossy().into_owned())
}

#[tauri::command]
fn shrink_wrap(
    meshes: Vec<TriMesh>,
    voxel_size: f64,
    offset: f64,
) -> Result<TriMesh, String> {
    shrink_wrap_meshes(&meshes, voxel_size, offset, 2).map_err(|e| e.to_string())
}

#[tauri::command]
fn quad_remesh(mesh: TriMesh, target_quads: usize) -> Result<TriMesh, String> {
    let remeshed =
        openrhino_subd::quad_remesh_trimesh(&mesh, target_quads, 0).map_err(|e| e.to_string())?;
    Ok(remeshed.to_smooth_trimesh(1))
}

#[tauri::command]
fn make2d_svg(
    meshes: Vec<TriMesh>,
    view_dir: [f64; 3],
    width_mm: f64,
    height_mm: f64,
) -> Result<String, String> {
    if !width_mm.is_finite() || width_mm <= 0.0 || !height_mm.is_finite() || height_mm <= 0.0 {
        return Err(format!(
            "make2d_svg: width_mm and height_mm must be positive and finite, got {width_mm} x {height_mm}"
        ));
    }
    if view_dir.iter().any(|v| !v.is_finite()) {
        return Err(format!(
            "make2d_svg: view_dir must be finite, got {view_dir:?}"
        ));
    }
    let (ax, ay, az) = (
        view_dir[0].abs(),
        view_dir[1].abs(),
        view_dir[2].abs(),
    );
    let view = if az >= ax && az >= ay {
        Make2DView::Top
    } else if ay >= ax {
        Make2DView::Front
    } else {
        Make2DView::Right
    };
    let result = make_2d_projection(&meshes, &[], view, true);
    Ok(export_make2d_svg(&result, width_mm, height_mm))
}

#[tauri::command]
fn import_cad(path: String, custom_freecad_path: Option<String>) -> Result<Vec<TriMesh>, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Import path is empty.".to_string());
    }
    let file_path = Path::new(trimmed);
    let extension = file_path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // Native pure-Rust importers first; FreeCAD is the fallback for
    // formats (or files) the native readers cannot handle.
    match extension.as_str() {
        "obj" => return io::import_obj(file_path).map_err(|e| e.to_string()),
        "stl" => return io::import_stl(file_path).map_err(|e| e.to_string()),
        "ply" => return io::import_ply(file_path).map_err(|e| e.to_string()),
        "gltf" | "glb" => {
            return io::import_gltf_or_glb(file_path).map_err(|e| e.to_string());
        }
        "off" => return io::import_off(file_path).map_err(|e| e.to_string()),
        "dxf" => {
            return io::import_dxf(file_path)
                .map(|(meshes, _curves)| meshes)
                .map_err(|e| e.to_string());
        }
        "3dm" => {
            return io::import_3dm(file_path)
                .map(|(meshes, _curves)| meshes)
                .map_err(|e| e.to_string());
        }
        "step" | "stp" => {
            // Prefer the exact NURBS importer: it recovers B-Rep solids
            // and B-spline surfaces that the faceted reader cannot.
            if let Ok(imported) = openrhino_nurbs::import_step_nurbs(Path::new(trimmed)) {
                if !imported.solids.is_empty() || !imported.surfaces.is_empty() {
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
                    if !meshes.is_empty() {
                        return Ok(meshes);
                    }
                }
            }
            if let Ok((meshes, _curves)) = io::import_step_basic(file_path) {
                if !meshes.is_empty() {
                    return Ok(meshes);
                }
            }
        }
        "iges" | "igs" => {
            if let Ok((meshes, _curves)) = io::import_iges(file_path) {
                if !meshes.is_empty() {
                    return Ok(meshes);
                }
            }
        }
        _ => {}
    }
    let custom = optional_str(custom_freecad_path);
    import_via_freecad(file_path, custom.as_deref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_step_nurbs_summary(path: String) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Import path is empty.".to_string());
    }
    let imported =
        openrhino_nurbs::import_step_nurbs(Path::new(trimmed)).map_err(|e| e.to_string())?;
    let summary = serde_json::json!({
        "solids": imported.solids.len(),
        "surfaces": imported.surfaces.len(),
        "curves": imported.curves.len(),
    });
    serde_json::to_string(&summary).map_err(|e| e.to_string())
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

#[tauri::command]
fn cad_inspect_dxf(dxf_text: String) -> Result<tomo_cad::CadDocument, String> {
    tomo_cad::inspect_dxf(&dxf_text).map_err(|e| e.to_string())
}

#[tauri::command]
fn cad_import_dxf(
    dxf_text: String,
    options: Option<tomo_cad::CadImportOptions>,
) -> Result<tomo_cad::CadScenePayload, String> {
    let opts = options.unwrap_or_default();
    tomo_cad::import_dxf_to_scene(&dxf_text, &opts).map_err(|e| e.to_string())
}

#[tauri::command]
fn cad_export_dxf(
    curves: Vec<tomo_cad::CadSceneCurve>,
    meshes: Vec<tomo_cad::CadSceneMesh>,
    texts: Vec<tomo_cad::CadSceneText>,
    layers: Vec<tomo_cad::CadSceneLayer>,
    options: Option<tomo_cad::CadExportOptions>,
) -> String {
    let opts = options.unwrap_or_default();
    tomo_cad::export_scene_to_dxf(&curves, &meshes, &texts, &layers, &opts)
}

#[tauri::command]
fn cad_inspect_dwg(bytes: Vec<u8>) -> tomo_cad::DwgHeaderInfo {
    tomo_cad::inspect_dwg_bytes(&bytes)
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
            export_dxf,
            export_gltf,
            export_glb,
            export_ply,
            export_svg,
            export_pdf,
            export_3dm,
            shrink_wrap,
            quad_remesh,
            make2d_svg,
            import_cad,
            import_step_nurbs_summary,
            freecad_status,
            freecad_sync,
            freecad_boolean,
            install_freecad_macro,
            push_pull_mesh,
            cad_inspect_dxf,
            cad_import_dxf,
            cad_export_dxf,
            cad_inspect_dwg
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenRhino-RS");
}
