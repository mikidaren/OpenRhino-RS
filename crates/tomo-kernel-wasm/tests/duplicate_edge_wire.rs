use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D, RigidPlacement,
};

fn call(reg: &mut KernelDocumentRegistryV2, doc: &str, mut raw: Value) -> Value {
    raw["protocolVersion"] = json!(2);
    raw["documentId"] = json!(doc);
    let input = raw.to_string();
    let reply = run_session_command_v2(reg, &input);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([input, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

#[test]
fn duplicate_authored_brep_edges_preserves_exact_supports_placement_and_history() {
    let layer = "00000000-0000-0000-0000-000000000020";
    let object = "00000000-0000-0000-0000-000000000021";
    let frame = Plane::from_origin_normal(Vec3::new(14., -2., 8.), Vec3::new(2., -1., 3.).normalize());
    let placement = RigidPlacement::try_from(frame).unwrap();
    for kind in ["box", "cylinder"] {
        let doc = format!("duplicate-{kind}");
        let mut reg = KernelDocumentRegistryV2::default();
        let mut rpc = |raw| call(&mut reg, &doc, raw);
        assert_eq!(rpc(json!({"op":"open"}))["ok"], true);
        let native = if kind == "box" {
            json!({"type":"box","id":"source","placement":placement,"width":4.,"depth":5.,"height":2.})
        } else {
            json!({"type":"cylinder","id":"source","placement":placement,"radius":2.,"height":3.})
        };
        let layer_result = rpc(json!({"op":"execute","expectedRevision":0,"command":{
            "type":"document_edit","edit":{"kind":"initialize","edit":{
               "id":layer,"name":"Extracted edges","parent":null,"material":null,"color":[1,2,3,0],
               "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
            }}
        }}));
        assert_eq!(layer_result["ok"], true, "{layer_result}");
        let created = rpc(json!({"op":"execute","expectedRevision":1,"command":{
            "type":"document_edit","edit":{"kind":"create_on_layer","edit":{
                "layer":layer,"object_id":"00000000-0000-0000-0000-000000000022","geometry":native
            }}
        }}));
        assert_eq!(created["ok"], true, "{created}");
        let saved = rpc(json!({"op":"checkpoint","expectedRevision":2}));
        let state = KernelSessionV2::import_checkpoint_json("source", saved["result"]["archive"].as_str().unwrap()).unwrap();
        let Some(KernelEntityV2::Body { body }) = state.entity(&EntityIdV2("source".into())) else { panic!("missing source") };
        let original = body.clone();
        let edge = body.edges.iter().find(|edge| match edge.curve {
            Curve3D::Line { .. } => kind == "box",
            Curve3D::Circle { .. } => kind == "cylinder",
            _ => false,
        }).unwrap();
        let req = |edge| json!({"op":"prepare_surface_feature","expectedRevision":2,"feature":{
            "type":"dup_edge","bodyId":"copy","source":"source","edgeId":edge
        }});
        assert_eq!(rpc(req(json!("missing")))["error"]["code"], "surfaceFeatureRejected");
        let prepared = rpc(req(json!(edge.id)));
        assert_eq!(prepared["ok"], true, "{prepared}");
        assert_eq!(prepared["revision"], 2);
        assert_eq!(rpc(json!({"op":"checkpoint","expectedRevision":2})), saved);
        let command = &prepared["result"]["command"];
        assert_eq!(command["id"], "copy");
        assert_eq!(command["type"], if kind == "box" { "line" } else { "circle" });
        let committed = rpc(json!({"op":"execute","expectedRevision":2,"command":{
            "type":"document_edit","edit":{"kind":"create_on_layer","edit":{"layer":layer,"object_id":object,"geometry":command}}
        }}));
        assert_eq!(committed["ok"], true, "{committed}");
        let read = rpc(json!({"op":"read","expectedRevision":3,"chordTolerance":0.001}));
        let result = &read["result"];
        let objects = result["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(objects.len(), 2);
        let copied = objects.iter().find(|row| row["entityId"] == "copy").unwrap();
        assert_eq!(copied["layer"], layer);
        assert_eq!(copied["id"], object);
        let view = result["views"].as_array().unwrap().iter().find(|v|v["entityId"]=="copy").unwrap();
        assert_eq!(view["display"]["status"], "ready");
        let cp = rpc(json!({"op":"checkpoint","expectedRevision":3}));
        let archive = cp["result"]["archive"].as_str().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("reopened",archive).unwrap();
        let Some(KernelEntityV2::Body { body: reopened }) = cold.entity(&EntityIdV2("source".into())) else { panic!("lost source") };
        assert_eq!(reopened, &original);
        let Some(KernelEntityV2::Curve { curve, .. }) = cold.entity(&EntityIdV2("copy".into())) else { panic!("lost duplicated curve") };
        match (&edge.curve, curve) {
            (Curve3D::Line { start: a, end: b }, Curve3D::Line { start, end }) => {
                assert!(start.distance(placement.world_point(a.lerp(*b, edge.domain.min)).unwrap()) < 1e-10);
                assert!(end.distance(placement.world_point(a.lerp(*b, edge.domain.max)).unwrap()) < 1e-10);
            }
            (Curve3D::Circle { frame, radius: r }, Curve3D::Circle { frame: f, radius }) => {
                assert_eq!(radius, r);
                assert!(f.origin.distance(placement.world_point(frame.origin).unwrap()) < 1e-10);
                assert!(f.normal.distance(placement.world_vector(frame.normal).unwrap()) < 1e-10);
            }
            _ => panic!("duplicated edge lost its native support"),
        }
        let cold_doc = format!("{doc}-reopened");
        assert_eq!(call(&mut reg, &cold_doc, json!({"op":"stage_open","archive":archive}))["ok"],true);
        let undone = call(&mut reg, &cold_doc, json!({"op":"execute","expectedRevision":3,"command":{"type":"undo"}}));
        assert_eq!(undone["ok"],true,"{undone}");
        let undone_read = call(&mut reg, &cold_doc, json!({"op":"read","expectedRevision":4,"chordTolerance":0.001}));
        assert!(!undone_read["result"]["views"].as_array().unwrap().iter().any(|v| v["entityId"]=="copy"));
        let redone = call(&mut reg, &cold_doc, json!({"op":"execute","expectedRevision":4,"command":{"type":"redo"}}));
        assert_eq!(redone["ok"],true,"{redone}");
        let redone_read = call(&mut reg, &cold_doc, json!({"op":"read","expectedRevision":5,"chordTolerance":0.001}));
        assert_eq!(redone_read["result"]["views"], result["views"]);
        assert_eq!(redone_read["result"]["documentGraph"], result["documentGraph"]);
    }
}

#[test]
fn duplicate_does_not_silently_round_a_body_local_edge_at_a_distant_origin() {
    let x = 2_f64.powi(53);
    let placement = RigidPlacement::try_from(Plane { origin: Vec3::new(x,0.,0.), ..Plane::xy() }).unwrap();
    for width in [3.,4.] {
        let doc = format!("duplicate-distant-{width}");
        let mut reg = KernelDocumentRegistryV2::default();
        let mut rpc = |raw| call(&mut reg, &doc, raw);
        assert_eq!(rpc(json!({"op":"open"}))["ok"],true);
        let native = rpc(json!({"op":"execute","expectedRevision":0,"command":{
            "type":"box","id":"source","placement":placement,"width":width,"depth":5.,"height":2.
        }}));
        assert_eq!(native["ok"],true,"{native}");
        let frozen = rpc(json!({"op":"checkpoint","expectedRevision":1}));
        let state = KernelSessionV2::import_checkpoint_json("source", frozen["result"]["archive"].as_str().unwrap()).unwrap();
        let Some(KernelEntityV2::Body { body }) = state.entity(&EntityIdV2("source".into())) else {
            panic!("missing source");
        };
        let width_edge = body.edges.iter().find(|e| matches!(e.curve, Curve3D::Line { start, end } if
            (start.lerp(end,e.domain.min).x - start.lerp(end,e.domain.max).x).abs() == width)).unwrap();
        let dup = rpc(json!({"op":"prepare_surface_feature","expectedRevision":1,"feature":{
            "type":"dup_edge","bodyId":"out","source":"source","edgeId":width_edge.id
        }}));
        assert_eq!(rpc(json!({"op":"checkpoint","expectedRevision":1})), frozen);
        if width == 3. {
            assert_eq!(dup["error"]["code"],"surfaceFeatureRejected","{dup}");
        } else {
            assert_eq!(dup["ok"],true,"{dup}");
            let command = &dup["result"]["command"];
            let a = command["start"]["x"].as_f64().unwrap();
            let b = command["end"]["x"].as_f64().unwrap();
            assert_eq!((a-b).abs(),width);
            let done = rpc(json!({"op":"execute","expectedRevision":1,"command":command}));
            assert_eq!(done["ok"],true,"{done}");
            let view = rpc(json!({"op":"read","expectedRevision":2,"entityId":"out","chordTolerance":0.01}));
            assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
        }
    }
}
