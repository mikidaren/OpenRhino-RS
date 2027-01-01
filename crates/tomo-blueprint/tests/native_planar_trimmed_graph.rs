use tomo_blueprint::{BlueprintGraph,NodeInstance,PinValue,Wire,evaluator::brep_v2_bridge::{evaluate_exact_node,evaluate_exact_preview_batch,evaluate_exact_bake_pins,ExactOutputPin,ExactBakePin}};
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{BodyId,BrepBodyV2,Curve3D,ShellKind,Surface3D,command::{KernelCommandV2,KernelEntityV2,EntityIdV2},measure::measure,session::KernelSessionV2,validate::validate,workbench_quantities::{metrics,Quantity}};
fn n(id:&str,kind:&str,p:&[(&str,PinValue)])->NodeInstance{NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:p.iter().map(|(k,v)|((*k).into(),v.clone())).collect(),label:None}}
fn g(nodes:Vec<NodeInstance>,edges:&[(&str,&str,&str,&str)])->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"Native multi-hole planar trim".into(),description:String::new(),nodes,wires:edges.iter().map(|&(a,x,b,y)|Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}).collect()}}
fn f(x:f64)->PinValue{PinValue::Float(x)}
fn p(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(p(x,y,z))}
fn circle(id:&str,c:Vec3,r:f64)->NodeInstance{n(id,"curve.circle",&[("center",PinValue::Vec3(c)),("radius",f(r))])}
fn plate(thickness:f64)->NodeInstance{n("plate","nurbs.planar_trimmed",&[("thickness",f(thickness))])}
fn body(gr:&BlueprintGraph)->BrepBodyV2{let b=evaluate_exact_node(gr,"plate",BodyId("plate".into())).unwrap();validate(&b,1e-9).unwrap();b}
fn area(b:&BrepBodyV2)->f64 {
 let frame=b.placement.frame();let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
 let (x,y,z,o)=(frame.x_axis,frame.y_axis,frame.normal,frame.origin);
 let m=[[x.x,y.x,z.x,o.x],[x.y,y.y,z.y,o.y],[x.z,y.z,z.z,o.z],[0.,0.,0.,1.]];
 let measured=metrics(&KernelEntityV2::Body{body:b.clone()},m,identity,None);
 match measured.area_m2{Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>value,_=>panic!("native measured planar area: {:?}",measured.area_m2)}
}
fn two_holes()->BlueprintGraph{
 let c=p(0.15,0.23,0.75);
 g(vec![circle("outside",c,5.),circle("a",c+p(-2.,0.,0.),0.75),circle("b",c+p(2.,0.,0.),1.25),n("holes","list.collect_curves",&[]),plate(0.)],&[("outside","curve","plate","outer_curve"),("a","curve","holes","c0"),("b","curve","holes","c1"),("holes","curves","plate","holes")])
}
#[test]
fn ordinary_decimal_plane_two_circle_collection_has_true_inner_loops_and_native_area(){
 let b=body(&two_holes());assert_eq!(b.shells[0].kind,ShellKind::Open);assert_eq!(b.faces.len(),1);assert_eq!(b.faces[0].inner_loops.len(),2);
 assert!(matches!(b.faces[0].surface,Surface3D::Plane{..}));assert!(b.edges.iter().all(|e|matches!(e.curve,Curve3D::Arc{..}|Curve3D::Circle{..})));
 assert!((area(&b)-(25.-0.75_f64.powi(2)-1.25_f64.powi(2))*std::f64::consts::PI).abs()<1e-8);
}
fn oblique(thickness:f64)->BlueprintGraph{
 let c=p(0.15,0.23,0.75);
 let rotate=|id|n(id,"transform.rotate_axis",&[("origin",v(0.,0.,0.)),("axis",v(1.,0.,0.)),("angle_deg",f(30.))]);
 g(vec![circle("outer",c,6.),circle("hole",c,0.75),n("copy","transform.move",&[("offset",PinValue::Vec3List(vec![p(-2.,-2.,0.),p(2.,-2.,0.),p(-2.,2.,0.),p(2.,2.,0.)]))]),rotate("outer_turn"),rotate("holes_turn"),plate(thickness)],&[("outer","curve","outer_turn","geometry"),("hole","curve","copy","geometry"),("copy","geometry","holes_turn","geometry"),("outer_turn","geometry","plate","outer_curve"),("holes_turn","geometry","plate","holes")])
}
#[test]
fn oblique_four_holes_have_real_sheet_and_signed_thickness_solids_and_cold_reopen(){
 let expected=(36.-4.*0.75_f64.powi(2))*std::f64::consts::PI;
 let normal=Vec3::unit_z().rotate_axis(Vec3::unit_x(),30_f64.to_radians());
 let center=p(0.15,0.23,0.75).rotate_axis(Vec3::unit_x(),30_f64.to_radians());
 for thickness in [0.,0.5,-0.35] {
  let gr=oblique(thickness);let b=body(&gr);let frame=b.placement.frame();
  assert!(frame.normal.distance(normal)<1e-9);assert!(frame.origin.distance(center)<1e-9);
  let heights=b.vertices.iter().map(|x|(b.placement.world_point(x.position).unwrap()-center).dot(normal)).collect::<Vec<_>>();
  let lo=heights.iter().copied().fold(f64::INFINITY,f64::min);let hi=heights.iter().copied().fold(f64::NEG_INFINITY,f64::max);
  assert!((lo-(-thickness).min(0.)).abs()<1e-8);assert!((hi-(-thickness).max(0.)).abs()<1e-8);
  let caps=b.faces.iter().filter(|face|matches!(face.surface,Surface3D::Plane{..})).collect::<Vec<_>>();
  assert_eq!(caps.len(),if thickness==0.{1}else{2});assert!(caps.iter().all(|face|face.inner_loops.len()==4));
  if thickness==0. {assert_eq!(b.shells[0].kind,ShellKind::Open);assert!((area(&b)-expected).abs()<1e-8);}
  else {assert_eq!(b.shells[0].kind,ShellKind::Outer);assert!((measure(&b).unwrap().volume-expected*thickness.abs()).abs()<1e-8);}
  let id=BodyId("persisted".into());let p=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"plate".into(),port:"brep".into(),body:id.clone()}]).unwrap();
  assert!(p.diagnostics.is_empty(),"{:?}",p.diagnostics);
  let out=evaluate_exact_bake_pins(&gr,&[ExactBakePin{node:"plate",port:"geometry",body:&id,item:None}]).unwrap();assert_eq!(p.bodies,out);
  let mut doc=KernelSessionV2::new("multi-hole").unwrap();doc.import_bodies_atomic_at(0,out.clone()).unwrap();
  let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&out[0]);
  cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&out[0]);
 }
}
#[test]
fn authored_plane_opposite_hole_winding_and_direct_single_circle_stay_supported(){
 let frame=Plane::from_origin_normal(p(3.25,-1.15,2.05),p(0.2,0.3,0.9).normalize());
 let hole_frame=Plane{origin:frame.origin+frame.x_axis*1.5,x_axis:frame.x_axis,y_axis:-frame.y_axis,normal:-frame.normal};
 let gr=g(vec![n("outer","curve.circle_plane",&[("plane",PinValue::Plane(frame)),("radius",f(4.))]),n("hole","curve.circle_plane",&[("plane",PinValue::Plane(hole_frame)),("radius",f(1.))]),plate(0.25)],&[("outer","curve","plate","outer_curve"),("hole","curve","plate","holes")]);
 let b=body(&gr);assert_eq!(b.shells[0].kind,ShellKind::Outer);assert!((measure(&b).unwrap().volume-15.*std::f64::consts::PI*0.25).abs()<1e-8);
}
#[test]
fn real_overlapping_or_noncoplanar_holes_are_refused_instead_of_silently_projected(){
 let mut overlap=two_holes();overlap.nodes[2].params.insert("center".into(),v(-1.5,0.23,0.75));
 assert!(evaluate_exact_node(&overlap,"plate",BodyId("overlap".into())).is_err());
 let mut noncoplanar=two_holes();noncoplanar.nodes[2].params.insert("center".into(),v(2.15,0.23,0.751));
 assert!(evaluate_exact_node(&noncoplanar,"plate",BodyId("skew".into())).is_err());
}

fn rect(id:&str, c:Vec3, width:f64, depth:f64)->NodeInstance{
    n(id,"curve.rectangle",&[("center",PinValue::Vec3(c)),("width",f(width)),("depth",f(depth))])
}
fn mixed_slab(thickness:f64, angle:f64)->BlueprintGraph {
    let c=p(1.25,-2.35,1.37);
    let rotate=|id|n(id,"transform.rotate_axis",&[("origin",PinValue::Vec3(c)),("axis",v(1.,0.,0.))]);
    g(vec![rect("outer",c,8.,6.),circle("round",c+p(-2.,0.,0.),0.8),rect("square",c+p(2.,0.,0.),1.4,1.4),
        n("angle","input.float_slider",&[("value",f(angle)),("min",f(-90.)),("max",f(90.))]),
        n("thickness","input.float_slider",&[("value",f(thickness)),("min",f(-0.5)),("max",f(0.5))]),
        rotate("outer-turn"),rotate("round-turn"),rotate("square-turn"),n("holes","list.collect_curves",&[]),plate(0.)],
        &[("outer","curve","outer-turn","geometry"),("round","curve","round-turn","geometry"),("square","curve","square-turn","geometry"),
          ("angle","value","outer-turn","angle_deg"),("angle","value","round-turn","angle_deg"),("angle","value","square-turn","angle_deg"),
          ("outer-turn","geometry","plate","outer_curve"),("round-turn","geometry","holes","c0"),("square-turn","geometry","holes","c1"),
          ("holes","curves","plate","holes"),("thickness","value","plate","thickness")])
}
#[test]
fn rectangular_slab_mixed_holes_signed_slider_thickness_and_oblique_plane_reopen(){
    let expected=48.-1.4_f64.powi(2)-std::f64::consts::PI*0.8_f64.powi(2);
    let center=p(1.25,-2.35,1.37);
    for (thickness,angle) in [(0.,30_f64),(0.25,30.),(-0.25,30.),(0.25,0.)]{
        let gr=mixed_slab(thickness,angle);
        let b=body(&gr);
        let normal=Vec3::unit_z().rotate_axis(Vec3::unit_x(),angle.to_radians());
        assert!(b.placement.frame().normal.distance(normal)<1e-9);
        let world=b.vertices.iter().map(|v|b.placement.world_point(v.position).unwrap()).collect::<Vec<_>>();
        for corner in [p(-4.,-3.,0.),p(4.,-3.,0.),p(4.,3.,0.),p(-4.,3.,0.),
                       p(1.3,-0.7,0.),p(2.7,-0.7,0.),p(2.7,0.7,0.),p(1.3,0.7,0.)] {
            let target=center+corner.rotate_axis(Vec3::unit_x(),angle.to_radians());
            assert!(world.iter().any(|&v|v.distance(target)<1e-9),"missing real boundary vertex {target:?}");
        }
        let heights=world.iter().map(|v|(*v-center).dot(normal));
        let (lo,hi)=heights.fold((f64::INFINITY,f64::NEG_INFINITY),|(lo,hi),h|(lo.min(h),hi.max(h)));
        assert!((lo-(-thickness).min(0.)).abs()<1e-8 && (hi-(-thickness).max(0.)).abs()<1e-8);
        let caps=b.faces.iter().filter(|face|face.inner_loops.len()==2).count();
        assert_eq!(caps,if thickness==0.{1}else{2});
        if thickness==0.{assert_eq!(b.shells[0].kind,ShellKind::Open);assert!((area(&b)-expected).abs()<1e-8);}
        else{assert_eq!(b.shells[0].kind,ShellKind::Outer);assert!((measure(&b).unwrap().volume-expected*thickness.abs()).abs()<1e-8);}
        let id=BodyId("persisted-slab".into());
        let preview=evaluate_exact_preview_batch(&gr,&[ExactOutputPin{node:"plate".into(),port:"brep".into(),body:id.clone()}]).unwrap();
        assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
        let out=evaluate_exact_bake_pins(&gr,&[ExactBakePin{node:"plate",port:"geometry",body:&id,item:None}]).unwrap();
        assert_eq!(preview.bodies,out);
        let mut doc=KernelSessionV2::new("mixed-slab").unwrap();
        doc.import_bodies_atomic_at(0,out.clone()).unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&out[0]);
        cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
        cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(),&out[0]);
    }
}
#[test]
fn rectangular_no_hole_and_single_round_or_rectangular_hole_stay_analytic(){
    let c=p(0.15,0.23,0.75);
    for (hole,expected) in [(None,48.),(Some(circle("hole",c,0.8)),48.-std::f64::consts::PI*0.64),
                            (Some(rect("hole",c,1.4,1.4)),48.-1.96)]{
        let mut nodes=vec![rect("outer",c,8.,6.),plate(0.)];
        let mut wires=vec![("outer","curve","plate","outer_curve")];
        let count=usize::from(hole.is_some());
        if let Some(h)=hole{nodes.push(h);wires.push(("hole","curve","plate","holes"));}
        let b=body(&g(nodes,&wires));assert_eq!(b.shells[0].kind,ShellKind::Open);
        assert_eq!(b.faces[0].inner_loops.len(),count);assert!((area(&b)-expected).abs()<1e-8);
    }
    let gr=g(vec![circle("outer",c,4.),rect("hole",c,1.4,1.4),plate(0.25)],
        &[("outer","curve","plate","outer_curve"),("hole","curve","plate","holes")]);
    assert!((measure(&body(&gr)).unwrap().volume-(16.*std::f64::consts::PI-1.96)*0.25).abs()<1e-8);
}
#[test]
fn real_invalid_rectangular_holes_are_not_projected_or_clipped(){
    let c=p(0.15,0.23,0.75);
    for hc in [c+p(0.,0.,0.001),c+p(4.,0.,0.)]{
        let gr=g(vec![rect("outer",c,8.,6.),rect("hole",hc,1.4,1.4),plate(0.25)],
            &[("outer","curve","plate","outer_curve"),("hole","curve","plate","holes")]);
        assert!(evaluate_exact_node(&gr,"plate",BodyId("invalid".into())).is_err());
    }
}

#[test]
fn ordinary_pentagonal_slab_and_triangular_hole_use_exact_line_spans(){
    let c=p(0.15,0.23,0.75);
    let polygon=|id,radius,sides|n(id,"curve.polygon",&[("center",PinValue::Vec3(c)),("radius",f(radius)),("sides",PinValue::Int(sides))]);
    let gr=g(vec![polygon("outer",4.,5),polygon("hole",1.,3),plate(0.)],
        &[("outer","curve","plate","outer_curve"),("hole","curve","plate","holes")]);
    let b=body(&gr);
    let expected=0.5*(5.*16.*(std::f64::consts::TAU/5.).sin()-3.*(std::f64::consts::TAU/3.).sin());
    assert_eq!(b.faces[0].inner_loops.len(),1);assert_eq!(b.edges.len(),8);
    assert!((area(&b)-expected).abs()<1e-8);
}

#[test]
fn authored_point_list_floorplate_fixture_mixed_holes_and_signed_slider() {
    let mut graph: BlueprintGraph = serde_json::from_str(include_str!(
        "../../../apps/desktop/proofs/fixtures/native-point-mixed-slab.orbp"
    )).unwrap();
    let expected = 48.0 - 1.96 - std::f64::consts::PI * 0.64;
    for thickness in [0.0_f64, -0.25, 0.25] {
        graph.nodes.iter_mut().find(|node| node.id == "thickness").unwrap()
            .params.insert("value".into(), f(thickness));
        let b = body(&graph);
        let normal = b.placement.frame().normal;
        assert!(normal.distance(Vec3::unit_z()) < 1e-9);
        let world = b.vertices.iter().map(|vertex|
            b.placement.world_point(vertex.position).unwrap()).collect::<Vec<_>>();
        for corner in [p(0.15,0.23,0.75),p(8.15,0.23,0.75),p(8.15,6.23,0.75),
                       p(0.15,6.23,0.75),p(5.45,2.53,0.75),p(6.85,2.53,0.75),
                       p(6.85,3.93,0.75),p(5.45,3.93,0.75)] {
            assert!(world.iter().any(|q| q.distance(corner) < 1e-9));
        }
        let lo = world.iter().map(|q| q.z).fold(f64::INFINITY, f64::min);
        let hi = world.iter().map(|q| q.z).fold(f64::NEG_INFINITY, f64::max);
        assert!((lo - (0.75 - thickness.max(0.0))).abs() < 1e-9);
        assert!((hi - (0.75 - thickness.min(0.0))).abs() < 1e-9);
        let trimmed_faces = b.faces.iter().filter(|face| face.inner_loops.len() == 2).count();
        if thickness == 0.0 {
            assert_eq!(trimmed_faces, 1);
            assert_eq!(b.shells[0].kind, ShellKind::Open);
            assert!((area(&b) - expected).abs() < 1e-8);
        } else {
            assert_eq!(trimmed_faces, 2);
            assert_eq!(b.shells[0].kind, ShellKind::Outer);
            assert!((measure(&b).unwrap().volume - expected * thickness.abs()).abs() < 1e-8);
        }
        assert!(b.edges.iter().any(|edge| matches!(edge.curve, Curve3D::Line { .. })));
        assert!(b.edges.iter().any(|edge| matches!(edge.curve, Curve3D::Arc { .. } | Curve3D::Circle { .. })));
        let id = BodyId("authored-floorplate".into());
        let preview = evaluate_exact_preview_batch(&graph, &[ExactOutputPin {
            node: "plate".into(), port: "brep".into(), body: id.clone()
        }]).unwrap();
        assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
        let baked = evaluate_exact_bake_pins(&graph, &[ExactBakePin {
            node: "plate", port: "geometry", body: &id, item: None
        }]).unwrap();
        assert_eq!(preview.bodies, baked);
        let mut doc = KernelSessionV2::new("authored-floorplate").unwrap();
        doc.import_bodies_atomic_at(0, baked.clone()).unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("floorplate-cold",
            &doc.export_checkpoint_json().unwrap()).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(), &baked[0]);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(), &baked[0]);
    }
}
