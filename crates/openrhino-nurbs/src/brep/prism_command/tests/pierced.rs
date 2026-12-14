use super::{call, CREATE};
use openrhino_geom::{TriMesh, Vec3};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SLAB: &str = r#"{"version":4,"unit":"m","op":"createPiercedProfile","shellId":"s","outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]],"height":0.2}"#;
const TOP: &str = "s/face/z+";

fn read(v: u32, body: &Value) -> Value {
    call(&json!({"version":v,"unit":"m","op":"read","body":body}).to_string())
}

fn edit(body: &Value, id: &str, d: f64) -> Value {
    call(
        &json!({"version":4,"unit":"m","op":"resizeFace","body":body,"faceId":id,"distance":d})
            .to_string(),
    )
}

fn reject(v: Value, code: &str) {
    assert_eq!(v, json!({"version":4,"unit":"m","ok":false,"error":code}));
}

fn verify(v: &Value, expected: f64) -> BTreeSet<String> {
    assert_eq!(v["ok"], true, "{:?}", v["error"]);
    assert_eq!(v["version"], 4);
    assert_eq!(v["unit"], "m");
    let t = &v["topology"];
    assert!((t["volume"].as_f64().unwrap() - expected).abs() < 1e-12);
    let faces = t["faces"].as_array().unwrap();
    let mesh: TriMesh = serde_json::from_value(v["mesh"].clone()).unwrap();
    let owners = v["triangleFaceIds"].as_array().unwrap();
    assert_eq!(mesh.id, "s");
    assert_eq!(owners.len(), 32);
    assert_eq!(mesh.indices.len(), 3 * owners.len());
    assert_eq!(mesh.edges.len(), 48);
    assert_eq!(faces.len(), 10);
    let mut ids = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let mut areas = BTreeMap::new();
    for (owner, tri) in owners.iter().zip(mesh.indices.chunks_exact(3)) {
        let face = faces.iter().find(|f| f["faceId"] == *owner).unwrap();
        let id = owner.as_str().unwrap();
        *counts.entry(id).or_insert(0) += 1;
        ids.insert(id.to_owned());
        let cap = id == TOP || id == "s/face/z-";
        let loops = face["loops"].as_array().unwrap();
        assert_eq!(loops.len(), if cap { 2 } else { 1 });
        let mut corners = Vec::new();
        for rim in loops {
            let points: Vec<[f64; 3]> = serde_json::from_value(rim["corners"].clone()).unwrap();
            assert_eq!(points.len(), 4);
            assert_eq!(rim["edgeIds"].as_array().unwrap().len(), 4);
            corners.extend(points.iter().map(|p| p.map(|x| x as f32)));
            ids.insert(rim["loopId"].as_str().unwrap().to_owned());
            ids.extend(
                rim["edgeIds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| s.as_str().unwrap().to_owned()),
            );
        }
        let [a, b, c] = std::array::from_fn(|i| {
            let xyz = mesh.positions[tri[i] as usize];
            assert!(corners.contains(&xyz));
            Vec3::from_f32(xyz)
        });
        let normal = (b - a).cross(c - a);
        if cap {
            let p = (a + b + c) * (1. / 3.);
            assert!(p.x <= 2. || p.x >= 4. || p.y <= 1. || p.y >= 2.);
            *areas.entry(id).or_insert(0.) += normal.z / 2.;
        } else if id.contains("/hole/") {
            assert!(normal.dot(Vec3::new(3., 1.5, 0.) - a) > 0.);
        }
    }
    assert_eq!(areas, BTreeMap::from([(TOP, 22.), ("s/face/z-", -22.)]));
    assert_eq!(ids.len(), 46);
    assert_eq!(counts.len(), 10);
    for (id, n) in counts {
        assert_eq!(n, if id.contains("/wall/") { 2 } else { 8 });
    }
    ids
}

#[test]
fn pierced_caps_preserve_each_loop_wall_and_triangle_owner_after_reopen() {
    let first = call(SLAB);
    let ids = verify(&first, 4.4);
    let lower = edit(&first["body"], TOP, -0.05);
    assert_eq!(verify(&lower, 3.3), ids);
    let reopened = read(4, &lower["body"]);
    assert_eq!(reopened, lower);
    assert_eq!(edit(&reopened["body"], TOP, 0.05), first);
}

#[test]
fn reject_wrong_versions_forged_boundaries_and_unsafe_edits() {
    let body = &call(SLAB)["body"];
    for v in 1..=3 {
        assert_eq!(read(v, body)["ok"], false);
    }
    let flat = call(
        r#"{"version":3,"unit":"m","op":"createProfile","shellId":"s","ring":[[0,0],[6,0],[6,4],[0,4]],"height":0.2}"#,
    );
    let mut broken = body.clone();
    broken["solid"]["faces"].as_array_mut().unwrap().pop();
    for bad in [&broken, &flat["body"], &call(CREATE)["body"]] {
        reject(read(4, bad), "invalidBody");
        reject(edit(bad, TOP, 1.), "invalidBody");
    }
    for (id, d, code) in [
        (TOP, -0.2, "wouldCollapse"),
        (TOP, 0., "invalidDistance"),
        ("s/hole/face/wall/0", 1., "unsupportedGeometry"),
        ("s/face/z-", 1., "unsupportedGeometry"),
        ("x/face/z+", 1., "unknownFace"),
    ] {
        reject(edit(body, id, d), code);
    }
    reject(call(&SLAB.replace("[2,1]", "[0,1]")), "invalidProfile");
    reject(call(&SLAB.replace("[2,1]", "[4,3]")), "invalidProfile");
    for prefix in [r#""inner":[],"#, r#""ring":[],"#, r#""placement":{},"#] {
        reject(
            call(&SLAB.replacen("{", &format!("{{{prefix}"), 1)),
            "invalidRequest",
        );
    }
    assert_eq!(read(4, body), call(SLAB));
}

#[test]
fn concave_outer_with_triangular_opening_has_variable_loop_lengths() {
    let mut req: Value = serde_json::from_str(SLAB).unwrap();
    req["outer"] = json!([
        [0, 0],
        [8, 0],
        [8, 6],
        [5, 6],
        [5, 2],
        [3, 2],
        [3, 6],
        [0, 6]
    ]);
    req["inner"] = json!([[1, 1], [2, 1], [1, 3]]);
    req["height"] = json!(1);
    let v = call(&req.to_string());
    assert_eq!(v["topology"]["volume"], 39.);
    let top = &v["topology"]["faces"][0]["loops"];
    assert_eq!(top[0]["corners"].as_array().unwrap().len(), 8);
    assert_eq!(top[1]["corners"].as_array().unwrap().len(), 3);
    assert_eq!(v["triangleFaceIds"].as_array().unwrap().len(), 44);
    assert_eq!(read(4, &v["body"]), v);
}
