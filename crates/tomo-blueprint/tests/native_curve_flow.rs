use tomo_blueprint::{
    evaluator::brep_v2_bridge::{evaluate_exact_bake_pins,evaluate_exact_node,evaluate_exact_preview_batch,
        ExactBakePin,ExactOutputPin,ExactPreviewVisualValue},
    BlueprintGraph,NodeInstance,PinValue,Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{command::{EntityIdV2,KernelCommandV2,KernelEntityV2},measure::measure,
    session::KernelSessionV2,validate::validate,BodyId,BrepBodyV2,Curve3D,ShellKind};
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance {
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}
}
fn g(nodes:Vec<NodeInstance>,edges:&[(&str,&str,&str,&str)])->BlueprintGraph{
    BlueprintGraph{version:"1".into(),name:"native curve flow".into(),description:String::new(),nodes,
        wires:edges.iter().map(|&(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect()}
}
fn f(v:f64)->PinValue{PinValue::Float(v)}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn solid(g:&BlueprintGraph)->BrepBodyV2{
    let b=evaluate_exact_node(g,"extrude",BodyId("result".into())).unwrap();
    validate(&b,1e-9).unwrap();b
}
fn native_visual(g:&BlueprintGraph,node:&str)->Curve3D{
    let reply=evaluate_exact_preview_batch(g,&[ExactOutputPin{node:node.into(),port:"geometry".into(),body:BodyId("preview-curve".into())}]).unwrap();
    assert!(reply.diagnostics.is_empty(),"{:?}",reply.diagnostics);
    assert!(reply.bodies.is_empty());
    let [item]=reply.visuals.as_slice() else{panic!("one native visual")};
    let ExactPreviewVisualValue::Native(KernelEntityV2::Curve{curve,..})=&item.value else{panic!("native curve expected")};
    curve.clone()
}
fn rectangle()->NodeInstance{n("source","curve.rectangle",&[("center",v(1.,2.,3.)),("width",f(6.)),("depth",f(4.))])}
fn extrude(dir:Vec3,cap:bool)->NodeInstance{n("extrude","solid.extrude",&[("direction",PinValue::Vec3(dir)),("cap",PinValue::Bool(cap))])}
#[test]
fn saved_rectangle_move_extrude_profile_is_native_and_reopens_after_bake(){
    // Same exact authored profile and legacy geometry->curve wire as curveExtrudeInterop.test.ts.
    let gr=g(vec![rectangle(),n("move","transform.move",&[("offset",v(10.,-5.,2.))]),extrude(Vec3::new(0.,0.,7.),true)],
        &[("source","curve","move","geometry"),("move","geometry","extrude","curve")]);
    let moved=native_visual(&gr,"move");
    let Curve3D::NurbsCurve{curve}=moved else{panic!("translated native rectangle")};
    assert!(curve.closed);
    assert!(curve.control_points.iter().all(|p|p.pos.z==5.));
    let b=solid(&gr);assert_eq!(b.shells[0].kind,ShellKind::Outer);
    let props=measure(&b).unwrap();
    assert!((props.volume-168.).abs()<1e-8);
    assert!(props.bounds.min.distance(Vec3::new(8.,-5.,5.))<1e-8);
    assert!(props.bounds.max.distance(Vec3::new(14.,-1.,12.))<1e-8);
    let restored:BlueprintGraph=serde_json::from_str(&serde_json::to_string(&gr).unwrap()).unwrap();
    let id=BodyId("persisted".into());
    let out=evaluate_exact_bake_pins(&restored,&[ExactBakePin{node:"extrude",port:"geometry",body:&id,item:None}]).unwrap();
    let mut expected=b;expected.id=id.clone();assert_eq!(&expected,&out[0]);
    let mut doc=KernelSessionV2::new("curve-flow").unwrap();
    doc.import_bodies_atomic_at(0,out.clone()).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&expected);
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&expected);
}
#[test]
fn rotate_tilted_rectangle_then_mirror_keeps_real_closed_profile(){
    let gr=g(vec![
        n("source","curve.rectangle",&[("center",v(0.15,0.23,0.75)),("width",f(4.)),("depth",f(3.))]),
        n("turn","transform.rotate_axis",&[("origin",v(0.,0.,0.)),("axis",v(1.,0.,0.)),("angle_deg",f(30.))]),
        n("mirror","transform.mirror",&[("origin",v(0.,0.,0.)),("normal",v(1.,0.,0.))]),
        extrude(Vec3::new(0.,-1.,3_f64.sqrt()),true)
    ], &[("source","curve","turn","geometry"),("turn","geometry","mirror","geometry"),("mirror","geometry","extrude","curve")]);
    let Curve3D::NurbsCurve{curve}=native_visual(&gr,"mirror") else{panic!("native rectangle")};
    assert!(curve.closed);assert_eq!(curve.degree,1);
    let b=solid(&gr);assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert!((measure(&b).unwrap().volume-24.).abs()<1e-7);
    let vertices=b.vertices.iter().map(|p|b.placement.world_point(p.position).unwrap()).collect::<Vec<_>>();
    for p in curve.control_points {assert!(vertices.iter().any(|v|v.distance(p.pos)<1e-8));}
}
#[test]
fn uniform_scaled_circle_keeps_native_circle_and_capped_prism(){
    let gr=g(vec![n("source","curve.circle",&[("center",v(0.15,0.23,0.75)),("radius",f(2.))]),
        n("scale","transform.scale",&[("center",v(0.15,0.23,0.75)),("factor",f(1.5))]),
        extrude(Vec3::new(0.,0.,3.),true)],&[("source","curve","scale","geometry"),("scale","geometry","extrude","curve")]);
    assert!(matches!(native_visual(&gr,"scale"),Curve3D::Circle{radius:3.,..}));
    let b=solid(&gr);assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert!((measure(&b).unwrap().volume-27.*std::f64::consts::PI).abs()<1e-8);
}
#[test]
fn open_line_and_uncapped_closed_curve_are_native_sheets(){
    let line=g(vec![n("source","curve.line",&[("start",v(0.15,0.23,0.)),("end",v(4.15,0.23,0.))]),
        n("move","transform.move",&[("offset",v(0.,0.,1.5))]),extrude(Vec3::new(0.,0.,3.),true)],
        &[("source","curve","move","geometry"),("move","geometry","extrude","curve")]);
    let b=solid(&line);assert_eq!(b.shells[0].kind,ShellKind::Open);
    assert_eq!(b.faces.len(),1);
    assert_eq!(b.edges.len(),4);
    let points=b.vertices.iter().map(|p|b.placement.world_point(p.position).unwrap()).collect::<Vec<_>>();
    assert_eq!(points.len(),4);
    let origin=Vec3::new(0.15,0.23,1.5);
    let x=Vec3::new(4.15,0.23,1.5);
    let z=Vec3::new(0.15,0.23,4.5);
    for expected in [origin,x,z,Vec3::new(4.15,0.23,4.5)]{
        assert!(points.iter().any(|p|p.distance(expected)<1e-9));
    }
    let find=|expected:Vec3| *points.iter().find(|p|p.distance(expected)<1e-9).unwrap();
    assert!(((find(x)-find(origin)).cross(find(z)-find(origin)).length()-12.).abs()<1e-9);
    assert!(measure(&b).is_err());
    let closed=g(vec![rectangle(),n("move","transform.move",&[("offset",v(10.,-5.,2.))]),extrude(Vec3::new(0.,0.,7.),false)],
        &[("source","curve","move","geometry"),("move","geometry","extrude","curve")]);
    let b=solid(&closed);assert_eq!(b.shells[0].kind,ShellKind::Open);
    assert_eq!(b.faces.len(),4);
}
#[test]
fn longest_matched_curve_parameter_list_preserves_all_32_members_and_bakes_once(){
    let positions=(0..32).map(|i|Vec3::new(i as f64*8.,0.15,0.23)).collect::<Vec<_>>();
    let gr=g(vec![rectangle(),n("move","transform.move",&[("offset",PinValue::Vec3List(positions.clone()))]),
        n("rotate","transform.rotate_z",&[("angle_deg",PinValue::FloatList(vec![0.,30.,60.,90.,120.,150.,180.]))]),
        extrude(Vec3::new(0.,0.,7.),true)],&[
            ("source","curve","move","geometry"),("move","geometry","rotate","geometry"),("rotate","geometry","extrude","curve")]);
    let p=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"extrude".into(),port:"geometry".into(),body:BodyId("group".into())}]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);assert_eq!(p.bodies.len(),32);
    for (i,b) in p.bodies.iter().enumerate(){
        let props=measure(b).unwrap();assert!((props.volume-168.).abs()<1e-7);
        let angle=([0_f64,30.,60.,90.,120.,150.,180.][i.min(6)]).to_radians();
        let c=(Vec3::new(1.,2.,3.)+positions[i]).rotate_axis(Vec3::unit_z(),angle)+Vec3::new(0.,0.,3.5);
        assert!(props.centroid.distance(c)<1e-7);
    }
    let curves=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"rotate".into(),port:"geometry".into(),body:BodyId("curve-list".into())}]).unwrap();
    assert!(curves.diagnostics.is_empty());assert!(curves.bodies.is_empty());
    assert!(matches!(&curves.visuals[0].value,ExactPreviewVisualValue::Curves(v) if v.len()==32));
    let ids=(0..32).map(|i|BodyId(format!("body{i}"))).collect::<Vec<_>>();
    let pins=ids.iter().enumerate().map(|(i,b)|ExactBakePin{node:"extrude",port:"geometry",body:b,item:Some(i)}).collect::<Vec<_>>();
    let out=evaluate_exact_bake_pins(&gr,&pins).unwrap();assert_eq!(out.len(),32);
    let mut doc=KernelSessionV2::new("curve-array").unwrap();doc.import_bodies_atomic_at(0,out).unwrap();
    doc.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(doc.entities().count(),0);
    doc.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(doc.entities().count(),32);
}
#[test]
fn solid_transform_cannot_be_retyped_as_curve(){
    let gr=g(vec![n("source","solid.box",&[]),n("move","transform.move",&[("offset",v(1.,2.,0.))]),
        extrude(Vec3::new(0.,0.,3.),true)],&[("source","geometry","move","geometry"),("move","geometry","extrude","curve")]);
    assert!(evaluate_exact_node(&gr,"extrude",BodyId("bad".into())).is_err());
    let p=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"move".into(),port:"geometry".into(),body:BodyId("body".into())}]).unwrap();
    assert_eq!(p.bodies.len(),1);assert!(p.visuals.is_empty());
}
#[test]
fn divide_uses_the_same_transformed_native_line_not_a_display_polyline(){
    let gr=g(vec![
        n("source","curve.line",&[("start",v(0.15,0.23,0.75)),("end",v(4.15,0.23,0.75))]),
        n("move","transform.move",&[("offset",v(0.5,1.0,1.0))]),
        n("divide","list.curve_divide",&[("count",PinValue::Int(5))]),
    ],&[("source","curve","move","geometry"),("move","geometry","divide","curve")]);
    let p=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"divide".into(),port:"points".into(),body:BodyId("stations".into())}]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    let ExactPreviewVisualValue::Points(points)=&p.visuals[0].value else{panic!("native point stations")};
    assert_eq!(points.len(),5);
    for (i,p) in points.iter().enumerate(){assert!(p.distance(Vec3::new(0.65+i as f64,1.23,1.75))<1e-9);}
}

#[test]
fn moved_circle_rotated_about_world_x_preserves_conic_frame_and_closed_extrusion() {
    let center = Vec3::new(0.15, 0.23, 0.75) + Vec3::new(1.25, -0.5, 0.3);
    let angle = 30_f64.to_radians();
    let normal = Vec3::unit_z().rotate_axis(Vec3::unit_x(), angle);
    let center = center.rotate_axis(Vec3::unit_x(), angle);
    let gr = g(vec![
        n("source", "curve.circle", &[("center", v(0.15, 0.23, 0.75)), ("radius", f(2.))]),
        n("move", "transform.move", &[("offset", v(1.25, -0.5, 0.3))]),
        n("turn", "transform.rotate_axis", &[("origin", v(0., 0., 0.)), ("axis", v(1., 0., 0.)), ("angle_deg", f(30.))]),
        extrude(normal * 2., true),
    ], &[("source", "curve", "move", "geometry"), ("move", "geometry", "turn", "geometry"), ("turn", "geometry", "extrude", "curve")]);
    let Curve3D::Circle { frame, radius } = native_visual(&gr, "turn") else { panic!("native conic") };
    assert!((radius - 2.).abs() < 1e-9);
    assert!(frame.origin.distance(center) < 1e-9);
    assert!(frame.normal.distance(normal) < 1e-9);
    assert!(frame.x_axis.cross(frame.y_axis).distance(normal) < 1e-9);
    let body = solid(&gr);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    let props = measure(&body).unwrap();
    assert!((props.volume - 8. * std::f64::consts::PI).abs() < 1e-7);
    assert!(props.centroid.distance(center + normal) < 1e-7);
}

#[test]
fn nonuniform_scaled_circle_extrudes_as_an_open_rational_native_wall() {
    use tomo_nurbs::brep::v2::Surface3D;
    let center = Vec3::new(0.15, 0.23, 0.75);
    let gr = g(vec![
        n("source", "curve.circle", &[("center", PinValue::Vec3(center)), ("radius", f(2.))]),
        n("scale_xyz", "transform.scale_xyz", &[("center", PinValue::Vec3(center)), ("sx", f(1.5)), ("sy", f(0.75)), ("sz", f(1.))]),
        extrude(Vec3::new(0., 0., 3.), false),
    ], &[("source", "curve", "scale_xyz", "geometry"), ("scale_xyz", "geometry", "extrude", "curve")]);
    let Curve3D::NurbsCurve { curve } = native_visual(&gr, "scale_xyz") else { panic!("native rational ellipse") };
    assert!(curve.closed);
    assert_eq!(curve.degree, 2);
    assert!(curve.control_points.iter().any(|p| (p.weight - 1.).abs() > 1e-9));
    let on_ellipse = |p: Vec3| {
        let q = p - center;
        assert!(((q.x / 3.).powi(2) + (q.y / 1.5).powi(2) - 1.).abs() < 1e-9);
    };
    let (a, b) = curve.domain();
    for i in 0..=32 {
        let p = curve.evaluate(a + (b-a) * i as f64 / 32.);
        on_ellipse(p);
        assert!((p.z - center.z).abs() < 1e-9);
    }
    let body = solid(&gr);
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    assert!(!body.faces.is_empty());
    for face in &body.faces {
        let Surface3D::NurbsSurface { surface } = &face.surface else { panic!("true rational wall, not planar tessellation") };
        assert!(surface.control_points.iter().any(|p| (p.weight - 1.).abs() > 1e-9));
        let u = (face.domain.u.min + face.domain.u.max) / 2.;
        let start = body.placement.world_point(surface.evaluate(u, 0.)).unwrap();
        let end = body.placement.world_point(surface.evaluate(u, 1.)).unwrap();
        on_ellipse(start);
        assert!((start.z - center.z).abs() < 1e-9);
        assert!((end - start).distance(Vec3::new(0., 0., 3.)) < 1e-9);
    }
}

#[test]
fn long_native_curve_transform_chain_preserves_order_and_rejects_real_cycle() {
    let mut graph=g(vec![n("source","curve.line",&[("start",v(1.,2.,3.)),("end",v(4.,2.,3.))])],&[]);
    let mut previous="source".to_owned();
    for i in 0..70 {
        let next=format!("move-{i}");
        graph.nodes.push(n(&next,"transform.move",&[("offset",v(1.,0.,0.))]));
        let port=if i==0{"curve"}else{"geometry"};
        graph.wires.push(Wire{id:format!("wire-{i}"),from_node:previous,from_pin:port.into(),to_node:next.clone(),to_pin:"geometry".into()});
        previous=next;
    }
    graph.nodes.push(n("scale","transform.scale",&[("center",v(0.,0.,0.)),("factor",f(2.))]));
    graph.wires.push(Wire{id:"scale-wire".into(),from_node:previous.clone(),from_pin:"geometry".into(),to_node:"scale".into(),to_pin:"geometry".into()});
    let curve=native_visual(&graph,"scale");
    assert_eq!(curve,Curve3D::Line{start:Vec3::new(142.,4.,6.),end:Vec3::new(148.,4.,6.)});
    graph.wires[0].from_node=previous;
    graph.wires[0].from_pin="geometry".into();
    let invalid=evaluate_exact_preview_batch(&graph,&[ExactOutputPin{node:"scale".into(),port:"geometry".into(),body:BodyId("cyclic".into())}]).unwrap();
    assert!(invalid.bodies.is_empty()&&invalid.visuals.is_empty());
    assert_eq!(invalid.diagnostics.len(),1);
    assert!(invalid.diagnostics[0].message.contains("cyclic"));
}
