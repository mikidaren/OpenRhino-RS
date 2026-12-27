//! Make2D is a read-only native document query on desktop and web.
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

fn rpc(h: &mut KernelDocumentRegistryV2, op: &str, fields: Value) -> Value {
    let mut q = json!({"op":op,"protocolVersion":2,"documentId":"B1-selection"});
    q.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let r: Value = serde_json::from_str(&run_session_command_v2(h, &q.to_string())).unwrap();
    assert_eq!(r["ok"], true, "{op}: {r}");
    r
}
fn uid(i: u32) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}
fn execute(h: &mut KernelDocumentRegistryV2, rev: &mut u64, c: Value) {
    let r = rpc(h, "execute", json!({"expectedRevision":*rev,"command":c}));
    *rev = r["revision"].as_u64().unwrap();
}
fn edit(kind: &str, data: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":data}})
}
fn layer() -> Value {
    json!({"id":uid(1),"name":"Storey","parent":null,"material":null,
    "color":[0,0,0,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}
fn create(id: u32, cmd: Value) -> Value {
    edit(
        "create_on_layer",
        json!({"object_id":uid(id),"layer":uid(1),"geometry":cmd}),
    )
}
fn request(h: &mut KernelDocumentRegistryV2, rev: u64, ids: Vec<String>) -> Value {
    let r = rpc(
        h,
        "export_exact",
        json!({"expectedRevision":rev,"export":{"format":"make2d","output":"drawing","view":"top",
      "scope":{"ids":ids},"unit":"m","scaleDenominator":50}}),
    );
    assert_eq!(r["revision"], rev);
    r["result"].clone()
}
fn checkpoint(h: &mut KernelDocumentRegistryV2, rev: u64) -> Value {
    rpc(h, "checkpoint", json!({"expectedRevision":rev}))["result"].clone()
}
fn box_cmd() -> Value {
    json!({"type":"box","id":"window-wall","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":4.,"depth":2.,"height":3.})
}
fn line() -> Value {
    json!({"type":"line","id":"guide-rail","start":{"x":-3.,"y":-2.,"z":0.},"end":{"x":6.,"y":1.,"z":4.}})
}
#[test]
fn mixed_graph_entity_and_uuid_scope_draws_both_once_and_skips_non_geometry() {
    let mut h = KernelDocumentRegistryV2::default();
    rpc(&mut h, "open", json!({}));
    let mut rev = 0;
    execute(&mut h, &mut rev, edit("initialize", layer()));
    execute(&mut h, &mut rev, create(2, box_cmd()));
    execute(&mut h, &mut rev, create(3, line()));
    let before = checkpoint(&mut h, rev);
    let r = request(
        &mut h,
        rev,
        vec![
            uid(2),
            "window-wall".into(),
            uid(3),
            "unrelated-reference".into(),
        ],
    );
    assert_eq!(r["summary"], json!({"bodies":1,"curves":1,"skipped":1}));
    let strokes = r["views"][0]["strokes"].as_array().unwrap();
    assert!(strokes.iter().any(|s| s["source"] == "guide-rail"));
    assert!(strokes.iter().any(|s| s["source"] == "window-wall"));
    assert_eq!(checkpoint(&mut h, rev), before);
}
#[test]
fn selected_linked_instance_projects_members_at_occurrence_not_definition_origin() {
    let mut h = KernelDocumentRegistryV2::default();
    rpc(&mut h, "open", json!({}));
    let mut rev = 0;
    execute(&mut h, &mut rev, edit("initialize", layer()));
    execute(&mut h, &mut rev, create(2, box_cmd()));
    execute(&mut h, &mut rev, create(3, line()));
    let identity = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let instance = |id: u32, m: [[f64; 4]; 4]| {
        json!({"id":uid(id),"name":"West wing","owner":{"kind":"model"},"mode":"normal",
        "definition":uid(4),"layer":uid(1),"material":null,"material_source":"layer","native_transform":m,"metre_transform":m})
    };
    execute(
        &mut h,
        &mut rev,
        edit(
            "block",
            json!({"operation":"define_with_initial_instance","definition":{"id":uid(4),"name":"Apartments",
        "description":"","url":"","url_tag":"","units":0,"metres_per_unit":1.,"custom_unit_name":"","members":[uid(2),uid(3)]},
        "model_objects":[uid(2),uid(3)],"instance":instance(5,identity)}),
        ),
    );
    // A real sheared/rotated block is valid for a drawing even when an exact
    // hundred-bit determinant expansion would overflow the strict carrier.
    let moved = [
        [0.91, -0.163, 0.147, 25.],
        [0.243, 0.978, 0.049, 0.],
        [0.112, -0.027, 1.234, 0.],
        [0., 0., 0., 1.],
    ];
    execute(
        &mut h,
        &mut rev,
        edit(
            "block",
            json!({"operation":"insert","instance":instance(6,moved)}),
        ),
    );
    let before = checkpoint(&mut h, rev);
    let r = request(&mut h, rev, vec![uid(6)]);
    assert_eq!(r["summary"], json!({"bodies":1,"curves":1,"skipped":0}));
    let strokes = r["views"][0]["strokes"].as_array().unwrap();
    assert!(!strokes.is_empty());
    for s in strokes {
        assert!(s["source"].as_str().unwrap().contains(&uid(6)));
        for p in s["points"].as_array().unwrap() {
            assert!(p[0].as_f64().unwrap() >= 21.9999);
        }
    }
    assert_eq!(checkpoint(&mut h, rev), before);
    // Nest that occurrence under a second definition. Definitions are not extra
    // loose objects. Compare both projected endpoints to independent explicit
    // world coordinates from the two ordered affine factors.
    let outer = |id, m| {
        let mut row = instance(id, m);
        row["definition"] = uid(7).into();
        row
    };
    execute(
        &mut h,
        &mut rev,
        edit(
            "block",
            json!({"operation":"define_with_initial_instance","definition":{
        "id":uid(7),"name":"Upper level","description":"","url":"","url_tag":"","units":0,"metres_per_unit":1.,
        "custom_unit_name":"","members":[uid(6)]},"model_objects":[uid(6)],"instance":outer(8,identity)}),
        ),
    );
    let (s, c) = (0.5, 3.0_f64.sqrt() / 2.);
    let rot = [
        [1.25 * c, -s, 0., -10.],
        [1.25 * s, c, 0., 4.],
        [0., 0., 1., 1.],
        [0., 0., 0., 1.],
    ];
    execute(
        &mut h,
        &mut rev,
        edit(
            "block",
            json!({"operation":"insert","instance":outer(9,rot)}),
        ),
    );
    let before = checkpoint(&mut h, rev);
    let r = request(&mut h, rev, vec![uid(9)]);
    assert_eq!(r["summary"], json!({"bodies":1,"curves":1,"skipped":0}));
    let path = format!("{}/{}/{}", uid(9), uid(6), uid(3));
    let pts: Vec<_> = r["views"][0]["strokes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|stroke| stroke["source"] == path.as_str())
        .flat_map(|stroke| stroke["points"].as_array().unwrap())
        .collect();
    for (x, y) in [(22.596, -2.685), (30.885, 2.632)] {
        let expected = [1.25 * c * x - s * y - 10., 1.25 * s * x + c * y + 4.];
        assert!(
            pts.iter()
                .any(|pt| (0..2).all(|i| (pt[i].as_f64().unwrap() - expected[i]).abs() < 1e-10)),
            "missing {expected:?} in {pts:?}"
        );
    }
    assert_eq!(checkpoint(&mut h, rev), before);
}

#[test]
fn nested_floor_group_and_member_preselection_do_not_duplicate_drawing_or_change_history() {
    let mut h = KernelDocumentRegistryV2::default();
    rpc(&mut h, "open", json!({}));
    let mut rev = 0;
    execute(&mut h, &mut rev, edit("initialize", layer()));
    execute(&mut h, &mut rev, create(2, box_cmd()));
    execute(&mut h, &mut rev, create(3, line()));
    execute(
        &mut h,
        &mut rev,
        edit(
            "group",
            json!({"op":"group","id":uid(10),"name":"Walls","members":[uid(2)]}),
        ),
    );
    execute(
        &mut h,
        &mut rev,
        edit(
            "group",
            json!({"op":"group","id":uid(11),"name":"First floor","members":[uid(10),uid(3)]}),
        ),
    );
    let before = checkpoint(&mut h, rev);
    let r=rpc(&mut h, "export_exact",json!({"expectedRevision":rev,"export":{"format":"make2d","output":"drawing","view":"front",
        "scope":{"ids":[uid(11),uid(2)]},"keepSourceLayers":true,"includeHidden":false,"unit":"in","scaleDenominator":48}}))["result"].clone();
    assert_eq!(r["summary"], json!({"bodies":1,"curves":1,"skipped":0}));
    let strokes = r["views"][0]["strokes"].as_array().unwrap();
    assert!(!strokes.is_empty());
    assert!(strokes
        .iter()
        .all(|s| s["sourceLayer"] == "Storey" && s["layer"] != "hidden"));
    assert_eq!(checkpoint(&mut h, rev), before);
}
#[test]
fn empty_or_unmatched_explicit_selection_never_exports_the_whole_document() {
    let mut h = KernelDocumentRegistryV2::default();
    rpc(&mut h, "open", json!({}));
    let mut rev = 0;
    execute(&mut h, &mut rev, box_cmd());
    for ids in [vec![], vec!["not-a-model-object".into()]] {
        let count = ids.len();
        let r = request(&mut h, rev, ids);
        assert_eq!(r["summary"], json!({"bodies":0,"curves":0,"skipped":count}));
        assert!(r["views"][0]["strokes"].as_array().unwrap().is_empty());
    }
}

#[test]
fn locked_visible_layer_draws_but_hiding_its_parent_removes_it_from_the_scoped_drawing() {
    let mut h = KernelDocumentRegistryV2::default();
    rpc(&mut h, "open", json!({}));
    let mut rev = 0;
    execute(&mut h, &mut rev, edit("initialize", layer()));
    let mut parent = layer();
    parent["id"] = uid(10).into();
    parent["name"] = "Level 1".into();
    let mut child = layer();
    child["id"] = uid(11).into();
    child["name"] = "Walls".into();
    child["parent"] = uid(10).into();
    execute(
        &mut h,
        &mut rev,
        edit(
            "layer",
            json!([{"kind":"create","layer":parent},{"kind":"create","layer":child}]),
        ),
    );
    let mut box_on_child = create(2, box_cmd());
    box_on_child["edit"]["edit"]["layer"] = uid(11).into();
    execute(&mut h, &mut rev, box_on_child);
    execute(&mut h, &mut rev, create(3, line()));
    execute(
        &mut h,
        &mut rev,
        edit(
            "layer",
            json!([{"kind":"set_locked","id":uid(11),"locked":true}]),
        ),
    );
    assert_eq!(
        request(&mut h, rev, vec![uid(2), uid(3)])["summary"],
        json!({"bodies":1,"curves":1,"skipped":0})
    );
    execute(
        &mut h,
        &mut rev,
        edit(
            "layer",
            json!([{"kind":"set_visibility","id":uid(10),"visible":false}]),
        ),
    );
    let before = checkpoint(&mut h, rev);
    let r = request(&mut h, rev, vec![uid(2), uid(3)]);
    assert_eq!(r["summary"], json!({"bodies":0,"curves":1,"skipped":1}));
    assert!(r["views"][0]["strokes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|s| s["source"] == "guide-rail"));
    assert_eq!(checkpoint(&mut h, rev), before);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn trusted_native_project_can_draw_without_changing_its_saved_file_or_edit_authority() {
    use std::{fs, path::PathBuf};
    use tomo_kernel_wasm::session_v2::native_project::NativeProjectAuthority;
    struct Workspace(PathBuf);
    impl Drop for Workspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let project = uuid::Uuid::new_v4().to_string();
    let dir = Workspace(std::env::temp_dir().join(format!("tomo-b1-drawing-{project}")));
    fs::create_dir(&dir.0).unwrap();
    let mut h = KernelDocumentRegistryV2::default();
    rpc(&mut h, "open", json!({}));
    let mut rev = 0;
    execute(&mut h, &mut rev, box_cmd());
    let authority = NativeProjectAuthority::from_owned_directory(&dir.0).unwrap();
    let _binding = authority
        .initialize(&mut h, &project, "B1-selection")
        .unwrap();
    let file = dir.0.join(format!("{project}.exact-project"));
    let bytes = fs::read(&file).unwrap();
    let before = checkpoint(&mut h, rev);
    let r = request(&mut h, rev, vec!["window-wall".into()]);
    assert_eq!(r["summary"]["bodies"], 1);
    assert!(!r["views"][0]["strokes"].as_array().unwrap().is_empty());
    for format in ["dxf", "svg"] {
        let r = rpc(
            &mut h,
            "export_exact",
            json!({"expectedRevision":rev,"export":{"format":"make2d","output":format,"view":"front","unit":"m","scaleDenominator":50}}),
        );
        assert!(r["result"]["byteLength"].as_u64().unwrap() > 0);
    }
    let mut stale = json!({"protocolVersion":2,"documentId":"B1-selection","expectedRevision":rev-1,"op":"export_exact",
        "export":{"format":"make2d","output":"drawing","view":"top","unit":"mm","scaleDenominator":1}});
    let decode = |x: String| serde_json::from_str::<Value>(&x).unwrap();
    assert_eq!(
        decode(run_session_command_v2(&mut h, &stale.to_string()))["error"]["code"],
        "staleRevision"
    );
    stale["expectedRevision"] = rev.into();
    stale["op"] = "execute".into();
    stale.as_object_mut().unwrap().remove("export");
    stale["command"] = line();
    assert_eq!(
        decode(run_session_command_v2(&mut h, &stale.to_string()))["error"]["code"],
        "nativeProjectAuthorityRequired"
    );
    assert_eq!(fs::read(&file).unwrap(), bytes);
    assert_eq!(checkpoint(&mut h, rev), before);
}
