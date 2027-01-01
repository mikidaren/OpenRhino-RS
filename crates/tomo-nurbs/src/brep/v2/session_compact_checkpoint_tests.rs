use super::*;
use session_document::*;
use serde_json::{json, Value};

fn uid(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("a14fe22c-8399-48d7-8ac7-{n:012x}"))
}

fn building(occurrences: usize) -> KernelSessionV2 {
    let layer = DocumentLayerV2 {
        id: uid(1), name: "Columns".into(), parent: None, material: None,
        color: [100,110,120,0], plot_color: [0;4], plot_weight_mm: 0.25,
        visible: true, locked: false, expanded: true,
    };
    let pose = RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap();
    let body = |name: &str| KernelEntityV2::Body {
        body: primitives::create_box(BodyId(name.into()), pose, 0.4, 0.6, 3.2).unwrap()
    };
    let loose = body("loose-column");
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1, unit_system: 4, metres_per_unit: 1.,
        source_omissions: vec![], layers: vec![layer], materials: vec![], groups: vec![],
        definitions: vec![DocumentDefinitionV2 {
            id: uid(2), name: "Standard column".into(), description: String::new(),
            url: String::new(), url_tag: String::new(), units: 4,
            metres_per_unit: 1., custom_unit_name: String::new(), members: vec![uid(3)],
        }],
        objects: vec![
            DocumentObjectV2 {id: uid(3), name: "Definition geometry".into(),
                owner: DocumentOwnerV2::Definition {id: uid(2)}, mode: DocumentObjectModeV2::DefinitionMember,
                layer: uid(1), material: None, material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity {entity: Arc::new(body("shared-column"))},
            },
            DocumentObjectV2 {id: uid(4), name: "Independent column".into(),
                owner: DocumentOwnerV2::Model, mode: DocumentObjectModeV2::Normal,
                layer: uid(1), material: None, material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity {id: loose.id()},
            },
        ],
        instances: (0..occurrences).map(|i| {
            let matrix = [[1.,0.,0.,(i % 20) as f64 * 3.], [0.,1.,0.,(i / 20) as f64 * 4.], [0.,0.,1.,3.2], [0.,0.,0.,1.]];
            DocumentInstanceV2 {id: uid(100+i), name: format!("Column {i}"),
                owner: DocumentOwnerV2::Model, mode: DocumentObjectModeV2::Normal,
                definition: uid(2), layer: uid(1), material: None, material_source: DocumentMaterialSourceV2::Layer,
                native_transform: matrix, metre_transform: matrix}
        }).collect(),
    };
    let mut session = KernelSessionV2::new("compact-archive-building").unwrap();
    session.import_document_atomic_at(0, graph, vec![loose]).unwrap();
    session
}
fn edit_layer(session: &mut KernelSessionV2, visible: bool) {
    session.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Layer(vec![LayerEditV2::SetVisibility {id: uid(1), visible}])
    }).unwrap();
}

#[test]
fn compact_document_checkpoint_deduplicates_exact_bodies_and_replays_both_directions() {
    let mut warm = building(96);
    for i in 0..56 {
        edit_layer(&mut warm, i % 2 == 1);
    }
    for _ in 0..4 { warm.execute(KernelCommandV2::Undo {}).unwrap(); }
    let compact = warm.export_checkpoint_json().unwrap();
    let wire: Value = serde_json::from_str(&compact).unwrap();
    assert_eq!(wire["schema"], "tomo.session-history/7");
    assert_eq!(wire["snapshots"].as_array().unwrap().len(), 2);
    assert!(wire["snapshots"].as_array().unwrap().iter().all(|s| s["body"].is_object()));
    assert_eq!(wire["edits"][0]["document"]["instances"]["upsert"].as_array().unwrap().len(), 96);
    assert!(wire["edits"].as_array().unwrap()[1..].iter().all(|e| {
        e["document"]["layers"]["upsert"].as_array().is_some_and(|r|r.len() == 1)
            && e["document"]["instances"].is_null() && e["document"]["objects"].is_null()
    }));

    let mut cold = KernelSessionV2::import_checkpoint_json("compact-cold", &compact).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), compact);
    assert_eq!(cold.document_graph(), warm.document_graph());
    assert_eq!(cold.history_depths(), (53,4));
    assert_eq!(cold.entity(&EntityIdV2("loose-column".into())), warm.entity(&EntityIdV2("loose-column".into())));
    for cmd in [KernelCommandV2::Redo {}, KernelCommandV2::Undo {}, KernelCommandV2::Undo {}] {
        assert_eq!(cold.execute(cmd.clone()).unwrap(), warm.execute(cmd).unwrap());
        assert_eq!(cold.document_graph(), warm.document_graph());
    }
}

#[test]
fn compact_document_checkpoint_keeps_legacy_reader_and_preserves_row_order() {
    let warm = building(13);
    let old = warm.export_checkpoint_json().unwrap();
    assert_eq!(serde_json::from_str::<Value>(&old).unwrap()["schema"], "tomo.session-history/4");
    let old_cold = KernelSessionV2::import_checkpoint_json("legacy-cold", &old).unwrap();
    assert_eq!(old_cold.export_checkpoint_json().unwrap(), old);
    let compact = old_cold.export_checkpoint_json_compact().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("compact-cold", &compact).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), compact);
    assert_eq!(warm.document_graph(), cold.document_graph());
    assert_eq!(warm.export_checkpoint_json().unwrap(), cold.export_checkpoint_json().unwrap());
}

#[test]
fn explicitly_compact_root_only_archive_keeps_history_and_retired_handle() {
    let mut warm = KernelSessionV2::new("short").unwrap();
    let id = EntityIdV2("survey-datum".into());
    let command = KernelCommandV2::Point {id: id.clone(), point: Vec3::new(1.,2.,3.)};
    warm.execute(command.clone()).unwrap();
    warm.execute(KernelCommandV2::Undo {}).unwrap();
    let compact = warm.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("compact-cold", &compact).unwrap();
    assert_eq!(cold.history_depths(), (0,1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entity(&id), Some(&KernelEntityV2::Point {id, point: Vec3::new(1.,2.,3.)}));
    assert!(cold.execute(command).is_err());
}

#[test]
fn compact_document_checkpoint_rejects_duplicate_nested_body_fields_dangling_indices_and_impossible_patches() {
    let mut warm = building(12);
    edit_layer(&mut warm, false);
    let compact = warm.export_checkpoint_json_compact().unwrap();
    let repeated = compact.replacen(r#""id":"shared-column""#, r#""id":"shared-column","id":"shared-column""#, 1);
    assert_ne!(repeated, compact);
    assert!(KernelSessionV2::import_checkpoint_json("duplicate", &repeated).is_err());
    let mut wrong: Value = serde_json::from_str(&compact).unwrap();
    wrong["edits"][0]["document"]["objects"]["upsert"][0]["geometry"]["snapshot"] = json!(99999);
    assert!(KernelSessionV2::import_checkpoint_json("bad-index", &wrong.to_string()).is_err());
    let mut wrong: Value = serde_json::from_str(&compact).unwrap();
    wrong["edits"][1]["document"]["layers"]["remove"] = json!([uid(777)]);
    assert!(KernelSessionV2::import_checkpoint_json("absent-row", &wrong.to_string()).is_err());
}

#[test]
fn large_loose_solid_history_automatically_uses_inline_checkpoint_pool() {
    use session_batch_types::{BatchTargetV2, BatchTransformV2};
    let mut warm = KernelSessionV2::new("loose-building-columns").unwrap();
    let bodies: Vec<_> = (0..48).map(|i| {
        let frame = tomo_geom::Plane {
            origin: Vec3::new((i % 12) as f64*4., (i / 12) as f64*5., 0.),
            ..tomo_geom::Plane::xy()
        };
        primitives::create_box(
            BodyId(format!("loose-column-{i}")), RigidPlacement::try_from(frame).unwrap(), 0.5, 0.75, 3.5,
        ).unwrap()
    }).collect();
    let targets: Vec<_> = bodies.iter().map(|b|BatchTargetV2::Entity {id:EntityIdV2::from(&b.id)}).collect();
    warm.import_bodies_atomic_at(0,bodies).unwrap();
    for displacement in [Vec3::new(0.5,0.,0.),Vec3::new(0.,1.,0.),Vec3::new(0.,0.,0.25)] {
        warm.execute(KernelCommandV2::TransformBatch {
            targets:targets.clone(),
            transform:BatchTransformV2::Move {world_displacement:displacement},
        }).unwrap();
    }
    warm.execute(KernelCommandV2::Undo {}).unwrap();
    let archive = warm.export_checkpoint_json().unwrap();
    let wire:Value = serde_json::from_str(&archive).unwrap();
    assert_eq!(wire["schema"],"tomo.session-history/7");
    assert_eq!(wire["snapshots"].as_array().unwrap().len(),48*4);
    assert!(wire["snapshots"].as_array().unwrap().iter().all(|v|v["body"].is_object()));
    assert!(wire["edits"].as_array().unwrap().iter().all(|v|v.get("document").is_none()));
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-loose-building",&archive).unwrap();
    assert_eq!(cold.history_depths(),(3,1));
    assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
    assert!(cold.document_graph().is_none());
    assert_eq!(cold.execute(KernelCommandV2::Redo {}).unwrap(),warm.execute(KernelCommandV2::Redo {}).unwrap());
    assert_eq!(cold.export_checkpoint_json().unwrap(),warm.export_checkpoint_json().unwrap());
}

#[test]
fn explicit_legacy_checkpoint_preserves_large_graph_history_for_pinned_consumers() {
    let mut warm = building(96);
    for i in 0..20 { edit_layer(&mut warm, i % 2 == 1); }
    warm.execute(KernelCommandV2::Undo {}).unwrap();
    let compact = warm.export_checkpoint_json().unwrap();
    let legacy = warm.export_checkpoint_json_legacy().unwrap();
    let wire:Value = serde_json::from_str(&legacy).unwrap();
    assert_eq!(wire["schema"],"tomo.session-history/4");
    assert!(wire["snapshots"][0]["archive"].is_string());
    let edits = wire["edits"].as_array().unwrap();
    assert_eq!(edits.len(),21);
    assert!(edits.iter().all(|e|e["document"]["instances"].as_array().is_some_and(|rows|rows.len()==96)));
    assert!(legacy.len()>compact.len());
    let mut cold = KernelSessionV2::import_checkpoint_json("pinned-carrier",&legacy).unwrap();
    assert_eq!(cold.history_depths(),(20,1));
    assert_eq!(cold.export_checkpoint_json_legacy().unwrap(),legacy);
    assert_eq!(cold.export_checkpoint_json().unwrap(),compact);
    assert_eq!(cold.execute(KernelCommandV2::Redo {}).unwrap(),warm.execute(KernelCommandV2::Redo {}).unwrap());
    assert_eq!(cold.document_graph(),warm.document_graph());
}


#[test]
fn replay_topology_reservations_compare_values_across_snapshots() {
    let mut warm = KernelSessionV2::new("topology-reservation-replay").unwrap();
    let id = BodyId("reservation-column".into());
    let pose = RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap();
    warm.import_bodies_atomic_at(0, vec![primitives::create_box(
        id.clone(), pose, 1., 2., 3.,
    ).unwrap()]).unwrap();
    let compact = warm.export_checkpoint_json_compact().unwrap();
    let mut wire: Value = serde_json::from_str(&compact).unwrap();

    // Rename one vertex consistently with its incident edges. This creates
    // a second valid snapshot of the same body with one new reservation.
    let mut renamed = wire["snapshots"][0].clone();
    let body = renamed["body"].as_object_mut().unwrap();
    let old = body["vertices"][0]["id"].as_str().unwrap().to_owned();
    let new = "new-column-corner";
    body.get_mut("vertices").unwrap()[0]["id"] = json!(new);
    for edge in body.get_mut("edges").unwrap().as_array_mut().unwrap() {
        for field in ["start", "end"] {
            if edge[field].as_str() == Some(old.as_str()) {
                edge[field] = json!(new);
            }
        }
    }
    wire["snapshots"].as_array_mut().unwrap().push(renamed);
    wire["allocated_topology"].as_array_mut().unwrap().push(json!({
        "body": id.0, "entity": {"kind": "vertex", "id": new}
    }));
    wire["edits"].as_array_mut().unwrap().push(json!({
        "records": [{"id": id.0, "before": 0, "after": 1}], "evolution": null
    }));
    wire["current"] = json!([1]);
    wire["revision"] = json!(2);
    wire["cursor"] = json!(2);

    let mut cold = KernelSessionV2::import_checkpoint_json("reservation-cold", &wire.to_string()).unwrap();
    assert_eq!(cold.history_depths(), (2, 0));
    let canonical = cold.export_checkpoint_json_compact().unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    let reopened = KernelSessionV2::import_checkpoint_json("reservation-reopened", &canonical).unwrap();
    assert_eq!(cold.entities().collect::<Vec<_>>(), reopened.entities().collect::<Vec<_>>());

    // A duplicate reservation must be rejected before any replay. A
    // well-formed but unseen reservation is allowed only when the revision
    // records a discarded history branch; it is not an ordinary success.
    let mut duplicate = wire.clone();
    let key = duplicate["allocated_topology"][0].clone();
    duplicate["allocated_topology"].as_array_mut().unwrap().push(key);
    let error = KernelSessionV2::import_checkpoint_json("duplicate-reservation", &duplicate.to_string())
        .err().expect("duplicate allocation must be rejected");
    assert!(error.to_string().contains("duplicate topology reservation"), "{error}");

    let mut discarded = wire.clone();
    discarded["allocated_topology"].as_array_mut().unwrap().push(json!({
        "body": id.0, "entity": {"kind": "vertex", "id": "discarded-branch-corner"}
    }));
    let error = KernelSessionV2::import_checkpoint_json("orphan-reservation", &discarded.to_string())
        .err().expect("unseen reservation without a discarded branch must be rejected");
    assert!(error.to_string().contains("orphan allocation without a discarded branch"), "{error}");
    discarded["revision"] = json!(4);
    let discarded = KernelSessionV2::import_checkpoint_json("discarded-reservation", &discarded.to_string()).unwrap();
    assert_eq!(discarded.revision(), 4);
    assert_eq!(discarded.history_depths(), (2, 0));
    let archived: Value = serde_json::from_str(&discarded.export_checkpoint_json_compact().unwrap()).unwrap();
    assert!(archived["allocated_topology"].as_array().unwrap().iter().any(|key| {
        key["entity"]["id"] == "discarded-branch-corner"
    }));

    // Reintroduce the retired original corner from the first snapshot.
    // Its equal key value must be rejected, not treated as a new pointer.
    wire["edits"].as_array_mut().unwrap().push(json!({
        "records": [{"id": id.0, "before": 1, "after": 0}], "evolution": null
    }));
    wire["current"] = json!([0]);
    wire["revision"] = json!(3);
    wire["cursor"] = json!(3);
    let error = KernelSessionV2::import_checkpoint_json("retired-corner", &wire.to_string())
        .err().expect("reused topology must be rejected");
    assert!(error.to_string().contains("reused retired topology"), "{error}");
}
