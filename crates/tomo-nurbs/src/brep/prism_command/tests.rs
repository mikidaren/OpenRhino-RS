use super::*;

const CREATE: &str = r#"{"version":1,"unit":"m","op":"createBox","shellId":"a","dims":[10,8,6]}"#;
fn call(input: &str) -> Value {
    serde_json::from_str(&prism_command_json(input)).unwrap()
}
fn read(body: &Value) -> Value {
    call(&json!({"version":1,"unit":"m","op":"read","body":body}).to_string())
}
fn resize(body: &Value, face: &str, d: f64) -> Value {
    call(
        &json!({"version":1,"unit":"m","op":"resizeFace","body":body,"faceId":face,"distance":d})
            .to_string(),
    )
}
fn failure(v: Value, error: &str) {
    assert_eq!(v, json!({"version":1,"unit":"m","ok":false,"error":error}));
}

#[test]
fn subsequent_edits_use_the_saved_shell_not_the_initial_dimensions() {
    let first = call(CREATE);
    assert_eq!(first["topology"]["volume"], 480.);
    let up = resize(&first["body"], "a/face/z+", -2.);
    assert_eq!(up["topology"]["volume"], 320.);
    let after = resize(&up["body"], "a/face/x-", 1.);
    assert_eq!(after["topology"]["volume"], 352.);
    assert_eq!(after["triangleFaceIds"], first["triangleFaceIds"]);
    assert_eq!(read(&after["body"]), after);
    assert_eq!(read(&first["body"]), first);
    failure(resize(&up["body"], "a/face/z+", -4.), "wouldCollapse");
    failure(resize(&up["body"], "b/face/z+", 1.), "unknownFace");
}

#[test]
fn triangle_ownership_is_derived_from_each_current_face_after_reordering() {
    let mut body = call(CREATE)["body"].take();
    body["solid"]["faces"].as_array_mut().unwrap().reverse();
    let next = resize(&body, "a/face/z+", -1.);
    let ids = next["triangleFaceIds"].as_array().unwrap();
    let triangles = next["mesh"]["indices"].as_array().unwrap();
    assert_eq!(ids.len(), 12);
    assert_eq!(triangles.len(), 3 * ids.len());
    for (id, tri) in ids.iter().zip(triangles.chunks_exact(3)) {
        let face = next["topology"]["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["faceId"] == *id)
            .unwrap();
        for i in tri {
            let point = &next["mesh"]["positions"][i.as_u64().unwrap() as usize];
            assert!(face["corners"].as_array().unwrap().contains(point));
        }
    }
}

#[test]
fn wire_rejects_duplicate_unknown_and_positional_inputs() {
    for input in [
        r#"[1,"m","createBox","a",[10,8,6]]"#.to_owned(),
        CREATE.replace("10,8,6", "10,8,6,9"),
        CREATE.replace("{", r#"{"version":1,"#),
        CREATE.replace("{", r#"{"unit":"m","#),
        CREATE.replace("{", r#"{"op":"createBox","#),
        CREATE.replace("{", r#"{"shellId":"a","#),
        CREATE.replace("{", r#"{"dims":[1,2,3],"#),
        CREATE.replace("{", r#"{"mesh":null,"#),
        CREATE.replace("{", r#"{"body":null,"#),
        CREATE.replace("createBox", "resizeFace"),
    ] {
        failure(call(&input), "invalidRequest")
    }
    failure(
        call(&CREATE.replace("version\":1", "version\":5")),
        "unsupportedVersion",
    );
    failure(call(&CREATE.replace("\"m\"", "\"mm\"")), "unsupportedUnit");
}

#[test]
fn read_and_edit_fail_closed_for_unknown_or_damaged_bodies() {
    let saved = call(CREATE)["body"].take();
    let mut nested = saved.clone();
    nested["solid"]["faces"][0]["stale"] = json!(true);
    let mut open = saved.clone();
    open["solid"]["faces"][0]["loops"][0]["closed"] = json!(false);
    for (value, code) in [
        (json!(null), "invalidBody"),
        (json!(["a", saved["solid"]]), "invalidBody"),
        (nested, "invalidBody"),
        (open, "invalidShell"),
    ] {
        failure(read(&value), code);
        failure(resize(&value, "a/face/x+", 1.), code);
    }
    let duplicate = json!({"version":1,"unit":"m","op":"read","body":saved})
        .to_string()
        .replacen("\"shellId\":", "\"shellId\":\"b\",\"shellId\":", 1);
    failure(call(&duplicate), "invalidBody");
}

#[test]
fn decimal_roundtrip_is_exact_and_whole_numbers_can_cross_javascript() {
    let result = call(&CREATE.replace("10,8,6", "0.12345678912345678,8,6"));
    assert_eq!(result["ok"], true);
    let payload = json!({"version":1,"unit":"m","op":"read","body":result["body"]}).to_string();
    assert_eq!(call(&payload.replace("1.0,", "1,")), result);
}

mod placed;
mod profile;

mod pierced;
