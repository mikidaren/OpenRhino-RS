use super::*;
use std::io::{BufReader, Cursor};
use tomo_nurbs::brep::v2::{measure, step_io};

fn init() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":PROTOCOL,"capabilities":{},"clientInfo":{"name":"bench-test","version":"1"}
    }})
}

fn initialized() -> Value {
    json!({"jsonrpc":"2.0","method":"notifications/initialized"})
}

fn request(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}

fn batch(stock: &str) -> Value {
    json!({
        "schema": SCHEMA,
        "edits": [
            {"op":"box","id":stock,"size_m":[4.,3.,2.]},
            {"op":"move","body":stock,"delta_m":[2.,0.,0.]}
        ],
        "inspect":[{"entity":stock,"mass_properties":true}],
        "export":[
            {"entity":stock,"format":"step","ap":"ap214"},
            {"entity":stock,"format":"step","ap":"ap242"}
        ]
    })
}

fn tool_call(id: i64, args: Value) -> Value {
    request(id, "tools/call", json!({"name":TOOL,"arguments":args}))
}

fn run(inputs: &[Value], limits: Limits) -> Vec<Value> {
    let wire = inputs
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    run_raw(wire.as_bytes(), limits)
}

fn run_raw(wire: &[u8], limits: Limits) -> Vec<Value> {
    let mut out = Vec::new();
    serve_with_limits(
        BufReader::with_capacity(23, Cursor::new(wire)),
        &mut out,
        limits,
    )
    .unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn structured(response: &Value) -> &Value {
    &response["result"]["structuredContent"]
}

#[test]
fn cad_batch_exact_mcp_transacts_both_real_step_schemas_with_metric_inspection() {
    let q = batch("stock");
    let answers = run(
        &[
            init(),
            initialized(),
            tool_call(2, q.clone()),
            tool_call(3, q),
        ],
        LIMITS,
    );
    assert_eq!(answers.len(), 3);
    assert_eq!(
        answers[0]["result"]["serverInfo"]["name"],
        "tomo3d-exact-cad"
    );
    let output = structured(&answers[1]);
    assert_eq!(
        output,
        structured(&answers[2]),
        "the first call cannot retain IDs or edit state"
    );
    assert_eq!(answers[1]["result"]["isError"], false);
    assert_eq!(output["status"], "ok");
    assert_eq!(output["revision"], 2);
    assert_eq!(output["edits"][0]["upserted"], json!(["stock"]));
    assert_eq!(output["inspections"][0]["topology"]["faces"], 6);
    let m = &output["inspections"][0]["mass_properties"];
    assert_eq!(m["volume_m3"], 24.);
    assert_eq!(m["bounds_min_m"]["x"], 2.);
    assert_eq!(m["bounds_max_m"]["x"], 6.);
    for (i, schema) in [
        "AUTOMOTIVE_DESIGN",
        "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
    ]
    .iter()
    .enumerate()
    {
        let asset = &output["exports"][i];
        let text = asset["text"].as_str().unwrap();
        assert!(text.starts_with("ISO-10303-21;") && text.contains(schema));
        assert_eq!(asset["byte_count"].as_u64().unwrap(), text.len() as u64);
        let body = step_io::read_step(text).unwrap();
        assert_eq!(measure::measure(&body).unwrap().volume, 24.);
    }
    let fallback: Value =
        serde_json::from_str(answers[1]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(&fallback, output);
}

#[test]
fn cad_batch_exact_mcp_discusses_only_one_tool_and_no_notifications_run() {
    let mut notification = tool_call(99, batch("not_executed"));
    notification.as_object_mut().unwrap().remove("id");
    let ready = request(2, "tools/list", json!({}));
    let foreign = request(
        3,
        "tools/call",
        json!({"name":"tomo3d_convert","arguments":{}}),
    );
    let answers = run(
        &[
            ready.clone(),
            init(),
            initialized(),
            notification,
            ready,
            foreign,
        ],
        LIMITS,
    );
    assert_eq!(answers.len(), 4);
    assert_eq!(answers[0]["error"]["code"], -32002);
    assert_eq!(answers[2]["result"]["tools"].as_array().unwrap().len(), 1);
    let tool = &answers[2]["result"]["tools"][0];
    assert_eq!(tool["name"], TOOL);
    assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    assert_eq!(
        tool["inputSchema"]["properties"]["edits"]["items"]["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(answers[3]["error"]["code"], -32602);
}

#[test]
fn cad_batch_exact_mcp_refuses_unknown_and_positional_records() {
    let mut with_path = batch("stock");
    with_path["out_path"] = json!("unused");
    let mut with_script = batch("stock");
    with_script["edits"][0]["script"] = json!("unused");
    let mut positional = batch("stock");
    positional["inspect"] = json!([["stock", false]]);
    let mut unsupported = batch("stock");
    unsupported["edits"][0] = json!({"op":"import_step","text":"unused"});
    let mut unsupported_export = batch("stock");
    unsupported_export["export"][0]["format"] = json!("obj");
    let answers = run(
        &[
            init(),
            initialized(),
            tool_call(2, with_path),
            tool_call(3, with_script),
            tool_call(4, positional),
            tool_call(5, unsupported),
            tool_call(6, unsupported_export),
        ],
        LIMITS,
    );
    assert_eq!(answers.len(), 6);
    assert!(answers[1..].iter().all(|r| r["error"]["code"] == -32602));
}

#[test]
fn cad_batch_exact_mcp_refuses_duplicates_in_raw_nested_wire() {
    let raw = tool_call(5, batch("stock"))
        .to_string()
        .replace("\"id\":\"stock\"", "\"id\":\"stock\",\"id\":\"stock\"");
    let setup = format!("{}\n{}\n{raw}\n", init(), initialized());
    let answers = run_raw(setup.as_bytes(), LIMITS);
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[1]["error"]["code"], -32600);
    assert!(answers[1]["id"].is_null() && answers[1].get("result").is_none());
}

#[test]
fn cad_batch_exact_mcp_late_failure_returns_only_error_and_can_retry() {
    let good = batch("stock");
    let mut bad = good.clone();
    bad["export"][1]["entity"] = json!("missing");
    let answers = run(
        &[init(), initialized(), tool_call(2, bad), tool_call(3, good)],
        LIMITS,
    );
    let failed = structured(&answers[1]);
    assert_eq!(answers[1]["result"]["isError"], true);
    assert_eq!(
        failed,
        &json!({"schema":SCHEMA,"status":"error","error":{
            "stage":"export","index":1,"code":"missing_entity"
        }})
    );
    assert_eq!(structured(&answers[2])["status"], "ok");
    assert_eq!(structured(&answers[2])["revision"], 2);
}

#[test]
fn cad_batch_exact_mcp_caps_asset_and_final_reply_before_publication() {
    let good = batch("stock");
    let messages = [init(), initialized(), tool_call(2, good.clone())];
    let reference = run(&messages, LIMITS);
    let one_len = structured(&reference[1])["exports"][0]["byte_count"]
        .as_u64()
        .unwrap() as usize;
    let answers = run(
        &messages,
        Limits {
            asset_bytes: one_len,
            ..LIMITS
        },
    );
    assert_eq!(
        structured(&answers[1])["error"],
        json!({
            "stage":"export","index":1,"code":"asset_budget"
        })
    );
    let answers = run(
        &messages,
        Limits {
            reply_bytes: 1024,
            ..LIMITS
        },
    );
    assert_eq!(
        structured(&answers[1])["error"],
        json!({
            "stage":"reply","index":null,"code":"response_budget"
        })
    );
    assert!(answers[1].to_string().len() < 1024);
    assert!(structured(&answers[1]).get("exports").is_none());
}

#[test]
fn cad_batch_exact_mcp_stops_large_frame_before_next_rpc() {
    let mut wire = vec![b' '; FRAME_BYTES + 1];
    wire.push(b'\n');
    wire.extend_from_slice(init().to_string().as_bytes());
    let answers = run_raw(&wire, LIMITS);
    assert_eq!(answers.len(), 1);
    assert_eq!(
        answers[0]["error"]["message"],
        "request frame exceeds budget"
    );
}

#[test]
fn e3_cad_mcp_takeoff_exact_box_is_read_only_and_opt_in() {
    let base = json!({"schema": SCHEMA,"edits":[
        {"op":"box","id":"North","size_m":[4.,2.,3.]},
        {"op":"move","body":"North","delta_m":[100.,1.,4.]}
    ],"inspect":[{"entity":"North","mass_properties":true}]});
    let mut query = base.clone();
    query["takeoff"] = json!("require_complete");
    let answers = run(
        &[
            init(),
            initialized(),
            tool_call(2, base),
            tool_call(3, query.clone()),
            tool_call(4, query),
        ],
        LIMITS,
    );
    assert!(structured(&answers[1]).get("takeoff").is_none());
    let result = structured(&answers[2]);
    assert_eq!(result, structured(&answers[3]));
    assert_eq!(result["revision"], 2);
    let report = &result["takeoff"];
    assert_eq!(report["schema"], "tomo.takeoff/1");
    assert_eq!(report["complete"], true);
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!(r["entity_id"], "North");
    assert_eq!(r["volume_m3"], 24.);
    assert_eq!(r["surface_area_m2"]["value"], 52.);
    assert_eq!(r["centroid_m"], json!([102., 2., 5.5]));
    assert_eq!(
        r["volume_m3"],
        result["inspections"][0]["mass_properties"]["volume_m3"]
    );
    let mut without = result.clone();
    without.as_object_mut().unwrap().remove("takeoff");
    assert_eq!(
        &without,
        structured(&answers[1]),
        "adding takeoff does not change edits, revision or ordinary outputs"
    );
}

#[test]
fn e3_cad_mcp_takeoff_rejects_invalid_modes_and_unbound_curtain_ids_atomically() {
    let schema = &tool_descriptor()["inputSchema"];
    assert_eq!(
        schema["dependentRequired"]["takeoff_format"],
        json!(["takeoff"])
    );
    assert_eq!(schema["dependentRequired"]["curtain"], json!(["takeoff"]));
    assert_eq!(schema["properties"]["curtain"]["maxItems"], MAX_INSPECT);
    let mut q = batch("roof");
    for invalid in [
        Value::Null,
        json!(true),
        json!({"path":"roof.tomo"}),
        json!("estimate"),
    ] {
        q["takeoff"] = invalid;
        assert!(Batch::parse(q.clone()).is_err());
    }
    q["takeoff"] = json!("report");
    for invalid in [Value::Null, json!({"csv": null}), json!("svg")] {
        q["takeoff_format"] = invalid;
        assert!(Batch::parse(q.clone()).is_err());
    }
    q.as_object_mut().unwrap().remove("takeoff_format");
    for invalid in [
        json!(["roof", "roof"]),
        json!(["../roof"]),
        json!([3]),
        json!(null),
        json!(vec!["roof"; MAX_INSPECT + 1]),
    ] {
        q["curtain"] = invalid;
        assert!(Batch::parse(q.clone()).is_err());
    }
    q["curtain"] = json!(["missing"]);
    let failed = run(&[init(), initialized(), tool_call(2, q.clone())], LIMITS);
    assert_eq!(failed[1]["result"]["isError"], true);
    assert_eq!(
        structured(&failed[1]),
        &json!({"schema":SCHEMA,"status":"error","error":{
            "stage":"takeoff","index": null,"code":"missing_entity"
        }})
    );
    q.as_object_mut().unwrap().remove("takeoff");
    assert!(Batch::parse(q).is_err());
}

#[test]
fn e3_cad_mcp_takeoff_does_not_count_an_entire_solid_as_curtain() {
    let mut ordinary = batch("building");
    ordinary["curtain"] = json!(["building"]);
    ordinary["takeoff"] = json!("report");
    let mut strict = ordinary.clone();
    strict["takeoff"] = json!("require_complete");
    let answers = run(
        &[
            init(),
            initialized(),
            tool_call(2, ordinary),
            tool_call(3, strict),
        ],
        LIMITS,
    );
    let measured = &structured(&answers[1])["takeoff"];
    assert_eq!(measured["complete"], false);
    let row = &measured["rows"][0];
    assert_eq!(row["volume_m3"], 24.);
    assert_eq!(row["surface_area_m2"]["value"], 52.);
    assert!(row["curtain_area_m2"]["value"].is_null());
    assert!(row["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["code"] == "curtain_area_unavailable"));
    assert_eq!(answers[2]["result"]["isError"], true);
    assert_eq!(
        structured(&answers[2]),
        &json!({"schema":SCHEMA,"status":"error","error":{
            "stage":"takeoff","index":null,"code":"incomplete_quantities"
        }})
    );
}

#[test]
fn e3_cad_mcp_takeoff_inline_csv_shares_asset_budget_with_step() {
    let mut q = batch("beam");
    q["takeoff"] = json!("report");
    q["takeoff_format"] = json!("csv");
    let messages = [init(), initialized(), tool_call(2, q)];
    let responses = run(&messages, LIMITS);
    let output = structured(&responses[1]);
    assert_eq!(output["status"], "ok");
    let asset = &output["takeoff"];
    assert_eq!(asset["media_type"], "text/csv");
    assert_eq!(asset["complete"], true);
    let csv = asset["text"].as_str().unwrap();
    assert!(csv.starts_with("record_kind,entity_id,") && csv.contains("\r\nentity,beam,"));
    assert_eq!(asset["byte_count"].as_u64(), Some(csv.len() as u64));
    let used = output["exports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["byte_count"].as_u64().unwrap() as usize)
        .sum::<usize>();
    let denied = run(
        &messages,
        Limits {
            asset_bytes: used + csv.len() - 1,
            ..LIMITS
        },
    );
    assert_eq!(
        structured(&denied[1]),
        &json!({"schema":SCHEMA,"status":"error","error":{
            "stage":"takeoff","index":null,"code":"asset_budget"
        }})
    );
}
