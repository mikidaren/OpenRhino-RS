//! Read-only form-finding receipts from the evaluator's current output cache.
//! This module intentionally does not request evaluation, reconstruct forces,
//! or modify cached points. It reports the values produced by the same solve.

use super::Evaluator;
use crate::types::PinValue;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhysicsSolverReportStatus {
    Equilibrium,
    IterationLimit,
    Stalled,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicsSolverMetrics {
    pub iterations: u64,
    pub particle_count: usize,
    pub max_free_force: f64,
    pub max_distance_error: f64,
    pub max_angle_error: f64,
    pub max_penetration: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicsSolverReport {
    pub node: String,
    pub status: PhysicsSolverReportStatus,
    /// Invalid evaluations have no numeric receipt, rather than fabricated
    /// zero residuals or an old successful report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<PhysicsSolverMetrics>,
}

impl Evaluator<'_> {
    /// Snapshot only solvers evaluated (or explicitly diagnosed) during the
    /// present demand. For per-output native preview, call this before the
    /// output cache is cleared and pass the diagnostic length captured before
    /// evaluation. Repeated downstream requests may deduplicate by node ID.
    pub(crate) fn physics_solver_reports(&self, diagnostics_since: usize) -> Vec<PhysicsSolverReport> {
        let mut reports = BTreeMap::new();
        let is_solver = |id: &str| self.nodes.get(id).is_some_and(|n| n.kind == "physics.solve");
        for ((node, pin), value) in &self.cache {
            if pin != "status" || !is_solver(node) {
                continue;
            }
            let PinValue::String(status) = value else { continue };
            let status = match status.as_str() {
                "equilibrium" => PhysicsSolverReportStatus::Equilibrium,
                "iteration_limit" => PhysicsSolverReportStatus::IterationLimit,
                "stalled" => PhysicsSolverReportStatus::Stalled,
                "invalid" => PhysicsSolverReportStatus::Invalid,
                _ => continue,
            };
            let metrics = if status == PhysicsSolverReportStatus::Invalid {
                None
            } else {
                let Some(metrics) = self.physics_solver_metrics(node) else { continue };
                Some(metrics)
            };
            reports.insert(node.clone(), PhysicsSolverReport { node: node.clone(), status, metrics });
        }
        // Exact numeric resolution returns on an error before caching the
        // solver's invalid outputs. Keep a directly diagnosed solver visible,
        // but do not attribute errors on an unrelated upstream node to a solve
        // that was never reached.
        for d in self.diagnostics.get(diagnostics_since..).unwrap_or_default() {
            if d.severity != "error" { continue; }
            if let Some(node) = d.node_id.as_ref().filter(|node| is_solver(node)) {
                reports.insert(node.clone(), PhysicsSolverReport {
                    node: node.clone(), status: PhysicsSolverReportStatus::Invalid, metrics: None,
                });
            }
        }
        reports.into_values().collect()
    }

    fn physics_solver_metrics(&self, node: &str) -> Option<PhysicsSolverMetrics> {
        let value = |pin: &str| self.cache.get(&(node.to_owned(), pin.to_owned()));
        let PinValue::Vec3List(points) = value("points")? else { return None };
        let PinValue::Int(iterations) = value("iterations")? else { return None };
        let iterations = u64::try_from(*iterations).ok()?;
        let residual = |pin| match value(pin)? {
            PinValue::Float(v) if v.is_finite() && *v >= 0. => Some(*v),
            _ => None,
        };
        Some(PhysicsSolverMetrics {
            iterations,
            particle_count: points.len(),
            max_free_force: residual("max_free_force")?,
            max_distance_error: residual("max_distance_error")?,
            max_angle_error: residual("max_angle_error")?,
            max_penetration: residual("max_penetration")?,
        })
    }
}

#[cfg(test)]
#[path = "physics_report_tests.rs"]
mod tests;
