use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        bake_exact_node, evaluate_exact_node, evaluate_exact_preview_batch, ExactOutputPin,
        ExactPreviewVisualValue,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelLocalPlaneV2},
        session::{ExactReplacementV2, KernelSessionV2},
        validate::validate,
        BodyId, Curve3D, ShellKind,
    },
    NurbsCurve,
};

fn node(id: &str, kind: &str, values: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(), kind: kind.into(), position: [0.; 2],
        params: values.iter().map(|(key,value)| ((*key).into(),value.clone())).collect(),
        label: None,
    }
}

fn graph(nodes: Vec<NodeInstance>, wires: &[(&str,&str,&str,&str)]) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(), name: "Native Fillet Corners".into(), description: String::new(), nodes,
        wires: wires.iter().map(|&(a,x,b,y)| Wire {
            id: format!("{a}.{x}/{b}.{y}"), from_node: a.into(), from_pin: x.into(),
            to_node: b.into(), to_pin: y.into(),
        }).collect(),
    }
}

fn p(x: f64,y: f64,z: f64) -> Vec3 { Vec3::new(x,y,z) }
fn polyline(id: &str, points: &str, closed: bool) -> NodeInstance {
    node(id,"curve.polyline",&[
        ("points_json",PinValue::String(points.into())),("closed",PinValue::Bool(closed)),
    ])
}
fn fillet(radius: f64) -> NodeInstance {
    node("fillet","curve.fillet_corners",&[("radius",PinValue::Float(radius))])
}
fn extrude(direction: Vec3) -> NodeInstance {
    node("wall","solid.extrude",&[
        ("direction",PinValue::Vec3(direction)),("cap",PinValue::Bool(false)),
    ])
}
fn request(node: &str, port: &str) -> ExactOutputPin {
    ExactOutputPin { node: node.into(), port: port.into(), body: BodyId(format!("preview:{node}")) }
}
fn visual(g: &BlueprintGraph, id: &str, port: &str) -> ExactPreviewVisualValue {
    let result = evaluate_exact_preview_batch(g,&[request(id,port)]).unwrap();
    assert!(result.diagnostics.is_empty(),"{:?}",result.diagnostics);
    assert!(result.bodies.is_empty());
    result.visuals.into_iter().next().unwrap().value
}
fn curve(g: &BlueprintGraph, id: &str, port: &str) -> Curve3D {
    let ExactPreviewVisualValue::Native(KernelEntityV2::Curve { curve,.. }) = visual(g,id,port)
        else { panic!("expected native Curve"); };
    curve
}
fn nurbs(value: &Curve3D) -> &NurbsCurve {
    let Curve3D::NurbsCurve { curve } = value else { panic!("expected true rational NURBS"); };
    assert!(curve.degree == 2 && curve.control_points.iter().any(|p| p.weight != 1.));
    curve
}

fn cad_command(id: EntityIdV2, radius: f64) -> KernelCommandV2 {
    let plane = Plane::xy();
    KernelCommandV2::ReplaceExact {
        edit: ExactReplacementV2::FilletCorners {
            sources: vec![id], output_prefix: "cad-fillet".into(),
            chart: KernelLocalPlaneV2 {
                origin: plane.origin,x_axis: plane.x_axis,y_axis: plane.y_axis,normal: plane.normal,
            },
            radius,
        },
    }
}

fn cad_oracle(input: &Curve3D, radius: f64) -> Curve3D {
    // Independent production CAD command path, not a second Blueprint eval.
    let id=EntityIdV2("cad-source".into());
    let output=EntityIdV2("cad-fillet:1".into());
    let mut doc=KernelSessionV2::new("cad-oracle").unwrap();
    doc.import_entities_atomic_at(0,vec![KernelEntityV2::Curve { id:id.clone(),curve:input.clone() }]).unwrap();
    doc.execute(cad_command(id.clone(),radius)).unwrap();
    let Some(KernelEntityV2::Curve { curve,.. })=doc.entity(&output) else { panic!("CAD curve"); };
    let result=curve.clone();
    doc.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(doc.entity(&id),Some(&KernelEntityV2::Curve { id:id.clone(),curve:input.clone() }));
    assert!(doc.entity(&output).is_none());
    result
}

#[test]
fn open_l_slider_drives_real_tangent_arcs_divide_and_native_open_extrusion() {
    let mut g=graph(vec![
        polyline("source","[[0,0,0],[4,0,0],[4,3,0]]",false),
        node("radius","input.float_slider",&[("value",PinValue::Float(0.5))]),
        fillet(0.5),node("divide","list.curve_divide",&[("count",PinValue::Int(7))]),extrude(p(0.,0.,2.)),
    ],&[("source","curve","fillet","curve"),("radius","value","fillet","radius"),
        ("fillet","curve","divide","curve"),("fillet","curve","wall","curve")]);
    let original=curve(&g,"source","curve");
    for radius in [0.5,0.75] {
        g.nodes.iter_mut().find(|n| n.id=="radius").unwrap().params.insert("value".into(),PinValue::Float(radius));
        let result=curve(&g,"fillet","curve");
        assert_eq!(result,cad_oracle(&original,radius));
        let c=nurbs(&result);
        assert!(!c.closed && c.start_point()==p(0.,0.,0.) && c.end_point()==p(4.,3.,0.));
        assert_eq!(c.domain(),(0.,3.));
        assert!(c.evaluate(1.).distance(p(4.-radius,0.,0.))<1e-9);
        assert!(c.evaluate(2.).distance(p(4.,radius,0.))<1e-9);
        for i in 0..=32 {
            let q=c.evaluate(1.+i as f64/32.);
            assert!((q.distance(p(4.-radius,radius,0.))-radius).abs()<1e-9,"radius changed: {q:?}");
        }
        let ExactPreviewVisualValue::Points(stations)=visual(&g,"divide","points") else { panic!("native curve divide"); };
        assert_eq!(stations.len(),7);
        assert!(stations[0].distance(c.start_point())<1e-9 && stations[6].distance(c.end_point())<1e-9);
        let wall=evaluate_exact_node(&g,"wall",BodyId("wall".into())).unwrap();
        validate(&wall,1e-9).unwrap();
        assert_eq!(wall.shells[0].kind,ShellKind::Open);
        assert_eq!(curve(&g,"source","curve"),original);
    }
}

#[test]
fn tilted_closed_rectangle_keeps_true_rational_arcs_and_atomic_open_shell_history() {
    let frame=Plane { origin:p(0.15,0.23,1.2), x_axis:p(1.,0.,0.),y_axis:p(0.,0.6,0.8),normal:p(0.,-0.8,0.6) };
    let mut g=graph(vec![
        node("source","curve.rectangle_plane",&[("plane",PinValue::Plane(frame)),("width",PinValue::Float(6.)),("depth",PinValue::Float(4.))]),
        fillet(1.),extrude(frame.normal*2.),
    ],&[("source","curve","fillet","curve"),("fillet","curve","wall","curve")]);
    let original=curve(&g,"source","curve");
    for radius in [1.,1.25] {
        g.nodes[1].params.insert("radius".into(),PinValue::Float(radius));
        let result=curve(&g,"fillet","curve");
        assert_eq!(result,cad_oracle(&original,radius));
        let c=nurbs(&result);
        assert!(c.closed && c.start_point().distance(c.end_point())<1e-9);
        // Each of the four circular spans remains on the authored tilted
        // construction plane and carries the requested physical radius.
        for (i,(x,y)) in [(3.-radius,-2.+radius),(3.-radius,2.-radius),(-3.+radius,2.-radius),(-3.+radius,-2.+radius)].into_iter().enumerate() {
            let center=frame.point_at(x,y);
            for step in 0..=16 {
                let q=c.evaluate(2.*i as f64+1.+step as f64/16.);
                assert!((q.distance(center)-radius).abs()<1e-8);
                assert!((q-frame.origin).dot(frame.normal).abs()<1e-8);
            }
        }
        let wall=evaluate_exact_node(&g,"wall",BodyId("wall".into())).unwrap();
        validate(&wall,1e-9).unwrap();
        assert_eq!(wall.shells[0].kind,ShellKind::Open);
        assert_eq!(curve(&g,"source","curve"),original);
        let mut doc=KernelSessionV2::new("rounded-wall").unwrap();
        bake_exact_node(&g,"wall",wall.id.clone(),&mut doc,0).unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold-rounded-wall",&doc.export_checkpoint_json().unwrap()).unwrap();
        let id=EntityIdV2::from(&wall.id);
        assert_eq!(cold.body(&id).unwrap(),&wall);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(),0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(),&wall);
    }
}

#[test]
fn spatial_obtuse_and_non_coplanar_turns_match_cad_without_flattening() {
    let g=graph(vec![
        polyline("source","[[0,0,0],[8,0,0],[4,4,0],[4,4,6]]",false),fillet(1.),
    ],&[("source","curve","fillet","curve")]);
    let original=curve(&g,"source","curve");
    let result=curve(&g,"fillet","curve");
    assert_eq!(result,cad_oracle(&original,1.));
    let c=nurbs(&result);
    assert_eq!(c.start_point(),p(0.,0.,0.));
    assert_eq!(c.end_point(),p(4.,4.,6.));
    assert!(c.control_points.iter().any(|q|q.pos.z>0. && q.pos.z<6.));
    assert_eq!(curve(&g,"source","curve"),original);
}

#[test]
fn matched_authored_curves_preserve_order_and_radius_lists() {
    let g=graph(vec![
        polyline("source","[[0,0,0],[4,0,0],[4,3,0]]",false),
        node("move","transform.move",&[("offset",PinValue::Vec3List(vec![p(0.,0.,0.),p(0.,0.,2.)]))]),
        node("fillet","curve.fillet_corners",&[("radius",PinValue::FloatList(vec![0.5,0.75]))]),
    ],&[("source","curve","move","geometry"),("move","geometry","fillet","curve")]);
    let ExactPreviewVisualValue::Curves(inputs)=visual(&g,"move","geometry") else { panic!("ordered input list"); };
    let ExactPreviewVisualValue::Curves(outputs)=visual(&g,"fillet","curve") else { panic!("ordered result list"); };
    assert_eq!(outputs.len(),2);
    for ((before,after),radius) in inputs.iter().zip(&outputs).zip([0.5,0.75]) {
        let (KernelEntityV2::Curve { curve:before,.. },KernelEntityV2::Curve { curve:after,.. })=(before,after) else { panic!("native curve list"); };
        assert_eq!(after,&cad_oracle(before,radius));
    }
}

#[test]
fn impossible_radius_rejects_without_hiding_healthy_sibling_or_publishing_partial_body() {
    let g=graph(vec![
        polyline("source","[[0,0,0],[4,0,0],[4,3,0]]",false),
        fillet(8.),extrude(p(0.,0.,2.)),
    ],&[("source","curve","fillet","curve"),("fillet","curve","wall","curve")]);
    let result=evaluate_exact_preview_batch(&g,&[request("fillet","curve"),request("source","curve"),request("wall","geometry")]).unwrap();
    assert_eq!(result.diagnostics.len(),2);
    assert!(result.bodies.is_empty());
    assert_eq!(result.visuals.len(),1);
    assert_eq!(result.visuals[0].pin.node,"source");
    let mut doc=KernelSessionV2::new("invalid-rounded-wall").unwrap();
    let before=doc.export_checkpoint_json().unwrap();
    assert!(bake_exact_node(&g,"wall",BodyId("wall".into()),&mut doc,0).is_err());
    assert_eq!(doc.export_checkpoint_json().unwrap(),before);
    assert_eq!(doc.revision(),0);
}

#[test]
fn saved_legacy_samples_parameter_and_wire_do_not_change_native_geometry() {
    let mut g=graph(vec![
        polyline("source","[[0,0,0],[4,0,0],[4,3,0]]",false),fillet(0.5),
    ],&[("source","curve","fillet","curve")]);
    let expected=curve(&g,"fillet","curve");
    let old_fillet=g.nodes.iter_mut().find(|n|n.id=="fillet").unwrap();
    old_fillet.params.insert("samples".into(),PinValue::Int(8));
    assert_eq!(curve(&g,"fillet","curve"),expected);
    g.nodes.push(node("legacy-samples","input.int_slider",&[("value",PinValue::Int(8))]));
    g.wires.push(Wire { id:"saved-samples-wire".into(),from_node:"legacy-samples".into(),
        from_pin:"value".into(),to_node:"fillet".into(),to_pin:"samples".into() });
    let old_graph=serde_json::to_string(&g).unwrap();
    let reopened:BlueprintGraph=serde_json::from_str(&old_graph).unwrap();
    assert_eq!(reopened,g,"legacy parameter and existing wire stay in the saved graph");
    assert_eq!(curve(&reopened,"fillet","curve"),expected);
    g.nodes.last_mut().unwrap().params.insert("value".into(),PinValue::Int(1000));
    assert_eq!(curve(&g,"fillet","curve"),expected);
}
