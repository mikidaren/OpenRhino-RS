//! Real mixed scene acceptance through the typed transactional session entry.
use super::super::{
    command::KernelStepSchemaV2,
    session_document::{
        DocumentDefinitionV2, DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGroupV2,
        DocumentIdV2, DocumentInstanceV2, DocumentLayerV2, DocumentMaterialSourceV2,
        DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    },
};
use super::session_batch_types::*;
use super::*;
use tomo_geom::Plane;

fn did(n: u64) -> DocumentIdV2 {
    DocumentIdV2(format!("10223344-5566-4788-899a-{n:012x}"))
}
fn eid(s: impl Into<String>) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn entity(s: impl Into<String>) -> BatchTargetV2 {
    BatchTargetV2::Entity { id: eid(s) }
}
fn instance(n: u64) -> BatchTargetV2 {
    BatchTargetV2::Instance { id: did(n) }
}
fn destination(s: impl Into<String>, n: u64) -> BatchDestinationV2 {
    BatchDestinationV2::Entity {
        entity_id: eid(s),
        object_id: Some(did(n)),
    }
}
fn instance_destination(n: u64) -> BatchDestinationV2 {
    BatchDestinationV2::Instance {
        instance_id: did(n),
    }
}
fn line(s: impl Into<String>, start: Vec3, end: Vec3) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: eid(s),
        curve: Curve3D::Line { start, end },
    }
}
fn matrix(x: f64, y: f64, z: f64) -> [[f64; 4]; 4] {
    [
        [1., 0., 0., x],
        [0., 1., 0., y],
        [0., 0., 1., z],
        [0., 0., 0., 1.],
    ]
}
fn occurrence(
    n: u64,
    owner: DocumentOwnerV2,
    target: u64,
    pose: [[f64; 4]; 4],
) -> DocumentInstanceV2 {
    let mode = if matches!(owner, DocumentOwnerV2::Model) {
        DocumentObjectModeV2::Normal
    } else {
        DocumentObjectModeV2::DefinitionMember
    };
    DocumentInstanceV2 {
        id: did(n),
        name: format!("occ-{n}"),
        owner,
        mode,
        definition: did(target),
        layer: did(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: pose,
        metre_transform: pose,
    }
}
fn layer() -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: did(1),
        name: "batch models".into(),
        parent: None,
        material: None,
        color: [12, 34, 56, 0],
        plot_color: [0, 0, 0, 0],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn scene() -> (KernelSessionV2, Vec<BatchTargetV2>) {
    let mut objects = vec![];
    let mut entities = vec![];
    let mut targets = vec![];
    for i in 0..80 {
        let id = format!("b{i:03}");
        let pose = RigidPlacement::try_from(Plane {
            origin: Vec3::new(i as f64 * 8., 0., 0.),
            ..Plane::xy()
        })
        .unwrap();
        let b = primitives::create_box(BodyId(id.clone()), pose, 2., 3., 4.).unwrap();
        entities.push(KernelEntityV2::Body { body: b });
        objects.push(DocumentObjectV2 {
            id: did(100 + i),
            name: id.clone(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: did(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: eid(&id) },
        });
        targets.push(entity(id));
    }
    for i in 0..80 {
        let id = format!("c{i:03}");
        let p = Vec3::new(i as f64 * 8., 20., 0.);
        entities.push(line(&id, p, p + Vec3::new(2., 0., 0.)));
        objects.push(DocumentObjectV2 {
            id: did(200 + i),
            name: id.clone(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: did(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: eid(&id) },
        });
        targets.push(entity(id));
    }
    objects.push(DocumentObjectV2 {
        id: did(20),
        name: "definition line".into(),
        owner: DocumentOwnerV2::Definition { id: did(10) },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: did(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Parent,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: line("embedded", Vec3::zero(), Vec3::new(2., 0., 0.)).into(),
        },
    });
    let mut instances = vec![occurrence(
        21,
        DocumentOwnerV2::Definition { id: did(11) },
        10,
        matrix(0., 2., 0.),
    )];
    for i in 0..40 {
        instances.push(occurrence(
            300 + i,
            DocumentOwnerV2::Model,
            11,
            matrix(i as f64 * 8., 40., 0.),
        ));
        targets.push(instance(300 + i));
    }
    let def = |n: u64, member: u64| DocumentDefinitionV2 {
        id: did(n),
        name: format!("block {n}"),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![did(member)],
    };
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer()],
        materials: vec![],
        groups: vec![DocumentGroupV2 {
            id: did(2),
            name: "mixed roots".into(),
            members: vec![did(100), did(200), did(300)],
        }],
        definitions: vec![def(10, 20), def(11, 21)],
        objects,
        instances,
    };
    let mut s = KernelSessionV2::new("l2-mixed").unwrap();
    s.import_document_atomic_at(0, graph, entities).unwrap();
    assert_eq!(targets.len(), 200);
    (s, targets)
}
fn snapshot(s: &KernelSessionV2) -> (Vec<(EntityIdV2, KernelEntityV2)>, DocumentGraphV2) {
    (
        s.entities()
            .map(|(id, e)| (id.clone(), e.clone()))
            .collect(),
        s.document_graph().unwrap().clone(),
    )
}
fn edited(s: &mut KernelSessionV2, c: KernelCommandV2) -> KernelChangeV2 {
    let revision = s.revision();
    let r = s.execute_at(revision, c).unwrap();
    assert_eq!(r.revision, revision + 1);
    let KernelOutputV2::Edited { change } = r.output else {
        panic!("expected actual edit")
    };
    change
}
fn assert_line(s: &KernelSessionV2, name: &str, start: Vec3, end: Vec3) {
    assert_eq!(s.entity(&eid(name)), Some(&line(name, start, end)));
}
fn verify_copy_body(
    s: &KernelSessionV2,
    name: &str,
    origin: Vec3,
    source: &BTreeSet<(BodyId, TopologyId)>,
) {
    let body = s.body(&eid(name)).unwrap();
    assert_eq!(body.placement.frame().origin, origin);
    assert_eq!(measure::measure(body).unwrap().volume, 24.);
    let refs = topology_refs(body);
    assert_eq!(refs.len(), source.len());
    assert!(refs.is_disjoint(source));
    let source_ids: BTreeSet<_> = source.iter().map(|(_, id)| id).collect();
    assert!(refs.iter().all(|(_, id)| !source_ids.contains(id)));
}
#[test]
fn l2_actual_200_mixed_selection_transform_copy_array_remove_cold_history() {
    let (mut s, selection) = scene();
    let mut states = vec![snapshot(&s)];
    let source_refs = topology_refs(s.body(&eid("b000")).unwrap());
    let body_count = source_refs.len();
    let original_definitions = s.document_graph().unwrap().definitions.clone();
    let original_group = s.document_graph().unwrap().groups.clone();
    let original_leaf = s
        .document_graph()
        .unwrap()
        .objects
        .iter()
        .find(|o| o.id == did(20))
        .unwrap()
        .clone();
    let change = edited(
        &mut s,
        KernelCommandV2::TransformBatch {
            targets: selection.clone(),
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::new(10., 20., 3.),
            },
        },
    );
    assert_eq!(change.upserted.len(), 160);
    assert!(change.document_changed);
    assert_eq!(change.topology.preserved.len(), 80 * body_count);
    assert!(change.topology.created.is_empty() && change.topology.deleted.is_empty());
    states.push(snapshot(&s));
    let change = edited(
        &mut s,
        KernelCommandV2::TransformBatch {
            targets: selection.clone(),
            transform: BatchTransformV2::Rotate {
                world_pivot: Vec3::zero(),
                world_axis: Vec3::unit_z(),
                quarter_turns: 1,
            },
        },
    );
    assert_eq!(change.upserted.len(), 160);
    assert!(change.document_changed);
    assert_eq!(change.topology.preserved.len(), 80 * body_count);
    states.push(snapshot(&s));
    // Independently expected world values for every selected object/occurrence.
    for i in 0..80 {
        let b = s.body(&eid(format!("b{i:03}"))).unwrap();
        assert_eq!(
            b.placement.frame().origin,
            Vec3::new(-20., 8. * i as f64 + 10., 3.)
        );
        assert_eq!(b.placement.frame().x_axis, Vec3::unit_y());
        assert_eq!(b.placement.frame().y_axis, -Vec3::unit_x());
        assert_eq!(measure::measure(b).unwrap().volume, 24.);
        assert_line(
            &s,
            &format!("c{i:03}"),
            Vec3::new(-40., 8. * i as f64 + 10., 3.),
            Vec3::new(-40., 8. * i as f64 + 12., 3.),
        );
    }
    for i in 0..40 {
        let leaves = s
            .resolve_document_occurrence_leaves(&did(300 + i), 4)
            .unwrap();
        assert_eq!(leaves.len(), 1);
        assert_eq!(leaves[0].instance_path, vec![did(300 + i), did(21)]);
        assert_eq!(
            leaves[0].definition_to_world,
            [
                [0., -1., 0., -62.],
                [1., 0., 0., 8. * i as f64 + 10.],
                [0., 0., 1., 3.],
                [0., 0., 0., 1.]
            ]
        );
    }
    assert_eq!(topology_refs(s.body(&eid("b000")).unwrap()), source_refs);
    let sources = vec![entity("b000"), entity("c000"), instance(300)];
    let copies = vec![
        BatchCopyV2 {
            source: sources[0].clone(),
            destination: destination("copy-b", 500),
        },
        BatchCopyV2 {
            source: sources[1].clone(),
            destination: destination("copy-c", 501),
        },
        BatchCopyV2 {
            source: sources[2].clone(),
            destination: instance_destination(502),
        },
    ];
    let change = edited(
        &mut s,
        KernelCommandV2::CopyBatch {
            copies,
            transform: Some(BatchTransformV2::Move {
                world_displacement: Vec3::new(100., 0., 0.),
            }),
        },
    );
    assert_eq!(change.upserted.len(), 2);
    assert!(change.document_changed);
    assert_eq!(change.topology.created.len(), body_count);
    assert!(change.topology.preserved.is_empty());
    verify_copy_body(&s, "copy-b", Vec3::new(80., 10., 3.), &source_refs);
    assert_line(
        &s,
        "copy-c",
        Vec3::new(60., 10., 3.),
        Vec3::new(60., 12., 3.),
    );
    assert_eq!(
        s.resolve_document_occurrence_leaves(&did(502), 4).unwrap()[0].definition_to_world[0][3],
        38.
    );
    states.push(snapshot(&s));
    let outputs = vec![
        destination("a1-b", 510),
        destination("a1-c", 511),
        instance_destination(512),
        destination("a2-b", 520),
        destination("a2-c", 521),
        instance_destination(522),
    ];
    let change = edited(
        &mut s,
        KernelCommandV2::ArrayBatch {
            targets: sources.clone(),
            pattern: BatchArrayPatternV2::Linear {
                world_step: Vec3::new(0., 4., 0.),
                copies: 2,
            },
            outputs,
        },
    );
    assert_eq!(change.upserted.len(), 4);
    assert_eq!(change.topology.created.len(), 2 * body_count);
    for (station, n) in [(1, 512), (2, 522)] {
        verify_copy_body(
            &s,
            &format!("a{station}-b"),
            Vec3::new(-20., 10. + 4. * station as f64, 3.),
            &source_refs,
        );
        assert_line(
            &s,
            &format!("a{station}-c"),
            Vec3::new(-40., 10. + 4. * station as f64, 3.),
            Vec3::new(-40., 12. + 4. * station as f64, 3.),
        );
        let leaves = s.resolve_document_occurrence_leaves(&did(n), 4).unwrap();
        assert_eq!(
            leaves[0].definition_to_world[1][3],
            10. + 4. * station as f64
        );
    }
    let groups = &s.document_graph().unwrap().groups;
    assert_eq!(groups[0], original_group[0]);
    assert_eq!(groups.len(), 4);
    assert_eq!(groups[1].members, vec![did(500), did(501), did(502)]);
    assert_eq!(groups[2].members, vec![did(510), did(511), did(512)]);
    assert_eq!(groups[3].members, vec![did(520), did(521), did(522)]);
    states.push(snapshot(&s));
    let change = edited(
        &mut s,
        KernelCommandV2::RemoveBatch {
            targets: vec![entity("copy-b"), entity("copy-c"), instance(502)],
        },
    );
    assert_eq!(change.removed.len(), 2);
    assert_eq!(change.topology.deleted.len(), body_count);
    assert!(s.entity(&eid("copy-b")).is_none() && s.entity(&eid("copy-c")).is_none());
    assert!(s
        .document_graph()
        .unwrap()
        .instances
        .iter()
        .all(|i| i.id != did(502)));
    let graph = s.document_graph().unwrap();
    assert_eq!(graph.groups[0], original_group[0]);
    assert_eq!(graph.groups.len(), 4);
    assert!(graph.groups[1].members.is_empty());
    assert_eq!(graph.groups[2].members, vec![did(510), did(511), did(512)]);
    assert_eq!(graph.groups[3].members, vec![did(520), did(521), did(522)]);
    assert_eq!(graph.definitions, original_definitions);
    assert_eq!(
        graph.objects.iter().find(|o| o.id == did(20)),
        Some(&original_leaf)
    );
    assert_eq!(s.entities().count(), 164);
    states.push(snapshot(&s));

    // Actual product command STEP exit, independent readback outside Rust.
    let before = s.export_checkpoint_json().unwrap();
    for (body, suffix) in [("b000", "source"), ("a2-b", "array-station2")] {
        for (schema, tag) in [
            (KernelStepSchemaV2::Ap214, "ap214"),
            (KernelStepSchemaV2::Ap242, "ap242"),
        ] {
            let out = s
                .execute(KernelCommandV2::ExportStep {
                    entity: eid(body),
                    schema,
                })
                .unwrap();
            let KernelOutputV2::Step { text } = out.output else {
                panic!("expected native STEP")
            };
            let read = step_io::read_step(&text).unwrap();
            assert_eq!(measure::measure(&read).unwrap().volume, 24.);
            if let Ok(dir) = std::env::var("TOMO_L2_BATCH_OUT") {
                let dir = std::path::Path::new(&dir);
                std::fs::write(dir.join(format!("l2-{suffix}-{tag}.step")), text).unwrap();
            }
        }
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut cold = KernelSessionV2::import_checkpoint_json("l2-cold-history", &before).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), before);
    for state in states[..states.len() - 1].iter().rev() {
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(&snapshot(&cold), state);
    }
    assert_eq!(cold.history_depths(), (1, 5));
    let undo_checkpoint = cold.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("l2-cold-redo", &undo_checkpoint).unwrap();
    for state in &states[1..] {
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(&snapshot(&cold), state);
    }
    assert_eq!(cold.history_depths(), (6, 0));
}

#[test]
fn l2_actual_mixed_batch_late_failures_atomic_and_document_id_admission() {
    let (mut s, _) = scene();
    let before = s.export_checkpoint_json().unwrap();
    let revisions = s.revision();
    let assert_atomic = |s: &mut KernelSessionV2, c: KernelCommandV2| {
        assert!(s.execute(c).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(s.revision(), revisions);
    };
    // First body starts x=0: this dyadic translation is representable for
    // its origin. Second starts x=8 and adding it loses the exact step.
    // Whole transaction must still refuse.
    assert_atomic(
        &mut s,
        KernelCommandV2::TransformBatch {
            targets: vec![entity("b000"), entity("b001")],
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::new(2f64.powi(-55), 0., 0.),
            },
        },
    );
    assert_atomic(
        &mut s,
        KernelCommandV2::TransformBatch {
            targets: vec![entity("c000"), instance(300), entity("missing")],
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::unit_x(),
            },
        },
    );
    assert_atomic(
        &mut s,
        KernelCommandV2::TransformBatch {
            targets: vec![entity("b000"), entity("b000")],
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::unit_x(),
            },
        },
    );
    let valid_copy = BatchCopyV2 {
        source: entity("b000"),
        destination: destination("fresh-b", 600),
    };
    assert_atomic(
        &mut s,
        KernelCommandV2::CopyBatch {
            copies: vec![
                valid_copy.clone(),
                BatchCopyV2 {
                    source: entity("c000"),
                    destination: BatchDestinationV2::Entity {
                        entity_id: eid("fresh-c"),
                        object_id: None,
                    },
                },
            ],
            transform: None,
        },
    );
    assert_atomic(
        &mut s,
        KernelCommandV2::CopyBatch {
            copies: vec![
                valid_copy.clone(),
                BatchCopyV2 {
                    source: instance(300),
                    destination: destination("wrong-kind", 601),
                },
            ],
            transform: None,
        },
    );
    assert_atomic(
        &mut s,
        KernelCommandV2::CopyBatch {
            copies: vec![
                valid_copy.clone(),
                BatchCopyV2 {
                    source: entity("c000"),
                    destination: destination("fresh-c", 600),
                },
            ],
            transform: None,
        },
    );
    assert_atomic(
        &mut s,
        KernelCommandV2::ArrayBatch {
            targets: vec![entity("b000"), instance(300)],
            pattern: BatchArrayPatternV2::Linear {
                world_step: Vec3::unit_x(),
                copies: 2,
            },
            outputs: vec![
                destination("fresh-b", 600),
                instance_destination(602),
                destination("later", 603),
            ],
        },
    );
    let cmd = KernelCommandV2::CopyBatch {
        copies: vec![
            valid_copy,
            BatchCopyV2 {
                source: entity("c000"),
                destination: destination("fresh-c", 601),
            },
            BatchCopyV2 {
                source: instance(300),
                destination: instance_destination(602),
            },
        ],
        transform: None,
    };
    assert!(s.execute_at(revisions - 1, cmd.clone()).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    // The exact explicit IDs from failed batches remain available.
    edited(&mut s, cmd);
    let graph = s.document_graph().unwrap();
    assert!(graph.objects.iter().any(|o| o.id == did(600)));
    assert!(graph.objects.iter().any(|o| o.id == did(601)));
    assert!(graph.instances.iter().any(|i| i.id == did(602)));
    assert_eq!(graph.groups[0].members, vec![did(100), did(200), did(300)]);
    let post = snapshot(&s);
    let post_checkpoint = s.export_checkpoint_json().unwrap();
    let change = edited(
        &mut s,
        KernelCommandV2::RemoveBatch {
            targets: vec![entity("c000")],
        },
    );
    assert_eq!(change.removed, vec![eid("c000")]);
    assert_eq!(
        s.document_graph().unwrap().groups[0].members,
        vec![did(100), did(300)]
    );
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&s), post);
    let cold = KernelSessionV2::import_checkpoint_json("l2-copy-cold", &post_checkpoint).unwrap();
    assert_eq!(snapshot(&cold), post);
}

#[test]
fn authored_nonuniform_copy_accepts_real_mouse_residual_and_undoes_all_stations_atomically() {
    let (mut s, _) = scene();
    let sources = vec![entity("b002"), entity("b003")];
    edited(&mut s, KernelCommandV2::TransformBatch {
        targets: sources.clone(),
        transform: BatchTransformV2::Move { world_displacement: Vec3::new(0.6, 0., 0.) },
    });
    let before = snapshot(&s);
    let depth = s.history_depths().0;
    let displacements = vec![
        Vec3::new(1.7763568394002505e-15, 4.499999696343544, 0.),
        Vec3::new(5.999997535726322, 7.500000008755503, 0.),
    ];
    let change = edited(&mut s, KernelCommandV2::ArrayBatch {
        targets: sources,
        pattern: BatchArrayPatternV2::Translations { world_displacements: displacements.clone() },
        outputs: vec![destination("mouse-copy-1a", 700), destination("mouse-copy-1b", 701),
                      destination("mouse-copy-2a", 702), destination("mouse-copy-2b", 703)],
    });
    assert_eq!(change.upserted.len(), 4);
    assert!(change.document_changed);
    assert_eq!(s.history_depths().0, depth + 1);
    for (station, a, b) in [(0,"mouse-copy-1a","mouse-copy-1b"),(1,"mouse-copy-2a","mouse-copy-2b")] {
        for (src, dst) in [("b002",a),("b003",b)] {
            let source = s.body(&eid(src)).unwrap();
            let copy = s.body(&eid(dst)).unwrap();
            assert_eq!(copy.placement.frame().origin, source.placement.frame().origin + displacements[station]);
            assert_eq!(measure::measure(copy).unwrap().volume, 24.);
            assert!(topology_refs(copy).iter().all(|r| !topology_refs(source).contains(r)));
        }
    }
    let after = snapshot(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&s), before);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&s), after);
}
