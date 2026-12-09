//! A blueprint graph: node instances plus typed wires between pins.

use std::collections::HashMap;

use openrhino_geom::{Curve, TriMesh};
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvaluationResult {
    pub meshes: Vec<TriMesh>,
    pub curves: Vec<Curve>,
    pub diagnostics: Vec<EvalDiagnostic>,
    pub timings: Vec<NodeTiming>,
    pub total_duration_ms: f64,
    pub freecad_sync_requested: bool,
    #[serde(default)]
    pub step_export_path: Option<String>,
}
