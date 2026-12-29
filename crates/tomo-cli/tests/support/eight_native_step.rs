//! Export the shared eight-class fixture through the native AP242 document
//! writer, then read the published STEP bytes into an independent session.
//! Usage: cargo run -p tomo-cli --example eight_native_step_exchange -- FIXTURE_DIR
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, io::Write, path::Path};
use tomo_nurbs::brep::v2::{
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_workbench_step, write_step, write_workbench_step, StepSchema},
    validate::validate,
    ShellKind,
};

pub fn verify(dir: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    let source_path = dir.join("source.json");
    let source = fs::read_to_string(&source_path)?;
    let native = KernelSessionV2::import_checkpoint_json("eight-step-source", &source)?;
    let graph = native.document_graph().ok_or("expected authored document graph")?;
    let schema = StepSchema::Ap242;
    let unsupported: Vec<_> = native.entities().filter_map(|(id, e)| {
        let body = e.body()?;
        write_step(body, schema).err().map(|err| format!("{}: {err}", id.0))
    }).collect();
    if !unsupported.is_empty() {
        return Err(format!("native STEP gaps: {}", unsupported.join("; ")).into());
    }
    let bytes = write_workbench_step(&native, schema)?;
    let path = dir.join("building.step");
    fs::File::create_new(&path)?.write_all(&bytes)?;
    let (cold_graph, entities) = read_workbench_step(&fs::read(&path)?)?;
    let mut cold = KernelSessionV2::new("eight-step-cold")?;
    cold.import_document_atomic_at(0, cold_graph, entities)?;
    let cold_graph = cold.document_graph().ok_or("STEP cold document missing graph")?;
    assert_eq!(graph.unit_system, cold_graph.unit_system);
    assert_eq!(graph.metres_per_unit, cold_graph.metres_per_unit);
    let rows = |g: &tomo_nurbs::brep::v2::session_document::DocumentGraphV2| {
        let layers = g.layers.iter().map(|l| (l.id.0.clone(), l.name.clone())).collect::<BTreeMap<_,_>>();
        let objects = g.objects.iter().map(|o| (o.id.0.clone(), (o.name.clone(), o.layer.0.clone())));
        let groups = g.groups.iter().map(|g| {
            let mut members = g.members.iter().map(|id| id.0.clone()).collect::<Vec<_>>();
            members.sort();
            (g.id.0.clone(), (g.name.clone(), members))
        });
        (layers, objects.collect::<BTreeMap<_,_>>(), groups.collect::<BTreeMap<_,_>>())
    };
    assert_eq!(rows(graph), rows(cold_graph));
    assert_eq!(native.entities().count(), cold.entities().count());
    let mut bodies = Vec::new();
    for (id, entity) in native.entities() {
        let b = entity.body().ok_or("fixture must contain only closed native bodies")?;
        let received = cold.entity(id).and_then(|e| e.body()).ok_or("missing native STEP body")?;
        assert_eq!(b, received, "native STEP representation mismatch: {}", id.0);
        validate(received, 1e-9)?;
        assert!(matches!(received.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
        let before = measure(b)?;
        let after = measure(received)?;
        assert_eq!(before, after);
        assert!(after.volume.is_finite() && after.volume > 0.);
        bodies.push(json!({
            "body_id": id.0, "volume_m3": after.volume, "area_m2": after.area, "bounds_m": after.bounds,
            "faces": received.faces.len(), "edges": received.edges.len(), "vertices": received.vertices.len(),
            "shells": received.shells.len()
        }));
    }
    assert_eq!(fs::read_to_string(source_path)?, source);
    let receipt = json!({ "schema":"tomo.test-eight-native-step/1", "step_path":"building.step", "step_bytes":bytes.len(),
        "body_count":bodies.len(), "layer_count":graph.layers.len(), "group_count":graph.groups.len(),
        "exact_body_and_topology_match":true,"source_unchanged":true,"bodies":bodies });
    fs::File::create_new(dir.join("step-receipt.json"))?.write_all(&serde_json::to_vec_pretty(&receipt)?)?;
    Ok(receipt)
}
