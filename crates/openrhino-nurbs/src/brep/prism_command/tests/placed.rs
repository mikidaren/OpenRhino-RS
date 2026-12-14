use super::{call, failure, CREATE};
use serde_json::{json, Value};

// 37 degrees around (1,2,3), stored as basis columns, not Euler angles.
fn create() -> Value {
    json!({"version":2,"unit":"m","op":"createBox","shellId":"site","dims":[0.125,0.125,0.125],
    "placement":{
        "origin":[100000000.125,-40000000.375,1000000.25],
        "xAxis":[0.8130186879010576,0.5112918471750422,-0.2785341274170473],
        "yAxis":[-0.45375913575998295,0.856168221462352,0.24714089761175967],
        "zAxis":[0.36483319453963614,-0.07454276336658207,0.928084110731176]
    }})
}
fn read(body: &Value) -> Value {
    json!({"version":2,"unit":"m","op":"read","body":body})
}
fn resize(body: &Value, face: &str, d: f64) -> Value {
    json!({"version":2,"unit":"m","op":"resizeFace","body":body,"faceId":face,"distance":d})
}
fn send(input: Value) -> Value {
    call(&input.to_string())
}
fn reject(input: Value, code: &str) {
    assert_eq!(
        send(input),
        json!({"version":2,"unit":"m","ok":false,"error":code})
    );
}

#[test]
fn far_oblique_resize_reopen_and_repeat_preserve_local_identity() {
    let seed = send(create());
    let first = send(resize(&seed["body"], "site/face/z+", -0.025));
    let saved = serde_json::to_vec(&first["body"]).unwrap();
    let reopened = send(read(&serde_json::from_slice(&saved).unwrap()));
    assert_eq!(first, reopened);
    let second = send(resize(&reopened["body"], "site/face/x-", 0.125));
    for (out, volume) in [
        (&seed, 0.001953125),
        (&first, 0.0015625),
        (&second, 0.003125),
    ] {
        assert_eq!(out["ok"], true);
        assert_eq!(out["body"]["placement"], create()["placement"]);
        assert!(out.get("mesh").is_none() && out.get("topology").is_none());
        assert_eq!(out["localMesh"]["id"], "site");
        assert_eq!(out["localTopology"]["shellId"], "site");
        assert!((out["localTopology"]["volume"].as_f64().unwrap() - volume).abs() < 1e-15);
        assert_eq!(out["triangleFaceIds"], seed["triangleFaceIds"]);
        assert_eq!(out["triangleFaceIds"].as_array().unwrap().len(), 12);
        for key in ["positions", "edges"] {
            assert!(out["localMesh"][key].as_array().unwrap().iter().all(|p| p
                .as_array()
                .unwrap()
                .iter()
                .all(|v| v.as_f64().unwrap().abs() < 0.2)));
        }
        let local = super::read(&out["body"]["local"]);
        assert_eq!(out["localMesh"], local["mesh"]);
        assert_eq!(out["localTopology"], local["topology"]);
        assert_eq!(out["triangleFaceIds"], local["triangleFaceIds"]);
    }
    reject(
        resize(&second["body"], "site/face/z+", -0.1),
        "wouldCollapse",
    );
    assert_eq!(send(read(&second["body"])), second);
}

#[test]
fn versions_are_explicit_and_no_operation_can_override_a_saved_pose() {
    let v1 = call(CREATE);
    let body = send(create())["body"].take();
    reject(read(&v1["body"]), "invalidBody");
    failure(super::read(&body), "invalidBody");
    let mut wrong = create();
    wrong["version"] = json!(3);
    failure(send(wrong), "unsupportedVersion");
    let mut missing = create();
    missing.as_object_mut().unwrap().remove("placement");
    reject(missing, "invalidRequest");
    for mut req in [read(&body), resize(&body, "site/face/z+", 0.01)] {
        req["placement"] = create()["placement"].clone();
        reject(req, "invalidRequest");
    }
    let mut duplicate = create().to_string();
    duplicate = duplicate.replace("\"origin\":", "\"origin\":[0,0,0],\"origin\":");
    assert_eq!(call(&duplicate)["error"], "invalidPlacement");
    let duplicate = read(&body)
        .to_string()
        .replace("\"origin\":", "\"origin\":[0,0,0],\"origin\":");
    assert_eq!(call(&duplicate)["error"], "invalidBody");
    let mut extra = body.clone();
    extra["local"]["junk"] = json!(1);
    reject(read(&extra), "invalidBody");
}

#[test]
fn invalid_frame_or_out_of_range_world_placement_never_returns_a_candidate() {
    let mut body = send(create())["body"].take();
    for (key, value, code) in [
        (
            "zAxis",
            json!([
                -0.36483319453963614,
                0.07454276336658207,
                -0.928084110731176
            ]),
            "invalidPlacement",
        ),
        ("xAxis", json!([1, 0, 0]), "invalidPlacement"),
        ("yAxis", json!([0, 2, 0]), "invalidPlacement"),
        ("origin", json!([1e18, 0, 0]), "precisionLoss"),
    ] {
        let mut input = create();
        input["placement"][key] = value;
        body["placement"] = input["placement"].clone();
        reject(input, code);
        reject(read(&body), code);
        reject(resize(&body, "site/face/z+", 0.01), code);
    }
    let mut array = create();
    array["placement"] = json!([[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]]);
    reject(array, "invalidPlacement");
    let over = create().to_string().replace("100000000.125", "1e999");
    assert_eq!(call(&over)["ok"], false);
}
