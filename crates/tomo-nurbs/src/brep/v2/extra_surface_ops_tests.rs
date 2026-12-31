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

    // Disconnected surfaces are not the faces of their bounding box.
    let before = s.export_checkpoint_json().unwrap();
    let cmd = serde_json::from_value::<KernelCommandV2>(json!({
        "type": "extra_surface_op",
        "output_prefix": "cs",
        "op": { "op": "create_solid", "sources": ["net_1", "cp2_1"] }
    })).unwrap();
    assert!(s.execute(cmd).is_err());
    assert!(s.entity(&EntityIdV2("cs_1".into())).is_none());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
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

#[test]
fn rational_sheet_boundaries_are_exact_iso_masters_not_sampled_refits() {
    use crate::{ControlPoint, NurbsSurface};
    use super::{extra_surface_ops::build_exact_nurbs_sheet_body, BodyId, Curve3D};
    use tomo_geom::Vec3;
    let knots=vec![0.,0.,0.,1.,1.,1.];
    let control_points=(0..3).flat_map(|i|(0..3).map(move |j|ControlPoint{
        pos:Vec3::new(i as f64,j as f64,(i*j) as f64*0.17+i as f64*0.13),
        weight:1.+(i+j) as f64*0.19,
    })).collect();
    let surface=NurbsSurface::new(2,2,knots.clone(),knots.clone(),3,3,control_points).unwrap();
    let body=build_exact_nurbs_sheet_body(BodyId("rational-master".into()),surface.clone(),false).unwrap();
    for (edge,which) in body.edges.iter().zip(0..4){
        let Curve3D::NurbsCurve{curve}=&edge.curve else{panic!("native spline edge")};
        assert_eq!(curve.degree,2);
        assert_eq!(curve.knots,knots);
        for k in 0..=31 {let t=k as f64/31.;let p=match which{0=>surface.evaluate(t,0.),1=>surface.evaluate(1.,t),2=>surface.evaluate(t,1.),_=>surface.evaluate(0.,t)};
            assert!((curve.evaluate(t)-p).length()<1e-12,"boundary {which} at {t}");
        }
    }
    assert_valid_nurbs_sheet(&body);
}

#[test]
fn wave5_heightfield_rebuild_degree_wire_and_atomic_history() {
    let mut s=KernelSessionV2::new("wave5-heightfield").unwrap();
    let plane=json!({"origin":{"x":2.1,"y":-4.3,"z":1.5},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}});
    exec_json(&mut s,json!({"type":"extra_surface_op","output_prefix":"hf","op":{"op":"heightfield","plane":plane,"width":5.,"depth":3.,"u_count":4,"v_count":4,"height":1.2,"heights":[]}}));
    assert_valid_nurbs_sheet(&body_of(&s,"hf_1"));
    exec_json(&mut s,json!({"type":"extra_surface_op","output_prefix":"degree","op":{"op":"change_surface_degree","targets":["hf_1"],"degree_u":4,"degree_v":5}}));
    let elevated=body_of(&s,"hf_1");
    assert_valid_nurbs_sheet(&elevated);
    exec_json(&mut s,json!({"type":"extra_surface_op","output_prefix":"rebuild","op":{"op":"rebuild_surface","targets":["hf_1"],"u_count":5,"v_count":6,"degree_u":3,"degree_v":3}}));
    let rebuilt=body_of(&s,"hf_1");
    assert_valid_nurbs_sheet(&rebuilt);
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&s.export_checkpoint_json().unwrap()).unwrap();
    exec_json(&mut cold,json!({"type":"undo"}));
    assert_eq!(body_of(&cold,"hf_1"),elevated);
    exec_json(&mut cold,json!({"type":"redo"}));
    assert_eq!(body_of(&cold,"hf_1"),rebuilt);
}

#[test]
fn wave5_merge_two_native_sheets_and_cold_undo_restores_both() {
    for split_metadata in [false,true] {
    let mut s=KernelSessionV2::new("wave5-merge").unwrap();
    for (id,x) in [("a",0.),("b",2.)]{
        let points=[(x,0.),(x,2.),(x+2.,0.),(x+2.,2.)].into_iter().map(|(x,y)|json!({"x":x,"y":y,"z":0.})).collect::<Vec<_>>();
        exec_json(&mut s,json!({"type":"extra_surface_op","output_prefix":id,"op":{"op":"srf_pt_grid","u_count":2,"v_count":2,"degree_u":1,"degree_v":1,"points":points}}));
    }
    let a=body_of(&s,"a_1");let b=body_of(&s,"b_1");
    use super::session_document::{DocumentIdV2,DocumentLayerV2,DocumentEditV2,DocumentObjectV2,DocumentGeometryV2,DocumentOwnerV2,DocumentObjectModeV2,DocumentMaterialSourceV2,GroupEditV2,LayerEditV2};
    let uid=|n:u32|DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
    s.execute(KernelCommandV2::DocumentEdit {edit:DocumentEditV2::Initialize(DocumentLayerV2{id:uid(1),name:"Surfaces".into(),parent:None,material:None,color:[0;4],plot_color:[0;4],plot_weight_mm:0.,visible:true,locked:false,expanded:true})}).unwrap();
    if split_metadata {s.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Layer(vec![LayerEditV2::Create{layer:DocumentLayerV2{id:uid(5),name:"Other surfaces".into(),parent:None,material:None,color:[0;4],plot_color:[0;4],plot_weight_mm:0.,visible:true,locked:false,expanded:true}}])}).unwrap();}
    let mut rows=["a_1","b_1"].into_iter().enumerate().map(|(i,n)|DocumentObjectV2{id:uid(i as u32+2),name:n.into(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,layer:uid(if split_metadata&&i==1{5}else{1}),material:None,material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::SessionEntity{id:EntityIdV2(n.into())}}).collect::<Vec<_>>();
    if split_metadata{rows.reverse();}
    s.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Attach(rows)}).unwrap();
    s.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Group(GroupEditV2::Group{id:uid(9),name:"pair".into(),members:if split_metadata{vec![uid(2)]}else{vec![uid(2),uid(3)]}})}).unwrap();
    if split_metadata{s.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Group(GroupEditV2::Group{id:uid(11),name:"other group".into(),members:vec![uid(3)]})}).unwrap();}
    let before=s.document_graph().unwrap().clone();
    exec_json(&mut s,json!({"type":"extra_surface_op","output_prefix":"join","object_ids":[uid(10)],"op":{"op":"merge_srf","a":"a_1","b":"b_1","smooth":false}}));
    let merged=body_of(&s,"join_1");assert_valid_nurbs_sheet(&merged);
    assert!(s.entity(&EntityIdV2("a_1".into())).is_none()&&s.entity(&EntityIdV2("b_1".into())).is_none());
    let graph=s.document_graph().unwrap();assert_eq!(graph.objects.len(),1);assert_eq!(graph.objects[0].layer,uid(1));assert_eq!(graph.groups[0].members,vec![uid(10)]);if split_metadata{assert_eq!(graph.groups[1].members,vec![uid(10)]);}
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&s.export_checkpoint_json().unwrap()).unwrap();
    exec_json(&mut cold,json!({"type":"undo"}));
    assert_eq!(body_of(&cold,"a_1"),a);assert_eq!(body_of(&cold,"b_1"),b);assert_eq!(cold.document_graph(),Some(&before));
    exec_json(&mut cold,json!({"type":"redo"}));
    assert_eq!(body_of(&cold,"join_1"),merged);assert!(cold.entity(&EntityIdV2("a_1".into())).is_none()&&cold.entity(&EntityIdV2("b_1".into())).is_none());
    }
}

#[test]
fn exact_clamped_masters_keep_a_legal_native_f10_u_refinement_valid() {
    use super::{validate::validate, Curve3D, Surface3D};
    let mut session = KernelSessionV2::new("f10-clamped-masters").unwrap();
    let id = "loft";
    let k = 0.36500000000000005;
    let sections = [0., 3.].map(|d| json!({
        "degree": 3, "knots": [0., 0., 0., 0., 1., 1., 1., 1.],
        "controls": [[0., d, 0., 1.], [1., 1.1 + d, 0., 1.],
                     [3., -0.3 + d, 0., 1.], [4., 0.5 + d, 0., 1.]]
    }));
    exec_json(&mut session, json!({"type":"loft_sections","id":id,"sections":sections}));
    let old = body_of(&session, id);
    exec_json(&mut session, json!({
        "type":"control_edit", "edits":[{
            "target":{"entity":id,"face":"patch"},
            "action":{"operation":"insert","direction":"u","parameter":k}
        }]
    }));
    let new = body_of(&session, id);
    assert_eq!(old.shells, new.shells);
    assert_eq!(old.vertices, new.vertices);
    assert_eq!(old.coedges, new.coedges);
    let Surface3D::NurbsSurface { surface: source } = &old.faces[0].surface else { panic!() };
    let Surface3D::NurbsSurface { surface } = &new.faces[0].surface else { panic!() };
    assert_eq!((surface.num_u, surface.num_v), (5, 2));
    assert_eq!(surface.knots_u, [0., 0., 0., 0., k, 1., 1., 1., 1.]);
    assert_eq!(surface.knots_v, source.knots_v);
    for u in [0., 0.27, k, 0.62, 1.] {
        for v in [0., 0.43, 1.] {
            assert!(surface.evaluate(u, v).distance(source.evaluate(u, v)) < 1e-12);
        }
    }
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    for c in &new.coedges {
        let super::PCurve2D::Line { start, end, .. } = c.pcurve else { panic!() };
        let along_u = start[0] != end[0];
        let iso = if along_u {
            assert!(start[1] == v0 || start[1] == v1);
            crate::brep::surface_u_curve(surface, if start[1] == v0 { 0 } else { surface.num_v - 1 })
        } else {
            assert!(start[0] == u0 || start[0] == u1);
            crate::brep::surface_v_curve(surface, if start[0] == u0 { 0 } else { surface.num_u - 1 })
        };
        let e = new.edges.iter().find(|e| e.id == c.edge).unwrap();
        let Curve3D::NurbsCurve { curve } = &e.curve else { panic!() };
        let ascending = if along_u { start[0] < end[0] } else { start[1] < end[1] };
        let expected = if ascending == (c.orientation == super::Orientation::Forward) { iso } else { iso.reverse() };
        assert_eq!(curve, &expected);
    }
    let t = 1e-8;
    validate(&new, t).unwrap();
    let mut wrong_weight = new.clone();
    let Curve3D::NurbsCurve { curve } = &mut wrong_weight.edges[1].curve else { panic!() };
    curve.control_points[0].weight *= 1.0001;
    assert!(validate(&wrong_weight, t).unwrap_err().to_string().contains("weights differ"));
}

#[test]
fn flip_natural_loft_reverses_every_directed_use_without_changing_the_native_master() {
    use super::{extra_surface_ops::build_exact_nurbs_sheet_body, validate::validate, Orientation, PCurve2D, Surface3D};
    use tomo_geom::Vec3;
    let mut session = KernelSessionV2::new("dir-native-loft").unwrap();
    let id = "dir";
    let sections = [0., 3.].map(|d| json!({
        "degree":3, "knots":[0.,0.,0.,0.,1.,1.,1.,1.],
        "controls":[[0.,d,0.,1.],[1.,1.1+d,0.,0.75],[3.,-0.3+d,0.,1.25],[4.,0.5+d,0.,1.]]
    }));
    exec_json(&mut session,json!({"type":"loft_sections","id":id,"sections":sections}));
    let old = body_of(&session,id);
    let flip = json!({"type":"extra_surface_op","output_prefix":"flip","op":{"op":"flip_surface","targets":[id]}});
    exec_json(&mut session,flip.clone());
    let flipped = body_of(&session,id);
    validate(&flipped,1e-9).unwrap();
    assert_eq!(old.id,flipped.id);
    assert_eq!(old.edges,flipped.edges);
    assert_eq!(old.vertices,flipped.vertices);
    assert_eq!(old.shells,flipped.shells);
    assert_eq!(old.placement,flipped.placement);
    assert_eq!(old.faces[0].id,flipped.faces[0].id);
    assert_eq!(old.faces[0].surface,flipped.faces[0].surface);
    assert_eq!(old.faces[0].domain,flipped.faces[0].domain);
    assert_eq!(flipped.faces[0].orientation,Orientation::Reversed);
    assert_eq!(old.loops[0].id,flipped.loops[0].id);
    assert_eq!(flipped.loops[0].coedges,old.loops[0].coedges.iter().rev().cloned().collect::<Vec<_>>());
    for (prior,next) in old.coedges.iter().zip(&flipped.coedges) {
        assert_eq!(prior.id,next.id);
        assert_eq!(prior.edge,next.edge);
        assert_ne!(prior.orientation,next.orientation);
        let PCurve2D::Line { start, end, domain } = prior.pcurve else { panic!() };
        assert_eq!(next.pcurve,PCurve2D::Line { start:end, end:start, domain });
    }
    let winding = |body: &BrepBodyV2| {
        let out = tessellate(body,0.001).unwrap();
        assert_eq!(out.edge_segment_ids.iter().collect::<std::collections::BTreeSet<_>>().len(),4);
        let mesh=out.mesh;
        mesh.indices.chunks_exact(3).map(|tri| {
            let [a,b,c] = [tri[0],tri[1],tri[2]].map(|i| Vec3::from_f32(mesh.positions[i as usize]));
            (b-a).cross(c-a).z
        }).sum::<f64>()
    };
    let a=winding(&old);let b=winding(&flipped);
    assert!(a>0. && b<0. && (a+b).abs()<1e-8);
    let Surface3D::NurbsSurface{surface}=&old.faces[0].surface else { panic!() };
    let mut rebuilt=build_exact_nurbs_sheet_body(old.id.clone(),surface.clone(),true).unwrap();
    rebuilt.shells[0].id=old.shells[0].id.clone();
    // A rebuilt reversed native natural sheet must pass the strict certificate,
    // not just the ordinary special constructor marker's display branch.
    validate(&rebuilt,1e-9).unwrap();
    assert!(winding(&rebuilt)<0.);
    let mut broken=flipped.clone();
    let PCurve2D::Line{end,..}=&mut broken.coedges[0].pcurve else { panic!() };
    end[0]=0.03;
    assert!(validate(&broken,1e-9).is_err());

    let mut cold=KernelSessionV2::import_checkpoint_json("dir-cold",&session.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(body_of(&cold,id),flipped);
    exec_json(&mut cold,json!({"type":"undo"}));assert_eq!(body_of(&cold,id),old);
    exec_json(&mut cold,json!({"type":"redo"}));assert_eq!(body_of(&cold,id),flipped);
    exec_json(&mut cold,json!({"type":"control_edit","edits":[{"target":{"entity":id,"face":"patch"},
        "action":{"operation":"insert","direction":"u","parameter":0.5}}]}));
    let refined=body_of(&cold,id);
    validate(&refined,1e-9).unwrap();
    assert_eq!(refined.faces[0].orientation,Orientation::Reversed);
    assert_eq!(refined.loops,flipped.loops);
    assert!(winding(&refined)<0.);
    let Surface3D::NurbsSurface { surface }=&refined.faces[0].surface else { panic!() };
    assert_eq!((surface.num_u,surface.num_v),(5,2));
    exec_json(&mut cold,json!({"type":"undo"}));assert_eq!(body_of(&cold,id),flipped);
    exec_json(&mut cold,flip);assert_eq!(body_of(&cold,id),old);
}

#[test]
fn extra_sheet_rejects_inconsistent_index_layout_before_import_or_display() {
    use super::{extra_surface_ops::{build_exact_nurbs_sheet_body, display}, validate::validate, BrepV2Error, Surface3D};

    let mut session = KernelSessionV2::new("extra-sheet-layout").unwrap();
    let before = session.export_checkpoint_json().unwrap();
    let mut authoring = KernelSessionV2::new("extra-sheet-control").unwrap();
    exec_json(&mut authoring, json!({
        "type": "extra_surface_op", "output_prefix": "layout",
        "op": {"op":"cut_plane", "origin":{"x":0,"y":0,"z":0},
               "normal":{"x":0,"y":0,"z":1}, "size":2}
    }));
    let sheet = body_of(&authoring, "layout_1");
    for failure in 0..4 {
        let mut body = sheet.clone();
        let Surface3D::NurbsSurface { surface } = &mut body.faces[0].surface else { unreachable!() };
        match failure {
            0 => { surface.control_points.pop(); }
            1 => { surface.knots_u.truncate(2); }
            2 => { surface.knots_v.truncate(2); }
            _ => { surface.degree_u = surface.num_u; }
        }
        let rejected = |error| matches!(error, BrepV2Error::InvalidParameter { field: "surface", .. });
        let malformed_surface = surface.clone();
        let body: BrepBodyV2 = serde_json::from_str(&serde_json::to_string(&body).unwrap()).unwrap();
        assert!(rejected(validate(&body, 1e-9).unwrap_err()));
        assert!(rejected(build_exact_nurbs_sheet_body(body.id.clone(), malformed_surface, false).unwrap_err()));
        assert!(rejected(display(&body, 0.01).unwrap_err()));
        assert!(rejected(tessellate(&body, 0.01).unwrap_err()));
        assert!(session.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }]).is_err());
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
    }
    assert_valid_nurbs_sheet(&sheet);
    let id = EntityIdV2(sheet.id.0.clone());
    session.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: sheet.clone() }]).unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("extra-sheet-cold", &session.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &sheet);
}

#[test]
fn extra_sheet_layout_preserves_unclamped_rational_periodicity() {
    use super::{extra_surface_ops::build_exact_nurbs_sheet_body, validate::validate, BodyId};
    use crate::{ControlPoint, NurbsSurface};
    use tomo_geom::Vec3;

    let ring = [(1., 0.), (0., 1.), (-1., 0.), (0., -1.), (1., 0.), (0., 1.)];
    let poles = ring.into_iter().enumerate().flat_map(|(i, (x, y))| {
        [0., 1.].map(|z| ControlPoint {
            pos: Vec3::new(x, y, z),
            weight: if i % 2 == 0 { 1. } else { 0.875 },
        })
    }).collect();
    let surface = NurbsSurface::new(2, 1, (0..9).map(f64::from).collect(),
        vec![0., 0., 1., 1.], 6, 2, poles).unwrap();
    assert_eq!(surface.evaluate(2., 0.5), surface.evaluate(6., 0.5));
    let id = BodyId("unclamped-rational-layout".into());
    let body = build_exact_nurbs_sheet_body(id.clone(), surface, false).unwrap();
    validate(&body, 1e-9).unwrap();
    let view = tessellate(&body, 0.01).unwrap();
    assert!(!view.mesh.indices.is_empty());
    assert_eq!(view.edge_segment_ids.len(), 64);
    let mut s = KernelSessionV2::new("periodic-layout").unwrap();
    s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body: body.clone() }]).unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("periodic-layout-cold", &s.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(cold.body(&EntityIdV2(id.0)).unwrap(), &body);
}
