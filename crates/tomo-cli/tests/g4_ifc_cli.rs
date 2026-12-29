//! Native IFC4 export consumes explicit semantics and the exact checkpoint.
//! External IFC schema/geometry readback is a separate gate; no mesh fallback.
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    primitives::{create_box, create_cylinder, create_sphere},
    session::KernelSessionV2,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-ifc-cli-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn export(&self, id: &str, out: &str) -> Output {
        self.run(&[
            "kernel",
            "ifc-export",
            "source.json",
            "--body-id",
            id,
            "--mapping",
            "mapping.json",
            "--out",
            out,
        ])
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn mapping(&self, p: &Value) {
        self.write("mapping.json", &p.to_string());
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
    fn source(&self) -> String {
        let rotated = RigidPlacement::try_from(Plane {
            origin: Vec3::new(10., 20., 4.25),
            x_axis: Vec3::unit_y(),
            y_axis: -Vec3::unit_x(),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let p = RigidPlacement::try_from(Plane {
            origin: Vec3::new(3., 4., 4.25),
            ..Plane::xy()
        })
        .unwrap();
        let ring = [[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]];
        let concave = create_extrude_profile(
            BodyId("concave".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: (0..ring.len())
                    .map(|i| ProfileSegment::Line {
                        start: ring[i],
                        end: ring[(i + 1) % ring.len()],
                    })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 2.),
            1e-9,
        )
        .unwrap();
        let mut s = KernelSessionV2::new("ifc-source").unwrap();
        s.import_bodies_atomic_at(
            0,
            vec![
                create_box(BodyId("stock".into()), rotated, 4., 2., 0.25).unwrap(),
                create_cylinder(BodyId("cylinder".into()), p, 1., 2.).unwrap(),
                create_sphere(BodyId("sphere".into()), p, 1.).unwrap(),
                concave,
            ],
        )
        .unwrap();
        let archive = s.export_checkpoint_json().unwrap();
        self.write("source.json", &archive);
        archive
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
fn mapping(id: &str, class: &str, quantities: bool) -> Value {
    json!({"schema":"tomo.ifc-exact-mapping/1","expected_revision":1,"body_id":id,"mapping":{
      "project":{"id":"project","uuid":uuid(1),"name":"Authorized model"},
      "spatial":[
       {"id":"site","uuid":uuid(2),"name":"Site","parent_id":"project","aggregation_uuid":uuid(3),"kind":"site","world_frame":frame(0.)},
       {"id":"building","uuid":uuid(4),"name":"Building","parent_id":"site","aggregation_uuid":uuid(5),"kind":"building","world_frame":frame(0.)},
       {"id":"level1","uuid":uuid(6),"name":"Level 1","parent_id":"building","aggregation_uuid":uuid(7),"kind":"storey","world_frame":frame(4.)}
      ],
      "materials":[{"id":"material","name":"Concrete"}],
      "occurrences":[{
          "body_id":id,"uuid":uuid(8),"name":"Explicit product","storey_id":"level1","containment_uuid":uuid(9),
          "class":class,"material":{"material_id":"material","relation_uuid":uuid(10)},
          "quantity":if quantities{json!({"set_uuid":uuid(11),"relation_uuid":uuid(12),"volume":true,"surface_area":true})}else{Value::Null}
      }]
    }})
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn refuses(o: Output) {
    assert!(!o.status.success(), "unexpected successful IFC export");
    assert!(o.stdout.is_empty());
    let j: Value = serde_json::from_slice(&o.stderr).unwrap();
    assert_eq!(j["ok"], false);
}
#[test]
fn actual_native_ifc4_selected_body_and_explicit_role_no_clobber() {
    let d = Scratch::new();
    let source = d.source();
    for (class, entity) in [
        ("wall", "IFCWALL("),
        ("slab", "IFCSLAB("),
        ("roof", "IFCROOF("),
        ("building_element_proxy", "IFCBUILDINGELEMENTPROXY("),
    ] {
        let m = mapping("stock", class, true);
        d.mapping(&m);
        let original = d.read("mapping.json");
        let out = format!("{class}.ifc");
        let receipt = ok(d.export("stock", &out));
        let native = d.read(&out);
        assert_eq!(receipt["schema"], "tomo.ifc-exact-export/1");
        assert_eq!(receipt["source_body_id"], "stock");
        assert_eq!(receipt["source_revision"], 1);
        assert_eq!(receipt["ifc_class"], class);
        assert_eq!(receipt["metadata_source"], "caller_authored");
        assert_eq!(receipt["storey_id"], "level1");
        assert_eq!(receipt["material_id"], "material");
        assert_eq!(receipt["geometry_kind"], "faceted_brep");
        assert_eq!(receipt["volume_m3"], 2.);
        assert_eq!(receipt["surface_area_m2"], 19.);
        let n = &receipt["native_occurrence"];
        assert_eq!(n["class"], class);
        assert_eq!(
            n["world_frame"]["origin"],
            json!({"x":10.,"y":20.,"z":4.25})
        );
        assert_eq!(
            n["relative_frame"]["origin"],
            json!({"x":10.,"y":20.,"z":0.25})
        );
        assert_eq!(n["relative_frame"]["x_axis"], json!({"x":0.,"y":1.,"z":0.}));
        assert_eq!(n["quantity_method"], "certified_local_analytic_brep");

        assert_eq!(receipt["global_id"].as_str().unwrap().len(), 22);
        assert!(!receipt["complete_scene_export"].as_bool().unwrap());
        assert_eq!(receipt["bytes"], native.len());
        assert!(native.starts_with("ISO-10303-21;"));
        assert!(native.contains("FILE_SCHEMA(('IFC4'))"));
        assert!(native.contains(entity));
        assert!(native.contains("IFCFACETEDBREP("));
        assert!(native.contains("IFCPOLYLOOP("));
        assert!(!native.contains("IFCTRIANGULATEDFACESET("));
        assert!(!native.contains("ADVANCED_FACE("));
        assert!(native.contains("IFCRELAGGREGATES("));
        assert!(native.contains("IFCRELCONTAINEDINSPATIALSTRUCTURE("));
        assert!(native.contains("IFCRELASSOCIATESMATERIAL("));
        assert!(native.contains("IFCELEMENTQUANTITY("));
        assert_eq!(d.read("source.json"), source);
        assert_eq!(d.read("mapping.json"), original);
        refuses(d.export("stock", &out));
        assert_eq!(d.read(&out), native);
        let again = format!("{class}-again.ifc");
        ok(d.export("stock", &again));
        assert_eq!(d.read(&again), native);
    }
}
#[test]
fn actual_native_ifc4_analytic_cylinder_and_unsupported_source_are_distinct() {
    let d = Scratch::new();
    let source = d.source();
    d.mapping(&mapping("cylinder", "building_element_proxy", false));
    let r = ok(d.export("cylinder", "cylinder.ifc"));
    assert_eq!(r["source_body_id"], "cylinder");
    assert_eq!(r["geometry_kind"], "extruded_circle");
    assert!(r["volume_m3"].is_null());
    let t = d.read("cylinder.ifc");
    assert!(t.contains("IFCEXTRUDEDAREASOLID("));
    assert!(t.contains("IFCCIRCLEPROFILEDEF("));
    assert!(!t.contains("IFCFACETEDBREP("));
    d.mapping(&mapping("sphere", "building_element_proxy", false));
    refuses(d.export("sphere", "never.ifc"));
    d.mapping(&mapping("concave", "building_element_proxy", false));
    refuses(d.export("concave", "never.ifc"));
    let mut bare = mapping("stock", "building_element_proxy", false);
    bare["mapping"]["materials"] = json!([]);
    bare["mapping"]["occurrences"][0]["material"] = Value::Null;
    d.mapping(&bare);
    let bare = ok(d.export("stock", "unassigned.ifc"));
    assert!(
        bare["material_id"].is_null()
            && bare["volume_m3"].is_null()
            && bare["surface_area_m2"].is_null()
    );
    let t = d.read("unassigned.ifc");
    assert!(!t.contains("IFCRELASSOCIATESMATERIAL(") && !t.contains("IFCELEMENTQUANTITY("));

    assert!(!d.0.join("never.ifc").exists());
    assert_eq!(d.read("source.json"), source);
}
#[test]
fn ifc_cli_rejects_unbound_malformed_metadata_and_output_destinations() {
    let d = Scratch::new();
    let source = d.source();
    let good = mapping("stock", "slab", true);
    let mut invalid = Vec::new();
    let mut p = good.clone();
    p["expected_revision"] = json!(0);
    invalid.push(p);
    let mut p = good.clone();
    p["body_id"] = json!("cylinder");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]["body_id"] = json!("cylinder");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]["class"] = json!("guessed_wall");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]
        .as_object_mut()
        .unwrap()
        .remove("class");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]
        .as_object_mut()
        .unwrap()
        .remove("material");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]["uuid"] = json!(uuid(1));
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]["quantity"]["relation_uuid"] = json!(uuid(10));
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]["material"]["material_id"] = json!("missing");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["project"] = json!(["project", uuid(1), "Model"]);
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["spatial"][2]["world_frame"]["origin"] = json!([0, 0, 4]);
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["spatial"][2]["world_frame"]["origin"]["ignored"] = json!(0);
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["spatial"][2]["world_frame"]["unused"] = json!(0);
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["spatial"][2]["world_frame"]["origin"]["x"] = json!(9007199254740993_u64);
    invalid.push(p);

    let mut p = good.clone();
    p["mapping"]["occurrences"] = json!([]);
    invalid.push(p);
    let mut p = good.clone();
    let row = p["mapping"]["occurrences"][0].clone();
    p["mapping"]["occurrences"]
        .as_array_mut()
        .unwrap()
        .push(row);
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["product_name"] = json!("unknown");
    invalid.push(p);
    let mut p = good.clone();
    p["mapping"]["occurrences"][0]["factor"] = json!(1);
    invalid.push(p);
    for p in invalid {
        d.mapping(&p);
        let before = d.read("mapping.json");
        refuses(d.export("stock", "never.ifc"));
        assert!(!d.0.join("never.ifc").exists());
        assert_eq!(d.read("mapping.json"), before);
    }
    let duplicate = good
        .to_string()
        .replacen("\"uuid\":", "\"uuid\":\"duplicate\",\"uuid\":", 1);
    assert_ne!(duplicate, good.to_string());
    d.write("mapping.json", &duplicate);
    refuses(d.export("stock", "never.ifc"));
    d.write("mapping.json", "{");
    refuses(d.export("stock", "never.ifc"));
    d.write("mapping.json", &" ".repeat(64 * 1024 + 1));
    refuses(d.export("stock", "never.ifc"));
    d.mapping(&good);
    refuses(d.export("missing", "never.ifc"));
    refuses(d.export("stock", "wrong.step"));
    refuses(d.export("stock", "absent/never.ifc"));
    d.write("occupied.ifc", "unchanged");
    refuses(d.export("stock", "occupied.ifc"));
    assert_eq!(d.read("occupied.ifc"), "unchanged");
    d.write("source.ifc", &source);
    refuses(d.run(&[
        "kernel",
        "ifc-export",
        "source.ifc",
        "--body-id",
        "stock",
        "--mapping",
        "mapping.json",
        "--out",
        "source.ifc",
    ]));
    assert_eq!(d.read("source.ifc"), source);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.0.join("no-target"), d.0.join("dangling.ifc")).unwrap();
        refuses(d.export("stock", "dangling.ifc"));
        assert!(fs::symlink_metadata(d.0.join("dangling.ifc"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!d.0.join("no-target").exists());
    }
    let oversized = fs::File::create(d.0.join("oversized.json")).unwrap();
    oversized.set_len(192 * 1024 * 1024 + 1).unwrap();
    refuses(d.run(&[
        "kernel",
        "ifc-export",
        "oversized.json",
        "--body-id",
        "stock",
        "--mapping",
        "mapping.json",
        "--out",
        "never.ifc",
    ]));
    assert!(!d.0.join("never.ifc").exists());
    assert_eq!(d.read("source.json"), source);
    assert!(!fs::read_dir(&d.0).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".tomo-exact-")));
}

#[test]
fn native_definition_occurrence_is_not_a_loose_ifc_product() {
    use tomo_nurbs::{
        brep::v2::session_document::DocumentGeometryV2, io_3dm_v2::import_native_3dm_document_at,
    };
    const SOURCE: &[u8] = include_bytes!("fixtures/g3_native_occurrence/author-m-v7.3dm");
    let d = Scratch::new();
    let mut s = KernelSessionV2::new("ifc-occurrence-source").unwrap();
    import_native_3dm_document_at(SOURCE, &mut s, 0).unwrap();
    let graph = s.document_graph().unwrap();
    assert_eq!(graph.instances.len(), 3);
    let DocumentGeometryV2::DefinitionEntity { entity } = &graph.objects[0].geometry else {
        panic!("expected native definition member")
    };
    let id = entity.id().0;
    let source = s.export_checkpoint_json().unwrap();
    d.write("source.json", &source);
    d.mapping(&mapping(&id, "building_element_proxy", false));
    let out = d.export(&id, "never.ifc");
    assert!(!out.status.success() && out.stdout.is_empty());
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert!(error["error"]
        .as_str()
        .unwrap()
        .contains("definitions, instances or source omissions"));
    assert!(!d.0.join("never.ifc").exists());
    assert_eq!(d.read("source.json"), source);
}
