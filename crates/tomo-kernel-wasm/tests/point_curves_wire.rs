use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{ControlPoint, NurbsCurve};

fn call(reg: &mut KernelDocumentRegistryV2, request: Value) -> Value {
    let input = request.to_string();
    let output = run_session_command_v2(reg,&input);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}",json!([input,output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn convert(command: &Value) -> NurbsCurve {
    NurbsCurve::new(
        command["degree"].as_u64().unwrap() as usize,
        serde_json::from_value(command["knots"].clone()).unwrap(),
        serde_json::from_value::<Vec<[f64;4]>>(command["controls"].clone()).unwrap().into_iter()
            .map(|[x,y,z,w]| ControlPoint::new(Vec3::new(x,y,z),w)).collect(),
        command["closed"].as_bool().unwrap()
    ).unwrap()
}

#[test]
fn point_curves_prepare_through_vs_control_and_one_undo() {
    let mut reg=KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut reg,json!({"op":"open","documentId":"point-curves","protocolVersion":2}))["ok"],true);
    let values=[Vec3::new(0.,0.,0.),Vec3::new(1.,2.,0.),Vec3::new(2.,2.,0.),Vec3::new(3.,0.,0.)];
    for (mode,rev) in [("controls",0),("interpolate",2)] {
        let prepared=call(&mut reg,json!({"op":"prepare_surface_feature","documentId":"point-curves","protocolVersion":2,
            "expectedRevision":rev,"feature":{"type":"curve_points","bodyId":mode,"mode":mode,"points":values,"closed":false}}));
        assert_eq!(prepared["ok"],true,"{prepared}");
        assert_eq!(prepared["revision"],rev);
        let command=&prepared["result"]["command"];
        let c=convert(command);
        let length=2.*5_f64.sqrt()+1.;
        if mode=="controls" {
            assert_eq!(c.control_points.iter().map(|p| p.pos).collect::<Vec<_>>(),values);
            assert!(c.evaluate(5_f64.sqrt()/length).distance(values[1])>0.1);
        }else{
            assert!(c.evaluate(5_f64.sqrt()/length).distance(values[1])<1e-9);
            assert!(c.evaluate((5_f64.sqrt()+1.)/length).distance(values[2])<1e-9);
        }
        assert_eq!(call(&mut reg,json!({"op":"execute","documentId":"point-curves","protocolVersion":2,
            "expectedRevision":rev,"command":command}))["revision"],rev+1);
        assert_eq!(call(&mut reg,json!({"op":"execute","documentId":"point-curves","protocolVersion":2,
            "expectedRevision":rev+1,"command":{"type":"undo"}}))["revision"],rev+2);
        assert_eq!(call(&mut reg,json!({"op":"read","documentId":"point-curves","protocolVersion":2,
            "expectedRevision":rev+2,"chordTolerance":0.001}))["result"]["views"],json!([]));
    }
    let bad=call(&mut reg,json!({"op":"prepare_surface_feature","documentId":"point-curves","protocolVersion":2,
        "expectedRevision":4,"feature":{"type":"curve_points","bodyId":"bad","mode":"interpolate","points":[values[0],values[0]],"closed":false}}));
    assert_eq!(bad["revision"],4);
    assert_eq!(bad["error"]["code"],"surfaceFeatureRejected");
}

#[test]
fn point_curves_certify_periodic_closed_seams_and_polyline_history() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "closed-curves";
    let _ = call(&mut reg,json!({"op":"open","documentId":doc,"protocolVersion":2}));
    let points = [Vec3::new(0.,0.,0.),Vec3::new(2.,0.,0.),Vec3::new(2.,2.,0.),Vec3::new(0.,2.,0.)];
    for (mode, rev) in [("controls",0),("interpolate",1)] {
        let prepared=call(&mut reg,json!({"op":"prepare_surface_feature","documentId":doc,"protocolVersion":2,
            "expectedRevision":rev,"feature":{"type":"curve_points","bodyId":mode,"mode":mode,"points":points,"closed":true}}));
        assert_eq!(prepared["ok"],true,"{prepared}");
        let command=&prepared["result"]["command"];
        let c=convert(command);
        assert_eq!(c.evaluate(0.),c.evaluate(4.));
        if mode=="interpolate" {
            for (i,p) in points.iter().enumerate() {
                assert!(c.evaluate(i as f64).distance(*p)<1e-9);
            }
        }
        let edited=call(&mut reg,json!({"op":"execute","documentId":doc,"protocolVersion":2,
            "expectedRevision":rev,"command":command}));
        assert_eq!(edited["revision"],rev+1,"{edited}");
    }
    let edited=call(&mut reg,json!({"op":"execute","documentId":doc,"protocolVersion":2,"expectedRevision":2,
         "command":{"type":"polyline","id":"closed-polyline","points":points,"closed":true}}));
    assert_eq!(edited["revision"],3,"{edited}");
    assert_eq!(call(&mut reg,json!({"op":"execute","documentId":doc,"protocolVersion":2,
        "expectedRevision":3,"command":{"type":"undo"}}))["revision"],4);
    let read=call(&mut reg,json!({"op":"read","documentId":doc,"protocolVersion":2,
        "expectedRevision":4,"chordTolerance":0.001}));
    let views=read["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    assert!(!views.iter().any(|v| v["entityId"]=="closed-polyline"));
}

#[test]
fn stateless_curve_preview_matches_canonical_preparation() {
    let mut reg=KernelDocumentRegistryV2::default();
    let doc="curve-rubberband";
    assert_eq!(call(&mut reg,json!({"op":"open","documentId":doc,"protocolVersion":2}))["ok"],true);
    let points=[Vec3::new(1.,2.,4.),Vec3::new(2.,4.,7.),Vec3::new(3.,2.,6.),Vec3::new(5.,2.,0.)];
    for mode in ["controls","interpolate"] {
        let request=json!({"mode":mode,"points":points,"closed":false});
        let raw=tomo_kernel_wasm::preview_point_curve_v2(&request.to_string());
        let result:Value=serde_json::from_str(&raw).unwrap();
        assert_eq!(result["ok"],true,"{result}");
        let prepared=call(&mut reg,json!({"op":"prepare_surface_feature","documentId":doc,"protocolVersion":2,
            "expectedRevision":0,"feature":{"type":"curve_points","bodyId":mode,"mode":mode,"points":points,"closed":false}}));
        let expected=convert(&prepared["result"]["command"]).to_polyline_curve(65).points;
        let actual:Vec<Vec3>=serde_json::from_value(result["points"].clone()).unwrap();
        assert_eq!(actual.len(),expected.len());
        assert!(actual.iter().zip(&expected).all(|(a,b)|a.distance(*b)<1e-12));
    }
    assert_eq!(call(&mut reg,json!({"op":"read","documentId":doc,"protocolVersion":2,"expectedRevision":0,"chordTolerance":0.001}))["result"]["views"],json!([]));
    let invalid=json!({"mode":"controls","points":[points[0],points[0]],"closed":false});
    let result:Value=serde_json::from_str(&tomo_kernel_wasm::preview_point_curve_v2(&invalid.to_string())).unwrap();
    assert_eq!(result["ok"],false);
}

#[test]
fn ellipse_prepare_rational_conic_commits_on_layer_and_reopens() {
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D};
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "ellipse-point-curve";
    let layer = "00000000-0000-0000-0000-000000000010";
    let object = "00000000-0000-0000-0000-000000000011";
    let id = "tilted-ellipse";
    let mut rpc = |document_id: &str, op: &str, fields: Value| {
        let mut request = json!({"protocolVersion":2,"documentId":document_id,"op":op});
        request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let reply = call(&mut reg, request);
        assert_eq!(reply["ok"], true, "{op}: {reply}");
        reply
    };
    assert_eq!(rpc(doc, "open", json!({}))["revision"], 0);
    let setup = rpc(doc, "execute", json!({"expectedRevision":0,"command":{
        "type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"Drawings","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
        }}
    }}));
    assert_eq!(setup["revision"], 1);
    let before = rpc(doc, "read", json!({"expectedRevision":1,"chordTolerance":0.001}));
    let normal = Vec3::new(2., -1., 3.).normalize();
    let frame = Plane::from_origin_normal(Vec3::new(120., -35., 8.), normal);
    let (radius_x, radius_y) = (5., 2.);
    let prepared = rpc(doc, "prepare_surface_feature", json!({"expectedRevision":1,"feature":{
        "type":"ellipse","bodyId":id,"frame":frame,"radiusX":radius_x,"radiusY":radius_y
    }}));
    assert_eq!(prepared["revision"], 1);
    assert_eq!(rpc(doc, "read", json!({"expectedRevision":1,"chordTolerance":0.001})), before);
    let command = &prepared["result"]["command"];
    assert_eq!(command["type"], "nurbs_curve");
    assert_eq!(command["id"], id);
    let conic = convert(command);
    assert_eq!(conic.degree, 2);
    assert!(conic.closed);
    assert_eq!(conic.control_points.len(), 9);
    assert_eq!(conic.control_points[1].weight, std::f64::consts::FRAC_1_SQRT_2);
    let eval = |u| conic.evaluate(u);
    assert_eq!(eval(0.), eval(1.));
    assert!(eval(0.).distance(frame.point_at(radius_x, 0.)) < 1e-10);
    assert!(eval(0.25).distance(frame.point_at(0., radius_y)) < 1e-10);
    for i in 1..97 {
        let p = eval(f64::from(i) / 97.) - frame.origin;
        assert!(p.dot(frame.normal).abs() < 1e-10);
        let u = p.dot(frame.x_axis) / radius_x;
        let v = p.dot(frame.y_axis) / radius_y;
        assert!((u * u + v * v - 1.).abs() < 1e-10);
    }
    let commit = rpc(doc, "execute", json!({"expectedRevision":1,"command":{
        "type":"document_edit","edit":{"kind":"create_on_layer","edit":{"layer":layer,"object_id":object,"geometry":command}}
    }}));
    assert_eq!(commit["revision"], 2);
    let after = rpc(doc, "read", json!({"expectedRevision":2,"chordTolerance":0.001}));
    let result = &after["result"];
    assert_eq!(result["documentGraph"]["objects"][0]["entityId"], id);
    assert_eq!(result["documentGraph"]["objects"][0]["layer"], layer);
    assert_eq!(result["views"].as_array().unwrap().len(), 1);
    assert_eq!(result["views"][0]["display"]["status"], "ready");
    let checkpoint = rpc(doc, "checkpoint", json!({"expectedRevision":2}));
    let archive = checkpoint["result"]["archive"].as_str().unwrap();
    let native = KernelSessionV2::import_checkpoint_json("ellipse-native-cold", archive).unwrap();
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        native.entity(&EntityIdV2(id.into()))
    else { panic!("cold native checkpoint lost the authored rational ellipse") };
    assert_eq!(curve, &conic);
    let cold = "ellipse-point-curve-cold";
    assert_eq!(rpc(cold, "stage_open", json!({"archive":archive}))["revision"], 2);
    let reopened = rpc(cold, "read", json!({"expectedRevision":2,"chordTolerance":0.001}));
    assert_eq!(reopened["result"]["views"], result["views"]);
    assert_eq!(reopened["result"]["documentGraph"], result["documentGraph"]);
    assert_eq!(rpc(cold, "execute", json!({"expectedRevision":2,"command":{"type":"undo"}}))["revision"], 3);
    let undone = rpc(cold, "read", json!({"expectedRevision":3,"chordTolerance":0.001}));
    assert_eq!(undone["result"]["views"], before["result"]["views"]);
    assert_eq!(undone["result"]["documentGraph"], before["result"]["documentGraph"]);
    assert_eq!(rpc(cold, "execute", json!({"expectedRevision":3,"command":{"type":"redo"}}))["revision"], 4);
    let redone = rpc(cold, "read", json!({"expectedRevision":4,"chordTolerance":0.001}));
    assert_eq!(redone["result"]["views"], result["views"]);
    assert_eq!(redone["result"]["documentGraph"], result["documentGraph"]);
}

#[test]
fn ellipse_prepare_rejects_invalid_axes_without_mutating_and_accepts_equal_radii() {
    use tomo_geom::Plane;
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "ellipse-axes";
    assert_eq!(call(&mut reg, json!({"protocolVersion":2,"documentId":doc,"op":"open"}))["ok"], true);
    let frame = Plane::xy();
    let prepare = |reg: &mut KernelDocumentRegistryV2, frame: Plane, rx: Value, ry: Value| {
        call(reg, json!({"protocolVersion":2,"documentId":doc,"op":"prepare_surface_feature",
            "expectedRevision":0,"feature":{"type":"ellipse","bodyId":"ellipse","frame":frame,"radiusX":rx,"radiusY":ry}}))
    };
    let skewed = Plane { y_axis: Vec3::new(1., 1., 0.), ..frame };
    for (frame, x, y) in [(frame, json!(0.), json!(2.)), (frame, json!(2.), json!(-1.)),
                          (frame, Value::Null, json!(2.)), (skewed, json!(2.), json!(2.))] {
        let reply = prepare(&mut reg, frame, x, y);
        assert_eq!(reply["error"]["code"], "surfaceFeatureRejected", "{reply}");
        assert_eq!(reply["revision"], 0);
    }
    let equal = prepare(&mut reg, frame, json!(2.), json!(2.));
    assert_eq!(equal["ok"], true, "{equal}");
    assert_eq!(equal["revision"], 0);
    let curve = convert(&equal["result"]["command"]);
    assert!((curve.evaluate(0.125).length() - 2.).abs() < 1e-10);
    let final_read = call(&mut reg, json!({"protocolVersion":2,"documentId":doc,"op":"read",
        "expectedRevision":0,"chordTolerance":0.001}));
    assert_eq!(final_read["result"]["views"], json!([]));
    assert_eq!(final_read["result"]["undoDepth"], 0);
}
