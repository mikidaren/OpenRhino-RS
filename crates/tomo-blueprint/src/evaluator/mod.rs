//! Graph evaluator: exec pins drive construction order, pure nodes are
//! evaluated lazily on demand (UE Blueprint "pure function" style) with
//! memoization.

#[path = "../brep_v2_bridge.rs"] pub mod brep_v2_bridge;
mod brep_output;
mod execution_flow;
mod curves;
mod domain;
mod list_matching;
mod lists;
mod tree;
mod math;
mod math_expression;
mod shape_compat;
mod nurbs_subd;
mod panel_arch;
mod physics;
mod physics_mesh;
pub mod physics_report;
mod rhino_v9_nodes;
mod roof_curves;
mod solids;
mod transforms;
mod vectors;
mod point_trees;

use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

#[cfg(test)]
use tomo_geom::make_box;
use tomo_geom::{Curve, CurveKind, Plane, TriMesh, Vec3};
use tomo_nurbs::{BrepSolid, NurbsCurve, NurbsSurface};

use crate::catalog::node_catalog;
use crate::graph::{BlueprintGraph, EvalDiagnostic, EvaluationResult, NodeInstance, NodeTiming, Wire};
use crate::types::{NodeSpec, PinDef, PinType, PinValue};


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

/// Tessellation density used when a B-Rep must be displayed as a mesh.
const BREP_U_STEPS: usize = 24;
const BREP_V_STEPS: usize = 24;

/// A degenerate B-Rep (no faces) used as the catalog default for
/// `PinType::Brep`, so unwired pins carry no exact geometry.
pub(super) fn empty_brep() -> BrepSolid {
    BrepSolid {
        name: String::new(),
        faces: Vec::new(),
        closed: false,
    }
}

/// An empty exact curve (no control points), the `PinType::NurbsCurve`
/// analogue of [`empty_curve`].
pub(super) fn empty_nurbs_curve() -> NurbsCurve {
    NurbsCurve {
        degree: 1,
        knots: Vec::new(),
        control_points: Vec::new(),
        closed: false,
    }
}

/// A zero-extent planar patch, the `PinType::NurbsSurface` default.
pub(super) fn empty_nurbs_surface() -> NurbsSurface {
    NurbsSurface::plane(Plane::xy(), 0.0, 0.0)
}

/// Coerces a pin value to an exact NURBS curve.
///
/// Accepts a `NurbsCurve` directly or lifts a sampled `Curve` polyline
/// through the same piecewise/cubic interpolation the NURBS nodes use.
pub(super) fn pin_as_nurbs_curve(val: &PinValue) -> Option<NurbsCurve> {
    match val {
        PinValue::NurbsCurve(curve) => Some(curve.clone()),
        PinValue::Curve(curve) => nurbs_subd::curve_to_nurbs(curve),
        PinValue::CurveList(curves) => curves.first().and_then(nurbs_subd::curve_to_nurbs),
        _ => None,
    }
}

/// Coerces a pin value to a B-Rep solid.
///
/// Accepts a `Brep` directly or wraps a `NurbsSurface` (single face)
/// via [`BrepSolid::from_surface`]. Lists yield their first solid.
pub(super) fn pin_as_brep(val: &PinValue) -> Option<BrepSolid> {
    match val {
        PinValue::Brep(brep) => Some(brep.clone()),
        PinValue::BrepList(list) => list.first().cloned(),
        PinValue::NurbsSurface(surface) => Some(BrepSolid::from_surface(surface.clone(), "Brep")),
        _ => None,
    }
}

/// Brep/BrepList payload of a pin, if it carries exact geometry.
pub(super) fn pin_as_brep_list(val: &PinValue) -> Option<Vec<BrepSolid>> {
    match val {
        PinValue::BrepList(list) => Some(list.clone()),
        other => pin_as_brep(other).map(|brep| vec![brep]),
    }
}

/// Coerces a pin value to a displayable triangle mesh.
///
/// Accepts `Geometry`/`GeometryList` as-is and tessellates exact
/// `Brep`, `BrepList` and `NurbsSurface` values with smooth normals.
pub(super) fn pin_as_mesh(val: &PinValue) -> Option<TriMesh> {
    match val {
        PinValue::Geometry(mesh) => Some(mesh.clone()),
        PinValue::GeometryList(list) => Some(list.iter().cloned().fold(empty_mesh(), merge_two)),
        PinValue::Brep(brep) => Some(brep_tessellation(brep)),
        PinValue::BrepList(list) => Some(
            list.iter()
                .map(brep_tessellation)
                .fold(empty_mesh(), merge_two),
        ),
        PinValue::NurbsSurface(surface) => {
            let mut mesh = surface.tessellate(BREP_U_STEPS, BREP_V_STEPS, "");
            mesh.compute_smooth_normals();
            Some(mesh)
        }
        _ => None,
    }
}

/// Smooth-normal tessellation of a B-Rep solid for the viewport.
pub(super) fn brep_tessellation(brep: &BrepSolid) -> TriMesh {
    let mut mesh = brep.tessellate(BREP_U_STEPS, BREP_V_STEPS);
    if mesh.normals.len() != mesh.positions.len() {
        mesh.compute_smooth_normals();
    }
    mesh
}

/// Samples an exact NURBS curve into a blueprint `Curve` polyline.
pub(super) fn nurbs_curve_to_curve(curve: &NurbsCurve, samples: usize) -> Curve {
    let mut points = Vec::new();
    if !curve.control_points.is_empty() {
        let count = samples.max(2);
        let (a, b) = curve.domain();
        for i in 0..count {
            let t = if curve.closed {
                a + (b - a) * i as f64 / count as f64
            } else {
                a + (b - a) * i as f64 / (count - 1) as f64
            };
            points.push(curve.evaluate(t));
        }
    }
    Curve {
        points,
        closed: curve.closed,
        kind: CurveKind::Nurbs,
    }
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
        PinType::BoolList => PinValue::BoolList(Vec::new()),
        PinType::Vec3List => PinValue::Vec3List(Vec::new()),
        PinType::FloatTree => PinValue::FloatTree(Vec::new()),
        PinType::BoolTree => PinValue::BoolTree(Vec::new()),
        PinType::Vec3Tree => PinValue::Vec3Tree(Vec::new()),
        PinType::Interval => PinValue::Interval(crate::Interval::UNIT),
        PinType::CurveList => PinValue::CurveList(Vec::new()),
        PinType::GeometryList => PinValue::GeometryList(Vec::new()),
        PinType::NurbsCurve => PinValue::NurbsCurve(empty_nurbs_curve()),
        PinType::NurbsSurface => PinValue::NurbsSurface(empty_nurbs_surface()),
        PinType::Brep => PinValue::Brep(empty_brep()),
        PinType::BrepList => PinValue::BrepList(Vec::new()),
        PinType::PhysicsGoals => PinValue::PhysicsGoals(Vec::new()),
        PinType::EdgeRefs => PinValue::EdgeRefs(Vec::new()),
        PinType::FaceRefs => PinValue::FaceRefs(Vec::new()),
        PinType::VertexRefs => PinValue::VertexRefs(Vec::new()),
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
    catalog: Arc<HashMap<String, NodeSpec>>,
    nodes: Arc<HashMap<String, NodeInstance>>,
    incoming: Arc<HashMap<(String, String), &'a Wire>>,
    outgoing: Arc<HashMap<(String, String), Vec<String>>>,
    cache: HashMap<(String, String), PinValue>,
    visiting: HashSet<String>,
    stock_divides: Option<Box<brep_v2_bridge::StockDivideStationSource<'a>>>,
    unavailable_expression_dependencies: HashSet<String>,
    diagnostics: Vec<EvalDiagnostic>,
    timings: Vec<NodeTiming>,
    meshes: Vec<TriMesh>,
    curves: Vec<Curve>,
    nurbs_solids: Vec<BrepSolid>,
    nurbs_curves: Vec<NurbsCurve>,
    step_export_path: Option<String>,
}

impl<'a> Evaluator<'a> {
    fn new(graph: &'a BlueprintGraph) -> Self {
        let catalog: HashMap<String, NodeSpec> = node_catalog()
            .into_iter()
            .map(|s| (s.kind.clone(), s))
            .collect();
        let old_center_nodes: HashSet<_> = graph.wires.iter()
            .filter(|w| w.to_pin == "center").map(|w| w.to_node.as_str()).collect();
        let mut nodes: HashMap<String, NodeInstance> = HashMap::new();
        for node in &graph.nodes {
            let mut node = node.clone();
            // `transform.translate` is the documented name for the
            // translate node; the catalog calls it `transform.move`.
            if node.kind == "transform.translate" {
                node.kind = "transform.move".to_string();
            }
            let old_center_wire = old_center_nodes.contains(node.id.as_str());
            shape_compat::normalize_params(&mut node, old_center_wire);
            nodes.insert(node.id.clone(), node);
        }
        let mut incoming: HashMap<(String, String), &'a Wire> = HashMap::new();
        let mut outgoing: HashMap<(String, String), Vec<String>> = HashMap::new();
        let mut diagnostics = Vec::new();
        for wire in &graph.wires {
            // Match Web: preserve the first saved data source. A list-valued
            // pin does not imply concatenation. Exec continues to fan out.
            let port_id = nodes.get(&wire.to_node)
                .map_or(wire.to_pin.as_str(), |target| shape_compat::canonical_pin(&target.kind, &wire.to_pin));
            match incoming.entry((wire.to_node.clone(), port_id.to_owned())) {
                Entry::Vacant(entry) => {
                    entry.insert(wire);
                }
                Entry::Occupied(entry) if port_id != "exec" => {
                    let port = nodes
                        .get(&wire.to_node)
                        .and_then(|target| catalog.get(&target.kind))
                        .and_then(|spec| spec.inputs.iter().find(|p| p.id == port_id));
                    if let Some(port) = port.filter(|p| p.pin_type != PinType::Exec) {
                        let first = entry.get();
                        diagnostics.push(EvalDiagnostic {
                            node_id: Some(wire.to_node.clone()),
                            severity: "warning".into(),
                            message: format!(
                                "{}.{} ({:?}) uses the first saved wire {} from {}.{}. \
                                 Ignored wire {} from {}.{}; disconnect one source or combine the values before this input.",
                                wire.to_node, wire.to_pin, port.pin_type,
                                first.id, first.from_node, first.from_pin,
                                wire.id, wire.from_node, wire.from_pin,
                            ),
                        });
                    }
                }
                Entry::Occupied(_) => {}
            }
            outgoing
                .entry((wire.from_node.clone(), wire.from_pin.clone()))
                .or_default()
                .push(wire.to_node.clone());
        }
        Evaluator {
            graph,
            catalog: Arc::new(catalog),
            nodes: Arc::new(nodes),
            incoming: Arc::new(incoming),
            outgoing: Arc::new(outgoing),
            cache: HashMap::new(),
            visiting: HashSet::new(),
            stock_divides: None,
            unavailable_expression_dependencies: HashSet::new(),
            diagnostics,
            timings: Vec::new(),
            meshes: Vec::new(),
            curves: Vec::new(),
            nurbs_solids: Vec::new(),
            nurbs_curves: Vec::new(),
            step_export_path: None,
        }
    }

    // Exact document outputs can share normalized graph indexes. All
    // evaluation, diagnostics and execution state remains outlet-local.
    fn fresh_indexed(&self) -> Self {
        Evaluator {
            graph: self.graph,
            catalog: self.catalog.clone(),
            nodes: self.nodes.clone(),
            incoming: self.incoming.clone(),
            outgoing: self.outgoing.clone(),
            cache: HashMap::new(),
            visiting: HashSet::new(),
            stock_divides: None,
            unavailable_expression_dependencies: HashSet::new(),
            diagnostics: self.diagnostics.clone(),
            timings: Vec::new(),
            meshes: Vec::new(),
            curves: Vec::new(),
            nurbs_solids: Vec::new(),
            nurbs_curves: Vec::new(),
            step_export_path: None,
        }
    }

    fn prepare_scalar_expressions(&mut self) {
        let values = brep_v2_bridge::scalar_expression_results(self.graph);
        let preserved: HashSet<_> = self.graph.nodes.iter().filter(|node| {
            node.kind == "gh.unmapped" && node.params.contains_key("gh_expression_original")
        }).map(|node| node.id.as_str()).collect();
        if values.is_empty() && preserved.is_empty() {
            return;
        }
        let mut resolved = HashSet::new();
        let mut pending = Vec::new();
        for (id, result) in values {
            match result {
                Ok(value) => {
                    resolved.insert(id.clone());
                    self.cache.insert((id, "result".into()), value);
                }
                Err(error) => {
                    self.diagnose(Some(&id), "error", error.to_string());
                    pending.push(id);
                }
            }
        }

        // Legacy pins otherwise synthesize a type default; never execute an
        // effect reached through an unavailable Expression value. Follow
        // only effective data wires, not exec sequencing.
        let mut consumers: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut unsupported = HashSet::new();
        for wire in self.incoming.values().filter(|wire| wire.to_pin != "exec" && wire.from_pin != "exec") {
            // A strict result already proved every referenced input usable.
            // A wire into an unused variable cannot invalidate that result.
            if resolved.contains(&wire.to_node) {
                continue;
            }
            consumers.entry(&wire.from_node).or_default().push(&wire.to_node);
            if preserved.contains(wire.from_node.as_str()) {
                unsupported.insert(wire.from_node.clone());
            }
            if wire.from_pin != "result"
                && self.nodes.get(&wire.from_node).is_some_and(|node| node.kind == "math.expression_scalar")
            {
                pending.push(wire.to_node.clone());
            }
        }
        for id in unsupported {
            self.diagnose(Some(&id), "error", "Imported Grasshopper expression is preserved but cannot be evaluated. Replace it with a supported scalar expression before using this output.".into());
            pending.push(id);
        }
        while let Some(id) = pending.pop() {
            if self.unavailable_expression_dependencies.insert(id.clone()) {
                if let Some(targets) = consumers.get(id.as_str()) {
                    pending.extend(targets.iter().map(|target| (*target).to_owned()));
                }
            }
        }
    }

    fn stock_divide_points(&mut self, node: &str) -> Result<PinValue, brep_v2_bridge::ExactNodeError> {
        if self.stock_divides.is_none() {
            self.stock_divides = Some(Box::new(brep_v2_bridge::StockDivideStationSource::new(self.graph)?));
        }
        self.stock_divides.as_mut().unwrap().points(node)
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
        if let Some(&wire) = self.incoming.get(&key) {
            return self.evaluate_output(&wire.from_node, &wire.from_pin);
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
        Self::curve_from_pin(self.resolve_input(node, pin_id))
    }

    fn curve_from_pin(value: PinValue) -> Curve {
        match value {
            PinValue::Curve(c) => c,
            PinValue::CurveList(mut list) => {
                if list.is_empty() {
                    empty_curve()
                } else {
                    list.remove(0)
                }
            }
            PinValue::NurbsCurve(c) => nurbs_curve_to_curve(&c, 64),
            _ => empty_curve(),
        }
    }

    fn in_geometry(&mut self, node: &NodeInstance, pin_id: &str) -> TriMesh {
        let value = self.resolve_input(node, pin_id);
        match pin_as_mesh(&value) {
            Some(mesh) => mesh,
            None => empty_mesh(),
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
        if node.kind == "math.expression_scalar" {
            self.diagnose(Some(node_id), "error", "Scalar Expression output is unavailable.".into());
            return PinValue::Exec;
        }
        // Retired legacy node: old graphs may still contain it. Treat it
        // as a no-op passthrough (no diagnostic, no sync request) rather
        // than an unknown kind, so such graphs keep loading/evaluating.
        if node.kind == "freecad.sync" {
            if let Some(value) = node.params.get(pin_id) {
                return value.clone();
            }
            return PinValue::Exec;
        }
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
        if node.kind == "list.curve_divide"
            && matches!(pin_id, "params" | "gh_divide_parameters" | "gh_divide_tangents")
            && self.in_bool(&node, "count_is_segments")
        {
            self.diagnose(Some(node_id), "error",
                "Stock Divide returns exact points; Grasshopper tangents and source parameters are not supported.".into());
            self.visiting.remove(node_id);
            let unavailable = if pin_id == "gh_divide_tangents" {
                PinValue::Vec3List(Vec::new())
            } else {
                PinValue::FloatList(Vec::new())
            };
            self.cache.insert(key, unavailable.clone());
            return unavailable;
        }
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

    fn compute_node(&mut self, node: &NodeInstance, spec: &NodeSpec) -> Vec<(String, PinValue)> {
        if let Some(outputs) = self.compute_rhino_v9_node(node) { return outputs; }
        if let Some(outputs) = self.compute_brep_transform_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_domain_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_physics_mesh_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_physics_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_math_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_point_tree_node(node) {
            return outputs;
        }
        if let Some(outputs) = self.compute_vector_node(node) {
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
        if let Some(outputs) = self.compute_tree_node(node) {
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


}

pub fn evaluate_graph(graph: &BlueprintGraph) -> EvaluationResult {
    let started = Instant::now();
    let mut evaluator = Evaluator::new(graph);
    evaluator.prepare_scalar_expressions();
    evaluator.run();
    EvaluationResult {
        meshes: evaluator.meshes,
        curves: evaluator.curves,
        diagnostics: evaluator.diagnostics,
        timings: evaluator.timings,
        total_duration_ms: started.elapsed().as_secs_f64() * 1000.0,
        // Legacy field: the retired `freecad.sync` node never requests a sync.
        freecad_sync_requested: false,
        step_export_path: evaluator.step_export_path,
        nurbs_solids: evaluator.nurbs_solids,
        nurbs_curves: evaluator.nurbs_curves,
    }
}

#[cfg(test)]
mod tests;
