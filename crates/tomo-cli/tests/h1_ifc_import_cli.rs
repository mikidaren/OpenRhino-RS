//! Real native IFC read/write, strict bundle reconciliation and opt-in MCP.
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    primitives::create_box,
    session::KernelSessionV2,
    BodyId, RigidPlacement,
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("tomo-ifc-import-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.0.join(name), bytes).unwrap()
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }
    fn absent(&self, name: &str) {
        assert!(!self.0.join(name).exists())
    }
    fn mcp(&self, profile: &str, frames: &[Value]) -> Vec<Value> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(["mcp", "--profile", profile])
            .current_dir(&self.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for frame in frames {
            writeln!(stdin, "{frame}").unwrap()
        }
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{:?}", output);
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn uuid(n: u64) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
fn frame(z: f64) -> Value {
    json!({"origin":{"x":0.,"y":0.,"z":z},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}})
}
fn actual_source(d: &Scratch) -> (String, String) {
    let p = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., 20., 4.25),
        x_axis: Vec3::unit_y(),
        y_axis: -Vec3::unit_x(),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let body = create_box(BodyId("authored".into()), p, 4., 2., 0.25).unwrap();
    let model: tomo_cad::ifc4::Ifc4Model=serde_json::from_value(json!({
      "project":{"id":"project","uuid":uuid(1),"name":"Project"},
      "spatial":[
       {"id":"site","uuid":uuid(2),"name":"Site","parent_id":"project","aggregation_uuid":uuid(3),"kind":"site","world_frame":frame(0.)},
       {"id":"building","uuid":uuid(4),"name":"Building","parent_id":"site","aggregation_uuid":uuid(5),"kind":"building","world_frame":frame(0.)},
       {"id":"level1","uuid":uuid(6),"name":"Level 1","parent_id":"building","aggregation_uuid":uuid(7),"kind":"storey","world_frame":frame(4.)}
      ],"materials":[{"id":"material","name":"Concrete"}],"occurrences":[{
          "body_id":"authored","uuid":uuid(8),"name":"Explicit stock","storey_id":"level1","containment_uuid":uuid(9),
          "class":"slab","material":{"material_id":"material","relation_uuid":uuid(10)},
          "quantity":{"set_uuid":uuid(11),"relation_uuid":uuid(12),"volume":true,"surface_area":true},
          "layer":{"id":"slabs","name":"Architecture-Slabs","identifier":"A-SLAB"}
      }]
    })).unwrap();
    let source = tomo_cad::ifc4::write_ifc4(&model, &[&body]).unwrap().text;
    let guid = tomo_cad::ifc4::ifc_guid(&uuid(8)).unwrap();
    d.write("source.ifc", &source);
    (source, guid)
}
fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn refused(output: Output) {
    assert!(!output.status.success(), "unexpected acceptance");
    assert!(output.stdout.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stderr).unwrap()["ok"],
        false
    )
}
#[test]
fn actual_ifc_import_bundle_reconcile_extract_and_undo_redo() {
    let d = Scratch::new();
    let (source, guid) = actual_source(&d);
    let reply = ok(d.run(&["ifc", "import", "source.ifc", "--out", "bundle.json"]));
    let bytes = d.read("bundle.json");
    let b: Value = serde_json::from_slice(&bytes).unwrap();
    let id = format!("ifc4:{guid}");
    assert_eq!(
        reply["source_products"],
        json!([{"global_id":guid,"body_id":id}])
    );
    assert_eq!(b["source_spf"], source);
    assert_eq!(b["source_products"], reply["source_products"]);
    assert_eq!(b["model"]["occurrences"][0]["body_id"], id);
    assert_eq!(b["model"]["occurrences"][0]["class"], "slab");
    assert_eq!(
        b["model"]["occurrences"][0]["layer"]["identifier"],
        "A-SLAB"
    );
    assert_eq!(b["model"]["materials"][0]["name"], "Concrete");
    assert_eq!(b["revision"], 1);
    let q = &b["quantities"][0];
    assert_eq!(q["body_id"], id);
    assert_eq!(q["source_volume_m3"], 2.0);
    assert_eq!(q["native_volume_m3"], 2.0);
    assert_eq!(q["source_surface_area_m2"], 19.0);
    assert_eq!(q["native_surface_area_m2"], 19.0);
    assert_eq!(q["method"], "exact_binary64");
    refused(d.run(&["ifc", "import", "source.ifc", "--out", "bundle.json"]));
    assert_eq!(d.read("bundle.json"), bytes);
    let reexport = ok(d.run(&["ifc", "re-export", "bundle.json", "--out", "re-export.ifc"]));
    assert_eq!(reexport["cold_reimport_verified"], true);
    ok(d.run(&["ifc", "import", "re-export.ifc", "--out", "reimport.json"]));
    let reparsed: Value = serde_json::from_slice(&d.read("reimport.json")).unwrap();
    assert_eq!(reparsed["source_products"], b["source_products"]);
    assert_eq!(reparsed["quantities"], b["quantities"]);
    refused(d.run(&["ifc", "re-export", "bundle.json", "--out", "re-export.ifc"]));
    // A bundled semantic document is deliberately not a bare native checkpoint.
    // Extraction must be an explicit separate action.
    refused(d.run(&[
        "kernel",
        "step",
        "bundle.json",
        "--body-id",
        &id,
        "--out",
        "bundle.step",
    ]));
    d.absent("bundle.step");
    ok(d.run(&["ifc", "checkpoint", "bundle.json", "--out", "native.json"]));
    let checkpoint = b["checkpoint"].as_str().unwrap();
    assert_eq!(d.read("native.json"), checkpoint.as_bytes());
    let mut cold = KernelSessionV2::import_checkpoint_json("independent-cold", checkpoint).unwrap();
    let key = EntityIdV2(id.clone());
    let body = cold.body(&key).unwrap().clone();
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (8, 12, 6)
    );
    assert_eq!(body.placement.frame().origin, Vec3::new(10., 20., 4.25));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.body(&key).is_err());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &body);
    let step = ok(d.run(&[
        "kernel",
        "step",
        "native.json",
        "--body-id",
        &id,
        "--out",
        "actual.step",
    ]));
    assert!(!step.is_null());
    assert!(d.read("actual.step").starts_with(b"ISO-10303-21"));
    refused(d.run(&["ifc", "checkpoint", "bundle.json", "--out", "native.json"]));
    assert_eq!(d.read("source.ifc"), source.as_bytes());
    assert_eq!(d.read("bundle.json"), bytes);
}
#[test]
fn verify_detached_ifc_checkpoint_recovers_only_the_original_binding() {
    let d = Scratch::new();
    let (source, guid) = actual_source(&d);
    let imported = ok(d.run(&["ifc", "import", "source.ifc", "--out", "bundle.json"]));
    let extracted = ok(d.run(&["ifc", "checkpoint", "bundle.json", "--out", "native.json"]));
    let native = d.read("native.json");
    let bundle = d.read("bundle.json");
    let cli = |bundle, checkpoint| {
        d.run(&[
            "ifc",
            "verify-checkpoint",
            bundle,
            "--checkpoint",
            checkpoint,
        ])
    };
    let bound = ok(cli("bundle.json", "native.json"));
    assert_eq!(extracted["source_products"], imported["source_products"]);
    assert_eq!(bound["checkpoint_matches_source_bundle"], true);
    assert_eq!(bound["source_products"], imported["source_products"]);
    assert_eq!(bound["model"]["occurrences"][0]["class"], "slab");
    assert_eq!(
        bound["model"]["occurrences"][0]["body_id"],
        format!("ifc4:{guid}")
    );
    assert_eq!(bound["editable_ifc_semantics"], false);

    let mut edited = KernelSessionV2::import_checkpoint_json(
        "edited-ifc",
        std::str::from_utf8(&native).unwrap(),
    )
    .unwrap();
    edited
        .execute(KernelCommandV2::Move {
            body: BodyId(format!("ifc4:{guid}")),
            world_displacement: Vec3::new(1., 0., 0.),
        })
        .unwrap();
    d.write("edited.json", edited.export_checkpoint_json().unwrap());
    refused(cli("bundle.json", "edited.json"));
    d.write("altered.json", "{}");
    refused(cli("bundle.json", "altered.json"));

    let mut altered_bundle: Value = serde_json::from_slice(&bundle).unwrap();
    altered_bundle["model"]["occurrences"][0]["class"] = json!("wall");
    d.write("altered-bundle.json", altered_bundle.to_string());
    refused(cli("altered-bundle.json", "native.json"));

    assert_eq!(d.read("source.ifc"), source.as_bytes());
    assert_eq!(d.read("bundle.json"), bundle);
    assert_eq!(d.read("native.json"), native);
}

#[test]
fn malformed_unsupported_and_tampered_bundle_never_publish() {
    let d = Scratch::new();
    let (source, _) = actual_source(&d);
    ok(d.run(&["ifc", "import", "source.ifc", "--out", "bundle.json"]));
    let original: Value = serde_json::from_slice(&d.read("bundle.json")).unwrap();
    for (i, patch) in [
        ("model", json!({"invented":true})),
        ("checkpoint", json!("{}")),
        ("source_products", json!([])),
        ("quantities", json!([])),
        ("revision", json!(3)),
        ("source_spf", json!("ISO-10303-21;")),
    ]
    .into_iter()
    .enumerate()
    {
        let mut edited = original.clone();
        edited[patch.0] = patch.1;
        let name = format!("tampered-{i}.json");
        d.write(&name, edited.to_string());
        refused(d.run(&["ifc", "checkpoint", &name, "--out", "bad.json"]));
        refused(d.run(&["ifc", "re-export", &name, "--out", "bad.ifc"]));
        d.absent("bad.ifc");
        d.absent("bad.json");
    }
    let duplicate = format!(
        "{{\"schema\":\"duplicate\",{}",
        original.to_string().strip_prefix('{').unwrap()
    );
    d.write("duplicate.json", duplicate);
    refused(d.run(&["ifc", "checkpoint", "duplicate.json", "--out", "bad.json"]));
    d.absent("bad.json");
    d.write("invalid.ifc", b"not IFC");
    d.write("non-utf8.ifc", [0xff, 0xfe]);
    d.write("large.ifc", vec![b' '; 1024 * 1024 + 1]);
    for name in ["invalid.ifc", "non-utf8.ifc", "large.ifc"] {
        refused(d.run(&["ifc", "import", name, "--out", "bad.json"]));
        d.absent("bad.json")
    }
    refused(d.run(&["ifc", "import", "source.ifc", "--out", "source.ifc"]));
    refused(d.run(&[
        "ifc",
        "import",
        "source.ifc",
        "--out",
        "missing/bundle.json",
    ]));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.0.join("never-created.json"), d.0.join("dangling.json"))
            .unwrap();
        refused(d.run(&["ifc", "import", "source.ifc", "--out", "dangling.json"]));
        assert!(fs::symlink_metadata(d.0.join("dangling.json"))
            .unwrap()
            .file_type()
            .is_symlink());
        d.absent("never-created.json");
    }
    assert_eq!(d.read("source.ifc"), source.as_bytes());
}
fn init() -> Vec<Value> {
    vec![
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ]
}
fn call(id: u32, arguments: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"tomo3d_ifc_import","arguments":arguments}})
}
#[test]
fn exact_ifc_mcp_actual_inline_bundle_no_paths_and_old_profile_unchanged() {
    let d = Scratch::new();
    let (source, _) = actual_source(&d);
    ok(d.run(&["ifc", "import", "source.ifc", "--out", "bundle.json"]));
    let old: Value = serde_json::from_slice(&d.read("bundle.json")).unwrap();
    let mut requests = init();
    requests.push(call(
        3,
        json!({"schema":"tomo.ifc-import-request/1","spf":source}),
    ));
    requests.push(call(
        4,
        json!({"schema":"tomo.ifc-import-request/1","spf":"invalid"}),
    ));
    requests.push(call(
        5,
        json!({"schema":"tomo.ifc-import-request/1","spf":"invalid","out":"forbidden.json"}),
    ));
    let result = d.mcp("exact-ifc", &requests);
    assert_eq!(result.len(), 5);
    assert_eq!(result[1]["result"]["tools"][0]["name"], "tomo3d_ifc_import");
    assert_eq!(result[2]["result"]["isError"], false, "{}", result[2]);
    assert_eq!(result[2]["result"]["structuredContent"]["bundle"], old);
    assert_eq!(result[3]["result"]["isError"], true);
    assert!(result[3]["result"]["structuredContent"]
        .get("bundle")
        .is_none());
    assert_eq!(result[4]["error"]["code"], -32602);
    d.absent("forbidden.json");
    let mut legacy = init();
    legacy.push(call(
        3,
        json!({"schema":"tomo.ifc-import-request/1","spf":"invalid"}),
    ));
    let result = d.mcp("exact-cad", &legacy);
    assert_eq!(result[1]["result"]["tools"].as_array().unwrap().len(), 1);
    assert_eq!(result[1]["result"]["tools"][0]["name"], "tomo3d_cad_batch");
    assert_eq!(result[2]["error"]["code"], -32602);
}

#[test]
fn explicit_advanced_export_is_opt_in_and_preserves_existing_source() {
    use tomo_nurbs::brep::v2::section_sweep::create_section_sweep;
    let d = Scratch::new();
    actual_source(&d);
    ok(d.run(&["ifc", "import", "source.ifc", "--out", "bundle.json"]));
    let bundle: Value = serde_json::from_slice(&d.read("bundle.json")).unwrap();
    let mut model = bundle["model"].clone();
    model["occurrences"][0]["body_id"] = json!("section");
    model["occurrences"][0]["quantity"] = Value::Null;
    let profile = [
        Vec3::new(-2., -2., 0.),
        Vec3::new(2., -2., 0.),
        Vec3::new(2., 2., 0.),
        Vec3::new(-2., 2., 0.),
    ];
    let body = create_section_sweep(
        BodyId("section".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        &profile,
        16.,
        1.,
        1e-9,
    )
    .unwrap();
    let mut session = KernelSessionV2::new("advanced-cli-source").unwrap();
    session.import_bodies_atomic_at(0, vec![body]).unwrap();
    let checkpoint = session.export_checkpoint_json().unwrap();
    d.write("section.json", &checkpoint);
    let mapping=json!({"schema":"tomo.ifc-exact-mapping/1","expected_revision":1,"body_id":"section","mapping":model}).to_string();
    d.write("mapping.json", &mapping);
    let base = [
        "kernel",
        "ifc-export",
        "section.json",
        "--body-id",
        "section",
        "--mapping",
        "mapping.json",
        "--out",
        "section.ifc",
    ];
    refused(d.run(&base));
    d.absent("section.ifc");
    let mut flags = base.to_vec();
    flags.extend(["--advanced-brep", "--cardinal-facets"]);
    refused(d.run(&flags));
    d.absent("section.ifc");
    let mut flags = base.to_vec();
    flags.push("--advanced-brep");
    let receipt = ok(d.run(&flags));
    assert_eq!(receipt["geometry_profile"], "advanced_brep");
    assert_eq!(receipt["geometry_kind"], "advanced_brep");
    let out = String::from_utf8(d.read("section.ifc")).unwrap();
    assert!(out.contains("IFCADVANCEDBREP("));
    assert_eq!(
        out.matches("=IFCRATIONALBSPLINESURFACEWITHKNOTS(").count(),
        4
    );
    assert_eq!(out.matches("=IFCRATIONALBSPLINECURVEWITHKNOTS(").count(), 4);
    refused(d.run(&flags));
    assert_eq!(d.read("section.ifc"), out.as_bytes());
    // The bounded inverse retains the true rational surfaces, not a mesh.
    ok(d.run(&[
        "ifc",
        "import",
        "section.ifc",
        "--out",
        "advanced-import.json",
    ]));
    let imported: Value = serde_json::from_slice(&d.read("advanced-import.json")).unwrap();
    let imported_session = KernelSessionV2::import_checkpoint_json(
        "advanced-cold",
        imported["checkpoint"].as_str().unwrap(),
    )
    .unwrap();
    let source_id = imported["source_products"][0]["body_id"].as_str().unwrap();
    let actual = imported_session
        .body(&EntityIdV2(source_id.into()))
        .unwrap();
    assert_eq!(
        actual
            .faces
            .iter()
            .filter(|f| matches!(
                f.surface,
                tomo_nurbs::brep::v2::Surface3D::NurbsSurface { .. }
            ))
            .count(),
        4
    );
    assert_eq!(d.read("section.json"), checkpoint.as_bytes());
    assert_eq!(d.read("mapping.json"), mapping.as_bytes());
}

#[test]
fn actual_gross_wall_void_and_analytic_circle_reexport_without_double_cut() {
    use tomo_cad::ifc4::{write_ifc4_with_openings, Ifc4Model, Ifc4Opening, Ifc4OpeningType};
    use tomo_nurbs::brep::v2::{measure::measure, primitives::create_cylinder};
    let d = Scratch::new();
    actual_source(&d);
    ok(d.run(&["ifc", "import", "source.ifc", "--out", "base.json"]));
    let parsed: Value = serde_json::from_slice(&d.read("base.json")).unwrap();
    let mut model: Ifc4Model = serde_json::from_value(parsed["model"].clone()).unwrap();
    model.occurrences[0].body_id = BodyId("host".into());
    model.occurrences[0].class = tomo_cad::ifc4::Ifc4ElementClass::Wall;
    let mut circular = model.occurrences[0].clone();
    circular.body_id = BodyId("circle".into());
    circular.uuid = uuid(20);
    circular.containment_uuid = uuid(21);
    circular.class = tomo_cad::ifc4::Ifc4ElementClass::Roof;
    circular.material = None;
    circular.layer = None;
    if let Some(q) = &mut circular.quantity {
        q.set_uuid = uuid(22);
        q.relation_uuid = uuid(23);
    }
    model.occurrences.push(circular);
    let placement = |x, y, z| {
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(x, y, z),
            ..Plane::xy()
        })
        .unwrap()
    };
    let gross = create_box(
        BodyId("host".into()),
        placement(0., 5., 4.25),
        8.,
        0.25,
        3.75,
    )
    .unwrap();
    let cutter = create_box(
        BodyId("cutter".into()),
        placement(1., 4., 4.25),
        1.5,
        2.,
        2.,
    )
    .unwrap();
    let cylinder =
        create_cylinder(BodyId("circle".into()), placement(3., 4., 4.25), 1., 2.).unwrap();
    let opening = Ifc4Opening {
        host_body_id: gross.id.clone(),
        predefined_type: Ifc4OpeningType::Opening,
        uuid: uuid(24),
        name: "Doorway".into(),
        relation_uuid: uuid(25),
        body: &cutter,
    };
    let source = write_ifc4_with_openings(&model, &[&gross, &cylinder], &[opening])
        .unwrap()
        .text;
    d.write("both.ifc", &source);
    ok(d.run(&["ifc", "import", "both.ifc", "--out", "both.json"]));
    let a: Value = serde_json::from_slice(&d.read("both.json")).unwrap();
    assert_eq!(a["body_count"], 2);
    assert_eq!(a["openings"].as_array().unwrap().len(), 1);
    assert_eq!(a["openings"][0]["gross_volume_m3"], 7.5);
    assert_eq!(a["openings"][0]["removed_volume_m3"], 0.75);
    assert_eq!(a["openings"][0]["net_volume_m3"], 6.75);
    let host_id = a["openings"][0]["host_body_id"].as_str().unwrap();
    let cutter_id = a["openings"][0]["opening_body_id"].as_str().unwrap();
    let cold =
        KernelSessionV2::import_checkpoint_json("void-read", a["checkpoint"].as_str().unwrap())
            .unwrap();
    let host = cold.body(&EntityIdV2(host_id.into())).unwrap();
    assert_eq!(measure(host).unwrap().volume, 6.75);
    assert!(cold.body(&EntityIdV2(cutter_id.into())).is_err());
    let r = ok(d.run(&["ifc", "re-export", "both.json", "--out", "both-new.ifc"]));
    assert_eq!(r["geometry_profile"], "gross_host_and_void");
    let raw = String::from_utf8(d.read("both-new.ifc")).unwrap();
    assert_eq!(raw.matches("=IFCRELVOIDSELEMENT(").count(), 1);
    assert_eq!(raw.matches("=IFCOPENINGELEMENT(").count(), 1);
    assert!(raw.contains("IFCCIRCLEPROFILEDEF("));
    ok(d.run(&["ifc", "import", "both-new.ifc", "--out", "both-new.json"]));
    let b: Value = serde_json::from_slice(&d.read("both-new.json")).unwrap();
    assert_eq!(b["source_products"], a["source_products"]);
    assert_eq!(
        b["openings"][0]["host_body_id"],
        a["openings"][0]["host_body_id"]
    );
    assert_eq!(
        b["openings"][0]["relation_uuid"],
        a["openings"][0]["relation_uuid"]
    );
    assert_eq!(b["openings"][0]["net_volume_m3"], 6.75);
    assert_eq!(b["body_count"], 2);
    assert_eq!(d.read("both.ifc"), source.as_bytes());
}

#[test]
fn ifc_cli_admits_multimegabyte_spf_with_the_same_exact_semantics() {
    let d = Scratch::new();
    let (source, guid) = actual_source(&d);
    let marker = "DATA;";
    assert!(source.contains(marker));
    let padding = " ".repeat(2 * 1024 * 1024);
    let large = source.replacen(marker, &format!("{marker}{padding}"), 1);
    assert!(large.len() > 2 * 1024 * 1024);
    d.write("large.ifc", &large);
    let reply = ok(d.run(&["ifc", "import", "large.ifc", "--out", "large.json"]));
    assert_eq!(reply["body_count"], 1);
    assert_eq!(reply["source_products"][0]["global_id"], guid);
    let b: Value = serde_json::from_slice(&d.read("large.json")).unwrap();
    assert_eq!(b["source_spf"], large);
    ok(d.run(&[
        "ifc",
        "checkpoint",
        "large.json",
        "--out",
        "large-checkpoint.json",
    ]));
    let ordinary = ok(d.run(&["ifc", "import", "source.ifc", "--out", "ordinary.json"]));
    assert_eq!(ordinary["source_products"], reply["source_products"]);
    ok(d.run(&[
        "ifc",
        "checkpoint",
        "ordinary.json",
        "--out",
        "ordinary-checkpoint.json",
    ]));
    assert_eq!(
        d.read("large-checkpoint.json"),
        d.read("ordinary-checkpoint.json")
    );

    let unsupported = large.replace("FILE_SCHEMA(('IFC4'))", "FILE_SCHEMA(('IFC2X3'))");
    assert_ne!(unsupported, large);
    d.write("unsupported.ifc", unsupported);
    let failure = d.run(&[
        "ifc",
        "import",
        "unsupported.ifc",
        "--out",
        "unsupported.json",
    ]);
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr)
        .contains("requires supported IFC2X3 owner history"));
    d.absent("unsupported.json");
}

const LEGACY_WALL: &str = include_str!("fixtures/exact-legacy-wall-ifc2x3.ifc");

#[test]
fn ifc2x3_native_file_preserves_exact_geometry_and_original_source() {
    let d = Scratch::new();
    d.write("legacy.ifc", LEGACY_WALL);
    let reply = ok(d.run(&["ifc", "import", "legacy.ifc", "--out", "legacy.json"]));
    let bundle: Value = serde_json::from_slice(&d.read("legacy.json")).unwrap();
    let guid = "0000000000000000000008";
    let id = format!("ifc2x3:{guid}");
    assert_eq!(reply["source_format"], "IFC2X3");
    assert_eq!(reply["owner_history_retained_in_source_spf"], true);
    assert_eq!(bundle["source_format"], "IFC2X3");
    assert_eq!(bundle["source_spf"], LEGACY_WALL);
    assert_eq!(
        bundle["source_products"],
        json!([{"global_id":guid,"body_id":id}])
    );
    let product = &bundle["model"]["occurrences"][0];
    assert_eq!(product["class"], "wall");
    assert_eq!(product["name"], "Legacy exact rectangular wall");
    assert_eq!(product["layer"]["identifier"], "LEGACY-WALL");
    assert_eq!(bundle["model"]["materials"][0]["name"], "Concrete");
    assert_eq!(bundle["quantities"], json!([]));
    assert_eq!(bundle["openings"], json!([]));

    ok(d.run(&["ifc", "checkpoint", "legacy.json", "--out", "exact.json"]));
    let bound = ok(d.run(&[
        "ifc",
        "verify-checkpoint",
        "legacy.json",
        "--checkpoint",
        "exact.json",
    ]));
    assert_eq!(bound["source_products"], bundle["source_products"]);
    let cold = d.read("exact.json");
    let mut session = KernelSessionV2::import_checkpoint_json(
        "legacy-ifc-cold",
        std::str::from_utf8(&cold).unwrap(),
    )
    .unwrap();
    let key = EntityIdV2(id);
    let body = session.body(&key).unwrap().clone();
    assert_eq!(
        (body.vertices.len(), body.edges.len(), body.faces.len()),
        (8, 12, 6)
    );
    assert_eq!(body.placement.frame().origin, Vec3::new(10., 20., 4.25));
    assert_eq!(body.placement.frame().x_axis, Vec3::unit_y());
    let m = tomo_nurbs::brep::v2::measure::measure(&body).unwrap();
    assert_eq!(m.volume, 2.0);
    assert_eq!(m.area, 19.0);
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session.body(&key).is_err());
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(session.body(&key).unwrap(), &body);

    refused(d.run(&[
        "ifc",
        "re-export",
        "legacy.json",
        "--out",
        "legacy-reexport.ifc",
    ]));
    d.absent("legacy-reexport.ifc");
    let proxy = LEGACY_WALL
        .replace("=IFCWALL(", "=IFCBUILDINGELEMENTPROXY(")
        .replace("#52,#47,$);", "#52,#47,$,.ELEMENT.);");
    d.write("proxy.ifc", proxy);
    ok(d.run(&["ifc", "import", "proxy.ifc", "--out", "proxy.json"]));
    let proxy: Value = serde_json::from_slice(&d.read("proxy.json")).unwrap();
    assert_eq!(
        proxy["model"]["occurrences"][0]["class"],
        "building_element_proxy"
    );

    let circular = LEGACY_WALL.replace(
        "IFCRECTANGLEPROFILEDEF(.AREA.,$,#38,4.,2.)",
        "IFCCIRCLEPROFILEDEF(.AREA.,$,#38,1.)",
    );
    d.write("circle.ifc", circular);
    ok(d.run(&["ifc", "import", "circle.ifc", "--out", "circle.json"]));
    let circle: Value = serde_json::from_slice(&d.read("circle.json")).unwrap();
    let session = KernelSessionV2::import_checkpoint_json(
        "legacy-circle-cold",
        circle["checkpoint"].as_str().unwrap(),
    )
    .unwrap();
    let cylinder = session.body(&key).unwrap();
    let analytic = tomo_nurbs::brep::v2::measure::measure(cylinder).unwrap();
    assert_eq!(analytic.volume, std::f64::consts::PI * 0.25);
    assert_eq!(analytic.area, std::f64::consts::PI * 2.5);
    assert_eq!(d.read("legacy.ifc"), LEGACY_WALL.as_bytes());

    // The path enters semantic validation after the former 1 MiB cap.
    let large = LEGACY_WALL.replacen("DATA;", &format!("DATA;{}", " ".repeat(2 * 1024 * 1024)), 1);
    d.write("large-legacy.ifc", &large);
    ok(d.run(&[
        "ifc",
        "import",
        "large-legacy.ifc",
        "--out",
        "large-legacy.json",
    ]));
    let padded: Value = serde_json::from_slice(&d.read("large-legacy.json")).unwrap();
    assert_eq!(padded["source_spf"], large);
    assert_eq!(padded["checkpoint"], bundle["checkpoint"]);
}

#[test]
fn ifc2x3_subset_declines_unproved_semantics_without_publishing() {
    let d = Scratch::new();
    for (from, to) in [
        ("IFC2X3", "IFC4"),
        ("IFC2X3", "IFC4X3_ADD2"),
        ("'IFC2X3'", "'IFC2X3','IFC4'"),
        ("#84,'Legacy SI project'", "$,'Legacy SI project'"),
        ("IFCOWNERHISTORY(#82,#83", "IFCOWNERHISTORY(#80,#83"),
        ("IFCOWNERHISTORY(#82,#83", "IFCOWNERHISTORY(#82,#81"),
        (".ADDED.", ".FABRICATED."),
        (".ADDED.", ".DELETED."),
        ("1690000000", "-1"),
        ("'SweptSolid'", "'AdvancedBrep'"),
        ("IFCWALL(", "IFCWALLSTANDARDCASE("),
        ("#52,#47,$);", "#52,#47,$,.NOTDEFINED.);"),
        ("IFCMATERIAL('Concrete')", "IFCMATERIAL('Concrete',$,$)"),
    ] {
        let changed = LEGACY_WALL.replace(from, to);
        assert_ne!(changed, LEGACY_WALL, "fixture edit: {from}");
        d.write("refused.ifc", changed);
        refused(d.run(&["ifc", "import", "refused.ifc", "--out", "refused.json"]));
        d.absent("refused.json");
    }
    // Both are legal independent IFC2X3 variants (externally schema/EXPRESS
    // validated): a different explicit length unit, and an unused material
    // declaration retained as source-only metadata. They are now positives.
    for (name,edited) in [
        ("millimetres",LEGACY_WALL.replace(".LENGTHUNIT.,$",".LENGTHUNIT.,.MILLI.")),
        ("unused-material",LEGACY_WALL.replace("#54=IFCPRESENTATION","#90=IFCMATERIAL('unbound');\n#54=IFCPRESENTATION")),
    ] {
        d.write("positive.ifc",&edited);
        let out = format!("{name}.json");
        ok(d.run(&["ifc","import","positive.ifc","--out",&out]));
        let bundle: Value=serde_json::from_slice(&d.read(&out)).unwrap();
        assert_eq!(bundle["source_spf"],edited);
        assert_eq!(bundle["body_count"],1);
        assert_eq!(bundle["engineering_geometry_tolerance_m"],1e-9);
        if name=="millimetres" {
            assert_eq!(bundle["source_length_factor_m"],0.001);
            let session=KernelSessionV2::import_checkpoint_json("legacy-mm",bundle["checkpoint"].as_str().unwrap()).unwrap();
            let body=session.body(&EntityIdV2("ifc2x3:0000000000000000000008".into())).unwrap();
            assert!((tomo_nurbs::brep::v2::measure::measure(body).unwrap().volume-2e-9).abs()<1e-16);
        } else {
            assert!(bundle["source_metadata_rows"].as_array().unwrap().iter().any(|r|r["row"]==90 && r["keyword"]=="IFCMATERIAL"));
        }
    }
    let mut requests = init();
    requests.push(call(
        3,
        json!({"schema":"tomo.ifc-import-request/1","spf":LEGACY_WALL}),
    ));
    let results = d.mcp("exact-ifc", &requests);
    assert_eq!(results[2]["result"]["isError"], true);
    assert!(results[2]["result"]["structuredContent"]
        .get("bundle")
        .is_none());
}

#[test]
fn native_ifc_source_is_owned_and_cli_publishes_the_same_checkpoint_binding() {
    use tomo_cad::ifc4::{
        prepare_ifc4_source, prepare_ifc_file_source, IfcNativeSource, IfcSourceSchema,
    };
    let owned: IfcNativeSource<'static> = prepare_ifc_file_source(LEGACY_WALL.to_owned()).unwrap();
    assert_eq!(owned.source_format(), IfcSourceSchema::Ifc2x3);
    assert_eq!(owned.source_spf(), LEGACY_WALL);
    assert_eq!(owned.revision(), 1);
    assert_eq!(owned.model().occurrences.len(), 1);
    let product = &owned.source_products()[0];
    assert_eq!(product.global_id(), "0000000000000000000008");
    assert_eq!(product.body_id(), "ifc2x3:0000000000000000000008");
    assert!(prepare_ifc4_source(LEGACY_WALL).is_err());
    assert!(prepare_ifc_file_source("").is_err());
    assert!(prepare_ifc_file_source(LEGACY_WALL.replace(".ADDED.", ".DELETED.")).is_err());

    let exact = owned.checkpoint();
    assert!(owned.matches_checkpoint(exact.as_bytes()));
    let mut edited = KernelSessionV2::import_checkpoint_json("edit-owned-ifc", exact).unwrap();
    edited
        .execute(KernelCommandV2::Move {
            body: BodyId(product.body_id().to_owned()),
            world_displacement: Vec3::new(1., 0., 0.),
        })
        .unwrap();
    assert!(!owned.matches_checkpoint(edited.export_checkpoint_json().unwrap().as_bytes()));

    let d = Scratch::new();
    d.write("source.ifc", owned.source_spf());
    ok(d.run(&["ifc", "import", "source.ifc", "--out", "source.json"]));
    let canonical = serde_json::to_value(&owned).unwrap();
    assert_eq!(
        d.read("source.json"),
        serde_json::to_vec(&canonical).unwrap()
    );
}

/// Two independent placement/geometry graphs; only the real spatial parent,
/// OwnerHistory, context and the containment relationship are shared.
fn legacy_pair() -> String {
    let mut extra =
        String::from("#133=IFCWALL('000000000000000000000B',#84,'Second wall',$,$,#152,#147,$);\n");
    for src in LEGACY_WALL.lines().filter(|line| {
        line.strip_prefix('#')
            .and_then(|s| s.split_once('='))
            .and_then(|(n, _)| n.parse::<u32>().ok())
            .is_some_and(|n| (36..=52).contains(&n))
    }) {
        let mut row = src.replace("10.,20.,0.25", "16.,20.,0.25");
        for n in 36..=52 {
            row = row.replace(&format!("#{n}"), &format!("#{}", n + 100));
        }
        extra.push_str(&row);
        extra.push('\n');
    }
    LEGACY_WALL
        .replace("(#33),#4);", "(#133,#33),#4);")
        .replace("#54=IFCPRESENTATION", &(extra + "#54=IFCPRESENTATION"))
}

#[test]
fn ifc2x3_shared_storey_relation_keeps_both_products_and_one_original_guid() {
    let d = Scratch::new();
    let src = legacy_pair();
    d.write("two.ifc", &src);
    ok(d.run(&["ifc", "import", "two.ifc", "--out", "two.json"]));
    let b: Value = serde_json::from_slice(&d.read("two.json")).unwrap();
    assert_eq!(b["source_spf"], src);
    assert_eq!(b["body_count"], 2);
    let products = b["model"]["occurrences"].as_array().unwrap();
    assert_eq!(products.len(), 2);
    for p in products {
        assert_eq!(p["storey_id"], "ifc2x3-row-4");
        assert_eq!(
            p["containment_uuid"],
            "00000000-0000-0000-0000-00000000000a"
        );
    }
    ok(d.run(&[
        "ifc",
        "checkpoint",
        "two.json",
        "--out",
        "two-checkpoint.json",
    ]));
    ok(d.run(&[
        "ifc",
        "verify-checkpoint",
        "two.json",
        "--checkpoint",
        "two-checkpoint.json",
    ]));
    let chk = d.read("two-checkpoint.json");
    let cold =
        KernelSessionV2::import_checkpoint_json("cold-pair", std::str::from_utf8(&chk).unwrap())
            .unwrap();
    for (guid, x) in [
        ("0000000000000000000008", 10.),
        ("000000000000000000000B", 16.),
    ] {
        let id = EntityIdV2(format!("ifc2x3:{guid}"));
        let body = cold.body(&id).unwrap();
        assert_eq!(body.id.0, id.0);
        assert_eq!(body.placement.frame().origin, Vec3::new(x, 20., 4.25));
        assert_eq!(
            tomo_nurbs::brep::v2::measure::measure(body).unwrap().volume,
            2.
        );
    }
    for list in ["()", "(#33,#33)", "(#33,#133,#5)", "(#33,#999)", "(#33)"] {
        d.write(
            "invalid.ifc",
            src.replace("(#133,#33),#4);", &format!("{list},#4);")),
        );
        refused(d.run(&["ifc", "import", "invalid.ifc", "--out", "invalid.json"]));
        d.absent("invalid.json");
    }
    d.write("duplicate.ifc",src.replace("#54=IFCPRESENTATION",
        "#155=IFCRELCONTAINEDINSPATIALSTRUCTURE('000000000000000000000C',#84,$,$,(#133),#4);\n#54=IFCPRESENTATION"));
    refused(d.run(&["ifc", "import", "duplicate.ifc", "--out", "invalid.json"]));
    d.absent("invalid.json");
    let oversized = format!(
        "({}),#4);",
        vec!["#33"; tomo_cad::ifc4::MAX_IFC4_PRODUCTS + 2].join(",")
    );
    d.write("oversized.ifc", src.replace("(#133,#33),#4);", &oversized));
    let limit = d.run(&["ifc", "import", "oversized.ifc", "--out", "invalid.json"]);
    assert!(!limit.status.success());
    assert!(String::from_utf8_lossy(&limit.stderr).contains("resource limit"));
    d.absent("invalid.json");
}

#[test]
fn ifc2x3_retains_distinct_source_label_sets_but_never_interprets_them_as_quantities() {
    let src = LEGACY_WALL.replace(
        "#54=IFCPRESENTATION",
        concat!(
            "#154=IFCPROPERTYSINGLEVALUE('Code',$,IFCLABEL('A'),$);\n",
            "#155=IFCPROPERTYSET('000000000000000000000B',#84,'Set A',$,(#154));\n",
            "#156=IFCRELDEFINESBYPROPERTIES('000000000000000000000C',#84,$,$,(#33),#155);\n",
            "#157=IFCPROPERTYSINGLEVALUE('Status',$,IFCLABEL('B'),$);\n",
            "#158=IFCPROPERTYSET('000000000000000000000D',#84,'Set B',$,(#157));\n",
            "#159=IFCRELDEFINESBYPROPERTIES('000000000000000000000E',#84,$,$,(#33),#158);\n",
            "#54=IFCPRESENTATION"
        ),
    );
    let d = Scratch::new();
    d.write("sets.ifc", &src);
    ok(d.run(&["ifc", "import", "sets.ifc", "--out", "sets.json"]));
    let bundle: Value = serde_json::from_slice(&d.read("sets.json")).unwrap();
    let sets = bundle["source_label_sets"].as_array().unwrap();
    assert_eq!(sets.len(), 2);
    for (i, (r, set, p, name, key, val)) in [
        (156, 155, 154, "Set A", "Code", "A"),
        (159, 158, 157, "Set B", "Status", "B"),
    ]
    .into_iter()
    .enumerate()
    {
        let s = &sets[i];
        assert_eq!(s["relation_row"], r);
        assert_eq!(s["set_row"], set);
        assert_eq!(s["name"], name);
        assert_eq!(s["product_row"], 33);
        assert_eq!(s["body_id"], "ifc2x3:0000000000000000000008");
        assert_eq!(
            s["properties"],
            json!([{"property_row":p,"name":key,"ifc_label":val}])
        );
        assert_eq!(
            tomo_cad::ifc4::ifc_guid(s["relation_uuid"].as_str().unwrap()).unwrap(),
            if i == 0 {
                "000000000000000000000C"
            } else {
                "000000000000000000000E"
            }
        );
        assert_eq!(
            tomo_cad::ifc4::ifc_guid(s["set_uuid"].as_str().unwrap()).unwrap(),
            if i == 0 {
                "000000000000000000000B"
            } else {
                "000000000000000000000D"
            }
        );
    }
    assert_eq!(bundle["quantities"], json!([]));
    assert!(bundle["model"]["occurrences"][0]["quantity"].is_null());
    assert_eq!(bundle["source_spf"].as_str().unwrap(), src);
    ok(d.run(&["ifc", "checkpoint", "sets.json", "--out", "checkpoint.json"]));
    ok(d.run(&[
        "ifc",
        "verify-checkpoint",
        "sets.json",
        "--checkpoint",
        "checkpoint.json",
    ]));
    let mut changed = bundle;
    changed["source_label_sets"][0]["properties"][0]["ifc_label"] = json!("forged");
    d.write("changed.json", serde_json::to_string(&changed).unwrap());
    refused(d.run(&["ifc", "checkpoint", "changed.json", "--out", "forged.json"]));
    d.absent("forged.json");
    let oversized = src.replace(
        "(#154)",
        &format!(
            "({})",
            vec!["#154"; tomo_cad::ifc4::MAX_IFC4_PRODUCTS + 1].join(",")
        ),
    );
    d.write("oversized.ifc", oversized);
    let limited = d.run(&["ifc", "import", "oversized.ifc", "--out", "limit.json"]);
    assert!(
        !limited.status.success()
            && String::from_utf8_lossy(&limited.stderr).contains("resource limit")
    );
    d.absent("limit.json");
    d.write(
        "empty-label.ifc",
        src.replace("IFCLABEL('A')", "IFCLABEL('')"),
    );
    ok(d.run(&[
        "ifc",
        "import",
        "empty-label.ifc",
        "--out",
        "empty-label.json",
    ]));
    let empty: Value = serde_json::from_slice(&d.read("empty-label.json")).unwrap();
    assert_eq!(
        empty["source_label_sets"][0]["properties"][0]["ifc_label"],
        ""
    );
    // A typed length is legitimate source metadata, not a native measured
    // BIM quantity. This formerly unsupported positive remains bound to SPF.
    d.write("typed.ifc",src.replace("IFCLABEL('A')","IFCLENGTHMEASURE(2.6)"));
    ok(d.run(&["ifc","import","typed.ifc","--out","typed.json"]));
    let typed:Value=serde_json::from_slice(&d.read("typed.json")).unwrap();
    assert!(typed["source_metadata_rows"].as_array().unwrap().iter().any(|r|r["row"]==154 && r["keyword"]=="IFCPROPERTYSINGLEVALUE"));
    assert_eq!(typed["quantities"],json!([]));
    assert!(typed["model"]["occurrences"][0]["quantity"].is_null());
    for (from, to) in [
        ("IFCLABEL('A'),$", "IFCLABEL('A'),#2"),
        ("(#154)", "(#154,#154)"),
        ("'Set B'", "'Set A'"),
        ("(#157)", "(#154)"),
        ("(#33),#158", "(#33),#155"),
        ("(#33),#158", "(#33,#33),#158"),
        ("#33=IFCWALL(", "#33=IFCSPACE("),
        ("#155=IFCPROPERTYSET", "#155=IFCELEMENTQUANTITY"),
        ("000000000000000000000C", "000000000000000000000E"),
    ] {
        d.write("bad.ifc", src.replace(from, to));
        let out = d.run(&["ifc", "import", "bad.ifc", "--out", "bad.json"]);
        assert!(!out.status.success(), "accepted {from}→{to}");
        d.absent("bad.json");
    }
}

#[test]
fn cad2bim_shared_native_block_over_old_export_limit() {
    shared_native_ifc_capacity(36);
}
#[test]
#[ignore = "actual 12k validated native shared document and full IFC export/import benchmark"]
fn cad2bim_ten_thousand_native_shared_occurrences() {
    shared_native_ifc_capacity(12_000);
}
fn shared_native_ifc_capacity(count: u64) {
    let half = count / 2;
    let width = if count > 1000 { 100 } else { 6 };
    let product_base = if count > 1000 { 100000 } else { 2000 };
    let relation_base = if count > 1000 { 200000 } else { 3000 };
    use tomo_nurbs::brep::v2::{command::KernelEntityV2, session_document::*};
    let d = Scratch::new();
    let layer_id = DocumentIdV2(uuid(501));
    let def_id = DocumentIdV2(uuid(502));
    let object_id = DocumentIdV2(uuid(503));
    let floor_definitions = [DocumentIdV2(uuid(504)), DocumentIdV2(uuid(505))];
    let floor_roots = [DocumentIdV2(uuid(506)), DocumentIdV2(uuid(507))];
    let body = create_box(
        BodyId("column-source".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        0.5,
        0.5,
        3.,
    )
    .unwrap();
    let layer = DocumentLayerV2 {
        id: layer_id.clone(),
        name: "Columns".into(),
        parent: None,
        material: None,
        color: [120, 120, 120, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    };
    let definition = DocumentDefinitionV2 {
        id: def_id.clone(),
        name: "Column".into(),
        description: "Shared structural member".into(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members: vec![object_id.clone()],
    };
    let object = DocumentObjectV2 {
        id: object_id.clone(),
        name: "Column local".into(),
        owner: DocumentOwnerV2::Definition { id: def_id.clone() },
        mode: DocumentObjectModeV2::DefinitionMember,
        layer: layer_id.clone(),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::DefinitionEntity {
            entity: KernelEntityV2::Body { body }.into(),
        },
    };
    let mut definitions = vec![definition];
    let mut floor_members = [Vec::new(), Vec::new()];
    let mut instances = Vec::new();
    let mut bindings = Vec::new();
    let mut occurrences = Vec::new();
    let mut profiles = Vec::new();
    for i in 0..count {
        let floor = usize::from(i >= half);
        let distributed_member = DocumentIdV2(uuid(1000 + i));
        let x = ((i % half) % width) as f64 * 4.;
        let y = ((i % half) / width) as f64 * 4.;
        let matrix = [
            [1., 0., 0., x],
            [0., 1., 0., y],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        floor_members[floor].push(distributed_member.clone());
        instances.push(DocumentInstanceV2 {
            id: distributed_member.clone(),
            name: format!("Grid column {i}"),
            owner: DocumentOwnerV2::Definition { id: floor_definitions[floor].clone() },
            mode: DocumentObjectModeV2::DefinitionMember,
            definition: def_id.clone(),
            layer: layer_id.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform: matrix,
            metre_transform: matrix,
        });
        let id = format!("exchange-column-{i}");
        bindings.push(json!({"body_id":id,"source_body_id":"column-source","object_id":object_id.0,"instance_path":[floor_roots[floor].0,distributed_member.0]}));
        occurrences.push(json!({"body_id":id,"uuid":uuid(product_base+i),"name":format!("主体结构钢筋混凝土柱 / Structural column {i}"),
            "storey_id":if i<half{"level0"}else{"level1"},"containment_uuid":uuid(relation_base+i),"class":"column",
            "layer":{"id":format!("structural-{floor}"),"name":format!("Structure floor {floor}"),"identifier":format!("STR-{floor}")},
            "material":{"material_id":"concrete","relation_uuid":uuid(300000+i)},
            "quantity":{"set_uuid":uuid(400000+i),"relation_uuid":uuid(500000+i),"volume":true,"surface_area":true}}));
        // Certified planar closed face loops and swept solids are both
        // legitimate, independently readable representations of these bodies.
        let profile = if i % 5 < 3 { "cardinal_facets" } else { "strict_default" };
        profiles.push(json!({"body_id":id,"profile":profile}));
    }
    for (floor, members) in floor_members.into_iter().enumerate() {
        definitions.push(DocumentDefinitionV2 {
            id: floor_definitions[floor].clone(),
            name: format!("Floor {floor} column assembly"),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: String::new(),
            members,
        });
        let matrix = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., floor as f64 * 3.],
            [0., 0., 0., 1.],
        ];
        instances.push(DocumentInstanceV2 {
            id: floor_roots[floor].clone(),
            name: format!("Floor {floor} columns"),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: floor_definitions[floor].clone(),
            layer: layer_id.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            native_transform: matrix,
            metre_transform: matrix,
        });
    }
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![layer],
        materials: vec![],
        groups: vec![],
        definitions,
        objects: vec![object],
        instances,
    };
    let mut session = KernelSessionV2::new("native-ifc-repeated-structure").unwrap();
    session.import_document_atomic_at(0, graph, vec![]).unwrap();
    let cp = session.export_checkpoint_json().unwrap();
    d.write("native.json", &cp);
    let manifest = json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":session.revision(),"mapping":{
        "project":{"id":"project","uuid":uuid(1),"name":"Repeated structure"},
        "spatial":[
        {"id":"site","uuid":uuid(2),"name":"Site","parent_id":"project","aggregation_uuid":uuid(3),"kind":"site","world_frame":frame(0.)},
        {"id":"building","uuid":uuid(4),"name":"Building","parent_id":"site","aggregation_uuid":uuid(5),"kind":"building","world_frame":frame(0.)},
        {"id":"level0","uuid":uuid(6),"name":"Ground","parent_id":"building","aggregation_uuid":uuid(7),"kind":"storey","world_frame":frame(0.)},
        {"id":"level1","uuid":uuid(8),"name":"Upper","parent_id":"building","aggregation_uuid":uuid(9),"kind":"storey","world_frame":frame(3.)}],
        "materials":[{"id":"concrete","name":"Reinforced concrete"}],"occurrences":occurrences},"profiles":profiles,"openings":[],"source_occurrences":bindings});
    d.write("mapping.json", serde_json::to_vec(&manifest).unwrap());
    let proof = std::env::var_os("TOMO_CAD2BIM_BLOCK_PROOF").map(PathBuf::from);
    if let Some(root) = &proof {
        fs::create_dir_all(root).unwrap();
        for name in ["native.json", "mapping.json"] {
            fs::write(root.join(name), d.read(name)).unwrap();
        }
    }
    if std::env::var_os("TOMO_CAD2BIM_FIXTURE_ONLY").is_some() {
        assert!(proof.is_some(), "fixture-only mode requires a proof directory");
        return;
    }
    if count > 1000 {
        if let Ok(old) = std::env::var("TOMO_CAD2BIM_OLD_NATIVE_CLI") {
            let baseline = Command::new(old)
                .current_dir(&d.0)
                .args([
                    "ifc",
                    "export-model",
                    "native.json",
                    "--mapping",
                    "mapping.json",
                    "--out",
                    "old-limit.ifc",
                ])
                .output()
                .unwrap();
            assert!(!baseline.status.success());
            d.absent("old-limit.ifc");
            if let Some(root) = &proof {
                fs::write(root.join("old-limit.stderr.txt"), baseline.stderr).unwrap();
            }
        }
    }
    let start = std::time::Instant::now();
    let out = d.run(&[
        "ifc",
        "export-model",
        "native.json",
        "--mapping",
        "mapping.json",
        "--out",
        "structure.ifc",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["scope"], "explicit_complete_native_occurrences");
    assert_eq!(r["occurrences"].as_array().unwrap().len(), count as usize);
    eprintln!(
        "actual native IFC export of {} occurrences: {:.3}s",
        count,
        start.elapsed().as_secs_f64()
    );
    assert_eq!(d.read("native.json"), cp.as_bytes());
    let spf = d.read("structure.ifc");
    assert_eq!(r["bytes"].as_u64(), Some(spf.len() as u64));
    if count >= 10_000 {
        assert!(spf.len() > 25_000_000, "IFC payload was {} bytes", spf.len());
    }
    if let Some(root) = &proof {
        fs::write(root.join("structure.ifc"), &spf).unwrap();
        fs::write(root.join("receipt.json"), &out.stdout).unwrap();
    }
    let import_start = std::time::Instant::now();
    let imported = d.run(&["ifc", "import", "structure.ifc", "--out", "structure.json"]);
    let import = ok(imported);
    assert_eq!(import["body_count"].as_u64(), Some(count));
    assert_eq!(import["source_products"].as_array().unwrap().len(), count as usize);
    assert_eq!(import["bytes"].as_u64(), Some(fs::metadata(d.0.join("structure.json")).unwrap().len()));
    eprintln!(
        "actual IFC import of {} bytes / {} products to {} byte native bundle: {:.3}s",
        spf.len(),
        count,
        import["bytes"],
        import_start.elapsed().as_secs_f64()
    );
    let cold = tomo_cad::ifc4::read_ifc4(std::str::from_utf8(&spf).unwrap()).unwrap();
    assert_eq!(cold.bodies.len(), count as usize);
    assert_eq!(cold.quantities.len(), count as usize);
    assert!(cold.quantities.iter().all(|q| q.native_volume_m3 == Some(0.75) && q.native_surface_area_m2 == Some(6.5)));
    let by_uuid = cold
        .model
        .occurrences
        .iter()
        .map(|o| (o.uuid.as_str(), o))
        .collect::<std::collections::BTreeMap<_, _>>();
    let by_body = cold
        .bodies
        .iter()
        .map(|b| (b.id.0.as_str(), b))
        .collect::<std::collections::BTreeMap<_, _>>();
    for i in 0..count {
        let key = uuid(product_base + i);
        let occ = by_uuid[key.as_str()];
        let b = by_body[occ.body_id.0.as_str()];
        assert_eq!(occ.class, tomo_cad::ifc4::Ifc4ElementClass::Column);
        assert_eq!(
            b.placement.frame().origin,
            Vec3::new(
                ((i % half) % width) as f64 * 4.,
                ((i % half) / width) as f64 * 4.,
                if i < half { 0. } else { 3. }
            )
        );
        assert_eq!(
            tomo_nurbs::brep::v2::measure::measure(b).unwrap().volume,
            0.75
        );
    }
    if let Some(root) = proof {
        fs::write(root.join("import-receipt.json"), import.to_string()).unwrap();
    }
}

#[test]
fn factorized_logical_ifc_keeps_two_native_parts_one_guid() {
    let d = Scratch::new();
    let l = uuid(1);
    let o = uuid(2);
    let definition = uuid(3);
    let roots = [uuid(4), uuid(5)];
    let mut local = frame(0.);
    local["origin"]["x"] = json!(0.2);
    let instances = roots.iter().enumerate().map(|(i,id)| {
        let t=json!([[1,0,3+3*i,0]]);
        let _=t; // transforms below are actual native rigid charts
        let matrix=json!([[1,0,0,3+3*i],[0,1,0,0],[0,0,1,3],[0,0,0,1]]);
        json!({"definition":definition,"id":id,"layer":l,"material":null,"material_source":"layer","metre_transform":matrix,"mode":"normal","name":format!("member-{i}"),"native_transform":matrix,"owner":{"kind":"model"}})
    }).collect::<Vec<_>>();
    let native = json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":0,"commands":[
        {"type":"box","id":"member-local","placement":local,"width":0.5,"depth":0.5,"height":3},
        {"type":"document_edit","edit":{"kind":"initialize","edit":{"color":[220,220,220,0],"expanded":true,"id":l,"locked":false,"material":null,"name":"Structure","parent":null,"plot_color":[0,0,0,0],"plot_weight_mm":0,"visible":true}}},
        {"type":"document_edit","edit":{"kind":"attach","edit":[{"geometry":{"id":"member-local","kind":"session_entity"},"id":o,"layer":l,"material":null,"material_source":"layer","mode":"normal","name":"Local member","owner":{"kind":"model"}}]}},
        {"type":"document_edit","edit":{"kind":"block","edit":{"operation":"assemble_blocks","blocks":[{"definition":{"custom_unit_name":"","description":"Generic shared member","id":definition,"members":[o],"metres_per_unit":1,"name":"Shared member","units":4,"url":"","url_tag":""},"instances":instances,"model_objects":[o]}],"groups":[{"id":uuid(6),"members":roots,"name":"Level"}]}}}
    ]});
    d.write("batch.json", serde_json::to_vec(&native).unwrap());
    ok(d.run(&[
        "kernel",
        "apply",
        "--commands",
        "batch.json",
        "--checkpoint-out",
        "native.json",
    ]));
    let original = d.read("native.json");
    let ids = ["exchange-0", "exchange-1"];
    let products=ids.iter().enumerate().map(|(i,id)|json!({"body_id":id,"uuid":uuid(200+i as u64),"name":"The logical component","storey_id":"g","containment_uuid":uuid(300+i as u64),"class":"column","material":null,"quantity":null})).collect::<Vec<_>>();
    let profiles = ids
        .iter()
        .map(|id| json!({"body_id":id,"profile":"strict_default"}))
        .collect::<Vec<_>>();
    let bindings=ids.iter().zip(&roots).map(|(id,root)|json!({"body_id":id,"source_body_id":"member-local","object_id":o,"instance_path":[root]})).collect::<Vec<_>>();
    let mut manifest = json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":4,"mapping":{"project":{"id":"p","uuid":uuid(100),"name":"Logical factor test"},"spatial":[
        {"id":"s","uuid":uuid(101),"name":"Site","parent_id":"p","aggregation_uuid":uuid(102),"kind":"site","world_frame":frame(0.)},
        {"id":"b","uuid":uuid(103),"name":"Building","parent_id":"s","aggregation_uuid":uuid(104),"kind":"building","world_frame":frame(0.)},
        {"id":"g","uuid":uuid(105),"name":"Level","parent_id":"b","aggregation_uuid":uuid(106),"kind":"storey","world_frame":frame(3.)}],"materials":[],"occurrences":products},"profiles":profiles,"openings":[],"source_occurrences":bindings});
    d.write("mapping.json", serde_json::to_vec(&manifest).unwrap());
    let old = d.run(&[
        "ifc",
        "export-model",
        "native.json",
        "--mapping",
        "mapping.json",
        "--out",
        "old.ifc",
    ]);
    assert!(!old.status.success());
    assert!(String::from_utf8_lossy(&old.stderr).contains("not exactly representable"));
    d.absent("old.ifc");
    manifest["logical_products"] = json!([{"uuid":uuid(900),"body_ids":ids}]);
    d.write("mapping.json", serde_json::to_vec(&manifest).unwrap());
    let receipt = ok(d.run(&[
        "ifc",
        "export-model",
        "native.json",
        "--mapping",
        "mapping.json",
        "--out",
        "logical.ifc",
    ]));

    assert_eq!(receipt["logical_product_count"], 1);
    assert_eq!(receipt["native_part_count"], 2);
    assert_eq!(receipt["logical_products"], manifest["logical_products"]);
    assert_eq!(receipt["native_part_local_geometry_cold_verified"], true);
    assert_eq!(receipt["final_standard_syntax_verified"], true);
    assert_eq!(receipt["final_native_editable_import_verified"], false);
    ok(d.run(&[
        "ifc",
        "export-model",
        "native.json",
        "--mapping",
        "mapping.json",
        "--out",
        "repeat.ifc",
    ]));
    assert_eq!(d.read("logical.ifc"), d.read("repeat.ifc"));
    let original_ifc = d.read("logical.ifc");
    assert!(!d
        .run(&[
            "ifc",
            "import",
            "logical.ifc",
            "--out",
            "strict-bundle.json"
        ])
        .status
        .success());
    d.absent("strict-bundle.json");
    let imported = ok(d.run(&[
        "ifc",
        "import-factorized",
        "logical.ifc",
        "--out",
        "factorized-bundle.json",
    ]));
    assert_eq!(imported["logical_product_count"], 1);
    assert_eq!(imported["leaf_body_count"], 2);
    let p = &imported["source_product_bindings"][0];
    assert_eq!(p["native_root_id"], uuid(900));
    assert_eq!(p["storey_elevation_m"], 3.);
    assert_eq!(p["parts"].as_array().unwrap().len(), 2);
    let rev = imported["revision"].as_u64().unwrap();
    ok(d.run(&[
        "ifc",
        "factorized-checkpoint",
        "factorized-bundle.json",
        "--out",
        "imported.json",
    ]));
    let rev_arg = rev.to_string();
    let root_arg = p["native_root_id"].as_str().unwrap();
    let queried = ok(d.run(&[
        "kernel",
        "3dm-occurrences",
        "imported.json",
        "--root",
        root_arg,
        "--expect-revision",
        &rev_arg,
        "--factorized",
    ]));
    assert_eq!(queried["leaves"].as_array().unwrap().len(), 2);
    let remove = json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev,"commands":[{"type":"document_edit","edit":{"kind":"remove","edit":[root_arg]}}]});
    d.write("remove.json", serde_json::to_vec(&remove).unwrap());
    ok(d.run(&[
        "kernel",
        "apply",
        "--checkpoint-in",
        "imported.json",
        "--commands",
        "remove.json",
        "--checkpoint-out",
        "removed.json",
    ]));
    let undo = json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev+1,"commands":[{"type":"undo"}]});
    d.write("undo.json", serde_json::to_vec(&undo).unwrap());
    ok(d.run(&[
        "kernel",
        "apply",
        "--checkpoint-in",
        "removed.json",
        "--commands",
        "undo.json",
        "--checkpoint-out",
        "restored.json",
    ]));
    let graph = |file: &str| {
        let d: Value = serde_json::from_slice(&d.read(file)).unwrap();
        let cursor = d["cursor"].as_u64().unwrap() as usize;
        d["edits"].as_array().unwrap()[..cursor]
            .iter()
            .rev()
            .find_map(|e| e.get("document").cloned())
            .unwrap()
    };
    assert_eq!(graph("imported.json"), graph("restored.json"));
    let move_batch = json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev,"commands":[{"type":"transform_batch","targets":[{"kind":"instance","id":root_arg}],"transform":{"kind":"move","world_displacement":{"x":0.625,"y":-0.375,"z":0.25}}}]});
    d.write("move.json", serde_json::to_vec(&move_batch).unwrap());
    ok(d.run(&[
        "kernel",
        "apply",
        "--checkpoint-in",
        "imported.json",
        "--commands",
        "move.json",
        "--checkpoint-out",
        "moved.json",
    ]));
    let moved_checkpoint = d.read("moved.json");
    let reexport = ok(d.run(&[
        "ifc",
        "factorized-reexport",
        "factorized-bundle.json",
        "--checkpoint",
        "moved.json",
        "--out",
        "moved.ifc",
    ]));
    assert_eq!(reexport["current_native_geometry_exported"], true);
    assert_eq!(reexport["native_revision"], rev + 1);
    assert_eq!(reexport["original_spf_replayed_as_output"], false);
    assert_ne!(d.read("moved.ifc"), original_ifc);
    let reopened = ok(d.run(&[
        "ifc",
        "import-factorized",
        "moved.ifc",
        "--out",
        "moved-bundle.json",
    ]));
    let q = &reopened["source_product_bindings"][0];
    assert_eq!(q["global_id"], p["global_id"]);
    assert_eq!(q["storey_uuid"], p["storey_uuid"]);
    assert_eq!(q["parts"].as_array().unwrap().len(), 2);
    // Generic test's factors all use the same axis basis. Compare actual
    // source-vs-edited translations, not merely the changed revision.
    let origin = |part: &Value, axis: &str| {
        part["ordered_factors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["origin"][axis].as_f64().unwrap())
            .sum::<f64>()
    };
    for (before, after) in p["parts"]
        .as_array()
        .unwrap()
        .iter()
        .zip(q["parts"].as_array().unwrap())
    {
        for (axis, delta) in [("x", 0.625), ("y", -0.375), ("z", 0.25)] {
            assert!((origin(after, axis) - origin(before, axis) - delta).abs() < 1e-12);
        }
    }
    assert_eq!(d.read("moved.json"), moved_checkpoint);
    assert_ne!(graph("imported.json"), graph("removed.json"));
    assert_eq!(d.read("logical.ifc"), original_ifc);
    assert_eq!(d.read("native.json"), original);
}
