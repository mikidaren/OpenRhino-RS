//! Exact polyline Explode through the production JSON session, not display samples.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};

fn call(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let raw = req.to_string();
    let response = run_session_command_v2(r, &raw);
    println!("EXPLODE_CURVE_WIRE {}", json!([raw, response]));
    let reply: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn write(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(r, doc, json!({"op":"execute","expectedRevision":rev,"command":command}))
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(r, doc, json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
}
fn archive(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    call(r, doc, json!({"op":"checkpoint","expectedRevision":rev}))["result"]["archive"]
        .as_str().unwrap().to_owned()
}
fn explode(sources: &[&str]) -> Value {
    json!({"type":"replace_exact","edit":{"operation":"explode_curves","sources":sources,"output_prefix":"part"}})
}
fn assert_line(s: &KernelSessionV2, id: &str, a: Vec3, b: Vec3) {
    assert_eq!(s.entity(&EntityIdV2(id.into())).unwrap(), &KernelEntityV2::Curve {
        id: EntityIdV2(id.into()), curve: Curve3D::Line { start: a, end: b },
    });
}

#[test]
fn explode_authored_closed_polyline_keeps_group_layer_and_cold_undo_redo() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "authored-explode";
    let layer = "00000000-0000-4000-8000-000000000001";
    let loop_id = "00000000-0000-4000-8000-000000000002";
    let line_id = "00000000-0000-4000-8000-000000000003";
    let group = "00000000-0000-4000-8000-000000000004";
    let points = [Vec3::new(10., 1., 3.), Vec3::new(13., 4., 2.), Vec3::new(8., 5., 6.)];
    call(&mut r, doc, json!({"op":"open"}));
    write(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Projected roof","parent":null,"material":null,
        "color":[20,30,50,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true
    }}}));
    for (rev, object_id, geometry) in [
        (1, loop_id, json!({"type":"polyline","id":"loop","points":points,"closed":true})),
        (2, line_id, json!({"type":"line","id":"single","start":points[0],"end":points[1]})),
    ] {
        write(&mut r, doc, rev, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":object_id,"geometry":geometry
        }}}));
    }
    write(&mut r, doc, 3, json!({"type":"document_edit","edit":{"kind":"group","edit":{
        "op":"group","id":group,"name":"Roof edge","members":[loop_id,line_id]
    }}}));
    let before = read(&mut r, doc, 4);
    let unchanged = write(&mut r, doc, 4, explode(&["single"]));
    assert_eq!(unchanged["revision"], 4);
    assert_eq!(read(&mut r, doc, 4), before);

    let command = explode(&["single", "loop"]);
    let staged = write(&mut r, doc, 4, json!({"type":"preview","owner":"explode",
        "base_revision":4,"edit":command}));
    let staged = &staged["result"]["reply"]["output"];
    assert_eq!(staged["change"]["removed"], json!(["loop"]));
    let preview_ids = json!(["part:1:0","part:1:1","part:1:2"]);
    assert_eq!(staged["change"]["upserted"], preview_ids);
    let preview = call(&mut r,doc,json!({"op":"read","expectedRevision":4,"chordTolerance":0.001,
        "entityIds":preview_ids,"previewLease":staged["lease"]}));
    assert_eq!(read(&mut r, doc, 4), before);
    write(&mut r, doc, 4, json!({"type":"cancel_preview","lease":staged["lease"]}));

    let written = write(&mut r, doc, 4, command);
    assert_eq!(written["revision"], 5);
    let change = &written["result"]["reply"]["output"]["change"];
    assert_eq!(change["removed"], json!(["loop"]));
    assert_eq!(change["upserted"], preview_ids);
    let after = read(&mut r, doc, 5);
    for staged in preview["result"]["views"].as_array().unwrap() {
        assert!(after["views"].as_array().unwrap().contains(staged));
    }
    assert_eq!(after["undoDepth"], before["undoDepth"].as_u64().unwrap() + 1);
    let graph = &after["documentGraph"];
    assert_eq!(graph["groups"][0]["id"], group);
    let rows = graph["objects"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row["layer"] == layer));
    assert!(rows.iter().all(|row| graph["groups"][0]["members"].as_array().unwrap().contains(&row["id"])));

    let saved = archive(&mut r, doc, 5);
    let decoded = KernelSessionV2::import_checkpoint_json("explode-cold-proof", &saved).unwrap();
    for (i, &a) in points.iter().enumerate() {
        assert_line(&decoded, &format!("part:1:{i}"), a, points[(i + 1) % points.len()]);
    }
    assert_line(&decoded, "single", points[0], points[1]);
    assert!(decoded.entity(&EntityIdV2("loop".into())).is_none());
    let cold = "authored-cold";
    assert_eq!(call(&mut r, cold, json!({"op":"stage_open","archive":saved}))["revision"], 5);
    assert_eq!(write(&mut r, cold, 5, json!({"type":"undo"}))["revision"], 6);
    let undone = read(&mut r, cold, 6);
    assert_eq!(undone["documentGraph"], before["documentGraph"]);
    assert_eq!(undone["views"], before["views"]);
    assert_eq!(write(&mut r, cold, 6, json!({"type":"redo"}))["revision"], 7);
    let redone = read(&mut r, cold, 7);
    assert_eq!(redone["documentGraph"], after["documentGraph"]);
    assert_eq!(redone["views"], after["views"]);
}

#[test]
fn weighted_spatial_polyline_preview_is_read_only_and_preserves_authored_span_order() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "weighted-explode";
    call(&mut r, doc, json!({"op":"open"}));
    let points = [Vec3::new(1., 2., 3.), Vec3::new(5., -2., 4.), Vec3::new(6., 3., 12.)];
    write(&mut r, doc, 0, json!({"type":"nurbs_curve","id":"weighted","degree":1,"closed":false,
        "knots":[0.,0.,2.,5.,5.],"controls":[[1.,2.,3.,1.],[5.,-2.,4.,3.],[6.,3.,12.,2.]]
    }));
    let before = archive(&mut r, doc, 1);
    let command = explode(&["weighted"]);
    let staged = write(&mut r,doc,1,json!({"type":"preview","owner":"explode","base_revision":1,"edit":command}));
    let lease = &staged["result"]["reply"]["output"]["lease"];
    let shown = call(&mut r, doc, json!({"op":"read","expectedRevision":1,"previewLease":lease,
        "entityIds":["part:0:0","part:0:1"],"chordTolerance":0.001}));
    assert!(shown["result"]["views"].as_array().unwrap().iter()
        .all(|row| row["display"]["kind"] == "curve" && row["display"]["status"] == "ready"));
    write(&mut r,doc,1,json!({"type":"cancel_preview","lease":lease}));
    assert_eq!(archive(&mut r, doc, 1), before);
    write(&mut r, doc, 1, command);
    let saved = archive(&mut r, doc, 2);
    let decoded = KernelSessionV2::import_checkpoint_json("weighted-cold-proof", &saved).unwrap();
    assert_line(&decoded, "part:0:0", points[0], points[1]);
    assert_line(&decoded, "part:0:1", points[1], points[2]);
}

#[test]
fn explode_257_authored_segments_is_one_cold_undoable_edit() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "many-authored-segments";
    let layer = "00000000-0000-4000-8000-000000000001";
    let object = "00000000-0000-4000-8000-000000000002";
    let points: Vec<_> = (0..=257).map(|i| Vec3::new(f64::from(i), f64::from(i % 2), 3.)).collect();
    call(&mut r, doc, json!({"op":"open"}));
    write(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Long survey chain","parent":null,"material":null,
        "color":[20,30,50,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true
    }}}));
    write(&mut r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":object,"geometry":{"type":"polyline","id":"chain","points":points,"closed":false}
    }}}));
    let before = read(&mut r, doc, 2);
    let applied = write(&mut r, doc, 2, explode(&["chain"]));
    assert_eq!(applied["revision"], 3);
    let change = &applied["result"]["reply"]["output"]["change"];
    assert_eq!(change["removed"], json!(["chain"]));
    assert_eq!(change["upserted"].as_array().unwrap().len(), 257);
    let after = read(&mut r, doc, 3);
    assert_eq!(after["undoDepth"], before["undoDepth"].as_u64().unwrap() + 1);
    let objects = after["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 257);
    assert!(objects.iter().all(|row| row["layer"] == layer));

    let saved = archive(&mut r, doc, 3);
    let mut opened = KernelSessionV2::import_checkpoint_json("large-explode-cold", &saved).unwrap();
    assert!(opened.entity(&EntityIdV2("chain".into())).is_none());
    for (i, pair) in points.windows(2).enumerate() {
        assert_line(&opened, &format!("part:0:{i}"), pair[0], pair[1]);
    }
    opened.execute(tomo_nurbs::brep::v2::command::KernelCommandV2::Undo {}).unwrap();
    assert!(opened.entity(&EntityIdV2("chain".into())).is_some());
    assert_eq!(opened.document_graph().unwrap().objects.len(), 1);
    for i in 0..257 {
        assert!(opened.entity(&EntityIdV2(format!("part:0:{i}"))).is_none());
    }
    opened.execute(tomo_nurbs::brep::v2::command::KernelCommandV2::Redo {}).unwrap();
    assert_eq!(opened.document_graph().unwrap().objects.len(), 257);
    assert_line(&opened, "part:0:256", points[256], points[257]);
}

#[test]
fn explode_native_join_and_weighted_polycurve_keeps_exact_parts_groups_and_smooth_curve() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "native-rational-explode";
    let layer = "00000000-0000-4000-8000-000000000010";
    let group = "00000000-0000-4000-8000-000000000011";
    let rows = (20..24).map(|i|format!("00000000-0000-4000-8000-{i:012x}")).collect::<Vec<_>>();
    let p = |x,y,z| Vec3::new(x,y,z);
    let xy = tomo_geom::Plane::xy();
    call(&mut r,doc,json!({"op":"open"}));
    write(&mut r,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Curves","parent":null,"material":null,"color":[0,0,0,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
    }}}));
    let smooth = tomo_nurbs::NurbsCurve::circle_on_plane(xy,3.).unwrap();
    let poles = smooth.control_points.iter().map(|q|[q.pos.x,q.pos.y,q.pos.z,q.weight]).collect::<Vec<_>>();
    for (i, geometry) in [
        json!({"type":"line","id":"line","start":p(2.,-2.,0.),"end":p(2.,0.,0.)}),
        json!({"type":"arc","id":"arc","placement":xy,"radius":2.,"angles":{"min":0.,"max":2.}}),
        json!({"type":"nurbs_curve","id":"weighted","degree":2,"knots":[0.,0.,0.,1.,1.,3.,3.,3.],
            "controls":[[0.,5.,0.,1.25],[1.,4.,0.,0.75],[2.,5.,0.,1.75],[4.,9.,1.,0.5],[5.,9.,2.,1.]],
            "closed":false}),
        json!({"type":"nurbs_curve","id":"smooth","degree":smooth.degree,"knots":smooth.knots,
            "controls":poles,"closed":true}),
    ].into_iter().enumerate() {
        write(&mut r,doc,1+i as u64,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":rows[i],"geometry":geometry
        }}}));
    }
    write(&mut r,doc,5,json!({"type":"document_edit","edit":{"kind":"group","edit":{
        "op":"group","id":group,"name":"Rational curves","members":rows
    }}}));
    let joined = write(&mut r,doc,6,json!({"type":"replace_exact","edit":{"operation":"join",
        "sources":["line","arc"],"result":"joined","chart":xy,"closed":false
    }}));
    assert_eq!(joined["revision"],7);
    let before = read(&mut r,doc,7);
    let saved_before = archive(&mut r,doc,7);
    assert_eq!(write(&mut r,doc,7,explode(&["smooth"]))["revision"],7);
    assert_eq!(archive(&mut r,doc,7),saved_before);

    let command = explode(&["joined","smooth","weighted"]);
    let ids = ["part:0:0","part:0:1","part:2:0","part:2:1"];
    let stage = write(&mut r,doc,7,json!({"type":"preview","owner":"parts","base_revision":7,"edit":command}));
    let output = &stage["result"]["reply"]["output"];
    let lease = &output["lease"];
    assert_eq!(output["change"]["upserted"],json!(ids));
    assert_eq!(output["change"]["removed"],json!(["joined","weighted"]));
    let peek = call(&mut r,doc,json!({"op":"read","expectedRevision":7,"previewLease":lease,
        "entityIds":ids,"chordTolerance":0.001}));
    let ghosts = peek["result"]["views"].as_array().unwrap();
    assert_eq!(ghosts.len(),4);
    assert!(ghosts.iter().all(|v|v["display"]["status"]=="ready"));
    write(&mut r,doc,7,json!({"type":"cancel_preview","lease":lease}));
    assert_eq!(archive(&mut r,doc,7),saved_before);

    let changed = write(&mut r,doc,7,command);
    assert_eq!(changed["revision"],8);
    assert_eq!(changed["result"]["reply"]["output"]["change"],output["change"]);
    let after = read(&mut r,doc,8);
    let authored = after["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(authored.len(),5);
    assert!(authored.iter().all(|row|row["layer"]==layer
        && after["documentGraph"]["groups"][0]["members"].as_array().unwrap().contains(&row["id"])));
    assert!(ghosts.iter().all(|v| after["views"].as_array().unwrap().contains(v)));
    assert_eq!(after["undoDepth"],before["undoDepth"].as_u64().unwrap()+1);

    fn spline(s: &KernelSessionV2, id: &str) -> tomo_nurbs::NurbsCurve {
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
            s.entity(&EntityIdV2(id.into())) else { panic!("missing exact spline {id}") };
        curve.clone()
    }
    let saved = archive(&mut r,doc,8);
    let source = KernelSessionV2::import_checkpoint_json("source-before-explode",&saved_before).unwrap();
    let restored = KernelSessionV2::import_checkpoint_json("exploded",&saved).unwrap();
    assert_eq!(spline(&source,"smooth"),spline(&restored,"smooth"));
    for (entity, prefix, min, mid, max) in [("joined","part:0",0.,1.,2.),("weighted","part:2",0.,1.,3.)] {
        let parent = spline(&source,entity);
        for (j,a,b) in [(0,min,mid),(1,mid,max)] {
            let piece = spline(&restored,&format!("{prefix}:{j}"));
            assert_eq!(piece,parent.subcurve(a,b).unwrap());
        }
    }
    let cold = "native-rational-explode-cold";
    call(&mut r,cold,json!({"op":"stage_open","archive":saved}));
    write(&mut r,cold,8,json!({"type":"undo"}));
    let undo=read(&mut r,cold,9);
    assert_eq!(undo["views"],before["views"]);
    assert_eq!(undo["documentGraph"],before["documentGraph"]);
    write(&mut r,cold,9,json!({"type":"redo"}));
    let redo=read(&mut r,cold,10);
    assert_eq!(redo["views"],after["views"]);
    assert_eq!(redo["documentGraph"],after["documentGraph"]);
}

#[test]
fn old_authored_explode_witness_still_ignores_composite_in_mixed_selection() {
    // Produced by the pre-composite kernel, when Explode on the same selection
    // changed only the polyline. Replaying it must not expand the old edit.
    let legacy = include_str!("fixtures/explode_legacy_mixed_v6.json");
    let mut r = KernelDocumentRegistryV2::default();
    let d = "legacy-mixed-explode-roundtrip";
    assert_eq!(call(&mut r,d,json!({"op":"stage_open","archive":legacy}))["revision"],4);
    let applied = read(&mut r,d,4);
    let views = applied["views"].as_array().unwrap();
    assert_eq!(views.len(),3);
    for id in ["legacy-composite","part:1:0","part:1:1"] {
        assert!(views.iter().any(|v|v["entityId"]==id));
    }
    write(&mut r,d,4,json!({"type":"undo"}));
    let undo = read(&mut r,d,5);
    assert!(undo["views"].as_array().unwrap().iter().any(|v|v["entityId"]=="polyline"));
    write(&mut r,d,5,json!({"type":"redo"}));
    let redo = read(&mut r,d,6);
    assert_eq!(redo["views"],applied["views"]);
    assert_eq!(redo["documentGraph"],applied["documentGraph"]);
}

#[test]
fn tiny_uniform_rational_gauge_explodes_tangent_seam_without_rewriting_weights() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "explode-tiny-native-gauge";
    call(&mut r,d,json!({"op":"open"}));
    let curve = |id, positions: &[[f64;4]], knots| {
        let controls = positions.iter().map(|&[x,y,z,w]| [x,y,z,w*1e-305]).collect::<Vec<_>>();
        json!({"type":"nurbs_curve","id":id,"degree":2,"controls":controls,"knots":knots,"closed":false})
    };
    let half = std::f64::consts::FRAC_1_SQRT_2;
    write(&mut r,d,0,curve("joined",&[[2.,-2.,0.,1.],[2.,-1.,0.,1.],[2.,0.,0.,1.],
        [2.,2.,0.,half],[0.,2.,0.,1.]],vec![0.,0.,0.,1.,1.,2.,2.,2.]));
    write(&mut r,d,1,curve("smooth",&[[2.,0.,0.,1.],[2.,2.,0.,half],[0.,2.,0.,1.],
        [-2.,2.,0.,half],[-2.,0.,0.,1.]],vec![0.,0.,0.,1.,1.,2.,2.,2.]));
    let before = archive(&mut r,d,2);
    let unchanged = write(&mut r,d,2,explode(&["smooth"]));
    assert_eq!(unchanged["revision"],2);
    let done = write(&mut r,d,2,explode(&["joined","smooth"]));
    assert_eq!(done["revision"],3);
    let saved = archive(&mut r,d,3);
    let old = KernelSessionV2::import_checkpoint_json("tiny-before",&before).unwrap();
    let new = KernelSessionV2::import_checkpoint_json("tiny-after",&saved).unwrap();
    let spline = |s: &KernelSessionV2, id: &str| -> tomo_nurbs::NurbsCurve {
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
            s.entity(&EntityIdV2(id.into())) else { panic!("missing curve {id}") };
        curve.clone()
    };
    let original = spline(&old,"joined");
    assert_eq!(spline(&new,"part:0:0"),original.subcurve(0.,1.).unwrap());
    assert_eq!(spline(&new,"part:0:1"),original.subcurve(1.,2.).unwrap());
    assert_eq!(spline(&new,"smooth"),spline(&old,"smooth"));
}

#[test]
fn painted_shell_and_rational_explode_share_one_cold_history() {
    use std::collections::BTreeSet;
    use tomo_geom::Plane;
    use tomo_nurbs::{brep::v2::{measure::measure, ShellKind, Surface3D}, NurbsCurve};

    let mut r = KernelDocumentRegistryV2::default();
    let doc = "painted-shell-rational-explode";
    let uid = |n| format!("00000000-0000-4000-8000-{n:012x}");
    let solids = uid(10);
    let curves = uid(11);
    let wall_row = uid(20);
    let sentinel_row = uid(21);
    let weighted_row = uid(22);
    let finish = uid(23);
    let document_edit = |kind: &str, edit: Value| {
        json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
    };
    let layer = |id: &str, name: &str| json!({
        "id":id,"name":name,"parent":null,"material":null,"color":[45,120,180,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
    });
    call(&mut r, doc, json!({"op":"open"}));
    assert_eq!(write(&mut r, doc, 0, document_edit("initialize", layer(&solids, "Envelope")))["revision"], 1);
    assert_eq!(write(&mut r, doc, 1, document_edit("layer",
        json!([{"kind":"create","layer":layer(&curves, "Curves")}])))["revision"], 2);
    let box_geometry = |id: &str, origin: Vec3, width, depth, height| {
        let placement = Plane { origin, ..Plane::xy() };
        json!({"type":"box","id":id,"placement":placement,"width":width,"depth":depth,"height":height})
    };
    for (rev, layer, row, geometry) in [
        (2, &solids, &wall_row, box_geometry("wall", Vec3::new(0.15,0.23,0.), 6.,4.,3.)),
        (3, &solids, &sentinel_row, box_geometry("sentinel", Vec3::new(9.15,0.23,0.), 4.,3.,2.)),
        (4, &curves, &weighted_row, json!({
            "type":"nurbs_curve","id":"weighted","degree":2,"knots":[0.,0.,0.,1.,1.,3.,3.,3.],
            "controls":[[0.,5.,0.,1.25],[1.,4.,0.,0.75],[2.,5.,0.,1.75],[4.,9.,1.,0.5],[5.,9.,2.,1.]],"closed":false
        })),
    ] {
        let cmd = document_edit("create_on_layer", json!({"layer":layer,"object_id":row,"geometry":geometry}));
        assert_eq!(write(&mut r, doc, rev, cmd)["revision"], rev + 1);
    }

    let seed = KernelSessionV2::import_checkpoint_json("solid-seed", &archive(&mut r, doc, 5)).unwrap();
    let wall_id = EntityIdV2("wall".into());
    let sentinel_id = EntityIdV2("sentinel".into());
    // Surface frames are body-local. Only the actual native topology determines
    // the face IDs that the paint and shell commands may name.
    let face = |id: &EntityIdV2, axis: Vec3, station: f64| {
        seed.entity(id).unwrap().body().unwrap().faces.iter().find_map(|face| match &face.surface {
            Surface3D::Plane { frame } if frame.normal.dot(axis).abs() > 0.999
                && (frame.origin.dot(axis) - station).abs() < 1e-9 => Some(face.id.0.clone()),
            _ => None,
        }).unwrap()
    };
    let top = face(&wall_id, Vec3::unit_z(), 3.);
    let sentinel_top = face(&sentinel_id, Vec3::unit_z(), 2.);
    let openings = [top.clone(), face(&wall_id, Vec3::unit_x(), 0.), face(&wall_id, Vec3::unit_x(), 6.)];
    let clear = [0u8; 4];
    let material = json!({
        "id":finish,"name":"Face finish","plugin_id":null,"ambient":clear,"diffuse":[149,73,41,0],
        "emission":clear,"specular":clear,"reflection":clear,"transparent":clear,"ior":1.5,
        "reflectivity":0.,"shine":0.,"transparency":0.,"shareable":true,"disable_lighting":false,
        "fresnel":false,"reflection_glossiness":0.,"refraction_glossiness":0.,"fresnel_ior":1.5,
        "render_material_id":null,"use_texture_alpha":false
    });
    let paint = document_edit("paint", json!({"initialize":null,"attach":[],"material":material,
        "targets":[{"kind":"face","id":wall_row,"face":top},{"kind":"face","id":sentinel_row,"face":sentinel_top}]}));
    assert_eq!(write(&mut r, doc, 5, paint)["revision"], 6);
    let graph_and_views = |read: Value| (read["documentGraph"].clone(), read["views"].clone());
    let original = graph_and_views(read(&mut r, doc, 6));
    let original_archive = archive(&mut r, doc, 6);

    let shell = json!({"type":"shell_solids","members":[{"body":"wall","inward_thickness":0.25,
        "boundary":{"kind":"open","opening_faces":openings}}]});
    let stage_shell = |r: &mut KernelDocumentRegistryV2| {
        let staged = write(r,doc,6,json!({"type":"preview","owner":"painted-rim","base_revision":6,"edit":shell}));
        assert_eq!(staged["revision"], 6);
        staged["result"]["reply"]["output"].clone()
    };
    let staged = stage_shell(&mut r);
    let change = &staged["change"];
    assert_eq!(change["upserted"], json!(["wall"]));
    assert_eq!(change["document_changed"], true);
    assert!(change.get("document_upserted").is_none());
    assert!(change.get("document_removed").is_none());
    let split_top = change["topology"]["split"].as_array().unwrap().iter().find(|row| {
        row["from"]["body"] == "wall" && row["from"]["entity"] == json!({"kind":"face","id":top})
    }).unwrap();
    let successors = split_top["into"].as_array().unwrap();
    assert_eq!(successors.len(), 2);
    let mut new_bindings = BTreeSet::from([(sentinel_row.clone(), sentinel_top.clone())]);
    for face in successors {
        assert_eq!(face["body"], "wall");
        assert_eq!(face["entity"]["kind"], "face");
        assert!(new_bindings.insert((wall_row.clone(), face["entity"]["id"].as_str().unwrap().into())));
    }
    assert!(!new_bindings.contains(&(wall_row.clone(), top.clone())));
    let ghost = call(&mut r, doc, json!({"op":"read","expectedRevision":6,"previewLease":staged["lease"],
        "entityIds":["wall"],"chordTolerance":0.001}));
    let ghost = &ghost["result"]["views"][0];
    assert_eq!(ghost["display"]["kind"], "body");
    assert_eq!(ghost["display"]["status"], "ready");
    write(&mut r, doc, 6, json!({"type":"cancel_preview","lease":staged["lease"]}));
    assert_eq!(archive(&mut r, doc, 6), original_archive);
    let retry = stage_shell(&mut r);
    assert_eq!(retry["change"], *change);
    let committed = write(&mut r, doc, 6, json!({"type":"commit_preview","lease":retry["lease"]}));
    assert_eq!(committed["revision"], 7);
    assert_eq!(committed["result"]["reply"]["output"]["change"], *change);
    let shell_only = graph_and_views(read(&mut r, doc, 7));
    assert!(shell_only.1.as_array().unwrap().contains(ghost));
    let shell_archive = archive(&mut r, doc, 7);

    let parts = ["part:0:0", "part:0:1"];
    let stage_parts = |r: &mut KernelDocumentRegistryV2| {
        let staged = write(r,doc,7,json!({"type":"preview","owner":"weighted-parts","base_revision":7,
            "edit":explode(&["weighted"])}));
        assert_eq!(staged["revision"], 7);
        staged["result"]["reply"]["output"].clone()
    };
    let staged = stage_parts(&mut r);
    assert_eq!(staged["change"]["upserted"], json!(parts));
    assert_eq!(staged["change"]["removed"], json!(["weighted"]));
    let ghosts = call(&mut r, doc, json!({"op":"read","expectedRevision":7,"previewLease":staged["lease"],
        "entityIds":parts,"chordTolerance":0.001}));
    let ghosts = ghosts["result"]["views"].as_array().unwrap();
    assert_eq!(ghosts.len(), 2);
    assert!(ghosts.iter().all(|row| row["display"]["kind"] == "curve" && row["display"]["status"] == "ready"));
    write(&mut r, doc, 7, json!({"type":"cancel_preview","lease":staged["lease"]}));
    assert_eq!(archive(&mut r, doc, 7), shell_archive);
    let retry = stage_parts(&mut r);
    assert_eq!(retry["change"], staged["change"]);
    let committed = write(&mut r, doc, 7, json!({"type":"commit_preview","lease":retry["lease"]}));
    assert_eq!(committed["revision"], 8);
    assert_eq!(committed["result"]["reply"]["output"]["change"], staged["change"]);
    let both = graph_and_views(read(&mut r, doc, 8));
    assert!(ghosts.iter().all(|row| both.1.as_array().unwrap().contains(row)));
    let saved = archive(&mut r, doc, 8);

    let painted = KernelSessionV2::import_checkpoint_json("before-shell", &original_archive).unwrap();
    let shelled = KernelSessionV2::import_checkpoint_json("after-shell", &shell_archive).unwrap();
    let decoded = KernelSessionV2::import_checkpoint_json("both-witnesses", &saved).unwrap();
    let bindings = |s: &KernelSessionV2| s.document_graph().unwrap().materials.iter()
        .find(|m| m.id.0 == finish).unwrap().face_bindings.iter()
        .map(|(row, face)| (row.0.clone(), face.clone())).collect::<BTreeSet<_>>();
    assert_eq!(bindings(&painted), BTreeSet::from([(wall_row.clone(),top),(sentinel_row.clone(),sentinel_top)]));
    assert_eq!(bindings(&shelled), new_bindings);
    assert_eq!(bindings(&decoded), new_bindings);
    let wall = shelled.entity(&wall_id).unwrap().body().unwrap();
    let old_wall = painted.entity(&wall_id).unwrap().body().unwrap();
    assert_eq!(shelled.document_graph().unwrap().objects, painted.document_graph().unwrap().objects);
    assert_eq!(shelled.document_graph().unwrap().layers, painted.document_graph().unwrap().layers);
    assert!(wall.shells.iter().all(|shell| shell.kind != ShellKind::Open));
    let volume = measure(wall).unwrap().volume;
    assert!(volume > 0. && volume < measure(old_wall).unwrap().volume);
    assert_eq!(decoded.entity(&wall_id), shelled.entity(&wall_id));
    assert_eq!(decoded.entity(&sentinel_id), seed.entity(&sentinel_id));

    fn spline(s: &KernelSessionV2, id: &str) -> NurbsCurve {
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
            s.entity(&EntityIdV2(id.into())) else { panic!("missing exact spline {id}") };
        curve.clone()
    }
    let weighted = spline(&shelled, "weighted");
    assert!(decoded.entity(&EntityIdV2("weighted".into())).is_none());
    for (id, a, b) in [(parts[0], 0., 1.), (parts[1], 1., 3.)] {
        assert_eq!(spline(&decoded, id), weighted.subcurve(a,b).unwrap());
        let row = both.0["objects"].as_array().unwrap().iter().find(|row| row["entityId"] == id).unwrap();
        assert_eq!(row["layer"], curves);
    }

    let archive_json: Value = serde_json::from_str(&saved).unwrap();
    let solid_witness = &archive_json["edits"][6]["mixed_witness"];
    assert_eq!(solid_witness["base_revision"], 6);
    assert_eq!(solid_witness["operation"], json!({"kind":"solid_feature_rows","sources":["wall"]}));
    assert!(solid_witness.get("rational_explode").is_none());
    let rational_witness = &archive_json["edits"][7]["mixed_witness"];
    assert_eq!(rational_witness["base_revision"], 7);
    assert_eq!(rational_witness["operation"], json!({"kind":"replacement","edit":explode(&["weighted"])["edit"]}));
    assert_eq!(rational_witness["rational_explode"], true);

    let cold = "painted-shell-rational-explode-cold";
    assert_eq!(call(&mut r,cold,json!({"op":"stage_open","archive":saved}))["revision"], 8);
    assert_eq!(archive(&mut r, cold, 8), saved);
    assert_eq!(graph_and_views(read(&mut r, cold, 8)), both);
    for (rev, command, expected) in [
        (8, "undo", &shell_only), (9, "undo", &original),
        (10, "redo", &shell_only), (11, "redo", &both),
    ] {
        assert_eq!(write(&mut r,cold,rev,json!({"type":command}))["revision"], rev + 1);
        assert_eq!(&graph_and_views(read(&mut r, cold, rev + 1)), expected);
    }
}
