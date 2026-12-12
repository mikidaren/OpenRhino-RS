//! A blueprint graph: node instances plus typed wires between pins.

use std::collections::HashMap;

use openrhino_geom::{Curve, TriMesh};
use openrhino_nurbs::{BrepSolid, NurbsCurve};
use serde::{Deserialize, Serialize};

use crate::types::PinValue;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeInstance {
    pub id: String,
    pub kind: String,
    pub position: [f64; 2],
    pub params: HashMap<String, PinValue>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wire {
    pub id: String,
    pub from_node: String,
    pub from_pin: String,
    pub to_node: String,
    pub to_pin: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlueprintGraph {
    pub version: String,
    pub name: String,
    pub description: String,
    pub nodes: Vec<NodeInstance>,
    pub wires: Vec<Wire>,
}

impl BlueprintGraph {
    pub fn node(&self, id: &str) -> Option<&NodeInstance> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalDiagnostic {
    #[serde(default)]
    pub node_id: Option<String>,
    pub severity: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeTiming {
    pub node_id: String,
    pub duration_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluationResult {
    pub meshes: Vec<TriMesh>,
    pub curves: Vec<Curve>,
    pub diagnostics: Vec<EvalDiagnostic>,
    pub timings: Vec<NodeTiming>,
    pub total_duration_ms: f64,
    /// Legacy field retained for serialized-result compatibility. The
    /// retired `freecad.sync` node is now a no-op passthrough, so this
    /// is always `false` and no sync is ever requested.
    #[serde(default)]
    pub freecad_sync_requested: bool,
    #[serde(default)]
    pub step_export_path: Option<String>,
    /// Exact B-Rep solids produced by `output.nurbs_brep` / viewport
    /// passthrough; the meshes in `meshes` are their tessellations.
    #[serde(default)]
    pub nurbs_solids: Vec<BrepSolid>,
    /// Exact NURBS curves produced by NURBS-aware outputs.
    #[serde(default)]
    pub nurbs_curves: Vec<NurbsCurve>,
}

/// `BrepSolid` carries no `PartialEq` upstream, so equality compares
/// the exact geometry field-wise (see [`crate::types::brep_solid_eq`]).
impl PartialEq for EvaluationResult {
    fn eq(&self, other: &Self) -> bool {
        self.meshes == other.meshes
            && self.curves == other.curves
            && self.diagnostics == other.diagnostics
            && self.timings == other.timings
            && self.total_duration_ms == other.total_duration_ms
            && self.freecad_sync_requested == other.freecad_sync_requested
            && self.step_export_path == other.step_export_path
            && self.nurbs_solids.len() == other.nurbs_solids.len()
            && self
                .nurbs_solids
                .iter()
                .zip(other.nurbs_solids.iter())
                .all(|(a, b)| crate::types::brep_solid_eq(a, b))
            && self.nurbs_curves == other.nurbs_curves
    }
}
