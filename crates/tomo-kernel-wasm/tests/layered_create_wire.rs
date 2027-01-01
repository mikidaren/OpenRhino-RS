use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

fn uid(i: u32) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}
fn call(r: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let input = request.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_LAYER_CREATE_WITNESS").is_some() {
        println!("LAYER_CREATE_WITNESS {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    call(
        r,
        doc,
        "execute",
        json!({"expectedRevision":revision,"command":command}),
    )
}
fn edit(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    let reply = execute(r, doc, revision, command);
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn layer(i: u32, parent: Option<u32>) -> Value {
    json!({"id":uid(i),"name":format!("Layer {i}"),"parent":parent.map(uid),"material":null,
        "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true})
}
fn doc_edit(kind: &str, payload: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":payload}})
}
fn create(object: u32, target: u32, geometry: Value) -> Value {
    doc_edit(
        "create_on_layer",
        json!({"object_id":uid(object),"layer":uid(target),"geometry":geometry}),
    )
}
fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = call(r, doc, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    let reply = call(
        r,
        doc,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.001}),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
fn assert_same_scene(a: &Value, b: &Value) {
    assert_eq!(a["views"], b["views"]);
    assert_eq!(a["documentGraph"], b["documentGraph"]);
}
#[test]
fn layered_create_is_one_native_transaction_with_cold_history_and_preview() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "layer-create-proof";
    let cold = "layer-create-cold";
    let line = create(
        20,
        11,
        json!({"type":"line","id":"line-on-layer",
        "start":{"x":0.,"y":0.,"z":0.},"end":{"x":2.,"y":0.,"z":0.}}),
    );
    let block = create(
        21,
        11,
        json!({"type":"box","id":"box-on-layer",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":2.,"depth":3.,"height":4.}),
    );
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
    let empty = checkpoint(&mut r, doc, 0);
    assert_eq!(execute(&mut r, doc, 0, line.clone())["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 0), empty);
    assert_eq!(
        edit(&mut r, doc, 0, doc_edit("initialize", layer(10, None)))["revision"],
        1
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            1,
            doc_edit(
                "layer",
                json!([{"kind":"create","layer":layer(11,Some(10))}])
            )
        )["revision"],
        2
    );
    let base = read(&mut r, doc, 2);
    let born = edit(&mut r, doc, 2, line.clone());
    assert_eq!(born["revision"], 3);
    let change = &born["result"]["reply"]["output"]["change"];
    assert_eq!(change["upserted"], json!(["line-on-layer"]));
    assert_eq!(change["document_upserted"], json!([uid(20)]));
    assert_eq!(change["document_changed"], true);
    let after_line = read(&mut r, doc, 3);
    assert_eq!(after_line["undoDepth"], 3);
    assert_eq!(after_line["documentGraph"]["objects"][0]["id"], uid(20));
    assert_eq!(after_line["documentGraph"]["objects"][0]["layer"], uid(11));
    assert_eq!(
        after_line["documentGraph"]["objects"][0]["material_source"],
        "layer"
    );
    let archive = checkpoint(&mut r, doc, 3);
    assert_eq!(
        call(&mut r, cold, "stage_open", json!({"archive":archive}))["revision"],
        3
    );
    assert_eq!(read(&mut r, cold, 3), after_line);
    assert_eq!(checkpoint(&mut r, cold, 3), archive);
    assert_eq!(edit(&mut r, cold, 3, json!({"type":"undo"}))["revision"], 4);
    assert_same_scene(&read(&mut r, cold, 4), &base);
    let undone = checkpoint(&mut r, cold, 4);
    assert_eq!(execute(&mut r, cold, 4, line.clone())["ok"], false);
    assert_eq!(checkpoint(&mut r, cold, 4), undone);
    assert_eq!(edit(&mut r, cold, 4, json!({"type":"redo"}))["revision"], 5);
    assert_same_scene(&read(&mut r, cold, 5), &after_line);
    assert_eq!(checkpoint(&mut r, doc, 3), archive);

    let preview_cmd = json!({"type":"preview","owner":"pointer","base_revision":3,"edit":block});
    let previewed = edit(&mut r, doc, 3, preview_cmd.clone());
    assert_eq!(previewed["revision"], 3);
    assert_eq!(
        previewed["result"]["reply"]["output"]["change"]["document_upserted"],
        json!([uid(21)])
    );
    let lease = previewed["result"]["reply"]["output"]["lease"].clone();
    let target = json!({"expectedRevision":3,"chordTolerance":0.001,"entityIds":["box-on-layer"],"previewLease":lease});
    let p = call(&mut r, doc, "read", target.clone());
    assert_eq!(p["ok"], true, "{p}");
    assert!(p["result"].get("documentGraph").is_none());
    assert_eq!(p["result"]["views"][0]["display"]["status"], "ready");
    assert_eq!(read(&mut r, doc, 3), after_line);
    assert_eq!(
        edit(
            &mut r,
            doc,
            3,
            json!({"type":"cancel_preview","lease":lease})
        )["revision"],
        3
    );
    assert_eq!(
        call(&mut r, doc, "read", target)["error"]["code"],
        "stalePreview"
    );
    assert_eq!(checkpoint(&mut r, doc, 3), archive);
    let again = edit(&mut r, doc, 3, preview_cmd);
    let lease = again["result"]["reply"]["output"]["lease"].clone();
    assert_eq!(
        edit(
            &mut r,
            doc,
            3,
            json!({"type":"commit_preview","lease":lease})
        )["revision"],
        4
    );
    let committed = read(&mut r, doc, 4);
    assert_eq!(committed["undoDepth"], 4);
    let g = &committed["documentGraph"];
    assert_eq!(g["objects"][1]["id"], uid(21));
    assert_eq!(g["objects"][1]["layer"], uid(11));
    let resident = committed["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["entityId"] == "box-on-layer")
        .unwrap();
    assert_eq!(resident, &p["result"]["views"][0]);
    let delta = call(
        &mut r,
        doc,
        "read",
        json!({"expectedRevision":4,"chordTolerance":0.001,
        "baseRevision":3,"baseChordTolerance":0.001}),
    );
    assert_eq!(delta["result"]["views"], p["result"]["views"]);
    assert_eq!(delta["result"]["documentGraph"], *g);
    assert_eq!(edit(&mut r, doc, 4, json!({"type":"undo"}))["revision"], 5);
    assert_same_scene(&read(&mut r, doc, 5), &after_line);
    assert_eq!(edit(&mut r, doc, 5, json!({"type":"redo"}))["revision"], 6);
    assert_same_scene(&read(&mut r, doc, 6), &committed);
    let point = create(
        23,
        11,
        json!({"type":"point","id":"point-on-layer","point":{"x":6.,"y":7.,"z":8.}}),
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            6,
            doc_edit(
                "layer",
                json!([{"kind":"set_locked","id":uid(10),"locked":true}])
            )
        )["revision"],
        7
    );
    let locked = checkpoint(&mut r, doc, 7);
    assert_eq!(execute(&mut r, doc, 7, point.clone())["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 7), locked);
    assert_eq!(edit(&mut r, doc, 7, json!({"type":"undo"}))["revision"], 8);
    assert_eq!(edit(&mut r, doc, 8, point)["revision"], 9);
    assert_eq!(
        edit(
            &mut r,
            doc,
            9,
            create(
                24,
                11,
                json!({"type":"box_mm","id":"mm-on-layer",
        "origin_mm":[10000,0,0],"size_mm":[150,600,3001]})
            )
        )["revision"],
        10
    );
    let all = read(&mut r, doc, 10);
    assert_eq!(all["undoDepth"], 6);
    assert_eq!(all["documentGraph"]["objects"].as_array().unwrap().len(), 4);
    assert!(all["views"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["display"]["status"] == "ready"));
    let existing = checkpoint(&mut r, doc, 10);
    assert_eq!(
        execute(
            &mut r,
            doc,
            10,
            create(
                25,
                99,
                json!({"type":"point","id":"bad-layer",
        "point":{"x":9.,"y":8.,"z":7.}})
            )
        )["ok"],
        false
    );
    assert_eq!(checkpoint(&mut r, doc, 10), existing);
    assert_eq!(
        edit(
            &mut r,
            doc,
            10,
            doc_edit(
                "layer",
                json!([{"kind":"set_visibility","id":uid(10),"visible":false}])
            )
        )["revision"],
        11
    );
    let hidden = checkpoint(&mut r, doc, 11);
    assert_eq!(
        execute(
            &mut r,
            doc,
            11,
            create(
                25,
                11,
                json!({"type":"point","id":"bad-hidden",
        "point":{"x":9.,"y":8.,"z":7.}})
            )
        )["ok"],
        false
    );
    assert_eq!(checkpoint(&mut r, doc, 11), hidden);
}

#[test]
fn authored_polyline_is_one_curve_on_one_layer_with_cold_atomic_history() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "layered-polyline-live";
    let loose = "layered-polyline-reference";
    let cold = "layered-polyline-cold";
    let points = json!([
        {"x":0.,"y":0.,"z":0.},{"x":4.,"y":0.,"z":0.},
        {"x":4.,"y":3.,"z":0.},{"x":0.,"y":3.,"z":0.}
    ]);
    let open = json!({"type":"polyline","id":"open-poly","points":points,"closed":false});
    let closed = json!({"type":"polyline","id":"closed-poly","points":points,"closed":true});
    let authored_open = create(21,11,open.clone());
    let authored_closed = create(22,11,closed.clone());
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"],0);
    let empty = checkpoint(&mut r,doc,0);
    assert_eq!(execute(&mut r,doc,0,authored_open.clone())["ok"],false);
    assert_eq!(checkpoint(&mut r,doc,0),empty);
    assert_eq!(edit(&mut r,doc,0,doc_edit("initialize",layer(10,None)))["revision"],1);
    assert_eq!(edit(&mut r,doc,1,doc_edit("layer",json!([{"kind":"create","layer":layer(11,Some(10))}])))["revision"],2);
    let sentinel = create(20,10,json!({"type":"point","id":"independent-point","point":{"x":9.,"y":8.,"z":7.}}));
    assert_eq!(edit(&mut r,doc,2,sentinel)["revision"],3);
    let base = read(&mut r,doc,3);

    // Same existing native curve command in an independent unowned document.
    assert_eq!(call(&mut r,loose,"open",json!({}))["revision"],0);
    assert_eq!(edit(&mut r,loose,0,open)["revision"],1);
    assert_eq!(edit(&mut r,loose,1,closed)["revision"],2);
    let reference = read(&mut r,loose,2);

    for (rev, object, entity, cmd) in [
        (3,21,"open-poly",authored_open.clone()),
        (4,22,"closed-poly",authored_closed.clone()),
    ] {
        let before = checkpoint(&mut r,doc,rev);
        let draft = edit(&mut r,doc,rev,json!({
            "type":"preview","owner":"polyline-pointer","base_revision":rev,"edit":cmd
        }));
        assert_eq!(draft["revision"],rev);
        let output=&draft["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"],json!([entity]));
        assert_eq!(output["change"]["document_upserted"],json!([uid(object)]));
        let lease=output["lease"].clone();
        let target=json!({"expectedRevision":rev,"chordTolerance":0.001,"entityIds":[entity],"previewLease":lease});
        let preview=call(&mut r,doc,"read",target.clone());
        assert_eq!(preview["ok"],true,"{preview}");
        assert!(preview["result"].get("documentGraph").is_none());
        assert_eq!(edit(&mut r,doc,rev,json!({"type":"cancel_preview","lease":lease}))["revision"],rev);
        assert_eq!(call(&mut r,doc,"read",target)["error"]["code"],"stalePreview");
        assert_eq!(checkpoint(&mut r,doc,rev),before);
        let reply = edit(&mut r,doc,rev,cmd);
        let change = &reply["result"]["reply"]["output"]["change"];
        assert_eq!(reply["revision"],rev+1);
        assert_eq!(change["document_changed"],true);
        assert_eq!(change["upserted"],json!([entity]));
        assert_eq!(change["removed"],json!([]));
        assert_eq!(change["document_upserted"],json!([uid(object)]));
        let scene = read(&mut r,doc,rev+1);
        assert_eq!(scene["undoDepth"],rev+1);
        let row = scene["documentGraph"]["objects"].as_array().unwrap().iter()
            .find(|o| o["id"]==uid(object)).unwrap();
        assert_eq!(row["layer"],uid(11));
        assert_eq!(row["entityId"],entity);
        assert_eq!(row["material_source"],"layer");
        assert_eq!(row["owner"],json!({"kind":"model"}));
        let view = |r: &Value| r["views"].as_array().unwrap().iter().find(|v|v["entityId"]==entity).unwrap().clone();
        assert_eq!(view(&scene),view(&reference)); // same native display projection
        assert_eq!(preview["result"]["views"],json!([view(&scene)]));
        assert_eq!(view(&scene)["display"]["kind"],"curve");
        assert_eq!(view(&scene)["display"]["status"],"ready");
    }

    let after = read(&mut r,doc,5);
    let archive = checkpoint(&mut r,doc,5);
    let authored_archive:Value=serde_json::from_str(&archive).unwrap();
    let reference_archive:Value=serde_json::from_str(&checkpoint(&mut r,loose,2)).unwrap();
    for (entity,n,closed) in [("open-poly",4,false),("closed-poly",5,true)] {
        let curve = |a:&Value| a["snapshots"].as_array().unwrap().iter().find(|s|s["id"]==entity).unwrap().clone();
        let snapshot=curve(&authored_archive);
        assert_eq!(snapshot,curve(&reference_archive)); // exact persisted control net, not tessellation
        assert_eq!(snapshot["kind"],"nurbs_curve");
        assert_eq!(snapshot["degree"],1);
        assert_eq!(snapshot["closed"],closed);
        assert_eq!(snapshot["controls"].as_array().unwrap().len(),n);
        assert_eq!(snapshot["knots"].as_array().unwrap().len(),n+2);
    }
    assert_eq!(after["views"].as_array().unwrap().len(),3);
    assert_eq!(after["documentGraph"]["objects"].as_array().unwrap().len(),3);
    assert_eq!(call(&mut r,cold,"stage_open",json!({"archive":archive}))["revision"],5);
    assert_eq!(checkpoint(&mut r,cold,5),archive);
    assert_eq!(read(&mut r,cold,5),after);
    assert_eq!(edit(&mut r,cold,5,json!({"type":"undo"}))["revision"],6);
    let only_open = read(&mut r,cold,6);
    assert_eq!(only_open["views"].as_array().unwrap().len(),2);
    assert_eq!(only_open["documentGraph"]["objects"].as_array().unwrap().len(),2);
    assert!(!only_open["views"].as_array().unwrap().iter().any(|v|v["entityId"]=="closed-poly"));
    assert!(!only_open["documentGraph"]["objects"].as_array().unwrap().iter().any(|o|o["id"]==uid(22)));
    assert_eq!(edit(&mut r,cold,6,json!({"type":"undo"}))["revision"],7);
    assert_same_scene(&read(&mut r,cold,7),&base);
    // Retired entity and object UUID must not be silently reused after Undo.
    let undone = checkpoint(&mut r,cold,7);
    assert_eq!(execute(&mut r,cold,7,authored_closed)["ok"],false);
    assert_eq!(checkpoint(&mut r,cold,7),undone);
    assert_eq!(edit(&mut r,cold,7,json!({"type":"redo"}))["revision"],8);
    assert_same_scene(&read(&mut r,cold,8),&only_open);
    assert_eq!(edit(&mut r,cold,8,json!({"type":"redo"}))["revision"],9);
    assert_same_scene(&read(&mut r,cold,9),&after);
    assert_eq!(checkpoint(&mut r,doc,5),archive);
}

#[test]
fn authored_polyline_rejects_invalid_geometry_and_layer_without_orphan() {
    let mut r=KernelDocumentRegistryV2::default();
    let doc="layered-polyline-refusal";
    assert_eq!(call(&mut r,doc,"open",json!({}))["revision"],0);
    assert_eq!(edit(&mut r,doc,0,doc_edit("initialize",layer(10,None)))["revision"],1);
    let mut hidden=layer(12,Some(10));hidden["visible"]=json!(false);
    let mut locked=layer(14,Some(10));locked["locked"]=json!(true);
    assert_eq!(edit(&mut r,doc,1,doc_edit("layer",json!([
        {"kind":"create","layer":layer(11,Some(10))},
        {"kind":"create","layer":hidden},
        {"kind":"create","layer":layer(13,Some(12))},
        {"kind":"create","layer":locked},
        {"kind":"create","layer":layer(15,Some(14))}
    ])))["revision"],2);
    let p0=json!({"x":0.,"y":0.,"z":0.});
    let p1=json!({"x":2.,"y":0.,"z":0.});
    let p2=json!({"x":2.,"y":2.,"z":0.});
    let poly=json!({"type":"polyline","id":"probe","points":[p0,p1,p2],"closed":false});
    let base=checkpoint(&mut r,doc,2);
    for refused in [
        create(20,99,poly.clone()),
        create(20,13,poly.clone()),
        create(20,15,poly.clone()),
        create(20,11,json!({"type":"polyline","id":"probe","points":[p0,p0],"closed":false})),
        create(20,11,json!({"type":"polyline","id":"probe","points":[p0,p1,p0],"closed":false})),
        create(20,11,json!({"type":"polyline","id":"probe","points":[p0,p1],"closed":true})),
        create(20,11,json!({"type":"polyline","id":"probe","points":[p0,p1,{"x":4.,"y":0.,"z":0.}],"closed":true})),
        create(20,11,json!({"type":"polyline","id":"probe","points":[[0.,0.,0.],[1.,0.,0.]],"closed":false})),
        create(20,11,json!({"type":"polyline","id":"probe","points":[p0,p1],"closed":false,"extra":1})),
    ] {
        assert_eq!(execute(&mut r,doc,2,refused)["ok"],false);
        assert_eq!(checkpoint(&mut r,doc,2),base);
    }
    // Invalid previews also leave neither staged lease nor allocated identity.
    let rejected_preview=json!({"type":"preview","owner":"invalid-pointer","base_revision":2,"edit":create(20,13,poly.clone())});
    assert_eq!(execute(&mut r,doc,2,rejected_preview)["ok"],false);
    assert_eq!(checkpoint(&mut r,doc,2),base);
    let valid=create(20,11,poly);
    let born=edit(&mut r,doc,2,valid.clone());
    assert_eq!(born["revision"],3);
    let after=checkpoint(&mut r,doc,3);
    assert_eq!(execute(&mut r,doc,2,valid.clone())["ok"],false); // stale CAS
    assert_eq!(execute(&mut r,doc,3,valid)["ok"],false); // live identity collision
    assert_eq!(checkpoint(&mut r,doc,3),after);
}

#[test]
fn authored_polyline_serde_keeps_named_fields_and_caps_point_sequence() {
    use tomo_nurbs::brep::v2::session_document::AuthoredPrimitiveV2;
    let valid=r#"{"type":"polyline","id":"curve","points":[{"x":0,"y":0,"z":0},{"x":1,"y":1,"z":0}],"closed":false}"#;
    let parsed:AuthoredPrimitiveV2=serde_json::from_str(valid).unwrap();
    assert_eq!(serde_json::from_str::<AuthoredPrimitiveV2>(&serde_json::to_string(&parsed).unwrap()).unwrap(),parsed);
    for bad in [
        r#"["polyline","curve",[[0,0,0],[1,1,0]],false]"#,
        r#"{"type":"polyline","id":"curve","points":[{"x":0,"x":0,"y":0,"z":0},{"x":1,"y":1,"z":0}],"closed":false}"#,
        r#"{"type":"polyline","id":"curve","points":[{"x":0,"y":0,"z":0},{"x":1,"y":1,"z":0}],"closed":false,"closed":true}"#,
        r#"{"type":"polyline","id":"curve","points":[{"x":0,"y":0,"z":0},{"x":1,"y":1,"z":0}]}"#,
    ] {assert!(serde_json::from_str::<AuthoredPrimitiveV2>(bad).is_err(),"{bad}");}
    // The same bounded native point reader as KernelCommandV2::Polyline.
    // This is parse-only and deliberately not written to RPC witness logs.
    let too_many=json!({"type":"polyline","id":"curve","points":vec![json!({"x":0.,"y":0.,"z":0.});65_537],"closed":false});
    assert!(serde_json::from_str::<AuthoredPrimitiveV2>(&too_many.to_string()).is_err());
}

#[test]
fn passive_box_drafts_are_exact_and_leave_no_lease_or_history() {
    let mut r = KernelDocumentRegistryV2::default();
    for (doc, authored) in [("passive-box", false), ("passive-layer-box", true)] {
        assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
        let rev = if authored {
            assert_eq!(edit(&mut r, doc, 0, doc_edit("initialize", layer(10, None)))["revision"], 1); 1
        } else { 0 };
        let before = checkpoint(&mut r, doc, rev);
        let mut final_command = json!(null);
        let mut last_display = json!(null);
        for h in 1..=40 {
            let geometry = if authored { json!({"type":"box","id":"hover-box","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":2.,"depth":3.,"height":h as f64/20.}) }
                else { json!({"type":"box_mm","id":"hover-box","origin_mm":[0,0,-1000],"size_mm":[2000,3000,h*50]}) };
            let command = if authored { create(20,10,geometry) } else { geometry };
            let draft = call(&mut r, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.001,"boxDraft":command}));
            assert_eq!(draft["ok"], true, "{draft}"); assert_eq!(draft["revision"], rev);
            assert_eq!(draft["result"]["undoDepth"], rev);
            assert_eq!(draft["result"]["views"].as_array().unwrap().len(), 1);
            assert_eq!(draft["result"]["views"][0]["entityId"], "hover-box");
            assert_eq!(draft["result"]["views"][0]["display"]["status"], "ready");
            last_display = draft["result"]["views"][0]["display"].clone();
            final_command = command;
        }
        assert_eq!(checkpoint(&mut r, doc, rev), before);
        let wrong = call(&mut r, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.001,"boxDraft":{"type":"undo"}}));
        assert_eq!(wrong["ok"], false);
        let mixed = call(&mut r, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.001,"entityId":"hover-box","boxDraft":final_command}));
        assert_eq!(mixed["ok"], false);
        assert_eq!(checkpoint(&mut r, doc, rev), before);
        assert_eq!(edit(&mut r, doc, rev, final_command)["revision"], rev+1);
        let committed = read(&mut r, doc, rev+1);
        assert_eq!(committed["undoDepth"], rev+1);
        assert_eq!(committed["views"][0]["display"], last_display);
        assert_eq!(edit(&mut r, doc, rev+1, json!({"type":"undo"}))["revision"], rev+2);
        assert_eq!(read(&mut r, doc, rev+2)["views"].as_array().unwrap().len(),0);
        assert_eq!(edit(&mut r, doc, rev+2, json!({"type":"redo"}))["revision"], rev+3);
        assert_eq!(read(&mut r, doc, rev+3)["views"][0]["display"], last_display);
    }
}

#[test]
fn passive_point_creation_drafts_never_lease_allocate_or_provision_until_commit() {
    let mut r = KernelDocumentRegistryV2::default();
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let geometries = [
        json!({"type":"cylinder","id":"hover-body","placement":placement,"radius":2.,"height":1.25}),
        json!({"type":"cone","id":"hover-body","placement":placement,"radius":2.,"height":1.25}),
        json!({"type":"planar_srf","id":"hover-body","profile":{"frame":placement,"outer":[
            {"kind":"line","start":[0.,0.],"end":[2.,0.]},{"kind":"line","start":[2.,0.],"end":[2.,1.25]},
            {"kind":"line","start":[2.,1.25],"end":[0.,1.25]},{"kind":"line","start":[0.,1.25],"end":[0.,0.]}],"holes":[]}}),
        json!({"type":"loft_sections","id":"hover-body","sections":[
            {"degree":1,"knots":[0.,0.,1.,1.],"controls":[[-2.,0.,0.,1.],[0.,0.,0.,1.]]},
            {"degree":1,"knots":[0.,0.,1.,1.],"controls":[[-2.,0.,1.25,1.],[0.,1.,0.,1.]]}]}),
    ];
    for geometry in geometries {
        for mode in ["raw", "existing", "new"] {
            let doc = format!("passive-{}-{mode}", geometry["type"].as_str().unwrap());
            let doc = doc.as_str();
            assert_eq!(call(&mut r,doc,"open",json!({}))["revision"],0);
            let rev = if mode == "existing" { edit(&mut r,doc,0,doc_edit("initialize",layer(10,None))); 1 } else { 0 };
            let command = match mode {
                "raw" => geometry.clone(),
                "existing" => create(20,10,geometry.clone()),
                _ => doc_edit("create_on_new_layer",json!({"layer":layer(11,None),"object_id":uid(20),"geometry":geometry})),
            };
            let before = checkpoint(&mut r,doc,rev);
            let before_read = read(&mut r,doc,rev);
            let draft = |r: &mut KernelDocumentRegistryV2| call(r,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"creationDraft":command}));
            let first = draft(&mut r);
            assert_eq!(first["ok"],true,"{first}");
            assert_eq!(first["revision"],rev);
            assert_eq!(first["result"]["undoDepth"],rev);
            assert_eq!(first["result"]["redoDepth"],0);
            let views = first["result"]["views"].as_array().unwrap();
            assert_eq!(views.len(),1);
            assert_eq!(views[0]["entityId"],"hover-body");
            assert_eq!(views[0]["display"]["kind"],"body");
            assert_eq!(views[0]["display"]["status"],"ready");
            assert_eq!(draft(&mut r),first);
            assert_eq!(checkpoint(&mut r,doc,rev),before);
            assert_eq!(read(&mut r,doc,rev),before_read);
            let mixed = call(&mut r,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"creationDraft":command,"entityId":"hover-body"}));
            assert_eq!(mixed["ok"],false);
            let mixed = call(&mut r,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"creationDraft":command,"boxDraft":{"type":"undo"}}));
            assert_eq!(mixed["ok"],false);
            let wrong = call(&mut r,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"creationDraft":{"type":"undo"}}));
            assert_eq!(wrong["ok"],false);
            if mode == "existing" {
                let invalid_layer = create(20,99,geometry.clone());
                assert_eq!(call(&mut r,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001,"creationDraft":invalid_layer}))["ok"],false);
            }
            let held = edit(&mut r,doc,rev,json!({"type":"preview","owner":"real-lease","base_revision":rev,"edit":command}));
            assert_eq!(draft(&mut r)["ok"],false);
            edit(&mut r,doc,rev,json!({"type":"cancel_preview","lease":held["result"]["reply"]["output"]["lease"]}));
            assert_eq!(draft(&mut r),first);
            assert_eq!(checkpoint(&mut r,doc,rev),before);
            assert_eq!(edit(&mut r,doc,rev,command)["revision"],rev+1);
            let after=read(&mut r,doc,rev+1);
            assert_eq!(after["undoDepth"],rev+1);
            assert_eq!(after["views"][0]["display"],views[0]["display"]);
            edit(&mut r,doc,rev+1,json!({"type":"undo"}));
            let undone=read(&mut r,doc,rev+2);
            assert_eq!(undone["views"],before_read["views"]);
            assert_eq!(undone["documentGraph"],before_read["documentGraph"]);
            edit(&mut r,doc,rev+2,json!({"type":"redo"}));
            assert_eq!(read(&mut r,doc,rev+3)["views"],after["views"]);
        }
    }
}
