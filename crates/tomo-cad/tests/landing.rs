#[test]
fn signed_landing_arcs_in_metres() {
    let dxf = include_str!("fixtures/landing.dxf");
    let scene = tomo_cad::import_dxf_to_scene(dxf, &Default::default()).unwrap();
    assert_eq!(scene.curves.len(), 6);
    for (i, b) in [0.5, -0.5, 1.0, -1.0, 2.0, -2.0].into_iter().enumerate() {
        let points = &scene.curves[i].points;
        let y = 10.0 * i as f64;
        assert_eq!(points.len(), 17);
        assert_eq!(points[0], [0.0, y, 0.45]);
        assert_eq!(points[16], [4.0, y, 0.45]);
        assert!((points[8][0] - 2.0).abs() < 1e-10);
        assert!((points[8][1] - (y - 2.0 * b)).abs() < 1e-10);
        assert!(points.iter().all(|p| p[2] == 0.45));
    }
}

#[test]
fn elevated_polyline_samples_signed_arcs_before_ocs_transform() {
    let dxf = include_str!("fixtures/lw-ocs.dxf");
    let scene = tomo_cad::import_dxf_to_scene(dxf, &Default::default()).unwrap();
    assert_eq!(scene.curves.len(), 3);
    for (i, x, y) in [
        (0, 1., 3.),
        (8, 3., 1.),
        (16, 5., 3.),
        (24, 7., 5.),
        (32, 9., 3.),
        (33, 10., 3.),
    ] {
        let expected = [
            [x, y, 0.5],
            [-x, y, -0.5],
            [-x, 0.3 - 0.8 * y, 0.4 + 0.6 * y],
        ];
        for (curve, p) in scene.curves.iter().zip(expected) {
            assert_eq!(curve.points.len(), 34);
            for (a, b) in curve.points[i].into_iter().zip(p) {
                assert!((a - b).abs() < 1e-10, "{:?} vs {p:?}", curve.points[i]);
            }
        }
    }
}

#[test]
fn invalid_extrusion_or_ambiguous_vertex_height_is_not_world_xy() {
    let dxf = include_str!("fixtures/lw-ocs.dxf").replace('\r', "");
    assert!(tomo_cad::parse_dxf_str(&dxf.replace("38\n500", "38\nNaN")).is_err());
    for replacement in ["230\n0", "230\n-1\n30\n3", "210\n1"] {
        assert!(tomo_cad::parse_dxf_str(&dxf.replace("230\n-1", replacement)).is_err());
    }
}
