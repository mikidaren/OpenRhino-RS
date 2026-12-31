use tomo_blueprint::{BlueprintGraph, NodeInstance, PinValue, Wire, evaluator::brep_v2_bridge::{evaluate_exact_node, evaluate_exact_preview_batch, ExactOutputPin, ExactPreviewVisualValue, ExactBakePin, evaluate_exact_bake_pins}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId, BrepBodyV2, ShellKind, Surface3D, Curve3D, command::{EntityIdV2, KernelEntityV2, KernelCommandV2}, session::KernelSessionV2, validate::validate, measure::measure};
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance{NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}}
fn g(nodes:Vec<NodeInstance>,edges:&[(&str,&str,&str,&str)])->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"native curve surfaces".into(),description:String::new(),nodes,wires:edges.iter().map(|&(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect()}}
fn f(x:f64)->PinValue{PinValue::Float(x)}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn line(id:&str)->NodeInstance{n(id,"curve.line",&[("start",v(0.15,0.23,0.75)),("end",v(4.15,0.23,0.75))])}
fn solid(gr:&BlueprintGraph,id:&str)->BrepBodyV2{let b=evaluate_exact_node(gr,id,BodyId(id.into())).unwrap();validate(&b,1e-9).unwrap();b}
fn roof()->BlueprintGraph{
    g(vec![line("low"),n("lift","transform.move",&[("offset",v(0.,2.4,1.25))]),n("list","list.collect_curves_dynamic",&[]),n("all","list.collect_curves",&[]),n("loft","nurbs.loft",&[])],&[("low","curve","lift","geometry"),("low","curve","list","c0"),("list","curves","all","list_a"),("lift","geometry","all","c0"),("all","curves","loft","curves")])
}
#[test]
fn moved_sections_through_nested_collectors_loft_as_one_editable_open_surface(){
    let gr=roof();let b=solid(&gr,"loft");assert_eq!(b.shells[0].kind,ShellKind::Open);
    let Surface3D::NurbsSurface{surface}=&b.faces[0].surface else{panic!("native surface")};
    let point=|u,v|b.placement.world_point(surface.evaluate(u,v)).unwrap();
    assert!(point(0.,0.).distance(Vec3::new(0.15,0.23,0.75))<1e-9);
    assert!(point(1.,1.).distance(Vec3::new(4.15,2.63,2.))<1e-9);
    let id=BodyId("persisted".into());let out=evaluate_exact_bake_pins(&gr,&[ExactBakePin{node:"loft",port:"geometry",body:&id,item:None}]).unwrap();
    let mut expected=b;expected.id=id.clone();assert_eq!(out,[expected.clone()]);
    let mut doc=KernelSessionV2::new("loft").unwrap();doc.import_bodies_atomic_at(0,out).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&expected);
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&expected);
}
#[test]
fn collector_preview_preserves_native_order_including_transformed_curve(){
    let gr=roof();let p=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"all".into(),port:"curves".into(),body:BodyId("visual".into())}]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert!(p.bodies.is_empty());
    let ExactPreviewVisualValue::Curves(curves)=&p.visuals[0].value else{panic!("native list")};assert_eq!(curves.len(),2);
    for (i,item) in curves.iter().enumerate(){let KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..}=item else{panic!("line")};let d=Vec3::new(0.,2.4,1.25)*i as f64;assert!(start.distance(Vec3::new(0.15,0.23,0.75)+d)<1e-9);assert!(end.distance(Vec3::new(4.15,0.23,0.75)+d)<1e-9);}
}
#[test]
fn transformed_linear_rails_sweep_true_rectangular_and_circular_members(){
    let gr=g(vec![line("source"),n("rotate","transform.rotate_z",&[("angle_deg",f(30.))]),n("rect","solid.sweep_rect",&[("width",f(0.4)),("depth",f(0.2))]),n("pipe","solid.pipe",&[("radius",f(0.25))])],&[("source","curve","rotate","geometry"),("rotate","geometry","rect","curve"),("rotate","geometry","pipe","curve")]);
    let rect=solid(&gr,"rect");let pipe=solid(&gr,"pipe");
    assert_eq!(rect.shells[0].kind,ShellKind::Outer);assert_eq!(pipe.shells[0].kind,ShellKind::Outer);
    assert!((measure(&rect).unwrap().volume-0.32).abs()<1e-8);assert!((measure(&pipe).unwrap().volume-0.25*std::f64::consts::PI).abs()<1e-8);
}
#[test]
fn swept_moved_open_profile_and_rail_use_native_geometry(){
    let gr=g(vec![line("profile"),n("rail","curve.line",&[("start",v(0.,0.,0.)),("end",v(0.,3.,0.))]),n("moved_profile","transform.move",&[("offset",v(2.,1.,0.25))]),n("moved_rail","transform.move",&[("offset",v(0.15,0.23,0.75))]),n("sweep","nurbs.sweep1",&[])],&[("profile","curve","moved_profile","geometry"),("rail","curve","moved_rail","geometry"),("moved_profile","geometry","sweep","profile"),("moved_rail","geometry","sweep","rail")]);
    let b=solid(&gr,"sweep");assert_eq!(b.shells[0].kind,ShellKind::Open);
    let Surface3D::NurbsSurface{surface}=&b.faces[0].surface else{panic!("native surface")};
    let p=|u,v|b.placement.world_point(surface.evaluate(u,v)).unwrap();
    assert!(p(0.,0.).distance(Vec3::new(2.15,1.23,1.))<1e-9);
    assert!(p(1.,1.).distance(Vec3::new(6.15,4.23,1.))<1e-9);
}

#[test]
fn same_transformed_lines_work_in_the_simple_ruled_loft_component(){
    let gr=g(vec![line("low"),n("lift","transform.move",&[("offset",v(0.,2.4,1.25))]),n("loft","solid.loft_sections",&[])],&[("low","curve","lift","geometry"),("low","curve","loft","a"),("lift","geometry","loft","b")]);
    let b=solid(&gr,"loft");assert_eq!(b.shells[0].kind,ShellKind::Open);
    let Surface3D::NurbsSurface{surface}=&b.faces[0].surface else{panic!("native surface")};
    assert!(b.placement.world_point(surface.evaluate(1.,1.)).unwrap().distance(Vec3::new(4.15,2.63,2.))<1e-9);
}
#[test]
fn ordered_curve_collection_creates_two_independent_pipe_and_beam_members(){
    let gr=g(vec![line("low"),n("lift","transform.move",&[("offset",v(0.,2.4,1.25))]),n("all","list.collect_curves",&[]),n("rect","solid.sweep_rect",&[("width",f(0.4)),("depth",f(0.2))]),n("pipe","solid.pipe",&[("radius",f(0.25))])],&[("low","curve","lift","geometry"),("low","curve","all","c0"),("lift","geometry","all","c1"),("all","curves","rect","curve"),("all","curves","pipe","curve")]);
    for node in ["rect","pipe"] {
        let p=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:node.into(),port:"geometry".into(),body:BodyId(format!("preview-{node}"))}]).unwrap();
        assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),2);
        let ids=[BodyId("first".into()),BodyId("second".into())];
        let mut doc=KernelSessionV2::new("members").unwrap();
        let bodies=evaluate_exact_bake_pins(&gr,&ids.iter().enumerate().map(|(i,id)|ExactBakePin{node,port:"geometry",body:id,item:Some(i)}).collect::<Vec<_>>()).unwrap();
        for (i,b) in bodies.iter().enumerate(){assert_eq!(b.shells[0].kind,ShellKind::Outer);let mut expected=p.bodies[i].clone();expected.id=b.id.clone();assert_eq!(b,&expected);}
        assert!((measure(&bodies[1]).unwrap().centroid-measure(&bodies[0]).unwrap().centroid).distance(Vec3::new(0.,2.4,1.25))<1e-8);
        doc.import_bodies_atomic_at(0,bodies).unwrap();doc.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(doc.entities().count(),0);
        doc.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(doc.entities().count(),2);
    }
}
