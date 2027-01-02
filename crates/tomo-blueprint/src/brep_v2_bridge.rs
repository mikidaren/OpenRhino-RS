//! Exact, side-effect-free evaluation of a selected solid node; baking is a
//! separate atomic KernelSession command. Body IDs come from the document,
//! not display labels, graph-local node IDs, or random IDs.
#[path = "brep_v2_curved_wall.rs"]
mod curved_wall;
#[path = "brep_v2_native_beams.rs"]
mod native_beams;
#[path = "brep_v2_sweep2_strip.rs"]
mod sweep2_strip;
#[path = "brep_v2_diagrid.rs"]
mod diagrid;
#[path = "brep_v2_annulus.rs"]
mod annulus;
#[path = "brep_v2_native_surface_edit.rs"]
mod native_surface_edit;
#[path = "brep_v2_native_primitives.rs"]
mod native_primitives;
#[path = "brep_v2_native_arrays.rs"]
mod native_arrays;
#[path = "brep_v2_native_boolean.rs"]
mod native_boolean;
#[path = "brep_v2_native_join.rs"]
mod native_join;
#[path = "brep_v2_native_topology.rs"]
mod native_topology;
#[path = "brep_v2_native_curve.rs"]
mod native_curve;
#[path = "brep_v2_native_curve_edit.rs"]
mod native_curve_edit;
#[path = "brep_v2_mass_properties.rs"]
mod mass_properties;
pub use mass_properties::MassPropertiesRow;
#[path = "brep_v2_perp_frames.rs"]
mod perp_frames;
#[path = "brep_v2_visual_preview.rs"]
mod visual_preview;
pub use visual_preview::{ExactPreviewVisual,ExactPreviewVisualValue,PreviewTopologyKind,PreviewTopologyMember,PreviewVector};
use super::{
    domain::domain_node, list_matching::{longest, Column}, lists::MAX_LIST_COUNT,
    math::editable_literal_pin, physics::physics_node, physics_mesh::mesh_node, tree::valid_tree, vectors::vector_node, point_trees::point_tree_node, Evaluator,
};
use crate::{BlueprintGraph, NodeInstance, PinType, PinValue, TreeBranch};
use std::{collections::{HashMap, HashSet}, sync::Arc};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelReplyV2},
    primitives,
    session::{KernelSessionErrorV2, KernelSessionV2},
    sweep_extrude::{self, closed_polyline_profile, create_extrude_circle_open, PlanarProfile, ProfileSegment},
    validate, BodyId, BrepBodyV2, BrepV2Error, Curve3D, RigidPlacement, ShellKind,
};

#[derive(Debug, thiserror::Error)]
pub enum ExactNodeError {
    #[error("Blueprint node {node}: {message}")]
    Graph { node: String, message: String },
    #[error(transparent)]
    Geometry(#[from] BrepV2Error),
    #[error(transparent)]
    Session(#[from] KernelSessionErrorV2),
}
type Result<T> = std::result::Result<T, ExactNodeError>;

/// Same body cardinality as the native checked import batch.
pub const MAX_EXACT_BLUEPRINT_BODIES: usize = 32_768;

#[path = "exact_tower.rs"]
mod exact_tower;
pub use exact_tower::evaluate_exact_tower_floor_curves;

fn bad(node: &str, message: impl Into<String>) -> ExactNodeError {
    ExactNodeError::Graph {
        node: node.into(),
        message: message.into(),
    }
}

fn column_slice<T>(column: &Column<T>) -> &[T] {
    match column {
        Column::Scalar(value) => std::slice::from_ref(value),
        Column::List(values) => values,
    }
}

fn finite_point(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn number(value: &PinValue) -> Option<f64> {
    match value {
        PinValue::Float(n) if n.is_finite() => Some(*n),
        PinValue::Int(n) if (*n as f64) as i128 == i128::from(*n) => Some(*n as f64),
        _ => None,
    }
}

fn finite_point_list(value: &PinValue, max_count: usize) -> bool {
    matches!(value, PinValue::Vec3List(p) if p.len() <= max_count && p.iter().all(|v| finite_point(*v)))
}

fn valid(value: &PinValue, ty: PinType) -> bool {
    match ty {
        PinType::Float => number(value).is_some(),
        PinType::String => matches!(value, PinValue::String(s) if s.len()<=16384),
        PinType::Bool => matches!(value, PinValue::Bool(_)),
        PinType::Int => matches!(value, PinValue::Int(_)),
        PinType::FloatList => {
            matches!(value,PinValue::FloatList(x) if x.iter().all(|v|v.is_finite()))
                || number(value).is_some()
        }
        PinType::BoolList => matches!(value, PinValue::BoolList(bits) if bits.len() <= MAX_LIST_COUNT as usize)
            || matches!(value, PinValue::Bool(_)),
        PinType::Vec3List => finite_point_list(value, 4096),
        PinType::PhysicsGoals => matches!(value, PinValue::PhysicsGoals(goals) if goals.len() <= MAX_LIST_COUNT as usize),
        PinType::FloatTree => matches!(value, PinValue::FloatTree(t) if valid_tree(t, |v| v.is_finite())),
        PinType::BoolTree => matches!(value, PinValue::BoolTree(t) if valid_tree(t, |_| true)),
        PinType::Vec3Tree => matches!(value, PinValue::Vec3Tree(t) if valid_tree(t, |p| finite_point(*p))),
        PinType::Interval => value.as_interval().is_some_and(crate::Interval::is_finite),
        PinType::Vec3 => matches!(value, PinValue::Vec3(v) if finite_point(*v)),
        PinType::Plane => matches!(value, PinValue::Plane(_)),
        _ => false,
    }
}

fn v9_point_list_source(kind: &str) -> bool {
    matches!(kind, "list.shift" | "list.dispatch" | "list.weave")
}

fn exact_list_source(kind: &str) -> bool {
    matches!(
        kind,
        "list.range" | "list.series" | "list.get_float" | "list.length" | "list.remap" | "list.make_vec3"
            | "list.reverse_float" | "list.cull_bool_points" | "list.eval_expr"
    )
}

struct Resolution<'g> {
    engine: Evaluator<'g>,
    geometry_path: HashSet<String>,
    operands: HashMap<(String, String), BrepBodyV2>,
    topology_sources: HashMap<(String, String), native_arrays::Produced>,
    topology_path: HashSet<String>,
    matched_running: bool,
    matched_pending: Option<(String,String)>,
    matched_path: HashSet<String>,
    matched_ready: HashMap<(String,String), Option<Arc<MatchedGeometry>>>,
    matched_order: Vec<(String,String)>,
    geometry_running: bool,
    geometry_pending: Option<(String,String,String)>,
    geometry_ready: HashMap<(String,String,String), BrepBodyV2>,
    surface_splits: HashMap<String, [[BrepBodyV2;2];2]>,
    curve_running: bool,
    curve_pending: Option<(String,String)>,
    curve_path: HashSet<String>,
    curve_ready: HashMap<(String,String), Option<native_curve::CurveValue>>,
    curve_arena: native_curve::CurveArena,
    visiting: HashSet<String>,
    numeric_ready: HashSet<String>,
    mass_rows: HashMap<String, mass_properties::Rows>,
    mass_reports: HashMap<String, Vec<mass_properties::MassPropertiesRow>>,
    numeric_running: bool,
    numeric_pending: Option<(String, String)>,
    ambiguous: Arc<HashSet<(String, String)>>,
}
impl Drop for Resolution<'_> {
    fn drop(&mut self) { self.clear_matched(); }
}
impl Resolution<'_> {
    fn clear_matched(&mut self) {
        for key in self.matched_order.drain(..).rev() { self.matched_ready.remove(&key); }
    }
}
impl<'g> Resolution<'g> {
    // Populate the genuine evaluator's cache in dependency order. In
    // particular this does not call its host-specific timing instrumentation
    // or any legacy geometry factory. The math implementations are shared.
    fn input_value(&mut self, n: &NodeInstance, pin: &str) -> Result<PinValue> {
        if self.ambiguous.contains(&(n.id.clone(), pin.into())) {
            return Err(bad(&n.id, format!("multiple wires supply {pin}")));
        }
        if let Some(&w) = self.engine.incoming.get(&(n.id.clone(), pin.into())) {
            if !self
                .engine
                .cache
                .contains_key(&(w.from_node.clone(), w.from_pin.clone()))
            {
                if self.numeric_running && !self.numeric_ready.contains(&w.from_node) {
                    // Suspend on the actual demanded input, including lazy expression slots.
                    self.numeric_pending = Some((w.from_node.clone(), w.from_pin.clone()));
                    return Err(bad(&n.id, "native numeric dependency pending"));
                }
                self.numeric_source_port(&w.from_node, Some(&w.from_pin))?;
            }
            if !self
                .engine
                .cache
                .contains_key(&(w.from_node.clone(), w.from_pin.clone()))
            {
                return Err(bad(
                    &n.id,
                    format!("{} has no output {}", w.from_node, w.from_pin),
                ));
            }
        }
        Ok(self.engine.resolve_input(n, pin))
    }

    fn input(&mut self, n: &NodeInstance, pin: &str, ty: PinType) -> Result<PinValue> {
        let v = self.input_value(n, pin)?;
        // Keep the existing list evaluator's numeric index/count conversion
        // and its ability to count flat point lists. Range in Steps mode
        // checks the original numeric value rather than truncating it.
        let list_conversion = match (&v, ty) {
            (PinValue::Float(value), PinType::Int)
                if exact_list_source(&n.kind) || point_tree_node(&n.kind) || matches!(n.kind.as_str(), "list.domain_range" | "list.shift") => value.is_finite(),
            (PinValue::Vec3(point), PinType::Vec3List)
                if vector_node(&n.kind) || v9_point_list_source(&n.kind) || n.kind == "list.cull_bool_points" => finite_point(*point),
            (PinValue::Vec3List(_), PinType::Vec3List)
                if mesh_node(&n.kind) || physics_node(&n.kind) || point_tree_node(&n.kind) || vector_node(&n.kind) || v9_point_list_source(&n.kind) || n.kind == "list.cull_bool_points" =>
                finite_point_list(&v, MAX_LIST_COUNT as usize),
            (PinValue::Vec3List(_), PinType::FloatList) if n.kind == "list.length" => {
                finite_point_list(&v, MAX_LIST_COUNT as usize)
            }
            _ => false,
        };
        if !list_conversion && !valid(&v, ty) {
            return Err(bad(&n.id, format!("invalid {ty:?} input: {pin}")));
        }
        Ok(v)
    }
    fn number_column(&mut self, n: &NodeInstance, pin: &str) -> Result<Column<f64>> {
        let value = self.input_value(n, pin)?;
        if let Some(number) = number(&value) {
            return Ok(Column::Scalar(number));
        }
        if let PinValue::FloatList(values) = value {
            if values.len() <= MAX_LIST_COUNT as usize && values.iter().all(|v| v.is_finite()) {
                return Ok(Column::List(values));
            }
        }
        Err(bad(&n.id, format!("expected finite numbers on {pin}")))
    }

    fn point_column(&mut self, n: &NodeInstance, pin: &str) -> Result<Column<Vec3>> {
        let value = self.input_value(n, pin)?;
        match value {
            PinValue::Vec3(point) if finite_point(point) => Ok(Column::Scalar(point)),
            PinValue::Vec3List(points) if points.len() <= MAX_LIST_COUNT as usize &&
                points.iter().all(|point| finite_point(*point)) => Ok(Column::List(points)),
            _ => Err(bad(&n.id, format!("expected finite points on {pin}"))),
        }
    }

    fn xyz_columns(&mut self, n: &NodeInstance, pins: [&str; 3]) -> Result<Column<Vec3>> {
        let [a, b, c] = pins;
        let (x, y, z) = (self.number_column(n, a)?, self.number_column(n, b)?, self.number_column(n, c)?);
        if let (Column::Scalar(x), Column::Scalar(y), Column::Scalar(z)) = (&x, &y, &z) {
            return Ok(Column::Scalar(Vec3::new(*x, *y, *z)));
        }
        let count = longest([x.len(), y.len(), z.len()]);
        let points = (0..count).map(|i| {
            Some(Vec3::new(x.item(i)?, y.item(i)?, z.item(i)?))
        }).collect::<Option<Vec<_>>>().ok_or_else(|| bad(&n.id, "invalid XYZ matching"))?;
        Ok(Column::List(points))
    }

    fn matched_point(&mut self, n: &NodeInstance) -> Result<PinValue> {
        Ok(match self.xyz_columns(n, ["x", "y", "z"])? {
            Column::Scalar(p) => PinValue::Vec3(p),
            Column::List(points) => PinValue::Vec3List(points),
        })
    }

    fn scale_factors(&mut self, n: &NodeInstance) -> Result<Column<Vec3>> {
        let value = self.input_value(n, "factor")?;
        let uniform = |f| Vec3::new(f, f, f);
        if let Some(factor) = number(&value) {
            return Ok(Column::Scalar(uniform(factor)));
        }
        match value {
            PinValue::FloatList(values)
                if values.len() <= MAX_LIST_COUNT as usize && values.iter().all(|v| v.is_finite()) =>
            {
                Ok(Column::List(values.into_iter().map(uniform).collect()))
            }
            PinValue::Vec3(factor) if finite_point(factor) => Ok(Column::Scalar(factor)),
            PinValue::Vec3List(factors)
                if factors.len() <= MAX_LIST_COUNT as usize && factors.iter().all(|p| finite_point(*p)) =>
            {
                Ok(Column::List(factors))
            }
            _ => Err(bad(&n.id, "expected finite scalar or XYZ scale factors")),
        }
    }

    fn rotate_scale(&mut self, n: &NodeInstance) -> Result<RotateScale> {
        Ok(match n.kind.as_str() {
            "transform.rotate_z" => RotateScale::Rotate {
                pivot: self.point_column(n, "center")?,
                axis: Column::Scalar(Vec3::unit_z()),
                degrees: self.number_column(n, "angle_deg")?,
            },
            "transform.rotate_axis" => RotateScale::Rotate {
                pivot: self.point_column(n, "origin")?,
                axis: self.point_column(n, "axis")?,
                degrees: self.number_column(n, "angle_deg")?,
            },
            "transform.scale" => RotateScale::Scale {
                pivot: self.point_column(n, "center")?,
                factors: self.scale_factors(n)?,
            },
            "transform.scale_xyz" => RotateScale::Scale {
                pivot: self.point_column(n, "center")?,
                factors: self.xyz_columns(n, ["sx", "sy", "sz"])?,
            },
            _ => return Err(bad(&n.id, "expected Rotate or Scale")),
        })
    }

    fn divide_curve_points(&mut self, node: &NodeInstance) -> Result<()> {
        let stock = self.input(node, "count_is_segments", PinType::Bool)? == PinValue::Bool(true);
        let count = number(&self.input_value(node, "count")?)
            .filter(|n| n.fract() == 0.0 && (1.0..=MAX_LIST_COUNT as f64).contains(n))
            .ok_or_else(|| bad(&node.id, "Divide needs a positive integer count"))? as u32;
        let has_kinks = node.params.contains_key("gh_divide_kinks")
            || self.engine.incoming.contains_key(&(node.id.clone(), "gh_divide_kinks".into()));
        let divide_at_kinks = has_kinks &&
            self.input(node, "gh_divide_kinks", PinType::Bool)? == PinValue::Bool(true);
        let input = native_curve::required(self, node, "curve")?;
        if input.matched {
            return Err(bad(&node.id, "Divide over a curve list needs per-curve point branches; connect a scalar curve"));
        }
        let curve = input.curves.into_iter().next().ok_or_else(|| bad(&node.id, "missing exact Divide curve"))?;
        if divide_at_kinks && matches!(curve, Curve3D::NurbsCurve { .. }) {
            return Err(bad(&node.id, "Divide at curve kinks is not available for this support"));
        }
        let closed = native_curve::is_closed(&curve);
        let segments = if stock || closed { count } else { (count - 1).max(1) };
        let mut points = curve.divide_points_by_count(segments, true, MAX_LIST_COUNT as usize)
            .map_err(|error| bad(&node.id, error.to_string()))?;
        if !stock {
            if count == 1 { points.truncate(1); }
            // Existing TOMO output is normalized station fractions, not the
            // true parameter of the Grasshopper source curve.
            let denom = if closed { count } else { (count - 1).max(1) };
            let params = (0..points.len()).map(|i| i as f64 / denom as f64).collect();
            self.engine.cache.insert((node.id.clone(), "params".into()), PinValue::FloatList(params));
        }
        self.engine.cache.insert((node.id.clone(), "points".into()), PinValue::Vec3List(points));
        Ok(())
    }

    fn numeric_source(&mut self, id: &str) -> Result<()> {
        self.numeric_source_port(id, None)
    }

    fn numeric_source_port(&mut self, id: &str, port: Option<&str>) -> Result<()> {
        if self.numeric_ready.contains(id) { return Ok(()); }
        if port.is_some_and(|p| self.engine.cache.contains_key(&(id.into(),p.into()))) { return Ok(()); }
        // Actual demand stack; no recursive growth or arbitrary graph depth.
        self.numeric_running = true;
        self.visiting.insert(id.into());
        let mut stack = vec![(id.to_owned(), port.map(str::to_owned))];
        let result = (|| -> Result<()> {
            while let Some((current, demanded_port)) = stack.last().cloned() {
                self.numeric_pending = None;
                let diagnostics_before = self.engine.diagnostics.len();
                match self.numeric_source_one(&current, demanded_port.as_deref()) {
                    Ok(()) => {
                        // Mass Properties is demand-sensitive: area/centroid must
                        // not mark a density-dependent mass as already computed.
                        if self.engine.nodes.get(&current).is_none_or(|n| n.kind != "math.brep_mass_props") {
                            self.numeric_ready.insert(current.clone());
                        }
                        self.visiting.remove(&current);
                        stack.pop();
                    }
                    Err(error) => {
                        let Some((source, port)) = self.numeric_pending.take() else { return Err(error); };
                        self.engine.diagnostics.truncate(diagnostics_before);
                        if self.numeric_ready.contains(&source) {
                            return Err(bad(&current, format!("{source} has no output {port}")));
                        }
                        if !self.visiting.insert(source.clone()) {
                            return Err(bad(&source, "cyclic numeric graph"));
                        }
                        stack.push((source,Some(port)));
                    }
                }
            }
            Ok(())
        })();
        self.numeric_running = false;
        self.numeric_pending = None;
        self.visiting.clear();
        result
    }

    fn numeric_source_one(&mut self, id: &str, port: Option<&str>) -> Result<()> {
        let n = self
            .engine
            .node_clone(id)
            .ok_or_else(|| bad(id, "missing source"))?;
        let spec = self
            .engine
            .spec_clone(&n.kind)
            .ok_or_else(|| bad(id, "unknown source node kind"))?;
        let list_source = exact_list_source(&n.kind);
        let vector_source = vector_node(&n.kind);
        let point_tree_source = point_tree_node(&n.kind);
        let v9_point_list = v9_point_list_source(&n.kind);
        let tree_source = matches!(n.kind.as_str(), "tree.make_vec3" | "tree.cull_points");
        let physics_source = physics_node(&n.kind);
        let mesh_source = mesh_node(&n.kind);
        match n.kind.as_str() {
            kind if editable_literal_pin(kind).is_some() => {
                // Literals read their typed stored value, not an incoming wire.
            }
            "input.float_slider" | "input.int_slider" | "input.bool_toggle" => {
                // Sliders declare value as an output/configuration parameter,
                // not an input. Reject hidden incoming wires on that port.
                if self
                    .engine
                    .incoming
                    .contains_key(&(id.to_owned(), "value".into()))
                {
                    return Err(bad(id, "slider value is not a data input"));
                }
                if let Some(value) = n.params.get("value") {
                    if !valid(value, spec.outputs[0].pin_type) {
                        return Err(bad(id, "invalid slider value"));
                    }
                }
            }
            "input.gh_boolean_relay" => {
                if !self.engine.incoming.contains_key(&(n.id.clone(), "value".into()))
                    && !n.params.contains_key("value")
                {
                    return Err(bad(id, "Boolean parameter has no Boolean value"));
                }
                self.input(&n, "value", PinType::Bool)?;
            }
            "math.brep_mass_props" => return mass_properties::resolve(self,&n,port),
            "nurbs.perp_frames" => return perp_frames::resolve(self, &n),
            "list.curve_divide" => {
                self.divide_curve_points(&n)?;
                return Ok(());
            }
            "math.expression_scalar" => {
                use super::math_expression::{evaluate_expression, expression_slots};
                let expr = n.params.get("expression").and_then(PinValue::as_str)
                    .ok_or_else(|| bad(id, "expected an authored scalar expression"))?;
                let saved = n.params.get("variable_slots").map(|value| value.as_str()
                    .ok_or_else(|| bad(id, "invalid variable declarations"))).transpose()?;
                let slots = expression_slots(saved).map_err(|message| bad(id, message))?;
                let value = evaluate_expression(expr, &slots, |slot| {
                    let pin = if slot == 0 { "v0" } else { "v1" };
                    if !n.params.contains_key(pin) && !self.engine.incoming.contains_key(&(n.id.clone(), pin.into())) {
                        return Err(format!("missing input {}", slots[slot]));
                    }
                    let key = (n.id.clone(), pin.into());
                    if !self.ambiguous.contains(&key) {
                        if let Some(&wire) = self.engine.incoming.get(&key) {
                            if let Some(source) = self.engine.nodes.get(&wire.from_node) {
                                if source.kind == "gh.unmapped"
                                    && !self.engine.incoming.keys().any(|(node, _)| node == &source.id)
                                {
                                    if wire.from_pin == "number" {
                                        if let Some(value) = source.params.get("gh_scalar_expression_number") {
                                            return number(value).ok_or_else(|| format!("expected one finite scalar in Number for {}", slots[slot]));
                                        }
                                    }
                                    if wire.from_pin == "panel" && matches!(source.params.get("gh_scalar_expression_panel"), Some(PinValue::Bool(true))) {
                                        // Keep the original Panel and text for all its other consumers.
                                        return source.params.get("user_text").and_then(PinValue::as_str)
                                            .filter(|text| !text.contains(['\r', '\n']))
                                            .and_then(|text| text.trim().parse::<f64>().ok())
                                            .filter(|value| value.is_finite())
                                            .ok_or_else(|| format!("expected one finite scalar in Panel for {}", slots[slot]));
                                    }
                                }
                            }
                        }
                    }
                    let value = self.input_value(&n, pin).map_err(|error| error.to_string())?;
                    number(&value).ok_or_else(|| format!("expected one finite scalar for {}", slots[slot]))
                }).map_err(|message| bad(id, message))?;
                self.engine.cache.insert((n.id.clone(), "result".into()), PinValue::Float(value));
                return Ok(());
            }
            "list.move_points" => {
                let points = self.point_column(&n, "points")?;
                let offsets = self.point_column(&n, "offset")?;
                let result = super::lists::point_move(column_slice(&points), column_slice(&offsets))
                    .ok_or_else(|| bad(id, "non-finite translated point"))?;
                self.engine.cache.insert((n.id.clone(), "points".into()), PinValue::Vec3List(result));
                return Ok(());
            }
            "list.weave" if n.params.get("gh_stock_weave").and_then(PinValue::as_bool) == Some(true) => {
                let a = self.point_column(&n, "list_a")?;
                let b = self.point_column(&n, "list_b")?;
                let pattern = self.input(&n, "pattern", PinType::String)?;
                let result = super::lists::stock_weave_points(column_slice(&a), column_slice(&b), pattern.as_str()
                    .ok_or_else(|| bad(id, "expected stock Weave pattern"))?)
                    .ok_or_else(|| bad(id, "expected stock Weave stream indices 0 or 1"))?;
                self.engine.cache.insert((n.id.clone(), "points".into()), PinValue::Vec3List(result));
                return Ok(());
            }
            "math.make_vec3" => {
                let value = self.matched_point(&n)?;
                self.engine.cache.insert((n.id.clone(), "vec".into()), value);
                return Ok(());
            }
            kind if list_source || tree_source || vector_source || point_tree_source || v9_point_list || physics_source || mesh_source || domain_node(kind) || matches!(
                kind,
                "input.vec3" | "input.plane" | "math.break_vec3" | "math.add" | "math.sub"
                    | "math.mul" | "math.div" | "math.pow" | "math.lerp"
                    | "math.clamp" | "math.remap" | "math.sin_cos" | "math.graph_mapper"
            ) => {
                for pin in &spec.inputs {
                    self.input(&n, &pin.id, pin.pin_type)?;
                }
            }
            _ => {
                return Err(bad(
                    id,
                    format!("unsupported exact parameter source {}", n.kind),
                ))
            }
        }
        let before = self.engine.diagnostics.len();
        let outputs = (if domain_node(&n.kind) {
            self.engine.compute_domain_node(&n)
        } else if tree_source {
            self.engine.compute_tree_node(&n)
        } else if point_tree_source {
            self.engine.compute_point_tree_node(&n)
        } else if vector_source {
            self.engine.compute_vector_node(&n)
        } else if v9_point_list {
            self.engine.compute_rhino_v9_node(&n)
        } else if mesh_source {
            self.engine.compute_physics_mesh_node(&n)
        } else if physics_source {
            self.engine.compute_physics_node(&n)
        } else if list_source {
            self.engine.compute_list_node(&n)
        } else {
            self.engine.compute_math_node(&n)
        })
        .ok_or_else(|| bad(id, "missing numeric evaluator"))?;
        // List Item (empty -> 0) and Graph Mapper (unknown shape ->
        // unchanged values) already define usable results with a warning.
        // The usual finite output and downstream dimension checks still apply.
        if let Some(d) = self.engine.diagnostics[before..]
            .iter()
            .find(|d| d.severity != "warning" || !matches!(n.kind.as_str(), "list.get_float" | "math.graph_mapper"))
        {
            return Err(bad(id, &d.message));
        }
        for (port, v) in outputs {
            let ty = spec
                .outputs
                .iter()
                .find(|p| p.id == port)
                .ok_or_else(|| bad(id, "unknown computed port"))?
                .pin_type;
            // A flat point list can be counted without becoming profile
            // geometry. Geometry input pins still enforce their own limit.
            let flat_points = (vector_source || v9_point_list || point_tree_source || mesh_source || physics_source || matches!(n.kind.as_str(), "list.make_vec3" | "list.cull_bool_points"))
                && ty == PinType::Vec3List
                && finite_point_list(&v, MAX_LIST_COUNT as usize);
            if !flat_points && !valid(&v, ty) {
                return Err(bad(id, format!("non-finite or invalid result on {port}")));
            }
            self.engine.cache.insert((n.id.clone(), port), v);
        }
        Ok(())
    }
    fn closed_outline(&mut self, source: &NodeInstance) -> Result<Vec<Vec3>> {
        if self.input(source, "closed", PinType::Bool)?.as_bool() != Some(true) {
            return Err(bad(&source.id, "extrusion needs an explicitly closed profile"));
        }
        self.shape_points(source)
    }

    fn profile(&mut self, source: &NodeInstance) -> Result<(Vec3, PlanarProfile)> {
        if source.kind == "curve.polyline" {
            return horizontal_polyline(&source.id, &self.closed_outline(source)?);
        }
        let center = self.point(source, "center")?;
        let outer = match source.kind.as_str() {
            "solid.plane" | "curve.rectangle" => {
                rectangle_ring(self.dim(source, "width")?, self.dim(source, "depth")?)
            }
            "curve.circle" => vec![ProfileSegment::Arc {
                center: [0., 0.],
                radius: self.dim(source, "radius")?,
                start_angle: 0.,
                sweep_angle: std::f64::consts::TAU,
            }],
            _ => {
                return Err(bad(
                    &source.id,
                    "expected an exact circle or rectangle source",
                ))
            }
        };
        Ok((
            center,
            PlanarProfile {
                frame: Plane::xy(),
                outer,
                holes: vec![],
            },
        ))
    }
    fn extrude(&mut self, n: &NodeInstance, body_id: BodyId) -> Result<BrepBodyV2> {
        // The generic native profile path consumes curve-valued transforms;
        // direct authored rectangular/circular charts retain their existing
        // certified construction instead of being converted through display.
        if let Some(body) = native_curve::scalar_extrusion(self, n, body_id.clone())? {
            return Ok(body);
        }
        let source = self
            .shape_source(n, "curve", "curve")?
            .ok_or_else(|| bad(&n.id, "missing exact profile wire"))?;
        let capped = n.kind != "solid.extrude" ||
            self.input(n, "cap", PinType::Bool)?.as_bool() == Some(true);
        let direction = self.point(n, "direction")?;
        let in_chart = |placement: RigidPlacement, profile| {
            let f = placement.frame();
            (placement, profile, Vec3::new(
                direction.dot(f.x_axis), direction.dot(f.y_axis), direction.dot(f.normal),
            ))
        };
        let (placement, profile, delta) = match source.kind.as_str() {
            "curve.rectangle_plane" => {
                let PinValue::Plane(frame) = self.input(&source, "plane", PinType::Plane)? else {
                    return Err(bad(&source.id, "expected a construction plane"));
                };
                let placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
                let outer = rectangle_ring(self.dim(&source, "width")?, self.dim(&source, "depth")?);
                in_chart(placement, PlanarProfile { frame: Plane::xy(), outer, holes: vec![] })
            }
            "curve.polyline" => {
                let points = self.closed_outline(&source)?;
                if let Ok((origin, profile)) = horizontal_polyline(&source.id, &points) {
                    // Preserve the existing chart, knots/trims and world displacement.
                    (translation(origin)?, profile, direction)
                } else {
                    let (placement, profile) = closed_polyline_profile(&points, 1e-9)?;
                    in_chart(placement, profile)
                }
            }
            "curve.circle" if !capped => {
                let frame = Plane { origin: self.point(&source, "center")?, ..Plane::xy() };
                let body = create_extrude_circle_open(body_id, frame, self.dim(&source, "radius")?, direction, 1e-9)?;
                validate::validate(&body, 1e-9)?;
                return Ok(body);
            }
            "curve.rectangle" | "curve.circle" => {
                let (center, profile) = self.profile(&source)?;
                (translation(center)?, profile, direction)
            }
            _ => return Err(bad(&n.id, "unsupported exact profile source")),
        };
        let mut body = if capped {
            sweep_extrude::create_extrude_profile(body_id, &profile, delta, 1e-9)?
        } else {
            sweep_extrude::create_extrude_profile_open(body_id, &profile, delta, 1e-9)?
        };
        body.placement = placement;
        validate::validate(&body, 1e-9)?;
        Ok(body)
    }
    // Geometry inputs resolve their authoring nodes directly. Never ask the
    // display evaluator for a sampled Curve and then promote its vertices.
    fn shape_source(
        &self,
        n: &NodeInstance,
        pin: &str,
        output: &str,
    ) -> Result<Option<NodeInstance>> {
        let key = (n.id.clone(), pin.to_owned());
        if self.ambiguous.contains(&key) {
            return Err(bad(&n.id, format!("multiple wires on {pin}")));
        }
        if let Some(w) = self.engine.incoming.get(&key) {
            if w.from_pin != output {
                return Err(bad(&n.id, format!("{pin} expects the {output} output")));
            }
            return self
                .engine
                .node_clone(&w.from_node)
                .map(Some)
                .ok_or_else(|| bad(&n.id, "missing geometry source"));
        }
        match n.params.get(pin) {
            None => Ok(None),
            Some(PinValue::Curve(c)) if output == "curve" && c.points.is_empty() => Ok(None),
            Some(PinValue::CurveList(cs)) if output == "curves" && cs.is_empty() => Ok(None),
            _ => Err(bad(&n.id, format!("unproven literal geometry on {pin}"))),
        }
    }

    fn shape_text(&mut self, n: &NodeInstance, pin: &str) -> Result<String> {
        // Direct string parameters only. In particular a sampled curve wired
        // into a JSON socket is not an exact control polygon.
        if self
            .engine
            .incoming
            .contains_key(&(n.id.clone(), pin.into()))
        {
            return Err(bad(&n.id, format!("unsupported source on {pin}")));
        }
        match self.engine.resolve_input(n, pin) {
            PinValue::String(s) if s.len() <= 1_048_576 => Ok(s),
            _ => Err(bad(&n.id, format!("invalid or oversized {pin}"))),
        }
    }

    fn shape_points(&mut self, n: &NodeInstance) -> Result<Vec<Vec3>> {
        let s = self.shape_text(n, "points_json")?;
        let p = super::curves::parse_points_json(&s).map_err(|e| bad(&n.id, e))?;
        if !(2..=4096).contains(&p.len()) {
            return Err(bad(&n.id, "expected 2 to 4096 authored points"));
        }
        Ok(p)
    }

    fn shape_curve(&mut self, n: &NodeInstance) -> Result<tomo_nurbs::NurbsCurve> {
        self.shape_curve_with_closed(n, false)
    }

    fn shape_curve_with_closed(&mut self, n: &NodeInstance, allow_closed: bool) -> Result<tomo_nurbs::NurbsCurve> {
        use tomo_nurbs::NurbsCurve;
        match n.kind.as_str() {
            "curve.line" => {
                let (a, b) = (self.point(n, "start")?, self.point(n, "end")?);
                if a == b {
                    return Err(bad(&n.id, "zero-length line"));
                }
                Ok(NurbsCurve::line(a, b))
            }
            "curve.polyline" | "nurbs.curve_high_degree" => {
                let closed = self.input(n, "closed", PinType::Bool)?.as_bool() == Some(true);
                if closed && !allow_closed {
                    return Err(bad(&n.id, "this operation requires an open section"));
                }
                let p = self.shape_points(n)?;
                if n.kind == "curve.polyline" {
                    if !closed && (p.windows(2).any(|v| v[0] == v[1]) || p.first() == p.last()) {
                        return Err(bad(&n.id, "duplicate endpoint in open polyline"));
                    }
                    return NurbsCurve::polyline(&p, closed).map_err(|e| bad(&n.id, e.to_string()));
                }
                let degree = self.input(n, "degree", PinType::Int)?.as_i64().unwrap_or(0);
                if !(1..=7).contains(&degree) || degree as usize >= p.len() {
                    return Err(bad(
                        &n.id,
                        "degree is incompatible with the authored control count",
                    ));
                }
                let w = self.shape_text(n, "weights_json")?;
                let weights: Vec<f64> = if w.trim().is_empty() {
                    vec![1.; p.len()]
                } else {
                    serde_json::from_str(&w).map_err(|_| bad(&n.id, "invalid weights_json"))?
                };
                NurbsCurve::from_weighted_points(&p, &weights, degree as usize, closed)
                    .map_err(|e| bad(&n.id, e.to_string()))
            }
            _ => Err(bad(
                &n.id,
                format!("unsupported exact section source {}", n.kind),
            )),
        }
    }

    fn required_curve(&mut self, n: &NodeInstance, pin: &str) -> Result<tomo_nurbs::NurbsCurve> {
        native_curve::open_section(native_curve::single(self,n,pin)?,&n.id)
    }

    fn shape_sections(
        &mut self,
        n: &NodeInstance,
        pin: &str,
    ) -> Result<Vec<tomo_nurbs::NurbsCurve>> {
        let list=native_curve::optional(self,n,pin,"curves")?.ok_or_else(||bad(&n.id,format!("missing {pin}")))?;
        list.curves.into_iter().map(|curve|native_curve::open_section(curve,&n.id)).collect()
    }

    fn ruled_sections(&mut self, n: &NodeInstance, id: BodyId) -> Result<BrepBodyV2> {
        let smooth_requested = n.params.contains_key("smooth")
            || self
                .engine
                .incoming
                .contains_key(&(n.id.clone(), "smooth".into()));
        if (smooth_requested && self.input(n, "smooth", PinType::Bool)?.as_bool() != Some(false))
            || self.input(n, "align_corners", PinType::Bool)?.as_bool() != Some(false)
        {
            return Err(bad(
                &n.id,
                "do not reinterpret smooth or aligned lofts as authored ruled sections",
            ));
        }
        let mut native=Vec::new();
        for pin in ["a","b","c","d"] {
            if let Some(value)=native_curve::optional(self,n,pin,"curve")? {
                // A–D each represent one ordered section; a native
                // collector extends this same ordered sequence.
                if value.matched || value.curves.len()!=1 {
                    return Err(bad(&n.id, format!("{pin} expects the curve output, not a native CurveList; connect one curve per section A–D or wire the collector to Sections.")));
                }
                native.extend(value.curves);
            }
        }
        let added_sections=native_curve::optional(self,n,"sections","curves")?;
        let from_list=added_sections.as_ref().is_some_and(|list|!list.curves.is_empty());
        if let Some(list)=added_sections { native.extend(list.curves); }
        if let [a,b]=native.as_slice() {
            if matches!(a,Curve3D::Line{..})&&matches!(b,Curve3D::Line{..}) {
                return Ok(sweep_extrude::create_loft(id,&[
                    native_curve::open_section(a.clone(),&n.id)?,native_curve::open_section(b.clone(),&n.id)?,
                ],1e-9)?);
            }
        }
        let cap = self.input(n, "cap", PinType::Bool)?.as_bool() == Some(true);
        if cap && native.len() >= 2 && native.iter().all(native_curve::is_closed) {
            let rings = native.iter().map(|section| {
                let Curve3D::NurbsCurve { curve } = section else {
                    return Err(bad(&n.id,"A capped corresponding-corner loft needs closed native line-chain sections."));
                };
                let mut corners=curve.control_points.iter().map(|p|p.pos).collect::<Vec<_>>();
                if curve.degree!=1 || corners.len()<4 ||
                    curve.knots.first()!=curve.knots.get(1) ||
                    curve.knots.last()!=curve.knots.get(curve.knots.len().saturating_sub(2)) ||
                    curve.start_point().distance(corners[0])>1e-9 ||
                    curve.end_point().distance(corners[0])>1e-9 ||
                    corners[corners.len()-1].distance(corners[0])>1e-9
                {
                    return Err(bad(&n.id,"A closed loft needs real, matched corners and a closed native line-chain seam."));
                }
                corners.pop();
                Ok(corners)
            }).collect::<Result<Vec<_>>>()?;
            // Preserve the established native prism route for its already
            // certified two translated directly authored outline case (and
            // therefore its existing exact STEP and topology contracts).
            let legacy = !from_list && rings.len()==2 && rings[0].len()==rings[1].len()
                && rings.iter().all(|r|r.iter().all(|p|p.z==r[0].z)) && {
                let delta=rings[1][0]-rings[0][0];
                rings[0].iter().zip(&rings[1]).all(|(a,b)| *b-*a==delta && *a+delta==*b && *b-delta==*a)
            } && ["a","b","c","d"].iter().filter_map(|pin|
                self.engine.incoming.get(&(n.id.clone(),(*pin).into()))
            ).all(|wire| wire.from_pin=="curve" && self.engine.nodes.get(&wire.from_node)
                .is_some_and(|source|matches!(source.kind.as_str(),"curve.rectangle"|"curve.polyline")));
            if legacy {
                // Retain the original analytic prism only when its strict
                // coordinate reconstruction actually succeeds. A normal
                // decimal origin may fail that exact-bit authoring chart
                // even though every true native corner fits a checked local
                // plane within modelling tolerance.
                if let Ok(body)=self.translated_loft(n,id.clone(),cap) { return Ok(body); }
            }
            return Ok(tomo_nurbs::brep::v2::ruled_tower::create_from_rings(id,&rings,1e-9)?);
        }
        if from_list {
            return Err(bad(&n.id,"For a closed solid, connect at least two closed native line-chain sections with matched corners and turn on Cap. Two open straight sections can form a sheet."));
        }
        self.translated_loft(n,id,cap)
    }

    fn translated_loft(&mut self,n:&NodeInstance,id:BodyId,cap:bool)->Result<BrepBodyV2>{
        let mut sections = Vec::new();
        for pin in ["a", "b", "c", "d"] {
            if let Some(c) = self.shape_source(n, pin, "curve")? {
                sections.push(c);
            }
        }
        let [a, b] = sections.as_slice() else {
            return Err(bad(&n.id,"this ruled loft needs two sections; a multi-band loft must preserve intermediate creases"));
        };
        if !cap
            || ![a, b]
                .iter()
                .all(|x| matches!(x.kind.as_str(), "curve.rectangle" | "curve.polyline"))
        {
            return Err(bad(
                &n.id,
                "unsupported ruled section topology or uncapped closed loft",
            ));
        }
        // Exact correspondence of every original corner proves the entire
        // ruled skin is a translated prism, rather than a resampled loft.
        let (oa, pa) = self.profile(a)?;
        let (ob, pb) = self.profile(b)?;
        let corners = |p: &PlanarProfile, o: Vec3| -> Result<Vec<Vec3>> {
            p.outer
                .iter()
                .map(|s| match s {
                    ProfileSegment::Line { start, .. } => {
                        let v = Vec3::new(start[0], start[1], 0.);
                        let w = o + v;
                        if !finite_point(w) || w - o != v || w - v != o {
                            return Err(bad(&n.id, "loft corner conversion loses precision"));
                        }
                        Ok(w)
                    }
                    _ => Err(bad(&n.id, "expected authored polygon edges")),
                })
                .collect()
        };
        let x = corners(&pa, oa)?;
        let y = corners(&pb, ob)?;
        if x.len() != y.len() || x.is_empty() {
            return Err(bad(&n.id, "incompatible section corner counts"));
        }
        let delta = y[0] - x[0];
        if !finite_point(delta)
            || x.iter()
                .zip(&y)
                .any(|(a, b)| *b - *a != delta || *a + delta != *b || *b - delta != *a)
        {
            return Err(bad(
                &n.id,
                "closed sections do not have certified translational correspondence",
            ));
        }
        let mut result = sweep_extrude::create_extrude_profile(id, &pa, delta, 1e-9)?;
        result.placement = translation(oa)?;
        validate::validate(&result, 1e-9)?;
        Ok(result)
    }
    // A single straight rail has a constant transport frame. The circular
    // sweep is an analytic cylinder; the rectangular sweep is a prism whose
    // width & depth follow the catalog's side/up convention.
    fn straight_solid_sweep(&mut self, n: &NodeInstance, id: BodyId) -> Result<BrepBodyV2> {
        let rail=native_curve::single(self,n,"curve")?;
        self.sweep_rail(n,id,rail)
    }
    fn sweep_rail(&mut self,n:&NodeInstance,id:BodyId,rail:Curve3D)->Result<BrepBodyV2>{
        if n.kind=="solid.pipe" {
            if let Some(body)=native_primitives::circular_pipe(self,n,&rail,&id)?{return Ok(body);}
        }
        if n.kind == "solid.sweep_rect" {
            if let Curve3D::Arc {frame, radius, angles} = &rail {
                return native_beams::arc_rectangular_member(&n.id, id, *frame, *radius, *angles,
                    self.dim(n, "width")?, self.dim(n, "depth")?, self.point(n, "up")?);
            }
        }
        let Curve3D::Line{start:a,end:b}=rail else {
            return Err(BrepV2Error::UnsupportedGeometry {
                operation: "blueprint_solid_sweep",
                reason: "a bent or unproven rail cannot be replaced by its chord".into(),
            }.into());
        };
        let section = if n.kind == "solid.pipe" {
            native_beams::StraightSection::Circle { radius: self.dim(n, "radius")? }
        } else {
            native_beams::StraightSection::Rectangle {
                width: self.dim(n, "width")?,
                depth: self.dim(n, "depth")?,
                up: self.point(n, "up")?,
            }
        };
        native_beams::straight_member(&n.id, id, a, b, section)
    }
    fn shape_surface(&mut self, n: &NodeInstance, id: BodyId) -> Result<BrepBodyV2> {
        const T: f64 = 1e-9;
        let body = match n.kind.as_str() {
            "nurbs.loft" => {
                if self.input(n, "polyline4_v1", PinType::Bool)?.as_bool() == Some(true) {
                    return Err(bad(
                        &n.id,
                        "restricted closed polyline4 loft is not an open spline loft",
                    ));
                }
                let sections = self.shape_sections(n, "curves")?;
                if self.input(n, "chord_length", PinType::Bool)?.as_bool() == Some(true) {
                    sweep_extrude::create_loft_chord_length(id, &sections, T)?
                } else {
                    sweep_extrude::create_loft(id, &sections, T)?
                }
            }
            "nurbs.sweep1" => {
                let rail=native_curve::single(self,n,"rail")?;
                let profile=self.required_curve(n,"profile")?;
                match &rail {
                    Curve3D::NurbsCurve{curve}=>sweep_extrude::create_sweep1(id,curve,&profile,T)?,
                    _=>sweep_extrude::create_sweep1(id,&rail,&profile,T)?,
                }
            }
            "nurbs.sweep2" => {
                let thickness = self.finite_scalar(n, "thickness")?;
                if thickness != 0. {
                    let body = sweep2_strip::thickened(self, n, id, thickness)?;
                    validate::validate(&body, T)?;
                    return Ok(body);
                }
                let (a, b) = (
                    self.required_curve(n, "rail1")?,
                    self.required_curve(n, "rail2")?,
                );
                let profiles = self.shape_sections(n, "profiles")?;
                let [section] = profiles.as_slice() else {
                    return Err(bad(&n.id, "exact sweep2 requires one profile"));
                };
                sweep_extrude::create_sweep2(id, &a, &b, section, T)?
            }
            "nurbs.revolve" => {
                let c = self.required_curve(n, "curve")?;
                let origin = self.point(n, "axis_origin")?;
                let axis = self.point(n, "axis_dir")?;
                let angle = number(&self.input(n, "angle_deg", PinType::Float)?)
                    .ok_or_else(|| bad(&n.id, "invalid revolve angle"))?;
                sweep_extrude::create_revolve(id, &c, origin, axis, angle.to_radians(), T)?
            }
            _ => return Err(bad(&n.id, "not an exact surface operation")),
        };
        validate::validate(&body, T)?;
        Ok(body)
    }
    fn dim(&mut self, node: &NodeInstance, pin: &str) -> Result<f64> {
        number(&self.input(node, pin, PinType::Float)?)
            .filter(|v| *v > 0.0)
            .ok_or_else(|| bad(&node.id, format!("{pin} must be positive")))
    }
    fn point(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec3> {
        self.input(node, pin, PinType::Vec3)?
            .as_vec3()
            .ok_or_else(|| bad(&node.id, pin))
    }
}

struct SphereItems {
    node: String,
    centers: Column<Vec3>,
    radii: Column<f64>,
}
impl SphereItems {
    fn list(&self) -> bool {
        self.centers.is_list() || self.radii.is_list()
    }
    fn len(&self) -> usize {
        longest([self.centers.len(), self.radii.len()])
    }
    fn body(&self, item: usize, id: BodyId) -> Result<BrepBodyV2> {
        let center = self.centers.item(item).ok_or_else(|| bad(&self.node, "missing Sphere base"))?;
        let radius = self.radii.item(item).filter(|radius| *radius > 0.)
            .ok_or_else(|| bad(&self.node, format!("Sphere radius for item {} must be positive", item + 1)))?;
        let body = primitives::create_sphere(id, translation(center)?, radius)?;
        validate::validate(&body, 1e-9)?;
        Ok(body)
    }
}

fn sphere_items(r: &mut Resolution<'_>, node: &str, port: &str) -> Result<Option<SphereItems>> {
    let Some(n) = r.engine.node_clone(node) else { return Ok(None) };
    if n.kind != "solid.sphere" || port != "geometry" {
        return Ok(None);
    }
    Ok(Some(SphereItems {
        node: node.into(), centers: r.point_column(&n, "center")?, radii: r.number_column(&n, "radius")?,
    }))
}

enum RotateScale {
    Rotate {
        pivot: Column<Vec3>,
        axis: Column<Vec3>,
        degrees: Column<f64>,
    },
    Scale {
        pivot: Column<Vec3>,
        factors: Column<Vec3>,
    },
}

impl RotateScale {
    fn is_list(&self) -> bool {
        match self {
            Self::Rotate { pivot, axis, degrees } => pivot.is_list() || axis.is_list() || degrees.is_list(),
            Self::Scale { pivot, factors } => pivot.is_list() || factors.is_list(),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Rotate { pivot, axis, degrees } => longest([pivot.len(), axis.len(), degrees.len()]),
            Self::Scale { pivot, factors } => longest([pivot.len(), factors.len()]),
        }
    }

    fn apply(&self, node: &str, i: usize, body: &BrepBodyV2) -> Result<BrepBodyV2> {
        const TOL: f64 = 1e-9;
        let missing = || bad(node, "missing matched transform input");
        match self {
            Self::Rotate { pivot, axis, degrees } => {
                let angle = degrees.item(i).ok_or_else(missing)?;
                // Preserve the existing exact quarter/full-turn path in range.
                // Extra complete revolutions do not change an authored rotation.
                let angle = if angle.abs() > 360. { angle % 360. } else { angle };
                Ok(tomo_nurbs::brep::v2::transform::rotate_body(
                    body,
                    pivot.item(i).ok_or_else(missing)?,
                    axis.item(i).ok_or_else(missing)?,
                    angle.to_radians(),
                    TOL,
                )?.body)
            }
            Self::Scale { pivot, factors } => scale_in_world(
                body,
                pivot.item(i).ok_or_else(missing)?,
                factors.item(i).ok_or_else(missing)?,
                TOL,
            ),
        }
    }
}

/// A native geometry pin can be scalar, an ordered flat list, or a tree.
/// Match within each branch before assigning publication item IDs.
enum MatchedGeometry {
    Sphere(SphereItems),
    Beams(native_beams::BeamList),
    Produced(native_arrays::Produced),
    Diagrid(diagrid::Diagrid),
    TreeSphere { centers: Vec<TreeBranch<Vec3>>, radius: f64, node: String },
    Move {
        node: NodeInstance,
        source: Option<Arc<MatchedGeometry>>,
        meta: MatchedMeta,
        offsets: Column<Vec3>,
    },
    RotateScale {
        node: NodeInstance,
        source: Option<Arc<MatchedGeometry>>,
        meta: MatchedMeta,
        transform: RotateScale,
    },
}

struct MatchedMeta {
    count: usize,
    branches: Option<Vec<ExactPreviewBranch>>,
}
impl MatchedMeta {
    fn new(source: Option<&MatchedGeometry>, count: usize, node: &str) -> Result<Self> {
        let mut branches = source.and_then(MatchedGeometry::tree_branches);
        let count = if let Some(branches) = &mut branches {
            let mut start = 0usize;
            for branch in branches {
                branch.start = start;
                branch.count = longest([branch.count,count]);
                start = start.checked_add(branch.count).ok_or_else(||bad(node,"matched item count overflow"))?;
            }
            start
        } else { longest([source.map_or(1,MatchedGeometry::len),count]) };
        Ok(Self{count,branches})
    }
}

impl MatchedGeometry {
    fn tree_branches(&self) -> Option<Vec<ExactPreviewBranch>> {
        match self {
            Self::TreeSphere { centers, .. } => {
                let mut start = 0;
                Some(centers.iter().map(|branch| {
                    let row=ExactPreviewBranch {path:branch.path.clone(),start,count:branch.items.len()};
                    start += row.count;
                    row
                }).collect())
            }
            Self::Move { meta,.. } | Self::RotateScale { meta,.. } => meta.branches.clone(),
            Self::Produced(p) => p.branches.clone(),
            Self::Sphere(_) | Self::Beams(_) | Self::Diagrid(_) => None,
        }
    }

    /// Match each transform column independently within the authored tree branch.
    fn transform_items(source: Option<&Self>, count: usize, mut item: usize) -> Option<(usize, usize)> {
        let Some(branches) = source.and_then(Self::tree_branches) else { return Some((item,item)); };
        for branch in branches {
            let matched = longest([branch.count,count]);
            if item < matched { return Some((branch.start + item.min(branch.count.checked_sub(1)?),item)); }
            item -= matched;
        }
        None
    }

    fn len(&self) -> usize {
        match self {
            Self::Sphere(sphere) => sphere.len(),
            Self::Beams(beams) => beams.len(),
            Self::Produced(p) => p.branches.as_ref().map_or(p.bodies.len(), |branches| branches.iter().map(|b|b.count).sum()),
            Self::Diagrid(g) => g.len(),
            Self::TreeSphere { centers, .. } => centers.iter().map(|b| b.items.len()).sum(),
            Self::Move { meta,.. } | Self::RotateScale { meta,.. } => meta.count,
        }
    }

    fn body(&self, r: &mut Resolution<'_>, mut item: usize, id: BodyId) -> Result<BrepBodyV2> {
        // Walk the linked native transform DAG without recursive body evaluation.
        // The cached cardinality and branch metadata preserve list/tree matching.
        enum Applied<'a> { Move(Vec3), RotateScale(&'a str, &'a RotateScale, usize) }
        let mut transforms = Vec::new();
        let mut current = self;
        let mut body = loop {
            match current {
                Self::Sphere(sphere) => break sphere.body(item,id.clone())?,
                Self::Beams(beams) => break beams.body(item,id.clone())?,
                Self::Produced(p) => {
                    let mut body=p.bodies.get(item).ok_or_else(||bad("array","missing item"))?.clone();
                    body.id=id.clone(); break body;
                }
                Self::Diagrid(g) => break g.body(item,id.clone())?,
                Self::TreeSphere {centers,radius,node} => {
                    let center=centers.iter().flat_map(|branch|branch.items.iter()).nth(item)
                        .ok_or_else(||bad(node,"missing Sphere tree leaf"))?;
                    let body=primitives::create_sphere(id.clone(),translation(*center)?,*radius)?;
                    validate::validate(&body,1e-9)?;
                    break body;
                }
                Self::Move {node,source,offsets,..} => {
                    let (operand,local)=Self::transform_items(source.as_deref(),offsets.len(),item)
                        .ok_or_else(||bad(&node.id,"missing Move branch leaf"))?;
                    let offset=offsets.item(local).ok_or_else(||bad(&node.id,"missing Move offset"))?;
                    transforms.push(Applied::Move(offset));
                    if let Some(source)=source {
                        item=operand.min(source.len().checked_sub(1).ok_or_else(||bad(&node.id,"missing matched geometry"))?);
                        current=source.as_ref();
                    } else {break r.operand_body(node,"geometry")?;}
                }
                Self::RotateScale {node,source,transform,..} => {
                    let (operand,local)=Self::transform_items(source.as_deref(),transform.len(),item)
                        .ok_or_else(||bad(&node.id,"missing transform branch leaf"))?;
                    transforms.push(Applied::RotateScale(&node.id,transform,local));
                    if let Some(source)=source {
                        item=operand.min(source.len().checked_sub(1).ok_or_else(||bad(&node.id,"missing matched geometry"))?);
                        current=source.as_ref();
                    } else {break r.operand_body(node,"geometry")?;}
                }
            }
        };
        for transform in transforms.into_iter().rev() {
            body=match transform {
                Applied::Move(offset)=>body.moved_in_world(offset)?,
                Applied::RotateScale(node, transform, local)=>transform.apply(node,local,&body)?,
            };
            body.id=id.clone();
        }
        Ok(body)
    }
}

fn matched_operand(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Option<Arc<MatchedGeometry>>> {
    let (upstream, port) = r.geometry_input_source(n,"geometry")?;
    matched_geometry(r,&upstream,&port)
}

fn matched_geometry(r: &mut Resolution<'_>, node: &str, port: &str) -> Result<Option<Arc<MatchedGeometry>>> {
    let request=(node.to_owned(),port.to_owned());
    if let Some(value)=r.matched_ready.get(&request) {return Ok(value.clone());}
    if r.matched_running {
        if r.matched_path.contains(node) {return Err(bad(node,"cyclic matched geometry graph"));}
        r.matched_pending=Some(request);
        return Err(bad(node,"native matched dependency pending"));
    }
    r.matched_running=true;
    r.matched_path.insert(node.into());
    let mut stack=vec![request.clone()];
    let result=(||->Result<Option<Arc<MatchedGeometry>>> {
        while let Some(current)=stack.last().cloned() {
            r.matched_pending=None;
            match matched_geometry_one(r,&current.0,&current.1) {
                Ok(value)=>{
                    let value=value.map(Arc::new);
                    r.matched_path.remove(&current.0);
                    stack.pop();
                    r.matched_order.push(current.clone());
                    r.matched_ready.insert(current,value.clone());
                    if stack.is_empty(){return Ok(value);}
                }
                Err(error)=>{
                    let Some(source)=r.matched_pending.take() else{return Err(error);};
                    if !r.matched_path.insert(source.0.clone()){return Err(bad(&source.0,"cyclic matched geometry graph"));}
                    stack.push(source);
                }
            }
        }
        Err(bad(node,"native matched dependency did not resolve"))
    })();
    r.matched_running=false;
    r.matched_pending=None;
    r.matched_path.clear();
    result
}

fn matched_geometry_one(r: &mut Resolution<'_>, node: &str, port: &str) -> Result<Option<MatchedGeometry>> {
    let Some(n) = r.engine.node_clone(node) else { return Ok(None) };
    if n.kind == "panel.diagrid_brep" && matches!(port,"frames_brep"|"glass_brep"|"frames"|"glass") {
        return Ok(Some(MatchedGeometry::Diagrid(diagrid::Diagrid::resolve(r,&n,port)?)));
    }
    if n.kind == "list.collect_geometry" && port == "list" {
        return Ok(Some(MatchedGeometry::Produced(native_boolean::collect(r, &n)?)));
    }
    if matches!(n.kind.as_str(), "solid.boolean_many" | "solid.boolean_sets") && port == "geometry" {
        return Ok(Some(MatchedGeometry::Produced(native_boolean::produce(r, &n)?)));
    }
    if n.kind == "solid.join_sheets" && port == "geometry" {
        return Ok(Some(MatchedGeometry::Produced(native_join::produce(r, &n)?)));
    }
    if n.kind == "list.array_2d" && matches!(port, "geometry" | "list") {
        return Ok(Some(MatchedGeometry::Produced(native_arrays::array2d_output(r, &n, port)?)));
    }
    if port != "geometry" && !(port == "brep" && n.kind == "nurbs.extrude") {
        return Ok(None);
    }
    match n.kind.as_str() {
        "solid.extrude" | "nurbs.extrude" =>
            Ok(native_curve::matched_extrusion(r, &n)?.map(MatchedGeometry::Produced)),
        "solid.pipe" | "solid.sweep_rect" => {
            let curves=native_curve::required(r,&n,"curve")?;
            if !curves.matched{return Ok(None);}
            let bodies=curves.curves.into_iter().enumerate().map(|(i,rail)|r.sweep_rail(&n,BodyId(format!("blueprint:sweep:{i}")),rail)).collect::<Result<Vec<_>>>()?;
            Ok(Some(MatchedGeometry::Produced(native_arrays::Produced{bodies,branches:None})))
        }
        "solid.sphere" => Ok(sphere_items(r, node, port)?.filter(SphereItems::list).map(MatchedGeometry::Sphere)),
        "list.beams_between" => Ok(Some(MatchedGeometry::Beams(native_beams::BeamList::resolve(r, &n)?))),
        "list.copy_to_points" | "transform.linear_array" | "transform.polar_array" | "transform.rectangular_array" =>
            Ok(Some(MatchedGeometry::Produced(native_arrays::array(r, &n)?))),
        "solid.fillet_edges_exact" | "solid.chamfer_edges_exact" | "solid.shell_openings_exact" | "brep.extract_faces" =>
            Ok(Some(MatchedGeometry::Produced(native_topology::produce(r, &n)?))),
        "solid.offset" | "solid.shell" | "solid.cap_holes" => {
            let Some(source) = matched_operand(r, &n)? else { return Ok(None); };
            if source.len() > 256 { return Err(bad(&n.id, "edited output exceeds 256 bodies")); }
            let branches = source.tree_branches();
            let mut bodies = Vec::with_capacity(source.len());
            for i in 0..source.len() {
                let body = source.body(r, i, BodyId(format!("edit:source:{i}")))?;
                bodies.push(native_arrays::edit(r, &n, body)?);
            }
            Ok(Some(MatchedGeometry::Produced(native_arrays::Produced {bodies,branches})))
        }
        "tree.sphere" => {
            let PinValue::Vec3Tree(centers) = r.input(&n, "centers", PinType::Vec3Tree)? else {
                return Err(bad(node, "expected Sphere centers tree"));
            };
            let radius = r.dim(&n, "radius")?;
            Ok(Some(MatchedGeometry::TreeSphere { centers, radius, node: n.id }))
        },
        "transform.move" => {
            let offsets = r.point_column(&n, "offset")?;
            let source = matched_operand(r, &n)?;
            if source.is_none() && !offsets.is_list() {return Ok(None);}
            let meta=MatchedMeta::new(source.as_deref(),offsets.len(),&n.id)?;
            Ok(Some(MatchedGeometry::Move {node:n,source,offsets,meta}))
        }
        "transform.rotate_z" | "transform.rotate_axis" | "transform.scale" | "transform.scale_xyz" => {
            let transform = r.rotate_scale(&n)?;
            let source = matched_operand(r, &n)?;
            if source.is_none() && !transform.is_list() {return Ok(None);}
            let meta=MatchedMeta::new(source.as_deref(),transform.len(),&n.id)?;
            Ok(Some(MatchedGeometry::RotateScale {node:n,source,transform,meta}))
        }
        _ => Ok(None),
    }
}

fn polygon_ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points.iter().zip(points.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect()
}

fn rectangle_ring(width: f64, depth: f64) -> Vec<ProfileSegment> {
    let (x, y) = (width / 2., depth / 2.);
    polygon_ring(&[[-x, -y], [x, -y], [x, y], [-x, y]])
}

fn horizontal_polyline(node: &str, points: &[Vec3]) -> Result<(Vec3, PlanarProfile)> {
    let p = if points.len() > 1 && points.first() == points.last() {
        &points[..points.len() - 1]
    } else {
        points
    };
    if p.len() < 3 || p.iter().any(|v| v.z != p[0].z) {
        return Err(bad(node, "expected a horizontal polygon with at least three vertices"));
    }
    let anchor = p[0];
    let uv = p.iter().map(|&v| {
        let local = v - anchor;
        if !finite_point(local) || local + anchor != v || v - local != anchor {
            return Err(bad(node, "polygon local coordinates would lose an authored corner"));
        }
        Ok([local.x, local.y])
    }).collect::<Result<Vec<_>>>()?;
    Ok((anchor, PlanarProfile { frame: Plane::xy(), outer: polygon_ring(&uv), holes: vec![] }))
}

fn translation(origin: Vec3) -> Result<RigidPlacement> {
    RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .map_err(|e| BrepV2Error::from(e).into())
}

/// Evaluate one selected geometry node. Only dependencies of its geometric inputs
/// are evaluated. Segment counts are display hints, never modelling inputs.
/// Unknown geometry or upstream evaluators fail explicitly.
pub fn evaluate_exact_node(
    graph: &BlueprintGraph,
    node_id: &str,
    body_id: BodyId,
) -> Result<BrepBodyV2> {
    evaluate_exact_port(graph, node_id, "geometry", body_id)
}

/// Resolve one catalogued geometry output, including either piece of a Split.
pub fn evaluate_exact_port(
    graph: &BlueprintGraph,
    node_id: &str,
    port: &str,
    body_id: BodyId,
) -> Result<BrepBodyV2> {
    resolve_geometry(&mut resolution(graph)?, node_id, port, body_id)
}

type AmbiguousInputs = Arc<HashSet<(String, String)>>;

fn exact_graph_indexes(graph: &BlueprintGraph) -> Result<(Evaluator<'_>, AmbiguousInputs)> {
    let mut ids = HashSet::new();
    if let Some(n) = graph.nodes.iter().find(|n| !ids.insert(&n.id)) {
        return Err(bad(&n.id, "duplicate node id"));
    }
    let mut once = HashSet::new();
    let mut ambiguous = HashSet::new();
    let engine = Evaluator::new(graph);
    for w in &graph.wires {
        let pin = engine.nodes.get(&w.to_node).map_or(w.to_pin.as_str(), |target|
            super::shape_compat::canonical_pin(&target.kind, &w.to_pin));
        let key = (w.to_node.clone(), pin.to_owned());
        if !once.insert(key.clone()) {
            ambiguous.insert(key);
        }
    }
    Ok((engine, Arc::new(ambiguous)))
}

fn resolution(graph: &BlueprintGraph) -> Result<Resolution<'_>> {
    let (engine, ambiguous) = exact_graph_indexes(graph)?;
    Ok(indexed_resolution(engine, ambiguous))
}

fn indexed_resolution(engine: Evaluator<'_>, ambiguous: AmbiguousInputs) -> Resolution<'_> {
    Resolution {
        ambiguous,
        geometry_path: HashSet::new(),
        operands: HashMap::new(),
        topology_sources: HashMap::new(),
        topology_path: HashSet::new(),
        matched_running: false,
        matched_pending: None,
        matched_path: HashSet::new(),
        matched_ready: HashMap::new(),
        matched_order: Vec::new(),
        geometry_running: false,
        geometry_pending: None,
        geometry_ready: HashMap::new(),
        surface_splits: HashMap::new(),
        curve_running: false,
        curve_pending: None,
        curve_path: HashSet::new(),
        curve_ready: HashMap::new(),
        curve_arena: native_curve::CurveArena::default(),
        engine,
        visiting: HashSet::new(),
        numeric_ready: HashSet::new(),
        mass_rows: HashMap::new(),
        mass_reports: HashMap::new(),
        numeric_running: false,
        numeric_pending: None,
    }
}

/// Resolve current graph-local topology references without publishing geometry.
pub fn evaluate_exact_topology_refs(
    graph: &BlueprintGraph, node: &str, port: &str,
) -> Result<Vec<crate::NativeTopologyReference>> {
    native_topology::references(&mut resolution(graph)?, node, port)?
        .ok_or_else(|| bad(node, "no native topology reference output"))
}

/// Materialize scalar Expression results for the legacy graph runner using
/// the same strict dependency and arithmetic rules as exact preview/Bake.
pub(super) fn scalar_expression_results(graph: &BlueprintGraph) -> Vec<(String, Result<PinValue>)> {
    let mut nodes = graph.nodes.iter().filter(|node| node.kind == "math.expression_scalar").peekable();
    if nodes.peek().is_none() {
        return Vec::new();
    }
    let mut context = resolution(graph);
    nodes.map(|node| {
        let id = &node.id;
        let value = match context.as_mut() {
            Ok(r) => {
                let value = r.numeric_source(id).and_then(|()| {
                    r.engine.cache.get(&(id.clone(), "result".into())).cloned()
                        .ok_or_else(|| bad(id, "missing scalar expression result"))
                });
                // A rejected dependency must not look like a cycle when
                // the next independent expression is evaluated.
                r.visiting.clear();
                value
            }
            Err(e) => Err(bad(id, e.to_string())),
        };
        (id.clone(), value)
    }).collect()
}

/// Lazy, per-graph stock Divide resolver shared by the CLI evaluator. Only
/// authoritative source geometry and numeric dependencies enter this path.
pub(super) struct StockDivideStationSource<'g>(Resolution<'g>);

impl<'g> StockDivideStationSource<'g> {
    pub(super) fn new(graph: &'g BlueprintGraph) -> Result<Self> {
        resolution(graph).map(Self)
    }

    pub(super) fn points(&mut self, node: &str) -> Result<PinValue> {
        let key = (node.to_owned(), "points".to_owned());
        if !self.0.engine.cache.contains_key(&key) {
            if let Err(error) = self.0.numeric_source(node) {
                self.0.visiting.clear();
                return Err(error);
            }
        }
        self.0.engine.cache.get(&key).cloned()
            .ok_or_else(|| bad(node, "exact Divide has no point output"))
    }
}

fn resolve_geometry(
    r: &mut Resolution<'_>,
    node_id: &str,
    port: &str,
    body_id: BodyId,
) -> Result<BrepBodyV2> {
    if body_id.0.trim().is_empty() || body_id.0.chars().any(char::is_control) {
        return Err(bad(node_id, "invalid document body ID"));
    }
    let request = (node_id.to_owned(), port.to_owned(), body_id.0);
    if r.geometry_running {
        if r.geometry_path.contains(node_id) { return Err(bad(node_id,"cyclic geometry graph")); }
        if let Some(body) = r.geometry_ready.get(&request) { return Ok(body.clone()); }
        r.geometry_pending = Some(request);
        return Err(bad(node_id,"native geometry dependency pending"));
    }
    if !r.geometry_path.insert(node_id.into()) { return Err(bad(node_id,"cyclic geometry graph")); }
    // Exact operations request their regular operand bodies. Suspend when an
    // operand is not available, populate it using an explicit stack, then
    // retry that same native operation with its unchanged operand IDs.
    r.geometry_running = true;
    let mut stack = vec![request.clone()];
    let result = (|| -> Result<BrepBodyV2> {
        while let Some(current) = stack.last().cloned() {
            r.geometry_pending = None;
            match resolve_geometry_inner(r,&current.0,&current.1,BodyId(current.2.clone())) {
                Ok(body) => {
                    r.geometry_path.remove(&current.0);
                    stack.pop();
                    if stack.is_empty() { return Ok(body); }
                    r.geometry_ready.insert(current,body);
                }
                Err(error) => {
                    let Some(source) = r.geometry_pending.take() else {return Err(error);};
                    if !r.geometry_path.insert(source.0.clone()) {return Err(bad(&source.0,"cyclic geometry graph"));}
                    stack.push(source);
                }
            }
        }
        Err(bad(node_id,"native geometry dependency did not resolve"))
    })();
    for pending in stack {r.geometry_path.remove(&pending.0);}
    r.geometry_running = false;
    r.geometry_pending = None;
    r.geometry_ready.clear();
    result
}

fn resolve_geometry_inner(
    r: &mut Resolution<'_>,
    node_id: &str,
    port: &str,
    body_id: BodyId,
) -> Result<BrepBodyV2> {
    let node = r
        .engine
        .node_clone(node_id)
        .ok_or_else(|| bad(node_id, "missing solid node"))?;
    let n = &node;
    if n.kind == "nurbs.split_surfaces" {return native_surface_edit::split_port(r,n,port,body_id);}
    if matches!(n.kind.as_str(), "solid.slice_plane"|"solid.brep_split_plane") {
        return r.slice_port(n, port, body_id);
    }
    if n.kind == "solid.boolean_split" {
        if port != "inside" && port != "outside" {
            return Err(bad(node_id, "choose the inside or outside split pin"));
        }
        let a = r.operand_body(n, "a")?;
        let b = r.operand_body(n, "b")?;
        let (left, cutter) = (a.id.clone(), b.id.clone());
        let inside = BodyId("split:inside".into());
        let mut evaluator = KernelSessionV2::new("blueprint:split")?;
        evaluator.import_bodies_atomic_at(0, vec![a, b])?;
        evaluator.execute(KernelCommandV2::SplitSolid {
            body: left.clone(),
            cutter,
            inside_body: inside.clone(),
        })?;
        let mut body = evaluator
            .body(&(if port == "inside" { &inside } else { &left }).into())?
            .clone();
        body.id = body_id;
        return Ok(body);
    }
    let declared = r
        .engine
        .catalog
        .get(&n.kind)
        .and_then(|spec| spec.outputs.iter().find(|p| p.id == port))
        .map(|p| p.pin_type);
    if !matches!(
        (port, declared),
        ("geometry", Some(PinType::Geometry)) | ("brep", Some(PinType::Brep))
    ) {
        return Err(bad(
            node_id,
            format!("no declared exact geometry output {port}"),
        ));
    }
    if let Some(body) = r.composite(n, &body_id)? {
        return Ok(body);
    }
    let body = match n.kind.as_str() {
        "tree.sphere" => return Err(bad(node_id, "Tree Spheres are an ordered output; select its complete item list")),
        "list.beams_between" => return Err(bad(node_id, "Beams Between is an ordered output; select its complete item list")),
        "nurbs.planar_trimmed" => annulus::planar_trimmed(r,n,body_id)?,
        "nurbs.trim_srf" => native_surface_edit::trim(r,n,body_id)?,
        "nurbs.offset_shell" => native_surface_edit::offset(r,n,body_id)?,
        "nurbs.revolve" => annulus::revolve(r,n,body_id)?,
        "solid.revolve" => {
            let source = r
                .shape_source(n, "curve", "curve")?
                .ok_or_else(|| bad(node_id, "missing exact revolve profile"))?;
            if matches!(source.kind.as_str(), "curve.circle" | "curve.rectangle")
                || (matches!(
                    source.kind.as_str(),
                    "curve.polyline" | "nurbs.curve_high_degree"
                ) && r.input(&source, "closed", PinType::Bool)?.as_bool() == Some(true))
            {
                return Err(unsupported_op(
                    "blueprint_revolve",
                    "closed meridians require certified sewn topology; no sheet substitute",
                ));
            }
            let c = r.shape_curve(&source)?;
            let radians = r.finite_scalar(n, "angle_deg")?.to_radians();
            // The catalog has no custom axis or cap pin. Revolving an open
            // generatrix yields a surface, including a periodic open belt for 360°.
            sweep_extrude::create_revolve(body_id, &c, Vec3::zero(), Vec3::unit_z(), radians, 1e-9)?
        }
        "solid.extrude" | "nurbs.extrude" => r.extrude(n, body_id)?,
        "solid.cap_holes" => {
            let (upstream, port) = r.geometry_input_source(n, "geometry")?;
            let body = resolve_geometry(r, &upstream, &port, body_id)?;
            native_arrays::edit(r, n, body)?
        }
        "solid.pipe" | "solid.sweep_rect" => r.straight_solid_sweep(n, body_id)?,
        "solid.loft_tower" => exact_tower::body(r, n, body_id)?,
        "solid.loft_sections" => r.ruled_sections(n, body_id)?,
        "nurbs.loft" | "nurbs.sweep1" | "nurbs.sweep2" => {
            r.shape_surface(n, body_id)?
        }
        "solid.plane" => {
            let explicit_frame = n.params.contains_key("plane") || r.engine.incoming.contains_key(&(n.id.clone(),"plane".into()));
            let (placement, profile) = if explicit_frame {
                let PinValue::Plane(frame) = r.input(n, "plane", PinType::Plane)? else {
                    return Err(bad(&n.id,"expected a construction plane"));
                };
                let placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
                let outer = rectangle_ring(r.dim(n,"width")?,r.dim(n,"depth")?);
                (placement,PlanarProfile{frame:Plane::xy(),outer,holes:vec![]})
            } else {
                let (center, profile) = r.profile(n)?;
                (translation(center)?, profile)
            };
            let mut body = sweep_extrude::create_planar_srf(body_id, &profile, 1e-9)?;
            body.placement = placement;
            validate::validate(&body, 1e-9)?;
            body
        }
        "solid.box" => {
            let (w, d, h) = (r.dim(n, "width")?, r.dim(n, "depth")?, r.dim(n, "height")?);
            let center = r.point(n, "center")?;
            let half = Vec3::new(w * 0.5, d * 0.5, h * 0.5);
            let corner = center - half;
            // The canonical box starts at a corner. Do not silently discard
            // its half extent when subtracting from a large survey coordinate.
            for (c, x, h) in [
                (center.x, corner.x, half.x),
                (center.y, corner.y, half.y),
                (center.z, corner.z, half.z),
            ] {
                if !x.is_finite() || ((c - x) - h).abs() > (1e-9 * h).min(1e-9) {
                    return Err(bad(node_id, "box center/corner conversion loses precision"));
                }
            }
            primitives::create_box(body_id, translation(corner)?, w, d, h)?
        }
        "solid.cylinder" | "nurbs.cylinder" | "solid.cone" => {
            let p = translation(r.point(n, "base")?)?;
            let (rad, h) = (r.dim(n, "radius")?, r.dim(n, "height")?);
            if n.kind != "solid.cone" {
                primitives::create_cylinder(body_id, p, rad, h)?
            } else {
                primitives::create_cone(body_id, p, rad, h)?
            }
        }
        "solid.sphere" | "nurbs.sphere" => primitives::create_sphere(
            body_id,
            translation(r.point(n, "center")?)?,
            r.dim(n, "radius")?,
        )?,
        "solid.torus" | "nurbs.torus" => primitives::create_torus(
            body_id,
            translation(r.point(n, "center")?)?,
            r.dim(n, "major_radius")?,
            r.dim(n, "minor_radius")?,
        )?,
        other => native_primitives::evaluate(r, n, body_id)?.ok_or_else(|| {
            bad(node_id, format!("unsupported exact solid node {other}"))
        })?,
    };
    Ok(body)
}

/// Evaluate independent graph outputs first, then publish all bodies as one
/// document revision. A failing last output must not expose earlier bodies.
pub fn bake_exact_batch(
    graph: &BlueprintGraph,
    outputs: &[(&str, BodyId)],
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<KernelReplyV2> {
    bake_exact_ports(
        graph,
        outputs.iter().map(|(node, id)| (*node, "geometry", id)),
        session,
        expected_revision,
    )
}

/// Portable, ordered selector for an exact Blueprint output. The ID is
/// allocated by the caller's document, not from node order or display names.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExactOutputPin {
    pub node: String,
    pub port: String,
    pub body: BodyId,
}

/// Pure batch for native/WASM callers: no session, mutation, or mesh cache.
pub fn evaluate_exact_batch(
    graph: &BlueprintGraph,
    outputs: &[ExactOutputPin],
) -> Result<Vec<BrepBodyV2>> {
    evaluate_ports(
        graph,
        outputs
            .iter()
            .map(|s| (s.node.as_str(), s.port.as_str(), &s.body)),
    )
}

/// One failed preview pin, isolated from the healthy pins in the same batch.
/// Never used to relax the atomicity of `evaluate_exact_batch` or Bake.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExactPinDiagnostic {
    pub node: String,
    pub port: String,
    pub body: BodyId,
    pub message: String,
}

/// Per-pin preview result: healthy exact bodies plus diagnostics for the
/// individual pins that failed, so one cyclic node cannot hide healthy nodes.
#[derive(Clone, Debug)]
pub struct ExactPreviewBatch {
    pub bodies: Vec<BrepBodyV2>,
    pub visuals: Vec<ExactPreviewVisual>,
    pub diagnostics: Vec<ExactPinDiagnostic>,
    pub groups: Vec<ExactPreviewGroup>,
    pub physics_reports: Vec<super::physics_report::PhysicsSolverReport>,
}

/// The ordered members of one original output pin, and optional tree ranges.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExactPreviewGroup {
    pub body: BodyId,
    pub members: Vec<BodyId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branches: Option<Vec<ExactPreviewBranch>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias_of: Option<BodyId>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ExactPreviewBranch {
    pub path: Vec<i32>,
    pub start: usize,
    pub count: usize,
}

fn preview_group(r: &mut Resolution<'_>, pin: &ExactOutputPin, remaining: usize) -> Result<Option<(ExactPreviewGroup, Vec<BrepBodyV2>)>> {
    let Some(matched) = matched_geometry(r, &pin.node, &pin.port)? else {
        return Ok(None);
    };
    if matched.len() > remaining {
        return Err(bad(&pin.node, "exact Blueprint preview exceeds native body capacity"));
    }
    let members = (0..matched.len()).map(|i| BodyId(format!("{}:item:{i}", pin.body.0))).collect::<Vec<_>>();
    let bodies = members.iter().enumerate().map(|(i, id)| matched.body(r, i, id.clone())).collect::<Result<_>>()?;
    let branches = matched.tree_branches();
    // The same certified identity as Bake governs matched preview aliases.
    // Keep the first requested correlation ID and emit actual members once.
    let aliases = exact_output_alias(r, &pin.node, &pin.port)?
        .map(|(_, names)| names.into_iter().map(str::to_owned).collect())
        .unwrap_or_default();
    Ok(Some((ExactPreviewGroup { body: pin.body.clone(), members, branches, aliases, alias_of:None }, bodies)))
}

/// Evaluate preview pins independently while keeping all graph-level structural
/// checks atomic. Only for read-only preview: Bake still uses `evaluate_ports`.
pub fn evaluate_exact_preview_batch(
    graph: &BlueprintGraph,
    outputs: &[ExactOutputPin],
) -> Result<ExactPreviewBatch> {
    if !(1..=MAX_EXACT_BLUEPRINT_BODIES).contains(&outputs.len()) {
        return Err(bad("batch", "invalid selected exact output count"));
    }
    let mut ids = HashSet::new();
    for pin in outputs {
        if !ids.insert(&pin.body) {
            return Err(bad(&pin.node, "duplicate requested body id"));
        }
    }
    let mut r = resolution(graph)?;
    let mut bodies = Vec::with_capacity(outputs.len());
    let mut diagnostics = Vec::new();
    let mut visuals = Vec::new();
    let mut groups = Vec::new();
    let mut used_members = HashSet::new();
    let mut alias_owners: HashMap<(String,String),BodyId> = HashMap::new();
    // Preserve only identical reports for a reached solver across separate
    // output demands. A conflicting receipt is suppressed, not substituted
    // with a guess and not allowed to invalidate the geometry itself.
    let mut physics_reports = std::collections::BTreeMap::<
        String, Option<super::physics_report::PhysicsSolverReport>,
    >::new();
    for pin in outputs {
        if let Some(owner)=alias_owners.get(&(pin.node.clone(),pin.port.clone())){
            groups.push(ExactPreviewGroup{body:pin.body.clone(),members:vec![],branches:None,aliases:vec![],alias_of:Some(owner.clone())});
            continue;
        }
        // Isolate traversal state before and after every pin: a numeric or
        // geometry cycle on one pin must never poison a healthy sibling pin.
        r.geometry_path.clear();
        r.visiting.clear();
        r.operands.clear();
        r.topology_sources.clear();
        r.topology_path.clear();
        r.clear_matched();
        r.engine.cache.clear();
        r.numeric_ready.clear();
        r.mass_reports.clear();
        let remaining = MAX_EXACT_BLUEPRINT_BODIES - bodies.len();
        let diagnostics_since = r.engine.diagnostics.len();
        let evaluated = visual_preview::resolve(&mut r, pin).and_then(|visual| {
            if let Some(visual) = visual {
                visuals.push(visual);
                return Ok(Vec::new());
            }
            preview_group(&mut r, pin, remaining).and_then(|group| {
                if let Some((group, members)) = group {
                    if group.members.iter().any(|id| ids.contains(id) || !used_members.insert(id.clone())) {
                        return Err(bad(&pin.node, "conflicting Blueprint preview member IDs"));
                    }
                    for alias in &group.aliases{
                        alias_owners.insert((pin.node.clone(),alias.clone()),group.body.clone());
                    }
                    groups.push(group);
                    Ok(members)
                } else if remaining > 0 {
                    Ok(vec![resolve_geometry(&mut r, &pin.node, &pin.port, pin.body.clone())?])
                } else {
                    Err(bad(&pin.node, "exact Blueprint preview exceeds native body capacity"))
                }
            })
        });
        match evaluated {
            Ok(members) => bodies.extend(members),
            Err(e) => diagnostics.push(ExactPinDiagnostic {
                node: pin.node.clone(),
                port: pin.port.clone(),
                body: pin.body.clone(),
                message: e.to_string(),
            }),
        }
        for report in r.engine.physics_solver_reports(diagnostics_since) {
            physics_reports.entry(report.node.clone()).and_modify(|previous| {
                if previous.as_ref() != Some(&report) {
                    *previous = None;
                }
            }).or_insert(Some(report));
        }
        r.geometry_path.clear();
        r.visiting.clear();
        r.operands.clear();
        r.topology_sources.clear();
        r.topology_path.clear();
        r.clear_matched();
        r.engine.cache.clear();
        r.numeric_ready.clear();
        r.mass_reports.clear();
    }
    Ok(ExactPreviewBatch {
        bodies, visuals, diagnostics, groups,
        physics_reports: physics_reports.into_values().flatten().collect(),
    })
}

/// One document-assigned leaf of a selected output pin. Scalar ports omit item.
pub struct ExactBakePin<'a> {
    pub node: &'a str,
    pub port: &'a str,
    pub body: &'a BodyId,
    pub item: Option<usize>,
}

/// One selected output node, evaluated natively with its authored display metadata.
/// Exact members retain their deterministic list order. No tessellated fallback.
pub struct ExactDocumentOutput {
    pub node: String,
    pub source_node: String,
    pub source_port: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    pub opacity: f64,
    pub roughness: Option<f64>,
    pub metalness: Option<f64>,
    pub bodies: Vec<BrepBodyV2>,
}

/// Resolve a complete selected output using the same native resolver as editor Bake.
/// The caller assigns a unique prefix in the destination document.
pub fn evaluate_exact_document_output(graph: &BlueprintGraph, output_node: &str, prefix: &str) -> Result<ExactDocumentOutput> {
    resolve_document_output(resolution(graph)?, output_node, prefix)
}

/// A prepared immutable graph for native document output. Each call still
/// gets fresh resolution state, so errors, cached dependencies and body
/// ownership belong only to that output. An edited graph needs a new reader.
pub struct ExactDocumentEvaluator<'g> {
    indexed: Evaluator<'g>,
    ambiguous: AmbiguousInputs,
}

impl<'g> ExactDocumentEvaluator<'g> {
    pub fn new(graph: &'g BlueprintGraph) -> Result<Self> {
        let (indexed, ambiguous) = exact_graph_indexes(graph)?;
        Ok(Self { indexed, ambiguous })
    }

    pub fn evaluate(&self, output_node: &str, prefix: &str) -> Result<ExactDocumentOutput> {
        resolve_document_output(
            indexed_resolution(self.indexed.fresh_indexed(), self.ambiguous.clone()),
            output_node,
            prefix,
        )
    }
    /// Explicit CLI selection can also name a native geometry-producing node
    /// or one of its declared geometry output pins. Preserve the existing
    /// sink-only evaluate API and reuse the exact prepared graph resolver.
    pub fn evaluate_selection(&self, selection: &str, prefix: &str) -> Result<ExactDocumentOutput> {
        resolve_document_selection(
            indexed_resolution(self.indexed.fresh_indexed(), self.ambiguous.clone()),
            selection,
            prefix,
        )
    }

}

fn resolve_document_output(
    mut r: Resolution<'_>,
    output_node: &str,
    prefix: &str,
) -> Result<ExactDocumentOutput> {
    // This borrow is independent of mutable output resolution state.
    // The prepared graph has already rejected duplicate node IDs.
    let nodes = r.engine.nodes.clone();
    let n = nodes.get(output_node).ok_or_else(|| bad(output_node, "missing output node"))?;
    let input = match n.kind.as_str() {
        "output.nurbs_brep" => "brep",
        "output.viewport" => "geometry",
        _ => return Err(bad(output_node, "select a NURBS B-Rep or Viewport output node")),
    };
    let (source_node, source_port) = r.geometry_input_source(n, input)?;
    let name = r.input(n, "name", PinType::String)?.as_str().unwrap_or("").to_owned();
    let layer = r.input(n, "layer", PinType::String)?.as_str().unwrap_or("").to_owned();
    let mut color = [0; 3];
    for (i, pin) in ["r", "g", "b"].iter().enumerate() {
        color[i] = r.input(n, pin, PinType::Int)?.as_i64().unwrap_or(0).clamp(0, 255) as u8;
    }
    let mut scalar = |pin| -> Result<Option<f64>> {
        if input != "brep" { return Ok(None); }
        let v = r.finite_scalar(n, pin)?;
        Ok((v >= 0.0).then_some(v.clamp(0.0, 1.0)))
    };
    let opacity = scalar("opacity")?.unwrap_or(1.0);
    let roughness = scalar("roughness")?;
    let metalness = scalar("metalness")?;
    let bodies = resolve_document_bodies(&mut r,&source_node,&source_port,prefix,output_node)?;
    Ok(ExactDocumentOutput { node: n.id.clone(), source_node, source_port, name, layer, color, opacity, roughness, metalness, bodies })
}

fn resolve_document_bodies(r:&mut Resolution<'_>,node:&str,port:&str,prefix:&str,diagnostic:&str)->Result<Vec<BrepBodyV2>> {
    let body_id = |i| BodyId(format!("{prefix}:{i}"));
    let bodies = if let Some(matched) = matched_geometry(r,node,port)? {
        (0..matched.len()).map(|i| matched.body(r,i,body_id(i))).collect::<Result<Vec<_>>>()?
    } else {
        vec![resolve_geometry(r,node,port,body_id(0))?]
    };
    if bodies.is_empty() { return Err(bad(diagnostic,"selected exact output is empty")); }
    Ok(bodies)
}

fn resolve_document_selection(mut r:Resolution<'_>,selection:&str,prefix:&str)->Result<ExactDocumentOutput> {
    // An exact authored node ID retains precedence, even if it contains a
    // colon. A suffix is a pin selector only when the full ID is not a node.
    let (node_id,requested)=if r.engine.nodes.contains_key(selection){
        (selection,None)
    }else if let Some((node,port))=selection.rsplit_once(':').filter(|(node,port)|!node.is_empty()&&!port.is_empty()){
        (node,Some(port))
    }else{
        return Err(bad(selection,"missing output node"));
    };
    let n=r.engine.node_clone(node_id).ok_or_else(||bad(node_id,"missing output node"))?;
    if requested.is_none()&&matches!(n.kind.as_str(),"output.nurbs_brep"|"output.viewport"){
        return resolve_document_output(r,node_id,prefix);
    }
    let ports:Vec<String>=r.engine.catalog.get(&n.kind).ok_or_else(||bad(node_id,"missing node catalog entry"))?
        .outputs.iter().filter(|pin|matches!(pin.pin_type,PinType::Geometry|PinType::Brep|PinType::GeometryList|PinType::BrepList))
        .map(|pin|pin.id.clone()).collect();
    let port=if let Some(port)=requested{
        if !ports.iter().any(|declared|declared==port){
            return Err(bad(node_id,format!("no declared geometry output pin {port}")));
        }
        canonical_bake_port(&mut r,node_id,port)?.to_owned()
    }else{
        let mut unique=Vec::new();
        for port in &ports{
            let canonical=canonical_bake_port(&mut r,node_id,port)?.to_owned();
            if !unique.contains(&canonical){unique.push(canonical);}
        }
        match unique.as_slice(){
            [port]=>port.clone(),
            []=>return Err(bad(node_id,"no declared geometry output pin")),
            _=>return Err(bad(node_id,format!("multiple geometry output pins ({}); specify node-id:pin-id",unique.join(", ")))),
        }
    };
    let bodies=resolve_document_bodies(&mut r,node_id,&port,prefix,selection)?;
    // A direct output has no output-node styling. Use the application's
    // normal Default layer color and the node label/identity, not invented
    // source materials or an inserted output/sink node.
    let name=n.label.filter(|label|!label.trim().is_empty()).unwrap_or_else(||node_id.to_owned());
    Ok(ExactDocumentOutput{node:node_id.to_owned(),source_node:node_id.to_owned(),source_port:port,
        name,layer:"Default".into(),color:[150,160,175],opacity:1.0,roughness:None,metalness:None,bodies})
}

fn certified_scalar_brep_alias(kind: &str) -> bool {
    matches!(kind,
        "nurbs.cylinder" | "nurbs.sphere" | "nurbs.torus" | "nurbs.revolve" |
        "nurbs.loft" | "nurbs.sweep1" | "nurbs.sweep2" | "nurbs.extrude" | "nurbs.planar_trimmed" | "nurbs.trim_srf" | "nurbs.offset_shell")
}

/// Certified aliases have one native result identity. Array2D is the only
/// value-dependent pair; the authored flag is evaluated rather than inferred
/// from saved literals. The canonical port and pair order retain the existing
/// public Bake and matched preview contracts.
fn exact_output_alias(r: &mut Resolution<'_>, node: &str, port: &str)
    -> Result<Option<(&'static str, [&'static str; 2])>>
{
    let Some(n) = r.engine.node_clone(node) else { return Ok(None); };
    if matches!(port, "geometry" | "list") && n.kind == "list.array_2d" &&
        native_arrays::array2d_merge(r, &n)? {
        return Ok(Some(("list", ["geometry", "list"])));
    }
    if matches!(port, "geometry" | "brep") && certified_scalar_brep_alias(&n.kind) {
        return Ok(Some(("geometry", ["geometry", "brep"])));
    }
    if n.kind == "panel.diagrid_brep" {
        // Frames and panes are different physical groups. A typed spelling
        // never mints another body, nor may the two independent groups merge.
        return Ok(match port {
            "frames" | "frames_brep" => Some(("frames_brep", ["frames", "frames_brep"])),
            "glass" | "glass_brep" => Some(("glass_brep", ["glass", "glass_brep"])),
            _ => None,
        });
    }
    Ok(None)
}

fn canonical_bake_port<'a>(r: &mut Resolution<'_>, node: &str, port: &'a str) -> Result<&'a str> {
    Ok(exact_output_alias(r, node, port)?.map(|(canonical, _)| canonical).unwrap_or(port))
}

/// Resolve every leaf before the session receives any edit. An ordered
/// output bakes all published leaves with distinct document body IDs.
pub fn evaluate_exact_bake_pins(graph: &BlueprintGraph, outputs: &[ExactBakePin<'_>]) -> Result<Vec<BrepBodyV2>> {
    if !(1..=MAX_EXACT_BLUEPRINT_BODIES).contains(&outputs.len()) {
        return Err(bad("batch", "invalid selected exact body count"));
    }
    let mut r = resolution(graph)?;
    let output_ports=outputs.iter().map(|pin|canonical_bake_port(&mut r,pin.node,pin.port)).collect::<Result<Vec<_>>>()?;
    let mut ids = HashSet::new();
    let mut selections: HashMap<(&str, &str), HashSet<usize>> = HashMap::new();
    let mut scalar_ports=HashMap::new();
    for (pin,&port) in outputs.iter().zip(&output_ports) {
        if !ids.insert(pin.body) {
            return Err(bad(pin.node, "duplicate requested body id"));
        }
        if let Some(item) = pin.item {
            if !selections.entry((pin.node, port)).or_default().insert(item) {
                return Err(bad(pin.node, "duplicate requested Blueprint item"));
            }
        }else if let Some(previous)=scalar_ports.insert((pin.node,port),pin.port){
            if previous!=pin.port{return Err(bad(pin.node,"duplicate requested Blueprint output alias"));}
        }
    }
    let mut matched = HashMap::new();
    for (pin,&port) in outputs.iter().zip(&output_ports) {
        let key = (pin.node, port);
        if matched.contains_key(&key) {
            continue;
        }
        let Some(items) = selections.get(&key) else { continue };
        let geometry = matched_geometry(&mut r, pin.node, port)?
            .ok_or_else(|| bad(pin.node, "the Blueprint output is not a matched list"))?;
        if items.len() != geometry.len() || items.iter().any(|i| *i >= geometry.len()) {
            return Err(bad(pin.node, "Bake needs every item of the current Blueprint output"));
        }
        matched.insert(key, geometry);
    }
    outputs.iter().zip(&output_ports).map(|(pin,&port)| {
        let key = (pin.node, port);
        if let Some(item) = pin.item {
            matched[&key].body(&mut r, item, pin.body.clone())
        } else if matched.contains_key(&key) {
            Err(bad(pin.node, "mixed scalar and matched selectors for one Blueprint port"))
        } else {
            resolve_geometry(&mut r, pin.node, port, pin.body.clone())
        }
    }).collect()
}

/// Publish a mix of geometry ports (including two outputs of a split) in
/// one checked transaction. Consume at most native body capacity plus one, even for an
/// unbounded caller-supplied iterator.
pub fn bake_exact_ports<'a>(
    graph: &BlueprintGraph,
    outputs: impl IntoIterator<Item = (&'a str, &'a str, &'a BodyId)>,
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<KernelReplyV2> {
    if expected_revision != session.revision() {
        return Err(KernelSessionErrorV2::StaleRevision {
            expected: expected_revision,
            actual: session.revision(),
        }
        .into());
    }
    Ok(session.import_bodies_atomic_at(expected_revision, evaluate_ports(graph, outputs)?)?)
}

fn evaluate_ports<'a>(
    graph: &BlueprintGraph,
    outputs: impl IntoIterator<Item = (&'a str, &'a str, &'a BodyId)>,
) -> Result<Vec<BrepBodyV2>> {
    let outputs: Vec<_> = outputs.into_iter().take(MAX_EXACT_BLUEPRINT_BODIES + 1).collect();
    if !(1..=MAX_EXACT_BLUEPRINT_BODIES).contains(&outputs.len()) {
        return Err(bad("batch", "invalid selected exact output count"));
    }
    let mut ids = HashSet::new();
    let mut r = resolution(graph)?;
    let mut owners=HashMap::new();
    let mut bodies = Vec::with_capacity(outputs.len());
    for (node, port, id) in outputs {
        if !ids.insert(id) {
            return Err(bad(node, "duplicate requested body id"));
        }
        // Scalar Bake also has to respect one evaluated native output owner.
        // Explicit repeated requests of the same port retain their separate
        // authored IDs; two names for the same output are not a second copy.
        let canonical=canonical_bake_port(&mut r,node,port)?;
        if let Some(previous)=owners.insert((node,canonical),port){
            if previous!=port{return Err(bad(node,"duplicate requested Blueprint output alias"));}
        }
        bodies.push(resolve_geometry(&mut r, node, port, id.clone())?);
    }
    Ok(bodies)
}

/// Evaluate the architectural level-stack's ordered list port. This port does
/// not promise that disjoint floors form one manifold. Each result has its
/// caller-supplied stable document ID. No default floor is synthesized when
/// the authored level string is malformed or empty.
pub fn evaluate_exact_geometry_list(
    graph: &BlueprintGraph,
    node_id: &str,
    port: &str,
    body_ids: &[BodyId],
) -> Result<Vec<BrepBodyV2>> {
    use tomo_nurbs::brep::v2::transform;
    if !(1..=256).contains(&body_ids.len())
        || body_ids.iter().collect::<HashSet<_>>().len() != body_ids.len()
    {
        return Err(bad(node_id, "expected 1 to 256 unique output IDs"));
    }
    let mut r = resolution(graph)?;
    let n = r
        .engine
        .node_clone(node_id)
        .ok_or_else(|| bad(node_id, "missing list node"))?;
    if n.kind != "arch.level_stack" || port != "list" {
        return Err(unsupported_op(
            "blueprint_geometry_list",
            "expected the arch.level_stack list output",
        ));
    }
    // Missing configuration uses the declared catalog default; an explicitly
    // empty or malformed level list is still rejected below.
    let levels = r.input(&n, "levels_csv", PinType::String)?;
    let levels = levels
        .as_str()
        .ok_or_else(|| bad(node_id, "expected finite elevation list"))?;
    let mut authored = Vec::new();
    for (i, part) in levels.split(',').enumerate() {
        if i >= body_ids.len() {
            return Err(bad(node_id, "level count differs from assigned IDs"));
        }
        let z = part
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| bad(node_id, "invalid level elevation"))?;
        authored.push(z);
    }
    if authored.len() != body_ids.len() {
        return Err(bad(node_id, "level count differs from assigned IDs"));
    }
    let source = r.operand_body(&n, "geometry")?;
    let mut out = Vec::with_capacity(authored.len());
    for (id, z) in body_ids.iter().zip(authored) {
        // Re-identification happens at the document boundary, never by using
        // a graph label or the upstream body's ID for multiple instances.
        let mut body = transform::move_body(&source, Vec3::new(0., 0., z), 1e-9)?.body;
        body.id = id.clone();
        validate::validate(&body, 1e-9)?;
        out.push(body);
    }
    Ok(out)
}

pub fn bake_exact_geometry_list(
    graph: &BlueprintGraph,
    node_id: &str,
    port: &str,
    body_ids: &[BodyId],
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<KernelReplyV2> {
    if expected_revision != session.revision() {
        return Err(KernelSessionErrorV2::StaleRevision {
            expected: expected_revision,
            actual: session.revision(),
        }
        .into());
    }
    let bodies = evaluate_exact_geometry_list(graph, node_id, port, body_ids)?;
    Ok(session.import_bodies_atomic_at(expected_revision, bodies)?)
}

fn unsupported_op(op: &'static str, reason: &str) -> ExactNodeError {
    BrepV2Error::UnsupportedGeometry {
        operation: op,
        reason: reason.into(),
    }
    .into()
}

fn exact_sub(a: f64, b: f64) -> Result<f64> {
    let (l, s) = if a.abs() >= b.abs() { (a, -b) } else { (-b, a) };
    let x = l + s;
    if x.is_finite() && (x - l) == s {
        Ok(x)
    } else {
        Err(unsupported_op(
            "blueprint_transform",
            "pivot cannot be represented exactly in local coordinates",
        ))
    }
}
fn components(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn cardinal(v: Vec3) -> Option<(usize, f64)> {
    let v = components(v);
    (0..3)
        .find(|i| v[*i] != 0. && v[(i + 1) % 3] == 0. && v[(i + 2) % 3] == 0.)
        .map(|i| (i, v[i].signum()))
}

/// Scale/mirror inputs are world coordinates in the Blueprint catalog, but
/// the kernel accepts body-local planes and factors. Admit only an exactly
/// representable signed-permutation basis; never reinterpret a world pivot.
fn local_axes(body: &BrepBodyV2) -> Result<[(usize, f64); 3]> {
    let f = body.placement.frame();
    let axis = |v: Vec3| {
        cardinal(v)
            .filter(|(i, _)| components(v)[*i].abs() == 1.)
            .ok_or_else(|| {
                unsupported_op(
                    "blueprint_transform",
                    "body axes are not a signed coordinate permutation",
                )
            })
    };
    Ok([axis(f.x_axis)?, axis(f.y_axis)?, axis(f.normal)?])
}

fn mirror_in_world(body: &BrepBodyV2, origin: Vec3, normal: Vec3) -> Result<BrepBodyV2> {
    use tomo_nurbs::brep::v2::transform::{mirror_body, TransformAxis};
    // Preserve the existing, exactly representable local reflection when it fits.
    if let Some((world, _)) = cardinal(normal) {
        let local = || -> Result<_> {
            let axes = local_axes(body)?;
            let axis = axes.iter().position(|(i, _)| *i == world)
                .ok_or_else(|| unsupported_op("blueprint_mirror", "no matching local mirror axis"))?;
            let coordinate = axes[axis].1 * exact_sub(
                components(origin)[world], components(body.placement.frame().origin)[world],
            )?;
            Ok(mirror_body(body, [TransformAxis::X, TransformAxis::Y, TransformAxis::Z][axis], coordinate, 1e-9)?.body)
        };
        if let Ok(after) = local() {
            return Ok(after);
        }
    }
    // A plane normal encodes direction, not magnitude. Rescale before the
    // native Mirror normalizes it, including finite very small normals.
    let magnitude = normal.x.abs().max(normal.y.abs()).max(normal.z.abs());
    let normal = if magnitude > 0. {
        Vec3::new(normal.x / magnitude, normal.y / magnitude, normal.z / magnitude)
    } else {
        normal
    };
    Ok(body.mirrored_in_world(origin, normal)?)
}

fn scale_in_world(body: &BrepBodyV2, pivot: Vec3, factors: Vec3, tol: f64) -> Result<BrepBodyV2> {
    use tomo_nurbs::brep::v2::transform::{affine_scale_body, scale_3d};
    if factors == Vec3::new(1., 1., 1.) {
        return Ok(body.clone());
    }
    let frame = body.placement.frame();
    let d = components(factors);
    let c = components(pivot);
    let o = components(frame.origin);
    // Keep the original precisely representable planar path byte-for-byte.
    let exact = || -> Result<BrepBodyV2> {
        let [(i, si), (j, sj), (k, sk)] = local_axes(body)?;
        Ok(scale_3d(
            body,
            Vec3::new(si * exact_sub(c[i], o[i])?, sj * exact_sub(c[j], o[j])?, sk * exact_sub(c[k], o[k])?),
            Vec3::new(d[i], d[j], d[k]),
            tol,
        )?.body)
    };
    if let Ok(after) = exact() {
        return Ok(after);
    }

    // If world p = o + R*x, a world diagonal scale D about c is
    // p' = c + D*(o-c) + R*(R^-1*D*R)*x. Keep deformation local and
    // move its placement origin, rather than subtracting c at every pole.
    let axes = [frame.x_axis, frame.y_axis, frame.normal];
    let scale = |p: Vec3| Vec3::new(d[0] * p.x, d[1] * p.y, d[2] * p.z);
    let linear = if d[0] == d[1] && d[1] == d[2] {
        [[d[0], 0., 0.], [0., d[1], 0.], [0., 0., d[2]]]
    } else {
        let det = axes[0].dot(axes[1].cross(axes[2]));
        let inverse = [axes[1].cross(axes[2]), axes[2].cross(axes[0]), axes[0].cross(axes[1])];
        inverse.map(|row| axes.map(|col| (row * (1. / det)).dot(scale(col))))
    };
    let coordinate = |i: usize| {
        if d[i] == 1. {
            return o[i];
        }
        let delta = o[i] - c[i];
        let b = delta - o[i];
        let residual = (o[i] - (delta - b)) + (-c[i] - b);
        // Retain the low part of the world displacement instead of
        // requiring the user's pivot to be a dyadic local grid point.
        d[i].mul_add(residual, d[i].mul_add(delta, c[i]))
    };
    let mut after = affine_scale_body(body, Vec3::zero(), linear, tol)?.body;
    after.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(coordinate(0), coordinate(1), coordinate(2)),
        ..frame
    }).map_err(BrepV2Error::from)?;
    validate::validate(&after, tol)?;
    Ok(after)
}

impl Resolution<'_> {
    /// Front is the positive world-normal halfspace. The kernel accepts
    /// a local cut frame, so map both the origin and normal into the source
    /// body. An uncapped request must never silently receive two capped solids.
    fn slice_port(&mut self, n: &NodeInstance, port: &str, id: BodyId) -> Result<BrepBodyV2> {
        use tomo_nurbs::brep::v2::{command::KernelLocalPlaneV2, FaceId};
        if !matches!(port, "front" | "back") {
            return Err(bad(&n.id, "select the front or back slice pin"));
        }
        let source = self.operand_body(n, "geometry")?;
        let authored_origin = self.point(n, "origin")?;
        let authored_normal = self.point(n, "normal")?;
        let local = self.input(n, "local_frame", PinType::Bool)?.as_bool() == Some(true);
        if matches!(source.shells.as_slice(),[shell] if shell.kind==ShellKind::Open) {
            // The finite planar sheet has no volume to cap: keep both halves
            // open. The native cut retains true hole and support topology.
            let (origin,normal)=if local{
                (source.placement.world_point(authored_origin).map_err(BrepV2Error::from)?,
                 source.placement.world_vector(authored_normal).map_err(BrepV2Error::from)?)
            }else{(authored_origin,authored_normal)};
            let result=tomo_nurbs::brep::v2::edit::split_open_planar_sheet(
                &source,origin,normal,BodyId("blueprint:sheet-back".into()),BodyId("blueprint:sheet-front".into()),1e-9)?;
            let mut body=if port=="front"{result.positive}else{result.negative};
            body.id=id;return Ok(body);
        }
        if self.input(n, "cap", PinType::Bool)?.as_bool() != Some(true) {
            return Err(unsupported_op(
                "blueprint_slice",
                "uncapped halves are not supported by the exact closed split command",
            ));
        }
        // A body-local cutter uses the exact coordinates already stored in
        // the source's rigid placement. No rounded world-to-local projection
        // is needed, so a tilted source retains its native chart.
        let (o, raw) = if local {
            (authored_origin, authored_normal)
        } else {
            let world_origin = components(authored_origin);
            let frame_origin = components(source.placement.frame().origin);
            let [(i, si), (j, sj), (k, sk)] = local_axes(&source)?;
            let origin = Vec3::new(
                si * exact_sub(world_origin[i], frame_origin[i])?,
                sj * exact_sub(world_origin[j], frame_origin[j])?,
                sk * exact_sub(world_origin[k], frame_origin[k])?,
            );
            let world = components(authored_normal);
            (origin, Vec3::new(si * world[i], sj * world[j], sk * world[k]))
        };
        let unit = if let Some((axis, sgn)) = cardinal(raw) {
            [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()][axis] * sgn
        } else {
            let len = raw.length();
            if len == 0. || !len.is_finite() {
                return Err(bad(&n.id, "expected a finite nonzero cutter normal"));
            }
            // A shared exact scale factor is required for the normalized
            // orientation. TwoProduct pairs detect rounded unequal ratios.
            let unit = raw.normalize();
            let prod = |a: f64, b: f64| {
                let hi = a * b;
                (hi, a.mul_add(b, -hi))
            };
            let a = components(raw);
            let b = components(unit);
            // Reject extreme values before products may underflow or overflow.
            if a.iter()
                .chain(&b)
                .any(|x| *x != 0. && !(2f64.powi(-200)..=2f64.powi(200)).contains(&x.abs()))
                || (0..3).any(|i| {
                    let j = (i + 1) % 3;
                    prod(a[i], b[j]) != prod(a[j], b[i])
                })
            {
                return Err(unsupported_op(
                    "blueprint_slice",
                    "local normalization changes the authored plane",
                ));
            }
            unit
        };
        // A second normalization must not move the certified plane either.
        let f = Plane::from_origin_normal(o, unit);
        if f.normal != unit {
            return Err(unsupported_op(
                "blueprint_slice",
                "no certified local plane frame",
            ));
        }
        let local_plane = KernelLocalPlaneV2 {
            origin: o,
            x_axis: f.x_axis,
            y_axis: f.y_axis,
            normal: unit,
        };
        let neg = BodyId("slice:negative".into());
        let pos = BodyId("slice:positive".into());
        let src = source.id.clone();
        let mut kernel = KernelSessionV2::new("blueprint:slice")?;
        kernel.import_bodies_atomic_at(0, vec![source])?;
        kernel.execute(KernelCommandV2::SplitPlane {
            body: src,
            local_plane,
            negative_body: neg.clone(),
            positive_body: pos.clone(),
            section_face: FaceId(format!("blueprint:slice:{}:{}", n.id.len(), n.id)),
        })?;
        let mut body = kernel
            .body(&(if port == "front" { &pos } else { &neg }).into())?
            .clone();
        body.id = id;
        Ok(body)
    }

    fn geometry_input_source(&self, n: &NodeInstance, pin: &str) -> Result<(String, String)> {
        let key = (n.id.clone(), pin.into());
        if self.ambiguous.contains(&key) {
            return Err(bad(&n.id, format!("multiple wires supply {pin}")));
        }
        let w = self
            .engine
            .incoming
            .get(&key)
            .copied()
            .ok_or_else(|| bad(&n.id, format!("missing exact geometry input {pin}")))?;
        // A declared type alone does not certify a cross-type native body route.
        let source_node = self
            .engine
            .node_clone(&w.from_node)
            .ok_or_else(|| bad(&n.id, "missing upstream node"))?;
        let source_type = self
            .engine
            .catalog
            .get(&source_node.kind)
            .and_then(|s| s.outputs.iter().find(|p| p.id == w.from_pin))
            .map(|p| p.pin_type);
        let input_type = self
            .engine
            .catalog
            .get(&n.kind)
            .and_then(|s| s.inputs.iter().find(|p| p.id == pin))
            .map(|p| p.pin_type);
        // A pure native topology node consumes either of the actual B-Rep
        // outputs. Other legacy Geometry inputs keep their established wire
        // contract; in particular curves or arbitrary mesh values do not
        // become editable native topology.
        let native_topology_input = pin == "geometry"
            && matches!(n.kind.as_str(), "math.brep_mass_props" | "brep.deconstruct_topology" | "solid.fillet_edges_exact"
                | "solid.chamfer_edges_exact" | "solid.shell_openings_exact")
            && source_type == Some(PinType::Brep) && input_type == Some(PinType::Geometry);
        // The stock Move consumes a certified scalar B-Rep spelling and
        // publishes Geometry. Resolve its actual native operand/result below;
        // this does not coerce a curve or a display mesh into a B-Rep.
        let native_plane_section_source = source_type == Some(PinType::Geometry) && matches!(source_node.kind.as_str(),"solid.slice_plane"|"solid.brep_split_plane") && matches!(w.from_pin.as_str(),"front"|"back");
        let native_surface_source = ((n.kind == "nurbs.trim_srf" && pin == "surface") || (n.kind == "nurbs.offset_shell" && pin == "brep"))
            && input_type == Some(PinType::Brep) && source_type == Some(PinType::Geometry)
            && (w.from_pin == "geometry" && (certified_scalar_brep_alias(&source_node.kind)
                || (n.kind == "nurbs.offset_shell" && matches!(source_node.kind.as_str(),"solid.revolve"|"brep.extract_faces"))
                || matches!(source_node.kind.as_str(),"solid.plane"|"solid.extrude"|"solid.loft_sections"|"transform.move"|"transform.rotate_z"|"transform.rotate_axis"|"transform.scale"|"transform.scale_xyz"|"transform.mirror"))
                || source_node.kind == "nurbs.split_surfaces" && matches!(w.from_pin.as_str(),"patch_low"|"patch_high"|"plane_low"|"plane_high")
                || native_plane_section_source);
        let native_surface_split_source = n.kind == "nurbs.split_surfaces" && matches!(pin,"patch"|"plane")
            && input_type == Some(PinType::Geometry) && source_type == Some(PinType::Brep)
            && w.from_pin == "brep" && certified_scalar_brep_alias(&source_node.kind);
        let native_brep_move = n.kind == "transform.move" && pin == "geometry"
            && source_type == Some(PinType::Brep) && w.from_pin == "brep"
            && input_type == Some(PinType::Geometry)
            && certified_scalar_brep_alias(&source_node.kind);
        // These consumers already resolve the equivalent Geometry spelling
        // as a native scalar or ordered body input. Admit only those known
        // native routes, not a generic BrepList-to-Geometry conversion.
        let matched_body_input = pin == "geometry" && input_type == Some(PinType::Geometry)
            && matches!(n.kind.as_str(), "transform.move" | "transform.rotate_z"
                | "transform.rotate_axis" | "transform.scale" | "transform.scale_xyz"
                | "transform.linear_array" | "transform.polar_array" | "transform.rectangular_array"
                | "list.array_2d" | "list.copy_to_points" | "solid.offset" | "solid.shell" | "solid.cap_holes"
                | "brep.deconstruct_topology" | "solid.fillet_edges_exact" | "solid.chamfer_edges_exact"
                | "solid.shell_openings_exact" | "math.brep_mass_props" | "solid.join_sheets");
        let native_brep_operand = (matched_body_input
            || pin == "geometry" && input_type == Some(PinType::Geometry) && n.kind == "transform.mirror")
            && source_type == Some(PinType::Brep) && w.from_pin == "brep"
            && certified_scalar_brep_alias(&source_node.kind);
        let native_diagrid_operand = matched_body_input && source_type == Some(PinType::BrepList)
            && source_node.kind == "panel.diagrid_brep"
            && matches!(w.from_pin.as_str(), "frames_brep" | "glass_brep");
        let native_move_brep_sink = n.kind == "output.nurbs_brep" && pin == "brep"
            && input_type == Some(PinType::Brep) && source_type == Some(PinType::Geometry)
            && (w.from_pin == "geometry" && (source_node.kind == "transform.move" || certified_scalar_brep_alias(&source_node.kind))
                || source_node.kind == "nurbs.split_surfaces" && matches!(w.from_pin.as_str(),"patch_low"|"patch_high"|"plane_low"|"plane_high")
                || native_plane_section_source);
        let native_brep_list_sink = pin == "brep" && n.kind == "output.nurbs_brep"
            && source_type == Some(PinType::BrepList) && input_type == Some(PinType::Brep)
            || pin == "geometry" && n.kind == "math.brep_mass_props" && source_type == Some(PinType::BrepList);
        let boolean_input = n.kind == "solid.boolean_many" && pin == "geometry"
            || n.kind == "solid.boolean_sets" && matches!(pin, "a" | "b");
        let collector_input = n.kind == "list.collect_geometry"
            && matches!(pin, "list_a" | "g0" | "g1" | "g2" | "g3" | "g4" | "g5" | "g6" | "g7");
        let native_set_input = boolean_input || collector_input;
        let native_set_scalar = native_set_input && source_type == Some(PinType::Brep)
            && w.from_pin == "brep" && certified_scalar_brep_alias(&source_node.kind);
        let native_set_list = native_set_input && source_type == Some(PinType::GeometryList)
            && matches!(source_node.kind.as_str(), "list.array_2d" | "list.collect_geometry")
            && w.from_pin == "list";
        let native_set_brep_list = native_set_input && source_type == Some(PinType::BrepList)
            && source_node.kind == "panel.diagrid_brep" && matches!(w.from_pin.as_str(), "frames_brep" | "glass_brep");
        let native_set_geometry = native_set_input && source_type == Some(PinType::Geometry)
            && input_type == Some(PinType::GeometryList);
        let native_collected_operand = source_node.kind == "list.collect_geometry" && w.from_pin == "list"
            && source_type == Some(PinType::GeometryList)
            && (matched_body_input || n.kind == "output.viewport" && pin == "geometry"
                || n.kind == "output.nurbs_brep" && pin == "brep");
        let native_set_sink = n.kind == "output.nurbs_brep" && pin == "brep"
            && input_type == Some(PinType::Brep) && source_type == Some(PinType::Geometry)
            && w.from_pin == "geometry" && matches!(source_node.kind.as_str(), "solid.boolean_many" | "solid.boolean_sets" | "solid.join_sheets");
        let native_array_list=source_node.kind=="list.array_2d"&&w.from_pin=="list"&&source_type==Some(PinType::GeometryList)
            &&pin=="geometry"&&input_type==Some(PinType::Geometry)
            &&matches!(n.kind.as_str(),"output.viewport"|"solid.join_sheets"|"list.array_2d"|"list.copy_to_points"|"transform.linear_array"|"transform.polar_array"
               |"transform.rectangular_array"|"transform.move"|"transform.rotate_z"|"transform.rotate_axis"
               |"transform.scale"|"transform.scale_xyz"|"solid.offset"|"solid.shell"|"solid.cap_holes"
               |"math.brep_mass_props"|"brep.deconstruct_topology"|"solid.fillet_edges_exact"|"solid.chamfer_edges_exact"|"solid.shell_openings_exact"|"brep.extract_faces");
        let native_facade_split = n.kind == "panel.diagrid_brep" && pin == "brep"
            && input_type == Some(PinType::Brep) && native_plane_section_source;
        if !(matches!(source_type, Some(PinType::Geometry | PinType::Brep))
            && (source_type == input_type || native_topology_input)
            || native_brep_move || native_brep_operand || native_diagrid_operand
            || native_move_brep_sink || native_brep_list_sink || native_array_list
            || native_set_scalar || native_set_list || native_set_brep_list || native_set_geometry
            || native_collected_operand || native_set_sink
            || native_surface_source || native_surface_split_source || native_facade_split)
        {
            return Err(bad(
                &n.id,
                format!(
                    "incompatible source {}.{} for {pin}",
                    source_node.id, w.from_pin
                ),
            ));
        }
        // Newly admitted operand spellings reuse the original native source
        // address used by this consumer. Keep previously accepted typed Move,
        // topology, report and document-sink addresses untouched. This avoids
        // changing legacy graph references or minting new operand topology IDs.
        let port = if native_set_scalar || native_brep_operand && !native_brep_move && !native_topology_input {
            "geometry"
        } else if native_diagrid_operand && !native_brep_list_sink {
            if w.from_pin == "frames_brep" { "frames" } else { "glass" }
        } else {
            w.from_pin.as_str()
        };
        Ok((w.from_node.clone(), port.to_owned()))
    }

    fn operand_body(&mut self, n: &NodeInstance, pin: &str) -> Result<BrepBodyV2> {
        let source = self.geometry_input_source(n, pin)?;
        if let Some(b) = self.operands.get(&source) {
            return Ok(b.clone());
        }
        // Deterministic, unambiguous identities are necessary even for ephemeral
        // operands: certified Booleans can incorporate them into topology lineage.
        // Batch member order, graph storage order and labels cannot rename a face.
        if source.0.len() > 2048
            || source.0.trim().is_empty()
            || source.0.chars().any(char::is_control)
        {
            return Err(bad(&n.id, "invalid upstream graph node identifier"));
        }
        let temporary = BodyId(format!("bp:{}:{}:{}", source.0.len(), source.0, source.1));
        let body = resolve_geometry(self, &source.0, &source.1, temporary)?;
        self.operands.insert(source, body.clone());
        Ok(body)
    }
    fn finite_scalar(&mut self, n: &NodeInstance, pin: &str) -> Result<f64> {
        number(&self.input(n, pin, PinType::Float)?).ok_or_else(|| bad(&n.id, pin))
    }
    fn composite(&mut self, n: &NodeInstance, id: &BodyId) -> Result<Option<BrepBodyV2>> {
        use tomo_nurbs::brep::v2::{
            boolean::ops::BooleanOpV2,
            transform,
        };
        let mut body = match n.kind.as_str() {
            "arch.curved_wall_opening" => curved_wall::evaluate(self, n, id)?,
            "solid.boolean_union" | "solid.boolean_difference" | "solid.boolean_intersection" => {
                let a = self.operand_body(n, "a")?;
                let b = self.operand_body(n, "b")?;
                let (left, right) = (a.id.clone(), b.id.clone());
                let operation = match n.kind.as_str() {
                    "solid.boolean_union" => BooleanOpV2::Union,
                    "solid.boolean_difference" => BooleanOpV2::Difference,
                    _ => BooleanOpV2::Intersection,
                };
                // The production command handles transformed operand frames, empty
                // sets and disconnected results. Local evaluation never edits the document.
                let mut evaluator = KernelSessionV2::new("blueprint:preview")?;
                evaluator.import_bodies_atomic_at(0, vec![a, b])?;
                evaluator.execute(KernelCommandV2::Boolean {
                    left,
                    right,
                    operation,
                })?;
                let mut solids = evaluator.entities().filter_map(|(_, e)| e.body());
                let first=solids.next().filter(|_|solids.next().is_none()).ok_or_else(||unsupported_op("blueprint_boolean","output is empty or contains multiple bodies; cannot represent it on a single geometry pin"))?;
                first.clone()
            }
            "transform.move" => self.operand_body(n, "geometry")?
                .moved_in_world(self.point(n, "offset")?)?,
            "transform.rotate_z" | "transform.rotate_axis" | "transform.scale" | "transform.scale_xyz" => {
                let args = self.rotate_scale(n)?;
                if args.is_list() {
                    return Err(bad(&n.id, "matched transform needs its complete geometry branch"));
                }
                let body = self.operand_body(n, "geometry")?;
                args.apply(&n.id, 0, &body)?
            }
            "transform.mirror" => mirror_in_world(
                &self.operand_body(n, "geometry")?,
                self.point(n, "origin")?,
                self.point(n, "normal")?,
            )?,
            "transform.orient"=>{
                let b=self.operand_body(n,"geometry")?;
                let tilt=self.finite_scalar(n,"tilt_deg")?.to_radians();
                let facing=self.finite_scalar(n,"facing_deg")?.to_radians();
                let x=transform::rotate_body(&b,Vec3::zero(),Vec3::unit_x(),tilt,1e-9)?.body;
                let z=transform::rotate_body(&x,Vec3::zero(),Vec3::unit_z(),facing,1e-9)?.body;
                transform::move_body(&z,self.point(n,"origin")?,1e-9)?.body
            }
            "solid.fillet_edges_exact" | "solid.chamfer_edges_exact" | "solid.shell_openings_exact" | "brep.extract_faces" => {
                let mut result = native_topology::produce(self, n)?.bodies;
                if result.len() != 1 { return Err(bad(&n.id, "select the complete native feature list")); }
                result.remove(0)
            }
            "solid.shell" | "solid.offset" => {
                let body = self.operand_body(n,"geometry")?;
                native_arrays::edit(self,n,body)?
            }
            "solid.beam"=>{
                let start=self.point(n,"start")?; let end=self.point(n,"end")?;
                let from = [self.dim(n, "width")?, self.dim(n, "depth")?];
                let w = self.finite_scalar(n, "end_width")?;
                let d = self.finite_scalar(n, "end_depth")?;
                let to = [if w > 0. { w } else { from[0] }, if d > 0. { d } else { from[1] }];
                native_beams::rectangular_member(
                    &n.id, id.clone(), start, end, native_beams::beam_up(start, end), from, to,
                )?
            }
            "arch.level_stack"=>return Err(unsupported_op("blueprint_level_stack","select the list output and assign an ID to each body; concatenated meshes are not a solid")),
            "arch.extrude_profile" => {
                let PinValue::Vec3List(points) = self.input(n, "points", PinType::Vec3List)? else {
                    return Err(bad(&n.id, "invalid profile"));
                };
                let mut p: Vec<_> = points.iter().map(|v| [v.x, v.y]).collect();
                if p.len() > 1 && p.first() == p.last() {
                    p.pop();
                }
                if p.len() < 3 {
                    return Err(bad(
                        &n.id,
                        "profile requires three distinct projected vertices",
                    ));
                }
                let outer = (0..p.len())
                    .map(|i| ProfileSegment::Line {
                        start: p[i],
                        end: p[(i + 1) % p.len()],
                    })
                    .collect();
                let mut body = sweep_extrude::create_extrude_profile(
                    id.clone(),
                    &PlanarProfile {
                        frame: Plane::xy(),
                        outer,
                        holes: vec![],
                    },
                    Vec3::unit_z() * self.dim(n, "height")?,
                    1e-9,
                )?;
                body.placement = translation(self.point(n, "origin")?)?;
                body
            }
            _ => return Ok(None),
        };
        body.id = id.clone();
        validate::validate(&body, 1e-9)?;
        Ok(Some(body))
    }
}

/// Bake only on a matching document revision. Duplicate IDs, invalid geometry
/// and stale edits must leave the document/history unchanged. The resulting
/// session owns all persistent topology; there is no Blueprint geometry store.
pub fn bake_exact_node(
    graph: &BlueprintGraph,
    node_id: &str,
    body_id: BodyId,
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<KernelReplyV2> {
    let body = evaluate_exact_node(graph, node_id, body_id)?;
    let archive = serde_json::to_string(&body).map_err(BrepV2Error::from)?;
    Ok(session.execute_at(expected_revision, KernelCommandV2::ImportBrep { archive })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Wire;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelOutputV2, KernelStepSchemaV2},
        measure::measure,
        step_io::read_step,
        Surface3D,
    };
    fn node(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
        NodeInstance {
            id: id.into(),
            kind: kind.into(),
            position: [0., 0.],
            params: p.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
            label: None,
        }
    }
    fn wire(a: &str, out: &str, b: &str, pin: &str) -> Wire {
        Wire {
            id: format!("{a}.{out}/{b}.{pin}"),
            from_node: a.into(),
            from_pin: out.into(),
            to_node: b.into(),
            to_pin: pin.into(),
        }
    }
    fn graph(nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1".into(),
            name: "Exact Blueprint".into(),
            description: String::new(),
            nodes,
            wires,
        }
    }
    fn id(s: &str) -> BodyId {
        BodyId(s.into())
    }


    fn section_line(name: &str, y: f64) -> NodeInstance {
        node(name, "curve.line", &[
            ("start", PinValue::Vec3(Vec3::new(0., y, 0.))),
            ("end", PinValue::Vec3(Vec3::new(6., y, 0.))),
        ])
    }

    #[test]
    fn exact_curve_collection_257_previews_and_lofts_every_authored_section() {
        use tomo_nurbs::brep::v2::command::KernelEntityV2;
        let mut g = graph(vec![node("roof", "nurbs.loft", &[])], vec![]);
        let mut native_sections = Vec::new();
        for i in 0..257 {
            let c = format!("curve-{i}");
            let l = format!("list-{i}");
            g.nodes.push(section_line(&c, i as f64));
            native_sections.push(tomo_nurbs::NurbsCurve::line(
                Vec3::new(0., i as f64, 0.), Vec3::new(6., i as f64, 0.),
            ));
            g.nodes.push(node(&l, "list.collect_curves", &[]));
            if i > 0 {
                g.wires.push(wire(&format!("list-{}", i-1), "curves", &l, "list_a"));
            }
            g.wires.push(wire(&c, "curve", &l, "c0"));
        }
        g.wires.push(wire("list-256", "curves", "roof", "curves"));
        let p = evaluate_exact_preview_batch(&g, &[ExactOutputPin {
            node: "list-256".into(), port: "curves".into(), body: id("curves"),
        }]).unwrap();
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        assert!(p.bodies.is_empty());
        let ExactPreviewVisualValue::Curves(curves) = &p.visuals[0].value else {
            panic!("expected exact native curve list");
        };
        assert_eq!(curves.len(), 257);
        for (i, curve) in curves.iter().enumerate() {
            let expected = KernelEntityV2::Curve {
                id: EntityIdV2(format!("curves:curve:{i}")),
                curve: Curve3D::Line {
                    start: Vec3::new(0., i as f64, 0.), end: Vec3::new(6., i as f64, 0.),
                },
            };
            assert_eq!(*curve, expected);
        }
        let expected = sweep_extrude::create_loft(id("roof"), &native_sections, 1e-9).unwrap();
        let actual = evaluate_exact_node(&g, "roof", id("roof")).unwrap();
        assert_eq!(actual, expected);
        validate::validate(&actual, 1e-9).unwrap();
    }

    #[test]
    fn exact_curve_collection_repeated_shared_paths_preserve_all_occurrences() {
        use tomo_nurbs::brep::v2::command::KernelEntityV2;
        let mut g = graph(vec![
            section_line("a", 0.), section_line("b", 1.),
            node("base", "list.collect_curves_dynamic", &[]),
        ], vec![
            wire("b", "curve", "base", "c7"),
            wire("a", "curve", "base", "c0"),
        ]);
        let mut previous = "base".to_owned();
        for i in 0..10 {
            let current = format!("repeat-{i}");
            g.nodes.push(node(&current, "list.collect_curves", &[]));
            g.wires.push(wire(&previous, "curves", &current, "list_b"));
            g.wires.push(wire(&previous, "curves", &current, "list_a"));
            previous = current;
        }
        let p = evaluate_exact_preview_batch(&g, &[ExactOutputPin {
            node: previous.clone(), port: "curves".into(), body: id("repeat"),
        }]).unwrap();
        assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
        let ExactPreviewVisualValue::Curves(curves) = &p.visuals[0].value else {
            panic!("expected repeated native curve list");
        };
        assert_eq!(curves.len(), 2048);
        for (i, curve) in curves.iter().enumerate() {
            let y = (i % 2) as f64;
            assert_eq!(*curve, KernelEntityV2::Curve {
                id: EntityIdV2(format!("repeat:curve:{i}")),
                curve: Curve3D::Line {start: Vec3::new(0.,y,0.), end: Vec3::new(6.,y,0.)},
            });
        }
        // Genuine cycle through an otherwise shared native collector.
        g.wires.push(wire(&previous, "curves", "base", "list_a"));
        let p = evaluate_exact_preview_batch(&g, &[ExactOutputPin {
            node: previous, port: "curves".into(), body: id("cycle"),
        }]).unwrap();
        assert!(p.visuals.is_empty());
        assert!(p.diagnostics[0].message.contains("cyclic native curve graph"));
    }

    #[test]
    fn exact_sections_sixty_five_match_native_loft() {
        let mut g = graph(vec![node("roof", "nurbs.loft", &[])], vec![]);
        let mut native_sections = Vec::new();
        for i in 0..65 {
            let c = format!("curve-{i}");
            let l = format!("list-{i}");
            g.nodes.push(section_line(&c, i as f64));
            native_sections.push(tomo_nurbs::NurbsCurve::line(
                Vec3::new(0., i as f64, 0.), Vec3::new(6., i as f64, 0.),
            ));
            g.nodes.push(node(&l, "list.collect_curves", &[]));
            if i > 0 {
                g.wires.push(wire(&format!("list-{}", i-1), "curves", &l, "list_a"));
            }
            g.wires.push(wire(&c, "curve", &l, "c0"));
        }
        g.wires.push(wire("list-64", "curves", "roof", "curves"));
        for chord in [false, true] {
            g.nodes[0].params.insert("chord_length".into(), PinValue::Bool(chord));
            let expected = if chord {
                sweep_extrude::create_loft_chord_length(id("roof"), &native_sections, 1e-9)
            } else {
                sweep_extrude::create_loft(id("roof"), &native_sections, 1e-9)
            }.unwrap();
            let actual = evaluate_exact_node(&g, "roof", id("roof")).unwrap();
            validate::validate(&actual, 1e-9).unwrap();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn exact_sections_deep_empty_diamond_preserves_loft_and_real_cycles() {
        let mut g = graph(vec![
            node("roof", "nurbs.loft", &[]), section_line("a", 0.), section_line("b", 1.),
        ], vec![]);
        for i in 0..1100 {
            let l = format!("empty-{i}");
            g.nodes.push(node(&l, "list.collect_curves", &[]));
            if i > 0 {
                let prev = format!("empty-{}", i-1);
                for pin in ["list_a", "list_b"] {
                    g.wires.push(wire(&prev, "curves", &l, pin));
                }
            }
        }
        g.nodes.push(node("sections", "list.collect_curves", &[]));
        g.wires.extend([
            wire("empty-1099", "curves", "sections", "list_a"),
            wire("a", "curve", "sections", "c0"),
            wire("b", "curve", "sections", "c11"),
            wire("sections", "curves", "roof", "curves"),
        ]);
        let actual = evaluate_exact_node(&g, "roof", id("roof")).unwrap();
        let expected = sweep_extrude::create_loft(id("roof"), &[
            tomo_nurbs::NurbsCurve::line(Vec3::new(0.,0.,0.), Vec3::new(6.,0.,0.)),
            tomo_nurbs::NurbsCurve::line(Vec3::new(0.,1.,0.), Vec3::new(6.,1.,0.)),
        ],1e-9).unwrap();
        assert_eq!(actual, expected);
        g.wires.push(wire("empty-1099", "curves", "empty-0", "list_a"));
        let error = evaluate_exact_node(&g, "roof", id("roof")).unwrap_err();
        assert!(error.to_string().contains("cyclic native curve graph"), "{error}");
    }

    #[test]
    fn exact_sections_shared_nonempty_list_keeps_each_ordered_occurrence() {
        let g = graph(vec![
            node("roof", "nurbs.loft", &[]), section_line("a", 0.),
            section_line("b", 1.), section_line("c", 2.),
            node("shared", "list.collect_curves", &[]),
            node("sections", "list.collect_curves", &[]),
        ], vec![
            wire("b", "curve", "shared", "c11"), wire("a", "curve", "shared", "c2"),
            wire("shared", "curves", "sections", "list_b"),
            wire("shared", "curves", "sections", "list_a"),
            wire("c", "curve", "sections", "c0"),
            wire("sections", "curves", "roof", "curves"),
        ]);
        let mut r = resolution(&g).unwrap();
        let actual = r.shape_sections(&g.nodes[0], "curves").unwrap();
        let expected: Vec<_> = [0., 1., 0., 1., 2.].into_iter().map(|y|
            tomo_nurbs::NurbsCurve::line(Vec3::new(0.,y,0.), Vec3::new(6.,y,0.))
        ).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn exact_long_numeric_and_geometry_dag_is_stack_safe_and_bakes_one_edit() {
        let mut nodes=vec![node("start","input.float_slider",&[("value",PinValue::Float(2.))])];
        let mut wires=Vec::new();
        let mut previous="start".to_owned(); let mut previous_port="value";
        for i in 0..350 {
            let n=format!("add-{i}");
            nodes.push(node(&n,"math.add",&[("b",PinValue::Float(1.))]));
            wires.push(wire(&previous,previous_port,&n,"a"));
            previous=n;previous_port="result";
        }
        nodes.push(node("box","solid.box",&[("depth",PinValue::Float(1.)),("height",PinValue::Float(1.))]));
        wires.push(wire(&previous,previous_port,"box","width"));
        previous="box".to_owned();
        for i in 0..350 {
            let n=format!("move-{i}");
            nodes.push(node(&n,"transform.move",&[("offset",PinValue::Vec3(Vec3::new(1.,0.,0.)))]));
            wires.push(wire(&previous,"geometry",&n,"geometry"));
            previous=n;
        }
        let g=graph(nodes,wires);
        let base=evaluate_exact_node(&g,"box",id("base")).unwrap();
        let request=ExactOutputPin{node:previous.clone(),port:"geometry".into(),body:id("long-body")};
        let preview=evaluate_exact_preview_batch(&g,&[request.clone()]).unwrap();
        assert!(preview.diagnostics.is_empty(),"{:?}",preview.diagnostics);
        assert_eq!(preview.bodies.len(),1);
        assert_eq!(measure(&preview.bodies[0]).unwrap().volume,352.);
        assert_eq!(preview.bodies[0].placement.frame().origin,base.placement.frame().origin+Vec3::new(350.,0.,0.));
        let mut session=KernelSessionV2::new("long-graph").unwrap();
        bake_exact_ports(&g,[(request.node.as_str(),request.port.as_str(),&request.body)],&mut session,0).unwrap();
        assert_eq!(session.history_depths(),(1,0));
        let body=session.body(&EntityIdV2(request.body.0.clone())).unwrap();
        assert_eq!(body,&preview.bodies[0]);
        session.execute(KernelCommandV2::Undo{}).unwrap(); assert_eq!(session.entities().count(),0);
        session.execute(KernelCommandV2::Redo{}).unwrap(); assert_eq!(session.entities().count(),1);
        let mut cyclic=g.clone();
        let first=cyclic.wires.iter_mut().find(|w|w.to_node=="move-0"&&w.to_pin=="geometry").unwrap();
        first.from_node=previous;
        let rejected=evaluate_exact_preview_batch(&cyclic,&[request]).unwrap();
        assert!(rejected.bodies.is_empty());
        assert!(rejected.diagnostics[0].message.contains("cyclic"));
    }

    #[test]
    fn exact_deep_matched_transform_chain_preserves_native_list_members() {
        let mut nodes=vec![node("centers","list.make_vec3",&[("xs",PinValue::FloatList(vec![1.,4.]))]),
            node("sphere","solid.sphere",&[("radius",PinValue::Float(0.5))])];
        let mut wires=vec![wire("centers","points","sphere","center")];
        let mut previous="sphere".to_owned();
        for i in 0..350 {
            let n=format!("move-{i}");
            nodes.push(node(&n,"transform.move",&[("offset",PinValue::Vec3(Vec3::new(1.,0.,0.)))]));
            wires.push(wire(&previous,"geometry",&n,"geometry")); previous=n;
        }
        let g=graph(nodes,wires);
        let result=evaluate_exact_preview_batch(&g,&[ExactOutputPin{node:previous,port:"geometry".into(),body:id("long-list")}]).unwrap();
        assert!(result.diagnostics.is_empty(),"{:?}",result.diagnostics);
        assert_eq!(result.groups[0].members.len(),2);
        assert_eq!(result.bodies.iter().map(|b|b.placement.frame().origin).collect::<Vec<_>>(),[Vec3::new(351.,0.,0.),Vec3::new(354.,0.,0.)]);
    }

    #[test]
    fn graph_mapper_legacy_shapes_drive_exact_native_radii() {
        let samples = [12., 4., 8., 8., 10.];
        for (kind, p0, p1) in [
            ("bezier", 0.25, 0.75),
            ("gaussian", 0.5, 0.2),
            ("sine", 0., 1.),
            ("power", 2., 0.),
        ] {
            let mut nodes = vec![
                node("samples", "input.float_list", &[("values", PinValue::FloatList(samples.to_vec()))]),
                node("shape", "input.float_slider", &[("value", PinValue::Float(p0))]),
                node("mapper", "math.graph_mapper", &[
                    ("kind", PinValue::String(kind.into())),
                    ("p1", PinValue::Float(p1)),
                ]),
            ];
            let mut wires = vec![wire("samples", "values", "mapper", "values"), wire("shape", "value", "mapper", "p0")];
            let records: Vec<_> = (0..samples.len()).map(|i| {
                let (pick, lift, ball) = (format!("pick-{i}"), format!("lift-{i}"), format!("ball-{i}"));
                nodes.push(node(&pick, "list.get_float", &[("index", PinValue::Int(i as i64))]));
                nodes.push(node(&lift, "math.add", &[("b", PinValue::Float(2.))]));
                nodes.push(node(&ball, "solid.sphere", &[]));
                wires.extend([
                    wire("mapper", "values", &pick, "values"),
                    wire(&pick, "value", &lift, "a"),
                    wire(&lift, "result", &ball, "radius"),
                ]);
                (ball, id(&format!("sphere-{i}")))
            }).collect();
            let mut g = graph(nodes, wires);
            let read_radii = |g: &BlueprintGraph| {
                let PinValue::FloatList(expected) = Evaluator::new(g).evaluate_output("mapper", "values") else {
                    panic!("expected legacy Graph Mapper FloatList");
                };
                assert_eq!(expected.len(), samples.len());
                assert_eq!(expected[2], expected[3], "repeated samples survive in their authored positions");
                let outputs: Vec<_> = records.iter().map(|(node, body)|
                    ExactOutputPin { node: node.clone(), port: "geometry".into(), body: body.clone() }).collect();
                let preview = evaluate_exact_preview_batch(g, &outputs).unwrap();
                assert!(preview.diagnostics.is_empty(), "{kind}: {:?}", preview.diagnostics);
                let mut session = KernelSessionV2::new("graph-mapper").unwrap();
                bake_exact_ports(g, records.iter().map(|(node, body)| (node.as_str(), "geometry", body)),
                    &mut session, 0).unwrap();
                assert_eq!((session.revision(), session.entities().count()), (1, expected.len()));
                assert_eq!(preview.bodies.len(), expected.len());
                for ((preview_body, (_, body_id)), &expected) in preview.bodies.iter().zip(&records).zip(&expected) {
                    let baked = session.body(&EntityIdV2(body_id.0.clone())).unwrap();
                    for body in [preview_body, baked] {
                        assert!(body.faces.iter().all(|face|
                            matches!(&face.surface, Surface3D::Sphere { radius, .. } if (*radius - (2. + expected)).abs() < 1e-12)));
                    }
                }
                expected
            };
            let first = read_radii(&g);
            g.nodes[1].params.insert("value".into(), PinValue::Float(p0 + 0.1));
            assert_ne!(read_radii(&g), first, "{kind}: live shape edit did not reach exact outputs");
        }
    }

    #[test]
    fn graph_mapper_exact_bridge_keeps_empty_singleton_and_unknown_fallback() {
        for (kind, input) in [
            ("power", PinValue::FloatList(Vec::new())),
            ("power", PinValue::FloatList(vec![14.])),
            ("sine", PinValue::Float(9.)),
            ("gaussian", PinValue::Int(11)),
            ("unrecognized-shape", PinValue::FloatList(vec![4., 8., 8.])),
        ] {
            let g = graph(
                vec![
                    node("mapper", "math.graph_mapper", &[("values", input), ("kind", PinValue::String(kind.into()))]),
                    node("count", "list.length", &[]),
                    node("lift", "math.add", &[("b", PinValue::Float(2.))]),
                    node("sphere", "solid.sphere", &[]),
                ],
                vec![
                    wire("mapper", "values", "count", "values"),
                    wire("count", "count", "lift", "a"),
                    wire("lift", "result", "sphere", "radius"),
                ],
            );
            let PinValue::FloatList(expected) = Evaluator::new(&g).evaluate_output("mapper", "values") else {
                panic!("expected legacy Graph Mapper FloatList");
            };
            let mut resolver = resolution(&g).unwrap();
            resolver.numeric_source("mapper").unwrap();
            if kind == "unrecognized-shape" {
                assert!(resolver.engine.diagnostics.iter().any(|d| d.severity == "warning" &&
                    d.message.contains("unknown kind 'unrecognized-shape'") &&
                    d.message.contains("Returning values unchanged")));
            }
            let PinValue::FloatList(values) = &resolver.engine.cache[&("mapper".into(), "values".into())] else {
                panic!("expected exact Graph Mapper FloatList");
            };
            assert_eq!(values, &expected);
            let body = evaluate_exact_node(&g, "sphere", id("count-sphere")).unwrap();
            assert!(body.faces.iter().all(|f|
                matches!(&f.surface, Surface3D::Sphere { radius, .. } if *radius == 2. + expected.len() as f64)));
        }
    }

    #[test]
    fn authored_scalar_expression_drives_exact_geometry_in_slot_order() {
        let mut g = graph(
            vec![
                node("span", "input.float_literal", &[("value", PinValue::Float(9.))]),
                node("rise", "input.float_literal", &[("value", PinValue::Float(4.))]),
                node("formula", "math.expression_scalar", &[
                    ("expression", PinValue::String("2*rise-span/3".into())),
                    ("variable_slots", PinValue::String(r#"["span","rise"]"#.into())),
                ]),
                node("box", "solid.box", &[("depth", PinValue::Float(2.)), ("height", PinValue::Float(3.))]),
            ],
            vec![wire("rise", "value", "formula", "v1"), wire("span", "value", "formula", "v0"),
                wire("formula", "result", "box", "width")],
        );
        let read = |g: &BlueprintGraph| measure(&evaluate_exact_node(g, "box", id("out")).unwrap()).unwrap().volume;
        assert_eq!(read(&g), 30.);
        g.nodes[1].params.insert("value".into(), PinValue::Float(5.));
        assert_eq!(read(&g), 42.);

        for expression in ["span/0", "span + absent", "1e999", "Format(span)"] {
            g.nodes[2].params.insert("expression".into(), PinValue::String(expression.into()));
            let mut scene = KernelSessionV2::new("scene").unwrap();
            assert!(bake_exact_node(&g, "box", id("out"), &mut scene, 0).is_err());
            assert_eq!((scene.revision(), scene.entities().count()), (0, 0));
        }
        g.wires.remove(0); // The declared but unused v1 need not be wired.
        g.nodes[2].params.insert("expression".into(), PinValue::String("span".into()));
        assert_eq!(read(&g), 54.);
        g.nodes[2].params.insert("expression".into(), PinValue::String("rise".into()));
        assert!(evaluate_exact_node(&g, "box", id("out")).is_err());
    }

    #[test]
    fn a_mixed_consumer_standalone_panel_has_a_strict_scalar_view() {
        let mut g = graph(
            vec![
                node("panel", "gh.unmapped", &[
                    ("gh_scalar_expression_panel", PinValue::Bool(true)),
                    ("user_text", PinValue::String(" 9 ".into())),
                ]),
                node("formula", "math.expression_scalar", &[("expression", PinValue::String("x-4".into()))]),
                node("box", "solid.box", &[("depth", PinValue::Float(2.)), ("height", PinValue::Float(3.))]),
            ],
            vec![wire("panel", "panel", "formula", "v0"), wire("formula", "result", "box", "width")],
        );
        assert_eq!(measure(&evaluate_exact_node(&g, "box", id("out")).unwrap()).unwrap().volume, 30.);
        for text in ["1\n2", "Infinity", "4m", "not a number"] {
            g.nodes[0].params.insert("user_text".into(), PinValue::String(text.into()));
            assert!(evaluate_exact_node(&g, "box", id("out")).is_err(), "{text}");
        }
    }

    #[test]
    fn a_mixed_number_reader_resolves_only_the_exact_scalar_socket() {
        let mut g = graph(
            vec![
                node("num", "gh.unmapped", &[("gh_scalar_expression_number", PinValue::Float(3.5))]),
                node("formula", "math.expression_scalar", &[("expression", PinValue::String("x+x".into()))]),
                node("list", "list.length", &[]),
                node("box", "solid.box", &[("depth", PinValue::Float(2.)), ("height", PinValue::Float(3.))]),
            ],
            vec![wire("num", "number", "formula", "v0"), wire("num", "number", "list", "values"),
                 wire("formula", "result", "box", "width")],
        );
        let read = |g: &BlueprintGraph| evaluate_exact_node(g, "box", id("out"));
        assert_eq!(measure(&read(&g).unwrap()).unwrap().volume, 42.0);
        assert_eq!(g.wires[1].to_node, "list");
        assert_eq!(g.wires[1].to_pin, "values");
        g.wires[0].from_pin = "other".into();
        assert!(read(&g).is_err());
        g.wires[0].from_pin = "number".into();
        g.wires.push(wire("list", "length", "num", "number"));
        assert!(read(&g).is_err(), "a sourced Number must not use the old scalar");
    }

    #[test]
    fn exact_tree_spheres_preserve_paths_empty_branches_and_duplicate_objects() {
        fn branch<T: Clone>(path: &[i32], items: &[T]) -> TreeBranch<T> {
            TreeBranch { path: path.into(), items: items.into() }
        }
        let mut g=graph(vec![
            node("x", "input.float_tree", &[("values", PinValue::FloatTree(vec![
                branch(&[2,4], &[-2.,4.,4.,0.,-2.]), branch(&[3], &[]), branch(&[7,1], &[12.,0.,-1.125]),
            ]))]),
            node("y", "input.float_tree", &[("values", PinValue::FloatTree(vec![
                branch(&[7,1], &[20.,24.]), branch(&[2,4], &[10.]), branch(&[3], &[]),
            ]))]),
            node("mask", "input.bool_tree", &[("values", PinValue::BoolTree(vec![
                branch(&[7,1], &[true,false]), branch(&[2,4], &[true,true,true,false]), branch(&[3], &[true]),
            ]))]),
            node("points", "tree.make_vec3", &[]),
            node("kept", "tree.cull_points", &[]),
            node("radius", "input.float_slider", &[("value", PinValue::Float(0.125))]),
            node("spheres", "tree.sphere", &[]),
        ], vec![
            wire("x","values","points","xs"), wire("y","values","points","ys"),
            wire("points","points","kept","points"), wire("mask","values","kept","pattern"),
            wire("kept","points","spheres","centers"), wire("radius","value","spheres","radius"),
        ]);
        let check = |g: &BlueprintGraph, first: Vec3, fourth: Vec3, radius| {
            let preview=evaluate_exact_preview_batch(g, &[ExactOutputPin {
                node:"spheres".into(), port:"geometry".into(), body:id("tree"),
            }]).unwrap();
            assert!(preview.diagnostics.is_empty(), "{:?}",preview.diagnostics);
            assert_eq!(preview.groups.len(),1);
            assert_eq!(serde_json::to_value(&preview.groups[0].branches).unwrap(),serde_json::json!([
                {"path":[2,4],"start":0,"count":4}, {"path":[3],"start":4,"count":0},
                {"path":[7,1],"start":4,"count":2},
            ]));
            let centers=[first,Vec3::new(4.,10.,0.),Vec3::new(4.,10.,0.),fourth,
                Vec3::new(12.,20.,0.),Vec3::new(-1.125,24.,0.)];
            assert_eq!(preview.bodies.iter().map(|b| b.placement.frame().origin).collect::<Vec<_>>(),centers);
            for body in &preview.bodies {
                assert!(body.faces.iter().all(|f| matches!(&f.surface, Surface3D::Sphere { radius: actual,.. } if *actual==radius)));
            }
            let ids:Vec<_>=(0..centers.len()).map(|i| id(&format!("baked-{i}"))).collect();
            let pins:Vec<_>=ids.iter().enumerate().map(|(i,body)| ExactBakePin {
                node:"spheres",port:"geometry",item:Some(i),body,
            }).collect();
            assert!(evaluate_exact_bake_pins(g,&pins[..5]).is_err());
            let baked=evaluate_exact_bake_pins(g,&pins).unwrap();
            for ((baked,preview),id) in baked.iter().zip(&preview.bodies).zip(&ids) {
                assert_eq!(&baked.id,id);
                assert_eq!(baked.placement,preview.placement);
            }
        };
        check(&g,Vec3::new(-2.,10.,0.),Vec3::new(-2.,10.,0.),0.125);
        g.nodes[2].params.insert("values".into(), PinValue::BoolTree(vec![
            branch(&[2,4], &[true,true,true,true,false]), branch(&[3], &[]), branch(&[7,1], &[true,false]),
        ]));
        g.nodes[5].params.insert("value".into(), PinValue::Float(0.25));
        let restored:BlueprintGraph=serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
        check(&restored,Vec3::new(-2.,10.,0.),Vec3::new(0.,10.,0.),0.25);

        let output = ExactOutputPin { node: "spheres".into(), port: "geometry".into(), body: id("tree-mask") };
        let mut changed = restored.clone();
        // The second nonempty points branch has an explicitly empty mask;
        // the first has no matching mask. Neither may borrow another branch.
        changed.nodes[2].params.insert("values".into(), PinValue::BoolTree(vec![
            branch(&[7,1], &[]), branch(&[9], &[true]),
        ]));
        let empty = evaluate_exact_preview_batch(&changed, std::slice::from_ref(&output)).unwrap();
        assert!(empty.diagnostics.is_empty(), "{:?}", empty.diagnostics);
        assert!(empty.bodies.is_empty());
        assert_eq!(serde_json::to_value(&empty.groups[0].branches).unwrap(), serde_json::json!([
            {"path":[2,4],"start":0,"count":0}, {"path":[3],"start":0,"count":0},
            {"path":[7,1],"start":0,"count":0},
        ]));
        let ids: Vec<_> = (0..6).map(|i| id(&format!("stale-{i}"))).collect();
        let stale: Vec<_> = ids.iter().enumerate().map(|(i, body)| ExactBakePin {
            node: "spheres", port: "geometry", item: Some(i), body,
        }).collect();
        assert!(evaluate_exact_bake_pins(&changed, &stale).is_err());

        changed.nodes[2].params.insert("values".into(), PinValue::BoolTree(vec![
            branch(&[2,4], &[true]), branch(&[2,4], &[false]),
        ]));
        let invalid = evaluate_exact_preview_batch(&changed, std::slice::from_ref(&output)).unwrap();
        assert!(invalid.bodies.is_empty());
        assert_eq!(invalid.diagnostics.len(), 1);
        assert!(evaluate_exact_bake_pins(&changed, &stale).is_err());

        // Keep an incompatible stock scalar wire attached: defaulting the
        // radius would silently model a Sphere the authored input did not ask for.
        let legacy = graph(vec![
            restored.nodes[0].clone(), node("flat", "solid.sphere", &[]),
        ], vec![wire("x","values","flat","radius")]);
        let invalid = evaluate_exact_preview_batch(&legacy, &[ExactOutputPin {
            node: "flat".into(), port: "geometry".into(), body: id("legacy-sphere"),
        }]).unwrap();
        assert!(invalid.bodies.is_empty());
        assert_eq!(invalid.diagnostics.len(), 1);

        g.nodes.extend([
            node("offsets", "list.make_vec3", &[("xs", PinValue::FloatList(vec![-1.,1.,3.]))]),
            node("move", "transform.move", &[]),
        ]);
        g.wires.extend([wire("spheres","geometry","move","geometry"), wire("offsets","points","move","offset")]);
        let moved=evaluate_exact_preview_batch(&g,&[ExactOutputPin {
            node:"move".into(), port:"geometry".into(), body:id("moved-tree"),
        }]).unwrap();
        assert!(moved.diagnostics.is_empty(), "{:?}",moved.diagnostics);
        assert_eq!(serde_json::to_value(&moved.groups[0].branches).unwrap(),serde_json::json!([
            {"path":[2,4],"start":0,"count":4}, {"path":[3],"start":4,"count":0},
            {"path":[7,1],"start":4,"count":3},
        ]));
        assert_eq!(moved.bodies.iter().map(|b|b.placement.frame().origin).collect::<Vec<_>>(),[
            Vec3::new(-3.,10.,0.),Vec3::new(5.,10.,0.),Vec3::new(7.,10.,0.),Vec3::new(3.,10.,0.),
            Vec3::new(11.,20.,0.),Vec3::new(-0.125,24.,0.),Vec3::new(1.875,24.,0.),
        ]);
    }

    #[test]
    fn exact_chord_length_loft_preview_matches_one_persistent_bake() {
        let line = |name, y, z| {
            node(name, "curve.line", &[
                ("start", PinValue::Vec3(Vec3::new(0., y, z))),
                ("end", PinValue::Vec3(Vec3::new(4., y, z))),
            ])
        };
        let mut g = graph(
            vec![
                line("bottom", 0., 0.),
                line("middle", 4., 2.),
                line("top", 12., 0.),
                node("sections", "list.collect_curves", &[]),
                node("loft", "nurbs.loft", &[("chord_length", PinValue::Bool(true))]),
                node("view", "output.viewport", &[]),
            ],
            vec![
                wire("bottom", "curve", "sections", "c0"),
                wire("middle", "curve", "sections", "c1"),
                wire("top", "curve", "sections", "c2"),
                wire("sections", "curves", "loft", "curves"),
                wire("loft", "geometry", "view", "geometry"),
            ],
        );
        let key = EntityIdV2("baked:loft".into());
        let body = evaluate_exact_node(&g, "loft", id(&key.0)).unwrap();
        assert_eq!(evaluate_exact_port(&g, "loft", "brep", id(&key.0)).unwrap(), body);
        let Surface3D::NurbsSurface { surface } = &body.faces[0].surface else {
            panic!("expected exact spline surface");
        };
        let q = 20_f64.sqrt() / (20_f64.sqrt() + 68_f64.sqrt());
        assert!(surface.evaluate(0.33, q).distance(Vec3::new(1.32, 4., 2.)) < 1e-10);
        let legacy = crate::evaluate_graph(&g);
        assert_eq!(legacy.meshes.len(), 1, "{:?}", legacy.diagnostics);
        // A regular viewport vertex at (u=0,v=1/2) differs from the
        // middle-section vertex that the old uniform loft would emit.
        let p = surface.evaluate(0., 0.5);
        let has_vertex = |q| legacy.meshes[0].positions.iter().any(|v| {
            Vec3::new(v[0].into(), v[1].into(), v[2].into()).distance(q) < 1e-6
        });
        assert!(has_vertex(p));
        assert!(!has_vertex(Vec3::new(0., 4., 2.)));

        let mut session = KernelSessionV2::new("loft-scene").unwrap();
        assert_eq!(session.entities().count(), 0);
        let receipt = bake_exact_node(&g, "loft", id(&key.0), &mut session, 0).unwrap();
        assert_eq!((receipt.base_revision, receipt.revision), (0, 1));
        assert_eq!(session.body(&key).unwrap(), &body);
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(session.entity(&key).is_none());
        session.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(session.body(&key).unwrap(), &body);

        g.nodes.iter_mut().find(|n| n.id == "loft").unwrap().params.remove("chord_length");
        let old = evaluate_exact_node(&g, "loft", id(&key.0)).unwrap();
        let Surface3D::NurbsSurface { surface } = &old.faces[0].surface else {
            panic!("expected exact spline surface");
        };
        assert!(surface.evaluate(0.33, 0.5).distance(Vec3::new(1.32, 4., 2.)) < 1e-10);
    }

    #[test]
    fn exact_wired_box_bakes_once_roundtrips_step_undo_redo() {
        let g = graph(
            vec![
                node("a", "input.float_slider", &[("value", PinValue::Float(6.))]),
                node("b", "math.add", &[("b", PinValue::Int(2))]),
                node("d", "input.vec3", &[("y", PinValue::Float(5.))]),
                node(
                    "s",
                    "solid.box",
                    &[
                        ("width", PinValue::Float(99.)),
                        ("depth", PinValue::Float(3.)),
                    ],
                ),
            ],
            vec![
                wire("a", "value", "b", "a"),
                wire("b", "result", "s", "width"),
                wire("d", "vec", "s", "center"),
            ],
        );
        let key = EntityIdV2("baked:1".into());
        let mut s = KernelSessionV2::new("scene").unwrap();
        let body = evaluate_exact_node(&g, "s", id(&key.0)).unwrap();
        let props = measure(&body).unwrap();
        assert_eq!(props.volume, 48.);
        assert_eq!(props.centroid, Vec3::new(0., 5., 0.));
        assert_eq!(s.entities().count(), 0);
        let receipt = bake_exact_node(&g, "s", id(&key.0), &mut s, 0).unwrap();
        assert_eq!((receipt.base_revision, receipt.revision), (0, 1));
        assert_eq!(s.history_depths(), (1, 0));
        assert_eq!(s.body(&key).unwrap(), &body);
        assert!(bake_exact_node(&g, "s", id(&key.0), &mut s, 1).is_err()); // cannot overwrite
        assert!(bake_exact_node(&g, "s", id("new"), &mut s, 0).is_err()); // stale
        assert_eq!(
            (s.revision(), s.entities().count(), s.history_depths()),
            (1, 1, (1, 0))
        );
        for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
            let out = s
                .execute(KernelCommandV2::ExportStep {
                    entity: key.clone(),
                    schema,
                })
                .unwrap()
                .output;
            let KernelOutputV2::Step { text } = out else {
                panic!("no STEP")
            };
            assert!(text.contains("ADVANCED_FACE"));
            assert!(!text.contains("FACETED_BREP"));
            assert_eq!(measure(&read_step(&text).unwrap()).unwrap().volume, 48.);
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(s.entity(&key).is_none());
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(s.body(&key).unwrap(), &body);
    }

    #[test]
    fn exact_native_primitive_surfaces_and_segment_independence() {
        for kind in [
            "solid.cylinder",
            "solid.cone",
            "solid.sphere",
            "solid.torus",
        ] {
            let mut g = graph(vec![node("s", kind, &[])], vec![]);
            let body = evaluate_exact_node(&g, "s", id("round")).unwrap();
            assert!(body.faces.iter().any(|f| matches!(
                (&f.surface, kind),
                (Surface3D::Cylinder { .. }, "solid.cylinder")
                    | (Surface3D::Cone { .. }, "solid.cone")
                    | (Surface3D::Sphere { .. }, "solid.sphere")
                    | (Surface3D::Torus { .. }, "solid.torus")
            )));
            for k in ["segments", "u_segments", "v_segments"] {
                g.nodes[0].params.insert(k.into(), PinValue::Int(3));
            }
            assert_eq!(body, evaluate_exact_node(&g, "s", id("round")).unwrap());
            let mut session = KernelSessionV2::new("rounds").unwrap();
            bake_exact_node(&g, "s", id("round"), &mut session, 0).unwrap();
            let entity = EntityIdV2("round".into());
            assert_eq!(session.body(&entity).unwrap(), &body);
            for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
                let KernelOutputV2::Step { text } = session
                    .execute(KernelCommandV2::ExportStep {
                        entity: entity.clone(),
                        schema,
                    })
                    .unwrap()
                    .output
                else {
                    panic!("expected STEP from {kind}")
                };
                assert_eq!(read_step(&text).unwrap(), body, "{kind}");
            }
        }
    }

    #[test]
    fn exact_profile_extrusion_keeps_the_authored_source_and_validates_closed_geometry() {
        for (kind, volume) in [
            ("curve.rectangle", 30.),
            ("curve.circle", 12. * std::f64::consts::PI),
        ] {
            let center = Vec3::new(3., -5., 8.);
            let mut g = graph(
                vec![
                    node(
                        "profile",
                        kind,
                        &[
                            ("center", PinValue::Vec3(center)),
                            ("width", PinValue::Float(2.)),
                            ("depth", PinValue::Float(5.)),
                            ("radius", PinValue::Float(2.)),
                            ("segments", PinValue::Int(3)),
                        ],
                    ),
                    node(
                        "ex",
                        "solid.extrude",
                        &[("direction", PinValue::Vec3(Vec3::new(0., 0., -3.)))],
                    ),
                ],
                vec![wire("profile", "curve", "ex", "curve")],
            );
            let mut session = KernelSessionV2::new("extrude").unwrap();
            let body = evaluate_exact_node(&g, "ex", id("out")).unwrap();
            let mass = measure(&body).unwrap();
            assert!((mass.volume - volume).abs() < 1e-10);
            assert!((mass.centroid - Vec3::new(3., -5., 6.5)).length() < 1e-10);
            bake_exact_node(&g, "ex", id("out"), &mut session, 0).unwrap();
            if kind == "curve.circle" {
                assert!(body.edges.iter().any(|e| matches!(
                    e.curve,
                    tomo_nurbs::brep::v2::Curve3D::Arc { .. }
                        | tomo_nurbs::brep::v2::Curve3D::Circle { .. }
                )));
            }
            g.nodes[1]
                .params
                .insert("cap".into(), PinValue::Bool(false));
            let open = evaluate_exact_node(&g, "ex", id("second")).unwrap();
            assert_eq!(open.shells.len(), 1);
            assert_eq!(open.shells[0].kind, tomo_nurbs::brep::v2::ShellKind::Open);
            assert_eq!(open.faces.len() + 2, body.faces.len());
            assert!(open.coedges.iter().any(|edge| edge.twin.is_none()));
            bake_exact_node(&g, "ex", id("second"), &mut session, 1).unwrap();
            assert_eq!(session.body(&EntityIdV2("second".into())).unwrap(), &open);
            assert_eq!(session.body(&EntityIdV2("out".into())).unwrap(), &body);
            assert_eq!(session.history_depths(), (2, 0));

            g.nodes[1].params.insert(
                "direction".into(),
                PinValue::Vec3(Vec3::new(0., 0., 0.)),
            );
            assert!(bake_exact_node(&g, "ex", id("invalid"), &mut session, 2).is_err());
            assert!(session.entity(&EntityIdV2("invalid".into())).is_none());
            assert_eq!(session.revision(), 2);
            assert_eq!(session.history_depths(), (2, 0));
        }
        let g = graph(vec![node("face", "solid.plane", &[])], vec![]);
        let body = evaluate_exact_node(&g, "face", id("open")).unwrap();
        assert_eq!(body.faces.len(), 1);
        assert_eq!(body.shells[0].kind, tomo_nurbs::brep::v2::ShellKind::Open);
    }

    fn sphere_radius(body: &BrepBodyV2) -> f64 {
        match &body.faces[0].surface {
            Surface3D::Sphere { radius, .. } => *radius,
            other => panic!("expected an exact sphere, got {other:?}"),
        }
    }

    #[test]
    fn exact_scalar_math_drives_edited_preview_and_bake() {
        use PinValue::{Float, Int};

        let cos30 = 3.0_f64.sqrt() / 2.;
        for (kind, port, input, params, [before, after], [r0, r1]) in [
            (
                "math.pow", "result", "base",
                vec![("exp", Float(2.))],
                [Int(3), Int(4)], [9., 16.],
            ),
            (
                "math.clamp", "result", "value",
                vec![("min", Float(5.)), ("max", Float(2.))],
                [Float(9.), Float(4.)], [5., 4.],
            ),
            (
                "math.remap", "result", "value",
                vec![("in_max", Float(4.)), ("out_min", Float(2.)), ("out_max", Float(10.))],
                [Float(2.), Float(4.)], [6., 10.],
            ),
            (
                "math.sin_cos", "sin", "angle_deg",
                vec![],
                [Float(30.), Float(60.)], [0.5, cos30],
            ),
            (
                "math.sin_cos", "cos", "angle_deg",
                vec![],
                [Float(30.), Float(60.)], [cos30, 0.5],
            ),
        ] {
            let slider = if matches!(&before, Int(_)) {
                "input.int_slider"
            } else {
                "input.float_slider"
            };
            let mut g = graph(
                vec![
                    node("slider", slider, &[("value", before)]),
                    node("op", kind, &params),
                    node("ball", "solid.sphere", &[]),
                ],
                vec![wire("slider", "value", "op", input), wire("op", port, "ball", "radius")],
            );
            let sphere = id("scalar-math-sphere");
            let preview = |g: &BlueprintGraph, expected: f64| {
                let body = evaluate_exact_node(g, "ball", sphere.clone()).unwrap();
                let radius = sphere_radius(&body);
                assert!((radius - expected).abs() < 1e-12, "{kind}.{port}: {radius} != {expected}");
                body
            };
            let mut session = KernelSessionV2::new("scalar-math").unwrap();
            preview(&g, r0);
            g.nodes[0].params.insert("value".into(), after);
            let edited = preview(&g, r1);
            assert_eq!((session.revision(), session.entities().count()), (0, 0));
            let receipt = bake_exact_node(&g, "ball", sphere.clone(), &mut session, 0).unwrap();
            assert_eq!((receipt.revision, session.entities().count()), (1, 1));
            assert_eq!(session.body(&EntityIdV2(sphere.0)).unwrap(), &edited);
        }
    }

    fn sphere_from_list(producer: NodeInstance, index: PinValue) -> BlueprintGraph {
        graph(
            vec![
                producer,
                node("item", "list.get_float", &[("index", index)]),
                node("ball", "solid.sphere", &[]),
            ],
            vec![
                wire("numbers", "values", "item", "values"),
                wire("item", "value", "ball", "radius"),
            ],
        )
    }

    #[test]
    fn domain_interval_live_graph_drives_exact_preview_and_bake() {
        let mut g = sphere_from_list(node("numbers", "list.domain_range", &[]), PinValue::Int(1));
        g.nodes.extend([
            node("start", "input.float_literal", &[("value", PinValue::Float(3.))]),
            node("domain", "math.construct_domain", &[("end", PinValue::Float(1.))]),
            node("parts", "math.deconstruct_domain", &[]),
            node("steps", "input.float_slider", &[("value", PinValue::Float(4.))]),
        ]);
        g.wires.extend([
            wire("start", "value", "domain", "start"),
            wire("domain", "domain", "numbers", "domain"),
            wire("domain", "domain", "parts", "domain"),
            wire("steps", "value", "numbers", "steps"),
        ]);
        g.nodes.extend([node("first", "solid.sphere", &[]), node("last", "solid.sphere", &[])]);
        g.wires.extend([wire("parts", "start", "first", "radius"), wire("parts", "end", "last", "radius")]);
        let mut session = KernelSessionV2::new("typed-domain").unwrap();
        let first = evaluate_exact_node(&g, "ball", id("sphere")).unwrap();
        assert_eq!(sphere_radius(&first), 2.5);
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "first", id("start")).unwrap()), 3.);
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "last", id("end")).unwrap()), 1.);
        g.nodes[3].params.insert("value".into(), PinValue::Float(5.));
        let edit = evaluate_exact_node(&g, "ball", id("sphere")).unwrap();
        assert_eq!(sphere_radius(&edit), 4.);
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "first", id("start")).unwrap()), 5.);
        assert_eq!((session.revision(), session.entities().count()), (0, 0));
        let receipt = bake_exact_node(&g, "ball", id("sphere"), &mut session, 0).unwrap();
        assert_eq!((receipt.revision, session.entities().count()), (1, 1));
        assert_eq!(session.body(&EntityIdV2("sphere".into())).unwrap(), &edit);
        g.nodes[6].params.insert("value".into(), PinValue::Float(2.5));
        assert!(evaluate_exact_node(&g, "ball", id("bad")).unwrap_err().to_string().contains("positive integer"));
        g.wires.retain(|w| w.to_node != "parts");
        assert!(evaluate_exact_node(&g, "first", id("missing")).unwrap_err().to_string().contains("Connect an interval"));
    }

    #[test]
    fn exact_range_and_series_item_drive_preview_and_bake() {
        for producer in [
            node("numbers", "list.range", &[
                ("start", PinValue::Float(1.)),
                ("end", PinValue::Float(4.)),
                ("count", PinValue::Int(4)),
            ]),
            node("numbers", "list.series", &[
                ("start", PinValue::Float(1.)),
                ("step", PinValue::Float(1.)),
                ("count", PinValue::Int(4)),
            ]),
        ] {
            let mut g = sphere_from_list(producer, PinValue::Int(2));
            g.nodes[2].params.insert("center".into(), PinValue::Vec3(Vec3::new(3., -2., 5.)));
            let mut session = KernelSessionV2::new("list-sphere").unwrap();
            let initial = evaluate_exact_node(&g, "ball", id("sphere")).unwrap();
            assert_eq!(sphere_radius(&initial), 3.);
            assert_eq!(initial.placement.world_point(Vec3::zero()).unwrap(), Vec3::new(3., -2., 5.));
            let (key, value) = if g.nodes[0].kind == "list.range" { ("end", 7.) } else { ("step", 2.) };
            g.nodes[0].params.insert(key.into(), PinValue::Float(value));
            let edited = evaluate_exact_node(&g, "ball", id("sphere")).unwrap();
            assert_eq!(sphere_radius(&edited), 5.);
            assert_eq!(session.entities().count(), 0);
            let receipt = bake_exact_node(&g, "ball", id("sphere"), &mut session, 0).unwrap();
            assert_eq!(receipt.revision, 1);
            assert_eq!(session.body(&EntityIdV2("sphere".into())).unwrap(), &edited);
        }
    }

    #[test]
    fn finite_intermediates_in_numeric_lists_drive_exact_scaled_geometry() {
        let low = -1.6e308;
        let high = 1.6e308;
        let offset = 1.0e307;
        let end = 1.7e308;
        for (producer, index, samples) in [
            (node("numbers", "list.range", &[
                ("start", PinValue::Float(low)), ("end", PinValue::Float(high)), ("count", PinValue::Int(3)),
            ]), 2, vec![low, 0.0, high]),
            (node("numbers", "list.range", &[
                ("start", PinValue::Float(high)), ("end", PinValue::Float(low)),
                ("count", PinValue::Int(2)), ("count_is_steps", PinValue::Bool(true)),
            ]), 0, vec![high, 0.0, low]),
            (node("numbers", "list.range", &[
                ("start", PinValue::Float(offset)), ("end", PinValue::Float(end)), ("count", PinValue::Int(4)),
            ]), 2, vec![offset, offset + (end - offset) / 3.0, offset + (end - offset) * (2.0 / 3.0), end]),
            (node("numbers", "list.series", &[
                ("start", PinValue::Float(low)), ("step", PinValue::Float(high)), ("count", PinValue::Int(3)),
            ]), 2, vec![low, 0.0, high]),
        ] {
            let mut g = sphere_from_list(producer, PinValue::Int(index));
            let PinValue::FloatList(actual) = Evaluator::new(&g).evaluate_output("numbers", "values") else {
                panic!("expected full numeric list");
            };
            assert_eq!(actual, samples);
            g.nodes.push(node("scale", "math.mul", &[("b", PinValue::Float(1e-308))]));
            g.wires[1] = wire("item", "value", "scale", "a");
            g.wires.push(wire("scale", "result", "ball", "radius"));
            let expected = samples[index as usize] * 1e-308;
            let body = evaluate_exact_node(&g, "ball", id("finite")).unwrap();
            assert_eq!(sphere_radius(&body), expected);
            let mut session = KernelSessionV2::new("finite-numeric-list").unwrap();
            assert_eq!(bake_exact_node(&g, "ball", id("finite"), &mut session, 0).unwrap().revision, 1);
            assert_eq!(session.body(&EntityIdV2("finite".into())).unwrap(), &body);
        }

        let bad = sphere_from_list(node("numbers", "list.series", &[
            ("start", PinValue::Float(high)), ("step", PinValue::Float(high)), ("count", PinValue::Int(2)),
        ]), PinValue::Int(1));
        let mut session = KernelSessionV2::new("overflow-numeric-list").unwrap();
        assert!(bake_exact_node(&bad, "ball", id("overflow"), &mut session, 0)
            .unwrap_err().to_string().contains("non-finite or invalid result on values"));
        assert_eq!(session.revision(), 0);
        assert_eq!(session.entities().count(), 0);
    }

    #[test]
    fn exact_numeric_lists_keep_every_sample_past_100000() {
        for (producer, expected_item) in [
            (node("numbers", "list.series", &[
                ("start", PinValue::Float(1.0)), ("step", PinValue::Float(0.00001)), ("count", PinValue::Int(100001)),
            ]), 1.99999),
            (node("numbers", "list.range", &[
                ("start", PinValue::Float(1.0)), ("end", PinValue::Float(2.0)), ("count", PinValue::Int(100001)),
            ]), 1.99999),
            (node("numbers", "list.range", &[
                ("start", PinValue::Float(1.0)), ("end", PinValue::Float(2.0)), ("count", PinValue::Int(100000)),
                ("count_is_steps", PinValue::Bool(true)),
            ]), 1.99999),
            (node("numbers", "list.domain_range", &[
                ("domain", PinValue::Interval(crate::Interval { start: 1.0, end: 2.0 })),
                ("steps", PinValue::Int(100000)),
            ]), 1.99999),
        ] {
            let mut g = sphere_from_list(producer, PinValue::Int(1));
            g.nodes.push(node("reverse", "list.reverse_float", &[]));
            g.wires[0] = wire("reverse", "values", "item", "values");
            g.wires.push(wire("numbers", "values", "reverse", "values"));
            let PinValue::FloatList(buffer) = Evaluator::new(&g).evaluate_output("reverse", "values") else {
                panic!("the full reversed numeric list was not evaluated");
            };
            assert_eq!(buffer.len(), 100001, "{}", g.nodes[0].kind);
            for (index, sample) in buffer.into_iter().enumerate() {
                let source_index = (100000 - index) as f64;
                let expected = if g.nodes[0].kind == "list.series" {
                    1.0 + 0.00001 * source_index
                } else {
                    1.0 + source_index / 100000.0
                };
                assert_eq!(sample.to_bits(), expected.to_bits(), "{}[{index}]", g.nodes[0].kind);
            }
            let body = evaluate_exact_node(&g, "ball", id("after-reverse")).unwrap();
            assert_eq!(sphere_radius(&body), expected_item, "{}", g.nodes[0].kind);
            g.nodes[1] = node("item", "list.length", &[]);
            g.nodes.push(node("scale", "math.mul", &[("b", PinValue::Float(0.00001))]));
            g.wires[1] = wire("item", "count", "scale", "a");
            g.wires.push(wire("scale", "result", "ball", "radius"));
            let body = evaluate_exact_node(&g, "ball", id("after-reverse")).unwrap();
            assert_eq!(sphere_radius(&body), 100001.0 * 0.00001);
            let mut session = KernelSessionV2::new("full-numeric-list").unwrap();
            let baked = bake_exact_node(&g, "ball", id("after-reverse"), &mut session, 0).unwrap();
            assert_eq!(baked.revision, 1);
            assert_eq!(session.body(&EntityIdV2("after-reverse".into())).unwrap(), &body);
        }
    }

    #[test]
    fn exact_list_item_uses_existing_index_and_large_sequence_rules() {
        let g = |index| sphere_from_list(
            node("numbers", "list.series", &[
                ("start", PinValue::Float(1.)),
                ("count", PinValue::Int(4)),
            ]),
            index,
        );
        for (index, expected) in [
            (PinValue::Int(-1), 4.),
            (PinValue::Int(i64::MAX), 4.),
            (PinValue::Int(i64::MIN), 1.),
            (PinValue::Float(2.9), 3.),
        ] {
            assert_eq!(sphere_radius(&evaluate_exact_node(&g(index), "ball", id("sphere")).unwrap()), expected);
        }
        let large = sphere_from_list(
            node("numbers", "list.range", &[
                ("start", PinValue::Float(1.)),
                ("end", PinValue::Float(9.)),
                ("count", PinValue::Int(MAX_LIST_COUNT)),
            ]),
            PinValue::Int(-1),
        );
        assert_eq!(sphere_radius(&evaluate_exact_node(&large, "ball", id("last")).unwrap()), 9.);
    }

    #[test]
    fn exact_range_accepts_wired_steps_without_changing_step_validation() {
        let mut g = sphere_from_list(
            node("numbers", "list.range", &[
                ("start", PinValue::Float(1.)),
                ("end", PinValue::Float(4.)),
                ("count_is_steps", PinValue::Bool(true)),
            ]),
            PinValue::Int(2),
        );
        g.nodes.push(node("steps", "input.float_slider", &[("value", PinValue::Float(3.))]));
        g.wires.push(wire("steps", "value", "numbers", "count"));
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "ball", id("steps")).unwrap()), 3.);
        g.nodes[3].params.insert("value".into(), PinValue::Float(2.5));
        assert!(evaluate_exact_node(&g, "ball", id("steps"))
            .unwrap_err().to_string().contains("steps must be a positive integer"));
    }

    #[test]
    fn exact_list_empty_values_keep_defined_math_and_point_counting() {
        for (kind, port) in [("list.get_float", "value"), ("list.length", "count")] {
            let g = graph(
                vec![
                    node("empty", kind, &[]),
                    node("add", "math.add", &[("b", PinValue::Float(2.))]),
                    node("ball", "solid.sphere", &[]),
                ],
                vec![wire("empty", port, "add", "a"), wire("add", "result", "ball", "radius")],
            );
            assert_eq!(sphere_radius(&evaluate_exact_node(&g, "ball", id("empty")).unwrap()), 2.);
        }
    }

    #[test]
    fn exact_list_length_counts_a_large_produced_point_list() {
        let g = graph(
            vec![
                node("range", "list.range", &[("count", PinValue::Int(6000))]),
                node("vecs", "list.make_vec3", &[]),
                node("count", "list.length", &[]),
                node("scale", "math.div", &[("b", PinValue::Float(1000.))]),
                node("ball", "solid.sphere", &[]),
            ],
            vec![
                wire("range", "values", "vecs", "xs"),
                wire("vecs", "points", "count", "values"),
                wire("count", "count", "scale", "a"),
                wire("scale", "result", "ball", "radius"),
            ],
        );
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "ball", id("count")).unwrap()), 6.);
    }

    #[test]
    fn ordinary_weave_keeps_each_native_occurrence_and_the_unselected_remainder() {
        let a = [Vec3::new(-4., 0., 0.), Vec3::zero(), Vec3::new(-4., 0., 0.)];
        let b = Vec3::new(10., -5., 0.);
        let points = |p: &[Vec3]| PinValue::Vec3List(p.to_vec());
        let mut g = graph(vec![
            node("offset", "input.int_slider", &[("value", PinValue::Int(0))]),
            node("shift", "list.shift", &[("points", points(&a))]),
            node("weave", "list.weave", &[("list_b", points(&[b]))]),
            node("ball", "solid.sphere", &[("radius", PinValue::Float(0.5))]),
            node("length", "list.length", &[]),
            node("bias", "math.add", &[("b", PinValue::Float(1.))]),
            node("count", "solid.sphere", &[]),
        ], vec![
            wire("offset", "value", "shift", "offset"),
            wire("shift", "points", "weave", "list_a"),
            wire("weave", "points", "ball", "center"),
            wire("weave", "points", "length", "values"),
            wire("length", "count", "bias", "a"),
            wire("bias", "result", "count", "radius"),
        ]);
        let output = ExactOutputPin { node: "ball".into(), port: "geometry".into(), body: id("row") };
        let preview = |g: &BlueprintGraph, expected: &[Vec3]| {
            let preview = evaluate_exact_preview_batch(g, std::slice::from_ref(&output)).unwrap();
            assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
            assert_eq!(preview.bodies.iter().map(|body| body.placement.frame().origin).collect::<Vec<_>>(), expected);
            assert_eq!(sphere_radius(&evaluate_exact_node(g, "count", id("count")).unwrap()), expected.len() as f64 + 1.);
            preview
        };
        let pattern = |g: &mut BlueprintGraph, text: &str| {
            g.nodes[2].params.insert("pattern".into(), PinValue::String(text.into()));
        };
        preview(&g, &[a[0], b, a[1], a[2]]);
        g.nodes[0].params.insert("value".into(), PinValue::Int(1));
        preview(&g, &[a[1], b, a[2], a[0]]);
        g.nodes[0].params.insert("value".into(), PinValue::Int(0));

        pattern(&mut g, "0");
        let ordinary = preview(&g, &[a[0], a[1], a[2], b]);
        let members = &ordinary.groups[0].members;
        assert_eq!(members.iter().collect::<std::collections::BTreeSet<_>>().len(), 4);
        let pins = members.iter().enumerate().map(|(i, body)| ExactBakePin {
            node: "ball", port: "geometry", body, item: Some(i),
        }).collect::<Vec<_>>();
        let baked = evaluate_exact_bake_pins(&g, &pins).unwrap();
        assert_eq!(baked, ordinary.bodies);
        let mut session = KernelSessionV2::new("ordinary-weave").unwrap();
        assert_eq!(session.import_bodies_atomic_at(0, baked).unwrap().revision, 1);
        assert_eq!(session.history_depths(), (1, 0));
        let archive = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("weave-cold", &archive).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        for body in &ordinary.bodies {
            assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
        }

        g.nodes[2].params.insert("gh_stock_weave".into(), PinValue::Bool(true));
        preview(&g, &a);
        g.nodes[2].params.remove("gh_stock_weave");
        pattern(&mut g, "-2");
        preview(&g, &[b, a[0], a[1], a[2]]);
        g.nodes[2].params.insert("list_b".into(), points(&[]));
        preview(&g, &a);
        g.nodes[1].params.insert("points".into(), points(&[]));
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "count", id("empty")).unwrap()), 1.);
    }

    #[test]
    fn exact_point_dispatch_preserves_both_branches_order_and_edits() {
        let points = [
            Vec3::new(-9., 0., 0.),
            Vec3::new(0., 2., 0.),
            Vec3::new(-9., 0., 0.),
            Vec3::new(1., 3., 0.),
            Vec3::new(-4., 7., 0.),
        ];
        let mut g = graph(
            vec![
                node("dispatch", "list.dispatch", &[("points", PinValue::Vec3List(points.to_vec()))]),
                node("ball-a", "solid.sphere", &[("radius", PinValue::Float(0.5))]),
                node("ball-b", "solid.sphere", &[("radius", PinValue::Float(0.5))]),
                node("branch-b-length", "list.length", &[]),
                node("bias", "math.add", &[("b", PinValue::Float(1.))]),
                node("count-ball", "solid.sphere", &[]),
            ],
            vec![
                wire("dispatch", "list_a", "ball-a", "center"),
                wire("dispatch", "list_b", "ball-b", "center"),
                wire("dispatch", "list_b", "branch-b-length", "values"),
                wire("branch-b-length", "count", "bias", "a"),
                wire("bias", "result", "count-ball", "radius"),
            ],
        );
        let requests = [
            ExactOutputPin { node: "ball-a".into(), port: "geometry".into(), body: id("facade-a") },
            ExactOutputPin { node: "ball-b".into(), port: "geometry".into(), body: id("facade-b") },
        ];
        let assert_preview = |graph: &BlueprintGraph, a: &[usize], b: &[usize]| {
            let preview = evaluate_exact_preview_batch(graph, &requests).unwrap();
            assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
            let centers = |request: &ExactOutputPin| {
                let group = preview.groups.iter().find(|group| group.body == request.body).unwrap();
                group.members.iter().map(|member| {
                    preview.bodies.iter().find(|body| &body.id == member).unwrap().placement.frame().origin
                }).collect::<Vec<_>>()
            };
            assert_eq!(centers(&requests[0]), a.iter().map(|&i| points[i]).collect::<Vec<_>>());
            assert_eq!(centers(&requests[1]), b.iter().map(|&i| points[i]).collect::<Vec<_>>());
            let count = evaluate_exact_node(graph, "count-ball", id("count")).unwrap();
            assert_eq!(sphere_radius(&count), (b.len() + 1) as f64);
            preview
        };
        assert_preview(&g, &[0, 2, 4], &[1, 3]); // default pattern 1,0
        g.nodes[0].params.insert("pattern".into(), PinValue::String("0,1".into()));
        let g: BlueprintGraph = serde_json::from_slice(&serde_json::to_vec(&g).unwrap()).unwrap();
        let preview = assert_preview(&g, &[1, 3], &[0, 2, 4]);
        let mut session = KernelSessionV2::new("facade-dispatch").unwrap();
        let selections = requests.iter().flat_map(|request| {
            let group = preview.groups.iter().find(|group| group.body == request.body).unwrap();
            group.members.iter().enumerate().map(move |(item, body)| ExactBakePin {
                node: request.node.as_str(), port: request.port.as_str(), body, item: Some(item),
            })
        }).collect::<Vec<_>>();
        let bodies = evaluate_exact_bake_pins(&g, &selections).unwrap();
        let receipt = session.import_bodies_atomic_at(0, bodies).unwrap();
        assert_eq!((receipt.base_revision, receipt.revision, session.history_depths()), (0, 1, (1, 0)));
        for body in &preview.bodies {
            assert_eq!(session.body(&EntityIdV2(body.id.0.clone())).unwrap(), body);
        }
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(session.entities().count(), 0);
        session.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(session.entities().count(), points.len());

        let archive = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("facade-dispatch-cold", &archive).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        for body in &preview.bodies {
            assert_eq!(cold.body(&EntityIdV2(body.id.0.clone())).unwrap(), body);
        }

        // A valid empty branch is countable, not a point at the origin.
        let count_probe = |graph: &BlueprintGraph| {
            sphere_radius(&evaluate_exact_node(graph, "count-ball", id("count-probe")).unwrap())
        };
        let mut empty = g;
        empty.nodes[0].params.insert("pattern".into(), PinValue::String("1".into()));
        assert_eq!(count_probe(&empty), 1.);
        empty.nodes[0].params.insert("points".into(), PinValue::Vec3List(Vec::new()));
        assert_eq!(count_probe(&empty), 1.);
        let branch_to_count = empty.wires.iter_mut().find(|wire| wire.to_node == "branch-b-length").unwrap();
        branch_to_count.from_pin = "list_a".into();
        assert_eq!(count_probe(&empty), 1.);
    }

    #[test]
    fn exact_list_remap_flows_to_item_and_body() {
        let mut g = sphere_from_list(
            node("numbers", "list.range", &[("start", PinValue::Float(0.)), ("end", PinValue::Float(1.)), ("count", PinValue::Int(3))]),
            PinValue::Int(1),
        );
        g.nodes.push(node("remap", "list.remap", &[("out_min", PinValue::Float(2.)), ("out_max", PinValue::Float(8.))]));
        g.wires[0] = wire("remap", "values", "item", "values");
        g.wires.push(wire("numbers", "values", "remap", "values"));
        assert_eq!(sphere_radius(&evaluate_exact_node(&g, "ball", id("remap")).unwrap()), 5.);
    }

    #[test]
    fn exact_scalar_literals_drive_unbounded_geometry_parameters() {
        let mut g = graph(
            vec![
                node("x", "input.float_literal", &[("value", PinValue::Float(-1234.125))]),
                node("radius", "input.int_literal", &[("value", PinValue::Int(125))]),
                node("center", "math.make_vec3", &[]),
                node("ball", "solid.sphere", &[]),
            ],
            vec![
                wire("x", "value", "center", "x"),
                wire("radius", "value", "ball", "radius"),
                wire("center", "vec", "ball", "center"),
            ],
        );
        for x in [-1234.125, 250.5] {
            g.nodes[0].params.insert("value".into(), PinValue::Float(x));
            let body = evaluate_exact_node(&g, "ball", id("literal-ball")).unwrap();
            assert_eq!(sphere_radius(&body), 125.);
            assert_eq!(body.placement.world_point(Vec3::zero()).unwrap(), Vec3::new(x, 0., 0.));
        }
    }

    #[test]
    fn exact_number_list_literal_keeps_order_values_and_empty_default() {
        let values = vec![-2.25, 8.5, 8.5, 125.125];
        let mut g = graph(
            vec![
                node("numbers", "input.float_list", &[("values", PinValue::FloatList(values.clone()))]),
                node("item", "list.get_float", &[]),
                node("length", "list.length", &[]),
                node("center", "math.make_vec3", &[]),
                node("ball", "solid.sphere", &[]),
            ],
            vec![
                wire("numbers", "values", "item", "values"),
                wire("numbers", "values", "length", "values"),
                wire("item", "value", "center", "x"),
                wire("length", "count", "ball", "radius"),
                wire("center", "vec", "ball", "center"),
            ],
        );
        for (index, x) in values.into_iter().enumerate() {
            g.nodes[1].params.insert("index".into(), PinValue::Int(index as i64));
            let body = evaluate_exact_node(&g, "ball", id("literal-list-ball")).unwrap();
            assert_eq!(sphere_radius(&body), 4.);
            assert_eq!(body.placement.world_point(Vec3::zero()).unwrap(), Vec3::new(x, 0., 0.));
        }
        g.nodes[0].params.clear();
        assert_eq!(
            Evaluator::new(&g).evaluate_output("numbers", "values"),
            PinValue::FloatList(Vec::new()),
        );
    }

    #[test]
    fn invalid_parameters_and_upstream_graph_never_bake_a_substitute() {
        let mut s = KernelSessionV2::new("scene").unwrap();
        let solid = || node("s", "solid.box", &[]);
        for g in [
            graph(
                vec![node("s", "solid.box", &[("width", PinValue::Float(-1.))])],
                vec![],
            ),
            graph(
                vec![node(
                    "s",
                    "solid.box",
                    &[("height", PinValue::Float(f64::NAN))],
                )],
                vec![],
            ),
            graph(
                vec![node(
                    "s",
                    "solid.box",
                    &[("width", PinValue::Int(9_007_199_254_740_993))],
                )],
                vec![],
            ),
            graph(
                vec![node(
                    "s",
                    "solid.box",
                    &[("center", PinValue::Vec3(Vec3::new(1e22, 0., 0.)))],
                )],
                vec![],
            ),
            graph(vec![solid(), solid()], vec![]),
            graph(vec![solid()], vec![wire("missing", "foo", "s", "width")]),
            graph(
                vec![solid(), node("a", "math.mul", &[])],
                vec![
                    wire("a", "result", "a", "a"),
                    wire("a", "result", "s", "width"),
                ],
            ),
            graph(
                vec![solid(), node("a", "math.add", &[])],
                vec![wire("a", "typo", "s", "width")],
            ),
            graph(
                vec![
                    solid(),
                    node(
                        "a",
                        "input.float_slider",
                        &[("value", PinValue::Bool(true))],
                    ),
                ],
                vec![wire("a", "value", "s", "width")],
            ),
            graph(
                vec![
                    solid(),
                    node("a", "input.float_slider", &[("value", PinValue::Float(2.))]),
                ],
                vec![wire("a", "value", "s", "center")],
            ),
            graph(vec![node("s", "solid.chamfer_box", &[])], vec![]),
        ] {
            assert!(
                bake_exact_node(&g, "s", id("bad"), &mut s, 0).is_err(),
                "{g:?}"
            );
            assert_eq!(
                (s.revision(), s.entities().count(), s.history_depths()),
                (0, 0, (0, 0))
            );
        }
    }

    #[test]
    fn preview_isolates_one_cyclic_box_without_relaxing_bake_atomicity() {
        let g = graph(
            vec![
                node("healthy", "solid.box", &[]),
                node("add", "math.add", &[]),
                node("cyclic", "solid.box", &[]),
            ],
            vec![
                wire("add", "result", "add", "a"),
                wire("add", "result", "cyclic", "width"),
            ],
        );
        let outputs = [
            ExactOutputPin { node: "healthy".into(), port: "geometry".into(), body: id("healthy-body") },
            ExactOutputPin { node: "cyclic".into(), port: "geometry".into(), body: id("cyclic-body") },
        ];
        let batch = evaluate_exact_preview_batch(&g, &outputs).unwrap();
        assert_eq!(batch.bodies.len(), 1);
        assert_eq!(measure(&batch.bodies[0]).unwrap().volume, 8.);
        assert_eq!(batch.diagnostics.len(), 1);
        assert_eq!(batch.diagnostics[0].node, "cyclic");
        assert_eq!(batch.diagnostics[0].port, "geometry");
        assert_eq!(batch.diagnostics[0].body, id("cyclic-body"));
        assert!(batch.diagnostics[0].message.contains("add"));
        let mut session = KernelSessionV2::new("isolated-preview").unwrap();
        assert!(bake_exact_ports(
            &g,
            outputs.iter().map(|p| (p.node.as_str(), p.port.as_str(), &p.body)),
            &mut session,
            0,
        )
        .is_err());
        assert_eq!(session.entities().count(), 0);
    }

    #[test]
    fn preview_ignores_a_disconnected_cyclic_island() {
        let g = graph(
            vec![
                node("healthy", "solid.box", &[]),
                node("add", "math.add", &[]),
            ],
            vec![wire("add", "result", "add", "a")],
        );
        let outputs = [ExactOutputPin { node: "healthy".into(), port: "geometry".into(), body: id("healthy-body") }];
        let batch = evaluate_exact_preview_batch(&g, &outputs).unwrap();
        assert_eq!(batch.bodies.len(), 1);
        assert_eq!(measure(&batch.bodies[0]).unwrap().volume, 8.);
        assert!(batch.diagnostics.is_empty());
        assert!(evaluate_exact_preview_batch(&g, &[]).is_err());
        assert!(evaluate_exact_preview_batch(
            &g,
            &[outputs[0].clone(), outputs[0].clone()],
        )
        .is_err());
    }
}

#[cfg(test)]
#[path = "brep_v2_bridge_ops_tests.rs"]
mod stage2_graph_ops;

#[cfg(test)]
mod stock_point_flow_tests {
    use super::*;
    fn flow_node(id: &str, kind: &str, params: impl IntoIterator<Item = (&'static str, PinValue)>) -> NodeInstance {
        NodeInstance { id:id.into(),kind:kind.into(),position:[0.,0.],label:None,
            params:params.into_iter().map(|(key,value)|(key.into(),value)).collect() }
    }
    fn flow_wire(node: &str, port: &str, target: &str, input: &str) -> crate::Wire {
        crate::Wire { id:format!("{node}:{port}->{target}:{input}"),
            from_node:node.into(), from_pin:port.into(), to_node:target.into(), to_pin:input.into() }
    }

    #[test]
    fn boolean_parameter_live_value_masks_exact_cull_and_missing_does_not_bake() {
        let points = (0..5).map(|i| Vec3::new(i as f64, 2., 0.)).collect();
        let mut graph = BlueprintGraph { version:"1.0".into(), name:"relay and Cull".into(), description:String::new(),
            nodes:vec![
                flow_node("toggle", "input.bool_toggle", [("value",PinValue::Bool(true))]),
                flow_node("relay", "input.gh_boolean_relay", [("value",PinValue::Bool(false))]),
                flow_node("cull", "list.cull_bool_points", [("points",PinValue::Vec3List(points)),("invert",PinValue::Bool(true))]),
                flow_node("count", "list.length", []),
                flow_node("radius", "math.add", [("b",PinValue::Float(1.))]),
                flow_node("sphere", "solid.sphere", []),
            ],
            wires:vec![
                flow_wire("toggle","value","relay","value"),flow_wire("relay","value","cull","pattern"),
                flow_wire("cull","points","count","values"),flow_wire("count","count","radius","a"),
                flow_wire("radius","result","sphere","radius"),
            ],
        };
        let pin = ExactOutputPin { node:"sphere".into(),port:"geometry".into(),body:BodyId("sphere-witness".into()) };
        let read = |graph:&BlueprintGraph| evaluate_exact_preview_batch(graph, &[pin.clone()]).unwrap();
        let radius = |graph:&BlueprintGraph, expected:f64| {
            let measured = read(graph);
            assert!(measured.diagnostics.is_empty(), "{:?}", measured.diagnostics);
            let body = &measured.bodies[0];
            let volume = tomo_nurbs::brep::v2::measure::measure(body).unwrap().volume;
            assert!((volume - 4.0 * std::f64::consts::PI * expected.powi(3) / 3.0).abs() < 1e-7);
        };
        radius(&graph,1.);
        let mut doc = KernelSessionV2::new("boolean-relay-witness").unwrap();
        let body = BodyId("committed-witness".into());
        bake_exact_node(&graph, "sphere", body.clone(), &mut doc, 0).unwrap();
        assert_eq!(doc.revision(),1);
        graph.nodes[1].params.insert("invert".into(),PinValue::Bool(true));
        radius(&graph,6.);
        graph.nodes[1].params.remove("invert");
        graph.wires.remove(0);
        radius(&graph,6.);
        graph.nodes.push(flow_node("stored","input.gh_boolean_relay",[("value",PinValue::Bool(true))]));
        graph.wires.push(flow_wire("stored","value","relay","value"));
        radius(&graph,1.);
        graph.wires.pop();
        graph.nodes[1].params.remove("value");
        let missing = read(&graph);
        assert!(missing.bodies.is_empty());
        assert!(missing.diagnostics.iter().any(|d| d.message.contains("Boolean parameter has no Boolean value")));
        let before = doc.export_checkpoint_json().unwrap();
        assert!(bake_exact_node(&graph, "sphere", body, &mut doc, 1).is_err());
        assert_eq!(doc.export_checkpoint_json().unwrap(),before);
    }

    #[test]
    fn cull_move_and_stock_weave_read_out_native_points_without_geometry_retyping() {
        let points = (0..=4).map(|i| Vec3::new(i as f64, 18., 0.)).collect();
        let mut graph = BlueprintGraph { version:"1.0".into(), name:"points".into(), description:String::new(),
            nodes:vec![
                flow_node("odd","list.cull_bool_points",[("points",PinValue::Vec3List(points)),
                    ("pattern",PinValue::BoolList(vec![false,true]))]),
                flow_node("raised","list.move_points",[("offset",PinValue::Vec3(Vec3::new(0.,0.,7.)))]),
                flow_node("weave","list.weave",[("list_a",PinValue::Vec3List(vec![Vec3::new(0.,18.,0.),Vec3::new(2.,18.,0.),Vec3::new(4.,18.,0.)])),
                    ("gh_stock_weave",PinValue::Bool(true)),("pattern",PinValue::String("0,1".into()))]),
                flow_node("sphere","solid.sphere",[("radius",PinValue::Float(0.5))]),
            ],
            wires:vec![flow_wire("odd","points","raised","points"),flow_wire("raised","points","weave","list_b"),
                flow_wire("weave","points","sphere","center")],
        };
        let read = |graph:&BlueprintGraph| {
            evaluate_exact_preview_batch(graph, &[ExactOutputPin {
                node:"sphere".into(),port:"geometry".into(),body:BodyId("sphere-witness".into()),
            }]).unwrap()
        };
        let result = read(&graph);
        assert!(result.diagnostics.is_empty(), "{:?}",result.diagnostics);
        let centers = result.bodies.iter().map(|b| b.placement.frame().origin).collect::<Vec<_>>();
        assert_eq!(centers, vec![Vec3::new(0.,18.,0.),Vec3::new(1.,18.,7.),Vec3::new(2.,18.,0.),
            Vec3::new(3.,18.,7.),Vec3::new(4.,18.,0.)]);
        graph.nodes[2].params.insert("pattern".into(),PinValue::String("0,2".into()));
        let invalid = read(&graph);
        assert!(invalid.bodies.is_empty() && !invalid.diagnostics.is_empty());
    }
}
