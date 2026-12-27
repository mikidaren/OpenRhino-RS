//! Exercise public JSON, native B-Rep, preview, cold checkpoint and atomic Undo.
//! Captured requests/replies can be replayed byte-for-byte on the built WASM.
use serde_json::{json, Value};
use tomo_geom::{Plane,Vec3};
use tomo_kernel_wasm::session_v2::{KernelDocumentRegistryV2,run_session_command_v2};
use tomo_nurbs::brep::v2::{command::EntityIdV2, measure::measure, session::KernelSessionV2, RigidPlacement};

fn rpc(r:&mut KernelDocumentRegistryV2, doc:&str, op:&str, fields:Value) ->Value{
    let mut v=json!({"documentId":doc,"protocolVersion":2,"op":op});
    v.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let req=v.to_string(); let response=run_session_command_v2(r,&req);
    println!("BOOLEAN_MANY_WIRE {}",json!([req,response]));
    serde_json::from_str(&response).unwrap()
}
fn run(r:&mut KernelDocumentRegistryV2, doc:&str, rev:u64, cmd:Value)->Value{
    rpc(r,doc,"execute",json!({"expectedRevision":rev,"command":cmd}))
}
fn archive(r:&mut KernelDocumentRegistryV2,doc:&str,rev:u64)->String{
    let out=rpc(r,doc,"checkpoint",json!({"expectedRevision":rev}));
    out["result"]["archive"].as_str().unwrap().to_owned()
}
fn setup(r:&mut KernelDocumentRegistryV2,doc:&str,c:[f64;2]){
    assert_eq!(rpc(r,doc,"open",json!({}))["revision"],0);
    for(i,(id,[x,y]))in [("a",[0.,0.]),("b",[1.,0.]),("c",c),("sentinel",[50.,3.])].into_iter().enumerate(){
        let frame=Plane{origin:Vec3::new(x,y,0.),..Plane::xy()};
        let p=RigidPlacement::try_from(frame).unwrap();
        let out=run(r,doc,i as u64,json!({"type":"box","id":id,"placement":p,"width":2.,"depth":1.,"height":1.}));
        assert_eq!(out["revision"],i+1,"{out}");
    }
}
fn many()->Value{json!({"type":"boolean_many","operation":"union","operands":["a","b","c"]})}
fn state(s:&str)->Vec<String>{
    KernelSessionV2::import_checkpoint_json("cold",s).unwrap().entities().map(|row|serde_json::to_string(&row).unwrap()).collect()
}
#[test]
fn ordered_union_preview_cancel_commit_cold_undo_redo(){
    let mut r=KernelDocumentRegistryV2::default(); let d="connected";
    setup(&mut r,d,[2.,0.]);
    let before=archive(&mut r,d,4);
    let draft=json!({"type":"preview","owner":"union","base_revision":4,"edit":many()});
    let p=run(&mut r,d,4,draft.clone()); assert_eq!(p["ok"],true,"{p}");
    let lease=p["result"]["reply"]["output"]["lease"].clone();
    assert_eq!(p["result"]["reply"]["output"]["change"]["removed"],json!(["b","c"]));
    assert_eq!(archive(&mut r,d,4),before);
    let displayed=rpc(&mut r,d,"read",json!({"entityId":"a","expectedRevision":4,"previewLease":lease,"chordTolerance":0.001}));
    assert_eq!(displayed["ok"],true,"{displayed}");
    assert_eq!(run(&mut r,d,4,json!({"type":"cancel_preview","lease":lease}))["ok"],true);
    assert_eq!(archive(&mut r,d,4),before);
    let p=run(&mut r,d,4,draft);
    let commit=run(&mut r,d,4,json!({"type":"commit_preview","lease":p["result"]["reply"]["output"]["lease"]}));
    assert_eq!(commit["revision"],5,"{commit}");
    for schema in ["ap214","ap242"] {
        let step=run(&mut r,d,5,json!({"type":"export_step","entity":"a","schema":schema}));
        assert_eq!(step["revision"],5,"{step}");
        assert!(step["result"]["reply"]["output"]["text"].as_str().unwrap().contains("MANIFOLD_SOLID_BREP"));
    }
    let fin=archive(&mut r,d,5);
    let orig=KernelSessionV2::import_checkpoint_json("original",&before).unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("verify",&fin).unwrap();
    let entity=|s:&str|EntityIdV2(s.into());
    assert_eq!(cold.entities().count(),2);
    assert_eq!(cold.history_depths(),(5,0));
    assert_eq!(measure(cold.body(&entity("a")).unwrap()).unwrap().volume,4.);
    assert_eq!(cold.body(&entity("sentinel")).unwrap(),orig.body(&entity("sentinel")).unwrap());
    let cold_doc="restored";
    assert_eq!(rpc(&mut r,cold_doc,"stage_open",json!({"archive":fin}))["revision"],5);
    assert_eq!(run(&mut r,cold_doc,5,json!({"type":"undo"}))["revision"],6);
    assert_eq!(state(&archive(&mut r,cold_doc,6)),state(&before));
    assert_eq!(run(&mut r,cold_doc,6,json!({"type":"redo"}))["revision"],7);
    assert_eq!(state(&archive(&mut r,cold_doc,7)),state(&fin));
}
#[test]
fn invalid_operands_leave_the_exact_checkpoint_unchanged() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "invalid-operands";
    setup(&mut r, d, [2., 0.]);
    let before = archive(&mut r, d, 4);
    for bad in [
        json!({"type":"boolean_many","operation":"union","operands":["a","b","a"]}),
        json!({"type":"boolean_many","operation":"union","operands":["a","b","c"],"left":"a"}),
        json!({"type":"boolean_many","operation":"union","operands":["a"]}),
        json!({"type":"boolean_many","operation":"union","operands":["a","b","missing"]}),
        json!({"type":"boolean_sets","operation":"split","targets":["a","b"],"tools":["b"]}),
        json!({"type":"boolean_sets","operation":"difference","targets":["a"],"tools":[]}),
    ] {
        let out = run(&mut r, d, 4, bad.clone());
        assert_eq!(out["ok"], false, "{bad}: {out}");
        assert_eq!(archive(&mut r, d, 4), before);
    }
    assert_eq!(run(&mut r, d, 3, many())["error"]["code"], "staleRevision");
    assert_eq!(archive(&mut r, d, 4), before);
}
#[test]
fn ordered_union_undo_rebranch_does_not_reuse_retired_root_topology() {
    let mut r=KernelDocumentRegistryV2::default(); let d="branch";
    setup(&mut r,d,[2.,0.]);
    let edit=run(&mut r,d,4,many());
    let change=&edit["result"]["reply"]["output"]["change"]["topology"];
    let first:std::collections::BTreeSet<_>=change["created"].as_array().unwrap().iter().map(Value::to_string).collect();
    assert!(!first.is_empty());
    assert_eq!(run(&mut r,d,5,json!({"type":"undo"}))["revision"],6);
    let second=run(&mut r,d,6,many());
    assert_eq!(second["revision"],7,"{second}");
    let second=&second["result"]["reply"]["output"]["change"]["topology"];
    assert!(second["created"].as_array().unwrap().iter().all(|x| !first.contains(&x.to_string())));
    let s=KernelSessionV2::import_checkpoint_json("clean",&archive(&mut r,d,7)).unwrap();
    assert_eq!(s.history_depths(),(5,0));
}
#[test]
fn ordered_union_authors_linked_third_operand_or_honors_its_access_mode() {
    use tomo_nurbs::brep::v2::{primitives::create_box,BodyId,command::KernelEntityV2};
    for mode in ["normal","locked","hidden"] {
        let mut seed=KernelSessionV2::new("graph-seed").unwrap();
        let mut r=KernelDocumentRegistryV2::default();
        let body=|s:&str,x:f64|create_box(BodyId(s.into()),RigidPlacement::try_from(Plane{origin:Vec3::new(x,0.,0.),..Plane::xy()}).unwrap(),2.,1.,1.).unwrap();
        seed.import_bodies_atomic_at(0,vec![body("a",0.),body("b",1.)]).unwrap();
        let layer="00000000-0000-0000-0000-000000000010";
        let graph=serde_json::from_value(json!({
            "schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1.,
            "source_omissions":[],"materials":[],"groups":[],"definitions":[],"instances":[],
            "layers":[{"id":layer,"name":"level","parent":null,"material":null,"color":[0,0,0,0],
                "plot_color":[0,0,0,0],"plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true}],
            "objects":[{"id":"00000000-0000-0000-0000-000000000020","name":"linked third","owner":{"kind":"model"},
                "mode":mode,"layer":layer,"material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"c"}}]
        })).unwrap();
        seed.import_document_atomic_at(1,graph,vec![KernelEntityV2::Body{body:body("c",2.)}]).unwrap();
        let before=seed.export_checkpoint_json().unwrap();
        let opened=rpc(&mut r,mode,"stage_open",json!({"archive":before})); assert_eq!(opened["revision"],2,"{opened}");
        let result = run(&mut r, mode, 2, many());
        if mode == "normal" {
            assert_eq!(result["revision"], 3, "{result}");
            let after = archive(&mut r, mode, 3);
            let cold = KernelSessionV2::import_checkpoint_json("linked-union", &after).unwrap();
            assert_eq!(cold.entities().count(), 1);
            assert_eq!(measure(cold.body(&EntityIdV2("a".into())).unwrap()).unwrap().volume, 4.);
            assert!(cold.document_graph().unwrap().objects.iter().all(|row| {
                !matches!(&row.geometry, tomo_nurbs::brep::v2::session::session_document::DocumentGeometryV2::SessionEntity { id } if id.0 == "c")
            }));
            assert_eq!(run(&mut r, mode, 3, json!({"type":"undo"}))["revision"], 4);
            let restored = archive(&mut r, mode, 4);
            assert_eq!(state(&restored), state(&before));
            assert_eq!(
                KernelSessionV2::import_checkpoint_json("linked-undo", &restored).unwrap().document_graph(),
                KernelSessionV2::import_checkpoint_json("linked-before", &before).unwrap().document_graph(),
            );
        } else {
            assert_eq!(result["ok"], false);
            assert_eq!(archive(&mut r, mode, 2), before);
        }
    }
}
#[test]
fn ordered_union_sixteen_operands_produce_one_edit(){
    let mut r=KernelDocumentRegistryV2::default(); let d="sixteen";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    let ids:Vec<_>=(0..16).map(|i|format!("piece-{i}")).collect();
    for (i,id) in ids.iter().enumerate(){
        let frame=Plane{origin:Vec3::new(i as f64,0.,0.),..Plane::xy()};
        assert_eq!(run(&mut r,d,i as u64,json!({"type":"box","id":id,"placement":RigidPlacement::try_from(frame).unwrap(),"width":2.,"height":1.,"depth":1.}))["revision"],i+1);
    }
    let out=run(&mut r,d,16,json!({"type":"boolean_many","operation":"union","operands":ids}));
    assert_eq!(out["revision"],17,"{out}");
    let s=KernelSessionV2::import_checkpoint_json("restored-cap",&archive(&mut r,d,17)).unwrap();
    assert_eq!(s.entities().count(),1);
    assert_eq!(measure(s.body(&EntityIdV2("piece-0".into())).unwrap()).unwrap().volume,17.);
    assert_eq!(s.history_depths(),(17,0));
    assert_eq!(run(&mut r,d,17,json!({"type":"undo"}))["revision"],18);
    let s=KernelSessionV2::import_checkpoint_json("restored-undo",&archive(&mut r,d,18)).unwrap();
    assert_eq!(s.entities().count(),16);
}
