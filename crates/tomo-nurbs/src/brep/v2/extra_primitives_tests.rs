use super::super::session::KernelSessionV2;
use super::super::{measure, tessellate, validate};
use super::*;

fn id() -> BodyId {
    BodyId("extra-test".into())
}

fn xy() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}

#[test]
fn truncated_cone_validates_and_tessellates_both_orientations() {
    let normal = create_truncated_cone(id(), xy(), 3., 1.5, 4.).unwrap();
    validate::validate(&normal, 1e-6).unwrap();
    let disp = tessellate::tessellate(&normal, 0.05).unwrap();
    assert!(disp.mesh.triangle_count() > 20);

    let inverted = create_truncated_cone(id(), xy(), 1.5, 3., 4.).unwrap();
    validate::validate(&inverted, 1e-6).unwrap();
    let disp2 = tessellate::tessellate(&inverted, 0.05).unwrap();
    assert!(disp2.mesh.triangle_count() > 20);

    let cyl = create_truncated_cone(id(), xy(), 2., 2., 5.).unwrap();
    validate::validate(&cyl, 1e-6).unwrap();
}

#[test]
fn tube_reuses_extrude_profile_and_has_positive_volume() {
    let t = create_tube(id(), xy(), 3., 1.5, 4., 1e-6).unwrap();
    validate::validate(&t, 1e-6).unwrap();
    let disp = tessellate::tessellate(&t, 0.05).unwrap();
    assert!(disp.mesh.triangle_count() > 20);
    let m = measure::measure_with_tolerance(&t, 1e-6).unwrap();
    let expected = PI * (3.0_f64.powi(2) - 1.5_f64.powi(2)) * 4.;
    assert!(
        (m.volume - expected).abs() < 1e-2,
        "got {} expected {}",
        m.volume,
        expected
    );
}

#[test]
fn pyramid_and_truncated_pyramid_validate_and_tessellate() {
    let p4 = create_pyramid(id(), xy(), 4, 3., 5., 0.).unwrap();
    validate::validate(&p4, 1e-6).unwrap();
    assert!(tessellate::tessellate(&p4, 0.05).unwrap().mesh.triangle_count() >= 6);

    let t6 = create_pyramid(id(), xy(), 6, 3., 4., 1.5).unwrap();
    validate::validate(&t6, 1e-6).unwrap();
    assert!(tessellate::tessellate(&t6, 0.05).unwrap().mesh.triangle_count() >= 16);
}

#[test]
fn ellipsoid_row_major_layout_outward_normals_and_volume() {
    let e = create_ellipsoid(id(), xy(), 3., 2., 1.5).unwrap();
    assert!(candidate(&e));
    certificate(&e).unwrap();
    let disp = tessellate::tessellate(&e, 0.05).unwrap();
    assert!(disp.mesh.triangle_count() > 500);

    // Every non-polar vertex normal should point away from the origin.
    for (p, n) in disp.mesh.positions.iter().zip(&disp.mesh.normals) {
        let pv = Vec3::from_f32(*p);
        let nv = Vec3::from_f32(*n);
        if pv.x.hypot(pv.y) > 0.2 {
            assert!(
                nv.dot(pv) > 0.,
                "inward normal {:?} at {:?}",
                nv,
                pv
            );
        }
    }

    let mp = mass_properties(&e).unwrap();
    let expected_v = (4. / 3.) * PI * 3. * 2. * 1.5;
    assert!(
        (mp.volume - expected_v).abs() / expected_v < 0.02,
        "got {} vs {}",
        mp.volume,
        expected_v
    );
}

#[test]
fn paraboloid_validates_and_tessellates() {
    let p = create_paraboloid(id(), xy(), 2., 4.).unwrap();
    assert!(candidate(&p));
    certificate(&p).unwrap();
    let disp_p = tessellate::tessellate(&p, 0.05).unwrap();
    assert!(disp_p.mesh.triangle_count() > 400);
}

#[test]
fn pipe_caps_produce_distinct_triangle_counts() {
    let spline = Curve3D::NurbsCurve {
        curve: NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                ControlPoint::unweighted(Vec3::new(0., 0., 0.)),
                ControlPoint::unweighted(Vec3::new(2., 2., 1.)),
                ControlPoint::unweighted(Vec3::new(5., 0., 2.)),
            ],
            false,
        )
        .unwrap(),
    };
    let p_none = create_pipe_along_curve(id(), &spline, 0.3, 0.2, PipeCapV2::None).unwrap();
    let p_flat = create_pipe_along_curve(id(), &spline, 0.3, 0.2, PipeCapV2::Flat).unwrap();
    let p_round = create_pipe_along_curve(id(), &spline, 0.3, 0.2, PipeCapV2::Round).unwrap();

    let n_none = tessellate::tessellate(&p_none, 0.05).unwrap().mesh.triangle_count();
    let n_flat = tessellate::tessellate(&p_flat, 0.05).unwrap().mesh.triangle_count();
    let n_round = tessellate::tessellate(&p_round, 0.05).unwrap().mesh.triangle_count();
    assert!(n_none < n_flat, "expected none ({n_none}) < flat ({n_flat})");
    assert!(n_flat < n_round, "expected flat ({n_flat}) < round ({n_round})");

    let circle = Curve3D::Circle {
        frame: Plane::xy(),
        radius: 4.,
    };
    let pipe_circle = create_pipe_along_curve(id(), &circle, 0.5, 0.5, PipeCapV2::Flat).unwrap();
    validate::validate(&pipe_circle, 1e-6).unwrap();
}

#[test]
fn kernel_session_v2_json_wire_round_trips_all_extra_primitives() {
    let mut session = KernelSessionV2::new("wave3-wire").unwrap();
    let placement = r#"{"origin":{"x":0,"y":0,"z":0},"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}}"#;
    let commands = vec![
        format!(r#"{{"type":"torus","id":"b_torus","placement":{placement},"major_radius":3.0,"minor_radius":0.7}}"#),
        format!(r#"{{"type":"tube","id":"b_tube","placement":{placement},"outer_radius":2.0,"inner_radius":1.0,"height":3.0}}"#),
        format!(r#"{{"type":"truncated_cone","id":"b_tcone","placement":{placement},"bottom_radius":2.5,"top_radius":1.2,"height":3.0}}"#),
        format!(r#"{{"type":"pyramid","id":"b_pyr","placement":{placement},"sides":4,"radius":2.0,"height":3.5,"top_radius":0.5}}"#),
        format!(r#"{{"type":"ellipsoid","id":"b_ell","placement":{placement},"radius_x":3.0,"radius_y":2.0,"radius_z":1.5}}"#),
        format!(r#"{{"type":"paraboloid","id":"b_par","placement":{placement},"radius":2.0,"height":4.0}}"#),
        r#"{"type":"nurbs_curve","id":"rail_1","degree":2,"knots":[0,0,0,1,1,1],"controls":[[0,0,0,1],[2,2,1,1],[5,0,2,1]],"closed":false}"#.into(),
        r#"{"type":"pipe_entity","id":"b_pipe_none","rail":"rail_1","radius_start":0.3,"radius_end":0.2,"cap":"none"}"#.into(),
        r#"{"type":"pipe_entity","id":"b_pipe_flat","rail":"rail_1","radius_start":0.3,"radius_end":0.2,"cap":"flat"}"#.into(),
        r#"{"type":"pipe_entity","id":"b_pipe_round","rail":"rail_1","radius_start":0.3,"radius_end":0.2,"cap":"round"}"#.into(),
    ];
    for json in commands {
        let cmd: super::super::command::KernelCommandV2 = serde_json::from_str(&json).unwrap();
        session.execute(cmd).unwrap();
    }
    for body_id in ["b_torus", "b_tube", "b_tcone", "b_pyr", "b_ell", "b_par"] {
        let body = session.body(&super::super::command::EntityIdV2(body_id.into())).unwrap();
        validate::validate(body, 1e-6).unwrap();
        let mp = measure::measure_with_tolerance(body, 1e-6).unwrap();
        assert!(mp.volume > 0., "{body_id} volume must be positive");
    }
    let tri = |name: &str| {
        let body = session.body(&super::super::command::EntityIdV2(name.into())).unwrap();
        tessellate::tessellate(body, 0.05).unwrap().mesh.triangle_count()
    };
    assert!(tri("b_pipe_none") < tri("b_pipe_flat"));
    assert!(tri("b_pipe_flat") < tri("b_pipe_round"));
}
