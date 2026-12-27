use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};

fn plane() -> Plane {
    Plane {
        origin: Vec3::new(13., -4., 7.),
        x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0.6, 0.8),
        normal: Vec3::new(0., -0.8, 0.6),
    }
}

fn point(degrees: f64) -> Vec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    plane().point_at(4. * c, 4. * s)
}

fn call(r: &mut KernelDocumentRegistryV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let input = request.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_TILTED_SPLIT_POINTS_WITNESS").is_some() {
        println!("TILTED_SPLIT_POINTS_WIRE {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(r, doc, json!({"op":"execute","expectedRevision":rev,"command":command}))
}

fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = call(r, doc, json!({"op":"checkpoint","expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}

fn split(points: &[Vec3]) -> Value {
    json!({"type":"replace_exact","edit":{"operation":"split_batch","targets":["rail"],
        "cutters":[],"points":points,"chart":plane(),"output_prefix":"split"}})
}

fn arc(s: &KernelSessionV2, ordinal: usize) -> (Plane, f64, [f64; 2]) {
    let id = EntityIdV2(format!("split:0:{ordinal}"));
    let Some(KernelEntityV2::Curve { curve: Curve3D::Arc { frame, radius, angles }, .. }) = s.entity(&id) else {
        panic!("expected a standalone analytic arc: {id:?}");
    };
    (*frame, *radius, [angles.min, angles.max])
}

fn commit_staged_arcs(
    r: &mut KernelDocumentRegistryV2,
    doc: &str,
    rev: u64,
    pending: &Value,
    before: &str,
) {
    let ids = ["split:0:0", "split:0:1", "split:0:2"];
    assert_eq!(pending["change"]["upserted"], json!(ids));
    assert_eq!(pending["change"]["removed"], json!(["rail"]));
    let lease = &pending["lease"];
    let preview = call(r, doc, json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001,
        "entityIds":ids,"previewLease":lease}));
    assert_eq!(preview["ok"], true, "{preview}");
    let ghosts = preview["result"]["views"].as_array().unwrap();
    assert_eq!(ghosts.len(), ids.len());
    for (id, ghost) in ids.iter().zip(ghosts) {
        assert_eq!(ghost["entityId"], *id);
        assert_eq!(ghost["display"]["status"], "ready");
        assert_eq!(ghost["display"]["representation"], "conic_polyline");
    }
    assert_eq!(checkpoint(r, doc, rev), before);

    let committed = execute(r, doc, rev, json!({"type":"commit_preview","lease":lease}));
    assert_eq!(committed["revision"], rev + 1, "{committed}");
    for (id, ghost) in ids.iter().zip(ghosts) {
        let read = call(r, doc, json!({"op":"read","expectedRevision":rev+1,"chordTolerance":0.001,"entityId":id}));
        assert_eq!(read["ok"], true, "{read}");
        assert_eq!(read["result"]["views"].as_array().unwrap().as_slice(), std::slice::from_ref(ghost));
    }
}

#[test]
fn tilted_arbitrary_phase_arc_split_point_checks_geometry_and_preserves_source_layer() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-arc-points";
    let layer = "00000000-0000-0000-0000-000000000010";
    assert_eq!(call(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":"00000000-0000-0000-0000-000000000011","geometry":{
            "type":"arc","id":"rail","placement":plane(),"radius":4.,
            "angles":{"min":17_f64.to_radians(),"max":133_f64.to_radians()}
    }}}}))["ok"], true);

    let old = checkpoint(&mut r, doc, 2);
    for bad in [point(77.) + plane().normal * 0.01, point(77.) + (point(77.) - plane().origin) * 0.01, point(160.)] {
        assert_eq!(execute(&mut r, doc, 2, split(&[point(77.), bad]))["ok"], false);
        assert_eq!(checkpoint(&mut r, doc, 2), old);
    }

    // This exact input made host libm and Wasm atan2 disagree by one bit
    // in the archived endpoint. Keep the input identical across runtimes.
    let fixed = Vec3::new(11.697727382171374, -1.7307554185616398, 10.025659441917814);
    let request = split(&[fixed, point(77.)]);
    let preview = execute(&mut r, doc, 2, json!({"type":"preview","owner":"split-point","base_revision":2,"edit":request}));
    assert_eq!(preview["ok"], true, "{preview}");
    commit_staged_arcs(&mut r, doc, 2, &preview["result"]["reply"]["output"], &old);
    let archive = checkpoint(&mut r, doc, 3);
    let mut reopened = KernelSessionV2::import_checkpoint_json("tilted-arc-cold", &archive).unwrap();
    assert_eq!(reopened.document_graph().unwrap().objects.len(), 3);
    assert!(reopened.document_graph().unwrap().objects.iter().all(|r| r.layer.0 == layer));
    for (i, expected) in [[17.,77.], [77.,109.], [109.,133.]].into_iter().enumerate() {
        let (frame, radius, bounds) = arc(&reopened, i);
        assert_eq!(frame, plane());
        assert_eq!(radius, 4.);
        if i == 1 {
            assert_eq!(bounds[1].to_bits(), 0x3ffe_7044_4c74_b3c4);
        }
        for (a, b) in bounds.into_iter().zip(expected.map(f64::to_radians)) {
            assert!((a - b).abs() * radius < 1e-9);
        }
    }
    reopened.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert!(reopened.entity(&EntityIdV2("rail".into())).is_some());
    assert!(reopened.entity(&EntityIdV2("split:0:0".into())).is_none());
    assert_eq!(reopened.document_graph().unwrap().objects.len(), 1);
}

#[test]
fn tilted_circle_split_point_keeps_the_wrapped_interval_as_one_arc() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-circle-points";
    assert_eq!(call(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"circle","id":"rail","placement":plane(),"radius":4.}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 1, split(&[point(310.),point(35.)]))["revision"], 2);
    let cold = KernelSessionV2::import_checkpoint_json("tilted-circle-cold", &checkpoint(&mut r, doc, 2)).unwrap();
    for (i, expected) in [[35.,310.], [310.,395.]].into_iter().enumerate() {
        let (frame, radius, bounds) = arc(&cold, i);
        assert_eq!(frame, plane());
        assert_eq!(radius, 4.);
        for (a, b) in bounds.into_iter().zip(expected.map(f64::to_radians)) {
            assert!((a - b).abs() * radius < 1e-9);
        }
    }
    assert!(cold.entity(&EntityIdV2("split:0:2".into())).is_none());
}

#[test]
fn tilted_split_keeps_large_unwrapped_authored_parameters() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-unwrapped-points";
    assert_eq!(call(&mut r, doc, json!({"op":"open"}))["ok"], true);
    let lo = 1e9 + 0.125;
    let cut = 1e9 + 0.375;
    let hi = 1e9 + 1.125;
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"arc","id":"rail","placement":plane(),
        "radius":4.,"angles":{"min":lo,"max":hi}}))["ok"], true);
    let (sin, cos) = f64::sin_cos(cut);
    let picked = plane().point_at(4. * cos, 4. * sin);
    let reply = execute(&mut r, doc, 1, split(&[picked]));
    assert_eq!(reply["ok"], true, "{reply}");
    let cold = KernelSessionV2::import_checkpoint_json(
        "tilted-unwrapped-cold", &checkpoint(&mut r, doc, 2),
    ).unwrap();
    assert_eq!(arc(&cold, 0), (plane(), 4., [lo, cut]));
    assert_eq!(arc(&cold, 1), (plane(), 4., [cut, hi]));
}

fn split_with_knives(knives: &[&str]) -> Value {
    let mut command = split(&[]);
    command["edit"]["cutters"] = json!(knives);
    // The active CPlane need not coincide with the edited curve's support.
    command["edit"]["chart"] = json!({
        "origin":{"x":0.,"y":0.,"z":0.}, "x_axis":{"x":1.,"y":0.,"z":0.},
        "y_axis":{"x":0.,"y":1.,"z":0.}, "normal":{"x":0.,"y":0.,"z":1.}
    });
    command
}

#[test]
fn tilted_arc_finite_line_knife_previews_two_true_roots_and_cold_undo_redo() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-arc-knife";
    let layer = "00000000-0000-0000-0000-000000000010";
    assert_eq!(call(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":"00000000-0000-0000-0000-000000000011","geometry":{
            "type":"arc","id":"rail","placement":plane(),"radius":4.,
            "angles":{"min":17_f64.to_radians(),"max":155_f64.to_radians()}
    }}}}))["ok"], true);

    let at = |x, z| plane().point_at(x, 3.2) + plane().normal * z;
    for (i, (id, start, end)) in [
        ("short", at(-1., 0.), at(1., 0.)),
        ("skew", at(-5., 0.1), at(5., 0.2)),
        ("knife", at(-5., 0.), at(5., 0.))
    ].into_iter().enumerate() {
        assert_eq!(execute(&mut r, doc, i as u64 + 2, json!({"type":"line","id":id,"start":start,"end":end}))["ok"], true);
    }

    let before = checkpoint(&mut r, doc, 5);
    for id in ["short","skew"] {
        assert_eq!(execute(&mut r, doc, 5, split_with_knives(&[id]))["ok"], false);
        assert_eq!(checkpoint(&mut r, doc, 5), before);
    }
    let preview = execute(&mut r, doc, 5, json!({"type":"preview","owner":"split-knives","base_revision":5,
        "edit":split_with_knives(&["short","knife","skew"])}));
    assert_eq!(preview["ok"], true, "{preview}");
    commit_staged_arcs(&mut r, doc, 5, &preview["result"]["reply"]["output"], &before);

    let archive = checkpoint(&mut r, doc, 6);
    let mut cold = KernelSessionV2::import_checkpoint_json("tilted-knife-cold", &archive).unwrap();
    let original = KernelSessionV2::import_checkpoint_json("tilted-knife-source", &before).unwrap();
    let cut = (3.2_f64 / 4.).asin();
    let stops = [17_f64.to_radians(), cut, std::f64::consts::PI - cut, 155_f64.to_radians()];
    for (i, ends) in stops.windows(2).enumerate() {
        let (frame, radius, bounds) = arc(&cold, i);
        assert_eq!(frame, plane());
        assert_eq!(radius, 4.);
        for (a, b) in bounds.into_iter().zip(ends) {
            assert!((a - b).abs() * radius < 1e-9);
        }
    }
    for id in ["short", "skew", "knife"] {
        let id = EntityIdV2(id.into());
        assert_eq!(cold.entity(&id), original.entity(&id));
    }
    assert_eq!(cold.document_graph().unwrap().objects.len(), 3);
    assert!(cold.document_graph().unwrap().objects.iter().all(|o| o.layer.0 == layer));
    let pieces = [arc(&cold, 0), arc(&cold, 1), arc(&cold, 2)];
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(cold.document_graph(), original.document_graph());
    assert_eq!(cold.entity(&EntityIdV2("rail".into())), original.entity(&EntityIdV2("rail".into())));
    assert!(cold.entity(&EntityIdV2("split:0:0".into())).is_none());
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_eq!([arc(&cold, 0), arc(&cold, 1), arc(&cold, 2)], pieces);
}

#[test]
fn tilted_circle_finite_reversed_arc_knives_exclude_unused_roots_and_keep_one_wrapped_piece() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "tilted-circle-arc-knives";
    assert_eq!(call(&mut r, doc, json!({"op":"open"}))["ok"], true);
    assert_eq!(execute(&mut r, doc, 0, json!({"type":"circle","id":"rail","placement":plane(),"radius":4.}))["ok"], true);
    let frame = Plane {
        origin: plane().point_at(4., 0.), x_axis: -plane().x_axis, y_axis: plane().y_axis,
        normal: -plane().normal,
    };
    for (i, (id, min, max)) in [("upper", 400_f64, 440_f64), ("lower", -80_f64, -40_f64)].into_iter().enumerate() {
        assert_eq!(execute(&mut r, doc, i as u64 + 1, json!({"type":"arc","id":id,"placement":frame,"radius":4.,
            "angles":{"min":min.to_radians(),"max":max.to_radians()}}))["ok"], true);
    }
    let before = checkpoint(&mut r, doc, 3);
    // The infinite cutter circles both have two intersections; each authored
    // arc reaches only one, insufficient by itself to divide a closed source.
    assert_eq!(execute(&mut r, doc, 3, split_with_knives(&["upper"]))["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 3), before);
    let reply = execute(&mut r, doc, 3, split_with_knives(&["upper","lower"]));
    assert_eq!(reply["revision"], 4, "{reply}");
    let cold = KernelSessionV2::import_checkpoint_json("tilted-arc-knife-cold", &checkpoint(&mut r, doc, 4)).unwrap();
    for (i, expected) in [[60.,300.], [300.,420.]].into_iter().enumerate() {
        let (frame, radius, bounds) = arc(&cold, i);
        assert_eq!(frame, plane());
        assert_eq!(radius, 4.);
        for (a, b) in bounds.into_iter().zip(expected.map(f64::to_radians)) {
            assert!((a - b).abs() * radius < 1e-9);
        }
    }
    assert!(cold.entity(&EntityIdV2("split:0:2".into())).is_none());
    for id in ["upper", "lower"] {
        assert!(cold.entity(&EntityIdV2(id.into())).is_some());
    }
}
