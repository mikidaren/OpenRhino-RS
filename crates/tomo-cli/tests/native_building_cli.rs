//! Real CLI authoring with native history, explicit semantic IFC4 mapping,
//! independent local lint, cold import, and certified re-export.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, measure::measure, session::KernelSessionV2, Curve3D, Surface3D,
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-architecture-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn cmd(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn run(&self, args: &[&str]) -> Value {
        let r = self.cmd(args);
        assert!(
            r.status.success(),
            "{args:?}: {}\n{}",
            String::from_utf8_lossy(&r.stderr),
            String::from_utf8_lossy(&r.stdout)
        );
        serde_json::from_slice(&r.stdout).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn uuid(i: u64) -> String {
    format!("00000000-0000-4000-8000-{i:012x}")
}
fn frame(x: f64, y: f64, z: f64) -> Value {
    json!({"origin":{"x":x,"y":y,"z":z},"x_axis":{"x":1.,"y":0.,"z":0.},
        "y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}})
}
fn occurrence(id: &str, i: u64, class: &str, kind: &str, parent: Option<u64>) -> Value {
    let material = match class {
        "footing" | "stair_flight" | "slab" => Some("concrete"),
        "roof" | "railing" => Some("metal"),
        "curtain_wall" => Some("glass"),
        _ => None,
    };
    let mut o = json!({"body_id":id,"uuid":uuid(i),"name":id,"storey_id":"level",
        "containment_uuid":uuid(parent.unwrap_or(1000+i)),"class":class,"predefined_type":kind,
        "material":material.map(|name|json!({"material_id":name,"relation_uuid":uuid(2000+i)})),
        "quantity":{"set_uuid":uuid(3000+i),"relation_uuid":uuid(4000+i),"volume":true,"surface_area":true}});
    if kind == "USERDEFINED" {
        o["object_type"] = json!("Authored glazed enclosure");
    }
    o
}
fn stair(n: usize) -> Value {
    let angle = std::f64::consts::FRAC_PI_6;
    let (s, c) = angle.sin_cos();
    let y0 = 0.23 + n as f64 * 15.;
    let xy = |[x, y]: [f64; 2]| [0.15 + c * x - s * y, y0 + s * x + c * y];
    let mut flights = vec![];
    let mut landings = vec![];
    let mut occurrences = vec![];
    let base = 100 + n as u64 * 20;
    for i in 0..n {
        let id = format!("stair-{n}-flight-{i}");
        let [x, y] = xy([2.7 * i as f64, 0.]);
        flights.push(json!({"body_id":id,"start":[x,y,0.125+0.865*i as f64],
            "heading":[c,s],"width":([1.1,1.35,1.25][i]),"steps":5,"rise":0.173,"tread":0.27,"waist_thickness":0.19}));
        occurrences.push(occurrence(
            &id,
            base + 1 + i as u64,
            "stair_flight",
            "STRAIGHT",
            Some(6000 + base),
        ));
        if i + 1 < n {
            let id = format!("stair-{n}-landing-{i}");
            let a = 2.7 * i as f64 + 1.35;
            let b = 2.7 * (i + 1) as f64;
            landings.push(
                json!({"body_id":id,"outline":([[a,0.],[b,0.],[b,1.55],[a,1.55]].map(xy)),
                "elevation":0.125+0.865*(i+1) as f64,"thickness":0.23}),
            );
            occurrences.push(occurrence(
                &id,
                base + 5 + i as u64,
                "slab",
                "LANDING",
                Some(6000 + base),
            ));
        }
    }
    let mut assembly = json!({"uuid":uuid(base),"name":format!("Independent stair {n}"),
        "class":"stair","predefined_type":(["STRAIGHT_RUN_STAIR","TWO_STRAIGHT_RUN_STAIR","USERDEFINED"][n-1]),
        "storey_id":"level","world_frame":frame(0.15,y0,0.125),
        "containment_uuid":uuid(5000+base),"aggregation_uuid":uuid(6000+base),
        "member_uuids":occurrences.iter().map(|o|o["uuid"].clone()).collect::<Vec<_>>()});
    if n == 3 {
        assembly["object_type"] = json!("Three runs with unequal widths");
    }
    json!({"kind":"stair","assembly":assembly,"occurrences":occurrences,
        "spec":{"flights":flights,"landings":landings}})
}
fn fixture() -> Value {
    let mut components = (1..=3).map(stair).collect::<Vec<_>>();
    let strip = [[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 2.], [0., 2.]];
    for (i, id, kind, spec) in [
        (
            11,
            "taper",
            "PAD_FOOTING",
            json!({"kind":"tapered","origin":[0.15,0.23,-2.03],
            "rotation_degrees":30.,"lower":[2.4,1.8],"upper":[1.5,1.1],"height":0.6}),
        ),
        (
            12,
            "stepped",
            "PAD_FOOTING",
            json!({"kind":"stepped","origin":[5.15,0.23,-2.03],
            "rotation_degrees":30.,"lower":[2.4,1.8],"upper":[1.5,1.1],"lower_height":0.3,"upper_height":0.6}),
        ),
        (
            13,
            "l-strip",
            "STRIP_FOOTING",
            json!({"kind":"strip","origin":[10.15,0.23,-2.03],
            "rotation_degrees":30.,"footprint":strip,"height":0.3}),
        ),
        (
            14,
            "pile-cap",
            "PILE_CAP",
            json!({"kind":"tapered","origin":[15.15,0.23,-2.03],
            "rotation_degrees":30.,"lower":[2.4,1.8],"upper":[2.4,1.8],"height":0.6}),
        ),
    ] {
        components.push(json!({"kind":"foundation","occurrence":occurrence(id,i,"footing",kind,None),"spec":spec}));
    }
    for (i, id, slope, y) in [
        (15, "roof-west", 0.35, 0.23),
        (16, "roof-east", -0.35, 4.23),
    ] {
        components.push(
            json!({"kind":"roof","occurrence":occurrence(id,i,"roof","SHED_ROOF",None),
            "spec":{"origin":[20.15,y,3.001],"rotation_degrees":30.,"footprint":strip,
                "rise_per_x":slope,"rise_per_y":0.07,"thickness":0.2}}),
        );
    }
    for (i, id, kind, class, predefined, path, thickness, height) in [
        (
            17,
            "rail-level",
            "rail",
            "railing",
            "GUARDRAIL",
            json!({"kind":"polyline","points":[[30.15,0.23],[33.15,0.23],[33.15,2.23]]}),
            0.065,
            1.1,
        ),
        (
            18,
            "rail-slope",
            "rail",
            "railing",
            "BALUSTRADE",
            json!({"kind":"polyline","points":[[35.15,0.23,0.125],[38.15,0.23,1.32],[38.15,2.23,1.32]]}),
            0.065,
            1.1,
        ),
        (
            19,
            "curtain-line",
            "curtain",
            "curtain_wall",
            "NOTDEFINED",
            json!({"kind":"polyline","points":[[40.15,0.23],[43.15,0.23]]}),
            0.2,
            3.,
        ),
        (
            20,
            "curtain-corner",
            "curtain",
            "curtain_wall",
            "NOTDEFINED",
            json!({"kind":"polyline","points":[[45.15,0.23],[48.15,0.23],[48.15,2.23]]}),
            0.2,
            3.,
        ),
        (
            21,
            "curtain-arc",
            "curtain",
            "curtain_wall",
            "USERDEFINED",
            json!({"kind":"arc","center":[55.15,0.23,0.125],"radius":4.,"start_angle":0.2,"sweep_angle":1.2}),
            0.2,
            3.,
        ),
    ] {
        components.push(
            json!({"kind":kind,"occurrence":occurrence(id,i,class,predefined,None),
            "spec":{"id":id,"path":path,"thickness":thickness,"height":height}}),
        );
    }
    json!({"schema":"tomo.architectural-components/1",
        "project":{"id":"project","uuid":uuid(1),"name":"Generic architectural components"},
        "spatial":[
            {"id":"site","uuid":uuid(2),"name":"Site","parent_id":"project","aggregation_uuid":uuid(3),"kind":"site","world_frame":frame(0.,0.,0.)},
            {"id":"building","uuid":uuid(4),"name":"Building","parent_id":"site","aggregation_uuid":uuid(5),"kind":"building","world_frame":frame(0.,0.,0.)},
            {"id":"level","uuid":uuid(6),"name":"Level","parent_id":"building","aggregation_uuid":uuid(7),"kind":"storey","world_frame":frame(0.,0.,0.)}
        ],"materials":[{"id":"concrete","name":"Concrete"},{"id":"metal","name":"Steel"},{"id":"glass","name":"Glass"}],
        "components":components})
}
fn write_json(path: &Path, v: &Value) {
    fs::write(path, serde_json::to_vec_pretty(v).unwrap()).unwrap();
}
fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn actual_architectural_packet_contains_editable_native_solids_and_cold_ifc_assemblies() {
    let d = Scratch::new();
    let plan = fixture();
    write_json(&d.path("plan.json"), &plan);
    let receipt = d.run(&[
        "kernel",
        "architectural-components",
        "plan.json",
        "--out",
        "packet",
    ]);
    assert_eq!(receipt["native_revision"], 1);
    assert_eq!(receipt["native_body_count"], 20);
    assert_eq!(receipt["ifc_product_count"], 20);
    assert_eq!(receipt["ifc_assembly_count"], 3);
    assert_eq!(receipt["ifc_mapping_complete"], true);
    assert_eq!(receipt["ifc_omissions"], json!([]));
    assert_eq!(receipt, read_json(&d.path("packet/index.json")));
    let before = fs::read(d.path("packet/native.json")).unwrap();
    let mut native =
        KernelSessionV2::import_checkpoint_json("cold", std::str::from_utf8(&before).unwrap())
            .unwrap();
    assert_eq!(native.export_checkpoint_json().unwrap().as_bytes(), before);
    for (id, entity) in native.entities() {
        let b = entity.body().unwrap();
        let v = measure(b).unwrap().volume;
        assert!(v > 0., "{}", id.0);
        if id.0 == "curtain-arc" {
            assert!(b.faces.iter().any(|f| matches!(
                f.surface,
                Surface3D::ExtrudedSurface {
                    profile: Curve3D::Arc { .. },
                    ..
                }
            )));
            assert!((v - 2.88).abs() < 1e-8);
        }
    }
    native.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(native.entities().count(), 0);
    native.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(native.entities().count(), 20);
    let spf = fs::read_to_string(d.path("packet/model.ifc")).unwrap();
    assert_eq!(spf.matches("IFCSTAIR(").count(), 3);
    assert_eq!(spf.matches("IFCSTAIRFLIGHT(").count(), 6);
    assert_eq!(spf.matches("IFCFOOTING(").count(), 4);
    assert_eq!(spf.matches("IFCCURTAINWALL(").count(), 3);
    assert!(spf.contains("IFCTRIMMEDCURVE("));
    assert!(!spf.contains("IFCTRIANGULATEDFACESET("));
    let lint = d.run(&["lint-ifc", "packet/model.ifc", "--json"]);
    assert_eq!(lint["status"], "verified");
    write_json(&d.path("lint.json"), &lint);
    let export = d.run(&[
        "ifc",
        "export-model",
        "packet/native.json",
        "--mapping",
        "packet/mapping.json",
        "--out",
        "replayed.ifc",
    ]);
    assert_eq!(export["occurrences"].as_array().unwrap().len(), 20);
    assert_eq!(fs::read_to_string(d.path("replayed.ifc")).unwrap(), spf);
    let cold = d.run(&["ifc", "import", "packet/model.ifc", "--out", "bound.json"]);
    assert_eq!(cold["body_count"], 20);
    let returned = d.run(&["ifc", "re-export", "bound.json", "--out", "returned.ifc"]);
    assert_eq!(returned["cold_reimport_verified"], true);
    d.run(&["ifc", "import", "returned.ifc", "--out", "returned.json"]);
    let rebound = read_json(&d.path("returned.json"));
    assert_eq!(rebound["model"]["assemblies"].as_array().unwrap().len(), 3);
    assert_eq!(rebound["body_count"], 20);
    assert_eq!(
        d.run(&["lint-ifc", "returned.ifc", "--json"])["status"],
        "verified"
    );
    assert!(!d
        .cmd(&[
            "kernel",
            "architectural-components",
            "plan.json",
            "--out",
            "packet"
        ])
        .status
        .success());
    assert_eq!(fs::read(d.path("packet/native.json")).unwrap(), before);

    if let Some(out) = std::env::var_os("TOMO_D2_ARCHITECTURE_PROOF") {
        let out = PathBuf::from(out);
        fs::create_dir_all(out.join("packet")).unwrap();
        for file in [
            "plan.json",
            "packet/index.json",
            "packet/native.json",
            "packet/mapping.json",
            "packet/model.ifc",
            "lint.json",
            "replayed.ifc",
            "returned.ifc",
            "returned.json",
        ] {
            fs::copy(d.path(file), out.join(file)).unwrap();
        }
    }
}

#[test]
fn standalone_arc_curtain_replays_authored_analytic_sweep_mapping() {
    let d = Scratch::new();
    let mut plan = fixture();
    let arc = plan["components"].as_array_mut().unwrap().pop().unwrap();
    assert_eq!(arc["occurrence"]["body_id"], "curtain-arc");
    plan["components"] = json!([arc]);
    write_json(&d.path("arc.json"), &plan);
    let receipt = d.run(&[
        "kernel",
        "architectural-components",
        "arc.json",
        "--out",
        "arc",
    ]);
    assert_eq!(receipt["native_body_count"], 1);
    let mapping = read_json(&d.path("arc/mapping.json"));
    assert_eq!(
        mapping["mapping"]["materials"],
        json!([{"id":"glass","name":"Glass"}])
    );

    assert_eq!(
        d.run(&["lint-ifc", "arc/model.ifc", "--json"])["status"],
        "verified"
    );
    let re = d.run(&[
        "ifc",
        "export-model",
        "arc/native.json",
        "--mapping",
        "arc/mapping.json",
        "--out",
        "arc.ifc",
    ]);
    assert_eq!(re["occurrences"][0]["geometry_kind"], "extruded_profile");
}
