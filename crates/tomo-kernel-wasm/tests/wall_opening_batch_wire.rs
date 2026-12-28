//! Actual authored 30-opening wall through the production session wire.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    fillet::planar_wall_opening::PlanarWallOpeningMmV2,
    measure::measure,
    session::KernelSessionV2,
    BodyId, LoopId, Surface3D,
};

fn call(r: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let input = request.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_WALL_BATCH_WITNESS").is_some() {
        println!("WALL_BATCH_WITNESS {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn exec(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(
        r,
        doc,
        "execute",
        json!({"expectedRevision":rev,"command":command}),
    )
}
fn ok(reply: Value) -> Value {
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    ok(call(r, doc, "checkpoint", json!({"expectedRevision":rev})))["result"]["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    ok(call(
        r,
        doc,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.001}),
    ))["result"]
        .clone()
}

#[test]
fn native_wall_opening_batch_wire_is_atomic_and_cold_editable() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "building-wall-batch";
    let cold = "building-wall-cold";
    let layer = "00000000-0000-4000-8000-000000000001";
    let object = "00000000-0000-4000-8000-000000000002";
    ok(call(&mut r, doc, "open", json!({})));
    ok(exec(
        &mut r,
        doc,
        0,
        json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"Facade","parent":null,"material":null,"color":[145,158,170,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
        }}}),
    ));
    ok(exec(
        &mut r,
        doc,
        1,
        json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":object,"geometry":{"type":"box_mm","id":"wall","origin_mm":[0,0,0],"size_mm":[240,62000,3200]}
        }}}),
    ));
    let before = checkpoint(&mut r, doc, 2);
    // Discover the opposed face IDs from the actual native authored stock.
    let stock = KernelSessionV2::import_checkpoint_json("test-source", &before).unwrap();
    let body = stock.body(&EntityIdV2("wall".into())).unwrap();
    let face = |axis| {
        body.faces
            .iter()
            .find(|f| matches!(&f.surface,Surface3D::Plane{frame} if frame.normal==axis))
            .unwrap()
            .id
            .clone()
    };
    let openings: Vec<_> = (0..30)
        .map(|i| {
            let u = 1000 + 2000 * i;
            PlanarWallOpeningMmV2 {
                profile_mm: vec![[u, 900], [u + 1200, 900], [u + 1200, 2100], [u, 2100]],
                new_outer_rim: LoopId(format!("window-{i}")),
            }
        })
        .collect();
    let command = |openings| {
        serde_json::to_value(KernelCommandV2::CutPlanarWallOpeningsMm {
            body: BodyId("wall".into()),
            entry_face: face(Vec3::unit_x()),
            exit_face: face(-Vec3::unit_x()),
            openings,
        })
        .unwrap()
    };
    let mut invalid = openings.clone();
    invalid[29].profile_mm = invalid[0].profile_mm.clone();
    assert_eq!(exec(&mut r, doc, 2, command(invalid))["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 2), before);
    ok(exec(&mut r, doc, 2, command(openings)));
    let after = read(&mut r, doc, 3);
    assert_eq!(after["undoDepth"], 3);
    assert_eq!(after["views"][0]["entityId"], "wall");
    assert_eq!(after["views"][0]["display"]["status"], "ready");
    let archive = checkpoint(&mut r, doc, 3);
    let restored = KernelSessionV2::import_checkpoint_json("test-result", &archive).unwrap();
    let b = restored.body(&EntityIdV2("wall".into())).unwrap();
    assert_eq!(b.faces.len(), 126);
    assert_eq!(b.coedges.len(), 744);
    assert!((measure(b).unwrap().volume - 0.24 * (62. * 3.2 - 30. * 1.44)).abs() < 1e-8);
    assert_eq!(restored.document_graph(), stock.document_graph());
    assert_eq!(
        ok(call(&mut r, cold, "stage_open", json!({"archive":archive})))["revision"],
        3
    );
    assert_eq!(read(&mut r, cold, 3), after);
    assert_eq!(checkpoint(&mut r, cold, 3), archive);
    ok(exec(&mut r, cold, 3, json!({"type":"undo"})));
    let undone = checkpoint(&mut r, cold, 4);
    let state = KernelSessionV2::import_checkpoint_json("test-undo", &undone).unwrap();
    assert_eq!(state.body(&EntityIdV2("wall".into())).unwrap(), body);
    ok(exec(&mut r, cold, 4, json!({"type":"redo"})));
    let redone = read(&mut r, cold, 5);
    assert_eq!(redone["views"], after["views"]);
    assert_eq!(redone["documentGraph"], after["documentGraph"]);
}
