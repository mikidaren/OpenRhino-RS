//! Read existing TOMOAI-owned phase capture receipts and exact checkpoints.
//! The PNG digest binds the phase but no pixel is used as geometry.
use super::*;
use tomo_kernel_wasm::session_v2::native_review_pin::{
    read_native_agent_progress_viewport, NATIVE_PROGRESS_CHECKPOINT_CAP,
};

#[derive(Clone, PartialEq, Eq)]
struct StagePin {
    sequence: u64,
    sha: String,
    leaf: String,
    revision: u64,
    pending_group: Option<String>,
}

fn stage_pin(progress: &Value) -> Option<StagePin> {
    if progress["schema"] != "tomoai.progressive-floor-progress/1"
        || progress["project_write_authorized"] != false
    {
        return None;
    }
    let sha = progress["preview_sha256"]
        .as_str()
        .filter(|s| pin_valid(s))?;
    let leaf = progress["preview_leaf"].as_str()?;
    let path = Path::new(leaf);
    if path.file_name()?.to_str()? != "preview.png"
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return None;
    }
    let level = progress["preview_level_id"].as_str()?;
    let revision = progress["preview_revision"].as_u64()?;
    let accepted = progress["accepted_floors"]
        .as_array()?
        .iter()
        .any(|row| row["level_id"] == level && row["native_revision"] == revision);
    let pending_group = if accepted {
        None
    } else {
        let current = &progress["current_level"];
        if current["level_id"] != level {
            return None;
        }
        Some(current["group"].as_str()?.into())
    };
    Some(StagePin {
        sequence: progress["sequence"].as_u64()?,
        sha: sha.into(),
        leaf: leaf.into(),
        revision,
        pending_group,
    })
}

const TABLES: [(&str, &str); 8] = [
    ("views", "entityId"),
    ("layers", "id"),
    ("materials", "id"),
    ("groups", "id"),
    ("definitions", "id"),
    ("objects", "id"),
    ("instances", "id"),
    ("definitionViews", "objectId"),
];
#[derive(Clone)]
struct StageRowTable {
    order: Vec<String>,
    pins: BTreeMap<String, [u8; 32]>,
}
#[derive(Clone)]
pub(super) struct StageReadBaseline {
    sequence: u64,
    tables: std::sync::Arc<BTreeMap<&'static str, StageRowTable>>,
}

/// Unlike a live #1173 read lease, this base belongs to one detached run and
/// sequence only. Publish native row upserts/removals; no unchanged definition
/// geometry travels over IPC after the initial read.
fn stage_read_delta(
    viewport: &mut Value,
    sequence: u64,
    base: Option<&StageReadBaseline>,
) -> Result<StageReadBaseline, String> {
    let mut tables = BTreeMap::new();
    let mut patch = serde_json::Map::new();
    for (name, id_key) in TABLES {
        let rows = if name == "views" {
            &mut viewport["read"]["result"][name]
        } else {
            &mut viewport["read"]["result"]["documentGraph"][name]
        };
        let all = rows
            .as_array_mut()
            .ok_or("Isolated native stage table unavailable")?;
        let old = base.and_then(|b| b.tables.get(name));
        let mut current = StageRowTable {
            order: Vec::with_capacity(all.len()),
            pins: BTreeMap::new(),
        };
        let mut upsert = Vec::new();
        let mut encoded = Vec::new();
        for row in all {
            let id = row[id_key]
                .as_str()
                .ok_or("Isolated native stage row ID unavailable")?;
            // Reuse a serialization buffer per table. Each projected row is
            // still pinned by its full SHA-256, including exact geometry IDs.
            encoded.clear();
            serde_json::to_writer(&mut encoded, &*row)
                .map_err(|_| "Could not encode stage row")?;
            let digest: [u8; 32] = Sha256::digest(&encoded).into();
            let changed = old.is_some_and(|p| p.pins.get(id) != Some(&digest));
            current.order.push(id.to_owned());
            if current.pins.insert(id.to_owned(), digest).is_some() {
                return Err("Duplicate native stage row".into());
            }
            if changed {
                // Delta rows replace the full table below. Move rather than
                // cloning display buffers, which can be large for new floors.
                upsert.push(std::mem::take(row));
            }
        }
        if let Some(old) = old {
            let removed = old
                .order
                .iter()
                .filter(|id| !current.pins.contains_key(*id))
                .collect::<Vec<_>>();
            let natural_order = old
                .order
                .iter()
                .filter(|id| current.pins.contains_key(*id))
                .chain(
                    current
                        .order
                        .iter()
                        .filter(|id| !old.pins.contains_key(*id)),
                );
            let reorder = natural_order.ne(current.order.iter());
            if !upsert.is_empty() || !removed.is_empty() || reorder {
                let mut table = json!({"upsert":upsert,"removed":removed});
                if reorder {
                    table["order"] = json!(current.order);
                }
                patch.insert(name.into(), table);
            }
            *rows = Value::Null;
        }
        tables.insert(name, current);
    }
    if let Some(base) = base {
        viewport["graphDelta"] = json!({"baseSequence":base.sequence,"tables":patch});
    }
    Ok(StageReadBaseline {
        sequence,
        tables: std::sync::Arc::new(tables),
    })
}

fn project_capture(root: &Path, stage: &StagePin) -> Result<(String, Value), String> {
    let scoped = |leaf: &Path| {
        let path =
            fs::canonicalize(root.join(leaf)).map_err(|_| "Isolated stage artifact unavailable")?;
        if !path.starts_with(root) {
            return Err("Isolated stage artifact escaped its owning directory");
        }
        Ok(path)
    };
    let dir = Path::new(&stage.leaf)
        .parent()
        .ok_or("Isolated stage capture path unavailable")?;
    let receipt_path = scoped(&dir.join("complete.json"))?;
    let receipt: Value = serde_json::from_slice(&bounded(&receipt_path, 64 * 1024)?)
        .map_err(|_| "Isolated stage capture receipt unavailable")?;
    if receipt["schema"] != "tomoai.native-preview/1"
        || receipt["project_write_authorized"] != false
        || receipt["actual_carrier_started"] != true
        || receipt["png_sha256"] != stage.sha
        || receipt["revision"] != stage.revision
    {
        return Err("Isolated stage capture changed; read the current stage.".into());
    }
    let start_pin = receipt["started_sha256"]
        .as_str()
        .filter(|s| pin_valid(s))
        .ok_or("Native stage capture start pin unavailable")?;
    let invocation_pin = receipt["invocation_argv_sha256"]
        .as_str()
        .filter(|s| pin_valid(s))
        .ok_or("Native stage capture invocation pin unavailable")?;
    let started: Value = serde_json::from_slice(&checked(
        &scoped(&dir.join("started.json"))?,
        start_pin,
        64 * 1024,
    )?)
    .map_err(|_| "Native stage capture start record unavailable")?;
    if started["schema"] != "tomoai.native-preview-started/1"
        || started["checkpoint_sha256"] != receipt["checkpoint_sha256"]
        || started["revision"] != receipt["revision"]
        || started["invocation_argv_sha256"] != invocation_pin
    {
        return Err("Native stage capture identity changed".into());
    }
    let checkpoint_pin = receipt["checkpoint_sha256"]
        .as_str()
        .filter(|s| pin_valid(s))
        .ok_or("Native stage checkpoint pin unavailable")?;
    let archive = checked(
        &scoped(&dir.join("checkpoint.json"))?,
        checkpoint_pin,
        NATIVE_PROGRESS_CHECKPOINT_CAP,
    )?;
    let archive = std::str::from_utf8(&archive)
        .map_err(|_| "Isolated stage checkpoint is not native JSON")?;
    let viewport = read_native_agent_progress_viewport(
        archive,
        stage.revision,
        stage.pending_group.as_deref(),
    )?;
    Ok((checkpoint_pin.into(), viewport))
}

/// The paired-DXF case publishes cumulative native receipts without PNG
/// captures. Only completed worker stages may be read, and a stage read is
/// never an Apply lease.
fn completed_case_stage<'a>(status: &'a Value, stage: &str) -> Option<&'a Value> {
    if status["desktop_dxf_case"] != true
        || status["project_write_authorized"] != false
        || matches!(status["state"].as_str(), Some("unknown_no_replay" | "cancelled" | "cancellation_requested"))
    {
        return None;
    }
    let active = &status["dxf_case_progress"];
    let rows = active["completed_stage_receipts"].as_array()
        .or_else(|| active["case_summary"]["stages"].as_array())
        .or_else(|| status["case_summary"]["stages"].as_array())?;
    let mut matches = rows.iter().filter(|row| row["stage"] == stage);
    let first = matches.next()?;
    (first["state"] == "completed" && matches.next().is_none()).then_some(first)
}

fn case_stage_name(stage: &str) -> bool {
    !stage.is_empty() && stage.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CaseViewportPin {
    marker_sha: String,
    receipt_sha: String,
    checkpoint_sha: String,
    checkpoint: PathBuf,
    revision: u64,
}

fn case_owned_file(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let full = if path.is_absolute() { path.to_owned() } else { root.join(path) };
    let full = fs::canonicalize(full).map_err(|_| "DXF case stage artifact unavailable")?;
    if !full.starts_with(root) {
        return Err("DXF case stage artifact escaped its owning directory".into());
    }
    Ok(full)
}

/// Reconstruct the trust chain exactly from the atomically published marker
/// and cumulative native receipt. The latter is not interchangeable with a
/// non-geometric source-preparation stage or an isolated component fragment.
fn case_artifact_pin(root: &Path, stage: &str, published: &Value) -> Result<CaseViewportPin, String> {
    if !case_stage_name(stage) || published["stage"] != stage || published["state"] != "completed" {
        return Err("Choose a completed native DXF case stage.".into());
    }
    let root = fs::canonicalize(root).map_err(|_| "DXF case directory unavailable")?;
    let pipeline = case_owned_file(&root, Path::new("pipeline"))?;
    let stage_dir = case_owned_file(&root, &pipeline.join(stage))?;
    let marker = case_owned_file(&root, &pipeline.join(format!("{stage}.json")))?;
    if pipeline != root.join("pipeline")
        || stage_dir != pipeline.join(stage)
        || marker != pipeline.join(format!("{stage}.json"))
    {
        return Err("DXF case stage path changed.".into());
    }
    let marker_bytes = bounded(&marker, 64 * 1024)?;
    let row: Value = serde_json::from_slice(&marker_bytes)
        .map_err(|_| "DXF case stage marker unavailable")?;
    if row["stage"] != stage || row["state"] != "completed" {
        return Err("DXF case stage is not committed.".into());
    }
    // Terminal summaries additionally pin the receipt path/hash. Running
    // status contains only stage and completion state.
    for field in ["receipt_path", "receipt_sha256"] {
        if !published[field].is_null() && published[field] != row[field] {
            return Err("DXF case stage marker changed.".into());
        }
    }
    let receipt_sha = row["receipt_sha256"].as_str().filter(|s| pin_valid(s))
        .ok_or("DXF case stage receipt pin unavailable")?;
    let receipt = case_owned_file(&root, Path::new(row["receipt_path"].as_str()
        .ok_or("DXF case stage receipt unavailable")?))?;
    if !receipt.starts_with(&stage_dir) {
        return Err("DXF case stage receipt belongs to another stage.".into());
    }
    let receipt: Value = serde_json::from_slice(&checked(&receipt, receipt_sha, NATIVE_PROGRESS_CHECKPOINT_CAP)?)
        .map_err(|_| "DXF case stage receipt unavailable")?;
    if receipt["schema"] != "tomoai.dxf-progressive-component-draft/1"
        || receipt["native_graph_verified"] != true
        || receipt["provider_calls"] != 0
        || receipt["project_write_authorized"] == true
    {
        return Err("This completed stage has no verified cumulative native draft.".into());
    }
    let checkpoint_sha = receipt["native_checkpoint_sha256"].as_str().filter(|s| pin_valid(s))
        .ok_or("DXF case stage checkpoint pin unavailable")?;
    let checkpoint = case_owned_file(&root, Path::new(receipt["native_checkpoint_path"].as_str()
        .ok_or("DXF case stage checkpoint unavailable")?))?;
    let revision = receipt["native_revision"].as_u64()
        .ok_or("DXF case stage revision unavailable")?;
    Ok(CaseViewportPin {
        marker_sha: digest(&marker_bytes), receipt_sha: receipt_sha.into(),
        checkpoint_sha: checkpoint_sha.into(), checkpoint, revision,
    })
}

fn verify_case_checkpoint(pin: &CaseViewportPin) -> Result<(), String> {
    let file = File::open(&pin.checkpoint).map_err(|_| "DXF case checkpoint unavailable")?;
    let size = file.metadata().map_err(|_| "DXF case checkpoint unavailable")?.len();
    if size == 0 || size > NATIVE_PROGRESS_CHECKPOINT_CAP as u64 {
        return Err("DXF case checkpoint size changed.".into());
    }
    let mut hash = Sha256::new();
    let mut file = file.take(size + 1);
    let mut buffer = [0u8; 64 * 1024];
    let mut read = 0u64;
    loop {
        let count = file.read(&mut buffer).map_err(|_| "DXF case checkpoint read failed")?;
        if count == 0 { break; }
        hash.update(&buffer[..count]);
        read += count as u64;
    }
    let actual = hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>();
    if read != size || actual != pin.checkpoint_sha {
        return Err("DXF case checkpoint changed.".into());
    }
    Ok(())
}

fn project_case_stage(pin: &CaseViewportPin) -> Result<Value, String> {
    let archive = checked(&pin.checkpoint, &pin.checkpoint_sha, NATIVE_PROGRESS_CHECKPOINT_CAP)?;
    let archive = std::str::from_utf8(&archive).map_err(|_| "DXF case checkpoint is not native JSON")?;
    // There is no floor-group claim in paired-DXF cumulative receipts.
    read_native_agent_progress_viewport(archive, pin.revision, None)
}

impl TomoAiDesktopHost {
    pub(crate) fn read_dxf_case_stage_viewport(
        &self,
        kernel: &NativeKernelSessionV2,
        id: &str,
        stage_id: &str,
    ) -> Result<Vec<u8>, String> {
        let (root, scope, published) = {
            let mut inner = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let run = inner.runs.get_mut(id).ok_or("Unknown TOMOAI run")?;
            run.refresh();
            if run.cancel_requested || run.applied_revision.is_some()
                || !kernel.tomoai_scope_is_current(&run.scope) {
                return Err("DXF case stage source changed or is no longer under review.".into());
            }
            let row = completed_case_stage(&run.status, stage_id)
                .ok_or("Choose a completed native DXF case stage.")?.clone();
            (run.root.clone(), run.scope.clone(), row)
        };
        // All filesystem work, cold opening, tessellation, JSON encoding and
        // the second pin verification stay outside the host mutex.
        let pin = case_artifact_pin(&root, stage_id, &published)?;
        let viewport = project_case_stage(&pin)?;
        let packet = serde_json::to_vec(&json!({
            "schema":"tomoai.dxf-case-native-viewport/1","runId":id,"stageId":stage_id,
            "receiptSha256":pin.receipt_sha,"checkpointSha256":pin.checkpoint_sha,"revision":pin.revision,
            "source":{"documentId":scope.source.document_id,"revision":scope.source.revision},
            "viewport":viewport,"projectWriteAuthorized":false
        })).map_err(|_| "DXF case stage viewport encoding unavailable")?;
        verify_case_checkpoint(&pin)?;
        if case_artifact_pin(&root, stage_id, &published)? != pin {
            return Err("DXF case stage changed while preparing its viewport.".into());
        }
        let mut inner = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        let run = inner.runs.get_mut(id).ok_or("DXF case stage retired")?;
        run.refresh();
        let current = completed_case_stage(&run.status, stage_id)
            .ok_or("DXF case stage retired")?;
        if run.cancel_requested || run.applied_revision.is_some()
            || !kernel.tomoai_scope_is_current(&scope)
            || current["receipt_sha256"].as_str().is_some_and(|s| s != pin.receipt_sha.as_str())
        {
            return Err("DXF case stage changed while preparing its viewport.".into());
        }
        Ok(packet)
    }

    pub(crate) fn progress_viewport(
        &self,
        kernel: &NativeKernelSessionV2,
        id: &str,
        sequence: u64,
        sha: &str,
        base_sequence: Option<u64>,
    ) -> Result<Vec<u8>, String> {
        // The owning mutex is held only for status/identity, not cold opening,
        // tessellation, JSON encoding, or interaction with the viewport.
        let (root, scope, stage, base) = {
            let mut inner = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let run = inner.runs.get_mut(id).ok_or("Unknown TOMOAI run")?;
            run.refresh();
            let stage = stage_pin(&run.status["progressive_floor_progress"])
                .filter(|p| p.sequence == sequence && p.sha == sha)
                .ok_or("Native stage changed; read the current stage.")?;
            if run.cancel_requested
                || run.applied_revision.is_some()
                || !kernel.tomoai_scope_is_current(&run.scope)
            {
                return Err("Native stage source changed or is no longer under review.".into());
            }
            let base = run
                .stage_baseline
                .as_ref()
                .filter(|b| Some(b.sequence) == base_sequence && b.sequence < stage.sequence)
                .cloned();
            (run.root.clone(), run.scope.clone(), stage, base)
        };
        let (checkpoint_sha, mut viewport) = project_capture(&root, &stage)?;
        let baseline = stage_read_delta(&mut viewport, sequence, base.as_ref())?;
        // Encode before the final identity check, so a large packet cannot
        // keep the owning mutex busy or publish a baseline before encoding.
        let packet = serde_json::to_vec(
            &json!({"schema":"tomoai.staged-native-viewport/1","runId":id,"sequence":sequence,
            "previewSha256":sha,"checkpointSha256":checkpoint_sha,
            "source":{"documentId":scope.source.document_id,"revision":scope.source.revision},
            "revision":stage.revision,"viewport":viewport,"projectWriteAuthorized":false}),
        )
        .map_err(|_| "Native stage viewport encoding unavailable")?;
        {
            let mut inner = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let run = inner.runs.get_mut(id).ok_or("Native stage retired")?;
            run.refresh();
            if run.cancel_requested
                || run.applied_revision.is_some()
                || stage_pin(&run.status["progressive_floor_progress"]).as_ref() != Some(&stage)
                || !kernel.tomoai_scope_is_current(&scope)
            {
                return Err("Native stage changed while preparing its viewport.".into());
            }
            run.stage_baseline = Some(baseline);
        }
        Ok(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        command::KernelEntityV2, primitives::create_box, session::KernelSessionV2, BodyId,
        RigidPlacement,
    };

    fn progress() -> Value {
        json!({"schema":"tomoai.progressive-floor-progress/1","sequence":5,"preview_leaf":"professional/floor/preview.png",
            "preview_sha256":"a".repeat(64),"preview_level_id":"level-02","preview_revision":6,"project_write_authorized":false,
            "current_level":{"level_id":"level-02","group":"Floor 02"},"accepted_floors":[{"level_id":"level-01","native_revision":5}]})
    }

    #[test]
    fn detached_read_delta_sends_only_new_modified_or_removed_native_rows() {
        let mut base = json!({"read":{"result":{"views":[{"entityId":"body","display":{"positions":[[1,2,3]]}}],
          "documentGraph":{"layers":[],"materials":[],"groups":[],"definitions":[],"objects":[],"definitionViews":[],
          "instances":(0..1_024).map(|i|json!({"id":format!("root-{i}"),"x":i})).collect::<Vec<_>>()}}}});
        let mut edited = base.clone();
        let old_bytes = serde_json::to_vec(&base).unwrap().len();
        let baseline = stage_read_delta(&mut base, 3, None).unwrap();
        let rows = edited["read"]["result"]["documentGraph"]["instances"]
            .as_array_mut()
            .unwrap();
        rows[0]["x"] = json!(2.5);
        rows.push(json!({"id":"new-root","x":1024}));
        rows.remove(2);
        stage_read_delta(&mut edited, 4, Some(&baseline)).unwrap();
        assert!(edited["read"]["result"]["views"].is_null());
        assert!(edited["graphDelta"]["tables"].get("views").is_none());
        assert_eq!(edited["graphDelta"]["baseSequence"], 3);
        assert_eq!(
            edited["graphDelta"]["tables"]["instances"],
            json!({"upsert":[{"id":"root-0","x":2.5},{"id":"new-root","x":1024}],"removed":["root-2"]})
        );
        assert!(serde_json::to_vec(&edited).unwrap().len() < old_bytes / 10);
    }

    #[test]
    fn real_large_stage_delta_retains_all_shared_instances_and_exact_definition_views() {
        use tomo_nurbs::brep::v2::session_document::*;
        const COUNT: usize = 16_384;
        let uid = |n: usize| DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"));
        let layer = uid(1);
        let mut graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: vec![],
            layers: vec![DocumentLayerV2 {
                id: layer.clone(), name: "Structure".into(), parent: None, material: None,
                color: [0; 4], plot_color: [0; 4], plot_weight_mm: 0.,
                visible: true, locked: false, expanded: true,
            }],
            materials: vec![], groups: vec![], definitions: vec![], objects: vec![], instances: vec![],
        };
        for (i, (name, dims)) in [("Column", [0.4, 0.4, 3.2]), ("Beam", [6., 0.3, 0.6]),
            ("Window", [1.5, 0.15, 1.2]), ("Door", [1., 0.15, 2.1])].into_iter().enumerate() {
            let def = uid(10 + i);
            let object = uid(20 + i);
            let body = create_box(BodyId(format!("prototype-{i}")),
                RigidPlacement::try_from(Plane::xy()).unwrap(), dims[0], dims[1], dims[2]).unwrap();
            graph.objects.push(DocumentObjectV2 {
                id: object.clone(), name: name.into(), owner: DocumentOwnerV2::Definition { id: def.clone() },
                mode: DocumentObjectModeV2::DefinitionMember, layer: layer.clone(), material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity { entity: KernelEntityV2::Body { body }.into() },
            });
            graph.definitions.push(DocumentDefinitionV2 {
                id: def, name: name.into(), description: String::new(), url: String::new(), url_tag: String::new(),
                units: 4, metres_per_unit: 1., custom_unit_name: String::new(), members: vec![object],
            });
        }
        for i in 0..COUNT {
            let transform = [[1., 0., 0., (i / 20) as f64 * 6.], [0., 1., 0., (i / 5 % 4) as f64 * 6.],
                [0., 0., 1., (i % 5) as f64 * 3.2], [0., 0., 0., 1.]];
            graph.instances.push(DocumentInstanceV2 {
                id: uid(100 + i), name: format!("Component {i}"), owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal, definition: uid(10 + i % 4), layer: layer.clone(),
                material: None, material_source: DocumentMaterialSourceV2::Layer,
                native_transform: transform, metre_transform: transform,
            });
        }
        for floor in 0..5 {
            graph.groups.push(DocumentGroupV2 { id: uid(20_000 + floor), name: format!("Floor {floor}"),
                members: (floor..COUNT).step_by(5).map(|i| uid(100 + i)).collect() });
        }
        let project = |graph: DocumentGraphV2| {
            let mut source = KernelSessionV2::new("review-building").unwrap();
            source.import_document_atomic_at(0, graph, vec![]).unwrap();
            let archive = source.export_checkpoint_json().unwrap();
            let viewport = read_native_agent_progress_viewport(&archive, source.revision(), Some("Floor 4")).unwrap();
            assert_eq!(source.export_checkpoint_json().unwrap(), archive);
            viewport
        };
        let mut first = project(graph.clone());
        let initial = &first["read"]["result"]["documentGraph"];
        assert_eq!(initial["instances"], json!(graph.instances));
        assert_eq!(initial["groups"], json!(graph.groups));
        assert_eq!(initial["definitionViews"].as_array().unwrap().len(), 4);
        assert!(initial["definitionViews"].as_array().unwrap().iter().all(|r| r["view"]["display"]["status"] == "ready"));
        assert_eq!(first["read"]["result"]["views"], json!([]));
        let full_bytes = serde_json::to_vec(&first).unwrap().len();
        let baseline = stage_read_delta(&mut first, 10, None).unwrap();
        assert_eq!(first["read"]["result"]["documentGraph"]["instances"].as_array().unwrap().len(), COUNT);

        // A real second native checkpoint: move a root, remove another and
        // insert a new one; preserve all shared definitions and stable IDs.
        graph.instances[0].native_transform[0][3] += 0.6;
        graph.instances[0].metre_transform[0][3] += 0.6;
        let retired = graph.instances.remove(4);
        let mut replacement = retired.clone();
        replacement.id = uid(30_000);
        replacement.name = "Replacement".into();
        graph.instances.push(replacement.clone());
        let group = &mut graph.groups[4];
        group.members.retain(|member| member != &retired.id);
        group.members.push(replacement.id.clone());
        let mut next = project(graph.clone());
        let expected_instances = next["read"]["result"]["documentGraph"]["instances"].clone();
        stage_read_delta(&mut next, 11, Some(&baseline)).unwrap();
        let tables = &next["graphDelta"]["tables"];
        assert_eq!(next["graphDelta"]["baseSequence"], 10);
        assert!(tables.get("definitionViews").is_none());
        assert!(tables.get("definitions").is_none());
        assert!(tables.get("objects").is_none());
        assert_eq!(tables["instances"]["removed"], json!([retired.id]));
        assert_eq!(tables["instances"]["upsert"], json!([graph.instances[0], replacement]));
        assert_eq!(tables["groups"]["upsert"], json!([graph.groups[4]]));
        // Independently reconstruct native row ordering exactly as the
        // existing desktop protocol does, including every surviving instance.
        let prior = first["read"]["result"]["documentGraph"]["instances"].as_array().unwrap();
        let mut rebuilt = prior.iter().filter(|r| r["id"] != json!(retired.id)).cloned().collect::<Vec<_>>();
        rebuilt[0] = tables["instances"]["upsert"][0].clone();
        rebuilt.push(tables["instances"]["upsert"][1].clone());
        assert_eq!(json!(rebuilt), expected_instances);
        let delta_bytes = serde_json::to_vec(&next).unwrap().len();
        assert!(delta_bytes < full_bytes / 20, "{delta_bytes} / {full_bytes}");
        println!("actual native staged {COUNT} roots / 4 exact definition views: full={full_bytes}B delta={delta_bytes}B");
    }

    #[test]
    fn registered_floor_is_pending_until_the_exact_rendered_revision_is_accepted() {
        let mut progress = progress();
        assert_eq!(
            stage_pin(&progress).unwrap().pending_group.as_deref(),
            Some("Floor 02")
        );
        progress["accepted_floors"][0] = json!({"level_id":"level-02","native_revision":6});
        progress["current_level"] = json!({"level_id":"level-03","group":"Floor 03"});
        assert_eq!(stage_pin(&progress).unwrap().pending_group, None);
        progress["sequence"] = json!(6);
        assert_eq!(stage_pin(&progress).unwrap().sequence, 6);
    }

    #[test]
    fn registered_preview_leaf_does_not_escape_its_run() {
        let mut progress = progress();
        progress["preview_leaf"] = json!("../outside/preview.png");
        assert!(stage_pin(&progress).is_none());
    }

    #[test]
    fn completed_dxf_case_stage_projects_real_native_checkpoint_and_checks_pins() {
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
        }
        let temp = Temp(std::env::temp_dir().join(id("dxf-stage-test")));
        let stage = "columns-append";
        let dir = temp.0.join("pipeline").join(stage);
        fs::create_dir_all(&dir).unwrap();
        let root = fs::canonicalize(&temp.0).unwrap();
        let dir = root.join("pipeline").join(stage);
        let layer = "01000000-0000-4000-8000-000000000001";
        let object = "01000000-0000-4000-8000-000000000002";
        let graph = serde_json::from_value(json!({
            "schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1,
            "layers":[{"id":layer,"name":"Columns","parent":null,"material":null,"color":[128,0,0,0],
                "plot_color":[128,0,0,0],"plot_weight_mm":0.0,"visible":true,"locked":false,"expanded":true}],
            "source_omissions":[],"materials":[],"groups":[],"definitions":[],"instances":[],
            "objects":[{"id":object,"name":"Column","owner":{"kind":"model"},"mode":"normal","layer":layer,
                "material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"column"}}]
        })).unwrap();
        let mut source = KernelSessionV2::new("dxf-stage").unwrap();
        let body = create_box(BodyId("column".into()), RigidPlacement::try_from(Plane::xy()).unwrap(), 0.4, 0.4, 3.2).unwrap();
        source.import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body }]).unwrap();
        let archive = source.export_checkpoint_json().unwrap();
        let checkpoint = dir.join("native.json");
        fs::write(&checkpoint, &archive).unwrap();
        let checkpoint_sha = digest(archive.as_bytes());
        let receipt_path = dir.join("progressive-component-draft.json");
        let mut receipt = json!({"schema":"tomoai.dxf-progressive-component-draft/1","native_graph_verified":true,
            "provider_calls":0,"native_checkpoint_path":checkpoint,"native_checkpoint_sha256":checkpoint_sha,
            "native_revision":source.revision()});
        let marker_path = root.join("pipeline").join(format!("{stage}.json"));
        let write_stage = |receipt: &Value| {
            let raw = serde_json::to_vec(receipt).unwrap();
            fs::write(&receipt_path, &raw).unwrap();
            let row = json!({"stage":stage,"state":"completed","receipt_path":receipt_path,"receipt_sha256":digest(&raw)});
            fs::write(&marker_path, serde_json::to_vec(&row).unwrap()).unwrap();
            row
        };
        let row = write_stage(&receipt);
        let mut status = json!({"desktop_dxf_case":true,"project_write_authorized":false,"state":"running",
            "dxf_case_progress":{"completed_stage_receipts":[{"stage":stage,"state":"completed"}]}});
        let published = completed_case_stage(&status, stage).unwrap();
        let pin = case_artifact_pin(&root, stage, published).unwrap();
        let projected = project_case_stage(&pin).unwrap();
        assert_eq!(projected["read"]["revision"], source.revision());
        assert_eq!(projected["read"]["result"]["views"][0]["entityId"], "column");
        assert_eq!(projected["read"]["result"]["views"][0]["display"]["status"], "ready");
        assert!(projected["pendingGroupId"].is_null());
        verify_case_checkpoint(&pin).unwrap();
        assert_eq!(source.export_checkpoint_json().unwrap(), archive);

        // A completed terminal summary also binds the same marker, whereas
        // not-listed, failed and unknown stages authorize no read.
        status = json!({"desktop_dxf_case":true,"project_write_authorized":false,"state":"isolated_native_draft_verified",
            "case_summary":{"stages":[row]}});
        assert_eq!(case_artifact_pin(&root, stage, completed_case_stage(&status, stage).unwrap()).unwrap(), pin);
        assert!(completed_case_stage(&status, "uncommitted").is_none());
        status["case_summary"]["stages"][0]["state"] = json!("failed");
        assert!(completed_case_stage(&status, stage).is_none());
        let bare = json!({"stage":stage,"state":"completed"});
        assert!(case_artifact_pin(&root, "../columns-append", &bare).is_err());

        fs::write(&checkpoint, b"changed").unwrap();
        assert!(project_case_stage(&pin).is_err());
        assert!(verify_case_checkpoint(&pin).is_err());
        fs::write(&checkpoint, &archive).unwrap();
        receipt["native_revision"] = json!(source.revision() + 1);
        let wrong = write_stage(&receipt);
        assert!(case_artifact_pin(&root, stage, &row).is_err());
        assert!(project_case_stage(&case_artifact_pin(&root, stage, &wrong).unwrap()).is_err());
        receipt["native_revision"] = json!(source.revision());
        receipt["native_graph_verified"] = json!(false);
        let unverified = write_stage(&receipt);
        assert!(case_artifact_pin(&root, stage, &unverified).is_err());
        assert_eq!(source.export_checkpoint_json().unwrap(), archive);
    }

    #[test]
    fn projected_capture_reads_closed_native_body_without_authoring_or_reading_png_pixels() {
        struct TestRun(PathBuf);
        impl Drop for TestRun {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let temp = TestRun(std::env::temp_dir().join(id("tomoai-stage-viewport-test")));
        let dir = temp.0.join("professional/floor");
        fs::create_dir_all(&dir).unwrap();
        let root = fs::canonicalize(&temp.0).unwrap();
        let layer = "01000000-0000-4000-8000-000000000001";
        let object = "01000000-0000-4000-8000-000000000002";
        let group = "01000000-0000-4000-8000-000000000003";
        let graph = serde_json::from_value(json!({"schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1,
            "source_omissions":[],"materials":[],"definitions":[],"instances":[],
            "groups":[{"id":group,"name":"Floor 02","members":[object]}],
            "layers":[{"id":layer,"name":"Walls","parent":null,"material":null,"color":[128,0,0,0],"plot_color":[128,0,0,0],"plot_weight_mm":0.0,"visible":true,"locked":false,"expanded":true}],
            "objects":[{"id":object,"name":"Wall","owner":{"kind":"model"},"mode":"normal","layer":layer,"material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"wall"}}]})).unwrap();
        let mut source = KernelSessionV2::new("fixture-floor").unwrap();
        let body = create_box(
            BodyId("wall".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            3.,
            0.25,
            2.75,
        )
        .unwrap();
        source
            .import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body }])
            .unwrap();
        let archive = source.export_checkpoint_json().unwrap();
        let checkpoint_pin = digest(archive.as_bytes());
        let mut progress = progress();
        progress["preview_revision"] = json!(source.revision());
        let stage = stage_pin(&progress).unwrap();
        let invocation = digest(b"local synthetic capture invocation");
        let started = json!({"schema":"tomoai.native-preview-started/1","checkpoint_sha256":checkpoint_pin,
            "revision":stage.revision,"invocation_argv_sha256":invocation});
        let started = serde_json::to_vec(&started).unwrap();
        let complete = json!({"schema":"tomoai.native-preview/1","project_write_authorized":false,"actual_carrier_started":true,
            "started_sha256":digest(&started),"checkpoint_sha256":checkpoint_pin,"revision":stage.revision,
            "png_sha256":stage.sha,"invocation_argv_sha256":invocation});
        fs::write(dir.join("started.json"), &started).unwrap();
        fs::write(dir.join("complete.json"), complete.to_string()).unwrap();
        fs::write(dir.join("checkpoint.json"), &archive).unwrap();

        let (pin, viewport) = project_capture(&root, &stage).unwrap();
        let read = &viewport["read"];
        assert_eq!(pin, checkpoint_pin);
        assert_eq!(viewport["pendingGroupId"], group);
        assert_eq!(read["result"]["views"][0]["entityId"], "wall");
        assert_eq!(read["result"]["views"][0]["display"]["status"], "ready");
        assert_eq!(read["result"]["undoDepth"], 1);
        assert_eq!(source.export_checkpoint_json().unwrap(), archive);

        let mut mismatch = complete;
        mismatch["invocation_argv_sha256"] = json!("b".repeat(64));
        fs::write(dir.join("complete.json"), mismatch.to_string()).unwrap();
        assert_eq!(
            project_capture(&root, &stage).unwrap_err(),
            "Native stage capture identity changed"
        );
    }
}
