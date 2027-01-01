use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,
 evaluator::brep_v2_bridge::{evaluate_exact_preview_batch,ExactOutputPin,ExactPreviewVisualValue,evaluate_exact_bake_pins,ExactBakePin}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::BodyId;
fn n(id:&str,kind:&str,params:&[(&str,PinValue)])->NodeInstance{
 NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],label:None,params:params.iter().map(|(k,v)|((*k).into(),v.clone())).collect()}
}
fn w(a:&str,x:&str,b:&str,y:&str)->Wire{Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}}
fn f(v:f64)->PinValue{PinValue::Float(v)}
fn i(v:i64)->PinValue{PinValue::Int(v)}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn grid_graph()->BlueprintGraph{
 let nodes=vec![
  n("nu","input.int_slider",&[("value",i(3))]),n("nv","input.int_slider",&[("value",i(3))]),
  n("grid","physics.grid_mesh",&[("corner_00",v(0.,0.,4.)),("corner_10",v(4.,0.,4.)),("corner_11",v(4.,4.,4.)),("corner_01",v(0.,4.,4.))]),
  n("top","physics.mesh_topology",&[]),n("anchor","physics.anchor",&[]),
  n("spring","physics.spring",&[("stiffness",f(8.))]),
  n("load","physics.load",&[("force",v(0.,0.,-0.1))]),
  n("hinge","physics.hinge",&[("rest_angles",PinValue::FloatList(vec![0.])),("stiffness",f(1.))]),
  n("goals","physics.merge_goals",&[]),
  n("solve","physics.solve",&[("max_iterations",i(1200))]),n("view","physics.mesh_display",&[]),
 ];
 let wires=vec![w("nu","value","grid","count_u"),w("nv","value","grid","count_v"),w("grid","points","top","points"),w("grid","faces","top","faces"),
  w("top","boundary_indices","anchor","indices"),w("top","edges_a","spring","a"),w("top","edges_b","spring","b"),
  w("top","particle_indices","load","indices"),w("top","hinge_a","hinge","a"),w("top","hinge_b","hinge","b"),w("top","hinge_c","hinge","c"),w("top","hinge_d","hinge","d"),
  w("anchor","goals","goals","a"),w("spring","goals","goals","b"),w("load","goals","goals","c"),w("hinge","goals","goals","d"),
  w("goals","goals","solve","goals"),w("top","points","solve","points"),w("solve","points","view","points"),w("top","faces","view","faces")];
 BlueprintGraph{version:"1".into(),name:"Parametric native hinged canopy".into(),description:String::new(),nodes,wires}
}
fn preview(g:&BlueprintGraph)->tomo_blueprint::evaluator::brep_v2_bridge::ExactPreviewBatch{
 evaluate_exact_preview_batch(g,&[ExactOutputPin{node:"view".into(),port:"display".into(),body:BodyId("mesh".into())},ExactOutputPin{node:"grid".into(),port:"points".into(),body:BodyId("initial".into())}]).unwrap()
}
#[test]
fn dynamic_resolution_slider_updates_all_native_face_hinge_and_load_indices(){
 let mut g=grid_graph();
 for (nu,nv) in [(3,3),(9,9),(10,9)]{
  g.nodes[0].params.insert("value".into(),i(nu));g.nodes[1].params.insert("value".into(),i(nv));
  let batch=preview(&g);assert!(batch.diagnostics.is_empty(),"{:?}",batch.diagnostics);assert!(batch.bodies.is_empty());
  let ExactPreviewVisualValue::Mesh{points,triangles,edges}=&batch.visuals[0].value else{panic!("native mesh")};
  let ExactPreviewVisualValue::Points(initial)=&batch.visuals[1].value else{panic!("native grid points")};
  let (u,v)=(nu as usize,nv as usize);
  assert_eq!(points.len(),u*v);assert_eq!(initial.len(),u*v);assert_eq!(triangles.len(),2*(u-1)*(v-1));
  assert_eq!(edges.len(),u*(v-1)+v*(u-1));assert!(triangles.iter().flatten().all(|&k|(k as usize)<points.len()));
  for (index,p) in points.iter().enumerate(){let (row,col)=(index/u,index%u);if row==0||row==v-1||col==0||col==u-1{assert_eq!(p,&initial[index]);}}
  assert!(points[u*(v/2)+u/2].z<4.);
  let reports=&batch.physics_reports;assert_eq!(reports.len(),1);
  let receipt=reports[0].metrics.as_ref().unwrap();assert_eq!(receipt.particle_count,u*v);
  assert!(receipt.max_free_force.is_finite());
  let id=BodyId("not-bake".into());assert!(evaluate_exact_bake_pins(&g,&[ExactBakePin{node:"view",port:"display",body:&id,item:None}]).is_err());
 }
}
#[test]
fn automated_oriented_hinges_reduce_bending_without_moving_boundary_anchors(){
 let mut g=grid_graph();
 g.nodes[5].params.insert("rest_lengths".into(),PinValue::FloatList(vec![1.8]));
 g.nodes[6].params.insert("force".into(),v(0.,0.,-1.));
 let height=|b:&tomo_blueprint::evaluator::brep_v2_bridge::ExactPreviewBatch| {
  let ExactPreviewVisualValue::Mesh{points,..}=&b.visuals[0].value else{panic!("mesh")};
  points[4].z
 };
 g.nodes[7].params.insert("stiffness".into(),f(0.));
 let base=preview(&g);assert!(base.diagnostics.is_empty(),"{:?}",base.diagnostics);
 g.nodes[7].params.insert("stiffness".into(),f(4.));
 let bend=preview(&g);assert!(bend.diagnostics.is_empty(),"{:?}",bend.diagnostics);
 assert!((height(&base)-3.7135441228839796).abs()<1e-5);
 assert!((height(&bend)-3.9341343480875794).abs()<1e-5);
 assert!(bend.physics_reports[0].metrics.as_ref().unwrap().max_angle_error<base.physics_reports[0].metrics.as_ref().unwrap().max_angle_error);
}
