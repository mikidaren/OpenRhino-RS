//! Tauri v2 desktop backend for TOMO3D.
//!
//! Thin command layer over the pure-Rust crates: `tomo-blueprint`
//! (catalog / presets / graph evaluation), `tomo-geom` (STEP / IGES /
//! OBJ IO) and the other native Rust CAD crates. All geometry work stays in
//! those crates; this module only marshals arguments, resolves export paths
//! and maps errors to strings the TypeScript bridge can display. There is
//! no external CAD application integration or fallback: formats without a
//! native Rust importer are rejected with an error.

mod cad_diagnostics;
mod project_library;
mod project_recovery;
mod project_startup;
mod project_storage;
mod render_trace;
#[cfg(test)]
#[path = "../tests/k4_native_workflow/mod.rs"]
mod k4_native_workflow;

mod kernel_session_host;
mod kernel_session_v2_host;
#[cfg(test)]
mod kernel_session_v2_manual_ai_fixture;
#[cfg(test)]
mod kernel_session_v2_program_brief_tests;
#[cfg(test)]
mod kernel_session_v2_profession_tests;
#[cfg(test)]
mod pack6_native_bench_tests;
#[cfg(feature = "tomoai")]
mod tomoai_desktop;
#[cfg(not(feature = "tomoai"))]
#[path = "tomoai_desktop_disabled.rs"]
mod tomoai_desktop;
pub use kernel_session_v2_host::{
    NativeCadReviewCandidate, NativeCadReviewDxf, NativeCadReviewError, NativeCadReviewFormat,
    NativeCadReviewInput, NativeCadReviewStamp, NativeCadReviewSummary, NativePickedCadFile, NativeExactProjectHandleV2,
    NativeExactProjectId, NativeExactProjectRoot, NativeKernelSessionV2, MAX_NATIVE_DXF_REVIEW_BYTES,
};
mod legacy_kernel_dispatch;
mod skp_v2_exchange;
#[cfg(test)]
mod skp_v2_prepare_test;

use std::path::{Path, PathBuf};

use tomo_blueprint::{
    evaluate_graph, node_catalog, preset_blueprints, BlueprintGraph, EvaluationResult, NodeSpec,
};
use tomo_geom::drafting_r6::{export_make2d_svg, make_2d_projection, Make2DView};
use tomo_geom::{io, try_push_pull_face_region, shrink_wrap_meshes, Curve, TriMesh};

#[tauri::command]
fn kernel_session_command(
    request: String,
    host: tauri::State<'_, kernel_session_host::NativeKernelSession>,
) -> Result<String, String> {
    host.dispatch(&request)
}

#[tauri::command]
async fn kernel_session_command_v2(
    request: String,
    app: tauri::AppHandle,
) -> Result<String, String> {
    // The normal registry dispatch is synchronous Rust, including exact HLR,
    // archive encoding and round-trip verification. An async wrapper alone
    // would still block an executor worker. Preserve the single managed
    // registry and let its mutex and revision preconditions serialize access.
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        app.state::<kernel_session_v2_host::NativeKernelSessionV2>().dispatch(&request)
    })
    .await
    .map_err(|_| "kernelSessionUnavailable".to_string())?
}

#[tauri::command]
fn body_command(input: String) -> String {
    legacy_kernel_dispatch::canonical(
        &input,
        tauri::is_dev(),
        std::env::var("VITE_CANONICAL_KERNEL").ok().as_deref(),
    )
}

#[tauri::command]
fn body_archive_read(input: String) -> String {
    tomo_nurbs::brep::body::BrepBody::archive_read_command_json(&input)
}

#[tauri::command]
fn prism_command(input: String) -> String {
    legacy_kernel_dispatch::prism(
        &input,
        tauri::is_dev(),
        std::env::var("VITE_PRISM_WASM").ok().as_deref(),
    )
}

#[tauri::command]
fn prism_archive_read(input: String) -> String {
    tomo_nurbs::brep::prism_archive_read_json(&input)
}

/// Resolve an export destination requested by the frontend.
///
/// * Blank paths become `tomo3d_export.<default_ext>` and relative paths
///   are placed inside `%TEMP%\tomo3d\exports` (preserving any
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

    let exports_dir = std::env::temp_dir().join("tomo3d").join("exports");
    let mut resolved = if trimmed.is_empty() {
        exports_dir.join("tomo3d_export")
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
fn exact_blueprint_body_ports_v2() -> String {
    tomo_kernel_wasm::exact_blueprint_body_ports_v2()
}

#[tauri::command]
async fn evaluate_exact_blueprint_v2(request: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || tomo_kernel_wasm::evaluate_exact_blueprint_v2(&request))
        .await
        .map_err(|_| "Exact Blueprint evaluator unavailable".to_owned())
}

#[tauri::command]
async fn describe_blueprint_parameters_v1(graph:String)->Result<String,String>{
    tauri::async_runtime::spawn_blocking(move || tomo_kernel_wasm::describe_blueprint_parameters_v1(&graph))
        .await.map_err(|_|"Public formula evaluator unavailable".to_owned())
}
#[tauri::command]
async fn remap_blueprint_parameter_formulas_v1(request:String)->Result<String,String>{
    tauri::async_runtime::spawn_blocking(move || tomo_kernel_wasm::remap_blueprint_parameter_formulas_v1(&request))
        .await.map_err(|_|"Public formula reference remapper unavailable".to_owned())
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

// A separate command prevents an older host silently ignoring "view"
// and writing a Top drawing. Existing Top calls keep their original ABI.
#[tauri::command]
fn export_sheet_view(
    meshes: Vec<TriMesh>,
    curves: Vec<Curve>,
    path: String,
    view: String,
    format: String,
) -> Result<String, String> {
    let projection = match view.as_str() {
        "top" => Make2DView::Top,
        "front" => Make2DView::Front,
        "right" => Make2DView::Right,
        _ => return Err("Expected top, front or right.".into()),
    };
    if !matches!(format.as_str(), "svg" | "pdf") {
        return Err("Expected svg or pdf.".into());
    }
    let destination = resolve_export_path(&path, &format)?;
    if format == "svg" {
        io::export_svg_2d(&meshes, &curves, projection, false, &destination)
    } else {
        io::export_pdf_2d(&meshes, &curves, projection, false, &destination)
    }
    .map_err(|e| e.to_string())?;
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
        tomo_subd::quad_remesh_trimesh(&mesh, target_quads, 0).map_err(|e| e.to_string())?;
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
    // Legacy argument retained only for frontend compatibility; ignored.
    // Import is native Rust only, with no external fallback.
    let _ = custom_freecad_path;
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Import path is empty.".to_string());
    }
    let file_path = Path::new(trimmed);
    let extension = file_path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    // Native pure-Rust importers only. Unsupported formats, and files the
    // native readers cannot handle, are rejected below with an error.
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
            if let Ok(imported) = tomo_nurbs::import_step_nurbs(Path::new(trimmed)) {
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
            return Err(format!(
                "Failed to import STEP file '{trimmed}' with the native Rust importers: no geometry could be read."
            ));
        }
        "iges" | "igs" => {
            if let Ok((meshes, _curves)) = io::import_iges(file_path) {
                if !meshes.is_empty() {
                    return Ok(meshes);
                }
            }
            return Err(format!(
                "Failed to import IGES file '{trimmed}' with the native Rust importer: no geometry could be read."
            ));
        }
        _ => {}
    }
    let extension_display = if extension.is_empty() {
        "<none>".to_string()
    } else {
        format!(".{extension}")
    };
    Err(format!(
        "Unsupported CAD import format '{extension_display}' for '{trimmed}': no native Rust importer is available and no external fallback is used."
    ))
}

#[tauri::command]
fn import_step_nurbs_summary(path: String) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Import path is empty.".to_string());
    }
    let imported =
        tomo_nurbs::import_step_nurbs(Path::new(trimmed)).map_err(|e| e.to_string())?;
    let summary = serde_json::json!({
        "solids": imported.solids.len(),
        "surfaces": imported.surfaces.len(),
        "curves": imported.curves.len(),
    });
    serde_json::to_string(&summary).map_err(|e| e.to_string())
}

#[tauri::command]
fn push_pull_mesh(
    mesh: TriMesh,
    triangle_indices: Vec<usize>,
    distance: f64,
    extrude_walls: bool,
) -> Result<TriMesh, String> {
    try_push_pull_face_region(&mesh, &triangle_indices, distance, extrude_walls)
        .map_err(str::to_owned)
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

#[tauri::command]
async fn cad_parse_dwg(bytes: Vec<u8>) -> Result<tomo_cad::CadDocument, String> {
    tauri::async_runtime::spawn_blocking(move || {
        tomo_cad::parse_dwg_bytes(&bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| "Native DWG parser worker unavailable".to_string())?
}

#[tauri::command]
fn cad_detect_dwg_converters() -> Vec<tomo_cad::local_dwg::DetectedDwgConverter> {
    tomo_cad::local_dwg::detect_converters()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DwgConvertReply {
    dxf_bytes: Vec<u8>,
    converter_name: String,
    converter_kind: tomo_cad::local_dwg::DwgConverterKind,
    warnings: Vec<String>,
}

#[tauri::command]
async fn cad_convert_dwg_to_dxf(
    bytes: Vec<u8>,
    converter_path: Option<String>,
) -> Result<DwgConvertReply, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let explicit = converter_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let out = tomo_cad::local_dwg::convert_dwg_to_dxf(&bytes, explicit.as_deref())
            .map_err(|e| e.to_string())?;
        Ok(DwgConvertReply {
            dxf_bytes: out.dxf_bytes,
            converter_name: out.converter_name,
            converter_kind: out.converter_kind,
            warnings: out.warnings,
        })
    })
    .await
    .map_err(|_| "Local DWG converter worker unavailable".to_string())?
}

#[tauri::command]
fn cad_inspect_skp(bytes: Vec<u8>) -> Result<tomo_skp::SkpInspectSummary, String> {
    tomo_skp::inspect_skp(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn cad_import_skp(
    bytes: Vec<u8>,
    options: Option<tomo_skp::SkpImportOptions>,
) -> Result<tomo_skp::SkpImportPayload, String> {
    let opts = options.unwrap_or_default();
    tomo_skp::import_skp_to_scene(&bytes, &opts).map_err(|e| e.to_string())
}

/// Read and certify one complete SKP batch without access to the session registry.
#[tauri::command(rename_all = "camelCase")]
fn cad_prepare_skp_v2(
    bytes: Vec<u8>,
    body_id: String,
) -> Result<tomo_nurbs::brep::v2::command::KernelCommandV2, String> {
    if body_id.is_empty() || body_id.len() > 128 || body_id.chars().any(char::is_control) {
        return Err("Invalid exact SKP import namespace.".into());
    }
    // The caller executes the returned command through the existing v2 client
    // with its captured document and revision. No geometry is published here.
    skp_v2_exchange::prepare_skp_v2_import(&bytes, &body_id)
}

#[tauri::command]
fn cad_export_skp(
    meshes: Vec<tomo_skp::SkpMeshOut>,
    curves: Vec<tomo_skp::SkpCurveOut>,
    layers: Vec<tomo_skp::SkpLayerInfo>,
    options: Option<tomo_skp::SkpExportOptions>,
) -> Result<Vec<u8>, String> {
    let opts = options.unwrap_or_default();
    tomo_skp::export_scene_to_skp(&meshes, &curves, &layers, &opts).map_err(|e| e.to_string())
}

/// The window is injected by Tauri, not supplied in the caller’s JSON.
/// The isolated desktop smoke process can explicitly select a private temp
/// profile. Invalid overrides fail closed instead of falling back to the
/// user's existing recovery or project storage. Production is unchanged.
#[cfg(debug_assertions)]
fn isolated_smoke_app_data() -> Result<Option<PathBuf>, String> {
    let Some(path) = std::env::var_os("TOMOAI_DESKTOP_TEST_APPDATA") else {
        return Ok(None);
    };
    let path=PathBuf::from(path);
    if !path.is_absolute(){return Err("test app-data must be absolute".into())}
    let resolved=path.canonicalize().map_err(|_|"test app-data directory must exist".to_owned())?;
    let temp=std::env::temp_dir().canonicalize().map_err(|_|"test temp unavailable".to_owned())?;
    if !resolved.is_dir()||!resolved.starts_with(&temp)||resolved==temp||
        !resolved.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.starts_with("tomoai-ui-smoke-")) {
        return Err("test app-data must be an owned tomoai-ui-smoke-* directory inside temp".into())
    }
    Ok(Some(resolved))
}
pub(crate) fn desktop_app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf,String> {
    use tauri::Manager;
    #[cfg(debug_assertions)]
    if let Some(path)=isolated_smoke_app_data()? {return Ok(path)}
    app.path().app_data_dir().map_err(|e|e.to_string())
}
/// Debug desktop smoke only: the operator chooses a numeric loopback CDP
/// endpoint on a fresh, dedicated WebView profile under the isolated app data.
/// Nothing in a release build or normal startup can enable this path.
#[cfg(all(debug_assertions,target_os="windows"))]
fn smoke_cdp_args() -> Result<Option<String>,String> {
    let Some(port)=std::env::var_os("TOMOAI_DESKTOP_TEST_CDP_PORT") else{return Ok(None)};
    let port=port.to_str().and_then(|s|s.parse::<u16>().ok()).filter(|p|*p>=1024)
        .ok_or("invalid isolated smoke CDP port")?;
    let root=isolated_smoke_app_data()?.ok_or("isolated smoke app-data required for CDP")?;
    let profile=PathBuf::from(std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").ok_or("isolated WebView profile required for CDP")?);
    if !profile.is_absolute(){return Err("isolated WebView profile must be absolute".into())}
    let profile=profile.canonicalize().map_err(|_|"isolated WebView profile must exist")?;
    if !profile.is_dir()||!profile.starts_with(&root)||profile==root {
        return Err("isolated WebView profile must be strictly inside smoke app-data".into())
    }
    Ok(Some(format!("--remote-debugging-address=127.0.0.1 --remote-debugging-port={port}")))
}
pub(crate) fn trusted_main(window: &tauri::WebviewWindow) -> bool {
    window.label() == "main"
}

#[tauri::command]
async fn cad_exchange_audit_v1(
    window: tauri::WebviewWindow,
    format: cad_diagnostics::AuditFormat,
    bytes: Vec<u8>,
) -> Result<cad_diagnostics::ExchangeAudit, cad_diagnostics::AuditError> {
    cad_audit_job(&window, move || cad_diagnostics::inspect(format, &bytes)).await
}

#[tauri::command]
async fn cad_public_dwg_audit_v1(
    window: tauri::WebviewWindow,
    request: cad_diagnostics::LogicalDwgInput,
) -> Result<cad_diagnostics::LogicalDwgAudit, cad_diagnostics::AuditError> {
    cad_audit_job(&window, move || cad_diagnostics::inspect_logical(&request)).await
}

#[tauri::command]
async fn cad_prepare_architectural_skp_v1(
    window: tauri::WebviewWindow,
    bytes: Vec<u8>,
    namespace: String,
) -> Result<tomo_nurbs::brep::v2::command::KernelCommandV2, cad_diagnostics::AuditError> {
    cad_audit_job(&window, move || skp_v2_exchange::prepare_architectural(&bytes, &namespace)).await
}

async fn cad_audit_job<T: Send + 'static>(
    window: &tauri::WebviewWindow,
    work: impl FnOnce() -> Result<T, cad_diagnostics::AuditError> + Send + 'static,
) -> Result<T, cad_diagnostics::AuditError> {
    use cad_diagnostics::AuditError;
    if !trusted_main(window) {
        return Err(AuditError::new("untrusted_window", "Main window required."));
    }
    let permit = cad_diagnostics::AuditPermit::acquire()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        work()
    }).await.map_err(|_| AuditError::new("worker_failed", "Native exchange worker unavailable."))?
}

pub fn run() {
    #[allow(unused_mut)]
    let mut context=tauri::generate_context!();
    #[cfg(all(debug_assertions,target_os="windows"))]
    match smoke_cdp_args(){
        Ok(Some(args))=>{if let Some(w)=context.config_mut().app.windows.iter_mut().find(|w|w.label=="main"){w.additional_browser_args=Some(args)}else{eprintln!("isolated smoke main window unavailable");return}}
        Ok(None)=>{},Err(e)=>{eprintln!("{e}");return}
    }
    tauri::Builder::default()
        .manage(render_trace::Jobs::default())
        .on_window_event(render_trace::on_window_event)
        .manage(kernel_session_host::NativeKernelSession::default())
        .manage(kernel_session_v2_host::NativeKernelSessionV2::default())
        .manage(project_startup::PendingStartupFiles::capture(std::env::args_os().skip(1)))
        .setup(|app| {
            use tauri::Manager;
            // Optional native authority. If unavailable, leave ordinary
            // editing/Save alone. Native consumers use try_state, never IPC.
            if let Ok(path) = desktop_app_data_dir(app.handle()) {
                if let Ok(agent) = tomoai_desktop::TomoAiDesktopHost::new(&path) { app.manage(agent); }
                if let Ok(root) = NativeExactProjectRoot::from_trusted_app_data_dir(&path) {
                    app.manage(root);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            render_trace::render_science,
            render_trace::render_trace_start,
            render_trace::render_trace_next,
            render_trace::render_trace_close,
            get_catalog,
            get_presets,
            evaluate_blueprint,
            evaluate_exact_blueprint_v2,
            exact_blueprint_body_ports_v2,
            describe_blueprint_parameters_v1,
            remap_blueprint_parameter_formulas_v1,
            prism_command,
            prism_archive_read,
            body_command,
            body_archive_read,
            kernel_session_command,
            kernel_session_command_v2,
            tomoai_desktop::tomoai_desktop_config,
            tomoai_desktop::tomoai_desktop_model_catalog,
            tomoai_desktop::tomoai_desktop_attach,
            tomoai_desktop::tomoai_desktop_attachment_transfer,
            tomoai_desktop::tomoai_desktop_read_dwg_overlay,
            tomoai_desktop::tomoai_desktop_read_dxf_case_reference,
            tomoai_desktop::tomoai_desktop_copy_dwg_layer,
            tomoai_desktop::tomoai_desktop_read_reference_progress,
            tomoai_desktop::tomoai_desktop_inspect_dwg_reference,
            tomoai_desktop::tomoai_desktop_inspect_dwg_reference_image,
            tomoai_desktop::tomoai_desktop_inspect_dwg_reference_roi,
            tomoai_desktop::tomoai_desktop_compare_dwg_reference_sheets,
            tomoai_desktop::tomoai_desktop_forget_attachment,
            tomoai_desktop::tomoai_desktop_start,
            tomoai_desktop::tomoai_desktop_start_dxf_case,
            tomoai_desktop::tomoai_desktop_inspect_continuation,
            tomoai_desktop::tomoai_desktop_continue_source,
            tomoai_desktop::tomoai_desktop_inspect_retained_floor,
            tomoai_desktop::tomoai_desktop_review_retained_floor,
            tomoai_desktop::tomoai_desktop_status,
            tomoai_desktop::tomoai_desktop_cancel,
            tomoai_desktop::tomoai_desktop_discard,
            tomoai_desktop::tomoai_desktop_preview,
            tomoai_desktop::tomoai_desktop_progress_preview,
            tomoai_desktop::tomoai_desktop_progress_viewport,
            tomoai_desktop::tomoai_desktop_read_dxf_case_stage_viewport,
            tomoai_desktop::tomoai_desktop_apply,
            export_step,
            export_iges,
            export_obj,
            export_stl,
            export_dxf,
            export_gltf,
            export_glb,
            export_ply,
            export_sheet_view,
            export_svg,
            export_pdf,
            export_3dm,
            shrink_wrap,
            quad_remesh,
            make2d_svg,
            import_cad,
            import_step_nurbs_summary,
            push_pull_mesh,
            cad_inspect_dxf,
            cad_import_dxf,
            cad_export_dxf,
            cad_inspect_dwg,
            cad_parse_dwg,
            cad_detect_dwg_converters,
            cad_convert_dwg_to_dxf,
            cad_inspect_skp,
            cad_import_skp,
            cad_prepare_skp_v2,
            cad_export_skp,
            cad_exchange_audit_v1,
            cad_public_dwg_audit_v1,
            cad_prepare_architectural_skp_v1,
            project_library::project_library_save_v1,
            project_library::project_library_stage_v1,
            project_library::project_library_program_brief_set_v1,
            project_library::project_library_program_report_v1,
            project_library::project_library_lineage_v1,
            project_library::project_library_lineage_resolve_v1,
            project_library::project_library_profession_create_v1,
            project_library::project_library_profession_open_v1,
            project_library::project_library_profession_save_v1,
            project_library::project_library_profession_close_v1,
            project_library::project_library_profession_inspect_v1,
            project_library::project_library_discipline_baseline_v1,
            project_library::project_library_discipline_open_branch_v1,
            project_library::project_library_discipline_commit_v1,
            project_library::project_library_discipline_preview_merge_v1,
            project_library::project_library_review_initialize_v1,
            project_library::project_library_review_inspect_head_v1,
            project_library::project_library_review_preview_v1,
            project_library::project_library_review_merge_v1,
            project_library::project_library_review_open_branch_v1,
            project_library::project_library_review_rollback_v1,
            project_library::project_library_review_issue_release_v1,
            project_library::project_library_review_verify_release_v1,
            project_library::project_library_review_checkout_release_v1,
            project_storage::desktop_project_save,
            project_storage::desktop_project_open,
            project_storage::desktop_project_recent,
            project_recovery::project_autosave_snapshot,
            project_recovery::project_recovery_scan,
            project_recovery::project_recovery_read,
            project_recovery::project_recovery_cleanup,
            project_startup::project_startup_take_v1
        ])
        .run(context)
        .expect("error while running TOMO3D");
}
