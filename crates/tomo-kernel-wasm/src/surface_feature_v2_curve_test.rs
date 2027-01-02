use super::*;
use serde_json::json;

fn line_session() -> KernelSessionV2 {
    let mut session = KernelSessionV2::new("u2-source").unwrap();
    session.execute(KernelCommandV2::Line {
        id: EntityIdV2("source".into()),
        start: Vec3::new(3., 5., 0.),
        end: Vec3::new(7., 5., 0.),
    }).unwrap();
    session
}

fn raw(kind: &str, output: &str, distance: f64) -> String {
    let mut request=json!({"type":kind,"bodyId":output,"profile":"source","frame":Plane::xy(),"distance":distance});
    if kind=="offset_curve"{
        request["distance"]=json!(distance.abs());
        request["sidePoint"]=json!(Vec3::new(4.,5.+distance.signum(),0.));
    }
    request.to_string()
}

#[test]
fn offset_is_read_only_until_execute_preserves_source_and_undoes_atomically() {
    let mut session = line_session();
    let source = EntityIdV2("source".into());
    let output = EntityIdV2("offset".into());
    let command = prepare_surface_feature(&session,&raw("offset_curve","offset",-2.)).unwrap();
    assert_eq!(session.revision(), 1);
    assert!(session.entity(&output).is_none());
    session.execute(command).unwrap();
    assert_eq!(session.revision(),2);
    assert_eq!(curve(&session,&source).unwrap(), &Curve3D::Line{
        start:Vec3::new(3.,5.,0.),end:Vec3::new(7.,5.,0.),
    });
    assert_eq!(curve(&session,&output).unwrap(), &Curve3D::Line{
        start:Vec3::new(3.,3.,0.),end:Vec3::new(7.,3.,0.),
    });
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session.entity(&output).is_none());
    assert!(curve(&session,&source).is_ok());
}

#[test]
fn open_extrusion_preserves_real_profile_and_draws_to_signed_height() {
    let mut session = line_session();
    let command = prepare_surface_feature(&session,&raw("extrude_curve","solid",-3.)).unwrap();
    assert_eq!(session.revision(), 1);
    session.execute(command).unwrap();
    let Some(KernelEntityV2::Body { body }) = session.entity(&EntityIdV2("solid".into())) else {panic!("expected a real B-rep body")};
    let got=body.vertices.iter().map(|v| v.position).collect::<Vec<_>>();
    for p in [Vec3::new(3.,5.,0.),Vec3::new(7.,5.,0.),Vec3::new(3.,5.,-3.),Vec3::new(7.,5.,-3.)]{
        assert!(got.iter().any(|v|v.distance(p)<1e-9),"{p:?} not in {got:?}");
    }
    assert_eq!(session.revision(), 2);
    assert!(curve(&session,&EntityIdV2("source".into())).is_ok());
}

#[test]
fn stale_or_degenerate_preparation_does_not_touch_the_document() {
    let session = line_session();
    assert!(prepare_surface_feature(&session,&raw("extrude_curve","new",0.)).is_err());
    assert!(prepare_surface_feature(&session,&raw("offset_curve","source",2.)).is_err());
    assert!(prepare_surface_feature(&session,&raw("offset_curve","new",2.).replace("\"source\"","\"absent\"")).is_err());
    assert_eq!(session.revision(),1);
}

fn surface_session(name: &str, commands: Vec<KernelCommandV2>) -> KernelSessionV2 {
    let mut session = KernelSessionV2::new(name).unwrap();
    for command in commands {
        session.execute(command).unwrap();
    }
    session
}
fn circle(id: &str, frame: Plane, radius: f64) -> KernelCommandV2 {
    KernelCommandV2::Circle {
        id: EntityIdV2(id.into()),
        placement: RigidPlacement::try_from(frame).unwrap(),
        radius,
    }
}
fn closed_polyline(id: &str, points: Vec<Vec3>) -> KernelCommandV2 {
    KernelCommandV2::Polyline { id: EntityIdV2(id.into()), points, closed: true }
}
fn open_line(id: &str, start: Vec3, end: Vec3) -> KernelCommandV2 {
    KernelCommandV2::Line { id: EntityIdV2(id.into()), start, end }
}
fn open_nurbs(id: &str, degree: usize, knots: Vec<f64>, controls: Vec<[f64; 4]>) -> KernelCommandV2 {
    KernelCommandV2::NurbsCurve {
        id: EntityIdV2(id.into()), degree, knots, controls, closed: false,
    }
}
fn planar_request(body: &str, curves: &[&str], frame: Plane) -> String {
    json!({"type":"planar_srf_curves","bodyId":body,"curves":curves,"frame":frame}).to_string()
}
fn loft_request(body: &str, sections: &[&str]) -> String {
    json!({"type":"loft_curves","bodyId":body,"sections":sections}).to_string()
}
fn imported_body(session: &KernelSessionV2, id: &str) -> tomo_nurbs::brep::v2::BrepBodyV2 {
    match session.entity(&EntityIdV2(id.into())) {
        Some(KernelEntityV2::Body { body }) => body.clone(),
        _ => panic!("expected a real B-rep body {id}"),
    }
}
fn assert_open_sheet(session: &KernelSessionV2, id: &str, face_count: Option<usize>) {
    let body = imported_body(session, id);
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    if let Some(count) = face_count {
        assert_eq!(body.faces.len(), count);
    }
}

#[test]
fn planar_srf_from_one_closed_circle_is_one_open_sheet_and_undoes_atomically() {
    let mut session = surface_session("u2-planar-circle", vec![circle("ring", Plane::xy(), 2.)]);
    let command =
        prepare_surface_feature(&session, &planar_request("sheet", &["ring"], Plane::xy())).unwrap();
    assert_eq!(session.revision(), 1);
    assert!(session.entity(&EntityIdV2("sheet".into())).is_none());
    session.execute(command).unwrap();
    assert_open_sheet(&session, "sheet", Some(1));
    assert!(session.entity(&EntityIdV2("ring".into())).is_some());
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session.entity(&EntityIdV2("sheet".into())).is_none());
    assert!(session.entity(&EntityIdV2("ring".into())).is_some());
}

#[test]
fn planar_srf_from_a_closed_polyline_is_one_open_sheet() {
    let points = vec![
        Vec3::new(0., 0., 0.), Vec3::new(4., 0., 0.), Vec3::new(4., 3., 0.), Vec3::new(0., 3., 0.),
    ];
    let mut session = surface_session("u2-planar-polyline", vec![closed_polyline("loop", points)]);
    let command =
        prepare_surface_feature(&session, &planar_request("sheet", &["loop"], Plane::xy())).unwrap();
    session.execute(command).unwrap();
    assert_open_sheet(&session, "sheet", Some(1));
}

#[test]
fn planar_srf_uses_the_largest_ring_as_outer_and_the_rest_as_holes() {
    let rectangle = vec![
        Vec3::new(0., 0., 0.), Vec3::new(6., 0., 0.), Vec3::new(6., 5., 0.), Vec3::new(0., 5., 0.),
    ];
    let mut session = surface_session(
        "u2-planar-hole",
        vec![
            closed_polyline("outer", rectangle),
            circle("inner", Plane { origin: Vec3::new(3., 2.5, 0.), ..Plane::xy() }, 1.),
        ],
    );
    let command = prepare_surface_feature(
        &session, &planar_request("sheet", &["outer", "inner"], Plane::xy()),
    ).unwrap();
    session.execute(command).unwrap();
    let body = imported_body(&session, "sheet");
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    assert_eq!(body.faces.len(), 1);
    assert_eq!(body.faces[0].inner_loops.len(), 1);
    assert!(session.entity(&EntityIdV2("outer".into())).is_some());
    assert!(session.entity(&EntityIdV2("inner".into())).is_some());
}

#[test]
fn planar_srf_rejects_open_non_coplanar_duplicate_and_missing_curves() {
    let tilted = Plane {
        origin: Vec3::new(0., 0., 0.),
        x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0., 1.),
        normal: Vec3::new(0., -1., 0.),
    };
    let session = surface_session(
        "u2-planar-reject",
        vec![
            open_line("line", Vec3::new(0., 0., 0.), Vec3::new(1., 0., 0.)),
            circle("flat", Plane::xy(), 1.),
            circle("tilted", tilted, 1.),
        ],
    );
    assert!(prepare_surface_feature(&session, &planar_request("sheet", &["line"], Plane::xy())).is_err());
    assert!(prepare_surface_feature(&session, &planar_request("sheet", &["flat", "tilted"], Plane::xy())).is_err());
    assert!(prepare_surface_feature(&session, &planar_request("sheet", &["flat", "flat"], Plane::xy())).is_err());
    assert!(prepare_surface_feature(&session, &planar_request("sheet", &["absent"], Plane::xy())).is_err());
    assert_eq!(session.revision(), 3);
}

#[test]
fn loft_of_two_parallel_lines_is_a_ruled_open_sheet_and_undoes_atomically() {
    let mut session = surface_session(
        "u2-loft-ruled",
        vec![
            open_line("a", Vec3::new(0., 0., 0.), Vec3::new(0., 4., 0.)),
            open_line("b", Vec3::new(2., 0., 0.), Vec3::new(2., 4., 0.)),
        ],
    );
    let command = prepare_surface_feature(&session, &loft_request("sheet", &["a", "b"])).unwrap();
    assert_eq!(session.revision(), 2);
    session.execute(command).unwrap();
    assert_open_sheet(&session, "sheet", None);
    assert!(session.entity(&EntityIdV2("a".into())).is_some());
    assert!(session.entity(&EntityIdV2("b".into())).is_some());
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session.entity(&EntityIdV2("sheet".into())).is_none());
    assert!(session.entity(&EntityIdV2("a".into())).is_some());
}

#[test]
fn loft_of_three_open_nurbs_sections_is_an_interpolating_open_sheet() {
    let section = |id: &str, z: f64| {
        open_nurbs(
            id,
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![[0., 0., z, 1.], [1., 1., z, 1.], [2., 0., z, 1.]],
        )
    };
    let mut session = surface_session(
        "u2-loft-nurbs",
        vec![section("a", 0.), section("b", 1.), section("c", 2.)],
    );
    let command =
        prepare_surface_feature(&session, &loft_request("sheet", &["a", "b", "c"])).unwrap();
    session.execute(command).unwrap();
    assert_open_sheet(&session, "sheet", None);
}

#[test]
fn loft_rejects_single_closed_duplicate_and_missing_sections() {
    let session = surface_session(
        "u2-loft-reject",
        vec![
            open_line("a", Vec3::new(0., 0., 0.), Vec3::new(0., 4., 0.)),
            open_line("b", Vec3::new(2., 0., 0.), Vec3::new(2., 4., 0.)),
            circle("ring", Plane::xy(), 1.),
        ],
    );
    assert!(prepare_surface_feature(&session, &loft_request("sheet", &["a"])).is_err());
    assert!(prepare_surface_feature(&session, &loft_request("sheet", &["ring", "a"])).is_err());
    assert!(prepare_surface_feature(&session, &loft_request("sheet", &["a", "a"])).is_err());
    assert!(prepare_surface_feature(&session, &loft_request("sheet", &["a", "absent"])).is_err());
}

#[test]
fn offset_through_point_and_capped_circle_use_canonical_analytic_geometry() {
    use tomo_nurbs::brep::v2::{ShellKind,Surface3D};
    let mut s = KernelSessionV2::new("u2-conic").unwrap();
    s.execute(KernelCommandV2::Circle{
        id:EntityIdV2("source".into()),
        placement:RigidPlacement::try_from(Plane::xy()).unwrap(),
        radius:2.,
    }).unwrap();
    let offset=json!({"type":"offset_curve","bodyId":"outer","profile":"source","frame":Plane::xy(),
        "sidePoint":Vec3::new(0.,4.,0.)});
    let command=prepare_surface_feature(&s,&offset.to_string()).unwrap();
    s.execute(command).unwrap();
    assert!(matches!(curve(&s,&EntityIdV2("outer".into())).unwrap(), Curve3D::Circle{radius,..} if *radius==4.));
    assert!(matches!(curve(&s,&EntityIdV2("source".into())).unwrap(), Curve3D::Circle{radius,..} if *radius==2.));
    let command=prepare_surface_feature(&s,&raw("extrude_curve","cylinder",3.)).unwrap();
    s.execute(command).unwrap();
    let Some(KernelEntityV2::Body{body})=s.entity(&EntityIdV2("cylinder".into())) else{panic!("expected a native cylinder")};
    assert_eq!(body.shells.len(),1);
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    assert!(body.faces.iter().any(|f|matches!(f.surface,Surface3D::ExtrudedSurface{profile:Curve3D::Arc{radius,..},..} if radius==2.)));
    assert_eq!(s.revision(),3);
}

#[test]
fn extrude_open_smooth_interpolated_s_curve_publishes_and_tessellates() {
    let mut s = KernelSessionV2::new("u2-s-curve-extrude").unwrap();
    let create = json!({
        "type": "curve_points",
        "bodyId": "source",
        "mode": "interpolate",
        "closed": false,
        "points": [
            {"x": 0.0, "y": 0.0, "z": 0.0},
            {"x": 3.0, "y": 4.0, "z": 0.0},
            {"x": -1.0, "y": 6.0, "z": 0.0},
            {"x": 2.0, "y": 9.0, "z": 0.0}
        ]
    });
    let cmd = prepare_surface_feature(&s, &create.to_string()).unwrap();
    s.execute(cmd).unwrap();
    let ext = prepare_surface_feature(&s, &raw("extrude_curve", "wall", 4.0)).unwrap();
    s.execute(ext).unwrap();
    let Some(KernelEntityV2::Body { body }) = s.entity(&EntityIdV2("wall".into())) else {
        panic!("expected extruded surface body");
    };
    let disp = tomo_nurbs::brep::v2::tessellate::tessellate(body, 1e-3).unwrap();
    assert!(!disp.mesh.indices.is_empty());
}

fn both_sides_rect(z:f64) -> KernelSessionV2 {
    surface_session("both-sides",vec![closed_polyline("source",vec![
        Vec3::new(1.,2.,z), Vec3::new(5.,2.,z), Vec3::new(5.,5.,z), Vec3::new(1.,5.,z),
    ])])
}

#[test]
fn extrude_both_sides_prepares_closed_centered_solid_keeps_source_and_cold_undo() {
    for (d,explicit_solid) in [(2.,false),(-2.,true)] {
        let z=1.;
        let mut s=both_sides_rect(z);
        let p=Plane {origin:Vec3::new(0.,0.,z),..Plane::xy()};
        let mut f=json!({"type":"extrude_curve","bodyId":"result","profile":"source",
                         "frame":p,"distance":d,"bothSides":true});
        if explicit_solid { f["solid"]=json!(true); }
        let original=s.export_checkpoint_json().unwrap();
        let source=curve(&s,&EntityIdV2("source".into())).unwrap().clone();
        let prepared=prepare_surface_feature(&s,&f.to_string()).unwrap();
        assert!(matches!(&prepared,KernelCommandV2::ImportBrep{..}));
        assert_eq!(s.export_checkpoint_json().unwrap(),original);
        s.execute_at(1,prepared).unwrap();
        assert_eq!(s.revision(),2);
        let body=imported_body(&s,"result").clone();
        assert_eq!(body.shells.len(),1);
        assert_eq!(body.shells[0].kind,ShellKind::Outer);
        assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(8,12,6));
        assert!(body.coedges.iter().all(|c|c.twin.is_some()));
        let m=tomo_nurbs::brep::v2::measure::volume_centroid(&body,1e-9).unwrap();
        assert!((m.volume-48.).abs()<1e-9);
        assert!(m.centroid.distance(Vec3::new(3.,3.5,z))<1e-9);
        for h in [-1.,3.] { assert_eq!(body.vertices.iter().filter(|v|v.position.z==h).count(),4); }
        let mut cold=KernelSessionV2::import_checkpoint_json("reopen",&s.export_checkpoint_json().unwrap()).unwrap();
        cold.execute_at(2,KernelCommandV2::Undo{}).unwrap();
        assert!(cold.entity(&EntityIdV2("result".into())).is_none());
        assert_eq!(curve(&cold,&EntityIdV2("source".into())).unwrap(),&source);
        cold.execute_at(3,KernelCommandV2::Redo{}).unwrap();
        assert_eq!(imported_body(&cold,"result"),body);
    }
}
#[test]
fn extrude_both_sides_uncapped_keeps_the_original_world_section_and_shared_rims() {
    let frame = Plane { origin: Vec3::new(2., 3., 5.), ..Plane::xy() };
    let ellipse = tomo_nurbs::nurbs_ellipse(frame, 2., 1.).unwrap();
    let ellipse_command = KernelCommandV2::NurbsCurve {
        id: EntityIdV2("source".into()),
        degree: ellipse.degree,
        knots: ellipse.knots.clone(),
        controls: ellipse.control_points.iter().map(|c| [c.pos.x, c.pos.y, c.pos.z, c.weight]).collect(),
        closed: true,
    };
    for mut session in [
        both_sides_rect(5.),
        surface_session("open-circle", vec![circle("source", frame, 1.)]),
        surface_session("open-ellipse", vec![ellipse_command]),
    ] {
        let source_id = EntityIdV2("source".into());
        let source = curve(&session, &source_id).unwrap().clone();
        let mut feature = json!({"type":"extrude_curve","bodyId":"result","profile":"source",
            "frame":Plane::xy(),"distance":0.45,"bothSides":true,"sourcePlane":true,"solid":false,"authored":true});
        let before = session.export_checkpoint_json().unwrap();
        let positive = prepare_surface_feature(&session, &feature.to_string()).unwrap();
        feature["distance"] = json!(-0.45);
        let negative = prepare_surface_feature(&session, &feature.to_string()).unwrap();
        assert_eq!(positive, negative);
        let KernelCommandV2::Sweep1 { profile: Curve3D::NurbsCurve { curve: profile }, .. } = &negative else {
            panic!("expected a single typed straight sweep");
        };
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        session.execute_at(1, negative.clone()).unwrap();
        let body = imported_body(&session, "result");
        assert_eq!(body.shells.len(), 1);
        assert_eq!(body.shells[0].kind, ShellKind::Open);
        assert_eq!((body.faces.len(), body.edges.len()), (4, 12));
        assert_eq!(body.coedges.iter().filter(|c| c.twin.is_none()).count(), 8);
        assert_eq!(body.coedges.iter().filter(|c| c.twin.is_some()).count(), 8);
        for face in &body.faces {
            let Surface3D::NurbsSurface { surface } = &face.surface else { panic!("side must remain NURBS"); };
            let u = (face.domain.u.min + face.domain.u.max) * 0.5;
            for (v, offset) in [(0., -0.45), (0.5, 0.), (1., 0.45)] {
                let actual = body.placement.world_point(surface.evaluate(u, v)).unwrap();
                assert!(actual.distance(profile.evaluate(u) + Vec3::new(0., 0., offset)) < 1e-10);
            }
        }
        assert_eq!(curve(&session, &source_id).unwrap(), &source);
        session.execute_at(2, KernelCommandV2::Undo {}).unwrap();
        assert!(session.entity(&EntityIdV2("result".into())).is_none());
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-open-sweep", &session.export_checkpoint_json().unwrap()).unwrap();
        cold.execute_at(3, KernelCommandV2::Redo {}).unwrap();
        assert_eq!(imported_body(&cold, "result"), body);
    }
}

#[test]
fn extrude_both_sides_refuses_unsupported_inputs_without_preparing_single_sided_fallback() {
    let f=json!({"type":"extrude_curve","bodyId":"result","profile":"source",
                 "frame":Plane::xy(),"distance":2.,"bothSides":true});
    for (s,extra) in [
        (line_session(),json!({})),(line_session(),json!({"solid":false})),
        (both_sides_rect(0.),json!({"direction":Vec3::unit_x()})),
        (both_sides_rect(0.),json!({"bothSides":"Yes"})),
        (both_sides_rect(0.),json!({"distance":0.})),
        (both_sides_rect(1e-12),json!({})),
        (surface_session("circle",vec![circle("source",Plane::xy(),1.)]),json!({"frame":Plane::yz()})),
    ] {
        let mut q=f.clone(); q.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let before=s.export_checkpoint_json().unwrap();
        assert!(prepare_surface_feature(&s,&q.to_string()).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
    }
}
#[test]
fn extrude_both_sides_false_matches_legacy_omitted_option_byte_for_byte() {
    let s=both_sides_rect(0.);
    let mut f=json!({"type":"extrude_curve","bodyId":"result","profile":"source",
                     "frame":Plane::xy(),"distance":2.});
    let old=prepare_surface_feature(&s,&f.to_string()).unwrap();
    f["bothSides"]=json!(false);
    let explicit=prepare_surface_feature(&s,&f.to_string()).unwrap();
    assert_eq!(serde_json::to_string(&old).unwrap(),serde_json::to_string(&explicit).unwrap());
}

#[test]
fn extrude_both_sides_distinguishes_nonuniform_continuous_from_broken_degree_one() {
    let controls=vec![
        Vec3::new(0.,0.,0.),Vec3::new(4.,0.,0.),Vec3::new(4.,3.,0.),
        Vec3::new(0.,3.,0.),Vec3::new(0.,0.,0.),
    ];
    let weighted=|| controls.iter().map(|p|ControlPoint::new(*p,1.)).collect::<Vec<_>>();
    let frame=Plane::xy();
    let nonuniform=NurbsCurve::new(1,vec![0.,0.,0.25,3.,7.,8.,8.],weighted(),true).unwrap();
    let prepared=extrude(BodyId("good".into()),&Curve3D::NurbsCurve{curve:nonuniform},
        frame,2.,Some(true),true,false).unwrap();
    let mut doc=KernelSessionV2::new("nonuniform").unwrap();
    doc.execute(prepared).unwrap();
    let b=imported_body(&doc,"good");
    assert!((tomo_nurbs::brep::v2::measure::volume_centroid(&b,1e-9).unwrap().volume-48.).abs()<1e-9);

    // A valid generic NURBS object but *not* a continuous standalone curve.
    // The native authoring command rejects this break. Independently require
    // the host to reject it too: never treat control segment P1→P2 as drawn.
    let knots=vec![0.,0.,1.,1.,2.,3.,3.];
    let broken=NurbsCurve::new(1,knots.clone(),weighted(),true).unwrap();
    assert!(broken.evaluate(1.-1e-6).distance(broken.evaluate(1.+1e-6))>2.9);
    let before=doc.export_checkpoint_json().unwrap();
    let authored=KernelCommandV2::NurbsCurve{
        id:EntityIdV2("broken".into()),degree:1,knots,
        controls:controls.iter().map(|p|[p.x,p.y,p.z,1.]).collect(),closed:true,
    };
    assert!(doc.execute(authored).is_err());
    let err=extrude(BodyId("bad".into()), &Curve3D::NurbsCurve{curve:broken},
        frame,2.,Some(true),true,false).unwrap_err();
    assert!(err.contains("continuous and nonempty"),"{err}");
    assert_eq!(doc.export_checkpoint_json().unwrap(),before);
}
#[test]
fn extrude_both_sides_vertical_workplane_prepared_result_cannot_commit_on_stale_revision() {
    let frame=Plane{origin:Vec3::new(1.,8.,2.),..Plane::xz()};
    let points=[[0.,0.],[4.,0.],[4.,3.],[0.,3.]].map(|p|frame.point_at(p[0],p[1]));
    let mut doc=surface_session("standing-profile",vec![closed_polyline("source",points.to_vec())]);
    let req=json!({"type":"extrude_curve","bodyId":"solid","profile":"source",
        "frame":frame,"distance":2.,"bothSides":true}).to_string();
    let cmd=prepare_surface_feature(&doc,&req).unwrap();
    doc.execute_at(1,open_line("other",Vec3::zero(),Vec3::unit_x())).unwrap();
    let advanced=doc.export_checkpoint_json().unwrap();
    assert!(doc.execute_at(1,cmd).is_err());
    assert_eq!(doc.export_checkpoint_json().unwrap(),advanced);
    let fresh=prepare_surface_feature(&doc,&req).unwrap();
    doc.execute_at(2,fresh).unwrap();
    let b=imported_body(&doc,"solid");
    for height in [-2.,2.] {
        assert_eq!(b.vertices.iter().filter(|v|(v.position-frame.origin).dot(frame.normal)==height).count(),4);
    }
    assert_eq!(b.vertices.len(),8);
    assert!(doc.entity(&EntityIdV2("other".into())).is_some());
    assert!(doc.entity(&EntityIdV2("source".into())).is_some());
}

#[test]
fn native_circle_both_sides_uses_source_frame_arc_supports_and_one_reversible_import() {
    use tomo_nurbs::brep::v2::Surface3D;
    let center=Vec3::new(-5.000005006424701,-2.9999971478851464,3.);
    let source_frame=Plane { origin:center,..Plane::xy() };
    for (d,reverse) in [(2.,false),(-2.,false),(2.,true)]{
        let work=Plane { origin:Vec3::new(0.,0.,3.), y_axis:if reverse {-Vec3::unit_y()} else {Vec3::unit_y()},
            normal:if reverse {-Vec3::unit_z()} else {Vec3::unit_z()}, ..Plane::xy() };
        let mut doc=surface_session("live-circle",vec![circle("source",source_frame,4.)]);
        let src=EntityIdV2("source".into());
        let before=doc.export_checkpoint_json().unwrap();
        let original=curve(&doc,&src).unwrap().clone();
        let req=json!({"type":"extrude_curve","bodyId":"tube","profile":"source","frame":work,
            "distance":d,"bothSides":true}).to_string();
        let command=prepare_surface_feature(&doc,&req).unwrap();
        assert!(matches!(&command,KernelCommandV2::ImportBrep{..}));
        assert_eq!(doc.export_checkpoint_json().unwrap(),before);
        doc.execute_at(1,command).unwrap();
        let b=imported_body(&doc,"tube");
        tomo_nurbs::brep::v2::validate::validate(&b,1e-9).unwrap();
        assert_eq!(b.shells.len(),1);assert_eq!(b.shells[0].kind,ShellKind::Outer);
        let m=tomo_nurbs::brep::v2::measure::volume_centroid(&b,1e-9).unwrap();
        assert!((m.volume-64.*PI).abs()<1e-9);assert!(m.centroid.distance(center)<1e-9);
        let mut caps=vec![];let mut sides=vec![];let mut edges=vec![];
        for f in &b.faces{
            match &f.surface {
                Surface3D::Plane{frame:p}=>caps.push(p.origin.z),
                Surface3D::ExtrudedSurface{profile:Curve3D::Arc{frame:p,radius,angles},displacement}=>{
                    assert_eq!(p.origin,center-work.normal*d);assert_eq!((*radius,p.normal),(4.,source_frame.normal));
                    assert_eq!(*displacement,work.normal*(2.*d));assert_eq!(f.domain.u,*angles);
                    sides.push((angles.min,angles.max));
                }
                _=>panic!("expected arc extrusions and planar caps")
            }
        }
        for e in &b.edges{
            if let Curve3D::Arc{frame:p,radius,angles}=&e.curve{
                assert_eq!(*radius,4.);assert_eq!(p.origin.x,center.x);assert_eq!(p.origin.y,center.y);
                assert_eq!(p.normal,source_frame.normal);assert_eq!(e.domain,*angles);
                edges.push((p.origin.z,angles.min,angles.max));
            }
        }
        caps.sort_by(f64::total_cmp);sides.sort_by(|a,b|a.0.total_cmp(&b.0));
        edges.sort_by(|a,b|a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        assert_eq!(caps,vec![1.,5.]);assert_eq!(sides,vec![(0.,PI),(PI,2.*PI)]);
        assert_eq!(edges,vec![(1.,0.,PI),(1.,PI,2.*PI),(5.,0.,PI),(5.,PI,2.*PI)]);
        for c in &b.coedges {
            let twin=b.coedges.iter().find(|other|Some(&other.id)==c.twin.as_ref()).unwrap();
            assert_eq!(twin.twin.as_ref(),Some(&c.id));assert_eq!(twin.edge,c.edge);assert_ne!(twin.orientation,c.orientation);
        }
        let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
        assert_eq!(curve(&cold,&src).unwrap(),&original);
        cold.execute_at(2,KernelCommandV2::Undo{}).unwrap();assert!(cold.entity(&EntityIdV2("tube".into())).is_none());
        assert_eq!(curve(&cold,&src).unwrap(),&original);
        cold.execute_at(3,KernelCommandV2::Redo{}).unwrap();assert_eq!(imported_body(&cold,"tube"),b);
    }
}
#[test]
fn native_circle_both_sides_rejects_wrong_solid_plane_or_degenerate_dimension() {
    let dist=2.;
    let s=surface_session("refuse",vec![circle("source",Plane::xy(),4.)]);
    let before=s.export_checkpoint_json().unwrap();
    for (work,solid,height) in [(Plane::yz(),true,dist),(Plane{origin:Vec3::new(0.,0.,1e-12),..Plane::xy()},true,dist),(Plane::xy(),false,0.)]{
        let req=json!({"type":"extrude_curve","bodyId":"bad","profile":"source","frame":work,"distance":height,"bothSides":true,"solid":solid});
        assert!(prepare_surface_feature(&s,&req.to_string()).is_err());
    }
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
    // Invalid radii are not presented as actual live circle entities. Check the
    // underlying feature preparer separately, before any document mutation.
    for radius in [0., -1., f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
        let source=Curve3D::Circle{frame:Plane::xy(),radius};
        assert!(extrude(BodyId("bad".into()),&source,Plane::xy(),dist,Some(true),true,false).is_err());
    }
}

#[test]
fn circle_both_sides_decimal_center_and_rotated_chart_keep_source_pose_exactly_once() {
    for basis in [
        Plane {origin:Vec3::new(0.1,0.2,0.),..Plane::xy()},
        Plane {x_axis:Vec3::new(0.6,0.8,0.),y_axis:Vec3::new(-0.8,0.6,0.),..Plane::xy()},
    ] {
        for distance in [2.,-2.]{
            let mut doc=surface_session("intrinsic",vec![circle("src",basis,4.)]);
            let source=curve(&doc,&EntityIdV2("src".into())).unwrap().clone();
            let before=doc.export_checkpoint_json().unwrap();
            let request=json!({"type":"extrude_curve","profile":"src","bodyId":"tube","frame":Plane::xy(),"distance":distance,"bothSides":true,"solid":true});
            let edit=prepare_surface_feature(&doc,&request.to_string()).unwrap();
            assert_eq!(doc.export_checkpoint_json().unwrap(),before);
            doc.execute_at(1,edit).unwrap();let b=imported_body(&doc,"tube");
            assert_eq!(b.placement,RigidPlacement::try_from(basis).unwrap());
            assert_eq!(curve(&doc,&EntityIdV2("src".into())).unwrap(),&source);
            let arcs=b.edges.iter().filter_map(|e|if let Curve3D::Arc{frame,radius,angles}=&e.curve{Some((frame,radius,angles))}else{None}).collect::<Vec<_>>();
            assert_eq!(arcs.len(),4);
            for (f,r,a) in arcs {
                assert_eq!(*r,4.);assert_eq!(f.origin.x,0.);assert_eq!(f.origin.y,0.);assert_eq!(f.origin.z.abs(),2.);
                assert_eq!(a.max-a.min,PI);
            }
            let m=tomo_nurbs::brep::v2::measure::volume_centroid(&b,TOL).unwrap();
            assert!((m.volume-64.*PI).abs()<TOL);assert!(m.centroid.distance(basis.origin)<TOL);
            let mut cold=KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
            cold.execute_at(2,KernelCommandV2::Undo{}).unwrap();assert!(cold.entity(&EntityIdV2("tube".into())).is_none());
            cold.execute_at(3,KernelCommandV2::Redo{}).unwrap();assert_eq!(imported_body(&cold,"tube"),b);
        }
    }
}

#[test]
fn interactive_extrude_rebases_native_profile_elevation_without_moving_source() {
    // Actual Stage2 architect witness: 240 mm rectangular outline at mid-wall
    // height, while Top's active construction plane remains at ground level.
    for work in [Plane::xy(), Plane::xz()] {
        let native=Plane{origin:work.normal*1.5,..work};
        let points=[[0.,0.8],[0.24,0.8],[0.24,8.],[0.,8.]].map(|p|native.point_at(p[0],p[1]));
        let mut doc=surface_session("elevated-wall",vec![closed_polyline("source",points.to_vec())]);
        let source_id=EntityIdV2("source".into());
        let source=curve(&doc,&source_id).unwrap().clone();
        let initial=doc.export_checkpoint_json().unwrap();
        let mut feature=json!({"type":"extrude_curve","bodyId":"wall","profile":"source",
            "frame":work,"distance":1.5,"bothSides":true,"sourcePlane":true});
        let preview=prepare_surface_feature(&doc,&feature.to_string()).unwrap();
        assert_eq!(doc.export_checkpoint_json().unwrap(),initial);
        let KernelCommandV2::ImportBrep{archive}=preview else{panic!("expected native preview")};
        let expected:BrepBodyV2=serde_json::from_str(&archive).unwrap();
        feature["authored"]=json!(true);
        let command=prepare_surface_feature(&doc,&feature.to_string()).unwrap();
        assert!(matches!(&command,KernelCommandV2::ExtrudeProfileOptions{both_sides:true,..}));
        doc.execute_at(1,command).unwrap();
        let body=imported_body(&doc,"wall");
        assert_eq!(body,expected);
        assert_eq!(body.shells[0].kind,ShellKind::Outer);
        tomo_nurbs::brep::v2::validate::validate(&body,1e-9).unwrap();
        for height in [0.,3.] {
            assert_eq!(body.vertices.iter().filter(|v|v.position.dot(work.normal)==height).count(),4);
        }
        let m=tomo_nurbs::brep::v2::measure::volume_centroid(&body,1e-9).unwrap();
        assert!((m.volume-5.184).abs()<1e-9);
        assert_eq!(curve(&doc,&source_id).unwrap(),&source);
        let mut cold=KernelSessionV2::import_checkpoint_json("cold-wall",&doc.export_checkpoint_json().unwrap()).unwrap();
        cold.execute_at(2,KernelCommandV2::Undo{}).unwrap();
        assert!(cold.entity(&EntityIdV2("wall".into())).is_none());
        cold.execute_at(3,KernelCommandV2::Redo{}).unwrap();
        assert_eq!(imported_body(&cold,"wall"),body);
        assert_eq!(curve(&cold,&source_id).unwrap(),&source);
    }
}

#[test]
fn interactive_elevated_circle_uses_native_support_plane_not_active_origin() {
    let native=Plane{origin:Vec3::new(2.,4.,1.5),..Plane::xy()};
    let mut doc=surface_session("elevated-circle",vec![circle("source",native,2.)]);
    let feature=json!({"type":"extrude_curve","bodyId":"tube","profile":"source",
        "frame":Plane::xy(),"distance":1.5,"bothSides":true,"sourcePlane":true});
    let command=prepare_surface_feature(&doc,&feature.to_string()).unwrap();
    doc.execute(command).unwrap();
    let body=imported_body(&doc,"tube");
    let m=tomo_nurbs::brep::v2::measure::volume_centroid(&body,1e-9).unwrap();
    assert!((m.volume-12.*PI).abs()<1e-9);
    assert!(m.centroid.distance(native.origin)<1e-9);
}

#[test]
fn centered_ellipse_uses_live_exact_source_for_loose_and_authored_preview_history() {
    use tomo_nurbs::brep::v2::{command::KernelOutputV2, session_document::DocumentGeometryV2};
    let source = EntityIdV2("ellipse-source".into());
    let output = EntityIdV2("ellipse-solid".into());
    let layer = DocumentIdV2("00000000-0000-0000-0000-000000000105".into());
    let object = DocumentIdV2("00000000-0000-0000-0000-000000000106".into());
    let source_object = DocumentIdV2("00000000-0000-0000-0000-000000000107".into());
    let tilted = Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::new(0., 0.6, 0.8),
        normal: Vec3::new(0., -0.8, 0.6),
    };
    for (profile_plane, work) in [
        (Plane::xy(), Plane::xy()),
        (Plane::xz(), Plane::xz()),
        (tilted, tilted),
        (Plane::xy(), tilted),
    ] {
        let support = Plane { origin: Vec3::new(2., 0., 1.) + profile_plane.normal * 3., ..profile_plane };
        let depth_ratio = support.normal.dot(work.normal).abs();
        let ellipse_request = json!({"type":"ellipse","bodyId":source,"frame":support,"radiusX":2.,"radiusY":1.});
        let mut loose_expected = None;
        for (distance, authored) in [(0.5, false), (-0.5, false), (0.5, true), (-0.5, true)] {
            let mut session = KernelSessionV2::new("curved-paired-extrusion").unwrap();
            let ellipse = prepare_surface_feature(&session, &ellipse_request.to_string()).unwrap();
            let ellipse = if authored {
                serde_json::from_value(json!({"type":"document_edit","edit":{"kind":"create_on_new_layer","edit":{
                    "layer":{"id":layer,"name":"Ellipse study","parent":null,"material":null,
                        "color":[135,185,210,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,
                        "visible":true,"locked":false,"expanded":true},"object_id":source_object,
                    "geometry":ellipse
                }}})).unwrap()
            } else { ellipse };
            session.execute(ellipse).unwrap();
            let before = session.export_checkpoint_json().unwrap();
            let before_graph = session.document_graph().cloned();
            let original = curve(&session, &source).unwrap().clone();
            assert!(matches!(&original, Curve3D::NurbsCurve { curve } if curve.closed
                && curve.degree == 2 && curve.control_points.len() == 9
                && curve.control_points.iter().any(|p| p.weight != 1.)));
            let raw = json!({"type":"extrude_curve","bodyId":output,"profile":source,
                "frame":work,"distance":distance,"authored":authored,"bothSides":true,
                "solid":true,"sourcePlane":true});
            let prepared = prepare_surface_feature(&session, &raw.to_string()).unwrap();
            assert_eq!(serde_json::to_value(&prepared).unwrap(),json!({
                "type":"extrude_centered_curve","id":output,"source":source,
                "direction":work.normal,"distance":distance,
            }));
            assert_eq!(session.export_checkpoint_json().unwrap(), before);
            let edit = if authored {
                let wire = json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
                    "layer":layer,"object_id":object,
                    "geometry":prepared
                }}});
                serde_json::from_value(wire).unwrap()
            } else { prepared };
            let preview = |session: &mut KernelSessionV2| {
                let result = session.execute_at(1, KernelCommandV2::Preview {
                    owner: "ellipse-ghost".into(), base_revision: 1, edit: Box::new(edit.clone()),
                }).unwrap();
                assert_eq!(result.revision, 1);
                let KernelOutputV2::Preview { lease, .. } = result.output else { panic!("expected native preview lease"); };
                lease
            };
            let cancelled = preview(&mut session);
            assert!(matches!(session.preview_entity(&cancelled, &output).unwrap(),
                Some(KernelEntityV2::Body { .. })));
            session.execute_at(1, KernelCommandV2::CancelPreview { lease: cancelled }).unwrap();
            assert_eq!(session.export_checkpoint_json().unwrap(), before);
            let lease = preview(&mut session);
            let Some(KernelEntityV2::Body { body }) = session.preview_entity(&lease, &output).unwrap()
                else { panic!("expected staged exact body"); };
            let ghost = body.clone();
            assert_eq!(ghost.shells[0].kind, ShellKind::Outer);
            assert_eq!(ghost.faces.len(),6);
            for offset in [-0.5 * depth_ratio, 0.5 * depth_ratio] {
                assert_eq!(ghost.vertices.iter().filter(|v| {
                    let world=ghost.placement.frame().point_at(v.position.x,v.position.y)
                        + ghost.placement.frame().normal*v.position.z;
                    ((world-support.origin).dot(support.normal)-offset).abs()<TOL
                }).count(),4);
            }
            if authored {
                let graph = session.preview_document_graph(&lease).unwrap().unwrap();
                assert!(graph.objects.iter().any(|o| o.id == object && o.layer == layer &&
                    matches!(&o.geometry, DocumentGeometryV2::SessionEntity { id } if id == &output)));
                assert!(graph.objects.iter().any(|o| o.id == source_object && o.layer == layer &&
                    matches!(&o.geometry, DocumentGeometryV2::SessionEntity { id } if id == &source)));
                session.execute_at(1, KernelCommandV2::CancelPreview { lease }).unwrap();
                session.execute_at(1, edit).unwrap();
            } else {
                session.execute_at(1, KernelCommandV2::CommitPreview { lease }).unwrap();
            }
            assert_eq!(session.revision(),2);
            assert_eq!(session.history_depths(), (2, 0));
            let body = imported_body(&session,"ellipse-solid");
            assert_eq!(body,ghost);
            let mass = tomo_nurbs::brep::v2::measure::measure(&body).unwrap();
            assert!((mass.volume - 2. * PI * depth_ratio).abs() < TOL);
            assert!(mass.centroid.distance(support.origin) < TOL);
            if let Some(expected) = &loose_expected { assert_eq!(&body,expected); }
            else { loose_expected = Some(body.clone()); }
            assert_eq!(curve(&session,&source).unwrap(),&original);
            let mut cold=KernelSessionV2::import_checkpoint_json("cold-ellipse",&session.export_checkpoint_json().unwrap()).unwrap();
            assert_eq!(imported_body(&cold,"ellipse-solid"),body);
            assert_eq!(cold.document_graph(),session.document_graph());
            cold.execute_at(2,KernelCommandV2::Undo{}).unwrap();
            assert!(cold.entity(&output).is_none());
            assert_eq!(cold.document_graph(), before_graph.as_ref());
            assert_eq!(curve(&cold,&source).unwrap(),&original);
            cold.execute_at(3,KernelCommandV2::Redo{}).unwrap();
            assert_eq!(imported_body(&cold,"ellipse-solid"),body);
            assert_eq!(cold.document_graph(),session.document_graph());
        }
    }
}
