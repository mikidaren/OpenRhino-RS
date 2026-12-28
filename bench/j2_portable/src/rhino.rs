use serde_json::{json, Value};
use tomo_nurbs::{
    brep::v2::{command::KernelCommandV2 as Cmd, session::KernelSessionV2},
    io_3dm_v2::{
        import_native_3dm_document_at, prepare_native_3dm_document, write_native_3dm_document,
        Native3dmWriteVersion,
    },
};
pub fn read(name: &str, bytes: &[u8]) -> Value {
    let metadata = super::result(tomo_nurbs::io_3dm_v2::read_native_3dm_metadata(bytes));
    let editable = match prepare_native_3dm_document(bytes) {
        Ok((g, e)) => {
            let mut s = KernelSessionV2::new("j2-3dm").unwrap();
            import_native_3dm_document_at(bytes, &mut s, 0).unwrap();
            assert_eq!(s.document_graph(), Some(&g));
            let cp = s.export_checkpoint_json().unwrap();
            let occurrence_leaves = g
                .instances
                .iter()
                .filter(|x| {
                    matches!(
                        x.owner,
                        tomo_nurbs::brep::v2::session_document::DocumentOwnerV2::Model
                    )
                })
                .map(|x| s.resolve_document_occurrence_leaves(&x.id, 64).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(s.export_checkpoint_json().unwrap(), cp);
            let mut cold = KernelSessionV2::import_checkpoint_json("j2-cold", &cp).unwrap();
            assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
            cold.execute(Cmd::Undo {}).unwrap();
            assert!(cold.document_graph().is_none());
            cold.execute(Cmd::Redo {}).unwrap();
            assert_eq!(cold.document_graph(), Some(&g));
            let version = if name.contains("-v7-") {
                Native3dmWriteVersion::V7
            } else {
                Native3dmWriteVersion::V8
            };
            let written = super::result(write_native_3dm_document(&s, version));
            assert_eq!(s.export_checkpoint_json().unwrap(), cp);
            json!({"graph":g,"entities":e,"checkpoint":cp,"cold":true,"strict_write":written,"occurrence_leaves":occurrence_leaves})
        }
        Err(err) => json!({"error":format!("{err:?}")}),
    };
    json!({"metadata":metadata,"editable":editable})
}

/// Independently authored canonical document, NOT a projection or rewrite of
/// any input archive. This permits external writer verification without
/// deleting or hiding source omission records from external inputs.
pub fn authored(unit: u32, v: Native3dmWriteVersion) -> Value {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelEntityV2},
        session_document::*,
        Curve3D,
    };
    let factor = if unit == 2 { 0.001 } else { 1. };
    let id = |i: u32| DocumentIdV2(format!("{i:08x}-1234-4567-89ab-0123456789ab"));
    let (layer, material, group, leaf, assembly, member, nested, top, other) = (
        id(1),
        id(2),
        id(3),
        id(4),
        id(5),
        id(6),
        id(7),
        id(8),
        id(9),
    );
    let entity_id = EntityIdV2(
        uuid::Uuid::parse_str(&member.0)
            .unwrap()
            .to_bytes_le()
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect::<String>(),
    );
    let pose = |p: [f64; 3], rotate: bool| -> ([[f64; 4]; 4], [[f64; 4]; 4]) {
        let mut m = [
            [1., 0., 0., p[0]],
            [0., 1., 0., p[1]],
            [0., 0., 1., p[2]],
            [0., 0., 0., 1.],
        ];
        if rotate {
            m[0][0] = 0.;
            m[0][1] = -1.;
            m[1][0] = 1.;
            m[1][1] = 0.;
        }
        let mut n = m;
        for r in 0..3 {
            n[r][3] /= factor;
        }
        (n, m)
    };
    let inst = |i: DocumentIdV2,
                owner: DocumentOwnerV2,
                definition: DocumentIdV2,
                p: [f64; 3],
                rotation: bool| {
        let (native_transform, metre_transform) = pose(p, rotation);
        DocumentInstanceV2 {
            id: i,
            name: "Authored occurrence".into(),
            mode: if owner == DocumentOwnerV2::Model {
                DocumentObjectModeV2::Normal
            } else {
                DocumentObjectModeV2::DefinitionMember
            },
            owner,
            definition,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform,
            metre_transform,
        }
    };
    let definition = |id: DocumentIdV2, name: &str, member: DocumentIdV2| DocumentDefinitionV2 {
        id,
        name: name.into(),
        description: "Explicit newly authored scope".into(),
        url: String::new(),
        url_tag: String::new(),
        units: 0,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![member],
    };
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: unit,
        metres_per_unit: factor,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: layer.clone(),
            name: "Author 主层".into(),
            parent: None,
            material: None,
            color: [37, 74, 111, 0],
            plot_color: [0, 0, 0, 0],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![DocumentMaterialV2 {
            id: material.clone(),
            name: "Authored concrete".into(),
            plugin_id: None,
            ambient: [0, 0, 0, 0],
            diffuse: [137, 149, 161, 0],
            emission: [0, 0, 0, 0],
            specular: [0, 0, 0, 0],
            reflection: [0, 0, 0, 0],
            transparent: [0, 0, 0, 0],
            ior: 1.,
            reflectivity: 0.,
            shine: 0.125,
            transparency: 0.,
            shareable: false,
            disable_lighting: false,
            fresnel: false,
            reflection_glossiness: 0.,
            refraction_glossiness: 0.,
            fresnel_ior: 1.,
            render_material_id: None,
            use_texture_alpha: false,
        }],
        groups: vec![DocumentGroupV2 {
            id: group,
            name: "Authored group".into(),
            members: vec![top.clone(), other.clone()],
        }],
        definitions: vec![
            definition(leaf.clone(), "Leaf", member.clone()),
            definition(assembly.clone(), "Assembly", nested.clone()),
        ],
        objects: vec![DocumentObjectV2 {
            id: member,
            name: "Exact local rail".into(),
            owner: DocumentOwnerV2::Definition { id: leaf.clone() },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: layer.clone(),
            material: Some(material),
            material_source: DocumentMaterialSourceV2::Object,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: KernelEntityV2::Curve {
                    id: entity_id,
                    curve: Curve3D::Line {
                        start: Vec3::zero(),
                        end: Vec3::new(2., 0., 0.),
                    },
                }.into(),
            },
        }],
        instances: vec![
            inst(
                nested,
                DocumentOwnerV2::Definition {
                    id: assembly.clone(),
                },
                leaf.clone(),
                [4., 0., 0.],
                true,
            ),
            inst(top, DocumentOwnerV2::Model, assembly, [20., 30., 8.], true),
            inst(other, DocumentOwnerV2::Model, leaf, [0., 8., 0.], false),
        ],
    };
    let mut s = KernelSessionV2::new("j2-authored").unwrap();
    s.import_document_atomic_at(0, graph.clone(), vec![])
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let raw = write_native_3dm_document(&s, v).unwrap();
    let mut c = KernelSessionV2::new("j2-authored-cold").unwrap();
    import_native_3dm_document_at(&raw, &mut c, 0).unwrap();
    let mut g = c.document_graph().unwrap().clone();
    assert_eq!(g.source_omissions.len(), 1);
    // Equality of modeled data with the standard empty History wrapper removed
    // from the comparison only; do not mutate the source session or its inventory.
    g.source_omissions.clear();
    assert_eq!(g, graph);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(write_native_3dm_document(&c, v).unwrap(), raw);
    json!({"graph":graph,"bytes":raw,"checkpoint":before,"cold":true})
}
