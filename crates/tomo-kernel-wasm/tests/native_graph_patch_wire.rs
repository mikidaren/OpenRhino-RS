//! Actual registry reads across sparse native instance/layer revisions.
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2, primitives::create_box, session::KernelSessionV2, session_document::*,
    BodyId, RigidPlacement,
};

fn id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
}
fn fixture(count: usize) -> String {
    let body = create_box(
        BodyId("column".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.5,
        0.5,
        3.,
    )
    .unwrap();
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1),
            name: "Columns".into(),
            parent: None,
            material: None,
            color: [100, 100, 100, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![DocumentDefinitionV2 {
            id: id(2),
            name: "Shared column".into(),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: String::new(),
            members: vec![id(3)],
        }],
        objects: vec![DocumentObjectV2 {
            id: id(3),
            name: "Prototype".into(),
            owner: DocumentOwnerV2::Definition { id: id(2) },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: KernelEntityV2::Body { body }.into(),
            },
        }],
        instances: (0..count)
            .map(|i| {
                let m = [
                    [1., 0., 0., (i / 100) as f64 * 6.],
                    [0., 1., 0., (i % 100) as f64 * 6.],
                    [0., 0., 1., 0.],
                    [0., 0., 0., 1.],
                ];
                DocumentInstanceV2 {
                    id: id(i + 100),
                    name: format!("Column {i}"),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    definition: id(2),
                    layer: id(1),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    native_transform: m,
                    metre_transform: m,
                }
            })
            .collect(),
    };
    let mut session = KernelSessionV2::new("fixture").unwrap();
    session.import_document_atomic_at(0, graph, vec![]).unwrap();
    session.export_checkpoint_json().unwrap()
}
fn call(registry: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let input = q.to_string();
    let output = run_session_command_v2(registry, &input);
    if std::env::var_os("TOMO_GRAPH_PATCH_WITNESS").is_some() {
        println!("GRAPH_PATCH_WITNESS {}", json!([input, output]));
    }
    let result: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(result["ok"], true, "{result}");
    result
}
fn read(
    registry: &mut KernelDocumentRegistryV2,
    doc: &str,
    rev: u64,
    base: Option<u64>,
    version: Option<u32>,
) -> Value {
    let mut fields = json!({"expectedRevision":rev,"chordTolerance":0.001});
    if let Some(base) = base {
        fields["baseRevision"] = json!(base);
        fields["baseChordTolerance"] = json!(0.001);
    }
    if let Some(ver) = version {
        fields["baseGraphPatchVersion"] = json!(ver);
    }
    call(registry, doc, "read", fields)
}
fn execute(registry: &mut KernelDocumentRegistryV2, rev: u64, command: Value) -> u64 {
    call(
        registry,
        "doc",
        "execute",
        json!({"expectedRevision":rev,"command":command}),
    )["revision"]
        .as_u64()
        .unwrap()
}
fn merge(graph: &mut Value, patch: &Value) {
    for table in ["instances", "layers"] {
        for update in patch[table].as_array().unwrap() {
            let row = graph[table]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|r| r["id"] == update["id"])
                .unwrap();
            row.as_object_mut()
                .unwrap()
                .extend(update.as_object().unwrap().clone());
        }
    }
}

#[test]
fn native_sparse_graph_transforms_and_layers_preserve_full_read_semantics() {
    // Run with 10000 for the real large model after P0-3 display capacity is enabled.
    let count = std::env::var("TOMO_GRAPH_PATCH_COUNT")
        .ok()
        .map(|n| n.parse::<usize>().unwrap())
        .unwrap_or(120);
    let mut r = KernelDocumentRegistryV2::default();
    let open = call(
        &mut r,
        "doc",
        "stage_open",
        json!({"archive":fixture(count)}),
    );
    let start = open["revision"].as_u64().unwrap();
    let initial = read(&mut r, "doc", start, None, None);
    assert_eq!(initial["result"]["graphPatchVersion"], 1);
    let mut graph = initial["result"]["documentGraph"].clone();
    assert_eq!(graph["status"], "ready");
    assert_eq!(graph["instances"].as_array().unwrap().len(), count);
    let moved = execute(
        &mut r,
        start,
        json!({"type":"transform_batch","targets":[{"kind":"instance","id":id(100)}],
        "transform":{"kind":"move","world_displacement":{"x":1.,"y":2.,"z":3.}}}),
    );
    let patch = read(&mut r, "doc", moved, Some(start), Some(1));
    let legacy = read(&mut r, "doc", moved, Some(start), None);
    assert!(patch["result"].get("documentGraph").is_none());
    assert_eq!(
        patch["result"]["documentGraphPatch"]["instances"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(patch["result"]["documentGraphPatch"]["layers"], json!([]));
    merge(&mut graph, &patch["result"]["documentGraphPatch"]);
    assert_eq!(graph, legacy["result"]["documentGraph"]);
    let hidden = execute(
        &mut r,
        moved,
        json!({"type":"document_edit","edit":{"kind":"layer","edit":[{"kind":"set_visibility","id":id(1),"visible":false},{"kind":"set_locked","id":id(1),"locked":true}]}}),
    );
    let latest = read(&mut r, "doc", hidden, Some(moved), Some(1));
    assert_eq!(
        latest["result"]["documentGraphPatch"]["instances"],
        json!([])
    );
    assert_eq!(
        latest["result"]["documentGraphPatch"]["layers"],
        json!([{"id":id(1),"visible":false,"locked":true}])
    );
    merge(&mut graph, &latest["result"]["documentGraphPatch"]);
    let full = read(&mut r, "doc", hidden, None, None);
    assert_eq!(graph, full["result"]["documentGraph"]);
    assert_eq!(
        graph["definitionViews"],
        initial["result"]["documentGraph"]["definitionViews"]
    );
    let combined = read(&mut r, "doc", hidden, Some(start), Some(1));
    let mut initial_graph = initial["result"]["documentGraph"].clone();
    merge(
        &mut initial_graph,
        &combined["result"]["documentGraphPatch"],
    );
    assert_eq!(initial_graph, graph);
    let unknown_version = read(&mut r, "doc", hidden, Some(start), Some(2));
    assert_eq!(unknown_version["result"]["documentGraph"], graph);
    let undo = execute(&mut r, hidden, json!({"type":"undo"}));
    let undo_read = read(&mut r, "doc", undo, Some(hidden), Some(1));
    assert_eq!(
        undo_read["result"]["documentGraph"],
        legacy["result"]["documentGraph"]
    );
    let redo = execute(&mut r, undo, json!({"type":"redo"}));
    let redo_read = read(&mut r, "doc", redo, Some(undo), Some(1));
    assert_eq!(redo_read["result"]["documentGraph"], graph);
    let archive = call(
        &mut r,
        "doc",
        "checkpoint",
        json!({"expectedRevision":redo}),
    )["result"]["archive"]
        .clone();
    call(&mut r, "cold", "stage_open", json!({"archive":archive}));
    assert_eq!(
        read(&mut r, "cold", redo, Some(redo - 1), Some(1))["result"]["documentGraph"],
        graph
    );
    let full_bytes = full.to_string().len();
    let move_bytes = patch.to_string().len();
    let layer_bytes = latest.to_string().len();
    assert!(move_bytes < full_bytes / 10 && layer_bytes < full_bytes / 10);
    println!("instances={count} full_bytes={full_bytes} move_patch_bytes={move_bytes} layer_patch_bytes={layer_bytes}");
}
