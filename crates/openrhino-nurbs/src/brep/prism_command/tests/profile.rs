use super::{call, CREATE};
use openrhino_geom::{TriMesh, Vec3};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const L: &str = r#"{"version":3,"unit":"m","op":"createProfile","shellId":"s","ring":[[0,0],[10,0],[10,3],[4,3],[4,8],[0,8]],"height":0.2}"#;
const TOP: &str = "s/face/z+";

fn read(body: &Value) -> Value {
    call(&json!({"version":3,"unit":"m","op":"read","body":body}).to_string())
}
fn edit(body: &Value, id: &str, d: f64) -> Value {
    call(
        &json!({"version":3,"unit":"m","op":"resizeFace","body":body,"faceId":id,"distance":d})
            .to_string(),
    )
}
fn reject(v: Value, code: &str) {
    assert_eq!(v, json!({"version":3,"unit":"m","ok":false,"error":code}));
}

fn check_l(v: &Value, h: f64) -> BTreeSet<String> {
    assert_eq!(v["ok"], true, "{:?}", v["error"]);
    assert_eq!(
        (v["version"].as_u64(), v["unit"].as_str()),
        (Some(3), Some("m"))
    );
    assert_eq!(v["topology"]["volume"], 50. * h);
    let faces = v["topology"]["faces"].as_array().unwrap();
    let mesh: TriMesh = serde_json::from_value(v["mesh"].clone()).unwrap();
    let owners = v["triangleFaceIds"].as_array().unwrap();
    assert_eq!(faces.len(), 8);
    assert_eq!(mesh.id, "s");
    assert_eq!(owners.len(), 20);
    assert_eq!(mesh.indices.len(), 3 * owners.len());
    assert_eq!(mesh.edges.len(), 36);
    let mut keys = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let mut signed = BTreeMap::new();
    for (id, tri) in owners.iter().zip(mesh.indices.chunks_exact(3)) {
        let face = faces.iter().find(|f| f["faceId"] == *id).unwrap();
        let corners: Vec<[f64; 3]> = serde_json::from_value(face["corners"].clone()).unwrap();
        let edge_ids = face["edgeIds"].as_array().unwrap();
        assert_eq!(edge_ids.len(), corners.len());
        keys.extend(
            edge_ids
                .iter()
                .chain([&face["faceId"], &face["loopId"]])
                .map(|k| k.as_str().unwrap().to_owned()),
        );
        let id = id.as_str().unwrap();
        *counts.entry(id).or_insert(0) += 1;
        let p = |i: usize| {
            let xyz = mesh.positions[tri[i] as usize];
            assert!(corners.iter().any(|a| a.map(|x| x as f32) == xyz));
            Vec3::from_f32(xyz)
        };
        if id == TOP || id == "s/face/z-" {
            let c = (p(0) + p(1) + p(2)) * (1. / 3.);
            assert!(c.x <= 4. || c.y <= 3.);
            let z = (p(1) - p(0)).cross(p(2) - p(0)).z;
            assert_eq!(z > 0., id == TOP);
            *signed.entry(id).or_insert(0.) += z / 2.;
        }
    }
    assert_eq!(signed, BTreeMap::from([(TOP, 50.), ("s/face/z-", -50.)]));
    assert_eq!(counts.len(), 8);
    for (key, n) in counts {
        assert_eq!(n, if key.contains("/wall/") { 2 } else { 4 });
    }
    assert_eq!(keys.len(), 34);
    keys
}

#[test]
fn profile_round_trip_tracks_real_face_owners_after_top_edits() {
    let first = call(L);
    let keys = check_l(&first, 0.2);
    let lower = edit(&first["body"], TOP, -0.05);
    assert_eq!(check_l(&lower, 0.2 - 0.05), keys);
    let saved = read(&lower["body"]);
    assert_eq!(saved, lower);
    assert_eq!(edit(&saved["body"], TOP, 0.05), first);
}

#[test]
fn refuse_collapses_unsupported_faces_and_unrepresentable_meshes() {
    let body = &call(L)["body"];
    for (face, d, error) in [
        (TOP, -0.2, "wouldCollapse"),
        (TOP, -1., "wouldCollapse"),
        (TOP, 0., "invalidDistance"),
        ("s/face/z-", 0.1, "unsupportedGeometry"),
        ("s/face/wall/2", 0.1, "unsupportedGeometry"),
        ("another/face/z+", 0.1, "unknownFace"),
    ] {
        reject(edit(body, face, d), error);
    }
    reject(call(&L.replace("0.2", "0")), "invalidDimensions");
    reject(call(&L.replace("10,0", "10,4")), "invalidProfile");
    let mut req: Value = serde_json::from_str(L).unwrap();
    req["ring"] = json!([
        [100000000, 0],
        [100000001, 0],
        [100000001, 3],
        [100000000, 3]
    ]);
    reject(call(&req.to_string()), "precisionLoss");
    assert_eq!(read(body), call(L));
}

#[test]
fn cannot_supply_a_box_pose_stale_mesh_or_damaged_archive() {
    for prefix in [
        r#""height":1,"#,
        r#""ring":[],"#,
        r#""placement":{},"#,
        r#""mesh":null,"#,
        r#""op":"read","#,
        r#""body":{},"#,
    ] {
        reject(
            call(&L.replacen("{", &format!("{{{prefix}"), 1)),
            "invalidRequest",
        );
    }
    reject(call(&L.replace("\"m\"", "\"mm\"")), "unsupportedUnit");
    let body = &call(L)["body"];
    let mut bad = body.clone();
    bad["solid"]["faces"][2]["loops"][0]["closed"] = json!(false);
    let mut extra = body.clone();
    extra["solid"]["faces"][0]["stale"] = json!(true);
    for input in [&bad, &extra, &call(CREATE)["body"]] {
        reject(read(input), "invalidBody");
        reject(edit(input, TOP, 1.), "invalidBody");
    }
    let dup = json!({"version":3,"unit":"m","op":"read","body":body})
        .to_string()
        .replacen(r#""closed":true"#, r#""closed":true,"closed":true"#, 1);
    reject(call(&dup), "invalidBody");
}

#[test]
fn largest_profile_can_be_loaded_and_edited_without_relaxing_box_limits() {
    let mut req: Value = serde_json::from_str(L).unwrap();
    let ring: Vec<_> = (0..128)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 128.;
            [a.cos(), a.sin()]
        })
        .collect();
    req["ring"] = json!(ring);
    let first = call(&req.to_string());
    assert_eq!(first["ok"], true);
    let saved = &first["body"];
    let bytes = serde_json::to_vec(saved).unwrap().len();
    eprintln!("128-side profile archive: {bytes} bytes");
    assert!(bytes > 128 * 1024);
    assert_eq!(read(saved), first);
    assert_eq!(edit(saved, TOP, 0.1)["ok"], true);
    super::failure(super::read(saved), "invalidRequest");
}

#[test]
fn a_reflex_vertex_on_an_ear_diagonal_is_not_cut_away() {
    let mut req: Value = serde_json::from_str(L).unwrap();
    req["ring"] = json!([[0, 0], [2, 0], [2, 1], [1, 1], [1, 2], [0, 2]]);
    let v = call(&req.to_string());
    assert_eq!(v["triangleFaceIds"].as_array().unwrap().len(), 20);
    assert_eq!(v["topology"]["volume"], 3. * 0.2);
}
