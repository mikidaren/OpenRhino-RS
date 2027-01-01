use super::*;
use crate::brep::v2::{command::KernelCommandV2, BodyId, Curve3D, RigidPlacement};
use crate::{ControlPoint, NurbsCurve};
use tomo_geom::{Plane, Vec3};

fn uid(i: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))
}
fn entity_id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn curve() -> KernelEntityV2 {
    let poles = [Vec3::zero(), Vec3::new(1., 2., 0.), Vec3::new(3., 0., 0.)];
    KernelEntityV2::Curve {
        id: entity_id("geometry-curve"),
        curve: Curve3D::NurbsCurve {
            curve: NurbsCurve::new(
                2,
                vec![0., 0., 0., 1., 1., 1.],
                poles
                    .into_iter()
                    .zip([1., 0.5, 1.])
                    .map(|(p, w)| ControlPoint::new(p, w))
                    .collect(),
                false,
            )
            .unwrap(),
        },
    }
}
fn material() -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: uid(20),
        name: "brick".into(),
        plugin_id: None,
        ambient: [2, 3, 4, 0],
        diffuse: [173, 77, 47, 0],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
        reflectivity: 0.25,
        shine: 12.,
        transparency: 0.125,
        shareable: true,
        disable_lighting: false,
        fresnel: true,
        reflection_glossiness: 0.25,
        refraction_glossiness: 0.5,
        fresnel_ior: 1.54,
        render_material_id: None,
        use_texture_alpha: false,
    }
}
fn instance(i: u32, owner: DocumentOwnerV2, target: u32, t: f64) -> DocumentInstanceV2 {
    let mode = match owner {
        DocumentOwnerV2::Model => DocumentObjectModeV2::Normal,
        DocumentOwnerV2::Definition { .. } => DocumentObjectModeV2::DefinitionMember,
    };
    let native = [
        [-1., 0.25, 0., t],
        [0., 2., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let mut si = native;
    si[0][3] = t * 0.001;
    DocumentInstanceV2 {
        id: uid(i),
        name: format!("occurrence-{i}"),
        owner,
        mode,
        definition: uid(target),
        layer: uid(11),
        material: None,
        material_source: DocumentMaterialSourceV2::Parent,
        native_transform: native,
        metre_transform: si,
    }
}
fn fixture() -> (DocumentGraphV2, Vec<KernelEntityV2>) {
    let source = curve();
    let layer = DocumentLayerV2 {
        id: uid(10),
        name: "facades".into(),
        parent: None,
        material: Some(uid(20)),
        color: [173, 77, 47, 0],
        plot_color: [0, 0, 0, 0],
        plot_weight_mm: 0.5,
        visible: true,
        locked: false,
        expanded: true,
    };
    let mut child = layer.clone();
    child.id = uid(11);
    child.name = "ground floor".into();
    child.parent = Some(uid(10));
    child.visible = false;
    child.locked = true;
    let def = |i, name: &str, member| DocumentDefinitionV2 {
        id: uid(i),
        name: name.into(),
        description: "authored block".into(),
        url: "".into(),
        url_tag: "".into(),
        units: 2,
        metres_per_unit: 0.001,
        custom_unit_name: "".into(),
        members: vec![uid(member)],
    };
    let b = crate::brep::v2::primitives::create_box(
        BodyId("block-geometry-01".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.24,
        1.,
        2.,
    )
    .unwrap();
    let document = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 2,
        metres_per_unit: 0.001,
        source_omissions: vec![DocumentSourceOmissionV2 {
            type_code: 0x10000008,
            byte_length: 36,
        }],
        layers: vec![layer, child],
        materials: vec![material()],
        groups: vec![DocumentGroupV2 {
            id: uid(30),
            name: "north assembly".into(),
            members: vec![uid(60), uid(62), uid(63)],
        }],
        definitions: vec![def(40, "panel", 61), def(41, "stacked panel", 64)],
        objects: vec![
            DocumentObjectV2 {
                id: uid(60),
                name: "guide".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Hidden,
                layer: uid(10),
                material: Some(uid(20)),
                material_source: DocumentMaterialSourceV2::Object,
                geometry: DocumentGeometryV2::SessionEntity { id: source.id() },
            },
            DocumentObjectV2 {
                id: uid(61),
                name: "brick panel".into(),
                owner: DocumentOwnerV2::Definition { id: uid(40) },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: uid(11),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity {
                    entity: KernelEntityV2::Body { body: b }.into(),
                },
            },
        ],
        instances: vec![
            instance(62, DocumentOwnerV2::Model, 41, 1000.),
            instance(63, DocumentOwnerV2::Model, 41, 2500.),
            instance(64, DocumentOwnerV2::Definition { id: uid(41) }, 40, 500.),
        ],
    };
    (document, vec![source])
}

#[test]
fn layered_nested_document_and_exact_geometry_share_history_and_cold_replay() {
    let (graph, entities) = fixture();
    let mut s = KernelSessionV2::new("warm").unwrap();
    let reply = s
        .import_document_atomic_at(0, graph.clone(), entities.clone())
        .unwrap();
    assert_eq!(reply.revision, 1);
    assert_eq!(s.document_graph(), Some(&graph));
    assert_eq!(s.entity(&entities[0].id()), Some(&entities[0]));
    assert_eq!(
        s.entities().count(),
        1,
        "block definitions and occurrences must not flatten"
    );
    assert!(!s
        .entities()
        .any(|(id, _)| id == &entity_id("block-geometry-01")));
    assert_eq!(s.history_depths(), (1, 0));
    let current = s.export_checkpoint_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&current).unwrap();
    assert_eq!(value["schema"], "tomo.session-history/4");
    assert_eq!(value["edits"].as_array().unwrap().len(), 1);
    assert_eq!(
        value["edits"][0]["document"]["definitions"][1]["members"][0],
        uid(64).0
    );
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &current).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
    assert_eq!(cold.export_checkpoint_json().unwrap(), current);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), None);
    assert_eq!(cold.entities().count(), 0);
    let after_undo = cold.export_checkpoint_json().unwrap();
    let mut later = KernelSessionV2::import_checkpoint_json("late", &after_undo).unwrap();
    assert_eq!(later.document_graph(), None);
    assert_eq!(later.history_depths(), (0, 1));
    assert_eq!(later.export_checkpoint_json().unwrap(), after_undo);
    later.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(later.document_graph(), Some(&graph));
    assert_eq!(later.entity(&entities[0].id()), Some(&entities[0]));
    assert_eq!(later.history_depths(), (1, 0));
}

#[test]
fn graph_only_import_is_still_one_revision_and_does_not_claim_an_entity() {
    let (mut graph, _) = fixture();
    graph.objects.remove(0);
    graph.groups[0].members.remove(0);
    let mut s = KernelSessionV2::new("blocks").unwrap();
    let reply = s
        .import_document_atomic_at(0, graph.clone(), vec![])
        .unwrap();
    assert_eq!(reply.revision, 1);
    let super::super::KernelOutputV2::Edited { change } = reply.output else {
        panic!("graph is not an edit")
    };
    assert!(change.upserted.is_empty() && change.removed.is_empty());
    assert_eq!(s.document_graph(), Some(&graph));
    assert_eq!(s.entities().count(), 0);
    let original = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &original).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), None);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
}

#[test]
fn invalid_graph_or_late_geometry_is_atomic_and_existing_graph_cannot_be_replaced() {
    let (graph, entities) = fixture();
    let mut s = KernelSessionV2::new("validation").unwrap();
    let empty = s.export_checkpoint_json().unwrap();
    let mut candidates = Vec::new();
    let mut g = graph.clone();
    g.layers[0].parent = Some(uid(11));
    candidates.push(g);
    let mut g = graph.clone();
    g.definitions[0].members.push(uid(65));
    g.instances.push(instance(
        65,
        DocumentOwnerV2::Definition { id: uid(40) },
        41,
        0.,
    ));
    candidates.push(g);
    let mut g = graph.clone();
    g.objects[1].layer = uid(100);
    candidates.push(g);
    let mut g = graph.clone();
    g.objects[0].material = Some(uid(999));
    candidates.push(g);
    let mut g = graph.clone();
    g.groups[0].members.push(uid(62));
    candidates.push(g);
    let mut g = graph.clone();
    g.definitions[0].members.clear();
    candidates.push(g);
    let mut g = graph.clone();
    g.instances[0].id = uid(60);
    candidates.push(g);
    let mut g = graph.clone();
    g.instances[1].native_transform[3][0] = 0.01;
    candidates.push(g);
    let mut g = graph.clone();
    g.instances[1].native_transform[0][0] = 0.;
    g.instances[1].metre_transform[0][0] = 0.;
    candidates.push(g);
    let mut g = graph.clone();
    g.instances[1].metre_transform[0][3] = 2.500001;
    candidates.push(g);
    let mut g = graph.clone();
    g.instances[0].native_transform[0][3] = f64::INFINITY;
    candidates.push(g);
    let mut g = graph.clone();
    g.materials[0].ior = f64::NAN;
    candidates.push(g);
    let mut g = graph.clone();
    g.objects[1].geometry = DocumentGeometryV2::SessionEntity {
        id: entities[0].id(),
    };
    candidates.push(g);
    let mut g = graph.clone();
    g.objects[0].id = DocumentIdV2(NIL.into());
    candidates.push(g);
    for g in candidates {
        assert!(s.import_document_atomic_at(0, g, entities.clone()).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), empty);
    }
    let mut invalid = entities.clone();
    let KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    } = &mut invalid[0]
    else {
        unreachable!()
    };
    curve.control_points[2].weight = -1.;
    assert!(s
        .import_document_atomic_at(0, graph.clone(), invalid)
        .is_err());
    assert!(s
        .import_document_atomic_at(0, graph.clone(), vec![])
        .is_err());
    assert!(s
        .import_document_atomic_at(1, graph.clone(), entities.clone())
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), empty);
    s.import_document_atomic_at(0, graph.clone(), entities.clone())
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.import_document_atomic_at(1, graph, entities).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn destructive_geometry_edit_and_preview_cannot_orphan_document_links() {
    let (graph, entities) = fixture();
    let linked = entities[0].id();
    let mut s = KernelSessionV2::new("linked").unwrap();
    s.import_document_atomic_at(0, graph.clone(), entities)
        .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let remove = || KernelCommandV2::Remove {
        entity: linked.clone(),
    };
    assert!(s.execute(remove()).is_err());
    assert!(s
        .execute(KernelCommandV2::Preview {
            owner: "viewport".into(),
            base_revision: 1,
            edit: Box::new(remove()),
        })
        .is_err());
    assert!(s.active_preview().is_none());
    assert_eq!(s.document_graph(), Some(&graph));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn old_checkpoint_bytes_remain_and_corrupt_document_checkpoints_refuse() {
    let mut s = KernelSessionV2::new("backward").unwrap();
    let empty = s.export_checkpoint_json().unwrap();
    assert!(empty.contains("tomo.session-history/1"));
    assert_eq!(
        KernelSessionV2::import_checkpoint_json("old-empty", &empty)
            .unwrap()
            .export_checkpoint_json()
            .unwrap(),
        empty
    );
    s.import_entities_atomic_at(0, vec![curve()]).unwrap();
    let curve_only = s.export_checkpoint_json().unwrap();
    assert!(curve_only.contains("tomo.session-history/2"));
    assert_eq!(
        KernelSessionV2::import_checkpoint_json("old-curve", &curve_only)
            .unwrap()
            .export_checkpoint_json()
            .unwrap(),
        curve_only
    );

    let (graph, entities) = fixture();
    let mut s = KernelSessionV2::new("snapshot").unwrap();
    s.import_document_atomic_at(0, graph, entities).unwrap();
    let base = s.export_checkpoint_json().unwrap();
    let v: serde_json::Value = serde_json::from_str(&base).unwrap();
    let mut bad = Vec::new();
    let mut a = v.clone();
    a["schema"] = "tomo.session-history/2".into();
    bad.push(a);
    let mut a = v.clone();
    a["edits"][0].as_object_mut().unwrap().remove("document");
    bad.push(a);
    let mut a = v.clone();
    a["edits"][0]["document"] = serde_json::Value::Null;
    bad.push(a);
    let mut a = v.clone();
    a["edits"][0]["document"]["rogue"] = true.into();
    bad.push(a);
    let mut a = v.clone();
    a["edits"][0]["document"]["objects"][0]["geometry"]["id"] = "missing".into();
    bad.push(a);
    let mut a = v.clone();
    let layer = a["edits"][0]["document"]["layers"][0]
        .as_object_mut()
        .unwrap();
    layer.remove("material");
    bad.push(a);
    let mut a = v.clone();
    a["edits"][0]["document"]["layers"][0] = serde_json::json!([
        uid(10),
        "facade",
        null,
        uid(20),
        [0, 0, 0, 0],
        [0, 0, 0, 0],
        0.5,
        true,
        false,
        true
    ]);
    bad.push(a);
    for a in bad {
        assert!(KernelSessionV2::import_checkpoint_json("corrupt", &a.to_string()).is_err());
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), base);
}

#[test]
fn definition_geometry_wires_are_strict_under_history_four() {
    let (mut graph, entities) = fixture();
    let KernelEntityV2::Curve { curve, .. } = curve() else {
        panic!("expected NURBS fixture")
    };
    graph.objects[1].geometry = DocumentGeometryV2::DefinitionEntity {
        entity: KernelEntityV2::Curve {
            id: entity_id("definition-guide"),
            curve,
        }.into(),
    };
    let mut s = KernelSessionV2::new("strict-member").unwrap();
    s.import_document_atomic_at(0, graph.clone(), entities)
        .unwrap();
    let valid = s.export_checkpoint_json().unwrap();
    let reopened = KernelSessionV2::import_checkpoint_json("strict-cold", &valid).unwrap();
    assert_eq!(reopened.document_graph(), Some(&graph));
    assert_eq!(reopened.export_checkpoint_json().unwrap(), valid);
    let v: serde_json::Value = serde_json::from_str(&valid).unwrap();
    assert_eq!(
        v["edits"][0]["document"]["objects"][1]["geometry"]["entity"]["id"],
        "definition-guide"
    );
    let field = |a: &mut serde_json::Value| {
        a["edits"][0]["document"]["objects"][1]["geometry"]["entity"]["unknown_nurbs_field"] =
            true.into();
    };
    let mut x = v.clone();
    field(&mut x);
    let mut positional = v.clone();
    positional["edits"][0]["document"]["objects"][1]["geometry"]["entity"] = serde_json::json!([
        "nurbs_curve",
        "definition-guide",
        2,
        [0, 0, 0, 1, 1, 1],
        [[0, 0, 0, 1], [1, 2, 0, 0.5], [3, 0, 0, 1]],
        false
    ]);
    let mut malformed_controls = v;
    malformed_controls["edits"][0]["document"]["objects"][1]["geometry"]["entity"]["controls"][0] =
        serde_json::json!({"position":[0,0,0],"weight":1.0});
    for corrupt in [x, positional, malformed_controls] {
        assert!(KernelSessionV2::import_checkpoint_json("corrupt", &corrupt.to_string()).is_err());
    }
}

#[test]
fn native_document_unit_and_root_limits_apply_to_live_and_cold_admission() {
    let (mut graph, entities) = fixture();
    // A definition's declared units are independent of the source document
    // coordinate frame; validation does not rewrite or rescale its geometry.
    graph.definitions[0].units = 9;
    graph.definitions[0].metres_per_unit = 0.3048;
    let mut committed = KernelSessionV2::new("limited-live").unwrap();
    committed
        .import_document_atomic_at(0, graph.clone(), entities.clone())
        .unwrap();
    let archive = committed.export_checkpoint_json().unwrap();
    let from_archive = KernelSessionV2::import_checkpoint_json("limited-cold", &archive).unwrap();
    assert_eq!(from_archive.document_graph(), Some(&graph));

    let original: serde_json::Value = serde_json::from_str(&archive).unwrap();
    let mut empty = KernelSessionV2::new("bad-live").unwrap();
    let blank = empty.export_checkpoint_json().unwrap();
    let rejects = |s: &mut KernelSessionV2, bad_graph: DocumentGraphV2, reason: &str| {
        assert!(s
            .import_document_atomic_at(0, bad_graph.clone(), entities.clone())
            .unwrap_err()
            .to_string()
            .contains(reason));
        assert_eq!(s.export_checkpoint_json().unwrap(), blank);
        let mut bad = original.clone();
        bad["edits"][0]["document"] = serde_json::to_value(bad_graph).unwrap();
        let error = KernelSessionV2::import_checkpoint_json("bad-cold", &bad.to_string())
            .err()
            .expect("must reject invalid archive");
        assert!(error.to_string().contains(reason), "{error}");
    };

    let mut mislabeled = graph.clone();
    mislabeled.metres_per_unit = 1.;
    for i in &mut mislabeled.instances {
        i.metre_transform = i.native_transform;
    }
    rejects(
        &mut empty,
        mislabeled,
        "unit tag and metre conversion disagree",
    );
    let mut unknown = graph.clone();
    unknown.unit_system = 23;
    rejects(
        &mut empty,
        unknown,
        "unit tag and metre conversion disagree",
    );

    let template = graph.objects[0].clone();
    for i in 0..MAX_AUTHORED_MODEL_ROOTS {
        let mut root = template.clone();
        root.id = uid(1000 + i as u32);
        root.geometry = DocumentGeometryV2::SessionEntity {
            id: entity_id(&format!("additional-root-{i}")),
        };
        graph.objects.push(root);
    }
    rejects(&mut empty, graph, "root entity batch budget exceeded");
}

fn occurrence_matrix(instance: &mut DocumentInstanceV2, native: [[f64; 4]; 4], units: f64) {
    instance.native_transform = native;
    instance.metre_transform = native;
    for row in &mut instance.metre_transform[..3] {
        row[3] *= units;
    }
}
fn occurrence_identity() -> [[f64; 4]; 4] {
    [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ]
}

#[test]
fn j2_occurrence_nested_exact_affine_and_body_frame_cold_history() {
    let (mut g, model) = fixture();
    let a = [
        [0., -1., 0., 1e11],
        [1., 0., 0., -1e10],
        [0., 0., 2., 1000.],
        [0., 0., 0., 1.],
    ];
    let b = [
        [-2., 0.25, 0., 1250.],
        [0., 1.5, 0., -2500.],
        [0., 0., 0.5, 500.],
        [0., 0., 0., 1.],
    ];
    occurrence_matrix(&mut g.instances[0], a, 0.001);
    occurrence_matrix(&mut g.instances[2], b, 0.001);
    let mut other = a;
    other[0][3] = 1e10;
    occurrence_matrix(&mut g.instances[1], other, 0.001);
    let DocumentGeometryV2::DefinitionEntity { entity } = &mut g.objects[1].geometry else {
        panic!()
    };
    let KernelEntityV2::Body { body } = std::sync::Arc::make_mut(entity) else {
        panic!()
    };
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0.5, 0.25, 0.125),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let mut s = KernelSessionV2::new("j2-occurrence").unwrap();
    s.import_document_atomic_at(0, g.clone(), model).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let rows = s.resolve_document_occurrence_leaves(&uid(62), 1).unwrap();
    let [row] = rows.as_slice() else {
        panic!("one shared leaf expected")
    };
    assert_eq!(row.root_instance_id, uid(62));
    assert_eq!(row.instance_path, vec![uid(62), uid(64)]);
    assert_eq!(row.definition_path, vec![uid(41), uid(40)]);
    assert_eq!(row.object_id, uid(61));
    assert_eq!(row.entity_id, entity_id("block-geometry-01"));
    assert_eq!(
        row.definition_to_world,
        [
            [0., -1.5, 0., 100000002.5],
            [-2., 0.25, 0., -9999998.75],
            [0., 0., 1., 2.],
            [0., 0., 0., 1.],
        ]
    );
    assert_eq!(
        row.geometry_to_world,
        [
            [-1.5, 0., 0., 100000002.125],
            [0.25, 2., 0., -9999999.6875],
            [0., 0., 1., 2.125],
            [0., 0., 0., 1.],
        ]
    );
    assert!(row.orientation_reversed);
    assert_eq!(row.layer, uid(11));
    assert_eq!(row.material, None);
    assert_eq!(row.material_source, DocumentMaterialSourceV2::Layer);
    let chain = s.resolve_document_occurrence_factors(&uid(62), 1).unwrap();
    assert_eq!(chain.len(), 1);
    assert_eq!(
        chain[0].instance_metre_transforms,
        vec![
            g.instances[0].metre_transform,
            g.instances[2].metre_transform
        ]
    );
    assert_eq!(
        chain[0].geometry_to_definition,
        [
            [0., -1., 0., 0.5],
            [1., 0., 0., 0.25],
            [0., 0., 1., 0.125],
            [0., 0., 0., 1.],
        ]
    );
    assert!(chain[0].orientation_reversed);
    let second = s.resolve_document_occurrence_leaves(&uid(63), 1).unwrap();
    assert_eq!(second[0].object_id, row.object_id);
    assert_ne!(second[0].instance_path, row.instance_path);
    assert_eq!(second[0].definition_to_world[0][3], 10000002.5);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(s.document_graph(), Some(&g));
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-j2", &before).unwrap();
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&uid(62), 1)
            .unwrap(),
        rows
    );
    assert_eq!(
        cold.resolve_document_occurrence_factors(&uid(62), 1)
            .unwrap(),
        chain
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold
        .resolve_document_occurrence_leaves(&uid(62), 1)
        .is_err());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&uid(62), 1)
            .unwrap(),
        rows
    );
}

#[test]
fn j2_factorized_near_cardinal_orientation_keeps_source_and_reflection() {
    let (mut g, model) = fixture();
    let (sin, cos) = 90_f64.to_radians().sin_cos();
    assert_ne!(cos, 0.);
    let rotation = [
        [cos, -sin, 0., 0.],
        [sin, cos, 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let mut reflection = rotation;
    reflection[0][0] = -cos;
    reflection[1][0] = -sin;
    occurrence_matrix(&mut g.instances[0], rotation, 0.001);
    occurrence_matrix(&mut g.instances[1], reflection, 0.001);
    occurrence_matrix(&mut g.instances[2], occurrence_identity(), 0.001);
    let mut session = KernelSessionV2::new("near-cardinal-factors").unwrap();
    session.import_document_atomic_at(0, g.clone(), model).unwrap();
    let before = session.export_checkpoint_json().unwrap();
    let roots = [uid(62), uid(63)];
    let rows = session.resolve_document_occurrence_factors_batch(&roots, 2).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].instance_metre_transforms, vec![rotation, occurrence_identity()]);
    assert_eq!(rows[1].instance_metre_transforms, vec![reflection, occurrence_identity()]);
    assert!(!rows[0].orientation_reversed);
    assert!(rows[1].orientation_reversed);
    assert_eq!(rows[0].entity_id, rows[1].entity_id);
    assert_eq!(session.document_graph(), Some(&g));
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let cold = KernelSessionV2::import_checkpoint_json("cold-near-cardinal", &before).unwrap();
    assert_eq!(cold.resolve_document_occurrence_factors_batch(&roots, 2).unwrap(), rows);
    // Reuse the original native transform admission boundary, including
    // a truly singular and a nonsingular but uncertified cancellation case.
    for last in [1., 1f64.next_up()] {
        let uncertain = [[1., 1., 0., 0.], [1., last, 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
        assert!(check_document_affine(&uncertain).is_err());
        assert!(document_affine_reversed(&uncertain).is_err());
    }
}

#[test]
fn j2_occurrence_shared_dag_path_order_and_atomic_leaf_budget() {
    let (mut g, model) = fixture();
    let mut other = g.instances[2].clone();
    other.id = uid(65);
    g.definitions[1].members = vec![uid(65), uid(64)];
    g.instances.push(other);
    let mut s = KernelSessionV2::new("j2-shared").unwrap();
    s.import_document_atomic_at(0, g, model).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    for limit in [0, 1, 4097] {
        assert!(s
            .resolve_document_occurrence_leaves(&uid(62), limit)
            .is_err());
    }
    assert!(s.resolve_document_occurrence_leaves(&uid(64), 2).is_err()); // not model-owned
    assert!(s.resolve_document_occurrence_leaves(&uid(999), 2).is_err());
    let rows = s.resolve_document_occurrence_leaves(&uid(62), 2).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].instance_path, vec![uid(62), uid(65)]);
    assert_eq!(rows[1].instance_path, vec![uid(62), uid(64)]);
    assert_eq!(rows[0].object_id, rows[1].object_id);
    assert_eq!(rows[0].geometry_to_world, rows[1].geometry_to_world);
    let factors = s.resolve_document_occurrence_factors(&uid(62), 2).unwrap();
    let graph = s.document_graph().unwrap();
    for (flat, chain) in rows.iter().zip(&factors) {
        assert_eq!(chain.instance_path, flat.instance_path);
        assert_eq!(chain.definition_path, flat.definition_path);
        assert_eq!(chain.object_id, flat.object_id);
        assert_eq!(chain.entity_id, flat.entity_id);
        assert_eq!(chain.orientation_reversed, flat.orientation_reversed);
        assert_eq!(chain.layer, flat.layer);
        assert_eq!(chain.material, flat.material);
        assert_eq!(
            chain.instance_metre_transforms,
            chain
                .instance_path
                .iter()
                .map(|id| graph
                    .instances
                    .iter()
                    .find(|i| &i.id == id)
                    .unwrap()
                    .metre_transform)
                .collect::<Vec<_>>()
        );
    }
    for limit in [0, 1, 4097] {
        assert!(s
            .resolve_document_occurrence_factors(&uid(62), limit)
            .is_err());
    }
    assert!(s.resolve_document_occurrence_factors(&uid(64), 2).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn j2_occurrence_refuses_lost_nested_displacement_without_mutating_source() {
    let (mut g, model) = fixture();
    g.unit_system = 4;
    g.metres_per_unit = 1.;
    let mut a = occurrence_identity();
    a[0][3] = 1e8;
    let mut b = occurrence_identity();
    b[0][3] = 2f64.powi(-30);
    occurrence_matrix(&mut g.instances[0], a, 1.);
    occurrence_matrix(&mut g.instances[1], a, 1.);
    occurrence_matrix(&mut g.instances[2], b, 1.);
    let mut s = KernelSessionV2::new("j2-loss").unwrap();
    // All individual instance matrices are independently valid.
    s.import_document_atomic_at(0, g, model).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(matches!(
        s.resolve_document_occurrence_leaves(&uid(62), 1),
        Err(super::super::KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry {
                operation: "resolve_document_occurrences",
                ..
            }
        ))
    ));
    let factors = s.resolve_document_occurrence_factors(&uid(62), 1).unwrap();
    assert_eq!(factors.len(), 1);
    assert_eq!(factors[0].instance_path, vec![uid(62), uid(64)]);
    assert_eq!(factors[0].instance_metre_transforms, vec![a, b]);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
}

#[test]
fn trusted_append_preview_durable_commit_preserves_graph_and_one_history() {
    use crate::brep::v2::command::KernelOutputV2;
    let (mut draft_graph, roots) = fixture();
    draft_graph.source_omissions.clear();
    let mut draft = KernelSessionV2::new("isolated-draft").unwrap();
    draft.import_document_atomic_at(0, draft_graph.clone(), roots.clone()).unwrap();
    let draft_archive = draft.export_checkpoint_json().unwrap();
    let draft = KernelSessionV2::import_checkpoint_json("cold-draft", &draft_archive).unwrap();
    let mut prior_graph = draft_graph.clone();
    prior_graph.groups.clear(); prior_graph.definitions.clear(); prior_graph.instances.clear();
    let mut existing = prior_graph.objects[0].clone();
    existing.id = uid(90); existing.name = "prior independent body".into();
    existing.mode = DocumentObjectModeV2::Normal;
    let body = crate::brep::v2::primitives::create_box(BodyId("existing-body".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(), 2., 3., 4.).unwrap();
    let peer = KernelEntityV2::Body {body};
    existing.geometry = DocumentGeometryV2::SessionEntity {id:peer.id()};
    prior_graph.objects=vec![existing];
    let mut current = KernelSessionV2::new("existing-doc").unwrap();
    current.import_document_atomic_at(0, prior_graph.clone(), vec![peer.clone()]).unwrap();
    let before=current.export_checkpoint_json().unwrap();
    assert!(current.preview_append_document_at("owner".into(),0,&draft).is_err());
    assert_eq!(current.export_checkpoint_json().unwrap(),before);
    let KernelOutputV2::Preview {lease,..}=current.preview_append_document_at("owner".into(),1,&draft).unwrap().output else {panic!("expected native lease")};
    let mut merged=prior_graph.clone();
    merged.objects.extend(draft_graph.objects.clone());
    merged.definitions=draft_graph.definitions.clone(); merged.instances=draft_graph.instances.clone(); merged.groups=draft_graph.groups.clone();
    assert_eq!(current.preview_document_graph(&lease).unwrap(), Some(&merged));
    assert_eq!(current.document_graph(),Some(&prior_graph)); assert_eq!(current.history_depths(),(1,0));
    let failed=current.commit_preview_with_checkpoint_at(1,&lease,|_,_|Err::<(),_>("storage failed")).unwrap();
    assert_eq!(failed.unwrap_err(),"storage failed");
    assert_eq!(current.document_graph(),Some(&prior_graph));
    let mut persisted=String::new();
    let reply=current.commit_preview_with_checkpoint_at(1,&lease,|archive,_|{persisted=archive.to_owned();Ok::<(),()>(())}).unwrap().unwrap();
    assert_eq!(reply.revision,2); assert_eq!(current.history_depths(),(2,0));
    assert_eq!(current.document_graph(),Some(&merged)); assert_eq!(current.entity(&peer.id()),Some(&peer));
    for entity in &roots {
        assert_eq!(current.entity(&entity.id()),Some(entity));
        assert!(Arc::ptr_eq(&current.entities[&entity.id()], &draft.entities[&entity.id()]),
            "certified exact incoming root is shared rather than cloned");
    }
    assert_eq!(current.export_checkpoint_json().unwrap(),persisted);
    for compact in [false, true] {
        let export = |s: &KernelSessionV2| if compact {s.export_checkpoint_json_compact()} else {s.export_checkpoint_json_legacy()};
        let archive = export(&current).unwrap();
        let restored = KernelSessionV2::import_checkpoint_json("append-carrier", &archive).unwrap();
        assert_eq!(export(&restored).unwrap(), archive);
        assert_eq!(restored.document_graph(),Some(&merged));
        assert_eq!(restored.history_depths(),(2,0));
    }
    assert!(current.commit_preview_with_checkpoint_at(1,&lease,|_,_|Ok::<(),()>(())).is_err());
    let mut cold=KernelSessionV2::import_checkpoint_json("cold-target",&persisted).unwrap();
    assert_eq!(cold.document_graph(),Some(&merged)); assert_eq!(cold.entity(&peer.id()),Some(&peer));
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&prior_graph)); assert_eq!(cold.entity(&peer.id()),Some(&peer));
    for entity in &roots {assert!(cold.entity(&entity.id()).is_none());}
    // Reusing retired identities as a new append must not impersonate redo.
    assert!(cold.preview_append_document_at("owner".into(),3,&draft).is_err());
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&merged)); assert_eq!(cold.history_depths(),(2,0));
    assert_eq!(draft.export_checkpoint_json().unwrap(),draft_archive);
}
#[test]
fn trusted_append_into_blank_or_loose_native_document_one_undo() {
    use crate::brep::v2::command::KernelOutputV2;
    let (mut graph, roots)=fixture(); graph.source_omissions.clear();
    let mut source=KernelSessionV2::new("blank-source").unwrap();
    source.import_document_atomic_at(0,graph.clone(),roots.clone()).unwrap();
    let archive=source.export_checkpoint_json().unwrap();
    let source=KernelSessionV2::import_checkpoint_json("cold-source",&archive).unwrap();
    for loose in [false,true] {
        let mut target=KernelSessionV2::new("blank-target").unwrap();
        let id=BodyId("unbound-existing".into());
        if loose {
            target.execute(KernelCommandV2::Box{id:id.clone(),placement:RigidPlacement::try_from(Plane::xy()).unwrap(),width:2.,depth:3.,height:4.}).unwrap();
        }
        let entity=target.entity(&entity_id("unbound-existing")).cloned();
        let rev=target.revision();
        let KernelOutputV2::Preview{lease,..}=target.preview_append_document_at("owner".into(),rev,&source).unwrap().output else {panic!("native preview")};
        assert_eq!(target.preview_document_graph(&lease).unwrap(),Some(&graph));
        assert!(target.document_graph().is_none());
        let mut saved=String::new();
        target.commit_preview_with_checkpoint_at(rev,&lease,|cp,_|{saved=cp.to_owned();Ok::<(),()>(())}).unwrap().unwrap();
        assert_eq!(target.revision(),rev+1);
        let mut cold=KernelSessionV2::import_checkpoint_json("cold-blank",&saved).unwrap();
        assert_eq!(cold.document_graph(),Some(&graph));
        assert_eq!(cold.entity(&entity_id("unbound-existing")),entity.as_ref());
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert!(cold.document_graph().is_none());
        assert_eq!(cold.entity(&entity_id("unbound-existing")),entity.as_ref());
        for r in &roots { assert!(cold.entity(&r.id()).is_none()); }
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(cold.document_graph(),Some(&graph));
        for r in &roots { assert_eq!(cold.entity(&r.id()),Some(r)); }
    }
}
#[test]
fn workbench_export_subsets_keep_real_nested_block_and_selected_group_members() {
    use crate::brep::v2::workbench_exchange::export_scope;
    let (graph, entities) = fixture();
    let mut source = KernelSessionV2::new("export-source").unwrap();
    source.import_document_atomic_at(0,graph,entities).unwrap();
    let before=source.export_checkpoint_json().unwrap();
    let subset=export_scope(&source,Some(&[uid(62).0]),Some(9)).unwrap();
    let g=subset.document_graph().unwrap();
    assert_eq!(g.unit_system,9);
    assert_eq!(g.definitions.len(),2);
    assert_eq!(g.instances.len(),2);
    assert_eq!(g.objects.len(),1);
    assert_eq!(subset.entities().count(),0);
    assert_eq!(g.groups[0].members,vec![uid(62)]);
    let root=g.instances.iter().find(|i|i.id==uid(62)).unwrap();
    assert!((root.metre_transform[0][3]-1.).abs()<1e-12);
    let all=export_scope(&source,Some(&[uid(30).0]),Some(2)).unwrap();
    assert_eq!(all.document_graph().unwrap().instances.len(),3);
    assert_eq!(all.entities().count(),1);
    assert_eq!(source.export_checkpoint_json().unwrap(),before);
}

#[test]
fn workbench_exchange_import_is_one_reversible_native_document() {
    let (graph,entities)=fixture();
    let mut target=KernelSessionV2::new("exchange-import-target").unwrap();
    let wire=serde_json::to_string(&KernelCommandV2::ImportExchangeDocument {graph:graph.clone(),entities:entities.clone()}).unwrap();
    let cmd:KernelCommandV2=serde_json::from_str(&wire).unwrap();
    target.execute_at(0,cmd).unwrap();
    assert_eq!(target.document_graph(),Some(&graph));
    assert_eq!(target.entities().count(),1);
    target.execute_at(1,KernelCommandV2::Undo{}).unwrap();
    assert!(target.document_graph().is_none());
    target.execute_at(2,KernelCommandV2::Redo{}).unwrap();
    assert_eq!(target.document_graph(),Some(&graph));
    let cold=KernelSessionV2::import_checkpoint_json("exchange-cold",&target.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.document_graph(),Some(&graph));
}

#[test]
fn structured_exchange_native_nested_group_survives_cold_open() {
    let (mut graph,entities)=fixture();
    graph.groups.push(DocumentGroupV2{id:uid(31),name:"Building".into(),members:vec![uid(30)]});
    let mut target=KernelSessionV2::new("nested-exchange").unwrap();
    target.execute_at(0,KernelCommandV2::ImportExchangeDocument{graph:graph.clone(),entities}).unwrap();
    let saved=target.export_checkpoint_json().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("nested-exchange-cold",&saved).unwrap();
    assert_eq!(cold.document_graph(),Some(&graph));
    let selected=crate::brep::v2::workbench_exchange::export_scope(&cold,Some(&[uid(31).0]),None).unwrap();
    assert_eq!(selected.document_graph().unwrap().groups,graph.groups);
}


#[test]
fn native_append_index_still_rejects_existing_embedded_geometry_alias_atomically() {
    let (mut graph, entities) = fixture();
    graph.source_omissions.clear();
    let mut target=KernelSessionV2::new("indexed-append-target").unwrap();
    target.import_document_atomic_at(0, graph.clone(), entities).unwrap();
    let DocumentGeometryV2::DefinitionEntity {entity} = &graph.objects[1].geometry else {panic!("fixture embedded body")};
    let aliased=entity.as_ref().clone();
    // Both input documents are independently valid. The incoming model root
    // deliberately has the same native geometry handle as a retained member.
    graph.groups.clear();
    graph.definitions.clear();
    graph.instances.clear();
    graph.objects.truncate(1);
    graph.objects[0].id=uid(90);
    graph.objects[0].geometry=DocumentGeometryV2::SessionEntity {id:aliased.id()};
    let mut source=KernelSessionV2::new("indexed-append-source").unwrap();
    source.import_document_atomic_at(0,graph,vec![aliased.clone()]).unwrap();
    let before=target.export_checkpoint_json().unwrap();
    let source_before=source.export_checkpoint_json().unwrap();
    assert!(target.document.as_ref().unwrap().has_embedded_geometry(&aliased.id()));
    let refused=target.preview_append_document_at("owner".into(),1,&source).unwrap_err();
    assert!(refused.to_string().contains("append geometry identity"));
    assert_eq!(target.export_checkpoint_json().unwrap(),before);
    assert_eq!(source.export_checkpoint_json().unwrap(),source_before);
    assert_eq!(target.history_depths(),(1,0));
    assert!(target.active_preview().is_none());
}
