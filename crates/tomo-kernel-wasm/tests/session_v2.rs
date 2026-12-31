use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::RigidPlacement;

fn call(reg: &mut KernelDocumentRegistryV2, input: Value) -> Value {
    let input = input.to_string();
    let output = run_session_command_v2(reg, &input);
    if std::env::var_os("TOMO_V2_CHECKPOINT_WITNESS").is_some() {
        println!("CHECKPOINT_WITNESS {}",json!([input,output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn open(reg: &mut KernelDocumentRegistryV2, doc: &str) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"open","documentId":doc}))
}
fn read(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"read","documentId":doc,
        "expectedRevision":rev,"chordTolerance":0.001}))
}
fn exec(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"execute","documentId":doc,
        "expectedRevision":rev,"command":command}))
}
fn close(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"close","documentId":doc,"expectedRevision":rev}))
}
fn model() -> Value {
    json!({"type":"box","id":"solid","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
        "width":4.0,"depth":3.0,"height":2.0})
}

#[test]
fn box_display_cas_and_rust_history() {
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(open(&mut r,"a")["revision"], 0);
    assert_eq!(exec(&mut r,"a",0,model())["result"]["reply"]["output"]["kind"], "edited");
    let b = read(&mut r,"a",1);
    assert_eq!(b["result"]["undoDepth"], 1);
    let d = &b["result"]["views"][0];
    assert_eq!(d["entityId"], "solid");
    assert_eq!(d["display"]["status"], "ready");
    let p = &d["display"];
    assert_eq!(p["indices"].as_array().unwrap().len(), 36);
    assert_eq!(p["triangleFaceIds"].as_array().unwrap().len(), 12);
    assert_eq!(p["edgeSegmentIds"].as_array().unwrap().len(), 12);
    assert_eq!(p["edges"].as_array().unwrap().len(), 24);
    assert_eq!(exec(&mut r,"a",0,json!({"type":"undo"}))["error"]["code"], "staleRevision");
    assert_eq!(read(&mut r,"a",1), b);
    assert_eq!(exec(&mut r,"a",1,json!({"type":"undo"}))["revision"], 2);
    let empty = read(&mut r,"a",2);
    assert_eq!(empty["result"]["views"], json!([]));
    assert_eq!(empty["result"]["redoDepth"], 1);
    assert_eq!(exec(&mut r,"a",2,json!({"type":"redo"}))["revision"], 3);
    assert_eq!(read(&mut r,"a",3)["result"]["views"], b["result"]["views"]);
}

#[test]
fn native_box_and_curved_boundary_snap_points_are_exact_in_read_and_move() {
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(open(&mut r, "snap-body")["ok"], true);
    assert_eq!(exec(&mut r, "snap-body", 0, model())["revision"], 1);
    let before = read(&mut r, "snap-body", 1);
    let body = &before["result"]["views"][0]["display"];
    let vertices = body["topologyVertices"].as_array().unwrap();
    let edges = body["topologyEdgeSnaps"].as_array().unwrap();
    assert_eq!(vertices.len(), 8);
    assert_eq!(edges.len(), 12);
    for e in edges {
        let v = |name| vertices.iter().find(|v| v["id"] == e[name]).unwrap();
        let a = &v("start")["position"];
        let b = &v("end")["position"];
        assert_ne!(e["start"], e["end"]);
        for i in 0..3 {
            assert_eq!(
                e["midpoint"][i].as_f64().unwrap(),
                (a[i].as_f64().unwrap() + b[i].as_f64().unwrap()) * 0.5
            );
        }
    }
    assert_eq!(exec(&mut r,"snap-body",1,json!({"type":"move","body":"solid","world_displacement":{"x":7.25,"y":-2.5,"z":9.}}))["revision"],2);
    let moved = read(&mut r,"snap-body",2);
    let display = &moved["result"]["views"][0]["display"];
    assert_eq!(display["topologyEdgeSnaps"],body["topologyEdgeSnaps"]);
    assert_eq!(display["topologyVertices"],body["topologyVertices"]);
    assert_eq!(display["placement"]["origin"],json!({"x":7.25,"y":-2.5,"z":9.}));
    assert_eq!(exec(&mut r,"snap-body",2,json!({"type":"cylinder","id":"round","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"radius":2.,"height":3.}))["revision"],3);
    let curved = read(&mut r,"snap-body",3);
    let round = &curved["result"]["views"].as_array().unwrap().iter().find(|v|v["entityId"]=="round").unwrap()["display"];
    let rim=round["topologyEdgeSnaps"].as_array().unwrap().iter().find(|e|e["start"]==e["end"]).unwrap();
    let p=&rim["midpoint"];
    let x=p[0].as_f64().unwrap();let y=p[1].as_f64().unwrap();
    assert!((x.hypot(y)-2.).abs()<1e-12);
    let coarse=call(&mut r,json!({"protocolVersion":2,"op":"read","documentId":"snap-body","expectedRevision":3,"chordTolerance":0.05}));
    let coarse_round=&coarse["result"]["views"].as_array().unwrap().iter().find(|v|v["entityId"]=="round").unwrap()["display"];
    assert_eq!(coarse_round["topologyEdgeSnaps"],round["topologyEdgeSnaps"]);
}

#[test]
fn rejects_malformed_envelopes_and_isolates_document_incarnations() {
    let mut r = KernelDocumentRegistryV2::default();
    let invalid = |r: &mut KernelDocumentRegistryV2, s| -> Value {
        serde_json::from_str(&run_session_command_v2(r,s)).unwrap()
    };
    for input in [
        r#"{"protocolVersion":2,"op":"open","documentId":"a","documentId":"b"}"#,
        r#"{"protocolVersion":2,"op":"open","documentId":"a","checkpoint":{}}"#,
        r#"{"protocolVersion":1,"op":"open","documentId":"a"}"#,
    ] {
        assert!(["invalidRequest","unsupportedProtocol"].contains(&invalid(&mut r,input)["error"]["code"].as_str().unwrap()));
    }
    assert_eq!(open(&mut r,"a")["ok"], true);
    assert_eq!(open(&mut r,"b")["ok"], true);
    let mut invalid_command = model();
    invalid_command["legacyMesh"] = json!({});
    assert_eq!(exec(&mut r,"a",0,invalid_command)["error"]["code"], "invalidRequest");
    assert_eq!(exec(&mut r,"a",0,model())["revision"], 1);
    assert_eq!(read(&mut r,"b",0)["result"]["views"], json!([]));
    assert_eq!(close(&mut r,"a",0)["error"]["code"], "staleRevision");
    assert_eq!(close(&mut r,"a",1)["ok"], true);
    assert_eq!(open(&mut r,"a")["error"]["code"], "documentRetired");
    assert_eq!(exec(&mut r,"a",1,json!({"type":"undo"}))["error"]["code"], "documentNotOpen");
    assert_eq!(exec(&mut r,"b",0,model())["revision"], 1);
}

fn request(doc: &str, op: &str, more: Value) -> Value {
    let mut v = json!({"protocolVersion":2,"op":op,"documentId":doc});
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    v
}
fn profile(id: &str, points: &[[f64;2]], holes: Value) -> Value {
    let outer = (0..points.len()).map(|i| json!({"type":"line","start":points[i],"end":points[(i+1)%points.len()]})).collect::<Vec<_>>();
    json!({"bodyId":id,"frame":{"origin":[0.,0.,0.],"xAxis":[1.,0.,0.],"yAxis":[0.,1.,0.],"normal":[0.,0.,1.]},
        "outer":outer,"holes":holes,"displacement":[0.,0.,2.]})
}

#[test]
fn exact_profile_and_cold_replay_preserve_analytic_model_history_and_scalar() {
    let mut registry = KernelDocumentRegistryV2::default();
    let mut invoke = |doc, op, extra: Value| -> Value {
        let input = request(doc,op,extra).to_string();
        let output = run_session_command_v2(&mut registry,&input);
        if std::env::var_os("TOMO_V2_CHECKPOINT_WITNESS").is_some() {
            println!("CHECKPOINT_WITNESS {}",json!([input,output]));
        }
        serde_json::from_str(&output).unwrap()
    };
    let empty = || json!({});
    let expect = |n| json!({"expectedRevision":n});
    let edit = |n,c:Value| json!({"expectedRevision":n,"command":c});
    let inspect = |n| json!({"expectedRevision":n,"chordTolerance":0.001});
    let with_arc = |x: f64, y: f64| json!([{"type":"arc","center":[x,y],"radius":0.5,"startAngle":0.,"sweepAngle":-std::f64::consts::TAU}]);
    let input = profile("profile-body",&[[0.,0.],[8.,0.],[8.,6.],[0.,6.]],json!([with_arc(2.,2.),with_arc(6.,4.)]));
    let mut bad = input.clone();
    bad["holes"][0][0] = json!({"type":"arc","points":[[1.,0.],[0.,1.]]});
    let extrude = |n,p:&Value| json!({"expectedRevision":n,"profile":p});

    assert_eq!(invoke("source","open",empty())["revision"],0);
    assert_eq!(invoke("source","extrude_profile",extrude(1,&input))["error"]["code"],"staleRevision");
    assert_eq!(invoke("source","extrude_profile",extrude(0,&bad))["error"]["code"],"profileRejected");
    let born = invoke("source","extrude_profile",extrude(0,&input));
    assert_eq!(born["revision"],1,"{born}");
    assert_eq!(born["result"]["reply"]["output"]["change"]["upserted"],json!(["profile-body"]));
    assert_eq!(invoke("source","extrude_profile",extrude(1,&input))["error"]["code"],"duplicateEntity");
    let measured = invoke("source","execute",edit(1,json!({"type":"mass_properties","entity":"profile-body"})));
    let v = measured["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap();
    assert!((v-(48.-0.5*std::f64::consts::PI)*2.).abs() < 1e-7);
    let x = f64::from_bits(0x3ff5656f996ef9a4);
    let preview = invoke("source","execute",edit(1,json!({"type":"preview","owner":"pointer","base_revision":1,
        "edit":{"type":"move","body":"profile-body","world_displacement":{"x":x,"y":0.,"z":0.}}})));
    let lease = &preview["result"]["reply"]["output"]["lease"];
    assert_eq!(invoke("source","execute",edit(1,json!({"type":"commit_preview","lease":lease})))["revision"],2);
    let moved = invoke("source","read",inspect(2));
    assert_eq!(moved["result"]["views"][0]["display"]["placement"]["origin"]["x"].as_f64().unwrap().to_bits(),x.to_bits());
    assert_eq!(invoke("source","execute",edit(2,json!({"type":"undo"})))["revision"],3);
    let before = invoke("source","read",inspect(3));
    assert_eq!(before["result"]["undoDepth"],1);
    assert_eq!(before["result"]["redoDepth"],1);

    let saved = invoke("source","checkpoint",expect(3));
    let archive = saved["result"]["archive"].as_str().unwrap();
    assert!(!archive.contains("pointer"));
    assert_eq!(invoke("source","checkpoint",expect(2))["error"]["code"],"staleRevision");
    assert_eq!(invoke("source","stage_open",json!({"archive":archive}))["error"]["code"],"documentAlreadyOpen");
    let legacy = json!({"schema":"tomo.brep/1","revision":0,"entries":[]}).to_string();
    assert_eq!(invoke("fresh","stage_open",json!({"archive":legacy}))["error"]["code"],"unsupportedCheckpoint");
    let mut broken: Value = serde_json::from_str(archive).unwrap();
    assert_eq!(broken["schema"], "tomo.session-history/1");
    broken["cursor"] = json!(999_999);
    assert_eq!(invoke("fresh","stage_open",json!({"archive":broken.to_string()}))["error"]["code"],"invalidCheckpoint");
    assert_eq!(invoke("fresh","read",inspect(3))["error"]["code"],"documentNotOpen");

    assert_eq!(invoke("fresh","stage_open",json!({"archive":archive}))["revision"],3);
    assert_eq!(invoke("fresh","read",inspect(3))["result"],before["result"]);
    assert_eq!(invoke("fresh","checkpoint",expect(3))["result"]["archive"],archive);
    assert_eq!(invoke("fresh","execute",edit(3,json!({"type":"commit_preview","lease":lease})))["error"]["code"],"stalePreview");
    assert_eq!(invoke("fresh","execute",edit(3,json!({"type":"redo"})))["revision"],4);
    assert_eq!(invoke("fresh","read",inspect(4))["result"]["views"],moved["result"]["views"]);
    assert_eq!(invoke("source","read",inspect(3))["result"],before["result"]);
    assert_eq!(invoke("fresh","close",expect(4))["ok"],true);
    assert_eq!(invoke("fresh","stage_open",json!({"archive":archive}))["error"]["code"],"documentRetired");
}

#[test]
fn stage_preserves_retired_topology_not_just_live_body_ids() {
    use tomo_nurbs::brep::v2::{
        BodyId, sweep_extrude::{create_extrude_profile,PlanarProfile,ProfileSegment},
    };
    use tomo_geom::Vec3;
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(open(&mut r,"split-live")["ok"], true);
    let triangle = [[0.,0.],[4.,0.],[1.,3.]];
    let body = create_extrude_profile(BodyId("split-source".into()), &PlanarProfile {
        frame: Plane::xy(),
        outer: (0..3).map(|i| ProfileSegment::Line { start:triangle[i], end:triangle[(i+1)%3] }).collect(),
        holes: vec![],
    }, Vec3::new(0.,0.,2.),1e-9).unwrap();
    assert_eq!(exec(&mut r,"split-live",0,json!({"type":"import_brep","archive":serde_json::to_string(&body).unwrap()}))["revision"],1);
    let cut = |id| {
        let q = 0.5_f64.sqrt();
        json!({"type":"split_plane","body":"split-source","local_plane":{
            "origin":{"x":2.5,"y":0.,"z":0.},"x_axis":{"x":q,"y":0.,"z":-q},
            "y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":q,"y":0.,"z":q}},
            "negative_body":id,"positive_body":"split-source","section_face":"split-section"})
    };
    let first = exec(&mut r,"split-live",1,cut("old-id"));
    assert_eq!(first["revision"],2,"{first}");
    assert_eq!(exec(&mut r,"split-live",2,json!({"type":"undo"}))["revision"],3);
    let saved = call(&mut r,request("split-live","checkpoint",json!({"expectedRevision":3})));
    assert_eq!(call(&mut r,request("split-cold","stage_open",json!({"archive":saved["result"]["archive"]})))["revision"],3);
    assert_eq!(exec(&mut r,"split-cold",3,cut("old-id"))["error"]["code"],"duplicateEntity");
    let retired_face = exec(&mut r,"split-cold",3,cut("new-id"));
    assert_eq!(retired_face["error"]["code"],"retiredTopology","{retired_face}");
    assert_eq!(exec(&mut r,"split-cold",3,json!({"type":"redo"}))["result"]["reply"]["output"],first["result"]["reply"]["output"]);
}

#[test]
fn profile_input_rejects_duplicate_nested_keys_instead_of_normalizing_them() {
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(open(&mut r,"duplicates")["ok"],true);
    let input = profile("body",&[[0.,0.],[4.,0.],[1.,3.]],json!([]));
    let request = request("duplicates","extrude_profile",json!({"expectedRevision":0,"profile":input}))
        .to_string().replace(r#""bodyId":"body""#,r#""bodyId":"first","bodyId":"body""#);
    let refusal: Value = serde_json::from_str(&run_session_command_v2(&mut r,&request)).unwrap();
    assert_eq!(refusal["error"]["code"],"profileRejected","{refusal}");
    assert_eq!(read(&mut r,"duplicates",0)["result"]["views"],json!([]));
}

#[test]
fn archive_parse_rejects_a_claimed_history_above_the_record_limit() {
    let mut r = KernelDocumentRegistryV2::default();
    let rows = vec![json!({"command":"x","witness":"y"});4097];
    let archive = json!({"schema":"tomo.session-replay/1","revision":4097,"entries":rows}).to_string();
    let response = call(&mut r,request("bound","stage_open",json!({"archive":archive})));
    assert_eq!(response["error"]["code"],"invalidCheckpoint");
    assert_eq!(read(&mut r,"bound",0)["error"]["code"],"documentNotOpen");
    assert_eq!(open(&mut r,"bound")["revision"],0);
}

#[test]
fn staged_batch_preview_reads_only_its_upserts_and_never_changes_history() {
    let mut registry = KernelDocumentRegistryV2::default();
    let doc = "batch-preview";
    assert_eq!(open(&mut registry, doc)["revision"], 0);
    let point = |id: &str, x: f64| json!({"type":"point","id":id,"point":{"x":x,"y":0.0,"z":0.0}});
    assert_eq!(exec(&mut registry, doc, 0, point("untouched", 0.0))["revision"], 1);
    let committed = read(&mut registry, doc, 1);
    let preview = exec(&mut registry, doc, 1, json!({
        "type":"preview","owner":"architect","base_revision":1,"edit":{
            "type":"point_batch","points":[
                {"id":"p1","point":{"x":1.0,"y":0.0,"z":0.0}},
                {"id":"p2","point":{"x":2.0,"y":0.0,"z":0.0}}
            ]
        }
    }));
    assert_eq!(preview["ok"], true, "{preview}");
    let lease = &preview["result"]["reply"]["output"]["lease"];
    let batch = |ids: Value| json!({
        "protocolVersion":2,"op":"read","documentId":doc,"expectedRevision":1,
        "chordTolerance":0.001,"previewLease":lease,"entityIds":ids
    });
    let view = call(&mut registry, batch(json!(["p2","p1"])));
    assert_eq!(view["ok"], true, "{view}");
    assert_eq!(view["revision"], 1);
    assert_eq!(view["result"]["undoDepth"], 1);
    assert_eq!(view["result"]["redoDepth"], 0);
    assert_eq!(view["result"]["views"][0]["entityId"], "p2");
    assert_eq!(view["result"]["views"][0]["display"]["point"]["x"], 2.0);
    assert_eq!(view["result"]["views"][1]["entityId"], "p1");
    assert!(view["result"].get("documentGraph").is_none());
    for ids in [json!([]), json!(["p1","p1"]), json!(["p1","untouched"]),
        json!(["not-present"]), json!(vec!["p1";257])] {
        let bad = call(&mut registry, batch(ids));
        assert_eq!(bad["ok"], false, "{bad}");
        assert_eq!(read(&mut registry, doc, 1), committed);
    }
    let mut mixed = batch(json!(["p1"]));
    mixed["entityId"] = json!("p1");
    assert_eq!(call(&mut registry, mixed)["error"]["code"], "previewScopeRejected");
    let mut unleased = batch(json!(["p1"]));
    unleased.as_object_mut().unwrap().remove("previewLease");
    assert_eq!(call(&mut registry, unleased)["error"]["code"], "previewScopeRejected");
    assert_eq!(read(&mut registry, doc, 1), committed);
    assert_eq!(exec(&mut registry, doc, 1, json!({"type":"cancel_preview","lease":lease}))["ok"], true);
    assert_eq!(call(&mut registry, batch(json!(["p1"])))["error"]["code"], "stalePreview");
    assert_eq!(read(&mut registry, doc, 1), committed);
}
