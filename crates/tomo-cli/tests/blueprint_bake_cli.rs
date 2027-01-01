use serde_json::{json,Value};
use std::{fs, process::Command};
use tomo_nurbs::brep::v2::{session::KernelSessionV2,command::{KernelCommandV2,KernelEntityV2},ShellKind};

fn pin(kind:&str, value:Value)->Value {json!({"kind":kind,"value":value})}
fn node(id:&str,kind:&str,params:Value)->Value{json!({"id":id,"kind":kind,"position":[0.,0.],"params":params})}
fn wire(from:&str,port:&str,to:&str,input:&str)->Value{json!({"id":format!("{from}:{port}:{to}:{input}"),"from_node":from,"from_pin":port,"to_node":to,"to_pin":input})}
fn run(nodes:Vec<Value>,wires:Vec<Value>)->(std::path::PathBuf,std::process::Output) {
    run_graph(json!({"version":"1.0","name":"Native proof","description":"","nodes":nodes,"wires":wires}))
}

fn run_graph(graph:Value)->(std::path::PathBuf,std::process::Output) {
    run_graph_project(graph,"native.tomo3d.json")
}

fn run_graph_project(graph:Value, project:&str)->(std::path::PathBuf,std::process::Output) {
    let dir=std::env::temp_dir().join(format!("tomo-blueprint-bake-{}",uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("source.json"),serde_json::to_vec(&graph).unwrap()).unwrap();
    let output=Command::new(env!("CARGO_BIN_EXE_tomo3d")).current_dir(&dir)
        .args(["kernel","bake-blueprint","source.json","--checkpoint-out","native.json","--project-out",project]).output().unwrap();
    (dir,output)
}

#[test]
fn native_blueprint_output_is_one_exact_document_edit() {
    let (dir,result)=run(vec![
        node("box","solid.box",json!({"width":pin("Float",json!(2.)),"depth":pin("Float",json!(3.)),"height":pin("Float",json!(4.))})),
        node("output","output.viewport",json!({"name":pin("String",json!("Test box")),"layer":pin("String",json!("Structure")),"r":pin("Int",json!(60)),"g":pin("Int",json!(70)),"b":pin("Int",json!(80))})),
    ],vec![wire("box","geometry","output","geometry")]);
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let report:Value=serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["body_count"],1);
    assert_eq!(report["revision"],1);
    let raw=fs::read_to_string(dir.join("native.json")).unwrap();
    let project:Value=serde_json::from_str(&fs::read_to_string(dir.join("native.tomo3d.json")).unwrap()).unwrap();
    assert_eq!(project["schemaVersion"],"tomo3d.project.kernel-session/2");
    assert_eq!(project["kernelCheckpoint"],raw);
    assert_eq!(project["projectMetadata"]["blueprint"]["nodes"][0]["id"],"box");
    let mut session=KernelSessionV2::import_checkpoint_json("cold-blueprint",&raw).unwrap();
    let graph=session.document_graph().unwrap().clone();
    assert_eq!(graph.metres_per_unit,1.);
    assert_eq!(graph.layers[0].name,"Structure");
    assert_eq!(graph.materials[0].diffuse,[60,70,80,0]);
    assert_eq!(graph.objects[0].name,"Test box");
    assert_eq!(session.entities().count(),1);
    session.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(session.entities().count(),0);
    session.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(session.document_graph(),Some(&graph));
    assert_eq!(session.entities().count(),1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_diagrid_publishes_true_closed_frames_and_curved_trimmed_panes() {
    let (dir,result)=run(vec![
        node("profile","curve.polyline",json!({"points_json":pin("String",json!("[[4,0,0],[3.8,0,2],[3,0,4]]")),"closed":pin("Bool",json!(false))})),
        node("revolve","nurbs.revolve",json!({})),
        node("panel","panel.diagrid_brep",json!({"u_divs":pin("Int",json!(2)),"v_divs":pin("Int",json!(8))})),
        node("frames","output.nurbs_brep",json!({"layer":pin("String",json!("Frame"))})),
        node("glass","output.nurbs_brep",json!({"layer":pin("String",json!("Glazing")),"opacity":pin("Float",json!(0.4))})),
    ],vec![wire("profile","curve","revolve","curve"),wire("revolve","brep","panel","brep"),
        wire("panel","frames_brep","frames","brep"),wire("panel","glass_brep","glass","brep")]);
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let session=KernelSessionV2::import_checkpoint_json("cold-grid",&fs::read_to_string(dir.join("native.json")).unwrap()).unwrap();
    let mut closed=0;
    let mut open=0;
    for (_,entity) in session.entities(){
        let KernelEntityV2::Body{body}=entity else{panic!("unexpected non-BRep")};
        if body.shells.iter().any(|shell|shell.kind==ShellKind::Open){
            open+=1;
            assert_eq!(body.faces.len(),1);
            assert!(matches!(body.faces[0].surface,tomo_nurbs::brep::v2::Surface3D::NurbsSurface{..}));
        }else{closed+=1;}
    }
    assert!(closed>0&&open>0);
    let g=session.document_graph().unwrap();
    assert_eq!(g.layers.len(),2);
    assert!((g.materials[1].transparency-0.6).abs()<1e-12);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn orbp_room_comments_remain_editable_project_metadata() {
    let mut box_node = node("box", "solid.box", json!({}));
    box_node["preview"] = json!(false);
    let output = node("out", "output.viewport", json!({}));
    let edge = wire("box", "geometry", "out", "geometry");
    let first = json!({"id":"room-band","label":"看台后房间｜卫生间、餐饮与环廊",
        "nodeIds":["box","out"],"x":-12.5,"y":20,"width":580,"height":260,"color":"#27685c"});
    let mut authored_first = first.clone();
    authored_first["unknownAuthorHint"] = json!("not an editable group field");
    let (dir, result) = run_graph(json!({"version":"1.0","name":"Concept rooms","description":"",
        "nodes":[box_node,output],"wires":[edge],
        "commentGroups":[authored_first,null,{"id":"  ","label":8,"nodeIds":["out",false],"width":0}]}));
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let raw = fs::read_to_string(dir.join("native.json")).unwrap();
    let project:Value = serde_json::from_slice(&fs::read(dir.join("native.tomo3d.json")).unwrap()).unwrap();
    assert_eq!(project["kernelCheckpoint"], raw);
    let metadata = &project["projectMetadata"];
    assert_eq!(metadata["commentGroups"], json!([first,{"id":"group_3","label":"",
        "nodeIds":["out"],"x":0,"y":0,"width":0,"height":0,"color":"#888888"}]));
    assert!(metadata["blueprint"].get("commentGroups").is_none());
    assert_eq!(metadata["blueprint"]["nodes"][0]["preview"], false);
    assert_eq!(metadata["blueprint"]["wires"][0], edge);
    let mut session = KernelSessionV2::import_checkpoint_json("cold-orbp-room", project["kernelCheckpoint"].as_str().unwrap()).unwrap();
    assert_eq!(session.entities().count(), 1);
    assert_eq!(session.revision(), 1);
    assert_eq!(session.history_depths(), (1,0));
    session.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(session.entities().count(),0);
    session.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(session.entities().count(),1);
}

#[test]
fn editor_cluster_round_trips_without_changing_exact_source_graph() {
    let g = json!({
        "version":"1.0","name":"Packed native proof","description":"",
        "nodes":[node("box","solid.box",json!({"width":pin("Float",json!(2.))})),
                 node("output","output.viewport",json!({}))],
        "wires":[wire("box","geometry","output","geometry")],
        "commentGroups":[{"id":"frame","label":"Structure","nodeIds":["box","output"],"x":0.,"y":0.,"width":500.,"height":200.,"color":"#27685c"}],
        "clusters":[{"id":"box-cluster","name":"Box cluster","position":[0.,0.],
            "nodeIds":["box"],"ports":[{"id":"geometry","name":"Geometry",
            "direction":"Output","pinType":"Geometry","nodeId":"box","pinId":"geometry"}]}]
    });
    let dir=std::env::temp_dir().join(format!("tomo-blueprint-cluster-{}",uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let invoke=|graph:&Value,cp:&str,project:&str| {
        fs::write(dir.join("source.json"),serde_json::to_vec(graph).unwrap()).unwrap();
        Command::new(env!("CARGO_BIN_EXE_tomo3d")).current_dir(&dir)
            .args(["kernel","bake-blueprint","source.json","--checkpoint-out",cp,
                   "--project-out",project]).output().unwrap()
    };
    let result=invoke(&g,"native.json","native.tomo3d.json");
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let archive:Value=serde_json::from_slice(&fs::read(dir.join("native.tomo3d.json")).unwrap()).unwrap();
    let metadata=&archive["projectMetadata"]["blueprint"];
    assert_eq!(metadata["clusters"],g["clusters"]);
    assert_eq!(metadata["wires"],g["wires"]);
    assert_eq!(metadata["nodes"][0]["id"],"box");
    let raw=fs::read_to_string(dir.join("native.json")).unwrap();
    assert_eq!(archive["kernelCheckpoint"],raw);
    let exact=KernelSessionV2::import_checkpoint_json("packed",&raw).unwrap();
    assert_eq!(exact.entities().count(),1);
    assert_eq!(archive["projectMetadata"]["commentGroups"],g["commentGroups"]);
    let mut unpacked=g.clone();unpacked.as_object_mut().unwrap().remove("clusters");
    let plain=invoke(&unpacked,"unpacked.json","unpacked.tomo3d.json");
    assert!(plain.status.success(),"{}",String::from_utf8_lossy(&plain.stderr));
    let plain_archive:Value=serde_json::from_slice(&fs::read(dir.join("unpacked.tomo3d.json")).unwrap()).unwrap();
    let plain_raw=fs::read_to_string(dir.join("unpacked.json")).unwrap();
    let plain_model=KernelSessionV2::import_checkpoint_json("unpacked",&plain_raw).unwrap();
    let exact_body=|session:&KernelSessionV2| {
        let mut bodies=session.entities().map(|(_,entity)|{
            let KernelEntityV2::Body{body}=entity else {panic!("expected exact body")};
            let mut value=serde_json::to_value(body).unwrap();
            value.as_object_mut().unwrap().remove("id");value
        });
        let body=bodies.next().unwrap();assert!(bodies.next().is_none());body
    };
    assert_eq!(exact_body(&exact),exact_body(&plain_model));
    assert_eq!(plain_archive["projectMetadata"]["commentGroups"],g["commentGroups"]);
    assert!(plain_archive["projectMetadata"]["blueprint"].get("clusters").is_none());
    let mut malformed=g.clone();
    malformed["clusters"][0]["ports"]=json!([]);
    let denied=invoke(&malformed,"bad.json","bad.tomo3d.json");
    assert!(!denied.status.success());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("crossing-wire port"));
    assert!(!dir.join("bad.json").exists() && !dir.join("bad.tomo3d.json").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_tomo3d_extension_packages_actual_utf8_project_and_preserves_checkpoint() {
    let mut box_node=node("box","solid.box",json!({"width":pin("Float",json!(2.)),"depth":pin("Float",json!(3.)),"height":pin("Float",json!(4.))}));
    box_node["preview"]=json!(false);
    let graph=json!({"version":"1.0","name":"测试工程","description":"","nodes":[box_node,node("out","output.viewport",json!({"layer":pin("String",json!("结构"))}))],
        "wires":[wire("box","geometry","out","geometry")],
        "commentGroups":[{"id":"group","label":"结构备注","nodeIds":["box","out"],"x":1.,"y":2.,"width":500.,"height":200.,"color":"#27685c"}],
        "clusters":[{"id":"cluster","name":"Box cluster","position":[0.,0.],"nodeIds":["box"],"ports":[{"id":"geometry","name":"Geometry","direction":"Output","pinType":"Geometry","nodeId":"box","pinId":"geometry"}]}]});
    let (dir,result)=run_graph_project(graph.clone(),"native.TOMO3D");
    assert!(result.status.success(),"{}",String::from_utf8_lossy(&result.stderr));
    let bytes=fs::read(dir.join("native.TOMO3D")).unwrap();
    assert_eq!(&bytes[..4],b"TSA1");
    let index_len=u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let project_len=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(),12+index_len+project_len);
    let index:Value=serde_json::from_slice(&bytes[12..12+index_len]).unwrap();
    assert_eq!(index,json!({"items":[],"instances":[]}));
    let inner=&bytes[12+index_len..];
    let project:Value=serde_json::from_slice(inner).unwrap();
    assert_eq!(project["schemaVersion"],"tomo3d.project.kernel-session/2");
    assert_eq!(project["kernelRevision"],1);
    let raw=fs::read_to_string(dir.join("native.json")).unwrap();
    assert_eq!(project["kernelCheckpoint"],raw);
    assert_eq!(project["projectMetadata"]["name"],graph["name"]);
    assert_eq!(project["projectMetadata"]["commentGroups"],graph["commentGroups"]);
    let editor=&project["projectMetadata"]["blueprint"];
    assert_eq!(editor["clusters"],graph["clusters"]);
    assert_eq!(editor["wires"],graph["wires"]);
    assert_eq!(editor["nodes"][0]["preview"],false);
    let mut session=KernelSessionV2::import_checkpoint_json("package-cold",project["kernelCheckpoint"].as_str().unwrap()).unwrap();
    let native=session.document_graph().unwrap().clone();
    assert_eq!(session.history_depths(),(1,0));
    session.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(session.entities().count(),0);
    session.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(session.entities().count(),1);
    assert_eq!(session.document_graph(),Some(&native));
    // No overwrite or fallback to the raw project when a package exists.
    let denied=Command::new(env!("CARGO_BIN_EXE_tomo3d")).current_dir(&dir)
        .args(["kernel","bake-blueprint","source.json","--checkpoint-out","new.json","--project-out","native.TOMO3D"]).output().unwrap();
    assert!(!denied.status.success());
    assert!(!dir.join("new.json").exists());
    assert_eq!(fs::read(dir.join("native.TOMO3D")).unwrap(),bytes);
    fs::remove_dir_all(dir).unwrap();
}
