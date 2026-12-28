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
