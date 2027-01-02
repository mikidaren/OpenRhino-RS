use super::*;
use crate::brep::v2::session_document::{
    BlockEditV2, DocumentDefinitionV2, DocumentEditV2, DocumentLayerV2, DocumentMaterialSourceV2,
    GroupEditV2,
};

fn uid(i: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))
}
fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}
fn root(i: u32, name: &str) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: uid(i),
        name: name.into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: uid(10),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: id(name) },
    }
}
fn doc_edit(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    s.execute(KernelCommandV2::DocumentEdit { edit }).unwrap();
}
fn scene() -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("mixed-preview").unwrap();
    let line = |name: &str| KernelEntityV2::Curve {
        id: id(name),
        curve: Curve3D::Line {
            start: Vec3::zero(),
            end: Vec3::new(2., 0., 0.),
        },
    };
    s.import_entities_atomic_at(0, vec![line("linked"), line("member"), line("loose")])
        .unwrap();
    doc_edit(
        &mut s,
        DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(10),
            name: "buildings".into(),
            parent: None,
            material: None,
            color: [2, 3, 4, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.2,
            visible: true,
            locked: false,
            expanded: true,
        }),
    );
    doc_edit(
        &mut s,
        DocumentEditV2::Attach(vec![root(1, "linked"), root(2, "member")]),
    );
    doc_edit(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Define {
            definition: DocumentDefinitionV2 {
                id: uid(30),
                name: "line-definition".into(),
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 4,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![uid(2)],
            },
            model_objects: vec![uid(2)],
        }),
    );
    let m = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    doc_edit(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Insert {
            instance: DocumentInstanceV2 {
                id: uid(31),
                name: "occurrence".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: uid(30),
                layer: uid(10),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: m,
                metre_transform: m,
            },
        }),
    );
    doc_edit(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(40),
            name: "selection".into(),
            members: vec![uid(1), uid(31)],
        }),
    );
    s
}
fn preview(s: &mut KernelSessionV2, command: KernelCommandV2) -> (PreviewLeaseV2, KernelChangeV2) {
    let reply = s
        .execute(KernelCommandV2::Preview {
            owner: "batch-test".into(),
            base_revision: s.revision(),
            edit: Box::new(command),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = reply.output else {
        panic!("expected preview")
    };
    (lease, change)
}
#[test]
fn graph_batch_lease_candidate_and_receipt_are_atomic() {
    let mut s = scene();
    let raw = s.export_checkpoint_json().unwrap();
    let copy = KernelCommandV2::CopyBatch {
        copies: vec![
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("linked") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("fresh"),
                    object_id: Some(uid(51)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Instance { id: uid(31) },
                destination: BatchDestinationV2::Instance {
                    instance_id: uid(52),
                },
            },
        ],
        transform: Some(BatchTransformV2::Move {
            world_displacement: Vec3::new(0., 5., 0.),
        }),
    };
    let (lease, change) = preview(&mut s, copy.clone());
    assert!(change.document_changed);
    assert_eq!(change.document_upserted, vec![uid(51), uid(52)]);
    assert_eq!(change.upserted, vec![id("fresh")]);
    assert_eq!(s.document_graph().unwrap().instances.len(), 1);
    let draft = s.preview_document_graph(&lease).unwrap().unwrap();
    assert_eq!(draft.instances.len(), 2);
    assert_eq!(draft.instances[1].metre_transform[1][3], 5.);
    assert_eq!(draft.groups[0].members, vec![uid(1), uid(31)]);
    assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    s.execute(KernelCommandV2::CancelPreview {
        lease: lease.clone(),
    })
    .unwrap();
    assert!(s.preview_document_graph(&lease).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    let (lease, change2) = preview(&mut s, copy);
    assert_eq!(change, change2);
    let r = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    let KernelOutputV2::Edited { change: committed } = r.output else {
        panic!("expected commit")
    };
    assert_eq!(committed, change);
    let raw = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-l2", &raw).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), raw);
    let undo = cold.execute(KernelCommandV2::Undo {}).unwrap();
    let KernelOutputV2::Edited { change } = undo.output else {
        panic!("expected undo")
    };
    assert_eq!(change.document_removed, vec![uid(51), uid(52)]);
    assert_eq!(change.removed, vec![id("fresh")]);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), s.document_graph());
    let mut corrupt: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let last = corrupt["edits"].as_array_mut().unwrap().last_mut().unwrap();
    last["document"]["instances"][0]["name"] = "forged source metadata".into();
    assert!(KernelSessionV2::import_checkpoint_json("bad-batch", &corrupt.to_string()).is_err());
    let mut mixed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let last = mixed["edits"].as_array_mut().unwrap().last_mut().unwrap();
    last["document"]["instances"][0]["metre_transform"][0][3] = 1.0.into();
    last["document"]["instances"][0]["native_transform"][0][3] = 1.0.into();
    assert!(
        KernelSessionV2::import_checkpoint_json("mixed-family-forge", &mixed.to_string()).is_err()
    );
}

#[test]
fn non_dyadic_scale_reference_mixed_multimodal_batch_and_undo_redo() {
    let mut s = scene();
    let rotated = primitives::create_box(
        BodyId("rot".into()),
        RigidPlacement::try_from(tomo_geom::Plane {
            origin: Vec3::new(1., 2., 0.),
            x_axis: Vec3::new(0.6, 0.8, 0.),
            y_axis: Vec3::new(-0.8, 0.6, 0.),
            normal: Vec3::unit_z(),
        })
        .unwrap(),
        2.,
        3.,
        4.,
    )
    .unwrap();
    let rev = s.revision();
    s.import_entities_atomic_at(
        rev,
        vec![
            KernelEntityV2::Body { body: rotated },
            KernelEntityV2::Curve {
                id: id("ln"),
                curve: Curve3D::Line {
                    start: Vec3::new(0., 0., 0.),
                    end: Vec3::new(3., 1., 0.),
                },
            },
            KernelEntityV2::Curve {
                id: id("nrb"),
                curve: Curve3D::NurbsCurve {
                    curve: crate::NurbsCurve::new(
                        2,
                        vec![0., 0., 0., 1., 1., 1.],
                        vec![
                            crate::ControlPoint::new(Vec3::new(0., 0., 0.), 1.),
                            crate::ControlPoint::new(Vec3::new(1., 2., 0.), 0.5),
                            crate::ControlPoint::new(Vec3::new(2., 0., 0.), 1.),
                        ],
                        false,
                    )
                    .unwrap(),
                },
            },
            KernelEntityV2::Curve {
                id: id("circ"),
                curve: Curve3D::Circle {
                    frame: tomo_geom::Plane::xy(),
                    radius: 2.,
                },
            },
            KernelEntityV2::Curve {
                id: id("arc"),
                curve: Curve3D::Arc {
                    frame: tomo_geom::Plane::xy(),
                    radius: 2.,
                    angles: crate::brep::v2::ParameterRange { min: 0., max: 1.5 },
                },
            },
            KernelEntityV2::Point {
                id: id("pt"),
                point: Vec3::new(32.5, 4., 5.),
            },
        ],
    )
    .unwrap();

    let scale_op = BatchTransformV2::ScaleReference {
        world_pivot: Vec3::zero(),
        axes: [true, false, false],
        reference_length: 32.5,
        target_length: 58.1,
    };
    let targets = vec![
        BatchTargetV2::Entity { id: id("rot") },
        BatchTargetV2::Entity { id: id("ln") },
        BatchTargetV2::Entity { id: id("nrb") },
        BatchTargetV2::Entity { id: id("circ") },
        BatchTargetV2::Entity { id: id("arc") },
        BatchTargetV2::Entity { id: id("pt") },
        BatchTargetV2::Instance { id: uid(31) },
    ];
    let before_graph = s.document_graph().cloned().unwrap();
    let rev_before = s.revision();
    s.execute(KernelCommandV2::TransformBatch {
        targets,
        transform: scale_op.clone(),
    })
    .unwrap();
    assert_eq!(s.revision(), rev_before + 1);
    let inst = s
        .document_graph()
        .unwrap()
        .instances
        .iter()
        .find(|i| i.id == uid(31))
        .unwrap();
    assert!((inst.metre_transform[0][0] - (58.1 / 32.5)).abs() < 1e-9);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.document_graph().unwrap(), &before_graph);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    let inst = s
        .document_graph()
        .unwrap()
        .instances
        .iter()
        .find(|i| i.id == uid(31))
        .unwrap();
    assert!((inst.metre_transform[0][0] - (58.1 / 32.5)).abs() < 1e-9);

    let copy_res = s.execute(KernelCommandV2::CopyBatch {
        copies: vec![
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("ln") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("ln_copy"),
                    object_id: None,
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("pt") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("pt_copy"),
                    object_id: None,
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Instance { id: uid(31) },
                destination: BatchDestinationV2::Instance {
                    instance_id: uid(99),
                },
            },
        ],
        transform: Some(scale_op),
    });
    assert!(copy_res.is_ok(), "copy_batch failed: {copy_res:?}");
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(KernelCommandV2::Redo {}).unwrap();
}

#[test]
fn copy_batch_preserves_single_multi_nested_groups_and_non_dyadic_rotate() {
    let mut s = scene();
    let box_a = primitives::create_box(
        BodyId("box_a".into()),
        RigidPlacement::try_from(tomo_geom::Plane {
            origin: Vec3::new(0.1, 0.2, 0.),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        })
        .unwrap(),
        1.,
        1.,
        1.,
    )
    .unwrap();
    let box_b = primitives::create_box(
        BodyId("box_b".into()),
        RigidPlacement::try_from(tomo_geom::Plane {
            origin: Vec3::new(5.3, 2.7, 0.),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        })
        .unwrap(),
        1.,
        1.,
        1.,
    )
    .unwrap();
    let rev = s.revision();
    s.import_entities_atomic_at(
        rev,
        vec![
            KernelEntityV2::Body { body: box_a },
            KernelEntityV2::Body { body: box_b },
        ],
    )
    .unwrap();
    doc_edit(
        &mut s,
        DocumentEditV2::Attach(vec![root(101, "box_a"), root(102, "box_b")]),
    );
    // Group A contains box_a + linked line + block instance (uid 31).
    // Group 40 already contains [uid(1), uid(31)]; create a new outer group B containing group 40 + box_a,
    // and a separate group C containing box_b + box_b? Use two disjoint groups:
    //   Group 1 (uid 40): [uid(1) linked, uid(31) instance]
    //   Group 2 (uid 110): [uid(101) box_a, uid(102) box_b]
    doc_edit(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(110),
            name: "Group 01".into(),
            members: vec![uid(101), uid(102)],
        }),
    );
    let initial_groups = s.document_graph().unwrap().groups.len();
    assert_eq!(initial_groups, 2);

    // 1. Copy BOTH groups together with 90-degree cardinal rotation about a non-dyadic pivot!
    let copy_rot90 = KernelCommandV2::CopyBatch {
        copies: vec![
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("linked") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("linked_r90"),
                    object_id: Some(uid(201)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Instance { id: uid(31) },
                destination: BatchDestinationV2::Instance {
                    instance_id: uid(202),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("box_a") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("box_a_r90"),
                    object_id: Some(uid(203)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("box_b") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("box_b_r90"),
                    object_id: Some(uid(204)),
                },
            },
        ],
        transform: Some(BatchTransformV2::Rotate {
            world_pivot: Vec3::new(2.65, 1.35, 0.0),
            world_axis: Vec3::unit_z(),
            quarter_turns: 1,
        }),
    };
    s.execute(copy_rot90).unwrap();
    let after_r90 = s.document_graph().unwrap();
    assert_eq!(after_r90.groups.len(), 4);
    assert!(after_r90.groups.iter().any(|g| g.members == vec![uid(201), uid(202)]));
    assert!(after_r90.groups.iter().any(|g| g.members == vec![uid(203), uid(204)]));
    let cloned_inner = after_r90
        .groups
        .iter()
        .find(|g| g.members == vec![uid(201), uid(202)])
        .unwrap()
        .id
        .clone();

    // Verify cold replay + undo/redo round-trip.
    let raw = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-group-copy", &raw).unwrap();
    assert_eq!(cold.document_graph().unwrap().groups.len(), 4);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph().unwrap().groups.len(), 2);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph().unwrap().groups.len(), 4);

    // 2. Copy BOTH groups with arbitrary RotateAngle (37°) about a non-dyadic pivot!
    let copy_rot37 = KernelCommandV2::CopyBatch {
        copies: vec![
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("linked") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("linked_r37"),
                    object_id: Some(uid(301)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Instance { id: uid(31) },
                destination: BatchDestinationV2::Instance {
                    instance_id: uid(302),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("box_a") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("box_a_r37"),
                    object_id: Some(uid(303)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("box_b") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("box_b_r37"),
                    object_id: Some(uid(304)),
                },
            },
        ],
        transform: Some(BatchTransformV2::RotateAngle {
            world_pivot: Vec3::new(2.65, 1.35, 0.0),
            world_axis: Vec3::unit_z(),
            radians: 37f64.to_radians(),
        }),
    };
    s.execute(copy_rot37).unwrap();
    let after_r37 = s.document_graph().unwrap();
    assert_eq!(after_r37.groups.len(), 6);
    assert!(after_r37.groups.iter().any(|g| g.members == vec![uid(301), uid(302)]));
    assert!(after_r37.groups.iter().any(|g| g.members == vec![uid(303), uid(304)]));

    // 3. ArrayBatch clones a separate group per station!
    let arr = KernelCommandV2::ArrayBatch {
        targets: vec![
            BatchTargetV2::Entity { id: id("box_a") },
            BatchTargetV2::Entity { id: id("box_b") },
        ],
        pattern: BatchArrayPatternV2::Linear {
            world_step: Vec3::new(10., 0., 0.),
            copies: 2,
        },
        outputs: vec![
            BatchDestinationV2::Entity {
                entity_id: id("arr_a1"),
                object_id: Some(uid(401)),
            },
            BatchDestinationV2::Entity {
                entity_id: id("arr_b1"),
                object_id: Some(uid(402)),
            },
            BatchDestinationV2::Entity {
                entity_id: id("arr_a2"),
                object_id: Some(uid(403)),
            },
            BatchDestinationV2::Entity {
                entity_id: id("arr_b2"),
                object_id: Some(uid(404)),
            },
        ],
    };
    s.execute(arr).unwrap();
    let after_arr = s.document_graph().unwrap();
    assert_eq!(after_arr.groups.len(), 8);
    assert!(after_arr.groups.iter().any(|g| g.members == vec![uid(401), uid(402)]));
    assert!(after_arr.groups.iter().any(|g| g.members == vec![uid(403), uid(404)]));

    // 4. Nested groups clone preserving hierarchy!
    doc_edit(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(500),
            name: "Outer".into(),
            members: vec![cloned_inner.clone(), uid(203)],
        }),
    );
    let copy_nested = KernelCommandV2::CopyBatch {
        copies: vec![
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("linked_r90") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("n_linked"),
                    object_id: Some(uid(501)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Instance { id: uid(202) },
                destination: BatchDestinationV2::Instance {
                    instance_id: uid(502),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("box_a_r90") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("n_box"),
                    object_id: Some(uid(503)),
                },
            },
        ],
        transform: Some(BatchTransformV2::Move {
            world_displacement: Vec3::new(0., 20., 0.),
        }),
    };
    s.execute(copy_nested).unwrap();
    let after_nested = s.document_graph().unwrap();
    let new_inner = after_nested
        .groups
        .iter()
        .find(|g| g.members == vec![uid(501), uid(502)])
        .expect("inner nested group cloned");
    assert!(
        after_nested
            .groups
            .iter()
            .any(|g| g.members == vec![new_inner.id.clone(), uid(503)]),
        "outer nested group cloned pointing to new inner group"
    );
}

#[test]
fn staged_translations_keep_linked_roots_loose_geometry_and_occurrences_distinct() {
    let mut s=scene();
    let base=s.revision();
    let targets=vec![
        BatchTargetV2::Entity{id:id("linked")},
        BatchTargetV2::Entity{id:id("loose")},
        BatchTargetV2::Instance{id:uid(31)},
    ];
    let mut outputs=Vec::new();
    for i in 0..2 {
        outputs.push(BatchDestinationV2::Entity{entity_id:id(&format!("linked-{i}")),object_id:Some(uid(80+3*i))});
        outputs.push(BatchDestinationV2::Entity{entity_id:id(&format!("loose-{i}")),object_id:None});
        outputs.push(BatchDestinationV2::Instance{instance_id:uid(82+3*i)});
    }
    let r=s.execute_copy_batch_summary_at(base,KernelCommandV2::ArrayBatch {
        targets,pattern:BatchArrayPatternV2::Translations {
            world_displacements:vec![Vec3::new(0.,5.,0.),Vec3::new(0.,9.,0.)],
        },outputs,
    }).unwrap();
    assert_eq!(r.revision,base+1);
    let graph=s.document_graph().unwrap();
    assert_eq!(graph.instances.len(),3);
    assert!(graph.objects.iter().any(|row|row.id==uid(80)));
    assert!(!graph.objects.iter().any(|row|matches!(&row.geometry,
        DocumentGeometryV2::SessionEntity{id} if id.0.starts_with("loose-"))));
    assert!(s.entity(&id("loose-1")).is_some());
    let saved=s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("mixed-translation-cold",&saved).unwrap();
    assert_eq!(cold.document_graph(),s.document_graph());
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert!(cold.entity(&id("loose-1")).is_none());
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert!(cold.entity(&id("loose-1")).is_some());
}
