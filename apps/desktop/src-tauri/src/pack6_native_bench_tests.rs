//! Opt-in benchmark through the actual managed Tauri host and native kernel.
//! Run the exact test in a fresh child each time; no simulated checkpoints.
use crate::kernel_session_v2_host::{NativeExactProjectRoot, NativeKernelSessionV2};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};
use tomo_cad::profession_container::{Profession, ProfessionAnchor};

const KINDS: [(Profession, &str); 4] = [
    (Profession::Planning, "planning"),
    (Profession::Architecture, "architecture"),
    (Profession::Landscape, "landscape"),
    (Profession::Construction, "construction"),
];

fn dispatch(host: &NativeKernelSessionV2, v: Value) -> Value {
    let r: Value = serde_json::from_str(&host.dispatch(&v.to_string()).unwrap()).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    r
}
fn open(host: &NativeKernelSessionV2, doc: &str, archive: String) -> u64 {
    dispatch(
        host,
        json!({"protocolVersion":2,"op":"stage_open","documentId":doc,"archive":archive}),
    )["revision"]
        .as_u64()
        .unwrap()
}
fn env_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).expect(name))
}
fn write(path: &Path, value: &Value) {
    use std::io::Write;
    let mut f = fs::File::create_new(path).unwrap();
    serde_json::to_writer(&mut f, value).unwrap();
    f.flush().unwrap();
    f.sync_all().unwrap();
}
fn root(path: &Path) -> NativeExactProjectRoot {
    NativeExactProjectRoot::from_trusted_app_data_dir(path).unwrap()
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn doc(index: usize) -> String {
    format!("c6000000-0000-4000-8000-{index:012x}")
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn setup(app: &Path, sources: &Path) -> Value {
    let manifest = read(&sources.join("manifest.json"));
    let mut projects = BTreeMap::new();
    let storage = root(app);
    for (i, (kind, name)) in KINDS.into_iter().enumerate() {
        let host = NativeKernelSessionV2::default();
        let id = doc(i + 1);
        let row = &manifest["sections"][i];
        assert_eq!(row["profession"], name);
        assert_eq!(row["count"], 1500);
        assert_eq!(row["historyDepths"], json!([2, 0]));
        let archive = fs::read_to_string(sources.join(row["file"].as_str().unwrap())).unwrap();
        let revision = open(&host, &id, archive);
        assert_eq!(revision, row["revision"].as_u64().unwrap());
        let metadata = json!({"app":"TOMO3D","schemaVersion":2,"savedAt":"2000-01-01T00:00:00.000Z",
            "name":format!("Fixed {} profession project",name),"activeLayer":"Default","layers":[],
            "meshes":[],"curves":[],"blueprint":{"nodes":[],"wires":[]}});
        let saved = host
            .create_owned_native_exact(&storage, &id, revision, &metadata.to_string())
            .unwrap();
        projects.insert(kind, saved.project_id().to_owned());
    }
    // Real native root anchors on two different actual project sections.
    let anchors = vec![ProfessionAnchor {
        id: doc(999),
        source_profession: Profession::Architecture,
        source_project_id: projects[&Profession::Architecture].clone(),
        source_native_id: Some(
            manifest["sections"][1]["editBodyId"]
                .as_str()
                .unwrap()
                .into(),
        ),
        target_profession: Profession::Planning,
        target_project_id: projects[&Profession::Planning].clone(),
        target_native_id: manifest["sections"][0]["editBodyId"]
            .as_str()
            .unwrap()
            .into(),
    }];
    let host = NativeKernelSessionV2::default();
    let bundle = host.profession_create(app, projects, anchors).unwrap();
    json!({"schema":"tomo.pack6-native-fixture/1","manifest":bundle,"sourceInventory":manifest})
}

fn measured_open(app: &Path, fixture: &Value, full: bool) -> Value {
    let start = Instant::now();
    let host = NativeKernelSessionV2::default();
    let bundle = fixture["manifest"]["bundleId"].as_str().unwrap();
    let mut stages = Vec::new();
    let selected: Vec<_> = if full { KINDS.to_vec() } else { vec![KINDS[1]] };
    for (index, (kind, name)) in selected.into_iter().enumerate() {
        let d = doc(index + 10);
        let stage = host.profession_open(app, bundle, kind, &d).unwrap();
        stages.push((name, d, stage));
    }
    let cold_ms = ms(start);
    // All staged documents remain live in one actual host registry. Verify
    // after the timer that no section was reopened/evicted before completion.
    let mut rows = Vec::new();
    for (name, d, stage) in &stages {
        let first = fixture["sourceInventory"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["profession"].as_str() == Some(name))
            .unwrap()["editBodyId"]
            .as_str()
            .unwrap();
        let witness = dispatch(
            &host,
            json!({"protocolVersion":2,"op":"read","documentId":d,
            "entityId":first,"expectedRevision":stage.revision,"chordTolerance":0.01}),
        );
        assert_eq!(witness["revision"], stage.revision);
        assert_eq!(witness["result"]["views"].as_array().unwrap().len(), 1);
        assert_eq!(witness["result"]["undoDepth"], 2);
        assert_eq!(witness["result"]["redoDepth"], 0);
        rows.push(json!({"profession":name,"revision":stage.revision,"metadata":serde_json::from_str::<Value>(&stage.metadata_json).unwrap()}));
    }
    assert_eq!(rows.len(), if full { 4 } else { 1 });
    json!({"schema":"tomo.pack6-native-host-timing/1","mode":if full{"full"}else{"architecture"},
        "coldOpenMs":cold_ms,"simultaneousLiveSections":rows})
}
fn mass(host: &NativeKernelSessionV2, d: &str, revision: u64, body: &str) -> Value {
    dispatch(
        host,
        json!({"protocolVersion":2,"op":"inspect_mass_properties","documentId":d,
        "expectedRevision":revision,"entityId":body}),
    )["result"]
        .clone()
}
fn x_min(sample: &Value) -> f64 {
    sample["boundsM"]["minLo"][0].as_f64().unwrap()
}
fn edit(app: &Path, fixture: &Value) -> Value {
    let bundle = fixture["manifest"]["bundleId"].as_str().unwrap();
    let body = fixture["sourceInventory"]["sections"][1]["editBodyId"]
        .as_str()
        .unwrap();
    let mut results = Vec::new();
    let mut last_mass: Option<Value> = None;
    for i in 0..2 {
        // New process registry incarnation for each cycle, never reuse the
        // previous in-memory section.
        let host = NativeKernelSessionV2::default();
        let d = doc(i + 20);
        let stage = host
            .profession_open(app, bundle, Profession::Architecture, &d)
            .unwrap();
        let before = mass(&host, &d, stage.revision, body);
        if let Some(last) = &last_mass {
            assert_eq!(&before, last, "cold native geometry changed");
        }
        let reply = dispatch(
            &host,
            json!({"protocolVersion":2,"op":"execute","documentId":d,
            "expectedRevision":stage.revision,"command":{"type":"move","body":body,
            "world_displacement":{"x":0.5,"y":0.,"z":0.}}}),
        );
        let revision = reply["revision"].as_u64().unwrap();
        assert_eq!(revision, stage.revision + 1);
        let after = mass(&host, &d, revision, body);
        assert!((x_min(&after) - x_min(&before) - 0.5).abs() <= 1e-9);
        assert_eq!(before["volumeM3"], after["volumeM3"]);
        assert_eq!(before["areaM2"], after["areaM2"]);
        last_mass = Some(after.clone());
        let saved = host
            .profession_save(
                &d,
                revision,
                stage.manifest.generation,
                &stage.metadata_json,
                stage.ifc_sources_json.as_deref(),
            )
            .unwrap();
        results.push(
            json!({"openedRevision":stage.revision,"savedRevision":revision,"manifest":saved,
                   "nativeGeometryBefore":before,"nativeGeometryAfter":after}),
        );
        host.profession_close(&d, revision).unwrap();
    }
    let host = NativeKernelSessionV2::default();
    let d = doc(99);
    let reopened = host
        .profession_open(app, bundle, Profession::Architecture, &d)
        .unwrap();
    let final_mass = mass(&host, &d, reopened.revision, body);
    assert_eq!(
        Some(final_mass.clone()),
        last_mass,
        "second edit not retained on cold reopen"
    );
    json!({"schema":"tomo.pack6-edit-cycles/1","cycles":results,"coldFinalGeometry":final_mass})
}

#[test]
#[ignore = "fixed native benchmark child; invoked by bench runner with TOMO_PACK6_MODE"]
fn pack6_native_bench() {
    let mode = std::env::var("TOMO_PACK6_MODE").expect("explicit Pack6 benchmark mode");
    let app = env_path("TOMO_PACK6_APP_DATA");
    let out = env_path("TOMO_PACK6_RECEIPT");
    let value = if mode == "setup" {
        setup(&app, &env_path("TOMO_PACK6_SOURCES"))
    } else {
        let fixture = read(&env_path("TOMO_PACK6_FIXTURE"));
        match mode.as_str() {
            "full" => measured_open(&app, &fixture, true),
            "architecture" => measured_open(&app, &fixture, false),
            "edit" => edit(&app, &fixture),
            _ => panic!("unknown Pack6 bench mode"),
        }
    };
    write(&out, &value);
}
