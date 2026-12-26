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
    assert_eq!(checkpoint(&mut r, doc, 2), old);
    let pending = &preview["result"]["reply"]["output"];
    assert_eq!(pending["change"]["upserted"], json!(["split:0:0","split:0:1","split:0:2"]));
    assert_eq!(pending["change"]["removed"], json!(["rail"]));
    let reply = execute(&mut r, doc, 2, json!({"type":"commit_preview","lease":pending["lease"]}));
    assert_eq!(reply["revision"], 3, "{reply}");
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
