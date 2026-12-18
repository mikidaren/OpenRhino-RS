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
fn restore_preflight_rejects_invalid_same_id_candidate_without_touching_live_history() {
    let mut live = KernelSession::default();
    call(&mut live, "project", json!({"op":"open"}));
    let first = apply(&mut live, "project", 0, box_command("retained-wall"));
    apply(&mut live, "project", 1, box_command("retained-peer"));
    revision(&action(&mut live, "project", "undo", 2), 3);
    let before = call(&mut live, "project", json!({"op":"checkpoint"}));

    let mut foreign = before["checkpoint"].clone();
    foreign["documentId"] = json!("different-project");
    let mut duplicate_dormant_body = before["checkpoint"].clone();
    duplicate_dormant_body["redo"][0] = json!([
        first["bodies"][0]["body"], first["bodies"][0]["body"]
    ]);
    for invalid in [foreign, duplicate_dormant_body] {
        let reply = call(&mut live, "project", json!({
            "op":"validateRestore", "expectedRevision":3, "checkpoint":invalid
        }));
        assert_eq!(reply["error"]["code"], "invalidCheckpoint", "{reply}");
        assert_eq!(call(&mut live, "project", json!({"op":"checkpoint"})), before);
    }

    let mut corrupt_graph = before["checkpoint"].clone();
    corrupt_graph["redo"][0][0]["edges"][0]["end"] = json!("dangling");
    let reply = call(&mut live, "project", json!({
        "op":"validateRestore", "expectedRevision":3, "checkpoint":corrupt_graph
    }));
    assert_eq!(reply["error"]["code"], "invalidRequest", "{reply}");
    assert_eq!(call(&mut live, "project", json!({"op":"checkpoint"})), before);

    let mut exhausted = before["checkpoint"].clone();
    exhausted["revision"] = json!(9_007_199_254_740_991_u64);
    let reply = call(&mut live, "project", json!({
        "op":"validateRestore", "expectedRevision":3, "checkpoint":exhausted
    }));
    assert_eq!(reply["error"]["code"], "revisionOverflow", "{reply}");
    assert_eq!(call(&mut live, "project", json!({"op":"checkpoint"})), before);
    let redone = action(&mut live, "project", "redo", 3);
    revision(&redone, 4);
    assert_eq!(redone["bodies"].as_array().unwrap().len(), 2);
}

#[test]
fn same_id_restore_preflight_is_read_only_and_cold_history_survives_guarded_commit() {
    let id = "same-project";
    let mut source = KernelSession::default();
    call(&mut source, id, json!({"op":"open"}));
    apply(&mut source, id, 0, box_command("saved-model"));
    let source_redo = apply(&mut source, id, 1, box_command("saved-peer"));
    let source_current = action(&mut source, id, "undo", 2);
    let saved = call(&mut source, id, json!({"op":"checkpoint"}))["checkpoint"].clone();
    let mut cold = KernelSession::default();
    let cold_opened = call(&mut cold, id, json!({"op":"open","checkpoint":saved}));
    assert_eq!(cold_opened, source_current);
    assert_eq!(action(&mut cold, id, "redo", 3)["bodies"], source_redo["bodies"]);

    let mut live = KernelSession::default();
    call(&mut live, id, json!({"op":"open"}));
    let old = apply(&mut live, id, 0, box_command("do-not-close"));
    let competing_open = call(&mut live, id, json!({"op":"open","checkpoint":saved}));
    assert_eq!(competing_open["error"]["code"], "documentAlreadyOpen");

    let checked = call(&mut live, id, json!({
        "op":"validateRestore","expectedRevision":1,"checkpoint":saved
    }));
    revision(&checked, 1);
    assert_eq!(checked["bodies"], old["bodies"]);
    assert_eq!(checked["restoreValidation"], json!({"checkpointRevision":3,"nextRevision":4}));
    assert_eq!(call(&mut live, id, json!({"op":"read"})), old);

    let edited = apply(&mut live, id, 1, box_command("new-live-peer"));
    let stale = call(&mut live, id, json!({
        "op":"restore","expectedRevision":1,"checkpoint":saved
    }));
    assert_eq!(stale["error"]["code"], "staleRevision");
    assert_eq!(call(&mut live, id, json!({"op":"read"})), edited);

    let checked_again = call(&mut live, id, json!({
        "op":"validateRestore","expectedRevision":2,"checkpoint":saved
    }));
    revision(&checked_again, 2);
    let swapped = call(&mut live, id, json!({
        "op":"restore","expectedRevision":2,"checkpoint":saved
    }));
    revision(&swapped, 4);
    assert!(swapped.get("restoreValidation").is_none());
    assert_eq!(swapped["bodies"], source_current["bodies"]);
    let redone = action(&mut live, id, "redo", 4);
    revision(&redone, 5);
    assert_eq!(redone["bodies"], source_redo["bodies"]);
    let undone = action(&mut live, id, "undo", 5);
    revision(&undone, 6);
    assert_eq!(undone["bodies"], source_current["bodies"]);
}

#[test]
fn exact_preview_is_detached_cancel_is_noop_and_commit_revalidates_the_same_command() {
    let mut k = KernelSession::default();
    let id = "live";
    call(&mut k, id, json!({"op":"open"}));
    let first = apply(&mut k, id, 0, box_command("wall"));
    apply(&mut k, id, 1, box_command("neighbor"));
    revision(&action(&mut k, id, "undo", 2), 3);
    let before = call(&mut k, id, json!({"op":"checkpoint"}));
    let face = &first["bodies"][0]["body"]["shell"]["topFace"];
    let resize = json!({"op":"resizeFace","shellId":"wall","faceId":face,"distance":0.5});
    let move_by = json!({"op":"translate","shellId":"wall","delta":[1.,2.,3.]});
    let peek = |k: &mut KernelSession, at: u64, command: &Value| call(
        k, id, json!({"op":"preview","expectedRevision":at,"command":command})
    );

    let preview = peek(&mut k, 3, &resize);
    revision(&preview, 3);
    assert_eq!(preview["bodies"], before["bodies"], "the live view must not be replaced");
    assert!((preview["preview"]["display"]["volume"].as_f64().unwrap() - 5.4).abs() < 1e-12);
    assert_eq!(preview["preview"]["body"]["shell"]["topFace"], *face);
    assert_eq!(preview["preview"]["display"]["edgeSegmentIds"],
        first["bodies"][0]["display"]["edgeSegmentIds"]);
    // Cancellation only discards the transient reply. No Rust cancel or history record.
    drop(preview);
    assert_eq!(call(&mut k, id, json!({"op":"checkpoint"})), before);
    assert_eq!(peek(&mut k, 3, &json!({"op":"delete","shellId":"wall"}))["error"]["code"],
        "unsupportedPreview");
    let bad_dist = json!({"op":"resizeFace","shellId":"wall","faceId":face,"distance":-5.0});
    assert_eq!(peek(&mut k, 3, &bad_dist)["error"]["code"], "wouldCollapse");
    assert_eq!(call(&mut k, id, json!({"op":"checkpoint"})), before);

    let move_preview = peek(&mut k, 3, &move_by);
    revision(&move_preview, 3);
    let moved = apply(&mut k, id, 3, move_by);
    revision(&moved, 4);
    assert_eq!(moved["bodies"][0], move_preview["preview"]);
    assert!(moved.get("preview").is_none());
    assert_eq!(peek(&mut k, 3, &resize)["error"]["code"], "staleRevision");
    assert_eq!(apply(&mut k, id, 3, resize.clone())["error"]["code"], "staleRevision");
    assert_eq!(call(&mut k, id, json!({"op":"read"})), moved);

    let latest_preview = peek(&mut k, 4, &resize);
    revision(&latest_preview, 4);
    let applied = apply(&mut k, id, 4, resize);
    revision(&applied, 5);
    assert_eq!(applied["bodies"][0], latest_preview["preview"]);
    assert_eq!(action(&mut k, id, "redo", 5)["error"]["code"], "nothingToRedo");
    let undo = action(&mut k, id, "undo", 5);
    revision(&undo, 6);
    assert_eq!(undo["bodies"], moved["bodies"], "one Undo undoes only the confirmed resize");
}
