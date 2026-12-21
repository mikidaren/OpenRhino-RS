use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn rpc(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn call(id: u64, args: Value) -> Value {
    rpc(
        id,
        "tools/call",
        json!({"name":"tomo3d_cad_batch","arguments":args}),
    )
}
fn run(calls: Vec<Value>) -> Vec<Value> {
    let mut process = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
        .args(["mcp", "--profile", "exact-cad"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = process.stdin.take().unwrap();
    for j in [rpc(1,"initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"g3","version":"1"}})),json!({"jsonrpc":"2.0","method":"notifications/initialized"})].into_iter().chain(calls){
        writeln!(pipe,"{j}").unwrap();
    }
    drop(pipe);
    let output = process.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}
fn batch(edits: Vec<Value>) -> Value {
    json!({"schema":"tomo.cad-batch/1","edits":edits,"takeoff":"require_complete"})
}
#[test]
fn actual_native_mcp_three_storeys_nine_existing_edits_and_no_budget_bypass() {
    let mut edits = vec![];
    for level in 0..3 {
        let z = 4. * level as f64;
        for (id, size, origin) in [
            ("slab", [8., 6., 0.25], [0., 0., z]),
            ("left", [0.5, 0.5, 3.75], [1., 2., z + 0.25]),
            ("right", [0.5, 0.5, 3.75], [3., 2., z + 0.25]),
        ] {
            edits.push(
                json!({"op":"box","id":format!("{id}_{level}"),"size_m":size,"origin_m":origin}),
            );
        }
    }
    let query = batch(edits);
    let too_many = batch(
        (0..17)
            .map(|i| json!({"op":"box","id":format!("x{i}"),"size_m":[1,1,1],"origin_m":[i,0,0]}))
            .collect(),
    );
    let replies = run(vec![
        call(2, query.clone()),
        call(3, query),
        call(4, too_many),
    ]);
    let result = &replies[1]["result"]["structuredContent"];
    assert_eq!(replies[1]["result"]["isError"], false);
    assert_eq!(
        result,
        replies[2]["result"].get("structuredContent").unwrap()
    );
    assert_eq!(result["revision"], 9);
    assert_eq!(result["edits"].as_array().unwrap().len(), 9);
    let takeoff = &result["takeoff"];
    assert_eq!(takeoff["complete"], true);
    assert_eq!(takeoff["rows"].as_array().unwrap().len(), 9);
    assert_eq!(takeoff["groups"][0]["volume_m3"], 41.625);
    assert_eq!(takeoff["groups"][0]["surface_area_analytic_m2"], 357.);
    for level in 0..3 {
        let left = takeoff["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["entity_id"] == format!("left_{level}"))
            .unwrap();
        assert_eq!(
            left["centroid_m"],
            json!([1.25, 2.25, 2.125 + 4. * level as f64])
        );
    }
    assert_eq!(replies[3]["error"]["code"], -32602);
}
#[test]
fn native_mcp_origin_matches_existing_move_geometry_and_invalid_forms_refuse() {
    let mut direct = batch(vec![
        json!({"op":"cylinder","id":"c","radius_m":2,"height_m":3,"origin_m":[4,5,6]}),
    ]);
    direct["export"] = json!([{"entity":"c","format":"step","ap":"ap242"}]);
    let mut moved = direct.clone();
    moved["edits"] = json!([{"op":"cylinder","id":"c","radius_m":2,"height_m":3},{"op":"move","body":"c","delta_m":[4,5,6]}]);
    let mut calls = vec![call(2, direct.clone()), call(3, moved)];
    for (i, invalid) in [
        json!(null),
        json!([1, 2]),
        json!([1, 2, 3, 4]),
        json!([100001, 0, 0]),
        json!(["1", 2, 3]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut q = direct.clone();
        q["edits"][0]["origin_m"] = invalid;
        calls.push(call(4 + i as u64, q));
    }
    let replies = run(calls);
    let a = &replies[1]["result"]["structuredContent"];
    let b = &replies[2]["result"]["structuredContent"];
    assert_eq!(a["revision"], 1);
    assert_eq!(b["revision"], 2);
    assert_eq!(a["takeoff"], b["takeoff"]);
    assert_eq!(a["exports"], b["exports"]);
    assert!(replies[3..].iter().all(|r| r["error"]["code"] == -32602));
}
