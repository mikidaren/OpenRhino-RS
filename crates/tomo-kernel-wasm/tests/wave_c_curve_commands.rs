//! Exact command witnesses for two geometric contracts formerly also tested
//! through the legacy Blueprint evaluator. This is NOT Blueprint node parity.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    measure::volume_centroid, migrate::decode_v2_json, validate::validate, ShellKind,
};

fn call(s: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut req = json!({"protocolVersion":2,"documentId":doc,"op":op});
    req.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(s, &req.to_string())).unwrap()
}
fn ok(reply: Value, revision: u64) -> Value {
    assert_eq!(reply["ok"], true, "{reply}");
    assert_eq!(reply["revision"], revision, "{reply}");
    reply["result"].clone()
}
fn execute(s: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    call(s, doc, "execute", json!({"expectedRevision":revision,"command":command}))
}
fn checkpoint(s: &mut KernelDocumentRegistryV2, doc: &str, revision: u64) -> String {
    ok(call(s, doc, "checkpoint", json!({"expectedRevision":revision})), revision)
        ["archive"].as_str().unwrap().into()
}
fn read(s: &mut KernelDocumentRegistryV2, doc: &str, revision: u64) -> Value {
    ok(call(s, doc, "read", json!({"expectedRevision":revision,"chordTolerance":0.001})), revision)
}
fn close_to(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}

#[test]
fn exact_survey_extrude_refuses_unsafe_origins_and_preserves_local_signed_profile() {
    let site: Value = serde_json::from_str(include_str!(
        "../../tomo-geom/tests/fixtures/survey-square.json"
    )).unwrap();
    let number=|k:&str|site[k].as_f64().unwrap();
    let (x,y,size,h)=(number("x"),number("y"),number("side"),number("height"));
    // Same survey profile as extrudeSurvey.test.ts, including horizontal
    // extrusion in a vertical plane; preserve physical geometry, not TS mesh indexes.
    for (vertical,height,reverse_ring) in [
        (false,h,false),(false,-h,false),(false,h,true),(false,-h,true),(true,-h,false),
    ] {
        let mut s=KernelDocumentRegistryV2::default();
        ok(call(&mut s,"author","open",json!({})),0);
        let mut ring=[[0.,0.],[size,0.],[size,size],[0.,size]];
        if reverse_ring { ring.reverse(); }
        let outer:Vec<_>=(0..4).map(|i|json!({"type":"line","start":ring[i],"end":ring[(i+1)%4]})).collect();
        let (origin,x_axis,y_axis,normal,direction,dimension)=if vertical {
            ([0.,x,y],[0.,1.,0.],[0.,0.,1.],[1.,0.,0.],[height,0.,0.],0)
        } else {
            ([x,y,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.],[0.,0.,height],2)
        };
        let profile=json!({"bodyId":"survey","frame":{"origin":origin,"xAxis":x_axis,"yAxis":y_axis,"normal":normal},
            "outer":outer,"holes":[],"displacement":direction});
        let original=checkpoint(&mut s,"author",0);
        let unsafe_site=call(&mut s,"author","extrude_profile",json!({"expectedRevision":0,"profile":profile}));
        assert_eq!(unsafe_site["error"]["code"],"profileRejected","{unsafe_site}");
        assert!(unsafe_site["error"]["message"].as_str().unwrap().contains("placement exceeds requested precision"),"{unsafe_site}");
        assert_eq!(checkpoint(&mut s,"author",0),original);
        let mut local=profile;
        local["frame"]["origin"]=json!([0.,0.,0.]);
        let args=json!({"expectedRevision":0,"profile":local});
        ok(call(&mut s,"author","extrude_profile",args.clone()),1);
        let baseline=checkpoint(&mut s,"author",1);
        assert_eq!(call(&mut s,"author","extrude_profile",args)["error"]["code"],"staleRevision");
        assert_eq!(checkpoint(&mut s,"author",1),baseline);
        let history:Value=serde_json::from_str(&baseline).unwrap();
        let body=decode_v2_json(history["snapshots"][0]["archive"].as_str().unwrap()).unwrap();
        validate(&body,1e-9).unwrap();
        assert_eq!(body.faces.len(),6);
        assert_eq!(body.shells.len(),1);
        assert_eq!(body.shells[0].kind,ShellKind::Outer);
        assert!(body.coedges.iter().all(|x|x.twin.is_some()));
        close_to(volume_centroid(&body,1e-9).unwrap().volume,size*size*height.abs());
        let mut axes=body.vertices.iter().map(|v|{
            let p=body.placement.world_point(v.position).unwrap();
            [p.x,p.y,p.z][dimension]
        }).collect::<Vec<_>>();
        axes.sort_by(f64::total_cmp);
        close_to(*axes.first().unwrap(),height.min(0.));
        close_to(*axes.last().unwrap(),height.max(0.));
        let shown=read(&mut s,"author",1);
        assert_eq!(shown["undoDepth"],1);
        assert_eq!(shown["views"][0]["display"]["status"],"ready","{shown}");
        let mut cold=KernelDocumentRegistryV2::default();
        ok(call(&mut cold,"cold","stage_open",json!({"archive":baseline})),1);
        assert_eq!(read(&mut cold,"cold",1),shown);
        ok(execute(&mut cold,"cold",1,json!({"type":"undo"})),2);
        assert_eq!(read(&mut cold,"cold",2)["views"],json!([]));
        assert_eq!(read(&mut cold,"cold",2)["redoDepth"],1);
    }
}

#[test]
fn exact_offset_refuses_old_elbow_without_writing_but_offsets_signed_oblique_and_axis_tips() {
    // The older degree-one elbow was a copied Curve output. Exact Rust
    // edits in-place and rejects its unsupported nonzero NURBS offset.
    for distance in [0.25,-0.25] {
        let mut s=KernelDocumentRegistryV2::default();
        ok(call(&mut s,"offset","open",json!({})),0);
        let points=json!([{"x":0,"y":0,"z":7},{"x":4,"y":0,"z":7},{"x":4,"y":3,"z":7}]);
        ok(execute(&mut s,"offset",0,json!({"type":"polyline","id":"elbow","points":points,"closed":false})),1);
        let chart=json!({"origin":{"x":0,"y":0,"z":7},"x_axis":{"x":1,"y":0,"z":0},
            "y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}});
        let command=|curve| json!({"type":"curve_edit","edits":[{"operation":"offset_2d","curve":curve,"chart":chart,"distance":distance}]});
        let unchanged=checkpoint(&mut s,"offset",1);
        let bad=execute(&mut s,"offset",1,command("elbow"));
        assert_eq!(bad["error"]["code"],"geometryRejected","{bad}");
        assert!(bad["error"]["message"].as_str().unwrap().contains("nonzero NURBS offset"));
        assert_eq!(checkpoint(&mut s,"offset",1),unchanged);
        ok(execute(&mut s,"offset",1,json!({"type":"line","id":"old-oblique-tip","start":{"x":0,"y":0,"z":7},"end":{"x":-3,"y":-4,"z":7}})),2);
        let before=read(&mut s,"offset",2);
        // #1038 retained #950's exact solutions and admitted ordinary line
        // offsets within the 1 nm authoring tolerance. Check both signed
        // quarter-metre displacements, not merely the success receipt.
        let changed=ok(execute(&mut s,"offset",2,command("old-oblique-tip")),3);
        assert_eq!(changed["reply"]["output"]["change"]["upserted"],json!(["old-oblique-tip"]));
        let saved=checkpoint(&mut s,"offset",3);
        let history:Value=serde_json::from_str(&saved).unwrap();
        let oblique=history["current"].as_array().unwrap().iter().map(|i|&history["snapshots"][i.as_u64().unwrap() as usize])
            .find(|s|s["id"]=="old-oblique-tip").unwrap();
        let dx=distance*4./5.;let dy=-distance*3./5.;
        for (p,want) in [(&oblique["start"],[dx,dy,7.]),(&oblique["end"],[-3.+dx,-4.+dy,7.])] {
            for (i,value) in want.into_iter().enumerate(){assert!((p[i].as_f64().unwrap()-value).abs()<=1e-9,"{p} != {want:?}");}
        }
        let after=read(&mut s,"offset",3);assert_eq!(after["undoDepth"],3);
        let untouched=|r:&Value|r["views"].as_array().unwrap().iter().filter(|v|v["entityId"]!="old-oblique-tip").cloned().collect::<Vec<_>>();
        assert_eq!(untouched(&before),untouched(&after));
        let mut cold=KernelDocumentRegistryV2::default();
        ok(call(&mut cold,"fresh-oblique","stage_open",json!({"archive":saved})),3);
        assert_eq!(read(&mut cold,"fresh-oblique",3),after);
        ok(execute(&mut cold,"fresh-oblique",3,json!({"type":"undo"})),4);
        assert_eq!(read(&mut cold,"fresh-oblique",4)["views"],before["views"]);
        ok(execute(&mut cold,"fresh-oblique",4,json!({"type":"redo"})),5);
        assert_eq!(read(&mut cold,"fresh-oblique",5)["views"],after["views"]);
        ok(execute(&mut s,"offset",3,json!({"type":"line","id":"tip","start":{"x":0,"y":0,"z":7},"end":{"x":0,"y":-4,"z":7}})),4);
        let before=read(&mut s,"offset",4);
        let changed=ok(execute(&mut s,"offset",4,command("tip")),5);
        assert_eq!(changed["reply"]["output"]["change"]["upserted"],json!(["tip"]));
        let saved=checkpoint(&mut s,"offset",5);
        let history:Value=serde_json::from_str(&saved).unwrap();
        let tip=history["current"].as_array().unwrap().iter().map(|i|&history["snapshots"][i.as_u64().unwrap() as usize])
            .find(|s|s["id"]=="tip").unwrap();
        for (p,want) in [(&tip["start"],[distance,0.,7.]),(&tip["end"],[distance,-4.,7.])] {
            for (i,value) in want.into_iter().enumerate(){close_to(p[i].as_f64().unwrap(),value);}
        }
        let mut cold=KernelDocumentRegistryV2::default();
        ok(call(&mut cold,"fresh","stage_open",json!({"archive":saved})),5);
        ok(execute(&mut cold,"fresh",5,json!({"type":"undo"})),6);
        assert_eq!(read(&mut cold,"fresh",6)["views"],before["views"]);
    }
}

#[test]
fn real_blueprint_bridge_refuses_incompatible_legacy_curve_graphs_without_output() {
    let fixtures:Value=serde_json::from_str(include_str!("fixtures/curve_blueprint_contracts.json")).unwrap();
    let evaluate=|key:&str,node:&str|{
        let request=json!({"graph":fixtures[key],"outputs":[{"node":node,"port":"geometry","body":"display-only"}],"chordTolerance":0.001});
        serde_json::from_str::<Value>(&tomo_kernel_wasm::evaluate_exact_blueprint_v2(&request.to_string())).unwrap()
    };
    for (key,node,message) in [
        ("legacyAlign","L","smooth or aligned lofts"),
        ("loftListOnA","wall","expects the curve output"),
        ("loftListOnC","wall","expects the curve output"),
        ("loftWholeList","wall","unsupported"),
        ("loftOne","wall","unsupported"),
        ("smoothLoft","source","smooth or aligned lofts"),
        ("legacySurvey","post","unproven literal geometry on curve"),
        ("legacySurveyLoft","post","unproven literal geometry on a"),
    ] {
        let result=evaluate(key,node);
        // Native per-output failures are reported in the successful partial
        // preview envelope, with no drawable output. Every diagnostic must
        // still identify the exact refused native pin and original reason.
        assert_eq!(result["ok"],true,"{key}: {result}");
        assert_eq!(result["partial"],true,"{key}: {result}");
        assert_eq!(result["views"],json!([]),"{key}: {result}");
        let diagnostics=result["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(),1,"{key}: {result}");
        let d=&diagnostics[0];
        assert_eq!(d["node"],node,"{key}: {d}");
        assert_eq!(d["port"],"geometry","{key}: {d}");
        assert_eq!(d["body"],"display-only","{key}: {d}");
        assert!(d["message"].as_str().unwrap().to_lowercase().contains(message),"{key}: {d}");

        // A partial preview is not authoring authority. The real Bake
        // route must reject every legacy invalid graph without any history
        // revision, native object, or checkpoint changes.
        let mut host=KernelDocumentRegistryV2::default();
        ok(call(&mut host,"legacy-proof","open",json!({})),0);
        let before=checkpoint(&mut host,"legacy-proof",0);
        let bake=call(&mut host,"legacy-proof","bake_blueprint_exact",json!({
            "expectedRevision":0,"blueprint":{"graph":fixtures[key],
            "outputs":[{"node":node,"port":"geometry","body":"display-only"}]}
        }));
        assert_eq!(bake["ok"],false,"{key}: {bake}");
        assert_eq!(bake["revision"],0,"{key}: {bake}");
        assert_eq!(bake["error"]["code"],"blueprintRejected","{key}: {bake}");
        assert!(bake["error"]["message"].as_str().unwrap().to_lowercase().contains(message),"{key}: {bake}");
        assert_eq!(checkpoint(&mut host,"legacy-proof",0),before,"{key}: checkpoint changed");
        let blank=read(&mut host,"legacy-proof",0);
        assert_eq!(blank["views"],json!([]),"{key}: {blank}");
        assert_eq!(blank["undoDepth"],0,"{key}: {blank}");
    }
    // Positive control for the certified subset, not a proxy for the refusals.
    for (key,node) in [("wiredSurvey","post"),("wiredRuled","wall")] {
        let result=evaluate(key,node);
        assert_eq!(result["ok"],true,"{key}: {result}");
        let display=&result["views"][0]["display"];
        assert_eq!(display["kind"],"body","{key}: {result}");
        assert_eq!(display["status"],"ready","{key}: {result}");
        let faces:std::collections::BTreeSet<_>=display["triangleFaceIds"].as_array().unwrap().iter()
            .map(|id|id.as_str().unwrap()).collect();
        assert_eq!(faces.len(),6,"{key}: {result}");
        let span=|axis:usize|{
            let a=display["positions"].as_array().unwrap().iter().map(|p|p[axis].as_f64().unwrap());
            let(lo,hi)=a.fold((f64::INFINITY,f64::NEG_INFINITY),|(lo,hi),x|(lo.min(x),hi.max(x)));
            hi-lo
        };
        if key=="wiredSurvey"{
            assert_eq!(display["placement"]["origin"],json!({"x":40_000_000.,"y":5_000_000.,"z":0.}));
            close_to(span(0),0.125);close_to(span(1),0.125);close_to(span(2),3.);
        }else{
            close_to(span(2),5.);
        }
    }
}

#[test]
fn exact_oblique_offset_accepts_certified_final_displacement() {
    // The same 3-4-5 directed support also admits +/- 5 with an
    // exactly representable perpendicular displacement (no rounding needed).
    for distance in [5., -5.] {
        let mut s=KernelDocumentRegistryV2::default();
        ok(call(&mut s,"offset","open",json!({})),0);
        ok(execute(&mut s,"offset",0,json!({"type":"line","id":"oblique",
            "start":{"x":0,"y":0,"z":7},"end":{"x":-3,"y":-4,"z":7}})),1);
        let before=read(&mut s,"offset",1);
        let chart=json!({"origin":{"x":0,"y":0,"z":7},
            "x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}});
        let changed=ok(execute(&mut s,"offset",1,json!({"type":"curve_edit","edits":[{
            "operation":"offset_2d","curve":"oblique","chart":chart,"distance":distance}]})),2);
        assert_eq!(changed["reply"]["output"]["change"]["upserted"],json!(["oblique"]));
        let saved=checkpoint(&mut s,"offset",2);
        let history:Value=serde_json::from_str(&saved).unwrap();
        let tip=history["current"].as_array().unwrap().iter().map(|i|&history["snapshots"][i.as_u64().unwrap() as usize])
            .find(|s|s["id"]=="oblique").unwrap();
        let sign:f64=if distance>0. {1.} else {-1.};
        for (p,want) in [(&tip["start"],[4.*sign,-3.*sign,7.]),
            (&tip["end"],[-3.+4.*sign,-4.-3.*sign,7.])] {
            for (i,v) in want.into_iter().enumerate() { assert_eq!(p[i].as_f64().unwrap(),v); }
        }
        let shown=read(&mut s,"offset",2);
        let mut cold=KernelDocumentRegistryV2::default();
        ok(call(&mut cold,"fresh","stage_open",json!({"archive":saved})),2);
        assert_eq!(read(&mut cold,"fresh",2)["views"],shown["views"]);
        ok(execute(&mut cold,"fresh",2,json!({"type":"undo"})),3);
        assert_eq!(read(&mut cold,"fresh",3)["views"],before["views"]);
        ok(execute(&mut cold,"fresh",3,json!({"type":"redo"})),4);
        assert_eq!(read(&mut cold,"fresh",4)["views"],shown["views"]);
    }
}
