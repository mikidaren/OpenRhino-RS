//! Real M2 native subobject and mixed-source extrusion RPC behavior.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2, session::KernelSessionV2, BrepBodyV2, RigidPlacement, ShellKind, Surface3D,
};
fn uuid(n: u64) -> String {
    format!("00000000-0000-0000-0000-{n:012x}")
}
fn call(r: &mut KernelDocumentRegistryV2, d: &str, op: &str, fields: Value) -> Value {
    let mut v = json!({"protocolVersion":2,"documentId":d,"op":op});
    v.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let raw = v.to_string();
    let response = run_session_command_v2(r, &raw);
    if std::env::var_os("TOMO_M2_NATIVE_WITNESS").is_some() {
        println!("M2_NATIVE_WIRE {}", json!([raw, response]));
    }
    serde_json::from_str(&response).unwrap()
}
fn exec(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64, c: Value) -> Value {
    call(r, d, "execute", json!({"expectedRevision":rev,"command":c}))
}
fn read(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64) -> Value {
    let reply = call(
        r,
        d,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.01}),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
fn archive(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64) -> String {
    let reply = call(r, d, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}
fn doc(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}
fn layer(n: u64, parent: Option<u64>) -> Value {
    json!({"id":uuid(n),"name":format!("Layer {n}"),"parent":parent.map(uuid),"material":null,
      "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}
fn create(object: u64, target: u64, geometry: Value) -> Value {
    doc(
        "create_on_layer",
        json!({"object_id":uuid(object),"layer":uuid(target),"geometry":geometry}),
    )
}
fn item(object: u64, geometry: Value) -> Value {
    json!({"object_id":uuid(object),"geometry":geometry})
}
fn batch(target: u64, objects: Vec<Value>) -> Value {
    doc(
        "create_on_layer_batch",
        json!({"layer":uuid(target),"objects":objects}),
    )
}
fn pt(x: f64, y: f64, z: f64) -> Value {
    json!({"x":x,"y":y,"z":z})
}
fn placement() -> Value {
    serde_json::to_value(RigidPlacement::try_from(Plane::xy()).unwrap()).unwrap()
}
fn profile() -> Value {
    let points = [[0., 0.], [4., 0.], [4., 3.], [0., 3.]];
    let outer = points
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"kind":"line","start":p,"end":points[(i+1)%4]}))
        .collect::<Vec<_>>();
    // XY normal is explicit; same named world frame accepted by every primitive.
    json!({"frame":placement(),"outer":outer,"holes":[]})
}
fn native(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json("native-probe", &archive(r, d, rev)).unwrap()
}
fn body<'a>(s: &'a KernelSessionV2, id: &str) -> &'a BrepBodyV2 {
    s.body(&EntityIdV2(id.into())).unwrap()
}
fn top(b: &BrepBodyV2, height: f64) -> String {
    b.faces
        .iter()
        .find_map(|f| match f.surface {
            Surface3D::Plane { frame }
                if frame.origin.z == height && frame.normal.z.abs() == 1. =>
            {
                Some(f.id.0.clone())
            }
            _ => None,
        })
        .unwrap()
}
fn edge_id(b: &BrepBodyV2) -> String {
    b.edges
        .iter()
        .find(|e| {
            [&e.start, &e.end].into_iter().all(|id| {
                b.vertices
                    .iter()
                    .any(|v| &v.id == id && v.position.x == 0. && v.position.y == 0.)
            })
        })
        .unwrap()
        .id
        .0
        .clone()
}
fn setup(r: &mut KernelDocumentRegistryV2, d: &str, frame: Value) -> u64 {
    assert_eq!(call(r, d, "open", json!({}))["revision"], 0);
    assert_eq!(
        exec(r, d, 0, doc("initialize", layer(10, None)))["revision"],
        1
    );
    assert_eq!(
        exec(
            r,
            d,
            1,
            doc(
                "layer",
                json!([{"kind":"create","layer":layer(11,Some(10))},{"kind":"create","layer":layer(12,None)}])
            )
        )["revision"],
        2
    );
    assert_eq!(
        exec(
            r,
            d,
            2,
            batch(
                11,
                vec![
                    item(
                        101,
                        json!({"type":"box","id":"solid","placement":frame,"width":8.,"depth":6.,"height":4.})
                    ),
                    item(
                        102,
                        json!({"type":"point","id":"sentinel","point":pt(30.,20.,10.)})
                    )
                ]
            )
        )["revision"],
        3
    );
    assert_eq!(
        exec(
            r,
            d,
            3,
            create(
                103,
                12,
                json!({"type":"box","id":"other","placement":placement(),"width":8.,"depth":6.,"height":4.})
            )
        )["revision"],
        4
    );
    4
}
fn preview_commit(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64, c: Value) -> Value {
    let frozen = archive(r, d, rev);
    let p = exec(
        r,
        d,
        rev,
        json!({"type":"preview","owner":"m2-proof","base_revision":rev,"edit":c}),
    );
    assert_eq!(p["ok"], true, "{p}");
    let lease = p["result"]["reply"]["output"]["lease"].clone();
    let ids = p["result"]["reply"]["output"]["change"]["upserted"].clone();
    let readback = call(
        r,
        d,
        "read",
        json!({"expectedRevision":rev,"previewLease":lease,"entityIds":ids,"chordTolerance":0.01}),
    );
    assert_eq!(readback["ok"], true, "{readback}");
    assert!(readback["result"]["views"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["display"]["status"] == "ready"));
    assert_eq!(archive(r, d, rev), frozen);
    assert_eq!(
        exec(r, d, rev, json!({"type":"cancel_preview","lease":lease}))["ok"],
        true
    );
    assert_eq!(archive(r, d, rev), frozen);
    let p = exec(
        r,
        d,
        rev,
        json!({"type":"preview","owner":"m2-proof","base_revision":rev,"edit":c}),
    );
    let lease = p["result"]["reply"]["output"]["lease"].clone();
    let result = exec(r, d, rev, json!({"type":"commit_preview","lease":lease}));
    assert_eq!(result["revision"], rev + 1, "{result}");
    assert_eq!(
        result["result"]["reply"]["output"]["change"],
        p["result"]["reply"]["output"]["change"]
    );
    result["result"]["reply"]["output"]["change"].clone()
}
fn cold_history(
    r: &mut KernelDocumentRegistryV2,
    d: &str,
    rev: u64,
    before: &KernelSessionV2,
    after: &KernelSessionV2,
) {
    let c = format!("{d}-cold");
    let checkpoint = archive(r, d, rev);
    assert_eq!(
        call(r, &c, "stage_open", json!({"archive":checkpoint}))["revision"],
        rev
    );
    assert_eq!(
        exec(r, &c, rev, json!({"type":"undo"}))["revision"],
        rev + 1
    );
    let undo = native(r, &c, rev + 1);
    assert_eq!(undo.document_graph(), before.document_graph());
    assert_eq!(
        undo.entities().collect::<Vec<_>>(),
        before.entities().collect::<Vec<_>>()
    );
    assert_eq!(
        exec(r, &c, rev + 1, json!({"type":"redo"}))["revision"],
        rev + 2
    );
    let redo = native(r, &c, rev + 2);
    assert_eq!(redo.document_graph(), after.document_graph());
    assert_eq!(
        redo.entities().collect::<Vec<_>>(),
        after.entities().collect::<Vec<_>>()
    );
}
#[test]
fn signed_box_face_and_edge_edit_preserve_id_in_world_and_rotated_views() {
    let frames = [
        Plane::xy(),
        Plane {
            origin: Vec3::new(32., -8., 4.),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_z(),
            normal: Vec3::unit_x(),
        },
        Plane {
            origin: Vec3::new(2., -3., 5.),
            x_axis: Vec3::new(0.6, 0.8, 0.),
            y_axis: Vec3::new(-0.8, 0.6, 0.),
            normal: Vec3::unit_z(),
        },
    ];
    for (i, frame) in frames.into_iter().enumerate() {
        for (j, mode) in ["push_pull", "negative", "offset", "edge", "extend"]
            .into_iter()
            .enumerate()
        {
            let mut r = KernelDocumentRegistryV2::default();
            let d = format!("m2-support-{i}-{j}");
            let rev = setup(
                &mut r,
                &d,
                serde_json::to_value(RigidPlacement::try_from(frame).unwrap()).unwrap(),
            );
            let before = native(&mut r, &d, rev);
            let src = body(&before, "solid");
            let f = top(src, 4.);
            let e = edge_id(src);
            let (c, v) = match mode {
                "push_pull" => (
                    json!({"type":"push_pull","target":{"body":"solid","face":f},"signed_distance":1.}),
                    240.,
                ),
                "negative" => (
                    json!({"type":"push_pull","target":{"body":"solid","face":f},"signed_distance":-1.}),
                    144.,
                ),
                "offset" => (
                    json!({"type":"offset_face","target":{"body":"solid","face":f},"signed_distance":1.}),
                    240.,
                ),
                "extend" => (
                    json!({"type":"push_pull_with_mode","target":{"body":"solid","face":f},"signed_distance":1.,"mode":"extend"}),
                    240.,
                ),
                _ => (
                    json!({"type":"move_edge","target":{"body":"solid","edge":e},"local_displacement":pt(-1.,-1.,0.)}),
                    252.,
                ),
            };
            let change = preview_commit(&mut r, &d, rev, c);
            assert_eq!(change["upserted"], json!(["solid"]));
            let evo = &change["topology"];
            for k in ["created", "deleted", "split", "merged"] {
                assert_eq!(evo[k], json!([]), "{mode} {k}");
            }
            assert!(evo["preserved"]
                .as_array()
                .unwrap()
                .iter()
                .all(|x| x["from"] == x["to"]));
            let after = native(&mut r, &d, rev + 1);
            let b = body(&after, "solid");
            assert_eq!(src.placement, b.placement);
            assert_eq!(src.shells, b.shells);
            assert!((tomo_nurbs::brep::v2::measure::measure(b).unwrap().volume - v).abs() < 1e-8);
            assert_eq!(before.document_graph(), after.document_graph());
            assert_eq!(
                before.entity(&EntityIdV2("other".into())),
                after.entity(&EntityIdV2("other".into()))
            );
            cold_history(&mut r, &d, rev + 1, &before, &after);
        }
    }
}
#[test]
fn partition_signed_extrude_and_through_report_actual_face_lineage() {
    for distance in [1., -1., -4.] {
        let mut r = KernelDocumentRegistryV2::default();
        let d = "partition";
        let rev = setup(&mut r, d, placement());
        assert_eq!(
            exec(
                &mut r,
                d,
                rev,
                json!({"type":"partition_face_rect","target":{"body":"solid","face":"f1"},"min_uv":[2.,2.],"max_uv":[6.,4.],"new_face":"patch"})
            )["revision"],
            rev + 1
        );
        let before = native(&mut r, d, rev + 1);
        let change = preview_commit(
            &mut r,
            d,
            rev + 1,
            json!({"type":"push_pull_with_mode","target":{"body":"solid","face":"patch"},"signed_distance":distance,"mode":"extrude"}),
        );
        let after = native(&mut r, d, rev + 2);
        let b = body(&after, "solid");
        assert!(
            (tomo_nurbs::brep::v2::measure::measure(b).unwrap().volume - (192. + 8. * distance))
                .abs()
                < 1e-8
        );
        if distance == -4. {
            assert!(!b.faces.iter().any(|f| f.id.0 == "patch"));
            assert_eq!(change["topology"]["deleted"].as_array().unwrap().len(), 1);
        } else {
            assert!(b.faces.iter().any(|f| f.id.0 == "patch"));
        }
        cold_history(&mut r, d, rev + 2, &before, &after);
    }
}
#[test]
fn authored_subobject_protection_is_target_specific_and_applies_to_preview() {
    for (i,lock) in [json!({"kind":"layer","edit":[{"kind":"set_locked","id":uuid(10),"locked":true}]}),json!({"kind":"layer","edit":[{"kind":"set_visibility","id":uuid(10),"visible":false}]}),json!({"kind":"properties","edit":[{"type":"set_locked","target":uuid(101),"locked":true}]}),json!({"kind":"properties","edit":[{"type":"set_visibility","target":uuid(101),"visible":false}]})].into_iter().enumerate(){
 let mut r=KernelDocumentRegistryV2::default();let d=format!("m2-protected-{i}");let rev=setup(&mut r,&d,placement());let base=native(&mut r,&d,rev);let f=top(body(&base,"solid"),4.);let e=edge_id(body(&base,"solid"));assert_eq!(exec(&mut r,&d,rev,json!({"type":"document_edit","edit":lock}))["revision"],rev+1);let frozen=archive(&mut r,&d,rev+1);
 for c in [json!({"type":"push_pull","target":{"body":"solid","face":f},"signed_distance":1.}),json!({"type":"push_pull_with_mode","target":{"body":"solid","face":f},"signed_distance":1.,"mode":"extend"}),json!({"type":"offset_face","target":{"body":"solid","face":f},"signed_distance":1.}),json!({"type":"move_edge","target":{"body":"solid","edge":e},"local_displacement":pt(-1.,-1.,0.)})]{assert_eq!(exec(&mut r,&d,rev+1,c.clone())["ok"],false);assert_eq!(archive(&mut r,&d,rev+1),frozen);assert_eq!(exec(&mut r,&d,rev+1,json!({"type":"preview","owner":"blocked","base_revision":rev+1,"edit":c}))["ok"],false);assert_eq!(archive(&mut r,&d,rev+1),frozen);}
 let o=top(body(&base,"other"),4.);assert_eq!(exec(&mut r,&d,rev+1,json!({"type":"push_pull","target":{"body":"other","face":o},"signed_distance":1.}))["revision"],rev+2);
 }
}
fn source_row(source: Value, id: &str, object: Option<u64>) -> Value {
    json!({"source":source,"entity_id":id,"object_id":object.map(uuid)})
}
fn extrusion(layer: Option<u64>, sources: Vec<Value>, delta: Value) -> Value {
    json!({"type":"extrude_sources_batch","layer":layer.map(uuid),"sources":sources,"world_displacement":delta})
}
#[test]
fn mixed_source_native_extrusion_retains_originals_and_one_history() {
    for linked in [false, true] {
        for z in [2., -2.] {
            let mut r = KernelDocumentRegistryV2::default();
            let d = "m2-extrusion";
            assert_eq!(call(&mut r, d, "open", json!({}))["revision"], 0);
            let mut rev = 0;
            let mut sheet_profile = profile();
            sheet_profile["holes"] = json!([[{"kind":"arc","center":[2.,1.5],"radius":0.5,"start_angle":0.,"sweep_angle":std::f64::consts::PI},{"kind":"arc","center":[2.,1.5],"radius":0.5,"start_angle":std::f64::consts::PI,"sweep_angle":std::f64::consts::PI}]]);
            let geometry = vec![
                json!({"type":"line","id":"line","start":pt(0.,0.,0.),"end":pt(2.,0.,0.)}),
                json!({"type":"circle","id":"circle","placement":placement(),"radius":1.}),
                json!({"type":"polyline","id":"rect","closed":true,"points":[pt(0.,0.,0.),pt(4.,0.,0.),pt(4.,3.,0.),pt(0.,3.,0.)]}),
                json!({"type":"planar_srf","id":"sheet","profile":sheet_profile}),
                json!({"type":"point","id":"sentinel","point":pt(20.,20.,20.)}),
            ];
            if linked {
                assert_eq!(
                    exec(&mut r, d, 0, doc("initialize", layer(10, None)))["revision"],
                    1
                );
                assert_eq!(
                    exec(
                        &mut r,
                        d,
                        1,
                        doc(
                            "layer",
                            json!([{"kind":"create","layer":layer(11,Some(10))}])
                        )
                    )["revision"],
                    2
                );
                assert_eq!(
                    exec(
                        &mut r,
                        d,
                        2,
                        batch(
                            10,
                            geometry
                                .into_iter()
                                .enumerate()
                                .map(|(i, g)| item(100 + i as u64, g))
                                .collect()
                        )
                    )["revision"],
                    3
                );
                rev = 3;
            } else {
                for g in geometry {
                    assert_eq!(exec(&mut r, d, rev, g)["revision"], rev + 1);
                    rev += 1;
                }
            }
            let before = native(&mut r, d, rev);
            let frozen = archive(&mut r, d, rev);
            let rows = vec![
                source_row(
                    json!({"kind":"curve","id":"line"}),
                    "line-out",
                    linked.then_some(201),
                ),
                source_row(
                    json!({"kind":"curve","id":"circle"}),
                    "circle-out",
                    linked.then_some(202),
                ),
                source_row(
                    json!({"kind":"curve","id":"rect"}),
                    "rect-out",
                    linked.then_some(203),
                ),
                source_row(
                    json!({"kind":"sheet","body":"sheet"}),
                    "sheet-out",
                    linked.then_some(204),
                ),
            ];
            let mut invalid = rows.clone();
            invalid.push(source_row(
                json!({"kind":"curve","id":"sentinel"}),
                "bad",
                linked.then_some(205),
            ));
            assert_eq!(
                exec(
                    &mut r,
                    d,
                    rev,
                    extrusion(linked.then_some(11), invalid, pt(0., 0., z))
                )["ok"],
                false
            );
            assert_eq!(archive(&mut r, d, rev), frozen);
            let change = preview_commit(
                &mut r,
                d,
                rev,
                extrusion(linked.then_some(11), rows, pt(0., 0., z)),
            );
            assert_eq!(change["upserted"].as_array().unwrap().len(), 4);
            let after = native(&mut r, d, rev + 1);
            for id in ["line", "circle", "rect", "sheet", "sentinel"] {
                let key = EntityIdV2(id.into());
                assert_eq!(before.entity(&key), after.entity(&key));
            }
            for id in ["line-out", "circle-out", "rect-out"] {
                assert_eq!(body(&after, id).shells[0].kind, ShellKind::Open);
            }
            assert_eq!(body(&after, "sheet-out").shells[0].kind, ShellKind::Outer);
            assert!(
                (tomo_nurbs::brep::v2::measure::measure(body(&after, "sheet-out"))
                    .unwrap()
                    .volume
                    - 2. * (12. - std::f64::consts::FRAC_PI_4))
                    .abs()
                    < 1e-6
            );
            if linked {
                let graph = after.document_graph().unwrap();
                assert_eq!(
                    before.document_graph().unwrap().objects.as_slice(),
                    &graph.objects[..5]
                );
                for row in &graph.objects[5..] {
                    assert_eq!(row.layer.0, uuid(11));
                }
                assert_eq!(change["document_upserted"].as_array().unwrap().len(), 4);
            } else {
                assert!(after.document_graph().is_none());
            }
            cold_history(&mut r, d, rev + 1, &before, &after);
        }
    }
}

#[test]
fn oblique_source_extrusion_preserves_analytic_profiles_and_face_scope() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "m2-oblique";
    let rev = setup(&mut r, d, placement());
    let frame = Plane {
        origin: Vec3::new(3., 4., 5.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    let frame_json = serde_json::to_value(RigidPlacement::try_from(frame).unwrap()).unwrap();
    let mut sheet = profile();
    sheet["frame"] = frame_json.clone();
    let source = vec![
        item(
            301,
            json!({"type":"planar_srf","id":"wall-sheet","profile":sheet}),
        ),
        item(
            302,
            json!({"type":"arc","id":"arc","placement":placement(),"radius":2.,"angles":{"min":0.,"max":std::f64::consts::FRAC_PI_2}}),
        ),
        item(
            303,
            json!({"type":"nurbs_curve","id":"spline","degree":2,"knots":[0.,0.,0.,1.,1.,1.],"controls":[[0.,0.,0.,1.],[1.,2.,0.,1.],[2.,0.,0.,1.]],"closed":false}),
        ),
        item(
            304,
            json!({"type":"nurbs_curve","id":"weighted","degree":1,"knots":[0.,0.,1.,2.,3.,4.,4.],"controls":[[0.,0.,0.,1.],[4.,0.,0.,2.],[4.,3.,0.,1.],[0.,3.,0.,2.],[0.,0.,0.,1.]],"closed":true}),
        ),
    ];
    assert_eq!(exec(&mut r, d, rev, batch(11, source))["revision"], rev + 1);
    let rev = rev + 1;
    let before = native(&mut r, d, rev);
    let readback = read(&mut r, d, rev);
    let flag = |id: &str| {
        readback["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["entityId"] == id)
            .unwrap()["display"]["planarSheet"]
            .clone()
    };
    assert_eq!(flag("wall-sheet"), true);
    assert_eq!(flag("solid"), false);
    let normal = |id: &str| {
        readback["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["entityId"] == id)
            .unwrap()["display"]["planarSheetNormal"]
            .clone()
    };
    assert_eq!(normal("wall-sheet"), json!([1.0, 0.0, 0.0]));
    assert_eq!(normal("solid"), Value::Null);
    let frozen = archive(&mut r, d, rev);
    let tangent = extrusion(
        Some(12),
        vec![source_row(
            json!({"kind":"sheet","body":"wall-sheet"}),
            "tangent-result",
            Some(401),
        )],
        pt(0., 2., 0.),
    );
    assert_eq!(exec(&mut r, d, rev, tangent)["ok"], false);
    assert_eq!(archive(&mut r, d, rev), frozen);
    let face = top(body(&before, "solid"), 4.);
    let delta = pt(2., 0.25, 1.);
    let rows = vec![
        source_row(
            json!({"kind":"sheet","body":"wall-sheet"}),
            "wall-result",
            Some(401),
        ),
        source_row(json!({"kind":"curve","id":"arc"}), "arc-result", Some(402)),
        source_row(
            json!({"kind":"curve","id":"spline"}),
            "spline-result",
            Some(403),
        ),
        source_row(
            json!({"kind":"curve","id":"weighted"}),
            "weighted-result",
            Some(404),
        ),
        source_row(
            json!({"kind":"face","body":"solid","face":face}),
            "face-result",
            Some(405),
        ),
    ];
    let change = preview_commit(&mut r, d, rev, extrusion(Some(12), rows, delta));
    assert_eq!(change["upserted"].as_array().unwrap().len(), 5);
    let after = native(&mut r, d, rev + 1);
    for id in ["wall-sheet", "arc", "spline", "weighted", "solid", "other"] {
        let k = EntityIdV2(id.into());
        assert_eq!(before.entity(&k), after.entity(&k));
    }
    assert_eq!(body(&after, "wall-result").shells[0].kind, ShellKind::Outer);
    assert_eq!(body(&after, "arc-result").shells[0].kind, ShellKind::Open);
    assert_eq!(
        body(&after, "spline-result").shells[0].kind,
        ShellKind::Open
    );
    assert_eq!(
        body(&after, "weighted-result").shells[0].kind,
        ShellKind::Open
    );
    assert_eq!(body(&after, "face-result").shells[0].kind, ShellKind::Outer);
    assert!(
        (tomo_nurbs::brep::v2::measure::measure(body(&after, "wall-result"))
            .unwrap()
            .volume
            - 24.)
            .abs()
            < 1e-8
    );
    assert!(
        (tomo_nurbs::brep::v2::measure::measure(body(&after, "face-result"))
            .unwrap()
            .volume
            - 48.)
            .abs()
            < 1e-8
    );
    // Probe the actual native surface supports, not a rendered trace. Both
    // open outputs must retain the base curve and its translated copy.
    let arc_body = body(&after, "arc-result");
    let Surface3D::NurbsSurface {
        surface: arc_surface,
    } = &arc_body.faces[0].surface
    else {
        panic!("arc output must be a native rational extrusion surface")
    };
    let spline_body = body(&after, "spline-result");
    let Surface3D::NurbsSurface {
        surface: spline_surface,
    } = &spline_body.faces[0].surface
    else {
        panic!("spline output must retain its actual NURBS support")
    };
    let tomo_nurbs::brep::v2::command::KernelEntityV2::Curve {
        curve: tomo_nurbs::brep::v2::Curve3D::NurbsCurve { curve },
        ..
    } = before.entity(&EntityIdV2("spline".into())).unwrap()
    else {
        panic!("source must be native NURBS")
    };
    let delta = Vec3::new(2., 0.25, 1.);
    for i in 0..=8 {
        let t = i as f64 / 8.;
        let (a, b) = arc_surface.domain_u();
        let u = a + (b - a) * t;
        let (v0, v1) = arc_surface.domain_v();
        let p = arc_body
            .placement
            .world_point(arc_surface.evaluate(u, v0))
            .unwrap();
        let q = arc_body
            .placement
            .world_point(arc_surface.evaluate(u, v1))
            .unwrap();
        assert!((p.length() - 2.).abs() < 1e-9 && p.z.abs() < 1e-9 && p.x >= -1e-9 && p.y >= -1e-9);
        assert!((q - p).distance(delta) < 1e-9);
        let (a, b) = spline_surface.domain_u();
        let u = a + (b - a) * t;
        let (v0, v1) = spline_surface.domain_v();
        let source = curve.evaluate(u);
        let p = spline_body
            .placement
            .world_point(spline_surface.evaluate(u, v0))
            .unwrap();
        let q = spline_body
            .placement
            .world_point(spline_surface.evaluate(u, v1))
            .unwrap();
        assert!(p.distance(source) < 1e-9);
        assert!(q.distance(source + delta) < 1e-9);
    }
    cold_history(&mut r, d, rev + 1, &before, &after);
}

#[test]
fn extrusion_rejects_protected_source_or_destination_and_bad_identity_atomically() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "m2-extrude-protected";
    let rev = setup(&mut r, d, placement());
    assert_eq!(
        exec(
            &mut r,
            d,
            rev,
            batch(
                11,
                vec![
                    item(
                        301,
                        json!({"type":"line","id":"locked-line","start":pt(0.,0.,0.),"end":pt(2.,0.,0.)})
                    ),
                    item(
                        302,
                        json!({"type":"planar_srf","id":"sheet","profile":profile()})
                    )
                ]
            )
        )["revision"],
        rev + 1
    );
    assert_eq!(
        exec(
            &mut r,
            d,
            rev + 1,
            create(
                303,
                12,
                json!({"type":"line","id":"writable","start":pt(0.,0.,0.),"end":pt(0.,2.,0.)})
            )
        )["revision"],
        rev + 2
    );
    let rev = rev + 2;
    let rows = [
        source_row(json!({"kind":"curve","id":"writable"}), "out", Some(401)),
        source_row(
            json!({"kind":"curve","id":"locked-line"}),
            "out2",
            Some(402),
        ),
    ];
    let frozen = archive(&mut r, d, rev);
    for bad in [
        extrusion(None, rows.to_vec(), pt(0., 0., 2.)),
        extrusion(
            Some(12),
            vec![rows[0].clone(), rows[0].clone()],
            pt(0., 0., 2.),
        ),
        extrusion(Some(12), rows.to_vec(), pt(0., 0., 0.)),
        extrusion(
            Some(12),
            vec![source_row(
                json!({"kind":"curve","id":"writable"}),
                "solid",
                Some(403),
            )],
            pt(0., 0., 2.),
        ),
        extrusion(
            Some(12),
            vec![source_row(
                json!({"kind":"sheet","body":"solid"}),
                "bad",
                Some(403),
            )],
            pt(0., 0., 2.),
        ),
    ] {
        assert_eq!(exec(&mut r, d, rev, bad)["ok"], false);
        assert_eq!(archive(&mut r, d, rev), frozen);
    }
    assert_eq!(
        exec(
            &mut r,
            d,
            rev,
            doc(
                "layer",
                json!([{"kind":"set_locked","id":uuid(10),"locked":true}])
            )
        )["revision"],
        rev + 1
    );
    let rev = rev + 1;
    let frozen = archive(&mut r, d, rev);
    for bad in [
        extrusion(Some(12), rows.to_vec(), pt(0., 0., 2.)),
        extrusion(Some(11), vec![rows[0].clone()], pt(0., 0., 2.)),
    ] {
        assert_eq!(
            exec(
                &mut r,
                d,
                rev,
                json!({"type":"preview","owner":"m2-blocked","base_revision":rev,"edit":bad})
            )["ok"],
            false
        );
        assert_eq!(exec(&mut r, d, rev, bad)["ok"], false);
        assert_eq!(archive(&mut r, d, rev), frozen);
    }
    let before = native(&mut r, d, rev);
    let change = preview_commit(
        &mut r,
        d,
        rev,
        extrusion(Some(12), vec![rows[0].clone()], pt(0., 0., 2.)),
    );
    assert_eq!(change["upserted"], json!(["out"]));
    let after = native(&mut r, d, rev + 1);
    cold_history(&mut r, d, rev + 1, &before, &after);
}

#[test]
fn line_to_planar_sheet_to_solid_is_two_real_atomic_edits() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "line-sheet-solid";
    let rev = setup(&mut r, d, placement());
    assert_eq!(
        exec(
            &mut r,
            d,
            rev,
            create(
                301,
                11,
                json!({"type":"line","id":"line","start":pt(1.,2.,3.),"end":pt(4.,6.,3.)})
            )
        )["revision"],
        rev + 1
    );
    let rev = rev + 1;
    let before = native(&mut r, d, rev);
    let first = extrusion(
        Some(12),
        vec![source_row(
            json!({"kind":"curve","id":"line"}),
            "new-sheet",
            Some(401),
        )],
        pt(0., 0., 2.),
    );
    preview_commit(&mut r, d, rev, first);
    let sheet = native(&mut r, d, rev + 1);
    let result = read(&mut r, d, rev + 1);
    let display = &result["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["entityId"] == "new-sheet")
        .unwrap()["display"];
    assert_eq!(
        display["planarSheet"], true,
        "line extrusion must retain a real planar sheet, not a triangle or fake planar flag"
    );
    assert_eq!(body(&sheet, "new-sheet").shells[0].kind, ShellKind::Open);
    assert!(matches!(
        body(&sheet, "new-sheet").faces[0].surface,
        Surface3D::Plane { .. }
    ));
    assert_eq!(
        before.entity(&EntityIdV2("line".into())),
        sheet.entity(&EntityIdV2("line".into()))
    );
    let actual = body(&sheet, "new-sheet");
    for p in [
        Vec3::new(1., 2., 3.),
        Vec3::new(4., 6., 3.),
        Vec3::new(1., 2., 5.),
        Vec3::new(4., 6., 5.),
    ] {
        assert!(actual.vertices.iter().any(|v| actual
            .placement
            .world_point(v.position)
            .unwrap()
            .distance(p)
            < 1e-9));
    }
    let second = extrusion(
        Some(12),
        vec![source_row(
            json!({"kind":"sheet","body":"new-sheet"}),
            "new-solid",
            Some(402),
        )],
        pt(1.6, -1.2, 0.),
    );
    preview_commit(&mut r, d, rev + 1, second);
    let after = native(&mut r, d, rev + 2);
    assert_eq!(body(&after, "new-solid").shells[0].kind, ShellKind::Outer);
    assert!(
        (tomo_nurbs::brep::v2::measure::measure(body(&after, "new-solid"))
            .unwrap()
            .volume
            - 20.)
            .abs()
            < 1e-8
    );
    assert_eq!(
        sheet.entity(&EntityIdV2("new-sheet".into())),
        after.entity(&EntityIdV2("new-sheet".into()))
    );
    cold_history(&mut r, d, rev + 2, &sheet, &after);
}

#[test]
fn rational_four_span_curve_extrudes_uncapped_around_actual_shared_seams() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "p0-spline-shell";
    let rev = setup(&mut r, d, placement());
    let e = tomo_nurbs::nurbs_ellipse(Plane::xy(), 3., 2.).unwrap();
    let controls: Vec<_> = e
        .control_points
        .iter()
        .map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight])
        .collect();
    let cmd = json!({"type":"nurbs_curve","id":"loop","degree":2,"knots":e.knots,"controls":controls,"closed":true});
    assert_eq!(
        exec(&mut r, d, rev, create(301, 11, cmd))["revision"],
        rev + 1
    );
    let before = native(&mut r, d, rev + 1);
    let rows = vec![source_row(
        json!({"kind":"curve","id":"loop"}),
        "uncapped",
        Some(402),
    )];
    preview_commit(
        &mut r,
        d,
        rev + 1,
        extrusion(Some(11), rows, pt(0.5, 0., 2.)),
    );
    let after = native(&mut r, d, rev + 2);
    let shell = body(&after, "uncapped");
    assert_eq!(shell.shells.len(), 1);
    assert_eq!(shell.shells[0].kind, ShellKind::Open);
    assert_eq!(shell.faces.len(), 4);
    assert_eq!(shell.coedges.iter().filter(|e| e.twin.is_some()).count(), 8);
    assert_eq!(shell.coedges.iter().filter(|e| e.twin.is_none()).count(), 8);
    assert_eq!(
        after.entity(&EntityIdV2("loop".into())),
        before.entity(&EntityIdV2("loop".into()))
    );
    cold_history(&mut r, d, rev + 2, &before, &after);
}
