//! Native multi-root read-only resolution against real shared B-Rep definitions.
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

fn definition(n: usize, members: Vec<DocumentIdV2>) -> DocumentDefinitionV2 {
    DocumentDefinitionV2 {
        id: id(n),
        name: format!("Building family {n}"),
        description: String::new(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members,
    }
}

fn occurrence(
    n: usize,
    target: usize,
    owner: DocumentOwnerV2,
    x: f64,
    y: f64,
    z: f64,
    reflected: bool,
) -> DocumentInstanceV2 {
    let mode = if owner == DocumentOwnerV2::Model {
        DocumentObjectModeV2::Normal
    } else {
        DocumentObjectModeV2::DefinitionMember
    };
    // Dyadic reflections and metre placements make the flattened
    // proof applicable; arbitrary composition remains supported by factors.
    let matrix = [
        [if reflected { -1. } else { 1. }, 0., 0., x],
        [0., 1., 0., y],
        [0., 0., 1., z],
        [0., 0., 0., 1.],
    ];
    DocumentInstanceV2 {
        id: id(n),
        name: format!("Occurrence {n}"),
        owner,
        mode,
        definition: id(target),
        layer: id(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: matrix,
        metre_transform: matrix,
    }
}

fn fixture(count: usize) -> (DocumentGraphV2, Vec<DocumentIdV2>) {
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1),
            name: "Facade and structure".into(),
            parent: None,
            material: None,
            color: [120, 140, 155, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![
            definition(10, vec![id(20)]),
            definition(11, vec![id(21)]),
            definition(12, vec![id(31), id(30)]),
        ],
        objects: vec![],
        instances: vec![
            occurrence(
                30,
                10,
                DocumentOwnerV2::Definition { id: id(12) },
                0.,
                0.,
                0.,
                false,
            ),
            occurrence(
                31,
                11,
                DocumentOwnerV2::Definition { id: id(12) },
                1.,
                0.,
                0.,
                true,
            ),
        ],
    };
    for (i, (name, dims)) in [("Column", [0.5, 0.5, 3.]), ("Window", [1.5, 0.125, 1.25])]
        .into_iter()
        .enumerate()
    {
        let body = create_box(
            BodyId(format!("prototype-{i}")),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            dims[0],
            dims[1],
            dims[2],
        )
        .unwrap();
        graph.objects.push(DocumentObjectV2 {
            id: id(20 + i),
            name: name.into(),
            owner: DocumentOwnerV2::Definition { id: id(10 + i) },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: KernelEntityV2::Body { body }.into(),
            },
        });
    }
    let roots = (0..count).map(|i| id(1000 + i)).collect::<Vec<_>>();
    for i in 0..count {
        graph.instances.push(occurrence(
            1000 + i,
            if i % 2 == 0 { 12 } else { 10 },
            DocumentOwnerV2::Model,
            (i / 20) as f64 * 6.,
            (i % 20) as f64 * 6.,
            (i % 5) as f64 * 3.5,
            i % 7 == 0,
        ));
    }
    (graph, roots)
}

fn open(graph: DocumentGraphV2) -> KernelSessionV2 {
    let mut session = KernelSessionV2::new("occurrence-batch").unwrap();
    session.import_document_atomic_at(0, graph, vec![]).unwrap();
    session
}

#[test]
fn ordered_flat_and_factor_batch_match_single_native_queries() {
    let (graph, roots) = fixture(6);
    let mut session = open(graph);
    let before = session.export_checkpoint_json().unwrap();
    let selection = vec![
        roots[3].clone(),
        roots[0].clone(),
        roots[3].clone(),
        roots[2].clone(),
    ];
    let expected_flat: Vec<_> = selection
        .iter()
        .flat_map(|root| session.resolve_document_occurrence_leaves(root, 2).unwrap())
        .collect();
    let expected_factors: Vec<_> = selection
        .iter()
        .flat_map(|root| {
            session
                .resolve_document_occurrence_factors(root, 2)
                .unwrap()
        })
        .collect();
    assert_eq!(expected_flat.len(), 6);
    let flat = session
        .resolve_document_occurrence_leaves_batch(&selection, 6)
        .unwrap();
    let factors = session
        .resolve_document_occurrence_factors_batch(&selection, 6)
        .unwrap();
    assert_eq!(flat, expected_flat);
    assert_eq!(factors, expected_factors);
    assert_eq!(flat[1].instance_path, vec![roots[0].clone(), id(31)]);
    assert_eq!(flat[2].instance_path, vec![roots[0].clone(), id(30)]);
    assert_ne!(flat[1].orientation_reversed, flat[2].orientation_reversed);
    assert!(flat
        .iter()
        .zip(&factors)
        .all(
            |(a, b)| a.orientation_reversed == b.orientation_reversed && a.object_id == b.object_id
        ));
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &before).unwrap();
    assert_eq!(
        cold.resolve_document_occurrence_leaves_batch(&selection, 6)
            .unwrap(),
        flat
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold
        .resolve_document_occurrence_leaves_batch(&selection, 6)
        .is_err());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(
        cold.resolve_document_occurrence_factors_batch(&selection, 6)
            .unwrap(),
        factors
    );
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session
        .resolve_document_occurrence_factors_batch(&selection, 6)
        .is_err());
}

#[test]
fn cumulative_budget_and_late_invalid_root_fail_read_only() {
    let (graph, roots) = fixture(4);
    let session = open(graph);
    let before = session.export_checkpoint_json().unwrap();
    for limit in [0, 5, 32769] {
        assert!(session
            .resolve_document_occurrence_leaves_batch(&roots, limit)
            .is_err());
        assert!(session
            .resolve_document_occurrence_factors_batch(&roots, limit)
            .is_err());
    }
    for wrong in [id(31), id(999), id(20)] {
        let selection = [roots[0].clone(), wrong];
        assert!(session
            .resolve_document_occurrence_leaves_batch(&selection, 8)
            .is_err());
        assert!(session
            .resolve_document_occurrence_factors_batch(&selection, 8)
            .is_err());
    }
    assert!(session
        .resolve_document_occurrence_leaves_batch(&[], 1)
        .unwrap()
        .is_empty());
    assert!(session
        .resolve_document_occurrence_factors_batch(&[], 1)
        .unwrap()
        .is_empty());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}

#[test]
fn factor_batch_preserves_displacement_even_when_flat_composition_refuses() {
    let (mut graph, roots) = fixture(2);
    // First shared root composes successfully, second (last requested) cannot
    // represent its nested leaf's tiny offset after a large translation.
    graph.instances[2].native_transform[0][3] = 1e8;
    graph.instances[2].metre_transform[0][3] = 1e8;
    graph.instances[0].native_transform[0][3] = 2f64.powi(-30);
    graph.instances[0].metre_transform[0][3] = 2f64.powi(-30);
    let session = open(graph);
    let selection = [roots[1].clone(), roots[0].clone()];
    let before = session.export_checkpoint_json().unwrap();
    assert!(session
        .resolve_document_occurrence_leaves_batch(&selection, 3)
        .is_err());
    let rows = session
        .resolve_document_occurrence_factors_batch(&selection, 3)
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2].instance_metre_transforms[0][0][3], 1e8);
    assert_eq!(rows[2].instance_metre_transforms[1][0][3], 2f64.powi(-30));
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}

#[test]
fn occurrence_batch_generic_building_benchmark() {
    // CI exercises the real path cheaply. Set 1000, 5000, or 10000 to time
    // both modes, with full output equality rather than sampled comparisons.
    let count = std::env::var("TOMO_OCCURRENCE_BENCH_COUNT")
        .ok()
        .map(|v| v.parse::<usize>().unwrap())
        .unwrap_or(40);
    let (graph, roots) = fixture(count);
    let session = open(graph);
    let total = count + (count + 1) / 2;
    let start = Instant::now();
    let flat = session
        .resolve_document_occurrence_leaves_batch(&roots, total)
        .unwrap();
    let flat_batch_ms = start.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    let factors = session
        .resolve_document_occurrence_factors_batch(&roots, total)
        .unwrap();
    let factors_batch_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(flat.len(), total);
    assert_eq!(factors.len(), total);
    let start = Instant::now();
    let expected_flat: Vec<_> = roots
        .iter()
        .flat_map(|root| session.resolve_document_occurrence_leaves(root, 2).unwrap())
        .collect();
    let flat_single_ms = start.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    let expected_factors: Vec<_> = roots
        .iter()
        .flat_map(|root| {
            session
                .resolve_document_occurrence_factors(root, 2)
                .unwrap()
        })
        .collect();
    let factors_single_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(flat, expected_flat);
    assert_eq!(factors, expected_factors);
    println!("roots={count} leaves={total} flat_single_ms={flat_single_ms:.3} flat_batch_ms={flat_batch_ms:.3} factors_single_ms={factors_single_ms:.3} factors_batch_ms={factors_batch_ms:.3}");
}
