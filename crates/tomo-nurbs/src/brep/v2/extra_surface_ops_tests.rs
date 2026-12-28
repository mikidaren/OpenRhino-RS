//! Wire-level & topology/tessellation tests for all 13 Wave 4B exact surface ops.
use super::command::{EntityIdV2, KernelCommandV2, KernelEntityV2};
use super::measure::measure_with_tolerance;
use super::session::KernelSessionV2;
use super::tessellate::tessellate;
use super::BrepBodyV2;
use serde_json::json;

fn exec_json(session: &mut KernelSessionV2, wire: serde_json::Value) {
    let cmd: KernelCommandV2 = serde_json::from_value(wire).expect("valid wire command");
    assert!(cmd.is_mutating(), "extra_surface_op must be mutating");
    session.execute(cmd).expect("session execute succeeded");
}

fn body_of(session: &KernelSessionV2, id: &str) -> BrepBodyV2 {
    match session.entity(&EntityIdV2(id.into())).expect("entity exists") {
        KernelEntityV2::Body { body } => body.clone(),
        other => panic!("expected body for {id}, got {other:?}"),
    }
}

fn line_cmd(id: &str, a: [f64; 3], b: [f64; 3]) -> serde_json::Value {
    json!({
        "type": "line", "id": id,
        "start": {"x": a[0], "y": a[1], "z": a[2]},
        "end": {"x": b[0], "y": b[1], "z": b[2]}
    })
}

fn assert_valid_nurbs_sheet(body: &BrepBodyV2) {
    assert_eq!(body.faces.len(), 1);
    assert_eq!(body.edges.len(), 4);
    let disp = tessellate(body, 0.01).expect("tessellate succeeds");
    assert!(!disp.mesh.indices.is_empty(), "mesh triangles must be non-empty");
    assert!(!disp.mesh.edges.is_empty(), "wireframe edges must be non-empty");
    assert!(!disp.edge_segment_ids.is_empty(), "edge_segment_ids must be non-empty");
    let mp = measure_with_tolerance(body, 0.01).expect("measure succeeds");
    assert!(mp.area > 0.0, "sheet area must be positive");
}

#[test]
fn cut_plane_plane_through_pt_srf_pt_grid_and_flip_surface() {
    let mut s = KernelSessionV2::new("wave4b-planes").unwrap();

    // CutPlane
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "cp",
        "op": {
            "op": "cut_plane",
            "origin": {"x": 0.0, "y": 0.0, "z": 2.0},
            "normal": {"x": 0.0, "y": 0.0, "z": 1.0},
            "size": 4.0
        }
    }));
    let cp = body_of(&s, "cp_1");
    assert_valid_nurbs_sheet(&cp);
    let disp_before = tessellate(&cp, 0.01).unwrap();
    let nz_before = disp_before.mesh.normals[0][2];

    // Undo / Redo
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&EntityIdV2("cp_1".into())).is_none());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(s.entity(&EntityIdV2("cp_1".into())).is_some());

    // FlipSurface negates triangle normals in place
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "fl",
        "op": { "op": "flip_surface", "targets": ["cp_1"] }
    }));
    let cp_flipped = body_of(&s, "cp_1");
    let disp_after = tessellate(&cp_flipped, 0.01).unwrap();
    let nz_after = disp_after.mesh.normals[0][2];
    assert!((nz_before + nz_after).abs() < 1e-4, "flip must negate normal: {nz_before} vs {nz_after}");

    // PlaneThroughPt
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "ptp",
        "op": {
            "op": "plane_through_pt",
            "points": [
                {"x": 0.0, "y": 0.0, "z": 0.0},
                {"x": 4.0, "y": 0.0, "z": 0.0},
                {"x": 2.0, "y": 3.0, "z": 1.0}
            ]
        }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "ptp_1"));

    // SrfPtGrid (2x2 row-major)
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "grid",
        "op": {
            "op": "srf_pt_grid",
            "u_count": 2,
            "v_count": 2,
            "degree_u": 1,
            "degree_v": 1,
            "points": [
                {"x": 0.0, "y": 0.0, "z": 0.0},
                {"x": 0.0, "y": 2.0, "z": 0.5},
                {"x": 3.0, "y": 0.0, "z": 0.2},
                {"x": 3.0, "y": 2.0, "z": 1.0}
            ]
        }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "grid_1"));
}

#[test]
fn network_patch_blend_fillet_unroll_and_create_solid() {
    let mut s = KernelSessionV2::new("wave4b-srf").unwrap();
    exec_json(&mut s, line_cmd("u0", [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]));
    exec_json(&mut s, line_cmd("u1", [0.0, 4.0, 0.0], [4.0, 4.0, 0.0]));
    exec_json(&mut s, line_cmd("v0", [0.0, 0.0, 0.0], [0.0, 4.0, 0.0]));
    exec_json(&mut s, line_cmd("v1", [4.0, 0.0, 0.0], [4.0, 4.0, 0.0]));

    // NetworkSrf
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "net",
        "op": { "op": "network_srf", "u_curves": ["u0", "u1"], "v_curves": ["v0", "v1"] }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "net_1"));

    // Patch
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "pat",
        "op": { "op": "patch", "boundaries": ["u0", "u1"] }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "pat_1"));

    // CutPlane #2 shifted in Z for BlendSrf / FilletSrf / CreateSolid
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "cp2",
        "op": {
            "op": "cut_plane",
            "origin": {"x": 0.0, "y": 0.0, "z": 3.0},
            "normal": {"x": 0.0, "y": 0.0, "z": 1.0},
            "size": 4.0
        }
    }));

    // BlendSrf
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "bs",
        "op": { "op": "blend_srf", "a": "net_1", "b": "cp2_1", "g2": false, "bulge": 1.0 }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "bs_1"));

    // FilletSrf
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "fs",
        "op": { "op": "fillet_srf", "a": "net_1", "b": "cp2_1", "radius": 0.5 }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "fs_1"));

    // UnrollSrf
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "unr",
        "op": { "op": "unroll_srf", "targets": ["net_1"], "explode": true }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "unr_1"));

    // CreateSolid (closed watertight shell with positive volume)
    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "cs",
        "op": { "op": "create_solid", "sources": ["net_1", "cp2_1"] }
    }));
    let solid = body_of(&s, "cs_1");
    let mp = measure_with_tolerance(&solid, 0.01).expect("solid measure succeeds");
    assert!(mp.volume > 0.0, "created solid must have positive volume");
}

#[test]
fn extrude_tapered_to_point_and_along_crv() {
    let mut s = KernelSessionV2::new("wave4b-extrude").unwrap();
    exec_json(&mut s, line_cmd("prof", [0.0, 0.0, 0.0], [3.0, 0.0, 0.0]));
    exec_json(&mut s, line_cmd("rail", [0.0, 0.0, 0.0], [0.0, 2.0, 4.0]));

    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "et",
        "op": {
            "op": "extrude_crv_tapered",
            "profile": "prof",
            "direction": {"x": 0.0, "y": 0.0, "z": 1.0},
            "distance": 3.0,
            "draft_angle_deg": 10.0
        }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "et_1"));

    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "ep",
        "op": {
            "op": "extrude_crv_to_point",
            "profile": "prof",
            "apex": {"x": 1.5, "y": 0.0, "z": 4.0}
        }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "ep_1"));

    exec_json(&mut s, json!({
        "type": "extra_surface_op",
        "output_prefix": "ea",
        "op": { "op": "extrude_crv_along_crv", "profile": "prof", "path": "rail" }
    }));
    assert_valid_nurbs_sheet(&body_of(&s, "ea_1"));
}
