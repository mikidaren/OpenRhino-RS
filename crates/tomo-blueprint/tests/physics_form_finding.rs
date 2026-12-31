use std::f64::consts::FRAC_PI_2;
use tomo_blueprint::physics::{solve, PhysicsGoal as Goal, SolveError, SolveSettings, SolveStatus};
use tomo_geom::Vec3;

fn point(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn anchored(particle: usize) -> Goal {
    Goal::Anchor {
        particle,
        target: None,
    }
}

fn spring(a: usize, b: usize, rest: Option<f64>, stiffness: f64) -> Goal {
    Goal::Spring {
        particles: [a, b],
        rest_length: rest,
        stiffness,
    }
}

#[test]
fn a_tensioned_cable_sags_under_load_and_balances_free_force() {
    let points = [point(-3., 0., 4.), point(0., 0., 4.), point(3., 0., 4.)];
    let goals = [
        anchored(0),
        anchored(2),
        spring(0, 1, Some(2.), 8.),
        spring(1, 2, Some(2.), 8.),
        Goal::Load {
            particle: 1,
            force: point(0., 0., -2.),
        },
    ];
    let solved = solve(&points, &goals, SolveSettings::default()).unwrap();
    assert_eq!(solved.status, SolveStatus::Equilibrium);
    let [left, mid, right]: [Vec3; 3] = solved.positions.clone().try_into().unwrap();
    assert_eq!((left, right), (points[0], points[2]));
    assert_eq!((mid.x, mid.y), (0., 0.));
    assert!(mid.z < 3.7 && mid.z > 3.5, "{mid:?}");
    let span = mid.distance(left);
    let upward = 2.0 * 8.0 * (span - 2.) * (4. - mid.z) / span;
    assert!((upward - 2.).abs() < 1e-6, "vertical force {upward}");
    assert!(
        solved.max_distance_error > 1.,
        "spring strain is not a convergence failure"
    );
    assert_eq!(
        solved,
        solve(&points, &goals, SolveSettings::default()).unwrap()
    );
}

#[test]
fn a_pre_tensioned_roof_net_keeps_its_perimeter_and_forms_a_sagging_preview() {
    let side = 9;
    let mut points = Vec::new();
    let mut goals = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            points.push(point(x as f64, y as f64, 10.));
            if x == 0 || y == 0 || x + 1 == side || y + 1 == side {
                goals.push(anchored(i));
            } else {
                goals.push(Goal::Load {
                    particle: i,
                    force: point(0., 0., -0.15),
                });
            }
            if x > 0 {
                goals.push(spring(i - 1, i, Some(0.8), 12.));
            }
            if y > 0 {
                goals.push(spring(i - side, i, Some(0.8), 12.));
            }
        }
    }
    let settings = SolveSettings {
        max_iterations: 1200,
        force_tolerance: 1e-6,
    };
    let solved = solve(&points, &goals, settings).unwrap();
    assert_eq!(solved.status, SolveStatus::Equilibrium, "{solved:?}");
    for goal in &goals {
        if let Goal::Anchor { particle, .. } = goal {
            assert_eq!(solved.positions[*particle], points[*particle]);
        }
    }
    let centre = solved.positions[40];
    assert!(centre.z < 9.8 && centre.z > 9.0, "{centre:?}");
    assert!((centre.x - 4.).abs() < 1e-6 && (centre.y - 4.).abs() < 1e-6);
    for (i, p) in solved.positions.into_iter().enumerate() {
        assert!(p.distance(points[i]) < 1.0);
    }
}

#[test]
fn anchor_target_and_springs_share_indices_with_angle_goals() {
    let points = [point(2., 0., 0.), point(0., 0., 0.), point(1., 1., 0.)];
    let goals = [
        Goal::Anchor {
            particle: 0,
            target: Some(point(3., 0., 0.)),
        },
        anchored(1),
        spring(1, 2, None, 2.),
        Goal::Angle {
            particles: [0, 1, 2],
            rest_radians: Some(FRAC_PI_2),
            stiffness: 3.,
        },
    ];
    let solved = solve(&points, &goals, SolveSettings::default()).unwrap();
    assert_eq!(solved.status, SolveStatus::Equilibrium);
    assert_eq!(solved.positions[0], point(3., 0., 0.));
    assert!(solved.positions[2].distance(point(0., 2_f64.sqrt(), 0.)) < 1e-6);
    assert!(solved.max_angle_error < 1e-6);
}

#[test]
fn a_warped_panel_flattens_without_a_global_plane_or_translation() {
    let points = [
        point(1., 1., 1.),
        point(3., 1., 2.),
        point(3., 3., 3.4),
        point(1., 3., 2.),
    ];
    let goals = [Goal::Planarize {
        particles: vec![0, 1, 2, 3],
        stiffness: 2.,
    }];
    let solved = solve(&points, &goals, SolveSettings::default()).unwrap();
    assert_eq!(solved.status, SolveStatus::Equilibrium);
    let p = &solved.positions;
    let normal = (p[1] - p[0]).cross(p[3] - p[0]).normalize();
    assert!((p[2] - p[0]).dot(normal).abs() < 1e-6);
    assert!(p[2].distance(points[2]) > 0.01);
    let sum = |vs: &[Vec3]| vs.iter().fold(Vec3::zero(), |a, b| a + *b);
    assert!(sum(&points).distance(sum(p)) < 1e-9);
}

#[test]
fn conflicting_anchor_targets_do_not_silently_overwrite_each_other() {
    let points = [point(0., 0., 0.)];
    let goals = [
        anchored(0),
        Goal::Anchor {
            particle: 0,
            target: Some(point(0., 0., 1.)),
        },
    ];
    assert_eq!(
        solve(&points, &goals, SolveSettings::default()),
        Err(SolveError::ConflictingAnchors(0))
    );
}

#[test]
fn constrained_pinned_points_can_be_in_equilibrium_with_a_nonzero_goal_error() {
    let points = [point(0., 0., 0.), point(3., 0., 0.)];
    let goals = [anchored(0), anchored(1), spring(0, 1, Some(2.), 8.)];
    let solved = solve(&points, &goals, SolveSettings::default()).unwrap();
    assert_eq!(solved.status, SolveStatus::Equilibrium);
    assert_eq!(solved.positions, points);
    assert_eq!(solved.max_free_force, 0.);
    assert_eq!(solved.max_distance_error, 1.);
}

#[test]
fn iteration_limit_reports_a_finite_intermediate_preview() {
    let points = [point(0., 0., 0.), point(1., 0., 0.)];
    let goals = [
        anchored(0),
        spring(0, 1, Some(1.), 5.),
        Goal::Load {
            particle: 1,
            force: point(0., 0., -1.),
        },
    ];
    let solved = solve(
        &points,
        &goals,
        SolveSettings {
            max_iterations: 1,
            force_tolerance: 1e-10,
        },
    )
    .unwrap();
    assert_eq!(solved.status, SolveStatus::IterationLimit);
    assert_eq!(solved.iterations, 1);
    assert_eq!(solved.positions[0], points[0]);
    assert!(solved.positions[1].z < 0. && solved.max_free_force.is_finite());
}

#[test]
fn a_long_unprestressed_roof_ring_finds_equilibrium_without_relaxing_tolerance() {
    let count = 16;
    let points: Vec<_> = (0..count)
        .map(|i| {
            let t = i as f64 * std::f64::consts::TAU / count as f64;
            point(43.32 * t.cos(), 30.78 * t.sin(), 50.)
        })
        .collect();
    let mut goals = Vec::new();
    for i in 0..count {
        if i % 4 == 0 {
            goals.push(anchored(i));
        } else {
            goals.push(Goal::Load {
                particle: i,
                force: point(0., 0., -0.25),
            });
        }
        goals.push(spring(i, (i + 1) % count, None, 12.));
    }
    let solved = solve(
        &points,
        &goals,
        SolveSettings {
            max_iterations: 1200,
            force_tolerance: 1e-6,
        },
    )
    .unwrap();
    assert_eq!(
        solved.status,
        SolveStatus::Equilibrium,
        "{}",
        solved.max_free_force
    );
    assert!(solved.max_free_force <= 1e-6);
    for i in (0..count).step_by(4) {
        assert_eq!(solved.positions[i], points[i]);
    }
    let z = solved
        .positions
        .iter()
        .map(|p| p.z)
        .reduce(f64::min)
        .unwrap();
    assert!(z > 39. && z < 40., "roof ring sag: {z}");
}
