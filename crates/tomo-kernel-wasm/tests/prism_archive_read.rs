use serde_json::{json, Value};
use tomo_kernel_wasm::{prism_archive_read, prism_command};

fn call(dispatch: fn(&str) -> String, input: &Value) -> Value {
    serde_json::from_str(&dispatch(&input.to_string())).unwrap()
}

#[test]
fn issued_legacy_archive_reads_keep_their_exact_version_geometry_and_ids() {
    // Schema v4 includes a native v4 pierced slab and a placed v2 box.
    let legacy: Value = serde_json::from_str(include_str!(
        "../../../tools/cad-smoke/legacy-exact-v4.json"
    ))
    .unwrap();
    assert_eq!(legacy["schemaVersion"], 4);
    let mut records = legacy["exactBodies"].as_array().unwrap().clone();
    let seeds = [
        json!({"version":1,"unit":"m","op":"createBox","shellId":"read-box","dims":[1,2,3]}),
        json!({"version":3,"unit":"m","op":"createProfile","shellId":"read-L","ring":[[0,0],[4,0],[4,1],[1,1],[1,4],[0,4]],"height":4}),
    ];
    for seed in seeds {
        let created = call(prism_command, &seed);
        assert_eq!(created["ok"], true, "{created}");
        records.push(json!({"version":seed["version"],"unit":"m","body":created["body"]}));
    }
    let mut seen = Vec::new();
    for record in records {
        let mut request = record.clone();
        request["op"] = json!("read");
        let read = call(prism_archive_read, &request);
        assert_eq!(read["ok"], true, "{read}");
        assert_eq!(read, call(prism_command, &request));
        assert_eq!(read["version"], record["version"]);
        assert!(read["triangleFaceIds"].as_array().unwrap().len() >= 12);

        let version = record["version"].as_u64().unwrap();
        let (topology, expected) = match version {
            1 => ("topology", 6.0),
            2 => ("localTopology", 24.0),
            3 => ("topology", 28.0),
            4 => ("topology", 4.4),
            _ => unreachable!(),
        };
        assert!((read[topology]["volume"].as_f64().unwrap() - expected).abs() < 1e-9);
        seen.push(version);
    }
    seen.sort_unstable();
    assert_eq!(seen, [1, 2, 3, 4]);
}

#[test]
fn archive_edge_only_admits_a_named_unambiguous_read() {
    let create = r#"{"version":1,"unit":"m","op":"createBox","shellId":"old","dims":[1,2,3]}"#;
    let seed: Value = serde_json::from_str(&prism_command(create)).unwrap();
    assert_eq!(seed["ok"], true);
    let body = seed["body"].to_string();
    let inputs = [
        create.to_owned(),
        format!(r#"{{"version":1,"unit":"m","op":"migrate","body":{body}}}"#),
        format!(r#"{{"version":1,"unit":"m","op":"resizeFace","faceId":"old/face/z+","distance":1,"body":{body}}}"#),
        format!(r#"{{"version":1,"unit":"m","op":"read","distance":1,"body":{body}}}"#),
        format!(r#"{{"version":1,"unit":"m","op":"read","op":"read","body":{body}}}"#),
        format!(r#"{{"version":1,"version":1,"unit":"m","op":"read","body":{body}}}"#),
        format!(r#"{{"version":1,"unit":"m","unit":"m","op":"read","body":{body}}}"#),
        format!(r#"{{"version":1,"unit":"m","op":"read","body":{body},"body":{body}}}"#),
        format!(r#"[1,"m","read",{body}]"#),
        r#"{"version":3,"unit":"m","op":"read"}"#.to_owned(),
        format!(r#"{{"version":3,"unit":"m","op":"read","body":{body}}}"#),
        r#"{"version":4,"unit":"m","op":"read","body":{"shellId":"bad","solid":{}}}"#.to_owned(),
    ];
    for (case, input) in inputs.iter().enumerate() {
        let response: Value = serde_json::from_str(&prism_archive_read(input)).unwrap();
        assert_eq!(response["ok"], false, "archive admitted forbidden case {case}");
        assert!(response.get("body").is_none(), "case {case} leaked a body");
    }
}
