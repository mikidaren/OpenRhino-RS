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
    let DocumentGeometryV2::DefinitionEntity { entity } = &g.objects[0].geometry else {
        panic!("expected embedded definition geometry");
    };
    assert!(std::ptr::eq(
        entity.body().unwrap(),
        s.body(&e("stock")).unwrap()
    ));
    assert_eq!(
        g.objects[0].geometry,
        DocumentGeometryV2::DefinitionEntity {
            entity: original.clone().into()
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
            entity: replacement.into()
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

fn repeat_box(name: &str, x: f64, y: f64) -> KernelEntityV2 {
    KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId(name.into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x, y, 0.),
                ..Plane::xy()
            })
            .unwrap(),
            0.5,
            0.5,
            0.5,
        )
        .unwrap(),
    }
}
fn station_graph(sentinel: [f64; 2], locked: bool) -> DocumentGraphV2 {
    let mut g = graph();
    g.definitions = vec![definition(20, vec![u(2), u(3), u(4), u(5)])];
    g.objects = (0..4)
        .map(|i| {
            let (x, y) = if i == 3 {
                (sentinel[0], sentinel[1])
            } else {
                (3. * i as f64, 0.)
            };
            DocumentObjectV2 {
                id: u(i + 2),
                name: format!("member {i}"),
                owner: DocumentOwnerV2::Definition { id: u(20) },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: u(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::DefinitionEntity {
                    entity: repeat_box(&format!("rep-{i}"), x, y).into(),
                },
            }
        })
        .collect();
    g.instances = vec![instance(21, 20, 1., 0.), instance(22, 20, 1., 20.)];
    if locked {
        g.instances[1].mode = DocumentObjectModeV2::Locked;
    }
    g.groups = vec![DocumentGroupV2 {
        id: u(23),
        name: "repeat occurrences".into(),
        members: vec![u(21), u(22)],
    }];
    g
}
fn station_edit(
    objects: Vec<DocumentIdV2>,
    from: i64,
    to: i64,
) -> crate::brep::v2::command::KernelCommandV2 {
    crate::brep::v2::command::KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::RespaceBodyStations {
            definition: u(20),
            ordered_objects: objects,
            axis: DefinitionAxisV2::X,
            expected_pitch_mm: from,
            new_pitch_mm: to,
        }),
    }
}
#[test]
fn definition_brep_shares_unchanged_geometry_across_history() {
    use crate::brep::v2::{command::KernelCommandV2, types::BrepBodyV2};

    fn body(graph: &DocumentGraphV2, index: usize) -> &BrepBodyV2 {
        let DocumentGeometryV2::DefinitionEntity { entity } = &graph.objects[index].geometry else {
            panic!("expected embedded definition geometry");
        };
        entity.body().unwrap()
    }

    let original = station_graph([0., 3.], false);
    let mut session = open(original.clone(), vec![]);
    let before = session.document_graph().unwrap().clone();
    assert!(std::ptr::eq(body(&original, 1), body(&before, 1)));

    session
        .execute(station_edit(vec![u(2), u(3), u(4)], 3000, 4000))
        .unwrap();
    let after = session.document_graph().unwrap().clone();
    assert!(std::ptr::eq(body(&before, 0), body(&after, 0)));
    assert!(std::ptr::eq(body(&before, 3), body(&after, 3)));
    assert!(!std::ptr::eq(body(&before, 1), body(&after, 1)));
    assert_eq!(body(&before, 1).placement.frame().origin.x, 3.);
    assert_eq!(body(&after, 1).placement.frame().origin.x, 4.);
    assert_eq!(body(&before, 1).id, body(&after, 1).id);

    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(std::ptr::eq(
        body(&before, 1),
        body(session.document_graph().unwrap(), 1)
    ));
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(std::ptr::eq(
        body(&after, 1),
        body(session.document_graph().unwrap(), 1)
    ));
}

#[test]
fn same_definition_station_spacing_one_history_tick_and_cold_replay() {
    use crate::brep::v2::command::KernelCommandV2;
    let mut g = station_graph([0., 3.], false);
    let sentinel = repeat_box("unselected-world", 50., 0.);
    g.objects.push(DocumentObjectV2 {
        id: u(24),
        name: "Unselected root".into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: u(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity {
            id: e("unselected-world"),
        },
    });
    let mut s = open(g.clone(), vec![sentinel.clone()]);
    let old = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let depths = s.history_depths();
    let edit = station_edit(vec![u(2), u(3), u(4)], 3000, 4000);
    let wire = serde_json::to_string(&edit).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
    let reply = s.execute_at(rev, decoded).unwrap();
    assert_eq!(reply.revision, rev + 1);
    assert_eq!(s.history_depths(), (depths.0 + 1, 0));
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.definitions, g.definitions);
    assert_eq!(after.groups, g.groups);
    assert_eq!(after.layers, g.layers);
    assert_eq!(after.materials, g.materials);
    assert_eq!(after.instances, g.instances);
    assert_eq!(after.objects[0], g.objects[0]); // anchor byte-identical
    assert_eq!(after.objects[3], g.objects[3]); // unselected member byte-identical
    assert_eq!(s.entity(&e("unselected-world")), Some(&sentinel));
    for i in 1..3 {
        let a = &g.objects[i];
        let b = &after.objects[i];
        let DocumentGeometryV2::DefinitionEntity { entity: before } = &a.geometry else {
            panic!()
        };
        let DocumentGeometryV2::DefinitionEntity { entity: now } = &b.geometry else {
            panic!()
        };
        let expected = transform::move_body_mm(
            before.body().unwrap(),
            [1000 * i as i64, 0, 0],
            GEOMETRY_TOLERANCE,
        )
        .unwrap()
        .body;
        assert_eq!(now.body().unwrap(), &expected);
        assert_eq!(
            super::super::super::topology_refs(before.body().unwrap()),
            super::super::super::topology_refs(now.body().unwrap())
        );
        let mut restored = b.clone();
        restored.geometry = a.geometry.clone();
        assert_eq!(restored, *a);
    }
    for (root, base) in [(21, 0.), (22, 20.)] {
        let leaves = s.resolve_document_occurrence_leaves(&u(root), 16).unwrap();
        assert_eq!(leaves.len(), 4);
        for (id, x) in [(2, 0.), (3, 4.), (4, 8.)] {
            let leaf = leaves.iter().find(|v| v.object_id == u(id)).unwrap();
            assert_eq!(leaf.geometry_to_world[0][3], base + x);
        }
    }
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-repeat", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    assert_eq!(cold.entity(&e("unselected-world")), Some(&sentinel));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
    assert_eq!(cold.entity(&e("unselected-world")), Some(&sentinel));
    let mut grid = KernelSessionV2::import_checkpoint_json("grid-125", &old).unwrap();
    grid.execute(station_edit(vec![u(2), u(3), u(4)], 3000, 3125))
        .unwrap();
    let accepted = grid.document_graph().unwrap().clone();
    let leaves = grid.resolve_document_occurrence_leaves(&u(21), 16).unwrap();
    assert_eq!(
        leaves
            .iter()
            .find(|v| v.object_id == u(3))
            .unwrap()
            .geometry_to_world[0][3],
        3.125
    );
    assert_eq!(
        leaves
            .iter()
            .find(|v| v.object_id == u(4))
            .unwrap()
            .geometry_to_world[0][3],
        6.25
    );
    let mut reopened = KernelSessionV2::import_checkpoint_json(
        "cold-grid",
        &grid.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    reopened.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(reopened.document_graph(), Some(&g));
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(reopened.document_graph(), Some(&accepted));
    assert_ne!(old, cp);
}

#[test]
fn station_spacing_refusals_preserve_exact_graph_and_history() {
    let mut s = open(station_graph([0., 3.], false), vec![]);
    let orig = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let depths = s.history_depths();
    for edit in [
        station_edit(vec![u(2), u(3), u(4)], 3000, 3000),
        station_edit(vec![u(2), u(3), u(4)], 3000, 4001),
        station_edit(vec![u(2), u(3), u(4)], 2875, 4000),
        station_edit(vec![u(2), u(3), u(3)], 3000, 4000),
        station_edit(vec![u(2), u(99), u(4)], 3000, 4000),
        station_edit(vec![u(2), u(3), u(4)], 3000, 250),
    ] {
        assert!(s.execute_at(rev, edit).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), orig);
        assert_eq!(s.revision(), rev);
        assert_eq!(s.history_depths(), depths);
    }
    assert!(s
        .execute_at(rev + 1, station_edit(vec![u(2), u(3), u(4)], 3000, 4000))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), orig);
    let mut off = station_graph([0., 3.], false);
    off.objects[1].geometry = DocumentGeometryV2::DefinitionEntity {
        entity: repeat_box("rep-1", 3.125, 0.).into(),
    };
    let mut nonuniform = open(off, vec![]);
    let raw = nonuniform.export_checkpoint_json().unwrap();
    let rev = nonuniform.revision();
    let depths = nonuniform.history_depths();
    assert!(nonuniform
        .execute_at(rev, station_edit(vec![u(2), u(3), u(4)], 3000, 4000))
        .is_err());
    assert_eq!(nonuniform.export_checkpoint_json().unwrap(), raw);
    assert_eq!(nonuniform.history_depths(), depths);
    for (pos, lock) in [([4., 0.], false), ([3.5, 0.], false), ([0., 3.], true)] {
        let mut t = open(station_graph(pos, lock), vec![]);
        let old = t.export_checkpoint_json().unwrap();
        let r = t.revision();
        let h = t.history_depths();
        assert!(t
            .execute_at(r, station_edit(vec![u(2), u(3), u(4)], 3000, 4000))
            .is_err());
        assert_eq!(t.export_checkpoint_json().unwrap(), old);
        assert_eq!(t.history_depths(), h);
    }
}

#[test]
fn station_spacing_refuses_unproved_concave_envelope_contact() {
    let mut g = graph();
    g.definitions = vec![definition(20, vec![u(2), u(3)])];
    g.objects = (0..2)
        .map(|i| DocumentObjectV2 {
            id: u(i + 2),
            name: format!("station {i}"),
            owner: DocumentOwnerV2::Definition { id: u(20) },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: u(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: repeat_box(&format!("station-{i}"), 0.5 + i as f64, 2.).into(),
            },
        })
        .collect();
    g.instances = vec![instance(21, 20, 1., 0.)];
    g.objects.push(DocumentObjectV2 {
        id: u(6),
        name: "Concave neighbour".into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: u(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: e("neighbor") },
    });
    let neighbor = KernelEntityV2::Body {
        body: crate::brep::v2::architectural_mm::extrude_orthogonal_prism_mm(
            BodyId("neighbor".into()),
            [0, 0, 0],
            &[
                [0, 0],
                [10000, 0],
                [10000, 1000],
                [2000, 1000],
                [2000, 2000],
                [0, 2000],
            ],
            500,
            GEOMETRY_TOLERANCE,
        )
        .unwrap(),
    };
    let mut s = open(g, vec![neighbor]);
    let before = s.export_checkpoint_json().unwrap();
    let depths = s.history_depths();
    let rev = s.revision();
    let error = s
        .execute_at(rev, station_edit(vec![u(2), u(3)], 1000, 2500))
        .unwrap_err();
    assert!(
        error.to_string().contains("two certified solid boxes"),
        "{error}"
    );
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(s.history_depths(), depths);
}

#[test]
fn station_spacing_preserves_exact_box_contact_and_refuses_near_drift() {
    let mut g = station_graph([0., 3.], false);
    g.objects.push(DocumentObjectV2 {
        id: u(24),
        name: "Bearing display specimen".into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: u(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity {
            id: e("contact-box"),
        },
    });
    let box_ = crate::brep::v2::primitives::create_box(
        BodyId("contact-box".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(0., -2., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        10.,
        2.,
        0.5,
    )
    .unwrap();
    let mut good = open(g.clone(), vec![KernelEntityV2::Body { body: box_.clone() }]);
    let rev = good.revision();
    assert_eq!(
        good.execute_at(rev, station_edit(vec![u(2), u(3), u(4)], 3000, 3125))
            .unwrap()
            .revision,
        rev + 1
    );
    for mutate_master in [true, false] {
        let mut b = box_.clone();
        let eps = f64::EPSILON * 256.;
        if mutate_master {
            let Curve3D::Line { start, .. } = &mut b.edges[0].curve else {
                panic!()
            };
            start.x += eps;
        } else {
            let crate::brep::v2::PCurve2D::Line { start, .. } = &mut b.coedges[0].pcurve else {
                panic!()
            };
            start[0] += eps;
        }
        assert_ne!(b, box_);
        crate::brep::v2::validate::validate(&b, GEOMETRY_TOLERANCE).unwrap();
        assert!(
            crate::brep::v2::edit::certified_box_local_extents(&b, GEOMETRY_TOLERANCE).is_err()
        );
        let mut s = open(g.clone(), vec![KernelEntityV2::Body { body: b }]);
        let bytes = s.export_checkpoint_json().unwrap();
        let rev = s.revision();
        let h = s.history_depths();
        let err = s
            .execute_at(rev, station_edit(vec![u(2), u(3), u(4)], 3000, 3125))
            .unwrap_err();
        assert!(
            err.to_string().contains("two certified solid boxes"),
            "{err}"
        );
        assert_eq!(s.export_checkpoint_json().unwrap(), bytes);
        assert_eq!(s.history_depths(), h);
    }
}

fn atomic_block_scene() -> (DocumentGraphV2, Vec<KernelEntityV2>) {
    let mut g = graph();
    let mut child = g.layers[0].clone();
    child.id = u(10);
    child.name = "Active floor".into();
    child.parent = Some(u(1));
    g.layers.push(child);
    g.materials.push(DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: u(11),
        name: "Brick".into(),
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
    });
    g.objects[0].material = Some(u(11));
    g.objects[0].material_source = DocumentMaterialSourceV2::Object;
    let line = KernelEntityV2::Curve {
        id: e("line"),
        curve: Curve3D::Line {
            start: Vec3::new(6., 1., 0.),
            end: Vec3::new(7., 1., 0.),
        },
    };
    let sentinel = KernelEntityV2::Point {
        id: e("sentinel"),
        point: Vec3::new(12., 3., 4.),
    };
    for (id, name) in [(12, "line"), (13, "sentinel")] {
        g.objects.push(DocumentObjectV2 {
            id: u(id),
            name: name.into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: u(10),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: e(name) },
        });
    }
    // A selected existing occurrence can be nested without copying/flattening
    // its leaf; the other occurrence and the independent floor group stay put.
    g.definitions.push(definition(14, vec![u(15)]));
    g.objects.push(DocumentObjectV2 {
        id: u(15),
        name: "Existing definition leaf".into(),
        owner: DocumentOwnerV2::Definition { id: u(14) },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: u(10),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: KernelEntityV2::Point {
                id: e("nested-point"),
                point: Vec3::new(1., 2., 3.),
            }.into(),
        },
    });
    g.instances = vec![instance(16, 14, 1., 8.), instance(17, 14, 1., 16.)];
    g.groups.push(DocumentGroupV2 {
        id: u(18),
        name: "Other floor".into(),
        members: vec![u(13), u(17)],
    });
    (g, vec![stock(), line, sentinel])
}

fn atomic_block_input() -> BlockInitialDefinitionV2 {
    let members = vec![u(2), u(12), u(16)];
    let mut first = instance(21, 20, 1., 0.);
    first.layer = u(10);
    BlockInitialDefinitionV2 {
        definition: definition(20, members.clone()),
        model_objects: members,
        instance: first,
    }
}
fn atomic_block_command(
    input: BlockInitialDefinitionV2,
) -> crate::brep::v2::command::KernelCommandV2 {
    crate::brep::v2::command::KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::DefineWithInitialInstance(input)),
    }
}

#[test]
fn define_with_initial_instance_is_one_history_tick_and_keeps_authored_members() {
    use crate::brep::v2::command::{KernelCommandV2, KernelOutputV2};
    let (original, geometry) = atomic_block_scene();
    let mut s = open(original.clone(), geometry.clone());
    let before = s.export_checkpoint_json().unwrap();
    let base_revision = s.revision();
    let depth = s.history_depths();
    let nested_before = s.resolve_document_occurrence_leaves(&u(16), 8).unwrap()[0].clone();
    let independent = s.resolve_document_occurrence_leaves(&u(17), 8).unwrap();
    let input = atomic_block_input();
    let command = atomic_block_command(input.clone());
    let wire = serde_json::to_value(&command).unwrap();
    assert_eq!(
        wire["edit"]["edit"]["operation"],
        "define_with_initial_instance"
    );
    assert_eq!(
        wire["edit"]["edit"]["instance"]["id"],
        serde_json::json!(u(21))
    );
    assert_eq!(
        serde_json::from_value::<KernelCommandV2>(wire).unwrap(),
        command
    );
    assert!(s.execute_at(base_revision - 1, command.clone()).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    // No renderer-only geometry preview for a graph-bearing Block operation.
    assert!(s
        .execute(KernelCommandV2::Preview {
            owner: "block-preview".into(),
            base_revision,
            edit: Box::new(command.clone()),
        })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let reply = s.execute_at(base_revision, command).unwrap();
    assert_eq!(reply.revision, base_revision + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("one native graph edit required")
    };
    assert!(change.document_changed);
    assert_eq!(change.removed, vec![e("stock"), e("line")]);
    assert!(change.upserted.is_empty());
    assert!(s.entity(&e("stock")).is_none() && s.entity(&e("line")).is_none());
    assert_eq!(s.entity(&e("sentinel")), Some(&geometry[2]));
    let mut expected = original.clone();
    for (row, entity) in expected
        .objects
        .iter_mut()
        .filter(|r| r.id == u(2) || r.id == u(12))
        .zip(&geometry[..2])
    {
        row.owner = DocumentOwnerV2::Definition { id: u(20) };
        row.mode = DocumentObjectModeV2::DefinitionMember;
        row.geometry = DocumentGeometryV2::DefinitionEntity {
            entity: entity.clone().into(),
        };
    }
    expected.instances[0].owner = DocumentOwnerV2::Definition { id: u(20) };
    expected.instances[0].mode = DocumentObjectModeV2::DefinitionMember;
    expected.definitions.push(input.definition.clone());
    expected.instances.push(input.instance.clone());
    assert_eq!(s.document_graph(), Some(&expected));
    let leaves = s.resolve_document_occurrence_leaves(&u(21), 8).unwrap();
    assert_eq!(leaves.len(), 3);
    assert_eq!(
        leaves
            .iter()
            .map(|x| x.object_id.clone())
            .collect::<Vec<_>>(),
        vec![u(2), u(12), u(15)]
    );
    let nested = &leaves[2];
    assert_eq!(nested.instance_path, vec![u(21), u(16)]);
    assert_eq!(nested.entity_id, nested_before.entity_id);
    assert_eq!(nested.geometry_to_world, nested_before.geometry_to_world);
    assert_eq!(leaves[0].material, Some(u(11)));
    assert_eq!(leaves[0].material_source, DocumentMaterialSourceV2::Object);
    assert_eq!(
        s.resolve_document_occurrence_leaves(&u(17), 8).unwrap(),
        independent
    );
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-atomic-block", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(21), 8).unwrap(),
        leaves
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.history_depths(), (depth.0, 1));
    assert_eq!(cold.document_graph(), Some(&original));
    for entity in &geometry {
        assert_eq!(cold.entity(&entity.id()), Some(entity));
    }
    assert!(cold.resolve_document_occurrence_leaves(&u(21), 8).is_err());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(21), 8).unwrap(),
        leaves
    );
    // Foreign target ID in a checkpoint cannot be guessed or repaired.
    let mut bad: serde_json::Value = serde_json::from_str(&checkpoint).unwrap();
    let last = bad["edits"].as_array_mut().unwrap().last_mut().unwrap();
    last["document"]["instances"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["definition"] = serde_json::json!(u(99));
    assert!(KernelSessionV2::import_checkpoint_json("bad-atomic-block", &bad.to_string()).is_err());
}

#[test]
fn define_at_nonzero_base_preserves_world_geometry_and_nested_occurrences_in_one_history_item() {
    use crate::brep::v2::command::KernelCommandV2;
    let (original, geometry) = atomic_block_scene();
    let mut s = open(original.clone(), geometry.clone());
    let before = s.export_checkpoint_json().unwrap();
    let depth = s.history_depths();
    let nested_before = s.resolve_document_occurrence_leaves(&u(16), 8).unwrap()[0].clone();
    let independent = s.resolve_document_occurrence_leaves(&u(17), 8).unwrap();
    let mut input = atomic_block_input();
    let base = Vec3::new(2., -1., 0.5);
    for (i, value) in [base.x, base.y, base.z].into_iter().enumerate() {
        input.instance.native_transform[i][3] = value;
        input.instance.metre_transform[i][3] = value;
    }
    let command = |payload| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::DefineAtBaseWithInitialInstance(payload)),
    };
    let mut invalid = input.clone();
    invalid.instance.native_transform[0][0] = -1.;
    assert!(s.execute(command(invalid)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let wire = serde_json::to_value(command(input.clone())).unwrap();
    assert_eq!(wire["edit"]["edit"]["operation"], "define_at_base_with_initial_instance");
    s.execute(serde_json::from_value(wire).unwrap()).unwrap();
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let actual = s.document_graph().unwrap().clone();
    assert_eq!(actual.instances.last().unwrap(), &input.instance);
    assert!(s.entity(&e("stock")).is_none() && s.entity(&e("line")).is_none());
    assert_eq!(s.entity(&e("sentinel")), Some(&geometry[2]));
    let leaves = s.resolve_document_occurrence_leaves(&u(21), 8).unwrap();
    assert_eq!(leaves.iter().map(|x| x.object_id.clone()).collect::<Vec<_>>(), vec![u(2), u(12), u(15)]);
    let body_row = actual.objects.iter().find(|x| x.id == u(2)).unwrap();
    let DocumentGeometryV2::DefinitionEntity{entity} = &body_row.geometry else {panic!("definition body")};
    let body = entity.body().unwrap();
    let source = geometry[0].body().unwrap();
    assert_eq!(body.placement.frame().origin, source.placement.frame().origin-base);
    assert_eq!(body.vertices, source.vertices);
    assert_eq!(body.edges, source.edges);
    assert_eq!(body.faces, source.faces);
    assert_eq!(leaves[0].geometry_to_world[0][3], source.placement.frame().origin.x);
    assert_eq!(leaves[0].geometry_to_world[1][3], source.placement.frame().origin.y);
    assert_eq!(leaves[0].geometry_to_world[2][3], source.placement.frame().origin.z);
    assert_eq!(leaves[0].material, Some(u(11)));
    let line_row = actual.objects.iter().find(|x| x.id == u(12)).unwrap();
    let DocumentGeometryV2::DefinitionEntity { entity } = &line_row.geometry else {panic!("definition line")};
    let KernelEntityV2::Curve { curve: Curve3D::Line{start,end}, .. } = entity.as_ref() else {panic!("line")};
    let KernelEntityV2::Curve { curve: Curve3D::Line{start:original_start,end:original_end}, .. } = &geometry[1] else {panic!("source line")};
    assert_eq!(*start+base, *original_start);
    assert_eq!(*end+base, *original_end);
    assert_eq!(leaves[2].geometry_to_world, nested_before.geometry_to_world);
    assert_eq!(s.resolve_document_occurrence_leaves(&u(17), 8).unwrap(), independent);
    let saved = s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold-based-block", &saved).unwrap();
    assert_eq!(cold.document_graph(), Some(&actual));
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.document_graph(), Some(&original));
    for entity in &geometry { assert_eq!(cold.entity(&entity.id()),Some(entity)); }
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.resolve_document_occurrence_leaves(&u(21), 8).unwrap(), leaves);
    let placed = instance(22, 20, 1., 12.);
    cold.execute(KernelCommandV2::DocumentEdit {edit:DocumentEditV2::Block(BlockEditV2::Insert{instance:placed})}).unwrap();
    let next=cold.resolve_document_occurrence_leaves(&u(22),8).unwrap();
    assert_eq!(next[0].geometry_to_world[0][3], source.placement.frame().origin.x + 12. - base.x);
}

#[test]
fn define_with_initial_instance_failures_do_not_publish_or_consume_identities() {
    use crate::brep::v2::command::KernelCommandV2;
    let (original, geometry) = atomic_block_scene();
    let good = atomic_block_input();
    let mut s = open(original.clone(), geometry.clone());
    let before = s.export_checkpoint_json().unwrap();
    let mut invalid = Vec::new();
    let mut bad = good.clone();
    bad.instance.layer = u(99);
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.definition = u(14);
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.id = u(20);
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.id = u(17);
    invalid.push(bad);
    let mut bad = good.clone();
    bad.definition.id = u(14);
    bad.instance.definition = u(14);
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.id.0 = u(0xab).0.to_uppercase();
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.native_transform[0][3] = 0.125;
    bad.instance.metre_transform[0][3] = 0.125;
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.native_transform[0][0] = -1.;
    bad.instance.metre_transform[0][0] = -1.;
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.mode = DocumentObjectModeV2::Hidden;
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.owner = DocumentOwnerV2::Definition { id: u(14) };
    invalid.push(bad);
    let mut bad = good.clone();
    bad.instance.material = Some(u(11));
    bad.instance.material_source = DocumentMaterialSourceV2::Object;
    invalid.push(bad);
    let mut bad = good.clone();
    bad.model_objects.push(u(13));
    bad.definition.members = bad.model_objects.clone();
    invalid.push(bad); // grouped root
    let mut bad = good.clone();
    bad.model_objects.push(u(2));
    bad.definition.members = bad.model_objects.clone();
    invalid.push(bad);
    let mut bad = good.clone();
    bad.model_objects.reverse();
    invalid.push(bad);
    for input in invalid {
        assert!(s.execute(atomic_block_command(input)).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(s.document_graph(), Some(&original));
    }
    // Invalid Insert is rejected after a private Define; the input graph and
    // committed source session are both byte-stable.
    let mut candidate = original.clone();
    let mut bad = good.clone();
    bad.instance.layer = u(99);
    assert!(prepare_block_edit(
        &s,
        &mut candidate,
        BlockEditV2::DefineWithInitialInstance(bad)
    )
    .is_err());
    assert_eq!(candidate, original);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    // Source or destination hidden/locked, or unreviewed source omissions.
    for policy in 0..5 {
        let mut g = original.clone();
        match policy {
            0 => g.layers[0].locked = true, // ancestor
            1 => g.layers[0].visible = false,
            2 => g.objects[0].mode = DocumentObjectModeV2::Locked,
            3 => g.objects[0].mode = DocumentObjectModeV2::Hidden,
            _ => g.source_omissions.push(DocumentSourceOmissionV2 {
                type_code: 42,
                byte_length: 12,
            }),
        }
        let mut protected = open(g, geometry.clone());
        let checkpoint = protected.export_checkpoint_json().unwrap();
        assert!(protected
            .execute(atomic_block_command(good.clone()))
            .is_err());
        assert_eq!(protected.export_checkpoint_json().unwrap(), checkpoint);
    }
    // Destination-only protection must reject the private Insert without
    // changing otherwise editable sources.
    for locked in [false, true] {
        let mut g = original.clone();
        let mut target = g.layers[0].clone();
        target.id = u(19);
        target.name = "Protected destination".into();
        target.visible = locked;
        target.locked = locked;
        g.layers.push(target);
        let mut protected = open(g, geometry.clone());
        let mut bad = good.clone();
        bad.instance.layer = u(19);
        let checkpoint = protected.export_checkpoint_json().unwrap();
        assert!(protected.execute(atomic_block_command(bad)).is_err());
        assert_eq!(protected.export_checkpoint_json().unwrap(), checkpoint);
    }
    let mut no_graph = KernelSessionV2::new("no-block-graph").unwrap();
    let checkpoint = no_graph.export_checkpoint_json().unwrap();
    assert!(no_graph
        .execute(atomic_block_command(good.clone()))
        .is_err());
    assert_eq!(no_graph.export_checkpoint_json().unwrap(), checkpoint);
    // Prove failed destination Insert does not reserve either proposed UUID.
    s.execute(atomic_block_command(good.clone())).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let undone = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("retired-atomic-block", &undone).unwrap();
    let mut new_def = good.clone();
    new_def.definition.id = u(30);
    new_def.instance.definition = u(30);
    let mut new_instance = good.clone();
    new_instance.instance.id = u(31);
    for input in [good, new_def, new_instance] {
        assert!(s.execute(atomic_block_command(input.clone())).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), undone);
        assert!(cold.execute(atomic_block_command(input)).is_err());
        assert_eq!(cold.export_checkpoint_json().unwrap(), undone);
    }
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(21), 8)
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn define_with_initial_instance_wire_requires_named_records_and_bounded_selection() {
    use crate::brep::v2::command::KernelCommandV2;
    use serde_json::json;
    let valid = serde_json::to_value(atomic_block_command(atomic_block_input())).unwrap();
    let mut malformed = Vec::new();
    let mut v = valid.clone();
    v["edit"]["edit"]["extra"] = json!(true);
    malformed.push(v);
    let mut v = valid.clone();
    v["edit"]["edit"]["definition"]["extra"] = json!(true);
    malformed.push(v);
    let mut v = valid.clone();
    v["edit"]["edit"]["instance"]["extra"] = json!(true);
    malformed.push(v);
    let mut v = valid.clone();
    v["edit"]["edit"]["definition"] = json!([
        u(20),
        "Definition",
        "",
        "",
        "",
        0,
        1.,
        "",
        [u(2), u(12), u(16)]
    ]);
    malformed.push(v);
    let mut v = valid.clone();
    v["edit"]["edit"]["instance"] = json!([u(21),"Instance",{"kind":"model"},"normal",u(20),u(10),null,"layer",
        atomic_block_input().instance.native_transform,atomic_block_input().instance.metre_transform]);
    malformed.push(v);
    let mut v = valid.clone();
    v["edit"]["edit"]["model_objects"] = json!(vec![u(2); 4097]);
    malformed.push(v);
    let mut v = valid.clone();
    v["edit"]["edit"]
        .as_object_mut()
        .unwrap()
        .remove("instance");
    malformed.push(v);
    let mut v = valid.clone();
    let mut payload = valid["edit"]["edit"].clone();
    payload.as_object_mut().unwrap().remove("operation");
    v["edit"]["edit"] = json!(["define_with_initial_instance", payload]);
    malformed.push(v);
    for v in malformed {
        assert!(serde_json::from_value::<KernelCommandV2>(v).is_err());
    }
    let duplicate=valid.to_string().replace("\"operation\":\"define_with_initial_instance\"",
        "\"operation\":\"define_with_initial_instance\",\"operation\":\"define_with_initial_instance\"");
    assert_ne!(duplicate, valid.to_string());
    assert!(serde_json::from_str::<KernelCommandV2>(&duplicate).is_err());
}

#[test]
fn selected_instance_fork_is_one_step_cold_and_protects_shared_sibling() {
    use crate::brep::v2::command::KernelCommandV2;
    let mut g = graph();
    g.definitions.push(definition(3, vec![u(2), u(6)]));
    g.objects[0].owner = DocumentOwnerV2::Definition { id: u(3) };
    g.objects[0].mode = DocumentObjectModeV2::DefinitionMember;
    g.objects[0].geometry = DocumentGeometryV2::DefinitionEntity { entity: stock().into() };
    let mut second = g.objects[0].clone();
    second.id = u(6);
    let mut b = stock().body().unwrap().clone();
    b.id = BodyId("stock-two".into());
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0., 5., 0.),
        ..Plane::xy()
    })
    .unwrap();
    second.geometry = DocumentGeometryV2::DefinitionEntity {
        entity: KernelEntityV2::Body { body: b.clone() }.into(),
    };
    g.objects.push(second);
    g.instances = vec![instance(4, 3, 1., 0.), instance(5, 3, 1., 20.)];
    let mut s = open(g.clone(), vec![]);
    let before = s.export_checkpoint_json().unwrap();
    let sibling = s.resolve_document_occurrence_leaves(&u(4), 8).unwrap();
    let replacement = KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId(format!("fork-{}", u(11).0)),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            4.,
            3.,
            4.,
        )
        .unwrap(),
    };
    b.id = BodyId(format!("fork-{}", u(12).0));
    let good = BlockSelectedForkV2 {
        root: u(5),
        expected_definition: u(3),
        new_definition: u(10),
        new_name: "Selected family variant".into(),
        members: vec![
            BlockForkMemberV2 {
                source_object: u(2),
                expected_entity: e("stock"),
                new_object: u(11),
                replacement,
            },
            BlockForkMemberV2 {
                source_object: u(6),
                expected_entity: e("stock-two"),
                new_object: u(12),
                replacement: KernelEntityV2::Body { body: b },
            },
        ],
    };
    let cmd = |forks| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::ForkSelectedInstances { forks }),
    };
    let mut bad = good.clone();
    bad.members.pop();
    assert!(s.execute(cmd(vec![bad])).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut bad = good.clone();
    bad.expected_definition = u(90);
    assert!(s.execute(cmd(vec![bad])).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut bad = good.clone();
    bad.members[1].new_object = u(11);
    assert!(s.execute(cmd(vec![bad])).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut late_bad = good.clone();
    late_bad.root = u(99);
    assert!(s.execute(cmd(vec![good.clone(), late_bad])).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let depth = s.history_depths();
    let rev = s.revision();
    let wire = serde_json::to_string(&cmd(vec![good.clone()])).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
    s.execute(decoded).unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.definitions[0], g.definitions[0]);
    assert_eq!(&after.objects[..2], &g.objects[..]);
    assert_eq!(after.instances[0], g.instances[0]);
    let mut selected = g.instances[1].clone();
    selected.definition = u(10);
    assert_eq!(after.instances[1], selected);
    assert_eq!(
        s.resolve_document_occurrence_leaves(&u(4), 8).unwrap(),
        sibling
    );
    let target = s.resolve_document_occurrence_leaves(&u(5), 8).unwrap();
    assert_eq!(target.len(), 2);
    assert_eq!(target[0].entity_id, e(&format!("fork-{}", u(11).0)));
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("fork-cold", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(cold.document_graph(), Some(&after));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    assert_eq!(cold.history_depths(), (depth.0, 1));
    let undone = cold.export_checkpoint_json().unwrap();
    assert!(cold.execute(cmd(vec![good])).is_err());
    assert_eq!(cold.export_checkpoint_json().unwrap(), undone);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(5), 8).unwrap(),
        target
    );
}

#[test]
fn replace_definition_member_preserves_shared_occurrences_and_group_history() {
    use crate::brep::v2::{command::KernelCommandV2, measure::volume_centroid};
    let (mut g, mut entities) = atomic_block_scene();
    let coarse = entities.remove(0);
    g.objects[0].owner = DocumentOwnerV2::Definition { id: u(31) };
    g.objects[0].mode = DocumentObjectModeV2::DefinitionMember;
    g.objects[0].geometry = DocumentGeometryV2::DefinitionEntity {
        entity: coarse.clone().into(),
    };
    g.definitions.push(definition(31, vec![u(2)]));
    g.instances
        .extend([instance(32, 31, 1., 0.), instance(33, 31, 1., 20.)]);
    g.groups.push(DocumentGroupV2 {
        id: u(34),
        name: "Roots".into(),
        members: vec![u(32), u(33)],
    });
    g.groups.push(DocumentGroupV2 {
        id: u(35),
        name: "Detail".into(),
        members: vec![u(2)],
    });
    let mut s = open(g.clone(), entities.clone());
    let before = s.export_checkpoint_json().unwrap();
    let old_revision = s.revision();
    let old_depth = s.history_depths();
    let old_leaf = s.resolve_document_occurrence_leaves(&u(32), 8).unwrap();
    assert_eq!(old_leaf.len(), 1);
    assert_eq!(
        volume_centroid(coarse.body().unwrap(), 1e-9)
            .unwrap()
            .volume,
        24.
    );
    let part = |id: u32, x: f64| BlockReplacementMemberV2 {
        new_object: u(id),
        name: format!("Beam {id}"),
        replacement: KernelEntityV2::Body {
            body: crate::brep::v2::primitives::create_box(
                BodyId(format!("replace-{}", u(id).0)),
                RigidPlacement::try_from(Plane {
                    origin: Vec3::new(x, 0., 0.),
                    ..Plane::xy()
                })
                .unwrap(),
                0.5,
                3.,
                4.,
            )
            .unwrap(),
        },
    };
    let replacements = vec![part(40, 0.), part(41, 1.5)];
    let cmd = |expected_entity, replacements| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::ReplaceDefinitionMembers {
            definition: u(31),
            source_object: u(2),
            expected_entity,
            replacements,
        }),
    };
    assert!(s.execute(cmd(e("stale"), replacements.clone())).is_err());
    let mut bad = replacements.clone();
    bad[1].new_object = bad[0].new_object.clone();
    assert!(s.execute(cmd(e("stock"), bad)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let wire = serde_json::to_string(&cmd(e("stock"), replacements.clone())).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
    s.execute_at(old_revision, decoded).unwrap();
    assert_eq!(s.revision(), old_revision + 1);
    assert_eq!(s.history_depths(), (old_depth.0 + 1, 0));
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.instances, g.instances);
    assert_eq!(after.layers, g.layers);
    assert_eq!(after.materials, g.materials);
    assert_eq!(after.definitions[0], g.definitions[0]);
    let mut expected = g.definitions[1].clone();
    expected.members = vec![u(40), u(41)];
    assert_eq!(after.definitions[1], expected);
    assert_eq!(after.groups[..2], g.groups[..2]);
    assert_eq!(after.groups[2].members, vec![u(40), u(41)]);
    assert_eq!(after.objects[2..], g.objects[1..]);
    for (r, m) in after.objects[..2].iter().zip(&replacements) {
        assert_eq!(r.id, m.new_object);
        assert_eq!(r.name, m.name);
        assert_eq!(r.material, g.objects[0].material);
        assert_eq!(r.material_source, g.objects[0].material_source);
        assert_eq!(r.layer, g.objects[0].layer);
        assert_eq!(
            r.geometry,
            DocumentGeometryV2::DefinitionEntity {
                entity: m.replacement.clone().into()
            }
        );
        assert_eq!(
            volume_centroid(m.replacement.body().unwrap(), 1e-9)
                .unwrap()
                .volume,
            6.
        );
    }
    let leaves_a = s.resolve_document_occurrence_leaves(&u(32), 8).unwrap();
    let leaves_b = s.resolve_document_occurrence_leaves(&u(33), 8).unwrap();
    assert_eq!(leaves_a.len(), 2);
    assert_eq!(leaves_b.len(), 2);
    for (a, b) in leaves_a.iter().zip(&leaves_b) {
        assert_eq!(a.object_id, b.object_id);
        assert_eq!(a.material, Some(u(11)));
        assert_eq!(b.geometry_to_world[0][3] - a.geometry_to_world[0][3], 20.);
    }
    let archived = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-replace", &archived).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archived);
    assert_eq!(cold.document_graph(), Some(&after));
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(32), 8).unwrap(),
        leaves_a
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(32), 8).unwrap(),
        old_leaf
    );
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
    assert_eq!(
        cold.resolve_document_occurrence_leaves(&u(33), 8).unwrap(),
        leaves_b
    );
    for entity in entities {
        assert_eq!(cold.entity(&entity.id()), Some(&entity));
    }
}

#[test]
fn assemble_blocks_keeps_exact_sequential_graph_in_one_undo() {
    use crate::brep::v2::command::KernelCommandV2;
    let (mut g, mut entities) = atomic_block_scene();
    let second = KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId("other-stock".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            3.,
            2.,
            1.,
        )
        .unwrap(),
    };
    let mut row = g.objects[0].clone();
    row.id = u(35);
    row.name = "Second solid".into();
    row.geometry = DocumentGeometryV2::SessionEntity { id: second.id() };
    g.objects.push(row);
    entities.push(second);
    let blocks = vec![
        BlockAssemblyEntryV2 {
            definition: definition(31, vec![u(2)]),
            model_objects: vec![u(2)],
            instances: vec![instance(32, 31, 1., 20.), instance(33, 31, -1., 30.)],
        },
        BlockAssemblyEntryV2 {
            definition: definition(36, vec![u(35)]),
            model_objects: vec![u(35)],
            instances: vec![instance(37, 36, 1., -8.)],
        },
    ];
    let groups = vec![DocumentGroupV2 {
        id: u(38),
        name: "Assembly".into(),
        members: vec![u(32), u(33), u(37)],
    }];
    let cmd = |edit| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(edit),
    };
    let mut sequential = open(g.clone(), entities.clone());
    for b in blocks.clone() {
        sequential
            .execute(cmd(BlockEditV2::Define {
                definition: b.definition,
                model_objects: b.model_objects,
            }))
            .unwrap();
        for instance in b.instances {
            sequential
                .execute(cmd(BlockEditV2::Insert { instance }))
                .unwrap();
        }
    }
    for group in groups.clone() {
        sequential
            .execute(KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Group(GroupEditV2::Group {
                    id: group.id,
                    name: group.name,
                    members: group.members,
                }),
            })
            .unwrap();
    }
    let reference = sequential.document_graph().unwrap().clone();
    let mut s = open(g.clone(), entities.clone());
    let before = s.export_checkpoint_json().unwrap();
    let base = s.revision();
    let depth = s.history_depths();
    let bad = vec![DocumentGroupV2 {
        id: u(38),
        name: "Late invalid group".into(),
        members: vec![u(99)],
    }];
    assert!(s
        .execute(cmd(BlockEditV2::AssembleBlocks {
            blocks: blocks.clone(),
            groups: bad
        }))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let wire = serde_json::to_string(&cmd(BlockEditV2::AssembleBlocks { blocks, groups })).unwrap();
    s.execute_at(base, serde_json::from_str(&wire).unwrap())
        .unwrap();
    assert_eq!(s.document_graph(), Some(&reference));
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    assert_eq!(s.revision(), base + 1);
    assert!(s.entities().eq(sequential.entities()));
    for id in [u(32), u(33), u(37)] {
        assert_eq!(
            s.resolve_document_occurrence_leaves(&id, 8).unwrap(),
            sequential
                .resolve_document_occurrence_leaves(&id, 8)
                .unwrap()
        );
    }
    let bytes = s.export_checkpoint_json().unwrap();
    assert!(bytes.len() < sequential.export_checkpoint_json().unwrap().len());
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-assembly", &bytes).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), bytes);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    for entity in entities {
        assert_eq!(cold.entity(&entity.id()), Some(&entity));
    }
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&reference));
    assert!(cold.entities().eq(sequential.entities()));
}

#[test]
fn edit_definition_geometries_is_atomic_with_decimal_native_members() {
    use crate::brep::v2::{command::KernelCommandV2, measure::volume_centroid};
    let seed = |id: &str, y: i64, width: i64| {
        let mut native = KernelSessionV2::new("native-decimal-seed").unwrap();
        native
            .execute(KernelCommandV2::BoxBoundsMm {
                id: BodyId(id.into()),
                min_mm: [0, y, 0],
                max_mm: [width, y + 6000, 3000],
            })
            .unwrap();
        native.entity(&e(id)).unwrap().clone()
    };
    let (mut g, mut loose) = atomic_block_scene();
    let original = loose.remove(0);
    assert_eq!(original.id(), e("stock"));
    let a = seed("stock", 0, 200);
    let b = seed("second", 8000, 200);
    let c = seed("unchanged", 16000, 200);
    g.objects[0].owner = DocumentOwnerV2::Definition { id: u(70) };
    g.objects[0].mode = DocumentObjectModeV2::DefinitionMember;
    g.objects[0].geometry = DocumentGeometryV2::DefinitionEntity { entity: a.clone().into() };
    for (id, native) in [(71, b.clone()), (72, c.clone())] {
        let mut row = g.objects[0].clone();
        row.id = u(id);
        row.name = format!("Original member {id}");
        row.geometry = DocumentGeometryV2::DefinitionEntity { entity: native.into() };
        g.objects.push(row);
    }
    g.definitions.push(definition(70, vec![u(2), u(71), u(72)]));
    g.instances
        .extend([instance(73, 70, 1., 20.), instance(74, 70, -1., 40.)]);
    g.groups.push(DocumentGroupV2 {
        id: u(75),
        name: "Existing root group".into(),
        members: vec![u(73), u(74)],
    });
    let mut s = open(g.clone(), loose.clone());
    let before = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    let depth = s.history_depths();
    let members = vec![
        BlockGeometryReplacementV2 {
            object: u(2),
            expected_entity: e("stock"),
            replacement: seed("stock", 0, 240),
        },
        BlockGeometryReplacementV2 {
            object: u(71),
            expected_entity: e("second"),
            replacement: seed("second", 8000, 240),
        },
        BlockGeometryReplacementV2 {
            object: u(72),
            expected_entity: e("unchanged"),
            replacement: c.clone(),
        },
    ];
    let cmd = |roots, members| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::EditDefinitionGeometries {
            definition: u(70),
            expected_instances: roots,
            members,
        }),
    };
    let roots = vec![u(73), u(74)];
    // A partial blast-radius or late stale second member cannot publish the
    // already valid first member. Full unchanged requests are not history.
    assert!(s.execute(cmd(vec![u(73)], members.clone())).is_err());
    let mut stale = members.clone();
    stale[1].expected_entity = e("stale");
    assert!(s.execute(cmd(roots.clone(), stale)).is_err());
    let mut partial = members.clone();
    partial.pop();
    assert!(s.execute(cmd(roots.clone(), partial)).is_err());
    let mut original_members = members.clone();
    original_members[0].replacement = a.clone();
    original_members[1].replacement = b.clone();
    assert!(s.execute(cmd(roots.clone(), original_members)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let wire = serde_json::to_string(&cmd(roots.clone(), members.clone())).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
    s.execute_at(revision, decoded).unwrap();
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let mut expected = g.clone();
    for m in &members {
        expected
            .objects
            .iter_mut()
            .find(|o| o.id == m.object)
            .unwrap()
            .geometry = DocumentGeometryV2::DefinitionEntity {
            entity: m.replacement.clone().into(),
        };
    }
    assert_eq!(s.document_graph(), Some(&expected));
    for native in &loose {
        assert_eq!(s.entity(&native.id()), Some(native));
    }
    for m in &members[..2] {
        let volume = volume_centroid(m.replacement.body().unwrap(), 1e-9)
            .unwrap()
            .volume;
        assert!((volume - 4.32).abs() < 1e-9);
    }
    let original_volume = volume_centroid(a.body().unwrap(), 1e-9).unwrap().volume;
    assert!((original_volume - 3.6).abs() < 1e-9);
    let factors = s.resolve_document_occurrence_factors(&u(74), 8).unwrap();
    assert_eq!(factors.len(), 3);
    assert!(factors.iter().all(|f| f.orientation_reversed));
    let after = s.export_checkpoint_json().unwrap();
    let old_json: serde_json::Value = serde_json::from_str(&before).unwrap();
    let new_json: serde_json::Value = serde_json::from_str(&after).unwrap();
    for k in ["allocated", "allocated_topology"] {
        assert_eq!(old_json[k], new_json[k]);
    }
    // A legacy import-only /4 checkpoint has no reservation table until the
    // first explicit graph edit. That edit must reserve only its existing IDs.
    let reserved_before = old_json
        .get("allocated_document")
        .cloned()
        .unwrap_or_else(|| serde_json::to_value(graph_ids(&g)).unwrap());
    assert_eq!(new_json["allocated_document"], reserved_before);
    let mut cold = KernelSessionV2::import_checkpoint_json("decimal-cold", &after).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(cold.export_checkpoint_json().unwrap(), after);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    assert_eq!(cold.history_depths(), (depth.0, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    assert_eq!(
        cold.resolve_document_occurrence_factors(&u(74), 8).unwrap(),
        factors
    );
}

#[test]
fn edit_definitions_geometries_changes_distinct_definitions_in_one_history() {
    use crate::brep::v2::{command::KernelCommandV2, measure::volume_centroid};
    let seed = |id: &str, y: i64, width: i64| {
        let mut native = KernelSessionV2::new("native-multi-definition-seed").unwrap();
        native
            .execute(KernelCommandV2::BoxBoundsMm {
                id: BodyId(id.into()),
                min_mm: [0, y, 0],
                max_mm: [width, y + 6000, 3000],
            })
            .unwrap();
        native.entity(&e(id)).unwrap().clone()
    };
    let (mut g, mut loose) = atomic_block_scene();
    loose.remove(0);
    let template = g.objects.remove(0);
    let mut changes = Vec::new();
    for (def, root, ids, names) in [
        (90, 91, [92, 93], ["family-a-wall-a", "family-a-wall-b"]),
        (94, 95, [96, 97], ["family-b-wall-a", "family-b-wall-b"]),
    ] {
        let mut members = Vec::new();
        for (j, (id, name)) in ids.into_iter().zip(names).enumerate() {
            let mut row = template.clone();
            row.id = u(id);
            row.name = name.into();
            row.owner = DocumentOwnerV2::Definition { id: u(def) };
            row.mode = DocumentObjectModeV2::DefinitionMember;
            row.geometry = DocumentGeometryV2::DefinitionEntity {
                entity: seed(name, j as i64 * 8000, 200).into(),
            };
            g.objects.push(row);
            members.push(BlockGeometryReplacementV2 {
                object: u(id),
                expected_entity: e(name),
                replacement: seed(name, j as i64 * 8000, 240),
            });
        }
        g.definitions
            .push(definition(def, ids.into_iter().map(u).collect()));
        g.instances.push(instance(root, def, 1., def as f64));
        changes.push(BlockDefinitionGeometryEditV2 {
            definition: u(def),
            expected_instances: vec![u(root)],
            members,
        });
    }
    g.groups.push(DocumentGroupV2 {
        id: u(98),
        name: "Both definitions".into(),
        members: vec![u(91), u(95)],
    });
    let mut s = open(g.clone(), loose.clone());
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let depth = s.history_depths();
    let cmd = |definitions| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::EditDefinitionsGeometries { definitions }),
    };
    let mut late = changes.clone();
    late[1].members[1].expected_entity = e("stale");
    assert!(s.execute(cmd(late)).is_err());
    assert!(s
        .execute(cmd(vec![changes[0].clone(), changes[0].clone()]))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let wire = serde_json::to_string(&cmd(changes.clone())).unwrap();
    s.execute_at(rev, serde_json::from_str(&wire).unwrap())
        .unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let mut expected = g.clone();
    for d in &changes {
        for m in &d.members {
            expected
                .objects
                .iter_mut()
                .find(|o| o.id == m.object)
                .unwrap()
                .geometry = DocumentGeometryV2::DefinitionEntity {
                entity: m.replacement.clone().into(),
            };
            assert!(
                (volume_centroid(m.replacement.body().unwrap(), 1e-9)
                    .unwrap()
                    .volume
                    - 4.32)
                    .abs()
                    < 1e-9
            );
        }
    }
    assert_eq!(s.document_graph(), Some(&expected));
    for native in loose {
        assert_eq!(s.entity(&native.id()), Some(&native));
    }
    let after = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("multiple-definitions-cold", &after).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), after);
    assert_eq!(cold.document_graph(), Some(&expected));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
}

#[test]
fn replacement_batch_preserves_nested_shared_occurrences_and_one_history() {
    use crate::brep::v2::{command::KernelCommandV2, measure::volume_centroid};
    let body = |id: String, y: f64, x: f64, width: f64| KernelEntityV2::Body {
        body: crate::brep::v2::primitives::create_box(
            BodyId(id),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x, y, 0.),
                ..Plane::xy()
            })
            .unwrap(),
            width,
            3.,
            4.,
        )
        .unwrap(),
    };
    let (mut g, mut loose) = atomic_block_scene();
    loose.remove(0);
    let template = g.objects.remove(0);
    for (def, object, name, y) in [
        (70, 2, "stock", 0.),
        (70, 71, "source-b", 5.),
        (70, 72, "untouched-a", 10.),
        (75, 76, "source-c", 0.),
        (75, 77, "untouched-b", 5.),
    ] {
        let mut row = template.clone();
        row.id = u(object);
        row.name = name.into();
        row.owner = DocumentOwnerV2::Definition { id: u(def) };
        row.mode = DocumentObjectModeV2::DefinitionMember;
        row.geometry = DocumentGeometryV2::DefinitionEntity {
            entity: body(name.into(), y, 0., 2.).into(),
        };
        g.objects.push(row);
    }
    g.definitions.extend([
        definition(70, vec![u(2), u(71), u(72)]),
        definition(75, vec![u(76), u(77)]),
        definition(79, vec![u(80)]),
    ]);
    g.instances.extend([
        instance(73, 70, 1., 0.),
        instance(74, 70, -1., 20.),
        instance(78, 75, 1., 40.),
        instance(81, 79, 1., 60.),
    ]);
    let mut nested = instance(80, 70, 1., 2.);
    nested.owner = DocumentOwnerV2::Definition { id: u(79) };
    nested.mode = DocumentObjectModeV2::DefinitionMember;
    g.instances.push(nested);
    g.groups.push(DocumentGroupV2 {
        id: u(82),
        name: "Ordered components".into(),
        members: vec![u(2), u(76), u(71), u(72), u(74)],
    });
    g.groups.push(DocumentGroupV2 {
        id: u(83),
        name: "Unchanged model group".into(),
        members: vec![u(81), u(78)],
    });
    let mut s = open(g.clone(), loose.clone());
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let depth = s.history_depths();
    let part = |id: u32, y: f64, x: f64| BlockReplacementMemberV2 {
        new_object: u(id),
        name: format!("Part {id}"),
        replacement: body(format!("replace-{}", u(id).0), y, x, 0.5),
    };
    let edit = |source: u32, name: &str, first: u32, y: f64| BlockSourceReplacementV2 {
        source_object: u(source),
        expected_entity: e(name),
        replacements: vec![part(first, y, 0.), part(first + 1, y, 1.5)],
    };
    // Deliberately reverse source edits in the first definition: output member
    // and group order is governed by the authored old order, not request order.
    let plans = vec![
        BlockDefinitionReplacementV2 {
            definition: u(70),
            expected_members: vec![u(2), u(71), u(72)],
            expected_instances: vec![u(73), u(74), u(80), u(81)],
            edits: vec![edit(71, "source-b", 92, 5.), edit(2, "stock", 90, 0.)],
        },
        BlockDefinitionReplacementV2 {
            definition: u(75),
            expected_members: vec![u(76), u(77)],
            expected_instances: vec![u(78)],
            edits: vec![edit(76, "source-c", 94, 0.)],
        },
    ];
    let cmd = |definitions| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::ReplaceDefinitionMembersBatch { definitions }),
    };
    let mut late = plans.clone();
    late[1].edits[0].expected_entity = e("stale");
    assert!(s.execute(cmd(late)).is_err());
    let mut incomplete = plans.clone();
    incomplete[0].expected_instances.pop();
    assert!(s.execute(cmd(incomplete)).is_err());
    let mut wrong_order = plans.clone();
    wrong_order[0].expected_members.swap(0, 1);
    assert!(s.execute(cmd(wrong_order)).is_err());
    let mut duplicate = plans.clone();
    duplicate[1].edits[0].replacements[0] = duplicate[0].edits[0].replacements[0].clone();
    assert!(s.execute(cmd(duplicate)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let wire = serde_json::to_string(&cmd(plans.clone())).unwrap();
    s.execute_at(rev, serde_json::from_str(&wire).unwrap())
        .unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.instances, g.instances);
    assert_eq!(after.layers, g.layers);
    assert_eq!(after.materials, g.materials);
    assert_eq!(
        after
            .definitions
            .iter()
            .find(|d| d.id == u(70))
            .unwrap()
            .members,
        vec![u(90), u(91), u(92), u(93), u(72)]
    );
    assert_eq!(
        after
            .definitions
            .iter()
            .find(|d| d.id == u(75))
            .unwrap()
            .members,
        vec![u(94), u(95), u(77)]
    );
    assert_eq!(
        after.definitions.iter().find(|d| d.id == u(79)),
        g.definitions.iter().find(|d| d.id == u(79))
    );
    assert_eq!(
        after.groups.iter().find(|d| d.id == u(82)).unwrap().members,
        vec![u(90), u(91), u(94), u(95), u(92), u(93), u(72), u(74)]
    );
    assert_eq!(
        after.groups.iter().find(|d| d.id == u(83)),
        g.groups.iter().find(|d| d.id == u(83))
    );
    for old in &g.objects {
        if [u(2), u(71), u(76)].contains(&old.id) {
            assert!(!after.objects.iter().any(|o| o.id == old.id));
        } else {
            assert_eq!(after.objects.iter().find(|o| o.id == old.id), Some(old));
        }
    }
    for d in &plans {
        for edit in &d.edits {
            for m in &edit.replacements {
                let row = after.objects.iter().find(|o| o.id == m.new_object).unwrap();
                let orig = g
                    .objects
                    .iter()
                    .find(|o| o.id == edit.source_object)
                    .unwrap();
                assert_eq!(
                    (&row.owner, &row.layer, &row.material, &row.material_source),
                    (
                        &orig.owner,
                        &orig.layer,
                        &orig.material,
                        &orig.material_source
                    )
                );
                assert_eq!(
                    row.geometry,
                    DocumentGeometryV2::DefinitionEntity {
                        entity: m.replacement.clone().into()
                    }
                );
                assert_eq!(
                    volume_centroid(m.replacement.body().unwrap(), 1e-9)
                        .unwrap()
                        .volume,
                    6.
                );
            }
        }
    }
    for native in loose {
        assert_eq!(s.entity(&native.id()), Some(&native));
    }
    for (root, count) in [(73, 5), (74, 5), (78, 3), (81, 5)] {
        assert_eq!(
            s.resolve_document_occurrence_factors(&u(root), 8)
                .unwrap()
                .len(),
            count
        );
    }
    let nested_after = s.resolve_document_occurrence_factors(&u(81), 8).unwrap();
    assert!(nested_after
        .iter()
        .all(|f| f.instance_path == vec![u(81), u(80)]));
    let bytes = s.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("replacement-batch-cold", &bytes).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), bytes);
    assert_eq!(cold.document_graph(), Some(&after));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    assert_eq!(cold.history_depths(), (depth.0, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
    assert_eq!(
        cold.resolve_document_occurrence_factors(&u(81), 8).unwrap(),
        nested_after
    );
}

#[test]
fn mutual_group_and_block_nesting_define_and_explode() {
    use crate::brep::v2::command::KernelCommandV2;
    let (original, geometry) = atomic_block_scene();
    // atomic_block_scene has group u(18) = [u(13) sentinel, u(17) instance].
    // 1. DefineWithInitialInstance on COMPLETE group u(18) -> Group inside Block!
    let mut s = open(original.clone(), geometry.clone());
    let input = BlockInitialDefinitionV2 {
        definition: definition(30, vec![u(13), u(17)]),
        model_objects: vec![u(13), u(17)],
        instance: {
            let mut inst = instance(31, 30, 1., 0.);
            inst.layer = u(10);
            inst
        },
    };
    s.execute(atomic_block_command(input)).unwrap();
    let after = s.document_graph().unwrap();
    assert!(after.groups.iter().any(|g| g.id == u(18) && g.members == vec![u(13), u(17)]));
    assert!(after.definitions.iter().any(|d| d.id == u(30) && d.members == vec![u(13), u(17)]));
    let raw = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("group-in-block-cold", &raw).unwrap();
    assert_eq!(cold.document_graph(), Some(after));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&original));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(after));

    // 2. DefineWithInitialInstance on STRICT SUBSET inside group u(18) -> Block inside Group!
    let mut s2 = open(original.clone(), geometry);
    let sub_input = BlockInitialDefinitionV2 {
        definition: definition(40, vec![u(13)]),
        model_objects: vec![u(13)],
        instance: {
            let mut inst = instance(41, 40, 1., 0.);
            inst.layer = u(10);
            inst
        },
    };
    s2.execute(atomic_block_command(sub_input)).unwrap();
    let after2 = s2.document_graph().unwrap();
    let g18 = after2.groups.iter().find(|g| g.id == u(18)).unwrap();
    assert_eq!(g18.members, vec![u(41), u(17)]);
}

#[path = "session_document_block_revise_tests.rs"]
mod revise_tests;

#[test]
fn pencil_definition_splits_mirrored_stock_without_touching_model() {
    use crate::brep::v2::command::KernelCommandV2 as Cmd;
    let mut g = graph();
    g.objects[0].owner = DocumentOwnerV2::Definition { id: u(3) };
    g.objects[0].mode = DocumentObjectModeV2::DefinitionMember;
    g.objects[0].geometry = DocumentGeometryV2::DefinitionEntity { entity: stock().into() };
    g.definitions.push(definition(3, vec![u(2)]));
    g.instances = vec![instance(4, 3, -1., 10.), instance(5, 3, 1., 20.)];
    let mut s = open(g.clone(), vec![]);
    let stroke = |instance| Cmd::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::Pencil {
            instance, id: e("divider"), object_id: u(10),
            start: Vec3::new(9., 0., 4.), end: Vec3::new(9., 3., 4.),
        }),
    };
    assert!(s.execute(stroke(u(8))).is_err());
    assert_eq!(s.document_graph().unwrap(), &g);
    s.execute(stroke(u(4))).unwrap();
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.instances, g.instances);
    assert_eq!(after.objects.len(), 1);
    let DocumentGeometryV2::DefinitionEntity { entity } = &after.objects[0].geometry else { panic!() };
    assert_eq!(entity.body().unwrap().faces.len(), 7);
    assert_eq!(s.entities().count(), 0);
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.document_graph().unwrap(), &g);
    s.execute(Cmd::Redo {}).unwrap();
    assert_eq!(s.document_graph().unwrap(), &after);
}

#[test]
fn pencil_definition_closes_across_commands_and_keeps_an_independent_definition() {
    use crate::brep::v2::command::KernelCommandV2 as Cmd;
    let mut g = graph();
    g.objects[0].owner = DocumentOwnerV2::Definition { id: u(3) };
    g.objects[0].mode = DocumentObjectModeV2::DefinitionMember;
    g.objects[0].geometry = DocumentGeometryV2::DefinitionEntity { entity: stock().into() };
    let mut other = g.objects[0].clone();
    other.owner = DocumentOwnerV2::Definition { id: u(6) };
    other.id = u(7);
    other.geometry = DocumentGeometryV2::DefinitionEntity { entity: repeat_box("other", 0., 0.).into() };
    g.objects.push(other.clone());
    g.definitions = vec![definition(3, vec![u(2)]), definition(6, vec![u(7)])];
    g.instances = vec![instance(4, 3, -1., 10.), instance(5, 3, 1., 20.), instance(8, 6, 1., 0.)];
    let mut s = open(g.clone(), vec![]);
    let p = [(8., 4.),(10., 4.),(9., 5.),(8., 4.)].map(|(x,y)|Vec3::new(x,y,0.));
    for (i, pair) in p.windows(2).enumerate() {
        s.execute(Cmd::DocumentEdit {
            edit: DocumentEditV2::Block(BlockEditV2::Pencil {
                instance: u(4), id: e(&format!("edge{i}")), object_id: u(20+i as u32),
                start: pair[0], end: pair[1],
            }),
        }).unwrap();
    }
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.objects.len(), 3);
    assert_eq!(after.objects[1], other);
    assert_eq!(after.definitions[1], g.definitions[1]);
    assert_eq!(after.instances, g.instances);
    let DocumentGeometryV2::DefinitionEntity { entity } = &after.objects[2].geometry else { panic!() };
    assert_eq!(entity.body().unwrap().faces.len(), 1);
    s.execute(Cmd::Undo {}).unwrap();
    assert_eq!(s.document_graph().unwrap().objects.len(), 4);
    s.execute(Cmd::Redo {}).unwrap();
    assert_eq!(s.document_graph().unwrap(), &after);
}

#[test]
fn heal_painted_divider_keeps_area_winner_and_replays_both_bindings() {
    use crate::brep::v2::command::{EdgeTargetV2, KernelCommandV2 as Cmd};
    for x in [1., 3., 5.] {
        let mut source = KernelSessionV2::new("draw").unwrap();
        let pt = |x,y| Vec3::new(x,y,0.);
        let p = [pt(0.,0.),pt(6.,0.),pt(6.,6.),pt(0.,6.),pt(0.,0.)];
        for (i,(start,end)) in p.windows(2).map(|w|(w[0],w[1]))
            .chain([(pt(x,0.),pt(x,6.))]).enumerate() {
            source.execute(Cmd::SuperLine { id:e(&format!("line{i}")), start,end,layer:None,object_id:None }).unwrap();
        }
        let (id, entity) = source.entities().next().unwrap();
        let body = entity.body().unwrap();
        let lhs = |f:&crate::brep::v2::Face| {
            let outer = body.loops.iter().find(|l|Some(&l.id)==f.outer_loop.as_ref()).unwrap();
            outer.coedges.iter().any(|cid|{
                let c = body.coedges.iter().find(|c|&c.id==cid).unwrap();
                let edge = body.edges.iter().find(|edge|edge.id==c.edge).unwrap();
                let v = body.vertices.iter().find(|v|v.id==edge.start).unwrap();
                body.placement.world_point(v.position).unwrap().x==0.
            })
        };
        let winner = if x==3. { body.faces.iter().min_by_key(|f|&f.id).unwrap() }
            else { body.faces.iter().find(|f|lhs(f)==(x>3.)).unwrap() };
        let target = EdgeTargetV2 { body:body.id.clone(),edge:body.coedges.iter().find(|c|c.twin.is_some()).unwrap().edge.clone() };
        let mut g = graph();
        g.objects[0].geometry = DocumentGeometryV2::SessionEntity{id:id.clone()};
        let mut paint = atomic_block_scene().0.materials.remove(0);
        for (i,f) in body.faces.iter().enumerate(){
            paint.id=u(20+i as u32);
            paint.name=format!("Paint{i}");
            paint.diffuse=[(i*120) as u8,110,120,0];
            paint.face_bindings=vec![(u(2),f.id.0.clone())];
            g.materials.push(paint.clone());
        }
        let mut s = open(g.clone(),vec![entity.clone()]);
        s.execute(Cmd::HealEdge{target}).unwrap();
        assert_eq!(s.body(id).unwrap().faces[0].id,winner.id);
        let after = s.document_graph().unwrap();
        for (a,b) in after.materials.iter().zip(&g.materials) {
            if b.face_bindings[0].1==winner.id.0 { assert_eq!(a,b); }
            else { assert!(a.face_bindings.is_empty()); }
        }
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-painted",&s.export_checkpoint_json().unwrap()).unwrap();
        cold.execute(Cmd::Undo{}).unwrap();
        assert_eq!(cold.document_graph().unwrap(),&g);
        cold.execute(Cmd::Redo{}).unwrap();
        assert_eq!(cold.document_graph().unwrap(),after);
        cold.execute(Cmd::SuperLine{
            id:e("cut-again"), start:pt(0.,2.),end:pt(6.,2.),
            layer:Some(u(1)),object_id:Some(u(61)),
        }).unwrap();
        let split = cold.body(id).unwrap();
        assert_eq!(split.faces.len(), 2);
        let material = cold.document_graph().unwrap().materials.iter()
            .find(|m|!m.face_bindings.is_empty()).unwrap();
        assert_eq!(material.face_bindings.len(), 2);
        for f in &split.faces {
            assert_eq!(f.surface,winner.surface);
            assert!(material.face_bindings.contains(&(u(2),f.id.0.clone())));
        }
        let mut reopened = KernelSessionV2::import_checkpoint_json("cold-trims",&cold.export_checkpoint_json().unwrap()).unwrap();
        reopened.execute(Cmd::Undo{}).unwrap();
        assert_eq!(reopened.document_graph(),Some(after));
    }
}

#[test]
fn split_painted_canopy_retains_finish_through_cold_undo() {
    for painted in [false, true] {
        use crate::brep::v2::command::KernelCommandV2 as Cmd;
        let a = crate::NurbsCurve::line(Vec3::new(0., 0., 3.6), Vec3::new(6., 0., 3.6));
        let b = crate::NurbsCurve::line(Vec3::new(0., 3.6, 2.9), Vec3::new(6., 3.6, 4.1));
        let body =
            crate::brep::v2::sweep_extrude::create_loft(BodyId("stock".into()), &[a, b], 1e-9)
                .unwrap();
        let mut g = graph();
        let mut paint = atomic_block_scene().0.materials.remove(0);
        let face = body.faces[0].id.0.clone();
        paint.face_bindings = vec![(u(2), face.clone())];
        if painted {
            g.materials.push(paint);
        }
        let mut s = open(g.clone(), vec![KernelEntityV2::Body { body }]);
        s.execute(Cmd::SuperLineSplit {
            id: e("panel"),
            start: Vec3::new(0., 0., 5.),
            end: Vec3::new(6., 3.6, 5.),
            layer: Some(u(1)),
            object_id: Some(u(61)),
        })
        .unwrap();
        let after = s.document_graph().unwrap();
        assert_eq!(after.objects.len(), 2);
        if painted {
            assert_eq!(
                after.materials[0].face_bindings,
                vec![(u(2), face.clone()), (u(61), face)]
            );
        }
        let mut cold =
            KernelSessionV2::import_checkpoint_json("canopy", &s.export_checkpoint_json().unwrap())
                .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.document_graph().unwrap(), &g);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.document_graph().unwrap(), after);
    }
}

#[test]
fn split_wall_without_metadata_change_roundtrips() {
    use crate::brep::v2::command::KernelCommandV2 as Cmd;
    let body = crate::brep::v2::primitives::create_cylinder(
        BodyId("stock".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        5.4,
        14.4,
    )
    .unwrap();
    let mut s = open(graph(), vec![KernelEntityV2::Body { body }]);
    s.execute(Cmd::SuperLineRing {
        id: e("level"),
        point: Vec3::new(0., -5.4, 3.6),
        layer: Some(u(1)),
        object_id: Some(u(61)),
    })
    .unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("wall", &s.export_checkpoint_json().unwrap())
            .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(
        cold.body(&e("stock")).unwrap(),
        s.body(&e("stock")).unwrap()
    );
}

#[test]
fn shared_wall_control_reads_cold_geometry_and_one_history() {
    use crate::brep::v2::{command::KernelCommandV2, edit::WallThicknessAxisV1};
    let seed = |id: &str, min_mm: [i64; 3], max_mm: [i64; 3]| {
        let mut s = KernelSessionV2::new("wall-seed").unwrap();
        s.execute(KernelCommandV2::BoxBoundsMm {
            id: BodyId(id.into()),
            min_mm,
            max_mm,
        })
        .unwrap();
        s.entity(&e(id)).unwrap().clone()
    };
    let wall = seed("stock", [-120, 0, 0], [120, 6000, 3000]);
    let other = seed("unchanged", [2000, 0, 0], [2200, 6000, 3000]);
    let mut g = graph();
    g.objects[0].owner = DocumentOwnerV2::Definition { id: u(70) };
    g.objects[0].mode = DocumentObjectModeV2::DefinitionMember;
    g.objects[0].geometry = DocumentGeometryV2::DefinitionEntity { entity: wall.into() };
    let mut row = g.objects[0].clone();
    row.id = u(71);
    row.geometry = DocumentGeometryV2::DefinitionEntity { entity: other.into() };
    g.objects.push(row);
    g.definitions.push(definition(70, vec![u(2), u(71)]));
    g.instances
        .extend([instance(73, 70, 1., 20.), instance(74, 70, -1., 40.)]);
    g.groups.push(DocumentGroupV2 {
        id: u(75),
        name: "Wall family".into(),
        members: vec![u(73), u(74)],
    });
    let s = open(g.clone(), vec![]);
    let state = s
        .inspect_definition_wall_thickness(&u(70), &u(2), WallThicknessAxisV1::X)
        .unwrap();
    assert_eq!(state.thickness_mm, 240);
    assert_eq!(state.affected_instances, vec![u(73), u(74)]);
    // The immutable association is saved separately by the owner. No current
    // thickness belongs in the saved binding, and no model is consulted.
    let binding = serde_json::to_string(&state.binding).unwrap();
    let archive = s.export_checkpoint_json().unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("wall-cold", &archive).unwrap();
    let binding: DefinitionWallThicknessBindingV1 = serde_json::from_str(&binding).unwrap();
    assert_eq!(s.read_definition_wall_thickness(&binding).unwrap(), state);
    let rev = s.revision();
    let depth = s.history_depths();
    let command = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::SetWallThickness {
            binding: binding.clone(),
            expected_instances: state.affected_instances.clone(),
            new_thickness_mm: 200,
        }),
    };
    let preview = s
        .execute(KernelCommandV2::Preview {
            owner: "wall-parameter".into(),
            base_revision: rev,
            edit: Box::new(command),
        })
        .unwrap();
    let crate::brep::v2::command::KernelOutputV2::Preview { lease, .. } = preview.output else {
        panic!("expected preview")
    };
    assert_eq!(s.revision(), rev);
    assert_eq!(
        s.read_definition_wall_thickness(&binding)
            .unwrap()
            .thickness_mm,
        240
    );
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    assert_eq!(
        s.read_definition_wall_thickness(&binding)
            .unwrap()
            .thickness_mm,
        200
    );
    let changed = s.document_graph().unwrap().clone();
    assert_eq!(changed.instances, g.instances);
    assert_eq!(changed.definitions, g.definitions);
    assert_eq!(changed.groups, g.groups);
    assert_eq!(changed.objects[1], g.objects[1]);
    let DocumentGeometryV2::DefinitionEntity { entity: a } = &g.objects[0].geometry else {
        panic!()
    };
    let DocumentGeometryV2::DefinitionEntity { entity: b } = &changed.objects[0].geometry else {
        panic!()
    };
    assert_eq!(a.id(), b.id());
    assert_eq!(
        super::super::super::topology_refs(a.body().unwrap()),
        super::super::super::topology_refs(b.body().unwrap())
    );
    let before = a.body().unwrap();
    let after = b.body().unwrap();
    assert_eq!(before.placement, after.placement);
    assert_eq!(
        before
            .vertices
            .iter()
            .map(|v| (v.position.y, v.position.z))
            .collect::<Vec<_>>(),
        after
            .vertices
            .iter()
            .map(|v| (v.position.y, v.position.z))
            .collect::<Vec<_>>()
    );
    let saved = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("wall-cold2", &saved).unwrap();
    assert_eq!(
        cold.read_definition_wall_thickness(&binding)
            .unwrap()
            .thickness_mm,
        200
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&g));
    assert_eq!(
        cold.read_definition_wall_thickness(&binding)
            .unwrap()
            .thickness_mm,
        240
    );
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&changed));
    assert_eq!(
        cold.read_definition_wall_thickness(&binding)
            .unwrap()
            .thickness_mm,
        200
    );
}

#[test]
fn fixed_window_pair_resizes_existing_native_definitions_and_retains_history() {
    use crate::brep::v2::command::{KernelCommandV2, KernelOutputV2};
    let mut g = graph();
    let base = g.objects[0].clone();
    g.objects.clear();
    // Distinct definition data and translated body-local charts, matching the
    // representation already emitted by the fixed-window family compiler.
    let host = [
        ([0, 0, 0], [1000, 240, 3200]),
        ([2300, 0, 0], [4000, 240, 3200]),
        ([1000, 0, 0], [2300, 240, 800]),
        ([1000, 0, 1800], [2300, 240, 3200]),
    ];
    let win = [
        ([500, 0, 100], [580, 120, 1100]),
        ([1720, 0, 100], [1800, 120, 1100]),
        ([580, 0, 100], [1720, 120, 180]),
        ([580, 0, 1020], [1720, 120, 1100]),
        ([580, 50, 180], [1720, 70, 1020]),
    ];
    for (def, boxes) in [(80, host.as_slice()), (81, win.as_slice())] {
        let mut members = vec![];
        for (j, (lo, hi)) in boxes.iter().enumerate() {
            let n = 100 + 10 * (def - 80) + j as u32;
            let id = BodyId(format!("member-{n}"));
            let size = std::array::from_fn(|i| hi[i] - lo[i]);
            let body = crate::brep::v2::architectural_mm::box_mm(id, *lo, size).unwrap();
            let mut row = base.clone();
            row.id = u(n);
            row.name = format!("member {n}");
            row.owner = DocumentOwnerV2::Definition { id: u(def) };
            row.mode = DocumentObjectModeV2::DefinitionMember;
            row.geometry = DocumentGeometryV2::DefinitionEntity {
                entity: Arc::new(KernelEntityV2::Body { body }),
            };
            members.push(row.id.clone());
            g.objects.push(row);
        }
        g.definitions.push(definition(def, members));
    }
    let untouched = g.objects[0].clone();
    for (n, offset) in [(0, 0.), (1, 5.)] {
        let h = instance(120 + n, 80, 1., offset);
        let mut w = instance(130 + n, 81, 1., offset + 0.5);
        w.metre_transform[1][3] = 0.06;
        w.metre_transform[2][3] = 0.7;
        w.native_transform = w.metre_transform;
        g.groups.push(DocumentGroupV2 {
            id: u(140 + n),
            name: format!("pair {n}"),
            members: vec![h.id.clone(), w.id.clone()],
        });
        g.instances.extend([h, w]);
    }
    let mut s = open(g.clone(), vec![]);
    let state = s.inspect_definition_fixed_window(&u(80), &u(81)).unwrap();
    assert_eq!(
        (state.width_mm, state.height_mm, state.affected_pairs.len()),
        (1300, 1000, 2)
    );
    let binding = state.binding.clone();
    let saved = s.export_checkpoint_json().unwrap();
    s = KernelSessionV2::import_checkpoint_json("window-cold", &saved).unwrap();
    let rev = s.revision();
    let depth = s.history_depths();
    let command = KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::SetFixedWindowSize {
            binding: binding.clone(),
            expected_pairs: state.affected_pairs.clone(),
            width_mm: 1600,
            height_mm: 1200,
        }),
    };
    let preview = s
        .preview_definition_fixed_window(&binding, state.affected_pairs.clone(), 1600, 1200)
        .unwrap();
    assert_eq!((preview.width_mm, preview.height_mm), (1600, 1200));
    assert_eq!(s.export_checkpoint_json().unwrap(), saved);
    let output = s
        .execute(KernelCommandV2::Preview {
            owner: "window-control".into(),
            base_revision: rev,
            edit: Box::new(command),
        })
        .unwrap()
        .output;
    let KernelOutputV2::Preview { lease, .. } = output else {
        panic!("missing native window preview")
    };
    assert_eq!(s.revision(), rev);
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let changed = s.document_graph().unwrap().clone();
    assert_eq!(changed.objects[0], untouched);
    assert_eq!(changed.definitions, g.definitions);
    assert_eq!(changed.instances, g.instances);
    assert_eq!(changed.groups, g.groups);
    for (a, b) in g.objects.iter().zip(&changed.objects) {
        let (
            DocumentGeometryV2::DefinitionEntity { entity: a },
            DocumentGeometryV2::DefinitionEntity { entity: b },
        ) = (&a.geometry, &b.geometry)
        else {
            panic!("missing bodies")
        };
        assert_eq!(a.id(), b.id());
        assert_eq!(a.body().unwrap().placement, b.body().unwrap().placement);
        assert_eq!(
            super::super::super::topology_refs(a.body().unwrap()),
            super::super::super::topology_refs(b.body().unwrap())
        );
    }
    let archive = s.export_checkpoint_json().unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("window-reopen", &archive).unwrap();
    assert_eq!(s.read_definition_fixed_window(&binding).unwrap(), preview);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&g));
    assert_eq!(s.read_definition_fixed_window(&binding).unwrap(), state);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&changed));
    assert_eq!(s.read_definition_fixed_window(&binding).unwrap(), preview);
}

#[test]
#[ignore = "requires a retained generic fixed-window native checkpoint supplied by the operator"]
fn fixed_window_pair_retained_native_family() {
    use crate::brep::v2::command::KernelCommandV2;
    let paths =
        std::env::var("TOMO_FIXED_WINDOW_GENERIC_CP").expect("generic native checkpoint path");
    for path in paths.split(';') {
        let raw = std::fs::read_to_string(path).unwrap();
        let mut s =
            KernelSessionV2::import_checkpoint_json("retained-generic-fixed-window", &raw).unwrap();
        let old = s.document_graph().unwrap().clone();
        let host = old
            .definitions
            .iter()
            .find(|d| d.members.len() == 4)
            .unwrap();
        let window = old
            .definitions
            .iter()
            .find(|d| d.members.len() == 5)
            .unwrap();
        let f = s
            .inspect_definition_fixed_window(&host.id, &window.id)
            .unwrap();
        let next = s
            .preview_definition_fixed_window(
                &f.binding,
                f.affected_pairs.clone(),
                f.width_mm + 100,
                f.height_mm + 100,
            )
            .unwrap();
        let before = s.revision();
        s.execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Block(BlockEditV2::SetFixedWindowSize {
                binding: f.binding.clone(),
                expected_pairs: f.affected_pairs.clone(),
                width_mm: next.width_mm,
                height_mm: next.height_mm,
            }),
        })
        .unwrap();
        assert_eq!(s.revision(), before + 1);
        assert_eq!(s.read_definition_fixed_window(&f.binding).unwrap(), next);
        let graph = s.document_graph().unwrap();
        assert_eq!(graph.instances, old.instances);
        assert_eq!(graph.definitions, old.definitions);
        assert_eq!(graph.groups, old.groups);
        assert_eq!(graph.layers, old.layers);
        assert_eq!(graph.materials, old.materials);
        for (a, b) in old.objects.iter().zip(&graph.objects) {
            let (
                DocumentGeometryV2::DefinitionEntity { entity: a },
                DocumentGeometryV2::DefinitionEntity { entity: b },
            ) = (&a.geometry, &b.geometry)
            else {
                panic!("not a generic family body")
            };
            assert_eq!(a.id(), b.id());
            assert_eq!(a.body().unwrap().placement, b.body().unwrap().placement);
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.document_graph(), Some(&old));
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(s.read_definition_fixed_window(&f.binding).unwrap(), next);
        assert_eq!(std::fs::read_to_string(path).unwrap(), raw);
        println!(
            "retained fixed window: {}x{}→{}x{} mm, {} pairs, rev{}→{}",
            f.width_mm,
            f.height_mm,
            next.width_mm,
            next.height_mm,
            f.affected_pairs.len(),
            before,
            before + 1
        );
    }
}

#[test]
#[ignore = "actual generic source from released TOMOAI native family generator"]
fn selected_hosted_window_pair_forks_once_and_edits_locally_after_cold() {
    use crate::brep::v2::command::{KernelCommandV2, KernelOutputV2};
    let path =
        std::env::var("TOMO_SELECTED_FIXED_WINDOW_CP").expect("generic native family checkpoint");
    let out = std::path::PathBuf::from(
        std::env::var_os("TOMO_SELECTED_FIXED_WINDOW_OUT").expect("new isolated result directory"),
    );
    let raw = std::fs::read_to_string(&path).unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("selected-window-source", &raw).unwrap();
    // The public IFC assignment API currently targets authored session objects,
    // not embedded definition members or occurrence roots. Preserve a real
    // unrelated IFC slab while the hosted-window definitions are forked.
    let layer = s.document_graph().unwrap().layers[0].id.clone();
    let slab_id = u(911);
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::CreateOnLayer(AuthoredLayerCreateV2 {
            layer,
            object_id: slab_id.clone(),
            geometry: AuthoredPrimitiveV2::Box {
                id: BodyId("independent-ifc-slab".into()),
                placement: RigidPlacement::try_from(Plane {
                    origin: Vec3::new(30., 30., 0.),
                    ..Plane::xy()
                }).unwrap(),
                width: 2., depth: 2., height: 0.2,
            },
        }),
    }).unwrap();
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Ifc(vec![IfcAssignment {
            id: slab_id.clone(), class: Some("slab".into()),
            predefined: Some("FLOOR".into()), storey: Some("0123456789ABCDEFGHIJKL".into()),
        }]),
    }).unwrap();
    let ifc = s.ifc_assignments().unwrap().clone();
    let slab_entity = s.entity(&e("independent-ifc-slab")).unwrap().clone();
    let seeded = s.export_checkpoint_json().unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("selected-window-with-ifc", &seeded).unwrap();
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    let original = s.document_graph().unwrap().clone();
    let host = original
        .definitions
        .iter()
        .find(|d| d.name == "fixed-host")
        .unwrap()
        .id
        .clone();
    let window = original
        .definitions
        .iter()
        .find(|d| d.name == "fixed-win")
        .unwrap()
        .id
        .clone();
    let state = s.inspect_definition_fixed_window(&host, &window).unwrap();
    assert_eq!(
        (state.width_mm, state.height_mm, state.affected_pairs.len()),
        (1200, 1200, 2)
    );
    assert_eq!(
        (
            original.definitions.len(),
            original.instances.len(),
            original.groups.len(),
            original.materials.len()
        ),
        (3, 5, 2, 4)
    );
    let selected = state
        .affected_pairs
        .iter()
        .find(|p| {
            original
                .instances
                .iter()
                .any(|i| i.id == p.host && i.name == "first-host")
        })
        .unwrap()
        .clone();
    let other = state
        .affected_pairs
        .iter()
        .find(|p| *p != &selected)
        .unwrap()
        .clone();
    let ids = FixedWindowSelectedForkIdsV1 {
        host_definition: u(900),
        window_definition: u(901),
        host_objects: [u(902), u(903), u(904), u(905)],
        window_objects: [u(906), u(907), u(908), u(909), u(910)],
    };
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let first = s
        .inspect_selected_fixed_window_preview(
            &state.binding,
            selected.clone(),
            Some(ids.clone()),
            1500,
            1350,
        )
        .unwrap();
    assert_eq!(
        (
            first.width_mm,
            first.height_mm,
            first.affected_pairs.clone()
        ),
        (1500, 1350, vec![selected.clone()])
    );
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let make = |binding, fork_ids, width_mm, height_mm| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::SetSelectedFixedWindowSize {
            binding,
            selected: selected.clone(),
            fork_ids,
            width_mm,
            height_mm,
        }),
    };
    let lease = match s
        .execute(KernelCommandV2::Preview {
            owner: "selected-window".into(),
            base_revision: rev,
            edit: Box::new(make(state.binding.clone(), Some(ids), 1500, 1350)),
        })
        .unwrap()
        .output
    {
        KernelOutputV2::Preview { lease, .. } => lease,
        _ => panic!("missing native preview lease"),
    };
    let candidate = s.preview_document_graph(&lease).unwrap().unwrap().clone();
    assert_eq!(s.document_graph(), Some(&original));
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    assert_eq!(s.revision(), rev);
    assert_eq!(
        (
            candidate.definitions.len(),
            candidate.instances.len(),
            candidate.objects.len()
        ),
        (5, 5, 20)
    );
    assert_eq!(
        &candidate.objects[..original.objects.len()],
        &original.objects[..]
    );
    assert_eq!(
        &candidate.definitions[..original.definitions.len()],
        &original.definitions[..]
    );
    assert_eq!(candidate.layers, original.layers);
    assert_eq!(candidate.groups, original.groups);
    assert_eq!(candidate.materials, original.materials);
    for (old, new) in original.instances.iter().zip(&candidate.instances) {
        if old.id == selected.host || old.id == selected.window {
            let mut comparable = new.clone();
            comparable.definition = old.definition.clone();
            assert_eq!(&comparable, old);
        } else {
            assert_eq!(old, new);
        }
    }
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.document_graph(), Some(&candidate));
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    let remaining = s.read_definition_fixed_window(&state.binding).unwrap();
    assert_eq!(
        (
            remaining.width_mm,
            remaining.height_mm,
            remaining.affected_pairs
        ),
        (1200, 1200, vec![other.clone()])
    );
    assert_eq!(
        s.read_definition_fixed_window(&first.binding).unwrap(),
        first
    );
    let saved = s.export_checkpoint_json().unwrap();
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("first-selected.checkpoint.json"), &saved).unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("selected-window-cold", &saved).unwrap();
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&original));
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&candidate));
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    assert_eq!(
        s.read_definition_fixed_window(&first.binding).unwrap(),
        first
    );
    // Another local modification on the same now-unique pair keeps the
    // forked definition, object and entity identities; no copy accumulation.
    let second = s
        .inspect_selected_fixed_window_preview(&first.binding, selected.clone(), None, 1400, 1250)
        .unwrap();
    assert_eq!(second.binding, first.binding);
    let base = s.revision();
    let lease = match s
        .execute(KernelCommandV2::Preview {
            owner: "selected-window".into(),
            base_revision: base,
            edit: Box::new(make(first.binding.clone(), None, 1400, 1250)),
        })
        .unwrap()
        .output
    {
        KernelOutputV2::Preview { lease, .. } => lease,
        _ => panic!("missing native preview lease"),
    };
    let changed = s.preview_document_graph(&lease).unwrap().unwrap().clone();
    assert_eq!(changed.definitions, candidate.definitions);
    assert_eq!(changed.instances, candidate.instances);
    assert_eq!(changed.groups, candidate.groups);
    assert_eq!(changed.materials, candidate.materials);
    assert_eq!(
        &changed.objects[..original.objects.len()],
        &original.objects[..]
    );
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), base + 1);
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    assert_eq!(
        s.read_definition_fixed_window(&second.binding).unwrap(),
        second
    );
    let raw2 = s.export_checkpoint_json().unwrap();
    std::fs::write(out.join("second-selected.checkpoint.json"), &raw2).unwrap();
    let mut s =
        KernelSessionV2::import_checkpoint_json("selected-window-second-cold", &raw2).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&candidate));
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.document_graph(), Some(&changed));
    assert_eq!(s.ifc_assignments(), Some(&ifc));
    assert_eq!(s.entity(&e("independent-ifc-slab")), Some(&slab_entity));
    assert_eq!(
        s.read_definition_fixed_window(&second.binding).unwrap(),
        second
    );
    assert_eq!(
        s.read_definition_fixed_window(&state.binding)
            .unwrap()
            .affected_pairs,
        vec![other]
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), raw);
    println!("selected pair 1200x1200 ->1500x1350 ->1400x1250 mm; unselected remains 1200x1200; 19 family world members + one independent IFC slab, five definitions after one fork, stable root/group/material rows and cold graph; source revision {}",rev);
}

#[test]
fn explode_level_promotes_nested_occurrence_then_expands_geometry_with_history() {
    use crate::brep::v2::command::KernelCommandV2;
    let mut s=open(graph(),vec![stock()]);
    let cmd=|edit|KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Block(edit)};
    s.execute(cmd(BlockEditV2::Define{definition:definition(3,vec![u(2)]),model_objects:vec![u(2)]})).unwrap();
    s.execute(cmd(BlockEditV2::Insert{instance:instance(4,3,-1.,10.)})).unwrap();
    s.execute(cmd(BlockEditV2::Define{definition:definition(6,vec![u(4)]),model_objects:vec![u(4)]})).unwrap();
    s.execute(cmd(BlockEditV2::Insert{instance:instance(7,6,-1.,20.)})).unwrap();
    s.execute(cmd(BlockEditV2::Insert{instance:instance(8,6,1.,50.)})).unwrap();
    let before=s.document_graph().unwrap().clone();
    let old_leaf=s.resolve_document_occurrence_leaves(&u(7),4).unwrap()[0].clone();
    let sibling=s.resolve_document_occurrence_leaves(&u(8),4).unwrap();
    s.execute(cmd(BlockEditV2::ExplodeLevel{root:u(7),outputs:vec![BlockExplodeLevelOutputV2{
        source_member:u(4),object_id:u(9),entity_id:None,
    }]})).unwrap();
    let promoted=s.document_graph().unwrap().clone();
    assert!(!promoted.instances.iter().any(|i|i.id==u(7)));
    let child=promoted.instances.iter().find(|i|i.id==u(9)).unwrap();
    assert_eq!(child.owner,DocumentOwnerV2::Model);
    assert_eq!(child.definition,u(3));
    assert_eq!(s.resolve_document_occurrence_leaves(&u(9),4).unwrap()[0].geometry_to_world,old_leaf.geometry_to_world);
    assert_eq!(s.resolve_document_occurrence_leaves(&u(8),4).unwrap(),sibling);
    s.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(s.document_graph().unwrap(),&before);
    s.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(s.document_graph().unwrap(),&promoted);
    s.execute(cmd(BlockEditV2::ExplodeLevel{root:u(9),outputs:vec![BlockExplodeLevelOutputV2{
        source_member:u(2),object_id:u(10),entity_id:Some(e("independent")),
    }]})).unwrap();
    let object=s.document_graph().unwrap().objects.iter().find(|o|o.id==u(10)).unwrap();
    assert_eq!(object.owner,DocumentOwnerV2::Model);
    assert_eq!(object.geometry,DocumentGeometryV2::SessionEntity{id:e("independent")});
    let metrics=crate::brep::v2::measure::measure(s.body(&e("independent")).unwrap()).unwrap();
    assert_eq!(metrics.centroid,Vec3::new(11.,1.5,2.));
    assert_eq!(s.resolve_document_occurrence_leaves(&u(8),4).unwrap(),sibling);
    s.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(s.document_graph().unwrap(),&promoted);
}

#[test]
fn explode_polysurface_preserves_exact_faces_paint_removal_and_cold_history() {
    use crate::brep::v2::command::KernelCommandV2 as Cmd;
    let (mut g,mut entities)=atomic_block_scene();
    let placement=RigidPlacement::try_from(Plane{origin:Vec3::new(4.,7.,9.),..Plane::xy()}).unwrap();
    let body=crate::brep::v2::primitives::create_box(BodyId("stock".into()),placement,2.,3.,4.).unwrap();
    entities[0]=KernelEntityV2::Body{body:body.clone()};
    let painted=body.faces[0].id.0.clone();
    g.materials[0].face_bindings=vec![(u(2),painted.clone())];
    let mut s=open(g.clone(),entities);
    let before=s.document_graph().unwrap().clone();
    let depth=s.history_depths();
    s.execute(Cmd::ReplaceExact{edit:super::super::super::ExactReplacementV2::ExplodeObjects{
        sources:vec![e("stock")],output_prefix:"separated".into(),
    }}).unwrap();
    assert!(s.entity(&e("stock")).is_none());
    assert_eq!(s.history_depths().0,depth.0+1);
    let after=s.document_graph().unwrap().clone();
    let rows=after.objects.iter().filter(|r|matches!(&r.geometry,DocumentGeometryV2::SessionEntity{id} if id.0.starts_with("separated:"))).collect::<Vec<_>>();
    assert_eq!(rows.len(),6);
    for (j,face) in body.faces.iter().enumerate(){
        let sheet=s.body(&e(&format!("separated:0:{j}"))).unwrap();
        assert_eq!(sheet.placement,body.placement);
        assert_eq!(sheet.faces,vec![face.clone()]);
        assert_eq!(sheet.shells[0].kind,crate::brep::v2::ShellKind::Open);
    }
    assert!(rows.iter().all(|r|r.layer==before.objects[0].layer&&r.material==before.objects[0].material));
    let painted_row=rows.iter().find(|r|matches!(&r.geometry,DocumentGeometryV2::SessionEntity{id} if id.0=="separated:0:0")).unwrap();
    assert_eq!(after.materials[0].face_bindings,vec![(painted_row.id.clone(),painted)]);
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&s.export_checkpoint_json().unwrap()).unwrap();
    cold.execute(Cmd::Undo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&before));
    cold.execute(Cmd::Redo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&after));
    cold.execute(Cmd::DocumentEdit{edit:DocumentEditV2::Remove(vec![painted_row.id.clone()])}).unwrap();
    assert!(cold.entity(&e("separated:0:0")).is_none());
    assert!(cold.entity(&e("separated:0:1")).is_some());
}
