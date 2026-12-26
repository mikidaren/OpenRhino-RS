//! Package A: physical geometry through the released session JSON boundary.
//! TOMO_PACKAGE_A_BOOLEAN_WITNESS=1 emits real native request/reply pairs for
//! Node and Chromium replay; TOMO_PACKAGE_A_BOOLEAN_FIXTURES can export the
//! initial ordinary .tomo kernel archives for the physical browser proof.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    measure::measure,
    session::{session_document::DocumentGeometryV2, KernelSessionV2},
    validate::validate,
    RigidPlacement, ShellKind,
};

type Host = KernelDocumentRegistryV2;
const CHORD: f64 = 0.001;
const TOLERANCE: f64 = 1e-9;
const SENTINEL: &str = "sentinel";

fn rpc(host: &mut Host, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"documentId":doc, "protocolVersion":2, "op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let request = request.to_string();
    let reply = run_session_command_v2(host, &request);
    if std::env::var_os("TOMO_PACKAGE_A_BOOLEAN_WITNESS").is_some() {
        println!("PACKAGE_A_BOOLEAN_WIRE {}", json!([request, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn ok(reply: Value, revision: u64) -> Value {
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], revision, "{reply}");
    reply["result"].clone()
}

fn exec(host: &mut Host, doc: &str, rev: u64, command: Value, result_rev: u64) -> Value {
    ok(
        rpc(
            host,
            doc,
            "execute",
            json!({"expectedRevision":rev,"command":command}),
        ),
        result_rev,
    )
}

fn output(result: &Value) -> &Value {
    &result["reply"]["output"]
}

fn archive(host: &mut Host, doc: &str, rev: u64) -> String {
    ok(
        rpc(host, doc, "checkpoint", json!({"expectedRevision":rev})),
        rev,
    )["archive"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn read(host: &mut Host, doc: &str, rev: u64) -> Value {
    ok(
        rpc(
            host,
            doc,
            "read",
            json!({"expectedRevision":rev,"chordTolerance":CHORD}),
        ),
        rev,
    )
}

fn box_cmd(id: &str, origin: [f64; 3], size: [f64; 3], degrees: f64) -> Value {
    let [x, y, z] = origin;
    let [width, depth, height] = size;
    let (s, c) = degrees.to_radians().sin_cos();
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, y, z),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-s, c, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    json!({"type":"box","id":id,"placement":placement,"width":width,"depth":depth,"height":height})
}

fn many(op: &str, operands: &[&str]) -> Value {
    json!({"type":"boolean_many","operation":op,"operands":operands})
}

fn sets(op: &str, targets: &[&str], tools: &[&str]) -> Value {
    json!({"type":"boolean_sets","operation":op,"targets":targets,"tools":tools})
}

fn uuid(n: u64) -> String {
    format!("00000000-0000-0000-0000-{n:012x}")
}

fn doc_edit(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}

fn layer(n: u64, name: &str) -> Value {
    json!({"id":uuid(n),"name":name,"parent":null,"material":null,
      "color":[45,120,180,0],"plot_color":[0,0,0,0],
      "plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}

fn setup(host: &mut Host, doc: &str, geometry: Vec<Value>, authored: bool) -> u64 {
    ok(rpc(host, doc, "open", json!({})), 0);
    let mut rev = 0;
    if authored {
        exec(
            host,
            doc,
            rev,
            doc_edit("initialize", layer(10, "Default")),
            rev + 1,
        );
        rev += 1;
        exec(
            host,
            doc,
            rev,
            doc_edit(
                "layer",
                json!([{"kind":"create","layer":layer(11,"Building structure")}]),
            ),
            rev + 1,
        );
        rev += 1;
    }
    for (i, command) in geometry
        .into_iter()
        .chain(std::iter::once(box_cmd(
            SENTINEL,
            [-4., 1., 0.],
            [1., 2., 3.],
            0.,
        )))
        .enumerate()
    {
        let target_layer = if command["id"] == SENTINEL { 10 } else { 11 };
        let command = if authored {
            doc_edit(
                "create_on_layer",
                json!({"layer":uuid(target_layer),"object_id":uuid(100+i as u64),"geometry":command}),
            )
        } else {
            command
        };
        exec(host, doc, rev, command, rev + 1);
        rev += 1;
    }
    rev
}

fn checkpoint_session(name: &str, text: &str) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json(name, text).unwrap()
}

fn view_map(v: &Value) -> BTreeMap<String, Value> {
    v["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["entityId"].as_str().unwrap().to_owned(), row.clone()))
        .collect()
}

fn same_content(lhs: &KernelSessionV2, rhs: &KernelSessionV2) {
    assert_eq!(
        lhs.entities().collect::<Vec<_>>(),
        rhs.entities().collect::<Vec<_>>()
    );
    assert_eq!(lhs.document_graph(), rhs.document_graph());
}

fn save_fixture(doc: &str, revision: u64, checkpoint: &str) {
    let Some(dir) = std::env::var_os("TOMO_PACKAGE_A_BOOLEAN_FIXTURES") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{doc}.json")),
        json!({"kernelRevision":revision,"kernelCheckpoint":checkpoint}).to_string(),
    )
    .unwrap();
}

/// See exact preview outputs, commit that same lease, and cold-open both
/// underlying archives. Undo and Redo must each be a single native step.
fn exercise(
    host: &mut Host,
    doc: &str,
    rev: u64,
    command: Value,
) -> (KernelSessionV2, KernelSessionV2, Value) {
    let before = archive(host, doc, rev);
    save_fixture(doc, rev, &before);
    let before_view = read(host, doc, rev);
    let before_session = checkpoint_session("before", &before);
    let preview = exec(
        host,
        doc,
        rev,
        json!({"type":"preview","owner":"package-a-boolean","base_revision":rev,"edit":command}),
        rev,
    );
    let out = output(&preview);
    let ids = out["change"]["upserted"]
        .as_array()
        .unwrap_or_else(|| panic!("{preview}"));
    let lease = &out["lease"];
    assert!(lease.is_object(), "{preview}");
    let scope = if ids.is_empty() {
        let removed = out["change"]["removed"].as_array().unwrap();
        assert!(!removed.is_empty(), "{preview}");
        json!({"entityId":removed[0]})
    } else {
        json!({"entityIds":ids})
    };
    let mut fields = json!({"expectedRevision":rev,"previewLease":lease,"chordTolerance":CHORD});
    fields
        .as_object_mut()
        .unwrap()
        .extend(scope.as_object().unwrap().clone());
    let ghost = ok(rpc(host, doc, "read", fields), rev);
    let ghost_rows = view_map(&ghost);
    assert_eq!(ghost_rows.len(), ids.len(), "{ghost}");
    assert!(ghost_rows
        .values()
        .all(|row| row["display"]["kind"] == "body" && row["display"]["status"] == "ready"));
    assert_eq!(
        archive(host, doc, rev),
        before,
        "preview mutated committed history"
    );
    assert_eq!(
        read(host, doc, rev),
        before_view,
        "preview leaked into committed display"
    );

    let result = exec(
        host,
        doc,
        rev,
        json!({"type":"commit_preview","lease":lease}),
        rev + 1,
    );
    let change = &output(&result)["change"];
    assert_eq!(
        change, &out["change"],
        "commit diverged from exact staged edit"
    );
    let after_view = read(host, doc, rev + 1);
    let after_rows = view_map(&after_view);
    for (id, row) in ghost_rows {
        assert_eq!(
            after_rows.get(&id),
            Some(&row),
            "paint/commit geometry mismatch: {id}"
        );
    }
    for id in change["removed"].as_array().unwrap() {
        assert!(
            !after_rows.contains_key(id.as_str().unwrap()),
            "{id} was not removed"
        );
    }
    let before_rows = view_map(&before_view);
    assert_eq!(after_rows[SENTINEL], before_rows[SENTINEL]);
    assert_eq!(
        after_view["undoDepth"].as_u64().unwrap(),
        before_view["undoDepth"].as_u64().unwrap() + 1
    );
    let after = archive(host, doc, rev + 1);
    let after_session = checkpoint_session("after", &after);
    assert_eq!(
        after_session.history_depths(),
        (before_session.history_depths().0 + 1, 0)
    );
    if let Some(graph) = after_session.document_graph() {
        assert_eq!(
            graph.layers,
            before_session.document_graph().unwrap().layers
        );
        let row = |s: &KernelSessionV2| {
            s.document_graph().unwrap().objects.iter().find(|row|
                matches!(&row.geometry, DocumentGeometryV2::SessionEntity{id} if id.0 == SENTINEL))
                .unwrap().clone()
        };
        assert_eq!(row(&after_session), row(&before_session));
    }

    let cold = format!("{doc}-cold");
    ok(
        rpc(host, &cold, "stage_open", json!({"archive":after})),
        rev + 1,
    );
    assert_eq!(view_map(&read(host, &cold, rev + 1)), after_rows);
    exec(host, &cold, rev + 1, json!({"type":"undo"}), rev + 2);
    same_content(
        &checkpoint_session("undo", &archive(host, &cold, rev + 2)),
        &before_session,
    );
    assert_eq!(view_map(&read(host, &cold, rev + 2)), before_rows);
    exec(host, &cold, rev + 2, json!({"type":"redo"}), rev + 3);
    same_content(
        &checkpoint_session("redo", &archive(host, &cold, rev + 3)),
        &after_session,
    );
    assert_eq!(view_map(&read(host, &cold, rev + 3)), after_rows);
    (before_session, after_session, change.clone())
}

fn volumes(s: &KernelSessionV2, ignored: &[&str], expected: &[f64]) {
    let vals = s
        .entities()
        .filter(|(id, _)| id.0 != SENTINEL && !ignored.contains(&id.0.as_str()))
        .map(|(_, entity)| {
            let body = entity.body().unwrap();
            validate(body, TOLERANCE).unwrap();
            assert!(body
                .shells
                .iter()
                .any(|shell| shell.kind == ShellKind::Outer));
            assert!(body
                .shells
                .iter()
                .all(|shell| shell.kind != ShellKind::Open));
            measure(body).unwrap().volume
        });
    let mut vals: Vec<_> = vals.collect();
    vals.sort_by(f64::total_cmp);
    assert_eq!(vals.len(), expected.len(), "{vals:?}");
    for (actual, expected) in vals.into_iter().zip(expected) {
        assert!(
            (actual - expected).abs() < 1e-8,
            "volume {actual} expected {expected}"
        );
    }
}

fn graph_binding<'a>(
    s: &'a KernelSessionV2,
    ent: &str,
) -> Option<&'a tomo_nurbs::brep::v2::session::session_document::DocumentObjectV2> {
    s.document_graph()?
        .objects
        .iter()
        .find(|row| matches!(&row.geometry, DocumentGeometryV2::SessionEntity{id} if id.0 == ent))
}

fn wall_windows() -> Vec<Value> {
    vec![
        box_cmd("wall", [0.15, 0.23, 0.], [10., 1., 3.], 0.),
        box_cmd("window-a", [2.15, -0.27, 1.], [1., 2., 1.], 0.),
        box_cmd("window-b", [6.15, -0.27, 1.], [1.5, 2., 1.], 0.),
    ]
}

#[test]
fn decimal_wall_difference_two_windows_on_authored_layer() {
    let mut host = Host::default();
    let doc = "wall-two-windows";
    let rev = setup(&mut host, doc, wall_windows(), true);
    let (before, after, change) = exercise(
        &mut host,
        doc,
        rev,
        sets("difference", &["wall"], &["window-a", "window-b"]),
    );
    volumes(&after, &[], &[27.5]);
    let wall_id = change["upserted"]
        .as_array()
        .unwrap()
        .first()
        .unwrap()
        .as_str()
        .unwrap();
    assert_eq!(wall_id, "wall");
    assert_eq!(
        graph_binding(&after, wall_id),
        graph_binding(&before, wall_id)
    );
    assert!(graph_binding(&before, "window-a").is_some());
    assert!(graph_binding(&after, "window-a").is_none());
    assert!(graph_binding(&after, "window-b").is_none());
    assert_eq!(change["removed"], json!(["window-a", "window-b"]));
    assert_eq!(
        after.body(&EntityIdV2("wall".into())).unwrap().shells.len(),
        1
    );
}

#[test]
fn coplanar_face_contact_three_stock_boxes_union_through_native_history() {
    let mut host = Host::default();
    let doc = "touching-three-union";
    let rev = setup(
        &mut host,
        doc,
        vec![
            box_cmd("a", [0.15, 0.23, 0.], [4., 4., 4.], 0.),
            box_cmd("b", [4.15, 0.23, 0.], [4., 4., 4.], 0.),
            box_cmd("c", [8.15, 0.23, 0.], [4., 4., 4.], 0.),
        ],
        true,
    );
    let (_, after, change) = exercise(&mut host, doc, rev, many("union", &["a", "b", "c"]));
    volumes(&after, &[], &[192.]);
    assert_eq!(change["upserted"].as_array().unwrap().len(), 1);
    assert_eq!(change["removed"].as_array().unwrap().len(), 2);
    let id = change["upserted"][0].as_str().unwrap();
    assert_eq!(after.body(&EntityIdV2(id.into())).unwrap().shells.len(), 1);
    let row = graph_binding(&after, id).unwrap();
    assert_eq!(serde_json::to_value(&row.layer).unwrap(), uuid(11));
}

#[test]
fn rotated_thirty_decimal_overlap_pair_union() {
    let mut host = Host::default();
    let doc = "rotated-thirty";
    let rev = setup(
        &mut host,
        doc,
        vec![
            box_cmd("a", [0.15, 0.23, 0.], [4., 4., 4.], 0.),
            box_cmd("b", [2.15, 2.23, 0.], [3., 3., 4.], 30.),
        ],
        true,
    );
    let (_, after, _) = exercise(&mut host, doc, rev, many("union", &["a", "b"]));
    volumes(&after, &[], &[84.]);
}

#[test]
fn scale1d_world_axis_after_rotate_thirty_is_a_valid_skew_difference() {
    let mut host = Host::default();
    let doc = "skew-scale1d";
    let rev = setup(
        &mut host,
        doc,
        vec![
            box_cmd("a", [0.15, 0.23, 0.], [4., 4., 4.], 0.),
            box_cmd("b", [2.15, 2.23, 0.], [3., 3., 4.], 30.),
        ],
        true,
    );
    exec(
        &mut host,
        doc,
        rev,
        json!({"type":"transform_batch","targets":[{"kind":"entity","id":"b"}],
        "transform":{"kind":"scale_axis","world_pivot":{"x":2.15,"y":2.23,"z":0.},
        "world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}}),
        rev + 1,
    );
    let (before, after, _) = exercise(&mut host, doc, rev + 1, many("difference", &["a", "b"]));
    volumes(&before, &["a"], &[45.]);
    volumes(&after, &[], &[45.92153903091735]);
}

#[test]
fn ordered_three_way_intersection_validates_contained_native_result() {
    let mut host = Host::default();
    let doc = "contained-three-intersection";
    let rev = setup(
        &mut host,
        doc,
        vec![
            box_cmd("a", [0., 0., 0.], [5., 5., 5.], 0.),
            box_cmd("b", [1., 1., 0.], [5., 5., 5.], 0.),
            box_cmd("c", [2., 2., 1.], [2., 2., 3.], 0.),
        ],
        true,
    );
    let (_, after, change) = exercise(&mut host, doc, rev, many("intersection", &["a", "b", "c"]));
    volumes(&after, &[], &[12.]);
    assert_eq!(change["upserted"].as_array().unwrap().len(), 1);
    let id = change["upserted"][0].as_str().unwrap();
    assert!(graph_binding(&after, id).is_some());
}

#[test]
fn split_two_tools_keeps_cutters_and_authors_all_native_pieces() {
    let mut host = Host::default();
    let doc = "split-two-windows";
    let rev = setup(&mut host, doc, wall_windows(), true);
    let (before, after, change) = exercise(
        &mut host,
        doc,
        rev,
        sets("split", &["wall"], &["window-a", "window-b"]),
    );
    volumes(&after, &["window-a", "window-b"], &[1., 1.5, 27.5]);
    for tool in ["window-a", "window-b"] {
        let id = EntityIdV2(tool.into());
        assert_eq!(after.body(&id).unwrap(), before.body(&id).unwrap());
        assert_eq!(graph_binding(&after, tool), graph_binding(&before, tool));
        for field in ["upserted", "removed"] {
            assert!(!change[field].as_array().unwrap().iter().any(|v| v == tool));
        }
    }
    for piece in change["upserted"].as_array().unwrap() {
        let layer = &graph_binding(&after, piece.as_str().unwrap())
            .unwrap()
            .layer;
        assert_eq!(serde_json::to_value(layer).unwrap(), uuid(11));
    }
}

#[test]
fn legal_empty_intersection_stages_deletions_and_can_be_undone() {
    let mut host = Host::default();
    let doc = "empty-intersection";
    let rev = setup(
        &mut host,
        doc,
        vec![
            box_cmd("a", [0., 0., 0.], [4., 4., 4.], 0.),
            box_cmd("b", [4., 0., 0.], [4., 4., 4.], 0.),
        ],
        true,
    );
    let (_, after, change) = exercise(&mut host, doc, rev, many("intersection", &["a", "b"]));
    volumes(&after, &[], &[]);
    assert_eq!(change["upserted"], json!([]));
    assert_eq!(change["removed"], json!(["a", "b"]));
    assert!(graph_binding(&after, "a").is_none());
    assert!(graph_binding(&after, "b").is_none());
}

fn tall_centered_stock_and_cutter() -> Vec<Value> {
    // The actual Web repro: the cutting box projects above the target and
    // divides the 72 m³ stock into separate 27, 18 and 27 m³ solids.
    vec![
        box_cmd("stock", [0., 0., 0.], [8., 3., 3.], 0.),
        box_cmd("cutter", [3., -1., -1.], [2., 6., 6.], 0.),
    ]
}

fn three_split_pieces_keep_cutter(
    before: &KernelSessionV2,
    after: &KernelSessionV2,
    change: &Value,
) {
    volumes(before, &["cutter"], &[72.]);
    volumes(after, &["cutter"], &[18., 27., 27.]);
    assert_eq!(change["upserted"].as_array().unwrap().len(), 3);
    let cutter = EntityIdV2("cutter".into());
    assert_eq!(before.body(&cutter).unwrap(), after.body(&cutter).unwrap());
    assert_eq!(
        graph_binding(before, "cutter"),
        graph_binding(after, "cutter")
    );
    for field in ["upserted", "removed"] {
        assert!(!change[field]
            .as_array()
            .unwrap()
            .iter()
            .any(|id| id == "cutter"));
    }
}

#[test]
fn ordinary_split_batch_central_cutter_keeps_three_native_products() {
    let mut host = Host::default();
    let doc = "ordinary-central-split";
    let rev = setup(&mut host, doc, tall_centered_stock_and_cutter(), false);
    // This is the same ordinary Split wire path submitted by the actual
    // two-stage viewport tool, not BooleanSplit or curve-only Split.
    let (before, after, change) = exercise(
        &mut host,
        doc,
        rev,
        json!({
            "type":"replace_exact",
            "edit":{
                "operation":"split_batch","targets":["stock"],"cutters":["cutter"],
                "points":[],
                "chart":RigidPlacement::try_from(Plane::xy()).unwrap(),
                "output_prefix":"ordinary-central"
            }
        }),
    );
    three_split_pieces_keep_cutter(&before, &after, &change);
}

#[test]
fn tall_boolean_split_stages_three_native_products_and_keeps_cutter() {
    let mut host = Host::default();
    let doc = "tall-centered-boolean-split";
    let rev = setup(&mut host, doc, tall_centered_stock_and_cutter(), false);
    let (before, after, change) =
        exercise(&mut host, doc, rev, sets("split", &["stock"], &["cutter"]));
    three_split_pieces_keep_cutter(&before, &after, &change);
}
