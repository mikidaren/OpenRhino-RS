//! Wire-level & geometric tests for all 17 Wave 4A exact curve & edge ops.
use super::command::{EntityIdV2, KernelCommandV2, KernelEntityV2};
use super::extra_curve_ops::curve3d_to_nurbs;
use super::session::KernelSessionV2;
use super::Curve3D;
use serde_json::json;
use tomo_geom::{Plane, Vec3};

fn exec_json(session: &mut KernelSessionV2, wire: serde_json::Value) {
    let cmd: KernelCommandV2 = serde_json::from_value(wire).expect("valid wire command");
    assert!(cmd.is_mutating(), "extra_curve_op must be mutating");
    session.execute(cmd).expect("session execute succeeded");
}

fn line_cmd(id: &str, a: [f64; 3], b: [f64; 3]) -> serde_json::Value {
    json!({ "type": "line", "id": id, "start": a, "end": b })
}

fn curve_of(session: &KernelSessionV2, id: &str) -> Curve3D {
    match session.entity(&EntityIdV2(id.into())).expect("entity exists") {
        KernelEntityV2::Curve { curve, .. } => curve.clone(),
        other => panic!("expected curve for {id}, got {other:?}"),
    }
}

#[test]
fn blend_crv_and_arc_blend_join_endpoints_smoothly() {
    let mut s = KernelSessionV2::new("wave4a-blend").unwrap();
    exec_json(&mut s, line_cmd("a", [0.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
    exec_json(&mut s, line_cmd("b", [4.0, 2.0, 0.0], [4.0, 5.0, 0.0]));

    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "bl1",
        "op": { "op": "blend_crv", "a": "a", "b": "b", "g2": false, "bulge_a": 1.0, "bulge_b": 1.0 }
    }));
    let c1 = curve3d_to_nurbs(&curve_of(&s, "bl1_1")).unwrap();
    assert!((c1.start_point().distance(Vec3::new(2.0, 0.0, 0.0))) < 1e-6);
    assert!((c1.end_point().distance(Vec3::new(4.0, 2.0, 0.0))) < 1e-6);

    // Undo / Redo
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&EntityIdV2("bl1_1".into())).is_none());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(s.entity(&EntityIdV2("bl1_1".into())).is_some());

    // G2 quintic blend
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "bl2",
        "op": { "op": "blend_crv", "a": "a", "b": "b", "g2": true }
    }));
    let c2 = curve3d_to_nurbs(&curve_of(&s, "bl2_1")).unwrap();
    assert_eq!(c2.degree, 5);

    // ArcBlend (biarc)
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "ab",
        "op": { "op": "arc_blend", "a": "a", "b": "b", "ratio": 0.5 }
    }));
    assert!(s.entity(&EntityIdV2("ab_1".into())).is_some());
    assert!(s.entity(&EntityIdV2("ab_2".into())).is_some());
}

#[test]
fn match_connect_change_degree_simplify_project_work() {
    let mut s = KernelSessionV2::new("wave4a-edit").unwrap();
    exec_json(&mut s, line_cmd("l1", [0.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
    exec_json(&mut s, line_cmd("l2", [3.0, 1.0, 0.0], [3.0, 4.0, 0.0]));

    // ConnectCurves meets at (3,0,0)
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "cn",
        "op": { "op": "connect_curves", "a": "l1", "b": "l2", "delete_input": true }
    }));
    match curve_of(&s, "l1") {
        Curve3D::Line { end, .. } => assert!(end.distance(Vec3::new(3.0, 0.0, 0.0)) < 1e-6),
        other => panic!("expected Line, got {other:?}"),
    }

    // MatchCurve G1 copy
    exec_json(&mut s, line_cmd("m1", [0.0, 0.0, 0.0], [1.0, 0.5, 0.0]));
    exec_json(&mut s, line_cmd("m2", [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "mc",
        "op": { "op": "match_curve", "source": "m1", "target": "m2", "continuity": 1, "average": false, "delete_input": false }
    }));
    let matched = curve3d_to_nurbs(&curve_of(&s, "mc_1")).unwrap();
    assert!(matched.end_point().distance(Vec3::new(2.0, 0.0, 0.0)) < 1e-6);

    // ChangeDegree exact elevation 1 -> 3 preserves midpoint
    exec_json(&mut s, line_cmd("dg", [0.0, 0.0, 0.0], [4.0, 2.0, 0.0]));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "dgo",
        "op": { "op": "change_degree", "sources": ["dg"], "degree": 3, "delete_input": false }
    }));
    let deg3 = curve3d_to_nurbs(&curve_of(&s, "dgo_1")).unwrap();
    assert_eq!(deg3.degree, 3);
    assert!(deg3.evaluate(0.5).distance(Vec3::new(2.0, 1.0, 0.0)) < 1e-6);

    // SimplifyCrv collapses degree-3 straight line back to exact Line
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "sp",
        "op": { "op": "simplify_crv", "sources": ["dgo_1"], "tolerance": 1e-4, "delete_input": false }
    }));
    assert!(matches!(curve_of(&s, "sp_1"), Curve3D::Line { .. }));

    // ProjectToCPlane flattens Z=5 line to Z=0
    exec_json(&mut s, line_cmd("pz", [0.0, 0.0, 5.0], [3.0, 0.0, 5.0]));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "pr",
        "op": {
            "op": "project_to_cplane",
            "sources": ["pz"],
            "plane": { "origin": [0.0, 0.0, 0.0], "x_axis": [1.0, 0.0, 0.0], "y_axis": [0.0, 1.0, 0.0], "normal": [0.0, 0.0, 1.0] },
            "delete_input": false
        }
    }));
    match curve_of(&s, "pr_1") {
        Curve3D::Line { start, end } => {
            assert!(start.z.abs() < 1e-9 && end.z.abs() < 1e-9);
        }
        other => panic!("expected Line, got {other:?}"),
    }
}

#[test]
fn change_degree_elevation_preserves_weighted_single_and_multispan_curves() {
    let cases = [
        (
            "weighted_single",
            4,
            true,
            json!([0,0,0,1,1,1]),
            json!([[0,0,0,1],[2,2,1,0.75],[4,0,0,1]]),
        ),
        (
            "weighted_multi",
            5,
            false,
            json!([-2,-2,-2,-0.4,0.65,0.65,2,2,2]),
            json!([[1,-2,0.5,1.25],[2.5,1,2,0.75],[4,-3,-0.5,1.4],[6,2,1,1.125],[7,2,2,0.8],[8,0,3,0.9]]),
        ),
        (
            "unit_multi",
            4,
            true,
            json!([0,0,0,0.4,0.75,1,1,1]),
            json!([[0,0,0,1],[1,1,2,1],[2,-1,1,1],[4,3,1,1],[6,0,2,1]]),
        ),
    ];
    let breaks = |knots: &[f64]| {
        let mut values = knots.to_vec();
        values.dedup();
        values
    };
    for (id, target, delete_input, knots, controls) in cases {
        let mut session = KernelSessionV2::new(id).unwrap();
        exec_json(&mut session, json!({
            "type":"nurbs_curve","id":id,"degree":2,"knots":knots,"controls":controls,"closed":false
        }));
        let input = curve_of(&session, id);
        let source = curve3d_to_nurbs(&input).unwrap();
        exec_json(&mut session, json!({
            "type":"extra_curve_op","output_prefix":"raised",
            "op":{"op":"change_degree","sources":[id],"degree":target,"delete_input":delete_input}
        }));
        let result_id = if delete_input { id } else { "raised_1" };
        let result = curve_of(&session, result_id);
        let elevated = curve3d_to_nurbs(&result).unwrap();
        assert_eq!(elevated.degree, target);
        assert_eq!(elevated.domain(), source.domain());
        assert_eq!(breaks(&elevated.knots), breaks(&source.knots));
        assert_eq!(elevated.control_points.first(), source.control_points.first());
        assert_eq!(elevated.control_points.last(), source.control_points.last());
        assert_eq!(elevated.control_points.iter().any(|cp| cp.weight != 1.0), id != "unit_multi");
        let (start, end) = source.domain();
        let drift = (0..=256).map(|i| {
            let u = start + (end - start) * f64::from(i) / 256.0;
            source.evaluate(u).distance(elevated.evaluate(u))
        }).fold(0.0_f64, f64::max);
        assert!(drift <= 1e-9, "{id} degree elevation moved by {drift}");
        if !delete_input {
            assert_eq!(curve_of(&session, id), input);
        }
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve_of(&session, id), input);
        if !delete_input {
            assert!(session.entity(&EntityIdV2(result_id.into())).is_none());
        }
        session.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve_of(&session, result_id), result);
    }
}

#[test]
fn offset_multiple_stages_every_signed_step_for_each_source_on_the_requested_layer() {
    use super::command::KernelOutputV2;
    use super::session_document::{
        DocumentEditV2, DocumentGeometryV2, DocumentIdV2, DocumentLayerV2, DocumentMaterialSourceV2,
        DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2, LayerEditV2,
    };

    let mut session = KernelSessionV2::new("offset-multiple-count").unwrap();
    let uid = |i: usize| DocumentIdV2(format!("00000000-0000-4000-8000-{i:012x}"));
    let a = EntityIdV2("rail-a".into());
    let b = EntityIdV2("rail-b".into());
    exec_json(&mut session, line_cmd(&a.0, [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]));
    exec_json(&mut session, line_cmd(&b.0, [0.0, 10.0, 0.0], [4.0, 10.0, 0.0]));

    let layer = |id: usize, name: &str| DocumentLayerV2 {
        id: uid(id), name: name.into(), parent: None, material: None, color: [0; 4],
        plot_color: [0; 4], plot_weight_mm: 0., visible: true, locked: false, expanded: true,
    };
    let originals: Vec<_> = [a.clone(), b.clone()].into_iter().enumerate().map(|(i, id)| DocumentObjectV2 {
        id: uid(i + 1), name: id.0.clone(), owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal, layer: uid(10), material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id },
    }).collect();
    for edit in [
        DocumentEditV2::Initialize(layer(10, "Sources")),
        DocumentEditV2::Layer(vec![LayerEditV2::Create { layer: layer(20, "Results") }]),
        DocumentEditV2::Attach(originals.clone()),
    ] {
        session.execute(KernelCommandV2::DocumentEdit { edit }).unwrap();
    }
    let source_curves = [curve_of(&session, &a.0), curve_of(&session, &b.0)];

    for (case, (distance, both_sides, expected)) in [
        (0.75, false, vec![0.75, 1.5, 2.25, 3.0]),
        (-0.75, false, vec![-0.75, -1.5, -2.25, -3.0]),
        (-0.75, true, vec![-0.75, 0.75, -1.5, 1.5, -2.25, 2.25, -3.0, 3.0]),
    ].into_iter().enumerate() {
        let count = 2 * expected.len();
        let first_object = 100 + case * 32;
        let object_ids: Vec<_> = (first_object..first_object + count).map(uid).collect();
        let prefix = format!("offset-{case}");
        let expected_curves: Vec<_> = [0.0, 10.0].into_iter().flat_map(|y| expected.iter().map(move |dy| {
            Curve3D::Line { start: Vec3::new(0.0, y + dy, 0.0), end: Vec3::new(4.0, y + dy, 0.0) }
        })).collect();
        let entity_ids: Vec<_> = (1..=count).map(|i| EntityIdV2(format!("{prefix}_{i}"))).collect();
        let revision = session.revision();
        let wire = json!({
            "type": "extra_curve_op", "output_prefix": prefix, "layer": uid(20), "object_ids": object_ids,
            "op": { "op": "offset_multiple", "sources": [a, b], "distance": distance, "count": 4, "both_sides": both_sides }
        });
        let command: KernelCommandV2 = serde_json::from_value(wire).unwrap();
        let reply = session.execute(KernelCommandV2::Preview {
            owner: "offset-count".into(), base_revision: revision, edit: Box::new(command.clone()),
        }).unwrap();
        let KernelOutputV2::Preview { lease, change } = reply.output else { panic!("expected preview") };
        assert_eq!(session.revision(), revision);
        assert_eq!(change.upserted.len(), count);
        assert!(change.removed.is_empty());
        let keys = session.preview_entities(&lease, &entity_ids).unwrap();
        for (actual, expected) in keys.into_iter().zip(&expected_curves) {
            let KernelEntityV2::Curve { curve, .. } = actual else { panic!("expected a native curve") };
            assert_eq!(curve, expected);
        }
        assert_eq!(session.document_graph().unwrap().objects, originals);
        let preview = session.preview_document_graph(&lease).unwrap().unwrap();
        assert_eq!(preview.objects.len(), count + originals.len());
        for id in &object_ids {
            let obj = preview.objects.iter().find(|o| o.id == *id).unwrap();
            assert_eq!(obj.layer, uid(20));
        }

        session.execute(command).unwrap();
        assert_eq!(session.revision(), revision + 1);
        assert_eq!(session.document_graph().unwrap().objects.len(), count + originals.len());
        for (id, expected) in entity_ids.iter().zip(&expected_curves) {
            assert_eq!(curve_of(&session, &id.0), *expected);
        }
        for id in &object_ids {
            let obj = session.document_graph().unwrap().objects.iter().find(|o| o.id == *id).unwrap();
            assert_eq!(obj.layer, uid(20));
        }
        assert_eq!([curve_of(&session, &a.0), curve_of(&session, &b.0)], source_curves);
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(session.document_graph().unwrap().objects, originals);
        assert!(entity_ids.iter().all(|id| session.entity(id).is_none()));
        session.execute(KernelCommandV2::Redo {}).unwrap();
        for (id, expected) in entity_ids.iter().zip(&expected_curves) {
            assert_eq!(curve_of(&session, &id.0), *expected);
        }
        session.execute(KernelCommandV2::Undo {}).unwrap();
    }
}

#[test]
fn tween_offset_multiple_crv2view_reverse_fit_fair_subcrv_curve_boolean() {
    let mut s = KernelSessionV2::new("wave4a-misc").unwrap();
    exec_json(&mut s, line_cmd("t1", [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]));
    exec_json(&mut s, line_cmd("t2", [0.0, 4.0, 0.0], [4.0, 4.0, 0.0]));

    // TweenCurves (count=3 -> y=1,2,3)
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "tw",
        "op": { "op": "tween_curves", "a": "t1", "b": "t2", "count": 3 }
    }));
    match curve_of(&s, "tw_2") {
        Curve3D::Line { start, .. } => assert!((start.y - 2.0).abs() < 1e-6),
        other => panic!("expected Line, got {other:?}"),
    }

    // OffsetMultiple both_sides
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "om",
        "op": { "op": "offset_multiple", "sources": ["t1"], "distance": 1.5, "both_sides": true }
    }));
    for (id, y) in [("om_1", 1.5), ("om_2", -1.5)] {
        assert_eq!(curve_of(&s, id), Curve3D::Line {
            start: Vec3::new(0.0, y, 0.0),
            end: Vec3::new(4.0, y, 0.0),
        });
    }
    assert!(s.entity(&EntityIdV2("om_3".into())).is_none());

    // Crv2View
    exec_json(&mut s, line_cmd("plan", [0.0, 0.0, 0.0], [4.0, 2.0, 0.0]));
    exec_json(&mut s, line_cmd("elev", [0.0, 0.0, 0.0], [4.0, 0.0, 3.0]));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "c2v",
        "op": { "op": "crv2_view", "plan": "plan", "elevation": "elev", "samples": 16 }
    }));
    let c2v = curve3d_to_nurbs(&curve_of(&s, "c2v_1")).unwrap();
    assert!((c2v.end_point().z - 3.0).abs() < 1e-4);

    // ReverseCurve
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "rv",
        "op": { "op": "reverse_curve", "sources": ["t1"] }
    }));
    match curve_of(&s, "t1") {
        Curve3D::Line { start, end } => {
            assert!(start.distance(Vec3::new(4.0, 0.0, 0.0)) < 1e-6);
            assert!(end.distance(Vec3::new(0.0, 0.0, 0.0)) < 1e-6);
        }
        other => panic!("expected reversed Line, got {other:?}"),
    }

    // SubCrv
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "sc",
        "op": { "op": "sub_crv", "source": "t2", "start_param": 0.25, "end_param": 0.75 }
    }));
    match curve_of(&s, "sc_1") {
        Curve3D::Line { start, end } => {
            assert!((start.x - 1.0).abs() < 1e-6 && (end.x - 3.0).abs() < 1e-6);
        }
        other => panic!("expected Line, got {other:?}"),
    }

    // FitCrv & FairCurve on degree-3 curve
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "fc_in",
        "op": { "op": "change_degree", "sources": ["t2"], "degree": 3, "delete_input": false }
    }));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "fit",
        "op": { "op": "fit_crv", "sources": ["fc_in_1"], "degree": 3, "tolerance": 0.01, "delete_input": false }
    }));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "fair",
        "op": { "op": "fair_curve", "sources": ["fc_in_1"], "tolerance": 0.05, "iterations": 3, "delete_input": false }
    }));
    assert!(s.entity(&EntityIdV2("fit_1".into())).is_some());
    assert!(s.entity(&EntityIdV2("fair_1".into())).is_some());

    // CurveBoolean union of two crossing rectangles preserves concave '+' shape (area = 20, 12 verts)
    exec_json(&mut s, json!({
        "type": "polyline", "id": "sq1", "closed": true,
        "points": [
            {"x":-1.0,"y":-3.0,"z":0.0},
            {"x": 1.0,"y":-3.0,"z":0.0},
            {"x": 1.0,"y": 3.0,"z":0.0},
            {"x":-1.0,"y": 3.0,"z":0.0}
        ]
    }));
    exec_json(&mut s, json!({
        "type": "polyline", "id": "sq2", "closed": true,
        "points": [
            {"x":-3.0,"y":-1.0,"z":0.0},
            {"x": 3.0,"y":-1.0,"z":0.0},
            {"x": 3.0,"y": 1.0,"z":0.0},
            {"x":-3.0,"y": 1.0,"z":0.0}
        ]
    }));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "cb",
        "op": { "op": "curve_boolean", "sources": ["sq1", "sq2"], "mode": "union", "combine_regions": true, "delete_input": false }
    }));
    let cb = curve3d_to_nurbs(&curve_of(&s, "cb_1")).unwrap();
    let mut ring: Vec<Vec3> = cb.control_points.iter().map(|cp| cp.pos).collect();
    if ring.len() >= 2 && ring.first().unwrap().distance(*ring.last().unwrap()) < 1e-6 {
        ring.pop();
    }
    let area: f64 = (0..ring.len())
        .map(|i| {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        .abs() * 0.5;
    assert_eq!(ring.len(), 12, "concave + union must have 12 corners");
    assert!((area - 20.0).abs() < 1e-4, "expected concave + area 20.0, got {area}");
}

#[test]
fn dup_edge_and_dup_border_extract_exact_brep_edges() {
    let mut s = KernelSessionV2::new("wave4a-edges").unwrap();
    exec_json(&mut s, json!({
        "type": "box", "id": "bx", "placement": Plane::xy(),
        "width": 2.0, "depth": 3.0, "height": 4.0
    }));
    let body = s.entity(&EntityIdV2("bx".into())).unwrap().body().unwrap().clone();
    let first_edge = body.edges[0].id.0.clone();

    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "de",
        "op": { "op": "dup_edge", "targets": [{ "body": "bx", "edge": first_edge }] }
    }));
    assert!(s.entity(&EntityIdV2("de_1".into())).is_some());

    // DupEdge whole-body fallback extracts all 12 box edges
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "deb",
        "op": { "op": "dup_edge", "bodies": ["bx"] }
    }));
    assert!(s.entity(&EntityIdV2("deb_1".into())).is_some());
    assert!(s.entity(&EntityIdV2("deb_12".into())).is_some());

    // Open sheet (extract face) has naked border edges for DupBorder.
    let face_id = body.faces[0].id.0.clone();
    exec_json(&mut s, json!({
        "type": "extract_subobject",
        "output_id": "sheet",
        "world_displacement": [0.0, 0.0, 0.0],
        "source": { "kind": "face", "body": "bx", "face": face_id }
    }));
    exec_json(&mut s, json!({
        "type": "extra_curve_op",
        "output_prefix": "db",
        "op": { "op": "dup_border", "bodies": ["sheet"] }
    }));
    assert!(s.entity(&EntityIdV2("db_1".into())).is_some());
    assert!(s.entity(&EntityIdV2("db_4".into())).is_some());
}

fn seam_op(op: serde_json::Value) -> serde_json::Value {
    json!({ "type": "extra_curve_op", "output_prefix": "seam", "op": op })
}

fn assert_seam_lap(before: &crate::NurbsCurve, after: &crate::NurbsCurve, fraction: f64) {
    assert!(after.closed);
    let (a,b) = before.domain();
    let (c,d) = after.domain();
    for i in 0..=160 {
        let t = i as f64 / 160.;
        let p = before.evaluate(a + (b-a)*(t+fraction).rem_euclid(1.));
        assert!(after.evaluate(c+(d-c)*t).distance(p) < 1e-9, "lap drift at {t}: {after:?}");
    }
}

#[test]
fn wave5_crv_seam_moves_polyline_start_with_native_preview_and_replays_same_id() {
    let mut s = KernelSessionV2::new("seam-polyline").unwrap();
    exec_json(&mut s, json!({"type":"polyline", "id":"loop", "closed":true,
        "points":[{"x":0,"y":0,"z":3},{"x":4,"y":0,"z":4},
                  {"x":4,"y":2,"z":6},{"x":0,"y":2,"z":5}]}));
    let before = curve_of(&s, "loop");
    let wire = seam_op(json!({"op":"crv_seam","source":"loop","fraction":0.125}));
    let expected_revision = s.revision();
    let preview: KernelCommandV2 = serde_json::from_value(json!({"type":"preview","owner":"crv_seam","base_revision":expected_revision,"edit":wire.clone()})).unwrap();
    let super::command::KernelOutputV2::Preview { lease, change } = s.execute(preview).unwrap().output else {
        panic!("expected native seam preview");
    };
    let id = EntityIdV2("loop".into());
    assert_eq!(change.upserted, [id.clone()]);
    assert!(change.removed.is_empty());
    let staged = s.preview_entity(&lease, &id).unwrap().unwrap().clone();
    assert_eq!(s.revision(), expected_revision);
    assert_eq!(curve_of(&s,"loop"), before);
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.entity(&id), Some(&staged));
    let a = curve3d_to_nurbs(&before).unwrap();
    let after = curve_of(&s,"loop");
    let b = curve3d_to_nurbs(&after).unwrap();
    assert_eq!(b.degree,1);
    assert_seam_lap(&a,&b,0.125);
    assert_ne!(before,after);
    assert!(s.entity(&EntityIdV2("seam_1".into())).is_none());
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve_of(&s,"loop"),before);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve_of(&s,"loop"),after);
    let cold = KernelSessionV2::import_checkpoint_json("reopened", &s.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(curve_of(&cold,"loop"),after);
}

#[test]
fn wave5_crv_seam_preserves_an_oblique_analytic_circle_from_a_world_pick() {
    let mut s = KernelSessionV2::new("seam-circle").unwrap();
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let frame = Plane { origin: Vec3::new(3.,4.,5.), x_axis: Vec3::unit_x(), y_axis: Vec3::new(0.,q,q), normal: Vec3::new(0.,-q,q) };
    exec_json(&mut s,json!({"type":"circle","id":"ring","placement":frame,"radius":2.}));
    let point = frame.origin + frame.y_axis*3. + frame.normal*0.125;
    exec_json(&mut s,seam_op(json!({"op":"crv_seam_at_point","source":"ring","point":point})));
    let Curve3D::Circle { frame: moved, radius } = curve_of(&s,"ring") else { panic!("circle must remain analytic") };
    assert_eq!(radius,2.);
    assert_eq!(moved.origin,frame.origin);
    assert!(moved.x_axis.distance(frame.y_axis)<1e-12);
    assert!((moved.normal-frame.normal).length()<1e-12);
}

#[test]
fn wave5_crv_seam_preserves_weighted_periodicity_and_arbitrary_seam_tangent() {
    let points = [
        crate::ControlPoint::new(Vec3::new(1.,0.,0.1),1.0),
        crate::ControlPoint::new(Vec3::new(4.,0.,1.),0.7),
        crate::ControlPoint::new(Vec3::new(5.,2.,4.),1.3),
        crate::ControlPoint::new(Vec3::new(3.,4.,1.),0.9),
        crate::ControlPoint::new(Vec3::new(-1.,2.,-2.),1.8),
    ];
    let original = crate::NurbsCurve::from_weighted_control_points(&points,3,true).unwrap();
    let controls: Vec<_> = original.control_points.iter().map(|c| [c.pos.x,c.pos.y,c.pos.z,c.weight]).collect();
    let mut s = KernelSessionV2::new("seam-periodic").unwrap();
    exec_json(&mut s,json!({"type":"nurbs_curve","id":"periodic","degree":3,"knots":original.knots,"controls":controls,"closed":true}));
    exec_json(&mut s,seam_op(json!({"op":"crv_seam","source":"periodic","fraction":0.37})));
    let changed = curve3d_to_nurbs(&curve_of(&s,"periodic")).unwrap();
    let (a,b) = changed.domain();
    assert!(changed.knots[0] < a && *changed.knots.last().unwrap() > b);
    assert_eq!(changed.control_points.len(), original.control_points.len()+1);
    assert_seam_lap(&original,&changed,0.37);
    let d0 = changed.derivative(a);
    let d1 = changed.derivative(b);
    assert!(d0.distance(d1) < 1e-9);
    let wire = super::tessellate::tessellate_standalone_nurbs(&changed, 0.001).unwrap();
    assert!(wire.len() > 8);
    assert!(wire.first().unwrap().distance(changed.start_point()) < 1e-9);
    assert!(wire.last().unwrap().distance(changed.end_point()) < 1e-9);
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-periodic", &archive).unwrap();
    assert_eq!(curve3d_to_nurbs(&curve_of(&cold, "periodic")).unwrap(), changed);
    exec_json(&mut cold, seam_op(json!({"op":"crv_seam","source":"periodic","fraction":0.28})));
    let moved_again = curve3d_to_nurbs(&curve_of(&cold, "periodic")).unwrap();
    assert_seam_lap(&changed, &moved_again, 0.28);
    assert_eq!(moved_again.control_points.len(), changed.control_points.len() + 1);
}
