//! Production wire exercises for nonuniform station-major copies.
use serde_json::{json,Value};
use tomo_geom::{Plane,Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{RigidPlacement,session::KernelSessionV2,command::{KernelCommandV2,KernelEntityV2,EntityIdV2},Curve3D};
use tomo_nurbs::brep::v2::session_document::*;
fn pt(x:f64,y:f64,z:f64)->Vec3 {Vec3::new(x,y,z)}
fn rpc(r:&mut KernelDocumentRegistryV2,d:&str,op:&str,fields:Value)->Value{
    let mut req=json!({"documentId":d,"protocolVersion":2,"op":op});
    req.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw=req.to_string(); let reply=run_session_command_v2(r,&raw);
    println!("TRANSLATION_STATIONS_WIRE {}",json!([raw,reply]));
    serde_json::from_str(&reply).unwrap()
}
fn execute(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64,cmd:Value)->Value{
    rpc(r,d,"execute",json!({"expectedRevision":rev,"command":cmd}))
}
fn cp(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->String{
    rpc(r,d,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().to_owned()
}
fn setup(r:&mut KernelDocumentRegistryV2,d:&str){
    assert_eq!(rpc(r,d,"open",json!({}))["revision"],0);
    for (i,cmd) in [json!({"type":"point","id":"p","point":pt(0.,2.,0.)}),
        json!({"type":"line","id":"l","start":pt(0.,3.,0.),"end":pt(1.,3.,0.)}),
        json!({"type":"box","id":"b","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":2.,"depth":1.,"height":1.})].into_iter().enumerate(){
        assert_eq!(execute(r,d,i as u64,cmd)["revision"],i+1);
    }
}
fn command()->Value{
    let targets:Vec<_>=["p","l","b"].into_iter().map(|id|json!({"kind":"entity","id":id})).collect();
    let outputs:Vec<_>=(0..3).flat_map(|i|["p","l","b"].into_iter().map(move |id|json!({"kind":"entity","entity_id":format!("{id}-{i}")}))).collect();
    json!({"type":"array_batch","targets":targets,"pattern":{"kind":"translations","world_displacements":[pt(1.,0.,0.),pt(3.,0.,0.),pt(7.,0.,0.)]},"outputs":outputs})
}
fn snapshot(a:&str)->Vec<String>{
    KernelSessionV2::import_checkpoint_json("verify",a).unwrap().entities().map(|x|serde_json::to_string(&x).unwrap()).collect()
}
#[test]
fn nonuniform_mixed_native_preview_cancel_commit_once_and_cold_undo_redo(){
    let mut r=KernelDocumentRegistryV2::default();let d="mixed";
    setup(&mut r,d);let before=cp(&mut r,d,3);let edit=command();
    let preview=json!({"type":"preview","owner":"stations","base_revision":3,"edit":edit});
    let p=execute(&mut r,d,3,preview.clone());assert_eq!(p["ok"],true,"{p}");
    let lease=p["result"]["reply"]["output"]["lease"].clone();
    let ids:Vec<_>=edit["outputs"].as_array().unwrap().iter().map(|v|v["entity_id"].clone()).collect();
    let read=rpc(&mut r,d,"read",json!({"expectedRevision":3,"previewLease":lease,"entityIds":ids,"chordTolerance":0.001}));
    assert_eq!(read["ok"],true,"{read}");
    let rows=read["result"]["views"].as_array().unwrap();assert_eq!(rows.len(),9);
    for(i,row) in rows.iter().enumerate(){
        let v=&row["display"];assert_eq!(row["entityId"],ids[i]);assert_eq!(v["status"],"ready");
        let x=if i%3==0{&v["point"]["x"]}else{&v["placement"]["origin"]["x"]};
        assert_eq!(x.as_f64(),Some([1.,3.,7.][i/3]));
    }
    assert_eq!(cp(&mut r,d,3),before);
    assert_eq!(execute(&mut r,d,3,json!({"type":"cancel_preview","lease":lease}))["ok"],true);
    assert_eq!(cp(&mut r,d,3),before);
    let p=execute(&mut r,d,3,preview);let lease=p["result"]["reply"]["output"]["lease"].clone();
    assert_eq!(execute(&mut r,d,3,json!({"type":"commit_preview","lease":lease}))["revision"],4);
    let after=cp(&mut r,d,4);let cold=KernelSessionV2::import_checkpoint_json("cold",&after).unwrap();
    assert_eq!(cold.entities().count(),12);assert_eq!(cold.history_depths(),(4,0));
    let d="reopened";assert_eq!(rpc(&mut r,d,"stage_open",json!({"archive":after}))["ok"],true);
    assert_eq!(execute(&mut r,d,4,json!({"type":"undo"}))["revision"],5);
    assert_eq!(snapshot(&cp(&mut r,d,5)),snapshot(&before));
    let undone=cp(&mut r,d,5);
    assert_eq!(execute(&mut r,d,5,edit)["error"]["code"],"duplicateEntity");
    assert_eq!(cp(&mut r,d,5),undone);
    assert_eq!(execute(&mut r,d,5,json!({"type":"redo"}))["revision"],6);
    assert_eq!(snapshot(&cp(&mut r,d,6)),snapshot(&after));
}
#[test]
fn translation_station_invalid_cardinality_coordinates_and_ids_are_atomic(){
    let mut r=KernelDocumentRegistryV2::default();let d="bad";
    setup(&mut r,d);let before=cp(&mut r,d,3);let good=command();
    let mut cases=Vec::new();
    for stations in [json!([]),json!([pt(0.,0.,0.),pt(3.,0.,0.),pt(7.,0.,0.)]),
        json!([pt(1.,0.,0.),pt(1.,-0.,0.),pt(7.,0.,0.)]),
        json!([[1.,0.,0.],pt(3.,0.,0.),pt(7.,0.,0.)]),
        json!([{"x":1,"y":0,"z":0,"extra":4},pt(3.,0.,0.),pt(7.,0.,0.)]),
        json!(vec![pt(1.,0.,0.);32_769])]{
        let mut bad=good.clone();bad["pattern"]["world_displacements"]=stations;cases.push(bad);
    }
    let mut wrong=good.clone();wrong["outputs"].as_array_mut().unwrap().pop();cases.push(wrong);
    let mut repeated=good.clone();repeated["outputs"][8]=repeated["outputs"][0].clone();cases.push(repeated);
    for c in cases{
        assert_eq!(execute(&mut r,d,3,c)["ok"],false);
        assert_eq!(cp(&mut r,d,3),before);
    }
    // A true native station may overlap its source geometry. This must not
    // alter the semantics of the old explicit same-position CopyBatch.
    let copy=json!({"type":"copy_batch","copies":[{"source":{"kind":"entity","id":"p"},"destination":{"kind":"entity","entity_id":"coincident"}}],
    "transform":{"kind":"move","world_displacement":pt(0.,0.,0.)}});
    assert_eq!(execute(&mut r,d,3,copy)["revision"],4);
}
fn uid(i:u32)->DocumentIdV2 {DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))}
fn source_graph()->KernelSessionV2{
    let mut s=KernelSessionV2::new("graph-seed").unwrap();
    let line=|name:&str|KernelEntityV2::Curve{id:EntityIdV2(name.into()),curve:Curve3D::Line{start:pt(0.,0.,0.),end:pt(2.,0.,0.)}};
    s.import_entities_atomic_at(0,vec![line("linked"),line("member")]).unwrap();
    let mut edit=|edit|{s.execute(KernelCommandV2::DocumentEdit{edit}).unwrap();};
    edit(DocumentEditV2::Initialize(DocumentLayerV2{id:uid(10),name:"level".into(),parent:None,material:None,color:[2,3,4,0],plot_color:[0;4],plot_weight_mm:0.2,visible:true,locked:false,expanded:true}));
    let root=|i,name:&str|DocumentObjectV2{id:uid(i),name:name.into(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,layer:uid(10),material:None,material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::SessionEntity{id:EntityIdV2(name.into())}};
    edit(DocumentEditV2::Attach(vec![root(1,"linked"),root(2,"member")]));
    edit(DocumentEditV2::Block(BlockEditV2::Define{definition:DocumentDefinitionV2{id:uid(30),name:"prototype".into(),description:String::new(),url:String::new(),url_tag:String::new(),units:4,metres_per_unit:1.,custom_unit_name:String::new(),members:vec![uid(2)]},model_objects:vec![uid(2)]}));
    let m=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    edit(DocumentEditV2::Block(BlockEditV2::Insert{instance:DocumentInstanceV2{id:uid(31),name:"instance".into(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,definition:uid(30),layer:uid(10),material:None,material_source:DocumentMaterialSourceV2::Layer,native_transform:m,metre_transform:m}}));
    edit(DocumentEditV2::Group(GroupEditV2::Group{id:uid(40),name:"original group".into(),members:vec![uid(1),uid(31)]}));
    s
}
#[test]
fn translation_stations_graph_roots_and_occurrences_preserve_shared_definition_and_refuse_hidden_locked(){
    let targets=json!([{"kind":"entity","id":"linked"},{"kind":"instance","id":uid(31)}]);
    let outputs:Vec<_>=(0..2).flat_map(|i|[json!({"kind":"entity","entity_id":format!("copy-{i}"),"object_id":uid(50+2*i)}),json!({"kind":"instance","instance_id":uid(51+2*i)})]).collect();
    let edit=json!({"type":"array_batch","targets":targets,"pattern":{"kind":"translations","world_displacements":[pt(3.,0.,0.),pt(7.,0.,0.)]},"outputs":outputs});
    for mode in ["normal","locked","hidden","locked-layer","hidden-layer"]{
        let mut seed=source_graph();
        match mode{
            "locked"=>{seed.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetLocked{target:uid(1),locked:true}])}).unwrap();},
            "hidden"=>{seed.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Properties(vec![DocumentPropertyEditV2::SetVisibility{target:uid(1),visible:false}])}).unwrap();},
            "locked-layer"=>{seed.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Layer(vec![LayerEditV2::SetLocked{id:uid(10),locked:true}])}).unwrap();},
            "hidden-layer"=>{seed.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Layer(vec![LayerEditV2::SetVisibility{id:uid(10),visible:false}])}).unwrap();},
            _=>{}
        }
        let rev=seed.revision();let initial=seed.export_checkpoint_json().unwrap();
        let mut r=KernelDocumentRegistryV2::default();assert_eq!(rpc(&mut r,mode,"stage_open",json!({"archive":initial}))["revision"],rev);
        if mode!="normal"{
            assert_eq!(execute(&mut r,mode,rev,edit.clone())["ok"],false);assert_eq!(cp(&mut r,mode,rev),initial);continue
        }
        let p=execute(&mut r,mode,rev,json!({"type":"preview","owner":"graph","base_revision":rev,"edit":edit}));
        assert_eq!(p["ok"],true,"{p}");let lease=p["result"]["reply"]["output"]["lease"].clone();
        assert_eq!(cp(&mut r,mode,rev),initial);
        let rr=rpc(&mut r,mode,"read",json!({"expectedRevision":rev,"previewLease":lease,"entityIds":["copy-0","copy-1"],"chordTolerance":0.001}));assert_eq!(rr["ok"],true);
        let missing=rpc(&mut r,mode,"read",json!({"expectedRevision":rev,"previewLease":lease,"entityIds":[uid(51)],"chordTolerance":0.001}));assert_eq!(missing["error"]["code"],"missingEntity");
        assert_eq!(execute(&mut r,mode,rev,json!({"type":"commit_preview","lease":lease}))["revision"],rev+1);
        let mut cold=KernelSessionV2::import_checkpoint_json("graph-cold",&cp(&mut r,mode,rev+1)).unwrap();
        let graph=cold.document_graph().unwrap().clone();
        let before=seed.document_graph().unwrap();
        assert_eq!(graph.definitions,before.definitions);
        assert_eq!(graph.groups.len(),3);
        let original=&before.groups[0];
        assert_eq!(graph.groups.iter().find(|g| g.id==original.id),Some(original));
        let mut group_ids=std::collections::BTreeSet::from([original.id.clone()]);
        for (index, members) in [[uid(50),uid(51)],[uid(52),uid(53)]].into_iter().enumerate() {
            let group=graph.groups.iter().find(|g| g.members==members).unwrap();
            assert!(group_ids.insert(group.id.clone()));
            let expected=if index==0 {"original group (Copy)"} else {"original group (Copy 2)"};
            assert_eq!(group.name,expected);
        }
        assert_eq!(graph.instances.len(),3);
        for(i,u)in [uid(51),uid(53)].iter().enumerate(){let row=graph.instances.iter().find(|x|x.id==*u).unwrap();assert_eq!(row.definition,uid(30));assert_eq!(row.native_transform[0][3],[3.,7.][i]);assert_eq!(row.metre_transform,row.native_transform);}
        cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.document_graph(),Some(before));
        cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.document_graph(),Some(&graph));
    }
}

#[test]
fn translation_stations_preserve_genuine_loose_roots_beside_authored_roots() {
    let mut seed = source_graph();
    seed.execute(KernelCommandV2::Point{id:EntityIdV2("loose".into()), point:pt(0.,3.,2.)}).unwrap();
    let rev=seed.revision();
    let initial=seed.export_checkpoint_json().unwrap();
    let d="partial-graph";
    let mut r=KernelDocumentRegistryV2::default();
    assert_eq!(rpc(&mut r,d,"stage_open",json!({"archive":initial}))["revision"],rev);
    let edit=json!({"type":"array_batch","targets":[{"kind":"entity","id":"linked"},{"kind":"entity","id":"loose"}],
        "pattern":{"kind":"translations","world_displacements":[pt(1.,2.,3.)]},
        "outputs":[{"kind":"entity","entity_id":"linked-copy","object_id":uid(63)},{"kind":"entity","entity_id":"loose-copy"}]});

    let mut missing=edit.clone();
    missing["outputs"][0].as_object_mut().unwrap().remove("object_id");
    let mut invented=edit.clone();
    invented["outputs"][1]["object_id"]=json!(uid(64));
    for invalid in [missing, invented] {
        for cmd in [invalid.clone(),json!({"type":"preview","owner":"partial","base_revision":rev,"edit":invalid})] {
            assert_eq!(execute(&mut r,d,rev,cmd)["ok"],false);
            assert_eq!(cp(&mut r,d,rev),initial);
        }
    }

    // Reuse the valid entities and authored UUID after rejected commands.
    // The originally loose point stays loose; it is neither lost nor invented
    // as a graph object. Preview and commit use exactly the same native edit.
    let p=execute(&mut r,d,rev,json!({"type":"preview","owner":"partial","base_revision":rev,"edit":edit}));
    assert_eq!(p["ok"],true);
    let lease=p["result"]["reply"]["output"]["lease"].clone();
    let views=rpc(&mut r,d,"read",json!({"expectedRevision":rev,"previewLease":lease,"entityIds":["linked-copy","loose-copy"],"chordTolerance":0.001}));
    assert_eq!(views["result"]["views"][1]["display"]["point"],json!(pt(1.,5.,5.)));
    assert_eq!(cp(&mut r,d,rev),initial);
    assert_eq!(execute(&mut r,d,rev,json!({"type":"commit_preview","lease":lease}))["revision"],rev+1);

    let mut cold = KernelSessionV2::import_checkpoint_json("partial-cold",&cp(&mut r,d,rev+1)).unwrap();
    let graph=cold.document_graph().unwrap();
    assert!(graph.objects.iter().any(|o|o.id==uid(63) && o.layer==uid(10)));
    assert!(!graph.objects.iter().any(|o|o.id==uid(64)));
    assert_eq!(cold.entities().count(),seed.entities().count()+2);
    assert_eq!(cold.history_depths(),(seed.history_depths().0+1,0));
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.entities().count(),seed.entities().count());
    assert_eq!(cold.document_graph(),seed.document_graph());
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.entities().count(),seed.entities().count()+2);
}

#[test]
fn translation_stations_keep_original_order_across_axes_and_reject_stale_revision() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="oblique";
    setup(&mut r,d);
    let cmd = json!({"type":"array_batch","targets":[{"kind":"entity","id":"p"}],
        "pattern":{"kind":"translations","world_displacements":[pt(7.,-4.,2.),pt(-1.,0.,3.)]},
        "outputs":[{"kind":"entity","entity_id":"pA"},{"kind":"entity","entity_id":"pB"}]});
    let checkpoint = cp(&mut r,d,3);
    assert_eq!(execute(&mut r,d,2,cmd.clone())["ok"],false);
    assert_eq!(cp(&mut r,d,3),checkpoint);
    assert_eq!(execute(&mut r,d,3,cmd)["revision"],4);
    let views = rpc(&mut r,d,"read",json!({"expectedRevision":4,"chordTolerance":0.001}));
    let rows=views["result"]["views"].as_array().unwrap();
    for (id,pos) in [("pA",pt(7.,-2.,2.)),("pB",pt(-1.,2.,3.)),("p",pt(0.,2.,0.))] {
        let row=rows.iter().find(|v|v["entityId"]==id).unwrap();
        assert_eq!(row["display"]["point"],json!(pos));
    }
}
