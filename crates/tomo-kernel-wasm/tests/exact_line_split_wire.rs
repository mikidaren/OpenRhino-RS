use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

struct Wire(KernelDocumentRegistryV2);

impl Wire {
    fn call(&mut self, doc: &str, op: &str, extra: Value) -> Value {
        let mut input = json!({"protocolVersion": 2, "documentId": doc, "op": op});
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let input = input.to_string();
        let output = run_session_command_v2(&mut self.0, &input);
        // Replay these same bytes against the generated session_command_v2
        // export without parsing/re-serializing either side in JavaScript.
        if std::env::var_os("TOMO_V2_EXACT_EDIT_WITNESS").is_some() {
            println!("EXACT_EDIT_WITNESS {}", json!([input, output]));
        }
        serde_json::from_str(&output).unwrap()
    }

    fn edit(&mut self, doc: &str, revision: u64, command: Value) -> Value {
        self.call(
            doc,
            "execute",
            json!({"expectedRevision": revision, "command": command}),
        )
    }

    fn read(&mut self, doc: &str, revision: u64) -> Value {
        let reply = self.call(
            doc,
            "read",
            json!({"expectedRevision": revision, "chordTolerance": 0.001}),
        );
        assert_eq!(reply["ok"], true, "{reply}");
        reply["result"].clone()
    }

    fn checkpoint(&mut self, doc: &str, revision: u64) -> String {
        let reply = self.call(doc, "checkpoint", json!({"expectedRevision": revision}));
        assert_eq!(reply["ok"], true, "{reply}");
        reply["result"]["archive"].as_str().unwrap().to_owned()
    }
}

fn vec3(x: f64, y: f64, z: f64) -> Value {
    json!({"x": x, "y": y, "z": z})
}

fn line(end: Value) -> Value {
    json!({
        "type": "line", "id": "survey-line",
        "start": vec3(40_000_000.0, -5_000_000.0, 3.0), "end": end
    })
}

fn split(x: f64) -> Value {
    json!({
        "type": "split_plane", "body": "source", "negative_body": "negative",
        "positive_body": "positive", "section_face": "new-section",
        "local_plane": {
            "origin": vec3(x, 0., 0.), "x_axis": vec3(0., 1., 0.),
            "y_axis": vec3(0., 0., 1.), "normal": vec3(1., 0., 0.)
        }
    })
}

fn edited(reply: &Value, revision: u64) {
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], revision);
    assert_eq!(reply["result"]["reply"]["base_revision"], revision - 1);
    assert_eq!(reply["result"]["reply"]["output"]["kind"], "edited");
}

fn rejected(reply: &Value, code: &str) {
    assert_eq!(reply["ok"], false, "{reply}");
    assert_eq!(reply["error"]["code"], code, "{reply}");
}

#[test]
fn line_and_split_are_one_owner_edits_with_strict_admission_and_cold_redo() {
    let mut wire = Wire(KernelDocumentRegistryV2::default());
    let doc = "exact-edit-live";
    let cold = "exact-edit-cold";
    assert_eq!(wire.call(doc, "open", json!({}))["revision"], 0);
    let exact_line = line(vec3(40_000_000.125, -5_000_000.25, 3.5));
    let mut bad_line = exact_line.clone();
    bad_line["legacyMesh"] = json!({});
    rejected(&wire.edit(doc, 0, bad_line), "invalidRequest");
    rejected(&wire.edit(doc, 1, exact_line.clone()), "staleRevision");
    rejected(
        &wire.edit(doc, 0, line(vec3(40_000_000.0, -5_000_000.0, 3.0))),
        "geometryRejected",
    );
    assert_eq!(wire.read(doc, 0)["views"], json!([]));
    edited(&wire.edit(doc, 0, exact_line), 1);
    let line_only = wire.read(doc, 1);
    assert_eq!(line_only["undoDepth"], 1);
    let line_view = &line_only["views"][0];
    assert_eq!(line_view["entityId"], "survey-line");
    assert_eq!(line_view["display"]["kind"], "curve");
    assert_eq!(line_view["display"]["representation"], "line");
    assert_eq!(
        line_view["display"]["positions"],
        json!([[0., 0., 0.], [0.125, -0.25, 0.5]])
    );

    let placement = json!({
        "origin": vec3(32., -8., 4.), "x_axis": vec3(0., 1., 0.),
        "y_axis": vec3(0., 0., 1.), "normal": vec3(1., 0., 0.)
    });
    edited(
        &wire.edit(doc, 1, json!({
            "type": "box", "id": "source", "placement": placement,
            "width": 4., "depth": 3., "height": 2.
        })),
        2,
    );
    let before = wire.read(doc, 2);
    let mut malformed = split(1.);
    malformed["local_plane"]["ignored"] = json!(true);
    rejected(&wire.edit(doc, 2, malformed), "invalidRequest");
    rejected(&wire.edit(doc, 1, split(1.)), "staleRevision");
    rejected(&wire.edit(doc, 2, split(5.)), "geometryRejected");
    assert_eq!(wire.read(doc, 2), before);

    let receipt = wire.edit(doc, 2, split(1.));
    edited(&receipt, 3);
    let change = &receipt["result"]["reply"]["output"]["change"];
    assert_eq!(change["removed"], json!(["source"]));
    assert_eq!(change["upserted"], json!(["negative", "positive"]));

    let after = wire.read(doc, 3);
    assert_eq!(after["undoDepth"], 3);
    assert_eq!(after["redoDepth"], 0);
    assert_eq!(after["views"][2], *line_view);
    for (i, (id, volume)) in [("negative", 6.), ("positive", 18.)].into_iter().enumerate() {
        let body = &after["views"][i];
        assert_eq!(body["entityId"], id);
        assert_eq!(body["display"]["status"], "ready");
        assert_eq!(body["display"]["placement"], placement);
        assert!(body["display"]["triangleFaceIds"].as_array().unwrap().contains(&json!("new-section")));
        let read = wire.edit(doc, 3, json!({"type": "mass_properties", "entity": id}));
        assert_eq!(read["revision"], 3, "{read}");
        let measured = read["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap();
        assert!((measured - volume).abs() < 1e-9, "{id}: {measured}");
    }

    edited(&wire.edit(doc, 3, json!({"type": "undo"})), 4);
    let undone = wire.read(doc, 4);
    assert_eq!(undone["views"], before["views"]);
    assert_eq!(undone["undoDepth"], 2);
    assert_eq!(undone["redoDepth"], 1);
    let archive = wire.checkpoint(doc, 4);
    let opened = wire.call(cold, "stage_open", json!({"archive": archive}));
    assert_eq!(opened["ok"], true, "{opened}");
    assert_eq!(opened["revision"], 4);
    assert_eq!(wire.checkpoint(cold, 4), archive);
    assert_eq!(wire.read(cold, 4), undone);

    edited(&wire.edit(cold, 4, json!({"type": "redo"})), 5);
    assert_eq!(wire.read(cold, 5), after);
    edited(&wire.edit(cold, 5, json!({"type": "undo"})), 6);
    edited(&wire.edit(cold, 6, json!({"type": "undo"})), 7);
    assert_eq!(wire.read(cold, 7)["views"], line_only["views"]);
    edited(&wire.edit(cold, 7, json!({"type": "undo"})), 8);
    assert_eq!(wire.read(cold, 8)["views"], json!([]));
    edited(&wire.edit(cold, 8, json!({"type": "redo"})), 9);
    assert_eq!(wire.read(cold, 9)["views"], line_only["views"]);
    assert_eq!(wire.read(doc, 4), undone);
}
