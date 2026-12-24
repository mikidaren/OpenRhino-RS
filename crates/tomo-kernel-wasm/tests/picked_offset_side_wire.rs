use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn send(r: &mut KernelDocumentRegistryV2, mut q: Value) -> Value {
    q["protocolVersion"] = json!(2);
    q["documentId"] = json!("offset-review");
    serde_json::from_str(&run_session_command_v2(r, &q.to_string())).unwrap()
}
fn execute(r: &mut KernelDocumentRegistryV2, rev: u64, cmd: Value) -> Value {
    send(r, json!({"op":"execute","expectedRevision":rev,"command":cmd}))
}
fn setup(reverse: bool) -> KernelDocumentRegistryV2 {
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(send(&mut r,json!({"op":"open"}))["ok"],true);
    let (a,b)=(json!({"x":0,"y":0,"z":0}),json!({"x":15,"y":20,"z":0}));
    let (a,b)=if reverse {(b,a)} else {(a,b)};
    assert_eq!(execute(&mut r,0,json!({"type":"line","id":"rail","start":a,"end":b}))["revision"],1);
    r
}
fn preview(r:&mut KernelDocumentRegistryV2,both:bool)->Value {
    let cmd=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"rail","pick":[1.,3.],
        "distance":5.,"both_sides":both,"output_prefix":"pair","chart":{"origin":{"x":0,"y":0,"z":0},
        "x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}}}]});
    let r=execute(r,1,json!({"type":"preview","owner":"cursor","base_revision":1,"edit":cmd}));
    assert_eq!(r["ok"],true,"{r}");r["result"]["reply"]["output"]["lease"].clone()
}
fn query(r:&mut KernelDocumentRegistryV2,rev:u64,l:&Value,id:&str,p:[f64;2])->Value {
    send(r,json!({"op":"query_offset_preview_side","expectedRevision":rev,"previewLease":l,"source":id,"pick":p}))
}
fn save(r:&mut KernelDocumentRegistryV2)->Value {
    send(r,json!({"op":"checkpoint","expectedRevision":1}))["result"]["archive"].clone()
}

#[test]
fn same_opposite_zero_unknown_are_read_only_on_both_orientations() {
    for reverse in [false,true] {
        let mut r=setup(reverse);let cp=save(&mut r);assert!(cp.is_string());
        let l=preview(&mut r,true);assert_eq!(l["generation"],1);
        for (p,id,want) in [
            ([1.00000000000014,3.00000000000009],"rail","same"),
            ([4.,1.],"rail","opposite"),([3.,4.],"rail","zero"),
            ([2f64.powi(500),1.],"rail","unknown"),([1.,3.],"wrong","unknown"),
        ] {
            let a=query(&mut r,1,&l,id,p);assert_eq!(a["ok"],true,"{a}");assert_eq!(a["revision"],1);
            assert_eq!(a["result"],json!({"op":"query_offset_preview_side","previewLease":l,"source":id,"pick":p,"side":want}));
            assert_eq!(save(&mut r),cp);
        }
        let read=send(&mut r,json!({"op":"read","expectedRevision":1,"chordTolerance":0.001,"previewLease":l,"entityIds":["pair:1","pair:2"]}));
        assert_eq!(read["result"]["views"].as_array().unwrap().len(),2);assert_eq!(read["revision"],1);
        assert_eq!(execute(&mut r,1,json!({"type":"commit_preview","lease":l}))["revision"],2);
        assert_eq!(query(&mut r,2,&l,"rail",[1.,3.])["error"]["code"],"stalePreview");
    }
}
#[test]
fn stale_wrong_and_nonpair_leases_cannot_certify_and_no_query_consumes_a_generation() {
    let mut r=setup(false);let cp=save(&mut r);let l=preview(&mut r,true);
    let mut bad=l.clone();bad["owner"]=json!("other");assert_eq!(query(&mut r,1,&bad,"rail",[1.,3.])["error"]["code"],"stalePreview");
    assert_eq!(query(&mut r,0,&l,"rail",[1.,3.])["error"]["code"],"staleRevision");
    assert_eq!(execute(&mut r,1,json!({"type":"cancel_preview","lease":l}))["ok"],true);
    assert_eq!(query(&mut r,1,&l,"rail",[1.,3.])["error"]["code"],"stalePreview");
    let second=preview(&mut r,false);assert_eq!(second["generation"],2);
    assert_eq!(query(&mut r,1,&second,"rail",[1.,3.])["result"]["side"],"unknown");
    assert_eq!(query(&mut r,1,&l,"rail",[1.,3.])["error"]["code"],"stalePreview");
    assert_eq!(save(&mut r),cp);
}
