//! Opt-in exact cardinal polyhedral IFC4 profile. Default remains strict;
//! explicit caller-authored display layer is not physical material or class.
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::ops::BooleanOpV2,
    command::{EntityIdV2, KernelCommandV2},
    primitives::create_box,
    session::KernelSessionV2,
    BodyId, RigidPlacement,
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p =
            std::env::temp_dir().join(format!("tomo-ifc-cardinal-cli-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, a: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(a)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn mapping(&self, p: &Value) {
        self.write("mapping.json", &p.to_string());
    }
    fn export(&self, id: &str, file: &str, cardinal: bool) -> Output {
        let mut a = vec![
            "kernel",
            "ifc-export",
            "source.json",
            "--body-id",
            id,
            "--mapping",
            "mapping.json",
            "--out",
            file,
        ];
        if cardinal {
            a.push("--cardinal-facets");
        }
        self.run(&a)
    }
    fn source(&self) -> String {
        let p = |x, y, z| {
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x, y, z),
                ..Plane::xy()
            })
            .unwrap()
        };
        let wall = create_box(BodyId("wall".into()), p(0., 5., 4.25), 8., 0.25, 3.75).unwrap();
        let cutter = create_box(BodyId("cutter".into()), p(1., 4.75, 4.25), 1.5, 1., 2.).unwrap();
        let stock = create_box(BodyId("stock".into()), p(0., 0., 4.), 8., 6., 0.25).unwrap();
        let mut s = KernelSessionV2::new("cardinal-doorway-source").unwrap();
        s.import_bodies_atomic_at(0, vec![wall, cutter, stock])
            .unwrap();
        s.execute(KernelCommandV2::Boolean {
            left: BodyId("wall".into()),
            right: BodyId("cutter".into()),
            operation: BooleanOpV2::Difference,
        })
        .unwrap();
        let b = s.body(&EntityIdV2("wall".into())).unwrap();
        assert_eq!(
            (b.vertices.len(), b.edges.len(), b.faces.len()),
            (24, 40, 18)
        );
        let source = s.export_checkpoint_json().unwrap();
        self.write("source.json", &source);
        source
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn uid(i: u64) -> String {
    format!("00000000-0000-4000-8000-{i:012x}")
}
fn frame(z: f64) -> Value {
    json!({"origin":{"x":0.,"y":0.,"z":z},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}})
}
fn mapping(id: &str, class: &str) -> Value {
    let n = if id == "wall" { 8 } else { 20 };
    json!({"schema":"tomo.ifc-exact-mapping/1","expected_revision":2,"body_id":id,"mapping":{
     "project":{"id":"project","uuid":uid(1),"name":"Explicit project"},
     "spatial":[
      {"id":"site","uuid":uid(2),"name":"Site","parent_id":"project","aggregation_uuid":uid(3),"kind":"site","world_frame":frame(0.)},
      {"id":"building","uuid":uid(4),"name":"Building","parent_id":"site","aggregation_uuid":uid(5),"kind":"building","world_frame":frame(0.)},
      {"id":"level1","uuid":uid(6),"name":"Level 1","parent_id":"building","aggregation_uuid":uid(7),"kind":"storey","world_frame":frame(4.)}
     ],
     "materials":[{"id":"concrete","name":"Concrete"}],
     "occurrences":[{"body_id":id,"uuid":uid(n),"name":"Explicit element","storey_id":"level1","containment_uuid":uid(n+1),
      "class":class,"material":{"material_id":"concrete","relation_uuid":uid(n+2)},
      "quantity":{"set_uuid":uid(n+3),"relation_uuid":uid(n+4),"volume":true,"surface_area":true}}]
    }})
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn fails(o: Output) -> Value {
    assert!(!o.status.success());
    assert!(o.stdout.is_empty());
    serde_json::from_slice(&o.stderr).unwrap()
}
#[test]
fn actual_2m_doorway_ifc_explicit_profile_and_layer_no_clobber() {
    let d = Scratch::new();
    let source = d.source();
    let mut m = mapping("wall", "wall");
    m["mapping"]["occurrences"][0]["layer"] =
        json!({"id":"wall-layer","name":"Architecture-Walls","identifier":"A-WALL"});
    d.mapping(&m);
    let metadata = d.read("mapping.json");
    let refusal = fails(d.export("wall", "default.ifc", false));
    assert!(
        refusal["error"].as_str().unwrap().contains("unsupported"),
        "{refusal}"
    );
    assert!(!d.0.join("default.ifc").exists());
    let r = ok(d.export("wall", "wall.ifc", true));
    assert_eq!(r["geometry_profile"], "cardinal_facets");
    assert_eq!(r["source_body_id"], "wall");
    assert_eq!(r["ifc_class"], "wall");
    assert_eq!(r["geometry_kind"], "faceted_brep");
    assert_eq!(r["volume_m3"], 6.75);
    assert_eq!(r["surface_area_m2"], 60.875);
    assert_eq!(r["layer_id"], "wall-layer");
    assert_eq!(r["layer_name"], "Architecture-Walls");
    assert_eq!(r["layer_identifier"], "A-WALL");
    let t = d.read("wall.ifc");
    assert!(
        t.contains("IFCWALL(")
            && t.contains("IFCFACETEDBREP(")
            && t.contains("IFCRELASSOCIATESMATERIAL(")
            && t.contains("IFCELEMENTQUANTITY(")
    );
    assert!(!t.contains("IFCTRIANGULATEDFACESET("));
    let shape = r["shape_representation_row"].as_u64().unwrap();
    let row = t
        .lines()
        .find(|line| line.contains("IFCPRESENTATIONLAYERASSIGNMENT("))
        .unwrap();
    assert!(
        row.contains("'Architecture-Walls'")
            && row.contains("'A-WALL'")
            && row.contains(&format!("(#{shape})")),
        "{row}"
    );
    assert!(t
        .lines()
        .any(|l| l.starts_with(&format!("#{shape}=IFCSHAPEREPRESENTATION("))));
    assert_eq!(r["native_occurrence"]["shape_representation_row"], shape);
    fails(d.export("wall", "wall.ifc", true));
    assert_eq!(d.read("wall.ifc"), t);
    let extra = [
        "kernel",
        "ifc-export",
        "source.json",
        "--body-id",
        "wall",
        "--mapping",
        "mapping.json",
        "--out",
        "duplicate.ifc",
        "--cardinal-facets",
        "--cardinal-facets",
    ];
    fails(d.run(&extra));
    assert!(!d.0.join("duplicate.ifc").exists());
    assert_eq!(d.read("source.json"), source);
    assert_eq!(d.read("mapping.json"), metadata);
}
#[test]
fn layer_absent_or_null_does_not_invent_layer_and_wrong_record_refuses() {
    let d = Scratch::new();
    let source = d.source();
    let mut m = mapping("stock", "slab");
    d.mapping(&m);
    let a = ok(d.export("stock", "absent.ifc", false));
    assert_eq!(a["geometry_profile"], "strict_default");
    assert!(a["layer_id"].is_null());
    let absent = d.read("absent.ifc");
    assert!(!absent.contains("IFCPRESENTATIONLAYERASSIGNMENT("));
    m["mapping"]["occurrences"][0]["layer"] = Value::Null;
    d.mapping(&m);
    let b = ok(d.export("stock", "null.ifc", false));
    assert!(b["layer_id"].is_null());
    assert_eq!(d.read("null.ifc"), absent);
    m["mapping"]["occurrences"][0]["layer"] = json!({"id":"floor-layer","name":"Floors"});
    d.mapping(&m);
    let c = ok(d.export("stock", "no-identifier.ifc", false));
    assert_eq!(c["layer_id"], "floor-layer");
    assert!(c["layer_identifier"].is_null());
    m["mapping"]["occurrences"][0]["layer"]["identifier"] = Value::Null;
    d.mapping(&m);
    ok(d.export("stock", "null-identifier.ifc", false));
    assert_eq!(d.read("null-identifier.ifc"), d.read("no-identifier.ifc"));
    for bad in [
        json!(["id", "name"]),
        json!({"id":"x","name":"Layer","unknown":1}),
        json!({"id":"","name":"Layer"}),
    ] {
        m["mapping"]["occurrences"][0]["layer"] = bad;
        d.mapping(&m);
        fails(d.export("stock", "never.ifc", false));
        assert!(!d.0.join("never.ifc").exists());
    }
    assert_eq!(d.read("source.json"), source);
}
