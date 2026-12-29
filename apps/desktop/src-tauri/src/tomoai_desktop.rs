//! Thin trusted local Tauri registration. The actual embedded AI and native
//! owner workflow lives in the independently testable Rust host below.
#[path = "tomoai_desktop_host.rs"]
mod host;
use crate::kernel_session_v2_host::{AgentSource, NativeKernelSessionV2};
pub(crate) use host::TomoAiDesktopHost;
use host::{
    unavailable, AppendReviewRequest, AttachRequest, AttachmentTransferRequest, ConfirmRequest,
    DxfCaseStartRequest, StartRequest,
};
use serde_json::Value;
use tauri::{AppHandle, Manager};
fn host(app: &AppHandle) -> Result<tauri::State<'_, TomoAiDesktopHost>, String> {
    app.try_state::<TomoAiDesktopHost>()
        .ok_or_else(|| "TOMOAI host unavailable".into())
}
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|_| "TOMOAI host worker unavailable".to_owned())?
}
fn require_main(window: &tauri::WebviewWindow) -> Result<(), String> {
    if !crate::trusted_main(window) {
        return Err("TOMOAI commands require the trusted main window".into());
    }
    Ok(())
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_config(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || Ok(host(&app).map_or_else(|_| unavailable(), |h| h.config()))).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_model_catalog(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.model_catalog()).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_attach(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: AttachRequest,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.attach(request)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_attachment_transfer(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: AttachmentTransferRequest,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.attachment_transfer(request)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_read_dwg_overlay(
    app: AppHandle,
    window: tauri::WebviewWindow,
    attachment_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.read_dwg_overlay(&attachment_id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_read_dxf_case_reference(
    app: AppHandle,
    window: tauri::WebviewWindow,
    architecture_id: String,
    structure_id: String,
    shared_units: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.read_dxf_case_reference(&architecture_id, &structure_id, shared_units.as_deref())).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_copy_dwg_layer(
    app: AppHandle,
    window: tauri::WebviewWindow,
    attachment_id: String,
    layer: String,
    units: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.copy_dwg_layer(&attachment_id, &layer, units.as_deref())).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_dwg_reference(
    app: AppHandle,
    window: tauri::WebviewWindow,
    attachment_id: String,
    units: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.inspect_dwg_reference(&attachment_id, units.as_deref())).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_read_reference_progress(
    app: AppHandle,
    window: tauri::WebviewWindow,
    attachment_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.read_dwg_reference_progress(&attachment_id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_compare_dwg_reference_sheets(
    app: AppHandle,
    window: tauri::WebviewWindow,
    set_id: String,
    first_sheet_id: String,
    second_sheet_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || {
        host(&app)?.compare_dwg_reference_sheets(&set_id, &first_sheet_id, &second_sheet_id)
    })
    .await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_dwg_reference_roi(
    app: AppHandle,
    window: tauri::WebviewWindow,
    set_id: String,
    parent_sheet_id: String,
    region_xy: [f64; 4],
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.inspect_dwg_reference_roi(&set_id, &parent_sheet_id, region_xy))
        .await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_dwg_reference_image(
    app: AppHandle,
    window: tauri::WebviewWindow,
    set_id: String,
    sheet_id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.inspect_dwg_reference_image(&set_id, &sheet_id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_forget_attachment(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<(), String> {
    require_main(&window)?;
    blocking(move || host(&app)?.forget(&id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_start(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: StartRequest,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.start(&app.state::<NativeKernelSessionV2>(), request)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_start_dxf_case(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: DxfCaseStartRequest,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.start_dxf_case(&app.state::<NativeKernelSessionV2>(), request)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_continuation(
    app: AppHandle,
    window: tauri::WebviewWindow,
    prior_run_id: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.inspect_continuation(prior_run_id.as_deref())).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_continue_source(
    app: AppHandle,
    window: tauri::WebviewWindow,
    prior_run_id: String,
    source: AgentSource,
    allow_continue: bool,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || {
        host(&app)?.continue_source(
            &app.state::<NativeKernelSessionV2>(),
            &prior_run_id,
            source,
            allow_continue,
        )
    })
    .await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_inspect_retained_floor(
    app: AppHandle,
    window: tauri::WebviewWindow,
    prior_run_id: Option<String>,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.inspect_retained_floor(prior_run_id.as_deref())).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_review_retained_floor(
    app: AppHandle,
    window: tauri::WebviewWindow,
    prior_run_id: String,
    selected_reviewer: String,
    allow_review: bool,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || {
        host(&app)?.review_retained_floor(&prior_run_id, &selected_reviewer, allow_review)
    })
    .await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_status(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.status(&app.state::<NativeKernelSessionV2>(), &id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_cancel(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.cancel(&app.state::<NativeKernelSessionV2>(), &id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_discard(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<(), String> {
    require_main(&window)?;
    blocking(move || host(&app)?.discard(&app.state::<NativeKernelSessionV2>(), &id)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_preview(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    review: Option<AppendReviewRequest>,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.preview_review(&app.state::<NativeKernelSessionV2>(), &id, review))
        .await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_progress_preview(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    sha256: String,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || host(&app)?.progress_preview(&id, &sha256)).await
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_progress_viewport(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    sequence: u64,
    sha256: String,
    base_sequence: Option<u64>,
) -> Result<tauri::ipc::Response, String> {
    require_main(&window)?;
    blocking(move || {
        host(&app)?.progress_viewport(
            &app.state::<NativeKernelSessionV2>(),
            &id,
            sequence,
            &sha256,
            base_sequence,
        )
    })
    .await
    .map(tauri::ipc::Response::new)
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_read_dxf_case_stage_viewport(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    stage_id: String,
) -> Result<tauri::ipc::Response, String> {
    require_main(&window)?;
    blocking(move || {
        host(&app)?.read_dxf_case_stage_viewport(
            &app.state::<NativeKernelSessionV2>(), &id, &stage_id,
        )
    })
    .await
    .map(tauri::ipc::Response::new)
}
#[tauri::command]
pub(crate) async fn tomoai_desktop_apply(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    source: AgentSource,
) -> Result<Value, String> {
    require_main(&window)?;
    blocking(move || {
        host(&app)?.apply(
            &app.state::<NativeKernelSessionV2>(),
            ConfirmRequest { id, source },
        )
    })
    .await
}
