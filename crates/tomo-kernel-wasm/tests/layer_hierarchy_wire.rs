use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn send(h: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(h,&q.to_string())).unwrap()
}
fn edit(h: &mut KernelDocumentRegistryV2, doc: &str, rev:u64, command:Value) -> Value {
    send(h,doc,"execute",json!({"expectedRevision":rev,"command":command}))
}
fn read(h: &mut KernelDocumentRegistryV2, doc: &str, rev:u64) -> Value {
    let r=send(h,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}));
    assert_eq!(r["ok"],true,"{r}");
    r["result"].clone()
}
fn layer(id:&str,name:&str,parent:Option<&str>)->Value {
    json!({"id":id,"name":name,"parent":parent,"material":null,"color":[21,34,55,0],
        "plot_color":[1,2,3,4],"plot_weight_mm":0.3,"visible":true,"locked":false,"expanded":true})
}
#[test]
fn layer_drag_reparent_promotes_empty_parent_in_one_history_edit_and_cold_reopens() {
    let mut h=KernelDocumentRegistryV2::default();
    let doc="layer-drag";
    let root="00000000-0000-0000-0000-000000000001";
    let child="00000000-0000-0000-0000-000000000002";
    let parent="00000000-0000-0000-0000-000000000003";
    let object="00000000-0000-0000-0000-000000000004";
    assert_eq!(send(&mut h,doc,"open",json!({}))["ok"],true);
    let call=|h:&mut KernelDocumentRegistryV2,rev,kind:&str,value:Value| edit(h,doc,rev,json!({"type":"document_edit","edit":{"kind":kind,"edit":value}}));
    assert_eq!(call(&mut h,0,"initialize",layer(root,"Default",None))["revision"],1);
    assert_eq!(call(&mut h,1,"layer",json!([{"kind":"create","layer":layer(child,"Walls",None)}]))["revision"],2);
    assert_eq!(call(&mut h,2,"create_on_layer",json!({"layer":child,"object_id":object,"geometry":{"type":"line","id":"wall-line","start":{"x":1.,"y":2.,"z":0.},"end":{"x":4.,"y":5.,"z":0.}}}))["revision"],3);
    let before=read(&mut h,doc,3);
    assert_eq!(call(&mut h,3,"layer",json!([{"kind":"create","layer":layer(parent,"Building",None)},{"kind":"reparent","id":child,"parent":parent}]))["revision"],4);
    let after=read(&mut h,doc,4);
    assert_eq!(after["undoDepth"].as_u64().unwrap(),before["undoDepth"].as_u64().unwrap()+1);
    assert_eq!(after["documentGraph"]["objects"],before["documentGraph"]["objects"]);
    assert_eq!(after["views"],before["views"]);
    let mut row=before["documentGraph"]["layers"][1].clone(); row["parent"]=json!(parent);
    assert_eq!(after["documentGraph"]["layers"][1],row);
    assert_eq!(call(&mut h,4,"layer",json!([{"kind":"reparent","id":parent,"parent":child}]))["ok"],false);
    assert_eq!(read(&mut h,doc,4),after);
    assert_eq!(edit(&mut h,doc,4,json!({"type":"undo"}))["revision"],5);
    let undone=read(&mut h,doc,5);
    assert_eq!(undone["documentGraph"],before["documentGraph"]);
    let archive=send(&mut h,doc,"checkpoint",json!({"expectedRevision":5}))["result"]["archive"].clone();
    assert_eq!(send(&mut h,"cold","stage_open",json!({"archive":archive}))["revision"],5);
    assert_eq!(edit(&mut h,"cold",5,json!({"type":"redo"}))["revision"],6);
    assert_eq!(read(&mut h,"cold",6)["documentGraph"],after["documentGraph"]);
    assert_eq!(edit(&mut h,"cold",6,json!({"type":"document_edit","edit":{"kind":"layer","edit":[{"kind":"reparent","id":child,"parent":null}]}}))["revision"],7);
    assert_eq!(read(&mut h,"cold",7)["documentGraph"]["layers"][1]["parent"],Value::Null);
}
