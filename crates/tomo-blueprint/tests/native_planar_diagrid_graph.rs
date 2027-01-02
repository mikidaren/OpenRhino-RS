use tomo_blueprint::{BlueprintGraph, NodeInstance, PinValue, Wire, evaluator::brep_v2_bridge::{evaluate_exact_preview_batch, evaluate_exact_bake_pins,ExactBakePin,ExactOutputPin}};
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{BrepBodyV2,BodyId,ShellKind,Surface3D,validate::validate,measure::measure,session::KernelSessionV2,command::{KernelEntityV2,KernelCommandV2,EntityIdV2},workbench_quantities::{Quantity,metrics}};

fn node(id:&str,kind:&str,parameters:&[(&str,PinValue)])->NodeInstance {
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],label:None,params:parameters.iter().map(|(k,v)|(k.to_string(),v.clone())).collect()}
}
fn wire(a:&str,x:&str,b:&str,y:&str)->Wire { Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()} }
fn f(x:f64)->PinValue { PinValue::Float(x) }
fn frame(angle:f64)->Plane {
    let theta=angle.to_radians();
    Plane{origin:Vec3::new(0.15,0.23,0.75),x_axis:Vec3::unit_x(),y_axis:Vec3::new(0.,theta.cos(),theta.sin()),normal:Vec3::new(0.,-theta.sin(),theta.cos())}
}
fn graph(plane:Plane,hole:bool,inset:f64)->BlueprintGraph {
    let rectangle=|id,p,w,d|node(id,"curve.rectangle_plane",&[("plane",PinValue::Plane(p)),("width",f(w)),("depth",f(d))]);
    let mut nodes=vec![rectangle("outer",plane,4.,3.),node("sheet","nurbs.planar_trimmed",&[("thickness",f(0.))]),node("grid","panel.diagrid_brep",&[("u_divs",PinValue::Int(4)),("v_divs",PinValue::Int(4)),("inset_glass",f(inset))])];
    let mut wires=vec![wire("outer","curve","sheet","outer_curve"),wire("sheet","brep","grid","brep")];
    if hole {nodes.push(rectangle("hole",plane,1.,1.));wires.push(wire("hole","curve","sheet","holes"));}
    BlueprintGraph{version:"1".into(),name:"Native oblique facade grid".into(),description:String::new(),nodes,wires}
}
fn area(b:&BrepBodyV2)->f64 {
    let p=b.placement.frame();let i=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    let m=[[p.x_axis.x,p.y_axis.x,p.normal.x,p.origin.x],[p.x_axis.y,p.y_axis.y,p.normal.y,p.origin.y],[p.x_axis.z,p.y_axis.z,p.normal.z,p.origin.z],[0.,0.,0.,1.]];
    match metrics(&KernelEntityV2::Body{body:b.clone()},m,i,None).area_m2 {
        Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>value,q=>panic!("no exact planar area: {q:?}")
    }
}
fn check(angle:f64,hole:bool,inset:f64) {
    let plane=frame(angle);let g=graph(plane,hole,inset);
    let outputs=[ExactOutputPin{node:"grid".into(),port:"frames_brep".into(),body:BodyId("frames".into())},ExactOutputPin{node:"grid".into(),port:"glass_brep".into(),body:BodyId("glass".into())}];
    let p=evaluate_exact_preview_batch(&g,&outputs).unwrap();assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    assert_eq!(p.groups.len(),2);
    let glass=p.bodies.iter().filter(|b|b.id.0.starts_with("glass:")).collect::<Vec<_>>();
    let rods=p.bodies.iter().filter(|b|b.id.0.starts_with("frames:")).collect::<Vec<_>>();
    assert!(!glass.is_empty()&&!rods.is_empty());
    let total=glass.iter().map(|b|area(b)).sum::<f64>();
    let expected=if hole{11.}else{12.};
    if inset==0. {assert!((total-expected).abs()<1e-8,"{total} != {expected}");}
    else {assert!(total>0. && total<expected,"{total}");}
    for pane in &glass {
        validate(pane,1e-9).unwrap();assert_eq!(pane.shells[0].kind,ShellKind::Open);
        assert!(matches!(pane.faces[0].surface,Surface3D::Plane{..}));
        let points=pane.vertices.iter().map(|v|pane.placement.world_point(v.position).unwrap()).collect::<Vec<_>>();
        for world in points {
            let q=world-plane.origin;
            assert!(q.dot(plane.normal).abs()<1e-8);
            assert!(q.dot(plane.x_axis).abs()<=2.+1e-8 && q.dot(plane.y_axis).abs()<=1.5+1e-8);
            if hole {assert!(q.dot(plane.x_axis).abs()>=0.5-1e-8 || q.dot(plane.y_axis).abs()>=0.5-1e-8);}
        }
    }
    for rod in &rods {
        validate(rod,1e-9).unwrap();assert_eq!(rod.shells[0].kind,ShellKind::Outer);
        assert!(measure(rod).unwrap().volume>0.);
        assert!(rod.vertices.iter().all(|v|(rod.placement.world_point(v.position).unwrap()-plane.origin).dot(plane.normal).abs()<=0.09+1e-8));
    }
    let pins=p.groups.iter().enumerate().flat_map(|(i,group)|group.members.iter().enumerate().map(move |(item,body)|ExactBakePin{node:"grid",port:if i==0{"frames_brep"}else{"glass_brep"},body,item:Some(item)})).collect::<Vec<_>>();
    let baked=evaluate_exact_bake_pins(&g,&pins).unwrap();assert_eq!(baked,p.bodies);
    let mut doc=KernelSessionV2::new("facade").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();let archive=doc.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&archive).unwrap();assert_eq!(cold.export_checkpoint_json().unwrap(),archive);
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);cold.execute(KernelCommandV2::Redo{}).unwrap();
    for b in &baked{assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),b);}
}
#[test]fn unperforated_tilted_panel_has_twelve_square_metres_of_glass(){check(30.,false,0.);}
#[test]fn opposite_fold_with_square_opening_has_eleven_square_metres(){check(-20.,true,0.);}
#[test]fn default_physical_inset_keeps_perforated_panel_glazing(){check(30.,true,0.04);}
#[test]
fn square_hole_wholly_inside_one_diamond_remains_a_native_inner_loop() {
    let mut g=graph(frame(0.),true,0.);
    let grid=g.nodes.iter_mut().find(|n|n.id=="grid").unwrap();
    grid.params.insert("u_divs".into(),PinValue::Int(2));grid.params.insert("v_divs".into(),PinValue::Int(2));
    let p=evaluate_exact_preview_batch(&g,&[ExactOutputPin{node:"grid".into(),port:"glass_brep".into(),body:BodyId("glass".into())}]).unwrap();
    assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    assert!((p.bodies.iter().map(area).sum::<f64>()-11.).abs()<1e-8);
    assert_eq!(p.bodies.iter().map(|b|b.faces[0].inner_loops.len()).sum::<usize>(),1);
}

#[test]
fn oblique_planar_split_halves_feed_independent_facades_without_a_collector() {
    for split_kind in ["solid.slice_plane", "solid.brep_split_plane"] {
        let plane = frame(30.);
        let point = plane.point_at(0.75, 0.);
        let mut g = graph(plane, true, 0.);
        g.nodes.retain(|n| n.id != "grid");
        g.wires.retain(|w| w.to_node != "grid");
        g.nodes.push(node("cut", split_kind, &[
            ("cap", PinValue::Bool(false)),
            ("origin", PinValue::Vec3(point)),
            ("normal", PinValue::Vec3(plane.x_axis)),
        ]));
        g.wires.push(wire("sheet", "geometry", "cut", "geometry"));
        for side in ["front", "back"] {
            g.nodes.push(node(side, "panel.diagrid_brep", &[
                ("u_divs", PinValue::Int(2)), ("v_divs", PinValue::Int(2)), ("inset_glass", f(0.)),
            ]));
            g.wires.push(wire("cut", side, side, "brep"));
        }
        let pins = ["front", "back"].map(|side| ExactOutputPin {
            node: side.into(), port: "glass_brep".into(), body: BodyId(format!("glass:{side}")),
        });
        let preview = evaluate_exact_preview_batch(&g, &pins).unwrap();
        assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
        assert_eq!(preview.groups.len(), 2);
        for (side, want) in [("front", 3.75), ("back", 7.25)] {
            let prefix = format!("glass:{side}:");
            let bodies = preview.bodies.iter().filter(|b| b.id.0.starts_with(&prefix)).collect::<Vec<_>>();
            assert!(!bodies.is_empty());
            assert!((bodies.iter().map(|b| area(b)).sum::<f64>() - want).abs() < 1e-8);
            for body in bodies {
                assert_eq!(body.shells[0].kind, ShellKind::Open);
                assert!(body.vertices.iter().all(|v| {
                    let p = body.placement.world_point(v.position).unwrap() - plane.origin;
                    let (u, v) = (p.dot(plane.x_axis), p.dot(plane.y_axis));
                    let on_side = if side == "front" { u >= 0.75 - 1e-8 } else { u <= 0.75 + 1e-8 };
                    on_side && p.dot(plane.normal).abs() < 1e-8 && (u.abs() >= 0.5 - 1e-8 || v.abs() >= 0.5 - 1e-8)
                }));
            }
        }
        let members = preview.groups.iter().zip(["front", "back"]).flat_map(|(group, side)|
            group.members.iter().enumerate().map(move |(i, body)| ExactBakePin {
                node: side, port: "glass_brep", item: Some(i), body,
            })).collect::<Vec<_>>();
        let baked = evaluate_exact_bake_pins(&g, &members).unwrap();
        assert_eq!(baked, preview.bodies);
        let mut doc = KernelSessionV2::new("split-facade").unwrap();
        doc.import_bodies_atomic_at(0, baked.clone()).unwrap();
        let archive = doc.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &archive).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        for body in &baked { assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body); }
    }
}

fn round_graph(angle:f64,div:i64,radius:f64,inset:f64)->BlueprintGraph{
    let plane=frame(angle);let mut g=graph(plane,true,inset);
    let h=g.nodes.iter_mut().find(|n|n.id=="hole").unwrap();
    *h=node("hole","curve.circle_plane",&[("plane",PinValue::Plane(plane)),("radius",f(radius))]);
    let d=g.nodes.iter_mut().find(|n|n.id=="grid").unwrap();
    d.params.insert("u_divs".into(),PinValue::Int(div));d.params.insert("v_divs".into(),PinValue::Int(div));
    g
}
fn check_round(angle:f64,div:i64,radius:f64,inset:f64){
    use tomo_nurbs::brep::v2::Curve3D;
    let g=round_graph(angle,div,radius,inset);
    let outs=[ExactOutputPin{node:"grid".into(),port:"frames_brep".into(),body:BodyId("frames".into())},ExactOutputPin{node:"grid".into(),port:"glass_brep".into(),body:BodyId("glass".into())}];
    let p=evaluate_exact_preview_batch(&g,&outs).unwrap();assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
    let glass=p.bodies.iter().filter(|b|b.id.0.starts_with("glass:")).collect::<Vec<_>>();
    let rods=p.bodies.iter().filter(|b|b.id.0.starts_with("frames:")).collect::<Vec<_>>();
    let total=glass.iter().map(|b|area(b)).sum::<f64>();
    let expected=12.-std::f64::consts::PI*radius*radius;
    if inset==0.{assert!((total-expected).abs()<1e-8,"{total} vs {expected}");}
    else{assert!(total>0. && total<expected);}
    let arcs=glass.iter().flat_map(|b|&b.edges).filter_map(|e|match e.curve{Curve3D::Arc{radius,..}=>Some(radius),_=>None}).collect::<Vec<_>>();
    assert!(!arcs.is_empty()&&arcs.iter().all(|&r|(r-(radius+inset)).abs()<1e-8),"{arcs:?}");
    // Center diamond inradius at 4×4 is 0.6 m, so r=.7 must actually
    // cross its rails and cut multiple distinct glass panes.
    if div==4&&radius>0.6 {
        assert!(arcs.len()>2);
        assert!(glass.iter().filter(|b|b.edges.iter().any(|e|matches!(e.curve,Curve3D::Arc{..}))).count()>1);
    }
    let curved=rods.iter().filter(|b|b.edges.iter().any(|e|matches!(e.curve,Curve3D::Arc{..}))).collect::<Vec<_>>();
    assert!(!curved.is_empty());
    let volume=curved.iter().map(|b|measure(b).unwrap().volume).sum::<f64>();
    assert!((volume-std::f64::consts::TAU*radius*0.12*0.18).abs()<1e-8,"{volume}");
    for b in &p.bodies{validate(b,1e-9).unwrap();}
    if div==2 && inset==0.{assert!(glass.iter().any(|b|b.faces[0].inner_loops.len()==1));}
    let pins=p.groups.iter().enumerate().flat_map(|(i,group)|group.members.iter().enumerate().map(move |(item,body)|ExactBakePin{node:"grid",port:if i==0{"frames_brep"}else{"glass_brep"},body,item:Some(item)})).collect::<Vec<_>>();
    let baked=evaluate_exact_bake_pins(&g,&pins).unwrap();assert_eq!(baked,p.bodies);
    let mut doc=KernelSessionV2::new("round-facade").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();let cp=doc.export_checkpoint_json().unwrap();let mut cold=KernelSessionV2::import_checkpoint_json("cold",&cp).unwrap();assert_eq!(cold.export_checkpoint_json().unwrap(),cp);
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.entities().count(),baked.len());
}
#[test]fn circular_aperture_crossing_real_grid_keeps_native_arc_glass_and_curved_mullions(){check_round(30.,4,0.7,0.);}
#[test]fn round_aperture_inside_one_diamond_is_a_real_analytic_inner_loop(){check_round(-20.,2,0.35,0.);}
#[test]fn physical_inset_expands_circle_glass_clearance_but_not_the_native_frame_radius(){check_round(30.,4,0.7,0.04);}
