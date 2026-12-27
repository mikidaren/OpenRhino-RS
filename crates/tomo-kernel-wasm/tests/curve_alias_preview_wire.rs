//! Specialist commands preview the same native curve changes they publish.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, op: &str, args: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    let raw=q.to_string();
    let reply=run_session_command_v2(r,&raw);
    if std::env::var_os("TOMO_ALIAS_WIRE").is_some() { println!("ALIAS_WIRE {}",json!([raw,reply])); }
    let result: Value=serde_json::from_str(&reply).unwrap();
    assert_eq!(result["ok"],true,"{q} => {result}");
    result
}
fn exec(r:&mut KernelDocumentRegistryV2,doc:&str,rev:u64,command:Value)->Value{
    rpc(r,doc,"execute",json!({"expectedRevision":rev,"command":command}))
}
fn archive(r:&mut KernelDocumentRegistryV2,doc:&str,rev:u64)->String{
    rpc(r,doc,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().into()
}
fn xyz(x:f64,y:f64,z:f64)->Value{json!({"x":x,"y":y,"z":z})}

#[test]
fn aliases_preview_before_publishing_identical_native_geometry(){
    let chart=json!({"origin":xyz(0.,0.,0.),"x_axis":xyz(1.,0.,0.),"y_axis":xyz(0.,1.,0.),"normal":xyz(0.,0.,1.)});
    for (doc,mut edit,expected) in [
        ("alias-offset",json!({"operation":"offset_2d","curve":"a","distance":1.}),vec!["a"]),
        ("alias-trim",json!({"operation":"trim_2d","curve":"a","from":0.2,"to":0.8}),vec!["a"]),
        ("alias-fillet",json!({"operation":"fillet_2d","incoming":"a","outgoing":"b","connector":"c","radius":1.}),vec!["a","b","c"]),
        ("alias-chamfer",json!({"operation":"chamfer_2d","incoming":"a","outgoing":"b","connector":"c","first_setback":1.,"second_setback":2.}),vec!["a","b","c"]),
        ("alias-join",json!({"operation":"join_curves","pieces":["a","b"],"result":"c","closed":false}),vec!["c"]),
    ] {
        let mut r=KernelDocumentRegistryV2::default();
        rpc(&mut r,doc,"open",json!({}));
        exec(&mut r,doc,0,json!({"type":"line","id":"a","start":xyz(-4.,0.,0.),"end":xyz(0.,0.,0.)}));
        exec(&mut r,doc,1,json!({"type":"line","id":"b","start":xyz(0.,0.,0.),"end":xyz(0.,4.,0.)}));
        let before=archive(&mut r,doc,2);
        edit["chart"]=chart.clone();
        let cmd=json!({"type":"curve_edit","edits":[edit]});
        let preview=exec(&mut r,doc,2,json!({"type":"preview","owner":"alias","base_revision":2,"edit":cmd}));
        let output=&preview["result"]["reply"]["output"];
        let lease=&output["lease"];
        let up=output["change"]["upserted"].as_array().unwrap();
        assert_eq!(up.len(),expected.len());
        assert!(expected.iter().all(|id|up.contains(&json!(id))));
        assert_eq!(output["change"]["removed"],json!([]));
        let shown=rpc(&mut r,doc,"read",json!({"expectedRevision":2,"previewLease":lease,"entityIds":up,"chordTolerance":0.001}));
        let rows=shown["result"]["views"].as_array().unwrap();
        assert_eq!(rows.len(),expected.len());
        assert!(rows.iter().all(|r|r["display"]["kind"]=="curve" && r["display"]["status"]=="ready"));
        assert_eq!(archive(&mut r,doc,2),before);
        exec(&mut r,doc,2,json!({"type":"cancel_preview","lease":lease}));
        assert_eq!(archive(&mut r,doc,2),before);
        assert_eq!(exec(&mut r,doc,2,cmd)["revision"],3);
        let published=rpc(&mut r,doc,"read",json!({"expectedRevision":3,"chordTolerance":0.001}));
        let result_rows=|all:&Value| rows.iter().map(|s|all["result"]["views"].as_array().unwrap().iter().find(|r|r["entityId"]==s["entityId"]).unwrap().clone()).collect::<Vec<_>>();
        assert_eq!(result_rows(&published),*rows);
        let saved=archive(&mut r,doc,3);
        let cold=format!("{doc}-cold");
        rpc(&mut r,&cold,"stage_open",json!({"archive":saved}));
        exec(&mut r,&cold,3,json!({"type":"undo"}));
        let undo=rpc(&mut r,&cold,"read",json!({"expectedRevision":4,"chordTolerance":0.001}));
        assert_eq!(undo["result"]["views"].as_array().unwrap().len(),2);
        exec(&mut r,&cold,4,json!({"type":"redo"}));
        let redo=rpc(&mut r,&cold,"read",json!({"expectedRevision":5,"chordTolerance":0.001}));
        assert_eq!(result_rows(&redo),*rows);
    }
}
