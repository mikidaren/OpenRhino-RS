use super::*;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{migrate::decode_v2_json, ShellKind, Surface3D};

fn rpc(registry: &mut KernelDocumentRegistryV2, request: Value) -> Value {
    serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap()
}

fn loft() -> Value {
    let sections: Vec<_> = [[4., 3., 4.], [3., 2., 3.], [4., 3., 4.]].iter().enumerate()
        .map(|(v, heights)| {
            let cp: Vec<_> = heights.iter().enumerate().map(|(u, height)| {
                json!({"position":[2. * u as f64, 2. * v as f64, height],"weight":([1., 0.75, 1.][u])})
            }).collect();
            json!({"degree":2,"knots":[0.,0.,0.,1.,1.,1.],"controlPoints":cp})
        }).collect();
    json!({"op":"loft_sections","protocolVersion":2,"documentId":"loft","expectedRevision":0,
        "loft":{"bodyId":"open-loft","sections":sections}})
}

#[test]
fn loft_rational_open_shell_preserves_certified_sections_and_cold_undo() {
    let mut registry = KernelDocumentRegistryV2::default();
    assert_eq!(rpc(&mut registry,json!({"op":"open","protocolVersion":2,"documentId":"loft"}))["ok"], true);
    let response = rpc(&mut registry,loft());
    assert_eq!(response["ok"], true, "{response}");
    assert_eq!(response["revision"], 1);
    assert_eq!(response["result"]["op"], "loft_sections");

    let checkpoint = rpc(&mut registry,json!({"op":"checkpoint","protocolVersion":2,"documentId":"loft","expectedRevision":1}));
    assert_eq!(checkpoint["ok"], true, "{checkpoint}");
    let archive = checkpoint["result"]["archive"].as_str().unwrap();
    let journal: Value = serde_json::from_str(archive).unwrap();
    assert_eq!(journal["edits"].as_array().unwrap().len(), 1);
    let snapshot = &journal["snapshots"][0];
    assert_eq!(snapshot["kind"], "body");
    let body = decode_v2_json(snapshot["archive"].as_str().unwrap()).unwrap();
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else { panic!("not NURBS"); };
    assert_eq!(surface.control_points[4].weight, 0.75);
    assert!(surface.evaluate(0.5,0.5).distance(Vec3::new(2., 2., 18./7.)) < 1e-12);

    let mut fresh = KernelDocumentRegistryV2::default();
    let reopened = rpc(&mut fresh,json!({"op":"stage_open","protocolVersion":2,"documentId":"fresh","archive":archive}));
    assert_eq!(reopened["ok"], true, "{reopened}");
    let read = rpc(&mut fresh,json!({"op":"read","protocolVersion":2,"documentId":"fresh","expectedRevision":1,"chordTolerance":0.02}));
    assert_eq!(read["result"]["undoDepth"], 1, "{read}");
    assert_eq!(read["result"]["views"][0]["entityId"], "open-loft");
    assert_eq!(read["result"]["views"][0]["display"]["status"], "ready", "{read}");
    let undo = rpc(&mut fresh,json!({"op":"execute","protocolVersion":2,"documentId":"fresh","expectedRevision":1,"command":{"type":"undo"}}));
    assert_eq!(undo["ok"], true, "{undo}");
    let empty = rpc(&mut fresh,json!({"op":"read","protocolVersion":2,"documentId":"fresh","expectedRevision":2,"chordTolerance":0.02}));
    assert_eq!(empty["result"]["views"], json!([]));
}

#[test]
fn loft_incompatible_weights_duplicate_fields_and_stale_lease_do_not_write() {
    let mut registry = KernelDocumentRegistryV2::default();
    let _ = rpc(&mut registry,json!({"op":"open","protocolVersion":2,"documentId":"loft"}));
    let mut request = loft();
    request["loft"]["sections"][1]["controlPoints"][1]["weight"] = json!(0.5);
    let invalid = rpc(&mut registry, request);
    assert_eq!(invalid["error"]["code"], "loftRejected", "{invalid}");
    assert_eq!(invalid["revision"], 0);
    let raw = loft().to_string().replacen("\"degree\":2", "\"degree\":2,\"degree\":2", 1);
    let duplicate: Value=serde_json::from_str(&run_session_command_v2(&mut registry,&raw)).unwrap();
    assert_eq!(duplicate["error"]["code"], "loftRejected", "{duplicate}");
    let mut request=loft();
    request["expectedRevision"]=json!(1);
    let stale=rpc(&mut registry, request);
    assert_eq!(stale["error"]["code"], "staleRevision");
    let current=rpc(&mut registry,json!({"op":"read","protocolVersion":2,"documentId":"loft","expectedRevision":0,"chordTolerance":0.02}));
    assert_eq!(current["result"]["undoDepth"], 0);
    assert_eq!(current["result"]["views"], json!([]));
    assert_eq!(rpc(&mut registry,loft())["ok"], true);
}

#[test]
fn loft_step_ap214_ap242_roundtrip_through_public_registry_is_an_open_surface() {
    let mut source = KernelDocumentRegistryV2::default();
    assert_eq!(rpc(&mut source,json!({"op":"open","protocolVersion":2,"documentId":"loft"}))["ok"], true);
    assert_eq!(rpc(&mut source,loft())["ok"], true);
    let entity_id = EntityIdV2("open-loft".to_owned());
    let original = source.open["loft"].session().entity(&entity_id).unwrap().body().unwrap().clone();
    for (schema, schema_marker) in [
        ("ap214", "AUTOMOTIVE_DESIGN"),
        ("ap242", "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"),
    ] {
        let command=json!({"type":"export_step","entity":"open-loft","schema":schema});
        let exported=rpc(&mut source,json!({"op":"execute","protocolVersion":2,"documentId":"loft","expectedRevision":1,"command":command}));
        assert_eq!(exported["ok"], true, "{exported}");
        assert_eq!(exported["revision"], 1);
        let text=exported["result"]["reply"]["output"]["text"].as_str().unwrap();
        assert!(text.contains(schema_marker));
        assert!(text.contains("=OPEN_SHELL("));
        assert!(text.contains("RATIONAL_B_SPLINE_SURFACE("));
        assert!(!text.contains("=CLOSED_SHELL("));
        assert!(!text.contains("=MANIFOLD_SOLID_BREP("));
        assert!(!text.contains("FACETED_BREP("));
        // Opt-in scratch evidence only. Fixtures are generated by the public
        // registry, never by the third-party verifier.
        if let Some(path) = std::env::var_os("TOMO_LOFT_STEP_PROOF_DIR") {
            std::fs::write(std::path::Path::new(&path).join(format!("loft-{schema}.step")),text).unwrap();
        }

        let mut target=KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut target,json!({"op":"open","protocolVersion":2,"documentId":"import"}))["ok"],true);
        let imported=rpc(&mut target,json!({"op":"execute","protocolVersion":2,"documentId":"import","expectedRevision":0,
            "command":{"type":"import_step","text":text}}));
        assert_eq!(imported["ok"],true,"{imported}");
        assert_eq!(imported["revision"],1);
        let session=target.open["import"].session();
        let body=session.entity(&entity_id).unwrap().body().unwrap();
        assert_eq!(body,&original);
        assert_eq!((body.shells.len(),body.faces.len(),body.loops.len(),body.edges.len(),body.vertices.len()),(1,1,1,4,4));
        assert_eq!(body.shells[0].kind,ShellKind::Open);
        assert!(body.coedges.iter().all(|edge|edge.twin.is_none()));
        assert_eq!(session.history_depths(),(1,0));

        let reexported=rpc(&mut target,json!({"op":"execute","protocolVersion":2,"documentId":"import","expectedRevision":1,"command":command}));
        assert_eq!(reexported["result"]["reply"]["output"]["text"],text);
    }
}

#[test]
fn adaptive_display_tolerance_keeps_twisted_srfpt_and_stadium_roof_lightweight() {
    let make_quad = |id: &str, p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3]| {
        json!({
            "op":"loft_sections","protocolVersion":2,"documentId":id,"expectedRevision":0,
            "loft":{
                "bodyId":id,
                "sections":[
                    {"degree":1,"knots":[0.,0.,1.,1.],"controlPoints":[{"position":p0,"weight":1.},{"position":p1,"weight":1.}]},
                    {"degree":1,"knots":[0.,0.,1.,1.],"controlPoints":[{"position":p3,"weight":1.},{"position":p2,"weight":1.}]},
                ]
            }
        })
    };
    for (id, pts, max_tris, min_tris) in [
        ("twisted-10m", [[0.,0.,0.],[10.,0.,3.],[10.,10.,8.],[0.,10.,1.]], 4_000, 100),
        ("stadium-100m", [[0.,0.,0.],[100.,0.,10.],[100.,100.,25.],[0.,100.,5.]], 6_000, 100),
    ] {
        let mut registry = KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut registry, json!({"op":"open","protocolVersion":2,"documentId":id}))["ok"], true);
        let created = rpc(&mut registry, make_quad(id, pts[0], pts[1], pts[2], pts[3]));
        assert_eq!(created["ok"], true, "{created}");
        let read = rpc(&mut registry, json!({"op":"read","protocolVersion":2,"documentId":id,"expectedRevision":1,"chordTolerance":0.001}));
        let disp = &read["result"]["views"][0]["display"];
        assert_eq!(disp["status"], "ready", "{disp}");
        let tris = disp["indices"].as_array().unwrap().len() / 3;
        println!("{id}: {tris} display triangles");
        assert!(
            tris >= min_tris && tris <= max_tris,
            "{id}: expected {min_tris}..={max_tris} display triangles, got {tris}"
        );
    }
}
