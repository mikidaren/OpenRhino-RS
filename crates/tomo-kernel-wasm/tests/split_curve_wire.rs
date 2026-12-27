use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};

fn uuid(i: usize) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}

fn call(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let input = req.to_string();
    let reply = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([input, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn execute(cmd: Value, rev: u64) -> Value {
    json!({"op":"execute","expectedRevision":rev,"command":cmd})
}

fn read(rev: u64) -> Value {
    json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001})
}

fn checkpoint(rev: u64) -> Value {
    json!({"op":"checkpoint","expectedRevision":rev})
}

fn archive(reply: &Value) -> &str {
    reply["result"]["archive"].as_str().unwrap()
}

fn doc(kind: &str, edit: Value, rev: u64) -> Value {
    execute(json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}}), rev)
}

fn layer(id: usize, name: &str) -> Value {
    json!({"id":uuid(id),"name":name,"parent":null,"material":null,"color":[0,0,0,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true})
}

#[test]
fn split_authored_line_with_oblique_cutter_previews_fractional_seam_and_keeps_knife() {
    let mut r = KernelDocumentRegistryV2::default();
    let mut rpc = |q| call(&mut r, "split-authored-fractional", q);
    assert_eq!(rpc(json!({"op":"open"}))["ok"], true);
    assert_eq!(rpc(doc("initialize", layer(10,"Walls"), 0))["ok"], true);
    let knife_layer = json!([{"kind":"create","layer":layer(11,"Cutters")}]);
    assert_eq!(rpc(doc("layer", knife_layer, 1))["ok"], true);
    let p = |x,y,z| json!({"x":x,"y":y,"z":z});
    let create = |layer,row,id,start,end,rev| {
        doc("create_on_layer",json!({"layer":uuid(layer),"object_id":uuid(row),
            "geometry":{"type":"line","id":id,"start":start,"end":end}}),rev)
    };
    assert_eq!(rpc(create(10,20,"rail",p(0.,0.,0.),p(4.,0.,0.),2))["ok"], true);
    assert_eq!(rpc(create(11,21,"knife",p(0.,-1.,0.),p(1.,2.,0.),3))["ok"], true);
    let before = rpc(checkpoint(4));
    let before_view = rpc(read(4));
    let original = KernelSessionV2::import_checkpoint_json("split-source", archive(&before)).unwrap();
    let chart = json!({"origin":p(0.,0.,0.),"x_axis":p(1.,0.,0.),"y_axis":p(0.,1.,0.),"normal":p(0.,0.,1.)});
    let output_ids = ["split:0:0","split:0:1"];
    let split = json!({"type":"replace_exact","edit":{
        "operation":"split_batch","targets":["rail"],"cutters":["knife"],"points":[],"chart":chart,"output_prefix":"split"
    }});
    let preview = rpc(execute(json!({"type":"preview","owner":"split","base_revision":4,"edit":split}),4));
    assert_eq!(preview["ok"], true, "{preview}");
    let output = &preview["result"]["reply"]["output"];
    let change = &output["change"];
    assert_eq!(change["removed"],json!(["rail"]));
    assert_eq!(change["upserted"],json!(output_ids));
    assert_eq!(change["document_removed"],json!([uuid(20)]));
    let minted_rows = change["document_upserted"].as_array().unwrap();
    assert_eq!(minted_rows.len(),2);
    assert_ne!(minted_rows[0],minted_rows[1]);
    assert!(minted_rows.iter().all(|row| *row != uuid(20) && *row != uuid(21)));
    let lease = &output["lease"];
    let staged = |ids| json!({"op":"read","expectedRevision":4,"chordTolerance":0.001,
        "entityIds":ids,"previewLease":lease});
    let ghost = rpc(staged(json!(output_ids)));
    let previews = ghost["result"]["views"].as_array().unwrap();
    assert_eq!(previews.len(), 2);
    assert!(previews.iter().all(|v| v["display"]["kind"]=="curve" && v["display"]["status"]=="ready"), "{ghost}");
    assert!(ghost["result"].get("documentGraph").is_none());
    assert_eq!(rpc(staged(json!([output_ids[0],"knife"])))["ok"],false);
    assert_eq!(rpc(checkpoint(4)), before);

    assert_eq!(rpc(execute(json!({"type":"cancel_preview","lease":lease}),4))["ok"], true);
    assert_eq!(rpc(execute(json!({"type":"commit_preview","lease":lease}),4))["error"]["code"],"stalePreview");
    assert_eq!(rpc(checkpoint(4)), before);
    let commit = rpc(execute(split,4));
    assert_eq!(commit["revision"], 5, "{commit}");
    assert_eq!(commit["result"]["reply"]["output"]["change"], *change);
    let after = rpc(read(5));
    let visible = after["result"]["views"].as_array().unwrap();
    assert_eq!(visible.len(),3);
    assert!(previews.iter().all(|v|visible.contains(v)));
    let rows = after["result"]["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(),3);
    for id in output_ids {
        let row = rows.iter().find(|row| row["entityId"] == id).unwrap();
        assert!(minted_rows.contains(&row["id"]));
        assert_eq!(row["layer"],uuid(10));
    }
    let row = |v: &Value| v["result"]["documentGraph"]["objects"].as_array().unwrap().iter()
        .find(|row| row["entityId"]=="knife").unwrap().clone();
    assert_eq!(row(&after),row(&before_view));
    let saved = rpc(checkpoint(5));
    let restored = KernelSessionV2::import_checkpoint_json("restored-split", archive(&saved)).unwrap();
    let Some(KernelEntityV2::Curve { curve: Curve3D::Line { start, end: seam }, .. }) =
        restored.entity(&EntityIdV2(output_ids[0].into())) else { panic!("expected first native line") };
    let Some(KernelEntityV2::Curve { curve: Curve3D::Line { start: same, end }, .. }) =
        restored.entity(&EntityIdV2(output_ids[1].into())) else { panic!("expected second native line") };
    assert_eq!(json!(start),p(0.,0.,0.));
    assert_eq!(json!(end),p(4.,0.,0.));
    assert_eq!(seam,same);
    assert!((seam.x - 1./3.).abs() < 1e-12 && seam.y == 0. && seam.z == 0.);
    assert_eq!(original.entity(&EntityIdV2("knife".into())),restored.entity(&EntityIdV2("knife".into())));
    let cold = "split-authored-fractional-cold";
    assert_eq!(call(&mut r,cold,json!({"op":"stage_open","archive":archive(&saved)}))["ok"],true);
    assert_eq!(call(&mut r,cold,execute(json!({"type":"undo"}),5))["ok"],true);
    let undo = call(&mut r,cold,read(6));
    assert_eq!(undo["result"]["views"],before_view["result"]["views"]);
    assert_eq!(undo["result"]["documentGraph"],before_view["result"]["documentGraph"]);
    assert_eq!(call(&mut r,cold,execute(json!({"type":"redo"}),6))["ok"],true);
    let redo = call(&mut r,cold,read(7));
    assert_eq!(redo["result"]["views"],after["result"]["views"]);
    assert_eq!(redo["result"]["documentGraph"],after["result"]["documentGraph"]);
}
