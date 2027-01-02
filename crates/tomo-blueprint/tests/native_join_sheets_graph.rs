//! P1-4 native Join/Sew/CreateSolid graph acceptance. Each face is an
//! independently authored planar B-Rep, not a mesh or extracted display face.
use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,
    evaluator::brep_v2_bridge::{evaluate_exact_preview_batch,evaluate_exact_bake_pins,ExactBakePin,ExactOutputPin}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    BodyId,BrepBodyV2,ShellKind,validate,
    command::{EntityIdV2,KernelCommandV2,KernelEntityV2},
    session::KernelSessionV2,
    workbench_quantities::{metrics,Matrix,Quantity},
};
const IDENTITY:Matrix=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];

fn node(id:&str,kind:&str,params:&[(&str,PinValue)])->NodeInstance{
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.,0.],label:None,
        params:params.iter().map(|(k,v)|(k.to_string(),v.clone())).collect()}
}
fn wire(a:&str,p:&str,b:&str,q:&str)->Wire{
    Wire{id:format!("{a}.{p}>{b}.{q}"),from_node:a.into(),from_pin:p.into(),to_node:b.into(),to_pin:q.into()}
}
fn panel_graph(faces:&[usize],require_closed:bool,cap:bool)->BlueprintGraph{
    // 2 x 3 x 4 box, six actual individually authored rectangles.
    let panels=[
      (Vec3::new(1.,1.5,0.),2.,3.,None),
      (Vec3::new(1.,1.5,4.),2.,3.,None),
      (Vec3::new(1.,0.,2.),2.,4.,Some(Vec3::unit_x())),
      (Vec3::new(1.,3.,2.),2.,4.,Some(Vec3::unit_x())),
      (Vec3::new(0.,1.5,2.),4.,3.,Some(Vec3::unit_y())),
      (Vec3::new(2.,1.5,2.),4.,3.,Some(Vec3::unit_y())),
    ];
    let mut nodes=Vec::new();let mut wires=Vec::new();
    for (i,&face) in faces.iter().enumerate(){
        let (center,width,depth,axis)=panels[face];let p=format!("panel-{i}");
        nodes.push(node(&p,"solid.plane",&[("center",PinValue::Vec3(center)),("width",PinValue::Float(width)),("depth",PinValue::Float(depth))]));
        let mut source=p.clone();
        if let Some(axis)=axis{
            source=format!("rotate-{i}");
            nodes.push(node(&source,"transform.rotate_axis",&[("origin",PinValue::Vec3(center)),("axis",PinValue::Vec3(axis)),("angle_deg",PinValue::Float(90.))]));
            wires.push(wire(&p,"geometry",&source,"geometry"));
        }
        wires.push(wire(&source,"geometry","collect",&format!("g{i}")));
    }
    nodes.push(node("collect","list.collect_geometry",&[]));
    nodes.push(node("join","solid.join_sheets",&[("require_closed",PinValue::Bool(require_closed))]));
    wires.push(wire("collect","list","join","geometry"));
    if cap{nodes.push(node("cap","solid.cap_holes",&[]));wires.push(wire("join","geometry","cap","geometry"));}
    BlueprintGraph{version:"1".into(),name:"Independent native planar panels".into(),description:String::new(),nodes,wires}
}
fn pin(node:&str)->ExactOutputPin{
    ExactOutputPin{node:node.into(),port:"geometry".into(),body:BodyId(format!("preview-{node}"))}
}
fn quantity(b:&BrepBodyV2)->(Quantity,Quantity){
    let p=b.placement.frame();let world=[[p.x_axis.x,p.y_axis.x,p.normal.x,p.origin.x],
      [p.x_axis.y,p.y_axis.y,p.normal.y,p.origin.y],[p.x_axis.z,p.y_axis.z,p.normal.z,p.origin.z],[0.,0.,0.,1.]];
    let q=metrics(&KernelEntityV2::Body{body:b.clone()},world,IDENTITY,None);(q.area_m2,q.volume_m3)
}
fn scalar(q:Quantity,expected:f64){
    match q {
        Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>assert!((value-expected).abs()<1e-8,"{value} != {expected}"),
        Quantity::CertifiedInterval{lower,upper}=>assert!(lower<=expected&&upper>=expected&&upper-lower<1e-7,"{lower}..{upper}"),
        _=>panic!("real native quantity unavailable: {q:?}"),
    }
}
fn assert_open(b:&BrepBodyV2,faces:usize,boundary:usize,area:f64){
    validate::validate(b,1e-9).unwrap();
    assert_eq!(b.faces.len(),faces);
    assert_eq!(b.shells.len(),1);assert_eq!(b.shells[0].kind,ShellKind::Open);
    assert_eq!(b.coedges.iter().filter(|c|c.twin.is_none()).count(),boundary);
    let(a,v)=quantity(b);scalar(a,area);assert!(matches!(v,Quantity::NotApplicable));
}
fn assert_closed(b:&BrepBodyV2){
    validate::validate(b,1e-9).unwrap();assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(8,12,6));
    assert!(b.coedges.iter().all(|c|c.twin.is_some()));let(a,v)=quantity(b);scalar(a,52.);scalar(v,24.);
}
fn bake_cold(g:&BlueprintGraph,node:&str){
    let preview=evaluate_exact_preview_batch(g,&[pin(node)]).unwrap();assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
    assert_eq!(preview.bodies.len(),1);
    // A one-member native group is explicitly selected, just as Boolean and
    // other native list paths; never publish a guessed first member.
    let id=&preview.bodies[0].id;
    assert_eq!(preview.groups[0].members.as_slice(),std::slice::from_ref(id));
    let bodies=evaluate_exact_bake_pins(g,&[ExactBakePin{node,port:"geometry",body:id,item:Some(0)}]).unwrap();
    assert_eq!(bodies,preview.bodies);
    let mut doc=KernelSessionV2::new("join-bake").unwrap();doc.import_bodies_atomic_at(0,bodies.clone()).unwrap();
    assert_eq!(doc.history_depths(),(1,0));let archive=doc.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("join-cold",&archive).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.body(&EntityIdV2::from(id)).unwrap(),&bodies[0]);
}
#[test]
fn three_independent_connected_planes_are_an_open_shell_not_a_fake_solid(){
    let g=panel_graph(&[0,2,4],false,false);let p=evaluate_exact_preview_batch(&g,&[pin("join")]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),1);
    assert_open(&p.bodies[0],3,6,26.);bake_cold(&g,"join");
}
#[test]
fn five_independent_panels_have_one_actual_planar_hole_then_existing_cap_closes_it(){
    let g=panel_graph(&[0,2,3,4,5],false,true);
    let p=evaluate_exact_preview_batch(&g,&[pin("join"),pin("cap")]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),2);
    assert_open(&p.bodies[0],5,4,46.);assert_closed(&p.bodies[1]);bake_cold(&g,"cap");
}
#[test]
fn six_unordered_independent_faces_create_one_actual_closed_brep(){
    let g=panel_graph(&[2,0,4,1,5,3],true,false);let p=evaluate_exact_preview_batch(&g,&[pin("join")]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),1);
    assert_closed(&p.bodies[0]);bake_cold(&g,"join");
}
#[test]
fn strict_create_solid_reports_open_shell_without_invented_cap(){
    let g=panel_graph(&[0,2,3,4,5],true,false);
    let p=evaluate_exact_preview_batch(&g,&[pin("join")]).unwrap();
    assert!(p.bodies.is_empty());assert_eq!(p.diagnostics.len(),1);
    assert!(p.diagnostics[0].message.to_lowercase().contains("open shell"),"{:?}",p.diagnostics);
}
#[test]
fn duplicate_or_disconnected_faces_are_diagnosed_without_partial_geometry(){
    let duplicate=panel_graph(&[0,0],false,false);
    let mut disconnected=panel_graph(&[0,1],false,false);
    disconnected.nodes.iter_mut().find(|n|n.id=="panel-1").unwrap().params.insert("center".into(),PinValue::Vec3(Vec3::new(1.,1.5,20.)));
    for g in [duplicate,disconnected]{
        let p=evaluate_exact_preview_batch(&g,&[pin("join")]).unwrap();
        assert!(p.bodies.is_empty());assert_eq!(p.diagnostics.len(),1);
    }
}

fn divided_facade(faces:&[usize],pair:[usize;2],require_closed:bool)->BlueprintGraph{
    let mut g=panel_graph(faces,require_closed,false);
    for (i,x) in [(pair[0],0.5),(pair[1],1.5)] {
        let center=PinValue::Vec3(Vec3::new(x,0.,2.));
        let panel=g.nodes.iter_mut().find(|n|n.id==format!("panel-{i}")).unwrap();
        panel.params.insert("center".into(),center.clone());
        panel.params.insert("width".into(),PinValue::Float(1.));
        g.nodes.iter_mut().find(|n|n.id==format!("rotate-{i}")).unwrap().params.insert("origin".into(),center);
    }
    g
}
#[test]
fn open_slab_two_facade_halves_split_the_long_boundary_without_retriangulation(){
    let g=divided_facade(&[0,2,2],[1,2],false);
    let p=evaluate_exact_preview_batch(&g,&[pin("join")]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    assert_eq!(p.bodies.len(),1);assert_open(&p.bodies[0],3,7,14.);
    assert_eq!((p.bodies[0].vertices.len(),p.bodies[0].edges.len()),(8,10));
    bake_cold(&g,"join");
}
#[test]
fn a_closed_room_with_two_facade_panels_and_unsplit_slabs_is_watertight(){
    let g=divided_facade(&[0,1,2,2,3,4,5],[2,3],true);
    let p=evaluate_exact_preview_batch(&g,&[pin("join")]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    let b=&p.bodies[0];validate::validate(b,1e-9).unwrap();
    assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len(),b.coedges.len()),(10,15,7,30));
    assert!(b.coedges.iter().all(|c|c.twin.is_some()));let(a,v)=quantity(b);scalar(a,52.);scalar(v,24.);
    bake_cold(&g,"join");
}
