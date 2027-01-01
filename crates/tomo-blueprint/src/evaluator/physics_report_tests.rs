//! Exercise actual evaluator demands, not fabricated metric cache rows.

use super::*;
use crate::graph::{BlueprintGraph, NodeInstance, Wire};
use crate::physics::{solve, PhysicsGoal, SolveSettings, SolveStatus};
use tomo_geom::Vec3;

fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        label: None,
        params: params.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
    }
}

fn wire(a: &str, from: &str, b: &str, to: &str) -> Wire {
    Wire {
        id: format!("{a}:{from}-{b}:{to}"),
        from_node: a.into(), from_pin: from.into(),
        to_node: b.into(), to_pin: to.into(),
    }
}

fn graph(points: Vec<Vec3>, goals: Vec<PhysicsGoal>, max_iterations: i64) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Form-finding receipt witness".into(),
        description: String::new(),
        nodes: vec![
            node("solver", "physics.solve", &[
                ("points", PinValue::Vec3List(points)),
                ("goals", PinValue::PhysicsGoals(goals)),
                ("max_iterations", PinValue::Int(max_iterations)),
            ]),
            // This second entry is unrelated and must not appear in a
            // receipt merely because the catalog declares solver outputs.
            node("unused", "physics.solve", &[]),
            node("curve","list.polyline_from_points",&[]),
        ],
        wires: vec![wire("solver","points","curve","points")],
    }
}

fn compare(report: &PhysicsSolverReport, expected: &crate::physics::Solution) {
    assert_eq!(report.node, "solver");
    let status = match expected.status {
        SolveStatus::Equilibrium => PhysicsSolverReportStatus::Equilibrium,
        SolveStatus::IterationLimit => PhysicsSolverReportStatus::IterationLimit,
        SolveStatus::Stalled => PhysicsSolverReportStatus::Stalled,
    };
    assert_eq!(report.status,status);
    let m=report.metrics.as_ref().expect("successful solve metrics");
    assert_eq!(m.iterations,expected.iterations as u64);
    assert_eq!(m.particle_count,expected.positions.len());
    assert_eq!(m.max_free_force,expected.max_free_force);
    assert_eq!(m.max_distance_error,expected.max_distance_error);
    assert_eq!(m.max_angle_error,expected.max_angle_error);
    assert_eq!(m.max_penetration,expected.max_penetration);
}

#[test]
fn cable_shape_and_solver_receipt_come_from_the_same_demand_at_both_iteration_budgets() {
    let points=vec![p(-3.,0.,4.),p(0.,0.,4.),p(3.,0.,4.)];
    let goals=vec![
        PhysicsGoal::Anchor{particle:0,target:None},
        PhysicsGoal::Anchor{particle:2,target:None},
        PhysicsGoal::Spring{particles:[0,1],rest_length:Some(2.),stiffness:8.},
        PhysicsGoal::Spring{particles:[1,2],rest_length:Some(2.),stiffness:8.},
        PhysicsGoal::Load{particle:1,force:p(0.,0.,-2.)},
    ];
    for iterations in [0,1,1200] {
        let g=graph(points.clone(),goals.clone(),iterations);
        let mut evaluator=Evaluator::new(&g);
        assert!(evaluator.physics_solver_reports(0).is_empty());
        let PinValue::Curve(curve)=evaluator.evaluate_output("curve","curve") else {panic!("curve missing");};
        let expected=solve(&points,&goals,SolveSettings{max_iterations:iterations as usize,force_tolerance:1e-6}).unwrap();
        if iterations<2 {
            assert_eq!(expected.status,SolveStatus::IterationLimit);
            assert!(expected.max_free_force>1e-6);
        } else {
            assert_eq!(expected.status,SolveStatus::Equilibrium);
            assert!(expected.positions[1].z<4.);
            assert!(expected.max_distance_error>0.); // elastic, not exact rest length
        }
        assert_eq!(curve.points,expected.positions);
        let timing_count=evaluator.timings.len();
        let reports=evaluator.physics_solver_reports(0);
        assert_eq!(reports.len(),1);
        compare(&reports[0],&expected);
        assert_eq!(reports,evaluator.physics_solver_reports(0));
        assert_eq!(timing_count,evaluator.timings.len(),"inspecting a report did not evaluate anything");
        evaluator.cache.clear();
        assert!(evaluator.physics_solver_reports(evaluator.diagnostics.len()).is_empty());
    }
}

#[test]
fn loaded_soft_contact_reports_real_nonzero_penetration_at_equilibrium() {
    let points=vec![p(0.,0.,0.),p(1.,0.,0.)];
    let goals=vec![
        PhysicsGoal::Anchor{particle:0,target:None},
        PhysicsGoal::SphereCollision{particles:vec![0,1],radii:vec![0.5],stiffness:10.},
        PhysicsGoal::Load{particle:1,force:p(-0.1,0.,0.)},
    ];
    let g=graph(points.clone(),goals.clone(),1200);
    let mut evaluator=Evaluator::new(&g);
    let PinValue::Vec3List(solved)=evaluator.evaluate_output("solver","points") else {panic!("points missing");};
    let report=evaluator.physics_solver_reports(0).pop().unwrap();
    let expected=solve(&points,&goals,SolveSettings{max_iterations:1200,force_tolerance:1e-6}).unwrap();
    compare(&report,&expected);
    assert_eq!(report.status,PhysicsSolverReportStatus::Equilibrium);
    assert_eq!(solved,expected.positions);
    let gap=1.-solved[0].distance(solved[1]);
    assert!((gap-0.01).abs()<1e-6);
    assert!((report.metrics.unwrap().max_penetration-gap).abs()<1e-12);
}

#[test]
fn failed_solver_has_no_metrics_and_prior_diagnostics_do_not_emit_stale_reports() {
    let g=graph(vec![p(0.,0.,0.)],vec![PhysicsGoal::Anchor{particle:10,target:None}],20);
    let mut evaluator=Evaluator::new(&g);
    let diagnostic_start=evaluator.diagnostics.len();
    let PinValue::Vec3List(points)=evaluator.evaluate_output("solver","points") else {panic!("missing points");};
    assert!(points.is_empty());
    let reports=evaluator.physics_solver_reports(diagnostic_start);
    assert_eq!(reports.len(),1);
    assert_eq!(reports[0].status,PhysicsSolverReportStatus::Invalid);
    assert!(reports[0].metrics.is_none());
    let json=serde_json::to_value(&reports[0]).unwrap();
    assert_eq!(json,serde_json::json!({"node":"solver","status":"invalid"}));
    // Exact resolution discards invalid outputs before returning its error,
    // so a directly attributed diagnostic is sufficient in that demand.
    evaluator.cache.clear();
    assert_eq!(reports,evaluator.physics_solver_reports(diagnostic_start));
    assert!(evaluator.physics_solver_reports(evaluator.diagnostics.len()).is_empty());
}
