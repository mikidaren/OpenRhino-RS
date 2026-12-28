//! The analysis read is posed through the same registry as the native model.
//! Surface curvature is display data, not an edit or a second document.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn request(reg: &mut KernelDocumentRegistryV2, op: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":"native-analysis","op":op});
    q.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let raw = q.to_string();
    let reply = run_session_command_v2(reg, &raw);
    if std::env::var_os("TOMO_CURVATURE_WIRE").is_some() {
        println!("CURVATURE_WIRE {}", json!([raw, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}
fn checked(reg: &mut KernelDocumentRegistryV2, op: &str, fields: Value) -> Value {
    let result = request(reg, op, fields);
    assert_eq!(result["ok"], true, "{result}");
    result
}
fn xyz(x: f64, y: f64, z: f64) -> Value {
    json!({"x":x,"y":y,"z":z})
}
fn chart() -> Value {
    json!({"origin":xyz(0.15_f64,0.23_f64,0.),"x_axis":xyz(1.,0.,0.),
        "y_axis":xyz(0.,1.,0.),"normal":xyz(0.,0.,1.)})
}
fn query(reg: &mut KernelDocumentRegistryV2, revision: u64, ids: Value) -> Value {
    checked(
        reg,
        "query_surface_curvature",
        json!({"expectedRevision":revision,"bodyIds":ids,"chordTolerance":0.001}),
    )
}
#[test]
fn native_surface_curvature_is_vertex_bound_read_only_and_not_a_planar_guess() {
    let mut reg = KernelDocumentRegistryV2::default();
    checked(&mut reg, "open", json!({}));
    checked(
        &mut reg,
        "execute",
        json!({"expectedRevision":0,
        "command":{"type":"box","id":"box","placement":chart(),"width":2.,"depth":3.,"height":4.}}),
    );
    checked(
        &mut reg,
        "execute",
        json!({"expectedRevision":1,
        "command":{"type":"sphere","id":"dome","placement":chart(),"radius":2.}}),
    );
    let mut points = Vec::new();
    for iu in 0..3 {
        for iv in 0..3 {
            points.push(xyz(
                iu as f64,
                iv as f64,
                if iu == 2 && iv == 2 { 4. } else { 0. },
            ));
        }
    }
    checked(
        &mut reg,
        "execute",
        json!({"expectedRevision":2,"command":{
        "type":"extra_surface_op","output_prefix":"freeform","op":{"op":"srf_pt_grid",
        "u_count":3,"v_count":3,"degree_u":2,"degree_v":2,"points":points}}}),
    );
    let before = checked(&mut reg, "checkpoint", json!({"expectedRevision":3}));
    let read = checked(
        &mut reg,
        "read",
        json!({"expectedRevision":3,"chordTolerance":0.001}),
    );
    let reply = query(&mut reg, 3, json!(["box", "dome", "freeform_1"]));
    assert_eq!(reply["revision"], 3);
    let rows = reply["result"]["bodies"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for row in rows {
        let id = &row["bodyId"];
        let display = &read["result"]["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| &v["entityId"] == id)
            .unwrap()["display"];
        assert_eq!(
            row["vertexCount"].as_u64().unwrap() as usize,
            display["positions"].as_array().unwrap().len()
        );
        match id.as_str().unwrap() {
            "box" => assert_eq!(row["principal"], json!([0.0, 0.0])),
            "dome" => assert_eq!(row["principal"], json!([-0.5, -0.5])),
            "freeform_1" => {
                let data = row["principal"].as_array().unwrap();
                assert_eq!(data.len(), row["vertexCount"].as_u64().unwrap() as usize);
                // This actual saddle has K < 0 at regular interior vertices.
                assert!(data
                    .iter()
                    .skip(1)
                    .any(|v| v[0].as_f64().is_some_and(|x| x < -0.05)
                        && v[1].as_f64().is_some_and(|x| x > 0.05)));
            }
            _ => panic!("unexpected body {id}"),
        }
    }
    assert_eq!(
        checked(&mut reg, "checkpoint", json!({"expectedRevision":3})),
        before
    );
    let stale = request(
        &mut reg,
        "query_surface_curvature",
        json!({"expectedRevision":2,"bodyIds":["box"],"chordTolerance":0.001}),
    );
    assert_eq!(stale["error"]["code"], "staleRevision");
}
