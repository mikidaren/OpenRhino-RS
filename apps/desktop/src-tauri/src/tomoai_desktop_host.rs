//! Local Tauri owner adapter to embedded TOMOAI, never a model or CLI caller.
//! The only CAD write path is a confirmed native preview on the original
//! registry incarnation. Isolated artifacts are not a scene replacement.
use crate::kernel_session_v2_host::{AgentDocumentScope, AgentSource, NativeKernelSessionV2};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tomo_kernel_wasm::session_v2::native_review_pin::{
    NativeAgentAppendV2, NativeAppendRootSelectionV2,
};
use tomoai_core::{
    agent_provider::compatible::{
        CompatibleConfig, CompatibleProvider, GoModelCatalog, MAX_LOGICAL_OUTPUT_TOKENS,
    },
    desktop_agent_embedded::{
        DesktopAgentMode, DesktopAgentOptions, DesktopAttachment, DesktopAttachmentKind,
        DesktopEmbeddedConfig, DesktopProfessionalOptions, DesktopSourceContext,
        EmbeddedDesktopAgentRun, MAX_DESKTOP_TASK_SECONDS, MAX_PROFESSIONAL_ROUNDS,
    },
    desktop_agent_run::DesktopAgentGrant,
};

#[path = "tomoai_desktop_attachment_transfer.rs"]
mod attachment_transfer;
pub(crate) use attachment_transfer::AttachmentTransferRequest;
use attachment_transfer::{attachment_cap, verify_pin, DWG_SOURCE_CAP};
#[path = "tomoai_desktop_append_source_cache.rs"]
mod append_cache;
use append_cache::{AppendArtifactPin, CachedAppendSource};
#[path = "tomoai_desktop_continuation.rs"]
mod continuation;
#[path = "tomoai_desktop_drawing.rs"]
mod drawing;
#[cfg(test)]
#[path = "tomoai_desktop_drawing_tests.rs"]
mod drawing_tests;
#[path = "tomoai_desktop_dxf_case.rs"]
mod dxf_case;
pub(crate) use dxf_case::DxfCaseStartRequest;
#[path = "tomoai_desktop_dwg_overlay.rs"]
mod dwg_overlay;
#[cfg(test)]
#[path = "tomoai_desktop_host_tests.rs"]
mod host_tests;
#[path = "tomoai_desktop_models.rs"]
mod models;
#[path = "tomoai_desktop_progress_viewport.rs"]
mod progress_viewport;
#[path = "tomoai_desktop_reference_set.rs"]
mod reference_set;
#[path = "tomoai_desktop_retained_floor_review.rs"]
mod retained_floor_review;
#[path = "tomoai_desktop_selected.rs"]
mod selected;

const MIB: usize = 1024 * 1024;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
fn id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NEXT_ID.fetch_add(1, Ordering::Relaxed)
    )
}
fn digest(raw: &[u8]) -> String {
    Sha256::digest(raw)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn pin_valid(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn bounded(path: &Path, cap: usize) -> Result<Vec<u8>, String> {
    let f = File::open(path).map_err(|_| "local artifact unavailable".to_owned())?;
    let m = f
        .metadata()
        .map_err(|_| "local artifact unavailable".to_owned())?;
    if !m.is_file() || m.len() == 0 || m.len() > cap as u64 {
        return Err("local artifact size refused".into());
    }
    let mut b = Vec::new();
    f.take(cap as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|_| "local artifact read failed".to_owned())?;
    if b.len() as u64 != m.len() {
        return Err("local artifact changed".into());
    }
    Ok(b)
}
fn checked(path: &Path, pin: &str, cap: usize) -> Result<Vec<u8>, String> {
    let b = bounded(path, cap)?;
    if !pin_valid(pin) || digest(&b) != pin {
        return Err("local artifact pin changed".into());
    }
    Ok(b)
}
fn own_artifact_path(root: &Path, leaf: &str) -> Result<PathBuf, String> {
    let p = Path::new(leaf);
    if p.is_absolute()
        || p.components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err("unsafe isolated artifact leaf".into());
    }
    let p =
        fs::canonicalize(root.join(p)).map_err(|_| "isolated artifact unavailable".to_owned())?;
    let r = fs::canonicalize(root).map_err(|_| "isolated run unavailable".to_owned())?;
    if !p.starts_with(&r) {
        return Err("isolated artifact escaped owning directory".into());
    }
    Ok(p)
}
fn own_artifact(root: &Path, leaf: &str, pin: &str, cap: usize) -> Result<Vec<u8>, String> {
    checked(&own_artifact_path(root, leaf)?, pin, cap)
}
fn valid_attachment_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
}
fn attachment_extension(kind: AttachmentKind, raw: &[u8]) -> Result<&'static str, String> {
    match kind {
        AttachmentKind::Image if raw.starts_with(b"\x89PNG\r\n\x1a\n") => Ok("png"),
        AttachmentKind::Image if raw.starts_with(&[0xff, 0xd8]) => Ok("jpg"),
        AttachmentKind::Pdf if raw.starts_with(b"%PDF-") => Ok("pdf"),
        AttachmentKind::Dwg if raw.starts_with(b"AC10") => Ok("dwg"),
        AttachmentKind::Dxf => Ok("dxf"),
        _ => Err("selected bytes differ from file kind".into()),
    }
}
fn private_file(path: &Path, raw: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .and_then(|mut f| f.write_all(raw).and_then(|_| f.sync_all()))
        .map_err(|_| "local attachment publication failed".into())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct InstallConfig {
    schema: String,
    native: PathBuf,
    native_sha256: String,
    curl: PathBuf,
    curl_sha256: String,
    builder_provider: String,
    builder_model: String,
    supervisor_provider: Option<String>,
    supervisor_model: Option<String>,
    supervisor_vision_documentation: Option<String>,
    pdf_info: Option<PathBuf>,
    pdf_info_sha256: Option<String>,
    pdf_cairo: Option<PathBuf>,
    pdf_cairo_sha256: Option<String>,
    pdf_text: Option<PathBuf>,
    pdf_text_sha256: Option<String>,
}
impl InstallConfig {
    fn metadata(root: &Path) -> Result<Self, String> {
        let raw = bounded(&root.join("runtime.json"), 32 * 1024)?;
        let c: Self = serde_json::from_slice(&raw)
            .map_err(|_| "invalid trusted TOMOAI runtime configuration".to_owned())?;
        if c.schema != "tomoai.desktop-install/1"
            || !c.native.is_absolute()
            || !c.curl.is_absolute()
            || !pin_valid(&c.native_sha256)
            || !pin_valid(&c.curl_sha256)
            || c.builder_model.trim().is_empty()
        {
            return Err("trusted TOMOAI runtime not configured".into());
        }
        provider(&c.builder_provider)?;
        Ok(c)
    }
    fn read(root: &Path) -> Result<Self, String> {
        let c = Self::metadata(root)?;
        checked(&c.native, &c.native_sha256, 256 * MIB)?;
        checked(&c.curl, &c.curl_sha256, 64 * MIB)?;
        Ok(c)
    }
    fn builder(&self) -> String {
        format!("{}:{}", self.builder_provider, self.builder_model)
    }
    fn supervisor(&self) -> Option<String> {
        Some(format!(
            "{}:{}",
            self.supervisor_provider.as_ref()?,
            self.supervisor_model.as_ref()?
        ))
    }
}
fn provider(name: &str) -> Result<CompatibleProvider, String> {
    Ok(match name {
        "openai" => CompatibleProvider::OpenAi,
        "deepseek" => CompatibleProvider::DeepSeek,
        "gemini" => CompatibleProvider::Gemini,
        "openrouter" => CompatibleProvider::OpenRouter,
        "opencode" => CompatibleProvider::OpenCode,
        "opencode-go" => CompatibleProvider::OpenCodeGo,
        // Explicit numeric loopback only for trusted local test/development installation.
        s if s.starts_with("local:") => CompatibleProvider::Local {
            port: s[6..]
                .parse()
                .ok()
                .filter(|p| *p != 0)
                .ok_or_else(|| "invalid local provider".to_owned())?,
        },
        _ => return Err("unsupported configured provider".into()),
    })
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AttachmentKind {
    Image,
    Pdf,
    Dwg,
    Dxf,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AttachRequest {
    name: String,
    kind: AttachmentKind,
    base64: String,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentDescription {
    id: String,
    name: String,
    kind: AttachmentKind,
    bytes: usize,
    sha256: String,
    state: &'static str,
    #[serde(flatten)]
    drawing: drawing::DrawingRecognition,
}
struct StoredAttachment {
    description: AttachmentDescription,
    path: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Settings {
    mode: String,
    scope: String,
    builder: String,
    supervisor: String,
    total_tokens: u64,
    #[serde(default)]
    max_output_tokens: Option<u64>,
    time_seconds: u64,
    iterations: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Grants {
    text: bool,
    images: bool,
    public_research: bool,
    #[serde(default)]
    supervisor_review: bool,
    #[serde(default)]
    derived_text: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AttachmentRef {
    id: String,
    name: String,
    kind: AttachmentKind,
    page: Option<u32>,
    scale: Option<u32>,
    units: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StartRequest {
    prompt: String,
    settings: Settings,
    attachments: Vec<AttachmentRef>,
    source: AgentSource,
    grants: Grants,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ConfirmRequest {
    pub(crate) id: String,
    pub(crate) source: AgentSource,
}

/// Trusted main-window review message. A render acknowledgement cannot select new geometry.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AppendReviewRequest {
    pub(crate) source: AgentSource,
    pub(crate) review_id: Option<String>,
    pub(crate) roots: Option<NativeAppendRootSelectionV2>,
    #[serde(default)]
    pub(crate) painted: bool,
}
fn review_matches(
    binding: &Option<(String, AgentSource)>,
    token: &str,
    source: &AgentSource,
) -> bool {
    binding
        .as_ref()
        .is_some_and(|(id, expected)| id == token && expected == source)
}
#[cfg(test)]
#[test]
fn append_review_token_binds_document_revision_selection_and_plane() {
    let generation = AgentSource {
        document_id: "source".into(),
        revision: 8,
        selection_ids: vec![],
        selection_version: Some(1),
        plane_version: Some(2),
    };
    let binding = Some(("fresh".into(), generation.clone()));
    assert!(review_matches(&binding, "fresh", &generation));
    for changed in [
        AgentSource {
            document_id: "other".into(),
            ..generation.clone()
        },
        AgentSource {
            revision: 9,
            ..generation.clone()
        },
        AgentSource {
            selection_version: Some(3),
            ..generation.clone()
        },
        AgentSource {
            plane_version: Some(3),
            ..generation.clone()
        },
        AgentSource {
            selection_ids: vec!["other".into()],
            ..generation.clone()
        },
    ] {
        assert!(!review_matches(&binding, "fresh", &changed));
    }
    assert!(!review_matches(&binding, "old", &generation));
    assert!(!review_matches(&None, "fresh", &generation));
}
struct Run {
    worker: EmbeddedDesktopAgentRun,
    root: PathBuf,
    scope: AgentDocumentScope,
    selected_snapshot: Option<Value>,
    started: Instant,
    terminal_elapsed: Option<f64>,
    review_available: bool,
    append_review: Option<(String, AgentSource)>,
    append_artifact: Option<AppendArtifactPin>,
    status: Value,
    cancel_requested: bool,

    staged: Option<NativeAgentAppendV2>,
    stage_baseline: Option<progress_viewport::StageReadBaseline>,
    apply_message: Option<String>,
    applied_revision: Option<u64>,
    continuation: Option<Value>,
    dwg_source_pin: Option<String>,
}
struct Inner {
    root: PathBuf,
    go_catalog: Option<GoModelCatalog>,
    attachments: BTreeMap<String, StoredAttachment>,
    pending_attachments: BTreeMap<String, attachment_transfer::PendingAttachment>,
    runs: BTreeMap<String, Run>,
    append_source_cache: Option<CachedAppendSource>,
    review_active: bool,
    reference_sets: BTreeMap<String, reference_set::ReferenceInspection>,
    reference_pending: BTreeMap<String, (PathBuf, String)>,
}
pub(crate) struct TomoAiDesktopHost(Mutex<Inner>);
impl TomoAiDesktopHost {
    pub(crate) fn new(app_data: &Path) -> Result<Self, String> {
        let root = app_data.join("tomoai");
        fs::create_dir_all(root.join("attachments"))
            .and_then(|_| fs::create_dir_all(root.join("runs")))
            .map_err(|_| "TOMOAI app-data unavailable".to_owned())?;
        Ok(Self(Mutex::new(Inner {
            root: fs::canonicalize(root).map_err(|_| "TOMOAI app-data unavailable".to_owned())?,
            go_catalog: None,
            attachments: BTreeMap::new(),
            pending_attachments: BTreeMap::new(),
            runs: BTreeMap::new(),
            append_source_cache: None,
            review_active: false,
            reference_sets: BTreeMap::new(),
            reference_pending: BTreeMap::new(),
        })))
    }
    pub(crate) fn config(&self) -> Value {
        let Ok(s) = self.0.lock() else {
            return unavailable();
        };
        let Ok(c) = InstallConfig::read(&s.root) else {
            return unavailable();
        };
        let supervisor = c.supervisor().filter(|_| {
            c.supervisor_provider
                .as_deref()
                .is_some_and(|p| provider(p).is_ok())
        });
        let mut models = vec![c.builder()];
        if let Some(m) = &supervisor {
            if !models.contains(m) {
                models.push(m.clone());
            }
        }
        let Ok(builder_provider) = provider(&c.builder_provider) else {
            return unavailable();
        };
        let builder_output_limit =
            CompatibleConfig::provider_output_limit_for(builder_provider, &c.builder_model);
        let default_output =
            CompatibleConfig::default_logical_output_limit_for(builder_provider, &c.builder_model);
        let go_flash = matches!(builder_provider, CompatibleProvider::OpenCodeGo)
            && c.builder_model == "deepseek-v4.1-flash";
        json!({"configured":true,"dxfCaseReferenceAvailable":true,"dxfCaseStageViewportAvailable":true,"dwgReferenceSetAvailable":true,"dwgReferenceRoiAvailable":true,"dwgReferenceCompareAvailable":true,"goCatalogAvailable":models::installed_go(&c),"models":models,"builder":c.builder(),"supervisor":supervisor,
            "professionalAvailable":supervisor.is_some(),"dwgProfessionalAvailable":supervisor.is_some(),"sourceContinuationAvailable":supervisor.is_some(),"retainedFloorReviewAvailable":supervisor.is_some()||models::installed_go(&c),"dwgArchitectureAvailable":true,"isolatedDraftOnly":false,"currentDocumentApplySupported":true,"selectedEditSupported":true,"maxTimeSeconds":MAX_DESKTOP_TASK_SECONDS,
            "maxReviewRounds":MAX_PROFESSIONAL_ROUNDS,"defaultReviewRounds":16,"defaultTaskSeconds":if go_flash{MAX_DESKTOP_TASK_SECONDS}else{1800},"maxOutputTokens":MAX_LOGICAL_OUTPUT_TOKENS,"defaultOutputTokens":default_output,"builderOutputLimit":builder_output_limit,"builderOutputLimitBasis":if go_flash{"advertised_catalog_not_live_probe"}else{"conservative_product_ceiling"},
            "builderContextCompactionTokens":CompatibleConfig::default_context_compaction_tokens_for(builder_provider,&c.builder_model),"supervisorOutputLimit":c.supervisor_provider.as_deref().and_then(|p|provider(p).ok()).zip(c.supervisor_model.as_deref()).map(|(p,m)|CompatibleConfig::provider_output_limit_for(p,m)),
            "message":"Embedded TOMOAI: isolated native draft, explicit native append when compatible. Selected Quick edit: one loose native body, Move or linear Array."})
    }
    pub(crate) fn attach(&self, request: AttachRequest) -> Result<Value, String> {
        // Compatibility route for old clients: larger DWG uses the bounded
        // transfer command rather than raising the size of one IPC message.
        let cap = attachment_cap(request.kind).min(32 * MIB);
        if !valid_attachment_name(&request.name) || request.base64.len() > cap.div_ceil(3) * 4 {
            return Err("Invalid local attachment or too large for a single IPC message; use file transfer.".into());
        }
        let raw = STANDARD
            .decode(request.base64)
            .map_err(|_| "invalid selected file encoding")?;
        if raw.is_empty() || raw.len() > cap {
            return Err("selected file exceeds local limit".into());
        }
        let ext = attachment_extension(request.kind, &raw)?;
        let root = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable")?
            .root
            .clone();
        let id = id("attachment");
        let path = root.join("attachments").join(format!("{id}.{ext}"));
        private_file(&path, &raw)?;
        self.recognize_attachment(
            id,
            request.name,
            request.kind,
            path,
            digest(&raw),
            &raw,
            &root,
        )
    }
    fn recognize_attachment(
        &self,
        id: String,
        name: String,
        kind: AttachmentKind,
        path: PathBuf,
        pin: String,
        raw: &[u8],
        root: &Path,
    ) -> Result<Value, String> {
        let config = InstallConfig::metadata(root).ok();
        let (recognition, drawing) = drawing::recognize(kind, &path, &pin, raw, config.as_ref());
        let description = AttachmentDescription {
            id: id.clone(),
            name,
            kind,
            bytes: raw.len(),
            sha256: pin,
            state: recognition,
            drawing,
        };
        let reply =
            serde_json::to_value(&description).map_err(|_| "attachment descriptor unavailable")?;
        self.0
            .lock()
            .map_err(|_| "TOMOAI host unavailable")?
            .attachments
            .insert(id, StoredAttachment { description, path });
        Ok(reply)
    }
    pub(crate) fn forget(&self, id: &str) -> Result<(), String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        s.attachments.remove(id);
        s.reference_pending.remove(id);
        s.reference_sets.retain(|_, set| set.attachment_id != id);
        Ok(())
    }
    pub(crate) fn start(
        &self,
        kernel: &NativeKernelSessionV2,
        req: StartRequest,
    ) -> Result<Value, String> {
        self.start_impl(kernel, req, None)
    }
    pub(crate) fn start_dxf_case(
        &self,
        kernel: &NativeKernelSessionV2,
        req: DxfCaseStartRequest,
    ) -> Result<Value, String> {
        let (start, roles) = req.into_parts()?;
        self.start_impl(kernel, start, Some(roles))
    }
    fn start_impl(
        &self,
        kernel: &NativeKernelSessionV2,
        req: StartRequest,
        dxf_roles: Option<dxf_case::DxfCaseRoles>,
    ) -> Result<Value, String> {
        let selected = req.settings.scope == "selection";
        if !selected && req.settings.scope != "project" {
            return Err("Unknown native scope".into());
        }
        if selected
            && (req.settings.mode != "quick"
                || !req.attachments.is_empty()
                || req.grants.public_research
                || req.grants.images
                || req.grants.derived_text
                || req.grants.supervisor_review)
        {
            return Err(
                "Selected native edit uses Quick mode, one loose body and approved task text only."
                    .into(),
            );
        }
        if !matches!(req.settings.mode.as_str(), "quick" | "professional") {
            return Err("Unknown embedded TOMOAI mode; no fallback.".into());
        }
        if !req.grants.text {
            return Err("Explicit text disclosure approval required.".into());
        }
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        if s.review_active
            || s.runs.values_mut().any(|r| {
                r.refresh();
                r.is_running()
            })
        {
            return Err("An embedded TOMOAI run is already active.".into());
        }
        if s.runs.len() >= 32 {
            return Err("Discard completed run entries before starting more.".into());
        }
        let dxf_case = dxf_roles
            .map(|roles| roles.pin(&req.attachments, &s.attachments))
            .transpose()?;
        let mut c = InstallConfig::read(&s.root)?;
        let (builder_provider, builder_model, builder_catalog) =
            models::resolve_role(&c, s.go_catalog.as_ref(), &req.settings.builder, false)?;
        let mut catalog_roles = Vec::new();
        if let Some(m) = &builder_catalog {
            catalog_roles.push(m.clone());
        }
        c.builder_provider = builder_provider;
        c.builder_model = builder_model;
        if req.settings.total_tokens == 0
            || req.settings.total_tokens > 2_000_000
            || req
                .settings
                .max_output_tokens
                .is_some_and(|n| n == 0 || n > MAX_LOGICAL_OUTPUT_TOKENS)
            || req.settings.time_seconds == 0
            || req.settings.time_seconds > MAX_DESKTOP_TASK_SECONDS
        {
            return Err("Invalid task budget.".into());
        }
        let mode = if req.settings.mode == "professional" {
            if !(1..=MAX_PROFESSIONAL_ROUNDS).contains(&req.settings.iterations) {
                return Err("Invalid supervisor review round budget.".into());
            }
            if !req.grants.supervisor_review || req.grants.public_research {
                return Err("Professional requires the explicitly approved configured supervisor and separate local-reference scope.".into());
            }
            let (supervisor_provider, supervisor_model, supervisor_catalog) =
                models::resolve_role(&c, s.go_catalog.as_ref(), &req.settings.supervisor, true)?;
            let documentation = models::catalog_vision_documentation(
                supervisor_catalog.as_ref(),
                c.supervisor_vision_documentation.clone(),
            );
            if let Some(m) = supervisor_catalog {
                if !catalog_roles.iter().any(|r| r.id() == m.id()) {
                    catalog_roles.push(m);
                }
            }
            c.supervisor_provider = Some(supervisor_provider);
            c.supervisor_model = Some(supervisor_model);
            DesktopAgentMode::Professional(DesktopProfessionalOptions {
                supervisor_provider: provider(
                    c.supervisor_provider
                        .as_deref()
                        .ok_or("Supervisor not installed")?,
                )?,
                supervisor_model: c
                    .supervisor_model
                    .clone()
                    .ok_or("Supervisor not installed")?,
                supervisor_vision_documentation: documentation,
                rounds: req.settings.iterations,
                max_task_tokens: req.settings.total_tokens,
                time_budget_seconds: req.settings.time_seconds,
                allow_supervisor_review: true,
            })
        } else {
            DesktopAgentMode::Quick
        };
        let images_requested = req
            .attachments
            .iter()
            .any(|a| a.kind == AttachmentKind::Image);
        let drawing_requested = req
            .attachments
            .iter()
            .any(|a| a.kind != AttachmentKind::Image);
        if req.attachments.len() > 6 || (images_requested && !req.grants.images) {
            return Err("Explicit selected image disclosure required.".into());
        }
        if dxf_case.is_none()
            && drawing_requested
            && (images_requested
                || req.attachments.len() != 1
                || (req.settings.mode != "quick"
                    && !(req.attachments[0].kind == AttachmentKind::Dwg
                        && req.grants.images
                        && req.grants.derived_text))
                || req.grants.public_research)
        {
            return Err(
                "One local drawing, no mixed images or public research. Professional requires the derived DWG architecture route.".into(),
            );
        }
        let pdf_vision_requested = req.grants.images
            && req.attachments.len() == 1
            && req.attachments[0].kind == AttachmentKind::Pdf;
        // For a sole local DWG, the image grant approves derived native
        // presentation rasters, never raw drawing bytes. TOMOAI owns routing
        // and modeling; without this grant the existing exact reference route
        // remains unchanged.
        let dwg_architecture = req.grants.images
            && req.attachments.len() == 1
            && req.attachments[0].kind == AttachmentKind::Dwg;
        let mut attachments = Vec::new();
        for a in req.attachments.into_iter().filter(|_| dxf_case.is_none()) {
            let stored = s
                .attachments
                .get(&a.id)
                .ok_or_else(|| "Unknown selected attachment".to_owned())?;
            if a.name != stored.description.name || a.kind != stored.description.kind {
                return Err("Selected attachment descriptor changed.".into());
            }
            verify_pin(
                &stored.path,
                &stored.description.sha256,
                attachment_cap(a.kind),
            )?;
            let kind = drawing::to_kind(&c, stored, &a, req.grants.derived_text, dwg_architecture)?;
            attachments.push(DesktopAttachment {
                path: stored.path.clone(),
                sha256: stored.description.sha256.clone(),
                kind,
            });
        }
        let scope = kernel.capture_tomoai_scope(req.source)?;
        if selected && !kernel.tomoai_loose_selection(&scope) {
            return Err("Select one current loose native body.".into());
        }
        let run_id = id("run");
        let root = s.root.join("runs").join(&run_id);
        let config = DesktopEmbeddedConfig {
            native: c.native,
            native_sha: c.native_sha256,
            curl: c.curl,
            curl_sha: c.curl_sha256,
            provider: provider(&c.builder_provider)?,
            model: c.builder_model,
            pdf: None,
            timeout_seconds: req.settings.time_seconds,
            max_task_tokens: Some(req.settings.total_tokens),
            max_output_tokens: req.settings.max_output_tokens,
        };
        let grant = DesktopAgentGrant {
            public_text: true,
            public_research: req.grants.public_research,
            researched_concept: req.grants.public_research,
            isolated_draft: true,
            preview: true,
        };
        let dwg_source_pin = dwg_architecture.then(|| attachments[0].sha256.clone());
        let project_context = DesktopSourceContext {
            document_id: scope.source.document_id.clone(),
            revision: scope.source.revision,
            selection_ids: Vec::new(),
        };
        let options = DesktopAgentOptions {
            mode,
            source_context: Some(project_context.clone()),
            allow_image_vision: images_requested || pdf_vision_requested || dwg_architecture,
            attachments,
        };
        let selected_packet = if selected {
            Some(selected::packet(&scope, &run_id, &req.prompt)?)
        } else {
            None
        };
        let case_started = dxf_case.is_some();
        let worker = if let Some(case) = dxf_case {
            case.start(&config, &grant, project_context, &root, &req.prompt, builder_catalog)
        } else if let Some(packet) = &selected_packet {
            let source = DesktopSourceContext {
                document_id: scope.source.document_id.clone(),
                revision: scope.source.revision,
                selection_ids: scope.source.selection_ids.clone(),
            };
            let raw = serde_json::to_vec(packet).map_err(|e| e.to_string())?;
            if let Some(model) = builder_catalog.as_ref() {
                EmbeddedDesktopAgentRun::start_selected_with_go_catalog(
                    &config, &source, &raw, true, &root, model,
                )
            } else {
                EmbeddedDesktopAgentRun::start_selected(&config, &source, &raw, true, &root)
            }
        } else if !catalog_roles.is_empty() {
            EmbeddedDesktopAgentRun::start_with_go_catalog(
                &config,
                &grant,
                &options,
                &root,
                &req.prompt,
                catalog_roles,
            )
        } else {
            EmbeddedDesktopAgentRun::start(&config, &grant, &options, &root, &req.prompt)
        }
        .map_err(|e| format!("TOMOAI start refused: {e:?}"))?;
        let run = Run {
            worker,
            root,
            scope,
            selected_snapshot: selected_packet.map(|p| p["snapshot"].clone()),
            started: Instant::now(),
            terminal_elapsed: None,
            review_available: false,
            append_review: None,
            append_artifact: None,
            status: if case_started {
                json!({"state":"running","desktop_dxf_case":true})
            } else {
                json!({"state":"running"})
            },
            cancel_requested: false,

            staged: None,
            stage_baseline: None,
            apply_message: None,
            applied_revision: None,
            continuation: None,
            dwg_source_pin,
        };
        let reply = run.view(&run_id, kernel);
        s.append_source_cache = None;
        s.runs.insert(run_id, run);
        Ok(reply)
    }
    pub(crate) fn status(&self, kernel: &NativeKernelSessionV2, id: &str) -> Result<Value, String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        let Inner {
            runs,
            append_source_cache,
            ..
        } = &mut *s;
        let run = runs
            .get_mut(id)
            .ok_or_else(|| "Unknown TOMOAI run".to_owned())?;
        run.refresh();
        append_cache::retire_changed(append_source_cache, id, &run.status);
        if run.selected_snapshot.is_none()
            && run.applied_revision.is_none()
            && (!kernel.tomoai_scope_is_current(&run.scope)
                || run.append_artifact.as_ref().is_some_and(|pin| {
                    AppendArtifactPin::from_status(&run.status).as_ref() != Ok(pin)
                }))
        {
            run.retire_append_review(kernel, append_source_cache, id)?;
        }
        Ok(run.view(id, kernel))
    }
    pub(crate) fn cancel(&self, kernel: &NativeKernelSessionV2, id: &str) -> Result<Value, String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        let Inner {
            runs,
            append_source_cache,
            ..
        } = &mut *s;
        let run = runs
            .get_mut(id)
            .ok_or_else(|| "Unknown TOMOAI run".to_owned())?;
        run.refresh();
        append_cache::retire(append_source_cache, id);
        if run.is_running() {
            run.worker
                .cancel()
                .map_err(|e| format!("Cancel refused: {e:?}"))?;
            run.cancel_requested = true;
        }
        if run.applied_revision.is_none() {
            run.cancel_requested = true;
            run.review_available = false;
            run.append_review = None;
            run.append_artifact = None;
            run.stage_baseline = None;
        }
        if let Some(stage) = run.staged.take() {
            kernel.cancel_tomoai_append(&stage)?;
        }
        Ok(run.view(id, kernel))
    }
    pub(crate) fn discard(&self, kernel: &NativeKernelSessionV2, id: &str) -> Result<(), String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        let Inner {
            runs,
            append_source_cache,
            ..
        } = &mut *s;
        let run = runs
            .get_mut(id)
            .ok_or_else(|| "Unknown TOMOAI run".to_owned())?;
        run.refresh();
        append_cache::retire(append_source_cache, id);
        if run.is_running() {
            return Err("Cancel and wait for the terminal run before discarding.".into());
        }
        if let Some(stage) = run.staged.take() {
            kernel.cancel_tomoai_append(&stage)?;
        }
        runs.remove(id);
        Ok(())
    }
    /// Read the latest actual cumulative floor PNG without creating an Apply lease.
    pub(crate) fn progress_preview(&self, id: &str, sha256: &str) -> Result<Value, String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        let run = s
            .runs
            .get_mut(id)
            .ok_or_else(|| "Unknown TOMOAI run".to_owned())?;
        run.refresh();
        let progress = &run.status["progressive_floor_progress"];
        if progress["schema"] != "tomoai.progressive-floor-progress/1"
            || progress["preview_sha256"].as_str() != Some(sha256)
        {
            return Err(
                "Native floor preview changed or is unavailable. Read current progress first."
                    .into(),
            );
        }
        let leaf = progress["preview_leaf"]
            .as_str()
            .ok_or_else(|| "Native floor preview unavailable".to_owned())?;
        let png = own_artifact(&run.root, leaf, sha256, 16 * MIB)?;
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Native preview is not PNG".into());
        }
        Ok(
            json!({"pngBase64":STANDARD.encode(png),"sha256":sha256,"mime":"image/png","projectWriteAuthorized":false}),
        )
    }

    #[cfg(test)]
    pub(crate) fn preview(
        &self,
        kernel: &NativeKernelSessionV2,
        id: &str,
    ) -> Result<Value, String> {
        self.preview_review(kernel, id, None)
    }
    pub(crate) fn preview_review(
        &self,
        kernel: &NativeKernelSessionV2,
        id: &str,
        request: Option<AppendReviewRequest>,
    ) -> Result<Value, String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        let Inner {
            runs,
            append_source_cache,
            ..
        } = &mut *s;
        let run = runs
            .get_mut(id)
            .ok_or_else(|| "Unknown TOMOAI run".to_owned())?;
        run.refresh();
        append_cache::retire_changed(append_source_cache, id, &run.status);
        if run.selected_snapshot.is_some() {
            if request.is_some() {
                return Err("Selected body edits do not accept append root review.".into());
            }
            return selected_preview(run, kernel, id);
        }
        if run.status["progressive_floor_progress"]["schema"]
            == "tomoai.progressive-floor-progress/1"
            && run.status["progressive_floor_progress"]["completed"] != true
        {
            return Err("Complete floor workflow is not yet accepted; inspect the isolated stage preview instead.".into());
        }
        if run.status["state"] != "isolated_native_draft_verified" {
            return Err("Verified isolated native draft unavailable.".into());
        }
        if run.status["geometry_kind"].is_string() && run.status["append_eligible"] != true {
            return Err("Verified drawing reference retained locally; native authored append is unavailable.".into());
        }
        if run.cancel_requested
            || run.applied_revision.is_some()
            || !kernel.tomoai_scope_is_current(&run.scope)
        {
            run.retire_append_review(kernel, append_source_cache, id)?;
            return Err("Current native document changed or preview already consumed.".into());
        }
        let source = request
            .as_ref()
            .map_or_else(|| run.scope.source.clone(), |r| r.source.clone());
        if source.document_id != run.scope.source.document_id
            || source.revision != run.scope.source.revision
            || source.selection_ids != run.scope.source.selection_ids
        {
            return Err("Review source differs from the current native document.".into());
        }
        if let Some(r) = request.as_ref() {
            if r.review_id
                .as_ref()
                .is_some_and(|token| run.append_review.as_ref().map(|x| &x.0) != Some(token))
                || (r.roots.is_some() && r.review_id.is_none())
            {
                return Err("Review changed; reopen the latest native preview.".into());
            }
            if r.painted {
                if r.roots.is_some()
                    || !r
                        .review_id
                        .as_ref()
                        .is_some_and(|token| review_matches(&run.append_review, token, &source))
                {
                    return Err("Rendered review is not the current selection.".into());
                }
                if let Err(e) = run.verify_append_artifact() {
                    run.retire_append_review(kernel, append_source_cache, id)?;
                    return Err(e);
                }
                let stage = run
                    .staged
                    .as_ref()
                    .ok_or("No roots in the current review.")?;
                kernel.tomoai_append_commit_view_ready(stage)?;
                run.review_available = true;
                return Ok(
                    json!({"reviewId":r.review_id,"applyAvailable":true,"projectWriteAuthorized":false}),
                );
            }
        }
        let roots = request.as_ref().and_then(|r| r.roots.as_ref());
        let empty =
            roots.is_some_and(|s| s.root_object_ids.is_empty() && s.root_instance_ids.is_empty());
        if !empty
            && request.as_ref().is_some_and(|r| r.review_id.is_some())
            && run
                .append_artifact
                .as_ref()
                .is_some_and(|pin| AppendArtifactPin::from_status(&run.status).as_ref() != Ok(pin))
        {
            run.retire_append_review(kernel, append_source_cache, id)?;
            return Err("Isolated checkpoint changed; reopen the latest native preview.".into());
        }
        // Restaging always retires the former native lease AND its confirmation token.
        run.review_available = false;
        run.append_review = None;
        run.append_artifact = None;
        if let Some(stage) = run.staged.take() {
            kernel.cancel_tomoai_append(&stage)?;
        }
        let review_token = self::id("append-review");
        run.append_review = Some((review_token.clone(), source));
        if empty {
            // Empty also retires a review when the UI switches documents.
            append_cache::retire(append_source_cache, id);
            return Ok(
                json!({"reviewId":review_token,"applyAvailable":false,"viewportPreview":null,"viewportMessage":"No roots selected.","projectWriteAuthorized":false}),
            );
        }
        // A drawing-reference result can have a real native viewport projection
        // and no PNG. Never generate or imply a fake raster preview.
        let png = if roots.is_some() {
            None
        } else {
            match (
                run.status["preview_leaf"].as_str(),
                run.status["preview_sha256"].as_str(),
            ) {
                (Some(leaf), Some(pin)) => {
                    let b = own_artifact(&run.root, leaf, pin, 16 * MIB)?;
                    if !b.starts_with(b"\x89PNG\r\n\x1a\n") {
                        return Err("Native preview is not PNG".into());
                    }
                    Some((b, pin.to_owned()))
                }
                _ => None,
            }
        };
        if run.staged.is_none()
            && run.applied_revision.is_none()
            && !run.cancel_requested
            && kernel.tomoai_scope_is_current(&run.scope)
        {
            let prepared = (|| -> Result<NativeAgentAppendV2, String> {
                let artifact = AppendArtifactPin::from_status(&run.status)?;
                let cached = append_cache::load(
                    append_source_cache,
                    id,
                    &artifact,
                    &run.root,
                    &run.scope,
                    kernel,
                )?;
                let stage = kernel.preview_tomoai_append_cached(
                    &run.scope,
                    review_token.clone(),
                    cached,
                    roots,
                )?;
                run.append_artifact = Some(artifact);
                Ok(stage)
            })();
            match prepared {
                Ok(stage) => {
                    run.staged = Some(stage);
                    run.apply_message = None
                }
                Err(e) => {
                    if !kernel.tomoai_scope_is_current(&run.scope) {
                        append_cache::retire(append_source_cache, id);
                    }
                    run.apply_message = Some(e);
                }
            }
        }
        let (viewport, viewport_message) = match run.staged.as_ref() {
            Some(stage) => match kernel.tomoai_append_viewport_preview(stage) {
                Ok(v) => (v, None),
                Err(e) => (Value::Null, Some(e)),
            },
            None => (
                Value::Null,
                Some("Native viewport preview unavailable; isolated result retained.".to_owned()),
            ),
        };
        if let Some(stage) = run.staged.as_ref() {
            if let Err(e) = kernel.tomoai_append_commit_view_ready(stage) {
                run.apply_message = Some(e);
            }
        }
        let (png_base64, png_sha) = match png {
            Some((b, pin)) => (json!(STANDARD.encode(b)), json!(pin)),
            None => (Value::Null, Value::Null),
        };
        Ok(
            json!({"pngBase64":png_base64,"sha256":png_sha,"mime":"image/png",
            "reviewId":review_token,"applyAvailable":false,
            "applyMessage":run.apply_message,"viewportPreview":viewport,"viewportMessage":viewport_message,"projectWriteAuthorized":false}),
        )
    }
    pub(crate) fn apply(
        &self,
        kernel: &NativeKernelSessionV2,
        req: ConfirmRequest,
    ) -> Result<Value, String> {
        let mut s = self
            .0
            .lock()
            .map_err(|_| "TOMOAI host unavailable".to_owned())?;
        let run_id = s
            .runs
            .iter()
            .find_map(|(key, run)| {
                (run.append_review
                    .as_ref()
                    .is_some_and(|(token, _)| token == &req.id)
                    || (run.selected_snapshot.is_some() && key == &req.id))
                    .then(|| key.clone())
            })
            .ok_or_else(|| "Unknown or expired native review".to_owned())?;
        let Inner {
            runs,
            append_source_cache,
            ..
        } = &mut *s;
        let run = runs.get_mut(&run_id).ok_or("Unknown TOMOAI run")?;
        run.refresh();
        if run.selected_snapshot.is_none() && !kernel.tomoai_scope_is_current(&run.scope) {
            run.retire_append_review(kernel, append_source_cache, &run_id)?;
            return Err("Current native document changed or preview already consumed.".into());
        }
        if run.status["progressive_floor_progress"]["schema"]
            == "tomoai.progressive-floor-progress/1"
            && run.status["progressive_floor_progress"]["completed"] != true
        {
            return Err("Complete floor workflow must be accepted before Apply.".into());
        }
        if run.cancel_requested
            || !run.review_available
            || run.applied_revision.is_some()
            || req.source.document_id != run.scope.source.document_id
            || req.source.revision != run.scope.source.revision
            || req.source.selection_ids != run.scope.source.selection_ids
            || (run.selected_snapshot.is_none()
                && !review_matches(&run.append_review, &req.id, &req.source))
            || (run.selected_snapshot.is_some()
                && (req.source.selection_version != run.scope.source.selection_version
                    || req.source.plane_version != run.scope.source.plane_version))
            || !kernel.tomoai_scope_is_current(&run.scope)
        {
            return Err("Current native document changed or preview already consumed.".into());
        }
        if run.selected_snapshot.is_none() {
            if let Err(e) = run.verify_append_artifact() {
                run.retire_append_review(kernel, append_source_cache, &run_id)?;
                return Err(e);
            }
            // The staged native lease owns its candidate independently. The
            // cold source is no longer needed even if the commit fails.
            append_cache::retire(append_source_cache, &run_id);
        }
        let stage = run
            .staged
            .as_ref()
            .ok_or_else(|| "Review the current native preview before Apply.".to_owned())?;
        let reply = kernel.commit_tomoai_append(stage)?;
        run.applied_revision = Some(reply.revision);
        run.append_review = None;
        run.append_artifact = None;
        run.review_available = false;
        run.stage_baseline = None;
        run.staged = None;
        Ok(
            json!({"id":req.id,"state":"completed","message":if run.selected_snapshot.is_some(){"Applied by native atomic selected edit."}else{"Applied by native atomic append."},"nativeRevision":reply.revision,"documentId":run.scope.source.document_id,"nativeReceipt":reply,"kernelReply":{"protocolVersion":2,"documentId":run.scope.source.document_id,"ok":true,"revision":reply.revision,"result":{"op":"execute","reply":reply}}}),
        )
    }
}
fn selected_preview(
    run: &mut Run,
    kernel: &NativeKernelSessionV2,
    id: &str,
) -> Result<Value, String> {
    let snapshot = run
        .selected_snapshot
        .as_ref()
        .ok_or("Selected snapshot absent")?;
    if run.cancel_requested
        || run.applied_revision.is_some()
        || !kernel.tomoai_scope_is_current(&run.scope)
    {
        return Err("Selected scope changed or preview consumed".into());
    }
    if run.staged.is_none() {
        let edit = selected::bind(&run.status, snapshot)?;
        match kernel.preview_tomoai_selected(&run.scope, id.to_owned(), edit) {
            Ok(v) => {
                run.staged = Some(v);
                run.apply_message = None
            }
            Err(e) => {
                run.apply_message = Some(e.clone());
                return Err(e);
            }
        }
    }
    let stage = run
        .staged
        .as_ref()
        .ok_or("Native selected preview unavailable")?;
    let viewport = kernel.tomoai_append_viewport_preview(stage)?;
    kernel.tomoai_append_commit_view_ready(stage)?;
    run.review_available = true;
    Ok(
        json!({"pngBase64":null,"sha256":null,"mime":"image/png","viewportPreview":viewport,"viewportMessage":null,
      "applyAvailable":true,"applyMessage":null,"projectWriteAuthorized":false}),
    )
}
fn drawing_review(status: &Value) -> Value {
    let source = &status["drawing_review"];
    if !source.is_object() {
        return Value::Null;
    }
    let mut out = serde_json::Map::new();
    for (from, to) in [
        ("page", "page"),
        ("line_count", "lineCount"),
        ("other_path_count", "otherPathCount"),
        ("raster_or_image_count", "rasterOrImageCount"),
        ("recognized_rows", "recognizedRows"),
        ("unsupported_rows", "unsupportedRows"),
        ("imported_line_count", "importedLineCount"),
        ("imported_curve_count", "importedCurveCount"),
        (
            "unselected_or_unsupported_count",
            "unselectedOrUnsupportedCount",
        ),
        (
            "unselected_native_curve_count",
            "unselectedNativeCurveCount",
        ),
        ("omitted_source_records", "omittedSourceRecords"),
        ("omitted_session_segments", "omittedSessionSegments"),
        ("source_insunits", "sourceInsunits"),
        ("scale_verified", "scaleVerified"),
        ("admitted_source_rows", "admittedSourceRows"),
        (
            "model_scale_assumption_required",
            "modelScaleAssumptionRequired",
        ),
    ] {
        if let Some(v) = source.get(from).filter(|v| v.is_number() || v.is_boolean()) {
            out.insert(to.into(), v.clone());
        }
    }
    if let Some(unit) = source.get("resolved_units").filter(|v| v.is_string()) {
        out.insert("resolvedUnits".into(), unit.clone());
    }
    Value::Object(out)
}
pub(super) fn unavailable() -> Value {
    json!({"configured":false,"models":[],"builder":null,"supervisor":null,"professionalAvailable":false,"dwgProfessionalAvailable":false,"dwgArchitectureAvailable":false,
    "isolatedDraftOnly":true,"currentDocumentApplySupported":false,"selectedEditSupported":false,"maxTimeSeconds":MAX_DESKTOP_TASK_SECONDS,"message":"Trusted embedded TOMOAI runtime has not been configured."})
}
impl Run {
    fn verify_append_artifact(&self) -> Result<(), String> {
        let current = AppendArtifactPin::from_status(&self.status)?;
        if self.append_artifact.as_ref() != Some(&current) {
            return Err("Isolated checkpoint changed; reopen the latest native preview.".into());
        }
        current.verify(&self.root)
    }
    fn retire_append_review(
        &mut self,
        kernel: &NativeKernelSessionV2,
        cache: &mut Option<CachedAppendSource>,
        id: &str,
    ) -> Result<(), String> {
        self.review_available = false;
        self.append_review = None;
        self.append_artifact = None;
        append_cache::retire(cache, id);
        if let Some(stage) = self.staged.take() {
            kernel.cancel_tomoai_append(&stage)?;
        }
        Ok(())
    }
    fn refresh(&mut self) {
        let case_started = self.status["desktop_dxf_case"] == true;
        self.status = self.worker.poll();
        if case_started {
            self.status["desktop_dxf_case"] = json!(true);
        }
        if !self.is_running() && self.terminal_elapsed.is_none() {
            self.terminal_elapsed = Some(self.started.elapsed().as_secs_f64())
        }
    }
    fn is_running(&self) -> bool {
        matches!(
            self.status["state"].as_str(),
            Some("running" | "cancellation_requested")
        )
    }
    fn view(&self, id: &str, kernel: &NativeKernelSessionV2) -> Value {
        let conflict =
            !kernel.tomoai_scope_is_current(&self.scope) && self.applied_revision.is_none();
        let verified = self.status["state"] == "isolated_native_draft_verified";
        let drawing_result = verified && self.status["geometry_kind"].is_string();
        let mut case = dxf_case::public_progress(&self.status, self.cancel_requested);
        let scan_concept = self.status["geometry_kind"] == "pdf_scan_visual_concept";
        let dwg_concept = self.status["geometry_kind"] == "dwg_architectural_concept";
        let selected_ready =
            self.selected_snapshot.is_some() && self.status["state"] == "selected_proposal_ready";
        let progressive_partial = self.status["progressive_floor_progress"]["schema"]
            == "tomoai.progressive-floor-progress/1"
            && self.status["progressive_floor_progress"]["completed"] != true;
        let has_preview = selected_ready
            || verified
                && !(case.is_some() && (self.cancel_requested || conflict))
                && !progressive_partial
                && (if drawing_result {
                    self.status["append_eligible"] == true
                } else {
                    self.status["preview_leaf"].is_string()
                        && self.status["preview_sha256"].is_string()
                });
        if let Some(progress) = &mut case {
            progress["nativeReviewEligible"] =
                json!(has_preview && !self.cancel_requested && !conflict && self.applied_revision.is_none());
        }
        let (state, message) = if self.applied_revision.is_some() {
            (
                "completed",
                if self.selected_snapshot.is_some() {
                    "Applied by native atomic selected edit."
                } else {
                    "Applied by native atomic append."
                },
            )
        } else if self.is_running() {
            (
                "running",
                if self.cancel_requested {
                    "Cancellation requested; waiting for terminal status."
                } else {
                    "Embedded TOMOAI is working."
                },
            )
        } else if self.cancel_requested {
            (
                "cancelled",
                if self.status["state"] == "unknown_no_replay" {
                    "Cancellation requested; carrier outcome unknown, no replay or current edit."
                } else {
                    "Run stopped; no current document edit."
                },
            )
        } else if conflict {
            (
                "conflict",
                "Current document changed; isolated result retained, Apply refused.",
            )
        } else if has_preview {
            (
                "preview",
                if selected_ready {
                    "Selected edit proposal ready; open actual native preview."
                } else if dwg_concept {
                    "Verified adjustable DWG architectural concept ready; not a surveyed or complete drawing reconstruction."
                } else if scan_concept {
                    "Verified adjustable scanned-PDF visual concept ready; not a measured drawing."
                } else if case.is_some() {
                    "Verified partial DXF case geometry is ready for native review; unresolved evidence is not reconstructed."
                } else if drawing_result {
                    "Verified isolated drawing reference ready; open native geometry preview."
                } else {
                    "Isolated native draft and verified preview ready."
                },
            )
        } else if verified && progressive_partial {
            ("completed", "Partial isolated floor draft retained; complete review not accepted, Apply unavailable.")
        } else if verified {
            (
                "completed",
                if selected_ready {
                    "Selected edit proposal ready; open actual native preview."
                } else if dwg_concept {
                    "Verified adjustable DWG architectural concept ready; not a surveyed or complete drawing reconstruction."
                } else if scan_concept {
                    "Verified adjustable scanned-PDF visual concept ready; not a measured drawing."
                } else if drawing_result {
                    "Verified drawing reference retained; native authored preview/Apply unavailable."
                } else {
                    "Isolated native draft ready; preview unavailable, no Apply."
                },
            )
        } else {
            (
                "failed",
                if self.status["cli_reported_state"] == "case_registration_selection_required" {
                    "Drawing registration needs an explicit owner scope selection. Review both source references; no native geometry is available to apply. This desktop cannot resume that registration yet."
                } else if self.status["cli_reported_state"] == "schedule_not_ready" && !verified {
                    "Drawing evidence is incomplete; no native geometry generated. The retained source review needs more evidence."
                } else if self.status["cli_reported_state"] == "needs_scan_vision" {
                    "This scanned PDF has no native vectors. Approve selected page image vision to create an adjustable visual concept; raw PDF stays local."
                } else if self.status["deadline_reached"] == true {
                    "Task wall-time budget reached; no automatic provider replay."
                } else {
                    "No verified native draft. Open the run details for the actual status."
                },
            )
        };
        let mut progress = self.status["progressive_floor_progress"].clone();
        if progress["schema"] == "tomoai.progressive-floor-progress/1" {
            if let Some(row) = progress.as_object_mut() {
                row.remove("preview_leaf");
            }
        } else {
            progress = Value::Null;
        }
        let design_notices = if case.is_some() {
            dxf_case::public_design_notices(&self.status["design_confirmation_notices"])
        } else {
            self.status["design_confirmation_notices"].clone()
        };
        json!({"id":id,"state":state,"message":message,"referenceProgress":self.dwg_source_pin.as_deref().and_then(|pin| reference_set::run_reference_progress(&self.root,pin)),"progressiveProgress":progress,"designConfirmationNotices":design_notices,"elapsedSeconds":self.terminal_elapsed.unwrap_or_else(||self.started.elapsed().as_secs_f64()),
            "dxfCaseProgress":case,"reportedTokens":self.status["reported_tokens"],"tokenUsageComplete":self.status["token_usage_complete"],"providerBoundaryAttempts":self.status["provider_boundary_attempts"],"actualRemoteModelCalls":self.status["actual_remote_model_calls"],"roleStages":self.status["role_stages"],"deadlineReached":self.status["deadline_reached"],"previewAvailable":has_preview,
            "sourceConflict":conflict,"applyAvailable":!progressive_partial&&self.review_available&&self.staged.is_some()&&!conflict&&!self.cancel_requested,
            "applyMessage":self.apply_message,"nativeRevision":self.applied_revision,"nativeStatus":self.status["state"],"planningOutcome":self.status["cli_reported_state"],"sourceContinuation":self.continuation,"newSegmentReportedTokens":self.status["new_segment_reported_tokens"],"geometryKind":self.status["geometry_kind"],"appendEligible":self.status["append_eligible"],"threeDimensionalModel":if dwg_concept||case.is_some(){json!(verified)}else{self.status["three_dimensional_model"].clone()},"providerMode":self.status["provider_mode"],"phase":self.status["phase"],"drawingReview":drawing_review(&self.status),"supervisorDecision":self.status["last_supervisor_review"]["decision"],"supervisorAccepted":self.status["supervisor_accepted"],
            "projectWriteAuthorized":false})
    }
}
