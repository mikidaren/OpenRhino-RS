use super::*;
fn u(i: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-4000-8000-{i:012x}"))
}
fn e(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn graph() -> DocumentGraphV2 {
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: u(1),
            name: "Layer".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![DocumentObjectV2 {
            id: u(2),
            name: "Original".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: u(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: e("stock") },
        }],
        instances: vec![],
    }
}
fn definition(i: u32, members: Vec<DocumentIdV2>) -> DocumentDefinitionV2 {
    DocumentDefinitionV2 {
        id: u(i),
        name: format!("Definition {i}"),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 0,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members,
    }
}
fn instance(i: u32, target: u32, sign: f64, x: f64) -> DocumentInstanceV2 {
    let m = [
        [sign, 0., 0., x],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    DocumentInstanceV2 {
        id: u(i),
        name: format!("Instance {i}"),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        definition: u(target),
        layer: u(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: m,
        metre_transform: m,
    }
}
fn stock() -> KernelEntityV2 {
    KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId("stock".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.,
            3.,
            4.,
        )
        .unwrap(),
    }
}
fn open(g: DocumentGraphV2, entities: Vec<KernelEntityV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("blocks").unwrap();
    s.import_document_atomic_at(0, g, entities).unwrap();
    s
}
#[test]
fn staged_define_insert_linked_edit_reflection_and_atomic_refusal() {
    let mut g = graph();
    let original = stock();
    let s = open(g.clone(), vec![original.clone()]);
    let before = s.export_checkpoint_json().unwrap();
    let d = prepare_block_edit(
        &s,
        &mut g,
        BlockEditV2::Define {
            definition: definition(3, vec![u(2)]),
            model_objects: vec![u(2)],
        },
    )
    .unwrap();
    assert_eq!(d.removed, vec![e("stock")]);
    assert!(d.added.is_empty());
    assert_eq!(
        g.objects[0].geometry,
        DocumentGeometryV2::DefinitionEntity {
            entity: original.clone()
        }
    );
    assert_eq!(before, s.export_checkpoint_json().unwrap());
    let a = open(g.clone(), vec![]);
    prepare_block_edit(
        &a,
        &mut g,
        BlockEditV2::Insert {
            instance: instance(4, 3, -1., 10.),
        },
    )
    .unwrap();
    prepare_block_edit(
        &a,
        &mut g,
        BlockEditV2::Insert {
            instance: instance(5, 3, 1., 20.),
        },
    )
    .unwrap();
    let b = open(g.clone(), vec![]);
    let replacement = KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId("stock".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            4.,
            3.,
            4.,
        )
        .unwrap(),
    };
    prepare_block_edit(
        &b,
        &mut g,
        BlockEditV2::EditGeometry {
            definition: u(3),
            object: u(2),
            replacement: replacement.clone(),
        },
    )
    .unwrap();
    let c = open(g.clone(), vec![]);
    assert_eq!(
        c.resolve_document_occurrence_leaves(&u(4), 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        c.resolve_document_occurrence_leaves(&u(5), 10)
            .unwrap()
            .len(),
        1
    );
    let base = g.clone();
    let before = c.export_checkpoint_json().unwrap();
    let output = BlockExplodeOutputV2 {
        instance_path: vec![u(4)],
        source_object: u(2),
        object_id: u(6),
        entity_id: e("exploded"),
    };
    let mut wrong = output.clone();
    wrong.source_object = u(99);
    assert!(prepare_block_edit(
        &c,
        &mut g,
        BlockEditV2::Explode {
            root: u(4),
            outputs: vec![wrong]
        }
    )
    .is_err());
    assert_eq!(g, base);
    let d = prepare_block_edit(
        &c,
        &mut g,
        BlockEditV2::Explode {
            root: u(4),
            outputs: vec![output],
        },
    )
    .unwrap();
    assert_eq!(d.added.len(), 1);
    assert!(d.removed.is_empty());
    assert_eq!(g.instances.len(), 1);
    assert_eq!(g.instances[0].id, u(5));
    assert_eq!(
        g.objects[0].geometry,
        DocumentGeometryV2::DefinitionEntity {
            entity: replacement
        }
    );
    let b = d.added[0].1.body().unwrap();
    assert_eq!(b.id.0, "exploded");
    let m = crate::brep::v2::measure::measure(b).unwrap();
    assert_eq!(m.volume, 48.);
    assert_eq!(m.centroid, Vec3::new(8., 1.5, 2.));
    assert_eq!(c.export_checkpoint_json().unwrap(), before);
    let cold = open(g, d.added.into_iter().map(|x| x.1).collect());
    assert_eq!(cold.entities().count(), 1);
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(5), 10)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn nested_double_reflection_preserves_linked_leaf_and_shear_refuses() {
    let mut g = graph();
    let s = open(g.clone(), vec![stock()]);
    prepare_block_edit(
        &s,
        &mut g,
        BlockEditV2::Define {
            definition: definition(3, vec![u(2)]),
            model_objects: vec![u(2)],
        },
    )
    .unwrap();
    let a = open(g.clone(), vec![]);
    prepare_block_edit(
        &a,
        &mut g,
        BlockEditV2::Insert {
            instance: instance(4, 3, -1., 10.),
        },
    )
    .unwrap();
    let b = open(g.clone(), vec![]);
    prepare_block_edit(
        &b,
        &mut g,
        BlockEditV2::Define {
            definition: definition(6, vec![u(4)]),
            model_objects: vec![u(4)],
        },
    )
    .unwrap();
    let c = open(g.clone(), vec![]);
    prepare_block_edit(
        &c,
        &mut g,
        BlockEditV2::Insert {
            instance: instance(7, 6, -1., 20.),
        },
    )
    .unwrap();
    let mut sheared = instance(8, 6, 1., 0.);
    sheared.native_transform[0][1] = 0.5;
    sheared.metre_transform = sheared.native_transform;
    prepare_block_edit(&c, &mut g, BlockEditV2::Insert { instance: sheared }).unwrap();
    let d = open(g.clone(), vec![]);
    let leaf = &d.resolve_document_occurrence_leaves(&u(7), 4).unwrap()[0];
    assert_eq!(leaf.instance_path, vec![u(7), u(4)]);
    assert!(!leaf.orientation_reversed);
    let before = g.clone();
    let output = |root| BlockExplodeOutputV2 {
        instance_path: vec![u(root), u(4)],
        source_object: u(2),
        object_id: u(9),
        entity_id: e("nested-exploded"),
    };
    assert!(prepare_block_edit(
        &d,
        &mut g,
        BlockEditV2::Explode {
            root: u(8),
            outputs: vec![output(8)]
        }
    )
    .is_err());
    assert_eq!(g, before);
    let result = prepare_block_edit(
        &d,
        &mut g,
        BlockEditV2::Explode {
            root: u(7),
            outputs: vec![output(7)],
        },
    )
    .unwrap();
    let b = result.added[0].1.body().unwrap();
    let metrics = crate::brep::v2::measure::measure(b).unwrap();
    assert_eq!(metrics.volume, 24.);
    assert_eq!(metrics.centroid, Vec3::new(11., 1.5, 2.));
    assert!(g.instances.iter().any(|x| x.id == u(8)));
    assert!(g.instances.iter().any(|x| x.id == u(4)));
    assert_eq!(g.definitions.len(), 2);
}
