//! Authored native solids through the actual IFC model CLI, source bundle,
//! detached exact checkpoint, and geometry-and-semantics-certified re-export.
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::Command};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{primitives::create_box, session::KernelSessionV2, BodyId, RigidPlacement};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-ifc-assembly-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Value {
        let o = Command::new(env!("CARGO_BIN_EXE_tomo3d")).current_dir(&self.0).args(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn path(&self, p: &str) -> PathBuf { self.0.join(p) }
}
impl Drop for Scratch {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
fn guid(n: u64) -> String { format!("00000000-0000-4000-8000-{n:012x}") }
fn frame(x: f64, z: f64) -> Value {
    json!({"origin":{"x":x,"y":0.,"z":z},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}})
}
fn read_json(p: &Path) -> Value { serde_json::from_slice(&fs::read(p).unwrap()).unwrap() }
#[test]
fn cli_ifc_assemblies_and_standalone_parents_retain_typed_native_solids() {
    let d = Scratch::new();
    // Generic authored test solids: geometric validity, not a building-code
    // stair design. Each child remains its own editable native root.
    let specs = [
        ("flight-a", "stair_flight", "STRAIGHT", 101, 4., 0.),
        ("landing", "slab", "LANDING", 101, 8., 0.),
        ("flight-b", "stair_flight", "STRAIGHT", 101, 12., 0.),
        ("mullion", "member", "MULLION", 102, 16., 0.),
        ("panel", "plate", "CURTAIN_PANEL", 102, 20., 0.),
        ("rail-post", "member", "POST", 103, 24., 0.),
        ("rail-panel", "building_element_part", "NOTDEFINED",103, 28., 0.),
        ("solid-curtain", "curtain_wall", "USERDEFINED", 0, 32., 0.),
        ("solid-railing", "railing", "GUARDRAIL", 0, 36., 0.),
        ("roof", "roof", "FLAT_ROOF", 0, 40., 4.),
        ("footing", "footing", "PAD_FOOTING", 0, 44., -1.),
    ];
    let mut bodies = Vec::new();
    let mut rows = Vec::new();
    for (i, (id, class, kind, parent, x, z)) in specs.iter().enumerate() {
        let n = i as u64 + 1000;
        let pose = RigidPlacement::try_from(Plane{origin:Vec3::new(*x,0.,*z),..Plane::xy()}).unwrap();
        bodies.push(create_box(BodyId((*id).into()),pose,2.,1.,0.5).unwrap());
        rows.push(json!({"body_id":id,"uuid":guid(n),"name":id,"storey_id":"level",
            "containment_uuid":guid(if *parent == 0 {n+1000} else {*parent+200}),
            "class":class,"predefined_type":kind,"object_type":if *id=="solid-curtain"{Some("Custom glazed enclosure")}else{None},"material":null,
            "quantity":{"set_uuid":guid(n+2000),"relation_uuid":guid(n+3000),"volume":true,"surface_area":true}}));
    }
    let assemblies = [
        (101,"stair","STRAIGHT_RUN_STAIR",4.,vec![0,1,2]),
        (102,"curtain_wall","NOTDEFINED",16.,vec![3,4]),
        (103,"railing","GUARDRAIL",24.,vec![5,6]),
    ].into_iter().map(|(n,class,kind,x,member_indices)| json!({
        "uuid":guid(n),"name":format!("Assembled {class}"),"storey_id":"level",
        "world_frame":frame(x,0.),"containment_uuid":guid(n+100),
        "aggregation_uuid":guid(n+200),"class":class,"predefined_type":kind,
        "member_uuids":member_indices.into_iter().map(|i|guid(i+1000)).collect::<Vec<_>>()
    })).collect::<Vec<_>>();
    let mut session = KernelSessionV2::new("ifc-assembly-roundtrip").unwrap();
    session.import_bodies_atomic_at(0,bodies).unwrap();
    fs::write(d.path("native.json"),session.export_checkpoint_json().unwrap()).unwrap();
    let manifest = json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":session.revision(),
      "mapping":{"project":{"id":"project","uuid":guid(1),"name":"Generic structural assembly"},
        "spatial":[
            {"id":"site","uuid":guid(2),"name":"Site","parent_id":"project","aggregation_uuid":guid(3),"kind":"site","world_frame":frame(0.,0.)},
            {"id":"building","uuid":guid(4),"name":"Building","parent_id":"site","aggregation_uuid":guid(5),"kind":"building","world_frame":frame(0.,0.)},
            {"id":"level","uuid":guid(6),"name":"Level","parent_id":"building","aggregation_uuid":guid(7),"kind":"storey","world_frame":frame(0.,0.)}
        ],"materials":[],"occurrences":rows,"assemblies":assemblies},"profiles":specs.iter().map(|(id,..)|json!({"body_id":id,"profile":"strict_default"})).collect::<Vec<_>>(),"openings":[]});
    fs::write(d.path("mapping.json"),serde_json::to_vec(&manifest).unwrap()).unwrap();
    let export = d.run(&["ifc","export-model","native.json","--mapping","mapping.json","--out","model.ifc"]);
    assert_eq!(export["occurrences"].as_array().unwrap().len(),specs.len());
    let import = d.run(&["ifc","import","model.ifc","--out","bundle.json"]);
    assert_eq!(import["body_count"],specs.len());
    let bundle = read_json(&d.path("bundle.json"));
    let model = &bundle["model"];
    assert_eq!(model["assemblies"].as_array().unwrap().len(),3);
    let products = model["occurrences"].as_array().unwrap().iter().map(|o|(o["uuid"].as_str().unwrap(),o)).collect::<BTreeMap<_,_>>();
    for (i, (_,class,kind,parent,..)) in specs.iter().enumerate() {
        let p = products[guid(i as u64+1000).as_str()];
        assert_eq!(p["class"],*class);
        assert_eq!(p["predefined_type"].as_str().unwrap_or("NOTDEFINED"),*kind);
        if i == 7 { assert_eq!(p["object_type"],"Custom glazed enclosure"); }
        if *parent != 0 { assert_eq!(p["containment_uuid"],guid(*parent+200)); }
    }
    assert_eq!(bundle["quantities"].as_array().unwrap().len(),specs.len());
    assert!(bundle["quantities"].as_array().unwrap().iter().all(|q| q["native_volume_m3"]==1.0 && q["native_surface_area_m2"]==7.0));
    d.run(&["ifc","checkpoint","bundle.json","--out","cold.json"]);
    let cold = KernelSessionV2::import_checkpoint_json("ifc-cold",&fs::read_to_string(d.path("cold.json")).unwrap()).unwrap();
    assert_eq!(cold.entities().count(),specs.len());
    for (_,entity) in cold.entities() {
        let body = entity.body().unwrap();
        tomo_nurbs::brep::v2::validate::validate(body,1e-9).unwrap();
        assert_eq!(tomo_nurbs::brep::v2::measure::measure(body).unwrap().volume,1.);
    }
    let reexport = d.run(&["ifc","re-export","bundle.json","--out","returned.ifc"]);
    assert_eq!(reexport["cold_reimport_verified"],true);
    d.run(&["ifc","import","returned.ifc","--out","returned.json"]);
    let returned = read_json(&d.path("returned.json"));
    assert_eq!(returned["model"]["assemblies"].as_array().unwrap().len(),3);
    assert_eq!(returned["body_count"],specs.len());
    // The native re-export itself checked complete semantic and geometric
    // signatures, including assembly membership keyed by GUID, not row ID.
}
