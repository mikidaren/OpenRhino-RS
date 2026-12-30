use super::*;
const UP: [f32; 6] = [0., 0., 0., 0., 0., 1.];

fn wall(data: &mut Vec<f32>, p: Vec3, u: Vec3, v: Vec3) {
    for a in [p, p + u, p + u + v, p, p + u + v, p + v] {
        data.extend(a.to_array());
        data.extend(u.cross(v).normalize().to_array());
        data.extend([1., 1., 1., 1., 0., 1.]);
    }
}
fn snapshot(data: &[f32]) -> Still {
    Still::new(data, vec![0; 4], 1, &[0.; 28])
}

#[test]
fn open_plane_and_noon_cosine() {
    let mut data = vec![];
    wall(
        &mut data,
        Vec3::new(-100., -100., 0.),
        200. * Vec3::X,
        200. * Vec3::Y,
    );
    let scene = snapshot(&data);
    let f = scene.view_factors(&UP, &[3, 3], 4096, 1).unwrap();
    assert!((f[0] - 1.).abs() <= 0.01);
    let probes = [0., 0., 0., 0., 0., 1., 0., 0., 0., -1., 0., 0.];
    for (sun, expected) in [
        ([0., 0., 1.], 900.),
        ([4., 0., 3.], 540.),
        ([0., 0., -1.], 0.),
    ] {
        let beam = scene.direct_beam(&probes, &sun, 900., 2).unwrap();
        eprintln!("direct beam error {} W/m²", beam[0] - expected);
        assert!((beam[0] - expected).abs() < 0.0001);
        assert_eq!(beam[1], 0.);
    }
}

#[test]
fn canyon_center_projected_sky() {
    for h in [2., 5., 10., 20., 50.] {
        let mut data = vec![];
        for x in [-5., 5.] {
            wall(
                &mut data,
                Vec3::new(x, -5000., 0.),
                10000. * Vec3::Y,
                h * Vec3::Z,
            );
        }
        let scene = snapshot(&data);
        let f = scene.view_factors(&UP, &[2; 4], 16384, 1).unwrap();
        let expected = (2. * h as f64 / 10.).atan().cos();
        eprintln!("H={h} SVF={} error={}", f[0], f[0] - expected);
        assert!((f[0] - expected).abs() <= 0.02);
        assert!((f[0] + f[2] - 1.).abs() < 1e-12);
        assert_eq!(
            scene.direct_beam(&UP, &[5., 0., 1.], 800., 1).unwrap(),
            [0.]
        );
    }
}

#[test]
fn vertical_green_wall_solid_angle_and_ray_units() {
    let mut data = vec![];
    wall(
        &mut data,
        Vec3::new(2., -2., -2.),
        4. * Vec3::Y,
        4. * Vec3::Z,
    );
    let scene = snapshot(&data);
    let probe = [0., 0., 0., 3., 0., 0.];
    let f = scene.view_factors(&probe, &[1, 1], 8192, 1).unwrap();
    // A square face of a cube subtends exactly 1/6 of the sphere at its centre.
    eprintln!("GVI error={}", f[5] - 1. / 6.);
    assert!((f[5] - 1. / 6.).abs() < 0.002);
    assert!(f[1] > f[5] && (f[4] + f[5] - 1.).abs() < 1e-12);
    let hit = scene.science_rays(&probe, 1).unwrap();
    assert_eq!(hit[0], 2.);
    assert_eq!(hit[2], -1.);
    assert_eq!(scene.science_rays(&UP, 1).unwrap(), [-1., -1., 0., 0., 0.]);
    let batch = probe.repeat(17);
    assert_eq!(
        scene.view_factors(&batch, &[1, 1], 256, 1),
        scene.view_factors(&batch, &[1, 1], 256, 8)
    );
}

#[test]
fn invalid_input_is_not_open_sky() {
    let scene = snapshot(&[]);
    assert!(scene.science_rays(&[0.; 6], 2).is_err());
    assert!(scene.science_rays(&[1.; 7], 2).is_err());
    assert!(scene.science_rays(&[f32::NAN; 6], 1).is_err());
    assert!(scene.view_factors(&UP, &[], 0, 1).is_err());
    assert!(scene.view_factors(&UP, &[2], 8, 1).is_err());
    assert!(scene.direct_beam(&UP, &[0.; 3], 900., 1).is_err());
    assert!(scene.direct_beam(&UP, &[1.; 3], -1., 1).is_err());
}

#[test]
fn sunshine_duration_is_geometric_and_energy_is_time_weighted() {
    let scene = snapshot(&[]);
    let series = [
        0., 0., 1., 800., 0., 0., -1., 700., 4., 0., 3., 1000., 0., 0., 1., 0.,
    ];
    let probes = UP.repeat(9);
    let hourly = scene.solar_series(&probes, &series, 2, 1, 8).unwrap();
    assert_eq!(
        hourly,
        scene.solar_series(&probes, &series, 2, 1, 1).unwrap()
    );
    for row in hourly.chunks_exact(4) {
        assert_eq!(&row[..3], &[0.5, 0.4, 1.]);
        assert!((row[3] - 0.3).abs() < 1e-7);
    }
    let total = scene.solar_series(&UP, &series, 2, 2, 1).unwrap();
    assert_eq!(total[0], 1.5);
    assert!((total[1] - 0.7).abs() < 1e-7);
    assert!(scene.solar_series(&UP, &series, 3, 1, 1).is_err());
    assert!(scene.solar_series(&UP, &series, 0, 1, 1).is_err());
    assert!(scene
        .solar_series(&UP, &[0., 0., 1., -1.], 1, 1, 1)
        .is_err());
}

#[test]
fn black_cavity_mrt_and_closed_sky() {
    let mut data = vec![];
    for (a, b, c) in [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::Z, Vec3::X, Vec3::Y),
    ] {
        for sign in [-1., 1.] {
            wall(&mut data, sign * a - b - c, 2. * b, 2. * c);
        }
    }
    let scene = snapshot(&data);
    for t in [-10., 25., 48.] {
        let result = scene
            .radiant_flux(
                &UP,
                &[0., 1., t].repeat(12),
                &[0., 0., 1., 900., 120., -30., 10., 0.7, 0.97],
                2048,
                1,
            )
            .unwrap();
        for f in result[..24].chunks_exact(4) {
            assert_eq!(&f[..3], &[0.; 3]);
        }
        eprintln!("Cavity {t} C error {}", result[24] - f64::from(t));
        assert!((result[24] - f64::from(t)).abs() < 0.1);
    }
}

#[test]
fn lambertian_ground_and_six_planes() {
    let mut data = vec![];
    wall(
        &mut data,
        Vec3::new(-10000., -10000., -1.),
        Vec3::X * 20000.,
        Vec3::Y * 20000.,
    );
    let scene = snapshot(&data);
    let m = [0.25, 0.75, 25.].repeat(2);
    let e = [0., 0., 1., 800., 100., 25., 25., 0.7, 0.97];
    let r = scene.radiant_flux(&UP, &m, &e, 4096, 1).unwrap();
    assert_eq!(&r[16..19], &[800., 100., 0.]);
    assert_eq!(&r[20..23], &[0., 0., 225.]);
    for a in r[..16].chunks_exact(4) {
        assert_eq!(a[0], 0.);
        assert!((a[1] - 50.).abs() < 0.1 && (a[2] - 112.5).abs() < 0.2);
    }
    for k in 0..6 {
        assert!((r[4 * k + 3] - 5.670374419e-8 * 298.15f64.powi(4)).abs() < 1e-8);
    }
    let many = scene.radiant_flux(&UP.repeat(8), &m, &e, 4096, 8).unwrap();
    assert_eq!(many, r.repeat(8));
    assert!(scene.radiant_flux(&UP, &m[3..], &e, 10, 1).is_err());
    assert!(scene
        .radiant_flux(&UP, &[1.1, 1., 20.].repeat(2), &e, 10, 1)
        .is_err());
}
