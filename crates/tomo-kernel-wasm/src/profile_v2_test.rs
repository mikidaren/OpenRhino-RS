use super::*;
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{measure::volume_centroid, migrate::decode_v2_json, session::KernelSessionV2};

fn request() -> Value {
    let rim = [[0.,0.],[8.,0.],[8.,6.],[0.,6.]];
    let outer = (0..4).map(|i| json!({"type":"line","start":rim[i],"end":rim[(i+1)%4]})).collect::<Vec<_>>();
    let holes = [[2.,2.],[6.,4.]].map(|center| vec![json!({
        "type":"arc","center":center,"radius":0.5,"startAngle":0.,"sweepAngle":-std::f64::consts::TAU
    })]);
    json!({"bodyId":"two-arc-voids","frame":{"origin":[0.,0.,0.],"xAxis":[1.,0.,0.],"yAxis":[0.,1.,0.],"normal":[0.,0.,1.]},"outer":outer,"holes":holes,"displacement":[0.,0.,3.]})
}

#[test]
fn exact_two_signed_arc_holes_import_as_one_undoable_body() {
    let command=prepare_profile_extrusion_v2(&request().to_string()).unwrap();
    let KernelCommandV2::ImportBrep{archive}=&command else { panic!("expected one import command") };
    let body=decode_v2_json(archive).unwrap();
    let volume=volume_centroid(&body,1e-9).unwrap().volume;
    assert!((volume-(48.-0.5*std::f64::consts::PI)*3.).abs()<1e-7, "{volume}");
    let mut s=KernelSessionV2::new("profile-test").unwrap();
    s.execute_at(0,command.clone()).unwrap();
    assert!(s.execute_at(0,command).is_err());
    assert_eq!(s.revision(),1);
    s.execute_at(1,KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.revision(),2);
}

#[test]
fn sampled_arcs_and_unknown_fields_are_refused() {
    let mut r=request();
    r["holes"][0][0]=json!({"type":"arc","points":[[1.,0.],[0.,1.]]});
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
    let mut r=request();
    r["frame"]["junk"]=json!(1);
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
}

#[test]
fn tangent_vector_and_overlapping_holes_are_refused() {
    let mut r=request();
    r["displacement"]=json!([3.,0.,0.]);
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
    let mut r=request();
    r["holes"][1][0]["center"]=json!([2.,2.]);
    assert!(prepare_profile_extrusion_v2(&r.to_string()).is_err());
}

fn planar_rpc(registry: &mut crate::session_v2::KernelDocumentRegistryV2, request: Value) -> Value {
    serde_json::from_str(&crate::session_v2::run_session_command_v2(registry,&request.to_string())).unwrap()
}
fn planar_request() -> Value {
    let mut profile=request();
    profile.as_object_mut().unwrap().remove("displacement");
    profile["bodyId"]=json!("analytic-sheet");
    json!({"op":"planar_srf","protocolVersion":2,"documentId":"planar","expectedRevision":0,"profile":profile})
}
#[test]
fn planar_srf_keeps_signed_arc_holes_and_independent_curve_across_cold_undo() {
    let mut registry=crate::session_v2::KernelDocumentRegistryV2::default();
    assert_eq!(planar_rpc(&mut registry,json!({"op":"open","protocolVersion":2,"documentId":"planar"}))["ok"],true);
    let line=planar_rpc(&mut registry,json!({"op":"execute","protocolVersion":2,"documentId":"planar",
        "expectedRevision":0,"command":{"type":"line","id":"source",
        "start":{"x":0.,"y":0.,"z":4.},"end":{"x":1.,"y":0.,"z":4.}}}));
    assert_eq!(line["revision"],1,"{line}");
    let mut request=planar_request();
    let stale=planar_rpc(&mut registry,request.clone());
    assert_eq!(stale["error"]["code"],"staleRevision","{stale}");
    request["expectedRevision"]=json!(1);
    let made=planar_rpc(&mut registry,request);
    assert_eq!(made["ok"],true,"{made}");
    assert_eq!(made["revision"],2);
    let saved=planar_rpc(&mut registry,json!({"op":"checkpoint","protocolVersion":2,"documentId":"planar","expectedRevision":2}));
    assert_eq!(saved["ok"],true,"{saved}");
    let archive=saved["result"]["archive"].as_str().unwrap();
    let journal:Value=serde_json::from_str(archive).unwrap();
    let edit:KernelCommandV2=serde_json::from_str(journal["entries"][1]["command"].as_str().unwrap()).unwrap();
    let KernelCommandV2::ImportBrep{archive:exact}=edit else {panic!("expected one canonical import")};
    let sheet=decode_v2_json(&exact).unwrap();
    assert_eq!((sheet.shells.len(),sheet.faces.len(),sheet.loops.len()),(1,1,3));
    assert_eq!(sheet.shells[0].kind,tomo_nurbs::brep::v2::ShellKind::Open);
    assert_eq!(sheet.faces[0].inner_loops.len(),2);
    assert!(sheet.coedges.iter().all(|c|c.twin.is_none()));
    assert!(sheet.edges.iter().any(|edge|matches!(edge.curve,tomo_nurbs::brep::v2::Curve3D::Arc{radius,..} if radius==0.5)));

    let mut fresh=crate::session_v2::KernelDocumentRegistryV2::default();
    let open=planar_rpc(&mut fresh,json!({"op":"stage_open","protocolVersion":2,"documentId":"cold","archive":archive}));
    assert_eq!(open["ok"],true,"{open}");
    let read=|registry:&mut crate::session_v2::KernelDocumentRegistryV2,rev|planar_rpc(registry,
        json!({"op":"read","protocolVersion":2,"documentId":"cold","expectedRevision":rev,"chordTolerance":0.01}));
    let loaded=read(&mut fresh,2);
    assert_eq!(loaded["result"]["undoDepth"],2);
    let views=loaded["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    let sheet=views.iter().find(|v|v["entityId"]=="analytic-sheet").unwrap();
    assert_eq!(sheet["display"]["status"],"ready","{sheet}");
    assert!(views.iter().any(|v|v["entityId"]=="source" && v["display"]["kind"]=="curve"));
    let undone=planar_rpc(&mut fresh,json!({"op":"execute","protocolVersion":2,"documentId":"cold","expectedRevision":2,"command":{"type":"undo"}}));
    assert_eq!(undone["result"]["reply"]["output"]["change"]["removed"],json!(["analytic-sheet"]));
    let remaining=read(&mut fresh,3);
    assert_eq!(remaining["result"]["undoDepth"],1);
    assert_eq!(remaining["result"]["views"].as_array().unwrap().len(),1);
    assert_eq!(remaining["result"]["views"][0]["entityId"],"source");
}
#[test]
fn planar_srf_rejects_sampled_and_overlapping_holes_without_writing() {
    let mut registry=crate::session_v2::KernelDocumentRegistryV2::default();
    assert_eq!(planar_rpc(&mut registry,json!({"op":"open","protocolVersion":2,"documentId":"planar"}))["ok"],true);
    let mut sampled=planar_request();
    sampled["profile"]["holes"][0][0]=json!({"type":"arc","points":[[1.,0.],[0.,1.]]});
    let bad=planar_rpc(&mut registry,sampled);
    assert_eq!(bad["error"]["code"],"profileRejected","{bad}");
    let raw=planar_request().to_string().replacen("\"bodyId\":\"analytic-sheet\"","\"bodyId\":\"x\",\"bodyId\":\"analytic-sheet\"",1);
    let duplicate:Value=serde_json::from_str(&crate::session_v2::run_session_command_v2(&mut registry,&raw)).unwrap();
    assert_eq!(duplicate["error"]["code"],"profileRejected","{duplicate}");
    let mut overlapping=planar_request();
    overlapping["profile"]["holes"][1][0]["center"]=json!([2.,2.]);
    let bad=planar_rpc(&mut registry,overlapping);
    assert_eq!(bad["error"]["code"],"profileRejected","{bad}");
    let fresh=planar_rpc(&mut registry,json!({"op":"read","protocolVersion":2,"documentId":"planar","expectedRevision":0,"chordTolerance":0.01}));
    assert_eq!(fresh["result"]["views"],json!([]));
    assert_eq!(fresh["result"]["undoDepth"],0);
}
