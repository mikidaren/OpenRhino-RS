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
                    entity: repeat_box(&format!("rep-{i}"), x, y),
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
        entity: repeat_box("rep-1", 3.125, 0.),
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
                entity: repeat_box(&format!("station-{i}"), 0.5 + i as f64, 2.),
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
