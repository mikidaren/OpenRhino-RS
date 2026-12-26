use super::*;
use crate::brep::v2::session_document::{
    DocumentGeometryV2,DocumentGraphSchemaV2,DocumentGroupV2,DocumentIdV2,DocumentLayerV2,
    DocumentMaterialSourceV2,DocumentObjectModeV2,DocumentObjectV2,DocumentOwnerV2,
};
use serde_json::{json,Value};
use tomo_geom::Plane;

fn box_body(name:&str,origin:Vec3,radians:f64)->BrepBodyV2 {
    let (sin,cos)=radians.sin_cos();
    primitives::create_box(BodyId(name.into()),RigidPlacement::try_from(Plane {
        origin,x_axis:Vec3::new(cos,sin,0.),y_axis:Vec3::new(-sin,cos,0.),normal:Vec3::unit_z()
    }).unwrap(),4.,3.,2.).unwrap()
}
fn vertical(body:&BrepBodyV2)->Vec<EdgeId>{
    body.edges.iter().filter_map(|e| match &e.curve {
        Curve3D::Line {start,end} if start.x==end.x&&start.y==end.y&&start.z!=end.z=>Some(e.id.clone()),
        _=>None,
    }).collect()
}
fn top_ring(body:&BrepBodyV2)->Vec<EdgeId>{
    let z=body.vertices.iter().map(|v|v.position.z).fold(f64::NEG_INFINITY,f64::max);
    body.edges.iter().filter_map(|e|match &e.curve{
        Curve3D::Line{start,end} if start.z==z&&end.z==z=>Some(e.id.clone()),
        _=>None,
    }).collect()
}
fn command(fillet:bool,bodies:&[(&BrepBodyV2,Vec<EdgeId>)])->(KernelCommandV2,Value){
    let members=bodies.iter().flat_map(|(b,edges)|edges.iter().enumerate().map(move |(i,edge)|{
        let mut m=json!({"target":{"body":b.id,"edge":edge},"new_face":format!("feature-{i}")});
        m[if fillet{"radius"}else{"distance"}]=json!(0.2);m
    })).collect::<Vec<_>>();
    let wire=json!({"type":if fillet{"fillet_edges"}else{"chamfer_edges"},"members":members});
    let cmd=serde_json::from_value::<KernelCommandV2>(wire.clone()).unwrap();
    assert!(cmd.is_mutating());assert_eq!(serde_json::to_value(&cmd).unwrap(),wire);
    (cmd,wire)
}
fn clear_scene(bodies:Vec<BrepBodyV2>)->KernelSessionV2{
    let mut s=KernelSessionV2::new("edge-batch").unwrap();
    s.import_bodies_atomic_at(0,bodies).unwrap();s
}
fn doc_id(n:u64)->DocumentIdV2 {
    DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"))
}
fn authored_scene(bodies:Vec<BrepBodyV2>,lock_second:bool)->KernelSessionV2{
    let objects=bodies.iter().enumerate().map(|(i,b)|DocumentObjectV2 {
        id:doc_id(10+i as u64),name:b.id.0.clone(),owner:DocumentOwnerV2::Model,
        mode:if i==1&&lock_second{DocumentObjectModeV2::Locked}else{DocumentObjectModeV2::Normal},
        layer:doc_id(1),material:None,material_source:DocumentMaterialSourceV2::Layer,
        geometry:DocumentGeometryV2::SessionEntity{id:EntityIdV2::from(&b.id)},
    }).collect::<Vec<_>>();
    let graph=DocumentGraphV2{
        schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,source_omissions:vec![],
        layers:vec![DocumentLayerV2 {
            id:doc_id(1),name:"Custom facade".into(),parent:None,material:None,
            color:[124,132,187,255],plot_color:[0;4],plot_weight_mm:0.25,
            visible:true,locked:false,expanded:true
        }],materials:vec![],definitions:vec![],instances:vec![],
        groups:vec![DocumentGroupV2{id:doc_id(2),name:"Assembly".into(),members:objects.iter().map(|r|r.id.clone()).collect()}],objects,
    };
    let mut s=KernelSessionV2::new("authored-edge-batch").unwrap();
    s.import_document_atomic_at(0,graph,bodies.into_iter().map(|body|KernelEntityV2::Body{body}).collect()).unwrap();s
}

fn verify(mut s:KernelSessionV2,cmd:KernelCommandV2,wire:Value,expected:Vec<BrepBodyV2>){
    let revision=s.revision();
    let initial=s.export_checkpoint_json().unwrap();
    let graph=s.document_graph().cloned();
    let expected_ids=expected.iter().map(|body|EntityIdV2::from(&body.id)).collect::<BTreeSet<_>>();
    let stage=|s:&mut KernelSessionV2|{
        let reply=s.execute(KernelCommandV2::Preview{owner:"native-edge-batch".into(),base_revision:s.revision(),edit:Box::new(cmd.clone())})
            .unwrap_or_else(|e|panic!("{wire}: {e}"));
        let KernelOutputV2::Preview{lease,change}=reply.output else{panic!("expected native staged feature batch")};
        assert_eq!(reply.base_revision,reply.revision);
        assert_eq!(change.upserted.iter().cloned().collect::<BTreeSet<_>>(),expected_ids);
        assert!(change.removed.is_empty());assert!(!change.topology.created.is_empty());
        assert_eq!(change.topology.preserved.iter().map(|p|p.from.body.clone()).collect::<BTreeSet<_>>(),
            expected.iter().map(|body|body.id.clone()).collect());
        (lease,change)
    };
    let (cancel,_)=stage(&mut s);
    s.execute(KernelCommandV2::CancelPreview{lease:cancel}).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(),initial);
    let (lease,change)=stage(&mut s);
    let mut edits=Vec::new();
    for original in &expected{
        let id=EntityIdV2::from(&original.id);
        assert_eq!(s.body(&id).unwrap(),original);
        let draft=s.preview_entity(&lease,&id).unwrap().unwrap().body().unwrap().clone();
        assert_eq!(draft.id,original.id);assert_eq!(draft.placement,original.placement);
        validate::validate(&draft,GEOMETRY_TOLERANCE).unwrap();
        assert!(draft.faces.len()>original.faces.len());
        assert!(measure::measure(&draft).unwrap().volume<measure::measure(original).unwrap().volume);
        edits.push(draft);
    }
    assert_eq!(s.export_checkpoint_json().unwrap(),initial);
    let commit=s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
    assert_eq!(commit.revision,revision+1);assert_eq!(commit.output,KernelOutputV2::Edited{change});
    assert_eq!(s.document_graph(),graph.as_ref());
    for edited in &edits{assert_eq!(s.body(&EntityIdV2::from(&edited.id)).unwrap(),edited);}
    let checkpoint=s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold-feature",&checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(),checkpoint);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    for original in &expected{assert_eq!(cold.body(&EntityIdV2::from(&original.id)).unwrap(),original);}
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    for edited in &edits{assert_eq!(cold.body(&EntityIdV2::from(&edited.id)).unwrap(),edited);}
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    let (rebranch,_)=stage(&mut cold);
    cold.execute(KernelCommandV2::CommitPreview{lease:rebranch}).unwrap();
    for edited in &edits{
        let current=cold.body(&EntityIdV2::from(&edited.id)).unwrap();
        validate::validate(current,GEOMETRY_TOLERANCE).unwrap();
        // A second branch is valid; retired native handles are never recycled.
        let original=expected.iter().find(|b|b.id==edited.id).unwrap();
        let old_minted=topology_refs(edited).difference(&topology_refs(original)).cloned().collect::<BTreeSet<_>>();
        assert!(topology_refs(current).is_disjoint(&old_minted));
    }
    let rebranched=cold.export_checkpoint_json().unwrap();
    assert_eq!(KernelSessionV2::import_checkpoint_json("cold-rebranch",&rebranched).unwrap()
        .export_checkpoint_json().unwrap(),rebranched);
}

#[test]
fn four_vertical_edges_on_decimal_box_chamfer_atomic_lifecycle(){
    let b=box_body("wall",Vec3::new(0.15,0.23,0.),0.);
    let edges=vertical(&b);assert_eq!(edges.len(),4);
    let (cmd,wire)=command(false,&[(&b,edges)]);
    verify(clear_scene(vec![b.clone()]),cmd,wire,vec![b]);
}
#[test]
fn four_vertical_edges_on_decimal_box_fillet_atomic_lifecycle(){
    let b=box_body("wall",Vec3::new(0.15,0.23,0.),0.);
    let edges=vertical(&b);assert_eq!(edges.len(),4);
    let (cmd,wire)=command(true,&[(&b,edges)]);
    verify(clear_scene(vec![b.clone()]),cmd,wire,vec![b]);
}
#[test]
fn authored_multi_body_chamfer_with_rotated_30_degree_body_is_atomic(){
    let a=box_body("wall",Vec3::new(0.15,0.23,0.),0.);
    let b=box_body("column",Vec3::new(10.,0.23,1.),std::f64::consts::PI/6.);
    let (cmd,wire)=command(false,&[(&a,vertical(&a)),(&b,vertical(&b))]);
    verify(authored_scene(vec![a.clone(),b.clone()],false),cmd,wire,vec![a,b]);
}
#[test]
fn authored_multi_body_fillet_with_rotated_30_degree_body_is_atomic(){
    let a=box_body("wall",Vec3::new(0.15,0.23,0.),0.);
    let b=box_body("column",Vec3::new(10.,0.23,1.),std::f64::consts::PI/6.);
    let (cmd,wire)=command(true,&[(&a,vertical(&a)),(&b,vertical(&b))]);
    verify(authored_scene(vec![a.clone(),b.clone()],false),cmd,wire,vec![a,b]);
}
#[test]
fn top_edge_chamfer_ring_is_one_transaction(){
    let b=box_body("rim",Vec3::new(0.,0.,0.),0.);
    let edges=top_ring(&b);assert_eq!(edges.len(),4);
    let (cmd,wire)=command(false,&[(&b,edges)]);
    verify(clear_scene(vec![b.clone()]),cmd,wire,vec![b]);
}
#[test]
fn top_edge_fillet_ring_is_one_transaction(){
    let b=box_body("rim",Vec3::new(0.,0.,0.),0.);
    let edges=top_ring(&b);assert_eq!(edges.len(),4);
    let (cmd,wire)=command(true,&[(&b,edges)]);
    verify(clear_scene(vec![b.clone()]),cmd,wire,vec![b]);
}
#[test]
fn locked_second_body_leaves_entire_batch_unmodified(){
    let a=box_body("a",Vec3::new(0.,0.,0.),0.);
    let b=box_body("b",Vec3::new(10.,0.,0.),0.);
    let (cmd,_)=command(false,&[(&a,vertical(&a)),(&b,vertical(&b))]);
    let mut s=authored_scene(vec![a,b],true);let before=s.export_checkpoint_json().unwrap();
    assert!(s.execute(cmd).is_err());assert_eq!(s.export_checkpoint_json().unwrap(),before);
}
#[test]
fn invalid_late_edge_cannot_partially_commit_earlier_edits(){
    let a=box_body("a",Vec3::new(0.,0.,0.),0.);
    let b=box_body("b",Vec3::new(10.,0.,0.),0.);
    let (cmd,_)=command(true,&[(&a,vertical(&a)),(&b,vec![EdgeId("retired-foreign-edge".into())])]);
    let mut s=clear_scene(vec![a,b]);let before=s.export_checkpoint_json().unwrap();
    assert!(s.execute(cmd).is_err());assert_eq!(s.export_checkpoint_json().unwrap(),before);
}
