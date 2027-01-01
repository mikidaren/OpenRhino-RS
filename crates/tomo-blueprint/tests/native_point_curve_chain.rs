use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        evaluate_exact_node, evaluate_exact_preview_batch, ExactOutputPin, ExactPreviewVisualValue,
    },
    BlueprintGraph,
};
use tomo_geom::Vec3;
use tomo_nurbs::{brep::v2::{
    command::KernelEntityV2, validate::validate, BodyId, Curve3D, ShellKind,
}, NurbsCurve};

fn graph(nodes: Vec<serde_json::Value>, wires: &[(&str, &str, &str, &str)]) -> BlueprintGraph {
    serde_json::from_value(serde_json::json!({
        "version": "1", "name": "Native point curves", "description": "", "nodes": nodes,
        "wires": wires.iter().enumerate().map(|(i, (a, x, b, y))|
            serde_json::json!({"id": i.to_string(), "from_node": a, "from_pin": x,
                "to_node": b, "to_pin": y})).collect::<Vec<_>>(),
    })).unwrap()
}

fn node(id: &str, kind: &str, params: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"id":id,"kind":kind,"position":[0,0],"params":params})
}

fn exact_curve(graph: &BlueprintGraph, node: &str) -> NurbsCurve {
    let response = evaluate_exact_preview_batch(graph, &[ExactOutputPin {
        node: node.into(), port: "curve".into(), body: BodyId("guide".into()),
    }]).unwrap();
    assert!(response.diagnostics.is_empty(), "{:?}", response.diagnostics);
    assert!(response.bodies.is_empty());
    let ExactPreviewVisualValue::Native(KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve }, ..
    }) = &response.visuals[0].value else { panic!("expected native NURBS") };
    curve.clone()
}

fn point_curve(kind: &str, points: &[Vec3], closed: bool, samples: usize) -> BlueprintGraph {
    graph(vec![
        node("source",kind,serde_json::json!({
            "points":{"kind":"Vec3List","value":points},
            "closed":{"kind":"Bool","value":closed},
            "samples":{"kind":"Int","value":samples},
        })),
        node("wall","nurbs.extrude",serde_json::json!({
            "direction":{"kind":"Vec3","value":{"x":0,"y":0,"z":2}},
        })),
    ], &[("source","curve","wall","curve")])
}

#[test]
fn ordered_point_list_becomes_exact_open_polyline_and_native_sheet() {
    let points = [
        Vec3::new(0.,0.,0.), Vec3::new(4.,0.,0.),
        Vec3::new(4.,3.,0.), Vec3::new(7.,3.,0.),
    ];
    let g = graph(vec![
        node("points","list.make_vec3",serde_json::json!({
            "xs":{"kind":"FloatList","value":[0,4,4,7]},
            "ys":{"kind":"FloatList","value":[0,0,3,3]},
            "zs":{"kind":"FloatList","value":[0]},
        })),
        node("source","list.polyline_from_points",serde_json::json!({})),
        node("wall","nurbs.extrude",serde_json::json!({
            "direction":{"kind":"Vec3","value":{"x":0,"y":0,"z":2}},
        })),
    ], &[("points","points","source","points"),("source","curve","wall","curve")]);
    assert_eq!(exact_curve(&g,"source"),NurbsCurve::polyline(&points,false).unwrap());
    let body = evaluate_exact_node(&g,"wall",BodyId("wall".into())).unwrap();
    validate(&body,1e-9).unwrap();
    assert_eq!(body.shells[0].kind,ShellKind::Open);
    // The kernel models all three degree-one spans in one continuous face.
    assert_eq!(body.faces.len(),1);
    use tomo_nurbs::brep::v2::workbench_quantities::{metrics, Matrix, Quantity};
    let identity: Matrix = [
        [1.,0.,0.,0.], [0.,1.,0.,0.], [0.,0.,1.,0.], [0.,0.,0.,1.],
    ];
    let measured = metrics(&KernelEntityV2::Body { body: body.clone() }, identity, identity, None);
    let Quantity::CertifiedInterval { lower, upper } = measured.area_m2
        else { panic!("actual area: {:?}", measured.area_m2) };
    assert!(lower <= 20. && upper >= 20. && upper - lower < 1e-8, "{lower}..{upper}");
    assert!(matches!(measured.volume_m3, Quantity::NotApplicable));
    let display = tomo_nurbs::brep::v2::tessellate::tessellate(&body,0.01).unwrap();
    assert!(!display.triangle_face_ids.is_empty());
}

#[test]
fn native_control_points_preserve_cubic_shape_and_ignore_legacy_display_sampling() {
    let points = [
        Vec3::new(0.,0.,0.), Vec3::new(2.,0.,0.),
        Vec3::new(4.,2.,0.), Vec3::new(7.,3.,0.),
    ];
    let a = point_curve("list.nurbs_from_points", &points, false, 4);
    let b = point_curve("list.nurbs_from_points", &points, false, 200);
    let authored = NurbsCurve::from_control_points(&points,3,false).unwrap();
    assert_eq!(exact_curve(&a,"source"),authored);
    assert_eq!(exact_curve(&b,"source"),authored);
    assert!(authored.evaluate(1./3.).distance(points[1])>0.05);
    let body = evaluate_exact_node(&b,"wall",BodyId("wall".into())).unwrap();
    validate(&body,1e-9).unwrap();
    assert_eq!(body.shells[0].kind,ShellKind::Open);
    assert_eq!(body.faces.len(),1);
    let periodic = point_curve("list.nurbs_from_points", &points, true, 64);
    assert_eq!(exact_curve(&periodic,"source"),NurbsCurve::from_control_points(&points,3,true).unwrap());
}

#[test]
fn native_blend_keeps_authored_endpoint_order_and_extrudes() {
    let p = |v: Vec3| serde_json::json!({"kind":"Vec3","value":v});
    let a = Vec3::new(0.,0.,0.);
    let b = Vec3::new(2.,0.,0.);
    let c = Vec3::new(5.,2.,0.);
    let d = Vec3::new(5.,4.,0.);
    for (g2, degree) in [(false, 3), (true, 5)] {
        let g = graph(vec![
            node("a","curve.line",serde_json::json!({"start":p(a),"end":p(b)})),
            node("b","curve.line",serde_json::json!({"start":p(c),"end":p(d)})),
            node("blend","nurbs.blend_curves",serde_json::json!({"g2":{"kind":"Bool","value":g2}})),
            node("wall","nurbs.extrude",serde_json::json!({"direction":p(Vec3::new(0.,0.,2.))})),
        ], &[("a","curve","blend","c0"),("b","curve","blend","c1"),("blend","curve","wall","curve")]);
        let curve = exact_curve(&g,"blend");
        assert_eq!(curve.degree,degree);
        assert_eq!(curve.start_point(),b);
        assert_eq!(curve.end_point(),c);
        assert!(curve.derivative(0.).distance(b-a)<1e-9);
        assert!(curve.derivative(1.).distance(d-c)<1e-9);
        let body = evaluate_exact_node(&g,"wall",BodyId("wall".into())).unwrap();
        validate(&body,1e-9).unwrap();
        assert_eq!(body.shells[0].kind,ShellKind::Open);
    }
}

#[test]
fn nondefault_g2_blend_bulges_preserve_signed_endpoint_curvature_in_native_graph() {
    let finite = |value: f64| serde_json::json!({"kind":"Float","value":value});
    let arc = |id, y, radius, start_deg, end_deg| node(id,"curve.arc",serde_json::json!({
        "center":{"kind":"Vec3","value":{"x":0.0,"y":y,"z":0.0}},
        "radius":finite(radius), "start_deg":finite(start_deg), "end_deg":finite(end_deg),
    }));
    let near = |actual: Vec3, expected: Vec3| {
        assert!(actual.distance(expected) < 1e-9, "{actual:?} vs {expected:?}");
    };
    let curvature = |curve: &NurbsCurve, u: f64| {
        let velocity = curve.derivative(u);
        let speed_squared = velocity.dot(velocity);
        assert!(speed_squared > 0.0);
        let acceleration = curve.second_derivative(u);
        (acceleration - velocity.scale(acceleration.dot(velocity) / speed_squared))
            .scale(1.0 / speed_squared)
    };
    for (bulge0, bulge1) in [(0.5, 2.0), (1.0, 1.0), (2.0, 0.5)] {
        let g = graph(
            vec![
                arc("a", 0.0, 2.0, 0.0, 90.0),
                arc("b", 9.0, 3.0, -90.0, 0.0),
                node("blend","nurbs.blend_curves",serde_json::json!({
                    "g2":{"kind":"Bool","value":true},
                    "bulge0":finite(bulge0), "bulge1":finite(bulge1),
                })),
            ],
            &[("a","curve","blend","c0"),("b","curve","blend","c1")],
        );
        let curve = exact_curve(&g, "blend");
        assert_eq!(curve.degree, 5);
        near(curve.evaluate(0.0), Vec3::new(0.0, 2.0, 0.0));
        near(curve.evaluate(1.0), Vec3::new(0.0, 6.0, 0.0));
        near(curve.tangent(0.0), Vec3::new(-1.0, 0.0, 0.0));
        near(curve.tangent(1.0), Vec3::new(1.0, 0.0, 0.0));
        near(curvature(&curve, 0.0), Vec3::new(0.0, -0.5, 0.0));
        near(curvature(&curve, 1.0), Vec3::new(0.0, 1.0 / 3.0, 0.0));
    }
}
