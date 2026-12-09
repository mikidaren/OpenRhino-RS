//! Input (slider/toggle/vec3/plane) and scalar/vector math pure node evaluators.

use openrhino_geom::{Plane, Vec3};

use super::{finite_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

impl<'a> Evaluator<'a> {
    pub(super) fn compute_math_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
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
            "math.pow" => {
                let base = self.in_f64(node, "base");
                let exp = self.in_f64(node, "exp");
                vec![(
                    "result".to_string(),
                    PinValue::Float(base.powf(exp)),
                )]
            }
            "math.lerp" => {
                let a = self.in_f64(node, "a");
                let b = self.in_f64(node, "b");
                let t = self.in_f64(node, "t");
                vec![(
                    "result".to_string(),
                    PinValue::Float(a + (b - a) * t),
                )]
            }
            "math.clamp" => {
                let value = finite_or(self.in_f64(node, "value"), 0.5);
                let min = finite_or(self.in_f64(node, "min"), 0.0);
                let max = finite_or(self.in_f64(node, "max"), 1.0);
                // f64::clamp panics on inverted or NaN bounds; swap so
                // min > max clamps into the same range instead.
                let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
                vec![(
                    "result".to_string(),
                    PinValue::Float(value.clamp(lo, hi)),
                )]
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
            _ => return None,
        };
        Some(outputs)
    }
}
