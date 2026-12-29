//! Pure-CAD stub compiled when the optional `tomoai` Cargo feature is disabled.
//! Keeps Tauri command registration intact with zero dependency on `tomoai-core`.
use serde_json::{json, Value};
use tauri::{AppHandle, WebviewWindow};

pub(crate) struct TomoAiDesktopHost;

impl TomoAiDesktopHost {
    pub(crate) fn new(_root: &std::path::Path) -> Result<Self, String> {
        Ok(Self)
    }
}

fn disabled_err<T>() -> Result<T, String> {
    Err("TOMOAI feature is not enabled in this pure-CAD build.".into())
}

fn require_main(window: &WebviewWindow) -> Result<(), String> {
    if !crate::trusted_main(window) {
        return Err("TOMOAI commands require the trusted main window".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_config(
    _app: AppHandle,
    window: WebviewWindow,
) -> Result<Value, String> {
    require_main(&window)?;
    Ok(json!({
        "schema": "tomoai.desktop-config/1",
        "available": false,
        "reason": "pure-CAD build without tomoai feature"
    }))
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_model_catalog(
    _app: AppHandle,
    window: WebviewWindow,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_attach(
    _app: AppHandle,
    window: WebviewWindow,
    _request: Value,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_attachment_transfer(
    _app: AppHandle,
    window: WebviewWindow,
    _request: Value,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_read_dwg_overlay(
    _app: AppHandle,
    window: WebviewWindow,
    _attachment_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_read_dxf_case_reference(
    _app: AppHandle,
    window: WebviewWindow,
    architecture_id: String,
    structure_id: String,
    shared_units: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    let _ = (architecture_id, structure_id, shared_units);
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_copy_dwg_layer(
    _app: AppHandle,
    window: WebviewWindow,
    _attachment_id: String,
    _layer: String,
    _units: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_dwg_reference(
    _app: AppHandle,
    window: WebviewWindow,
    _attachment_id: String,
    _units: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_read_reference_progress(
    _app: AppHandle,
    window: WebviewWindow,
    _attachment_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_compare_dwg_reference_sheets(
    _app: AppHandle,
    window: WebviewWindow,
    _set_id: String,
    _first_sheet_id: String,
    _second_sheet_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_dwg_reference_roi(
    _app: AppHandle,
    window: WebviewWindow,
    _set_id: String,
    _parent_sheet_id: String,
    _region_xy: [f64; 4],
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_dwg_reference_image(
    _app: AppHandle,
    window: WebviewWindow,
    _set_id: String,
    _sheet_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_forget_attachment(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
) -> Result<(), String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_start(
    _app: AppHandle,
    window: WebviewWindow,
    _request: Value,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_start_dxf_case(
    _app: AppHandle,
    window: WebviewWindow,
    request: Value,
) -> Result<Value, String> {
    require_main(&window)?;
    let _ = request;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_continuation(
    _app: AppHandle,
    window: WebviewWindow,
    _prior_run_id: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_continue_source(
    _app: AppHandle,
    window: WebviewWindow,
    _prior_run_id: String,
    _source: Value,
    _allow_continue: bool,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_retained_floor(
    _app: AppHandle,
    window: WebviewWindow,
    _prior_run_id: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_review_retained_floor(
    _app: AppHandle,
    window: WebviewWindow,
    _prior_run_id: String,
    _selected_reviewer: String,
    _allow_review: bool,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_status(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_cancel(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_discard(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
) -> Result<(), String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_preview(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
    _review: Option<Value>,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_progress_preview(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
    _sha256: String,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}

#[tauri::command]
pub(crate) async fn tomoai_desktop_progress_viewport(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
    _sequence: u64,
    _sha256: String,
    _base_sequence: Option<u64>,
) -> Result<tauri::ipc::Response, String> {
    require_main(&window)?;
    disabled_err()
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_read_dxf_case_stage_viewport(
    _app: AppHandle,
    window: WebviewWindow,
    id: String,
    stage_id: String,
) -> Result<tauri::ipc::Response, String> {
    require_main(&window)?;
    let _ = (id, stage_id);
    disabled_err()
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_apply(
    _app: AppHandle,
    window: WebviewWindow,
    _id: String,
    _source: Value,
) -> Result<Value, String> {
    require_main(&window)?;
    disabled_err()
}
