use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2, measure::volume_centroid, session::KernelSessionV2, validate,
    ShellKind,
};

const SURFACE: &str = "tomo.blueprint.parameter-surface/1";

struct Scratch(PathBuf);
impl Scratch {
    fn new(graph: &Value) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tomo-public-parameters-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("source.json"), serde_json::to_vec(graph).unwrap()).unwrap();
        Self(dir)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn node(id: &str, kind: &str, params: Value) -> Value {
    json!({"id":id,"kind":kind,"position":[0.,0.],"params":params})
}
fn pin(kind: &str, value: Value) -> Value {
    json!({"kind":kind,"value":value})
}
fn wire(from: &str, port: &str, to: &str, input: &str) -> Value {
    json!({"id":format!("{from}:{port}:{to}:{input}"),"from_node":from,"from_pin":port,"to_node":to,"to_pin":input})
}
fn surface_parameter(
    id: &str,
    key: &str,
    node: &str,
    pin: &str,
    direction: &str,
    ty: &str,
    control: &str,
) -> Value {
    json!({"id":id,"key":key,"label":key,"scope":"global","target":{"nodeId":node,"paramKey":pin,"pinDirection":direction},"pinType":ty,"control":control})
}
fn graph() -> Value {
    let mut width = surface_parameter(
        "pw",
        "building.width",
        "width",
        "value",
        "Output",
        "Float",
        "number",
    );
    width["storageUnit"] = json!("m");
    width["displayUnit"] = json!("mm");
    width["min"] = json!(1.0);
    width["max"] = json!(3.0);
    width["defaultValue"] = pin("Float", json!(1.5));
    let mut height = surface_parameter(
        "ph",
        "building.height",
        "box",
        "height",
        "Input",
        "Float",
        "slider",
    );
    height["scope"] = json!("cluster");
    height["clusterId"] = json!("mass");
    height["min"] = json!(2.0);
    height["max"] = json!(6.0);
    let name = surface_parameter(
        "pn",
        "display.name",
        "out",
        "name",
        "Input",
        "String",
        "text",
    );
    json!({"version":"1.0","name":"Public controls proof","description":"",
        "nodes":[node("width","input.float_literal",json!({"value":pin("Float",json!(2.0))})),
            node("box","solid.box",json!({"depth":pin("Float",json!(3.0)),"height":pin("Float",json!(4.0))})),
            node("out","output.viewport",json!({"name":pin("String",json!("Original"))}))],
        "wires":[wire("width","value","box","width"),wire("box","geometry","out","geometry")],
        "clusters":[{"id":"mass","name":"Mass","position":[0,0],"nodeIds":["width","box","out"],"ports":[]}],
        "parameterSurface":{"schema":SURFACE,"parameters":[width,height,name]}})
}
fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn failure(output: Output, want: &str) {
    assert!(!output.status.success());
    let error: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert!(error["error"].as_str().unwrap().contains(want), "{error}");
    assert!(output.stdout.is_empty());
}
fn project_inner(bytes: &[u8]) -> Value {
    assert_eq!(&bytes[..4], b"TSA1");
    let index_len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let project_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 12 + index_len + project_len);
    let index: Value = serde_json::from_slice(&bytes[12..12 + index_len]).unwrap();
    assert_eq!(index, json!({"items":[],"instances":[]}));
    serde_json::from_slice(&bytes[12 + index_len..]).unwrap()
}
fn native_volume(checkpoint: &Path) -> (f64, KernelSessionV2) {
    let session = KernelSessionV2::import_checkpoint_json(
        "public-control-cold",
        &fs::read_to_string(checkpoint).unwrap(),
    )
    .unwrap();
    assert_eq!(session.revision(), 1);
    assert_eq!(session.history_depths(), (1, 0));
    let volume = {
        let bodies: Vec<_> = session.entities().collect();
        let [(_, KernelEntityV2::Body { body })] = bodies.as_slice() else {
            panic!("not one native body")
        };
        validate::validate(body, 1e-9).unwrap();
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        volume_centroid(body, 1e-9).unwrap().volume
    };
    (volume, session)
}

#[test]
fn discover_and_override_public_parameters_bakes_exact_native_and_preserves_editable_tsa1() {
    let authored = graph();
    let scratch = Scratch::new(&authored);
    let original = scratch.read("source.json");
    let describe = success(scratch.run(&["blueprint", "describe", "source.json", "--json"]));
    assert_eq!(describe["schema"], SURFACE);
    assert_eq!(describe["hasParameterSurface"], true);
    assert_eq!(describe["parameter_count"], 3);
    assert_eq!(
        describe["parameters"][0]["current"],
        pin("Float", json!(2.0))
    );
    assert_eq!(
        describe["parameters"][0]["defaultValue"],
        pin("Float", json!(1.5))
    );
    assert_eq!(describe["parameters"][1]["clusterId"], "mass");
    assert_eq!(
        describe["parameters"][2]["current"],
        pin("String", json!("Original"))
    );
    let validation = success(scratch.run(&["blueprint", "validate-parameters", "source.json"]));
    assert_eq!(validation["valid"], true);
    assert_eq!(validation["parameter_count"], 3);
    let receipt = success(scratch.run(&[
        "kernel",
        "bake-blueprint",
        "source.json",
        "--checkpoint-out",
        "native.json",
        "--project-out",
        "native.tomo3d",
        "--set",
        "building.width=3.5",
        "--set",
        "ph=5",
        "--set",
        "display.name=\"主立面 Δ\"",
    ]));
    assert_eq!(receipt["body_count"], 1);
    assert_eq!(receipt["applied_parameters"].as_array().unwrap().len(), 3);
    assert_eq!(
        receipt["applied_parameters"][0]["outsideRecommendedRange"],
        true
    );
    assert_eq!(
        receipt["applied_parameters"][0]["value"],
        pin("Float", json!(3.5))
    );
    let (volume, session) = native_volume(&scratch.0.join("native.json"));
    assert!((volume - 52.5).abs() < 1e-8);
    assert_eq!(
        session.document_graph().unwrap().objects[0].name,
        "主立面 Δ"
    );
    let archive = project_inner(&scratch.read("native.tomo3d"));
    let editor = &archive["projectMetadata"]["blueprint"];
    assert_eq!(editor["parameterSurface"], authored["parameterSurface"]);
    assert_eq!(editor["clusters"], authored["clusters"]);
    assert_eq!(editor["wires"], authored["wires"]);
    assert_eq!(
        editor["nodes"][0]["params"]["value"],
        pin("Float", json!(3.5))
    );
    assert_eq!(
        editor["nodes"][1]["params"]["height"],
        pin("Float", json!(5.0))
    );
    assert_eq!(
        editor["nodes"][2]["params"]["name"],
        pin("String", json!("主立面 Δ"))
    );
    assert_eq!(
        archive["kernelCheckpoint"],
        String::from_utf8(scratch.read("native.json")).unwrap()
    );
    assert_eq!(scratch.read("source.json"), original);
}

#[test]
fn invalid_overrides_cannot_publish_partial_checkpoint_or_project() {
    let scratch = Scratch::new(&graph());
    let original = scratch.read("source.json");
    for (second, want) in [
        ("pw=4", "duplicate_override"),
        ("box.depth=4", "unknown_parameter"),
        ("ph=true", "invalid_override"),
        ("display.name=not-json", "invalid_override"),
    ] {
        failure(
            scratch.run(&[
                "kernel",
                "bake-blueprint",
                "source.json",
                "--checkpoint-out",
                "native.json",
                "--project-out",
                "native.tomo3d",
                "--set",
                "building.width=3.5",
                "--set",
                second,
            ]),
            want,
        );
        assert!(!scratch.0.join("native.json").exists());
        assert!(!scratch.0.join("native.tomo3d").exists());
        assert_eq!(scratch.read("source.json"), original);
    }
}

#[test]
fn ordinary_bake_keeps_legacy_or_bad_optional_metadata_and_native_geometry() {
    let mut legacy = graph();
    legacy.as_object_mut().unwrap().remove("parameterSurface");
    let scratch = Scratch::new(&legacy);
    let description = success(scratch.run(&["blueprint", "describe", "source.json"]));
    assert_eq!(description["hasParameterSurface"], false);
    assert_eq!(description["parameter_count"], 0);
    failure(
        scratch.run(&[
            "kernel",
            "bake-blueprint",
            "source.json",
            "--checkpoint-out",
            "invalid.json",
            "--set",
            "pw=8",
        ]),
        "missing_surface",
    );
    assert!(!scratch.0.join("invalid.json").exists());
    let mut future = graph();
    future["parameterSurface"]["schema"] = json!("tomo.blueprint.parameter-surface/2");
    future["parameterSurface"]["futureField"] = json!("preserve exactly");
    let scratch = Scratch::new(&future);
    failure(
        scratch.run(&["blueprint", "validate-parameters", "source.json"]),
        "unsupported_surface_schema",
    );
    failure(
        scratch.run(&[
            "kernel",
            "bake-blueprint",
            "source.json",
            "--checkpoint-out",
            "invalid.json",
            "--set",
            "pw=8",
        ]),
        "unsupported_surface_schema",
    );
    assert!(!scratch.0.join("invalid.json").exists());
    success(scratch.run(&[
        "kernel",
        "bake-blueprint",
        "source.json",
        "--checkpoint-out",
        "native.json",
        "--project-out",
        "native.tomo3d.json",
    ]));
    let (volume, _) = native_volume(&scratch.0.join("native.json"));
    assert!((volume - 24.).abs() < 1e-8);
    let archive: Value = serde_json::from_slice(&scratch.read("native.tomo3d.json")).unwrap();
    assert_eq!(
        archive["projectMetadata"]["blueprint"]["parameterSurface"],
        future["parameterSurface"]
    );
}

fn orphan_legacy_paraboloid() -> Value {
    let radius = surface_parameter(
        "pr",
        "shape.radius",
        "old",
        "radius",
        "Input",
        "Float",
        "number",
    );
    let height = surface_parameter(
        "ph",
        "shape.height",
        "old",
        "height",
        "Input",
        "Float",
        "number",
    );
    json!({"version":"1.0","name":"Retained input test","description":"",
       "nodes":[node("old","solid.paraboloid",json!({})),node("out","output.viewport",json!({}))],
       "wires":[wire("old","geometry","out","geometry")],
       "clusters":[{"id":"module","name":"Shape module","position":[0,0],"nodeIds":["old","out"],"ports":[
           {"id":"retained-center","name":"Custom center","direction":"Input","pinType":"Vec3","nodeId":"old","pinId":"center"}
       ]}],
       "parameterSurface":{"schema":SURFACE,"parameters":[radius,height]}})
}

fn assert_paraboloid(path: &Path, height: f64) {
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{command::EntityIdV2, RigidPlacement};
    let session =
        KernelSessionV2::import_checkpoint_json("orphan-port", &fs::read_to_string(path).unwrap())
            .unwrap();
    let mut bodies = session.entities();
    let (_, KernelEntityV2::Body { body }) = bodies.next().unwrap() else {
        panic!("expected one native paraboloid")
    };
    assert!(bodies.next().is_none());
    validate::validate(body, 1e-9).unwrap();
    let mut direct = KernelSessionV2::new("direct-paraboloid").unwrap();
    direct
        .execute(tomo_nurbs::brep::v2::command::KernelCommandV2::Paraboloid {
            id: body.id.clone(),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            radius: 5.0,
            height,
        })
        .unwrap();
    assert_eq!(direct.body(&EntityIdV2::from(&body.id)).unwrap(), body);
}

#[test]
fn raw_orphan_legacy_input_port_migrates_like_desktop_before_describe_and_exact_bake() {
    let graph = orphan_legacy_paraboloid();
    let scratch = Scratch::new(&graph);
    let original = scratch.read("source.json");
    let description = success(scratch.run(&["blueprint", "describe", "source.json"]));
    assert_eq!(
        description["parameters"][0]["current"],
        pin("Float", json!(5.0))
    );
    assert_eq!(
        description["parameters"][1]["current"],
        pin("Float", json!(3.0))
    );
    success(scratch.run(&[
        "kernel",
        "bake-blueprint",
        "source.json",
        "--checkpoint-out",
        "baseline.json",
    ]));
    assert_paraboloid(&scratch.0.join("baseline.json"), 3.0);
    success(scratch.run(&[
        "kernel",
        "bake-blueprint",
        "source.json",
        "--checkpoint-out",
        "edited.json",
        "--project-out",
        "native.tomo3d",
        "--set",
        "shape.height=4",
    ]));
    assert_paraboloid(&scratch.0.join("edited.json"), 4.0);
    let project = project_inner(&scratch.read("native.tomo3d"));
    let edited = &project["projectMetadata"]["blueprint"];
    let old_port = &graph["clusters"][0]["ports"][0];
    let port = &edited["clusters"][0]["ports"][0];
    assert_eq!(port["id"], old_port["id"]);
    assert_eq!(port["name"], old_port["name"]);
    assert_eq!(port["pinId"], "origin");
    assert_eq!(port["nodeId"], old_port["nodeId"]);
    assert_eq!(
        edited["nodes"][0]["params"]["radius"],
        pin("Float", json!(5.0))
    );
    assert_eq!(
        edited["nodes"][0]["params"]["height"],
        pin("Float", json!(4.0))
    );
    assert_eq!(edited["parameterSurface"], graph["parameterSurface"]);
    assert_eq!(edited["wires"], graph["wires"]);
    assert_eq!(scratch.read("source.json"), original);
}

#[test]
fn legacy_cluster_port_migration_rejects_duplicate_native_endpoints() {
    let mut graph = orphan_legacy_paraboloid();
    graph["clusters"][0]["ports"].as_array_mut().unwrap().push(json!({
        "id":"duplicate","name":"Origin","direction":"Input","pinType":"Vec3","nodeId":"old","pinId":"origin"
    }));
    let scratch = Scratch::new(&graph);
    failure(
        scratch.run(&["blueprint", "describe", "source.json"]),
        "duplicate native ports after alias migration",
    );
    failure(
        scratch.run(&[
            "kernel",
            "bake-blueprint",
            "source.json",
            "--checkpoint-out",
            "invalid.json",
        ]),
        "duplicate native ports after alias migration",
    );
    assert!(!scratch.0.join("invalid.json").exists());
}

#[test]
fn legacy_crossing_wire_and_retained_port_migrate_same_endpoint_without_changing_public_identity() {
    let mut graph = json!({"version":"1.0","name":"Old cluster graph","description":"",
    "nodes":[node("base","input.vec3",json!({"x":pin("Float",json!(2.0)),"z":pin("Float",json!(1.0))})),
      node("shape","solid.truncated_pyramid",json!({"bottom_radius":pin("Float",json!(2.4)),
         "top_radius":pin("Float",json!(0.5)),"sides":pin("Int",json!(5)),"height":pin("Float",json!(4.2))})),
      node("out","output.viewport",json!({}))],
    "wires":[wire("base","vec","shape","base"),wire("shape","geometry","out","geometry")],
    "clusters":[{"id":"c","name":"Old native module","position":[1,2],"nodeIds":["shape","out"],"ports":[
        {"id":"base-id","name":"Custom base","direction":"Input","pinType":"Vec3","nodeId":"shape","pinId":"base"},
        {"id":"retained-radius","name":"Custom radius","direction":"Input","pinType":"Float","nodeId":"shape","pinId":"bottom_radius"}
    ]}]});
    graph["parameterSurface"] = json!({"schema":SURFACE,"parameters":[
       surface_parameter("r","radius","shape","radius","Input","Float","number")
    ]});
    let scratch = Scratch::new(&graph);
    let original = scratch.read("source.json");
    let description = success(scratch.run(&["blueprint", "describe", "source.json"]));
    assert_eq!(
        description["parameters"][0]["current"],
        pin("Float", json!(2.4))
    );
    success(scratch.run(&[
        "kernel",
        "bake-blueprint",
        "source.json",
        "--checkpoint-out",
        "native.json",
        "--project-out",
        "native.tomo3d",
    ]));
    let (volume, session) = native_volume(&scratch.0.join("native.json"));
    let expected = (5.0 * (std::f64::consts::TAU / 5.0).sin() / 2.0) * 4.2 / 3.0
        * (2.4 * 2.4 + 2.4 * 0.5 + 0.25);
    assert!((volume - expected).abs() < 1e-8);
    let (_, KernelEntityV2::Body { body }) = session.entities().next().unwrap() else {
        panic!("expected native pyramid")
    };
    assert_eq!(
        body.placement.frame().origin,
        tomo_geom::Vec3::new(2., 0., 1.)
    );
    let archive = project_inner(&scratch.read("native.tomo3d"));
    let bp = &archive["projectMetadata"]["blueprint"];
    assert_eq!(bp["wires"][0]["id"], graph["wires"][0]["id"]);
    assert_eq!(bp["wires"][0]["to_pin"], "origin");
    for i in 0..2 {
        assert_eq!(
            bp["clusters"][0]["ports"][i]["id"],
            graph["clusters"][0]["ports"][i]["id"]
        );
        assert_eq!(
            bp["clusters"][0]["ports"][i]["name"],
            graph["clusters"][0]["ports"][i]["name"]
        );
    }
    assert_eq!(bp["clusters"][0]["ports"][0]["pinId"], "origin");
    assert_eq!(bp["clusters"][0]["ports"][1]["pinId"], "radius");
    assert_eq!(bp["nodes"][1]["params"]["radius"], pin("Float", json!(2.4)));
    assert_eq!(bp["parameterSurface"], graph["parameterSurface"]);
    assert_eq!(scratch.read("source.json"), original);
}

#[test]
fn exact_cli_explicit_direct_outputs_bake_same_graph_without_invented_sinks() {
    let graph = json!({"version":"1.0","name":"Direct exact selection","description":"",
        "nodes":[
            node("a","solid.box",json!({"width":pin("Float",json!(2.0)),"depth":pin("Float",json!(3.0)),"height":pin("Float",json!(2.0))})),
            node("b","solid.box",json!({"width":pin("Float",json!(4.0)),"center":pin("Vec3",json!({"x":8.0,"y":0.0,"z":0.0}))})),
        ],"wires":[],
        "parameterSurface":{"schema":SURFACE,"parameters":[surface_parameter("wa","part.width","a","width","Input","Float","number")]},
    });
    let scratch = Scratch::new(&graph);
    let original = scratch.read("source.json");
    failure(
        scratch.run(&[
            "kernel",
            "bake-blueprint",
            "source.json",
            "--checkpoint-out",
            "unselected.json",
        ]),
        "no selected exact output",
    );
    assert!(!scratch.0.join("unselected.json").exists());
    let result = success(scratch.run(&[
        "kernel",
        "bake-blueprint",
        "source.json",
        "--checkpoint-out",
        "native.json",
        "--project-out",
        "native.tomo3d",
        "--output",
        "a",
        "--output",
        "b:geometry",
        "--set",
        "part.width=5",
    ]));
    assert_eq!(result["body_count"], 2);
    let cp = String::from_utf8(scratch.read("native.json")).unwrap();
    let session = KernelSessionV2::import_checkpoint_json("direct-output", &cp).unwrap();
    let mut volumes = Vec::new();
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            panic!("expected native BRep")
        };
        validate::validate(body, 1e-9).unwrap();
        volumes.push(volume_centroid(body, 1e-9).unwrap().volume);
    }
    volumes.sort_by(f64::total_cmp);
    assert_eq!(volumes.len(), 2);
    assert!((volumes[0] - 16.).abs() < 1e-8);
    assert!((volumes[1] - 30.).abs() < 1e-8);
    assert_eq!(session.history_depths(), (1, 0));
    let archive = project_inner(&scratch.read("native.tomo3d"));
    let bp = &archive["projectMetadata"]["blueprint"];
    assert_eq!(bp["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(bp["wires"], graph["wires"]);
    assert_eq!(bp["parameterSurface"], graph["parameterSurface"]);
    assert_eq!(scratch.read("source.json"), original);
}

#[test]
fn explicit_native_pin_ambiguity_and_non_geometry_are_atomic_errors() {
    let graph = json!({"version":"1.0","name":"Explicit port validation","description":"",
       "nodes":[node("panel","panel.diagrid_brep",json!({})),node("value","input.int_literal",json!({})),node("sphere","nurbs.sphere",json!({}))],
       "wires":[]});
    let scratch = Scratch::new(&graph);
    for (selection, want) in [
        ("panel", "multiple geometry output pins"),
        ("panel:not-a-port", "declared geometry output"),
        ("value:value", "declared geometry output"),
        ("missing", "missing output node"),
    ] {
        failure(
            scratch.run(&[
                "kernel",
                "bake-blueprint",
                "source.json",
                "--checkpoint-out",
                "invalid.json",
                "--output",
                selection,
            ]),
            want,
        );
        assert!(!scratch.0.join("invalid.json").exists());
    }
    failure(
        scratch.run(&[
            "kernel",
            "bake-blueprint",
            "source.json",
            "--checkpoint-out",
            "duplicate.json",
            "--output",
            "sphere:geometry",
            "--output",
            "sphere:brep",
        ]),
        "duplicate selected native output",
    );
    assert!(!scratch.0.join("duplicate.json").exists());
}

#[test]
fn formula_bake_without_overrides_and_storage_override_preserves_authored_project(){
    let mut g=graph();
    g["nodes"][0]["params"]["value"]=pin("Float",json!(4.));
    g["nodes"][1]["params"]["depth"]=pin("Float",json!(2.));
    g["nodes"].as_array_mut().unwrap().push(node("thickness","input.float_literal",json!({"value":pin("Float",json!(200.))})));
    let mut t=surface_parameter("pt","thickness","thickness","value","Output","Float","number");
    t["storageUnit"]=json!("mm");t["displayUnit"]=json!("m");
    g["parameterSurface"]["parameters"].as_array_mut().unwrap().push(t);
    g["parameterSurface"]["parameters"][1]["storageUnit"]=json!("m");
    g["parameterSurface"]["parameters"][1]["formula"]=json!("2.8m + thickness");
    let scratch=Scratch::new(&g);let original=scratch.read("source.json");
    let d=success(scratch.run(&["blueprint","describe","source.json"]));
    assert_eq!(d["parameters"][1]["current"],pin("Float",json!(3.)));
    for (name,args,want) in [("default",vec![],24.),("override",vec!["--set","pt=400"],25.6)]{
        let checkpoint=format!("{name}.json");let project=format!("{name}.tomo3d");
        let mut cmd=vec!["kernel","bake-blueprint","source.json","--checkpoint-out",&checkpoint,"--project-out",&project];
        cmd.extend(args);
        success(scratch.run(&cmd));
        let (volume,_)=native_volume(&scratch.0.join(&checkpoint));
        assert!((volume-want).abs()<1e-8);
        let editor=project_inner(&scratch.read(&project))["projectMetadata"]["blueprint"].clone();
        assert_eq!(editor["parameterSurface"],g["parameterSurface"]);
        assert!((editor["nodes"][1]["params"]["height"]["value"].as_f64().unwrap()-want/8.).abs()<1e-9);
    }
    failure(scratch.run(&["kernel","bake-blueprint","source.json","--set","ph=8","--checkpoint-out","bad.json","--project-out","bad.tomo3d"]),"derived_parameter");
    assert!(!scratch.0.join("bad.json").exists()&&!scratch.0.join("bad.tomo3d").exists());
    assert_eq!(scratch.read("source.json"),original);
    g["nodes"][3]["params"]["value"]=pin("Float",json!(0.));
    g["parameterSurface"]["parameters"][1]["formula"]=json!("1m / (thickness / 1mm)");
    let zero=Scratch::new(&g);
    failure(zero.run(&["kernel","bake-blueprint","source.json","--checkpoint-out","bad.json"]),"division by zero");
    assert!(!zero.0.join("bad.json").exists());
    success(zero.run(&["kernel","bake-blueprint","source.json","--set","pt=0.5","--checkpoint-out","fixed.json"]));
    assert!((native_volume(&zero.0.join("fixed.json")).0-16.).abs()<1e-8);
}
