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
