//! Generic shared building components; exercise the production transaction and
//! cold checkpoint, not a synthetic display-only benchmark.
use std::time::Instant;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelEntityV2},
    primitives::create_box,
    session::KernelSessionV2,
    session_document::*,
    BodyId, RigidPlacement,
};

fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"))
}

fn fixture(
    count: usize,
) -> (
    DocumentGraphV2,
    Vec<KernelEntityV2>,
    Vec<BlockAssemblyEntryV2>,
    Vec<DocumentGroupV2>,
) {
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        instances: vec![],
        objects: vec![],
        layers: ["Building", "Structure", "Openings"]
            .into_iter()
            .enumerate()
            .map(|(i, name)| DocumentLayerV2 {
                id: id(i + 1),
                name: name.into(),
                parent: (i != 0).then(|| id(1)),
                material: None,
                color: [145, 158, 170, 0],
                plot_color: [0; 4],
                plot_weight_mm: 0.25,
                visible: true,
                locked: false,
                expanded: true,
            })
            .collect(),
    };
    let mut entities = Vec::new();
    let mut blocks = Vec::new();
    let floors = 5;
    for (i, (name, dims)) in [
        ("Column", [0.4, 0.4, 3.2]),
        ("Beam", [6., 0.3, 0.6]),
        ("Window", [1.5, 0.15, 1.2]),
        ("Door", [1., 0.15, 2.1]),
        ("Wall", [6., 0.24, 3.2]),
        ("Slab", [24., 24., 0.2]),
    ]
    .into_iter()
    .enumerate()
    {
        let entity = KernelEntityV2::Body {
            body: create_box(
                BodyId(format!("prototype-{i}")),
                RigidPlacement::try_from(Plane::xy()).unwrap(),
                dims[0],
                dims[1],
                dims[2],
            )
            .unwrap(),
        };
        let layer = id(if i == 2 || i == 3 { 3 } else { 2 });
        graph.objects.push(DocumentObjectV2 {
            id: id(10 + i),
            name: name.into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: entity.id() },
        });
        entities.push(entity);
        if i >= 4 {
            continue;
        }
        let members = vec![id(10 + i)];
        let definition = DocumentDefinitionV2 {
            id: id(100 + i),
            name: name.into(),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: String::new(),
            members: members.clone(),
        };
        let instances = (i..count)
            .step_by(4)
            .map(|n| {
                let x = (n / 20) as f64 * 6.;
                let y = (n / 5 % 4) as f64 * 6.;
                let z = (n % floors) as f64 * 3.2;
                let (c, s) = if n % 7 == 0 {
                    let a = std::f64::consts::FRAC_PI_6;
                    (a.cos(), a.sin())
                } else {
                    (1., 0.)
                };
                let matrix = [
                    [c, -s, 0., x],
                    [s, c, 0., y],
                    [0., 0., 1., z],
                    [0., 0., 0., 1.],
                ];
                DocumentInstanceV2 {
                    id: id(1000 + n),
                    name: format!("{name} {n}"),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    definition: definition.id.clone(),
                    layer: layer.clone(),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    native_transform: matrix,
                    metre_transform: matrix,
                }
            })
            .collect();
        blocks.push(BlockAssemblyEntryV2 {
            definition,
            model_objects: members,
            instances,
        });
    }
    let groups = (0..floors)
        .map(|floor| DocumentGroupV2 {
            id: id(40_000 + floor),
            name: format!("Floor {}", floor + 1),
            members: (floor..count)
                .step_by(floors)
                .map(|n| id(1000 + n))
                .collect(),
        })
        .collect();
    (graph, entities, blocks, groups)
}

fn command(blocks: Vec<BlockAssemblyEntryV2>, groups: Vec<DocumentGroupV2>) -> KernelCommandV2 {
    KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::AssembleBlocks { blocks, groups }),
    }
}

#[test]
fn native_assembly_benchmark_and_cold_history() {
    // Ordinary CI stays fast; benchmark uses the same assertions at scale.
    let count = std::env::var("TOMO_ASSEMBLY_BENCH_COUNT")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(120);
    let (graph, entities, blocks, groups) = fixture(count);
    let mut session = KernelSessionV2::new("building").unwrap();
    session
        .import_document_atomic_at(0, graph.clone(), entities.clone())
        .unwrap();
    let before = session.history_depths();
    let started = Instant::now();
    session
        .execute(command(blocks.clone(), groups.clone()))
        .unwrap();
    let assembly_ms = started.elapsed().as_secs_f64() * 1000.;
    let result = session.document_graph().unwrap().clone();
    assert_eq!(result.instances.len(), count);
    assert_eq!(result.definitions.len(), 4);
    assert_eq!(result.groups, groups);
    assert_eq!(result.objects[4..], graph.objects[4..]);
    assert_eq!(session.entities().count(), 2);
    assert_eq!(session.history_depths(), (before.0 + 1, 0));
    for block in &blocks {
        assert_eq!(
            result
                .definitions
                .iter()
                .find(|d| d.id == block.definition.id),
            Some(&block.definition)
        );
        for instance in block.instances.iter().take(1) {
            let leaves = session
                .resolve_document_occurrence_leaves(&instance.id, 8)
                .unwrap();
            assert_eq!(leaves.len(), 1);
            assert_eq!(leaves[0].object_id, block.model_objects[0]);
        }
    }
    let started = Instant::now();
    let archive = session.export_checkpoint_json().unwrap();
    let save_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = Instant::now();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-building", &archive).unwrap();
    let reopen_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph(), Some(&result));
    let started = Instant::now();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    let undo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph(), Some(&graph));
    assert!(entities.iter().all(|e| cold.entity(&e.id()) == Some(e)));
    let started = Instant::now();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    let redo_ms = started.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph(), Some(&result));
    println!("count={count} assembly_ms={assembly_ms:.3} archive_bytes={} save_ms={save_ms:.3} reopen_ms={reopen_ms:.3} undo_ms={undo_ms:.3} redo_ms={redo_ms:.3}",archive.len());
}

#[test]
fn native_assembly_preserves_ordered_nested_occurrences_and_groups() {
    let (graph, entities, mut blocks, mut groups) = fixture(40);
    let nested = blocks[0].instances[0].id.clone();
    blocks[1].model_objects.push(nested.clone());
    blocks[1].definition.members.push(nested.clone());
    let root = blocks[1].instances[0].id.clone();
    groups.push(DocumentGroupV2 {
        id: id(40100),
        name: "All floors".into(),
        members: groups.iter().map(|g| g.id.clone()).collect(),
    });
    let mut s = KernelSessionV2::new("nested").unwrap();
    s.import_document_atomic_at(0, graph, entities).unwrap();
    s.execute(command(blocks, groups.clone())).unwrap();
    let leaves = s.resolve_document_occurrence_leaves(&root, 8).unwrap();
    assert_eq!(leaves.len(), 2);
    assert_eq!(leaves[1].instance_path, vec![root, nested]);
    assert_eq!(s.document_graph().unwrap().groups, groups);
}

#[test]
fn native_assembly_rolls_back_late_invalid_group_and_transform() {
    let (graph, entities, blocks, groups) = fixture(40);
    let mut s = KernelSessionV2::new("atomic").unwrap();
    s.import_document_atomic_at(0, graph, entities).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let mut invalid_groups = groups.clone();
    invalid_groups.last_mut().unwrap().members.push(id(999_999));
    assert!(s.execute(command(blocks.clone(), invalid_groups)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let mut invalid_blocks = blocks.clone();
    invalid_blocks
        .last_mut()
        .unwrap()
        .instances
        .last_mut()
        .unwrap()
        .metre_transform[0][0] = 0.;
    assert!(s.execute(command(invalid_blocks, groups.clone())).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(command(blocks, groups)).unwrap();
}

/// Use the public wire decoder as well as the live native transaction.
fn wire(command: KernelCommandV2) -> KernelCommandV2 {
    serde_json::from_str(&serde_json::to_string(&command).unwrap()).unwrap()
}

#[test]
fn large_native_assembly_can_edit_one_occurrence_and_reopen_history() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::session::session_batch_types::{BatchTargetV2, BatchTransformV2};
    let counts: Vec<usize> = std::env::var("TOMO_LARGE_ASSEMBLY_BENCH_COUNT")
        .ok()
        .map(|n| vec![n.parse().unwrap()])
        .unwrap_or_else(|| vec![1_000, 5_000, 10_000]);
    for count in counts {
        let (graph, entities, blocks, groups) = fixture(count);
        let mut s = KernelSessionV2::new("large-assembly").unwrap();
        s.import_document_atomic_at(0, graph.clone(), entities.clone())
            .unwrap();
        let start = Instant::now();
        s.execute(wire(command(blocks.clone(), groups.clone())))
            .unwrap();
        let assembly_ms = start.elapsed().as_secs_f64() * 1000.;
        let assembled = s.document_graph().unwrap().clone();
        let expected: Vec<_> = blocks
            .iter()
            .flat_map(|b| b.instances.iter().cloned())
            .collect();
        assert_eq!(assembled.instances, expected);
        assert_eq!(assembled.groups, groups);
        assert_eq!(s.entities().count(), 2);

        // The graph was just assembled through the public command, not
        // imported as a pre-expanded query fixture.
        let roots: Vec<_> = assembled.instances.iter().map(|i| i.id.clone()).collect();
        let start = Instant::now();
        let leaves = s
            .resolve_document_occurrence_leaves_batch(&roots, count)
            .unwrap();
        let batch_flat_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let factors = s
            .resolve_document_occurrence_factors_batch(&roots, count)
            .unwrap();
        let batch_factors_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(leaves.len(), count);
        assert_eq!(factors.len(), count);
        for ((leaf, factor), instance) in leaves.iter().zip(&factors).zip(&assembled.instances) {
            assert_eq!(leaf.root_instance_id, instance.id);
            assert_eq!(factor.root_instance_id, instance.id);
            assert_eq!(leaf.object_id, factor.object_id);
            assert_eq!(leaf.geometry_to_world, instance.metre_transform);
            assert_eq!(
                factor.instance_metre_transforms,
                vec![instance.metre_transform]
            );
        }
        if std::env::var_os("TOMO_LARGE_ASSEMBLY_QUERY_BASELINE").is_some() {
            let start = Instant::now();
            let single: Vec<_> = roots
                .iter()
                .flat_map(|r| s.resolve_document_occurrence_leaves(r, 1).unwrap())
                .collect();
            let singular_flat_ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(single, leaves);
            let start = Instant::now();
            let single: Vec<_> = roots
                .iter()
                .flat_map(|r| s.resolve_document_occurrence_factors(r, 1).unwrap())
                .collect();
            let singular_factors_ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(single, factors);
            println!("count={count} singular_flat_ms={singular_flat_ms:.3} singular_factors_ms={singular_factors_ms:.3}");
        }

        let target = assembled.instances.last().unwrap().id.clone();
        let mut changed = assembled.clone();
        let instance = changed.instances.last_mut().unwrap();
        instance.native_transform[0][3] += 1.;
        instance.metre_transform[0][3] += 1.;
        let start = Instant::now();
        s.execute(wire(KernelCommandV2::TransformBatch {
            targets: vec![BatchTargetV2::Instance { id: target }],
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::new(1., 0., 0.),
            },
        }))
        .unwrap();
        let local_edit_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(s.document_graph(), Some(&changed));
        let start = Instant::now();
        let bytes = s.export_checkpoint_json().unwrap();
        let save_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let mut cold = KernelSessionV2::import_checkpoint_json("large-cold", &bytes).unwrap();
        let reopen_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(cold.document_graph(), Some(&changed));
        let start = Instant::now();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        let undo_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(cold.document_graph(), Some(&assembled));
        let start = Instant::now();
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        let redo_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(cold.document_graph(), Some(&changed));
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&graph));
        assert!(entities.iter().all(|e| cold.entity(&e.id()) == Some(e)));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&changed));
        assert_eq!(cold.history_depths(), s.history_depths());
        println!("count={count} wire_assembly_ms={assembly_ms:.3} flat_query_ms={batch_flat_ms:.3} factor_query_ms={batch_factors_ms:.3} local_edit_ms={local_edit_ms:.3} archive_bytes={} save_ms={save_ms:.3} reopen_ms={reopen_ms:.3} undo_ms={undo_ms:.3} redo_ms={redo_ms:.3}",bytes.len());
    }
}

#[test]
fn ten_thousand_occurrences_share_one_explicitly_witnessed_definition_edit() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::transform::move_body;
    let (graph, entities, mut blocks, groups) = fixture(10_000);
    let mut block = blocks.remove(0);
    for other in blocks {
        block
            .instances
            .extend(other.instances.into_iter().map(|mut i| {
                i.definition = block.definition.id.clone();
                i
            }));
    }
    let roots: Vec<_> = block.instances.iter().map(|i| i.id.clone()).collect();
    let definition = block.definition.id.clone();
    let object = block.model_objects[0].clone();
    let original = entities[0].clone();
    let replacement = KernelEntityV2::Body {
        body: move_body(original.body().unwrap(), Vec3::new(1., 0., 0.), 1e-9)
            .unwrap()
            .body,
    };
    let mut s = KernelSessionV2::new("shared-large").unwrap();
    s.import_document_atomic_at(0, graph, entities).unwrap();
    s.execute(wire(command(vec![block], groups))).unwrap();
    let before = s.document_graph().unwrap().clone();
    let edit = |expected_instances| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Block(BlockEditV2::EditDefinitionGeometries {
            definition: definition.clone(),
            expected_instances,
            members: vec![BlockGeometryReplacementV2 {
                object: object.clone(),
                expected_entity: original.id(),
                replacement: replacement.clone(),
            }],
        }),
    };
    let mut stale = roots.clone();
    stale.pop();
    assert!(s.execute(wire(edit(stale))).is_err());
    assert_eq!(s.document_graph(), Some(&before));
    s.execute(wire(edit(roots))).unwrap();
    let mut expected = before.clone();
    expected.objects[0].geometry = DocumentGeometryV2::DefinitionEntity {
        entity: replacement.into(),
    };
    assert_eq!(s.document_graph(), Some(&expected));
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("shared-large-cold", &archive).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&before));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected));
}

#[test]
fn large_authored_point_and_curve_batches_keep_every_exact_root_on_cold_reopen() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    for count in [5_000, 10_000] {
        let (mut graph, _, _, _) = fixture(20);
        graph.objects.clear();
        let mut s = KernelSessionV2::new("large-authored").unwrap();
        s.import_document_atomic_at(0, graph.clone(), vec![])
            .unwrap();
        let rows: Vec<_> = (0..count)
            .map(|n| {
                let p = Vec3::new((n % 100) as f64 * 2., (n / 100) as f64 * 2., 0.);
                let entity = EntityIdV2(format!("survey-root-{n}"));
                let geometry = if n % 2 == 0 {
                    AuthoredPrimitiveV2::Point {
                        id: entity,
                        point: p,
                    }
                } else {
                    AuthoredPrimitiveV2::Line {
                        id: entity,
                        start: p,
                        end: p + Vec3::new(1., 0., 0.),
                    }
                };
                AuthoredLayerObjectV2 {
                    object_id: id(1000 + n),
                    geometry,
                }
            })
            .collect();
        let start = Instant::now();
        s.execute(wire(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 {
                layer: graph.layers[0].id.clone(),
                objects: rows,
            }),
        }))
        .unwrap();
        let create_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(s.entities().count(), count);
        assert_eq!(s.document_graph().unwrap().objects.len(), count);
        let start = Instant::now();
        let archive = s.export_checkpoint_json().unwrap();
        let save_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("large-authored-cold", &archive).unwrap();
        let reopen_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(cold.document_graph(), s.document_graph());
        for (eid, e) in s.entities() {
            assert_eq!(cold.entity(eid), Some(e));
        }
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        assert_eq!(cold.document_graph(), Some(&graph));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), s.document_graph());
        println!("authored_roots={count} wire_create_ms={create_ms:.3} archive_bytes={} save_ms={save_ms:.3} reopen_ms={reopen_ms:.3}",archive.len());
    }
}

#[test]
fn authored_assembly_supports_four_thousand_ninety_six_distinct_definitions() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::command::EntityIdV2;
    let (mut graph, _, templates, _) = fixture(20);
    graph.objects.clear();
    let mut s = KernelSessionV2::new("many-definitions").unwrap();
    s.import_document_atomic_at(0, graph, vec![]).unwrap();
    let rows: Vec<_> = (0..4096)
        .map(|n| AuthoredLayerObjectV2 {
            object_id: id(1000 + n),
            geometry: AuthoredPrimitiveV2::Point {
                id: EntityIdV2(format!("datum-{n}")),
                point: Vec3::new(n as f64, 0., 0.),
            },
        })
        .collect();
    s.execute(wire(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 {
            layer: id(2),
            objects: rows,
        }),
    }))
    .unwrap();
    let entries: Vec<_> = (0..4096)
        .map(|n| {
            let mut b = templates[0].clone();
            b.definition.id = id(10_000 + n);
            b.definition.name = format!("Datum {n}");
            b.definition.members = vec![id(1000 + n)];
            b.model_objects = b.definition.members.clone();
            b.instances.truncate(1);
            b.instances[0].id = id(20_000 + n);
            b.instances[0].definition = b.definition.id.clone();
            b
        })
        .collect();
    s.execute(wire(command(entries, vec![]))).unwrap();
    let graph = s.document_graph().unwrap();
    assert_eq!(graph.definitions.len(), 4096);
    assert_eq!(graph.instances.len(), 4096);
    assert_eq!(s.entities().count(), 0);
    let cold = KernelSessionV2::import_checkpoint_json(
        "many-definitions-cold",
        &s.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    assert_eq!(cold.document_graph(), Some(graph));
}

#[test]
fn five_floor_native_assembly_batches_stay_within_product_archive_envelopes() {
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        session::session_batch_types::{BatchTargetV2, BatchTransformV2},
        transform::copy_body,
    };
    let (mut source, mut entities, templates, groups) = fixture(10_000);
    let prototypes = entities[..4].to_vec();
    let prototype_rows = source.objects[..4].to_vec();
    let mut floor_chunks = Vec::new();
    // Each floor can have independently authored component types, shared among
    // its 2,000 physical occurrences. All source prototypes are native bodies.
    for floor in 0..5 {
        let mut chunk = Vec::new();
        for (i, template) in templates.iter().enumerate() {
            let mut b = template.clone();
            b.instances
                .retain(|o| groups[floor].members.binary_search(&o.id).is_ok());
            if floor != 0 {
                let e = KernelEntityV2::Body {
                    body: copy_body(
                        prototypes[i].body().unwrap(),
                        BodyId(format!("floor-{floor}-prototype-{i}")),
                        1e-9,
                    )
                    .unwrap()
                    .body,
                };
                let mut row = prototype_rows[i].clone();
                row.id = id(100 + floor * 4 + i);
                row.geometry = DocumentGeometryV2::SessionEntity { id: e.id() };
                b.model_objects = vec![row.id.clone()];
                b.definition.members = b.model_objects.clone();
                b.definition.id = id(30_000 + floor * 4 + i);
                b.definition.name = format!("Floor {floor} {}", b.definition.name);
                for occurrence in &mut b.instances {
                    occurrence.definition = b.definition.id.clone();
                }
                source.objects.push(row);
                entities.push(e);
            }
            chunk.push(b);
        }
        assert_eq!(chunk.iter().map(|b| b.instances.len()).sum::<usize>(), 2000);
        floor_chunks.push(chunk);
    }
    let mut s = KernelSessionV2::new("five-floor").unwrap();
    s.import_document_atomic_at(0, source.clone(), entities.clone())
        .unwrap();
    let mut previous = Vec::new();
    let mut times = Vec::new();
    for (floor, chunk) in floor_chunks.into_iter().enumerate() {
        let start = Instant::now();
        s.execute(wire(command(chunk, vec![groups[floor].clone()])))
            .unwrap();
        times.push(start.elapsed().as_secs_f64() * 1000.);
        let g = s.document_graph().unwrap();
        assert_eq!(g.instances.len(), (floor + 1) * 2000);
        assert_eq!(g.instances[..previous.len()], previous);
        previous = g.instances.clone();
    }
    let assembled = s.document_graph().unwrap().clone();
    assert_eq!(assembled.definitions.len(), 20);
    assert_eq!(assembled.groups, groups);
    assert_eq!(s.entities().count(), 2);
    let target = assembled.instances.last().unwrap().id.clone();
    let mut expected = assembled.clone();
    let last = expected.instances.last_mut().unwrap();
    last.native_transform[0][3] += 1.;
    last.metre_transform[0][3] += 1.;
    let start = Instant::now();
    s.execute(wire(KernelCommandV2::TransformBatch {
        targets: vec![BatchTargetV2::Instance { id: target }],
        transform: BatchTransformV2::Move {
            world_displacement: Vec3::new(1., 0., 0.),
        },
    }))
    .unwrap();
    let local_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(s.document_graph(), Some(&expected));
    assert_eq!(s.history_depths(), (7, 0));
    let start = Instant::now();
    let archive = s.export_checkpoint_json().unwrap();
    let save_ms = start.elapsed().as_secs_f64() * 1000.;
    // Measure nested JSON as used by the project envelope, not merely the raw
    // checkpoint bytes. Product metadata/assets can add further bytes.
    let quoted_checkpoint_bytes = serde_json::to_string(&archive).unwrap().len();
    assert!(archive.len() < 128 * 1024 * 1024);
    assert!(quoted_checkpoint_bytes < 64 * 1024 * 1024);
    let start = Instant::now();
    let mut cold = KernelSessionV2::import_checkpoint_json("five-floor-cold", &archive).unwrap();
    let reopen_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph(), Some(&expected));
    let start = Instant::now();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    let undo_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph(), Some(&assembled));
    let start = Instant::now();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    let redo_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(cold.document_graph(), Some(&expected));
    for _ in 0..6 {
        cold.execute(KernelCommandV2::Undo {}).unwrap();
    }
    assert_eq!(cold.document_graph(), Some(&source));
    assert!(entities.iter().all(|e| cold.entity(&e.id()) == Some(e)));
    for _ in 0..6 {
        cold.execute(KernelCommandV2::Redo {}).unwrap();
    }
    assert_eq!(cold.document_graph(), Some(&expected));
    println!("five_floor_instances=10000 definitions=20 loose=2 batches_ms={times:?} local_ms={local_ms:.3} archive_bytes={} quoted_checkpoint_bytes={quoted_checkpoint_bytes} save_ms={save_ms:.3} reopen_ms={reopen_ms:.3} undo_ms={undo_ms:.3} redo_ms={redo_ms:.3}",archive.len());
}
