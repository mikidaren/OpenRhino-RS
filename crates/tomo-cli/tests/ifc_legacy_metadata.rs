//! The public local-file route admits ordinary IFC2X3 geometry and retains
//! exact source-bound metadata without pretending to translate its schema.
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::PathBuf, process::{Command, Output}};
use tomo_nurbs::brep::v2::{measure::measure,session::KernelSessionV2,validate::validate};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let root=std::env::temp_dir().join(format!("tomo-ifc-legacy-{}",uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn path(&self,p:&str)->PathBuf{self.0.join(p)}
    fn output(&self,args:&[&str])->Output{
        Command::new(env!("CARGO_BIN_EXE_tomo3d")).current_dir(&self.0).args(args).output().unwrap()
    }
    fn run(&self,args:&[&str])->Value{
        let o=self.output(args);
        assert!(o.status.success(),"{}",String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice(&o.stdout).unwrap()
    }
}
impl Drop for Scratch { fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}

#[test]
fn standard_legacy_ifc_openings_and_metadata_are_source_bound_after_cold_checkpoint() {
    run_fixture(include_bytes!("fixtures/generic-legacy-two-walls-openings.ifc"), 1.0, "m");
}

#[test]
fn standard_legacy_ifc_mm_uses_same_physical_native_geometry() {
    run_fixture(include_bytes!("fixtures/generic-legacy-two-walls-openings-mm.ifc"), 0.001, "mm");
}

fn run_fixture(source:&[u8], factor:f64, name:&str) {
    let d=Scratch::new();
    fs::write(d.path("source.ifc"),source).unwrap();
    let receipt=d.run(&["ifc","import","source.ifc","--out","bundle.json"]);
    assert_eq!(receipt["source_format"],"IFC2X3");
    assert_eq!(receipt["body_count"],6);
    assert_eq!(receipt["engineering_geometry_tolerance_m"],1e-9);
    let bytes=fs::read(d.path("bundle.json")).unwrap();
    let bundle:Value=serde_json::from_slice(&bytes).unwrap();
    assert_eq!(serde_json::to_vec(&bundle).unwrap(),bytes);
    assert_eq!(bundle["source_spf"].as_str().unwrap().as_bytes(),source);
    assert_eq!(bundle["engineering_geometry_tolerance_m"],1e-9);
    assert_eq!(bundle["source_length_factor_m"],factor);
    assert!((bundle["source_precision_m"].as_f64().unwrap()-1e-8).abs()<1e-15);
    let metadata=bundle["source_metadata_rows"].as_array().unwrap();
    assert_eq!(receipt["source_metadata_row_count"],metadata.len());
    let mut kinds=BTreeMap::<String,usize>::new();
    for row in metadata {
        assert!(row["row"].as_u64().unwrap()>0);
        assert!(row["values"].is_array());
        *kinds.entry(row["keyword"].as_str().unwrap().to_ascii_uppercase()).or_default()+=1;
    }
    assert_eq!(kinds.get("IFCDOORSTYLE"),Some(&1));
    assert_eq!(kinds.get("IFCWINDOWSTYLE"),Some(&1));
    assert_eq!(kinds.get("IFCPROPERTYSET"),Some(&12));
    assert_eq!(kinds.get("IFCELEMENTQUANTITY"),Some(&6));
    assert_eq!(kinds.iter().filter(|(k,_)|k.starts_with("IFCQUANTITY")).map(|(_,v)|*v).sum::<usize>(),28);
    let openings=bundle["openings"].as_array().unwrap();
    assert_eq!(openings.len(),4);
    assert!(openings.iter().all(|o|o["filling"].is_object() && o["combined_host_net_volume_m3"].is_number()));
    let products=bundle["model"]["occurrences"].as_array().unwrap();
    let mut expected=BTreeMap::new();
    for product in products {
        let volume=match product["class"].as_str().unwrap(){
            "wall"=>2.4,
            "door"=>0.2,
            "window"=>0.1,
            unexpected=>panic!("unexpected material product: {unexpected}"),
        };
        expected.insert(product["body_id"].as_str().unwrap(),volume);
    }
    assert_eq!(expected.len(),6);
    d.run(&["ifc","checkpoint","bundle.json","--out","cold.json"]);
    let cold_text=fs::read_to_string(d.path("cold.json")).unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("legacy-ifc-cold",&cold_text).unwrap();
    assert_eq!(cold.entities().count(),6);
    for (id,entity) in cold.entities(){
        let body=entity.body().unwrap();
        validate(body,1e-9).unwrap();
        assert!((measure(body).unwrap().volume-expected[id.0.as_str()]).abs()<1e-9);
    }
    let bound=d.run(&["ifc","verify-checkpoint","bundle.json","--checkpoint","cold.json"]);
    assert_eq!(bound["checkpoint_matches_source_bundle"],true);
    assert_eq!(bound["source_metadata_bound_to_original_spf"],true);
    assert_eq!(bound["source_metadata_row_count"],metadata.len());
    assert_eq!(bound["editable_ifc_semantics"],false);
    let mut tampered=bundle.clone();
    tampered["source_metadata_rows"][0]["keyword"]=Value::String("IFCFAKE".into());
    fs::write(d.path("tampered.json"),serde_json::to_vec(&tampered).unwrap()).unwrap();
    let refused=d.output(&["ifc","verify-checkpoint","tampered.json","--checkpoint","cold.json"]);
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty());
    if let Some(dir)=std::env::var_os("TOMO_B2_LEGACY_PROOF") {
        let out=PathBuf::from(dir).join(name);
        fs::create_dir_all(&out).unwrap();
        for file in ["source.ifc","bundle.json","cold.json"] {
            fs::copy(d.path(file),out.join(file)).unwrap();
        }
        fs::write(out.join("receipt.json"),serde_json::to_vec_pretty(&receipt).unwrap()).unwrap();
    }
    // Geometry-only extraction must not silently translate source metadata
    // to a different IFC schema or publish an incomplete purported re-export.
    assert!(!d.output(&["ifc","re-export","bundle.json","--out","unsupported.ifc"]).status.success());
    assert!(!d.path("unsupported.ifc").exists());
}
