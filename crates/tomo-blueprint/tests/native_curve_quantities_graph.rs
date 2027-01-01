use tomo_blueprint::{evaluator::brep_v2_bridge::{evaluate_exact_node,evaluate_exact_preview_batch,CurveQuantityRow,ExactOutputPin,ExactPreviewVisualValue},BlueprintGraph,NodeInstance,PinValue,Wire};
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{BodyId,measure::measure,workbench_quantities::Quantity};
fn n(id:&str,kind:&str,values:&[(&str,PinValue)])->NodeInstance{
    NodeInstance{id:id.into(),kind:kind.into(),position:[0.;2],params:values.iter().map(|(key,value)|((*key).into(),value.clone())).collect(),label:None}
}
fn f(v:f64)->PinValue{PinValue::Float(v)}
fn v(x:f64,y:f64,z:f64)->PinValue{PinValue::Vec3(Vec3::new(x,y,z))}
fn w(a:&str,x:&str,b:&str,y:&str)->Wire{Wire{id:format!("{a}.{x}/{b}.{y}"),from_node:a.into(),from_pin:x.into(),to_node:b.into(),to_pin:y.into()}}
fn g(nodes:Vec<NodeInstance>,wires:Vec<Wire>)->BlueprintGraph{BlueprintGraph{version:"1".into(),name:"Curve quantities".into(),description:String::new(),nodes,wires}}
fn pin(node:&str,port:&str)->ExactOutputPin{ExactOutputPin{node:node.into(),port:port.into(),body:BodyId(format!("{node}:{port}"))}}
fn report(graph:&BlueprintGraph,node:&str)->Vec<CurveQuantityRow>{
    let r=evaluate_exact_preview_batch(graph,&[pin(node,"curve_quantity_report")]).unwrap();
    assert!(r.diagnostics.is_empty(),"{:?}",r.diagnostics);assert!(r.bodies.is_empty());
    let ExactPreviewVisualValue::CurveQuantities(rows)=&r.visuals[0].value else{panic!("native curve quantity report")};
    rows.clone()
}
fn q(quantity:Quantity)->f64{match quantity{Quantity::AnalyticNumeric{value}|Quantity::NumericIntegral{value}=>value,_=>panic!("native scalar expected: {quantity:?}")}}
fn near(a:f64,b:f64){assert!((a-b).abs()<1e-8*(1.+b.abs()),"{a} != {b}");}
fn box_node(id:&str)->NodeInstance{n(id,"solid.box",&[("width",f(1.)),("depth",f(2.)),("height",f(3.))])}
fn line(id:&str)->NodeInstance{n(id,"curve.line",&[("start",v(0.,0.,0.)),("end",v(3.,4.,0.))])}
#[test]
fn three_four_five_line_drives_box_width_and_remains_read_only(){
    let mut graph=g(vec![line("line"),n("length","curve.length",&[]),n("divide","math.div",&[("b",f(5.))]),box_node("box")],
        vec![w("line","curve","length","curve"),w("length","length","divide","a"),w("divide","result","box","width")]);
    for (scale,len,width) in [(1.,5.,1.),(2.,10.,2.)]{
        graph.nodes[0].params.insert("end".into(),v(3.*scale,4.*scale,0.));
        let row=report(&graph,"length")[0].clone();
        assert!(matches!(row.length_m,Quantity::AnalyticNumeric{..}));near(q(row.length_m),len);
        assert!(matches!(row.area_m2,Quantity::NotApplicable));assert!(matches!(row.perimeter_m,Quantity::NotApplicable));
        let body=evaluate_exact_node(&graph,"box",BodyId("driven".into())).unwrap();
        near(measure(&body).unwrap().volume,width*6.);
    }
}
#[test]
fn native_circle_and_quarter_arc_have_analytic_lengths(){
    let graph=g(vec![
        n("circle","curve.circle",&[("radius",f(2.)),("center",v(5.,7.,9.))]),
        n("arc","curve.arc",&[("radius",f(2.)),("start_deg",f(0.)),("end_deg",f(90.))]),
        n("circle_quantity","math.section_props_2d",&[]),n("arc_length","curve.length",&[]),
    ],vec![w("circle","curve","circle_quantity","curve"),w("arc","curve","arc_length","curve")]);
    let circle=report(&graph,"circle_quantity")[0].clone();
    near(q(circle.length_m),4.*std::f64::consts::PI);near(q(circle.area_m2),4.*std::f64::consts::PI);
    near(q(circle.perimeter_m),4.*std::f64::consts::PI);assert_eq!(circle.centroid_m,Some([5.,7.,9.]));
    assert!(matches!(circle.ixx_m4,Quantity::Unavailable));
    let arc=report(&graph,"arc_length")[0].clone();near(q(arc.length_m),std::f64::consts::PI);
    assert!(matches!(arc.area_m2,Quantity::NotApplicable));
}
#[test]
fn section_rectangle_real_area_centroid_moments_and_tilted_planar_contour(){
    let frame=Plane{origin:Vec3::new(0.15,0.23,1.2),x_axis:Vec3::new(1.,0.,0.),y_axis:Vec3::new(0.,0.6,0.8),normal:Vec3::new(0.,-0.8,0.6)};
    let graph=g(vec![
        n("rect","curve.rectangle",&[("width",f(6.)),("depth",f(4.)),("center",v(10.,-2.,3.))]),
        n("tilted","curve.rectangle_plane",&[("width",f(6.)),("depth",f(4.)),("plane",PinValue::Plane(frame))]),
        n("section","math.section_props_2d",&[]),n("tilt_section","math.section_props_2d",&[]),
        n("divide","math.div",&[("b",f(6.))]),box_node("area_box"),
    ],vec![w("rect","curve","section","curve"),w("tilted","curve","tilt_section","curve"),w("tilt_section","area","divide","a"),w("divide","result","area_box","width")]);
    let flat=report(&graph,"section")[0].clone();
    near(q(flat.area_m2),24.);near(q(flat.perimeter_m),20.);near(q(flat.ixx_m4),32.);near(q(flat.iyy_m4),72.);
    near(q(flat.section_modulus_x_m3),16.);near(q(flat.section_modulus_y_m3),24.);
    let c=flat.centroid_m.unwrap();near(c[0],10.);near(c[1],-2.);near(c[2],3.);
    let tilt=report(&graph,"tilt_section")[0].clone();
    near(q(tilt.area_m2),24.);near(q(tilt.perimeter_m),20.);
    let c=tilt.centroid_m.unwrap();near(c[0],0.15);near(c[1],0.23);near(c[2],1.2);
    assert!(matches!(tilt.ixx_m4,Quantity::Unavailable),"undefined XY section axis");
    near(measure(&evaluate_exact_node(&graph,"area_box",BodyId("area".into())).unwrap()).unwrap().volume,24.);
}
#[test]
fn native_spline_integral_and_matched_curve_order_are_preserved(){
    let graph=g(vec![line("line"),n("parabola","curve.parabola",&[("span",f(6.)),("height",f(2.))]),
        n("collect","list.collect_curves",&[]),n("q","curve.length",&[])],
        vec![w("line","curve","collect","c0"),w("parabola","curve","collect","c1"),w("collect","curves","q","curve")]);
    let rows=report(&graph,"q");assert_eq!(rows.len(),2);near(q(rows[0].length_m),5.);
    assert!(matches!(rows[1].length_m,Quantity::NumericIntegral{value} if value>6.&&value<10.));
}
#[test]
fn nonplanar_or_open_section_not_zero_and_unrelated_length_remains_available(){
    let graph=g(vec![
        line("line"),n("closed3d","curve.polyline",&[("points_json",PinValue::String("[[0,0,0],[4,0,0],[4,3,2],[0,3,0]]".into())),("closed",PinValue::Bool(true))]),
        n("section","math.section_props_2d",&[]),n("length","curve.length",&[]),n("space_section","math.section_props_2d",&[]),
        box_node("invalid"),box_node("healthy"),
    ],vec![w("line","curve","section","curve"),w("line","curve","length","curve"),w("closed3d","curve","space_section","curve"),w("section","area","invalid","width"),w("length","length","healthy","width")]);
    assert!(matches!(report(&graph,"section")[0].area_m2,Quantity::NotApplicable));
    let spatial=report(&graph,"space_section")[0].clone();
    assert!(matches!(spatial.area_m2,Quantity::NotApplicable));assert!(q(spatial.length_m)>14.);
    let batch=evaluate_exact_preview_batch(&graph,&[pin("invalid","geometry"),pin("healthy","geometry")]).unwrap();
    assert_eq!(batch.bodies.len(),1);near(measure(&batch.bodies[0]).unwrap().volume,30.);
    assert_eq!(batch.diagnostics.len(),1);assert_eq!(batch.diagnostics[0].node,"invalid");
}
