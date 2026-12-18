// Register as an additional #[cfg(test)] child of tessellate_closed_ridge.rs:
// #[path = "weighted_ridge_xy_oracle_tests.rs"] mod weighted_ridge_xy_oracle_tests;
// These test the packed proof only; they do not assume public weighted
// tessellation has been connected to any proof.
use super::weighted_ridge_packed_xy::certify_weighted_xy;
use super::*;
use std::collections::BTreeMap;

fn analytic_south_point(u: f64, v: f64) -> [f64; 3] {
    // Independent analytic fixture: W=2, H=1, eave=2, ridge middle z=2.5,
    // w=3/2. This does not use any production evaluator or grid planner.
    let b = 2. * u * (1. - u);
    let s = b / 2.;
    let d = 1. + s * v;
    [
        1. + (2. * u - 1.) / d,
        v * (1. + s) / d,
        2. + 0.75 * b * v / d,
    ]
}

fn authored_points() -> Vec<[f64; 3]> {
    [0., 0.5, 1.]
        .into_iter()
        .flat_map(|u| {
            [0., 0.5, 1.]
                .into_iter()
                .map(move |v| analytic_south_point(u, v))
        })
        .collect()
}

fn packed_mesh(points: &[[f64; 3]]) -> TriMesh {
    let mut mesh = display_mesh(&BodyId("independent packed weighted XY regression".into()));
    mesh.positions
        .extend(points.iter().map(|p| p.map(|q| q as f32)));
    for a in [0, 1, 3, 4] {
        let c = a + 3;
        mesh.indices.extend([a, c, c + 1, a, c + 1, a + 1]);
    }
    mesh
}

// Independent exact test-domain arithmetic. These particular coordinates
// are all multiples of 2^-32 in [0,2]; every cast is verified, and i128
// products and sums are far below capacity. This is not the production
// interval arithmetic and uses no geometry-derived tolerance.
type P = [i128; 2];
const SCALE: i128 = 1_i128 << 32;
fn integer_xy(xyz: [f32; 3]) -> P {
    [xyz[0], xyz[1]].map(|c| {
        assert!((0. ..=2.).contains(&c));
        let y = f64::from(c) * SCALE as f64;
        let n = y as i128;
        assert_eq!(y, n as f64);
        n
    })
}
fn orient([p, q, r]: [P; 3]) -> i128 {
    (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
}

fn signed_twice_areas(mesh: &TriMesh) -> Vec<i128> {
    mesh.indices
        .chunks_exact(3)
        .map(|t| orient([t[0], t[1], t[2]].map(|i| integer_xy(mesh.positions[i as usize]))))
        .collect()
}

fn orient_and_cover_rectangle(mesh: &TriMesh) {
    let areas = signed_twice_areas(mesh);
    assert_eq!(areas.len(), 8);
    assert!(areas.iter().all(|&a| a > 0));
    assert_eq!(areas.iter().sum::<i128>(), 4 * SCALE * SCALE);

    // Cancel only opposite full edges; there can be no T-junction in the
    // discovered boundary of this intentionally tiny grid. Its remaining
    // one-cycle winding is exactly the outer rectangle, independently
    // of the computation's emitted boundary metadata or triangle order.
    let mut net = BTreeMap::<[P; 2], i32>::new();
    for t in mesh.indices.chunks_exact(3) {
        let pts = [t[0], t[1], t[2]].map(|i| integer_xy(mesh.positions[i as usize]));
        for (a, b) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
            let (key, sense) = if a < b { ([a, b], 1) } else { ([b, a], -1) };
            *net.entry(key).or_default() += sense;
        }
    }
    net.retain(|_, c| *c != 0);
    let boundary = [
        [0, 0],
        [SCALE, 0],
        [2 * SCALE, 0],
        [2 * SCALE, SCALE / 2],
        [2 * SCALE, SCALE],
        [SCALE, SCALE],
        [0, SCALE],
        [0, SCALE / 2],
    ];
    let mut expected = BTreeMap::new();
    for i in 0..boundary.len() {
        let (a, b) = (boundary[i], boundary[(i + 1) % boundary.len()]);
        if a < b {
            expected.insert([a, b], 1);
        } else {
            expected.insert([b, a], -1);
        }
    }
    assert_eq!(net, expected);
}

#[test]
fn weighted_ridge_natural_samples_cover_actual_rectangle_without_fixed_y_rows() {
    let mesh = packed_mesh(&authored_points());
    assert_eq!(mesh.positions[1][1], 0.5); // u=0, v=1/2
    assert_eq!(mesh.positions[4][1], (5. / 9.) as f32); // u=v=1/2
    orient_and_cover_rectangle(&mesh);
    assert!(super::super::ruled_strip_display::check_packed_projection(&mesh, 3, 3).is_err());
    certify_weighted_xy(&mesh, 3, 3, [0., 2.], [0., 1.]).unwrap();
}

#[test]
fn weighted_ridge_rejects_packing_collision_even_with_unchanged_rectangle_and_grid() {
    let mut points = authored_points();
    points[4] = analytic_south_point(0.5, 1. - 2f64.powi(-27));
    assert!(points[4][1] < 1. && points[4][1] > points[1][1]);
    assert_eq!(points[4][0], points[5][0]);
    let mesh = packed_mesh(&points);
    let raw_area = |p: [f64; 3], q: [f64; 3], r: [f64; 3]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    assert!(mesh.indices.chunks_exact(3).all(|t| raw_area(
        points[t[0] as usize],
        points[t[1] as usize],
        points[t[2] as usize],
    ) > 0.));
    assert_eq!(integer_xy(mesh.positions[4]), integer_xy(mesh.positions[5]));
    let areas = signed_twice_areas(&mesh);
    assert!(areas.contains(&0));
    // Total area still equals the rectangle, so area alone cannot detect it.
    assert_eq!(areas.iter().sum::<i128>(), 4 * SCALE * SCALE);
    assert!(matches!(certify_weighted_xy(&mesh, 3, 3, [0.,2.], [0.,1.]),
        Err(BrepV2Error::UnsupportedDegeneracy { reason, .. })
            if reason == "f32 projected weighted ridge triangle fails strict XY orientation"));
}

#[test]
fn weighted_ridge_refuses_a_positive_f64_band_that_becomes_zero_width_in_f32() {
    let mut points = authored_points();
    let (split, band) = (1024., 2f64.powi(-16));
    assert!(split + band > split);
    // 2^-16 rises only one eighth of the f32 spacing above 1024.
    assert_eq!(1024f32.next_up() - 1024f32, 2f32.powi(-13));
    for p in &mut points {
        p[1] = split + band * p[1];
    }
    let mesh = packed_mesh(&points);
    assert!(mesh.positions.iter().all(|p| p[1] == 1024.));
    let yb = [split as f32, (split + band) as f32];
    assert!(matches!(certify_weighted_xy(&mesh, 3, 3, [0.,2.], yb),
        Err(BrepV2Error::UnsupportedDegeneracy { reason, .. })
            if reason == "invalid packed weighted ridge grid or bounds"));
}

#[test]
fn weighted_ridge_rejects_wrong_triangle_orientation_without_moving_geometry() {
    let mut mesh = packed_mesh(&authored_points());
    orient_and_cover_rectangle(&mesh);
    let first = signed_twice_areas(&mesh)[0];
    mesh.indices.swap(1, 2);
    assert_eq!(signed_twice_areas(&mesh)[0], -first);
    assert!(matches!(certify_weighted_xy(&mesh, 3, 3, [0.,2.], [0.,1.]),
        Err(BrepV2Error::UnsupportedDegeneracy { reason, .. })
            if reason == "packed weighted ridge connectivity is not the natural grid disk"));
}
