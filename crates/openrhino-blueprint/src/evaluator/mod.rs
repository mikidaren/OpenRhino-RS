//! Graph evaluator: exec pins drive construction order, pure nodes are
//! evaluated lazily on demand (UE Blueprint "pure function" style) with
//! memoization.

mod curves;
mod lists;
mod math;
mod nurbs_subd;
mod panel_arch;
mod rhino_v9_nodes;
mod solids;
mod transforms;

use std::collections::{hash_map::Entry, HashMap, HashSet};
use std::time::Instant;

#[cfg(test)]
use openrhino_geom::make_box;
use openrhino_geom::{Curve, CurveKind, Plane, TriMesh, Vec3};
use openrhino_nurbs::{BrepSolid, NurbsCurve, NurbsSurface};

use crate::catalog::node_catalog;
use crate::graph::{BlueprintGraph, EvalDiagnostic, EvaluationResult, NodeInstance, NodeTiming, Wire};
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

/// Styling inherited by exact geometry from `transform.set_color` /
/// `material.pbr` nodes upstream of an output (a `BrepSolid` carries no
/// material of its own).
#[derive(Default)]
struct BrepStyle {
    color: Option<[u8; 3]>,
    pbr: Option<(f32, f32, f32)>,
}

/// Clamps one RGB channel (given as a float) into `0..=255`.
fn color_channel_from(value: f64, fallback: f64) -> u8 {
    finite_or(value, fallback).round().clamp(0.0, 255.0) as u8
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
        PinType::NurbsCurve => PinValue::NurbsCurve(empty_nurbs_curve()),
        PinType::NurbsSurface => PinValue::NurbsSurface(empty_nurbs_surface()),
        PinType::Brep => PinValue::Brep(empty_brep()),
        PinType::BrepList => PinValue::BrepList(Vec::new()),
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
    incoming: HashMap<(String, String), &'a Wire>,
    outgoing: HashMap<(String, String), Vec<String>>,
    cache: HashMap<(String, String), PinValue>,
    visiting: HashSet<String>,
    diagnostics: Vec<EvalDiagnostic>,
    timings: Vec<NodeTiming>,
    meshes: Vec<TriMesh>,
    curves: Vec<Curve>,
    nurbs_solids: Vec<BrepSolid>,
    nurbs_curves: Vec<NurbsCurve>,
    exec_steps: usize,
    exec_limit_reported: bool,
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
            let mut node = node.clone();
            // `transform.translate` is the documented name for the
            // translate node; the catalog calls it `transform.move`.
            if node.kind == "transform.translate" {
                node.kind = "transform.move".to_string();
            }
            nodes.insert(node.id.clone(), node);
        }
        let mut incoming: HashMap<(String, String), &'a Wire> = HashMap::new();
        let mut outgoing: HashMap<(String, String), Vec<String>> = HashMap::new();
        let mut diagnostics = Vec::new();
        for wire in &graph.wires {
            // Match Web: preserve the first saved data source. A list-valued
            // pin does not imply concatenation. Exec continues to fan out.
            match incoming.entry((wire.to_node.clone(), wire.to_pin.clone())) {
                Entry::Vacant(entry) => {
                    entry.insert(wire);
                }
                Entry::Occupied(entry) if wire.to_pin != "exec" => {
                    let port = nodes
                        .get(&wire.to_node)
                        .and_then(|target| catalog.get(&target.kind))
                        .and_then(|spec| spec.inputs.iter().find(|p| p.id == wire.to_pin));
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
            catalog,
            nodes,
            incoming,
            outgoing,
            cache: HashMap::new(),
            visiting: HashSet::new(),
            diagnostics,
            timings: Vec::new(),
            meshes: Vec::new(),
            curves: Vec::new(),
            nurbs_solids: Vec::new(),
            nurbs_curves: Vec::new(),
            exec_steps: 0,
            exec_limit_reported: false,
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
                self.execute_viewport_dispatch(&node);
                self.follow_exec(&node.id, "exec");
            }
            "output.nurbs_brep" => {
                self.execute_nurbs_brep(&node);
                self.follow_exec(&node.id, "exec");
            }
            "output.curve_preview" => {
                let value = self.resolve_input(&node, "curve");
                let entries: Vec<PinValue> = match value {
                    PinValue::Curve(curve) => vec![PinValue::Curve(curve)],
                    PinValue::CurveList(list) => list.into_iter().map(PinValue::Curve).collect(),
                    PinValue::NurbsCurve(curve) => vec![PinValue::NurbsCurve(curve)],
                    _ => Vec::new(),
                };
                let mut pushed = false;
                for entry in entries {
                    match entry {
                        PinValue::Curve(curve) => {
                            if !curve.points.is_empty() {
                                // First-class passthrough: the preview also
                                // carries the exact NURBS representation.
                                if let Some(nurbs) =
                                    pin_as_nurbs_curve(&PinValue::Curve(curve.clone()))
                                {
                                    self.nurbs_curves.push(nurbs);
                                }
                                self.curves.push(curve);
                                pushed = true;
                            }
                        }
                        PinValue::NurbsCurve(curve) => {
                            if curve.control_points.is_empty() {
                                continue;
                            }
                            self.curves.push(nurbs_curve_to_curve(&curve, 64));
                            self.nurbs_curves.push(curve);
                            pushed = true;
                        }
                        _ => {}
                    }
                }
                if !pushed {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "output.curve_preview expected a non-empty Curve input.".to_string(),
                    );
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
            // Retired legacy node (removed from the visible catalog):
            // no-op passthrough for old graphs — downstream exec still
            // runs, but no sync is ever requested.
            "freecad.sync" => {
                self.follow_exec(&node.id, "exec");
            }
            "input.float_slider"
            | "input.int_slider"
            | "input.bool_toggle"
            | "input.vec3"
            | "input.plane"
            | "math.add"
            | "math.sub"
            | "math.mul"
            | "math.div"
            | "math.pow"
            | "math.lerp"
            | "math.clamp"
            | "math.remap"
            | "math.sin_cos"
            | "math.make_vec3"
            | "math.break_vec3"
            | "math.graph_mapper"
            | "curve.line"
            | "curve.circle"
            | "curve.rectangle"
            | "curve.polygon"
            | "curve.arc"
            | "curve.helix"
            | "curve.nurbs_wave"
            | "curve.arc_plane"
            | "curve.circle_plane"
            | "curve.rectangle_plane"
            | "curve.polyline"
            | "curve.nurbs_points"
            | "curve.rotate_axis"
            | "solid.box"
            | "solid.cylinder"
            | "solid.sphere"
            | "solid.cone"
            | "solid.torus"
            | "solid.plane"
            | "solid.extrude"
            | "solid.revolve"
            | "solid.pipe"
            | "solid.loft_tower"
            | "solid.beam"
            | "solid.sweep_rect"
            | "solid.loft_sections"
            | "transform.move"
            | "transform.rotate_z"
            | "transform.rotate_axis"
            | "transform.scale"
            | "transform.twist"
            | "transform.bend"
            | "transform.taper"
            | "transform.stretch"
            | "transform.shear"
            | "transform.cage_edit"
            | "transform.linear_array"
            | "transform.polar_array"
            | "transform.mirror"
            | "transform.merge"
            | "list.range"
            | "list.series"
            | "list.length"
            | "list.get_float"
            | "list.remap"
            | "list.eval_expr"
            | "list.make_vec3"
            | "list.curve_divide"
            | "list.beams_between"
            | "list.copy_to_points"
            | "list.loft_curve_list"
            | "list.polyline_from_points"
            | "list.nurbs_from_points"
            | "nurbs.cylinder"
            | "nurbs.sphere"
            | "nurbs.torus"
            | "nurbs.revolve"
            | "nurbs.loft"
            | "nurbs.sweep1"
            | "nurbs.extrude"
            | "nurbs.curve_high_degree"
            | "nurbs.crv_2view"
            | "nurbs.blend_curves"
            | "nurbs.rebuild_curve"
            | "nurbs.perp_frames"
            | "nurbs.sweep2"
            | "nurbs.network_srf"
            | "nurbs.blend_srf"
            | "nurbs.planar_trimmed"
            | "nurbs.trim_srf"
            | "nurbs.project_curve"
            | "nurbs.offset_shell"
            | "subd.box"
            | "subd.sphere"
            | "subd.cylinder"
            | "subd.torus"
            | "subd.extrude_box"
            | "subd.to_nurbs_box"
            | "transform.set_color"
            | "panel.shell"
            | "panel.quad_grid"
            | "panel.diagrid"
            | "panel.diagrid_brep"
            | "panel.hex_grid"
            | "panel.louvers"
            | "arch.box_frame"
            | "arch.window_bay"
            | "arch.fluted_pier"
            | "arch.tapered_piloti"
            | "arch.wall_openings"
            | "arch.stair_flight"
            | "arch.extrude_profile"
            | "list.array_2d"
            | "list.collect_curves"
            | "list.collect_curves_dynamic"
            | "list.collect_geometry"
            | "transform.scale_xyz"
            | "solid.chamfer_box"
            | "arch.level_stack"
            | "transform.color_pattern"
            | "material.pbr"
            | "solid.boolean_union"
            | "solid.boolean_difference"
            | "solid.boolean_intersection"
            | "solid.slice_plane"
            | "solid.fillet_edge"
            | "solid.chamfer_edge"
            | "solid.shell"
            | "solid.boolean_split"
            | "solid.ellipsoid"
            | "solid.tcone"
            | "solid.pyramid"
            | "solid.tube"
            | "arch.sweep_profile"
            | "arch.glass_curtain"
            | "block.instance_array"
            | "nurbs.fillet_corner"
            | "nurbs.offset_curve"
            | "nurbs.iso_curve"
            | "nurbs.curvature_sample"
            | "transform.orient"
            | "curve.boolean_2d"
            | "curve.offset_2d_miter"
            | "math.section_props_2d"
            | "curve.shadow_footprint"
            | "solid.code_stair_run"
            | "list.cull_pattern"
            | "list.dispatch"
            | "list.shift"
            | "list.weave"
            | "list.jitter"
            | "list.sub_list"
            | "math.sun_position"
            | "solid.minimal_surface"
            | "solid.tensile_membrane"
            | "solid.space_frame"
            | "solid.louvre_facade"
            | "curve.streamlines_2d"
            | "curve.medial_axis_2d"
            | "math.viewshed_isovist"
            | "math.daylight_factor"
            | "math.una_reach_gravity"
            | "math.una_betweenness"
            | "math.una_closeness_straightness"
            | "math.una_huff_patronage"
            | "solid.commercial_cluster"
            | "math.vga_analysis"
            | "math.axial_analysis"
            | "curve.syntax_agents"
            | "solid.commercial_floorplan"
            | "solid.heatmap_grid" => {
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
            .filter(|n| n.kind == "output.viewport" || n.kind == "output.nurbs_brep")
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
            "No 'event.on_build' or 'output.viewport' node found; nothing to execute.".to_string(),
        );
    }

    // ---- B-Rep passthrough helpers ------------------------------------

    /// True when the node has a wired or parameter-supplied value for
    /// `pin_id`, i.e. the pin is not just sitting on its catalog default.
    fn pin_supplied(&self, node: &NodeInstance, pin_id: &str) -> bool {
        node.params.contains_key(pin_id)
            || self
                .incoming
                .contains_key(&(node.id.clone(), pin_id.to_string()))
    }

    /// Resolves the exact B-Rep payload of a node: an optional `brep`
    /// pin (Brep/BrepList) or, failing that, a `geometry` pin that
    /// already carries exact geometry.
    fn resolve_brep_input(&mut self, node: &NodeInstance) -> Option<Vec<BrepSolid>> {
        self.resolve_brep_source(node)
            .and_then(|value| pin_as_brep_list(&value))
    }

    /// The raw pin value that carries a node's exact geometry.
    fn resolve_brep_source(&mut self, node: &NodeInstance) -> Option<PinValue> {
        for pin in ["brep", "geometry"] {
            if !self.pin_supplied(node, pin) {
                continue;
            }
            let value = self.resolve_input(node, pin);
            if pin_as_brep_list(&value).is_some() {
                return Some(value);
            }
        }
        None
    }

    /// Colour/PBR applied by `transform.set_color` / `material.pbr`
    /// nodes standing between a B-Rep and its output. Read from their
    /// parameters while walking upstream, so exact geometry keeps its
    /// styling even though `PinValue::Brep` carries no material. The
    /// style node closest to the output wins.
    fn inherited_brep_style(&self, node_id: &str, pin_id: &str) -> BrepStyle {
        let mut colors: Vec<Option<[u8; 3]>> = Vec::new();
        let mut pbrs: Vec<Option<(f32, f32, f32)>> = Vec::new();
        let mut cursor = (node_id.to_string(), pin_id.to_string());
        for _ in 0..16 {
            let Some(&wire) = self.incoming.get(&cursor) else {
                break;
            };
            if let Some(upstream) = self.nodes.get(&wire.from_node) {
                match upstream.kind.as_str() {
                    "transform.set_color" => {
                        if upstream.params.contains_key("r")
                            || upstream.params.contains_key("g")
                            || upstream.params.contains_key("b")
                        {
                            let channel = |pin: &str, fallback: f64| {
                                upstream
                                    .params
                                    .get(pin)
                                    .and_then(PinValue::as_f64)
                                    .map(|v| color_channel_from(v, fallback))
                            };
                            colors.push(Some([
                                channel("r", 220.0).unwrap_or(220),
                                channel("g", 220.0).unwrap_or(220),
                                channel("b", 225.0).unwrap_or(225),
                            ]));
                        } else {
                            colors.push(None);
                        }
                        pbrs.push(None);
                    }
                    "material.pbr" => {
                        let rgb = ["r", "g", "b"].iter().all(|pin| {
                            upstream
                                .params
                                .get(*pin)
                                .and_then(PinValue::as_f64)
                                .is_some_and(|v| v >= 0.0)
                        });
                        colors.push(rgb.then(|| {
                            [
                                color_channel_from(
                                    upstream.params["r"].as_f64().unwrap_or(0.0),
                                    0.0,
                                ),
                                color_channel_from(
                                    upstream.params["g"].as_f64().unwrap_or(0.0),
                                    0.0,
                                ),
                                color_channel_from(
                                    upstream.params["b"].as_f64().unwrap_or(0.0),
                                    0.0,
                                ),
                            ]
                        }));
                        if upstream.params.contains_key("opacity")
                            || upstream.params.contains_key("roughness")
                            || upstream.params.contains_key("metalness")
                        {
                            let read = |pin: &str, fallback: f64| {
                                upstream
                                    .params
                                    .get(pin)
                                    .and_then(PinValue::as_f64)
                                    .unwrap_or(fallback) as f32
                            };
                            pbrs.push(Some((
                                read("opacity", 1.0),
                                read("roughness", 0.55),
                                read("metalness", 0.0),
                            )));
                        } else {
                            pbrs.push(None);
                        }
                    }
                    _ => {}
                }
            }
            cursor = (wire.from_node.clone(), wire.from_pin.clone());
        }
        BrepStyle {
            color: colors.into_iter().flatten().next(),
            pbr: pbrs.into_iter().flatten().next(),
        }
    }

    /// Colour, layer and PBR styling shared by the viewport and the
    /// dedicated NURBS/B-Rep output node.
    fn styled_brep_meshes(
        &mut self,
        node: &NodeInstance,
        source_pin: &str,
        breps: &[BrepSolid],
        explicit_color: bool,
    ) -> Vec<TriMesh> {
        let name = self.in_string(node, "name");
        let layer = self.in_string(node, "layer");
        // Only an explicitly supplied colour overrides the inherited one;
        // missing r/g/b pins must not silently paint the solid black.
        let explicit_rgb = explicit_color.then(|| {
            (
                clamp_u8(self.in_i64(node, "r")),
                clamp_u8(self.in_i64(node, "g")),
                clamp_u8(self.in_i64(node, "b")),
            )
        });
        let style = self.inherited_brep_style(&node.id, source_pin);
        let node_pbr = if self.pin_supplied(node, "opacity")
            || self.pin_supplied(node, "roughness")
            || self.pin_supplied(node, "metalness")
        {
            Some((
                self.pbr_channel(node, "opacity", 1.0),
                self.pbr_channel(node, "roughness", 0.55),
                self.pbr_channel(node, "metalness", 0.0),
            ))
        } else {
            None
        };
        let pbr = node_pbr.or(style.pbr);
        let multiple = breps.len() > 1;

        breps
            .iter()
            .enumerate()
            .map(|(index, brep)| {
                let mut mesh = brep_tessellation(brep);
                if !name.trim().is_empty() {
                    mesh.name = if multiple && index > 0 {
                        format!("{name} {index}")
                    } else {
                        name.clone()
                    };
                } else if !brep.name.trim().is_empty() {
                    mesh.name = if multiple && index > 0 {
                        format!("{} {index}", brep.name)
                    } else {
                        brep.name.clone()
                    };
                } else if mesh.name.trim().is_empty() {
                    mesh.name = "Brep".to_string();
                }
                if !layer.trim().is_empty() {
                    mesh.layer = layer.clone();
                } else if mesh.layer.trim().is_empty() {
                    mesh.layer = "Default".to_string();
                }
                match explicit_rgb {
                    Some(rgb) if rgb != (0, 0, 0) => mesh.color = [rgb.0, rgb.1, rgb.2],
                    _ => {
                        if let Some(color) = style.color {
                            mesh.color = color;
                        }
                    }
                }
                if let Some((opacity, roughness, metalness)) = pbr {
                    mesh = mesh.with_pbr(opacity, roughness, metalness);
                }
                if mesh.id.trim().is_empty() {
                    mesh.id = format!("{}-{index}", node.id);
                }
                mesh
            })
            .collect()
    }

    /// Reads a PBR channel from the node's own params/wires, falling
    /// back to `fallback` when the pin is absent (catalog gaps aside).
    fn pbr_channel(&mut self, node: &NodeInstance, pin: &str, fallback: f32) -> f32 {
        if self.pin_supplied(node, pin) {
            finite_or(self.in_f64(node, pin), fallback as f64) as f32
        } else {
            fallback
        }
    }

    /// Executes `output.nurbs_brep`: pushes the exact solids into
    /// `nurbs_solids` and their styled tessellations into `meshes`.
    fn execute_nurbs_brep(&mut self, node: &NodeInstance) {
        for pin in ["brep", "geometry"] {
            if !self.pin_supplied(node, pin) {
                continue;
            }
            let value = self.resolve_input(node, pin);
            let Some(mut list) = pin_as_brep_list(&value) else {
                continue;
            };
            list.retain(|brep| !brep.faces.is_empty());
            if list.is_empty() {
                self.diagnose(
                    Some(&node.id),
                    "warning",
                    "output.nurbs_brep received a B-Rep with no faces.".to_string(),
                );
                return;
            }
            let explicit_color = ["r", "g", "b"]
                .iter()
                .any(|pin| self.pin_supplied(node, pin));
            let styled = self.styled_brep_meshes(node, pin, &list, explicit_color);
            self.nurbs_solids.extend(list);
            self.meshes.extend(styled);
            return;
        }
        self.diagnose(
            Some(&node.id),
            "warning",
            "output.nurbs_brep received no B-Rep input.".to_string(),
        );
    }

    /// `output.viewport` dispatch: exact B-Rep inputs are pushed as
    /// solids with tessellated meshes; mesh inputs keep the legacy path.
    fn execute_viewport_dispatch(&mut self, node: &NodeInstance) {
        let explicit_color = ["r", "g", "b"]
            .iter()
            .any(|pin| self.pin_supplied(node, pin));

        let mut has_mesh_input = false;
        let mut pushed = false;

        for pin in ["brep", "geometry"] {
            if !self.pin_supplied(node, pin) {
                continue;
            }
            let value = self.resolve_input(node, pin);
            if matches!(&value, PinValue::Geometry(_) | PinValue::GeometryList(_)) {
                has_mesh_input = true;
                continue;
            }
            let Some(list) = pin_as_brep_list(&value) else {
                continue;
            };
            let list: Vec<BrepSolid> = list
                .into_iter()
                .filter(|brep| !brep.faces.is_empty())
                .collect();
            if list.is_empty() {
                continue;
            }
            let styled = self.styled_brep_meshes(node, pin, &list, explicit_color);
            self.nurbs_solids.extend(list);
            self.meshes.extend(styled);
            pushed = true;
        }

        // Mesh inputs keep the legacy viewport path; so does a viewport
        // with nothing wired at all (it produces the legacy warning).
        // Exact B-Rep geometry is fully handled above, so the legacy
        // path would only duplicate it as an empty default mesh.
        if has_mesh_input || !pushed {
            self.execute_viewport(node);
        }
    }

    /// Transform/styling nodes given a B-Rep: instead of flattening the
    /// exact geometry to a tessellated mesh, they map the exact solid
    /// (`translate`/`rotate_z`/`scale`) or pass it straight through
    /// (`set_color`/`material.pbr` — their colour and PBR parameters are
    /// picked up by the output node from the wire's upstream chain).
    fn compute_brep_transform_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let brep_aware = matches!(
            node.kind.as_str(),
            "transform.move"
                | "transform.translate"
                | "transform.rotate_z"
                | "transform.scale"
                | "transform.set_color"
                | "material.pbr"
        );
        if !brep_aware {
            return None;
        }
        // Remember whether the input was a single solid so the output
        // keeps the caller's exact value shape (`Brep` stays `Brep`).
        let single = matches!(self.resolve_brep_source(node), Some(PinValue::Brep(_)));
        let breps = self.resolve_brep_input(node)?;

        let transformed: Vec<BrepSolid> = match node.kind.as_str() {
            "transform.move" | "transform.translate" => {
                let offset = self.in_vec3(node, "offset");
                breps.iter().map(|b| b.translate(offset)).collect()
            }
            "transform.rotate_z" => {
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                let center = self.in_vec3(node, "center");
                breps
                    .iter()
                    .map(|b| b.rotate_axis(center, Vec3::unit_z(), angle))
                    .collect()
            }
            "transform.scale" => {
                let factor = self.in_vec3(node, "factor");
                let center = self.in_vec3(node, "center");
                breps.iter().map(|b| b.scale(factor, center)).collect()
            }
            _ => breps,
        };
        let named = self.in_string(node, "name");
        let mut transformed: Vec<BrepSolid> = transformed
            .into_iter()
            .map(|mut brep| {
                if !named.trim().is_empty() {
                    brep.name = named.clone();
                }
                brep
            })
            .collect();
        let value = if single && transformed.len() == 1 {
            PinValue::Brep(transformed.remove(0))
        } else {
            PinValue::BrepList(transformed)
        };
        Some(vec![("geometry".to_string(), value)])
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
        // Legacy field: the retired `freecad.sync` node never requests a sync.
        freecad_sync_requested: false,
        step_export_path: evaluator.step_export_path,
        nurbs_solids: evaluator.nurbs_solids,
        nurbs_curves: evaluator.nurbs_curves,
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
                graph.name,
                mesh.name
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
        assert_eq!(presets.len(), 5);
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
        assert!(!result.freecad_sync_requested);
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
            .find(|g| g.name == "Mechanical Flange")
            .expect("flange preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "FlangeBody"));
        assert!(has_mesh(&result, "BoltPattern"));
        assert!(!result.freecad_sync_requested);
    }

    #[test]
    fn legacy_freecad_sync_node_is_noop_passthrough() {
        // Old graphs may still contain the retired `freecad.sync` node:
        // it must load, pass exec through to downstream nodes, produce
        // no error, and never request a sync.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Legacy FreeCAD Test".to_string(),
            description: "Legacy retired node passthrough".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "legacy_sync",
                    "freecad.sync",
                    vec![("enabled", PinValue::Bool(true))],
                ),
                node(
                    "vp_after",
                    "output.viewport",
                    vec![
                        (
                            "geometry",
                            PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())),
                        ),
                        ("name", PinValue::String("AfterLegacy".to_string())),
                    ],
                ),
            ],
            wires: vec![
                wire("w1", "event", "exec", "legacy_sync", "exec"),
                wire("w2", "legacy_sync", "exec", "vp_after", "exec"),
            ],
        };
        // Legacy graph load: JSON round-trip parses the retired kind.
        let text = serde_json::to_string(&graph).unwrap();
        let loaded: BlueprintGraph = serde_json::from_str(&text).unwrap();
        let result = evaluate_graph(&loaded);
        assert_no_errors(&result);
        assert!(has_mesh(&result, "AfterLegacy"));
        assert!(!result.freecad_sync_requested);
    }

    fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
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
        assert!(
            (max_x - min_x - 4.0).abs() < 1e-4,
            "box width {min_x}..{max_x}"
        );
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
        assert_bbox(&mesh, Vec3::new(8.0, -2.0, 5.0), Vec3::new(12.0, 2.0, 8.0));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 12.0 && volume < 12.6, "volume {volume}");

        // No params: catalog defaults radius 4, height 10, segments 24.
        let mesh = single_mesh(&solid_viewport_graph("cone", "solid.cone", vec![]));
        assert_eq!(mesh.triangle_count(), 48);
        assert_bbox(&mesh, Vec3::new(-4.0, -4.0, 0.0), Vec3::new(4.0, 4.0, 10.0));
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
        assert_bbox(&mesh, Vec3::new(7.5, -2.5, 4.5), Vec3::new(12.5, 2.5, 5.5));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 8.0 && volume < 9.9, "volume {volume}");

        // No params: catalog defaults major 6, minor 1.8, 28 x 16.
        let mesh = single_mesh(&solid_viewport_graph("torus", "solid.torus", vec![]));
        assert_eq!(mesh.triangle_count(), 2 * 28 * 16);
        assert_bbox(&mesh, Vec3::new(-7.8, -7.8, -1.8), Vec3::new(7.8, 7.8, 1.8));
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
                (normal.x).abs() < 1e-6 && (normal.y).abs() < 1e-6 && (normal.z - 1.0).abs() < 1e-6,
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
    fn r6_solid_primitives_tessellate() {
        let ellipsoid = single_mesh(&solid_viewport_graph(
            "ellipsoid",
            "solid.ellipsoid",
            vec![
                ("rx", PinValue::Float(2.0)),
                ("ry", PinValue::Float(1.0)),
                ("rz", PinValue::Float(1.5)),
            ],
        ));
        let bbox = ellipsoid.bounding_box();
        assert!(bbox.min.x >= -2.001 && bbox.max.x <= 2.001, "{bbox:?}");
        assert!(bbox.min.y >= -1.001 && bbox.max.y <= 1.001, "{bbox:?}");
        assert!(bbox.min.z >= -1.501 && bbox.max.z <= 1.501, "{bbox:?}");
        assert!(bbox.max.z > 1.4, "ellipsoid lost its z extent: {bbox:?}");

        let cone = single_mesh(&solid_viewport_graph(
            "tcone",
            "solid.tcone",
            vec![
                ("bottom_radius", PinValue::Float(2.0)),
                ("top_radius", PinValue::Float(1.0)),
                ("height", PinValue::Float(3.0)),
            ],
        ));
        assert_bbox(&cone, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));

        let pyramid = single_mesh(&solid_viewport_graph(
            "pyramid",
            "solid.pyramid",
            vec![
                ("sides", PinValue::Int(4)),
                ("radius", PinValue::Float(2.0)),
                ("height", PinValue::Float(3.0)),
            ],
        ));
        assert_bbox(
            &pyramid,
            Vec3::new(-2.0, -2.0, 0.0),
            Vec3::new(2.0, 2.0, 3.0),
        );

        let tube = single_mesh(&solid_viewport_graph(
            "tube",
            "solid.tube",
            vec![
                ("outer_radius", PinValue::Float(2.0)),
                ("inner_radius", PinValue::Float(1.0)),
                ("height", PinValue::Float(3.0)),
            ],
        ));
        assert_bbox(&tube, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));
    }

    #[test]
    fn r6_solid_editing_nodes() {
        let box_mesh = || PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero()));
        let base_volume = openrhino_geom::mesh_volume_and_area(&make_box(
            2.0,
            2.0,
            2.0,
            Vec3::zero(),
        ))
        .0;

        let filleted = single_mesh(&solid_viewport_graph(
            "fillet",
            "solid.fillet_edge",
            vec![
                ("geometry", box_mesh()),
                ("radius", PinValue::Float(0.2)),
                ("segments", PinValue::Int(3)),
            ],
        ));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&filleted);
        assert!(volume > 0.0 && volume < base_volume, "fillet volume {volume}");

        let chamfered = single_mesh(&solid_viewport_graph(
            "chamfer",
            "solid.chamfer_edge",
            vec![
                ("geometry", box_mesh()),
                ("distance", PinValue::Float(0.2)),
            ],
        ));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&chamfered);
        assert!(
            volume > 0.0 && volume < base_volume,
            "chamfer volume {volume}"
        );

        let shelled = single_mesh(&solid_viewport_graph(
            "shell",
            "solid.shell",
            vec![
                ("geometry", box_mesh()),
                ("thickness", PinValue::Float(0.2)),
            ],
        ));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&shelled);
        assert!(volume > 0.0 && volume < base_volume, "shell volume {volume}");

        // Boolean split partitions a box into outside/inside pieces.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Boolean Split Test".to_string(),
            description: "Box split by an overlapping box".to_string(),
            nodes: vec![
                node(
                    "a",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "b",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(1.0, 0.0, 0.0))),
                    ],
                ),
                node("split", "solid.boolean_split", vec![]),
                node(
                    "vp_out",
                    "output.viewport",
                    vec![("name", PinValue::String("Outside".to_string()))],
                ),
                node(
                    "vp_in",
                    "output.viewport",
                    vec![("name", PinValue::String("Inside".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "a", "geometry", "split", "a"),
                wire("w2", "b", "geometry", "split", "b"),
                wire("w3", "split", "outside", "vp_out", "geometry"),
                wire("w4", "split", "inside", "vp_in", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 2);
        let volume_of = |name: &str| {
            let mesh = result.meshes.iter().find(|m| m.name == name).unwrap();
            openrhino_geom::mesh_volume_and_area(mesh).0
        };
        let (outside, inside) = (volume_of("Outside"), volume_of("Inside"));
        assert!(outside > 1.0, "outside volume {outside}");
        assert!(inside > 1.0, "inside volume {inside}");
        assert!(
            ((outside + inside) - base_volume).abs() < 0.2,
            "split volumes {outside} + {inside}"
        );
    }

    #[test]
    fn r6_udt_deformation_nodes() {
        // Taper: the top of a 4-tall box collapses onto the centre axis.
        let tapered = single_mesh(&solid_viewport_graph(
            "taper",
            "transform.taper",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 4.0, Vec3::zero())),
                ),
                ("top_scale", PinValue::Float(0.0)),
            ],
        ));
        let bbox = tapered.bounding_box();
        assert!((bbox.max.z - 2.0).abs() < 1e-4, "{bbox:?}");
        assert!((bbox.max.x - 1.0).abs() < 1e-4, "{bbox:?}");
        assert!((bbox.min.x + 1.0).abs() < 1e-4, "{bbox:?}");

        // Stretch along +X doubles the X coordinate (anchored at the origin).
        let stretched = single_mesh(&solid_viewport_graph(
            "stretch",
            "transform.stretch",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::new(2.0, 0.0, 0.0))),
                ),
                ("factor", PinValue::Float(2.0)),
                ("origin", PinValue::Vec3(Vec3::zero())),
                ("axis", PinValue::Vec3(Vec3::unit_x())),
            ],
        ));
        assert_bbox(
            &stretched,
            Vec3::new(2.0, -1.0, -1.0),
            Vec3::new(6.0, 1.0, 1.0),
        );

        // Shear: X offset grows by shear_x per unit height above the base.
        let sheared = single_mesh(&solid_viewport_graph(
            "shear",
            "transform.shear",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())),
                ),
                ("shear_x", PinValue::Float(0.5)),
                ("shear_y", PinValue::Float(0.0)),
            ],
        ));
        assert_bbox(
            &sheared,
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(2.0, 1.0, 1.0),
        );

        // Bend: a 90 degree bend keeps Z and pulls the far X end into -Y.
        let bent = single_mesh(&solid_viewport_graph(
            "bend",
            "transform.bend",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(4.0, 0.4, 0.4, Vec3::new(2.0, 0.0, 0.0))),
                ),
                ("angle_deg", PinValue::Float(90.0)),
            ],
        ));
        let bbox = bent.bounding_box();
        assert!((bbox.min.z + 0.2).abs() < 1e-3, "{bbox:?}");
        assert!((bbox.max.z - 0.2).abs() < 1e-3, "{bbox:?}");
        assert!(bbox.max.x <= 4.0 + 1e-3, "{bbox:?}");
        assert!(bbox.min.y < -1.5, "bend should curve into -Y: {bbox:?}");

        // Cage edit: uniform control offsets translate every vertex.
        let caged = single_mesh(&solid_viewport_graph(
            "cage",
            "transform.cage_edit",
            vec![
                (
                    "geometry",
                    PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())),
                ),
                ("origin", PinValue::Vec3(Vec3::new(-1.0, -1.0, -1.0))),
                ("size", PinValue::Vec3(Vec3::new(2.0, 2.0, 2.0))),
                ("degree_x", PinValue::Int(1)),
                ("degree_y", PinValue::Int(1)),
                ("degree_z", PinValue::Int(1)),
                (
                    "displacements",
                    PinValue::Vec3List(vec![Vec3::new(0.0, 0.0, 1.0); 8]),
                ),
            ],
        ));
        assert_bbox(&caged, Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 2.0));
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
    fn graph_mapper_shapes_a_float_list() {
        fn values(graph: &BlueprintGraph, id: &str) -> Vec<f64> {
            match Evaluator::new(graph).evaluate_output(id, "values") {
                PinValue::FloatList(list) => list,
                other => panic!("expected FloatList from '{id}', got {other:?}"),
            }
        }
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Graph Mapper".to_string(),
            description: "math.graph_mapper".to_string(),
            nodes: vec![
                node(
                    "bezier",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("kind", PinValue::String("bezier".to_string())),
                        ("p0", PinValue::Float(0.5)),
                        ("p1", PinValue::Float(0.5)),
                    ],
                ),
                node(
                    "gaussian",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("kind", PinValue::String("gaussian".to_string())),
                        ("p0", PinValue::Float(0.5)),
                        ("p1", PinValue::Float(0.2)),
                    ],
                ),
                node(
                    "sine",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 1.0])),
                        ("kind", PinValue::String("sine".to_string())),
                        ("p0", PinValue::Float(0.0)),
                        ("p1", PinValue::Float(0.5)),
                    ],
                ),
                node(
                    "power",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("kind", PinValue::String("power".to_string())),
                        ("p0", PinValue::Float(2.0)),
                        ("p1", PinValue::Float(0.0)),
                    ],
                ),
                node(
                    "unknown",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![1.0, 2.0, 3.0])),
                        ("kind", PinValue::String("spiral".to_string())),
                    ],
                ),
                node(
                    "default_kind",
                    "math.graph_mapper",
                    vec![("values", PinValue::FloatList(vec![0.0, 10.0]))],
                ),
            ],
            wires: Vec::new(),
        };

        // bezier with p0 = p1 = 0.5 is the identity over normalized input.
        let bezier = values(&graph, "bezier");
        assert_eq!(bezier.len(), 3);
        assert!((bezier[0] - 0.0).abs() < 1e-6);
        assert!((bezier[1] - 0.5).abs() < 1e-6);
        assert!((bezier[2] - 1.0).abs() < 1e-6);

        // gaussian peaks at the middle (t = 0.5 = p0) and falls off.
        let gaussian = values(&graph, "gaussian");
        assert!(gaussian[1] > gaussian[0] && gaussian[1] > gaussian[2]);
        assert!((gaussian[1] - 1.0).abs() < 1e-6);

        // sine from 0 to pi at t = 0..1 gives 0 and 1.
        let sine = values(&graph, "sine");
        assert!((sine[0] - 0.0).abs() < 1e-6);
        assert!((sine[1] - 1.0).abs() < 1e-6);

        // power t^2 over 0, 0.5, 1 gives 0, 0.25, 1.
        let power = values(&graph, "power");
        assert!((power[0] - 0.0).abs() < 1e-6);
        assert!((power[1] - 0.25).abs() < 1e-6);
        assert!((power[2] - 1.0).abs() < 1e-6);

        // Unknown kind leaves values unchanged.
        let unknown = values(&graph, "unknown");
        assert_eq!(unknown, vec![1.0, 2.0, 3.0]);

        // Missing kind defaults to bezier (identity).
        let default_kind = values(&graph, "default_kind");
        assert!((default_kind[0] - 0.0).abs() < 1e-6);
        assert!((default_kind[1] - 1.0).abs() < 1e-6);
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
                                "[{\"x\":0,\"y\":1,\"z\":2},{\"x\":3,\"y\":4,\"z\":5}]".to_string(),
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
            assert!(
                point.y.abs() < 1e-9,
                "arc point {point:?} leaves the XZ plane"
            );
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
            assert!(
                point.y.abs() < 1e-9,
                "circle point {point:?} leaves the XZ plane"
            );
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
        assert_bbox(&mesh, Vec3::new(-0.2, -0.2, 0.0), Vec3::new(0.2, 0.2, 5.0));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 0.8).abs() < 1e-4, "volume {volume}");

        // No params: catalog defaults are the same vertical 0.4 x 0.4 beam.
        let mesh = single_mesh(&solid_viewport_graph("beam", "solid.beam", vec![]));
        assert_bbox(&mesh, Vec3::new(-0.2, -0.2, 0.0), Vec3::new(0.2, 0.2, 5.0));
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
        assert_bbox(&mesh, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));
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
        assert_bbox(&mesh, Vec3::new(-1.0, -1.0, 2.0), Vec3::new(1.0, 1.0, 4.0));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 8.0).abs() < 1e-4, "volume {volume}");
    }

    #[test]
    fn pin_coercion_helpers_lift_and_tessellate() {
        // pin_as_mesh tessellates a B-Rep with smooth normals.
        let brep = BrepSolid::cylinder(Vec3::zero(), 2.0, 4.0);
        let mesh = pin_as_mesh(&PinValue::Brep(brep.clone())).expect("brep tessellates");
        assert!(mesh_is_valid(&mesh));
        assert!(mesh.triangle_count() > 8);
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        // BrepList tessellates into one merged mesh.
        let merged = pin_as_mesh(&PinValue::BrepList(vec![brep.clone(), brep.clone()]))
            .expect("brep list tessellates");
        assert!(merged.triangle_count() > mesh.triangle_count());

        // pin_as_brep wraps a NurbsSurface into an open single-face solid.
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);
        let solid = pin_as_brep(&PinValue::NurbsSurface(surface)).expect("surface wraps");
        assert_eq!(solid.faces.len(), 1);
        assert!(!solid.closed);

        // pin_as_nurbs_curve lifts a sampled Curve into an exact curve.
        let curve = Curve {
            points: vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let nurbs = pin_as_nurbs_curve(&PinValue::Curve(curve)).expect("curve lifts");
        let (a, b) = nurbs.domain();
        assert_vec_approx(nurbs.evaluate(a), Vec3::zero(), 1e-9);
        assert_vec_approx(nurbs.evaluate(b), Vec3::new(5.0, 0.0, 0.0), 1e-9);
    }

    #[test]
    fn viewport_brep_input_pushes_exact_solid_and_styled_mesh() {
        let brep = BrepSolid::cylinder(Vec3::zero(), 2.0, 5.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Viewport Brep Test".to_string(),
            description: "Exact Brep wired into output.viewport".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "vp",
                    "output.viewport",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("name", PinValue::String("ExactCylinder".to_string())),
                        ("layer", PinValue::String("Nurbs".to_string())),
                        ("r", PinValue::Int(200)),
                        ("g", PinValue::Int(60)),
                        ("b", PinValue::Int(90)),
                    ],
                ),
            ],
            wires: vec![wire("w1", "event", "exec", "vp", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1, "exact solid must be pushed");
        assert!(
            crate::types::brep_solid_eq(&result.nurbs_solids[0], &brep),
            "the pushed solid must be exact, not a reconstruction"
        );
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert_eq!(mesh.name, "ExactCylinder");
        assert_eq!(mesh.layer, "Nurbs");
        assert_eq!(mesh.color, [200, 60, 90]);
        assert!(mesh_is_valid(mesh));
        let (volume, _) = openrhino_geom::mesh_volume_and_area(mesh);
        let expected = std::f64::consts::PI * 2.0 * 2.0 * 5.0;
        assert!(
            volume > expected * 0.9 && volume < expected * 1.1,
            "cylinder volume {volume} vs {expected}"
        );
    }

    #[test]
    fn viewport_brep_pin_outputs_wired_upstream_solid() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Viewport Brep Pin Test".to_string(),
            description: "Exact Brep wired to the optional brep pin".to_string(),
            nodes: vec![
                node(
                    "move",
                    "transform.move",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("offset", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "move", "geometry", "vp", "brep")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1);
        let bbox = result.nurbs_solids[0].bounding_box();
        assert!((bbox.min.z - 2.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 4.0).abs() < 1e-6, "max.z {}", bbox.max.z);
        assert_eq!(result.meshes.len(), 1);
        assert!(mesh_is_valid(&result.meshes[0]));
    }

    #[test]
    fn transform_chain_preserves_brep_exactly() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Brep Transform Chain Test".to_string(),
            description: "move -> rotate_z -> scale on an exact solid".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "move",
                    "transform.move",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("offset", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                    ],
                ),
                node(
                    "rot",
                    "transform.rotate_z",
                    vec![
                        ("angle_deg", PinValue::Float(90.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "scale",
                    "transform.scale",
                    vec![
                        ("factor", PinValue::Vec3(Vec3::new(2.0, 2.0, 2.0))),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "move", "geometry", "rot", "geometry"),
                wire("w3", "rot", "geometry", "scale", "geometry"),
                wire("w4", "scale", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1);
        // (10,0,0) rotated 90 degrees about Z lands on (0,10,0); scaling
        // by 2 around the origin widens the box to +/-2 on every axis.
        let bbox = result.nurbs_solids[0].bounding_box();
        assert!((bbox.min.x + 2.0).abs() < 1e-6, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 2.0).abs() < 1e-6, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - 18.0).abs() < 1e-6, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 22.0).abs() < 1e-6, "max.y {}", bbox.max.y);
        assert!((bbox.min.z + 2.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 2.0).abs() < 1e-6, "max.z {}", bbox.max.z);
        assert_eq!(result.meshes.len(), 1);
        assert!(mesh_is_valid(&result.meshes[0]));
    }

    #[test]
    fn set_color_and_pbr_style_brep_for_viewport() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Brep Styling Test".to_string(),
            description: "set_color and material.pbr pass a Brep through".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "tint",
                    "transform.set_color",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("r", PinValue::Float(210.0)),
                        ("g", PinValue::Float(45.0)),
                        ("b", PinValue::Float(60.0)),
                    ],
                ),
                node(
                    "pbr",
                    "material.pbr",
                    vec![
                        ("opacity", PinValue::Float(0.4)),
                        ("roughness", PinValue::Float(0.2)),
                        ("metalness", PinValue::Float(0.9)),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "tint", "geometry", "pbr", "geometry"),
                wire("w3", "pbr", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(
            result.nurbs_solids.len(),
            1,
            "styling must not drop the Brep"
        );
        assert!(
            crate::types::brep_solid_eq(&result.nurbs_solids[0], &brep),
            "styling must not rebuild the solid"
        );
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert_eq!(mesh.color, [210, 45, 60], "color from set_color");
        assert!(
            (mesh.opacity - 0.4).abs() < 1e-4,
            "opacity {}",
            mesh.opacity
        );
        assert!(
            (mesh.roughness - 0.2).abs() < 1e-4,
            "roughness {}",
            mesh.roughness
        );
        assert!(
            (mesh.metalness - 0.9).abs() < 1e-4,
            "metalness {}",
            mesh.metalness
        );
    }

    #[test]
    fn nurbs_brep_output_node_styles_solids_and_meshes() {
        let cylinder = BrepSolid::cylinder(Vec3::zero(), 1.0, 4.0);
        let cap = BrepSolid::box_solid(Vec3::new(0.0, 0.0, 6.0), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Nurbs Brep Output Test".to_string(),
            description: "output.nurbs_brep with a BrepList".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "nb",
                    "output.nurbs_brep",
                    vec![
                        (
                            "brep",
                            PinValue::BrepList(vec![cylinder.clone(), cap.clone()]),
                        ),
                        ("name", PinValue::String("TwinSolids".to_string())),
                        ("layer", PinValue::String("Exact".to_string())),
                        ("r", PinValue::Int(90)),
                        ("g", PinValue::Int(140)),
                        ("b", PinValue::Int(220)),
                        ("opacity", PinValue::Float(0.5)),
                        ("roughness", PinValue::Float(0.3)),
                        ("metalness", PinValue::Float(0.1)),
                    ],
                ),
            ],
            wires: vec![wire("w1", "event", "exec", "nb", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 2);
        assert!(crate::types::brep_solid_eq(
            &result.nurbs_solids[0],
            &cylinder
        ));
        assert!(crate::types::brep_solid_eq(&result.nurbs_solids[1], &cap));
        assert_eq!(result.meshes.len(), 2);
        for mesh in &result.meshes {
            assert!(mesh_is_valid(mesh));
            assert_eq!(mesh.layer, "Exact");
            assert_eq!(mesh.color, [90, 140, 220]);
            assert!((mesh.opacity - 0.5).abs() < 1e-4);
            assert!((mesh.roughness - 0.3).abs() < 1e-4);
            assert!((mesh.metalness - 0.1).abs() < 1e-4);
        }
        assert_eq!(result.meshes[0].name, "TwinSolids");
        assert_eq!(result.meshes[1].name, "TwinSolids 1");
    }

    #[test]
    fn curve_preview_passes_nurbs_curve_through() {
        let nurbs = NurbsCurve::line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0));
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Nurbs Curve Preview Test".to_string(),
            description: "output.curve_preview with an exact NURBS curve".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "cp",
                    "output.curve_preview",
                    vec![("curve", PinValue::NurbsCurve(nurbs.clone()))],
                ),
            ],
            wires: vec![wire("w1", "event", "exec", "cp", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.curves.len(), 1);
        let preview = &result.curves[0];
        assert_eq!(preview.kind, CurveKind::Nurbs);
        assert_eq!(preview.points.len(), 64);
        assert_vec_approx(preview.points[0], Vec3::zero(), 1e-9);
        assert_vec_approx(preview.points[63], Vec3::new(5.0, 0.0, 0.0), 1e-9);
        assert_eq!(result.nurbs_curves.len(), 1);
        assert_eq!(result.nurbs_curves[0], nurbs);
    }

    #[test]
    fn transform_translate_alias_moves_brep() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Translate Alias Test".to_string(),
            description: "transform.translate aliases transform.move".to_string(),
            nodes: vec![
                node(
                    "shift",
                    "transform.translate",
                    vec![
                        ("geometry", PinValue::Brep(brep)),
                        ("offset", PinValue::Vec3(Vec3::new(0.0, 5.0, 0.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "shift", "geometry", "vp", "geometry")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1);
        let bbox = result.nurbs_solids[0].bounding_box();
        assert!((bbox.min.y - 4.0).abs() < 1e-6, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 6.0).abs() < 1e-6, "max.y {}", bbox.max.y);
    }

    #[test]
    fn scale_curve_similarity_and_nonlinear_refusal() {
        let mut graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Scale profile".to_string(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("rect", "curve.rectangle", vec![
                    ("width", PinValue::Float(4.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ]),
                node("s", "transform.scale", vec![
                    ("factor", PinValue::Vec3(Vec3::new(2.0, 2.0, 2.0))),
                    ("center", PinValue::Vec3(Vec3::new(1.0, 2.0, 0.0))),
                ]),
                node("wall", "solid.extrude", vec![
                    ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                    ("cap", PinValue::Bool(true)),
                ]),
                node("cp", "output.curve_preview", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("a", "event", "exec", "vp", "exec"),
                wire("b", "event", "exec", "cp", "exec"),
                wire("c", "rect", "curve", "s", "geometry"),
                wire("d", "s", "geometry", "wall", "curve"),
                wire("e", "s", "geometry", "cp", "curve"),
                wire("f", "wall", "geometry", "vp", "geometry"),
            ],
        };
        let out = evaluate_graph(&graph);
        assert_no_errors(&out);
        assert_eq!(out.curves[0].kind, CurveKind::Rectangle);
        assert!(out.curves[0].closed);
        assert_eq!(out.meshes.len(), 1);
        let bounds = out.meshes[0].bounding_box();
        assert_vec_approx(bounds.min, Vec3::new(-5.0, -4.0, 0.0), 1e-6);
        assert_vec_approx(bounds.max, Vec3::new(3.0, 0.0, 3.0), 1e-6);
        for (kind, message) in [("transform.scale", "uniform"), ("transform.twist", "Extrude first")] {
            graph.nodes[2] = node("s", kind, vec![("factor", PinValue::Vec3(Vec3::new(1.0, 2.0, 1.0)))]);
            let rejected = evaluate_graph(&graph);
            assert!(rejected.meshes.iter().all(|m| m.positions.is_empty()));
            assert!(rejected.diagnostics.iter().any(|d| d.message.contains(message)));
        }
    }

    #[test]
    fn rotate_axis_preserves_rectangle_for_extrude() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Rotate profile".to_string(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("rect", "curve.rectangle", vec![
                    ("width", PinValue::Float(4.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ]),
                node("rot", "transform.rotate_axis", vec![
                    ("axis", PinValue::Vec3(Vec3::new(0.0, 0.0, 2.0))),
                    ("origin", PinValue::Vec3(Vec3::new(1.0, 2.0, 0.0))),
                    ("angle_deg", PinValue::Float(90.0)),
                ]),
                node("wall", "solid.extrude", vec![
                    ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                    ("cap", PinValue::Bool(true)),
                ]),
                node("cp", "output.curve_preview", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("a", "event", "exec", "vp", "exec"),
                wire("b", "event", "exec", "cp", "exec"),
                wire("c", "rect", "curve", "rot", "geometry"),
                wire("d", "rot", "geometry", "wall", "curve"),
                wire("e", "rot", "geometry", "cp", "curve"),
                wire("f", "wall", "geometry", "vp", "geometry"),
            ],
        };
        let out = evaluate_graph(&graph);
        assert_no_errors(&out);
        assert_eq!(out.curves.len(), 1);
        assert_eq!(out.curves[0].kind, CurveKind::Rectangle);
        assert!(out.curves[0].closed);
        assert_vec_approx(out.curves[0].points[0], Vec3::new(4.0, -1.0, 0.0), 1e-9);
        assert_eq!(out.meshes.len(), 1);
        assert!(mesh_is_valid(&out.meshes[0]));
        let bounds = out.meshes[0].bounding_box();
        assert_vec_approx(bounds.min, Vec3::new(2.0, -1.0, 0.0), 1e-6);
        assert_vec_approx(bounds.max, Vec3::new(4.0, 3.0, 3.0), 1e-6);
    }

    #[test]
    fn move_polymorphic_curve_rectangle_to_extrude_and_geometry_preserved() {
        // Curve case: Rectangle -> Move -> Extrude. The Move input pin is
        // catalogued as Geometry, but the wired value is a Curve, so Move
        // must return the translated Curve (closed/kind intact) instead of
        // an empty mesh — otherwise Extrude would receive no profile.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Polymorphic Move Curve Test".to_string(),
            description: "curve.rectangle -> transform.move -> solid.extrude".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "rect",
                    "curve.rectangle",
                    vec![
                        ("center", PinValue::Vec3(Vec3::zero())),
                        ("width", PinValue::Float(4.0)),
                        ("depth", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "move",
                    "transform.move",
                    vec![("offset", PinValue::Vec3(Vec3::new(1.0, 2.0, 5.0)))],
                ),
                node(
                    "extrude",
                    "solid.extrude",
                    vec![
                        ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                        ("cap", PinValue::Bool(true)),
                    ],
                ),
                node("cp", "output.curve_preview", vec![]),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("MovedExtrude".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "event", "exec", "cp", "exec"),
                wire("w3", "rect", "curve", "move", "geometry"),
                wire("w4", "move", "geometry", "extrude", "curve"),
                wire("w5", "move", "geometry", "cp", "curve"),
                wire("w6", "extrude", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        // The moved curve preview proves Move returned a translated Curve
        // with its properties intact, not a flattened/empty mesh.
        assert_eq!(result.curves.len(), 1);
        let moved = &result.curves[0];
        assert_eq!(moved.kind, CurveKind::Rectangle);
        assert!(moved.closed);
        assert_eq!(moved.points.len(), 4);
        assert_vec_approx(moved.points[0], Vec3::new(-1.0, 1.0, 5.0), 1e-9);
        assert_vec_approx(moved.points[2], Vec3::new(3.0, 3.0, 5.0), 1e-9);
        // Extrude consumed that curve: a capped solid from z=5 to z=8 over
        // the translated rectangle footprint (x -1..3, y 1..3).
        assert_eq!(result.meshes.len(), 1);
        assert!(has_mesh(&result, "MovedExtrude"));
        let mesh = &result.meshes[0];
        assert!(mesh_is_valid(mesh));
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x + 1.0).abs() < 1e-6, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 3.0).abs() < 1e-6, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - 1.0).abs() < 1e-6, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 3.0).abs() < 1e-6, "max.y {}", bbox.max.y);
        assert!((bbox.min.z - 5.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 8.0).abs() < 1e-6, "max.z {}", bbox.max.z);

        // Geometry case preserved: a mesh input still moves as Geometry,
        // with normals and mesh properties untouched by the translation.
        let mut source = make_box(2.0, 2.0, 2.0, Vec3::zero());
        source.name = "KeepMe".to_string();
        source.layer = "KeepLayer".to_string();
        source.color = [10, 20, 30];
        let source_normals = source.normals.clone();
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Polymorphic Move Geometry Test".to_string(),
            description: "transform.move on a Geometry mesh".to_string(),
            nodes: vec![
                node(
                    "move",
                    "transform.move",
                    vec![
                        ("geometry", PinValue::Geometry(source)),
                        ("offset", PinValue::Vec3(Vec3::new(0.0, 0.0, 7.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "move", "geometry", "vp", "geometry")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert!(mesh_is_valid(mesh));
        assert_eq!(mesh.name, "KeepMe");
        assert_eq!(mesh.layer, "KeepLayer");
        assert_eq!(mesh.color, [10, 20, 30]);
        assert_eq!(mesh.normals, source_normals, "translation must not touch normals");
        let bbox = mesh.bounding_box();
        assert!((bbox.min.z - 6.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 8.0).abs() < 1e-6, "max.z {}", bbox.max.z);
    }

    #[test]
    fn b1_first_input_survives_reorder_disconnect_and_reload() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Legacy multi-source".into(),
            description: String::new(),
            nodes: vec![
                node("A", "list.series", vec![("start", PinValue::Float(1.0)), ("count", PinValue::Int(2))]),
                node("B", "list.series", vec![("start", PinValue::Float(3.0)), ("count", PinValue::Int(1))]),
                node("count", "list.length", vec![]),
            ],
            wires: vec![
                wire("wa", "A", "values", "count", "values"),
                wire("wb", "B", "values", "count", "values"),
            ],
        };
        for (length, used, ignored) in [(2, "wa", "wb"), (1, "wb", "wa")] {
            let saved = serde_json::to_string(&graph).unwrap();
            let loaded: BlueprintGraph = serde_json::from_str(&saved).unwrap();
            let mut evaluator = Evaluator::new(&loaded);
            assert_eq!(evaluator.evaluate_output("count", "count").as_i64(), Some(length));
            assert_eq!(evaluator.diagnostics.len(), 1);
            let d = &evaluator.diagnostics[0];
            assert_eq!(d.node_id.as_deref(), Some("count"));
            assert_eq!(d.severity, "warning");
            for part in ["count.values", "A.values", "B.values", "FloatList"] {
                assert!(d.message.contains(part));
            }
            assert!(d.message.contains(&format!("first saved wire {used}")));
            assert!(d.message.contains(&format!("Ignored wire {ignored}")));
            assert_eq!(loaded, graph);
            graph.wires.reverse();
        }
        graph.wires.remove(0);
        let mut evaluator = Evaluator::new(&graph);
        assert_eq!(evaluator.evaluate_output("count", "count").as_i64(), Some(1));
        assert!(evaluator.diagnostics.is_empty());
    }

    #[test]
    fn b1_scalar_duplicates_warn_once_per_shadowed_wire_not_exec() {
        let graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Legacy scalar".into(),
            description: String::new(),
            nodes: vec![
                node("count", "list.length", vec![]),
                node("box", "solid.box", vec![]),
                node("event", "event.on_build", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("width", "count", "count", "box", "width"),
                wire("ignored-1", "count", "count", "box", "width"),
                wire("ignored-2", "count", "count", "box", "width"),
                wire("run-1", "event", "exec", "vp", "exec"),
                wire("run-2", "event", "exec", "vp", "exec"),
            ],
        };
        let evaluator = Evaluator::new(&graph);
        assert_eq!(evaluator.diagnostics.len(), 2);
        for (i, d) in evaluator.diagnostics.iter().enumerate() {
            assert!(d.message.contains("box.width"));
            assert!(d.message.contains(&format!("ignored-{}", i + 1)));
        }
    }

    #[test]
    fn extrude_refuses_curve_list_instead_of_using_only_the_first_profile() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Single profile only".into(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("a", "curve.rectangle", vec![]),
                node("b", "curve.rectangle", vec![]),
                node("collect", "list.collect_curves", vec![]),
                node("wall", "solid.extrude", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("exec", "event", "exec", "vp", "exec"),
                wire("output", "wall", "geometry", "vp", "geometry"),
                wire("profiles", "collect", "curves", "wall", "curve"),
            ],
        };
        // Cardinality is a property of the port, not the current list length.
        for count in 0..=2 {
            let result = evaluate_graph(&graph);
            assert!(result.meshes.iter().all(|m| m.positions.is_empty()));
            assert!(result.diagnostics.iter().any(|d| {
                d.node_id.as_deref() == Some("wall")
                    && d.severity == "warning"
                    && d.message.contains("Wire profiles: collect.curves → wall.curve")
                    && d.message.contains("CurveList")
            }));
            if count == 0 {
                graph.wires.push(wire("first", "a", "curve", "collect", "c0"));
            } else if count == 1 {
                graph.wires.push(wire("second", "b", "curve", "collect", "c1"));
            }
        }
    }

    #[test]
    fn extrude_diagnoses_a_mesh_on_a_polymorphic_move_wire() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Extrude requires a curve".to_string(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "move",
                    "transform.move",
                    vec![("geometry", PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())))],
                ),
                node("extrude", "solid.extrude", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "move", "geometry", "extrude", "curve"),
                wire("w3", "extrude", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert!(result.meshes.iter().all(|mesh| mesh.positions.is_empty()));
        assert!(result.diagnostics.iter().any(|d| {
            d.node_id.as_deref() == Some("extrude")
                && d.severity == "error"
                && d.message.contains("received Geometry")
                && d.message.contains("Wire w2: move.geometry → extrude.curve")
        }));
    }

    #[test]
    fn viewport_without_brep_input_keeps_legacy_mesh_path() {
        // A viewport with no exact geometry must behave exactly as
        // before: the legacy geometry path runs, nothing lands in
        // `nurbs_solids`, and no error is raised.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Empty Viewport Test".to_string(),
            description: "No geometry wired".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "event", "exec", "vp", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert!(result.nurbs_solids.is_empty());
        assert!(result.nurbs_curves.is_empty());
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
