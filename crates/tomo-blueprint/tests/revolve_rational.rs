use tomo_blueprint::{evaluate_graph, BlueprintGraph, EvaluationResult, PinValue};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{brep::ShellCheck, BrepFace, BrepSolid, NurbsCurve, NurbsSurface};

fn weighted_meridian() -> NurbsCurve {
    // Exact vertical ellipse about (5,0,1), radial and vertical semiaxes 2 and 1.
    let center = Vec3::new(5.0, 0.0, 1.0);
    let frame = Plane {
        origin: center,
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::new(0.0, -1.0, 0.0),
    };
    let mut meridian = NurbsCurve::circle_on_plane(frame, 1.0).unwrap();
    for cp in &mut meridian.control_points {
        cp.pos.x = center.x + 2.0 * (cp.pos.x - center.x);
    }
    meridian
}

fn revolve(profile: PinValue) -> EvaluationResult {
    let mut g: BlueprintGraph = serde_json::from_value(serde_json::json!({
        "version":"1.0", "name":"Exact rational revolution", "description":"",
        "nodes":[
            {"id":"event","kind":"event.on_build","position":[0,0],"params":{}},
            {"id":"r","kind":"nurbs.revolve","position":[0,0],"params":{}},
            {"id":"out","kind":"output.nurbs_brep","position":[0,0],"params":{}}
        ],
        "wires":[
            {"id":"run","from_node":"event","from_pin":"exec","to_node":"out","to_pin":"exec"},
            {"id":"rational","from_node":"r","from_pin":"brep","to_node":"out","to_pin":"brep"}
        ]
    })).unwrap();
    let p = &mut g.nodes[1].params;
    p.insert("curve".into(), profile);
    p.insert("axis_origin".into(), PinValue::Vec3(Vec3::zero()));
    p.insert("axis_dir".into(), PinValue::Vec3(Vec3::unit_z()));
    p.insert("angle_deg".into(), PinValue::Float(180.0));
    evaluate_graph(&g)
}

#[test]
fn native_revolve_preserves_degree_knots_and_both_rational_weight_factors() {
    let profile = weighted_meridian();
    let result = revolve(PinValue::NurbsCurve(profile.clone()));
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let [brep] = result.nurbs_solids.as_slice() else { panic!("expected one BRep result") };
    assert!(!brep.closed, "a half revolution is not a closed body");
    let [face] = brep.faces.as_slice() else { panic!("expected one revolved face") };
    let s = &face.surface;
    assert_eq!(s.degree_u, profile.degree);
    assert_eq!(s.knots_u, profile.knots);
    assert_eq!(s.num_u, profile.control_points.len());
    assert_eq!((s.degree_v, s.num_v), (2, 5));
    assert_eq!(s.knots_v, [0., 0., 0., 0.5, 0.5, 1., 1., 1.]);
    let orbit_mid_weight = (std::f64::consts::FRAC_PI_2 * 0.5).cos();
    for (row, cp) in s.control_points.chunks_exact(5).zip(&profile.control_points) {
        assert_eq!([row[0].weight, row[2].weight, row[4].weight], [cp.weight; 3]);
        assert_eq!([row[1].weight, row[3].weight], [cp.weight * orbit_mid_weight; 2]);
    }
    for u in [0.031, 0.17, 0.43, 0.69, 0.94] {
        let p = profile.evaluate(u);
        assert!(s.evaluate(u, 0.).distance(p) < 2e-12);
        assert!(s.evaluate(u, 0.5).distance(Vec3::new(0., p.x, p.z)) < 2e-12);
        assert!(s.evaluate(u, 1.).distance(Vec3::new(-p.x, 0., p.z)) < 2e-12);
        let q = s.evaluate(u, 0.173);
        assert!((q.x.hypot(q.y) - p.x).abs() < 2e-12);
        assert!((q.z - p.z).abs() < 2e-12);
    }
}

#[test]
fn sampled_straight_meridian_still_uses_the_existing_lift() {
    let line = tomo_geom::Curve {
        kind: tomo_geom::CurveKind::Line,
        points: vec![Vec3::new(2., 0., 0.), Vec3::new(3., 0., 2.)],
        closed: false,
    };
    let result = revolve(PinValue::Curve(line.clone()));
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let s = &result.nurbs_solids[0].faces[0].surface;
    assert_eq!(s.degree_u, 1);
    assert!(s.evaluate(0., 0.).distance(line.points[0]) < 2e-12);
    assert!(s.evaluate(1., 0.).distance(line.points[1]) < 2e-12);
}

#[test]
fn rational_extrusion_support_and_adjacent_revolution_natural_trims_keep_exact_seam() {
    let profile = weighted_meridian();
    let d = Vec3::new(0., -4., 0.);
    let extruded = NurbsSurface::extrude(&profile, d);
    assert_eq!(extruded.degree_u, profile.degree);
    assert_eq!(extruded.knots_u, profile.knots);
    for (pair, cp) in extruded.control_points.chunks_exact(2).zip(&profile.control_points) {
        assert_eq!(pair[0], *cp);
        assert_eq!((pair[1].pos, pair[1].weight), (cp.pos.add(d), cp.weight));
    }

    // Restrict each Bézier span independently. The shared v=0.5 column
    // comes from one tensor, not two separate trigonometric evaluations.
    let s = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 180.);
    let patch = |start: usize| NurbsSurface {
        num_v: 3,
        knots_v: vec![0., 0., 0., 1., 1., 1.],
        control_points: s.control_points.chunks_exact(5)
            .flat_map(|row| row[start..start + 3].iter().copied()).collect(),
        ..s.clone()
    };
    let a = BrepFace::trimmed(patch(0), None, &[], 8).unwrap();
    let b = BrepFace::trimmed(patch(2), None, &[], 8).unwrap();
    for f in [&a, &b] {
        assert_eq!(f.uv_loops, vec![vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]]);
        assert!(f.loops[0].closed);
        assert_eq!(f.loops[0].edges.len(), 4);
    }
    let lhs = &a.loops[0].edges[2]; // v=1, backwards
    let rhs = &b.loops[0].edges[0]; // v=0, forwards
    assert_ne!(lhs.reversed ^ a.reversed, rhs.reversed ^ b.reversed);
    assert_eq!(lhs.curve, rhs.curve);
    assert_eq!(lhs.curve.degree, profile.degree);
    assert_eq!(lhs.curve.knots, profile.knots);
    assert!(lhs.curve.control_points.iter().map(|p| p.weight).eq(profile.control_points.iter().map(|p| p.weight)));
    for (u, v) in [(0.043, 0.37), (0.317, 0.61), (0.843, 0.79)] {
        assert!(a.surface.evaluate(u, v).distance(s.evaluate(u, v * 0.5)) < 2e-12);
        assert!(b.surface.evaluate(u, v).distance(s.evaluate(u, 0.5 + v * 0.5)) < 2e-12);
    }
    let half_turn_sheet = BrepSolid::join(vec![a, b], "NaturalTrimmedRevolveSheet");
    assert!(!half_turn_sheet.closed);
    assert!(matches!(half_turn_sheet.check_shell(1e-9), ShellCheck::Unknown { .. }));
}
