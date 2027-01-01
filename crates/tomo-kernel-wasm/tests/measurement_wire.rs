use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn send(session: &mut KernelDocumentRegistryV2, op: &str, fields: Value) -> Value {
    let mut request = json!({"op":op,"documentId":"measure-wire","protocolVersion":2});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(session, &request.to_string())).unwrap()
}

#[test]
fn angle_and_length_do_not_consume_redo_or_change_checkpoint_bytes() {
    let mut host = KernelDocumentRegistryV2::default();
    let p = |x,y,z| json!({"x":x,"y":y,"z":z});
    assert_eq!(send(&mut host, "open", json!({}))["ok"], true);
    for (rev,id) in [(0,"length-target"),(1,"redo-target")] {
        let result=send(&mut host,"execute",json!({"expectedRevision":rev,"command":{
            "type":"line","id":id,"start":p(0,0,0),"end":p(3,4,0)
        }}));
        assert_eq!(result["revision"],rev+1);
    }
    assert_eq!(send(&mut host,"execute",json!({"expectedRevision":2,"command":{"type":"undo"}}))["revision"],3);
    let archive=send(&mut host,"checkpoint",json!({"expectedRevision":3}))["result"]["archive"].clone();
    assert!(archive.is_string());
    let length=send(&mut host,"measure_curve_length",json!({"expectedRevision":3,"entityId":"length-target"}));
    assert_eq!(length["result"],json!({"op":"measure_curve_length","entityId":"length-target","metres":5.}));
    assert_eq!(length["revision"],3);
    let points=json!({"from1":p(0,0,0),"to1":p(2,0,0),"from2":p(1,1,1),"to2":p(1,2,1),"expectedRevision":3});
    let angle=send(&mut host,"measure_angle",points.clone());
    assert_eq!(angle["ok"],true,"{angle}");
    assert_eq!(angle["result"]["degrees"],90.);
    assert_eq!(angle["revision"],3);
    let mut stale=points.clone();stale["expectedRevision"]=json!(2);
    assert_eq!(send(&mut host,"measure_angle",stale)["error"]["code"],"staleRevision");
    let mut degenerate=points.clone();degenerate["to1"]=p(0,0,0);
    assert_eq!(send(&mut host,"measure_angle",degenerate)["error"]["code"],"angleRejected");
    let mut unnamed=points;unnamed["from1"]=json!([0,0,0]);
    assert_eq!(send(&mut host,"measure_angle",unnamed)["error"]["code"],"invalidRequest");
    assert_eq!(send(&mut host,"measure_curve_length",json!({"expectedRevision":2,"entityId":"length-target"}))["error"]["code"],"staleRevision");
    assert_eq!(send(&mut host,"measure_curve_length",json!({"expectedRevision":3,"entityId":"redo-target"}))["ok"],false);
    assert_eq!(send(&mut host,"checkpoint",json!({"expectedRevision":3}))["result"]["archive"],archive);
    assert_eq!(send(&mut host,"execute",json!({"expectedRevision":3,"command":{"type":"redo"}}))["revision"],4);
    assert_eq!(send(&mut host,"measure_curve_length",json!({"expectedRevision":4,"entityId":"redo-target"}))["result"]["metres"],5.);
}

#[test]
fn authored_weighted_curves_measure_on_the_read_only_native_wire() {
    let mut host = KernelDocumentRegistryV2::default();
    assert_eq!(send(&mut host,"open",json!({}))["ok"],true);
    for (revision,id,degree,knots,controls) in [
        (0,"weighted-L",1,vec![2.,2.,3.,7.,7.],vec![[0.,0.,0.,2.],[3.,0.,0.,3.],[3.,4.,0.,5.]]),
        (1,"rational-quarter",2,vec![2.,2.,2.,7.,7.,7.],vec![[2.,0.,0.,1.],[2.,2.,0.,std::f64::consts::FRAC_1_SQRT_2],[0.,2.,0.,1.]]),
    ] {
        let reply=send(&mut host,"execute",json!({"expectedRevision":revision,"command":{
            "type":"nurbs_curve","id":id,"degree":degree,"knots":knots,"controls":controls,"closed":false
        }}));
        assert_eq!(reply["ok"],true,"{reply}");
        assert_eq!(reply["revision"],revision+1);
    }
    let revision=2;
    let archive=send(&mut host,"checkpoint",json!({"expectedRevision":revision}))["result"]["archive"].clone();
    assert!(archive.is_string());
    for (id,expected) in [("weighted-L",7.),("rational-quarter",std::f64::consts::PI)] {
        let reply=send(&mut host,"measure_curve_length",json!({"expectedRevision":revision,"entityId":id}));
        assert_eq!(reply["ok"],true,"{reply}");
        assert_eq!(reply["revision"],revision);
        assert_eq!(reply["result"]["entityId"],id);
        let value=reply["result"]["metres"].as_f64().unwrap();
        if id=="weighted-L" { assert_eq!(value,expected); }
        else { assert!((value-expected).abs()<=1e-9); }
    }
    assert_eq!(send(&mut host,"checkpoint",json!({"expectedRevision":revision}))["result"]["archive"],archive);
}
