//! Root mutations and history keep their exact legacy native topology on request,
//! while the normal interactive acknowledgement carries only actual changed IDs.
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

fn rpc(registry: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request=json!({"protocolVersion":2,"documentId":doc,"op":op});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(registry,&request.to_string())).unwrap()
}
fn ok(registry:&mut KernelDocumentRegistryV2,doc:&str,op:&str,fields:Value)->Value {
    let result=rpc(registry,doc,op,fields);
    assert_eq!(result["ok"],true,"{doc} {op}: {result}");
    result
}
fn checkpoint(registry:&mut KernelDocumentRegistryV2,doc:&str,rev:u64)->String {
    ok(registry,doc,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"]
        .as_str().unwrap().to_owned()
}
fn p(x:f64,y:f64,z:f64)->Value { json!({"x":x,"y":y,"z":z}) }
fn root(id:&str)->Value { json!({"kind":"entity","id":id}) }

#[test]
fn mixed_root_edits_and_history_remain_same_native_mutation_and_lazy_topology() {
    let mut r=KernelDocumentRegistryV2::default();
    let pose=RigidPlacement::try_from(Plane::xy()).unwrap();
    ok(&mut r,"full","open",json!({}));
    for (i, c) in [
        json!({"type":"box","id":"solid","placement":pose,"width":2.5,"depth":1.5,"height":3.}),
        json!({"type":"line","id":"line","start":p(1.,2.,0.),"end":p(6.,2.,0.)}),
        json!({"type":"point","id":"point","point":p(2.,2.,1.)}),
    ].into_iter().enumerate() {
        ok(&mut r,"full","execute",json!({"expectedRevision":i,"command":c}));
    }
    let archive=checkpoint(&mut r,"full",3);
    ok(&mut r,"compact","stage_open",json!({"archive":archive}));
    let targets=json!([root("solid"),root("line"),root("point")]);
    let outputs:Vec<_>=[1,2].into_iter().flat_map(|i|
        ["solid","line","point"].into_iter().map(move |id|
            json!({"kind":"entity","entity_id":format!("{id}-{i}")}))).collect();
    let commands=[
        ("transform_batch",json!({"type":"transform_batch","targets":targets,
           "transform":{"kind":"move","world_displacement":p(1.,3.,0.)}})),
        ("transform_batch",json!({"type":"transform_batch","targets":targets,
           "transform":{"kind":"rotate_angle","world_pivot":p(0.,0.,0.),"world_axis":p(0.,0.,1.),
             "radians":std::f64::consts::FRAC_PI_6}})),
        ("transform_batch",json!({"type":"transform_batch","targets":targets,
           "transform":{"kind":"scale","world_pivot":p(0.,0.,0.),"factors":p(1.5,1.5,1.5)}})),
        ("array_batch",json!({"type":"array_batch","targets":targets,"outputs":outputs,
           "pattern":{"kind":"linear","world_step":p(2.,4.,1.),"copies":2}})),
        ("remove_batch",json!({"type":"remove_batch","targets":[root("solid-1"),root("line"),root("point-2")]})),
        ("undo",json!({"type":"undo"})), ("redo",json!({"type":"redo"})),
        ("undo",json!({"type":"undo"})), ("undo",json!({"type":"undo"})),
        ("redo",json!({"type":"redo"})), ("redo",json!({"type":"redo"})),
    ];
    for (i,(kind,c)) in commands.into_iter().enumerate() {
        let base=3+i as u64;
        let rev=base+1;
        let id=format!("bulk-{base}");
        let old=ok(&mut r,"full","execute",json!({"expectedRevision":base,"command":c}));
        let new=ok(&mut r,"compact","execute",json!({"expectedRevision":base,"mutationReceiptId":id,"command":c}));
        assert_eq!(old["revision"],rev); assert_eq!(new["revision"],rev);
        assert_eq!(new["result"]["mutationReceipt"],
            json!({"id":id,"kind":kind,"revision":rev,"topology":"on_demand"}));
        let mut lean=old["result"]["reply"].clone();
        lean["output"]["change"].as_object_mut().unwrap().remove("topology");
        assert_eq!(new["result"]["reply"],lean);
        let probe=ok(&mut r,"compact","read_mutation_receipt",json!({
            "expectedRevision":rev,"mutationReceiptId":id,"mutationKind":kind}));
        assert_eq!(probe["result"]["reply"],lean);
        let detailed=ok(&mut r,"compact","read_mutation_receipt",json!({
            "expectedRevision":rev,"mutationReceiptId":id,"mutationKind":kind,"includeTopology":true}));
        assert_eq!(detailed["result"]["mutationReceipt"]["topology"],"included");
        assert_eq!(detailed["result"]["reply"],old["result"]["reply"]);
        let stable=checkpoint(&mut r,"compact",rev);
        assert_eq!(stable,checkpoint(&mut r,"full",rev));
        for (nonce,tag,r_v) in [
            ("not-current".into(),kind,rev),
            (id.clone(),if kind=="undo" {"redo"} else {"undo"},rev),
            (id.clone(),kind,base),
        ] {
            assert_eq!(rpc(&mut r,"compact","read_mutation_receipt",json!({
                "expectedRevision":r_v,"mutationReceiptId":nonce,"mutationKind":tag}))["ok"],false);
        }
        assert_eq!(checkpoint(&mut r,"compact",rev),stable);
    }

    let revision=14;
    let final_archive=checkpoint(&mut r,"compact",revision);
    ok(&mut r,"cold","stage_open",json!({"archive":final_archive}));
    assert_eq!(checkpoint(&mut r,"cold",revision),final_archive);
    let out=rpc(&mut r,"cold","read_mutation_receipt",json!({
        "expectedRevision":revision,"mutationReceiptId":"bulk-13","mutationKind":"redo"}));
    assert_eq!(out["ok"],false,"a receipt is scoped to the actual live incarnation");
}

#[test]
fn subobject_partition_keeps_full_direct_and_exact_lazy_inverse_history_topology() {
    let mut r=KernelDocumentRegistryV2::default();
    let pose=RigidPlacement::try_from(Plane::xy()).unwrap();
    ok(&mut r,"full","open",json!({}));
    ok(&mut r,"full","execute",json!({"expectedRevision":0,"command":
        {"type":"box","id":"solid","placement":pose,"width":8.,"depth":6.,"height":4.}}));
    let initial=checkpoint(&mut r,"full",1);
    ok(&mut r,"compact","stage_open",json!({"archive":initial}));
    let partition=json!({"type":"partition_face_rect","target":{"body":"solid","face":"f1"},
        "min_uv":[2.,2.],"max_uv":[6.,4.],"new_face":"patch"});
    let not_compact=rpc(&mut r,"compact","execute",json!({"expectedRevision":1,
        "mutationReceiptId":"cannot-omit-subobject","command":partition}));
    assert_eq!(not_compact["error"]["code"],"invalidMutationReceipt");
    assert_eq!(checkpoint(&mut r,"compact",1),initial);

    let direct=ok(&mut r,"compact","execute",json!({"expectedRevision":1,"command":partition}));
    let existing=json!({"body":"solid","entity":{"kind":"face","id":"f1"}});
    let patch=json!({"body":"solid","entity":{"kind":"face","id":"patch"}});
    assert_eq!(direct["result"]["reply"]["output"]["change"]["topology"]["split"],
        json!([{"from":existing,"into":[existing,patch]}]));
    ok(&mut r,"full","execute",json!({"expectedRevision":1,"command":partition}));
    let edited=checkpoint(&mut r,"full",2);
    for (i,kind) in ["undo","redo"].into_iter().enumerate() {
        let base=2+i as u64;
        let rev=base+1;
        let id=format!("subobject-history-{kind}");
        let legacy=ok(&mut r,"full","execute",json!({"expectedRevision":base,"command":{"type":kind}}));
        let lean=ok(&mut r,"compact","execute",json!({"expectedRevision":base,"mutationReceiptId":id,"command":{"type":kind}}));
        assert_eq!(lean["result"]["mutationReceipt"]["kind"],kind);
        assert!(lean["result"]["reply"]["output"]["change"].get("topology").is_none());
        let details=ok(&mut r,"compact","read_mutation_receipt",json!({"expectedRevision":rev,
            "mutationReceiptId":id,"mutationKind":kind,"includeTopology":true}));
        assert_eq!(details["result"]["reply"],legacy["result"]["reply"]);
        let topology=&details["result"]["reply"]["output"]["change"]["topology"];
        if kind=="undo" {
            assert_eq!(topology["merged"],json!([{"from":[existing,patch],"into":existing}]));
        } else {
            assert_eq!(topology["split"],json!([{"from":existing,"into":[existing,patch]}]));
        }
        assert_eq!(checkpoint(&mut r,"compact",rev),checkpoint(&mut r,"full",rev));
    }
    let mut after:Value=serde_json::from_str(&checkpoint(&mut r,"compact",4)).unwrap();
    after["revision"]=json!(2);
    assert_eq!(after,serde_json::from_str::<Value>(&edited).unwrap());
}
