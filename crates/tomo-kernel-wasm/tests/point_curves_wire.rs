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
