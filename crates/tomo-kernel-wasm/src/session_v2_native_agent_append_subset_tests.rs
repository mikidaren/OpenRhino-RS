use super::*;
use crate::session_v2::run_session_command_v2;
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    primitives::create_box,
    session_document::{
        DocumentDefinitionV2, DocumentGraphSchemaV2, DocumentGroupV2, DocumentInstanceV2,
        DocumentLayerV2, DocumentMaterialSourceV2, DocumentMaterialV2, DocumentObjectModeV2,
        DocumentObjectV2,
    },
    BodyId, RigidPlacement,
};

fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
}
fn body(name: &str) -> (KernelEntityV2, String) {
    let body = create_box(
        BodyId(name.into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.2,
        2.5,
        3.7,
    )
    .unwrap();
    let face = body.faces[0].id.0.clone();
    (KernelEntityV2::Body { body }, face)
}
fn layer(n: usize, parent: Option<usize>, material: Option<usize>) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: format!("Layer {n}"),
        parent: parent.map(id),
        material: material.map(id),
        color: [30, 70, 90, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn material(n: usize, face_bindings: Vec<(DocumentIdV2, String)>) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings,
        id: id(n),
        name: format!("Material {n}"),
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [90, 140, 220, 0],
        emission: [0; 4],
        specular: [200, 200, 200, 0],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
        reflectivity: 0.2,
        shine: 0.3,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: true,
        reflection_glossiness: 0.4,
        refraction_glossiness: 0.,
        fresnel_ior: 1.5,
        render_material_id: None,
        use_texture_alpha: false,
    }
}
fn object(n: usize, layer_no: usize, entity: &KernelEntityV2, def: Option<usize>) -> DocumentObjectV2 {
    let (owner, mode, geometry) = if let Some(def) = def {
        (
            DocumentOwnerV2::Definition { id: id(def) },
            DocumentObjectModeV2::DefinitionMember,
            DocumentGeometryV2::DefinitionEntity { entity: entity.clone().into() },
        )
    } else {
        (
            DocumentOwnerV2::Model,
            DocumentObjectModeV2::Normal,
            DocumentGeometryV2::SessionEntity { id: entity.id() },
        )
    };
    DocumentObjectV2 {
        id: id(n),
        name: format!("Object {n}"),
        owner,
        mode,
        layer: id(layer_no),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry,
    }
}
fn instance(n: usize, layer_no: usize, definition: usize, owner: Option<usize>) -> DocumentInstanceV2 {
    let transform = [[1., 0., 0., n as f64], [0., 1., 0., 2.], [0., 0., 1., 3.], [0., 0., 0., 1.]];
    DocumentInstanceV2 {
        id: id(n),
        name: format!("Occurrence {n}"),
        owner: owner.map_or(DocumentOwnerV2::Model, |i| DocumentOwnerV2::Definition { id: id(i) }),
        mode: owner.map_or(DocumentObjectModeV2::Normal, |_| DocumentObjectModeV2::DefinitionMember),
        definition: id(definition),
        layer: id(layer_no),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: transform,
        metre_transform: transform,
    }
}
fn definition(n: usize, members: &[usize]) -> DocumentDefinitionV2 {
    DocumentDefinitionV2 {
        id: id(n),
        name: format!("Block {n}"),
        description: "An exact generic building component".into(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: members.iter().copied().map(id).collect(),
    }
}
fn group(n: usize, members: &[usize]) -> DocumentGroupV2 {
    DocumentGroupV2 {
        id: id(n),
        name: format!("Review group {n}"),
        members: members.iter().copied().map(id).collect(),
    }
}
fn source() -> KernelSessionV2 {
    let (keep, keep_face) = body("wanted-root");
    let (omit, omit_face) = body("excluded-root");
    let (member, member_face) = body("nested-member");
    let (orphan, _) = body("unselected-member");
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1, None, Some(30)), layer(2, Some(1), None), layer(3, None, Some(31))],
        materials: vec![
            material(30, vec![(id(10), keep_face), (id(11), omit_face), (id(12), member_face)]),
            material(31, vec![]),
        ],
        groups: vec![group(40, &[10, 11, 20, 21]), group(41, &[40, 22]), group(42, &[11, 22])],
        definitions: vec![definition(50, &[23]), definition(51, &[12]), definition(52, &[13])],
        objects: vec![
            object(10, 2, &keep, None),
            object(11, 3, &omit, None),
            object(12, 2, &member, Some(51)),
            object(13, 3, &orphan, Some(52)),
        ],
        instances: vec![instance(20, 2, 50, None), instance(21, 2, 50, None), instance(22, 3, 52, None), instance(23, 2, 51, Some(50))],
    };
    let mut s = KernelSessionV2::new("selective-source").unwrap();
    s.execute_at(0, KernelCommandV2::ImportExchangeDocument { graph, entities: vec![keep, omit] }).unwrap();
    s
}
fn destination() -> KernelSessionV2 {
    let (old, face) = body("retained-target");
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1, None, Some(30))],
        materials: vec![material(30, vec![(id(100), face)])],
        groups: vec![],
        definitions: vec![],
        objects: vec![object(100, 1, &old, None)],
        instances: vec![],
    };
    let mut s = KernelSessionV2::new("selective-destination").unwrap();
    s.import_document_atomic_at(0, graph, vec![old]).unwrap();
    s
}
fn call(reg: &mut KernelDocumentRegistryV2, req: Value) -> Value {
    let result: Value = serde_json::from_str(&run_session_command_v2(reg, &req.to_string())).unwrap();
    assert_eq!(result["ok"], true, "{result}");
    result
}
fn checkpoint(reg: &mut KernelDocumentRegistryV2, rev: u64) -> String {
    call(reg, json!({"protocolVersion":2,"op":"checkpoint","documentId":"review","expectedRevision":rev}))
        ["result"]["archive"].as_str().unwrap().to_owned()
}
fn history(reg: &mut KernelDocumentRegistryV2, rev: u64, command: &str) {
    call(reg, json!({"protocolVersion":2,"op":"execute","documentId":"review","expectedRevision":rev,"command":{"type":command}}));
}
fn roots(objects: &[usize], instances: &[usize]) -> NativeAppendRootSelectionV2 {
    NativeAppendRootSelectionV2 {
        root_object_ids: objects.iter().copied().map(id).collect(),
        root_instance_ids: instances.iter().copied().map(id).collect(),
    }
}

#[test]
fn selective_append_native_subset_preserves_exact_graph_and_one_undo_after_cold_open() {
    let source = source();
    let archive = source.export_checkpoint_json().unwrap();
    let prior = destination();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"stage_open","documentId":"review","archive":prior.export_checkpoint_json().unwrap()}));
    let before = checkpoint(&mut reg, 1);
    let pin = reg.pin_native_document_revision("review", 1).unwrap();
    let stage = reg.preview_native_agent_append_subset(&pin, "review-mixed".into(), &archive, &roots(&[10], &[20])).unwrap();
    let visual = reg.read_native_agent_append(&stage).unwrap();
    assert_eq!(visual["addedRootObjectIds"], json!([id(10)]));
    assert_eq!(visual["addedRootInstanceIds"], json!([id(20)]));
    assert_eq!(visual["read"]["result"]["views"][0]["entityId"], "wanted-root");
    assert_eq!(visual["read"]["result"]["views"].as_array().unwrap().len(), 1);
    assert_eq!(visual["read"]["result"]["documentGraph"]["definitionViews"][0]["objectId"], json!(id(12)));
    assert_eq!(visual["read"]["result"]["documentGraph"]["definitionViews"].as_array().unwrap().len(), 1);
    reg.native_agent_append_commit_view_ready(&stage).unwrap();
    assert_eq!(checkpoint(&mut reg, 1), before);

    let reply = reg.confirm_native_agent_append(&stage).unwrap();
    assert_eq!(reply.revision, 2);
    assert!(reg.confirm_native_agent_append(&stage).is_err());
    let cold = KernelSessionV2::import_checkpoint_json("cold-subset", &checkpoint(&mut reg, 2)).unwrap();
    let g = cold.document_graph().unwrap();
    let source_g = source.document_graph().unwrap();
    assert_eq!(g.objects, [prior.document_graph().unwrap().objects[0].clone(), source_g.objects[0].clone(), source_g.objects[2].clone()]);
    assert_eq!(g.instances, [source_g.instances[0].clone(), source_g.instances[3].clone()]);
    assert_eq!(g.definitions, source_g.definitions[..2]);
    assert_eq!(g.layers, source_g.layers[..2]);
    assert_eq!(g.groups, [group(40, &[10, 20]), group(41, &[40])]);
    assert_eq!(g.materials.len(), 1);
    assert_eq!(g.materials[0].face_bindings, [
        prior.document_graph().unwrap().materials[0].face_bindings[0].clone(),
        source_g.materials[0].face_bindings[0].clone(),
        source_g.materials[0].face_bindings[2].clone(),
    ]);
    for name in ["wanted-root", "retained-target", "excluded-root"] {
        let i = EntityIdV2(name.into());
        let expected = if name == "wanted-root" { source.entity(&i) } else { prior.entity(&i) };
        assert_eq!(cold.entity(&i), expected);
    }
    assert_eq!(cold.history_depths(), (2, 0));

    history(&mut reg, 2, "undo");
    let undone = KernelSessionV2::import_checkpoint_json("undone-subset", &checkpoint(&mut reg, 3)).unwrap();
    assert_eq!(undone.document_graph(), prior.document_graph());
    assert_eq!(undone.entities().collect::<Vec<_>>(), prior.entities().collect::<Vec<_>>());
    assert_eq!(undone.history_depths(), (1, 1));
    history(&mut reg, 3, "redo");
    let redone = KernelSessionV2::import_checkpoint_json("redone-subset", &checkpoint(&mut reg, 4)).unwrap();
    assert_eq!(redone.document_graph(), cold.document_graph());
    assert_eq!(redone.entities().collect::<Vec<_>>(), cold.entities().collect::<Vec<_>>());
    assert_eq!(redone.history_depths(), (2, 0));
    assert_eq!(source.export_checkpoint_json().unwrap(), archive);
}

#[test]
fn selective_append_only_occurrences_keeps_shared_nested_definitions_on_blank_document() {
    let archive = source().export_checkpoint_json().unwrap();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"open","documentId":"review"}));
    let pin = reg.pin_native_document_revision("review", 0).unwrap();
    let stage = reg.preview_native_agent_append_subset(&pin, "review-blocks".into(), &archive, &roots(&[], &[21, 20])).unwrap();
    let visual = reg.read_native_agent_append(&stage).unwrap();
    assert_eq!(visual["addedRootObjectIds"], json!([]));
    assert_eq!(visual["addedRootInstanceIds"], json!([id(20), id(21)]));
    assert_eq!(visual["read"]["result"]["views"], json!([]));
    reg.native_agent_append_commit_view_ready(&stage).unwrap();
    reg.confirm_native_agent_append(&stage).unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("cold-blocks", &checkpoint(&mut reg, 1)).unwrap();
    let graph = cold.document_graph().unwrap();
    assert_eq!(cold.entities().count(), 0);
    assert_eq!(graph.definitions.iter().map(|d| d.id.clone()).collect::<Vec<_>>(), vec![id(50), id(51)]);
    assert_eq!(graph.instances.iter().map(|i| i.id.clone()).collect::<Vec<_>>(), vec![id(20), id(21), id(23)]);
    assert_eq!(graph.groups, vec![group(40, &[20, 21]), group(41, &[40])]);
    assert_eq!(graph.objects.len(), 1);
    history(&mut reg, 1, "undo");
    let undone = KernelSessionV2::import_checkpoint_json("undone-blocks", &checkpoint(&mut reg, 2)).unwrap();
    assert!(undone.document_graph().is_none());
    history(&mut reg, 2, "redo");
    let redone = KernelSessionV2::import_checkpoint_json("redone-blocks", &checkpoint(&mut reg, 3)).unwrap();
    assert_eq!(redone.document_graph(), cold.document_graph());
}

#[test]
fn selective_append_cancel_then_object_only_is_a_new_detached_lease() {
    let archive = source().export_checkpoint_json().unwrap();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"open","documentId":"review"}));
    let pin = reg.pin_native_document_revision("review", 0).unwrap();
    let before = checkpoint(&mut reg, 0);
    let block = reg.preview_native_agent_append_subset(&pin, "review-first".into(), &archive, &roots(&[], &[20])).unwrap();
    reg.cancel_native_agent_append(&block).unwrap();
    assert_eq!(checkpoint(&mut reg, 0), before);
    let obj = reg.preview_native_agent_append_subset(&pin, "review-second".into(), &archive, &roots(&[10], &[])).unwrap();
    assert!(reg.read_native_agent_append(&block).is_err());
    assert!(reg.confirm_native_agent_append(&block).is_err());
    let visual = reg.read_native_agent_append(&obj).unwrap();
    assert_eq!(visual["addedRootObjectIds"], json!([id(10)]));
    assert_eq!(visual["addedRootInstanceIds"], json!([]));
    assert_eq!(visual["read"]["result"]["documentGraph"]["definitions"], json!([]));
    reg.confirm_native_agent_append(&obj).unwrap();
    let c = KernelSessionV2::import_checkpoint_json("cold-object", &checkpoint(&mut reg, 1)).unwrap();
    assert_eq!(c.entities().count(), 1);
    assert!(c.document_graph().unwrap().definitions.is_empty());
    assert!(c.document_graph().unwrap().instances.is_empty());
}

#[test]
fn selective_append_rejects_forged_nonroots_without_mutating_or_occupying_preview() {
    let archive = source().export_checkpoint_json().unwrap();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"open","documentId":"review"}));
    let pin = reg.pin_native_document_revision("review", 0).unwrap();
    let before = checkpoint(&mut reg, 0);
    for bad in [roots(&[], &[]), roots(&[999], &[]), roots(&[12], &[]), roots(&[], &[23]), roots(&[], &[20, 20]), roots(&[20], &[])] {
        assert!(reg.preview_native_agent_append_subset(&pin, "bad-selection".into(), &archive, &bad).is_err());
        assert_eq!(checkpoint(&mut reg, 0), before);
    }
    let stage = reg.preview_native_agent_append_subset(&pin, "good-selection".into(), &archive, &roots(&[10], &[20])).unwrap();
    assert!(reg.read_native_agent_append(&stage).is_ok());
}

#[test]
fn selective_append_reuses_only_an_identical_installed_definition_closure() {
    let src = source();
    let source_graph = src.document_graph().unwrap();
    let archive = src.export_checkpoint_json().unwrap();
    // The destination already owns an immutable copy of these exact prototype
    // rows with a different model instance, as after a prior building phase.
    let mut graph = source_graph.clone();
    graph.objects.retain(|o| o.id == id(12));
    graph.instances.retain(|i| i.id == id(21) || i.id == id(23));
    graph.definitions.retain(|d| d.id != id(52));
    graph.layers.retain(|l| l.id != id(3));
    graph.materials.retain(|m| m.id == id(30));
    graph.materials[0].face_bindings.retain(|(object, _)| object == &id(12));
    graph.groups.clear();
    let mut live = KernelSessionV2::new("installed-blocks").unwrap();
    live.import_document_atomic_at(0, graph.clone(), vec![]).unwrap();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"stage_open","documentId":"review","archive":live.export_checkpoint_json().unwrap()}));
    let pin = reg.pin_native_document_revision("review", 1).unwrap();
    let preview = reg.preview_native_agent_append_subset(&pin, "reuse-instances".into(), &archive, &roots(&[], &[20])).unwrap();
    assert_eq!(reg.read_native_agent_append(&preview).unwrap()["addedRootInstanceIds"], json!([id(20)]));
    reg.native_agent_append_commit_view_ready(&preview).unwrap();
    assert_eq!(reg.confirm_native_agent_append(&preview).unwrap().revision, 2);
    let result = KernelSessionV2::import_checkpoint_json("cold-reused", &checkpoint(&mut reg, 2)).unwrap();
    let committed = result.document_graph().unwrap();
    assert_eq!(committed.objects, graph.objects);
    assert_eq!(committed.definitions, graph.definitions);
    assert_eq!(committed.materials, graph.materials);
    assert_eq!(&committed.instances[..2], graph.instances.as_slice());
    assert_eq!(committed.instances[2], source_graph.instances[0]);
    history(&mut reg, 2, "undo");
    let undone = KernelSessionV2::import_checkpoint_json("cold-undo-reused", &checkpoint(&mut reg, 3)).unwrap();
    assert_eq!(undone.document_graph(), Some(&graph));
}

#[test]
fn selective_append_scale_uses_reviewed_native_root_set_without_partial_writes() {
    let archive = std::env::var("TOMO_SELECTIVE_ARCHIVE")
        .ok()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .unwrap_or_else(|| source().export_checkpoint_json().unwrap());
    let source = KernelSessionV2::import_checkpoint_json("selective-scale-source", &archive).unwrap();
    let source_graph = source.document_graph().unwrap().clone();
    drop(source);
    let selected = NativeAppendRootSelectionV2 {
        root_object_ids: source_graph.objects.iter().filter(|r|r.owner==DocumentOwnerV2::Model)
            .step_by(2).take(3).map(|r|r.id.clone()).collect(),
        root_instance_ids: source_graph.instances.iter().filter(|r|r.owner==DocumentOwnerV2::Model)
            .step_by(2).map(|r|r.id.clone()).collect(),
    };
    assert!(!selected.root_object_ids.is_empty() && !selected.root_instance_ids.is_empty());
    let target = destination();
    let mut reg=KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"stage_open","documentId":"review","archive":target.export_checkpoint_json().unwrap()}));
    let before=checkpoint(&mut reg,1);
    let pin=reg.pin_native_document_revision("review",1).unwrap();
    let started=std::time::Instant::now();
    let cached=reg.cold_native_agent_append_source(&pin,&archive).unwrap();
    let cold_ms=started.elapsed().as_secs_f64()*1000.;
    let mut first=selected.clone();
    first.root_instance_ids.pop();
    let started=std::time::Instant::now();
    let first_stage=reg.preview_native_agent_append_cached(&pin,"real-scale-first-review".into(),&cached,Some(&first)).unwrap();
    let first_preview_ms=started.elapsed().as_secs_f64()*1000.;
    assert_eq!(reg.read_native_agent_append(&first_stage).unwrap()["addedRootInstanceIds"],json!(first.root_instance_ids));
    reg.cancel_native_agent_append(&first_stage).unwrap();
    assert_eq!(checkpoint(&mut reg,1),before);
    let started=std::time::Instant::now();
    let stage=reg.preview_native_agent_append_cached(&pin,"real-scale-review".into(),&cached,Some(&selected)).unwrap();
    let restage_ms=started.elapsed().as_secs_f64()*1000.;
    assert!(reg.confirm_native_agent_append(&first_stage).is_err());
    assert!(reg.read_native_agent_append(&first_stage).is_err());
    drop(first_stage);
    drop(cached);
    let preview_ms=cold_ms+first_preview_ms;
    let visual=reg.read_native_agent_append(&stage).unwrap();
    assert_eq!(visual["addedRootObjectIds"],json!(selected.root_object_ids));
    assert_eq!(visual["addedRootInstanceIds"],json!(selected.root_instance_ids));
    reg.native_agent_append_commit_view_ready(&stage).unwrap();
    assert_eq!(checkpoint(&mut reg,1),before);
    let started=std::time::Instant::now();
    let receipt=reg.confirm_native_agent_append(&stage).unwrap();
    let commit_ms=started.elapsed().as_secs_f64()*1000.;
    assert_eq!(receipt.revision,2);
    let after=checkpoint(&mut reg,2);
    let committed=KernelSessionV2::import_checkpoint_json("reviewed-scale-cold",&after).unwrap();
    let graph=committed.document_graph().unwrap();
    let original=target.document_graph().unwrap();
    let selected_objects:BTreeSet<_>=selected.root_object_ids.iter().collect();
    let selected_instances:BTreeSet<_>=selected.root_instance_ids.iter().collect();
    assert!(original.objects.iter().all(|r|graph.objects.contains(r)));
    assert_eq!(graph.objects.iter().filter(|r|r.owner==DocumentOwnerV2::Model).count(),
        original.objects.len()+selected_objects.len());
    assert_eq!(graph.instances.iter().filter(|r|r.owner==DocumentOwnerV2::Model).count(),
        selected_instances.len());
    for row in source_graph.objects.iter().filter(|r|r.owner==DocumentOwnerV2::Model) {
        assert_eq!(graph.objects.iter().any(|r|r.id==row.id),selected_objects.contains(&row.id));
    }
    for row in source_graph.instances.iter().filter(|r|r.owner==DocumentOwnerV2::Model) {
        assert_eq!(graph.instances.iter().any(|r|r==row),selected_instances.contains(&row.id));
    }
    for def in &graph.definitions {
        assert!(source_graph.definitions.contains(def));
    }
    assert_eq!(committed.history_depths(),(2,0));
    history(&mut reg,2,"undo");
    let undone=KernelSessionV2::import_checkpoint_json("scale-undone",&checkpoint(&mut reg,3)).unwrap();
    assert_eq!(undone.document_graph(),target.document_graph());
    assert!(undone.entities().eq(target.entities()));
    history(&mut reg,3,"redo");
    let redone=KernelSessionV2::import_checkpoint_json("scale-redone",&checkpoint(&mut reg,4)).unwrap();
    assert_eq!(redone.document_graph(),committed.document_graph());
    assert!(redone.entities().eq(committed.entities()));
    println!("SELECTIVE_SCALE {}",json!({"sourceBytes":archive.len(),"selectedObjects":selected.root_object_ids.len(),"selectedInstances":selected.root_instance_ids.len(),"nativeDefinitions":graph.definitions.len(),"previewMs":preview_ms,"coldSourceMs":cold_ms,"firstPreviewMs":first_preview_ms,"restageMs":restage_ms,"commitMs":commit_ms,"checkpointBytes":after.len(),"undoRedoExact":true}));
}


#[test]
fn selective_append_cached_source_requires_same_native_incarnation_and_revision() {
    let archive = source().export_checkpoint_json().unwrap();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"open","documentId":"review"}));
    call(&mut reg, json!({"protocolVersion":2,"op":"open","documentId":"other"}));
    let pin = reg.pin_native_document_revision("review", 0).unwrap();
    let other = reg.pin_native_document_revision("other", 0).unwrap();
    let before=checkpoint(&mut reg,0);
    assert!(reg.cold_native_agent_append_source(&pin,"not a checkpoint").is_err());
    let cached=reg.cold_native_agent_append_source(&pin,&archive).unwrap();
    let block=reg.preview_native_agent_append_cached(&pin,"cached-first".into(),&cached,Some(&roots(&[],&[20]))).unwrap();
    assert_eq!(reg.read_native_agent_append(&block).unwrap()["addedRootInstanceIds"],json!([id(20)]));
    assert!(reg.preview_native_agent_append_cached(&pin,"other-active".into(),&cached,Some(&roots(&[10],&[]))).is_err());
    reg.cancel_native_agent_append(&block).unwrap();
    assert!(reg.preview_native_agent_append_cached(&other,"wrong-document".into(),&cached,Some(&roots(&[10],&[]))).is_err());
    assert_eq!(checkpoint(&mut reg,0),before);
    let object=reg.preview_native_agent_append_cached(&pin,"cached-second".into(),&cached,Some(&roots(&[10],&[]))).unwrap();
    assert!(reg.confirm_native_agent_append(&block).is_err());
    assert_eq!(reg.read_native_agent_append(&object).unwrap()["addedRootObjectIds"],json!([id(10)]));
    assert_eq!(reg.confirm_native_agent_append(&object).unwrap().revision,1);
    let after=checkpoint(&mut reg,1);
    let next=reg.pin_native_document_revision("review",1).unwrap();
    assert!(reg.preview_native_agent_append_cached(&next,"wrong-revision".into(),&cached,None).is_err());
    assert!(reg.preview_native_agent_append_cached(&pin,"old-scope".into(),&cached,None).is_err());
    assert_eq!(checkpoint(&mut reg,1),after);
}

// Construct a native mixed building model in one exchange transaction: every
// repeated station references the same two exact definition members (not copies
// of their geometry). Loose boxes and curves carry independent native IDs.
fn large_mixed_building(total_roots: usize, loose_roots: usize) -> KernelSessionV2 {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::Curve3D;
    let line = |name: String, origin: Vec3| KernelEntityV2::Curve {
        id: EntityIdV2(name),
        curve: Curve3D::Line { start: origin, end: Vec3::new(origin.x + 3., origin.y + 0.6, origin.z) },
    };
    let member_body = body("shared-building-body").0;
    let member_curve = line("shared-building-curve".into(), Vec3::new(0., 0., 3.));
    let mut objects = vec![object(60, 2, &member_body, Some(50)), object(61, 2, &member_curve, Some(50))];
    let mut entities = Vec::with_capacity(loose_roots);
    for n in 0..loose_roots {
        let origin = Vec3::new((n % 100) as f64 * 4., (n / 100) as f64 * 5., 0.);
        let name = format!("loose-{n:05}");
        let entity = if n % 2 == 0 {
            let placement = RigidPlacement::try_from(Plane::from_origin_normal(origin, Vec3::new(0., 0., 1.))).unwrap();
            KernelEntityV2::Body { body: create_box(BodyId(name), placement, 1.2, 2.5, 3.7).unwrap() }
        } else {
            line(name, origin)
        };
        objects.push(object(1_000 + n, 2, &entity, None));
        entities.push(entity);
    }
    let instances = (0..total_roots - loose_roots)
        .map(|n| instance(10_000 + n, 2, 50, None))
        .collect();
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1, unit_system: 4, metres_per_unit: 1.,
        source_omissions: vec![], layers: vec![layer(2, None, None)], materials: vec![],
        groups: vec![group(40, &[1_000, 1_001, 10_000])],
        definitions: vec![definition(50, &[60, 61])], objects, instances,
    };
    let mut source = KernelSessionV2::new("building-source").unwrap();
    source.import_document_atomic_at(0, graph, entities).unwrap();
    source
}

fn large_native_append_roundtrip(total_roots: usize, loose_roots: usize) {
    use crate::session_v2::native_project::exact_store::{NativeExactProjectId, NativeExactProjectRoot};
    const META: &str = r#"{"app":"TOMO3D","schemaVersion":2,"name":"Building review","savedAt":"today","activeLayer":"a","layers":[],"meshes":[],"curves":[],"blueprint":{"nodes":[],"wires":[]}}"#;
    struct TempRoot(std::path::PathBuf);
    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let source = large_mixed_building(total_roots, loose_roots);
    let source_graph = source.document_graph().unwrap();
    let archive = source.export_checkpoint_json().unwrap();
    let prior = destination();
    let mut reg = KernelDocumentRegistryV2::default();
    call(&mut reg, json!({"protocolVersion":2,"op":"stage_open","documentId":"review",
        "archive":prior.export_checkpoint_json().unwrap()}));
    let before = checkpoint(&mut reg, 1);
    let pin = reg.pin_native_document_revision("review", 1).unwrap();
    let stage = reg.preview_native_agent_append(&pin, "building-review".into(), &archive).unwrap();
    let visual = reg.read_native_agent_append(&stage).unwrap();
    let root_ids: Vec<_> = source_graph.objects.iter()
        .filter(|o| o.owner == DocumentOwnerV2::Model).map(|o| o.id.clone()).collect();
    let instance_ids: Vec<_> = source_graph.instances.iter().map(|i| i.id.clone()).collect();
    assert_eq!(root_ids.len() + instance_ids.len(), total_roots);
    assert_eq!(visual["addedRootObjectIds"], json!(root_ids));
    assert_eq!(visual["addedRootInstanceIds"], json!(instance_ids));
    let projected = &visual["read"]["result"];
    assert_eq!(projected["views"].as_array().unwrap().len(), loose_roots);
    let ids: BTreeSet<_> = projected["views"].as_array().unwrap().iter()
        .map(|v| {
            assert_eq!(v["display"]["status"], "ready");
            v["entityId"].as_str().unwrap()
        }).collect();
    let exact_ids: BTreeSet<_> = source.entities().map(|(id, _)| id.0.as_str()).collect();
    assert_eq!(ids, exact_ids);
    let graph = &projected["documentGraph"];
    assert_eq!(graph["status"], "ready");
    assert_eq!(graph["instances"], json!(source_graph.instances));
    assert_eq!(graph["definitions"], json!(source_graph.definitions));
    assert_eq!(graph["objects"].as_array().unwrap().len(), loose_roots + 2);
    let shared_views = graph["definitionViews"].as_array().unwrap();
    assert_eq!(shared_views.len(), 2, "shared geometry is projected only once per member");
    for (v, entity) in shared_views.iter().zip(["shared-building-body", "shared-building-curve"]) {
        assert_eq!(v["view"]["entityId"], entity);
        assert_eq!(v["view"]["display"]["status"], "ready");
    }
    drop(visual);
    reg.native_agent_append_commit_view_ready(&stage).unwrap();
    assert_eq!(checkpoint(&mut reg, 1), before, "preview must not mutate the formal document");
    assert_eq!(reg.confirm_native_agent_append(&stage).unwrap().revision, 2);
    assert!(reg.confirm_native_agent_append(&stage).is_err(), "the old review cannot apply again");
    let committed_archive = checkpoint(&mut reg, 2);
    drop(stage);
    // Exercise actual ordinary native .tomo Save and fresh process-style
    // registry reopen, not just the in-memory checkpoint parser.
    let project_id = NativeExactProjectId::generate();
    let temp = TempRoot(std::env::temp_dir().join(format!("tomo-building-review-{}", project_id.as_str())));
    assert!(!temp.0.exists());
    let store = NativeExactProjectRoot::from_trusted_app_data_dir(&temp.0).unwrap();
    let save_start = std::time::Instant::now();
    let (file, binding) = store.create_live(&reg, &project_id, "review", 2, META).unwrap();
    let save_time = save_start.elapsed();
    assert_eq!(checkpoint(&mut reg, 2), committed_archive);
    drop((file, binding, reg, store));
    let reopen_start = std::time::Instant::now();
    let store = NativeExactProjectRoot::from_trusted_app_data_dir(&temp.0).unwrap();
    let mut cold_reg = KernelDocumentRegistryV2::default();
    let (_file, _binding) = store.reopen(&mut cold_reg, &project_id, "building-cold").unwrap();
    let reopen_time = reopen_start.elapsed();
    let cold = cold_reg.open.get("building-cold").unwrap();
    assert_eq!(cold.checkpoint().unwrap(), committed_archive);
    let cold = cold.session();
    assert_eq!(cold.revision(), 2);
    let committed_graph = cold.document_graph().unwrap().clone();
    assert_eq!(committed_graph.instances, source_graph.instances);
    assert_eq!(committed_graph.definitions, source_graph.definitions);
    assert_eq!(committed_graph.groups, source_graph.groups);
    assert_eq!(committed_graph.objects.iter().filter(|o| o.id != id(100)).cloned().collect::<Vec<_>>(), source_graph.objects);
    assert_eq!(cold.entities().count(), loose_roots + 1);
    for (key, value) in source.entities() {
        assert_eq!(cold.entity(key), Some(value));
    }
    assert_eq!(cold.entity(&EntityIdV2("retained-target".into())), prior.entity(&EntityIdV2("retained-target".into())));
    assert_eq!(cold.history_depths(), (2, 0));

    call(&mut cold_reg, json!({"protocolVersion":2,"op":"execute","documentId":"building-cold",
        "expectedRevision":2,"command":{"type":"undo"}}));
    let cold = cold_reg.open.get("building-cold").unwrap().session();
    assert_eq!(cold.document_graph(), prior.document_graph());
    assert_eq!(cold.entities().collect::<Vec<_>>(), prior.entities().collect::<Vec<_>>());
    assert_eq!(cold.history_depths(), (1, 1));
    call(&mut cold_reg, json!({"protocolVersion":2,"op":"execute","documentId":"building-cold",
        "expectedRevision":3,"command":{"type":"redo"}}));
    let cold = cold_reg.open.get("building-cold").unwrap().session();
    assert_eq!(cold.document_graph(), Some(&committed_graph));
    for (key, value) in source.entities() {
        assert_eq!(cold.entity(key), Some(value));
    }
    assert_eq!(cold.history_depths(), (2, 0));
    assert_eq!(source.export_checkpoint_json().unwrap(), archive);
    println!("native managed building roots={total_roots} loose_roots={loose_roots} checkpoint_bytes={} save_ms={} reopen_ms={} one_undo_redo=true",
        committed_archive.len(), save_time.as_millis(), reopen_time.as_millis());
}

#[test]
fn native_large_mixed_append_1000_10000_and_16384_roots_roundtrip() {
    // All three include both exact shared definition geometry and loose
    // body/curve roots. The first two exceed the old 256 loose-output cap.
    for (total, loose) in [(1_000, 300), (10_000, 1_200), (16_384, 2)] {
        large_native_append_roundtrip(total, loose);
    }
}
