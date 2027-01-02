//! Real native Blueprint output proofs: source-bound trim, signed planar thickness and four native split ports.
use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,evaluator::brep_v2_bridge::{evaluate_exact_port,evaluate_exact_preview_batch,evaluate_exact_bake_pins,ExactOutputPin,ExactBakePin}};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,BrepBodyV2,ShellKind,Surface3D,Curve3D,command::{KernelCommandV2,EntityIdV2,KernelEntityV2},session::KernelSessionV2,validate::validate,measure::measure,workbench_quantities::{metrics,Quantity}};
fn f(x:f64)->PinValue{PinValue::Float(x)}
fn b(x:bool)->PinValue{PinValue::Bool(x)}
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance{NodeInstance{id:id.into(),kind:kind.into(),params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),position:[0.;2],label:None}}
fn graph(nodes:Vec<NodeInstance>,wires:&[(&str,&str,&str,&str)])->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"Native surface edits".into(),description:String::new(),nodes,wires:wires.iter().map(|&(a,x,d,y)|Wire{id:format!("{a}.{x}/{d}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:d.into(),to_pin:y.into()}).collect()}}
fn poly(id:&str,p:&[[f64;3]])->NodeInstance{n(id,"curve.polyline",&[("points_json",PinValue::String(serde_json::to_string(p).unwrap())),("closed",b(true))])}
fn eval(g:&BlueprintGraph,id:&str,port:&str)->BrepBodyV2{let body=evaluate_exact_port(g,id,port,BodyId(id.into())).unwrap();validate(&body,1e-9).unwrap();body}
fn tilted(id:&str,lo:[f64;2],hi:[f64;2])->NodeInstance{
    let (s,c)=30_f64.to_radians().sin_cos();
    let world=|x:f64,y:f64|[0.15+x,0.23+c*y,0.75+s*y];
    poly(id,&[world(lo[0],lo[1]),world(hi[0],lo[1]),world(hi[0],hi[1]),world(lo[0],hi[1])])
}
fn sheet_graph(t:f64,original_hole:bool,trim_outer:bool)->BlueprintGraph{
    let mut nodes=vec![tilted("stock-outer",[-1.,-1.],[5.,4.]),tilted("outer",[0.,0.],[4.,3.]),tilted("new-hole",[1.,1.],[2.,2.]),n("stock","nurbs.planar_trimmed",&[]),n("trim","nurbs.trim_srf",&[]),n("thick","nurbs.offset_shell",&[("thickness",f(t))])];
    let mut wires=vec![("stock-outer","curve","stock","outer_curve"),("stock","brep","trim","surface"),("new-hole","curve","trim","holes"),("trim","brep","thick","brep")];
    if original_hole{nodes.push(tilted("old-hole",[2.5,1.],[3.5,2.]));wires.push(("old-hole","curve","stock","holes"));}
    if trim_outer{wires.push(("outer","curve","trim","outer_curve"));}
    graph(nodes,&wires)
}
fn area(body:&BrepBodyV2)->f64{
    let frame=body.placement.frame();let (x,y,z,o)=(frame.x_axis,frame.y_axis,frame.normal,frame.origin);
    let m=[[x.x,y.x,z.x,o.x],[x.y,y.y,z.y,o.y],[x.z,y.z,z.z,o.z],[0.,0.,0.,1.]];
    let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
    let report=metrics(&KernelEntityV2::Body{body:body.clone()},m,identity,None);
    match report.area_m2{Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>value,x=>panic!("planar native area {x:?}")}
}
fn persist(g:&BlueprintGraph,node:&str,port:&str){
    let id=BodyId("owned".into());let preview=evaluate_exact_preview_batch(g,&[ExactOutputPin{node:node.into(),port:port.into(),body:id.clone()}]).unwrap();
    assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
    let baked=evaluate_exact_bake_pins(g,&[ExactBakePin{node,port,body:&id,item:None}]).unwrap();assert_eq!(preview.bodies,baked);
    let mut doc=KernelSessionV2::new("surface-edit").unwrap();doc.import_bodies_atomic_at(0,baked.clone()).unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&baked[0]);cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&baked[0]);
}
#[test]
fn source_bound_tilted_crop_and_true_hole_thicken_both_signs(){
    for t in [0.,0.5,-0.5]{
        let g=sheet_graph(t,false,true);let stock=eval(&g,"stock","brep");let trim=eval(&g,"trim","brep");let thick=eval(&g,"thick","brep");
        assert_eq!(trim.placement,stock.placement);assert_eq!(trim.faces[0].surface,stock.faces[0].surface);
        assert_eq!(trim.faces[0].inner_loops.len(),1);assert_eq!(trim.shells[0].kind,ShellKind::Open);assert!((area(&trim)-11.).abs()<1e-8);
        assert_eq!(eval(&g,"trim","geometry"),trim);assert_eq!(eval(&g,"thick","geometry"),thick);
        if t==0.{assert_eq!(thick.shells[0].kind,ShellKind::Open);assert_eq!(thick.faces.len(),1);}else{
            assert_eq!(thick.shells[0].kind,ShellKind::Outer);assert_eq!(thick.faces.iter().filter(|f|f.inner_loops.len()==1).count(),2);
            assert!(thick.coedges.iter().all(|c|c.twin.is_some()));assert!((measure(&thick).unwrap().volume-11.*t.abs()).abs()<1e-8);
        }
        persist(&g,"trim","brep");persist(&g,"thick","geometry");
    }
}
#[test]
fn retained_original_holes_and_hole_only_mode_preserve_source_chart(){
    let g=sheet_graph(0.5,true,true);let trim=eval(&g,"trim","geometry");assert_eq!(trim.faces[0].inner_loops.len(),2);assert!((area(&trim)-10.).abs()<1e-8);
    let thick=eval(&g,"thick","geometry");assert!((measure(&thick).unwrap().volume-5.).abs()<1e-8);
    let g=sheet_graph(0.5,true,false);let t=eval(&g,"trim","brep");assert_eq!(t.faces[0].inner_loops.len(),2);assert!((area(&t)-28.).abs()<1e-8);
}
#[test]
fn source_support_and_existing_holes_cannot_be_ignored(){
    let mut g=sheet_graph(0.5,true,true);
    *g.nodes.iter_mut().find(|n|n.id=="outer").unwrap()=tilted("outer",[0.,0.],[8.,3.]);
    assert!(evaluate_exact_port(&g,"trim","geometry",BodyId("bad".into())).is_err());
    *g.nodes.iter_mut().find(|n|n.id=="outer").unwrap()=tilted("outer",[0.,0.],[3.,3.]);
    assert!(evaluate_exact_port(&g,"trim","geometry",BodyId("bad".into())).is_err());
}
fn roof_nodes()->Vec<NodeInstance>{
    let pos=|i:usize,j:usize|Vec3::new(4.*i as f64,4.*j as f64,[2.,7.,10.][i]+(1.+i as f64)*[0.,3.,1.][j]);
    let mut nodes=(0..3).map(|j|{
        let pts=(0..3).map(|i|{
            let p=if j!=1{pos(i,j)}else{(pos(i,0)+pos(i,1)*2.+pos(i,2))*0.25};
            [p.x-4.,p.z-8.,2.-p.y]
        }).collect::<Vec<_>>();
        n(&format!("section{j}"),"nurbs.curve_high_degree",&[("points_json",PinValue::String(serde_json::to_string(&pts).unwrap())),("weights_json",PinValue::String("[1,0.5,1]".into())),("degree",PinValue::Int(2))])
    }).collect::<Vec<_>>();
    nodes.extend([n("sections","list.collect_curves",&[]),n("roof","nurbs.loft",&[])]);nodes
}
fn roof_wires()->Vec<(&'static str,&'static str,&'static str,&'static str)>{vec![("section0","curve","sections","c0"),("section1","curve","sections","c1"),("section2","curve","sections","c2"),("sections","curves","roof","curves")]}
#[test]
fn mixed_split_outputs_all_four_open_native_faces_with_same_shared_master(){
    let mut nodes=roof_nodes();nodes.extend([n("plane","solid.plane",&[("width",f(8.)),("depth",f(16.))]),n("split","nurbs.split_surfaces",&[])]);
    let mut wires=roof_wires();wires.extend([("roof","brep","split","patch"),("plane","geometry","split","plane")]);let g=graph(nodes,&wires);
    let names=["patch_low","patch_high","plane_low","plane_high"];
    let pins=names.iter().map(|port|ExactOutputPin{node:"split".into(),port:(*port).into(),body:BodyId((*port).into())}).collect::<Vec<_>>();
    let preview=evaluate_exact_preview_batch(&g,&pins).unwrap();assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);assert_eq!(preview.bodies.len(),4);
    let mut masters=Vec::new();for body in &preview.bodies{validate(body,1e-9).unwrap();assert_eq!(body.shells[0].kind,ShellKind::Open);assert_eq!(body.faces.len(),1);
        let seam=body.edges.iter().find_map(|e|match &e.curve{Curve3D::NurbsCurve{curve} if curve.control_points.iter().all(|p|p.pos.z.abs()<1e-9)&&curve.control_points.len()==3=>Some(curve.clone()),_=>None}).expect("shared rational seam");masters.push(seam);}
    assert!(masters.iter().skip(1).all(|m|m==&masters[0]));
    let outputs=evaluate_exact_bake_pins(&g,&pins.iter().map(|p|ExactBakePin{node:&p.node,port:&p.port,body:&p.body,item:None}).collect::<Vec<_>>()).unwrap();assert_eq!(outputs,preview.bodies);
    let mut doc=KernelSessionV2::new("four-sheets").unwrap();doc.import_bodies_atomic_at(0,outputs).unwrap();assert_eq!(doc.entities().count(),4);doc.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(doc.entities().count(),0);doc.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(doc.entities().count(),4);
}
#[test]
fn explicit_native_uv_crop_and_holes_preserve_weighted_patch_master(){
    use tomo_nurbs::brep::v2::PCurve2D;
    for (source,round) in [(include_str!("fixtures/weighted-roof-uv-line.orbp"),false),(include_str!("fixtures/weighted-roof-uv-circle.orbp"),true)]{
        let g:BlueprintGraph=serde_json::from_str(source).unwrap();let roof=eval(&g,"roof","brep");let trim=eval(&g,"trim","brep");
        assert_eq!(trim.faces[0].surface,roof.faces[0].surface);assert_eq!(trim.placement,roof.placement);assert_eq!(trim.shells[0].kind,ShellKind::Open);assert_eq!(trim.faces[0].inner_loops.len(),1);
        assert_eq!(trim.faces.len(),1);assert_eq!(trim.edges.len(),8);assert_eq!(trim.coedges.len(),8);assert!(trim.edges.iter().all(|e|matches!(e.curve,Curve3D::NurbsCurve{..})));
        let Surface3D::NurbsSurface{surface}=&roof.faces[0].surface else{panic!("true weighted master")};
        assert!(surface.control_points.iter().any(|p|p.weight!=surface.control_points[0].weight));
        let mut rational_quadrants=0;
        for coedge in &trim.coedges {
            let PCurve2D::NurbsCurve{degree,control_points,..}=&coedge.pcurve else{panic!("native pcurve")};
            let edge=trim.edges.iter().find(|e|e.id==coedge.edge).unwrap();let Curve3D::NurbsCurve{curve}=&edge.curve else{panic!("native lift")};
            if *degree==2{rational_quadrants+=1;assert!((control_points[1].weight-0.5_f64.sqrt()).abs()<1e-12);}
            for t in [0.,0.25,0.5,0.75,1.] {
                let basis:Vec<f64>=if *degree==1{vec![1.-t,t]}else{vec![(1.-t)*(1.-t),2.*(1.-t)*t,t*t]};
                let mut uv=[0.;2];let mut den=0.;for (pole,b) in control_points.iter().zip(basis){let w=pole.weight*b;den+=w;uv[0]+=pole.position[0]*w;uv[1]+=pole.position[1]*w;}
                let uv=uv.map(|x|x/den);assert!(curve.evaluate(t).distance(surface.evaluate(uv[0],uv[1]))<1e-8);
            }
        }
        assert_eq!(rational_quadrants,if round{4}else{0});persist(&g,"trim","brep");
    }
}
#[test]
fn existing_brep_split_plane_keeps_real_closed_front_back_alias(){
    let g=graph(vec![n("box","solid.box",&[("width",f(4.)),("depth",f(3.)),("height",f(2.))]),n("cut","solid.brep_split_plane",&[])],&[("box","geometry","cut","geometry")]);
    for port in ["front","back"]{let body=eval(&g,"cut",port);assert_eq!(body.shells[0].kind,ShellKind::Outer);assert!((measure(&body).unwrap().volume-12.).abs()<1e-9);persist(&g,"cut",port);}
    let mut uncapped=g.clone();uncapped.nodes[1].params.insert("cap".into(),b(false));assert!(evaluate_exact_port(&uncapped,"cut","front",BodyId("uncapped".into())).is_err());
}

#[test]
fn axial_revolve_to_signed_offset_shell_preview_bake_and_cold_history() {
    use tomo_nurbs::brep::v2::tessellate::tessellate;
    for (kind, thickness, offset_radius) in [
        ("solid.revolve", 0.2, 4.8_f64),
        ("nurbs.revolve", -0.2, 5.2_f64),
    ] {
        let g = graph(
            vec![
                n("meridian", "curve.line", &[
                    ("start", PinValue::Vec3(Vec3::new(5., 0., 3.))),
                    ("end", PinValue::Vec3(Vec3::new(5., 0., 0.))),
                ]),
                n("sheet", kind, &[
                    ("angle_deg", f(90.)),
                    ("axis_origin", PinValue::Vec3(Vec3::new(0., 0., 0.))),
                    ("axis_dir", PinValue::Vec3(Vec3::new(0., 0., 1.))),
                ]),
                n("solid", "nurbs.offset_shell", &[("thickness", f(thickness))]),
            ],
            &[
                ("meridian", "curve", "sheet", "curve"),
                ("sheet", "geometry", "solid", "brep"),
            ],
        );
        let sheet = eval(&g, "sheet", "geometry");
        assert_eq!(sheet.shells[0].kind, ShellKind::Open);
        assert!(matches!(sheet.faces[0].surface, Surface3D::RevolvedSurface { .. }));
        let body = eval(&g, "solid", "geometry");
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert_eq!((body.faces.len(), body.edges.len(), body.vertices.len()), (6, 12, 8));
        let expected = 3. * std::f64::consts::FRAC_PI_4 * (25. - offset_radius.powi(2)).abs();
        assert!((measure(&body).unwrap().volume - expected).abs() < 1e-8);
        for b in [&sheet, &body] {
            let display = tessellate(b, 0.001).unwrap();
            assert!(!display.mesh.indices.is_empty());
            assert_eq!(display.triangle_face_ids.len() * 3, display.mesh.indices.len());
        }
        assert_eq!(eval(&g, "sheet", "geometry"), sheet);
        persist(&g, "solid", "geometry");
    }
}

#[test]
fn sloped_revolution_signed_true_normal_thickness_preview_bake_cold() {
    use tomo_nurbs::brep::v2::tessellate::tessellate;
    for (t,expected) in [(0.2,4.376316940000551),(-0.2,4.56481249921594)] {
        let g=graph(vec![
            n("meridian","curve.line",&[("start",PinValue::Vec3(Vec3::new(5.,0.,3.))),("end",PinValue::Vec3(Vec3::new(4.,0.,0.)))]),
            n("sheet","nurbs.revolve",&[("angle_deg",f(90.))]),
            n("solid","nurbs.offset_shell",&[("thickness",f(t))])],
            &[("meridian","curve","sheet","curve"),("sheet","geometry","solid","brep")]);
        let sheet=eval(&g,"sheet","geometry");let solid=eval(&g,"solid","geometry");
        assert_eq!(solid.shells[0].kind,ShellKind::Outer);
        assert_eq!((solid.faces.len(),solid.vertices.len(),solid.edges.len()),(6,8,12));
        assert_eq!(solid.faces.iter().filter(|f|matches!(f.surface,Surface3D::RevolvedSurface{..})).count(),4);
        assert!((measure(&solid).unwrap().volume-expected).abs()<1e-8);
        for b in [&sheet,&solid]{let d=tessellate(b,0.002).unwrap();assert!(!d.mesh.indices.is_empty());assert_eq!(d.mesh.indices.len(),d.triangle_face_ids.len()*3);}
        assert_eq!(eval(&g,"sheet","geometry"),sheet);
        persist(&g,"sheet","geometry");persist(&g,"solid","geometry");
    }
}

#[test]
fn extracted_analytic_hemisphere_signed_offset_shell_preview_bake_cold() {
    use tomo_nurbs::brep::v2::{tessellate::tessellate,measure::spline_area_bounds};
    for (index,t,expected) in [(0.,0.2,30.17604463528119),(1.,-0.2,32.689318758153)] {
        let g=graph(vec![
            n("sphere","solid.sphere",&[("radius",f(5.))]),n("topology","brep.deconstruct_topology",&[]),
            n("select","brep.select_faces",&[("indices",PinValue::FloatList(vec![index]))]),
            n("sheet","brep.extract_faces",&[]),n("solid","nurbs.offset_shell",&[("thickness",f(t))])],
            &[("sphere","geometry","topology","geometry"),("topology","faces","select","faces"),("select","faces","sheet","faces"),("sheet","geometry","solid","brep")]);
        let source=eval(&g,"sheet","geometry");let solid=eval(&g,"solid","geometry");
        let sign=if index==0.{1.}else{-1.};
        let source_display=tessellate(&source,0.01).unwrap();assert!(source_display.mesh.positions.iter().all(|p|p[2] as f64*sign>=-1e-9));
        assert_eq!(source.shells[0].kind,ShellKind::Open);assert_eq!(source.edges.len(),1);
        let area=spline_area_bounds(&source,1e-9,1e-8).unwrap();assert!(area.lower<=50.*std::f64::consts::PI&&area.upper>=50.*std::f64::consts::PI);
        assert_eq!(solid.shells[0].kind,ShellKind::Outer);assert_eq!(solid.faces.len(),3);assert_eq!(solid.edges.len(),2);assert_eq!(solid.faces[0].inner_loops.len(),1);
        assert!((measure(&solid).unwrap().volume-expected).abs()<1e-9);
        let d=tessellate(&solid,0.01).unwrap();assert!(d.mesh.positions.iter().all(|p|p[2] as f64*sign>=-1e-9));
        assert_eq!(eval(&g,"sheet","geometry"),source);persist(&g,"solid","geometry");
    }
}
