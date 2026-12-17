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

fn double_slab() -> Value {
    json!({"op":"createProfile","shellId":"school","outer":[[0,0],[8,0],[8,6],[5,6],[5,2],[3,2],[3,6],[0,6]],
        "innerRings":[[[1,1],[2,1],[2,3],[1,3]],[[6,2],[7,2],[7,5],[6,5]]],"height":0.2})
}

// Independent separating-axis check. Shared boundary points are allowed;
// a triangle overlapping either open rectangle or the notch is not.
fn outside(tri: [[f32; 3]; 3], [x0, y0, x1, y1]: [f32; 4]) -> bool {
    let rect = [[x0, y0, 0.], [x0, y1, 0.], [x1, y1, 0.], [x1, y0, 0.]];
    let axes = (0..3).map(|i| {
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        [b[1] - a[1], a[0] - b[0]]
    });
    axes.chain([[1., 0.], [0., 1.]]).any(|[x, y]| {
        let project = |p: &[[f32; 3]]| {
            p.iter()
                .map(|[a, b, _]| a * x + b * y)
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                })
        };
        let (a, b) = project(&tri);
        let (c, d) = project(&rect);
        b <= c || d <= a
    })
}

fn verify_double(out: &Value, volume: f64) {
    assert_eq!(out["ok"], true, "{:?}", out["error"]);
    let body = &out["body"];
    for (key, n) in [
        ("vertices", 32),
        ("edges", 48),
        ("coedges", 96),
        ("loops", 22),
        ("faces", 18),
    ] {
        assert_eq!(body[key].as_array().unwrap().len(), n);
    }
    let topo = &out["localTopology"];
    assert!((topo["volume"].as_f64().unwrap() - volume).abs() < 1e-12);
    let mesh: TriMesh = serde_json::from_value(out["localMesh"].clone()).unwrap();
    assert_eq!(mesh.indices.len(), 68 * 3);
    assert_eq!(mesh.edges.len(), 48 * 2);
    let owners = out["triangleFaceIds"].as_array().unwrap();
    assert_eq!(owners.len(), 68);
    for face in topo["faces"].as_array().unwrap() {
        let id = &face["faceId"];
        let loops = face["loops"].as_array().unwrap();
        let cap = loops.len() == 3;
        let mut area = 0.;
        let mut count = 0;
        for (owner, t) in owners.iter().zip(mesh.indices.chunks_exact(3)) {
            if owner != id {
                continue;
            }
            count += 1;
            if cap {
                let tri = std::array::from_fn(|i| mesh.positions[t[i] as usize]);
                for rect in [[1., 1., 2., 3.], [6., 2., 7., 5.], [3., 2., 5., 6.]] {
                    assert!(outside(tri, rect));
                }
                let [a, b, c] = tri.map(Vec3::from_f32);
                area += (b - a).cross(c - a).z / 2.;
            }
        }
        if cap {
            assert_eq!(count, 18);
            assert_eq!(area, if id == &topo["topFaceId"] { 35. } else { -35. });
            assert_eq!(loops.iter().filter(|r| r["inner"] == true).count(), 2);
        } else {
            assert_eq!(count, 2);
            assert_eq!(loops.len(), 1);
        }
    }
}

#[test]
fn two_disjoint_openings_survive_independent_cap_permutations_and_reopen() {
    let mut req = double_slab();
    let first = send(req.clone());
    verify_double(&first, 7.);
    req["innerRings"].as_array_mut().unwrap().reverse();
    req["innerRings"][0].as_array_mut().unwrap().reverse();
    assert_eq!(send(req), first);
    let mut b = first["body"].clone();
    b["faces"][0]["loops"].as_array_mut().unwrap().reverse();
    b["faces"][1]["loops"]
        .as_array_mut()
        .unwrap()
        .rotate_left(1);
    for field in ["faces", "coedges", "loops", "edges", "vertices"] {
        b[field].as_array_mut().unwrap().reverse();
    }
    let edited =
        send(json!({"op":"resizeFace","body":b,"faceId":"school/face/z+","distance":-0.05}));
    verify_double(&edited, 5.25);
    assert_eq!(send(json!({"op":"read","body":edited["body"]})), edited);
    for field in ["faces", "coedges", "loops", "edges", "shell"] {
        assert_eq!(edited["body"][field], b[field]);
    }
    assert_eq!(edited["triangleFaceIds"], first["triangleFaceIds"]);
    let restore = send(
        json!({"op":"resizeFace","body":edited["body"],"faceId":"school/face/z+","distance":0.05}),
    );
    assert_eq!(restore["body"], b);
}

#[test]
fn hole_list_is_explicit_and_strict() {
    let mut req = double_slab();
    let first = req["innerRings"][0].clone();
    req["inner"] = first.clone();
    reject(send(req.clone()), "invalidRequest");
    req.as_object_mut().unwrap().remove("innerRings");
    let legacy = send(req.clone());
    req.as_object_mut().unwrap().remove("inner");
    let plain = send(req.clone());
    req["innerRings"] = json!([]);
    assert_eq!(send(req.clone()), plain);
    req["innerRings"] = json!([first]);
    assert_eq!(send(req.clone()), legacy);
    req["innerRings"] = Value::Null;
    reject(send(req), "invalidRequest");
    for bad in [
        json!([[0, 1], [0.5, 1], [0.5, 2], [0, 2]]),
        json!([[2, 1], [2.5, 1], [2.5, 2], [2, 2]]),
        json!([[1.5, 1], [2.5, 1], [2.5, 2], [1.5, 2]]),
        json!([[1.2, 1.5], [1.7, 1.5], [1.7, 2], [1.2, 2]]),
        json!([[0.5, 0.5], [2.5, 0.5], [2.5, 3.5], [0.5, 3.5]]),
        json!([[6, 2], [7, 4], [6, 4], [7, 2]]),
        json!([[2.5, 3], [6, 3], [4, 1]]),
    ] {
        let mut req = double_slab();
        req["innerRings"][1] = bad;
        reject(send(req), "invalidProfile");
    }
    let mut req = double_slab();
    req["innerRings"][1] = json!([[5.999999995, 3], [6, 2], [6.000000005, 3], [6, 4]]);
    reject(send(req), "precisionLoss");
    let mut req = double_slab();
    req["innerRings"]
        .as_array_mut()
        .unwrap()
        .push(json!([[3, 0.5], [4, 0.5], [3, 1]]));
    reject(send(req), "invalidProfile");
}

fn split_request(body: &Value, z: f64) -> Value {
    json!({"op":"splitThickness","body":body,"z":z,"lowerShellId":"lo","upperShellId":"hi"})
}

#[test]
fn one_split_reply_reopens_both_parts_and_covers_all_identity_relations() {
    let first = send(double_slab());
    let wall = first["localTopology"]["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["loops"].as_array().unwrap().len() == 1)
        .unwrap();
    let raw = first["body"]
        .to_string()
        .replace(&wall["faceId"].to_string(), r#""__proto__""#)
        .replace(
            &first["localTopology"]["topFaceId"].to_string(),
            r#""opaque top""#,
        );
    let mut body: Value = serde_json::from_str(&raw).unwrap();
    let out = send(split_request(&body, 0.08));
    assert_eq!(out["ok"], true);
    assert_eq!(out["protocolVersion"], 1);
    assert_eq!(out["unit"], "m");
    assert!(out.get("body").is_none());
    for field in ["vertices", "edges", "coedges", "loops", "faces"] {
        body[field].as_array_mut().unwrap().reverse();
    }
    body["shell"]["faces"].as_array_mut().unwrap().reverse();
    assert_eq!(
        send(split_request(&body, 0.08))["identity"],
        out["identity"]
    );

    for (side, shell, volume) in [("lower", "lo", 2.8), ("upper", "hi", 4.2)] {
        let part = &out[side];
        verify_double(part, volume);
        assert_eq!(part["body"]["shell"]["id"], shell);
        assert_eq!(send(json!({"op":"read","body":part["body"]})), *part);
        assert!(!part["triangleFaceIds"]
            .as_array()
            .unwrap()
            .contains(&json!("__proto__")));
    }
    assert_eq!(out["upper"]["localTopology"]["topFaceId"], "opaque top");
    let h = &out["identity"];
    let rows = |key: &str| h[key].as_array().unwrap();
    assert_eq!(
        (
            rows("preserved").len(),
            rows("split").len(),
            rows("created").len()
        ),
        (136, 81, 136)
    );
    assert!(rows("preserved").contains(&json!({"id":"opaque top","kind":"face","half":"upper"})));
    assert!(rows("split")
        .contains(&json!({"kind":"shell","source":"school","lower":"lo","upper":"hi"})));
    assert!(rows("split")
        .iter()
        .any(|r| r["source"] == "__proto__" && r["kind"] == "face"));
    let mut walls = 0;
    for r in rows("split").iter().filter(|r| r["kind"] == "face") {
        walls += 1;
        assert_ne!(r["lower"], r["upper"]);
        for side in ["lower", "upper"] {
            let owners = out[side]["triangleFaceIds"].as_array().unwrap();
            assert!(!owners.contains(&r["source"]));
            assert_eq!(owners.iter().filter(|id| **id == r[side]).count(), 2);
        }
    }
    assert_eq!(walls, 16);
    for side in ["lower", "upper"] {
        let cuts: Vec<_> = rows("created")
            .iter()
            .filter(|r| r["kind"] == "face" && r["half"] == side)
            .collect();
        assert_eq!(cuts.len(), 1);
        let owners = out[side]["triangleFaceIds"].as_array().unwrap();
        assert_eq!(owners.iter().filter(|id| **id == cuts[0]["id"]).count(), 18);
    }
}

#[test]
fn bad_split_never_leaks_one_part() {
    let body = send(double_slab())["body"].take();
    let req = split_request(&body, 0.08);
    for (field, value, code) in [
        ("lowerShellId", json!("school"), "invalidShellId"),
        ("upperShellId", json!("lo"), "invalidShellId"),
        ("z", json!(0.2), "wouldCollapse"),
        ("z", json!(0), "invalidDistance"),
        ("height", json!(0.08), "invalidRequest"),
        ("body", legacy(4), "invalidBody"),
    ] {
        let mut bad = req.clone();
        bad[field] = value;
        reject(send(bad), code);
    }
    let mut bad = req;
    bad["protocolVersion"] = json!(1);
    bad["unit"] = json!("m");
    let raw = bad.to_string();
    reject(
        call(&raw.replacen(r#""z":0.08"#, r#""z":0.08,"z":0.08"#, 1)),
        "invalidRequest",
    );
    reject(
        call(&raw.replacen(r#""id":"#, r#""id":"stale","id":"#, 1)),
        "invalidBody",
    );
    // At this survey origin the lower slab is sound, but the thin upper
    // remainder cannot preserve the specified local separation in f64.
    let far = send(json!({"op":"translate","body":body,"delta":[0,0,1e8]}));
    let lowered = send(
        json!({"op":"resizeFace","body":far["body"],"faceId":far["localTopology"]["topFaceId"],"distance":-0.000001}),
    );
    assert_eq!(lowered["ok"], true);
    reject(
        send(split_request(&far["body"], 0.2 - 0.000001)),
        "precisionLoss",
    );
}

fn world_wall(plane: Plane) -> Value {
    let frame = RigidPlacement::try_from(plane).unwrap();
    let close = |u, v, w, h| {
        [[u, v], [u + w, v], [u + w, v + h], [u, v + h], [u, v]].map(|[x, y]| {
            let p = frame.world_point(Vec3::new(x, y, 0.)).unwrap();
            [p.x, p.y, p.z]
        })
    };
    json!({"op":"createWorldProfile","height":0.2,"shellId":"facade","placement":plane,
        "outer":close(0.,0.,6.,4.),"innerRings":[close(2.,1.,2.,1.)]})
}

fn tilted_plane() -> Plane {
    let (s, c) = 37_f64.to_radians().sin_cos();
    Plane {
        origin: Vec3::new(1e8, -1e8, 1e8),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-0.6 * s, 0.6 * c, 0.8),
        normal: Vec3::new(0.8 * s, -0.8 * c, 0.6),
    }
}

#[test]
fn explicit_tilted_frame_checks_the_world_source_then_owns_one_local_body() {
    let plane = tilted_plane();
    let req = world_wall(plane);
    let out = send(req.clone());
    assert_eq!(out["ok"], true, "{:?}", out["error"]);
    assert_eq!(out["body"]["placement"], req["placement"]);
    assert_eq!(send(json!({"op":"read","body":out["body"]})), out);
    assert_eq!(out["triangleFaceIds"].as_array().unwrap().len(), 32);
    assert!((out["localTopology"]["volume"].as_f64().unwrap() - 4.4).abs() < 1e-7);
    let frame = RigidPlacement::try_from(plane).unwrap();
    let vertices = out["body"]["vertices"].as_array().unwrap();
    assert_eq!(vertices.len(), 16);
    for ring in [&req["outer"], &req["innerRings"][0]] {
        for sample in ring.as_array().unwrap() {
            let [x, y, z]: [f64; 3] = serde_json::from_value(sample.clone()).unwrap();
            let source = Vec3::new(x, y, z);
            for h in [0., 0.2] {
                let expected = source + plane.normal * h;
                assert!(vertices.iter().any(|v| {
                    let [x, y, z]: [f64; 3] = serde_json::from_value(v["point"].clone()).unwrap();
                    z == h
                        && frame
                            .world_point(Vec3::new(x, y, z))
                            .unwrap()
                            .distance(expected)
                            < 5e-8
                }));
            }
        }
    }
    let edit = send(
        json!({"op":"resizeFace","body":out["body"],"faceId":out["localTopology"]["topFaceId"],"distance":-0.05}),
    );
    assert!((edit["localTopology"]["volume"].as_f64().unwrap() - 3.3).abs() < 1e-7);
    assert_eq!(out["triangleFaceIds"], edit["triangleFaceIds"]);

    // Both a 10 um deviation and a 0.1 um deviation inside the general
    // display budget must fail the independent normal-rounding gate.
    for d in [1e-5, 1e-7] {
        let mut bad = req.clone();
        let v = &mut bad["innerRings"][0][1];
        for (i, n) in [plane.normal.x, plane.normal.y, plane.normal.z]
            .iter()
            .enumerate()
        {
            v[i] = json!(v[i].as_f64().unwrap() + d * n);
        }
        reject(send(bad), "invalidProfile");
    }
    let mut thin = req.clone();
    thin["height"] = json!(0.001);
    reject(send(thin), "precisionLoss");
    let mut slit = req;
    slit["innerRings"][0] = json!(
        [[2., 1.], [2.001, 1.], [2.001, 2.], [2., 2.], [2., 1.]].map(|[x, y]| {
            let q = frame.world_point(Vec3::new(x, y, 0.)).unwrap();
            [q.x, q.y, q.z]
        })
    );
    reject(send(slit), "precisionLoss");
}

#[test]
fn world_profile_is_explicit_and_agrees_with_exact_front_and_xy() {
    let front = Plane {
        origin: Vec3::new(1e8, 7., 9.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    for plane in [front, Plane::xy()] {
        let old = send(
            json!({"op":"createProfile","height":0.2,"shellId":"facade","placement":plane,
            "outer":[[0,0],[6,0],[6,4],[0,4]],"inner":[[2,1],[4,1],[4,2],[2,2]]}),
        );
        assert_eq!(old["ok"], true);
        assert_eq!(send(world_wall(plane)), old);
    }
    let mut bad = world_wall(front);
    bad["outer"][2][1] = json!(7. + 1e-10);
    reject(send(bad), "invalidProfile");
    let mut bad = world_wall(front);
    bad["outer"].as_array_mut().unwrap().pop();
    reject(send(bad), "invalidProfile");
    let mut bad = world_wall(front);
    bad["innerRings"][0][4][0] = json!(1e8 + 2.000001);
    reject(send(bad), "invalidProfile");
    let mut bad = world_wall(front);
    bad.as_object_mut().unwrap().remove("placement");
    reject(send(bad), "invalidRequest");
    let mut bad = world_wall(front);
    bad["placement"]["normal"]["y"] = json!(1.);
    reject(send(bad), "invalidPlacement");
    let mut bad = world_wall(front);
    bad["innerRings"] = Value::Null;
    reject(send(bad), "invalidRequest");
}

#[cfg(not(feature = "planar-step-proof"))]
#[test]
fn planar_step_operation_is_absent_by_default() {
    let body = send(double_slab())["body"].take();
    reject(
        send(json!({"op":"exportPlanarStep","body":body})),
        "invalidRequest",
    );
}

#[cfg(feature = "planar-step-proof")]
#[test]
fn planar_step_only_accepts_one_certified_body_and_returns_an_ascii_part() {
    let original = send(double_slab());
    let b = &original["body"];
    let req = json!({"op":"exportPlanarStep","body":b});
    let reply = send(req.clone());
    let body: BrepBody = serde_json::from_value(b.clone()).unwrap();
    let step = body.planar_step_ap214().unwrap();
    assert!(step.is_ascii() && step.len() <= 1024 * 1024);
    assert_eq!(
        reply,
        json!({"protocolVersion":1,"unit":"m","ok":true,
        "shellId":body.shell_id(),"step":step})
    );
    assert_eq!(send(json!({"op":"read","body":b})), original);
    for (field, value) in [
        ("path", json!("a.step")),
        ("localMesh", original["localMesh"].clone()),
        ("shellId", json!("other")),
        ("bodies", json!([b])),
    ] {
        let mut invalid = req.clone();
        invalid[field] = value;
        reject(send(invalid), "invalidRequest");
    }
    let mut bad = req;
    bad["body"]["coedges"][0]["twin"] = json!("not-an-edge");
    reject(send(bad), "invalidBody");
    let far = send(json!({"op":"translate","body":b,"delta":[1e8,0,0]}));
    assert_eq!(far["ok"], true);
    reject(
        send(json!({"op":"exportPlanarStep","body":far["body"]})),
        "precisionLoss",
    );
}

#[test]
fn aligned_windows_follow_the_tilted_workplane_across_resize_and_reopen() {
    let plane = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(0.7986355100472928, 0.6018150231520483, 0.),
        y_axis: Vec3::new(-0.51036808462243, 0.6772813238185229, 0.5299192642332049),
        normal: Vec3::new(0.3189133742732226, -0.42321234187477175, 0.848048096156426),
    };
    let stacked = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(0.9563047559630354, 0.29237170472273677, 0.),
        y_axis: Vec3::new(-0.20673801503651812, 0.6762095778224089, 0.7071067811865475),
        normal: Vec3::new(0.2067380150365181, -0.6762095778224088, 0.7071067811865476),
    };
    for (plane, holes, net) in [
        (plane, [[1., 1., 3., 3.], [5., 1., 7., 3.]], 32.),
        (stacked, [[1., 1., 3., 2.], [1., 3., 3., 4.]], 36.),
    ] {
        for offset in [0., 12.5, 1e5, 1e8] {
            let f = Plane {
                origin: Vec3::new(offset, -offset, offset),
                ..plane
            };
            // Same operation order as cplanePointToWorld, yaw/pitch 37°/32° or 17°/45°.
            let world = |x: f64, y: f64| {
                let p = f.origin + f.x_axis * x + f.y_axis * y;
                [p.x, p.y, p.z]
            };
            let rect = |x, y, w, h| {
                [
                    world(x, y),
                    world(x + w, y),
                    world(x + w, y + h),
                    world(x, y + h),
                    world(x, y),
                ]
            };
            let outer = rect(0., 0., 8., 5.);
            let [first, second] = holes.map(|[x, y, u, v]| rect(x, y, u - x, v - y));
            let pose = RigidPlacement::try_from(f).unwrap();
            let solid =
                BrepBody::create_world_profile("wall", &outer, &[&first, &second], 0.2, pose)
                    .unwrap();
            assert!((solid.volume().unwrap() - 0.2 * net).abs() < 1e-7);
            solid.display().unwrap();
            let out = send(
                json!({"op":"createWorldProfile","placement":f,"shellId":"wall","height":0.2,"outer":outer,"innerRings":[first,second]}),
            );
            let edited = send(
                json!({"op":"resizeFace","body":out["body"],"faceId":out["localTopology"]["topFaceId"],"distance":-0.05}),
            );
            assert_eq!(edited["ok"], true);
            assert_eq!(edited["triangleFaceIds"], out["triangleFaceIds"]);
            assert_eq!(send(json!({"op":"read","body":edited["body"]})), edited);
            for (part, volume) in [(&out, 0.2 * net), (&edited, 0.15 * net)] {
                assert!((part["localTopology"]["volume"].as_f64().unwrap() - volume).abs() < 1e-7);
                let mesh: TriMesh = serde_json::from_value(part["localMesh"].clone()).unwrap();
                let owners = part["triangleFaceIds"].as_array().unwrap();
                assert_eq!(owners.len(), 52);
                for face in part["localTopology"]["faces"].as_array().unwrap() {
                    if face["loops"].as_array().unwrap().len() != 3 {
                        continue;
                    }
                    let mut area = 0.;
                    for (id, t) in owners.iter().zip(mesh.indices.chunks_exact(3)) {
                        if *id != face["faceId"] {
                            continue;
                        }
                        let tri = std::array::from_fn(|i| mesh.positions[t[i] as usize]);
                        for opening in holes {
                            assert!(outside(tri, opening.map(|x| x as f32)));
                        }
                        let [a, b, c] = tri.map(Vec3::from_f32);
                        area += (b - a).cross(c - a).z / 2.;
                    }
                    let sign = if face["faceId"] == part["localTopology"]["topFaceId"] {
                        1.
                    } else {
                        -1.
                    };
                    assert!((sign * area - net).abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn named_through_opening_is_an_ordinary_canonical_candidate() {
    let created = send(json!({"op":"createProfile","shellId":"east",
        "placement":migrate(2)["body"]["placement"],
        "outer":[[0,0],[6,0],[6,3.3],[0,3.3]],"height":0.2}));
    let graph = &created["body"];
    let opaque = "opaque/selection/17";
    let mut base: Value = serde_json::from_str(&graph.to_string().replace(
        &graph["shell"]["topFace"].to_string(),
        &json!(opaque).to_string(),
    ))
    .unwrap();
    base["faces"].as_array_mut().unwrap().reverse();
    let cut = json!({"op":"openRectThrough","shellId":"east","faceId":opaque,
        "body":base,"localMin":[2,1],"localMax":[4,2]});
    let candidate = send(cut.clone());
    assert_eq!(candidate["ok"], true);
    let body = &candidate["body"];
    assert_eq!(body["placement"], base["placement"]);
    assert_eq!(body["shell"]["id"], "east");
    assert_eq!(body["shell"]["topFace"], opaque);
    let topo = &candidate["localTopology"];
    assert!((topo["volume"].as_f64().unwrap() - 3.56).abs() < 1e-12);
    assert_eq!(
        topo["faces"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["loops"].as_array().unwrap().len() == 2)
            .count(),
        2
    );
    assert_eq!(
        candidate["localMesh"]["indices"].as_array().unwrap().len(),
        96
    );
    let owners = candidate["triangleFaceIds"].as_array().unwrap();
    assert_eq!(owners.len(), 32);
    assert_eq!(owners.iter().filter(|id| *id == opaque).count(), 8);
    assert_eq!(send(json!({"op":"read","body":body})), candidate);
    assert_eq!(send(cut.clone()), candidate);
    let thicker = send(json!({"op":"resizeFace","body":body,"faceId":opaque,"distance":0.05}));
    assert!((thicker["localTopology"]["volume"].as_f64().unwrap() - 4.45).abs() < 1e-12);
    let mut again = cut;
    again["body"] = body.clone();
    reject(send(again), "invalidProfile");
    assert_eq!(send(json!({"op":"read","body":body})), candidate);

    let second = json!({"op":"openRectThrough","shellId":"east","faceId":opaque,
        "body":body,"localMin":[0.5,0.5],"localMax":[1.5,1.5]});
    let two = send(second.clone());
    assert_eq!(two["ok"], true, "second cut: {:?}", two["error"]);
    assert!((two["localTopology"]["volume"].as_f64().unwrap() - 3.36).abs() < 1e-12);
    assert_eq!(send(json!({"op":"read","body":two["body"]})), two);
    let mesh: TriMesh = serde_json::from_value(two["localMesh"].clone()).unwrap();
    let owners = two["triangleFaceIds"].as_array().unwrap();
    assert_eq!(owners.len(), 52);
    for cap in two["localTopology"]["faces"].as_array().unwrap().iter()
        .filter(|f| f["loops"].as_array().unwrap().len() == 3)
    {
        let mut area = 0.;
        let mut count = 0;
        for (id, tri) in owners.iter().zip(mesh.indices.chunks_exact(3)) {
            if *id != cap["faceId"] {
                continue;
            }
            let points = std::array::from_fn(|i| mesh.positions[tri[i] as usize]);
            for bounds in [[2., 1., 4., 2.], [0.5, 0.5, 1.5, 1.5]] {
                assert!(outside(points, bounds));
            }
            let [a, b, c] = points.map(Vec3::from_f32);
            area += (b - a).cross(c - a).z / 2.;
            count += 1;
        }
        assert_eq!(count, 14);
        let sign = if cap["faceId"] == opaque { 1. } else { -1. };
        assert!((sign * area - 16.8).abs() < 1e-6);
    }
    let mut third = second;
    third["body"] = two["body"].clone();
    third["localMin"] = json!([4.5, 1]);
    third["localMax"] = json!([5.5, 2]);
    reject(send(third), "unsupportedGeometry");
    assert_eq!(send(json!({"op":"read","body":body})), candidate);
    assert_eq!(send(json!({"op":"read","body":base}))["body"], base);
}

#[test]
fn through_opening_never_falls_back_to_another_target_or_guesses_corners() {
    let base = migrate(1)["body"].take();
    let top = &base["shell"]["topFace"];
    let side = base["shell"]["faces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|id| *id != top)
        .unwrap();
    let req = json!({"protocolVersion":1,"unit":"m","op":"openRectThrough",
        "body":base,"shellId":"s","faceId":top,"localMin":[0,0],"localMax":[0.25,0.5]});
    assert_eq!(send(req.clone())["ok"], true);
    for key in ["body", "shellId", "faceId", "localMin", "localMax"] {
        let mut missing = req.clone();
        missing.as_object_mut().unwrap().remove(key);
        reject(send(missing), "invalidRequest");
        let duplicate = format!(r#"{{"{key}":{},"#, req[key]) + &req.to_string()[1..];
        reject(call(&duplicate), "invalidRequest");
    }
    for (key, value, code) in [
        ("shellId", json!("other"), "invalidRequest"),
        ("faceId", json!("missing"), "unknownFace"),
        ("faceId", side.clone(), "unsupportedGeometry"),
        ("localMin", json!([1, 1]), "invalidProfile"),
        ("localMax", json!([0, 1]), "invalidProfile"),
        ("localMin", json!([0, 0, 0]), "invalidRequest"),
        ("localMin", Value::Null, "invalidRequest"),
        ("body", legacy(1), "invalidBody"),
        ("distance", json!(1), "invalidRequest"),
    ] {
        let mut bad = req.clone();
        bad[key] = value;
        reject(send(bad), code);
    }
    let mut broken = req.clone();
    broken["body"]["coedges"][0]["twin"] = json!("lost");
    reject(send(broken), "invalidBody");
    reject(
        call(
            &req.to_string()
                .replace(r#""localMin":[0,0]"#, r#""localMin":[0,1e999]"#),
        ),
        "invalidRequest",
    );
}
