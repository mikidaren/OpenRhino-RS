use super::super::{
    import_native_3dm_document_at, read_native_3dm, write_native_3dm_document,
    Native3dmWriteVersion,
};
use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session_document::{DocumentGraphSchemaV2, DocumentGroupV2, DocumentObjectV2},
};
use tomo_geom::Vec3;

fn id(n: u64) -> DocumentIdV2 {
    DocumentIdV2(format!("00112233-4455-4677-8899-{n:012x}"))
}
fn line(n: u64, start: Vec3, end: Vec3) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: EntityIdV2(entity_text(uuid(&id(n)).unwrap())),
        curve: Curve3D::Line { start, end },
    }
}
fn layer(
    n: u64,
    name: &str,
    parent: Option<DocumentIdV2>,
    material: Option<DocumentIdV2>,
) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: name.into(),
        parent,
        material,
        color: [31, 62, 93, 0],
        plot_color: [10, 20, 30, 0],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn material(n: u64, name: &str, color: [u8; 4]) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: id(n),
        name: name.into(),
        plugin_id: None,
        ambient: [0, 0, 0, 0],
        diffuse: color,
        emission: [0, 0, 0, 0],
        specular: [0, 0, 0, 0],
        reflection: [0, 0, 0, 0],
        transparent: [255, 255, 255, 0],
        ior: 1.,
        reflectivity: 0.,
        shine: 0.,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.5,
        render_material_id: None,
        use_texture_alpha: false,
    }
}
fn definition(n: u64, name: &str, members: Vec<DocumentIdV2>) -> DocumentDefinitionV2 {
    DocumentDefinitionV2 {
        id: id(n),
        name: name.into(),
        description: "authored static".into(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members,
    }
}
fn occurrence(
    n: u64,
    name: &str,
    owner: DocumentOwnerV2,
    target: u64,
    matrix: [[f64; 4]; 4],
) -> DocumentInstanceV2 {
    let mode = if matches!(owner, DocumentOwnerV2::Model) {
        DocumentObjectModeV2::Normal
    } else {
        DocumentObjectModeV2::DefinitionMember
    };
    DocumentInstanceV2 {
        id: id(n),
        name: name.into(),
        owner,
        mode,
        definition: id(target),
        layer: id(2),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: matrix,
        metre_transform: matrix,
    }
}
fn initial_session() -> KernelSessionV2 {
    // Fresh explicitly authored graph and source geometry, not a modified
    // imported archive or erased opaque source inventory.
    let a = line(10, Vec3::zero(), Vec3::new(2., 0., 0.));
    let b = line(11, Vec3::new(0., 1., 0.), Vec3::new(2., 1., 0.));
    let inner = line(12, Vec3::zero(), Vec3::new(0., 2., 0.));
    let nested = occurrence(
        20,
        "nested",
        DocumentOwnerV2::Definition { id: id(31) },
        30,
        [
            [-2., 0.25, 0., 1.25],
            [0., 1.5, 0., -2.5],
            [0., 0., 0.5, 0.5],
            [0., 0., 0., 1.],
        ],
    );
    let root = occurrence(
        21,
        "model block",
        DocumentOwnerV2::Model,
        31,
        [
            [0., -1., 0., 1e7],
            [1., 0., 0., -1e7],
            [0., 0., 2., 1.],
            [0., 0., 0., 1.],
        ],
    );
    let model = |n: u64, entity: &KernelEntityV2| DocumentObjectV2 {
        id: id(n),
        name: format!("line {n}"),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: id(2),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: entity.id() },
    };
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![
            layer(1, "建筑", None, Some(id(4))),
            layer(2, "构件", Some(id(1)), Some(id(4))),
        ],
        materials: vec![
            material(4, "砖", [192, 64, 31, 0]),
            material(5, "玻璃", [64, 190, 223, 0]),
        ],
        groups: vec![],
        definitions: vec![
            definition(30, "inner", vec![id(12)]),
            definition(31, "outer", vec![id(20)]),
        ],
        objects: vec![
            model(10, &a),
            model(11, &b),
            DocumentObjectV2 {
                id: id(12),
                name: "definition leaf".into(),
                owner: DocumentOwnerV2::Definition { id: id(30) },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: id(2),
                material: None,
                material_source: DocumentMaterialSourceV2::Parent,
                geometry: DocumentGeometryV2::DefinitionEntity { entity: inner.into() },
            },
        ],
        instances: vec![nested, root],
    };
    let mut s = KernelSessionV2::new("l1-fresh-author").unwrap();
    s.import_document_atomic_at(0, graph, vec![a, b]).unwrap();
    s
}
fn check_native_roundtrip(s: &KernelSessionV2, label: &str) {
    let original = s.export_checkpoint_json().unwrap();
    let expected = s.document_graph().unwrap();
    for (version, number) in [
        (Native3dmWriteVersion::V7, 70),
        (Native3dmWriteVersion::V8, 80),
    ] {
        let bytes = write_native_3dm_document(s, version).unwrap();
        let raw = read_native_3dm(&bytes).unwrap();
        assert_eq!(raw.version, number);
        assert_eq!(
            raw.objects.len(),
            expected.objects.len() + expected.instances.len()
        );
        let mut cold = KernelSessionV2::new("l1-cold-native").unwrap();
        import_native_3dm_document_at(&bytes, &mut cold, 0).unwrap();
        let mut graph = cold.document_graph().unwrap().clone();
        // Native writer adds its own empty History wrapper, never opaque user data.
        assert!(graph
            .source_omissions
            .iter()
            .all(|o| can_drop_empty_table(o.type_code, o.byte_length)));
        graph.source_omissions = expected.source_omissions.clone();
        assert_eq!(&graph, expected);
        assert!(s.entities().eq(cold.entities()));
        assert_eq!(write_native_3dm_document(&cold, version).unwrap(), bytes);
        assert_eq!(s.export_checkpoint_json().unwrap(), original);
        let leaves = cold
            .resolve_document_occurrence_leaves(&id(21), 16)
            .unwrap();
        assert_eq!(leaves.len(), 1);
        assert_eq!(leaves[0].instance_path, vec![id(21), id(20)]);
        assert_eq!(leaves[0].definition_path, vec![id(31), id(30)]);
        assert_eq!(
            leaves[0].definition_to_world,
            [
                [0., -1.5, 0., 10000002.5],
                [-2., 0.25, 0., -9999998.75],
                [0., 0., 1., 2.],
                [0., 0., 0., 1.]
            ]
        );
        assert!(leaves[0].orientation_reversed);
        if let Ok(dir) = std::env::var("TOMO_L1_EXCHANGE_OUT") {
            let dir = std::path::Path::new(&dir);
            std::fs::write(dir.join(format!("{label}-{number}.3dm")), bytes).unwrap();
            std::fs::write(
                dir.join(format!("{label}-{number}.json")),
                serde_json::to_vec_pretty(expected).unwrap(),
            )
            .unwrap();
        }
    }
}
#[test]
fn l1_native_roundtrip_authored_layer_material_and_directed_occurrences() {
    let s = initial_session();
    check_native_roundtrip(&s, "l1-authored");
    let before = s.export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("l1-cold-checkpoint", &before).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), before);
    check_native_roundtrip(&cold, "l1-checkpoint");
}

#[test]
fn l1_native_roundtrip_actual_layer_group_block_edits_and_nested_refusal() {
    use crate::brep::v2::{
        session_document::{BlockEditV2, DocumentEditV2, GroupEditV2, LayerEditV2},
        BrepV2Error,
    };

    let mut s = initial_session();
    let apply = |s: &mut KernelSessionV2, edit: DocumentEditV2| {
        let revision = s.revision();
        s.execute_at(revision, KernelCommandV2::DocumentEdit { edit })
            .unwrap();
        assert_eq!(s.revision(), revision + 1);
    };
    // Existing child layer is earlier in the table than its new parent.
    // Preserve both table order and parent UUID, not a flattened path name.
    apply(
        &mut s,
        DocumentEditV2::Layer(vec![
            LayerEditV2::Create {
                layer: layer(3, "内墙", Some(id(1)), None),
            },
            LayerEditV2::Reparent {
                id: id(2),
                parent: Some(id(3)),
            },
            LayerEditV2::SetMaterial {
                id: id(2),
                material: Some(id(5)),
            },
            LayerEditV2::Rename {
                id: id(2),
                name: "构件-更新".into(),
            },
        ]),
    );
    // Independent Rhino3dm 9.2.0 V7/V8 readback of forward-parent
    // order dropped the child's parent UUID. Keep authored order intact
    // and fail before emission, then use an explicit runtime edit to fix it.
    let forward = s.export_checkpoint_json().unwrap();
    for version in [Native3dmWriteVersion::V7, Native3dmWriteVersion::V8] {
        assert!(matches!(write_native_3dm_document(&s,version),
            Err(BrepV2Error::UnsupportedInterchange(why)) if why.contains("parent layer before child")));
        assert_eq!(s.export_checkpoint_json().unwrap(), forward);
    }
    apply(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Reorder {
            id: id(3),
            index: 1,
        }]),
    );
    apply(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::EditGeometry {
            definition: id(30),
            object: id(12),
            replacement: line(12, Vec3::zero(), Vec3::new(0., 3., 0.)),
        }),
    );
    apply(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Insert {
            instance: occurrence(
                22,
                "second model block",
                DocumentOwnerV2::Model,
                30,
                [
                    [1., 0., 0., 6.],
                    [0., 1., 0., 8.],
                    [0., 0., 1., 0.],
                    [0., 0., 0., 1.],
                ],
            ),
        }),
    );
    apply(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: id(40),
            name: "平面组".into(),
            members: vec![id(10), id(11), id(21)],
        }),
    );
    let graph = s.document_graph().unwrap();
    assert_eq!(
        graph
            .layers
            .iter()
            .map(|l| l.id.clone())
            .collect::<Vec<_>>(),
        vec![id(1), id(3), id(2)]
    );
    assert_eq!(graph.layers[2].parent, Some(id(3)));
    assert_eq!(graph.layers[2].material, Some(id(5)));
    assert_eq!(
        graph.groups[0],
        DocumentGroupV2 {
            id: id(40),
            name: "平面组".into(),
            members: vec![id(10), id(11), id(21)]
        }
    );
    check_native_roundtrip(&s, "l1-edited");
    let flat = s.export_checkpoint_json().unwrap();
    let flat_bytes = write_native_3dm_document(&s, Native3dmWriteVersion::V8).unwrap();

    // Nested group remains a genuine document edit, but cannot masquerade as
    // standard ON_Group object membership. The native writer refuses it.
    apply(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: id(41),
            name: "nested authored".into(),
            members: vec![id(40), id(22)],
        }),
    );
    let nested = s.export_checkpoint_json().unwrap();
    for version in [Native3dmWriteVersion::V7, Native3dmWriteVersion::V8] {
        assert!(matches!(write_native_3dm_document(&s,version),
            Err(BrepV2Error::UnsupportedInterchange(why)) if why.contains("nested document groups")));
        assert_eq!(s.export_checkpoint_json().unwrap(), nested);
    }
    let mut cold = KernelSessionV2::import_checkpoint_json("l1-nested-cold", &nested).unwrap();
    assert!(
        matches!(write_native_3dm_document(&cold,Native3dmWriteVersion::V8),
        Err(BrepV2Error::UnsupportedInterchange(why)) if why.contains("nested document groups"))
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(
        write_native_3dm_document(&cold, Native3dmWriteVersion::V8).unwrap(),
        flat_bytes
    );
    let original_flat = KernelSessionV2::import_checkpoint_json("l1-flat", &flat).unwrap();
    assert_eq!(cold.document_graph(), original_flat.document_graph());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(write_native_3dm_document(&cold, Native3dmWriteVersion::V8).is_err());
}
