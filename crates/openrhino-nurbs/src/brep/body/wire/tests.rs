use super::*;
use crate::brep::prism_command_json;

fn call(raw: &str) -> Value {
    serde_json::from_str(&body_command_json(raw)).unwrap()
}
fn send(mut op: Value) -> Value {
    op["protocolVersion"] = json!(1);
    op["unit"] = json!("m");
    call(&op.to_string())
}

fn legacy(v: u32) -> Value {
    let mut req = match v {
        1 | 2 => json!({"op":"createBox","dims":[1,2,3]}),
        3 => {
            json!({"op":"createProfile","ring":[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]],"height":0.2})
        }
        _ => {
            json!({"op":"createPiercedProfile","outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]],"height":0.2})
        }
    };
    if v == 2 {
        req["placement"] =
            json!({"origin":[1e8,0,0],"xAxis":[0,1,0],"yAxis":[0,0,1],"zAxis":[1,0,0]});
    }
    req["shellId"] = json!("s");
    req["version"] = json!(v);
    req["unit"] = json!("m");
    let old: Value = serde_json::from_str(&prism_command_json(&req.to_string())).unwrap();
    assert_eq!(old["ok"], true);
    old["body"].clone()
}
fn migrate(v: u32) -> Value {
    send(json!({"op":"migrate","sourceVersion":v,"archive":legacy(v)}))
}
fn reject(v: Value, code: &str) {
    assert_eq!(
        v,
        json!({"protocolVersion":1,"unit":"m","ok":false,"error":code})
    );
}

#[test]
fn one_protocol_after_all_four_legacy_readers() {
    for (v, volume) in [(1, 6.), (2, 6.), (3, 10.), (4, 4.4)] {
        let first = migrate(v);
        assert_eq!(first["ok"], true, "version {v}: {:?}", first["error"]);
        assert_eq!(first["protocolVersion"], 1);
        assert!((first["localTopology"]["volume"].as_f64().unwrap() - volume).abs() < 1e-12);
        let body = &first["body"];
        assert_eq!(body["format"], "tomo.brep/1");
        assert!(body.get("solid").is_none() && body.get("archive").is_none());
        assert_eq!(send(json!({"op":"read","body":body})), first);
        let shifted = send(json!({"op":"translate","body":body,"delta":[0.25,-0.125,1.5]}));
        let mut expected = first.clone();
        let start = if v == 2 { 1e8 } else { 0. };
        expected["body"]["placement"]["origin"] = json!({"x":start+0.25,"y":-0.125,"z":1.5});
        assert_eq!(shifted, expected);
        let face = &shifted["localTopology"]["topFaceId"];
        let lower =
            send(json!({"op":"resizeFace","body":shifted["body"],"faceId":face,"distance":-0.05}));
        assert!(lower["localTopology"]["volume"].as_f64().unwrap() < volume);
        assert_eq!(send(json!({"op":"read","body":lower["body"]})), lower);
    }
}

#[test]
fn topology_uses_graph_handles_and_the_actual_coedge_seam() {
    let mut b = migrate(4)["body"].take();
    let name = "opaque-face-23";
    b["shell"]["topFace"] = json!(name);
    b["shell"]["faces"][0] = json!(name);
    b["faces"][0]["id"] = json!(name);
    b["faces"][0]["loops"][1] = json!("opaque-loop");
    b["loops"][1]["id"] = json!("opaque-loop");
    b["loops"][1]["first"] = b["coedges"][5]["id"].clone();
    let edge = b["coedges"][5]["edge"].clone();
    b["faces"][0]["loops"].as_array_mut().unwrap().reverse();
    for field in ["vertices", "edges", "coedges", "loops", "faces"] {
        b[field].as_array_mut().unwrap().reverse();
    }
    let out = send(json!({"op":"resizeFace","body":b,"faceId":name,"distance":-0.05}));
    let t = &out["localTopology"];
    assert_eq!(t["topFaceId"], name);
    assert!((t["volume"].as_f64().unwrap() - 3.3).abs() < 1e-12);
    let top = &t["faces"][0];
    assert_eq!(top["faceId"], name);
    let inner = &top["loops"][1];
    assert_eq!(inner["inner"], true);
    assert_eq!(inner["loopId"], "opaque-loop");
    assert_eq!(inner["edgeIds"][0], edge);
    assert_eq!(inner["corners"][0], json!([2., 2., 0.2 - 0.05]));
    let ids = out["triangleFaceIds"].as_array().unwrap();
    assert_eq!(ids.len(), 32);
    assert_eq!(ids.iter().filter(|id| **id == name).count(), 8);
    assert_eq!(send(json!({"op":"read","body":out["body"]})), out);
}

#[test]
fn no_implicit_reader_ambiguous_fields_or_unsafe_edits() {
    let b = migrate(4)["body"].take();
    let read = json!({"protocolVersion":1,"unit":"m","op":"read","body":b}).to_string();
    for key in ["op", "protocolVersion", "body", "unit"] {
        let ambiguous = format!("{{\"{key}\":null,{}", &read[1..]);
        reject(call(&ambiguous), "invalidRequest");
    }
    reject(
        call(&read.replacen(r#""id":"#, r#""id":"stale","id":"#, 1)),
        "invalidBody",
    );
    reject(
        call(&read.replacen(r#""origin":{"#, r#""origin":{"foo":1,"#, 1)),
        "invalidBody",
    );
    reject(
        call(&read.replace(r#""protocolVersion":1"#, r#""protocolVersion":2"#)),
        "unsupportedVersion",
    );
    reject(
        call(&read.replace(r#""unit":"m""#, r#""unit":"mm""#)),
        "unsupportedUnit",
    );
    reject(send(json!({"op":"read","body":legacy(4)})), "invalidBody");
    reject(
        send(json!({"op":"read","body":b,"archive":b})),
        "invalidRequest",
    );
    reject(
        send(json!({"op":"migrate","archive":legacy(4),"sourceVersion":3})),
        "invalidBody",
    );
    reject(
        send(json!({"op":"migrate","archive":b,"sourceVersion":5})),
        "unsupportedSource",
    );
    reject(
        send(json!({"op":"createBox","dims":[1,1,1]})),
        "invalidRequest",
    );
    reject(
        send(json!({"op":"translate","delta":[1e18,0,0],"body":b})),
        "precisionLoss",
    );
    reject(
        send(json!({"op":"resizeFace","faceId":"s/face/z+","distance":-0.2,"body":b})),
        "wouldCollapse",
    );
    let mut broken = b.clone();
    broken["coedges"][0]["reversed"] = json!(true);
    reject(
        send(json!({"op":"translate","delta":[1,0,0],"body":broken})),
        "invalidBody",
    );
    assert_eq!(call(&read)["body"], b);
}

#[test]
fn direct_construction_matches_each_migration_without_storing_a_legacy_shape() {
    let plain_box = json!({"op":"createBox","shellId":"s","dims":[1,2,3]});
    let mut placed = plain_box.clone();
    placed["placement"] = json!({"origin":{"x":100000000,"y":0,"z":0},
        "x_axis":{"x":0,"y":1,"z":0},"y_axis":{"x":0,"y":0,"z":1},"normal":{"x":1,"y":0,"z":0}});
    let slab = json!({"op":"createProfile","shellId":"s","outer":[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]],"height":0.2});
    let pierced = json!({"op":"createProfile","shellId":"s","outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]],"height":0.2});
    for (v, req) in [
        (1, plain_box),
        (2, placed.clone()),
        (3, slab),
        (4, pierced.clone()),
    ] {
        let out = send(req);
        assert_eq!(out, migrate(v));
        assert_eq!(send(json!({"op":"read","body":out["body"]})), out);
    }
    let mut wall = pierced;
    wall["placement"] = placed["placement"].clone();
    let first = send(wall);
    let mut expected = migrate(4);
    expected["body"]["placement"] = migrate(2)["body"]["placement"].clone();
    assert_eq!(first, expected);
    let edit =
        send(json!({"op":"resizeFace","body":first["body"],"faceId":"s/face/z+","distance":-0.05}));
    assert!((edit["localTopology"]["volume"].as_f64().unwrap() - 3.3).abs() < 1e-12);
    assert_eq!(edit["body"]["placement"], first["body"]["placement"]);
    assert_eq!(edit["triangleFaceIds"], first["triangleFaceIds"]);
}

#[test]
fn no_implicit_repair_of_explicit_pose_hole_or_invalid_constructor() {
    let rect =
        json!({"op":"createProfile","shellId":"s","outer":[[0,0],[6,0],[6,4],[0,4]],"height":0.2});
    for (key, value, code) in [
        ("inner", json!([]), "invalidProfile"),
        ("inner", json!(null), "invalidRequest"),
        ("inner", json!([[0, 0], [2, 1], [1, 3]]), "invalidProfile"),
        ("outer", json!([]), "invalidProfile"),
        ("height", json!(0), "invalidDimensions"),
        ("height", json!(null), "invalidRequest"),
        ("shellId", json!(""), "invalidShellId"),
        ("body", json!({}), "invalidRequest"),
        ("placement", json!(null), "invalidPlacement"),
        ("placement", json!([]), "invalidPlacement"),
    ] {
        let mut req = rect.clone();
        req[key] = value;
        reject(send(req), code);
    }
    let mut req = json!({"protocolVersion":1,"unit":"m","op":"createBox","shellId":"s","dims":[1,2,3],"placement":Plane::xy()});
    let raw = req.to_string();
    reject(
        call(&raw.replacen(r#""origin":"#, r#""origin":{},"origin":"#, 1)),
        "invalidPlacement",
    );
    reject(
        call(&raw.replace("[1,2,3]", "[1,1e999,3]")),
        "invalidRequest",
    );
    req["placement"]["normal"]["z"] = json!(-1);
    reject(call(&req.to_string()), "invalidPlacement");
    req["placement"] = json!(Plane::xy());
    req["placement"]["origin"]["x"] = json!(1e18);
    reject(call(&req.to_string()), "precisionLoss");
    req["placement"] = json!(Plane::xy());
    req["placement"]["origin"]["hidden"] = json!("extra");
    reject(call(&req.to_string()), "invalidPlacement");
    assert_eq!(
        BrepBody::create_profile(
            "s",
            &[[0., 0.], [1., 0.], [0., 1.]],
            None,
            f64::NAN,
            RigidPlacement::try_from(Plane::xy()).unwrap()
        )
        .unwrap_err(),
        PrismError::InvalidDimensions
    );
}
