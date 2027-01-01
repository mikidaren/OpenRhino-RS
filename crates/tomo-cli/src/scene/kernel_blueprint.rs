//! Native Blueprint output selection, exact document publication, and source binding.
use super::*;
use tomo_blueprint::{BlueprintGraph, PinDirection, PinType, evaluator::brep_v2_bridge::ExactDocumentEvaluator};
use std::collections::{HashMap, HashSet};
use tomo_nurbs::brep::v2::session_document::{
    DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2,
    DocumentLayerV2, DocumentMaterialSourceV2, DocumentMaterialV2, DocumentObjectModeV2,
    DocumentObjectV2, DocumentOwnerV2,
};

const USAGE: &str = "usage: tomo3d kernel bake-blueprint <graph.json> --checkpoint-out <new-file> [--output <node-id>[:<pin-id>] ...] [--set <public-key-or-ID>=<JSON-scalar> ...] [--project-out <new.tomo3d|new.tomo3d.json>]";

fn uuid() -> DocumentIdV2 { DocumentIdV2(Uuid::new_v4().to_string()) }

// A standalone .orbp stores authored groups alongside nodes/wires. The
// desktop project reads them from projectMetadata, not the typed graph.
// Match its known comment-group fields and defaults, not arbitrary JSON.
fn project_comment_groups(raw: &Value) -> Option<Vec<Value>> {
    let groups = raw.get("commentGroups")?.as_array()?;
    Some(groups.iter().enumerate().filter_map(|(i, entry)| {
        let group = entry.as_object()?;
        let nonempty = |key: &str| group.get(key).and_then(Value::as_str)
            .filter(|value| !value.trim_matches(|c: char| {
                (c.is_whitespace() && c != '\u{0085}') || c == '\u{feff}'
            }).is_empty());
        let number = |key: &str| group.get(key)
            .filter(|value| value.as_f64().is_some_and(f64::is_finite))
            .cloned().unwrap_or_else(|| json!(0));
        let nodes = group.get("nodeIds").and_then(Value::as_array).into_iter().flatten()
            .filter_map(Value::as_str).collect::<Vec<_>>();
        Some(json!({
            "id": nonempty("id").map(str::to_owned).unwrap_or_else(|| format!("group_{}", i + 1)),
            "label": group.get("label").and_then(Value::as_str).unwrap_or(""),
            "nodeIds": nodes,
            "x": number("x"), "y": number("y"), "width": number("width"), "height": number("height"),
            "color": nonempty("color").unwrap_or("#888888"),
        }))
    }).collect())
}


// Field order matches the existing sorted JSON object. The native carrier
// stays borrowed; no second checkpoint string or whole archive is staged
// in memory. The caller still certifies the carrier before publication.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct BlueprintProjectArchive<'a> {
    app: &'static str,
    kernel_checkpoint: &'a str,
    kernel_revision: u64,
    project_metadata: Value,
    schema_version: &'static str,
}

fn publish_blueprint_project(
    target: &Path, checkpoint: &str, revision: u64, metadata: Value,
) -> CliResult<()> {
    let archive = BlueprintProjectArchive {
        app: "TOMO3D", kernel_checkpoint: checkpoint, kernel_revision: revision,
        project_metadata: metadata, schema_version: "tomo3d.project.kernel-session/2",
    };
    // The desktop reserves .tomo3d for its TSA1 resource container. Blueprint
    // Bake has no external asset/texture payload: its authored native document
    // and editor graph are carried, unchanged, by the /2 JSON project inside.
    // Explicit JSON outputs retain the legacy raw archive contract.
    let packaged = target.extension().and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("tomo3d"));
    publish_with(target, |file| {
        use std::io::{Seek, SeekFrom, Write};
        let mut buffered = io::BufWriter::with_capacity(256 * 1024, file);
        const EMPTY_ASSET_INDEX: &[u8] = br#"{"items":[],"instances":[]}"#;
        if packaged {
            buffered.write_all(b"TSA1")?;
            buffered.write_all(&(EMPTY_ASSET_INDEX.len() as u32).to_le_bytes())?;
            buffered.write_all(&0_u32.to_le_bytes())?;
            buffered.write_all(EMPTY_ASSET_INDEX)?;
        }
        let project_start = buffered.stream_position()?;
        serde_json::to_writer(&mut buffered, &archive).map_err(io::Error::other)?;
        buffered.flush()?;
        if packaged {
            let project_size = buffered.stream_position()? - project_start;
            let length = u32::try_from(project_size)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "TSA1 project exceeds its 32-bit byte length"))?;
            buffered.seek(SeekFrom::Start(8))?;
            buffered.write_all(&length.to_le_bytes())?;
            buffered.flush()?;
        }
        Ok(())
    })
}


// Clusters are authored editor metadata. Their canonical nodes and wires
// remain the exact evaluator input; only project archive round-trip needs them.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditorCluster {
    id: String,
    name: String,
    position: [f64; 2],
    node_ids: Vec<String>,
    ports: Vec<EditorClusterPort>,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditorClusterPort {
    id: String,
    name: String,
    direction: PinDirection,
    pin_type: PinType,
    node_id: String,
    pin_id: String,
}

fn validate_editor_clusters(value: &Value, graph: &BlueprintGraph) -> CliResult<()> {
    let clusters: Vec<EditorCluster> = serde_json::from_value(value.clone())
        .map_err(|e| format!("Invalid Blueprint clusters: {e}"))?;
    let nodes: HashSet<_> = graph.nodes.iter().map(|n| n.id.as_str()).collect();
    let mut ids = HashSet::new();
    let mut owners = HashMap::new();
    let mut boundary = HashMap::new();
    for cluster in &clusters {
        if cluster.id.trim().is_empty() || cluster.name.trim().is_empty()
            || nodes.contains(cluster.id.as_str()) || !ids.insert(cluster.id.as_str())
            || !cluster.position.iter().all(|x| x.is_finite()) || cluster.node_ids.is_empty() {
            return Err("Invalid Blueprint cluster record".into());
        }
        let members: HashSet<_> = cluster.node_ids.iter().map(String::as_str).collect();
        for node in &cluster.node_ids {
            if node.trim().is_empty() || !nodes.contains(node.as_str())
                || owners.insert(node.as_str(), cluster.id.as_str()).is_some() {
                return Err("Blueprint cluster has missing or overlapping members".into());
            }
        }
        let mut port_ids = HashSet::new();
        for port in &cluster.ports {
            let key = (port.direction, port.node_id.as_str(), port.pin_id.as_str());
            if port.id.trim().is_empty() || port.name.trim().is_empty()
                || port.pin_id.trim().is_empty() || !members.contains(port.node_id.as_str())
                || !port_ids.insert(port.id.as_str()) || boundary.insert(key, port.pin_type).is_some() {
                return Err("Invalid or duplicate Blueprint cluster port".into());
            }
        }
    }
    for w in &graph.wires {
        let a = owners.get(w.from_node.as_str());
        let b = owners.get(w.to_node.as_str());
        if a == b { continue; }
        if a.is_some() && !boundary.contains_key(&(PinDirection::Output, w.from_node.as_str(), w.from_pin.as_str()))
            || b.is_some() && !boundary.contains_key(&(PinDirection::Input, w.to_node.as_str(), w.to_pin.as_str())) {
            return Err("Blueprint cluster is missing a crossing-wire port".into());
        }
    }
    Ok(())
}

pub(super) fn run(args: &[String]) -> CliResult<Value> {
    let Some(input) = args.first().filter(|v| !v.starts_with("--")) else {
        return Err(USAGE.into());
    };
    let mut checkpoint = None;
    let mut selected = Vec::new();
    let mut assignments = Vec::new();
    let mut project = None;
    let mut opts = args[1..].chunks_exact(2);
    for pair in &mut opts {
        match pair[0].as_str() {
            "--checkpoint-out" if checkpoint.is_none() => checkpoint = Some(PathBuf::from(&pair[1])),
            "--project-out" if project.is_none() => project = Some(PathBuf::from(&pair[1])),
            "--output" if !selected.contains(&pair[1]) => selected.push(pair[1].clone()),
            "--set" => assignments.push(pair[1].clone()),
            _ => return Err(format!("invalid bake option {}; {USAGE}", pair[0])),
        }
    }
    if !opts.remainder().is_empty() { return Err(USAGE.into()); }
    let path = checkpoint.ok_or(USAGE.to_owned())?;
    let target = new_output(&path)?;
    let project_target = project.as_deref().map(new_output).transpose()?;
    if project_target.as_ref() == Some(&target) { return Err("project and checkpoint must have distinct files".into()); }
    let (raw_graph,graph)=crate::blueprint_parameters_cli::load_authored_graph(input)?;
    let editor_clusters = raw_graph.get("clusters");
    if let Some(clusters) = editor_clusters { validate_editor_clusters(clusters, &graph)?; }
    let (graph,applied_parameters)=if assignments.is_empty() && !tomo_blueprint::has_authored_parameter_formulas(&raw_graph) {
        (graph,vec![])
    } else {
        let applied=crate::blueprint_parameters_cli::apply_public_assignments(&graph,&raw_graph,&assignments)?;
        (applied.graph,applied.applied)
    };
    if selected.is_empty() {
        selected = graph.nodes.iter().filter(|n| matches!(n.kind.as_str(), "output.nurbs_brep" | "output.viewport"))
            .map(|n| n.id.clone()).collect();
    }
    if selected.is_empty() { return Err("Blueprint has no selected exact output nodes".into()); }
    let mut native = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1, unit_system: 4, metres_per_unit: 1.0,
        source_omissions: vec![], layers: vec![], materials: vec![], groups: vec![],
        definitions: vec![], objects: vec![], instances: vec![],
    };
    let mut model = Vec::new();
    let mut bindings = Vec::new();
    let evaluator = ExactDocumentEvaluator::new(&graph).map_err(|e| e.to_string())?;
    let mut direct_outputs=HashSet::new();
    for id in selected {
        let prefix = format!("blueprint:{}", Uuid::new_v4());
        let output = evaluator.evaluate_selection(&id, &prefix).map_err(|e| e.to_string())?;
        if output.node==output.source_node&&!direct_outputs.insert((output.source_node.clone(),output.source_port.clone())){
            return Err(format!("duplicate selected native output {}:{}",output.source_node,output.source_port));
        }
        let layer_name = if output.layer.trim().is_empty() { "Default".to_owned() } else { output.layer };
        let rgb = [output.color[0], output.color[1], output.color[2], 0];
        let layer = if let Some(layer) = native.layers.iter().find(|l| l.name.eq_ignore_ascii_case(&layer_name)) {
            layer.id.clone()
        } else {
            let layer = uuid();
            native.layers.push(DocumentLayerV2 { id: layer.clone(), name: layer_name, parent: None,
                material: None, color: rgb, plot_color: rgb, plot_weight_mm: 0., visible: true, locked: false, expanded: true });
            layer
        };
        // Native material schema uses conventional appearance (not a PBR texture set).
        let material = uuid();
        native.materials.push(DocumentMaterialV2 {
            id: material.clone(), name: if output.name.is_empty() { id.clone() } else { output.name.clone() },
            face_bindings: vec![], plugin_id: None, ambient: rgb, diffuse: rgb,
            emission: [0;4], specular: [128,128,128,0], reflection: rgb, transparent: rgb,
            ior: 1.5, reflectivity: output.metalness.unwrap_or(0.0),
            shine: (1.0-output.roughness.unwrap_or(0.5))*100.0,
            transparency: 1.0-output.opacity, shareable: true, disable_lighting: false,
            fresnel: true, reflection_glossiness: 1.0-output.roughness.unwrap_or(0.5),
            refraction_glossiness: 1.0, fresnel_ior: 1.5, render_material_id: None, use_texture_alpha: false,
        });
        let mut members = Vec::new();
        for (item, body) in output.bodies.into_iter().enumerate() {
            let object = uuid();
            let entity = EntityIdV2(body.id.0.clone());
            native.objects.push(DocumentObjectV2 {
                id: object.clone(), name: if output.name.is_empty() { id.clone() } else { output.name.clone() },
                owner: DocumentOwnerV2::Model, mode: DocumentObjectModeV2::Normal,
                layer: layer.clone(), material: Some(material.clone()), material_source: DocumentMaterialSourceV2::Object,
                geometry: DocumentGeometryV2::SessionEntity { id: entity.clone() },
            });
            members.push(json!({"item":item,"object_id":object,"entity_id":entity}));
            model.push(KernelEntityV2::Body { body });
        }
        bindings.push(json!({"output_node":id,"source_node":output.source_node,"source_port":output.source_port,
            "members":members,"source_roughness":output.roughness,"source_metalness":output.metalness}));
    }
    let body_count = model.len();
    let mut session = KernelSessionV2::new(format!("cli-blueprint-{}", Uuid::new_v4())).map_err(|e|e.to_string())?;
    session.import_document_atomic_at(0, native, model).map_err(|e|e.to_string())?;
    let text = CheckpointCarrier::Compact.export(&session)?;
    let reopened = KernelSessionV2::import_checkpoint_json("cli-blueprint-cold", &text).map_err(|e|e.to_string())?;
    if reopened.revision() != session.revision() || reopened.history_depths() != session.history_depths()
        || !reopened.entities().eq(session.entities()) || reopened.document_graph() != session.document_graph() {
        return Err("new Blueprint document did not preserve exact native geometry and history".into());
    }
    // The existing desktop /2 archive pairs the same opaque native checkpoint
    // with scene-free editable Blueprint metadata. Preserve authored graph
    // preview preferences in addition to the typed native graph fields.
    let project_metadata = if project_target.is_some() {
        let mut editable = serde_json::to_value(&graph).map_err(|e|e.to_string())?;
        if let (Some(original),Some(nodes)) = (raw_graph["nodes"].as_array(),editable["nodes"].as_array_mut()) {
            for (source,node) in original.iter().zip(nodes) {
                if let Some(preview)=source["preview"].as_bool() { node["preview"]=json!(preview); }
            }
        }
        if let Some(clusters) = editor_clusters { editable["clusters"] = clusters.clone(); }
        // Preserve authoring metadata losslessly even on ordinary legacy Bake.
        // Only an explicitly requested public override validates the surface.
        if let Some(surface)=raw_graph.get("parameterSurface") { editable["parameterSurface"]=surface.clone(); }
        let document = reopened.document_graph().ok_or("native Blueprint graph absent")?;
        let layers:Vec<Value> = document.layers.iter().map(|l|json!({"name":l.name,
            "color":[l.color[0],l.color[1],l.color[2]]})).collect();
        let first = &document.layers[0].name;
        let name = if graph.name.trim().is_empty() { "Untitled Blueprint" } else { &graph.name };
        if editable["name"].as_str().is_none_or(|v|v.trim().is_empty()) { editable["name"]=json!(name); }
        if editable["version"].as_str().is_none_or(|v|v.trim().is_empty()) { editable["version"]=json!("1.0"); }
        // Match the desktop captureMetadata canonical snapshot timestamp.
        let mut metadata = json!({"schemaVersion":2,"app":"TOMO3D","savedAt":"2000-01-01T00:00:00.000Z",
            "name":name,"meshes":[],"curves":[],"layers":layers,"activeLayer":first,"blueprint":editable});
        if let Some(groups) = project_comment_groups(&raw_graph) {
            metadata["commentGroups"] = Value::Array(groups);
        }
        Some(metadata)
    } else {None};
    let revision = session.revision();
    drop(reopened);
    drop(session);
    publish(&target, &text)?;
    if let (Some(path), Some(metadata)) = (project_target, project_metadata) {
        publish_blueprint_project(&path, &text, revision, metadata)?;
    }
    let mut receipt=json!({"ok":true,"command":"kernel bake-blueprint","source_graph":input,"checkpoint_out":path,
        "revision":revision,"body_count":body_count,"units":"m","project_out":project,"bindings":bindings});
    if !applied_parameters.is_empty() {receipt["applied_parameters"]=json!(applied_parameters);}
    Ok(receipt)
}
