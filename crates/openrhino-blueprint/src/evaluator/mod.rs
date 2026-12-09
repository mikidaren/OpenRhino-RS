//! Graph evaluator: exec pins drive construction order, pure nodes are
//! evaluated lazily on demand (UE Blueprint "pure function" style) with
//! memoization.

mod curves;
mod lists;
mod math;
mod nurbs_subd;
mod panel_arch;
mod solids;
mod transforms;

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use openrhino_geom::{Curve, CurveKind, Plane, TriMesh, Vec3};
#[cfg(test)]
use openrhino_geom::make_box;

use crate::catalog::node_catalog;
use crate::graph::{
    BlueprintGraph, EvalDiagnostic, EvaluationResult, NodeInstance, NodeTiming,
};
use crate::types::{NodeSpec, PinDef, PinType, PinValue};

const MAX_EXEC_STEPS: usize = 256;

pub(super) fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

pub(super) fn positive_or(v: f64, fallback: f64) -> f64 {
    let v = finite_or(v, fallback);
    if v > 0.0 {
        v
    } else {
        fallback
    }
}

pub(super) fn clamp_usize(v: i64, min: usize, max: usize) -> usize {
    v.clamp(min as i64, max as i64) as usize
}

pub(super) fn clamp_u8(v: i64) -> u8 {
    v.clamp(0, 255) as u8
}

pub(super) fn empty_curve() -> Curve {
    Curve {
        points: Vec::new(),
        closed: false,
        kind: CurveKind::Polyline,
    }
}

fn empty_mesh() -> TriMesh {
    TriMesh::new("")
}

pub(super) fn plane_at(center: Vec3) -> Plane {
    Plane::from_origin_normal(center, Vec3::unit_z())
}

pub(super) fn merge_two(a: TriMesh, b: TriMesh) -> TriMesh {
    if a.positions.is_empty() {
        return b;
    }
    if b.positions.is_empty() {
        return a;
    }
    let offset = a.positions.len() as u32;
    let mut result = a;
    result.positions.extend(b.positions.iter().copied());
    result.normals.extend(b.normals.iter().copied());
    result.indices.extend(b.indices.iter().map(|i| i + offset));
    result.edges.extend(b.edges.iter().copied());
    result
}

fn find_pin<'a>(spec: &'a NodeSpec, pin_id: &str, input: bool) -> Option<&'a PinDef> {
    if input {
        spec.inputs.iter().find(|p| p.id == pin_id)
    } else {
        spec.outputs.iter().find(|p| p.id == pin_id)
    }
}

fn default_for_pin_type(pin_type: PinType) -> PinValue {
    match pin_type {
        PinType::Exec => PinValue::Exec,
        PinType::Float => PinValue::Float(0.0),
        PinType::Int => PinValue::Int(0),
        PinType::Bool => PinValue::Bool(false),
        PinType::String => PinValue::String(String::new()),
        PinType::Vec3 => PinValue::Vec3(Vec3::zero()),
        PinType::Plane => PinValue::Plane(Plane::xy()),
        PinType::Curve => PinValue::Curve(empty_curve()),
        PinType::Geometry => PinValue::Geometry(empty_mesh()),
        PinType::FloatList => PinValue::FloatList(Vec::new()),
        PinType::Vec3List => PinValue::Vec3List(Vec::new()),
        PinType::CurveList => PinValue::CurveList(Vec::new()),
        PinType::GeometryList => PinValue::GeometryList(Vec::new()),
    }
}

fn default_for_pin(spec: &NodeSpec, pin_id: &str, input: bool) -> PinValue {
    match find_pin(spec, pin_id, input) {
        Some(pin) => pin
            .default_value
            .clone()
            .unwrap_or_else(|| default_for_pin_type(pin.pin_type)),
        None => PinValue::Float(0.0),
    }
}

fn default_outputs(spec: &NodeSpec) -> Vec<(String, PinValue)> {
    spec.outputs
        .iter()
        .map(|pin| {
            let value = pin
                .default_value
                .clone()
                .unwrap_or_else(|| default_for_pin_type(pin.pin_type));
            (pin.id.clone(), value)
        })
        .collect()
}

struct Evaluator<'a> {
    graph: &'a BlueprintGraph,
    catalog: HashMap<String, NodeSpec>,
    nodes: HashMap<String, NodeInstance>,
    incoming: HashMap<(String, String), (String, String)>,
    outgoing: HashMap<(String, String), Vec<String>>,
    cache: HashMap<(String, String), PinValue>,
    visiting: HashSet<String>,
    diagnostics: Vec<EvalDiagnostic>,
    timings: Vec<NodeTiming>,
    meshes: Vec<TriMesh>,
    curves: Vec<Curve>,
    exec_steps: usize,
    exec_limit_reported: bool,
    freecad_sync_requested: bool,
    step_export_path: Option<String>,
}

impl<'a> Evaluator<'a> {
    fn new(graph: &'a BlueprintGraph) -> Self {
        let catalog: HashMap<String, NodeSpec> = node_catalog()
            .into_iter()
            .map(|s| (s.kind.clone(), s))
            .collect();
        let mut nodes: HashMap<String, NodeInstance> = HashMap::new();
        for node in &graph.nodes {
            nodes.insert(node.id.clone(), node.clone());
        }
        let mut incoming: HashMap<(String, String), (String, String)> = HashMap::new();
        let mut outgoing: HashMap<(String, String), Vec<String>> = HashMap::new();
        for wire in &graph.wires {
            incoming
                .entry((wire.to_node.clone(), wire.to_pin.clone()))
                .or_insert_with(|| (wire.from_node.clone(), wire.from_pin.clone()));
            outgoing
                .entry((wire.from_node.clone(), wire.from_pin.clone()))
                .or_default()
                .push(wire.to_node.clone());
        }
        Evaluator {
            graph,
            catalog,
            nodes,
            incoming,
            outgoing,
            cache: HashMap::new(),
            visiting: HashSet::new(),
            diagnostics: Vec::new(),
            timings: Vec::new(),
            meshes: Vec::new(),
            curves: Vec::new(),
            exec_steps: 0,
            exec_limit_reported: false,
            freecad_sync_requested: false,
            step_export_path: None,
        }
    }

    fn diagnose(&mut self, node_id: Option<&str>, severity: &str, message: String) {
        self.diagnostics.push(EvalDiagnostic {
            node_id: node_id.map(|s| s.to_string()),
            severity: severity.to_string(),
            message,
        });
    }

    fn node_clone(&self, node_id: &str) -> Option<NodeInstance> {
        self.nodes.get(node_id).cloned()
    }

    fn spec_clone(&self, kind: &str) -> Option<NodeSpec> {
        self.catalog.get(kind).cloned()
    }

    /// Resolve an input pin: wired upstream value first, then the node's
    /// `params`, then the pin's catalog default, then a type default.
    fn resolve_input(&mut self, node: &NodeInstance, pin_id: &str) -> PinValue {
        let key = (node.id.clone(), pin_id.to_string());
        if let Some((from_node, from_pin)) = self.incoming.get(&key).cloned() {
            return self.evaluate_output(&from_node, &from_pin);
        }
        if let Some(value) = node.params.get(pin_id) {
            return value.clone();
        }
        match self.spec_clone(&node.kind) {
            Some(spec) => default_for_pin(&spec, pin_id, true),
            None => PinValue::Float(0.0),
        }
    }

    fn in_f64(&mut self, node: &NodeInstance, pin_id: &str) -> f64 {
        self.resolve_input(node, pin_id).as_f64().unwrap_or(0.0)
    }

    fn in_i64(&mut self, node: &NodeInstance, pin_id: &str) -> i64 {
        self.resolve_input(node, pin_id).as_i64().unwrap_or(0)
    }

    fn in_bool(&mut self, node: &NodeInstance, pin_id: &str) -> bool {
        self.resolve_input(node, pin_id).as_bool().unwrap_or(false)
    }

    fn in_string(&mut self, node: &NodeInstance, pin_id: &str) -> String {
        self.resolve_input(node, pin_id)
            .as_str()
            .map(|s| s.to_string())
            .unwrap_or_default()
    }

    fn in_vec3(&mut self, node: &NodeInstance, pin_id: &str) -> Vec3 {
        self.resolve_input(node, pin_id)
            .as_vec3()
            .unwrap_or_else(Vec3::zero)
    }

    fn in_plane(&mut self, node: &NodeInstance, pin_id: &str) -> Plane {
        self.resolve_input(node, pin_id)
            .as_plane()
            .copied()
            .unwrap_or_else(Plane::xy)
    }

    fn in_curve(&mut self, node: &NodeInstance, pin_id: &str) -> Curve {
        match self.resolve_input(node, pin_id) {
            PinValue::Curve(c) => c,
            PinValue::CurveList(mut list) => {
                if list.is_empty() {
                    empty_curve()
                } else {
                    list.remove(0)
                }
            }
            _ => empty_curve(),
        }
    }

    fn in_geometry(&mut self, node: &NodeInstance, pin_id: &str) -> TriMesh {
        match self.resolve_input(node, pin_id) {
            PinValue::Geometry(m) => m,
            PinValue::GeometryList(list) => list
                .into_iter()
                .fold(empty_mesh(), |acc, m| merge_two(acc, m)),
            _ => empty_mesh(),
        }
    }

    /// Lazily evaluate one output pin of a (pure) node, memoized per
    /// `(node_id, pin_id)`. Computing a node fills all of its outputs.
    fn evaluate_output(&mut self, node_id: &str, pin_id: &str) -> PinValue {
        let key = (node_id.to_string(), pin_id.to_string());
        if let Some(value) = self.cache.get(&key) {
            return value.clone();
        }
        let node = match self.node_clone(node_id) {
            Some(n) => n,
            None => {
                self.diagnose(
                    Some(node_id),
                    "error",
                    format!("Wire references missing node '{node_id}'."),
                );
                return PinValue::Float(0.0);
            }
        };
        let spec = match self.spec_clone(&node.kind) {
            Some(s) => s,
            None => {
                self.diagnose(
                    Some(node_id),
                    "error",
                    format!("Unknown node kind '{}'.", node.kind),
                );
                if let Some(value) = node.params.get(pin_id) {
                    return value.clone();
                }
                return PinValue::Float(0.0);
            }
        };
        if self.visiting.contains(node_id) {
            self.diagnose(
                Some(node_id),
                "error",
                format!(
                    "Cycle detected while evaluating node '{node_id}' ({} pin '{pin_id}').",
                    node.kind
                ),
            );
            return default_for_pin(&spec, pin_id, false);
        }

        self.visiting.insert(node_id.to_string());
        let started = Instant::now();
        let outputs = self.compute_node(&node, &spec);
        self.visiting.remove(node_id);

        let duration = started.elapsed();
        self.timings.push(NodeTiming {
            node_id: node_id.to_string(),
            duration_us: u64::try_from(duration.as_micros()).unwrap_or(u64::MAX),
        });

        for (out_pin, value) in outputs {
            self.cache.insert((node_id.to_string(), out_pin), value);
        }
        self.cache
            .get(&key)
            .cloned()
            .unwrap_or_else(|| default_for_pin(&spec, pin_id, false))
    }

    fn compute_node(
        &mut self,
        node: &NodeInstance,
        spec: &NodeSpec,
    ) -> Vec<(String, PinValue)> {
        if let Some(outputs) = self.compute_math_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_curve_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_solid_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_transform_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_list_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_nurbs_subd_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_panel_arch_node(node) {
            return outputs;
        }
        default_outputs(spec)
    }

    fn follow_exec(&mut self, from_node: &str, from_pin: &str) {
        let key = (from_node.to_string(), from_pin.to_string());
        let targets = self.outgoing.get(&key).cloned().unwrap_or_default();
        for target in &targets {
            self.exec_node(target);
        }
    }

    fn exec_node(&mut self, node_id: &str) {
        if self.exec_steps >= MAX_EXEC_STEPS {
            if !self.exec_limit_reported {
                self.exec_limit_reported = true;
                self.diagnose(
                    Some(node_id),
                    "error",
                    format!(
                        "Maximum exec steps ({MAX_EXEC_STEPS}) exceeded; possible infinite exec loop at node '{node_id}'."
                    ),
                );
            }
            return;
        }
        self.exec_steps += 1;

        let node = match self.node_clone(node_id) {
            Some(n) => n,
            None => {
                self.diagnose(
                    Some(node_id),
                    "error",
                    format!("Exec wire references missing node '{node_id}'."),
                );
                return;
            }
        };

        let started = Instant::now();
        match node.kind.as_str() {
            "event.on_build" => {
                self.follow_exec(&node.id, "exec");
            }
            "flow.sequence" => {
                for pin in ["then_0", "then_1", "then_2"] {
                    self.follow_exec(&node.id, pin);
                }
            }
            "flow.branch" => {
                let condition = self.in_bool(&node, "condition");
                if condition {
                    self.follow_exec(&node.id, "true_exec");
                } else {
                    self.follow_exec(&node.id, "false_exec");
                }
            }
            "output.viewport" => {
                self.execute_viewport(&node);
                self.follow_exec(&node.id, "exec");
            }
            "output.curve_preview" => {
                let value = self.resolve_input(&node, "curve");
                match value {
                    PinValue::Curve(curve) => {
                        if curve.points.is_empty() {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                "output.curve_preview received an empty curve.".to_string(),
                            );
                        } else {
                            self.curves.push(curve);
                        }
                    }
                    PinValue::CurveList(list) => {
                        for curve in list {
                            if !curve.points.is_empty() {
                                self.curves.push(curve);
                            }
                        }
                    }
                    _ => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "output.curve_preview expected a Curve input.".to_string(),
                        );
                    }
                }
                self.follow_exec(&node.id, "exec");
            }
            "output.export_step" => {
                let path = self.in_string(&node, "path");
                if path.trim().is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "output.export_step received an empty path.".to_string(),
                    );
                } else {
                    self.step_export_path = Some(path);
                }
                self.follow_exec(&node.id, "exec");
            }
            "freecad.sync" => {
                if self.in_bool(&node, "enabled") {
                    self.freecad_sync_requested = true;
                }
                self.follow_exec(&node.id, "exec");
            }
            "input.float_slider" | "input.int_slider" | "input.bool_toggle" | "input.vec3"
            | "input.plane" | "math.add" | "math.sub" | "math.mul" | "math.div"
            | "math.pow" | "math.lerp" | "math.clamp" | "math.remap" | "math.sin_cos"
            | "math.make_vec3" | "math.break_vec3" | "curve.line" | "curve.circle"
            | "curve.rectangle" | "curve.polygon" | "curve.arc" | "curve.helix"
            | "curve.nurbs_wave" | "curve.arc_plane" | "curve.circle_plane"
            | "curve.rectangle_plane" | "curve.polyline" | "curve.nurbs_points"
            | "curve.rotate_axis" | "solid.box" | "solid.cylinder" | "solid.sphere"
            | "solid.cone" | "solid.torus" | "solid.plane" | "solid.extrude"
            | "solid.revolve" | "solid.pipe" | "solid.loft_tower" | "solid.beam"
            | "solid.sweep_rect" | "solid.loft_sections" | "transform.move"
            | "transform.rotate_z" | "transform.rotate_axis" | "transform.scale"
            | "transform.twist"
            | "transform.linear_array" | "transform.polar_array"
            | "transform.mirror" | "transform.merge" | "list.range"
            | "list.series" | "list.length" | "list.get_float" | "list.remap"
            | "list.eval_expr" | "list.make_vec3" | "list.curve_divide"
            | "list.beams_between" | "list.copy_to_points"
            | "list.loft_curve_list" | "list.polyline_from_points"
            | "list.nurbs_from_points" | "nurbs.cylinder" | "nurbs.sphere"
            | "nurbs.torus" | "nurbs.revolve" | "nurbs.loft" | "nurbs.sweep1"
            | "subd.box" | "subd.sphere" | "subd.cylinder" | "subd.torus"
            | "subd.extrude_box" | "subd.to_nurbs_box" | "transform.set_color"
            | "panel.shell" | "panel.quad_grid" | "panel.diagrid"
            | "panel.hex_grid" | "panel.louvers" | "arch.box_frame"
            | "arch.window_bay" | "arch.fluted_pier" | "arch.tapered_piloti"
            | "arch.wall_openings" | "arch.stair_flight"
            | "arch.extrude_profile" | "list.array_2d"
            | "list.collect_curves" | "list.collect_geometry"
            | "transform.scale_xyz" | "solid.chamfer_box"
            | "arch.level_stack" | "transform.color_pattern"
            | "material.pbr" | "solid.boolean_union"
            | "solid.boolean_difference" | "solid.boolean_intersection"
            | "solid.slice_plane" | "arch.sweep_profile"
            | "arch.glass_curtain" | "block.instance_array"
            | "nurbs.fillet_corner" | "nurbs.offset_curve" | "nurbs.iso_curve"
            | "nurbs.curvature_sample"
            | "transform.orient" => {
                self.diagnose(
                    Some(&node.id),
                    "warning",
                    format!(
                        "Pure node '{}' ({}) was reached via an exec wire; pure nodes evaluate lazily on demand.",
                        node.id, node.kind
                    ),
                );
                self.follow_exec(&node.id, "exec");
            }
            other => {
                self.diagnose(
                    Some(&node.id),
                    "error",
                    format!("Unknown node kind '{other}'."),
                );
                self.follow_exec(&node.id, "exec");
            }
        }

        let duration = started.elapsed();
        self.timings.push(NodeTiming {
            node_id: node_id.to_string(),
            duration_us: u64::try_from(duration.as_micros()).unwrap_or(u64::MAX),
        });
    }

    fn run(&mut self) {
        let events: Vec<String> = self
            .graph
            .nodes
            .iter()
            .filter(|n| n.kind == "event.on_build")
            .map(|n| n.id.clone())
            .collect();

        if !events.is_empty() {
            for id in &events {
                self.exec_node(id);
            }
            return;
        }

        // Fallback: execute viewport outputs directly.
        let viewports: Vec<String> = self
            .graph
            .nodes
            .iter()
            .filter(|n| n.kind == "output.viewport")
            .map(|n| n.id.clone())
            .collect();
        if !viewports.is_empty() {
            for id in &viewports {
                self.exec_node(id);
            }
            return;
        }

        self.diagnose(
            None,
            "warning",
            "No 'event.on_build' or 'output.viewport' node found; nothing to execute."
                .to_string(),
        );
    }
}

pub fn evaluate_graph(graph: &BlueprintGraph) -> EvaluationResult {
    let started = Instant::now();
    let mut evaluator = Evaluator::new(graph);
    evaluator.run();
    EvaluationResult {
        meshes: evaluator.meshes,
        curves: evaluator.curves,
        diagnostics: evaluator.diagnostics,
        timings: evaluator.timings,
        total_duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        freecad_sync_requested: evaluator.freecad_sync_requested,
        step_export_path: evaluator.step_export_path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{BlueprintGraph, NodeInstance, Wire};
    use crate::presets::preset_blueprints;

    fn mesh_is_valid(mesh: &TriMesh) -> bool {
        mesh.triangle_count() > 0
            && !mesh.indices.is_empty()
            && mesh.indices.len() % 3 == 0
            && mesh
                .positions
                .iter()
                .all(|p| p.iter().all(|x| x.is_finite()))
            && mesh.normals.iter().all(|n| n.iter().all(|x| x.is_finite()))
            && mesh
                .indices
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len())
    }

    fn assert_no_errors(result: &EvaluationResult) {
        let errors: Vec<&EvalDiagnostic> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    fn assert_preset_ok(graph: &BlueprintGraph) -> EvaluationResult {
        let result = evaluate_graph(graph);
        assert_no_errors(&result);
        assert!(
            !result.timings.is_empty(),
            "preset {} produced no timings",
            graph.name
        );
        assert!(
            !result.meshes.is_empty(),
            "preset {} produced no meshes",
            graph.name
        );
        for mesh in &result.meshes {
            assert!(
                mesh_is_valid(mesh),
                "preset {} produced invalid mesh '{}'",
                graph.name, mesh.name
            );
        }
        result
    }

    fn has_mesh(result: &EvaluationResult, name: &str) -> bool {
        result.meshes.iter().any(|m| m.name == name)
    }

    #[test]
    fn all_presets_evaluate_without_errors() {
        let presets = preset_blueprints();
        assert_eq!(presets.len(), 3);
        for graph in &presets {
            assert_preset_ok(graph);
        }
    }

    #[test]
    fn twisted_tower_preset_contents() {
        let graph = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Twisted Parametric Tower")
            .expect("tower preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "TowerFacade"));
        assert!(has_mesh(&result, "StructuralCore"));
        assert!(has_mesh(&result, "Plinth"));
        assert!(result.freecad_sync_requested);
    }

    #[test]
    fn pavilion_preset_contents() {
        let graph = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Ribbed Parametric Pavilion")
            .expect("pavilion preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "TimberRibs"));
        assert!(has_mesh(&result, "Deck"));
        assert!(!result.curves.is_empty(), "curve preview missing");
    }

    #[test]
    fn flange_preset_contents() {
        let graph = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Mechanical Flange (FreeCAD Ready)")
            .expect("flange preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "FlangeBody"));
        assert!(has_mesh(&result, "BoltPattern"));
        assert!(result.freecad_sync_requested);
    }

    fn node(
        id: &str,
        kind: &str,
        params: Vec<(&str, PinValue)>,
    ) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            label: None,
        }
    }

    fn wire(id: &str, from_node: &str, from_pin: &str, to_node: &str, to_pin: &str) -> Wire {
        Wire {
            id: id.to_string(),
            from_node: from_node.to_string(),
            from_pin: from_pin.to_string(),
            to_node: to_node.to_string(),
            to_pin: to_pin.to_string(),
        }
    }

    fn branch_graph(condition: bool) -> BlueprintGraph {
        let box_mesh = || PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero()));
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "Branch Test".to_string(),
            description: "Branch flow test".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "branch",
                    "flow.branch",
                    vec![("condition", PinValue::Bool(condition))],
                ),
                node(
                    "vp_true",
                    "output.viewport",
                    vec![
                        ("geometry", box_mesh()),
                        ("name", PinValue::String("TrueBranch".to_string())),
                    ],
                ),
                node(
                    "vp_false",
                    "output.viewport",
                    vec![
                        ("geometry", box_mesh()),
                        ("name", PinValue::String("FalseBranch".to_string())),
                    ],
                ),
            ],
            wires: vec![
                wire("w1", "event", "exec", "branch", "exec"),
                wire("w2", "branch", "true_exec", "vp_true", "exec"),
                wire("w3", "branch", "false_exec", "vp_false", "exec"),
            ],
        }
    }

    #[test]
    fn branch_flow_selects_true_path() {
        let result = evaluate_graph(&branch_graph(true));
        assert_no_errors(&result);
        assert!(has_mesh(&result, "TrueBranch"));
        assert!(!has_mesh(&result, "FalseBranch"));
    }

    #[test]
    fn branch_flow_selects_false_path() {
        let result = evaluate_graph(&branch_graph(false));
        assert_no_errors(&result);
        assert!(has_mesh(&result, "FalseBranch"));
        assert!(!has_mesh(&result, "TrueBranch"));
    }

    #[test]
    fn fallback_without_event_executes_viewport_with_lazy_slider() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Fallback Test".to_string(),
            description: "No event; viewport fallback".to_string(),
            nodes: vec![
                node(
                    "width_slider",
                    "input.float_slider",
                    vec![
                        ("value", PinValue::Float(4.0)),
                        ("min", PinValue::Float(0.0)),
                        ("max", PinValue::Float(10.0)),
                    ],
                ),
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("depth", PinValue::Float(3.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("SlidBox".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "width_slider", "value", "box", "width"),
                wire("w2", "box", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert!(mesh_is_valid(mesh));
        let min_x = mesh
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = mesh
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((max_x - min_x - 4.0).abs() < 1e-4, "box width {min_x}..{max_x}");
    }

    #[test]
    fn pure_cycle_is_reported_not_hung() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Cycle Test".to_string(),
            description: "Pure cycle".to_string(),
            nodes: vec![
                node("add_a", "math.add", vec![("b", PinValue::Float(1.0))]),
                node("add_b", "math.add", vec![("b", PinValue::Float(2.0))]),
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("CycleBox".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "add_b", "result", "add_a", "a"),
                wire("w2", "add_a", "result", "add_b", "a"),
                wire("w3", "add_a", "result", "box", "width"),
                wire("w4", "box", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.severity == "error" && d.message.contains("Cycle")),
            "expected cycle diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn preset_json_round_trip() {
        for graph in preset_blueprints() {
            let text = serde_json::to_string(&graph).unwrap();
            let back: BlueprintGraph = serde_json::from_str(&text).unwrap();
            assert_eq!(graph, back);
            let result = evaluate_graph(&back);
            assert_no_errors(&result);
            assert!(!result.meshes.is_empty());
        }
    }

    fn solid_viewport_graph(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "New Solid Node Test".to_string(),
            description: "Single pure solid node feeding a viewport".to_string(),
            nodes: vec![
                node(id, kind, params),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", id, "geometry", "vp", "geometry")],
        }
    }

    fn assert_bbox(mesh: &TriMesh, min: Vec3, max: Vec3) {
        let bbox = mesh.bounding_box();
        for (actual, expected) in [(bbox.min, min), (bbox.max, max)] {
            assert!(
                (actual.x - expected.x).abs() < 1e-4
                    && (actual.y - expected.y).abs() < 1e-4
                    && (actual.z - expected.z).abs() < 1e-4,
                "bbox {actual:?} != {expected:?}"
            );
        }
    }

    fn single_mesh(graph: &BlueprintGraph) -> TriMesh {
        let result = evaluate_graph(graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = result.meshes.into_iter().next().unwrap();
        assert!(mesh_is_valid(&mesh));
        mesh
    }

    #[test]
    fn cone_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "cone",
            "solid.cone",
            vec![
                ("radius", PinValue::Float(2.0)),
                ("height", PinValue::Float(3.0)),
                ("segments", PinValue::Int(16)),
                ("base", PinValue::Vec3(Vec3::new(10.0, 0.0, 5.0))),
            ],
        ));
        assert_eq!(mesh.name, "Cone");
        assert_eq!(mesh.triangle_count(), 32);
        assert_bbox(
            &mesh,
            Vec3::new(8.0, -2.0, 5.0),
            Vec3::new(12.0, 2.0, 8.0),
        );
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 12.0 && volume < 12.6, "volume {volume}");

        // No params: catalog defaults radius 4, height 10, segments 24.
        let mesh = single_mesh(&solid_viewport_graph("cone", "solid.cone", vec![]));
        assert_eq!(mesh.triangle_count(), 48);
        assert_bbox(
            &mesh,
            Vec3::new(-4.0, -4.0, 0.0),
            Vec3::new(4.0, 4.0, 10.0),
        );
    }

    #[test]
    fn torus_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "torus",
            "solid.torus",
            vec![
                ("major_radius", PinValue::Float(2.0)),
                ("minor_radius", PinValue::Float(0.5)),
                ("u_segments", PinValue::Int(12)),
                ("v_segments", PinValue::Int(8)),
                ("center", PinValue::Vec3(Vec3::new(10.0, 0.0, 5.0))),
            ],
        ));
        assert_eq!(mesh.name, "Torus");
        assert_eq!(mesh.triangle_count(), 2 * 12 * 8);
        assert_bbox(
            &mesh,
            Vec3::new(7.5, -2.5, 4.5),
            Vec3::new(12.5, 2.5, 5.5),
        );
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 8.0 && volume < 9.9, "volume {volume}");

        // No params: catalog defaults major 6, minor 1.8, 28 x 16.
        let mesh = single_mesh(&solid_viewport_graph("torus", "solid.torus", vec![]));
        assert_eq!(mesh.triangle_count(), 2 * 28 * 16);
        assert_bbox(
            &mesh,
            Vec3::new(-7.8, -7.8, -1.8),
            Vec3::new(7.8, 7.8, 1.8),
        );
    }

    #[test]
    fn plane_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "plane",
            "solid.plane",
            vec![
                ("width", PinValue::Float(4.0)),
                ("depth", PinValue::Float(2.0)),
                ("center", PinValue::Vec3(Vec3::new(10.0, 20.0, 30.0))),
            ],
        ));
        assert_eq!(mesh.name, "Plane");
        assert_eq!(mesh.triangle_count(), 2);
        assert_bbox(
            &mesh,
            Vec3::new(8.0, 19.0, 30.0),
            Vec3::new(12.0, 21.0, 30.0),
        );
        for n in &mesh.normals {
            let normal = Vec3::from_f32(*n);
            assert!(
                (normal.x).abs() < 1e-6
                    && (normal.y).abs() < 1e-6
                    && (normal.z - 1.0).abs() < 1e-6,
                "plane normal {normal:?}"
            );
        }
        let (_, area) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((area - 8.0).abs() < 1e-4);

        // No params: catalog defaults width/depth 20 at the origin.
        let mesh = single_mesh(&solid_viewport_graph("plane", "solid.plane", vec![]));
        assert_eq!(mesh.triangle_count(), 2);
        assert_bbox(
            &mesh,
            Vec3::new(-10.0, -10.0, 0.0),
            Vec3::new(10.0, 10.0, 0.0),
        );
    }

    #[test]
    fn mirror_node_mirrors_wired_geometry() {
        let graph = |mirror_params: Vec<(&str, PinValue)>| BlueprintGraph {
            version: "1.0".to_string(),
            name: "Mirror Node Test".to_string(),
            description: "Box mirrored into negative X".to_string(),
            nodes: vec![
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(3.0, 0.0, 0.0))),
                    ],
                ),
                node("mirror", "transform.mirror", mirror_params),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "box", "geometry", "mirror", "geometry"),
                wire("w2", "mirror", "geometry", "vp", "geometry"),
            ],
        };

        // Explicit origin/normal params.
        let mesh = single_mesh(&graph(vec![
            ("origin", PinValue::Vec3(Vec3::zero())),
            ("normal", PinValue::Vec3(Vec3::unit_x())),
        ]));
        assert_eq!(mesh.triangle_count(), 12);
        assert_bbox(
            &mesh,
            Vec3::new(-4.0, -1.0, -1.0),
            Vec3::new(-2.0, 1.0, 1.0),
        );
        let (volume, area) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 8.0).abs() < 1e-4, "volume {volume}");
        assert!((area - 24.0).abs() < 1e-4, "area {area}");

        // No params: catalog defaults origin (0,0,0), normal (1,0,0).
        let mesh = single_mesh(&graph(vec![]));
        assert_bbox(
            &mesh,
            Vec3::new(-4.0, -1.0, -1.0),
            Vec3::new(-2.0, 1.0, 1.0),
        );
    }

    fn output_value(graph: &BlueprintGraph, node_id: &str, pin_id: &str) -> PinValue {
        let mut evaluator = Evaluator::new(graph);
        evaluator.evaluate_output(node_id, pin_id)
    }

    fn curve_output(graph: &BlueprintGraph, node_id: &str) -> Curve {
        match output_value(graph, node_id, "curve") {
            PinValue::Curve(curve) => curve,
            other => panic!("expected a curve output from '{node_id}', got {other:?}"),
        }
    }

    fn float_output(graph: &BlueprintGraph, node_id: &str) -> f64 {
        match output_value(graph, node_id, "result") {
            PinValue::Float(value) => value,
            other => panic!("expected a float output from '{node_id}', got {other:?}"),
        }
    }

    fn assert_vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "vec {actual:?} != {expected:?} (tol {tol})"
        );
    }

    #[test]
    fn math_pow_lerp_clamp_nodes() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Math Node Test".to_string(),
            description: "math.pow, math.lerp and math.clamp".to_string(),
            nodes: vec![
                node(
                    "pow",
                    "math.pow",
                    vec![
                        ("base", PinValue::Float(3.0)),
                        ("exp", PinValue::Float(2.0)),
                    ],
                ),
                node("pow_default", "math.pow", vec![]),
                node(
                    "lerp",
                    "math.lerp",
                    vec![
                        ("a", PinValue::Float(2.0)),
                        ("b", PinValue::Float(6.0)),
                        ("t", PinValue::Float(0.25)),
                    ],
                ),
                node(
                    "clamp_high",
                    "math.clamp",
                    vec![
                        ("value", PinValue::Float(5.0)),
                        ("min", PinValue::Float(0.0)),
                        ("max", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "clamp_low",
                    "math.clamp",
                    vec![
                        ("value", PinValue::Float(-3.0)),
                        ("min", PinValue::Float(0.0)),
                        ("max", PinValue::Float(1.0)),
                    ],
                ),
                node(
                    "clamp_swapped",
                    "math.clamp",
                    vec![
                        ("value", PinValue::Float(0.5)),
                        ("min", PinValue::Float(1.0)),
                        ("max", PinValue::Float(0.0)),
                    ],
                ),
            ],
            wires: Vec::new(),
        };
        assert!((float_output(&graph, "pow") - 9.0).abs() < 1e-9);
        // No params: catalog defaults base 2, exp 2.
        assert!((float_output(&graph, "pow_default") - 4.0).abs() < 1e-9);
        assert!((float_output(&graph, "lerp") - 3.0).abs() < 1e-9);
        assert!((float_output(&graph, "clamp_high") - 2.0).abs() < 1e-9);
        assert!((float_output(&graph, "clamp_low") - 0.0).abs() < 1e-9);
        // Inverted bounds clamp into the same range instead of panicking.
        assert!((float_output(&graph, "clamp_swapped") - 0.5).abs() < 1e-9);
    }

    #[test]
    fn curve_plane_polyline_nurbs_and_rotate_axis_nodes() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "New Curve Node Test".to_string(),
            description: "Plane curves, JSON points and curve rotation".to_string(),
            nodes: vec![
                node(
                    "arc_plane",
                    "curve.arc_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("radius", PinValue::Float(5.0)),
                        ("start_deg", PinValue::Float(0.0)),
                        ("end_deg", PinValue::Float(180.0)),
                        ("segments", PinValue::Int(24)),
                    ],
                ),
                node(
                    "circle_plane",
                    "curve.circle_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("radius", PinValue::Float(2.0)),
                        ("segments", PinValue::Int(8)),
                    ],
                ),
                node(
                    "rectangle_plane",
                    "curve.rectangle_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("width", PinValue::Float(4.0)),
                        ("depth", PinValue::Float(2.0)),
                    ],
                ),
                node("polyline_default", "curve.polyline", vec![]),
                node(
                    "polyline_obj",
                    "curve.polyline",
                    vec![
                        (
                            "points_json",
                            PinValue::String(
                                "[{\"x\":0,\"y\":1,\"z\":2},{\"x\":3,\"y\":4,\"z\":5}]"
                                    .to_string(),
                            ),
                        ),
                        ("closed", PinValue::Bool(true)),
                    ],
                ),
                node("nurbs_default", "curve.nurbs_points", vec![]),
                node(
                    "line",
                    "curve.line",
                    vec![
                        ("start", PinValue::Vec3(Vec3::new(1.0, 0.0, 0.0))),
                        ("end", PinValue::Vec3(Vec3::new(2.0, 0.0, 0.0))),
                    ],
                ),
                node("rotated", "curve.rotate_axis", vec![]),
            ],
            wires: vec![wire("w1", "line", "curve", "rotated", "curve")],
        };

        // Vertical XZ arc: y == 0 everywhere, peak z == radius.
        let arc = curve_output(&graph, "arc_plane");
        assert_eq!(arc.points.len(), 25);
        assert_eq!(arc.kind, CurveKind::Arc);
        for point in &arc.points {
            assert!(point.y.abs() < 1e-9, "arc point {point:?} leaves the XZ plane");
        }
        assert_vec_approx(arc.points[0], Vec3::new(5.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(arc.points[24], Vec3::new(-5.0, 0.0, 0.0), 1e-9);
        let peak = arc
            .points
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((peak - 5.0).abs() < 1e-9, "arc peak {peak}");

        let circle = curve_output(&graph, "circle_plane");
        assert_eq!(circle.points.len(), 8);
        assert!(circle.closed);
        for point in &circle.points {
            assert!(point.y.abs() < 1e-9, "circle point {point:?} leaves the XZ plane");
        }
        assert_vec_approx(circle.points[0], Vec3::new(2.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(circle.points[4], Vec3::new(-2.0, 0.0, 0.0), 1e-9);

        let rectangle = curve_output(&graph, "rectangle_plane");
        assert_eq!(rectangle.points.len(), 4);
        assert!(rectangle.closed);
        assert_vec_approx(rectangle.points[0], Vec3::new(-2.0, 0.0, -1.0), 1e-9);
        assert_vec_approx(rectangle.points[2], Vec3::new(2.0, 0.0, 1.0), 1e-9);
        assert!((rectangle.length() - 12.0).abs() < 1e-9);

        // No params: catalog default JSON points.
        let polyline = curve_output(&graph, "polyline_default");
        assert_eq!(polyline.kind, CurveKind::Polyline);
        assert!(!polyline.closed);
        assert_eq!(
            polyline.points,
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(5.0, 0.0, 0.0),
                Vec3::new(5.0, 0.0, 5.0),
            ]
        );

        let obj = curve_output(&graph, "polyline_obj");
        assert!(obj.closed);
        assert_eq!(
            obj.points,
            vec![Vec3::new(0.0, 1.0, 2.0), Vec3::new(3.0, 4.0, 5.0)]
        );

        // No params: catalog default control points sampled 32 times.
        let nurbs = curve_output(&graph, "nurbs_default");
        assert_eq!(nurbs.kind, CurveKind::Nurbs);
        assert_eq!(nurbs.points.len(), 32);
        assert_vec_approx(nurbs.points[0], Vec3::new(0.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(nurbs.points[31], Vec3::new(8.0, 0.0, 0.0), 1e-9);

        // No params on the rotation node: origin (0,0,0), axis +Z, 90 degrees.
        let rotated = curve_output(&graph, "rotated");
        assert_vec_approx(rotated.points[0], Vec3::new(0.0, 1.0, 0.0), 1e-9);
        assert_vec_approx(rotated.points[1], Vec3::new(0.0, 2.0, 0.0), 1e-9);
    }

    #[test]
    fn arc_plane_sweep_rect_vertical_arch() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Sweep Node Test".to_string(),
            description: "XZ arc swept with a rectangular section".to_string(),
            nodes: vec![
                node(
                    "arc",
                    "curve.arc_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("radius", PinValue::Float(5.0)),
                        ("start_deg", PinValue::Float(0.0)),
                        ("end_deg", PinValue::Float(180.0)),
                        ("segments", PinValue::Int(24)),
                    ],
                ),
                node(
                    "sweep",
                    "solid.sweep_rect",
                    vec![
                        ("width", PinValue::Float(0.4)),
                        ("depth", PinValue::Float(0.2)),
                        ("up", PinValue::Vec3(Vec3::new(0.0, 1.0, 0.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "arc", "curve", "sweep", "curve"),
                wire("w2", "sweep", "geometry", "vp", "geometry"),
            ],
        };
        let mesh = single_mesh(&graph);
        assert_eq!(mesh.name, "Sweep");
        // Width (0.4) lies in the XZ arch plane, depth (0.2) along Y.
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - (-5.2)).abs() < 0.02, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 5.2).abs() < 0.02, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - (-0.1)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 0.1).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!(bbox.min.z.abs() < 0.02, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 5.2).abs() < 0.02, "max.z {}", bbox.max.z);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 1.1 && volume < 1.4, "sweep volume {volume}");
    }

    #[test]
    fn beam_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "beam",
            "solid.beam",
            vec![
                ("start", PinValue::Vec3(Vec3::zero())),
                ("end", PinValue::Vec3(Vec3::new(0.0, 0.0, 5.0))),
                ("width", PinValue::Float(0.4)),
                ("depth", PinValue::Float(0.4)),
                ("end_width", PinValue::Float(0.0)),
                ("end_depth", PinValue::Float(0.0)),
            ],
        ));
        assert_eq!(mesh.name, "Beam");
        assert_eq!(mesh.triangle_count(), 12);
        assert_bbox(
            &mesh,
            Vec3::new(-0.2, -0.2, 0.0),
            Vec3::new(0.2, 0.2, 5.0),
        );
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 0.8).abs() < 1e-4, "volume {volume}");

        // No params: catalog defaults are the same vertical 0.4 x 0.4 beam.
        let mesh = single_mesh(&solid_viewport_graph("beam", "solid.beam", vec![]));
        assert_bbox(
            &mesh,
            Vec3::new(-0.2, -0.2, 0.0),
            Vec3::new(0.2, 0.2, 5.0),
        );
    }

    #[test]
    fn loft_sections_node_lofts_two_rectangles() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Loft Sections Node Test".to_string(),
            description: "Two rectangle sections lofted into a capped frustum".to_string(),
            nodes: vec![
                node(
                    "bottom",
                    "curve.rectangle",
                    vec![
                        ("center", PinValue::Vec3(Vec3::zero())),
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "top",
                    "curve.rectangle",
                    vec![
                        ("center", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                        ("width", PinValue::Float(4.0)),
                        ("depth", PinValue::Float(4.0)),
                    ],
                ),
                node("loft", "solid.loft_sections", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "bottom", "curve", "loft", "a"),
                wire("w2", "top", "curve", "loft", "b"),
                wire("w3", "loft", "geometry", "vp", "geometry"),
            ],
        };
        let mesh = single_mesh(&graph);
        assert_eq!(mesh.name, "Loft");
        assert_eq!(mesh.triangle_count(), 16);
        assert_bbox(
            &mesh,
            Vec3::new(-2.0, -2.0, 0.0),
            Vec3::new(2.0, 2.0, 3.0),
        );
        // A1 = 4, A2 = 16, L = 3 -> 3/3 * (4 + 16 + 8) = 28.
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 28.0).abs() < 1e-4, "volume {volume}");
    }

    #[test]
    fn transform_rotate_axis_node_rotates_around_x() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Rotate Axis Node Test".to_string(),
            description: "Box rotated 90 degrees about the X axis".to_string(),
            nodes: vec![
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(0.0, 3.0, 0.0))),
                    ],
                ),
                node(
                    "rotated",
                    "transform.rotate_axis",
                    vec![
                        ("origin", PinValue::Vec3(Vec3::zero())),
                        ("axis", PinValue::Vec3(Vec3::unit_x())),
                        ("angle_deg", PinValue::Float(90.0)),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "box", "geometry", "rotated", "geometry"),
                wire("w2", "rotated", "geometry", "vp", "geometry"),
            ],
        };
        let mesh = single_mesh(&graph);
        assert_eq!(mesh.triangle_count(), 12);
        // (x, y, z) -> (x, -z, y): y in 2..4 becomes z, z in -1..1 becomes -y.
        assert_bbox(
            &mesh,
            Vec3::new(-1.0, -1.0, 2.0),
            Vec3::new(1.0, 1.0, 4.0),
        );
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 8.0).abs() < 1e-4, "volume {volume}");
    }

    #[test]
    fn empty_graph_warns() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Empty".to_string(),
            description: String::new(),
            nodes: Vec::new(),
            wires: Vec::new(),
        };
        let result = evaluate_graph(&graph);
        assert!(result.meshes.is_empty());
        assert!(!result.diagnostics.is_empty());
    }
}
