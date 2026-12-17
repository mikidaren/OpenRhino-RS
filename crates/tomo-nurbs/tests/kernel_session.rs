use serde_json::{json, Value};
use tomo_nurbs::kernel_session::{run_session_command, KernelSession};

fn call(kernel: &mut KernelSession, id: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(1);
    request["documentId"] = json!(id);
    serde_json::from_str(&run_session_command(kernel, &request.to_string())).unwrap()
}

fn apply(kernel: &mut KernelSession, id: &str, revision: u64, command: Value) -> Value {
    call(kernel, id, json!({"op":"apply","expectedRevision":revision,"command":command}))
}

fn action(kernel: &mut KernelSession, id: &str, op: &str, revision: u64) -> Value {
    call(kernel, id, json!({"op":op,"expectedRevision":revision}))
}

fn box_command(name: &str) -> Value {
    json!({"op":"createBox","shellId":name,"dims":[6.,0.2,4.]})
}

fn revision(reply: &Value, expected: u64) {
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], expected, "{reply}");
}

#[test]
fn edit_history_is_owned_by_one_document_with_current_revision() {
    let mut k = KernelSession::default();
    revision(&call(&mut k, "a", json!({"op":"open"})), 0);
    revision(&call(&mut k, "b", json!({"op":"open"})), 0);
    let base = apply(&mut k, "a", 0, box_command("wall"));
    revision(&base, 1);
    let peer = apply(&mut k, "b", 0, box_command("wall"));
    revision(&peer, 1);

    let face = &base["bodies"][0]["body"]["shell"]["topFace"];
    let resize = json!({"op":"resizeFace","shellId":"wall","faceId":face,"distance":0.5});
    let edit = apply(&mut k, "a", 1, resize.clone());
    revision(&edit, 2);
    let a = &base["bodies"][0];
    let b = &edit["bodies"][0];
    assert!((a["display"]["volume"].as_f64().unwrap() - 4.8).abs() < 1e-12);
    assert!((b["display"]["volume"].as_f64().unwrap() - 5.4).abs() < 1e-12);
    for key in ["shell", "edges", "coedges", "loops", "faces"] {
        assert_eq!(a["body"][key], b["body"][key], "{key}");
    }
    assert_eq!(
        apply(&mut k, "a", 1, resize)["error"]["code"],
        "staleRevision"
    );
    assert_eq!(
        apply(&mut k, "a", 2, json!({"op":"resizeFace","shellId":"wall","faceId":face,"distance":-5.0}))["error"]["code"],
        "wouldCollapse"
    );
    assert_eq!(call(&mut k, "a", json!({"op":"read"})), edit);
    assert_eq!(call(&mut k, "b", json!({"op":"read"})), peer);
    let undo = action(&mut k, "a", "undo", 2);
    revision(&undo, 3);
    assert_eq!(undo["bodies"], base["bodies"]);
    assert_eq!(action(&mut k, "a", "redo", 2)["error"]["code"], "staleRevision");
    let redo = action(&mut k, "a", "redo", 3);
    revision(&redo, 4);
    assert_eq!(redo["bodies"], edit["bodies"]);
    assert_eq!(call(&mut k, "b", json!({"op":"read"})), peer);
}

#[test]
fn checkpoint_cold_open_carries_history_and_rebuilds_picking_cache() {
    let mut host = KernelSession::default();
    call(&mut host, "a", json!({"op":"open"}));
    let base = apply(&mut host, "a", 0, box_command("wall"));
    let moved = apply(
        &mut host, "a", 1,
        json!({"op":"translate","shellId":"wall","delta":[1.,2.,3.]}),
    );
    revision(&moved, 2);
    let undone = action(&mut host, "a", "undo", 2);
    revision(&undone, 3);
    let exported = call(&mut host, "a", json!({"op":"checkpoint"}));
    let checkpoint = &exported["checkpoint"];
    assert_eq!(checkpoint["format"], "tomo.kernel.session/1");
    assert_eq!(checkpoint["documentId"], "a");
    assert_eq!(checkpoint["revision"], 3);
    assert!(checkpoint["bodies"][0].get("display").is_none());

    let mut cold = KernelSession::default();
    let opened = call(&mut cold, "a", json!({"op":"open","checkpoint":checkpoint}));
    assert_eq!(opened, undone);
    let body = &opened["bodies"][0]["body"];
    let display = &opened["bodies"][0]["display"];
    let faces = display["triangleFaceIds"].as_array().unwrap();
    let edges = display["edgeSegmentIds"].as_array().unwrap();
    assert_eq!(faces.len() * 3, display["indices"].as_array().unwrap().len());
    assert_eq!(edges.len(), 12);
    assert_eq!(edges.len() * 2, display["edges"].as_array().unwrap().len());
    assert!(faces.iter().all(|id| body["shell"]["faces"].as_array().unwrap().contains(id)));
    for (i, id) in edges.iter().enumerate() {
        let edge = body["edges"].as_array().unwrap().iter().find(|e| &e["id"] == id).unwrap();
        for (j, endpoint) in ["start","end"].into_iter().enumerate() {
            let point = body["vertices"].as_array().unwrap().iter()
                .find(|v| v["id"] == edge[endpoint]).unwrap();
            assert_eq!(display["edges"][i * 2 + j], point["point"]);
        }
    }
    let redo = action(&mut cold, "a", "redo", 3);
    revision(&redo, 4);
    assert_eq!(redo["bodies"], moved["bodies"]);
    let restored = call(&mut cold, "a", json!({"op":"restore","expectedRevision":4,"checkpoint":checkpoint}));
    revision(&restored, 5);
    assert_eq!(restored["bodies"], base["bodies"]);
    assert_eq!(action(&mut cold, "a", "redo", 5)["bodies"], moved["bodies"]);
}

#[test]
fn closed_document_cannot_reuse_an_old_revision() {
    let mut k = KernelSession::default();
    revision(&call(&mut k, "a", json!({"op":"open"})), 0);
    revision(&action(&mut k, "a", "close", 0), 0);
    revision(&call(&mut k, "a", json!({"op":"open"})), 1);
    assert_eq!(apply(&mut k, "a", 0, box_command("a"))["error"]["code"], "staleRevision");
    assert_eq!(action(&mut k, "a", "close", 0)["error"]["code"], "staleRevision");
    revision(&call(&mut k, "a", json!({"op":"read"})), 1);
}

#[test]
