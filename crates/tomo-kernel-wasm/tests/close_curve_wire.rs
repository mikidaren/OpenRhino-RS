use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D},
    NurbsCurve,
};

const LAYER: &str = "00000000-0000-0000-0000-000000000010";
const ROW: &str = "00000000-0000-0000-0000-000000000011";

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

fn checkpoint(rev: u64) -> Value {
    json!({"op":"checkpoint","expectedRevision":rev})
}

fn archive(reply: &Value) -> &str {
    reply["result"]["archive"].as_str().unwrap()
}

fn read(rev: u64) -> Value {
    json!({"op":"read","expectedRevision":rev,"chordTolerance":0.01})
}

fn curve<'a>(session: &'a KernelSessionV2, id: &str) -> &'a NurbsCurve {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        session.entity(&EntityIdV2(id.into()))
    else {
        panic!("expected one native NURBS curve: {id}");
    };
    curve
}

#[test]
fn close_authored_curves_preview_and_preserve_the_source_locus() {
    for doc in ["close-authored-rational-cubic", "close-authored-interpolated-cubic",
        "close-authored-unclamped-cubic", "close-authored-4097-pole-curve"] {
        let mut r = KernelDocumentRegistryV2::default();
        let mut rpc = |q| call(&mut r, doc, q);
        assert_eq!(rpc(json!({"op":"open"}))["ok"], true);
        let graph = rpc(execute(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":LAYER,"name":"Current layer","parent":null,"material":null,"color":[0,0,0,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
        }}}),0));
        assert_eq!(graph["ok"], true, "{graph}");
        let geometry = if doc.contains("interpolated") {
            let p = |x,y,z| json!({"x":x,"y":y,"z":z});
            let fitting = rpc(json!({"op":"prepare_surface_feature","expectedRevision":1,"feature":{
                "type":"curve_points","bodyId":"original","mode":"interpolate","closed":false,
                "points":[p(0.,0.,5.),p(4.,0.,3.),p(7.,4.,6.),p(7.,8.,8.),p(4.,9.,6.),p(2.,7.,1.)]
            }}));
            assert_eq!(fitting["ok"], true, "{fitting}");
            fitting["result"]["command"].clone()
        } else if doc.contains("4097") {
            let controls=(0..=4096).map(|i|[f64::from(i)/16.,f64::from(i%2),0.,1.])
                .collect::<Vec<_>>();
            let mut knots=vec![0.];
            knots.extend((0..=4096).map(|i|f64::from(i)/4096.));
            knots.push(1.);
            json!({"type":"nurbs_curve","id":"original","degree":1,"knots":knots,"controls":controls,"closed":false})
        } else {
            let knots=if doc.contains("unclamped") {[-2.,-1.,-0.25,0.,0.125,0.625,1.,1.25,2.,3.]}
                else {[0.,0.,0.,0.,0.125,0.625,1.,1.,1.,1.]};
            json!({"type":"nurbs_curve","id":"original","degree":3,"knots":knots,
                "controls":[[0.,0.,4.,1.5],[2.,-1.,5.,0.75],[4.,0.,6.,1.75],[8.,4.,3.,0.875],[7.,8.,3.,1.],[2.,9.,5.,1.25]],
                "closed":false})
        };
        let made = rpc(execute(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":LAYER,"object_id":ROW,"geometry":geometry
        }}}),1));
        assert_eq!(made["ok"], true, "{made}");
        let before = rpc(checkpoint(2));
        let source = KernelSessionV2::import_checkpoint_json("curve-before", archive(&before)).unwrap();
        let original = curve(&source, "original");
        let command = json!({"type":"replace_exact","edit":{
            "operation":"close_curve","sources":["original"],"output_prefix":"closed"
        }});
        let staged = rpc(execute(json!({"type":"preview","owner":"closure","base_revision":2,"edit":command}),2));
        assert_eq!(staged["ok"], true, "{staged}");
        let output = &staged["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"], json!(["closed:1"]));
        assert_eq!(output["change"]["removed"], json!(["original"]));
        assert_eq!(output["change"]["document_removed"], json!([ROW]));
        let authored = output["change"]["document_upserted"].as_array().unwrap();
        assert_eq!(authored.len(), 1);
        assert_ne!(authored[0], ROW);
        let replacement_row = authored[0].as_str().unwrap();
        let lease = &output["lease"];
        let ghost = rpc(json!({"op":"read","expectedRevision":2,"entityIds":["closed:1"],
            "previewLease":lease,"chordTolerance":0.01}));
        assert_eq!(ghost["result"]["views"][0]["display"]["status"], "ready", "{ghost}");
        assert!(ghost["result"].get("documentGraph").is_none());
        assert_eq!(rpc(checkpoint(2)), before);

        // Match the desktop peek/retire/execute flow; the preview never owns
        // any committed identity, and the submitted desktop command is one edit.
        let retire = rpc(execute(json!({"type":"cancel_preview","lease":lease}),2));
        assert_eq!(retire["ok"], true, "{retire}");
        let done = rpc(execute(command,2));
        assert_eq!(done["revision"], 3, "{done}");
        let displayed = rpc(read(3));
        assert_eq!(displayed["result"]["views"], ghost["result"]["views"]);
        let rows = displayed["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], replacement_row);
        assert_eq!(rows[0]["layer"], LAYER);
        assert_eq!(rows[0]["entityId"], "closed:1");
        let after = rpc(checkpoint(3));
        let cold = KernelSessionV2::import_checkpoint_json("curve-after", archive(&after)).unwrap();
        let closed = curve(&cold, "closed:1");
        assert!(cold.entity(&EntityIdV2("original".into())).is_none());
        assert!(closed.closed);
        assert_eq!(closed.degree, original.degree);
        if doc.contains("unclamped") {
            assert_eq!(closed.knots[..=closed.degree],[0.;4]);
            assert_ne!(closed.control_points[0].pos,original.control_points[0].pos);
            for i in 0..=100 {
                let u=f64::from(i)/100.;
                assert!(original.evaluate(u).distance(closed.evaluate(u))<1e-9);
            }
        } else {
            assert_eq!(original.control_points, &closed.control_points[..original.control_points.len()]);
            assert_eq!(&original.knots[..original.knots.len()-1], &closed.knots[..original.knots.len()-1]);
            for i in 0..=100 {
                let u=f64::from(i)/100.;
                assert_eq!(original.evaluate(u),closed.evaluate(u));
            }
        }
        assert_eq!(closed.evaluate(0.), closed.evaluate(2.));
        let end=closed.evaluate(1.);
        let chord=closed.evaluate(0.)-end;
        assert!(end.distance(original.evaluate(1.))<1e-9);
        for i in 1..100 {
            let delta = closed.evaluate(1. + f64::from(i)/100.) - end;
            assert!(delta.cross(chord).length() < 1e-12);
            assert!(delta.dot(chord) > 0. && delta.dot(chord) < chord.dot(chord));
        }

        let reopened = format!("{doc}-reopened");
        assert_eq!(call(&mut r,&reopened,json!({"op":"stage_open","archive":archive(&after)}))["ok"], true);
        assert_eq!(call(&mut r,&reopened,execute(json!({"type":"undo"}),3))["ok"], true);
        let restored = call(&mut r,&reopened,checkpoint(4));
        let restored = KernelSessionV2::import_checkpoint_json("curve-undo", archive(&restored)).unwrap();
        assert_eq!(curve(&restored, "original"), original);
        assert_eq!(restored.document_graph(), source.document_graph());
        assert!(restored.entity(&EntityIdV2("closed:1".into())).is_none());
        assert_eq!(call(&mut r,&reopened,execute(json!({"type":"redo"}),4))["ok"], true);
        let redo = call(&mut r,&reopened,read(5));
        assert_eq!(redo["result"]["views"], displayed["result"]["views"]);
        assert_eq!(redo["result"]["documentGraph"], displayed["result"]["documentGraph"]);
    }
}
