use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,TreeBranch,Wire,evaluator::brep_v2_bridge::{evaluate_exact_preview_batch,evaluate_exact_bake_pins,ExactBakePin,ExactOutputPin,ExactPreviewVisualValue}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::BodyId;
fn node(id:&str,kind:&str,params:&[(&str,PinValue)])->NodeInstance{
 NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],label:None,params:params.iter().map(|(k,v)|((*k).into(),v.clone())).collect()}
}
fn roof()->BlueprintGraph{
 let mut points=(0..3).flat_map(|j|(0..3).map(move |i|Vec3::new(i as f64*2.,j as f64*2.,4.))).collect::<Vec<_>>();
 points.push(Vec3::new(2.+1e-8,2.,4.));
 let faces=vec![vec![0.,1.,4.,3.],vec![1.,2.,5.,9.],vec![3.,4.,7.,6.],vec![4.,5.,8.,7.]].into_iter().enumerate().map(|(i,items)|TreeBranch{path:vec![3,i as i32],items}).collect();
 let nodes=vec![
  node("mesh","physics.mesh_topology",&[("points",PinValue::Vec3List(points)),("faces",PinValue::FloatTree(faces)),("weld_tolerance",PinValue::Float(1e-6))]),
  node("anchor","physics.anchor",&[]),
  node("springs","physics.spring",&[("rest_lengths",PinValue::FloatList(vec![1.8])),("stiffness",PinValue::Float(8.))]),
  node("load","physics.load",&[("indices",PinValue::FloatList(vec![4.])),("force",PinValue::Vec3(Vec3::new(0.,0.,-1.)))]),
  node("merge","physics.merge_goals",&[]),node("solve","physics.solve",&[]),node("mesh-view","physics.mesh_display",&[]),
 ];
 let wires=[("mesh","boundary_indices","anchor","indices"),("mesh","edges_a","springs","a"),("mesh","edges_b","springs","b"),("anchor","goals","merge","a"),("springs","goals","merge","b"),("load","goals","merge","c"),("merge","goals","solve","goals"),("mesh","points","solve","points"),("solve","points","mesh-view","points"),("mesh","faces","mesh-view","faces")].into_iter().map(|(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect();
 BlueprintGraph{version:"1".into(),name:"Welded roof lattice".into(),description:String::new(),nodes,wires}
}
fn preview(g:&BlueprintGraph)->tomo_blueprint::evaluator::brep_v2_bridge::ExactPreviewBatch{
 evaluate_exact_preview_batch(g,&[ExactOutputPin{node:"mesh-view".into(),port:"display".into(),body:BodyId("mesh-visual".into())}]).unwrap()
}
#[test]
fn welded_mesh_routes_boundary_and_edges_into_actual_solver_and_only_visualizes_faces(){
 let g=roof();let batch=preview(&g);
 assert!(batch.diagnostics.is_empty(),"{:?}",batch.diagnostics);assert!(batch.bodies.is_empty());assert_eq!(batch.visuals.len(),1);
 let ExactPreviewVisualValue::Mesh{points,triangles,edges}=&batch.visuals[0].value else{panic!("expected mesh display receipt")};
 assert_eq!(points.len(),9);assert_eq!(triangles.len(),8);assert_eq!(edges.len(),12);
 assert_eq!(triangles[2],[1,2,5]);assert_eq!(triangles[3],[1,5,4]);
 for (i,p) in points.iter().enumerate(){if i!=4{assert_eq!(p.z,4.);}}
 assert!(points[4].z<4.&&points[4].z>3.);assert!((points[4].x-2.).abs()<1e-8);assert!((points[4].y-2.).abs()<1e-8);
 let id=BodyId("not-bake".into());assert!(evaluate_exact_bake_pins(&g,&[ExactBakePin{node:"mesh-view",port:"display",body:&id,item:None}]).is_err());
}
#[test]
fn invalid_weld_collapse_has_no_mesh_receipt(){
 let mut g=roof();g.nodes[0].params.insert("weld_tolerance".into(),PinValue::Float(3.));
 let batch=preview(&g);assert!(batch.bodies.is_empty()&&batch.visuals.is_empty());assert!(!batch.diagnostics.is_empty());assert!(batch.diagnostics[0].message.contains("collapses")||batch.diagnostics[0].message.contains("repeats"));
}
