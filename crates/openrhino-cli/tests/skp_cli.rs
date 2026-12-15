//! Exercise the real compiled CLI, not an internal command dispatcher.
use std::{fs, path::{Path, PathBuf}, process::{Command, Output}};
use openskp::{DefinitionOptions, FaceOptions, GroupOptions, InstanceOptions, PolylineOptions};
use openskp::create_vff::{create_vff, VffCreateOptions};
use serde_json::Value;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p=std::env::temp_dir().join(format!("openrhino-skp-{}",uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn path(&self,name:&str)->PathBuf { self.0.join(name) }
}
impl Drop for Temp {
    fn drop(&mut self) { let _=fs::remove_dir_all(&self.0); }
}

fn fixture(path:&Path, near:bool, far:bool, hidden:bool) {
    let mut b=create_vff(VffCreateOptions::default()).unwrap();
    let visible=b.add_layer("Visible",None,false,&[]).unwrap() as i32;
    let off=b.add_layer("Off",None,true,&[]).unwrap() as i32;
    let mut leaf=b.add_component_definition("Leaf",&DefinitionOptions::default()).unwrap();
    leaf.add_face(&[[0.,0.,0.],[10.,0.,0.],[0.,10.,10.]],&FaceOptions {
        layer:Some(visible),..Default::default()
    }).unwrap();
    leaf.add_polyline(&[[0.,0.,20.],[10.,0.,20.]],&PolylineOptions {
        layer:Some(visible),..Default::default()
    }).unwrap();
    let leaf=leaf.close().unwrap();
    if near {
        b.add_instance(&leaf,&InstanceOptions {
            translation:[100.,200.,30.],layer:Some(visible),..Default::default()
        }).unwrap();
    }
    if far {
        b.add_instance(&leaf,&InstanceOptions {
            translation:[40_000_000./0.0254,5_000_000./0.0254,0.],
            layer:Some(visible),..Default::default()
        }).unwrap();
    }
    if hidden {
        let mut group=b.add_group(&GroupOptions {
            translation:[1000.,0.,0.],layer:Some(off),..Default::default()
        }).unwrap();
        group.add_instance(&leaf,&InstanceOptions {
            translation:[10.,20.,30.],layer:Some(visible),..Default::default()
        }).unwrap();
        group.close().unwrap();
    }
    fs::write(path,b.to_bytes().unwrap()).unwrap();
}
fn invoke(command:&str,input:&Path,output:Option<&Path>,flags:&[&str])->Output {
    let mut child=Command::new(env!("CARGO_BIN_EXE_openrhino"));
    child.arg(command).arg(input);
    if let Some(output)=output { child.arg(output); }
    let result=child.args(flags).output().unwrap();
    eprintln!("CLI {} {:?} {:?} {:?} EXIT={:?}\nstdout={}\nstderr={}",
        command,input.file_name(),output.and_then(Path::file_name),flags,result.status.code(),
        String::from_utf8_lossy(&result.stdout),String::from_utf8_lossy(&result.stderr));
    result
}
fn ok(out:Output)->Value {
    assert!(out.status.success(),"{}",String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}
fn err(out:Output)->String {
    assert_eq!(out.status.code(),Some(1));
    assert!(out.stdout.is_empty());
    let json:Value=serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(json["ok"],false);
    json["error"].as_str().unwrap().to_string()
}
fn approx(actual:&Value,expected:f64) {
    let actual=actual.as_f64().unwrap();
    assert!((actual-expected).abs()<2e-6,"{actual} != {expected}");
}
fn assert_near(summary:&Value,skipped:u64) {
    assert_eq!(summary["ok"],true);
    assert_eq!(summary["mesh_count"],1);
    assert_eq!(summary["curve_count"],1);
    assert_eq!(summary["triangle_count"],1);
    assert_eq!(summary["skp"]["metadata"]["isVff"],true);
    assert_eq!(summary["skp"]["metadata"]["formatFamily"],"vff");
    assert_eq!(summary["skp"]["units"],"metres");
    assert_eq!(summary["skp"]["up_axis"],"Z");
    assert_eq!(summary["skp"]["skipped_count"],skipped);
    assert_eq!(summary["skp"]["curve_layers"][0]["layer"],"Visible");
    for (i,p) in [2.54,5.08,0.762].iter().enumerate() { approx(&summary["bbox"]["min"][i],*p); }
    for (i,p) in [2.794,5.334,1.27].iter().enumerate() { approx(&summary["bbox"]["max"][i],*p); }
}
fn assert_scene(path:&Path) {
    let doc:Value=serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let meshes=doc["meshes"].as_array().unwrap();
    let curves=doc["curves"].as_array().unwrap();
    assert_eq!((meshes.len(),curves.len()),(1,1));
    let mesh=&meshes[0];
    assert_eq!(mesh["layer"],"Visible");
    let pts=mesh["positions"].as_array().unwrap();
    let expected=[[2.54,5.08,0.762],[2.794,5.08,0.762],[2.54,5.334,1.016]];
    for p in expected {
        assert!(pts.iter().any(|q|(0..3).all(|i|(q[i].as_f64().unwrap()-p[i]).abs()<2e-6)));
    }
    let idx=mesh["indices"].as_array().unwrap();
    assert_eq!(idx.len(),3);
    let at=|i:usize| {
        let p=&pts[idx[i].as_u64().unwrap() as usize];
        [p[0].as_f64().unwrap(),p[1].as_f64().unwrap(),p[2].as_f64().unwrap()]
    };
    let (a,b,c)=(at(0),at(1),at(2));
    let u=[b[0]-a[0],b[1]-a[1],b[2]-a[2]];
    let v=[c[0]-a[0],c[1]-a[1],c[2]-a[2]];
    let cross=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
    let len=cross.iter().map(|x|x*x).sum::<f64>().sqrt();
    let normal=[0.,-std::f64::consts::FRAC_1_SQRT_2,std::f64::consts::FRAC_1_SQRT_2];
    for i in 0..3 { assert!((cross[i]/len-normal[i]).abs()<2e-6); }
    for n in mesh["normals"].as_array().unwrap() {
        for i in 0..3 { approx(&n[i],normal[i]); }
    }
    let curve=curves[0]["points"].as_array().unwrap();
    assert_eq!(curve.len(),2);
    for x in [2.54,2.794] {
        assert!(curve.iter().any(|p|(p["x"].as_f64().unwrap()-x).abs()<2e-6));
    }
    for p in curve { approx(&p["y"],5.08); approx(&p["z"],1.27); }
}

#[test]
fn cli_skp_success_partial_and_all_rejected() {
    let t=Temp::new();
    let normal=t.path("normal.SKP");
    let partial=t.path("partial.skp");
    let rejected=t.path("rejected.skp");
    fixture(&normal,true,false,false);
    fixture(&partial,true,true,false);
    fixture(&rejected,false,true,false);
    for (source,count,name) in [(&normal,0,"正常 model.JSON"),(&partial,2,"partial.json")] {
        let inspected=ok(invoke("inspect",source,None,&["--json"]));
        assert_near(&inspected,count);
        let output=t.path(name);
        let converted=ok(invoke("convert",source,Some(&output),&["--json"]));
        assert_near(&converted,count);
        assert_scene(&output);
        if count>0 {
            for item in converted["skp"]["skipped"].as_array().unwrap() {
                assert_eq!(item["kind"],"precisionLoss");
                assert!(item["reason"].as_str().unwrap().contains("Float32"));
            }
            assert_eq!(converted["skp"]["warnings"].as_array().unwrap().len(),2);
        }
    }
    let no_output=t.path("new parent/absent.json");
    let message=err(invoke("convert",&rejected,Some(&no_output),&["--json"]));
    assert!(message.contains("no usable geometry")&&message.contains("precisionLoss"));
    assert!(message.contains("\"skipped_count\":2"),"{message}");
    assert!(!no_output.exists());
    assert!(!no_output.parent().unwrap().exists());
    let existing=t.path("existing.json");
    fs::write(&existing,b"keep this exact file").unwrap();
    let message=err(invoke("convert",&rejected,Some(&existing),&[]));
    assert!(message.contains("\"skipped_count\":2"));
    assert_eq!(fs::read(&existing).unwrap(),b"keep this exact file");
    assert!(err(invoke("inspect",&rejected,None,&[])).contains("no usable geometry"));

    // Existing mesh-only writers must not silently discard accepted SKP curves.
    let dropped=t.path("would-drop.obj");
    assert!(err(invoke("convert",&normal,Some(&dropped),&[])).contains("would omit 1 curves"));
    assert!(!dropped.exists());
}

#[test]
fn cli_skp_hidden_tags_units_and_non_skp_regression() {
    let t=Temp::new();
    let input=t.path("hidden.skp");
    fixture(&input,true,false,true);
    let normal=ok(invoke("inspect",&input,None,&[]));
    assert_near(&normal,0);
    assert!(normal["skp"]["warnings"].as_array().unwrap().iter().any(|w|w.as_str().unwrap().contains("source visibility")));
    let all=ok(invoke("inspect",&input,None,&["--include-hidden-layers"]));
    assert_eq!(all["mesh_count"],2);
    assert_eq!(all["curve_count"],2);
    assert_eq!(all["skp"]["include_hidden_layers"],true);
    approx(&all["bbox"]["max"][0],1020.*0.0254);
    let output=t.path("all tags.json");
    let all=ok(invoke("convert",&input,Some(&output),&["--include-hidden-layers"]));
    assert_eq!(all["mesh_count"],2);
    let doc:Value=serde_json::from_slice(&fs::read(output).unwrap()).unwrap();
    assert_eq!(doc["meshes"].as_array().unwrap().len(),2);
    assert_eq!(doc["curves"].as_array().unwrap().len(),2);

    let obj=t.path("ordinary.obj");
    fs::write(&obj,"v 1 2 3\nv 2 2 3\nv 1 3 3\nf 1 2 3\n").unwrap();
    let summary=ok(invoke("inspect",&obj,None,&[]));
    assert_eq!(summary["mesh_count"],1);
    assert_eq!(summary["triangle_count"],1);
    assert!(summary.get("skp").is_none());
    let output=t.path("ordinary.json");
    let summary=ok(invoke("convert",&obj,Some(&output),&[]));
    assert_eq!(summary["mesh_count"],1);
    assert!(summary.get("skp").is_none());
    assert!(output.exists());
    assert!(err(invoke("inspect",&obj,None,&["--include-hidden-layers"])).contains("only to SKP inputs"));
}

#[test]
fn cli_skp_unknown_metadata_and_output_name_boundaries() {
    let t=Temp::new();
    let truncated=t.path("unknown.skp");
    let mut bytes=Vec::new();
    for token in ["SketchUp Model","{25.0.571}"] {
        bytes.extend([0xff,0xfe,0xff,token.encode_utf16().count() as u8]);
        bytes.extend(token.encode_utf16().flat_map(u16::to_le_bytes));
    }
    fs::write(&truncated,&bytes).unwrap();
    let message=err(invoke("inspect",&truncated,None,&[]));
    assert!(message.contains("\"isVff\":null")&&message.contains("\"formatFamily\":\"unknown\""),"{message}");
    let output=t.path("unknown.json");
    let message=err(invoke("convert",&truncated,Some(&output),&[]));
    assert!(message.contains("\"isVff\":null"),"{message}");
    assert!(!output.exists());

    let source=t.path("normal.skp");
    fixture(&source,true,false,false);
    let original=fs::read(&source).unwrap();
    assert!(err(invoke("convert",&source,Some(&source),&[])).contains("unsupported output format"));
    assert_eq!(fs::read(&source).unwrap(),original);
    let no_ext=t.path("no-extension");
    fs::write(&no_ext,b"do not replace").unwrap();
    assert!(err(invoke("convert",&source,Some(&no_ext),&[])).contains("unsupported output format"));
    assert_eq!(fs::read(&no_ext).unwrap(),b"do not replace");
}
