//! Genuine VFF native workbench exchange (no display meshes).
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    measure::measure,
    primitives::{create_box, create_sphere},
    session::{session_document::*, KernelSessionV2},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, Curve3D, RigidPlacement,
};
use tomo_skp::{read_workbench_skp, write_workbench_skp, METRES_PER_INCH};
fn id(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
}
fn layer(n: u32, name: &str) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: name.into(),
        parent: None,
        material: None,
        color: [45, 98, 176, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn material(n: u32, name: &str, rgb: [u8; 3]) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        id: id(n),
        name: name.into(),
        face_bindings: vec![],
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [rgb[0], rgb[1], rgb[2], 0],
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
    }
}
fn object(n: u32, l: u32, name: &str, key: &str) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: id(n),
        name: name.into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: id(l),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity {
            id: EntityIdV2(key.into()),
        },
    }
}
fn profile(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| ProfileSegment::Line { start: *a, end: *b })
        .collect()
}
fn fixture(unit: u32, factor: f64) -> KernelSessionV2 {
    let theta = 30_f64.to_radians();
    let (c, s) = (theta.cos(), theta.sin());
    let frame = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0.15, 0.23, 0.17),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let rotation = create_box(BodyId("rotated-box".into()), frame, 2.3, 1.7, 3.2).unwrap();
    let perforated = create_extrude_profile(
        BodyId("perforated-slab".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: profile(&[[0., 0.], [8., 0.], [8., 4.], [0., 4.]]),
            holes: vec![profile(&[
                [2.15, 1.23],
                [3.15, 1.23],
                [3.15, 2.23],
                [2.15, 2.23],
            ])],
        },
        Vec3::new(0.17, 0.23, 0.3),
        1e-9,
    )
    .unwrap();
    let curved = create_sphere(
        BodyId("sphere".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.,
    )
    .unwrap();
    let line = KernelEntityV2::Curve {
        id: EntityIdV2("guide".into()),
        curve: Curve3D::Line {
            start: Vec3::new(12.15, 0., 0.),
            end: Vec3::new(12.15, 3., 4.),
        },
    };
    let mut structural = layer(1, "结构, A");
    structural.material = Some(id(20));
    let base = material(20, "Brick, A", [180, 40, 32]);
    let mut accent = material(21, "Paint face", [24, 100, 208]);
    accent
        .face_bindings
        .push((id(5), rotation.faces[0].id.0.clone()));
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: unit,
        metres_per_unit: factor,
        source_omissions: vec![],
        layers: vec![structural, layer(2, "References")],
        materials: vec![base, accent],
        groups: vec![
            DocumentGroupV2 {
                id: id(4),
                name: "Floor frame".into(),
                members: vec![id(5), id(6)],
            },
            DocumentGroupV2 {
                id: id(9),
                name: "Nested Level".into(),
                members: vec![id(4), id(7)],
            },
            DocumentGroupV2 {
                id: id(10),
                name: "Overlapping survey".into(),
                members: vec![id(5), id(7)],
            },
        ],
        definitions: vec![],
        objects: vec![
            object(5, 1, "Beam A", "rotated-box"),
            object(6, 1, "Wall B", "perforated-slab"),
            object(7, 2, "Survey datum", "guide"),
            object(8, 2, "Round dome", "sphere"),
        ],
        instances: vec![],
    };
    let mut s = KernelSessionV2::new("workbench-skp").unwrap();
    s.execute_at(
        0,
        KernelCommandV2::ImportExchangeDocument {
            graph,
            entities: vec![
                KernelEntityV2::Body { body: rotation },
                KernelEntityV2::Body { body: perforated },
                line,
                KernelEntityV2::Body { body: curved },
            ],
        },
    )
    .unwrap();
    s
}
#[test]
fn named_decimal_rotated_and_hole_bodies_real_vff_roundtrip_with_explicit_analytic_omission() {
    for (unit, factor) in [(2, 0.001), (4, 1.), (9, 0.3048)] {
        let original = fixture(unit, factor);
        let before = original.export_checkpoint_json().unwrap();
        let export = write_workbench_skp(&original).unwrap();
        let repeated = write_workbench_skp(&original).unwrap();
        assert_eq!(export.bytes, repeated.bytes);
        assert_eq!(export.omitted, repeated.omitted);
        assert_eq!(export.omitted.len(), 1);
        assert_eq!(export.omitted[0].entity_id, "sphere");
        let raw = openskp::parse_skp(&export.bytes, &Default::default()).unwrap();
        assert_eq!(raw.root().instances.len(), 2); // native group plus loose line
        assert!(raw
            .definitions
            .values()
            .any(|d| d.is_group && d.instances.len() == 2));
        assert!(raw.layers.iter().any(|l| l.name == "结构, A"));
        assert!(raw
            .definitions
            .values()
            .any(|d| d.faces.values().any(|f| f.loops.len() == 2)));
        let (g, entities) = read_workbench_skp(&export.bytes).unwrap();
        assert_eq!(g.unit_system, unit);
        assert_eq!(g.metres_per_unit, factor);
        let brick = g.materials.iter().find(|m| m.name == "Brick, A").unwrap();
        let accent = g.materials.iter().find(|m| m.name == "Paint face").unwrap();
        assert_eq!(&brick.diffuse[..3], &[180, 40, 32]);
        assert_eq!(&accent.diffuse[..3], &[24, 100, 208]);
        assert_eq!(
            g.layers
                .iter()
                .find(|l| l.name == "结构, A")
                .unwrap()
                .material,
            Some(brick.id.clone())
        );
        assert_eq!(accent.face_bindings.len(), 1);
        assert_eq!(accent.face_bindings[0].0, id(5));
        assert_eq!(entities.len(), 3);
        assert!(g
            .groups
            .iter()
            .any(|g| g.name == "Floor frame" && g.members.len() == 2));
        assert!(g
            .groups
            .iter()
            .any(|g| g.name == "Nested Level" && g.members == vec![id(4), id(7)]));
        assert!(g
            .groups
            .iter()
            .any(|g| g.name == "Overlapping survey" && g.members == vec![id(5), id(7)]));
        assert_eq!(
            g.objects
                .iter()
                .filter(|o| o.owner == DocumentOwnerV2::Model)
                .count(),
            3
        );
        for key in ["rotated-box", "perforated-slab"] {
            let a = original
                .entity(&EntityIdV2(key.into()))
                .unwrap()
                .body()
                .unwrap();
            let b = entities
                .iter()
                .find(|e| e.id().0 == key)
                .unwrap()
                .body()
                .unwrap();
            let (a, b) = (measure(a).unwrap(), measure(b).unwrap());
            assert!((a.volume - b.volume).abs() < 1e-8);
            assert!(a.bounds.min.distance(b.bounds.min) < 1e-9);
            assert!(a.bounds.max.distance(b.bounds.max) < 1e-9);
        }
        assert!(g.objects.iter().any(|o| o.name == "Beam A"));
        assert!(g.objects.iter().any(|o| o.name == "Wall B"));
        let line = entities.iter().find(|e| e.id().0 == "guide").unwrap();
        assert!(
            matches!(line,KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..} if (start.distance(*end)-5.).abs()<1e-9)
        );
        assert_eq!(original.export_checkpoint_json().unwrap(), before);
        let mut imported = KernelSessionV2::new("workbench-skp-imported").unwrap();
        imported
            .execute_at(
                0,
                KernelCommandV2::ImportExchangeDocument {
                    graph: g.clone(),
                    entities: entities.clone(),
                },
            )
            .unwrap();
        let saved = imported.export_checkpoint_json().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("workbench-skp-cold", &saved).unwrap();
        assert_eq!(cold.document_graph(), Some(&g));
        imported.execute_at(1, KernelCommandV2::Undo {}).unwrap();
        assert!(imported.document_graph().is_none());
        imported.execute_at(2, KernelCommandV2::Redo {}).unwrap();
        assert_eq!(imported.document_graph(), Some(&g));
        // Independently confirm the actual VFF unit coordinates rather than
        // interpreting physical size from stored TOMO metadata.
        let def = raw
            .definitions
            .values()
            .find(|d| d.faces.len() == 6)
            .unwrap();
        let width = (def
            .vertices
            .values()
            .map(|p| p.x)
            .fold(f64::NEG_INFINITY, f64::max)
            - def
                .vertices
                .values()
                .map(|p| p.x)
                .fold(f64::INFINITY, f64::min))
            * METRES_PER_INCH;
        assert!((width - 2.3).abs() < 1e-9);
        if let Some(path) = std::env::var_os("TOMO_B3_SKP_FIXTURE") {
            if unit == 2 {
                std::fs::write(path, &export.bytes).unwrap();
            }
        }
    }
}

#[test]
fn actual_reused_native_component_definition_and_two_affine_roots() {
    let body = create_box(
        BodyId("module".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        1.2,
        2.3,
        3.4,
    )
    .unwrap();
    let object = DocumentObjectV2 {
        id: id(11),
        name: "Window unit".into(),
        owner: DocumentOwnerV2::Definition { id: id(12) },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: id(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: KernelEntityV2::Body { body }.into(),
        },
    };
    let def = DocumentDefinitionV2 {
        id: id(12),
        name: "Repeated bay".into(),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![id(11)],
    };
    let mk = |i, dx, scale| {
        let m = [
            [scale, 0., 0., dx],
            [0., scale, 0., 0.],
            [0., 0., scale, 0.],
            [0., 0., 0., 1.],
        ];
        DocumentInstanceV2 {
            id: id(i),
            name: format!("Bay {i}"),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: id(12),
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform: m,
            metre_transform: m,
        }
    };
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer(1, "Building")],
        materials: vec![],
        groups: vec![],
        definitions: vec![def],
        objects: vec![object],
        instances: vec![mk(13, 0., 1.), mk(14, 5., 2.)],
    };
    let mut session = KernelSessionV2::new("shared-skp").unwrap();
    session
        .import_document_atomic_at(0, graph.clone(), vec![])
        .unwrap();
    let export = write_workbench_skp(&session).unwrap();
    assert!(export.omitted.is_empty());
    let raw = openskp::parse_skp(&export.bytes, &Default::default()).unwrap();
    let [a, b] = raw.root().instances.as_slice() else {
        panic!("lost native occurrences")
    };
    assert_eq!(a.ref_idx, b.ref_idx);
    let (actual, geometry) = read_workbench_skp(&export.bytes).unwrap();
    assert!(geometry.is_empty());
    assert_eq!(actual.definitions.len(), 1);
    assert_eq!(actual.objects.len(), 1);
    assert_eq!(actual.instances.len(), 2);
    assert_eq!(
        actual.instances[0].definition,
        actual.instances[1].definition
    );
    assert_eq!(actual.definitions[0].name, "Repeated bay");
    assert_eq!(actual.objects[0].name, "Window unit");
    for (a, b) in actual.instances.iter().zip(&graph.instances) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.name, b.name);
        assert_eq!(a.definition, b.definition);
        for (a, b) in a
            .metre_transform
            .iter()
            .flatten()
            .zip(b.metre_transform.iter().flatten())
        {
            assert!((a - b).abs() < 1e-9);
        }
    }
}
