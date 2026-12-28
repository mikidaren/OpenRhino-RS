//! Exact wire witness: Point entities and authored curve poles are one
//! native control edit, with no extra commit for stationary or aliased grips.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

struct Host {
    registry: KernelDocumentRegistryV2,
    doc: &'static str,
    revision: u64,
}
impl Host {
    fn new(doc: &'static str) -> Self {
        let mut host = Self { registry: KernelDocumentRegistryV2::default(), doc, revision: 0 };
        host.call("open", json!({}));
        host
    }
    fn wire(&mut self, op: &str, fields: Value) -> Value {
        let mut q = json!({"protocolVersion":2,"documentId":self.doc,"op":op});
        if op != "open" && op != "stage_open" { q["expectedRevision"] = json!(self.revision); }
        q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let input = q.to_string();
        let output = run_session_command_v2(&mut self.registry, &input);
        if std::env::var_os("TOMO_MIXED_SETPT_WIRE").is_some() {
            println!("MIXED_SETPT_WIRE {}", json!([input,output]));
        }
        let r: Value = serde_json::from_str(&output).unwrap();
        if r["ok"] == true { self.revision = r["revision"].as_u64().unwrap(); }
        r
    }
    fn call(&mut self, op: &str, fields: Value) -> Value {
        let r = self.wire(op, fields);
        assert_eq!(r["ok"], true, "{r}");
        r["result"].clone()
    }
    fn exec(&mut self, command: Value) -> Value { self.call("execute", json!({"command":command})) }
    fn checkpoint(&mut self) -> Value { self.call("checkpoint", json!({}))["archive"].clone() }
    fn read(&mut self) -> Value { self.call("read", json!({"chordTolerance":0.01})) }
    fn poles(&mut self) -> Value {
        self.call("query_control_lattice", json!({"entityIds":["seam"]}))["lattices"][0].clone()
    }
}
fn p(x:f64,y:f64,z:f64) -> Value { json!({"x":x,"y":y,"z":z}) }
fn id(n:u32) -> String { format!("9cb4cbfa-84d5-45e2-b496-{n:012}") }
fn fixture(plane:bool) -> Host {
    let mut h=Host::new("mixed-setpt-native");
    h.exec(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":id(1),"name":"SetPt native layer","parent":null,"material":null,
        "color":[140,75,50,255],"plot_color":[0,0,0,255],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true
    }}}));
    let stationary=if plane {p(6.,5.,1.)}else{p(6.,1.,5.)};
    for (n,geometry) in [
        (2,json!({"type":"point","id":"moving","point":p(5.,2.,1.)})),
        (3,json!({"type":"point","id":"stationary","point":stationary})),
        (4,json!({"type":"nurbs_curve","id":"seam","degree":2,"closed":true,
            "knots":[0.,0.,0.,1.,1.,2.,2.,2.],
            "controls":[[0.,0.,0.,1.],[1.,0.,0.,2.],[3.,3.,0.,3.],[0.,2.,1.,2.],[0.,0.,0.,0.75]]
        }))
    ] {
        h.exec(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":id(1),"object_id":id(n),"geometry":geometry
        }}}));
    }
    h
}
fn command(plane:bool,index:usize) -> Value {
    let edit=|entity:&str,indices:Value| {
        let mut action=json!({
            "operation":"set_coordinates","indices":indices,"axes":[false,false,true],
            "world_point":p(0.,5.,5.)
        });
        if plane { action["frame"]=json!({
            "origin":p(1.,2.,3.),"x_axis":p(1.,0.,0.),"y_axis":p(0.,0.,1.),"normal":p(0.,-1.,0.)
        });}
        json!({"target":{"entity":entity},"action":action})
    };
    json!({"type":"control_edit","edits":[edit("moving",json!([])),edit("stationary",json!([])),edit("seam",json!([index]))]})
}
fn row<'a>(result:&'a Value,id:&str) -> &'a Value {
    result["views"].as_array().unwrap().iter().find(|r|r["entityId"]==id).unwrap()
}
fn mixed_setpt(plane:bool){
    let mut h=fixture(plane);
    let before=h.checkpoint();
    let before_lattice=h.poles();
    let before_read=h.read();
    let base=h.revision;
    let bad=h.wire("execute",json!({"command":command(plane,99)}));
    assert_eq!(bad["ok"],false,"{bad}");
    assert_eq!(h.revision,base);
    assert_eq!(h.checkpoint(),before);
    let command=command(plane,4); // The native alias also moves stored pole 0.
    let receipt=h.exec(json!({"type":"preview","owner":"mixed-setpt","base_revision":base,"edit":command}));
    let change=&receipt["reply"]["output"]["change"];
    assert_eq!(change["upserted"],json!(["moving","seam"]));
    assert_eq!(change["removed"],json!([]));
    let lease=receipt["reply"]["output"]["lease"].clone();
    let detached=h.call("read",json!({"chordTolerance":0.01,"entityIds":change["upserted"],"previewLease":lease}));
    assert_eq!(row(&detached,"moving")["display"]["status"],"ready");
    assert_eq!(row(&detached,"seam")["display"]["status"],"ready");
    h.exec(json!({"type":"cancel_preview","lease":lease}));
    assert_eq!(h.checkpoint(),before);
    let result=h.exec(command.clone());
    assert_eq!(result["reply"]["output"]["change"]["upserted"],json!(["moving","seam"]));
    assert_eq!(h.revision,base+1);
    let changed=h.read();
    assert_eq!(changed["documentGraph"],before_read["documentGraph"]);
    assert_eq!(row(&changed,"stationary"),row(&before_read,"stationary"));
    assert_eq!(row(&changed,"moving"),row(&detached,"moving"));
    assert_eq!(row(&changed,"seam"),row(&detached,"seam"));
    let wanted=if plane {p(5.,5.,1.)}else{p(5.,2.,5.)};
    assert_eq!(row(&changed,"moving")["display"]["point"],wanted);
    let after_lattice=h.poles();
    assert_eq!(after_lattice["degree"],before_lattice["degree"]);
    assert_eq!(after_lattice["knots"],before_lattice["knots"]);
    for (i,(after,old)) in after_lattice["controls"].as_array().unwrap().iter()
        .zip(before_lattice["controls"].as_array().unwrap()).enumerate() {
        assert_eq!(after["weight"],old["weight"]);
        assert_eq!(after["aliases"],old["aliases"]);
        if i==0 || i==4 { assert_eq!(after["position"],if plane{json!([0.,5.,0.])}else{json!([0.,0.,5.])}); }
        else { assert_eq!(after["position"],old["position"]); }
    }
    h.exec(command); assert_eq!(h.revision,base+1); // Same target is a true no-op.
    let saved=h.checkpoint();h.doc="mixed-setpt-cold";
    h.call("stage_open",json!({"archive":saved}));
    assert_eq!(h.revision,base+1);
    assert_eq!(h.checkpoint(),saved);
    assert_eq!(h.read()["views"],changed["views"]);
    h.exec(json!({"type":"undo"}));
    assert_eq!(h.read()["views"],before_read["views"]);assert_eq!(h.poles(),before_lattice);
    h.exec(json!({"type":"redo"}));
    assert_eq!(h.read()["views"],changed["views"]);assert_eq!(h.poles(),after_lattice);
}
#[test] fn mixed_setpt_in_world_is_one_transaction(){mixed_setpt(false)}
#[test] fn mixed_setpt_in_cplane_is_one_transaction(){mixed_setpt(true)}
