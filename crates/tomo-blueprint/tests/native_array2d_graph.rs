use tomo_blueprint::{evaluator::brep_v2_bridge::{evaluate_exact_bake_pins,evaluate_exact_preview_batch,ExactBakePin,ExactOutputPin}, BlueprintGraph,NodeInstance,PinValue,Wire};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{command::{EntityIdV2,KernelCommandV2},measure::measure,session::KernelSessionV2,BodyId};

fn n(id:&str,kind:&str,params:&[(&str,PinValue)])->NodeInstance{
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:params.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}
}
fn w(a:&str,p:&str,b:&str,q:&str)->Wire{Wire{id:format!("{a}.{p}/{b}.{q}"),from_node:a.into(),from_pin:p.into(),to_node:b.into(),to_pin:q.into()}}
fn graph(nx:i64,ny:i64,steps:Vec3,merge:bool)->BlueprintGraph{
    BlueprintGraph{version:"1".into(),name:"native legacy Array2D".into(),description:String::new(),
    nodes:vec![n("source","solid.box",&[("width",PinValue::Float(2.)),("depth",PinValue::Float(1.)),("height",PinValue::Float(3.)),("center",PinValue::Vec3(Vec3::new(0.15,0.23,0.75)))]),
    n("array","list.array_2d",&[("count_x",PinValue::Int(nx)),("count_y",PinValue::Int(ny)),("step_x",PinValue::Float(steps.x)),("step_y",PinValue::Float(steps.y)),("step_z",PinValue::Float(steps.z)),("merge",PinValue::Bool(merge))])],
    wires:vec![w("source","geometry","array","geometry")]}
}
fn pin(node:&str,port:&str,body:&str)->ExactOutputPin{ExactOutputPin{node:node.into(),port:port.into(),body:BodyId(body.into())}}
#[test]
fn legacy_array_list_two_twelve_and_twentyfour_native_boxes_x_fastest_with_decimal_steps(){
 for (nx,ny) in [(2,1),(6,2),(6,4)] {
  let step=Vec3::new(3.6,0.15,3.2);let g=graph(nx,ny,step,false);
  let p=evaluate_exact_preview_batch(&g,&[pin("array","geometry","empty"),pin("array","list","list")]).unwrap();
  assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.groups.len(),2);
  assert!(p.groups[0].members.is_empty());assert_eq!(p.groups[1].members.len(),(nx*ny) as usize);
  assert!(p.groups[1].aliases.is_empty());assert_eq!(p.bodies.len(),(nx*ny) as usize);
  for (i,b) in p.bodies.iter().enumerate(){
      let ix=(i as i64 % nx) as f64;let iy=(i as i64 / nx) as f64;
      let expected=Vec3::new(0.15,0.23,0.75)+Vec3::new(ix*step.x,iy*step.y,iy*step.z);
      let m=measure(b).unwrap();assert!(m.centroid.distance(expected)<1e-8);assert!((m.volume-6.).abs()<1e-9);
  }
 }
}
#[test]
fn native_zero_count_empty_and_zero_steps_retain_distinct_ordered_body_ids(){
 for (nx,ny) in [(0,4),(4,0)]{
  let p=evaluate_exact_preview_batch(&graph(nx,ny,Vec3::zero(),true),&[pin("array","list","list")]).unwrap();
  assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert!(p.bodies.is_empty());assert!(p.groups[0].members.is_empty());
 }
 let g=graph(2,3,Vec3::zero(),true);let p=evaluate_exact_preview_batch(&g,&[pin("array","list","list")]).unwrap();
 assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),6);
 let ids:std::collections::HashSet<_>=p.bodies.iter().map(|b|&b.id).collect();assert_eq!(ids.len(),6);
 for b in &p.bodies{assert!(measure(b).unwrap().centroid.distance(Vec3::new(0.15,0.23,0.75))<1e-9);}
}
#[test]
fn evaluated_merge_aliases_two_native_sinks_once_and_only_one_atomic_bake(){
 let mut g=graph(2,2,Vec3::new(3.6,1.5,3.2),false);
 g.nodes.push(n("toggle","input.bool_toggle",&[("value",PinValue::Bool(true))]));
 g.wires.push(w("toggle","value","array","merge"));
 let p=evaluate_exact_preview_batch(&g,&[pin("array","geometry","g"),pin("array","list","l")]).unwrap();
 assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),4);assert_eq!(p.groups.len(),2);
 assert_eq!(p.groups[0].aliases,vec!["geometry","list"]);assert_eq!(p.groups[1].alias_of,Some(BodyId("g".into())));
 assert!(p.groups[1].members.is_empty());
 let ids:Vec<_>=(0..4).map(|i|BodyId(format!("b:{i}"))).collect();
 let pins:Vec<_>=ids.iter().enumerate().map(|(i,id)|ExactBakePin{node:"array",port:"list",body:id,item:Some(i)}).collect();
 let baked=evaluate_exact_bake_pins(&g,&pins).unwrap();assert_eq!(baked.len(),4);
 let mut doc=KernelSessionV2::new("native Array2D").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
 let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
 for b in baked{assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),&b);}
 cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
 cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.entities().count(),4);
 let dup=BodyId("duplicate".into());let mut invalid=pins;invalid.push(ExactBakePin{node:"array",port:"geometry",body:&dup,item:Some(0)});
 assert!(evaluate_exact_bake_pins(&g,&invalid).is_err());
}
#[test]
fn native_array2d_list_can_feed_a_matched_move_without_flattening(){
 let mut g=graph(2,1,Vec3::new(4.,0.,0.),false);
 g.nodes.push(n("move","transform.move",&[("offset",PinValue::Vec3(Vec3::new(0.,3.,0.)))]));
 g.wires.push(w("array","list","move","geometry"));
 let p=evaluate_exact_preview_batch(&g,&[pin("move","geometry","moved")]).unwrap();
 assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),2);
 for (i,b) in p.bodies.iter().enumerate(){assert!(measure(b).unwrap().centroid.distance(Vec3::new(0.15+4.*i as f64,3.23,0.75))<1e-8);}
}
