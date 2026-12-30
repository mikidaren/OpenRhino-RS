//! Only the main application page may explicitly save or stage an app-owned
//! library UUID. Neither operation accepts a path or checkpoint; IFC attachments are historical evidence only.
use crate::kernel_session_v2_host::{
    LibrarySaved, LibraryStage, NativeExactProjectRoot, NativeKernelSessionV2,
};
use tauri::{AppHandle, Manager, WebviewWindow};
use tomo_kernel_wasm::session_v2::native_project::NativeProjectError;

fn trusted(window: &WebviewWindow) -> bool {
    if !crate::trusted_main(window) {
        return false;
    }
    let Ok(url) = window.url() else { return false };
    let host = url.host_str();
    let packaged = url.port().is_none()
        && matches!(
            (url.scheme(), host),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        );
    let dev = tauri::is_dev()
        && url.scheme() == "http"
        && host == Some("localhost")
        && url.port() == Some(1420);
    (packaged || dev) && url.username().is_empty() && url.password().is_none()
}

fn reason(error: NativeProjectError) -> &'static str {
    match error {
        NativeProjectError::StaleGeneration => "projectLibraryStale",
        NativeProjectError::DocumentUnavailable => "projectLibraryUnavailable",
        NativeProjectError::InvalidProject => "projectLibraryInvalid",
        _ => "projectLibraryFailed",
    }
}

async fn with_host<T: Send + 'static>(
    window: WebviewWindow,
    app: AppHandle,
    f: impl FnOnce(&NativeKernelSessionV2, &NativeExactProjectRoot) -> Result<T, NativeProjectError>
        + Send
        + 'static,
) -> Result<T, &'static str> {
    if !trusted(&window) {
        return Err("projectLibraryUntrusted");
    }
    tauri::async_runtime::spawn_blocking(move || {
        let root = app
            .try_state::<NativeExactProjectRoot>()
            .ok_or("projectLibraryUnavailable")?;
        let host = app
            .try_state::<NativeKernelSessionV2>()
            .ok_or("projectLibraryUnavailable")?;
        f(&host, &root).map_err(reason)
    })
    .await
    .map_err(|_| "projectLibraryUnavailable")?
}

#[tauri::command]
pub(crate) async fn project_library_save_v1(
    window: WebviewWindow,
    app: AppHandle,
    document_id: String,
    expected_revision: u64,
    metadata_json: String,
    ifc_sources_json: Option<String>,
) -> Result<LibrarySaved, &'static str> {
    with_host(window, app, move |host, root| {
        host.library_save_with_ifc_sources(
            root,
            &document_id,
            expected_revision,
            &metadata_json,
            ifc_sources_json.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_stage_v1(
    window: WebviewWindow,
    app: AppHandle,
    project_id: String,
    document_id: String,
) -> Result<LibraryStage, &'static str> {
    with_host(window, app, move |host, root| {
        host.library_stage(root, &project_id, &document_id)
    })
    .await
}

/// Explicit versioned brief association on an already-owned native project.
#[tauri::command]
pub(crate) async fn project_library_program_brief_set_v1(
    window: WebviewWindow,
    app: AppHandle,
    document_id: String,
    expected_revision: u64,
    expected_brief_sha256: Option<String>,
    brief: tomo_cad::program_brief::ProgramBrief,
) -> Result<crate::kernel_session_v2_host::LibraryProgramBrief, &'static str> {
    with_host(window, app, move |host, _root| {
        host.library_set_program_brief(
            &document_id,
            expected_revision,
            expected_brief_sha256.as_deref(),
            brief,
        )
    })
    .await
}

/// Revision-pinned native report; no geometry write or arbitrary source input.
#[tauri::command]
pub(crate) async fn project_library_program_report_v1(
    window: WebviewWindow,
    app: AppHandle,
    document_id: String,
    expected_revision: u64,
) -> Result<tomo_cad::program_brief::ProgramReport, &'static str> {
    with_host(window, app, move |host, _root| {
        host.library_program_report(&document_id, expected_revision)
    })
    .await
}
