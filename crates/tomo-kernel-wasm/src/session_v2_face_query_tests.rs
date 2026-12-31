use super::super::{run_session_command_v2, KernelDocumentRegistryV2};
use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};

fn point(x: f64, y: f64, z: f64) -> Value {
    json!({"x":x,"y":y,"z":z})
}
fn rpc(r: &mut KernelDocumentRegistryV2, q: Value) -> Value {
    raw(r, &q.to_string())
}
fn raw(r: &mut KernelDocumentRegistryV2, q: &str) -> Value {
    let answer = run_session_command_v2(r, q);
    if std::env::var_os("TOMO_FACE_QUERY_WITNESS").is_some() {
        println!("FACE_QUERY_WITNESS {}", json!([q, answer]));
    }
    serde_json::from_str(&answer).unwrap()
}
fn open(r: &mut KernelDocumentRegistryV2, doc: &str) {
    assert_eq!(
        rpc(r, json!({"protocolVersion":2,"documentId":doc,"op":"open"}))["ok"],
        true
    );
}
fn execute(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64, c: Value) -> Value {
    rpc(
        r,
        json!({"protocolVersion":2,"documentId":d,"op":"execute","expectedRevision":rev,"command":c}),
    )
}
fn cube(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64, id: &str, z: f64) {
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0., 0., z),
        ..Plane::xy()
    })
    .unwrap();
    let res = execute(
        r,
        d,
        rev,
        json!({"type":"box","id":id,"placement":placement,"width":2.,"depth":2.,"height":2.}),
    );
    assert_eq!(res["revision"], rev + 1, "{res}");
}
fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let a = rpc(
        r,
        json!({"protocolVersion":2,"documentId":doc,"op":"checkpoint","expectedRevision":rev}),
    );
    a["result"]["archive"]
        .as_str()
        .expect("real checkpoint")
        .into()
}
fn request(doc: &str, rev: u64, view: &str, near: Value, far: Value) -> Value {
    json!({"protocolVersion":2,"documentId":doc,"expectedRevision":rev,
        "op":"query_cardinal_face_hit","view":view,"nearWorld":near,"farWorld":far,"display":"opaque_shaded"})
}
fn top(doc: &str, rev: u64, x: f64, y: f64) -> Value {
    request(doc, rev, "top", point(x, y, 20.), point(x, y, -20.))
}
fn expect_status(v: &Value, status: &str) {
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["result"]["op"], "query_cardinal_face_hit");
    assert_eq!(v["result"]["status"], status, "{v}");
    assert_eq!(v["result"]["liveNativeSelectionStatus"], "unavailable");
    if status != "hit" {
        assert!(v["result"].get("hit").is_none(), "{v}")
    }
}
fn expect_hit(v: &Value, id: &str, face: &str, object: Value) {
    expect_status(v, "hit");
    assert_eq!(
        v["result"]["hit"],
        json!({"entityId":id,"bodyId":id,"faceId":face,"objectId":object})
    );
}
#[test]
fn face_query_wire_six_views_and_body_scoped_depth_are_read_only() {
    let mut r = KernelDocumentRegistryV2::default();
    open(&mut r, "six");
    cube(&mut r, "six", 0, "box", 0.);
    let before = checkpoint(&mut r, "six", 1);
    for (view, n, f, id) in [
        ("top", point(1., 1., 10.), point(1., 1., -10.), "f1"),
        ("bottom", point(1., 1., -10.), point(1., 1., 10.), "f0"),
        ("front", point(1., -10., 1.), point(1., 10., 1.), "f2"),
        ("back", point(1., 10., 1.), point(1., -10., 1.), "f3"),
        ("left", point(-10., 1., 1.), point(10., 1., 1.), "f4"),
        ("right", point(10., 1., 1.), point(-10., 1., 1.), "f5"),
    ] {
        let v = rpc(&mut r, request("six", 1, view, n, f));
        expect_hit(&v, "box", id, Value::Null);
        assert_eq!(v["documentId"], "six");
        assert_eq!(v["revision"], 1);
    }
    assert_eq!(checkpoint(&mut r, "six", 1), before);
    open(&mut r, "overlap");
    cube(&mut r, "overlap", 0, "back", 0.);
    cube(&mut r, "overlap", 1, "front", 6.);
    let before = checkpoint(&mut r, "overlap", 2);
    expect_hit(
        &rpc(&mut r, top("overlap", 2, 1., 1.)),
        "front",
        "f1",
        Value::Null,
    );
    expect_status(&rpc(&mut r, top("overlap", 2, 3., 3.)), "miss");
    expect_status(&rpc(&mut r, top("overlap", 2, 0., 1.)), "ambiguous");
    let mut clipped = top("overlap", 2, 1., 1.);
    clipped["display"] = json!("clipped");
    expect_status(&rpc(&mut r, clipped), "unsupported");
    assert_eq!(checkpoint(&mut r, "overlap", 2), before);
    // Equal depth is not resolved by authoring order or repeated local face ID.
    cube(&mut r, "overlap", 2, "same-depth", 6.);
    let before = checkpoint(&mut r, "overlap", 3);
    expect_status(&rpc(&mut r, top("overlap", 3, 1., 1.)), "ambiguous");
    assert_eq!(checkpoint(&mut r, "overlap", 3), before);
}
#[test]
fn face_query_wire_actual_hole_boundary_and_possible_curved_occluder() {
    let ring = |ps: [[f64; 2]; 4]| {
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: ps[i],
                end: ps[(i + 1) % 4],
            })
            .collect()
    };
    let body = create_planar_srf(
        BodyId("sheet".into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., 6.),
                ..Plane::xy()
            },
            outer: ring([[0., 0.], [3., 0.], [3., 3.], [0., 3.]]),
            holes: vec![ring([[0.5, 0.5], [0.5, 1.5], [1.5, 1.5], [1.5, 0.5]])],
        },
        1e-9,
    )
    .unwrap();
    let face = body.faces[0].id.0.clone();
    let mut r = KernelDocumentRegistryV2::default();
    open(&mut r, "hole");
    cube(&mut r, "hole", 0, "under", 0.);
    assert_eq!(
        execute(
            &mut r,
            "hole",
            1,
            json!({"type":"import_brep","archive":serde_json::to_string(&body).unwrap()})
        )["revision"],
        2
    );
    let before = checkpoint(&mut r, "hole", 2);
    expect_hit(
        &rpc(&mut r, top("hole", 2, 1., 1.)),
        "under",
        "f1",
        Value::Null,
    );
    expect_hit(
        &rpc(&mut r, top("hole", 2, 0.25, 1.)),
        "sheet",
        &face,
        Value::Null,
    );
    expect_status(&rpc(&mut r, top("hole", 2, 0.5, 1.)), "ambiguous");
    assert_eq!(checkpoint(&mut r, "hole", 2), before);
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0., 0., 10.),
        ..Plane::xy()
    })
    .unwrap();
    assert_eq!(
        execute(
            &mut r,
            "hole",
            2,
            json!({"type":"cylinder","id":"curve","placement":placement,"radius":2.,"height":2.})
        )["revision"],
        3
    );
    let before = checkpoint(&mut r, "hole", 3);
    expect_status(&rpc(&mut r, top("hole", 3, 1., 1.)), "unsupported");
    assert_eq!(checkpoint(&mut r, "hole", 3), before);
}
const LAYER: &str = "00000000-0000-0000-0000-000000000001";
const FRONT: &str = "00000000-0000-0000-0000-000000000002";
fn tagged(r: &mut KernelDocumentRegistryV2, d: &str) {
    assert_eq!(
        execute(
            r,
            d,
            2,
            json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
                "id":LAYER,"name":"Model","parent":null,"material":null,"color":[0,0,0,0],"plot_color":[0,0,0,0],
                "plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true
            }}})
        )["revision"],
        3
    );
    assert_eq!(
        execute(
            r,
            d,
            3,
            json!({"type":"document_edit","edit":{"kind":"attach","edit":[{
                "id":FRONT,"name":"Front","owner":{"kind":"model"},"mode":"normal","layer":LAYER,
                "material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"front"}
            }]}})
        )["revision"],
        4
    );
}
#[test]
fn face_query_wire_authored_mode_locked_and_hidden() {
    let mut r = KernelDocumentRegistryV2::default();
    open(&mut r, "graph");
    cube(&mut r, "graph", 0, "back", 0.);
    cube(&mut r, "graph", 1, "front", 6.);
    tagged(&mut r, "graph");
    expect_hit(
        &rpc(&mut r, top("graph", 4, 1., 1.)),
        "front",
        "f1",
        json!(FRONT),
    );
    assert_eq!(
        execute(
            &mut r,
            "graph",
            4,
            json!({"type":"document_edit","edit":{"kind":"properties","edit":[
                {"type":"set_locked","target":FRONT,"locked":true}
            ]}})
        )["revision"],
        5
    );
    let b = checkpoint(&mut r, "graph", 5);
    expect_status(&rpc(&mut r, top("graph", 5, 1., 1.)), "blockedLocked");
    assert_eq!(checkpoint(&mut r, "graph", 5), b);
    assert_eq!(
        execute(&mut r, "graph", 5, json!({"type":"undo"}))["revision"],
        6
    );
    assert_eq!(
        execute(
            &mut r,
            "graph",
            6,
            json!({"type":"document_edit","edit":{"kind":"properties","edit":[
                {"type":"set_visibility","target":FRONT,"visible":false}
            ]}})
        )["revision"],
        7
    );
    let b = checkpoint(&mut r, "graph", 7);
    expect_hit(
        &rpc(&mut r, top("graph", 7, 1., 1.)),
        "back",
        "f1",
        Value::Null,
    );
    assert_eq!(checkpoint(&mut r, "graph", 7), b);
}
#[test]
fn face_query_wire_strict_shape_revision_and_document_isolation() {
    let mut r = KernelDocumentRegistryV2::default();
    open(&mut r, "one");
    cube(&mut r, "one", 0, "a", 0.);
    open(&mut r, "two");
    cube(&mut r, "two", 0, "b", 6.);
    let saved = checkpoint(&mut r, "one", 1);
    let other = checkpoint(&mut r, "two", 1);
    expect_hit(&rpc(&mut r, top("one", 1, 1., 1.)), "a", "f1", Value::Null);
    expect_hit(&rpc(&mut r, top("two", 1, 1., 1.)), "b", "f1", Value::Null);
    for (k, v) in [
        ("entityId", json!("a")),
        ("faceId", json!("f1")),
        ("previewLease", Value::Null),
        ("view", json!("perspective")),
        ("display", json!("wireframe")),
        ("nearWorld", json!([1, 1, 20])),
        ("nearWorld", json!({"x":1,"z":20})),
        ("nearWorld", json!({"x":1,"y":1,"z":20,"extra":0})),
        ("nearWorld", json!({"x":"1","y":1,"z":20})),
    ] {
        let mut q = top("one", 1, 1., 1.);
        q[k] = v;
        let v = rpc(&mut r, q);
        assert_eq!(v["error"]["code"], "invalidRequest", "{v}");
    }
    let q = r#"{"protocolVersion":2,"documentId":"one","expectedRevision":1,"op":"query_cardinal_face_hit","view":"top","nearWorld":{"x":1e400,"y":1,"z":20},"farWorld":{"x":1,"y":1,"z":-20},"display":"opaque_shaded"}"#;
    assert_eq!(raw(&mut r, q)["error"]["code"], "invalidRequest");
    let q = r#"{"protocolVersion":2,"documentId":"one","expectedRevision":1,"op":"query_cardinal_face_hit","view":"top","nearWorld":{"x":1,"x":2,"y":1,"z":20},"farWorld":{"x":1,"y":1,"z":-20},"display":"opaque_shaded"}"#;
    assert_eq!(raw(&mut r, q)["error"]["code"], "invalidRequest");
    assert_eq!(
        rpc(&mut r, top("one", 0, 1., 1.))["error"]["code"],
        "staleRevision"
    );
    assert_eq!(
        rpc(&mut r, top("no-document", 1, 1., 1.))["error"]["code"],
        "documentNotOpen"
    );
    expect_status(
        &rpc(
            &mut r,
            request("one", 1, "top", point(1., 1., 20.), point(2., 1., -20.)),
        ),
        "unsupported",
    );
    assert_eq!(checkpoint(&mut r, "one", 1), saved);
    assert_eq!(checkpoint(&mut r, "two", 1), other);
    assert_eq!(
        rpc(
            &mut r,
            json!({"protocolVersion":2,"documentId":"one","expectedRevision":1,"op":"close"})
        )["ok"],
        true
    );
    assert_eq!(
        rpc(&mut r, top("one", 1, 1., 1.))["error"]["code"],
        "documentNotOpen"
    );
    assert_eq!(
        rpc(
            &mut r,
            json!({"protocolVersion":2,"documentId":"cold","op":"stage_open","archive":saved})
        )["revision"],
        1
    );
    expect_hit(&rpc(&mut r, top("cold", 1, 1., 1.)), "a", "f1", Value::Null);
    assert_eq!(checkpoint(&mut r, "cold", 1), saved);
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn face_query_wire_managed_native_project_remains_read_only() {
    use super::super::native_project::NativeProjectAuthority;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };
    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(format!(
        "tomo-face-query-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let d = Dir(path);
    let mut r = KernelDocumentRegistryV2::default();
    open(&mut r, "managed");
    cube(&mut r, "managed", 0, "stock", 0.);
    let store = NativeProjectAuthority::from_owned_directory(&d.0).unwrap();
    let _binding = store
        .initialize(&mut r, "00000000-0000-4000-a000-000000000021", "managed")
        .unwrap();
    let b = checkpoint(&mut r, "managed", 1);
    let files = || {
        fs::read_dir(&d.0)
            .unwrap()
            .filter_map(|e| {
                let p = e.unwrap().path();
                p.is_file().then(|| {
                    let data = fs::read(&p).unwrap();
                    (p, data)
                })
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = files();
    assert!(!before.is_empty());
    expect_hit(
        &rpc(&mut r, top("managed", 1, 1., 1.)),
        "stock",
        "f1",
        Value::Null,
    );
    for c in [
        json!({"type":"undo"}),
        json!({"type":"offset_face","target":{"body":"stock","face":"f1"},"signed_distance":0.25}),
    ] {
        assert_eq!(
            execute(&mut r, "managed", 1, c)["error"]["code"],
            "nativeProjectAuthorityRequired"
        );
    }
    assert_eq!(
        rpc(
            &mut r,
            json!({"protocolVersion":2,"documentId":"managed","expectedRevision":1,"op":"close"})
        )["error"]["code"],
        "nativeProjectAuthorityRequired"
    );
    assert_eq!(checkpoint(&mut r, "managed", 1), b);
    assert_eq!(files(), before);
}

#[test]
fn native_material_face_layer_history() {
    let mut r = KernelDocumentRegistryV2::default();
    open(&mut r, "paint");
    cube(&mut r, "paint", 0, "back", 0.);
    cube(&mut r, "paint", 1, "front", 6.);
    tagged(&mut r, "paint");
    let paint = |targets: Value, material: Value| {
        json!({
            "type":"document_edit","edit":{"kind":"paint","edit":{"targets":targets,"material":material}}
        })
    };
    let steel = json!({
        "id":"00000000-0000-0000-0000-000000000003","name":"Steel",
        "ambient":[0,0,0,0],"emission":[0,0,0,0],"diffuse":[130,142,156,0],
        "specular":[255,255,255,0],"reflection":[255,255,255,0],"transparent":[255,255,255,0],
        "plugin_id":null,"render_material_id":null,"ior":1.5,"reflectivity":0.96,"shine":196.35,
        "transparency":0,"shareable":true,"disable_lighting":false,"fresnel":false,
        "reflection_glossiness":0.77,"refraction_glossiness":0,"fresnel_ior":1.5,"use_texture_alpha":false
    });
    open(&mut r, "first");
    cube(&mut r, "first", 0, "front", 0.);
    let mut first = paint(
        json!([{"kind":"face","id":FRONT,"face":"f1"}]),
        steel.clone(),
    );
    first["edit"]["edit"]["initialize"] = json!({
        "id":LAYER,"name":"Default","parent":null,"material":null,"color":[0,0,0,0],"plot_color":[0,0,0,0],
        "plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true
    });
    first["edit"]["edit"]["attach"] = json!([{
        "id":FRONT,"name":"","owner":{"kind":"model"},"mode":"normal","layer":LAYER,
        "material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"front"}
    }]);
    let result = execute(&mut r, "first", 1, first);
    assert_eq!(result["revision"], 2, "{result}");
    let archive = checkpoint(&mut r, "first", 2);
    let cold = rpc(
        &mut r,
        json!({"op":"stage_open","protocolVersion":2,"documentId":"once","archive":archive}),
    );
    assert_eq!(cold["ok"], true, "{cold}");
    execute(&mut r, "once", 2, json!({"type":"undo"}));
    let read = rpc(
        &mut r,
        json!({"op":"read","protocolVersion":2,"documentId":"once","expectedRevision":3,"chordTolerance":0.001}),
    );
    assert_eq!(read["result"]["views"].as_array().unwrap().len(), 1);
    assert!(read["result"].get("documentGraph").is_none());
    let a = execute(
        &mut r,
        "paint",
        4,
        paint(
            json!([{"kind":"face","id":FRONT,"face":"f1"}]),
            steel.clone(),
        ),
    );
    assert_eq!(a["revision"], 5, "{a}");
    let before = checkpoint(&mut r, "paint", 5);
    let bad = execute(
        &mut r,
        "paint",
        5,
        paint(
            json!([{"kind":"object","id":FRONT},
        {"kind":"face","id":FRONT,"face":"missing"}]),
            steel.clone(),
        ),
    );
    assert_eq!(bad["ok"], false);
    assert_eq!(checkpoint(&mut r, "paint", 5), before);
    let mut white = steel.clone();
    white["id"] = json!("00000000-0000-0000-0000-000000000004");
    white["name"] = json!("White");
    white["diffuse"] = json!([230, 228, 220, 0]);
    let b = execute(
        &mut r,
        "paint",
        5,
        paint(
            json!([{"kind":"object","id":FRONT},{"kind":"layer","id":LAYER}]),
            white.clone(),
        ),
    );
    assert_eq!(b["revision"], 6, "{b}");
    let c = execute(
        &mut r,
        "paint",
        6,
        paint(json!([{"kind":"clear_faces","id":FRONT}]), Value::Null),
    );
    assert_eq!(c["revision"], 7, "{c}");
    let archive = checkpoint(&mut r, "paint", 7);
    let cold = rpc(
        &mut r,
        json!({"op":"stage_open","protocolVersion":2,"documentId":"cold","archive":archive}),
    );
    assert_eq!(cold["ok"], true, "{cold}");
    for (rev, op) in [(7, "undo"), (8, "redo")] {
        let change = execute(&mut r, "cold", rev, json!({"type":op}));
        assert_eq!(change["revision"], rev + 1, "{change}");
        let read = rpc(
            &mut r,
            json!({"op":"read","protocolVersion":2,"documentId":"cold","expectedRevision":rev+1,"chordTolerance":0.001}),
        );
        let g = &read["result"]["documentGraph"];
        assert_eq!(g["objects"][0]["material"], white["id"]);
        assert_eq!(g["layers"][0]["material"], white["id"]);
        assert_eq!(
            g["materials"][0]["face_bindings"],
            if rev == 7 {
                json!([[FRONT, "f1"]])
            } else {
                Value::Null
            }
        );
    }
    // A bucket rectangle binds multiple exact faces together, not whole bodies.
    // Then double-click paints the whole front body and clears its overrides
    // in that same history entry, leaving the other body's finish untouched.
    const BACK: &str = "00000000-0000-0000-0000-000000000005";
    let mut rectangle = paint(
        json!([{"kind":"face","id":FRONT,"face":"f1"},
            {"kind":"face","id":FRONT,"face":"f2"},{"kind":"face","id":BACK,"face":"f1"}]),
        steel.clone(),
    );
    rectangle["edit"]["edit"]["attach"] = json!([{
        "id":BACK,"name":"Back","owner":{"kind":"model"},"mode":"normal","layer":LAYER,
        "material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"back"}
    }]);
    assert_eq!(execute(&mut r, "cold", 9, rectangle)["revision"], 10);
    let mut blue = white.clone();
    blue["id"] = json!("00000000-0000-0000-0000-000000000006");
    blue["name"] = json!("Blue");
    blue["diffuse"] = json!([30, 80, 200, 0]);
    let whole = paint(
        json!([{"kind":"object","id":FRONT},{"kind":"clear_faces","id":FRONT}]),
        blue.clone(),
    );
    assert_eq!(execute(&mut r, "cold", 10, whole)["revision"], 11);
    let archive = checkpoint(&mut r, "cold", 11);
    let opened = rpc(
        &mut r,
        json!({"op":"stage_open","protocolVersion":2,"documentId":"bucket-cold","archive":archive}),
    );
    assert_eq!(opened["ok"], true, "{opened}");
    for (rev, undo) in [(11, false), (12, true), (13, false)] {
        if rev > 11 {
            let op = if undo { "undo" } else { "redo" };
            assert_eq!(
                execute(&mut r, "bucket-cold", rev - 1, json!({"type":op}))["revision"],
                rev
            );
        }
        let read = rpc(
            &mut r,
            json!({"op":"read","protocolVersion":2,"documentId":"bucket-cold","expectedRevision":rev,"chordTolerance":0.001}),
        );
        let graph = &read["result"]["documentGraph"];
        let objects = graph["objects"].as_array().unwrap();
        let front = objects.iter().find(|o| o["id"] == FRONT).unwrap();
        let back = objects.iter().find(|o| o["id"] == BACK).unwrap();
        assert_eq!(
            &front["material"],
            if undo { &white["id"] } else { &blue["id"] }
        );
        assert_eq!(back["material"], Value::Null);
        let finish = graph["materials"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == steel["id"])
            .unwrap();
        assert_eq!(
            finish["face_bindings"],
            if undo {
                json!([[FRONT, "f1"], [FRONT, "f2"], [BACK, "f1"]])
            } else {
                json!([[BACK, "f1"]])
            }
        );
    }
}
