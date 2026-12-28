//! Removing an authored clamped endpoint is a pole edit, not a curve fit.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

const CURVE: &str = "weighted-open-cubic";
const LAYER: &str = "b1163320-6f80-41d6-abfe-000000000001";
const OBJECT: &str = "b1163320-6f80-41d6-abfe-000000000002";

struct Session {
    registry: KernelDocumentRegistryV2,
    document: &'static str,
    revision: u64,
}
impl Session {
    fn call(&mut self, op: &str, fields: Value) -> Value {
        let mut request=json!({"protocolVersion":2,"documentId":self.document,"op":op});
        if op!="open"&&op!="stage_open" {request["expectedRevision"]=json!(self.revision);}
        request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let input=request.to_string();
        let output=run_session_command_v2(&mut self.registry,&input);
        if std::env::var_os("TOMO_ENDPOINT_REMOVE_WIRE").is_some() {
            println!("MIXED_SETPT_WIRE {}",json!([input,output]));
        }
        let reply:Value=serde_json::from_str(&output).unwrap();
        assert_eq!(reply["ok"],true,"{reply}");
        self.revision=reply["revision"].as_u64().unwrap();
        reply["result"].clone()
    }
    fn exec(&mut self,command:Value)->Value {self.call("execute",json!({"command":command}))}
    fn lattice(&mut self)->Value {
        self.call("query_control_lattice",json!({"entityIds":[CURVE]}))["lattices"][0].clone()
    }
    fn read(&mut self)->Value {self.call("read",json!({"chordTolerance":0.001}))}
    fn archive(&mut self)->Value {self.call("checkpoint",json!({}))["archive"].clone()}
}

fn endpoint_remove(first:bool) {
    let mut h=Session{registry:KernelDocumentRegistryV2::default(),document:"endpoint-native",revision:0};
    h.call("open",json!({}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Weighted rails","parent":null,"material":null,"color":[208,86,42,255],
        "plot_color":[0,0,0,255],"plot_weight_mm":0.2,"visible":true,"locked":false,"expanded":true
    }}}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":LAYER,"object_id":OBJECT,"geometry":{"type":"nurbs_curve","id":CURVE,"degree":3,"closed":false,
            "knots":[2.,2.,2.,2.,2.75,4.,6.5,8.,11.,11.,11.,11.],
            "controls":[[0.,0.1,0.3,1.],[1.,0.25,0.5,0.75],[2.,0.6,0.1,1.25],[3.,0.2,0.4,1.],
                [4.,1.1,0.9,1.5],[5.,-0.3,0.1,0.9],[6.,0.8,0.2,1.25],[7.,0.1,0.4,1.]]
        }}}}));
    let origin=h.revision;
    let old=h.lattice();
    let read=h.read();
    let before=h.archive();
    let index=if first{0}else{7};
    let action=json!({"type":"control_edit","edits":[{"target":{"entity":CURVE},
        "action":{"operation":"remove","direction":"u","index":index}}]});

    let preview=h.exec(json!({"type":"preview","owner":CURVE,"base_revision":origin,"edit":action}));
    let output=&preview["reply"]["output"];
    assert_eq!(output["change"]["upserted"],json!([CURVE]));
    assert_eq!(output["change"]["removed"],json!([]));
    let frame=h.call("read",json!({"chordTolerance":0.001,"entityIds":[CURVE],"previewLease":output["lease"]}));
    assert_eq!(frame["views"][0]["display"]["status"],"ready");
    h.exec(json!({"type":"cancel_preview","lease":output["lease"]}));
    assert_eq!(h.revision,origin);
    assert_eq!(h.archive(),before);

    let result=h.exec(action);
    assert_eq!(result["reply"]["output"]["change"]["upserted"],json!([CURVE]));
    assert_eq!(h.revision,origin+1);
    let after=h.read();
    assert_eq!(after["views"],frame["views"]);
    assert_eq!(after["documentGraph"],read["documentGraph"]);
    let new=h.lattice();
    assert_eq!(new["degree"],json!([3]));
    assert_eq!(new["dimensions"],json!([7]));
    let mut knots=old["knots"][0].as_array().unwrap().clone();
    knots.remove(if first{4}else{7});
    assert_eq!(new["knots"],json!([knots]));
    let old_poles=old["controls"].as_array().unwrap();
    let new_poles=new["controls"].as_array().unwrap();
    for (previous,next) in old_poles.iter().enumerate().filter_map(|(i,p)|(i!=index).then_some(p)).zip(new_poles) {
        assert_eq!(next["position"],previous["position"]);
        assert_eq!(next["weight"],previous["weight"]);
    }
    for (i,t) in [(0,2.),(6,11.)] {
        assert_eq!(new_poles[i]["greville"]["parameter"],json!([t]));
        for axis in 0..3 {
            assert!((new_poles[i]["greville"]["position"][axis].as_f64().unwrap()
                -new_poles[i]["position"][axis].as_f64().unwrap()).abs()<1e-12);
        }
    }

    let saved=h.archive();
    h.document="endpoint-native-cold";
    h.call("stage_open",json!({"archive":saved}));
    assert_eq!(h.archive(),saved);
    assert_eq!(h.lattice(),new);
    assert_eq!(h.read()["views"],after["views"]);
    h.exec(json!({"type":"undo"}));
    assert_eq!(h.lattice(),old);
    assert_eq!(h.read()["views"],read["views"]);
    h.exec(json!({"type":"redo"}));
    assert_eq!(h.lattice(),new);
    assert_eq!(h.read()["views"],after["views"]);
}

#[test]
fn remove_first_clamped_endpoint_preserves_the_surviving_net() {endpoint_remove(true)}
#[test]
fn remove_last_clamped_endpoint_preserves_the_surviving_net() {endpoint_remove(false)}
