use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

fn call(registry: &mut KernelDocumentRegistryV2, op: &str, extra: Value) -> Value {
    let mut request = json!({"protocolVersion": 2, "documentId": "array-proof", "op": op});
    request.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let input = request.to_string();
    let output = run_session_command_v2(registry, &input);
    if std::env::var_os("TOMO_V2_PREVIEW_WITNESS").is_some() {
        println!("PREVIEW_WITNESS {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn execute(registry: &mut KernelDocumentRegistryV2, revision: u64, command: Value) -> Value {
    call(registry,"execute",json!({"expectedRevision":revision,"command":command}))
}

#[test]
fn mixed_exact_array_serves_all_targeted_preview_outputs_and_commits_once() {
    for (count, line_source, point_source) in [(7, false, false), (256, true, false), (9, true, true)] {
        let mut r = KernelDocumentRegistryV2::default();
        assert_eq!(call(&mut r, "open", json!({}))["revision"], 0);
        assert_eq!(execute(&mut r, 0, json!({"type": "box", "id": "source",
            "placement": RigidPlacement::try_from(Plane::xy()).unwrap(),
            "width": 1.,"depth": 1.,"height": 1.}))["revision"], 1);
        let mut targets = vec![json!({"kind":"entity","id":"source"})];
        let mut kinds = vec!["body"];
        let mut rev = 1;
        if line_source {
            assert_eq!(execute(&mut r, rev, json!({"type": "line", "id": "source-line",
                "start":{"x":0.,"y":2.,"z":0.},"end":{"x":1.,"y":2.,"z":0.}}))["revision"], rev + 1);
            targets.push(json!({"kind":"entity","id":"source-line"}));
            kinds.push("curve");
            rev += 1;
        }
        if point_source {
            assert_eq!(execute(&mut r, rev, json!({"type": "point", "id": "source-point",
                "point":{"x":0.,"y":3.,"z":0.}}))["revision"], rev + 1);
            targets.push(json!({"kind":"entity","id":"source-point"}));
            kinds.push("point");
            rev += 1;
        }
        let full = json!({"expectedRevision":rev,"chordTolerance":0.001});
        let before = call(&mut r,"read",full.clone());
        let ids:Vec<_> = (0..count).map(|i| format!("array-{i:03}")).collect();
        let destinations:Vec<_> = ids.iter().map(|id| json!({"kind":"entity","entity_id":id})).collect();
        let command = json!({"type":"preview","owner":"front-end","base_revision":rev,"edit":{
            "type":"array_batch","targets":targets,"outputs":destinations,"pattern":{
                "kind":"linear","world_step":{"x":2., "y":0., "z":0.},"copies":count/targets.len()
            }
        }});
        let draft=execute(&mut r,rev,command.clone());
        assert_eq!(draft["revision"],rev,"{draft}");
        let output=&draft["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"],json!(ids));
        let lease=output["lease"].clone();
        let targeted=json!({"expectedRevision":rev,"chordTolerance":0.001,"entityIds":ids,"previewLease":lease});
        let preview=call(&mut r,"read",targeted.clone());
        assert_eq!(preview["ok"],true,"{preview}");
        assert!(preview["result"].get("documentGraph").is_none());
        let rows=preview["result"]["views"].as_array().unwrap();
        assert_eq!(rows.len(),count);
        for (i,row) in rows.iter().enumerate(){
            assert_eq!(row["entityId"],ids[i]);
            assert_eq!(row["display"]["kind"],kinds[i % kinds.len()]);
            if kinds[i % kinds.len()] == "point" {
                assert_eq!(row["display"]["point"],json!({"x":2. * ((i / kinds.len() + 1) as f64),"y":3.,"z":0.}));
            }
            assert_eq!(row["display"]["status"],"ready");
        }
        assert_eq!(call(&mut r,"read",full.clone()),before);
        assert_eq!(execute(&mut r,rev,json!({"type":"cancel_preview","lease":lease}))["revision"],rev);
        assert_eq!(call(&mut r,"read",targeted.clone())["error"]["code"],"stalePreview");
        assert_eq!(call(&mut r,"read",full.clone()),before);

        let draft=execute(&mut r,rev,command);
        let lease=draft["result"]["reply"]["output"]["lease"].clone();
        for (field,value,error) in [
            ("entityId",json!("source"),"previewScopeRejected"),
            ("previewLease",Value::Null,"previewScopeRejected"),
            ("entityIds",json!([]),"invalidRequest"),
            ("entityIds",json!(["array-000","array-000"]),"geometryRejected"),
            ("entityIds",json!((0..257).map(|i|format!("excess-{i}")).collect::<Vec<_>>()),"invalidRequest"),
        ] {
            let mut invalid=targeted.clone();
            invalid["previewLease"]=lease.clone();
            invalid[field]=value;
            assert_eq!(call(&mut r,"read",invalid)["error"]["code"],error);
        }
        let mut missing=targeted.clone();
        missing["entityIds"]=json!([&ids[0],"missing"]);
        missing["previewLease"]=lease.clone();
        assert_eq!(call(&mut r,"read",missing)["error"]["code"],"missingEntity");
        let commit=execute(&mut r,rev,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(commit["revision"],rev+1,"{commit}");
        let after=call(&mut r,"read",json!({"expectedRevision":rev+1,"chordTolerance":0.001}));
        assert_eq!(after["result"]["undoDepth"],rev+1);
        assert_eq!(after["result"]["views"].as_array().unwrap().len(),count+targets.len());
        assert_eq!(&after["result"]["views"].as_array().unwrap()[..count],rows);
        let delta=call(&mut r,"read",json!({"expectedRevision":rev+1,"chordTolerance":0.001,
            "baseRevision":rev,"baseChordTolerance":0.001}));
        assert_eq!(delta["result"]["baseRevision"],rev);
        assert_eq!(&delta["result"]["views"], &preview["result"]["views"]);
        assert_eq!(delta["result"]["removedEntityIds"],json!([]));
        assert_eq!(execute(&mut r,rev+1,json!({"type":"undo"}))["revision"],rev+2);
        assert_eq!(call(&mut r,"read",json!({"expectedRevision":rev+2,"chordTolerance":0.001}))["result"]["views"],
            before["result"]["views"]);
        let undo=call(&mut r,"read",json!({"expectedRevision":rev+2,"chordTolerance":0.001,
            "baseRevision":rev+1,"baseChordTolerance":0.001}));
        assert_eq!(undo["result"]["views"],json!([]));
        assert_eq!(undo["result"]["removedEntityIds"],json!(ids));
    }
}

#[test]
fn polar_angle_preview_wire_commits_once_and_rejects_duplicate_source_station() {
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut r, "open", json!({}))["revision"], 0);
    let p = |x: f64, y: f64, z: f64| json!({"x":x,"y":y,"z":z});
    assert_eq!(
        execute(
            &mut r,
            0,
            json!({"type":"line","id":"source",
        "start":p(3.,0.,1.),"end":p(4.,0.,1.)})
        )["revision"],
        1
    );
    assert_eq!(
        execute(
            &mut r,
            1,
            json!({"type":"box","id":"source-box",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
        "width":1.,"depth":2.,"height":3.})
        )["revision"],
        2
    );
    let ids: Vec<_> = (1..12)
        .flat_map(|i| ["a-line", "b-box"].map(move |k| format!("polar-{i:02}-{k}")))
        .collect();
    let outputs: Vec<_> = ids
        .iter()
        .map(|id| json!({"kind":"entity","entity_id":id}))
        .collect();
    let cmd = json!({"type":"array_batch","targets":[{"kind":"entity","id":"source"},{"kind":"entity","id":"source-box"}],
        "pattern":{"kind":"polar_angle","world_pivot":p(2.,-1.,0.),"world_axis":p(1.,2.,3.),
            "copies":11,"radians_step":std::f64::consts::TAU/12.},"outputs":outputs});
    let before = call(&mut r, "checkpoint", json!({"expectedRevision":2}));
    let mut bad = cmd.clone();
    bad["pattern"]["radians_step"] = json!(std::f64::consts::TAU / 11.);
    assert_eq!(execute(&mut r, 2, bad)["error"]["code"], "geometryRejected");
    for option in ["rotate", "z_offset"] {
        let mut unsupported = cmd.clone();
        unsupported["pattern"][option] = json!(false);
        assert_eq!(
            execute(&mut r, 2, unsupported)["error"]["code"],
            "invalidRequest"
        );
    }
    assert_eq!(
        call(&mut r, "checkpoint", json!({"expectedRevision":2})),
        before
    );
    let preview = execute(
        &mut r,
        2,
        json!({"type":"preview","base_revision":2,"owner":"polar-test","edit":cmd}),
    );
    assert_eq!(preview["ok"], true, "{preview}");
    let out = &preview["result"]["reply"]["output"];
    assert_eq!(out["change"]["upserted"], json!(ids));
    let lease = out["lease"].clone();
    let read = call(
        &mut r,
        "read",
        json!({"expectedRevision":2,"chordTolerance":0.001,"entityIds":ids,"previewLease":lease}),
    );
    assert_eq!(read["result"]["views"].as_array().unwrap().len(), 22);
    assert_eq!(
        execute(&mut r, 2, json!({"type":"commit_preview","lease":lease}))["revision"],
        3
    );
    let after = call(
        &mut r,
        "read",
        json!({"expectedRevision":3,"chordTolerance":0.001}),
    );
    let committed = after["result"]["views"].as_array().unwrap();
    assert_eq!(committed.len(), 24);
    assert_eq!(&committed[..22], read["result"]["views"].as_array().unwrap());
    let saved = call(&mut r, "checkpoint", json!({"expectedRevision":3}));
    assert_eq!(saved["ok"], true);
    let cold_id = "polar-cold";
    let mut fresh_host = KernelDocumentRegistryV2::default();
    let mut cold = |op: &str, mut extra: Value| {
        extra["documentId"] = json!(cold_id);
        call(&mut fresh_host, op, extra)
    };
    assert_eq!(cold("stage_open", json!({"archive":saved["result"]["archive"]}))["revision"],3);
    let reopened = cold("read", json!({"expectedRevision":3,"chordTolerance":0.001}));
    assert_eq!(reopened["result"]["views"], after["result"]["views"]);
    assert_eq!(cold("execute",json!({"expectedRevision":3,"command":{"type":"undo"}}))["revision"],4);
    assert_eq!(cold("read",json!({"expectedRevision":4,"chordTolerance":0.001}))["result"]["views"]
        .as_array().unwrap().len(), 2);
    assert_eq!(cold("execute",json!({"expectedRevision":4,"command":{"type":"redo"}}))["revision"],5);
    assert_eq!(cold("read",json!({"expectedRevision":5,"chordTolerance":0.001}))["result"]["views"],
        after["result"]["views"]);
    assert_eq!(execute(&mut r, 3, json!({"type":"undo"}))["revision"], 4);
    let restored = call(
        &mut r,
        "read",
        json!({"expectedRevision":4,"chordTolerance":0.001}),
    );
    assert_eq!(restored["result"]["views"].as_array().unwrap().len(), 2);
    assert_eq!(restored["result"]["views"][0]["entityId"], "source");
}
