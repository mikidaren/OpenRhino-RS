use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2,
};

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let input = req.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_SPATIAL_DIVIDE_WITNESS").is_some() {
        println!("SPATIAL_DIVIDE_WIRE {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    rpc(r,doc,json!({"op":"execute","expectedRevision":rev,"command":command}))
}

fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = rpc(r,doc,json!({"op":"checkpoint","expectedRevision":rev}));
    assert_eq!(reply["ok"],true,"{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}

#[test]
fn divide_unwrapped_arc_and_translated_circle_stages_real_nodes_once() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "spatial-divide-conics";
    let tilted = Plane {
        origin: Vec3::new(13., -4., 7.),
        x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0.6, 0.8),
        normal: Vec3::new(0., -0.8, 0.6),
    };
    let x = 2_000_000.;
    let far = 2_f64.powi(53);
    let at_x = |x| Plane { origin:Vec3::new(x,0.,0.), ..Plane::xy() };
    let lo = std::f64::consts::TAU + 1.;
    let layer = "00000000-0000-0000-0000-000000000010";
    assert_eq!(rpc(&mut r,doc,json!({"op":"open"}))["ok"],true);
    assert_eq!(execute(&mut r,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    }}}))["ok"],true);
    assert_eq!(execute(&mut r,doc,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":"00000000-0000-0000-0000-000000000011",
        "geometry":{"type":"arc","id":"unwrapped","placement":tilted,"radius":4.,"angles":{"min":lo,"max":lo+1.}}
    }}}))["ok"],true);
    for (i, (name, center, radius)) in [("translated",x,4.),("far",far,3.)].into_iter().enumerate() {
        assert_eq!(execute(&mut r,doc,2+i as u64,json!({"type":"circle","id":name,
            "placement":at_x(center),"radius":radius}))["ok"],true);
    }
    let before = checkpoint(&mut r,doc,4);
    let original = KernelSessionV2::import_checkpoint_json("spatial-divide-before",&before).unwrap();
    let divide = |sources: &[&str]| json!({"type":"divide_curve","sources":sources,"output_prefix":"p",
        "division":{"mode":"count","segments":4},"mark_ends":true});

    let bad = execute(&mut r,doc,4,json!({"type":"preview","owner":"divide-conics","base_revision":4,
        "edit":divide(&["unwrapped","far"])}));
    assert_eq!(bad["ok"],false,"{bad}");
    assert!(bad["error"]["message"].as_str().unwrap().contains("circular station cannot be represented"),"{bad}");
    assert_eq!(checkpoint(&mut r,doc,4),before);

    let preview = execute(&mut r,doc,4,json!({"type":"preview","owner":"divide-conics","base_revision":4,
        "edit":divide(&["unwrapped","translated"])}));
    assert_eq!(preview["ok"],true,"{preview}");
    let out = &preview["result"]["reply"]["output"];
    let ids: Vec<_> = (1..=9).map(|i| format!("p:{i}")).collect();
    assert_eq!(out["change"]["upserted"],json!(ids));
    assert_eq!(out["change"]["removed"],json!([]));
    let display = rpc(&mut r,doc,json!({"op":"read","expectedRevision":4,"chordTolerance":0.001,
        "entityIds":ids,"previewLease":out["lease"]}));
    assert_eq!(display["ok"],true,"{display}");
    let ghosts = display["result"]["views"].as_array().unwrap();
    assert_eq!(ghosts.len(),ids.len());
    assert_eq!(checkpoint(&mut r,doc,4),before);
    assert_eq!(execute(&mut r,doc,4,json!({"type":"commit_preview","lease":out["lease"]}))["revision"],5);

    let saved = checkpoint(&mut r,doc,5);
    let check = |s: &KernelSessionV2| {
        for (i, (id, ghost)) in ids.iter().zip(ghosts).enumerate() {
            let Some(KernelEntityV2::Point{point,..}) = s.entity(&EntityIdV2(id.clone()))
                else { panic!("missing exact station {id}") };
            assert_eq!(ghost["entityId"],id.as_str());
            assert_eq!(ghost["display"]["point"],json!(point));
            let expected = if i < 5 {
                let a = lo + i as f64 * 0.25;
                tilted.point_at(4.*a.cos(),4.*a.sin())
            } else {
                [Vec3::new(x+4.,0.,0.),Vec3::new(x,4.,0.),
                 Vec3::new(x-4.,0.,0.),Vec3::new(x,-4.,0.)][i-5]
            };
            assert!(point.distance(expected) <= 1e-9, "{point:?} != {expected:?}");
        }
        assert!(s.entity(&EntityIdV2("p:10".into())).is_none());
        assert_eq!(s.document_graph(),original.document_graph());
        for id in ["unwrapped","translated","far"] {
            let id = EntityIdV2(id.into());
            assert_eq!(s.entity(&id),original.entity(&id));
        }
    };
    let mut cold = KernelSessionV2::import_checkpoint_json("spatial-divide-cold",&saved).unwrap();
    check(&cold);
    cold.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    for id in &ids { assert!(cold.entity(&EntityIdV2(id.clone())).is_none()); }
    assert_eq!(cold.document_graph(),original.document_graph());
    cold.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    check(&cold);
}
