use super::*;
use crate::brep::v2::{
    command::{KernelCommandV2, KernelOutputV2},
    Curve3D,
};
use tomo_geom::Vec3;

fn uid(i: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))
}
fn layer(i: u32, parent: Option<DocumentIdV2>) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: uid(i),
        name: format!("layer-{i}"),
        parent,
        material: None,
        color: [1, 2, 3, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn attach(i: u32, name: &str, layer: u32) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: uid(i),
        name: name.into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: uid(layer),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity {
            id: EntityIdV2(name.into()),
        },
    }
}
fn run(s: &mut KernelSessionV2, edit: DocumentEditV2) -> KernelReplyV2 {
    let cmd = KernelCommandV2::DocumentEdit { edit };
    let wire = serde_json::to_string(&cmd).unwrap();
    let decoded = serde_json::from_str(&wire).unwrap();
    let before = s.revision();
    let reply = s.execute_at(before, decoded).unwrap();
    assert_eq!(reply.revision, before + 1);
    let KernelOutputV2::Edited { change } = &reply.output else {
        panic!("edit must commit")
    };
    assert!(change.document_changed);
    reply
}
#[test]
fn session_ifc_atomic_landing_and_cold_history() {
    use crate::brep::v2::primitives::create_box;
    let mut s = KernelSessionV2::new("stairs").unwrap();
    let pose = RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap();
    let names = ["a", "b", "c"];
    let bodies = names.map(|n| create_box(BodyId(n.into()), pose, 2., 1., 0.2).unwrap());
    s.import_bodies_atomic_at(0, bodies.into()).unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(10, None)));
    run(&mut s, DocumentEditV2::Attach(vec![attach(1,"a",10),attach(2,"b",10),attach(3,"c",10)]));
    let row = |id| IfcAssignment {
        id: uid(id), class: Some("slab".into()), predefined: Some("LANDING".into()), storey: None,
    };
    let invalid = KernelCommandV2::DocumentEdit { edit: DocumentEditV2::Ifc(vec![row(1),row(99)]) };
    assert!(s.execute(invalid).is_err());
    assert!(s.ifc_assignments().is_none());
    run(&mut s, DocumentEditV2::Ifc(vec![row(1),row(2),row(3)]));
    run(&mut s, DocumentEditV2::Layer(vec![LayerEditV2::SetLocked { id:uid(10), locked:true }]));
    assert_eq!(s.ifc_assignments().unwrap().len(),3);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    for bytes in [s.export_checkpoint_json().unwrap(),s.export_checkpoint_json_compact().unwrap()] {
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &bytes).unwrap();
        assert_eq!(cold.ifc_assignments(),s.ifc_assignments());
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.ifc_assignments().is_none());
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.ifc_assignments(),s.ifc_assignments());
    }
}

#[test]
fn live_document_init_attach_lock_remove_and_cold_history() {
    let mut s = KernelSessionV2::new("doc").unwrap();
    let geoms = ["line-a", "line-b"]
        .into_iter()
        .enumerate()
        .map(|(i, n)| KernelEntityV2::Curve {
            id: EntityIdV2(n.into()),
            curve: Curve3D::Line {
                start: Vec3::new(0., i as f64, 0.),
                end: Vec3::new(2., i as f64, 0.),
            },
        })
        .collect();
    s.import_entities_atomic_at(0, geoms).unwrap();
    let original = s.export_checkpoint_json().unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(10, None)));
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(11, Some(uid(10))),
        }]),
    );
    run(
        &mut s,
        DocumentEditV2::Attach(vec![attach(1, "line-a", 11), attach(2, "line-b", 10)]),
    );
    run(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(20),
            name: "both".into(),
            members: vec![uid(1), uid(2)],
        }),
    );
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked {
            id: uid(10),
            locked: true,
        }]),
    );
    let locked = s.export_checkpoint_json().unwrap();
    let remove = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Remove(vec![uid(1), uid(2)]),
    };
    assert!(s.execute_at(s.revision() - 1, remove.clone()).is_err());
    assert!(s.execute(remove.clone()).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), locked);
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked {
            id: uid(10),
            locked: false,
        }]),
    );
    let before_graph = s.document_graph().unwrap().clone();
    let reply = s.execute(remove).unwrap();
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected atomic removal")
    };
    assert_eq!(
        change.removed,
        vec![EntityIdV2("line-a".into()), EntityIdV2("line-b".into())]
    );
    assert!(s.document_graph().unwrap().groups[0].members.is_empty());
    assert_eq!(s.entities().count(), 0);
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&before_graph));
    assert_eq!(cold.entities().count(), 2);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), s.document_graph());
    assert_eq!(cold.entities().count(), 0);
    for _ in 0..7 {
        cold.execute(KernelCommandV2::Undo {}).unwrap();
    }
    assert!(cold.document_graph().is_none());
    assert_eq!(cold.entities().count(), 2);
    assert!(original.contains("tomo.session-history/1"));
}
#[test]
fn malformed_live_document_checkpoints_fail_closed() {
    let mut s = KernelSessionV2::new("doc").unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(10, None)));
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(11, Some(uid(10))),
        }]),
    );
    let raw = s.export_checkpoint_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["schema"], "tomo.session-history/4");
    assert_eq!(value["edits"][1]["document_mutation"], true);
    let mut bad = value.clone();
    bad["edits"][1]["document"]["layers"][0]["parent"] = serde_json::to_value(uid(11)).unwrap();
    assert!(KernelSessionV2::import_checkpoint_json("bad", &bad.to_string()).is_err());
    let mut bad = value.clone();
    bad["edits"][1]["document_mutation"] = false.into();
    assert!(KernelSessionV2::import_checkpoint_json("bad", &bad.to_string()).is_err());
    let mut bad = value.clone();
    bad["edits"][1]["document"]["unit_system"] = 2.into();
    bad["edits"][1]["document"]["metres_per_unit"] = 0.001.into();
    assert!(KernelSessionV2::import_checkpoint_json("bad", &bad.to_string()).is_err());
    let mut bad = value.clone();
    bad["edits"][1]["document"] = value["edits"][0]["document"].clone();
    assert!(KernelSessionV2::import_checkpoint_json("bad", &bad.to_string()).is_err());
}

#[test]
fn retired_document_uuid_survives_discarded_redo_and_cold_restore() {
    let mut s = KernelSessionV2::new("retire").unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(10, None)));
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(11, Some(uid(10))),
        }]),
    );
    s.execute(KernelCommandV2::Undo {}).unwrap();
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(12, Some(uid(10))),
        }]),
    );
    let raw = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-retire", &raw).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), raw);
    let reuse = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(11, Some(uid(10))),
        }]),
    };
    assert!(cold.execute(reuse).is_err());
    assert_eq!(cold.export_checkpoint_json().unwrap(), raw);
    run(
        &mut cold,
        DocumentEditV2::Layer(vec![LayerEditV2::Delete { id: uid(12) }]),
    );
    let now = cold.export_checkpoint_json().unwrap();
    let reuse = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(12, Some(uid(10))),
        }]),
    };
    assert!(cold.execute(reuse).is_err());
    assert_eq!(cold.export_checkpoint_json().unwrap(), now);
    let mut bad: serde_json::Value = serde_json::from_str(&raw).unwrap();
    bad["allocated_document"] = serde_json::json!([uid(10), uid(11)]);
    assert!(KernelSessionV2::import_checkpoint_json("bad-ledger", &bad.to_string()).is_err());
}

#[test]
fn import_and_live_replay_enforce_definition_handles_and_group_profile() {
    let embedded = KernelEntityV2::Curve {
        id: EntityIdV2("embedded".into()),
        curve: Curve3D::Line {
            start: Vec3::zero(),
            end: Vec3::new(2., 0., 0.),
        },
    };
    let mut graph = empty_graph(layer(10, None));
    graph.definitions.push(DocumentDefinitionV2 {
        id: uid(30),
        name: "definition".into(),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![uid(31)],
    });
    graph.objects.push(DocumentObjectV2 {
        id: uid(31),
        name: "leaf".into(),
        owner: DocumentOwnerV2::Definition { id: uid(30) },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: uid(10),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: embedded.clone().into(),
        },
    });
    let mut s = KernelSessionV2::new("collision").unwrap();
    s.import_document_atomic_at(0, graph.clone(), vec![])
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .import_entities_atomic_at(1, vec![embedded.clone()])
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut other = KernelSessionV2::new("prior").unwrap();
    other.import_entities_atomic_at(0, vec![embedded]).unwrap();
    let before = other.export_checkpoint_json().unwrap();
    assert!(other
        .import_document_atomic_at(1, graph.clone(), vec![])
        .is_err());
    assert_eq!(other.export_checkpoint_json().unwrap(), before);
    graph.groups = vec![
        DocumentGroupV2 {
            id: uid(40),
            name: "leaf group".into(),
            members: vec![uid(31)],
        },
        DocumentGroupV2 {
            id: uid(41),
            name: "nested group".into(),
            members: vec![uid(40)],
        },
    ];
    let mut nested = KernelSessionV2::new("native").unwrap();
    let before = nested.export_checkpoint_json().unwrap();
    assert!(nested.import_document_atomic_at(0, graph, vec![]).is_err());
    assert_eq!(nested.export_checkpoint_json().unwrap(), before);
}

#[test]
fn checkpoint_does_not_allow_graph_detachment_or_edits_under_lock() {
    use crate::brep::v2::{BodyId, RigidPlacement};
    use tomo_geom::Plane;
    let mut s = KernelSessionV2::new("lock-replay").unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("solid".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 2.,
        depth: 3.,
        height: 4.,
    })
    .unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(10, None)));
    run(&mut s, DocumentEditV2::Attach(vec![attach(1, "solid", 10)]));
    s.execute(KernelCommandV2::Move {
        body: BodyId("solid".into()),
        world_displacement: Vec3::new(1., 0., 0.),
    })
    .unwrap();
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked {
            id: uid(10),
            locked: true,
        }]),
    );
    let raw = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(KernelCommandV2::Move {
            body: BodyId("solid".into()),
            world_displacement: Vec3::new(1., 0., 0.)
        })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    let mut forged: serde_json::Value = serde_json::from_str(&raw).unwrap();
    forged["edits"].as_array_mut().unwrap().swap(3, 4);
    assert!(KernelSessionV2::import_checkpoint_json("locked-forge", &forged.to_string()).is_err());
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked {
            id: uid(10),
            locked: false,
        }]),
    );
    run(&mut s, DocumentEditV2::Remove(vec![uid(1)]));
    let raw = s.export_checkpoint_json().unwrap();
    let mut forged: serde_json::Value = serde_json::from_str(&raw).unwrap();
    forged["edits"].as_array_mut().unwrap().last_mut().unwrap()["records"] = serde_json::json!([]);
    assert!(KernelSessionV2::import_checkpoint_json("detach-forge", &forged.to_string()).is_err());
}

fn create_on_layer_wire(
    object: u32,
    target_layer: u32,
    geometry: serde_json::Value,
) -> serde_json::Value {
    serde_json::json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":uid(target_layer), "object_id":uid(object), "geometry":geometry
    }}})
}
fn authored_line(id: &str) -> serde_json::Value {
    serde_json::json!({"type":"line","id":id,
        "start":{"x":0.,"y":1.,"z":0.},"end":{"x":2.,"y":1.,"z":0.}})
}
fn create_command(wire: &serde_json::Value) -> KernelCommandV2 {
    let command: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&command).unwrap(), *wire);
    assert!(command.is_mutating());
    command
}
fn layer_creation_scene() -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("layered-create").unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(10, None)));
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(11, Some(uid(10))),
        }]),
    );
    s.execute(serde_json::from_value(authored_line("sentinel")).unwrap())
        .unwrap();
    run(
        &mut s,
        DocumentEditV2::Attach(vec![attach(1, "sentinel", 10)]),
    );
    s
}

#[test]
fn create_on_layer_each_supported_geometry_is_one_native_history_entry() {
    use serde_json::json;
    let mut s = layer_creation_scene();
    let sentinel = s.entity(&EntityIdV2("sentinel".into())).unwrap().clone();
    let geometry = [
        authored_line("authored-line"),
        json!({"type":"box","id":"authored-box","placement":RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap(),
            "width":2.,"depth":3.,"height":4.}),
        json!({"type":"box_mm","id":"authored-mm","origin_mm":[10000,0,0],"size_mm":[150,600,3001]}),
        json!({"type":"point","id":"authored-point","point":{"x":6.,"y":7.,"z":8.}}),
    ];
    for (i, primitive) in geometry.into_iter().enumerate() {
        let object = 20 + i as u32;
        let id = EntityIdV2(primitive["id"].as_str().unwrap().into());
        let mut expected_graph = s.document_graph().unwrap().clone();
        let before_graph = expected_graph.clone();
        expected_graph.objects.push(DocumentObjectV2 {
            id: uid(object),
            name: String::new(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(11),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id.clone() },
        });
        let wire = create_on_layer_wire(object, 11, primitive);
        let cmd = create_command(&wire);
        let before = s.revision();
        let depths = s.history_depths();
        assert!(s.execute_at(before - 1, cmd.clone()).is_err());
        let r = s.execute_at(before, cmd).unwrap();
        assert_eq!(r.revision, before + 1);
        assert_eq!(s.history_depths(), (depths.0 + 1, 0));
        let KernelOutputV2::Edited { change } = r.output else {
            panic!("expected atomic creation")
        };
        assert!(change.document_changed);
        assert_eq!(change.upserted, vec![id.clone()]);
        assert_eq!(change.document_upserted, vec![uid(object)]);
        assert_eq!(s.document_graph(), Some(&expected_graph));
        let entity = s.entity(&id).unwrap().clone();
        let checkpoint = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
        assert_eq!(cold.document_graph(), Some(&expected_graph));
        assert_eq!(cold.entity(&id), Some(&entity));
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&before_graph));
        assert!(cold.entity(&id).is_none());
        assert_eq!(cold.history_depths(), (depths.0, 1));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&expected_graph));
        assert_eq!(cold.entity(&id), Some(&entity));
        assert_eq!(cold.entity(&EntityIdV2("sentinel".into())), Some(&sentinel));
        // A new row cannot masquerade as a non-normal authored root in cold replay.
        let mut bad: serde_json::Value = serde_json::from_str(&checkpoint).unwrap();
        let last = bad["edits"].as_array_mut().unwrap().last_mut().unwrap();
        last["document"]["objects"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["mode"] = json!("hidden");
        assert!(KernelSessionV2::import_checkpoint_json("bad", &bad.to_string()).is_err());
    }
}

#[test]
fn create_on_layer_rejects_bad_targets_and_never_consumes_identity_or_history() {
    use serde_json::json;
    let mut empty = KernelSessionV2::new("no-graph").unwrap();
    let good = create_on_layer_wire(20, 11, authored_line("fresh"));
    let checkpoint = empty.export_checkpoint_json().unwrap();
    assert!(empty.execute(create_command(&good)).is_err());
    assert_eq!(empty.export_checkpoint_json().unwrap(), checkpoint);
    let mut s = layer_creation_scene();
    let mut collapsed = authored_line("fresh");
    collapsed["end"] = collapsed["start"].clone();
    let mut uppercase = good.clone();
    uppercase["edit"]["edit"]["layer"] = json!(uid(10).0.to_uppercase());
    for wire in [
        create_on_layer_wire(20, 99, authored_line("fresh")),
        create_on_layer_wire(1, 11, authored_line("fresh")),
        create_on_layer_wire(20, 11, authored_line("sentinel")),
        create_on_layer_wire(20, 11, collapsed),
        uppercase,
    ] {
        let checkpoint = s.export_checkpoint_json().unwrap();
        assert!(s.execute(create_command(&wire)).is_err(), "{wire}");
        assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
    }
    for edit in [
        LayerEditV2::SetLocked {
            id: uid(10),
            locked: true,
        },
        LayerEditV2::SetVisibility {
            id: uid(10),
            visible: false,
        },
    ] {
        run(&mut s, DocumentEditV2::Layer(vec![edit]));
        let checkpoint = s.export_checkpoint_json().unwrap();
        assert!(s.execute(create_command(&good)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
        s.execute(KernelCommandV2::Undo {}).unwrap();
    }
    s.execute(create_command(&good)).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-retired", &checkpoint).unwrap();
    for wire in [
        good.clone(),
        create_on_layer_wire(20, 11, authored_line("new-entity")),
        create_on_layer_wire(21, 11, authored_line("fresh")),
    ] {
        assert!(s.execute(create_command(&wire)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
        assert!(cold.execute(create_command(&wire)).is_err());
        assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    }
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(cold.entity(&EntityIdV2("fresh".into())).is_some());

    let mut positional = good.clone();
    positional["edit"]["edit"] = json!([uid(11), uid(20), authored_line("fresh")]);
    let mut extra = good.clone();
    extra["edit"]["edit"]["material"] = json!(null);
    let mut extra_primitive = good.clone();
    extra_primitive["edit"]["edit"]["geometry"]["extra"] = json!(true);
    for wire in [
        positional,
        extra,
        extra_primitive,
        create_on_layer_wire(20, 11, json!({"type":"undo"})),
        create_on_layer_wire(20, 11, json!({"type":"remove","id":"sentinel"})),
        create_on_layer_wire(20, 11, good.clone()),
        create_on_layer_wire(
            20,
            11,
            json!(["line","fresh",{"x":0.,"y":0.,"z":0.},{"x":1.,"y":0.,"z":0.}]),
        ),
    ] {
        assert!(serde_json::from_value::<KernelCommandV2>(wire).is_err());
    }
}

#[test]
fn create_on_layer_preview_is_atomic_and_cancellation_does_not_reserve_ids() {
    let mut s = layer_creation_scene();
    let before = s.export_checkpoint_json().unwrap();
    let before_graph = s.document_graph().unwrap().clone();
    let depth = s.history_depths();
    let id = EntityIdV2("preview-line".into());
    let cmd = create_command(&create_on_layer_wire(50, 11, authored_line("preview-line")));
    let preview = |s: &mut KernelSessionV2, edit: KernelCommandV2| {
        let rev = s.revision();
        let reply = s
            .execute(KernelCommandV2::Preview {
                owner: "layer-preview".into(),
                base_revision: rev,
                edit: Box::new(edit),
            })
            .unwrap();
        assert_eq!(reply.revision, rev);
        let KernelOutputV2::Preview { lease, change } = reply.output else {
            panic!("expected preview")
        };
        (lease, change)
    };
    let (lease, change) = preview(&mut s, cmd.clone());
    assert_eq!(change.document_upserted, vec![uid(50)]);
    assert_eq!(change.upserted, vec![id.clone()]);
    assert_eq!(
        s.preview_document_graph(&lease)
            .unwrap()
            .unwrap()
            .objects
            .last()
            .unwrap()
            .layer,
        uid(11)
    );
    assert!(s.preview_entity(&lease, &id).unwrap().is_some());
    assert!(s.entity(&id).is_none());
    assert_eq!(s.history_depths(), depth);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(KernelCommandV2::CancelPreview {
        lease: lease.clone(),
    })
    .unwrap();
    assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let (lease, change2) = preview(&mut s, cmd);
    assert_eq!(change, change2);
    let graph = s.preview_document_graph(&lease).unwrap().unwrap().clone();
    let entity = s.preview_entity(&lease, &id).unwrap().unwrap().clone();
    let reply = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(reply.output, KernelOutputV2::Edited { change });
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    assert_eq!(s.document_graph(), Some(&graph));
    assert_eq!(s.entity(&id), Some(&entity));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&before_graph));
    assert!(s.entity(&id).is_none());
    let (lease, _) = preview(
        &mut s,
        create_command(&create_on_layer_wire(51, 11, authored_line("late"))),
    );
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked {
            id: uid(10),
            locked: true,
        }]),
    );
    let locked = s.export_checkpoint_json().unwrap();
    assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), locked);
}

fn two_lines_for_binding() -> KernelSessionV2 {
    let mut session = KernelSessionV2::new("bound-mode").unwrap();
    for (id, y) in [("line-a", 0.), ("line-b", 1.)] {
        session.execute(KernelCommandV2::Line {
            id: EntityIdV2(id.into()),
            start: Vec3::new(0., y, 0.),
            end: Vec3::new(2., y, 0.),
        }).unwrap();
    }
    session
}

#[test]
fn first_hide_or_lock_binds_in_one_history_entry_with_cold_replay() {
    for mode in [DocumentObjectModeV2::Hidden, DocumentObjectModeV2::Locked] {
        let mut session = two_lines_for_binding();
        let id_a = EntityIdV2("line-a".into());
        let id_b = EntityIdV2("line-b".into());
        assert_eq!(session.history_depths(), (2, 0));
        let a = session.entity(&id_a).unwrap().clone();
        let b = session.entity(&id_b).unwrap().clone();
        run(&mut session, DocumentEditV2::BindAndSetMode {
            initialize: Some(layer(10, None)),
            attachments: vec![attach(1, "line-b", 10)],
            targets: vec![uid(1)],
            mode,
        });
        assert_eq!(session.revision(), 3);
        assert_eq!(session.history_depths(), (3, 0));
        let graph = session.document_graph().unwrap().clone();
        assert_eq!(graph.objects[0].mode, mode);
        assert_eq!(session.entity(&id_a), Some(&a));
        assert_eq!(session.entity(&id_b), Some(&b));

        for compact in [false, true] {
            let export = |s: &KernelSessionV2| {
                (if compact { s.export_checkpoint_json_compact() } else { s.export_checkpoint_json() }).unwrap()
            };
            let bytes = export(&session);
            let mut cold = KernelSessionV2::import_checkpoint_json("bound-mode-cold", &bytes).unwrap();
            assert_eq!(export(&cold), bytes);
            assert_eq!(cold.document_graph(), Some(&graph));
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert!(cold.document_graph().is_none());
            assert_eq!(cold.history_depths(), (2, 1));
            assert_eq!(cold.entity(&id_a), Some(&a));
            assert_eq!(cold.entity(&id_b), Some(&b));
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.entity(&id_a), Some(&a));
            assert!(cold.entity(&id_b).is_none());
            assert_eq!(cold.history_depths(), (1, 2));
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert!(cold.document_graph().is_none());
            assert_eq!(cold.entity(&id_b), Some(&b));
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.document_graph(), Some(&graph));
            assert_eq!(cold.history_depths(), (3, 0));
        }
    }
}

#[test]
fn late_or_stale_mode_edit_cannot_publish_setup_or_consume_redo() {
    let mut session = two_lines_for_binding();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    let before = session.export_checkpoint_json().unwrap();
    let revision = session.revision();
    assert_eq!(session.history_depths(), (1, 1));
    let command = |name, targets| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::BindAndSetMode {
            initialize: Some(layer(10, None)),
            attachments: vec![attach(1, name, 10)],
            targets,
            mode: DocumentObjectModeV2::Hidden,
        },
    };
    assert!(session.execute_at(revision - 1, command("line-a", vec![uid(1)])).is_err());
    for invalid in [
        command("line-a", vec![uid(1), uid(99)]),
        command("line-a", vec![uid(1), uid(1)]),
        command("line-b", vec![uid(1)]),
    ] {
        assert!(session.execute_at(revision, invalid).is_err());
        assert_eq!(session.revision(), revision);
        assert_eq!(session.history_depths(), (1, 1));
        assert!(session.document_graph().is_none());
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
    }
    session.execute_at(revision, command("line-a", vec![uid(1)])).unwrap();
    assert_eq!(session.history_depths(), (2, 0));
}

#[test]
fn binding_to_an_existing_graph_retains_unrelated_layer_and_row() {
    let mut session = two_lines_for_binding();
    run(&mut session, DocumentEditV2::Initialize(layer(10, None)));
    run(&mut session, DocumentEditV2::Attach(vec![attach(1, "line-a", 10)]));
    let before = session.document_graph().unwrap().clone();
    run(&mut session, DocumentEditV2::BindAndSetMode {
        initialize: None,
        attachments: vec![attach(2, "line-b", 10)],
        targets: vec![uid(2)],
        mode: DocumentObjectModeV2::Locked,
    });
    let after = session.document_graph().unwrap();
    assert_eq!(after.layers, before.layers);
    assert_eq!(after.objects[0], before.objects[0]);
    assert_eq!(after.objects[1].mode, DocumentObjectModeV2::Locked);
    let bytes = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("bound-existing-cold", &bytes).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), bytes);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&before));
    assert!(cold.entity(&EntityIdV2("line-b".into())).is_some());
}

fn group_row(i: u32, members: Vec<DocumentIdV2>) -> DocumentGroupV2 {
    DocumentGroupV2 { id: uid(i), name: format!("group-{i}"), members }
}

fn assert_bound_group_replay(
    session: &KernelSessionV2,
    before: Option<&DocumentGraphV2>,
    depth: usize,
) {
    let after = session.document_graph();
    let geometry: Vec<_> = session.entities().map(|(id, e)| (id.clone(), e.clone())).collect();
    let entities = |s: &KernelSessionV2| s.entities().map(|(id, e)| (id.clone(), e.clone())).collect::<Vec<_>>();
    assert_eq!(session.history_depths(), (depth + 1, 0));
    for export in [
        KernelSessionV2::export_checkpoint_json,
        KernelSessionV2::export_checkpoint_json_compact,
    ] {
        let bytes = export(session).unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("bound-group-cold", &bytes).unwrap();
        assert_eq!(export(&cold).unwrap(), bytes);
        assert_eq!(cold.document_graph(), after);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.history_depths(), (depth, 1));
        assert_eq!(cold.document_graph(), before);
        assert_eq!(entities(&cold), geometry);

        let undone = export(&cold).unwrap();
        let mut redo = KernelSessionV2::import_checkpoint_json("bound-group-redo", &undone).unwrap();
        assert_eq!(export(&redo).unwrap(), undone);
        assert_eq!(redo.document_graph(), before);
        redo.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(redo.history_depths(), (depth + 1, 0));
        assert_eq!(redo.document_graph(), after);
        assert_eq!(entities(&redo), geometry);
    }
}

#[test]
fn first_group_binds_loose_curves_in_one_history_entry() {
    let mut session = two_lines_for_binding();
    let root = layer(10, None);
    let attachments = vec![attach(1, "line-a", 10), attach(2, "line-b", 10)];
    let group = group_row(20, vec![uid(2), uid(1)]);
    run(&mut session, DocumentEditV2::BindAndGroup {
        initialize: Some(root.clone()), attachments: attachments.clone(), group: group.clone(),
    });
    let graph = session.document_graph().unwrap();
    assert_eq!(graph.layers, vec![root]);
    assert_eq!(graph.objects, attachments);
    assert_eq!(graph.groups, vec![group]);
    assert_bound_group_replay(&session, None, 2);

    let mut broken: serde_json::Value = serde_json::from_str(&session.export_checkpoint_json().unwrap()).unwrap();
    let grouped = &mut broken["edits"][2]["document"]["groups"][0]["members"];
    grouped.as_array_mut().unwrap().pop();
    let error = KernelSessionV2::import_checkpoint_json("partial-first-group", &broken.to_string()).err().expect("partial first group must be rejected");
    assert!(error.to_string().contains("initial graph mutation"), "{error}");
}

#[test]
fn group_binds_only_new_root_beside_existing_nested_group_on_named_layers() {
    let mut session = two_lines_for_binding();
    run(&mut session, DocumentEditV2::Initialize(layer(10, None)));
    run(&mut session, DocumentEditV2::Layer(vec![LayerEditV2::Create { layer: layer(11, Some(uid(10))) }]));
    run(&mut session, DocumentEditV2::Attach(vec![attach(1, "line-a", 11)]));
    let nested = group_row(20, vec![uid(1)]);
    run(&mut session, DocumentEditV2::Group(GroupEditV2::Group {
        id: nested.id.clone(), name: nested.name.clone(), members: nested.members.clone(),
    }));
    let before = session.document_graph().unwrap().clone();
    let group = group_row(21, vec![uid(20), uid(2)]);
    let loose = attach(2, "line-b", 10);
    run(&mut session, DocumentEditV2::BindAndGroup {
        initialize: None, attachments: vec![loose.clone()], group: group.clone(),
    });
    let after = session.document_graph().unwrap();
    assert_eq!(after.layers, before.layers);
    assert_eq!(after.objects, vec![before.objects[0].clone(), loose]);
    assert_eq!(after.groups, vec![nested, group]);
    assert_bound_group_replay(&session, Some(&before), 6);
    run(&mut session, DocumentEditV2::Group(GroupEditV2::Ungroup { id: uid(21) }));
    let ungrouped = session.document_graph().unwrap();
    assert_eq!(ungrouped.groups, before.groups);
    assert_eq!(ungrouped.objects.len(), 2);
}

#[test]
fn first_group_accepts_257_members_without_splitting_the_transaction() {
    let mut session = KernelSessionV2::new("group-257").unwrap();
    let roots: Vec<_> = (0..257).map(|i| {
        let name = format!("point-{i}");
        (attach(100 + i, &name, 10), KernelEntityV2::Point {
            id: EntityIdV2(name), point: Vec3::new(f64::from(i % 20), f64::from(i / 20), 0.0),
        })
    }).collect();
    let (attachments, geometry): (Vec<_>, Vec<_>) = roots.into_iter().unzip();
    let group = group_row(20, attachments.iter().map(|row| row.id.clone()).collect());
    session.import_entities_atomic_at(0, geometry).unwrap();
    run(&mut session, DocumentEditV2::BindAndGroup {
        initialize: Some(layer(10, None)), attachments: attachments.clone(), group: group.clone(),
    });
    let graph = session.document_graph().unwrap();
    assert_eq!(graph.objects, attachments);
    assert_eq!(graph.groups, vec![group]);
    assert_eq!(session.entities().count(), 257);
    assert_bound_group_replay(&session, None, 1);
}

#[test]
fn failed_or_stale_bind_and_group_leaves_graph_and_redo_unchanged() {
    let mut session = two_lines_for_binding();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    let before = session.export_checkpoint_json().unwrap();
    let revision = session.revision();
    let command = |name, members| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::BindAndGroup {
            initialize: Some(layer(10, None)),
            attachments: vec![attach(1, name, 10)],
            group: group_row(20, members),
        },
    };
    assert!(session.execute_at(revision - 1, command("line-a", vec![uid(1)])).is_err());
    for invalid in [
        command("line-a", vec![uid(99)]),
        command("line-a", vec![uid(1), uid(99)]),
        command("line-a", vec![uid(1), uid(1)]),
        command("line-b", vec![uid(1)]),
    ] {
        assert!(session.execute_at(revision, invalid).is_err());
        assert_eq!(session.revision(), revision);
        assert_eq!(session.history_depths(), (1, 1));
        assert!(session.document_graph().is_none());
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
    }
    session.execute_at(revision, command("line-a", vec![uid(1)])).unwrap();
    assert_eq!(session.history_depths(), (2, 0));
}

#[test]
fn default_layer_color_promotes_all_existing_roots_one_undo_and_cold_replay() {
    use crate::brep::v2::primitives::create_box;
    let mut s = KernelSessionV2::new("layer-color").unwrap();
    let pose = RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap();
    let names: Vec<_> = (0..14).map(|i| format!("root-{i}")).collect();
    let bodies = names.iter().map(|name| create_box(BodyId(name.clone()), pose, 2., 1., 0.2).unwrap()).collect();
    s.import_bodies_atomic_at(0, bodies).unwrap();
    let before: Vec<_> = names.iter().map(|name| s.entity(&EntityIdV2(name.clone())).unwrap().clone()).collect();
    let mut default = layer(100, None);
    default.name = "Default".into();
    let rows: Vec<_> = names.iter().enumerate().map(|(i, name)| {
        let mut row = attach(i as u32 + 1, name, 100);
        row.name.clear();
        row
    }).collect();
    let rev = s.revision();
    let original = s.export_checkpoint_json().unwrap();
    let invalid = KernelCommandV2::DocumentEdit { edit: DocumentEditV2::BindAndColorLayer {
        provision: Some(default.clone()), new_layer: None, attachments: rows[..13].to_vec(), id: default.id.clone(), color: [34, 99, 195],
    }};
    assert!(s.execute_at(rev, invalid).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), original);
    run(&mut s, DocumentEditV2::BindAndColorLayer {
        provision: Some(default.clone()), new_layer: None, attachments: rows.clone(), id: default.id.clone(), color: [34, 99, 195],
    });
    let graph = s.document_graph().unwrap().clone();
    assert_eq!(graph.layers[0].color, [34, 99, 195, 0]);
    assert_eq!(graph.layers[0].plot_weight_mm, default.plot_weight_mm);
    assert_eq!(graph.objects, rows);
    assert_eq!(s.history_depths(), (2, 0));
    for (name, entity) in names.iter().zip(&before) {
        assert_eq!(s.entity(&EntityIdV2(name.clone())), Some(entity));
    }
    for compact in [false, true] {
        let export = |s: &KernelSessionV2| {
            (if compact { s.export_checkpoint_json_compact() } else { s.export_checkpoint_json() }).unwrap()
        };
        let bytes = export(&s);
        let mut cold = KernelSessionV2::import_checkpoint_json("color-cold", &bytes).unwrap();
        assert_eq!(export(&cold), bytes);
        assert_eq!(cold.document_graph(), Some(&graph));
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.document_graph().is_none());
        assert_eq!(cold.history_depths(), (1, 1));
        assert_eq!(cold.entities().count(), 14);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&graph));
        for (name, entity) in names.iter().zip(&before) {
            assert_eq!(cold.entity(&EntityIdV2(name.clone())), Some(entity));
        }
    }
}

#[test]
fn default_color_blank_and_partially_authored_named_graph_remain_editable() {
    let mut blank = KernelSessionV2::new("blank-color").unwrap();
    let mut default = layer(100, None);
    default.name = "Default".into();
    run(&mut blank, DocumentEditV2::BindAndColorLayer {
        provision: Some(default.clone()), new_layer: None, attachments: vec![], id: default.id.clone(), color: [34, 99, 195],
    });
    let bytes = blank.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("blank-cold", &bytes).unwrap();
    assert_eq!(cold.document_graph().unwrap().layers[0].color, [34, 99, 195, 0]);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.document_graph().is_none());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), blank.document_graph());

    let mut s = two_lines_for_binding();
    let named = layer(10, None);
    run(&mut s, DocumentEditV2::Initialize(named.clone()));
    let mut old_row = attach(1, "line-a", 10);
    old_row.mode = DocumentObjectModeV2::Locked;
    run(&mut s, DocumentEditV2::Attach(vec![old_row.clone()]));
    let prior = s.document_graph().unwrap().clone();
    let mut row = attach(2, "line-b", 100);
    row.name.clear();
    run(&mut s, DocumentEditV2::BindAndColorLayer {
        provision: Some(default.clone()), new_layer: None, attachments: vec![row], id: default.id.clone(), color: [34, 99, 195],
    });
    let graph = s.document_graph().unwrap().clone();
    assert_eq!(graph.layers[0], named);
    assert_eq!(graph.objects[0], old_row);
    assert_eq!(graph.layers[1].color, [34, 99, 195, 0]);
    let bytes = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("partially-authored-cold", &bytes).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&prior));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
}

#[test]
fn named_template_color_first_promotes_default_and_preserves_root_geometry() {
    let mut s = two_lines_for_binding();
    let mut default = layer(100, None);
    default.name = "Default".into();
    let mut target = layer(101, None);
    target.name = "Layer 01".into();
    target.visible = false;
    target.locked = true;
    let rows = ["line-a", "line-b"].into_iter().enumerate().map(|(i, name)| {
        let mut row = attach(i as u32 + 1, name, 100);
        row.name.clear();
        row
    }).collect();
    run(&mut s, DocumentEditV2::BindAndColorLayer {
        provision: Some(default.clone()), new_layer: Some(target.clone()), attachments: rows,
        id: target.id.clone(), color: [34, 99, 195],
    });
    let actual = s.document_graph().unwrap().clone();
    target.color = [34, 99, 195, 0];
    assert_eq!(actual.layers, vec![default.clone(), target.clone()]);
    assert!(actual.objects.iter().all(|row| row.layer == default.id));
    let bytes = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("named-color-cold", &bytes).unwrap();
    assert_eq!(cold.document_graph(), Some(&actual));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.document_graph().is_none());
    assert_eq!(cold.entities().count(), 2);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&actual));
}

#[test]
fn authored_named_color_preserves_existing_layer_plot_hierarchy_flags_and_object_material() {
    let mut s = two_lines_for_binding();
    let root = layer(100, None);
    let mut named = layer(101, Some(root.id.clone()));
    named.color = [8, 9, 10, 44];
    named.plot_color = [91, 92, 93, 4];
    named.expanded = false;
    named.visible = false;
    named.locked = true;
    run(&mut s, DocumentEditV2::Initialize(root.clone()));
    run(&mut s, DocumentEditV2::Layer(vec![LayerEditV2::Create { layer: named.clone() }]));
    let material = DocumentMaterialV2 {
        id: uid(200), name: "explicit-red".into(), face_bindings: vec![], plugin_id: None,
        ambient: [2,3,4,0], diffuse: [173, 77, 47, 0], emission: [0;4], specular:[0;4],
        reflection:[0;4], transparent:[0;4], ior:1.5, reflectivity:0.25, shine:12., transparency:0.125,
        shareable:true, disable_lighting:false, fresnel:true, reflection_glossiness:0.25,
        refraction_glossiness:0.5, fresnel_ior:1.54, render_material_id:None, use_texture_alpha:false,
    };
    run(&mut s, DocumentEditV2::CreateMaterial(material.clone()));
    let mut row = attach(1, "line-a", 101);
    row.material = Some(material.id.clone());
    row.material_source = DocumentMaterialSourceV2::Object;
    row.mode = DocumentObjectModeV2::Hidden;
    run(&mut s, DocumentEditV2::Attach(vec![row]));
    let prior = s.document_graph().unwrap().clone();
    run(&mut s, DocumentEditV2::Layer(vec![LayerEditV2::SetAppearance {
        id:named.id.clone(), color:[34,99,195,44], plot_color:named.plot_color,
        plot_weight_mm:named.plot_weight_mm, expanded:named.expanded,
    }]));
    let mut expected = prior.clone();
    expected.layers[1].color = [34,99,195,44];
    assert_eq!(s.document_graph(), Some(&expected));
    let bytes = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("named-color-cold", &bytes).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&prior));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
}

fn loose_block_row(i:u32,name:&str)->DocumentObjectV2 {
    let mut row=attach(i,name,10);
    row.name.clear();
    row
}
fn first_block(members:Vec<DocumentIdV2>,base:f64)->BlockEditV2 {
    let matrix=[[1.,0.,0.,base],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    let input=BlockInitialDefinitionV2 {
        definition:DocumentDefinitionV2{id:uid(20),name:"Selected Block".into(),
            description:String::new(),url:String::new(),url_tag:String::new(),units:4,metres_per_unit:1.,
            custom_unit_name:String::new(),members:members.clone()},
        model_objects:members,
        instance:DocumentInstanceV2{id:uid(21),name:"Selected Block".into(),definition:uid(20),
            owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,layer:uid(10),material:None,
            material_source:DocumentMaterialSourceV2::Layer,native_transform:matrix,metre_transform:matrix},
    };
    if base==0. {BlockEditV2::DefineWithInitialInstance(input)} else {BlockEditV2::DefineAtBaseWithInitialInstance(input)}
}
fn check_bound_block_cold(session:&KernelSessionV2,before:Option<&DocumentGraphV2>,
    geometry:&[(EntityIdV2,KernelEntityV2)],depth:usize) {
    let after=session.document_graph().unwrap();
    let expected_leaves=session.resolve_document_occurrence_leaves(&uid(21),8).unwrap();
    assert_eq!(session.history_depths(),(depth+1,0));
    for export in [KernelSessionV2::export_checkpoint_json,KernelSessionV2::export_checkpoint_json_compact] {
        let bytes=export(session).unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("bound-block-cold",&bytes).unwrap();
        assert_eq!(export(&cold).unwrap(),bytes);
        assert_eq!(cold.document_graph(),Some(after));
        assert_eq!(cold.resolve_document_occurrence_leaves(&uid(21),8).unwrap(),expected_leaves);
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert_eq!(cold.history_depths(),(depth,1));
        assert_eq!(cold.document_graph(),before);
        assert_eq!(cold.entities().count(),geometry.len());
        for (id,entity) in geometry {assert_eq!(cold.entity(id),Some(entity));}
        let undone=export(&cold).unwrap();
        let mut redo=KernelSessionV2::import_checkpoint_json("bound-block-redo",&undone).unwrap();
        assert_eq!(export(&redo).unwrap(),undone);
        redo.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(redo.history_depths(),(depth+1,0));
        assert_eq!(redo.document_graph(),Some(after));
        assert_eq!(redo.resolve_document_occurrence_leaves(&uid(21),8).unwrap(),expected_leaves);
    }
}

#[test]
fn first_bind_and_block_consumes_only_selected_loose_root_and_cold_replays() {
    let mut s=two_lines_for_binding();
    let geometry=s.entities().map(|(id,row)|(id.clone(),row.clone())).collect::<Vec<_>>();
    let mut root=layer(10,None);root.name="Default".into();
    run(&mut s,DocumentEditV2::BindAndBlock {initialize:Some(root.clone()),
        attachments:vec![loose_block_row(1,"line-a")],block:first_block(vec![uid(1)],1.)});
    let graph=s.document_graph().unwrap();
    assert_eq!(graph.layers,vec![root]);
    assert_eq!(graph.objects.len(),1);
    assert_eq!(graph.instances.len(),1);
    assert_eq!(graph.instances[0].metre_transform[0][3],1.);
    assert_eq!(graph.objects[0].id,uid(1));
    assert_eq!(graph.objects[0].owner,DocumentOwnerV2::Definition{id:uid(20)});
    assert_eq!(graph.objects[0].mode,DocumentObjectModeV2::DefinitionMember);
    let DocumentGeometryV2::DefinitionEntity{entity}=&graph.objects[0].geometry else {panic!("native definition line")};
    let KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..}=entity.as_ref() else {panic!("native line")};
    assert_eq!((*start,*end),(Vec3::new(-1.,0.,0.),Vec3::new(1.,0.,0.)));
    assert!(s.entity(&EntityIdV2("line-a".into())).is_none());
    assert_eq!(s.entity(&EntityIdV2("line-b".into())),Some(&geometry.iter().find(|(id,_)|id.0=="line-b").unwrap().1));
    check_bound_block_cold(&s,None,&geometry,2);
    // Removing the witness and its manifest cannot turn an initial, geometry-
    // consuming graph into an accepted metadata-only legacy mutation.
    let raw=s.export_checkpoint_json().unwrap();
    let mut stripped:serde_json::Value=serde_json::from_str(&raw).unwrap();
    stripped["edits"][2].as_object_mut().unwrap().remove("mixed_witness");
    stripped["witnessed"]=serde_json::json!([]);
    stripped["schema"]=serde_json::json!("tomo.session-history/4");
    assert!(KernelSessionV2::import_checkpoint_json("no-block-proof",&stripped.to_string()).is_err());
    let mut forged:serde_json::Value=serde_json::from_str(&raw).unwrap();
    let witness=&mut forged["edits"][2]["mixed_witness"]["operation"]["edit"]["edit"]["block"];
    witness["instance"]["native_transform"][0][3]=serde_json::json!(0.);
    witness["instance"]["metre_transform"][0][3]=serde_json::json!(0.);
    assert!(KernelSessionV2::import_checkpoint_json("wrong-block-datum",&forged.to_string()).is_err());
}

#[test]
fn bind_and_block_existing_authored_and_loose_roots_one_native_history() {
    let mut s=two_lines_for_binding();
    run(&mut s,DocumentEditV2::Initialize(layer(10,None)));
    run(&mut s,DocumentEditV2::Attach(vec![attach(1,"line-a",10)]));
    let prior=s.document_graph().unwrap().clone();
    let geometry=s.entities().map(|(id,row)|(id.clone(),row.clone())).collect::<Vec<_>>();
    run(&mut s,DocumentEditV2::BindAndBlock {initialize:None,
        attachments:vec![loose_block_row(2,"line-b")],block:first_block(vec![uid(1),uid(2)],0.)});
    assert!(s.entities().next().is_none());
    let graph=s.document_graph().unwrap();
    assert_eq!(graph.layers,prior.layers);
    assert_eq!(graph.definitions[0].members,vec![uid(1),uid(2)]);
    assert_eq!(graph.objects.iter().find(|o|o.id==uid(1)).unwrap().name,"line-a");
    check_bound_block_cold(&s,Some(&prior),&geometry,4);
}

#[test]
fn bind_and_block_failure_does_not_initialize_attach_or_discard_redo() {
    let mut s=two_lines_for_binding();
    s.execute(KernelCommandV2::Undo{}).unwrap();
    let before=s.export_checkpoint_json().unwrap();
    let rev=s.revision();
    let command=|attachments,block|KernelCommandV2::DocumentEdit{edit:DocumentEditV2::BindAndBlock{
        initialize:Some(layer(10,None)),attachments,block}};
    assert!(s.execute_at(rev-1,command(vec![loose_block_row(1,"line-a")],first_block(vec![uid(1)],0.))).is_err());
    for bad in [
        command(vec![loose_block_row(1,"line-a")],first_block(vec![uid(99)],0.)),
        command(vec![loose_block_row(1,"line-b")],first_block(vec![uid(1)],0.)),
        command(vec![loose_block_row(1,"line-a"),loose_block_row(2,"line-a")],first_block(vec![uid(1),uid(2)],0.)),
        command(vec![loose_block_row(1,"line-a")],BlockEditV2::Define{definition:match first_block(vec![uid(1)],0.){BlockEditV2::DefineWithInitialInstance(p)=>p.definition,_=>unreachable!()},model_objects:vec![uid(1)]}),
    ] {
        assert!(s.execute_at(rev,bad).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        assert_eq!(s.history_depths(),(1,1));
        assert!(s.document_graph().is_none());
    }
}

#[test]
fn first_bind_and_block_keeps_exact_brep_topology_and_mixed_native_line() {
    let mut s=two_lines_for_binding();
    let pose=RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap();
    let body=crate::brep::v2::primitives::create_box(BodyId("stock".into()),pose,4.,2.,3.).unwrap();
    let rev=s.revision();
    s.import_bodies_atomic_at(rev,vec![body.clone()]).unwrap();
    let geometry=s.entities().map(|(id,row)|(id.clone(),row.clone())).collect::<Vec<_>>();
    run(&mut s,DocumentEditV2::BindAndBlock{initialize:Some(layer(10,None)),
        attachments:vec![loose_block_row(1,"line-a"),loose_block_row(2,"stock")],
        block:first_block(vec![uid(1),uid(2)],1.)});
    let graph=s.document_graph().unwrap();
    let row=graph.objects.iter().find(|row|row.id==uid(2)).unwrap();
    let DocumentGeometryV2::DefinitionEntity{entity}=&row.geometry else {panic!("definition body")};
    let actual=entity.body().unwrap();
    assert_eq!(actual.placement.frame().origin,body.placement.frame().origin-Vec3::new(1.,0.,0.));
    assert_eq!(actual.vertices,body.vertices);
    assert_eq!(actual.edges,body.edges);
    assert_eq!(actual.faces,body.faces);
    assert_eq!(s.resolve_document_occurrence_leaves(&uid(21),8).unwrap().len(),2);
    assert!(s.entity(&EntityIdV2("line-b".into())).is_some());
    check_bound_block_cold(&s,None,&geometry,3);
}

#[test]
fn bind_and_block_rejects_hidden_or_locked_authored_source_and_layers_atomically() {
    for protect in [
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetVisibility{target:uid(1),visible:false}]),
        DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetLocked{target:uid(1),locked:true}]),
        DocumentEditV2::Layer(vec![LayerEditV2::SetVisibility{id:uid(10),visible:false}]),
        DocumentEditV2::Layer(vec![LayerEditV2::SetLocked{id:uid(10),locked:true}]),
    ] {
        let mut s=two_lines_for_binding();
        run(&mut s,DocumentEditV2::Initialize(layer(10,None)));
        run(&mut s,DocumentEditV2::Attach(vec![attach(1,"line-a",10)]));
        run(&mut s,protect);
        let before=s.export_checkpoint_json().unwrap();
        let rev=s.revision();
        assert!(s.execute_at(rev,KernelCommandV2::DocumentEdit{edit:DocumentEditV2::BindAndBlock{
            initialize:None,attachments:vec![loose_block_row(2,"line-b")],
            block:first_block(vec![uid(1),uid(2)],0.),
        }}).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        assert_eq!(s.history_depths(),(5,0));
        assert_eq!(s.entities().count(),2);
        assert_eq!(s.document_graph().unwrap().objects.len(),1);
    }
}
