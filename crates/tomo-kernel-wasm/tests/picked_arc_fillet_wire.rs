//! Picked circular fillets use the same authored corner transaction and cold replay.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};
use std::f64::consts::{FRAC_PI_2, PI};

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, op: &str, args: Value) -> Value {
    let mut req = json!({"protocolVersion":2,"documentId":doc,"op":op});
    req.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    let raw = req.to_string();
    let reply = run_session_command_v2(r, &raw);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([raw, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}
fn exec(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, cmd: Value) -> Value {
    rpc(r, doc, "execute", json!({"expectedRevision":rev,"command":cmd}))
}
fn archive(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    rpc(r, doc, "checkpoint", json!({"expectedRevision":rev}))["result"]["archive"]
        .as_str().unwrap().to_owned()
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    rpc(r, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
}
fn doc(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}
fn uid(n: u64) -> String {
    format!("00000000-0000-0000-0000-{n:012x}")
}
fn arc(id: &str, frame: Plane, min: f64, max: f64) -> Value {
    json!({"type":"arc","id":id,"placement":frame,"radius":4.,"angles":{"min":min,"max":max}})
}
fn curve(s: &KernelSessionV2, id: &str) -> Curve3D {
    let Some(KernelEntityV2::Curve { curve, .. }) = s.entity(&EntityIdV2(id.into())) else {
        panic!("missing native curve {id}")
    };
    curve.clone()
}
fn end(curve: &Curve3D, last: bool) -> (Vec3, Vec3) {
    match *curve {
        Curve3D::Line { start, end } => (if last { end } else { start }, (end - start).normalize()),
        Curve3D::Arc { frame, radius, angles } => {
            let (s, c) = if last { angles.max } else { angles.min }.sin_cos();
            (frame.point_at(radius * c, radius * s), frame.y_axis * c - frame.x_axis * s)
        }
        _ => panic!("expected analytic curves"),
    }
}

#[test]
fn retained_conic_picks_create_tangent_authored_connector_and_cold_undo() {
    for (name, both_arcs, rational_rotation) in [("line-arc", false, false), ("arc-arc", true, false),
        ("line-arc-bearing", false, true), ("arc-arc-bearing", true, true)] {
        let mut r = KernelDocumentRegistryV2::default();
        let layer = uid(10);
        let basis = if rational_rotation {
            // This noncardinal frame exposes a one-ULP host atan2 difference
            // without changing the finite tangent construction.
            let a = 1.0 / 32.0; let b = 1.0 / 93.0;
            let ca = (1.0-a*a)/(1.0+a*a); let sa=2.0*a/(1.0+a*a);
            let cb = (1.0-b*b)/(1.0+b*b); let sb=2.0*b/(1.0+b*b);
            Plane { origin: Vec3::new(12., -7., 5.), x_axis: Vec3::new(ca,sa,0.),
                y_axis: Vec3::new(-sa*cb,ca*cb,sb), normal: Vec3::new(sa*sb,-ca*sb,cb) }
        } else {
            Plane { origin: Vec3::new(12., -7., 5.), x_axis: Vec3::new(0.6, 0.8, 0.),
                y_axis: Vec3::new(-0.48, 0.36, 0.8), normal: Vec3::new(0.64, -0.48, 0.6) }
        };
        let a_frame = Plane { origin: basis.point_at(-3., 0.), ..basis };
        let b_frame = Plane { origin: basis.point_at(4., 0.), ..basis };
        let (a, pick_a) = if both_arcs {
            (arc("a", a_frame, 0., FRAC_PI_2), a_frame.point_at(0., 4.))
        } else {
            (json!({"type":"line","id":"a","start":basis.point_at(-8.,0.),"end":basis.origin}),
             basis.point_at(-4., 0.))
        };
        assert_eq!(rpc(&mut r, name, "open", json!({}))["revision"], 0);
        let setup = doc("initialize", json!({"id":layer,"name":"Curves","parent":null,
            "material":null,"color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
            "visible":true,"locked":false,"expanded":true}));
        assert_eq!(exec(&mut r, name, 0, setup)["revision"], 1);
        for (rev, geometry) in [(1, a), (2, arc("b", b_frame, FRAC_PI_2, PI))] {
            let row = doc("create_on_layer", json!({"object_id":uid(rev),"layer":layer,"geometry":geometry}));
            let result = exec(&mut r, name, rev, row);
            assert_eq!(result["revision"], rev + 1, "{result}");
        }
        let before = archive(&mut r, name, 3);
        let before_read = read(&mut r, name, 3);
        let before_scene = KernelSessionV2::import_checkpoint_json("original", &before).unwrap();
        let operation = json!({"operation":"fillet_2d_directed","incoming":"a","outgoing":"b",
            "connector":"round","chart":basis,"extend":false,"radius":1.});
        let rejected = exec(&mut r, name, 3, json!({"type":"curve_edit","edits":[operation]}));
        assert_eq!(rejected["ok"], false);
        assert_eq!(archive(&mut r, name, 3), before);

        let mut picked = operation;
        picked["retained_picks"] = json!([pick_a, b_frame.point_at(0., 4.)]);
        let edit = json!({"type":"curve_edit","edits":[picked]});
        let preview = exec(&mut r, name, 3, json!({"type":"preview","owner":"user","base_revision":3,"edit":edit}));
        assert_eq!(preview["ok"], true, "{preview}");
        let lease = &preview["result"]["reply"]["output"]["lease"];
        let visible = rpc(&mut r, name, "read", json!({"expectedRevision":3,"previewLease":lease,
            "entityIds":["a","b","round"],"chordTolerance":0.001}));
        assert_eq!(visible["ok"], true, "{visible}");
        assert_eq!(visible["result"]["views"].as_array().unwrap().len(), 3);
        assert_eq!(archive(&mut r, name, 3), before);
        let commit = exec(&mut r, name, 3, json!({"type":"commit_preview","lease":lease}));
        assert_eq!(commit["revision"], 4, "{commit}");

        let saved = archive(&mut r, name, 4);
        let cold = format!("{name}-cold");
        let opened = rpc(&mut r, &cold, "stage_open", json!({"archive":saved}));
        assert_eq!(opened["revision"], 4, "{opened}");
        assert_eq!(archive(&mut r, &cold, 4), saved);
        let after_read = read(&mut r, &cold, 4);
        let rows = after_read["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r["layer"] == layer));

        let mut scene = KernelSessionV2::import_checkpoint_json("history", &saved).unwrap();
        let a = curve(&scene, "a");
        let b = curve(&scene, "b");
        let round = curve(&scene, "round");
        let (p, t) = end(&a, !both_arcs);
        let (q, u) = end(&b, true);
        let (p_fillet, t_fillet) = end(&round, false);
        let (q_fillet, u_fillet) = end(&round, true);
        assert!(p.distance(p_fillet) <= 1e-9 && q.distance(q_fillet) <= 1e-9);
        assert!((if both_arcs { -t } else { t }).distance(t_fillet) <= 1e-9);
        assert!((-u).distance(u_fillet) <= 1e-9);
        assert!(matches!(b, Curve3D::Arc { frame, radius:4., .. } if frame == b_frame));
        assert!(matches!(round, Curve3D::Arc { radius:1., .. }));

        use tomo_nurbs::brep::v2::command::KernelCommandV2;
        scene.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&scene, "a"), curve(&before_scene, "a"));
        assert_eq!(curve(&scene, "b"), curve(&before_scene, "b"));
        assert!(scene.entity(&EntityIdV2("round".into())).is_none());
        assert_eq!(exec(&mut r, &cold, 4, json!({"type":"undo"}))["revision"], 5);
        assert_eq!(read(&mut r, &cold, 5)["documentGraph"], before_read["documentGraph"]);
        assert_eq!(exec(&mut r, &cold, 5, json!({"type":"redo"}))["revision"], 6);
        assert_eq!(read(&mut r, &cold, 6)["documentGraph"], after_read["documentGraph"]);
    }
}
