use tomo_blueprint::{
    evaluator::brep_v2_bridge::{evaluate_exact_preview_batch,evaluate_exact_node,ExactOutputPin,ExactPreviewVisualValue},
    BlueprintGraph,NodeInstance,PinValue,Wire,
};
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{command::KernelEntityV2,measure::measure,validate::validate,BodyId,Curve3D};
fn n(id:&str,kind:&str,params:&[(&str,PinValue)])->NodeInstance {
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:params.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}
}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn f(x:f64)->PinValue{PinValue::Float(x)}
fn graph(nodes:Vec<NodeInstance>,edges:&[(&str,&str,&str,&str)])->BlueprintGraph{
    BlueprintGraph{version:"1".into(),name:"Native curve editing".into(),description:String::new(),nodes,
        wires:edges.iter().map(|&(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect()}
}
fn visual(g:&BlueprintGraph,id:&str)->Curve3D{
    let reply=evaluate_exact_preview_batch(g,&[ExactOutputPin{node:id.into(),port:"curve".into(),body:BodyId("preview".into())}]).unwrap();
    assert!(reply.diagnostics.is_empty(),"{:?}",reply.diagnostics);
    assert!(reply.bodies.is_empty());
    let ExactPreviewVisualValue::Native(KernelEntityV2::Curve{curve,..})=&reply.visuals[0].value else{panic!("expected native curve")};
    curve.clone()
}
#[test]
fn a_closed_native_circle_offset_remains_analytic_and_extrudes(){
    let g=graph(vec![
        n("circle","curve.circle",&[("center",v(0.15,0.23,1.)),("radius",f(4.))]),
        n("offset","curve.offset_native",&[("distance",f(0.75))]),
        n("move","transform.move",&[("offset",v(0.,0.,2.))]),
        n("extrude","solid.extrude",&[("direction",v(0.,0.,3.)),("cap",PinValue::Bool(true))]),
    ],&[("circle","curve","offset","curve"),("offset","curve","move","geometry"),("move","geometry","extrude","curve")]);
    let Curve3D::Circle{frame,radius}=visual(&g,"offset")else{panic!("circle was not analytic")};
    assert_eq!(frame.origin,Vec3::new(0.15,0.23,1.));
    assert_eq!(radius,3.25);
    let body=evaluate_exact_node(&g,"extrude",BodyId("solid".into())).unwrap();
    validate(&body,1e-9).unwrap();
    assert!((measure(&body).unwrap().volume-3.*std::f64::consts::PI*3.25f64.powi(2)).abs()<1e-8);
}
#[test]
fn ordered_native_line_column_join_preserves_original_chain(){
    let g=graph(vec![
        n("line","curve.line",&[("start",v(0.,0.,0.)),("end",v(2.,0.,0.))]),
        n("copy","transform.move",&[("offset",PinValue::Vec3List(vec![Vec3::zero(),Vec3::new(2.,0.,0.),Vec3::new(4.,0.,0.)]))]),
        n("join","curve.join_native",&[]),
    ],&[("line","curve","copy","geometry"),("copy","geometry","join","curves")]);
    let Curve3D::NurbsCurve{curve}=visual(&g,"join")else{panic!("expected exact joined curve")};
    assert_eq!(curve.control_points.first().unwrap().pos,Vec3::zero());
    assert_eq!(curve.control_points.last().unwrap().pos,Vec3::new(6.,0.,0.));
    assert!(!curve.closed);
    let Curve3D::Line{start,end}=visual(&g,"line")else{panic!("source line changed")};
    assert_eq!((start,end),(Vec3::zero(),Vec3::new(2.,0.,0.)));
}
#[test]
fn oblique_line_and_arc_offsets_keep_authored_plane_and_phase(){
    let plane=Plane{origin:Vec3::new(12.,-4.,17.),x_axis:Vec3::new(0.6,0.8,0.),y_axis:Vec3::unit_z(),normal:Vec3::new(0.8,-0.6,0.)};
    let a=plane.origin+plane.x_axis*2.+plane.normal*5.;
    let b=a+plane.x_axis*8.;
    let g=graph(vec![n("line","curve.line",&[("start",PinValue::Vec3(a)),("end",PinValue::Vec3(b))]),
        n("offset","curve.offset_native",&[("plane",PinValue::Plane(plane)),("distance",f(2.3))])],&[("line","curve","offset","curve")]);
    let Curve3D::Line{start,end}=visual(&g,"offset")else{panic!("native line lost")};
    assert!(start.distance(a+plane.y_axis*2.3)<1e-9&&end.distance(b+plane.y_axis*2.3)<1e-9);
    let g=graph(vec![n("arc","curve.arc_plane",&[("plane",PinValue::Plane(plane)),("radius",f(5.)),("end_deg",f(90.))]),
        n("offset","curve.offset_native",&[("plane",PinValue::Plane(plane)),("distance",f(0.6))])],&[("arc","curve","offset","curve")]);
    let Curve3D::Arc{frame,angles,radius}=visual(&g,"arc")else{panic!("native arc lost")};
    let Curve3D::Arc{frame:next,angles:interval,radius:next_radius}=visual(&g,"offset")else{panic!("offset arc lost")};
    assert_eq!(next,frame);assert_eq!(interval,angles);assert!((next_radius-(radius-0.6)).abs()<1e-9);
}

#[test]
fn offset_distance_list_keeps_real_analytic_circles_in_order(){
    let g=graph(vec![
        n("circle","curve.circle",&[("center",v(1.,2.,3.)),("radius",f(4.))]),
        n("offset","curve.offset_native",&[("distance",PinValue::FloatList(vec![0.25,-0.5,1.]))]),
    ],&[("circle","curve","offset","curve")]);
    let reply=evaluate_exact_preview_batch(&g,&[ExactOutputPin{node:"offset".into(),port:"curve".into(),body:BodyId("preview".into())}]).unwrap();
    assert!(reply.diagnostics.is_empty(),"{:?}",reply.diagnostics);
    let ExactPreviewVisualValue::Curves(curves)=&reply.visuals[0].value else{panic!("expected native matched curves")};
    let radii=curves.iter().map(|c| match c { KernelEntityV2::Curve{curve:Curve3D::Circle{radius,..},..}=>*radius,_=>panic!("curve type changed") }).collect::<Vec<_>>();
    assert_eq!(radii,vec![3.75,4.5,3.]);
}
#[test]
fn genuine_join_gap_does_not_get_snapped_by_tolerance(){
    let g=graph(vec![
        n("line","curve.line",&[("start",v(0.,0.,0.)),("end",v(2.,0.,0.))]),
        n("copy","transform.move",&[("offset",PinValue::Vec3List(vec![Vec3::zero(),Vec3::new(2.125,0.,0.)]))]),
        n("join","curve.join_native",&[("tolerance",f(0.25))]),
    ],&[("line","curve","copy","geometry"),("copy","geometry","join","curves")]);
    let reply=evaluate_exact_preview_batch(&g,&[ExactOutputPin{node:"join".into(),port:"curve".into(),body:BodyId("preview".into())}]).unwrap();
    assert!(!reply.diagnostics.is_empty());assert!(reply.bodies.is_empty());assert!(reply.visuals.is_empty());
}

#[test]
fn signed_offset_respects_reversed_conic_orientation(){
    let plane=Plane {origin:Vec3::new(5.,3.,2.), x_axis:Vec3::unit_x(),y_axis:-Vec3::unit_y(),normal:-Vec3::unit_z()};
    let g=graph(vec![
        n("circle","curve.circle_plane",&[("plane",PinValue::Plane(plane)),("radius",f(4.))]),
        n("offset","curve.offset_native",&[("distance",f(0.5))]),
        n("identity","curve.offset_native",&[("distance",f(0.))]),
    ],&[("circle","curve","offset","curve"),("offset","curve","identity","curve")]);
    let result=visual(&g,"offset");
    let Curve3D::Circle{frame,radius}=&result else{panic!("circle type lost")};
    assert_eq!(*frame,plane);assert_eq!(*radius,4.5);
    assert_eq!(visual(&g,"identity"),result);
}

#[test]
fn collector_joins_reversed_exact_lines_into_closed_decimal_profile_and_extrudes(){
    let g=graph(vec![
        n("a","curve.line",&[("start",v(0.15,0.23,0.)),("end",v(2.15,0.23,0.))]),
        n("b","curve.line",&[("start",v(2.15,2.23,0.)),("end",v(2.15,0.23,0.))]),
        n("c","curve.line",&[("start",v(2.15,2.23,0.)),("end",v(0.15,2.23,0.))]),
        n("d","curve.line",&[("start",v(0.15,2.23,0.)),("end",v(0.15,0.23,0.))]),
        n("collector","list.collect_curves",&[]),
        n("join","curve.join_native",&[("closed",PinValue::Bool(true)),("allow_reverse",PinValue::Bool(true))]),
        n("extrude","solid.extrude",&[("direction",v(0.,0.,3.)),("cap",PinValue::Bool(true))]),
    ],&[("a","curve","collector","c0"),("b","curve","collector","c1"),("c","curve","collector","c2"),("d","curve","collector","c3"),
        ("collector","curves","join","curves"),("join","curve","extrude","curve")]);
    let Curve3D::NurbsCurve{curve}=visual(&g,"join")else{panic!("expected joined exact NURBS line chain")};
    assert!(curve.closed);
    let Curve3D::Line{start,end}=visual(&g,"b")else{panic!("original line changed")};
    assert_eq!(start,Vec3::new(2.15,2.23,0.));assert_eq!(end,Vec3::new(2.15,0.23,0.));
    let body=evaluate_exact_node(&g,"extrude",BodyId("closed".into())).unwrap();
    validate(&body,1e-9).unwrap();
    let volume=measure(&body).unwrap().volume;
    println!("closed authored four-line profile volume: {volume:.12}");
    assert!((volume-12.).abs()<1e-8);
}

#[test]
fn long_native_edit_collector_graph_keeps_actual_curve_and_rejects_cycle(){
    let mut g=graph(vec![n("line","curve.line",&[("start",v(0.15,0.23,1.)),("end",v(4.15,0.23,1.))])],&[]);
    let mut previous="line".to_owned();
    for i in 0..1030 {
        let id=format!("offset-{i}");
        g.nodes.push(n(&id,"curve.offset_native",&[("distance",f(0.))]));
        g.wires.push(Wire{id:format!("offset-{i}-wire"),from_node:previous,from_pin:"curve".into(),to_node:id.clone(),to_pin:"curve".into()});
        previous=id;
    }
    assert_eq!(visual(&g,&previous),Curve3D::Line{start:Vec3::new(0.15,0.23,1.),end:Vec3::new(4.15,0.23,1.)});
    // The nested ordered collection returns the same curve, not an arbitrary
    // depth-budget error; each stage contributes only one actual item.
    for i in 0..80 {
        let id=format!("collect-{i}");
        g.nodes.push(n(&id,"list.collect_curves",&[]));
        g.wires.push(Wire{id:format!("collector-{i}-wire"),from_node:previous,from_pin:if i==0{"curve"}else{"curves"}.into(),to_node:id.clone(),to_pin:if i==0{"c0"}else{"list_a"}.into()});
        previous=id;
    }
    let request=[ExactOutputPin{node:previous.clone(),port:"curves".into(),body:BodyId("collection".into())}];
    let result=evaluate_exact_preview_batch(&g,&request).unwrap();
    assert!(result.diagnostics.is_empty(),"{:?}",result.diagnostics);
    let ExactPreviewVisualValue::Curves(items)=&result.visuals[0].value else{panic!("expected native collection");};
    assert_eq!(items.len(),1);
    // A real mixed cycle connecting the last collection back to its source
    // must fail without publishing any native entity.
    g.wires[0].from_node=previous;
    g.wires[0].from_pin="curves".into();
    let cycle=evaluate_exact_preview_batch(&g,&request).unwrap();
    assert!(cycle.bodies.is_empty()&&cycle.visuals.is_empty());
    assert!(cycle.diagnostics.iter().any(|d|d.message.contains("cyclic")),"{:?}",cycle.diagnostics);
}
