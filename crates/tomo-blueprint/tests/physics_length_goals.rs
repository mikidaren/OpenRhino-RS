use tomo_blueprint::physics::{solve, PhysicsGoal as G, SolveError, SolveSettings, SolveStatus};
use tomo_geom::Vec3;

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn anchor(i: usize) -> G {
    G::Anchor {
        particle: i,
        target: None,
    }
}
fn limits(a: usize, b: usize, min: Option<f64>, max: Option<f64>, stiffness: f64) -> G {
    G::ClampLength {
        particles: [a, b],
        min_length: min,
        max_length: max,
        stiffness,
    }
}
fn run(points: &[Vec3], goals: &[G]) -> tomo_blueprint::physics::Solution {
    let settings = SolveSettings {
        max_iterations: 1200,
        force_tolerance: 1e-6,
    };
    let s = solve(points, goals, settings).unwrap();
    assert_eq!(s.status, SolveStatus::Equilibrium, "{s:?}");
    assert_eq!(s, solve(points, goals, settings).unwrap());
    s
}

#[test]
fn one_sided_tethers_go_slack_on_the_unconstrained_side() {
    for (start, min, max) in [(1., None, Some(2.)), (3., Some(2.), None)] {
        let points = [p(0., 0., 0.), p(start, 0., 0.)];
        let s = run(&points, &[anchor(0), limits(0, 1, min, max, 10.)]);
        assert_eq!(s.positions, points);
        assert_eq!(s.iterations, 0);
        assert_eq!(s.max_distance_error, 0.);
    }
}

#[test]
fn one_sided_tension_and_compression_retain_their_actual_load_deflection() {
    for (start, min, max, force, x) in [
        (1.5, None, Some(2.), 0.2, 2.02),
        (2.5, Some(2.), None, -0.2, 1.98),
    ] {
        let points = [p(0., 0., 0.), p(start, 0., 0.)];
        let goals = [
            anchor(0),
            limits(0, 1, min, max, 10.),
            G::Load {
                particle: 1,
                force: p(force, 0., 0.),
            },
        ];
        let s = run(&points, &goals);
        assert_eq!(s.positions[0], points[0]);
        assert!((s.positions[1].x - x).abs() < 1e-6);
        assert!((s.max_distance_error - 0.02).abs() < 1e-6);
    }
}

#[test]
fn two_sided_limits_work_above_below_and_inside_the_interval() {
    for (start, expected) in [(1., 2.), (2.5, 2.5), (4., 3.)] {
        let points = [p(1., 2., 3.), p(1. + start, 2., 3.)];
        let s = run(&points, &[anchor(0), limits(0, 1, Some(2.), Some(3.), 5.)]);
        assert!(
            (if start < 2. {
                s.positions[1].distance(points[0]) >= expected - 1e-6
            } else if start > 3. {
                s.positions[1].distance(points[0]) <= expected + 1e-6
            } else {
                s.positions == points
            })
        );
        assert!(s.max_distance_error < 1e-6);
    }
}

#[test]
fn a_tension_only_roof_cable_sags_and_balances_the_applied_force() {
    let points = [p(-3., 0., 4.), p(0., 0., 4.), p(3., 0., 4.)];
    let goals = [
        anchor(0),
        anchor(2),
        limits(0, 1, None, Some(2.), 8.),
        limits(1, 2, None, Some(2.), 8.),
        G::Load {
            particle: 1,
            force: p(0., 0., -2.),
        },
    ];
    let s = run(&points, &goals);
    let q = s.positions[1];
    let len = q.distance(points[0]);
    assert_eq!(s.positions[0], points[0]);
    assert_eq!(s.positions[2], points[2]);
    assert!(q.z > 3.5 && q.z < 3.7);
    assert!((2. * 8. * (len - 2.) * (4. - q.z) / len - 2.).abs() < 1e-6);
}

#[test]
fn oblique_independent_members_equalize_to_a_collective_length_not_a_fixed_target() {
    let d = p(1., 2., 2.) * (1. / 3.);
    let a = p(2., 3., 4.);
    let b = p(6., 5., 3.);
    let points = [a, a + d, b, b + d * 3.];
    let goals = [
        anchor(0),
        anchor(2),
        G::EqualizeLengths {
            edges: vec![[0, 1], [2, 3]],
            stiffness: 3.,
        },
    ];
    let s = run(&points, &goals);
    let la = s.positions[1].distance(a);
    let lb = s.positions[3].distance(b);
    assert_eq!(s.positions[0], a);
    assert_eq!(s.positions[2], b);
    assert!((la - 2.).abs() < 1e-6 && (lb - 2.).abs() < 1e-6);
    assert!(s.positions[1].distance(a + d * 2.) < 1e-6);
    assert!(s.positions[3].distance(b + d * 2.) < 1e-6);
    assert!(s.max_distance_error < 1e-6);
}

#[test]
fn a_shared_vertex_can_equalize_edges_without_discarding_both_gradients() {
    let points = [p(0., 0., 0.), p(1., 0., 0.), p(4., 0., 0.)];
    let s = run(
        &points,
        &[
            anchor(0),
            anchor(2),
            G::EqualizeLengths {
                edges: vec![[0, 1], [1, 2]],
                stiffness: 4.,
            },
        ],
    );
    assert!((s.positions[1].x - 2.).abs() < 1e-6);
}

#[test]
fn reversed_length_limits_are_reported() {
    let points = [p(0., 0., 0.), p(1., 0., 0.)];
    assert_eq!(
        solve(
            &points,
            &[limits(0, 1, Some(3.), Some(2.), 1.)],
            SolveSettings::default()
        ),
        Err(SolveError::InvalidGoal(0))
    );
}

#[test]
fn anchored_reference_member_changes_the_equilibrated_mean() {
    let points = [p(0., 0., 0.), p(1., 0., 0.), p(4., 2., 0.), p(7., 2., 0.)];
    let goals = [
        anchor(0),
        anchor(2),
        anchor(3),
        G::EqualizeLengths {
            edges: vec![[0, 1], [2, 3]],
            stiffness: 3.,
        },
    ];
    let s = run(&points, &goals);
    assert!((s.positions[1].distance(points[0]) - 3.).abs() < 1e-6);
    assert!((s.positions[3].distance(s.positions[2]) - 3.).abs() < 1e-6);
    assert!(s.max_distance_error < 1e-6);
}

#[test]
fn a_tension_only_roof_net_balances_without_compression() {
    let side = 9;
    let mut points = vec![];
    let mut goals = vec![];
    for y in 0..side {
        for x in 0..side {
            let i = y * side + x;
            points.push(p(x as f64, y as f64, 10.));
            if x == 0 || y == 0 || x + 1 == side || y + 1 == side {
                goals.push(anchor(i));
            } else {
                goals.push(G::Load {
                    particle: i,
                    force: p(0., 0., -0.15),
                });
            }
            if x > 0 {
                goals.push(limits(i - 1, i, None, Some(0.8), 12.));
            }
            if y > 0 {
                goals.push(limits(i - side, i, None, Some(0.8), 12.));
            }
        }
    }
    let s = run(&points, &goals);
    let c = s.positions[40];
    assert!(c.z < 9.8 && c.z > 9.);
    assert!((c.x - 4.).abs() < 1e-6 && (c.y - 4.).abs() < 1e-6);
    for g in &goals {
        if let G::Anchor { particle, .. } = g {
            assert_eq!(s.positions[*particle], points[*particle]);
        }
    }
    println!("81-particle, {}-goal cable net: {} iterations, force {:.12}, distance residual {:.12}, center z {:.9}",goals.len(),s.iterations,s.max_free_force,s.max_distance_error,c.z);
}
