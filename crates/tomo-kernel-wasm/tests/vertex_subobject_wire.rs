//! Native wire: actual B-Rep vertex IDs, not tessellation indices.
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;
fn rpc(reg: &mut KernelDocumentRegistryV2, doc: &str, op: &str, data: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut()
        .unwrap()
        .extend(data.as_object().unwrap().clone());
    let raw = q.to_string();
    let response = run_session_command_v2(reg, &raw);
    if std::env::var_os("TOMO_M2_NATIVE_WITNESS").is_some() {
        println!("M2_NATIVE_WIRE {}", json!([raw, response]));
    }
    serde_json::from_str(&response).unwrap()
}
fn exec(r: &mut KernelDocumentRegistryV2, d: &str, n: u64, c: Value) -> Value {
    rpc(r, d, "execute", json!({"expectedRevision":n,"command":c}))
}
fn read(r: &mut KernelDocumentRegistryV2, d: &str, n: u64) -> Value {
    let a = rpc(
        r,
        d,
        "read",
        json!({"expectedRevision":n,"chordTolerance":0.01}),
    );
    assert_eq!(a["ok"], true, "{a}");
    a["result"]["views"].clone()
}
fn at(views: &Value, id: &str) -> Value {
    views
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["entityId"] == id)
        .unwrap()["display"]
        .clone()
}
#[test]
fn extract_and_rebuild_actual_vertex_cold_undo() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "vertex-wire";
    rpc(&mut r, d, "open", json!({}));
    let mut p = Plane::xy();
    p.origin.x = 5.;
    let b = exec(
        &mut r,
        d,
        0,
        json!({"type":"box","id":"house","placement":RigidPlacement::try_from(p).unwrap(),"width":2.0,"depth":2.0,"height":2.0}),
    );
    assert_eq!(b["ok"], true, "{b}");
    let initial = at(&read(&mut r, d, 1), "house");
    let verts = initial["topologyVertices"]
        .as_array()
        .expect("native vertex positions and IDs");
    assert_eq!(verts.len(), 8);
    let v = &verts[0];
    let pos = v["position"].as_array().unwrap();
    let (x, y, z) = (
        pos[0].as_f64().unwrap(),
        pos[1].as_f64().unwrap(),
        pos[2].as_f64().unwrap(),
    );
    let target = json!({"kind":"vertex","body":"house","vertex":v["id"]});
    let c = exec(
        &mut r,
        d,
        1,
        json!({"type":"extract_subobject","source":target,"output_id":"corner","world_displacement":{"x":0,"y":0,"z":0}}),
    );
    assert_eq!(c["ok"], true, "{c}");
    let v2 = read(&mut r, d, 2);
    assert_eq!(at(&v2, "house"), initial);
    assert_eq!(at(&v2, "corner")["point"], json!({"x":5.+x,"y":y,"z":z}));
    let a = exec(
        &mut r,
        d,
        2,
        json!({"type":"transform_subobject","target":target,"transform":{"kind":"move","world_displacement":{"x":0.25,"y":0,"z":0}}}),
    );
    assert_eq!(a["ok"], true, "{a}");
    let v3 = at(&read(&mut r, d, 3), "house");
    let mapped = |row: &Value| {
        v3["topologyVertices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == row["id"])
            .unwrap()
            .clone()
    };
    assert_eq!(mapped(v)["position"], json!([x + 0.25, y, z]));
    for row in &verts[1..] {
        assert_eq!(mapped(row), *row);
    }
    let cp = rpc(&mut r, d, "checkpoint", json!({"expectedRevision":3}));
    let cold = "vertex-cold";
    let load = rpc(
        &mut r,
        cold,
        "stage_open",
        json!({"archive":cp["result"]["archive"]}),
    );
    assert_eq!(load["ok"], true, "{load}");
    assert_eq!(at(&read(&mut r, cold, 3), "house"), v3);
    let undo = exec(&mut r, cold, 3, json!({"type":"undo"}));
    assert_eq!(undo["ok"], true, "{undo}");
    assert_eq!(at(&read(&mut r, cold, 4), "house"), initial);
}

#[test]
fn rotate_and_scale_vertex_about_external_world_pivot_and_reject_absent_vertex() {
    for (name, transform, expected) in [
        (
            "rotate",
            json!({"kind":"rotate_angle","world_axis":{"x":0,"y":0,"z":1},
             "world_pivot":{"x":0,"y":0,"z":0},"radians":0.1_f64}),
            [2.0_f64 * 0.1_f64.cos(), 2.0_f64 * 0.1_f64.sin(), 0.0],
        ),
        (
            "scale",
            json!({"kind":"scale","world_pivot":{"x":0,"y":0,"z":0},
             "factors":{"x":1.25,"y":1.25,"z":1.25}}),
            [2.5, 0.0, 0.0],
        ),
    ] {
        let mut r = KernelDocumentRegistryV2::default();
        rpc(&mut r, name, "open", json!({}));
        let b = exec(
            &mut r,
            name,
            0,
            json!({"type":"box","id":"block","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":2.0,"depth":2.0,"height":2.0}),
        );
        assert_eq!(b["ok"], true, "{b}");
        let data = at(&read(&mut r, name, 1), "block");
        let v = data["topologyVertices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["position"] == json!([2.0, 0.0, 0.0]))
            .unwrap();
        let bad = exec(
            &mut r,
            name,
            1,
            json!({"type":"transform_subobject","target":{"kind":"vertex","body":"block","vertex":"missing"},"transform":transform}),
        );
        assert_ne!(bad["ok"], true, "{bad}");
        assert_eq!(at(&read(&mut r, name, 1), "block"), data);
        let change = exec(
            &mut r,
            name,
            1,
            json!({"type":"transform_subobject","target":{"kind":"vertex","body":"block","vertex":v["id"]},"transform":transform}),
        );
        assert_eq!(change["ok"], true, "{change}");
        let out = at(&read(&mut r, name, 2), "block");
        let selected = out["topologyVertices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == v["id"])
            .unwrap();
        for (i, value) in expected.iter().enumerate() {
            assert!((selected["position"][i].as_f64().unwrap() - value).abs() < 1e-12);
        }
    }
}

/// A genuine GUI sequence: the same box corner is edited, undone, and
/// re-edited in another mode. The abandoned diagonal/second face must never
/// be reused, including after reopening a document with a pending redo.
#[test]
fn warped_vertex_move_undo_rotate_undo_scale_rebranches_with_fresh_topology() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "vertex-branch";
    rpc(&mut r, d, "open", json!({}));
    let mut p = Plane::xy();
    p.origin = tomo_geom::Vec3::new(-3., -2., -1.5);
    let create = json!({"type":"box","id":"house","placement":RigidPlacement::try_from(p).unwrap(),"width":6.,"depth":4.,"height":3.});
    assert_eq!(exec(&mut r, d, 0, create)["revision"], 1);
    let origin = json!({"x":0,"y":0,"z":0});
    let target = json!({"kind":"vertex","body":"house","vertex":"v5"});
    let copy = json!({"type":"extract_subobject","source":target,"output_id":"point","world_displacement":origin});
    assert_eq!(exec(&mut r, d, 1, copy)["revision"], 2);
    assert_eq!(exec(&mut r, d, 2, json!({"type":"undo"}))["revision"], 3);
    let original = at(&read(&mut r, d, 3), "house");
    let faces = |v: &Value| {
        v["triangleFaceIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let original_faces = faces(&original);
    let mut retired = std::collections::BTreeSet::<String>::new();
    for (rev, form) in [
        (
            3,
            json!({"kind":"move","world_displacement":{"x":0,"y":0,"z":0.25}}),
        ),
        (
            5,
            json!({"kind":"rotate_angle","world_pivot":origin,"world_axis":{"x":0,"y":0,"z":1},"radians":5_f64.to_radians()}),
        ),
        (
            7,
            json!({"kind":"scale","world_pivot":origin,"factors":{"x":1.125,"y":1.125,"z":1.125}}),
        ),
    ] {
        let doc = if rev == 7 {
            "vertex-branch-reopened"
        } else {
            d
        };
        if rev == 7 {
            let archive = rpc(&mut r, d, "checkpoint", json!({"expectedRevision":rev}))["result"]
                ["archive"]
                .clone();
            assert_eq!(
                rpc(&mut r, doc, "stage_open", json!({"archive":archive}))["revision"],
                rev
            );
        }
        let edit = json!({"type":"transform_subobject","target":target,"transform":form});
        let reply = exec(&mut r, doc, rev, edit);
        assert_eq!(reply["revision"], rev + 1, "{reply}");
        let changed = at(&read(&mut r, doc, rev + 1), "house");
        assert_ne!(changed, original);
        let derived = faces(&changed)
            .difference(&original_faces)
            .cloned()
            .collect::<std::collections::BTreeSet<_>>();
        assert!(!derived.is_empty());
        assert!(derived.is_disjoint(&retired));
        retired.extend(derived);
        assert_eq!(
            exec(&mut r, doc, rev + 1, json!({"type":"undo"}))["revision"],
            rev + 2
        );
        assert_eq!(at(&read(&mut r, doc, rev + 2), "house"), original);
        if rev == 7 {
            assert_eq!(
                exec(&mut r, doc, rev + 2, json!({"type":"redo"}))["revision"],
                rev + 3
            );
            let checkpoint = rpc(&mut r, doc, "checkpoint", json!({"expectedRevision":rev+3}));
            let cold = rpc(
                &mut r,
                "after-branch",
                "stage_open",
                json!({"archive":checkpoint["result"]["archive"]}),
            );
            assert_eq!(cold["revision"], rev + 3, "{cold}");
            assert_eq!(at(&read(&mut r, "after-branch", rev + 3), "house"), changed);
        }
    }
}
