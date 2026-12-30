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

use crate::kernel_session_v2_host::{ProfessionInspection, ProfessionStage};
use std::collections::BTreeMap;
use tomo_cad::profession_container::{Profession, ProfessionAnchor, ProfessionManifest};

/// Copy four already-managed native projects into a new owned compartment
/// archive. No arbitrary path or geometry payload is accepted from the renderer.
#[tauri::command]
pub(crate) async fn project_library_profession_create_v1(
    window: WebviewWindow,
    app: AppHandle,
    source_projects: BTreeMap<Profession, String>,
    anchors: Vec<ProfessionAnchor>,
) -> Result<ProfessionManifest, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| {
        host.profession_create(&app_data, source_projects, anchors)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_profession_open_v1(
    window: WebviewWindow,
    app: AppHandle,
    bundle_id: String,
    profession: Profession,
    document_id: String,
) -> Result<ProfessionStage, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| {
        host.profession_open(&app_data, &bundle_id, profession, &document_id)
    })
    .await
}

/// The outer generation and selected native revision must both match.
#[tauri::command]
pub(crate) async fn project_library_profession_save_v1(
    window: WebviewWindow,
    app: AppHandle,
    document_id: String,
    expected_revision: u64,
    expected_generation: u64,
    metadata_json: String,
    ifc_sources_json: Option<String>,
) -> Result<ProfessionManifest, &'static str> {
    with_host(window, app, move |host, _| {
        host.profession_save(
            &document_id,
            expected_revision,
            expected_generation,
            &metadata_json,
            ifc_sources_json.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_profession_close_v1(
    window: WebviewWindow,
    app: AppHandle,
    document_id: String,
    expected_revision: u64,
) -> Result<(), &'static str> {
    with_host(window, app, move |host, _| {
        host.profession_close(&document_id, expected_revision)
    })
    .await
}

/// Explicit full verification; the selective open route does not perform this
/// operation and does not claim checks of unopened sections.
#[tauri::command]
pub(crate) async fn project_library_profession_inspect_v1(
    window: WebviewWindow,
    app: AppHandle,
    bundle_id: String,
) -> Result<ProfessionInspection, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| {
        host.profession_inspect(&app_data, &bundle_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_lineage_v1(
    window: WebviewWindow, app: AppHandle, document_id: String, expected_revision: u64,
) -> Result<crate::kernel_session_v2_host::LibraryLineage, &'static str> {
    with_host(window, app, move |host, _| host.library_lineage(&document_id, expected_revision)).await
}

#[tauri::command]
pub(crate) async fn project_library_lineage_resolve_v1(
    window: WebviewWindow, app: AppHandle, document_id: String, expected_revision: u64,
    expected_ledger_sha256: String, decision: tomo_cad::reference_lineage::LineageDecision,
) -> Result<crate::kernel_session_v2_host::LibraryLineage, &'static str> {
    with_host(window, app, move |host, _| {
        host.library_lineage_resolve(&document_id, expected_revision, &expected_ledger_sha256, decision)
    }).await
}

// Native branch collaboration uses only app-owned bundle/document/commit IDs.
// Renderer-supplied file paths, checkpoints and arbitrary native payloads never
// enter these operations.
#[tauri::command]
pub(crate) async fn project_library_discipline_baseline_v1(
    window: WebviewWindow, app: AppHandle, bundle_id: String,
) -> Result<crate::kernel_session_v2_host::NativeDisciplineBaseline, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| host.discipline_baseline(&app_data, &bundle_id)).await
}

/// Open a private edit stage pinned to the current baseline. Its ordinary
/// Save never publishes the shared bundle. The stage is disposable on close;
/// an issued commit is the durable immutable collaboration artifact.
#[tauri::command]
pub(crate) async fn project_library_discipline_open_branch_v1(
    window: WebviewWindow, app: AppHandle, bundle_id: String, profession: Profession,
    expected_manifest_sha256: String, document_id: String,
) -> Result<ProfessionStage, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| {
        host.discipline_open_branch(&app_data, &bundle_id, profession,
            &expected_manifest_sha256, &document_id)
    }).await
}

#[tauri::command]
pub(crate) async fn project_library_discipline_commit_v1(
    window: WebviewWindow, app: AppHandle, document_id: String, expected_revision: u64,
    expected_manifest_sha256: String, metadata_json: String, ifc_sources_json: Option<String>,
    dependencies: Vec<String>, references: Vec<tomo_cad::discipline_merge::DisciplineReference>,
) -> Result<crate::kernel_session_v2_host::NativeDisciplineCommit, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| {
        host.discipline_commit(&app_data, &document_id, expected_revision,
            &expected_manifest_sha256, &metadata_json, ifc_sources_json.as_deref(),
            dependencies, references)
    }).await
}

#[tauri::command]
pub(crate) async fn project_library_discipline_preview_merge_v1(
    window: WebviewWindow, app: AppHandle, bundle_id: String, expected_manifest_sha256: String,
    candidate_ids: Vec<String>,
) -> Result<crate::kernel_session_v2_host::NativeMergePreview, &'static str> {
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    with_host(window, app, move |host, _| {
        host.discipline_preview_merge(&app_data, &bundle_id, &expected_manifest_sha256, candidate_ids)
    }).await
}


use crate::kernel_session_v2_host::{NativeReleaseCheckout, NativeReviewBranch};
use tomo_cad::{
    review_release::ReviewMeetingMinutes,
    review_release_pipeline::{MergeResult, PreviewReceipt, PublicationReceipt, ReleaseReceipt},
};

async fn with_review_host<T: Send + 'static>(
    window: WebviewWindow,
    app: AppHandle,
    f: impl FnOnce(&NativeKernelSessionV2, &std::path::Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if !trusted(&window) {
        return Err("projectLibraryUntrusted".into());
    }
    let app_data = crate::desktop_app_data_dir(&app).map_err(|_| "projectLibraryUnavailable")?;
    tauri::async_runtime::spawn_blocking(move || {
        let host = app
            .try_state::<NativeKernelSessionV2>()
            .ok_or("projectLibraryUnavailable")?;
        f(&host, &app_data)
    })
    .await
    .map_err(|_| "projectLibraryUnavailable")?
}

#[tauri::command]
pub(crate) async fn project_library_review_initialize_v1(
    window: WebviewWindow,
    app: AppHandle,
    bundle_id: String,
    expected_manifest_sha256: String,
) -> Result<PublicationReceipt, String> {
    with_review_host(window, app, move |host, root| {
        host.review_initialize(root, &bundle_id, &expected_manifest_sha256)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_inspect_head_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
) -> Result<PublicationReceipt, String> {
    with_review_host(window, app, move |host, root| {
        host.review_inspect_head(root, &review_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_preview_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    expected_head_sha256: String,
    candidate_ids: Vec<String>,
) -> Result<PreviewReceipt, String> {
    with_review_host(window, app, move |host, root| {
        host.review_preview(root, &review_id, &expected_head_sha256, candidate_ids)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_merge_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    expected_head_sha256: String,
    candidate_ids: Vec<String>,
    minutes: ReviewMeetingMinutes,
) -> Result<MergeResult, String> {
    with_review_host(window, app, move |host, root| {
        host.review_merge(
            root,
            &review_id,
            &expected_head_sha256,
            candidate_ids,
            minutes,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_open_branch_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    expected_head_sha256: String,
    profession: Profession,
    document_id: String,
) -> Result<NativeReviewBranch, String> {
    with_review_host(window, app, move |host, root| {
        host.review_open_branch(
            root,
            &review_id,
            &expected_head_sha256,
            profession,
            &document_id,
        )
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_rollback_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    expected_head_sha256: String,
    version_sha256: String,
) -> Result<PublicationReceipt, String> {
    with_review_host(window, app, move |host, root| {
        host.review_rollback(root, &review_id, &expected_head_sha256, &version_sha256)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_issue_release_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    release_number: String,
    version_sha256: String,
) -> Result<ReleaseReceipt, String> {
    with_review_host(window, app, move |host, root| {
        host.review_issue_release(root, &review_id, &release_number, &version_sha256)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_verify_release_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    release_number: String,
) -> Result<ReleaseReceipt, String> {
    with_review_host(window, app, move |host, root| {
        host.review_verify_release(root, &review_id, &release_number)
    })
    .await
}

#[tauri::command]
pub(crate) async fn project_library_review_checkout_release_v1(
    window: WebviewWindow,
    app: AppHandle,
    review_id: String,
    release_number: String,
    profession: Profession,
    document_id: String,
) -> Result<NativeReleaseCheckout, String> {
    with_review_host(window, app, move |host, root| {
        host.review_checkout_release(root, &review_id, &release_number, profession, &document_id)
    })
    .await
}
