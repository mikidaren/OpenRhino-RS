use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D};
use tomo_nurbs::{ControlPoint, NurbsCurve};

fn call(reg: &mut KernelDocumentRegistryV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let request = request.to_string();
    let response = run_session_command_v2(reg, &request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([request, response]));
    }
    let reply: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

#[test]
fn closed_point_curves_preserve_the_period_and_render_on_the_authored_layer() {
    let points = [Vec3::new(1.,2.,3.), Vec3::new(3.,5.,7.), Vec3::new(4.,1.,9.), Vec3::new(2.,-2.,5.)];
    let layer = "00000000-0000-0000-0000-000000000020";
    let object = "00000000-0000-0000-0000-000000000021";
    for (mode,count) in [("controls",2), ("controls",3), ("controls",4), ("interpolate",4)] {
        let degree=count-1;
        let period=count as f64;
        let mut reg=KernelDocumentRegistryV2::default();
        let doc=format!("persistent-close-{mode}-{count}");
        call(&mut reg,&doc,json!({"op":"open"}));
        call(&mut reg,&doc,json!({"op":"execute","expectedRevision":0,"command":{
            "type":"document_edit","edit":{"kind":"initialize","edit":{
               "id":layer,"name":"Closed curves","parent":null,"material":null,"color":[1,2,3,0],
               "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
            }}
        }}));
        let mut input=json!({"mode":mode,"points":points[..count],"degree":degree,"closed":true});
        let preview:Value=serde_json::from_str(&tomo_kernel_wasm::preview_point_curve_v2(&input.to_string())).unwrap();
        assert_eq!(preview["ok"],true,"{preview}");
        let samples:Vec<Vec3>=serde_json::from_value(preview["points"].clone()).unwrap();
        assert_eq!(samples.len(),65);assert_eq!(samples.first(),samples.last());
        input["type"]=json!("curve_points");input["bodyId"]=json!("closed");
        let prepared=call(&mut reg,&doc,json!({"op":"prepare_surface_feature","expectedRevision":1,"feature":input}));
        assert_eq!(prepared["revision"],1);
        let command=&prepared["result"]["command"];
        call(&mut reg,&doc,json!({"op":"execute","expectedRevision":1,"command":{
            "type":"document_edit","edit":{"kind":"create_on_layer","edit":{"layer":layer,"object_id":object,"geometry":command}}
        }}));
        let read=|reg: &mut KernelDocumentRegistryV2,doc:&str,rev| call(reg,doc,json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001}));
        let ready=read(&mut reg,&doc,2);
        let result=&ready["result"];
        assert_eq!(result["documentGraph"]["objects"][0]["layer"],layer);
        assert_eq!(result["documentGraph"]["objects"][0]["entityId"],"closed");
        let view=&result["views"][0];
        assert_eq!(view["display"]["status"],"ready");
        let draw=view["display"]["positions"].as_array().unwrap();
        assert!(draw.len()>=3);assert_eq!(draw.first(),draw.last());

        let saved=call(&mut reg,&doc,json!({"op":"checkpoint","expectedRevision":2}));
        let archive=saved["result"]["archive"].as_str().unwrap();
        let native=KernelSessionV2::import_checkpoint_json("closed-reopened",archive).unwrap();
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
            native.entity(&EntityIdV2("closed".into())) else{panic!("missing cold NURBS")};
        assert!(curve.closed);assert_eq!(curve.degree,degree);
        assert_eq!(curve.domain(),(0.,period));
        assert_eq!(curve.control_points.first(),curve.control_points.last());
        assert!(curve.knots[..=degree].iter().all(|x|*x==0.));
        assert!(curve.knots[curve.control_points.len()..].iter().all(|x|*x==period));
        assert!(curve.to_polyline_curve(65).points.iter().zip(&samples).all(|(a,b)|a.distance(*b)<1e-12));
        let (reference,scale)=if mode=="controls"{
            let n=count+degree;
            (NurbsCurve::new(degree,(0..n+degree+1).map(|i|i as f64-degree as f64).collect(),
              (0..n).map(|i|ControlPoint::unweighted(points[i%count])).collect(),true).unwrap(),1.)
        }else{(NurbsCurve::interpolate_cubic(&points[..count],true).unwrap(),1./period)};
        for i in 0..=256{
            let t=period*f64::from(i)/256.;
            assert!(curve.evaluate(t).distance(reference.evaluate(t*scale))<1e-10);
        }
        for t in [0.,0.25,period-0.25,period]{
            assert!(curve.derivative(t).distance(reference.derivative(t*scale)*scale)<1e-10);
            if degree>=2{
                assert!(curve.second_derivative(t).distance(reference.second_derivative(t*scale)*scale.powi(2))<1e-10);
            }
        }
        let cold=format!("{doc}-cold");
        call(&mut reg,&cold,json!({"op":"stage_open","archive":archive}));
        let reopened=read(&mut reg,&cold,2);
        assert_eq!(reopened["result"]["views"],result["views"]);
        assert_eq!(reopened["result"]["documentGraph"],result["documentGraph"]);
        call(&mut reg,&cold,json!({"op":"execute","expectedRevision":2,"command":{"type":"undo"}}));
        let undone=read(&mut reg,&cold,3);
        assert_eq!(undone["result"]["views"],json!([]));
        assert_eq!(undone["result"]["documentGraph"]["objects"],json!([]));
        call(&mut reg,&cold,json!({"op":"execute","expectedRevision":3,"command":{"type":"redo"}}));
        let restored=read(&mut reg,&cold,4);
        assert_eq!(restored["result"]["views"],result["views"]);
        assert_eq!(restored["result"]["documentGraph"],result["documentGraph"]);
    }
}
