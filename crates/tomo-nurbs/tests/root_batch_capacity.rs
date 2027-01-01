use serde_json::{json,Value};
use std::{collections::BTreeSet,time::Instant};
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2,KernelCommandV2,KernelEntityV2,KernelOutputV2},
    measure::measure,
    primitives::create_box,
    session::{KernelSessionV2,session_batch_types::{MAX_ROOT_BATCH_TARGETS,MAX_BATCH_OUTPUTS}},
    session_document::{DocumentGeometryV2,DocumentGraphSchemaV2,DocumentGraphV2,DocumentGroupV2,DocumentIdV2,
        DocumentLayerV2,DocumentMaterialSourceV2,DocumentObjectModeV2,DocumentObjectV2,DocumentOwnerV2},
    BodyId,BrepBodyV2,RigidPlacement,
};
fn eid(prefix:&str,i:usize)->EntityIdV2{EntityIdV2(format!("{prefix}:{i}"))}
fn did(i:usize)->DocumentIdV2{DocumentIdV2(format!("10223344-5566-4788-899a-{i:012x}"))}
fn pos(i:usize)->Vec3{Vec3::new((i%100) as f64*3.,(i/100) as f64*3.,0.)}
fn box_at(i:usize)->BrepBodyV2{
    create_box(BodyId(eid("source",i).0),RigidPlacement::try_from(Plane{origin:pos(i),..Plane::xy()}).unwrap(),1.,1.,1.).unwrap()
}
fn targets(n:usize)->Vec<Value>{
    (0..n).map(|i|json!({"kind":"entity","id":eid("source",i)})).collect()
}
fn move_op()->Value{json!({"kind":"move","world_displacement":{"x":4.,"y":6.,"z":2.}})}
fn command(v:Value)->KernelCommandV2{serde_json::from_value(v).unwrap()}
fn edit(s:&mut KernelSessionV2,v:Value){
    let rev=s.revision();let history=s.history_depths().0;
    let r=s.execute_at(rev,command(v)).unwrap();
    assert_eq!(r.revision,rev+1);assert_eq!(s.history_depths(),(history+1,0));
    assert!(matches!(r.output,KernelOutputV2::Edited{..}));
}
fn undo(s:&mut KernelSessionV2){s.execute(KernelCommandV2::Undo{}).unwrap();}
fn redo(s:&mut KernelSessionV2){s.execute(KernelCommandV2::Redo{}).unwrap();}
fn copies(n:usize,linked:bool)->Vec<Value>{
    (0..n).map(|i|json!({"source":{"kind":"entity","id":eid("source",i)},
        "destination":{"kind":"entity","entity_id":eid("copy",i),"object_id":if linked{Some(did(50_000+i))}else{None}}})).collect()
}
fn layer()->DocumentLayerV2{DocumentLayerV2{id:did(1),name:"Root layer".into(),parent:None,material:None,color:[1,2,3,0],
    plot_color:[0;4],plot_weight_mm:0.25,visible:true,locked:false,expanded:true}}

#[test]
fn authored_1024_root_batch_transform_copy_remove_retains_whole_group_and_history(){
    let n=1024;
    let entities=(0..=n).map(|i|KernelEntityV2::Body{body:box_at(i)}).collect::<Vec<_>>();
    let objects=(0..=n).map(|i|DocumentObjectV2{id:did(100+i),name:format!("Object {i}"),owner:DocumentOwnerV2::Model,
        mode:if i==n{DocumentObjectModeV2::Locked}else{DocumentObjectModeV2::Normal},layer:did(1),material:None,
        material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::SessionEntity{id:eid("source",i)}}).collect();
    let source_members=(0..n).map(|i|did(100+i)).collect::<Vec<_>>();
    let graph=DocumentGraphV2{schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,source_omissions:vec![],
        layers:vec![layer()],materials:vec![],groups:vec![DocumentGroupV2{id:did(2),name:"Large group".into(),members:source_members.clone()}],
        definitions:vec![],objects,instances:vec![]};
    let mut s=KernelSessionV2::new("large root group").unwrap();
    s.import_document_atomic_at(0,graph,entities).unwrap();
    let before=s.body(&eid("source",0)).unwrap().clone();
    let mut invalid=targets(n);invalid.push(json!({"kind":"entity","id":eid("source",n)}));
    assert!(s.execute(command(json!({"type":"transform_batch","targets":invalid,"transform":move_op()}))).is_err());
    assert_eq!(s.revision(),1);assert_eq!(s.body(&eid("source",0)).unwrap(),&before);
    let ids=targets(n);
    edit(&mut s,json!({"type":"transform_batch","targets":ids,"transform":move_op()}));
    for i in 0..n {let b=s.body(&eid("source",i)).unwrap();assert_eq!(b.placement.frame().origin,pos(i)+Vec3::new(4.,6.,2.));}
    undo(&mut s);assert_eq!(s.body(&eid("source",0)).unwrap(),&before);redo(&mut s);
    edit(&mut s,json!({"type":"transform_batch","targets":ids,"transform":{"kind":"rotate","world_pivot":{"x":0.,"y":0.,"z":0.},"world_axis":{"x":0.,"y":0.,"z":1.},"quarter_turns":1}}));
    edit(&mut s,json!({"type":"transform_batch","targets":ids,"transform":{"kind":"scale","world_pivot":{"x":0.,"y":0.,"z":0.},"factors":{"x":2.,"y":2.,"z":2.}}}));
    let source=s.body(&eid("source",0)).unwrap().clone();assert_eq!(measure(&source).unwrap().volume,8.);
    let mut bad_copies=copies(n,true);bad_copies[n-1]["destination"]["entity_id"]=json!(eid("copy",0));
    let rev=s.revision();let history=s.history_depths();
    assert!(s.execute(command(json!({"type":"copy_batch","copies":bad_copies,"transform":move_op()}))).is_err());
    assert_eq!(s.revision(),rev);assert_eq!(s.history_depths(),history);assert_eq!(s.entities().count(),n+1);
    edit(&mut s,json!({"type":"copy_batch","copies":copies(n,true),"transform":move_op()}));
    assert_eq!(s.entities().count(),2*n+1);assert_eq!(s.body(&eid("source",0)).unwrap(),&source);
    let g=s.document_graph().unwrap();assert_eq!(g.groups.len(),2);assert_eq!(g.groups[0].members,source_members);
    assert_eq!(g.groups[1].members,(0..n).map(|i|did(50_000+i)).collect::<Vec<_>>());
    for i in 0..n {let a=s.body(&eid("source",i)).unwrap();let b=s.body(&eid("copy",i)).unwrap();
        assert_eq!(a.placement.frame().origin+Vec3::new(4.,6.,2.),b.placement.frame().origin);assert_ne!(a.vertices[0].id,b.vertices[0].id);}
    undo(&mut s);assert_eq!(s.entities().count(),n+1);redo(&mut s);assert_eq!(s.entities().count(),2*n+1);
    edit(&mut s,json!({"type":"remove_batch","targets":ids}));
    assert_eq!(s.entities().count(),n+1);assert!(s.body(&eid("source",0)).is_err());
    assert!(s.body(&eid("source",n)).is_ok());assert!(s.body(&eid("copy",n-1)).is_ok());
    undo(&mut s);assert_eq!(s.entities().count(),2*n+1);redo(&mut s);assert_eq!(s.entities().count(),n+1);
    let raw=s.export_checkpoint_json().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("cold",&raw).unwrap();
    assert_eq!(cold.revision(),s.revision());assert_eq!(cold.history_depths(),s.history_depths());
    assert_eq!(cold.document_graph(),s.document_graph());assert_eq!(cold.entities().collect::<Vec<_>>(),s.entities().collect::<Vec<_>>());
}

#[test]
fn actual_ten_thousand_native_boxes_move_and_remove_atomically(){
    let n=10_000;
    let t=Instant::now();let mut s=KernelSessionV2::new("10000 independent native boxes").unwrap();
    s.import_entities_atomic_at(0,(0..n).map(|i|KernelEntityV2::Body{body:box_at(i)}).collect()).unwrap();
    println!("10000 exact boxes import {:?}",t.elapsed());
    let t=Instant::now();let ids=targets(n);
    edit(&mut s,json!({"type":"transform_batch","targets":ids,"transform":move_op()}));
    println!("10000 exact boxes one move {:?}",t.elapsed());
    assert_eq!(s.entities().count(),n);
    for i in 0..n{let b=s.body(&eid("source",i)).unwrap();assert_eq!(b.placement.frame().origin,pos(i)+Vec3::new(4.,6.,2.));}
    undo(&mut s);assert_eq!(s.body(&eid("source",n-1)).unwrap().placement.frame().origin,pos(n-1));
    redo(&mut s);assert_eq!(s.body(&eid("source",n-1)).unwrap().placement.frame().origin,pos(n-1)+Vec3::new(4.,6.,2.));
    let t=Instant::now();edit(&mut s,json!({"type":"remove_batch","targets":ids}));
    println!("10000 exact boxes one remove {:?}",t.elapsed());
    assert_eq!(s.entities().count(),0);undo(&mut s);assert_eq!(s.entities().count(),n);redo(&mut s);assert_eq!(s.entities().count(),0);
}

#[test]
fn direct_copy_exceeds_array_output_budget_but_keeps_real_root_and_array_bounds(){
    let n=5000;assert!(n>MAX_BATCH_OUTPUTS);
    let mut s=KernelSessionV2::new("large root copy").unwrap();
    s.import_entities_atomic_at(0,(0..n).map(|i|KernelEntityV2::Point{id:eid("source",i),point:pos(i)}).collect()).unwrap();
    edit(&mut s,json!({"type":"copy_batch","copies":copies(n,false),"transform":move_op()}));
    assert_eq!(s.entities().count(),n*2);undo(&mut s);assert_eq!(s.entities().count(),n);redo(&mut s);assert_eq!(s.entities().count(),n*2);
    let rev=s.revision();
    let oversized=targets(MAX_ROOT_BATCH_TARGETS+1);
    assert!(serde_json::from_value::<KernelCommandV2>(json!({"type":"remove_batch","targets":oversized})).is_err());
    let arr_out=(0..=MAX_BATCH_OUTPUTS).map(|i|json!({"kind":"entity","entity_id":eid("array",i),"object_id":null})).collect::<Vec<_>>();
    assert!(serde_json::from_value::<KernelCommandV2>(json!({"type":"array_batch","targets":targets(1),
        "pattern":{"kind":"linear","world_step":{"x":2.,"y":0.,"z":0.},"copies":MAX_BATCH_OUTPUTS+1},"outputs":arr_out})).is_err());
    assert_eq!(s.revision(),rev);
    assert_eq!(s.entities().map(|(id,_)|id).collect::<BTreeSet<_>>().len(),n*2);
}
#[test]
fn repeated_copy_source_retains_real_fanout_work_and_small_repeat_semantics(){
    use tomo_nurbs::brep::v2::session::session_batch_types::MAX_BATCH_WORK;
    let body=box_at(0);
    let count=MAX_BATCH_WORK/(1+body.shells.len()+body.faces.len()+body.loops.len()+body.coedges.len()+body.edges.len()+body.vertices.len())+1;
    assert!(count<MAX_ROOT_BATCH_TARGETS);
    let mut s=KernelSessionV2::new("repeated source fanout").unwrap();
    s.import_bodies_atomic_at(0,vec![body.clone()]).unwrap();
    let many=(0..count).map(|i|json!({"source":{"kind":"entity","id":eid("source",0)},
        "destination":{"kind":"entity","entity_id":eid("copy",i),"object_id":null}})).collect::<Vec<_>>();
    let before=s.export_checkpoint_json().unwrap();
    let error=s.execute(command(json!({"type":"copy_batch","copies":many,"transform":move_op()}))).unwrap_err();
    assert!(error.to_string().contains("batch geometry work budget"));
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
    edit(&mut s,json!({"type":"copy_batch","copies":many[..2],"transform":move_op()}));
    assert_eq!(s.entities().count(),3);assert_eq!(s.body(&eid("source",0)).unwrap(),&body);
    undo(&mut s);assert_eq!(s.entities().count(),1);redo(&mut s);assert_eq!(s.entities().count(),3);
}

#[test]
fn full_authored_document_rejects_copy_before_materializing_and_can_reuse_unconsumed_id(){
    let n=MAX_ROOT_BATCH_TARGETS;
    let entities=(0..n).map(|i|KernelEntityV2::Point{id:eid("source",i),point:pos(i)}).collect::<Vec<_>>();
    let objects=(0..n).map(|i|DocumentObjectV2{id:did(100+i),name:String::new(),owner:DocumentOwnerV2::Model,
        mode:DocumentObjectModeV2::Normal,layer:did(1),material:None,material_source:DocumentMaterialSourceV2::Layer,
        geometry:DocumentGeometryV2::SessionEntity{id:eid("source",i)}}).collect();
    let graph=DocumentGraphV2{schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,source_omissions:vec![],
        layers:vec![layer()],materials:vec![],groups:vec![],definitions:vec![],objects,instances:vec![]};
    let mut s=KernelSessionV2::new("full authored root capacity").unwrap();
    s.import_document_atomic_at(0,graph,entities).unwrap();
    let request=json!({"type":"copy_batch","copies":copies(1,true),"transform":move_op()});
    let error=s.execute(command(request.clone())).unwrap_err();
    assert!(error.to_string().contains("copy would exceed the authored document root capacity"));
    assert_eq!(s.revision(),1);assert_eq!(s.entities().count(),n);
    assert_eq!(s.history_depths(),(1,0));assert!(s.entity(&eid("copy",0)).is_none());
    edit(&mut s,json!({"type":"remove_batch","targets":[{"kind":"entity","id":eid("source",1)}]}));
    edit(&mut s,request);assert_eq!(s.entities().count(),n);assert!(s.entity(&eid("copy",0)).is_some());
}