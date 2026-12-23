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
