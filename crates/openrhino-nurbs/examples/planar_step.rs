//! Synthetic fixture generator; stdout is only STEP text.
use openrhino_geom::{Plane, Vec3};
use openrhino_nurbs::brep::{body::BrepBody, placement::RigidPlacement};

fn main() {
    let (s, c) = 37_f64.to_radians().sin_cos();
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(12.5, -7.25, 3.),
        x_axis: Vec3::new(c, s, 0.),
        y_axis: Vec3::new(-0.6 * s, 0.6 * c, 0.8),
        normal: Vec3::new(0.8 * s, -0.8 * c, 0.6),
    })
    .unwrap();
    let holes: &[&[[f64; 2]]] = &[
        &[[2., 1.], [4., 1.], [4., 2.], [2., 2.]],
        &[[0.5, 2.5], [1.5, 2.5], [1.5, 3.5], [0.5, 3.5]],
    ];
    let count = match std::env::args().nth(1).as_deref() {
        Some("1") => 1,
        Some("2") => 2,
        _ => panic!("expected opening count: 1 or 2"),
    };
    let wall = BrepBody::create_profile_rings(
        "wall",
        &[[0., 0.], [6., 0.], [6., 4.], [0., 4.]],
        &holes[..count],
        0.2,
        pose,
    )
    .unwrap();
    print!("{}", wall.planar_step_ap214().unwrap());
}
