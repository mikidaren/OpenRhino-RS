use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session_document::{
        DocumentDefinitionV2, DocumentGeometryV2, DocumentGraphSchemaV2, DocumentInstanceV2,
        DocumentMaterialSourceV2, DocumentMaterialV2, DocumentObjectModeV2, DocumentObjectV2,
        DocumentOwnerV2,
    },
    Curve3D,
};

fn id(i: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))
}
fn layer(i: u32, parent: Option<u32>) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(i),
        name: format!("layer-{i}"),
        parent: parent.map(id),
        material: None,
        color: [10, 20, 30, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn fixture() -> DocumentGraphV2 {
    let material = DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: id(10),
        name: "brick".into(),
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [80, 40, 20, 0],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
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
    };
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1, None), layer(2, Some(1)), layer(3, None)],
        materials: vec![material],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    }
}
#[test]
fn layer_batch_hierarchy_order_appearance_and_ancestor_state() {
    let mut g = fixture();
    let before = g.clone();
    let edits = [
        LayerEditV2::Create {
            layer: layer(4, Some(2)),
        },
        LayerEditV2::Rename {
            id: id(2),
            name: "ground".into(),
        },
        LayerEditV2::Reparent {
            id: id(2),
            parent: Some(id(3)),
        },
        LayerEditV2::Reorder {
            id: id(3),
            index: 0,
        },
        LayerEditV2::SetMaterial {
            id: id(4),
            material: Some(id(10)),
        },
        LayerEditV2::SetVisibility {
            id: id(3),
            visible: false,
        },
        LayerEditV2::SetLocked {
            id: id(2),
            locked: true,
        },
        LayerEditV2::SetAppearance {
            id: id(4),
            color: [1, 2, 3, 4],
            plot_color: [5, 6, 7, 8],
            plot_weight_mm: 0.5,
            expanded: false,
        },
    ];
    let wire = serde_json::to_string(&edits).unwrap();
    let decoded: Vec<LayerEditV2> = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, edits);
    apply_layer_edits(&mut g, &decoded).unwrap();
    assert_eq!(
        g.layers.iter().map(|l| l.id.clone()).collect::<Vec<_>>(),
        vec![id(3), id(1), id(2), id(4)]
    );
    assert_eq!(g.layers[2].name, "ground");
    assert_eq!(g.layers[3].material, Some(id(10)));
    assert_eq!(g.layers[3].plot_color, [5, 6, 7, 8]);
    assert_eq!(
        effective_layer_state(&g, &id(4)).unwrap(),
        LayerStateV2 {
            visible: false,
            locked: true
        }
    );
    assert_eq!(
        effective_layer_state(&g, &id(1)).unwrap(),
        LayerStateV2 {
            visible: true,
            locked: false
        }
    );
    assert_eq!(g.materials, before.materials);
    assert_eq!(g.objects, before.objects);
    assert_eq!(g.instances, before.instances);
    apply_layer_edits(
        &mut g,
        &[
            LayerEditV2::SetMaterial {
                id: id(4),
                material: None,
            },
            LayerEditV2::Reparent {
                id: id(4),
                parent: None,
            },
            LayerEditV2::Delete { id: id(1) },
        ],
    )
    .unwrap();
    assert_eq!(
        effective_layer_state(&g, &id(4)).unwrap(),
        LayerStateV2 {
            visible: true,
            locked: false
        }
    );
    assert_eq!(
        g.layers.iter().find(|l| l.id == id(4)).unwrap().material,
        None
    );
}
#[test]
fn denied_batches_leave_exact_graph_unchanged() {
    let mut g = fixture();
    let before = serde_json::to_string(&g).unwrap();
    for bad in [
        LayerEditV2::Reparent {
            id: id(1),
            parent: Some(id(2)),
        },
        LayerEditV2::Delete { id: id(1) },
        LayerEditV2::SetMaterial {
            id: id(2),
            material: Some(id(99)),
        },
        LayerEditV2::Reorder {
            id: id(2),
            index: 3,
        },
        LayerEditV2::Create {
            layer: layer(10, None),
        },
        LayerEditV2::Create {
            layer: layer(4, Some(99)),
        },
        LayerEditV2::SetAppearance {
            id: id(1),
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: f64::NAN,
            expanded: false,
        },
    ] {
        assert!(apply_layer_edits(
            &mut g,
            &[
                LayerEditV2::Rename {
                    id: id(3),
                    name: "changed".into()
                },
                bad
            ]
        )
        .is_err());
        assert_eq!(serde_json::to_string(&g).unwrap(), before);
    }
    assert!(apply_layer_edits(
        &mut g,
        &[
            LayerEditV2::Delete { id: id(3) },
            LayerEditV2::Create {
                layer: layer(3, None)
            }
        ]
    )
    .is_err());
    assert_eq!(serde_json::to_string(&g).unwrap(), before);
    assert!(serde_json::from_value::<LayerEditV2>(
        serde_json::json!({"kind":"set_material","id":id(2)})
    )
    .is_err());
    assert!(serde_json::from_value::<LayerEditV2>(
        serde_json::json!({"kind":"reparent","id":id(2),"parent":null,"unknown":true})
    )
    .is_err());
}
#[test]
fn no_delete_layer_with_model_or_definition_members() {
    let mut g = fixture();
    g.objects.push(DocumentObjectV2 {
        id: id(20),
        name: "guide".into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: id(2),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity {
            id: EntityIdV2("guide".into()),
        },
    });
    g.definitions.push(DocumentDefinitionV2 {
        id: id(21),
        name: "block".into(),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![id(23)],
    });
    g.layers.push(layer(4, None));
    g.objects.push(DocumentObjectV2 {
        id: id(23),
        name: "definition-guide".into(),
        owner: DocumentOwnerV2::Definition { id: id(21) },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: id(4),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: KernelEntityV2::Curve {
                id: EntityIdV2("definition-guide".into()),
                curve: Curve3D::Line {
                    start: tomo_geom::Vec3::zero(),
                    end: tomo_geom::Vec3::unit_x(),
                },
            }.into(),
        },
    });
    let identity = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    g.instances.push(DocumentInstanceV2 {
        id: id(22),
        name: "occurrence".into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        definition: id(21),
        layer: id(3),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: identity,
        metre_transform: identity,
    });
    let before = g.clone();
    for k in [2, 3, 4] {
        assert!(apply_layer_edit(&mut g, &LayerEditV2::Delete { id: id(k) }).is_err());
        assert_eq!(g, before);
    }
}
#[test]
fn bounded_ancestry_refuses_depth_and_missing_links() {
    let mut g = fixture();
    for i in 4..=66 {
        g.layers
            .push(layer(i, Some(if i == 4 { 2 } else { i - 1 })));
    }
    assert!(effective_layer_state(&g, &id(66)).is_err());
    assert!(apply_layer_edit(
        &mut g,
        &LayerEditV2::Rename {
            id: id(2),
            name: "no".into()
        }
    )
    .is_err());
    g.layers = vec![layer(1, Some(3))];
    assert!(effective_layer_state(&g, &id(1)).is_err());
}
