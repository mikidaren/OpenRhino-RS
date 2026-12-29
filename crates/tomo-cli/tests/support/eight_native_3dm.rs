//! Native Rhino 8 wire and cold-checkpoint witness for the shared building.
//! The fixture lives in the common lane; no replacement geometry is authored here.
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use tomo_nurbs::{
    brep::v2::{
        measure::measure, session::KernelSessionV2, session_document::DocumentGeometryV2,
        validate::validate, BrepBodyV2, ShellKind,
    },
    io_3dm_v2::{read_native_3dm, Native3dmGeometry},
};

fn command(bin: &Path, operation: &str, input: &Path, args: &[&str], output: &Path) -> Value {
    let result = Command::new(bin)
        .args(["kernel", operation])
        .arg(input)
        .args(args)
        .arg(output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{operation}: {}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let receipt: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(receipt["approximation"], false);
    assert_eq!(receipt["lossless_archive"], false);
    assert_eq!(
        receipt["scope"],
        "explicit_native_document_geometry_metadata_occurrences"
    );
    receipt
}

fn uuid_bytes(id: &str) -> [u8; 16] {
    uuid::Uuid::parse_str(id).unwrap().to_bytes_le()
}

fn verify_body(source: &BrepBodyV2, cold: &BrepBodyV2) -> f64 {
    assert_eq!(source.id, cold.id, "live entity identity");
    let id = &source.id.0;
    let tolerance = 1e-9;
    validate(source, tolerance).unwrap_or_else(|e| panic!("{id}: invalid source: {e}"));
    validate(cold, tolerance).unwrap_or_else(|e| panic!("{id}: invalid 3DM B-Rep: {e}"));
    assert!(
        !cold.shells.is_empty() && cold.shells.iter().all(|s| s.kind != ShellKind::Open),
        "{id}: opened material shell"
    );
    assert_eq!(source.shells, cold.shells, "{id}: shell/face incidence");
    assert_eq!(source.loops, cold.loops, "{id}: loop/coedge order");
    assert_eq!(source.faces.len(), cold.faces.len(), "{id}");
    assert_eq!(source.edges.len(), cold.edges.len(), "{id}");
    assert_eq!(source.vertices.len(), cold.vertices.len(), "{id}");
    assert_eq!(source.coedges.len(), cold.coedges.len(), "{id}");
    for (a, b) in source.faces.iter().zip(&cold.faces) {
        assert_eq!(
            (&a.id, a.orientation, &a.outer_loop, &a.inner_loops),
            (&b.id, b.orientation, &b.outer_loop, &b.inner_loops),
            "{id}: face trim ownership changed"
        );
    }
    for (a, b) in source.edges.iter().zip(&cold.edges) {
        assert_eq!(
            (&a.id, &a.start, &a.end),
            (&b.id, &b.start, &b.end),
            "{id}: edge incidence changed"
        );
    }
    for (a, b) in source.coedges.iter().zip(&cold.coedges) {
        assert_eq!(
            (&a.id, &a.edge, &a.twin, a.orientation),
            (&b.id, &b.edge, &b.twin, b.orientation),
            "{id}: directed edge incidence changed"
        );
    }
    for (a, b) in source.vertices.iter().zip(&cold.vertices) {
        assert_eq!(a.id, b.id, "{id}: vertex identity");
        let p = source.placement.world_point(a.position).unwrap();
        let q = cold.placement.world_point(b.position).unwrap();
        assert!(p.distance(q) <= tolerance, "{id}: world vertex moved");
    }
    let a = measure(source).unwrap_or_else(|e| panic!("{id}: source mass properties: {e}"));
    let b = measure(cold).unwrap_or_else(|e| panic!("{id}: cold mass properties: {e}"));
    assert!(a.volume > 0. && b.volume > 0., "{id}: no positive volume");
    assert!(
        (a.volume - b.volume).abs() <= tolerance * a.area.max(b.area).max(1.),
        "{id}: volume {} -> {}",
        a.volume,
        b.volume
    );
    assert!(
        a.bounds.min.distance(b.bounds.min) <= tolerance
            && a.bounds.max.distance(b.bounds.max) <= tolerance,
        "{id}: world bounds changed"
    );
    b.volume
}

pub fn verify(bin: &Path, out: &Path, source: &Path) -> Value {
    let archive = out.join("native-building.3dm");
    let cold_path = out.join("native-building-cold.json");
    let rearchive = out.join("native-building-cold.3dm");
    let source_text = fs::read_to_string(source).unwrap();
    let original = KernelSessionV2::import_checkpoint_json("3dm-building-source", &source_text)
        .unwrap();
    let graph = original.document_graph().unwrap();
    assert!(graph.source_omissions.is_empty());
    assert!(graph.instances.is_empty(), "shared material fixture must use root solids");
    let revision = original.revision().to_string();
    let exported = command(
        bin,
        "3dm-export",
        source,
        &["--version", "8", "--expect-revision", &revision, "--out"],
        &archive,
    );
    let imported = command(bin, "3dm-import", &archive, &["--checkpoint-out"], &cold_path);
    assert_eq!(exported["version"], 8);
    assert_eq!(imported["source_archive_version"], 80);
    assert_eq!(imported["revision"], 1);
    let bytes = fs::read(&archive).unwrap();
    let wire = read_native_3dm(&bytes).unwrap();
    assert_eq!(wire.layers.len(), graph.layers.len());
    assert_eq!(wire.objects.len(), graph.objects.len());
    assert_eq!(wire.unit_system, graph.unit_system);
    let layers: BTreeMap<_, _> = wire.layers.iter().map(|r| (r.id, r)).collect();
    let wire_objects: BTreeMap<_, _> = wire.objects.iter().map(|r| (r.id, r)).collect();
    assert_eq!(layers.len(), graph.layers.len());
    assert_eq!(wire_objects.len(), graph.objects.len());
    for layer in &graph.layers {
        assert_eq!(layers[&uuid_bytes(&layer.id.0)].name, layer.name);
    }
    let cold = KernelSessionV2::import_checkpoint_json(
        "3dm-building-cold",
        &fs::read_to_string(&cold_path).unwrap(),
    )
    .unwrap();
    assert_eq!(cold.history_depths(), (1, 0));
    let reopened_graph = cold.document_graph().unwrap();
    assert_eq!(reopened_graph.source_omissions.len(), 1);
    let marker = &reopened_graph.source_omissions[0];
    assert_eq!((marker.type_code, marker.byte_length), (0x10000026, 12));
    let mut expected = graph.clone();
    expected.source_omissions = reopened_graph.source_omissions.clone();
    assert_eq!(reopened_graph, &expected, "complete document graph");
    assert_eq!(cold.entities().count(), original.entities().count());
    assert_eq!(cold.entities().count(), graph.objects.len());

    let mut witnesses = Vec::with_capacity(graph.objects.len());
    for obj in &graph.objects {
        let record = wire_objects[&uuid_bytes(&obj.id.0)];
        assert_eq!(record.attributes.name, obj.name);
        assert_eq!(record.layer_index, layers[&uuid_bytes(&obj.layer.0)].index);
        assert!(
            record.source_brep.is_some() && matches!(&record.geometry, Native3dmGeometry::Body(_)),
            "{}: expected actual OpenNURBS B-Rep geometry",
            obj.name
        );
        let DocumentGeometryV2::SessionEntity { id } = &obj.geometry else {
            panic!("{}: expected mapped root geometry", obj.name);
        };
        let a = original.entity(id).and_then(|e| e.body()).unwrap();
        let b = cold.entity(id).and_then(|e| e.body()).unwrap();
        let volume = verify_body(a, b);
        witnesses.push(json!({
            "archive_object_uuid": obj.id.0,
            "native_entity_id": id.0,
            "name": obj.name,
            "archive_layer_uuid": obj.layer.0,
            "layer": layers[&uuid_bytes(&obj.layer.0)].name,
            "faces": b.faces.len(),
            "volume_m3": volume,
        }));
    }
    command(
        bin,
        "3dm-export",
        &cold_path,
        &["--version", "8", "--expect-revision", "1", "--out"],
        &rearchive,
    );
    assert_eq!(fs::read(&rearchive).unwrap(), bytes, "canonical 3DM cold re-export");
    assert_eq!(fs::read_to_string(source).unwrap(), source_text, "source rewritten");
    json!({
        "version": wire.version,
        "file": archive.file_name().unwrap().to_str().unwrap(),
        "bytes": bytes.len(),
        "objects": witnesses,
        "layers": wire.layers.len(),
        "closed_material_bodies": graph.objects.len(),
        "cold_reexport_identical": true,
        "native_history_serialized_in_3dm": false,
    })
}
