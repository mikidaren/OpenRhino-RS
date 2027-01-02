//! Body-local cut coordinates retain the exact rigid placement of both halves.
use tomo_blueprint::{BlueprintGraph, NodeInstance, PinValue, Wire, evaluator::brep_v2_bridge::{evaluate_exact_port,evaluate_exact_preview_batch,evaluate_exact_bake_pins,evaluate_exact_document_output,ExactOutputPin,ExactBakePin}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,ShellKind,command::{KernelCommandV2,EntityIdV2},measure::measure,session::KernelSessionV2,validate::validate};
fn f(x:f64)->PinValue{PinValue::Float(x)}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance{NodeInstance{id:id.into(),kind:kind.into(),params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),position:[0.;2],label:None}}
fn graph(kind:&str, angle:f64, axis:[f64;3], normal:[f64;3], origin:[f64;3], local:bool)->BlueprintGraph{
    let nodes=vec![
        n("box","solid.box",&[("width",f(4.)),("depth",f(3.)),("height",f(2.)),("center",v(0.15,0.23,0.75))]),
        n("rotate","transform.rotate_axis",&[("origin",v(0.,0.,0.)),("axis",v(axis[0],axis[1],axis[2])),("angle_deg",f(angle))]),
        n("slice",kind,&[("local_frame",PinValue::Bool(local)),("normal",v(normal[0],normal[1],normal[2])),("origin",v(origin[0],origin[1],origin[2]))]),
    ];
    let wires=[("box","rotate"),("rotate","slice")].into_iter().map(|(a,b)|Wire{id:format!("{a}-{b}"),from_node:a.into(),from_pin:"geometry".into(),to_node:b.into(),to_pin:"geometry".into()}).collect();
    BlueprintGraph{version:"1".into(),name:"Body local slice".into(),description:String::new(),nodes,wires}
}
#[test]
fn arbitrary_placed_solid_preserves_both_native_halves_and_cold_history(){
    for (kind,angle,axis,normal,origin) in [
        ("solid.slice_plane",30.,[1.,0.,0.],[0.,0.,1.],[0.,0.,1.]),
        ("solid.brep_split_plane",37.,[0.,1.,0.],[1.,0.,0.],[2.,0.,0.]),
    ]{
        let g=graph(kind,angle,axis,normal,origin,true);
        let src=evaluate_exact_port(&g,"rotate","geometry",BodyId("source".into())).unwrap();
        assert!((measure(&src).unwrap().volume-24.).abs()<1e-9);
        let ids=[BodyId("front".into()),BodyId("back".into())];
        let ports=["front","back"];
        let preview=evaluate_exact_preview_batch(&g,&ports.iter().zip(&ids).map(|(p,id)|ExactOutputPin{node:"slice".into(),port:(*p).into(),body:id.clone()}).collect::<Vec<_>>()).unwrap();
        assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
        let baked=evaluate_exact_bake_pins(&g,&ports.iter().zip(&ids).map(|(p,id)|ExactBakePin{node:"slice",port:*p,body:id,item:None}).collect::<Vec<_>>()).unwrap();
        assert_eq!(preview.bodies,baked);
        assert_eq!(baked.len(),2);assert_ne!(baked[0].id,baked[1].id);
        for body in &baked{
            validate(body,1e-9).unwrap();
            assert_eq!(body.placement,src.placement);
            assert_eq!(body.shells[0].kind,ShellKind::Outer);
            assert!(body.coedges.iter().all(|c|c.twin.is_some()));
            assert!((measure(body).unwrap().volume-12.).abs()<1e-8);
        }
        let norm=Vec3::new(normal[0],normal[1],normal[2]);let o=Vec3::new(origin[0],origin[1],origin[2]);
        for body in &baked{
            let sign=if body.id==ids[0]{1.}else{-1.};
            assert!(body.vertices.iter().all(|v| (v.position-o).dot(norm)*sign>=-1e-9));
        }
        let mut doc=KernelSessionV2::new("slice-local").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
        cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        for b in baked{assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),&b);}
    }
}
#[test]
fn legacy_world_mode_keeps_explicitly_authored_coordinates(){
    let g=graph("solid.slice_plane",0.,[1.,0.,0.],[0.,0.,1.],[0.,0.,0.75],false);
    for port in ["front","back"]{
        let body=evaluate_exact_port(&g,"slice",port,BodyId(port.into())).unwrap();
        assert!((measure(&body).unwrap().volume-12.).abs()<1e-9);
    }
}
#[test]
fn wired_construction_plane_builds_real_open_sheet_and_keeps_legacy_center(){
    for normal in [[0.,1.,0.],[0.,-0.5,30_f64.to_radians().cos()]]{
        let mut g=graph("solid.slice_plane",0.,[1.,0.,0.],[0.,0.,1.],[0.,0.,0.],false);
        g.nodes=vec![n("frame","input.plane",&[("origin",v(0.15,0.23,0.75)),("normal",v(normal[0],normal[1],normal[2]))]),n("sheet","solid.plane",&[("width",f(4.)),("depth",f(3.)),("center",v(10.,20.,30.))])];
        g.wires=vec![Wire{id:"frame".into(),from_node:"frame".into(),from_pin:"plane".into(),to_node:"sheet".into(),to_pin:"plane".into()}];
        let sheet=evaluate_exact_port(&g,"sheet","geometry",BodyId("sheet".into())).unwrap();
        validate(&sheet,1e-9).unwrap();
        assert_eq!(sheet.shells[0].kind,ShellKind::Open);assert_eq!(sheet.faces.len(),1);assert_eq!(sheet.vertices.len(),4);assert_eq!(sheet.edges.len(),4);
        let frame=sheet.placement.frame();let expected=Vec3::new(normal[0],normal[1],normal[2]).normalize();
        assert!((frame.origin-Vec3::new(0.15,0.23,0.75)).length()<1e-9);assert!((frame.normal-expected).length()<1e-9);
        for p in &sheet.vertices{assert!((sheet.placement.world_point(p.position).unwrap()-frame.origin).dot(expected).abs()<1e-9);}
        use tomo_nurbs::brep::v2::{command::KernelEntityV2,workbench_quantities::{metrics,Quantity}};
        let (x,y,z,o)=(frame.x_axis,frame.y_axis,frame.normal,frame.origin);
        let world=[[x.x,y.x,z.x,o.x],[x.y,y.y,z.y,o.y],[x.z,y.z,z.z,o.z],[0.,0.,0.,1.]];
        let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
        let report=metrics(&KernelEntityV2::Body{body:sheet.clone()},world,identity,None);
        match report.area_m2{
            Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>assert!((value-12.).abs()<1e-8),
            other=>panic!("expected native plane area: {other:?}"),
        }
        let preview=evaluate_exact_preview_batch(&g,&[ExactOutputPin{node:"sheet".into(),port:"geometry".into(),body:sheet.id.clone()}]).unwrap();
        assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);assert_eq!(preview.bodies,vec![sheet.clone()]);
        let mut doc=KernelSessionV2::new("authored-plane").unwrap();doc.import_bodies_atomic_at(0,vec![sheet.clone()]).unwrap();
        let cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&sheet.id)).unwrap(),&sheet);
        g.wires.clear();
        let legacy=evaluate_exact_port(&g,"sheet","geometry",BodyId("legacy".into())).unwrap();
        assert_eq!(legacy.placement.frame().origin,Vec3::new(10.,20.,30.));assert_eq!(legacy.placement.frame().normal,Vec3::unit_z());
    }
}
#[test]
fn native_open_sheet_cut_keeps_hole_and_two_independent_bakes(){
    let (s,c)=30_f64.to_radians().sin_cos();
    let world=|u:f64,v:f64|[0.15+u,0.23+c*v,0.75+s*v];
    let poly=|id:&str,coords:&[[f64;2]]|n(id,"curve.polyline",&[("points_json",PinValue::String(serde_json::to_string(&coords.iter().map(|p|world(p[0],p[1])).collect::<Vec<_>>()).unwrap())),("closed",PinValue::Bool(true))]);
    let mut g=graph("solid.slice_plane",0.,[1.,0.,0.],[0.,0.,1.],[0.,0.,0.],false);
    let cut_point=world(2.5,0.);
    g.nodes=vec![poly("outer",&[[0.,0.],[4.,0.],[4.,3.],[0.,3.]]),poly("hole",&[[0.5,0.5],[1.5,0.5],[1.5,1.5],[0.5,1.5]]),n("sheet","nurbs.planar_trimmed",&[]),n("slice","solid.brep_split_plane",&[("cap",PinValue::Bool(false)),("origin",v(cut_point[0],cut_point[1],cut_point[2])),("normal",v(1.,-0.3*s,0.3*c))])];
    g.wires=[("outer","curve","sheet","outer_curve"),("hole","curve","sheet","holes"),("sheet","geometry","slice","geometry")].into_iter().map(|(a,x,b,y)|Wire{id:format!("{a}-{b}-{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect();
    let source=evaluate_exact_port(&g,"sheet","geometry",BodyId("source".into())).unwrap();
    let ids=[BodyId("front".into()),BodyId("back".into())];let ports=["front","back"];
    let preview=evaluate_exact_preview_batch(&g,&ports.iter().zip(&ids).map(|(p,id)|ExactOutputPin{node:"slice".into(),port:(*p).into(),body:id.clone()}).collect::<Vec<_>>()).unwrap();
    assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
    let baked=evaluate_exact_bake_pins(&g,&ports.iter().zip(&ids).map(|(p,id)|ExactBakePin{node:"slice",port:*p,body:id,item:None}).collect::<Vec<_>>()).unwrap();
    assert_eq!(preview.bodies,baked);
    for b in &baked{validate(b,1e-9).unwrap();assert_eq!(b.placement,source.placement);assert_eq!(b.faces[0].surface, source.faces[0].surface);assert_eq!(b.shells[0].kind,ShellKind::Open);}
    assert!(baked[0].faces[0].inner_loops.is_empty());assert_eq!(baked[1].faces[0].inner_loops,source.faces[0].inner_loops);
    let mut doc=KernelSessionV2::new("sheet-cut").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    for b in baked{assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),&b);}
}
#[test]
fn public_sheet_split_through_circular_hole_bakes_two_true_open_notches(){
    use tomo_nurbs::brep::v2::{Curve3D,PCurve2D};
    let (s,c)=30_f64.to_radians().sin_cos();
    let world=|u:f64,v_:f64|[0.15+u,0.23+c*v_,0.75+s*v_];
    let polygon=[[0.,0.],[4.,0.],[4.,3.],[0.,3.]].map(|p|world(p[0],p[1]));
    let ctr=world(1.,1.);let p=world(1.,0.);
    let plane=tomo_geom::Plane::from_origin_normal(Vec3::new(ctr[0],ctr[1],ctr[2]),Vec3::new(0.,-s,c));
    let mut g=graph("solid.brep_split_plane",0.,[1.,0.,0.],[0.,0.,1.],[0.,0.,0.],false);
    g.nodes=vec![n("outer","curve.polyline",&[("points_json",PinValue::String(serde_json::to_string(&polygon).unwrap())),("closed",PinValue::Bool(true))]),n("hole","curve.circle_plane",&[("plane",PinValue::Plane(plane)),("radius",f(0.4))]),n("sheet","nurbs.planar_trimmed",&[]),n("slice","solid.brep_split_plane",&[("cap",PinValue::Bool(false)),("origin",v(p[0],p[1],p[2])),("normal",v(1.,-0.3*s,0.3*c))])];
    g.wires=[("outer","curve","sheet","outer_curve"),("hole","curve","sheet","holes"),("sheet","geometry","slice","geometry")].into_iter().map(|(a,x,b,y)|Wire{id:format!("{a}-{b}-{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect();
    let source=evaluate_exact_port(&g,"sheet","geometry",BodyId("source".into())).unwrap();
    assert_eq!(source.faces[0].inner_loops.len(),1);
    let ids=[BodyId("front".into()),BodyId("back".into())];let ports=["front","back"];
    let preview=evaluate_exact_preview_batch(&g,&ports.iter().zip(&ids).map(|(p,id)|ExactOutputPin{node:"slice".into(),port:(*p).into(),body:id.clone()}).collect::<Vec<_>>()).unwrap();
    assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
    let baked=evaluate_exact_bake_pins(&g,&ports.iter().zip(&ids).map(|(p,id)|ExactBakePin{node:"slice",port:*p,body:id,item:None}).collect::<Vec<_>>()).unwrap();
    assert_eq!(preview.bodies,baked);
    for b in &baked{
        validate(b,1e-9).unwrap();assert_eq!(b.placement,source.placement);assert_eq!(b.faces[0].surface,source.faces[0].surface);
        assert!(b.faces[0].inner_loops.is_empty());assert_eq!(b.shells[0].kind,ShellKind::Open);
        assert!(b.edges.iter().any(|e|matches!(e.curve,Curve3D::Arc{radius,..} if (radius-0.4).abs()<1e-9)));
        assert!(b.coedges.iter().any(|c|matches!(c.pcurve,PCurve2D::Arc{..})));
    }
    for (port,sink) in [("front","typed-front"),("back","typed-back")]{
        g.nodes.push(n(sink,"output.nurbs_brep",&[]));g.wires.push(Wire{id:sink.into(),from_node:"slice".into(),from_pin:port.into(),to_node:sink.into(),to_pin:"brep".into()});
        let result=evaluate_exact_document_output(&g,sink,sink).unwrap();
        let [body]=result.bodies.as_slice() else{panic!("one true open notch")};
        assert_eq!(result.source_port,port);assert_eq!(body,&evaluate_exact_port(&g,"slice",port,body.id.clone()).unwrap());
    }
    g.nodes.push(n("thick","nurbs.offset_shell",&[("thickness",f(0.2))]));
    g.wires.push(Wire{id:"front-thick".into(),from_node:"slice".into(),from_pin:"front".into(),to_node:"thick".into(),to_pin:"brep".into()});
    let thick=evaluate_exact_port(&g,"thick","brep",BodyId("thick".into())).unwrap();
    assert_eq!(thick.shells[0].kind,ShellKind::Outer);
    assert!((measure(&thick).unwrap().volume-0.2*(9.-std::f64::consts::PI*0.08)).abs()<1e-8);
    let mut doc=KernelSessionV2::new("notch-cut").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
    cold.execute(KernelCommandV2::Redo{}).unwrap();for b in baked{assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(),&b);}
}

#[test]
fn named_plane_section_ports_preserve_independent_exact_document_sink_results(){
    for kind in ["solid.slice_plane","solid.brep_split_plane"]{
        let mut g=graph(kind,0.,[1.,0.,0.],[0.,0.,1.],[0.,0.,0.75],false);
        for (port,sink) in [("front","typed-front"),("back","typed-back")]{
            g.nodes.push(n(sink,"output.nurbs_brep",&[]));
            g.wires.push(Wire{id:sink.into(),from_node:"slice".into(),from_pin:port.into(),to_node:sink.into(),to_pin:"brep".into()});
        }
        let mut actual=Vec::new();
        for (port,sink) in [("front","typed-front"),("back","typed-back")]{
            let result=evaluate_exact_document_output(&g,sink,sink).unwrap();
            assert_eq!(result.source_node,"slice");assert_eq!(result.source_port,port);
            let [body]=result.bodies.as_slice() else{panic!("one genuine section result per named sink")};
            let expected=evaluate_exact_port(&g,"slice",port,body.id.clone()).unwrap();
            assert_eq!(body,&expected);actual.push(body.clone());
        }
        assert_ne!(actual[0].vertices,actual[1].vertices);
    }
}
