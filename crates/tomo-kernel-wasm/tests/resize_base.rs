#![cfg(feature = "handles")]

use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::{body_command, session::KernelSession};
use tomo_nurbs::brep::body::BrepBody;

fn call(mut req: Value) -> Value {
    req["protocolVersion"] = json!(1);
    req["unit"] = json!("m");
    serde_json::from_str(&body_command(&req.to_string())).unwrap()
}

fn rename(data: &mut Value, before: &str, after: &str) {
    match data {
        Value::String(id) if id == before => *id = after.to_owned(),
        Value::Array(rows) => rows.iter_mut().for_each(|v| rename(v, before, after)),
        Value::Object(rows) => rows.values_mut().for_each(|v| rename(v, before, after)),
        _ => (),
    }
}

fn wall() -> Value {
    wall_profile(None)
}

fn wall_profile(inner: Option<Value>) -> Value {
    let mut profile = json!({
        "op":"createProfile", "shellId":"wall", "height":0.2,
        "outer":[[0,0],[2,0],[2,3],[0,3]],
        "placement":{"origin":{"x":10,"y":20,"z":0},
            "x_axis":{"x":0.6,"y":0.8,"z":0},
            "y_axis":{"x":0,"y":0,"z":1},
            "normal":{"x":0.8,"y":-0.6,"z":0}}
    });
    if let Some(inner) = inner {
        profile["inner"] = inner;
    }
    let seed = call(profile);
    assert_eq!(seed["ok"], true);
    assert!(seed["triangleFaceIds"].as_array().unwrap().contains(&json!("wall/face/z-")));
    let mut body = seed["body"].clone();
    rename(&mut body, "wall/face/z-", "back-panel:11");
    body["faces"].as_array_mut().unwrap().reverse();
    body["vertices"].as_array_mut().unwrap().reverse();
    body
}

fn read(body: &Value) -> BrepBody {
    BrepBody::from_archive_json(&body.to_string()).unwrap()
}

fn near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 1e-12, "{a:?} should equal {b:?}");
}

fn pos(v: &Value) -> Vec3 {
    Vec3::new(v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap())
}

#[test]
fn resize_the_base_keeps_the_far_cap_in_world_space_and_the_same_graph() {
    let body = wall();
    let original = read(&body);
    let result = call(json!({"op":"resizeFace","body":body,"faceId":"back-panel:11","distance":0.05}));
    assert_eq!(result["ok"], true, "{:?}", result["error"]);
    let changed = &result["body"];
    let edited = read(changed);
    let before = original.placement();
    let after = edited.placement();
    let delta = before.frame().normal * -0.05;
    near(after.frame().origin, before.frame().origin + delta);
    assert_eq!(after.frame().normal, before.frame().normal);
    assert_eq!(after.frame().x_axis, before.frame().x_axis);
    assert_eq!(after.frame().y_axis, before.frame().y_axis);
    for key in ["shell", "faces", "loops", "edges", "coedges"] {
        assert_eq!(changed[key], body[key], "{key} changed");
    }
    let old_rows = body["vertices"].as_array().unwrap();
    let edited_rows = changed["vertices"].as_array().unwrap();
    assert_eq!(old_rows.len(), edited_rows.len());
    for (a, b) in old_rows.iter().zip(edited_rows) {
        assert_eq!(a["id"], b["id"]);
        let local = pos(&a["point"]);
        let next = pos(&b["point"]);
        assert_eq!((local.x, local.y), (next.x, next.y));
        let back = local.z == 0.;
        assert_eq!(next.z, if back { 0. } else { 0.25 });
        let original_point = before.world_point(local).unwrap();
        near(
            after.world_point(next).unwrap(),
            if back { original_point + delta } else { original_point },
        );
    }
    assert_eq!(result["localTopology"]["volume"], 1.5);
    assert_eq!(call(json!({"op":"read","body":changed})), result);
    for (face, distance, code) in [
        ("absent", 0.05, "unknownFace"),
        ("back-panel:11", -0.2, "wouldCollapse"),
    ] {
        let refusal = call(json!({"op":"resizeFace","body":body,"faceId":face,"distance":distance}));
        assert_eq!(refusal, json!({"protocolVersion":1,"unit":"m","ok":false,"error":code}));
    }
    assert_eq!(call(json!({"op":"read","body":body}))["body"], body);

    // A rectangular unpierced profile is a Box regardless of how it was created.
    // The existing unsupported-side guard now uses an otherwise identical pierced wall.
    let pierced = wall_profile(Some(json!([[0.5,0.5],[1.5,0.5],[1.5,2.5],[0.5,2.5]])));
    let side = pierced["faces"].as_array().unwrap().iter()
        .map(|f| f["id"].as_str().unwrap())
        .find(|&id| id != "back-panel:11" && pierced["shell"]["topFace"] != id)
        .unwrap();
    assert_eq!(call(json!({"op":"resizeFace","body":pierced,"faceId":side,"distance":0.05})),
        json!({"protocolVersion":1,"unit":"m","ok":false,"error":"unsupportedGeometry"}));
    assert_eq!(call(json!({"op":"read","body":pierced}))["body"], pierced);
}

#[test]
fn base_preview_does_not_write_and_confirm_matches_the_json_command() {
    let body = wall();
    let neighbor = call(json!({"op":"createBox","shellId":"neighbor","dims":[1,1,1]}))["body"].clone();
    let seed = json!([body, neighbor]);
    let mut session = KernelSession::open(&seed.to_string()).unwrap();
    let handles: Value = serde_json::from_str(&session.handles()).unwrap();
    let first = handles[0]["handle"].as_str().unwrap();
    let preview = match session.preview(first, "back-panel:11", -0.05) {
        Ok(preview) => preview,
        Err(reason) => panic!("a valid base preview was refused: {reason}"),
    };
    let meta: Value = serde_json::from_str(&preview.metadata()).unwrap();
    let snapshot: Value = serde_json::from_str(&session.snapshot().unwrap()).unwrap();
    assert_eq!(snapshot, seed);
    let current = call(json!({"op":"resizeFace","body":body,"faceId":"back-panel:11","distance":-0.05}));
    assert_eq!(current["ok"], true);
    assert_eq!(meta["placement"], current["body"]["placement"]);
    assert!((meta["volume"].as_f64().unwrap() - 0.9).abs() < 1e-12);
    let receipt: Value = serde_json::from_str(&session.commit(meta["lease"].as_str().unwrap()).unwrap()).unwrap();
    assert_ne!(receipt[0], first);
    assert_eq!(receipt[1], current["body"]);
    let reopened = KernelSession::open(&session.snapshot().unwrap()).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&reopened.snapshot().unwrap()).unwrap(),
        json!([current["body"], neighbor]));
    assert_eq!(serde_json::from_str::<Value>(&session.handles()).unwrap()[1], handles[1]);
}
