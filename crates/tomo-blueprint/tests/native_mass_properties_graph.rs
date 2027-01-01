use tomo_blueprint::{evaluator::brep_v2_bridge::{evaluate_exact_node,evaluate_exact_preview_batch,ExactOutputPin,ExactPreviewVisualValue,MassPropertiesRow},BlueprintGraph,NodeInstance,PinValue,Wire};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,measure::measure,command::KernelEntityV2,workbench_quantities::Quantity};
fn n(id:&str,kind:&str,values:&[(&str,PinValue)])->NodeInstance {
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:values.iter().map(|(key,value)|((*key).into(),value.clone())).collect(),label:None}
}
fn f(v:f64)->PinValue {PinValue::Float(v)}
fn v(x:f64,y:f64,z:f64)->PinValue {PinValue::Vec3(Vec3::new(x,y,z))}
fn w(a:&str,x:&str,b:&str,y:&str)->Wire{Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}}
fn g(nodes:Vec<NodeInstance>,wires:Vec<Wire>)->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"Native mass properties".into(),description:String::new(),nodes,wires}}
fn b(id:&str,width:f64,depth:f64,height:f64,center:Vec3)->NodeInstance {n(id,"solid.box",&[("width",f(width)),("depth",f(depth)),("height",f(height)),("center",PinValue::Vec3(center))])}
fn props(id:&str,density:f64)->NodeInstance{n(id,"math.brep_mass_props",&[("density",f(density))])}
fn pin(node:&str,port:&str)->ExactOutputPin{ExactOutputPin{node:node.into(),port:port.into(),body:BodyId(format!("{node}:{port}"))}}
fn report(graph:&BlueprintGraph,node:&str)->Vec<MassPropertiesRow>{
    let r=evaluate_exact_preview_batch(graph,&[pin(node,"quantity_report")]).unwrap();
    assert!(r.diagnostics.is_empty(),"{:?}",r.diagnostics);
    assert!(r.bodies.is_empty(),"quantity is read-only");
    let ExactPreviewVisualValue::MassProperties(rows)=&r.visuals[0].value else{panic!("native quantity report");};
    rows.clone()
}
fn q(q:Quantity)->f64{match q{Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>value,_=>panic!("native scalar expected: {q:?}")}}
fn near(a:f64,b:f64){assert!((a-b).abs()<1e-8*(1.+b.abs()),"{a} != {b}");}
#[test]
fn placed_box_report_volume_drives_geometry_and_density_only_changes_mass(){
    let mut graph=g(vec![b("source",2.,3.,4.,Vec3::new(2.15,-5.25,7.)),props("q",2400.),
        n("divide","math.div",&[("b",f(6.))]),b("downstream",1.,2.,3.,Vec3::zero())],
        vec![w("source","geometry","q","geometry"),w("q","volume","divide","a"),w("divide","result","downstream","width")]);
    for (height,vol,area,width) in [(4.,24.,52.,4.),(5.,30.,62.,5.)] {
        graph.nodes[0].params.insert("height".into(),f(height));
        let row=report(&graph,"q")[0].clone();
        near(q(row.volume_m3),vol);near(q(row.area_m2),area);near(q(row.mass_kg),vol*2400.);
        let center=row.centroid_m.unwrap();near(center[0],2.15);near(center[1],-5.25);near(center[2],7.);
        let body=evaluate_exact_node(&graph,"downstream",BodyId("dim".into())).unwrap();
        let m=measure(&body).unwrap();near(m.bounds.max.x-m.bounds.min.x,width);
        graph.nodes[1].params.insert("density".into(),f(1000.));
        let decreased=report(&graph,"q")[0].clone();
        near(q(decreased.mass_kg),vol*1000.);near(q(decreased.volume_m3),vol);near(q(decreased.area_m2),area);
        assert_eq!(decreased.centroid_m,row.centroid_m);graph.nodes[1].params.insert("density".into(),f(2400.));
    }
}
#[test]
fn cylinder_exact_units_and_centroid_aliases(){
    let graph=g(vec![n("cylinder","solid.cylinder",&[("radius",f(2.)),("height",f(3.)),("base",v(4.,-3.,2.))]),props("q",1000.)],
        vec![w("cylinder","geometry","q","geometry")]);
    let row=report(&graph,"q")[0].clone();
    near(q(row.volume_m3),12.*std::f64::consts::PI);near(q(row.area_m2),20.*std::f64::consts::PI);
    near(q(row.mass_kg),12000.*std::f64::consts::PI);
    let center=row.centroid_m.unwrap();near(center[0],4.);near(center[1],-3.);near(center[2],3.5);
    let r=evaluate_exact_preview_batch(&graph,&[pin("q","centroid"),pin("q","center_of_mass"),pin("q","center")]).unwrap();
    assert!(r.diagnostics.is_empty(),"{:?}",r.diagnostics);
    for out in r.visuals {let ExactPreviewVisualValue::Native(KernelEntityV2::Point{point,..})=out.value else{panic!("native centroid")};near(point.distance(Vec3::new(4.,-3.,3.5)),0.);}
}
#[test]
fn sheet_area_remains_wired_when_volume_is_not_applicable(){
    let graph=g(vec![n("line","curve.line",&[("start",v(0.,0.,0.)),("end",v(6.,0.,0.))]),
        n("sheet","solid.extrude",&[("direction",v(0.,0.,4.)),("cap",PinValue::Bool(false))]),props("q",-1.),
        n("scale","math.div",&[("b",f(6.))]),b("area_box",1.,1.,1.,Vec3::zero()),b("volume_box",1.,1.,1.,Vec3::zero())],
        vec![w("line","curve","sheet","curve"),w("sheet","geometry","q","geometry"),w("q","surface_area","scale","a"),w("scale","result","area_box","width"),w("q","volume","volume_box","width")]);
    let row=report(&graph,"q")[0].clone();near(q(row.area_m2),24.);assert!(matches!(row.volume_m3,Quantity::NotApplicable));assert!(matches!(row.mass_kg,Quantity::NotApplicable));assert!(row.centroid_m.is_none());
    let r=evaluate_exact_preview_batch(&graph,&[pin("area_box","geometry"),pin("volume_box","geometry")]).unwrap();
    assert_eq!(r.bodies.len(),1);near(measure(&r.bodies[0]).unwrap().volume,4.);
    assert_eq!(r.diagnostics.len(),1);assert_eq!(r.diagnostics[0].node,"volume_box");
}
#[test]
fn actual_cross_domain_cycle_isolated_from_healthy_geometry(){
    let graph=g(vec![b("source",2.,3.,4.,Vec3::zero()),props("q",1000.),n("divide","math.div",&[("b",f(6.))]),b("healthy",2.,3.,4.,Vec3::zero())],
        vec![w("source","geometry","q","geometry"),w("q","volume","divide","a"),w("divide","result","source","width")]);
    let r=evaluate_exact_preview_batch(&graph,&[pin("q","quantity_report"),pin("source","geometry"),pin("healthy","geometry")]).unwrap();
    assert_eq!(r.bodies.len(),1);assert_eq!(r.bodies[0].id.0,"healthy:geometry");
    assert_eq!(r.diagnostics.len(),2);assert!(r.diagnostics.iter().all(|d|d.message.contains("cyclic")),"{:?}",r.diagnostics);
}
#[test]
fn alternating_measurement_and_geometry_keeps_real_values_over_long_chain(){
    let mut nodes=vec![b("b0",2.,3.,4.,Vec3::zero())];let mut wires=vec![];
    for i in 0..80 {
        let (old,q,d,next)=(format!("b{i}"),format!("q{i}"),format!("div{i}"),format!("b{}",i+1));
        nodes.extend([props(&q,1000.),n(&d,"math.div",&[("b",f(6.))]),b(&next,1.,3.,2.,Vec3::zero())]);
        wires.extend([w(&old,"geometry",&q,"geometry"),w(&q,"volume",&d,"a"),w(&d,"result",&next,"width")]);
    }
    let graph=g(nodes,wires);let body=evaluate_exact_node(&graph,"b80",BodyId("last".into())).unwrap();
    near(measure(&body).unwrap().volume,24.);
}
#[test]
fn matched_order_and_density_list_reports_members_without_summing(){
    let graph=g(vec![b("source",2.,3.,4.,Vec3::zero()),n("move","transform.move",&[("offset",PinValue::Vec3List(vec![Vec3::new(1.,0.,0.),Vec3::new(2.,3.,4.)]))]),n("q","math.brep_mass_props",&[("density",PinValue::FloatList(vec![1000.,2400.]))])],
        vec![w("source","geometry","move","geometry"),w("move","geometry","q","geometry")]);
    let rows=report(&graph,"q");assert_eq!(rows.len(),2);
    for (row,(x,y,z,d)) in rows.iter().zip([(1.,0.,0.,1000.),(2.,3.,4.,2400.)]) {
        near(q(row.volume_m3),24.);near(q(row.area_m2),52.);near(q(row.mass_kg),24.*d);
        let c=row.centroid_m.unwrap();near(c[0],x);near(c[1],y);near(c[2],z);
    }
}

#[test]
fn diagrid_group_quantity_rows_preserve_closed_frames_and_open_glazing() {
    let graph=g(vec![
        n("profile","curve.polyline",&[
            ("points_json",PinValue::String("[[4,0,0],[3.8,0,2],[3,0,4]]".into())),
            ("closed",PinValue::Bool(false)),
        ]),
        n("revolve","nurbs.revolve",&[]),
        n("panel","panel.diagrid_brep",&[("u_divs",PinValue::Int(2)),("v_divs",PinValue::Int(8))]),
        props("steel",2400.),
        props("glazing",2500.),
    ],vec![
        w("profile","curve","revolve","curve"),
        w("revolve","brep","panel","brep"),
        w("panel","frames_brep","steel","geometry"),
        w("panel","glass_brep","glazing","geometry"),
    ]);
    let frames=report(&graph,"steel");
    let panes=report(&graph,"glazing");
    assert_eq!(frames.len(),36);
    assert_eq!(panes.len(),14);
    for row in frames {
        let volume=q(row.volume_m3);
        assert!(volume>0. && q(row.area_m2)>0.);
        near(q(row.mass_kg),2400.*volume);
    }
    // These are genuine polygon-trimmed curved NURBS panes. The native
    // metric engine has no area certificate for this trim class; the geometry
    // is still usable, and an open sheet never reports a fabricated volume.
    for row in panes {
        assert!(matches!(row.area_m2,Quantity::Unavailable));
        assert!(matches!(row.volume_m3,Quantity::NotApplicable));
        assert!(matches!(row.mass_kg,Quantity::NotApplicable));
        assert!(row.centroid_m.is_none());
    }
    use tomo_nurbs::brep::v2::{ShellKind,Surface3D};
    let geometry=evaluate_exact_preview_batch(&graph,&[
        pin("panel","frames_brep"),pin("panel","glass_brep"),
    ]).unwrap();
    assert!(geometry.diagnostics.is_empty(),"{:?}",geometry.diagnostics);
    assert_eq!(geometry.bodies.len(),50);
    assert_eq!(geometry.bodies.iter().filter(|b|b.shells.iter().any(|s|s.kind==ShellKind::Outer)).count(),36);
    let panes=geometry.bodies.iter().filter(|b|b.shells.iter().any(|s|s.kind==ShellKind::Open)).collect::<Vec<_>>();
    assert_eq!(panes.len(),14);
    assert!(panes.iter().all(|b|b.faces.len()==1 && b.faces[0].outer_loop.is_some()
        && matches!(&b.faces[0].surface,Surface3D::NurbsSurface{..})));
}

#[test]
fn quantity_driven_slider_graph_bakes_geometry_only_and_reopens_with_atomic_history() {
    use tomo_blueprint::evaluator::brep_v2_bridge::{evaluate_exact_bake_pins,ExactBakePin};
    use tomo_nurbs::brep::v2::{command::{EntityIdV2,KernelCommandV2},session::KernelSessionV2};

    let mut graph=g(vec![
        n("height","input.float_slider",&[("value",f(4.)),("min",f(1.)),("max",f(8.))]),
        n("density","input.float_slider",&[("value",f(2400.)),("min",f(1000.)),("max",f(3000.))]),
        b("source",2.,3.,1.,Vec3::new(2.15,-5.25,7.)),
        props("q",1.),n("divide","math.div",&[("b",f(6.))]),
        b("downstream",1.,2.,3.,Vec3::new(20.,0.,0.)),
    ],vec![
        w("height","value","source","height"),w("density","value","q","density"),
        w("source","geometry","q","geometry"),w("q","volume","divide","a"),
        w("divide","result","downstream","width"),
    ]);
    let source_id=BodyId("source".into());
    let downstream_id=BodyId("downstream".into());
    let outputs=[ExactOutputPin{node:"source".into(),port:"geometry".into(),body:source_id.clone()},
        ExactOutputPin{node:"downstream".into(),port:"geometry".into(),body:downstream_id.clone()},
        pin("q","quantity_report")];
    let bake=[ExactBakePin{node:"source",port:"geometry",body:&source_id,item:None},
        ExactBakePin{node:"downstream",port:"geometry",body:&downstream_id,item:None}];
    let mut previous=None;
    for (height,density,volume,area) in [(4.,2400.,24.,52.),(5.,2400.,30.,62.),(5.,1000.,30.,62.)] {
        graph.nodes[0].params.insert("value".into(),f(height));
        graph.nodes[1].params.insert("value".into(),f(density));
        let preview=evaluate_exact_preview_batch(&graph,&outputs).unwrap();
        assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
        assert_eq!(preview.bodies.len(),2);
        let report=preview.visuals.iter().find_map(|v|match &v.value {
            ExactPreviewVisualValue::MassProperties(rows)=>Some(rows),_=>None
        }).expect("native read-only quantity report");
        assert_eq!(report.len(),1);
        near(q(report[0].volume_m3),volume);near(q(report[0].area_m2),area);
        near(q(report[0].mass_kg),density*volume);
        let world=report[0].centroid_m.unwrap();
        near(world[0],2.15);near(world[1],-5.25);near(world[2],7.);
        let baked=evaluate_exact_bake_pins(&graph,&bake).unwrap();
        assert_eq!(preview.bodies,baked);
        let target=measure(baked.iter().find(|b|b.id==downstream_id).unwrap()).unwrap();
        near(target.bounds.max.x-target.bounds.min.x,height);
        if height==5. && density==1000. {assert_eq!(previous.as_ref().unwrap(),&baked);}
        previous=Some(baked.clone());
        let mut doc=KernelSessionV2::new("quantities").unwrap();
        doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
        for body in &baked {assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(),body);}
        cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        for body in &baked {assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(),body);}
    }
}

#[test]
fn native_catalog_does_not_advertise_false_default_quantities() {
    let spec=tomo_blueprint::node_catalog().into_iter().find(|n|n.kind=="math.brep_mass_props").unwrap();
    let ids=spec.outputs.iter().map(|p|p.id.as_str()).collect::<Vec<_>>();
    assert_eq!(ids,["volume","surface_area","area","centroid","center_of_mass","center","mass"]);
    assert!(spec.outputs.iter().all(|p|p.default_value.is_none()));
    assert_eq!(spec.inputs[1].default_value,Some(f(1.)));
}
