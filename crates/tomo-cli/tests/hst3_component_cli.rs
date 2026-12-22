//! Real persisted native wrapper and independent cold subprocesses.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    fillet::planar_wall_opening::cut_planar_wall_opening_mm,
    primitives::create_box,
    session::{session_document::*, KernelSessionV2},
    BodyId, FaceId, LoopId, RigidPlacement,
};
use uuid::Uuid;
fn id(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
}
fn seed() -> KernelSessionV2 {
    let body = create_box(
        BodyId("W0".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        0.2,
        3.6,
    )
    .unwrap();
    let wall = cut_planar_wall_opening_mm(
        &body,
        &FaceId("f3".into()),
        &FaceId("f2".into()),
        &[[900, 1200], [2400, 1200], [2400, 2700], [900, 2700]],
        LoopId("W0-window".into()),
        1e-9,
    )
    .unwrap()
    .body;
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 2,
        metres_per_unit: 0.001,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1),
            name: "Walls".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        instances: vec![],
        objects: vec![DocumentObjectV2 {
            id: id(2),
            name: "wall".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: id(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity {
                id: EntityIdV2("W0".into()),
            },
        }],
    };
    let mut s = KernelSessionV2::new("seed").unwrap();
    s.import_document_atomic_at(0, graph, vec![KernelEntityV2::Body { body: wall }])
        .unwrap();
    s
}
fn write(p: &Path, v: Value) {
    fs::write(p, serde_json::to_vec(&v).unwrap()).unwrap();
}
fn p(path: &Path) -> &str {
    path.to_str().unwrap()
}
fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["kernel", "component-session"])
        .args(args)
        .output()
        .unwrap()
}
fn good(args: &[&str]) -> Value {
    let o = run(args);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
#[test]
fn actual_component_archive_cold_move_reopen_extract_and_undo() {
    let dir = std::env::temp_dir().join(format!("tomo-component-{}", Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let native = dir.join("native.json");
    let original = seed().export_checkpoint_json().unwrap();
    fs::write(&native, &original).unwrap();
    let spec = dir.join("bindings.json");
    write(
        &spec,
        json!({"document":id(100),"bindings":[{"relation":id(101),"owner":id(2),"body":"W0","entry_face":"f3","exit_face":"f2","entry_rim":"W0-window","exit_rim":"wall-opening:9:W0-window:exit"}]}),
    );
    let archive = dir.join("initial.component.json");
    let init = good(&["init", p(&native), p(&spec), p(&archive)]);
    assert_eq!(init["revision"], 1);
    assert_eq!(init["epoch"], 0);
    assert_eq!(init["live_authoring_authorized"], false);
    let source = fs::read(&archive).unwrap();
    assert_eq!(good(&["status", p(&archive)]), init);
    let request = dir.join("request.json");
    let req = |epoch, rev, edit, predecessor: &Path| json!({"document":id(100),"expected_epoch":epoch,"expected_revision":rev,"expected_archive":fs::read_to_string(predecessor).unwrap(),"edit":edit});
    let delta = |v| json!({"kind":"move_opening","relation":id(101),"displacement_mm":[0,v]});
    let next = dir.join("moved.component.json");
    write(&request, req(0, 1, delta(6000), &archive));
    assert!(!run(&["apply", p(&archive), p(&request), p(&next)])
        .status
        .success());
    assert!(!next.exists());
    write(&request, req(0, 1, delta(600), &archive));
    let moved = good(&["apply", p(&archive), p(&request), p(&next)]);
    assert_eq!(moved["revision"], 2);
    assert_eq!(moved["epoch"], 1);
    assert_eq!(moved["bindings"], init["bindings"]);
    let terminal = fs::read(&next).unwrap();
    assert_eq!(good(&["status", p(&next)]), moved);
    assert!(!run(&["apply", p(&archive), p(&request), p(&next)])
        .status
        .success());
    assert_eq!(fs::read(&next).unwrap(), terminal);
    assert_eq!(fs::read(&archive).unwrap(), source);
    let branch = dir.join("other-branch.component.json");
    write(&request, req(0, 1, delta(100), &archive));
    let other = good(&["apply", p(&archive), p(&request), p(&branch)]);
    assert_eq!(other["epoch"], moved["epoch"]);
    assert_eq!(other["revision"], moved["revision"]);
    assert_eq!(other["authoritative_head"], false);
    assert_eq!(other["branching_allowed"], true);
    assert_eq!(other["request_deduplicated"], false);
    let wrong_branch = dir.join("wrong-branch.component.json");
    write(&request, req(1, 2, json!({"kind":"undo"}), &next));
    assert!(!run(&["apply", p(&branch), p(&request), p(&wrong_branch)])
        .status
        .success());
    assert!(!wrong_branch.exists());
    let extracted = dir.join("moved-native.json");
    let extract = good(&["extract", p(&next), p(&extracted)]);
    assert_eq!(extract["extracted_native_only"], true);
    assert_eq!(extract["component_bindings_persisted_in_output"], false);
    let cold =
        KernelSessionV2::import_checkpoint_json("cold", &fs::read_to_string(&extracted).unwrap())
            .unwrap();
    assert_eq!(cold.revision(), 2);
    let undone = dir.join("undone.component.json");
    write(&request, req(1, 2, json!({"kind":"undo"}), &next));
    good(&["apply", p(&next), p(&request), p(&undone)]);
    let undo_native = dir.join("undo-native.json");
    good(&["extract", p(&undone), p(&undo_native)]);
    let undo =
        KernelSessionV2::import_checkpoint_json("undo", &fs::read_to_string(undo_native).unwrap())
            .unwrap();
    assert_eq!(
        undo.body(&EntityIdV2("W0".into())).unwrap(),
        seed().body(&EntityIdV2("W0".into())).unwrap()
    );
    assert_eq!(fs::read_to_string(native).unwrap(), original);
    fs::remove_dir_all(dir).unwrap();
}
