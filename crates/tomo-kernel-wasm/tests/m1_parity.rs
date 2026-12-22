//! Every printed row is an actual native registry request/reply for the production Worker proof.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

#[test]
fn m1_geometry_replay() {
    let mut host = KernelDocumentRegistryV2::default();
    let mut revision = 0;
    let mut rpc = |op: &str, fields: Value, ok: bool| -> Value {
        let mut q = json!({"protocolVersion":2,"documentId":"m1-parity","op":op});
        if op != "open" {
            q["expectedRevision"] = json!(revision);
        }
        q.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let input = q.to_string();
        let raw = run_session_command_v2(&mut host, &input);
        let out: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(out["ok"], ok, "{input}: {raw}");
        if ok {
            revision = out["revision"].as_u64().unwrap();
        }
        println!("M1_WIRE {}", json!([input, raw]));
        out
    };
    let p = |x: f64, y: f64| json!({"x":x,"y":y,"z":0.});
    let chart = json!({"origin":p(0.,0.),"x_axis":p(1.,0.),"y_axis":p(0.,1.),"normal":{"x":0.,"y":0.,"z":1.}});
    rpc("open", json!({}), true);
    rpc(
        "execute",
        json!({"command":{"type":"point","id":"pt","point":p(2.,0.)}}),
        true,
    );
    rpc("read", json!({"chordTolerance":0.001}), true);
    for export in [
        json!({"format":"dxf","geometry":"model"}),
        json!({"format":"3dm","version":8}),
    ] {
        let o = rpc("export_exact", json!({"export":export}), true);
        assert!(o["result"]["byteLength"].as_u64().unwrap() > 80);
    }
    for (id, a, b) in [
        ("a", p(0., 0.), p(8., 0.)),
        ("b", p(8., 0.), p(9., 1.)),
        ("knife", p(2., -4.), p(2., 4.)),
        ("end", p(10., -4.), p(10., 4.)),
    ] {
        rpc(
            "execute",
            json!({"command":{"type":"line","id":id,"start":a,"end":b}}),
            true,
        );
    }
    let initial = rpc("read", json!({"chordTolerance":0.001}), true)["result"]["views"].clone();
    for command in [
        json!({"type":"replace_exact","edit":{"operation":"join","sources":["a","b"],"result":"joined","closed":false,"chart":chart}}),
        json!({"type":"replace_exact","edit":{"operation":"split_batch","targets":["a"],"cutters":["pt"],"output_prefix":"pieces","chart":chart}}),
        json!({"type":"curve_edit","edits":[{"operation":"trim_picked","curve":"a","cutters":["knife"],"pick":[0.5,0.1],"output_prefix":"trim","chart":chart}]}),
        json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"a","distance":1.25,"pick":[3.,1.],"output_prefix":"offset","chart":chart}]}),
        json!({"type":"curve_edit","edits":[{"operation":"extend_picked","curve":"a","cutters":["end"],"pick":[7.9,0.1],"chart":chart}]}),
    ] {
        rpc("execute", json!({"command":command}), true);
        let changed = rpc("read", json!({"chordTolerance":0.001}), true);
        assert_ne!(changed["result"]["views"], initial);
        rpc("checkpoint", json!({}), true);
        rpc("execute", json!({"command":{"type":"undo"}}), true);
        let undo = rpc("read", json!({"chordTolerance":0.001}), true);
        assert_eq!(undo["result"]["views"], initial);
    }
    rpc(
        "execute",
        json!({"command":{"type":"replace_exact","edit":{"operation":"join","sources":["a","pt"],"result":"bad","closed":false,"chart":chart}}}),
        false,
    );
    assert_eq!(
        rpc("read", json!({"chordTolerance":0.001}), true)["result"]["views"],
        initial
    );
}
