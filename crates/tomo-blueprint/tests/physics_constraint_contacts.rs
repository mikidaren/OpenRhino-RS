use std::f64::consts::{FRAC_PI_2, FRAC_PI_3};
use tomo_blueprint::physics::{solve, PhysicsGoal as Goal, SolveSettings, SolveStatus};
use tomo_geom::Vec3;

fn point(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn anchor(particle: usize) -> Goal {
    Goal::Anchor {
        particle,
        target: None,
    }
}

fn spring(a: usize, b: usize) -> Goal {
    Goal::Spring {
        particles: [a, b],
        rest_length: None,
        stiffness: 8.,
    }
}

#[test]
fn points_slide_orthogonally_to_an_authored_oblique_plane() {
    let p = [point(3., 4., 7.), point(-3., 8., 0.)];
    let origin = point(2., 3., 4.);
    let normal = point(1., -2., 3.);
    let goals = [Goal::OnPlane {
        particles: vec![0, 1],
        origin,
        normal,
        stiffness: 4.,
    }];
    let answer = solve(&p, &goals, SolveSettings::default()).unwrap();
    assert_eq!(answer.status, SolveStatus::Equilibrium);
    for (old, new) in p.into_iter().zip(answer.positions) {
        let expected = old - normal * ((old - origin).dot(normal) / normal.dot(normal));
        assert!(new.distance(expected) < 1e-6, "{new:?} vs {expected:?}");
    }
}

#[test]
fn separate_braces_can_be_parallel_or_perpendicular_without_sharing_an_endpoint() {
    let p = [
        point(0., 0., 0.),
        point(1., 0., 0.),
        point(4., 2., 0.),
        point(5., 3., 1.),
    ];
    for rest in [0., FRAC_PI_2] {
        let goals = [
            anchor(0),
            anchor(1),
            anchor(2),
            spring(2, 3),
            Goal::DirectionAngle {
                particles: [0, 1, 2, 3],
                rest_radians: Some(rest),
                stiffness: 3.,
            },
        ];
        let answer = solve(&p, &goals, SolveSettings::default()).unwrap();
        assert_eq!(answer.status, SolveStatus::Equilibrium, "{answer:?}");
        assert_eq!(answer.positions[..3], p[..3]);
        let line = answer.positions[3] - p[2];
        assert!((line.length() - p[3].distance(p[2])).abs() < 1e-6);
        assert!((line.normalize().x - rest.cos()).abs() < 1e-6);
        assert!(answer.max_angle_error < 1e-6);
    }
}

#[test]
fn signed_fold_rotates_one_panel_around_the_shared_edge_without_stretching() {
    let p = [
        point(0., 0., 0.),
        point(2., 0., 0.),
        point(0., 1., 0.),
        point(0., -1., 0.),
    ];
    for rest in [-FRAC_PI_3, FRAC_PI_3] {
        let goals = [
            anchor(0),
            anchor(1),
            anchor(2),
            spring(0, 3),
            spring(1, 3),
            Goal::Hinge {
                particles: [0, 1, 2, 3],
                rest_radians: Some(rest),
                stiffness: 2.,
            },
        ];
        let answer = solve(&p, &goals, SolveSettings::default()).unwrap();
        assert_eq!(answer.status, SolveStatus::Equilibrium, "{answer:?}");
        assert_eq!(answer.positions[..3], p[..3]);
        assert!(
            answer.positions[3].distance(point(0., -rest.cos(), -rest.sin())) < 1e-6,
            "{:?}",
            answer.positions[3]
        );
        assert!(answer.max_angle_error < 1e-6);
    }
}

#[test]
fn unlike_sphere_radii_separate_across_bucket_boundaries() {
    // Different radii (0.4/1.2), different cells: the 0.45m interaction
    // crosses the 2.4m bucket seam. The unrelated left anchor stays fixed.
    let p = [point(0., 0., 0.), point(2.2, 0., 0.), point(3.35, 0., 0.)];
    let goals = [
        anchor(0),
        anchor(1),
        Goal::SphereCollision {
            particles: vec![0, 1, 2],
            radii: vec![0.3, 0.4, 1.2],
            stiffness: 10.,
        },
    ];
    let answer = solve(&p, &goals, SolveSettings::default()).unwrap();
    assert_eq!(answer.status, SolveStatus::Equilibrium);
    assert_eq!(answer.positions[..2], p[..2]);
    assert!(answer.positions[2].distance(p[1]) >= 1.6 - 1e-6);
    assert!(answer.max_penetration < 1e-6);
    assert_eq!(answer, solve(&p, &goals, SolveSettings::default()).unwrap());
}

#[test]
fn a_loaded_soft_contact_reports_its_remaining_penetration() {
    let p = [point(0., 0., 0.), point(1.9, 0., 0.)];
    let goals = [
        anchor(0),
        Goal::Load {
            particle: 1,
            force: point(-0.1, 0., 0.),
        },
        Goal::SphereCollision {
            particles: vec![0, 1],
            radii: vec![1.],
            stiffness: 10.,
        },
    ];
    let answer = solve(&p, &goals, SolveSettings::default()).unwrap();
    assert_eq!(answer.status, SolveStatus::Equilibrium);
    assert!((answer.positions[1].x - 1.99).abs() < 1e-6);
    assert!((answer.max_penetration - 0.01).abs() < 1e-6);
    assert!(answer.max_free_force < 1e-6);
}

#[test]
fn a_sparse_ten_thousand_particle_layout_has_no_false_contacts() {
    let p: Vec<_> = (0..10_000)
        .map(|i| point((i % 100) as f64, (i / 100) as f64, 0.))
        .collect();
    let goals = [Goal::SphereCollision {
        particles: (0..p.len()).collect(),
        radii: vec![0.4],
        stiffness: 5.,
    }];
    let answer = solve(&p, &goals, SolveSettings::default()).unwrap();
    assert_eq!(answer.status, SolveStatus::Equilibrium);
    assert_eq!(answer.positions, p);
    assert_eq!(answer.max_penetration, 0.);
}
