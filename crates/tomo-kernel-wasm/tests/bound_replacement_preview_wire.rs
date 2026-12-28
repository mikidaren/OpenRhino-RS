//! Authored replacements preview with their native graph receipt, then
//! publish exactly the immutable staged candidate.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D},
    NurbsCurve,
};

const LAYER: &str = "00000000-0000-0000-0000-000000000001";
const A: &str = "00000000-0000-0000-0000-000000000002";
const B: &str = "00000000-0000-0000-0000-000000000003";
const KEEP: &str = "00000000-0000-0000-0000-000000000004";

fn pt(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn read(rev: u64) -> Value {
    json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001})
}

fn checkpoint(rev: u64) -> Value {
    json!({"op":"checkpoint","expectedRevision":rev})
}

fn execute(rev: u64, command: Value) -> Value {
    json!({"op":"execute","expectedRevision":rev,"command":command})
}

fn document(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}

fn wire(reg: &mut KernelDocumentRegistryV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let input = request.to_string();
    let raw = run_session_command_v2(reg, &input);
    if std::env::var_os("TOMO_BOUND_REPLACEMENT_WIRE").is_some() {
        println!("BOUND_REPLACEMENT_WIRE {}", json!([input, raw]));
    }
    serde_json::from_str(&raw).unwrap()
}

fn spline<'a>(session: &'a KernelSessionV2, id: &str) -> &'a NurbsCurve {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        session.entity(&EntityIdV2(id.into()))
    else { panic!("missing exact spline {id}") };
    curve
}

fn line(id: &str, start: Vec3, end: Vec3) -> Value {
    json!({"type":"line","id":id,"start":start,"end":end})
}

fn preview_and_commit(
    doc: &str,
    a: Value,
    b: Value,
    edit: Value,
    outputs: &[&str],
    display_kind: &str,
) -> KernelSessionV2 {
    let mut reg = KernelDocumentRegistryV2::default();
    let mut rpc = |request| {
        let reply = wire(&mut reg, doc, request);
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    };
    rpc(json!({"op":"open"}));
    rpc(execute(0, document("initialize", json!({
        "id":LAYER,"name":"Walls","parent":null,"material":null,
        "color":[12,23,34,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true
    }))));
    for (i, (id, geometry)) in [(A, a), (B, b), (KEEP, line("keep", pt(0.,-5.,0.), pt(2.,-5.,0.)))]
        .into_iter().enumerate()
    {
        rpc(execute(i as u64 + 1, document("create_on_layer", json!({
            "object_id":id,"layer":LAYER,"geometry":geometry
        }))));
    }

    let rev = 4;
    let before = rpc(read(rev))["result"].clone();
    let original = rpc(checkpoint(rev));
    let command = execute(rev, json!({
        "type":"preview","owner":"test-bound-replacement","base_revision":rev,
        "edit":{"type":"replace_exact","edit":edit}
    }));
    let first = rpc(command.clone())["result"]["reply"]["output"].clone();
    let receipt = &first["change"];
    assert_eq!(receipt["document_changed"], true);
    assert_eq!(receipt["document_removed"], json!([A, B]));
    assert_eq!(receipt["removed"], json!(["a", "b"]));
    assert_eq!(receipt["upserted"], json!(outputs));
    let ids = receipt["document_upserted"].as_array().unwrap();
    assert_eq!(ids.len(), outputs.len());
    assert!(ids.iter().all(|id| id != A && id != B && id != KEEP));

    let read_preview = |lease: &Value| json!({
        "op":"read","expectedRevision":rev,"chordTolerance":0.001,
        "previewLease":lease,"entityIds":outputs
    });
    let shown = rpc(read_preview(&first["lease"]))["result"]["views"].clone();
    let views = shown.as_array().unwrap();
    assert_eq!(views.len(), outputs.len());
    for (row, id) in views.iter().zip(outputs) {
        assert_eq!(row["entityId"], *id);
        assert_eq!(row["display"]["kind"], display_kind);
        assert_eq!(row["display"]["status"], "ready");
        assert!(row["display"]["positions"].as_array().unwrap().len() > 2);
    }
    assert_eq!(rpc(checkpoint(rev)), original);
    assert_eq!(rpc(read(rev))["result"], before);
    rpc(execute(rev, json!({"type":"cancel_preview","lease":first["lease"]})));
    assert_eq!(rpc(checkpoint(rev)), original);
    let stale = wire(&mut reg, doc, read_preview(&first["lease"]));
    assert_eq!(stale["ok"], false);
    assert_eq!(stale["error"]["code"], "stalePreview");
    let mut rpc = |request| {
        let reply = wire(&mut reg, doc, request);
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    };

    let second = rpc(command)["result"]["reply"]["output"].clone();
    assert_eq!(second["change"], *receipt);
    assert_eq!(rpc(read_preview(&second["lease"]))["result"]["views"], shown);
    let done = rpc(execute(rev, json!({"type":"commit_preview","lease":second["lease"]})));
    assert_eq!(done["revision"], rev + 1);
    assert_eq!(done["result"]["reply"]["output"]["change"], *receipt);
    let after = rpc(read(rev + 1))["result"].clone();
    assert_eq!(after["undoDepth"].as_u64(), Some(before["undoDepth"].as_u64().unwrap() + 1));
    assert_eq!(after["documentGraph"]["layers"], before["documentGraph"]["layers"]);
    let rows = after["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(), outputs.len() + 1);
    assert_eq!(rows.iter().find(|r| r["id"] == KEEP),
        before["documentGraph"]["objects"].as_array().unwrap().iter().find(|r| r["id"] == KEEP));
    for (view, id) in views.iter().zip(outputs) {
        let row = rows.iter().find(|r| r["entityId"] == *id).unwrap();
        assert!(ids.contains(&row["id"]));
        assert_eq!(row["layer"], LAYER);
        assert!(after["views"].as_array().unwrap().contains(view));
    }

    let saved = rpc(checkpoint(rev + 1))["result"]["archive"].as_str().unwrap().to_owned();
    let cold = format!("{doc}-cold");
    let mut cold_rpc = |request| {
        let reply = wire(&mut reg, &cold, request);
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    };
    cold_rpc(json!({"op":"stage_open","archive":saved}));
    assert_eq!(cold_rpc(checkpoint(rev + 1))["result"]["archive"], saved);
    assert_eq!(cold_rpc(read(rev + 1))["result"], after);
    let reversed = cold_rpc(execute(rev + 1, json!({"type":"undo"})));
    let reversed_change = &reversed["result"]["reply"]["output"]["change"];
    assert_eq!(reversed_change["document_removed"], receipt["document_upserted"]);
    assert_eq!(reversed_change["document_upserted"], receipt["document_removed"]);
    let undo = cold_rpc(read(rev + 2));
    assert_eq!(undo["result"]["documentGraph"], before["documentGraph"]);
    assert_eq!(undo["result"]["views"], before["views"]);
    let redo = cold_rpc(execute(rev + 2, json!({"type":"redo"})));
    assert_eq!(redo["result"]["reply"]["output"]["change"], *receipt);
    assert_eq!(cold_rpc(read(rev + 3))["result"], after);

    KernelSessionV2::import_checkpoint_json("exact-geometry", &saved).unwrap()
}

#[test]
fn bound_fillet_corners_preview_replaces_both_curves_in_one_layered_edit() {
    let open = json!({"type":"polyline","id":"a","points":[pt(0.,0.,0.),pt(8.,0.,0.),pt(8.,5.,0.)],"closed":false});
    let closed = json!({"type":"polyline","id":"b","points":[pt(12.,0.,0.),pt(18.,0.,0.),pt(18.,5.,0.),pt(12.,5.,0.)],"closed":true});
    let edit = json!({"operation":"fillet_corners","sources":["a","b"],"output_prefix":"fillet",
        "chart":Plane::xy(),"radius":1.});
    let model = preview_and_commit("bound-fillet-corners", open, closed, edit, &["fillet:1", "fillet:2"], "curve");
    let corner = spline(&model, "fillet:1");
    assert_eq!(corner.degree, 2);
    assert_eq!(corner.evaluate(1.), pt(7.,0.,0.));
    assert_eq!(corner.evaluate(2.), pt(8.,1.,0.));
    assert!((corner.evaluate(1.5).distance(pt(7.,1.,0.)) - 1.).abs() < 1e-12);
    let loop_ = spline(&model, "fillet:2");
    assert!(loop_.closed);
    let (a,b) = loop_.domain();
    assert_eq!(loop_.evaluate(a), loop_.evaluate(b));
}

#[test]
fn bound_join_preview_replaces_sources_with_the_exact_spatial_curve() {
    let a = line("a", pt(0.,0.,0.), pt(4.,0.,0.));
    let b = line("b", pt(4.,3.,2.), pt(4.,0.,0.));
    let edit = json!({"operation":"join","sources":["a","b"],"result":"joined",
        "chart":Plane::xy(),"closed":false});
    let model = preview_and_commit("bound-join", a, b, edit, &["joined"], "curve");
    let result = spline(&model, "joined");
    assert_eq!(result.degree, 1);
    assert_eq!(result.control_points.iter().map(|p| p.pos).collect::<Vec<_>>(),
        [pt(0.,0.,0.),pt(4.,0.,0.),pt(4.,3.,2.)]);
}


#[test]
fn bound_join_preview_preserves_the_native_twin_between_open_sheets() {
    let sheet = |id, frame, height| {
        let ring = [[0., 0.], [4., 0.], [4., height], [0., height]];
        let outer: Vec<_> = (0..ring.len())
            .map(|i| json!({"kind":"line","start":ring[i],"end":ring[(i+1)%ring.len()]}))
            .collect();
        json!({"type":"planar_srf","id":id,"profile":{"frame":frame,"outer":outer,"holes":[]}})
    };
    let a = sheet("a", Plane::xy(), 3.);
    let b = sheet("b", Plane {
        origin: pt(4., 0., 0.),
        x_axis: pt(-1., 0., 0.),
        y_axis: pt(0., 0., 1.),
        normal: pt(0., 1., 0.),
    }, 2.);
    let edit = json!({"operation":"join","sources":["a","b"],"result":"joined",
        "chart":Plane::xy(),"closed":false});
    let model = preview_and_commit("bound-sheet-join", a, b, edit, &["joined"], "body");
    let body = model.body(&EntityIdV2("joined".into())).unwrap();
    assert_eq!((body.faces.len(), body.edges.len(), body.vertices.len()), (2, 7, 6));
    assert_eq!(body.coedges.iter().filter(|c| c.twin.is_some()).count(), 2);
}
