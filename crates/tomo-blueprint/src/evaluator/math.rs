//! Input (slider/toggle/vec3/plane) and scalar/vector math pure node evaluators.

use tomo_geom::{Plane, Vec3};

use super::{default_for_pin, finite_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

pub(super) fn editable_literal_pin(kind: &str) -> Option<&'static str> {
    match kind {
        "input.float_literal" | "input.int_literal" => Some("value"),
        "input.float_list" | "input.bool_list" | "input.float_tree" | "input.bool_tree" => Some("values"),
        _ => None,
    }
}

impl<'a> Evaluator<'a> {
    pub(super) fn compute_math_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        if let Some(pin) = editable_literal_pin(&node.kind) {
            let default = default_for_pin(self.catalog.get(&node.kind)?, pin, false);
            let value = match node.params.get(pin) {
                Some(value) if value.pin_type() == default.pin_type() => value.clone(),
                None => default,
                Some(_) => {
                    self.diagnose(
                        Some(&node.id),
                        "error",
                        format!("expected {:?} literal for {pin}", default.pin_type()),
                    );
                    return Some(Vec::new());
                }
            };
            return Some(vec![(pin.into(), value)]);
        }
        let outputs = match node.kind.as_str() {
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
            "input.gh_boolean_relay" => {
                let present = self.incoming.contains_key(&(node.id.clone(), "value".into()))
                    || node.params.contains_key("value");
                match (present, self.resolve_input(node, "value")) {
                    (true, PinValue::Bool(value)) => {
                        let invert = node.params.get("invert").and_then(PinValue::as_bool).unwrap_or(false);
                        vec![("value".into(), PinValue::Bool(value ^ invert))]
                    }
                    _ => {
                        self.diagnose(Some(&node.id), "error", "Boolean parameter has no Boolean value.".into());
                        vec![("value".into(), PinValue::Exec)]
                    }
                }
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
                let normal = if normal.x.is_finite()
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
            "math.pow" => {
                let base = self.in_f64(node, "base");
                let exp = self.in_f64(node, "exp");
                vec![("result".to_string(), PinValue::Float(base.powf(exp)))]
            }
            "math.lerp" => {
                let a = self.in_f64(node, "a");
                let b = self.in_f64(node, "b");
                let t = self.in_f64(node, "t");
                vec![("result".to_string(), PinValue::Float(a + (b - a) * t))]
            }
            "math.clamp" => {
                let value = finite_or(self.in_f64(node, "value"), 0.5);
                let min = finite_or(self.in_f64(node, "min"), 0.0);
                let max = finite_or(self.in_f64(node, "max"), 1.0);
                // f64::clamp panics on inverted or NaN bounds; swap so
                // min > max clamps into the same range instead.
                let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
                vec![("result".to_string(), PinValue::Float(value.clamp(lo, hi)))]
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
            // ---- Graph mapper over a float list ------------------------
            "math.graph_mapper" => {
                let values = match self.resolve_input(node, "values") {
                    PinValue::FloatList(list) => list,
                    PinValue::Float(value) => vec![value],
                    PinValue::Int(value) => vec![value as f64],
                    _ => Vec::new(),
                };
                let kind_text = self.in_string(node, "kind");
                let kind = if kind_text.trim().is_empty() {
                    "bezier".to_string()
                } else {
                    kind_text.trim().to_ascii_lowercase()
                };
                let p0 = finite_or(self.in_f64(node, "p0"), 0.5);
                let p1 = finite_or(self.in_f64(node, "p1"), 0.5);
                // Normalize by the input's own range so the graph acts as a
                // shape curve independent of the incoming values.
                let (lo, hi) = values
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    });
                let span = hi - lo;
                let normalized: Vec<f64> = values
                    .iter()
                    .map(|&v| {
                        if !v.is_finite() || span <= 0.0 {
                            0.0
                        } else {
                            ((v - lo) / span).clamp(0.0, 1.0)
                        }
                    })
                    .collect();
                let mapped: Vec<f64> = match graph_mapper_kind(&kind) {
                    Some(shape) => normalized
                        .iter()
                        .map(|&t| finite_or(shape.map(t, p0, p1), 0.0))
                        .collect(),
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!(
                                "math.graph_mapper: unknown kind '{kind}'; expected bezier, \
                                 gaussian, sine or power. Returning values unchanged."
                            ),
                        );
                        values.iter().map(|&v| finite_or(v, 0.0)).collect()
                    }
                };
                vec![("values".to_string(), PinValue::FloatList(mapped))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}

/// The normalized shape curves supported by `math.graph_mapper`. Each
/// maps a normalized input `t` in `0..=1` (with shape parameters `p0`
/// and `p1`) to an output in graph units.
enum GraphShape {
    Bezier,
    Gaussian,
    Sine,
    Power,
}

impl GraphShape {
    fn map(&self, t: f64, p0: f64, p1: f64) -> f64 {
        match self {
            // A cubic Bezier from (0,0) to (1,1) with control points at
            // (p0, 0) and (p1, 1): p0 = p1 = 0.5 gives the identity; a
            // smaller p0 eases in, a larger p1 eases out.
            GraphShape::Bezier => {
                let (p0, p1) = (p0.clamp(0.0, 1.0), p1.clamp(0.0, 1.0));
                // x(s) is monotone for 0 <= p0 <= p1 <= 1, so a bisection
                // on s recovers the curve parameter whose x equals t.
                let x_at = |s: f64| {
                    let u = 1.0 - s;
                    3.0 * u * u * s * p0 + 3.0 * u * s * s * p1 + s * s * s
                };
                let y_at = |s: f64| {
                    let u = 1.0 - s;
                    3.0 * u * s * s + s * s * s
                };
                let (mut lo_s, mut hi_s) = (0.0, 1.0);
                for _ in 0..40 {
                    let mid = 0.5 * (lo_s + hi_s);
                    if x_at(mid) < t {
                        lo_s = mid;
                    } else {
                        hi_s = mid;
                    }
                }
                y_at(0.5 * (lo_s + hi_s))
            }
            // A Gaussian bell centred at p0 with standard deviation |p1|.
            GraphShape::Gaussian => {
                let sigma = if p1.abs() < 1e-9 { 1e-9 } else { p1.abs() };
                (-((t - p0).powi(2)) / (2.0 * sigma * sigma)).exp()
            }
            // A sine wave phase-shifted by p0 and frequency-scaled by p1.
            GraphShape::Sine => (std::f64::consts::PI * (p1 * t + p0)).sin(),
            // A power curve (exponent p0) blended toward linear by p1.
            GraphShape::Power => {
                let blend = p1.abs().min(1.0);
                (1.0 - blend) * t.powf(p0) + blend * t
            }
        }
    }
}

/// Resolves a `math.graph_mapper` kind string.
fn graph_mapper_kind(kind: &str) -> Option<GraphShape> {
    match kind {
        "bezier" => Some(GraphShape::Bezier),
        "gaussian" => Some(GraphShape::Gaussian),
        "sine" => Some(GraphShape::Sine),
        "power" => Some(GraphShape::Power),
        _ => None,
    }
}
