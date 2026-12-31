use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,evaluator::brep_v2_bridge::{evaluate_exact_node,evaluate_exact_preview_batch,ExactOutputPin,ExactPreviewVisualValue}};
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::{NurbsCurve,brep::v2::{BodyId,Curve3D,ShellKind,command::KernelEntityV2,validate::validate,measure::measure}};
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance{NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}}
fn g(nodes:Vec<NodeInstance>,edges:&[(&str,&str,&str,&str)])->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"Native rebuild and subcurve".into(),description:String::new(),nodes,wires:edges.iter().map(|&(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect()}}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn f(x:f64)->PinValue{PinValue::Float(x)}
fn curve(gr:&BlueprintGraph,node:&str,port:&str)->Curve3D{
 let reply=evaluate_exact_preview_batch(gr,&[ExactOutputPin{node:node.into(),port:port.into(),body:BodyId("guide".into())}]).unwrap();
 assert!(reply.diagnostics.is_empty(),"{:?}",reply.diagnostics);assert!(reply.bodies.is_empty());
 let ExactPreviewVisualValue::Native(KernelEntityV2::Curve{curve,..})=&reply.visuals[0].value else{panic!("real native Curve")};curve.clone()
}
fn points(gr:&BlueprintGraph,node:&str)->Vec<Vec3>{
 let reply=evaluate_exact_preview_batch(gr,&[ExactOutputPin{node:node.into(),port:"points".into(),body:BodyId("points".into())}]).unwrap();
 assert!(reply.diagnostics.is_empty(),"{:?}",reply.diagnostics);let ExactPreviewVisualValue::Points(points)=&reply.visuals[0].value else{panic!("native division")};points.clone()
}
fn spline()->NodeInstance{n("source","nurbs.curve_high_degree",&[("degree",PinValue::Int(3)),("points_json",PinValue::String("[[0.15,0.23,0.75],[1.2,2,1.5],[2.4,-0.5,2.7],[5.1,3.4,0.65]]".into())),("weights_json",PinValue::String("[1,2,0.75,1]".into()))])}
fn rebuild()->NodeInstance{n("rebuild","nurbs.rebuild_curve",&[("degree",PinValue::Int(3)),("ctrl_count",PinValue::Int(8))])}
fn sub(t0:f64,t1:f64)->NodeInstance{n("sub","curve.sub_curve",&[("t0",f(t0)),("t1",f(t1))])}
#[test]
fn native_rebuild_fits_authored_rational_source_and_drives_divide_without_mutation(){
 let gr=g(vec![spline(),rebuild(),n("divide","list.curve_divide",&[("count",PinValue::Int(7))])],&[("source","curve","rebuild","curve"),("rebuild","curve","divide","curve")]);
 let original=curve(&gr,"source","curve");let Curve3D::NurbsCurve{curve:input}=&original else{panic!("authored spline")};
 let Curve3D::NurbsCurve{curve:fit}=curve(&gr,"rebuild","curve") else{panic!("real rebuilt fit")};
 assert_eq!(fit.degree,3);assert_eq!(fit.control_points.len(),8);assert!(!fit.closed);
 assert!(fit.start_point().distance(input.start_point())<1e-9);assert!(fit.end_point().distance(input.end_point())<1e-9);
 assert_eq!(fit,tomo_nurbs::nurbs_rebuild_curve(input,3,8).unwrap());
 let pts=points(&gr,"divide");assert_eq!(pts.len(),7);assert!(pts[0].distance(fit.start_point())<1e-9);assert!(pts[6].distance(fit.end_point())<1e-9);
 assert_eq!(curve(&gr,"source","curve"),original);
}
#[test]
fn existing_closed_rebuild_preserves_periodic_fit_semantics_on_the_native_circle(){
 let gr=g(vec![n("source","curve.circle",&[("center",v(0.15,0.23,0.75)),("radius",f(3.))]),rebuild()],&[("source","curve","rebuild","curve")]);
 let Curve3D::Circle{frame,radius}=curve(&gr,"source","curve") else{panic!("analytic source")};
 let authored=NurbsCurve::circle_on_plane(frame,radius).unwrap();
 let Curve3D::NurbsCurve{curve:fit}=curve(&gr,"rebuild","curve") else{panic!("periodic native rebuild")};
 assert!(fit.closed);assert_eq!(fit,tomo_nurbs::nurbs_rebuild_curve(&authored,3,8).unwrap());assert!(fit.start_point().distance(fit.end_point())<1e-8);
 assert_eq!(curve(&gr,"source","curve"),Curve3D::Circle{frame,radius});
}
#[test]
fn arbitrary_spatial_rational_subcurve_preserves_exact_knots_weights_and_positions(){
 let gr=g(vec![spline(),sub(0.2,0.8),n("divide","list.curve_divide",&[("count",PinValue::Int(5))])],&[("source","curve","sub","curve"),("sub","curve","divide","curve")]);
 let original=curve(&gr,"source","curve");let Curve3D::NurbsCurve{curve:input}=&original else{panic!("authored spline")};
 let Curve3D::NurbsCurve{curve:trimmed}=curve(&gr,"sub","curve") else{panic!("exact subcurve")};
 let (a,b)=input.domain();let lo=a+(b-a)*0.2;let hi=a+(b-a)*0.8;
 assert_eq!(trimmed.domain(),(lo,hi));assert_eq!(trimmed.degree,input.degree);assert!(trimmed.control_points.iter().any(|cp|cp.weight!=1.));
 for i in 0..=16 {let u=lo+(hi-lo)*i as f64/16.;assert!(trimmed.evaluate(u).distance(input.evaluate(u))<1e-9);}
 let pts=points(&gr,"divide");assert_eq!(pts.len(),5);assert!(pts[0].distance(input.evaluate(lo))<1e-9);assert!(pts[4].distance(input.evaluate(hi))<1e-9);
 assert_eq!(curve(&gr,"source","curve"),original);
}
#[test]
fn real_analytic_line_subcurve_still_sweeps_a_closed_beam(){
 let gr=g(vec![n("source","curve.line",&[("start",v(0.15,0.23,0.75)),("end",v(4.15,0.23,0.75))]),sub(0.25,0.75),n("beam","solid.sweep_rect",&[("width",f(0.4)),("depth",f(0.2))])],&[("source","curve","sub","curve"),("sub","curve","beam","curve")]);
 let Curve3D::Line{start,end}=curve(&gr,"sub","curve") else{panic!("analytic trimmed line")};
 assert!(start.distance(Vec3::new(1.15,0.23,0.75))<1e-9);assert!(end.distance(Vec3::new(3.15,0.23,0.75))<1e-9);
 let b=evaluate_exact_node(&gr,"beam",BodyId("beam".into())).unwrap();validate(&b,1e-9).unwrap();assert_eq!(b.shells[0].kind,ShellKind::Outer);assert!((measure(&b).unwrap().volume-0.16).abs()<1e-9);
}
#[test]
fn tilted_circle_subcurve_retains_authored_analytic_arc_for_uncapped_extrusion(){
 let frame=Plane::from_origin_normal(Vec3::new(0.15,0.23,0.75),Vec3::new(0.2,0.3,0.9).normalize());
 let gr=g(vec![n("source","curve.circle_plane",&[("plane",PinValue::Plane(frame)),("radius",f(2.))]),sub(0.125,0.625),n("wall","solid.extrude",&[("direction",PinValue::Vec3(frame.normal*2.)),("cap",PinValue::Bool(false))])],&[("source","curve","sub","curve"),("sub","curve","wall","curve")]);
 let Curve3D::Arc{frame:trimmed,radius,angles}=curve(&gr,"sub","curve") else{panic!("analytic trimmed arc")};
 assert_eq!(trimmed,frame);assert_eq!(radius,2.);assert!((angles.min-std::f64::consts::TAU*0.125).abs()<1e-12);assert!((angles.max-std::f64::consts::TAU*0.625).abs()<1e-12);
 let b=evaluate_exact_node(&gr,"wall",BodyId("wall".into())).unwrap();validate(&b,1e-9).unwrap();assert_eq!(b.shells[0].kind,ShellKind::Open);
}

#[test]
fn rebuild_line_then_extract_a_short_valid_end_interval_without_old_fraction_clamps(){
 let start=Vec3::new(0.15,0.23,0.75);let end=Vec3::new(4.15,0.23,0.75);
 let gr=g(vec![n("source","curve.line",&[("start",PinValue::Vec3(start)),("end",PinValue::Vec3(end))]),rebuild(),sub(0.995,1.),n("divide","list.curve_divide",&[("count",PinValue::Int(3))])],&[("source","curve","rebuild","curve"),("rebuild","curve","sub","curve"),("sub","curve","divide","curve")]);
 let Curve3D::NurbsCurve{curve:fit}=curve(&gr,"rebuild","curve") else{panic!("real fitted line")};assert_eq!(fit.control_points.len(),8);
 let (a,b)=fit.domain();let lo=a+(b-a)*0.995;
 let Curve3D::NurbsCurve{curve:trim}=curve(&gr,"sub","curve") else{panic!("true NURBS restriction")};
 assert_eq!(trim.domain(),(lo,b));assert!(trim.start_point().distance(fit.evaluate(lo))<1e-9);assert!(trim.end_point().distance(end)<1e-9);
 assert!(trim.start_point().distance(end)<0.03);
 let pts=points(&gr,"divide");assert_eq!(pts.len(),3);assert!(pts[2].distance(end)<1e-9);
 assert_eq!(curve(&gr,"source","curve"),Curve3D::Line{start,end});
}
