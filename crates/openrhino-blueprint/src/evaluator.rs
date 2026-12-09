//! Graph evaluator: exec pins drive construction order, pure nodes are
//! evaluated lazily on demand (UE Blueprint "pure function" style) with
//! memoization.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use openrhino_geom::{
    extrude_curve, loft_curves, make_box, make_cone, make_cylinder, make_plane_surface,
    make_sphere, make_torus, mirror_mesh, pipe_curve, polar_array, revolve_curve, Curve,
    CurveKind, Plane, TriMesh, Vec3,
};
use openrhino_geom::{linear_array, twist_mesh};

use crate::catalog::node_catalog;
use crate::graph::{
    BlueprintGraph, EvalDiagnostic, EvaluationResult, NodeInstance, NodeTiming,
};
use crate::types::{NodeSpec, PinDef, PinType, PinValue};

const MAX_EXEC_STEPS: usize = 256;

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn positive_or(v: f64, fallback: f64) -> f64 {
    let v = finite_or(v, fallback);
    if v > 0.0 {
        v
    } else {
        fallback
    }
}

fn clamp_usize(v: i64, min: usize, max: usize) -> usize {
    v.clamp(min as i64, max as i64) as usize
}

fn clamp_u8(v: i64) -> u8 {
    v.clamp(0, 255) as u8
}

fn empty_curve() -> Curve {
    Curve {
        points: Vec::new(),
        closed: false,
        kind: CurveKind::Polyline,
    }
}

fn empty_mesh() -> TriMesh {
    TriMesh::new("")
}

fn plane_at(center: Vec3) -> Plane {
    Plane::from_origin_normal(center, Vec3::unit_z())
}

fn merge_two(a: TriMesh, b: TriMesh) -> TriMesh {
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
        match node.kind.as_str() {
            // ---- Input --------------------------------------------------
            "input.float_slider" => {
                let value = self.in_f64(node, "value");
                vec![("value".to_string(), PinValue::Float(value))]
            }
            "input.int_slider" => {
                let value = self.in_i64(node, "value");
                vec![("value".to_string(), PinValue::Int(value))]
            }
            "input.bool_toggle" => {
                let value = self.in_bool(node, "value");
                vec![("value".to_string(), PinValue::Bool(value))]
            }
            "input.vec3" => {
                let x = self.in_f64(node, "x");
                let y = self.in_f64(node, "y");
                let z = self.in_f64(node, "z");
                vec![("vec".to_string(), PinValue::Vec3(Vec3::new(x, y, z)))]
            }
            "input.plane" => {
                let origin = self.in_vec3(node, "origin");
                let normal = self.in_vec3(node, "normal");
                let normal =
                    if normal.x.is_finite()
                        && normal.y.is_finite()
                        && normal.z.is_finite()
                        && (normal.x != 0.0 || normal.y != 0.0 || normal.z != 0.0)
                    {
                        normal
                    } else {
                        Vec3::unit_z()
                    };
                vec![(
                    "plane".to_string(),
                    PinValue::Plane(Plane::from_origin_normal(origin, normal)),
                )]
            }
            // ---- Math ---------------------------------------------------
            "math.add" => {
                let result = self.in_f64(node, "a") + self.in_f64(node, "b");
                vec![("result".to_string(), PinValue::Float(result))]
            }
            "math.sub" => {
                let result = self.in_f64(node, "a") - self.in_f64(node, "b");
                vec![("result".to_string(), PinValue::Float(result))]
            }
            "math.mul" => {
                let result = self.in_f64(node, "a") * self.in_f64(node, "b");
                vec![("result".to_string(), PinValue::Float(result))]
            }
            "math.div" => {
                let a = self.in_f64(node, "a");
                let b = self.in_f64(node, "b");
                let result = if b == 0.0 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "math.div: division by zero, returning 0.".to_string(),
                    );
                    0.0
                } else {
                    a / b
                };
                vec![("result".to_string(), PinValue::Float(result))]
            }
            "math.remap" => {
                let value = self.in_f64(node, "value");
                let in_min = self.in_f64(node, "in_min");
                let in_max = self.in_f64(node, "in_max");
                let out_min = self.in_f64(node, "out_min");
                let out_max = self.in_f64(node, "out_max");
                let range = in_max - in_min;
                let result = if range == 0.0 {
                    out_min
                } else {
                    out_min + (value - in_min) / range * (out_max - out_min)
                };
                vec![("result".to_string(), PinValue::Float(result))]
            }
            "math.sin_cos" => {
                let rad = self.in_f64(node, "angle_deg").to_radians();
                vec![
                    ("sin".to_string(), PinValue::Float(rad.sin())),
                    ("cos".to_string(), PinValue::Float(rad.cos())),
                ]
            }
            "math.make_vec3" => {
                let x = self.in_f64(node, "x");
                let y = self.in_f64(node, "y");
                let z = self.in_f64(node, "z");
                vec![("vec".to_string(), PinValue::Vec3(Vec3::new(x, y, z)))]
            }
            "math.break_vec3" => {
                let vec = self.in_vec3(node, "vec");
                vec![
                    ("x".to_string(), PinValue::Float(vec.x)),
                    ("y".to_string(), PinValue::Float(vec.y)),
                    ("z".to_string(), PinValue::Float(vec.z)),
                ]
            }
            // ---- Curve --------------------------------------------------
            "curve.line" => {
                let start = self.in_vec3(node, "start");
                let end = self.in_vec3(node, "end");
                vec![("curve".to_string(), PinValue::Curve(Curve::line(start, end)))]
            }
            "curve.circle" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 256);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::circle(plane_at(center), radius, segments)),
                )]
            }
            "curve.rectangle" => {
                let center = self.in_vec3(node, "center");
                let width = positive_or(self.in_f64(node, "width"), 1.0);
                let depth = positive_or(self.in_f64(node, "depth"), 1.0);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::rectangle(plane_at(center), width, depth)),
                )]
            }
            "curve.polygon" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 128);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::polygon(plane_at(center), radius, sides)),
                )]
            }
            "curve.arc" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let start_deg = finite_or(self.in_f64(node, "start_deg"), 0.0);
                let end_deg = finite_or(self.in_f64(node, "end_deg"), 180.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 256);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::arc(
                        plane_at(center),
                        radius,
                        start_deg,
                        end_deg,
                        segments,
                    )),
                )]
            }
            "curve.helix" => {
                let origin = self.in_vec3(node, "origin");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = finite_or(self.in_f64(node, "height"), 0.0);
                let turns = finite_or(self.in_f64(node, "turns"), 0.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 4, 512);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::helix(origin, radius, height, turns, segments)),
                )]
            }
            "curve.nurbs_wave" => {
                let span = positive_or(self.in_f64(node, "span"), 12.0);
                let height = finite_or(self.in_f64(node, "height"), 0.0);
                let amplitude = finite_or(self.in_f64(node, "amplitude"), 0.0);
                let samples = clamp_usize(self.in_i64(node, "samples"), 4, 512);
                let mut control: Vec<Vec3> = Vec::with_capacity(9);
                for step in 0..=8usize {
                    let t = step as f64 / 8.0;
                    let x = -span / 2.0 + span * t;
                    let arch = height * (std::f64::consts::PI * t).sin();
                    let wave = amplitude
                        * (2.0 * std::f64::consts::PI * t).sin()
                        * (std::f64::consts::PI * t).sin();
                    control.push(Vec3::new(x, 0.0, arch + wave));
                }
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::nurbs_cubic(&control, samples, false)),
                )]
            }
            // ---- Solid --------------------------------------------------
            "solid.box" => {
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_box(width, depth, height, center)),
                )]
            }
            "solid.cylinder" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = positive_or(self.in_f64(node, "height"), 1.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let base = self.in_vec3(node, "base");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_cylinder(radius, height, segments, base)),
                )]
            }
            "solid.sphere" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let u_segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let v_segments = (u_segments / 2).max(3);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_sphere(radius, u_segments, v_segments, center)),
                )]
            }
            "solid.cone" => {
                let radius = positive_or(self.in_f64(node, "radius"), 4.0);
                let height = positive_or(self.in_f64(node, "height"), 10.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let base = self.in_vec3(node, "base");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_cone(radius, height, segments, base)),
                )]
            }
            "solid.torus" => {
                let major_radius = positive_or(self.in_f64(node, "major_radius"), 6.0);
                let minor_radius = positive_or(self.in_f64(node, "minor_radius"), 1.8);
                let u_segments = clamp_usize(self.in_i64(node, "u_segments"), 3, 128);
                let v_segments = clamp_usize(self.in_i64(node, "v_segments"), 3, 128);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_torus(
                        major_radius,
                        minor_radius,
                        u_segments,
                        v_segments,
                        center,
                    )),
                )]
            }
            "solid.plane" => {
                let width = positive_or(self.in_f64(node, "width"), 20.0);
                let depth = positive_or(self.in_f64(node, "depth"), 20.0);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_plane_surface(width, depth, center)),
                )]
            }
            "solid.extrude" => {
                let curve = self.in_curve(node, "curve");
                let direction = self.in_vec3(node, "direction");
                let cap = self.in_bool(node, "cap");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(extrude_curve(&curve, direction, cap)),
                )]
            }
            "solid.revolve" => {
                let curve = self.in_curve(node, "curve");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 360.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(revolve_curve(
                        &curve,
                        Vec3::zero(),
                        Vec3::unit_z(),
                        angle,
                        segments,
                    )),
                )]
            }
            "solid.pipe" => {
                let curve = self.in_curve(node, "curve");
                let radius = positive_or(self.in_f64(node, "radius"), 0.25);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 64);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(pipe_curve(&curve, radius, segments, true)),
                )]
            }
            "solid.loft_tower" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 64);
                let height = finite_or(self.in_f64(node, "height"), 0.0).max(0.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 1, 128);
                let twist_deg = finite_or(self.in_f64(node, "twist_deg"), 0.0);
                let taper = finite_or(self.in_f64(node, "taper"), 1.0).max(0.0);

                let mut curves: Vec<Curve> = Vec::with_capacity(floors + 1);
                for level in 0..=floors {
                    let t = level as f64 / floors as f64;
                    let level_radius = (radius * (1.0 + (taper - 1.0) * t)).max(0.001);
                    let center = Vec3::new(0.0, 0.0, height * t);
                    let profile = Curve::polygon(plane_at(center), level_radius, sides);
                    curves.push(profile.rotate_z_deg(twist_deg * t, center));
                }
                let mesh = loft_curves(&curves, true);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("curves".to_string(), PinValue::CurveList(curves)),
                ]
            }
            // ---- Transform ----------------------------------------------
            "transform.move" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let offset = self.in_vec3(node, "offset");
                mesh.translate(offset);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.rotate_z" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                let center = self.in_vec3(node, "center");
                mesh.rotate_z_deg(angle, center);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.scale" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let factor = self.in_vec3(node, "factor");
                let center = self.in_vec3(node, "center");
                mesh.scale(factor, center);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.twist" => {
                let mesh = self.in_geometry(node, "geometry");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(twist_mesh(&mesh, angle)),
                )]
            }
            "transform.linear_array" => {
                let mesh = self.in_geometry(node, "geometry");
                let count = clamp_usize(self.in_i64(node, "count"), 1, 128);
                let step = self.in_vec3(node, "step");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(linear_array(&mesh, count, step)),
                )]
            }
            "transform.polar_array" => {
                let mesh = self.in_geometry(node, "geometry");
                let count = clamp_usize(self.in_i64(node, "count"), 1, 128);
                let center = self.in_vec3(node, "center");
                let total = finite_or(self.in_f64(node, "total_angle_deg"), 360.0);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(polar_array(&mesh, count, center, total)),
                )]
            }
            "transform.mirror" => {
                let mesh = self.in_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let normal = self.in_vec3(node, "normal");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(mirror_mesh(&mesh, origin, normal)),
                )]
            }
            "transform.merge" => {
                let a = self.in_geometry(node, "a");
                let b = self.in_geometry(node, "b");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(merge_two(a, b)),
                )]
            }
            // ---- Event / Flow / Output / FreeCAD reached as pure inputs:
            // expose catalog defaults (Exec pins stay Exec).
            _ => default_outputs(spec),
        }
    }

    fn follow_exec(&mut self, from_node: &str, from_pin: &str) {
        let key = (from_node.to_string(), from_pin.to_string());
        let targets = self.outgoing.get(&key).cloned().unwrap_or_default();
        for target in &targets {
            self.exec_node(target);
        }
    }

    fn execute_viewport(&mut self, node: &NodeInstance) {
        let value = self.resolve_input(node, "geometry");
        let name = self.in_string(node, "name");
        let layer = self.in_string(node, "layer");
        let r = self.in_i64(node, "r");
        let g = self.in_i64(node, "g");
        let b = self.in_i64(node, "b");

        let mut incoming_meshes: Vec<TriMesh> = match value {
            PinValue::Geometry(mesh) => vec![mesh],
            PinValue::GeometryList(list) => list,
            _ => Vec::new(),
        };
        if incoming_meshes.is_empty() {
            self.diagnose(
                Some(&node.id),
                "warning",
                "output.viewport received no geometry.".to_string(),
            );
            return;
        }
        let multiple = incoming_meshes.len() > 1;
        for (index, mut mesh) in incoming_meshes.drain(..).enumerate() {
            if !name.trim().is_empty() {
                mesh.name = if multiple && index > 0 {
                    format!("{name} {index}")
                } else {
                    name.clone()
                };
            } else if mesh.name.trim().is_empty() {
                mesh.name = "Mesh".to_string();
            }
            if !layer.trim().is_empty() {
                mesh.layer = layer.clone();
            } else if mesh.layer.trim().is_empty() {
                mesh.layer = "Default".to_string();
            }
            if !(r == 0 && g == 0 && b == 0) {
                mesh.color = [clamp_u8(r), clamp_u8(g), clamp_u8(b)];
            }
            if mesh.id.trim().is_empty() {
                mesh.id = format!("{}-{index}", node.id);
            }
            self.meshes.push(mesh);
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
            | "math.remap" | "math.sin_cos" | "math.make_vec3" | "math.break_vec3"
            | "curve.line" | "curve.circle" | "curve.rectangle" | "curve.polygon"
            | "curve.arc" | "curve.helix" | "curve.nurbs_wave" | "solid.box"
            | "solid.cylinder" | "solid.sphere" | "solid.cone" | "solid.torus"
            | "solid.plane" | "solid.extrude" | "solid.revolve"
            | "solid.pipe" | "solid.loft_tower" | "transform.move"
            | "transform.rotate_z" | "transform.scale" | "transform.twist"
            | "transform.linear_array" | "transform.polar_array"
            | "transform.mirror" | "transform.merge" => {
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
