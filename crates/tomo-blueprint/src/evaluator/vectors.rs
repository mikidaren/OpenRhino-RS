//! Typed point/vector/plane operations shared by ordinary and exact graphs.

use super::{list_matching::longest, lists::MAX_LIST_COUNT, tree::valid_tree, Evaluator};
use crate::{NodeInstance, PinValue, TreeBranch};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::RigidPlacement;

pub(super) fn vector_node(kind: &str) -> bool {
    matches!(
        kind,
        "vector.display"
            | "vector.unit_x"
            | "vector.unit_y"
            | "vector.unit_z"
            | "vector.between_points"
            | "vector.add"
            | "vector.subtract"
            | "vector.dot"
            | "vector.cross"
            | "vector.length"
            | "vector.unitize"
            | "vector.amplitude"
            | "vector.angle"
            | "vector.rotate"
            | "plane.construct"
            | "plane.deconstruct"
            | "plane.closest_point"
            | "list.vectors_between_points"
            | "list.vector_lengths"
            | "tree.vector_lengths"
    )
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn non_overflowing(v: Vec3) -> Result<Vec3, String> {
    finite(v)
        .then_some(v)
        .ok_or_else(|| "Vector exceeds the finite coordinate range.".into())
}

fn magnitude(v: Vec3) -> Result<f64, String> {
    let length = v.x.hypot(v.y).hypot(v.z);
    length
        .is_finite()
        .then_some(length)
        .ok_or_else(|| "Vector length exceeds the finite number range.".into())
}

// Scale first, so an otherwise valid direction is not lost when squaring
// an exceptionally small or large coordinate.
fn unit(v: Vec3) -> Option<Vec3> {
    let max = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if max == 0. || !finite(v) {
        return None;
    }
    let v = Vec3::new(v.x / max, v.y / max, v.z / max);
    Some(v.normalize())
}

impl Evaluator<'_> {
    fn vector_value(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec3, String> {
        self.resolve_input(node, pin)
            .as_vec3()
            .filter(|v| finite(*v))
            .ok_or_else(|| format!("Expected a finite point or vector on {pin}."))
    }

    fn vector_number(&mut self, node: &NodeInstance, pin: &str) -> Result<f64, String> {
        self.resolve_input(node, pin)
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("Expected a finite number on {pin}."))
    }

    fn vector_list(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec<Vec3>, String> {
        match self.resolve_input(node, pin) {
            PinValue::Vec3List(values)
                if values.len() <= MAX_LIST_COUNT as usize
                    && values.iter().copied().all(finite) =>
            {
                Ok(values)
            }
            PinValue::Vec3(point) if finite(point) => Ok(vec![point]),
            _ => Err(format!("Expected a finite point or vector list on {pin}.")),
        }
    }

    fn vector_placement(&mut self, node: &NodeInstance) -> Result<RigidPlacement, String> {
        let value = self.resolve_input(node, "plane");
        let plane = value.as_plane().ok_or("Expected a plane on plane.")?;
        RigidPlacement::try_from(*plane).map_err(|e| e.to_string())
    }

    pub(super) fn compute_vector_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        if !vector_node(&node.kind) {
            return None;
        }
        Some(match self.vector_outputs(node) {
            Ok(outputs) => outputs
                .into_iter()
                .map(|(pin, value)| (pin.into(), value))
                .collect(),
            Err(message) => {
                self.diagnose(Some(&node.id), "error", message);
                Vec::new()
            }
        })
    }

    fn vector_outputs(
        &mut self,
        node: &NodeInstance,
    ) -> Result<Vec<(&'static str, PinValue)>, String> {
        let one = |v| Ok(vec![("vec", PinValue::Vec3(non_overflowing(v)?))]);
        let scalar = |pin, value| Ok(vec![(pin, PinValue::Float(value))]);
        let kind = node.kind.as_str();
        match kind {
            // The display-only sink has no authoring or numeric outputs. Its
            // evaluated inputs are handled by the exact visual preview bridge.
            "vector.display" => Ok(Vec::new()),
            "vector.unit_x" | "vector.unit_y" | "vector.unit_z" => {
                let direction = match kind {
                    "vector.unit_x" => Vec3::unit_x(),
                    "vector.unit_y" => Vec3::unit_y(),
                    _ => Vec3::unit_z(),
                };
                one(direction * self.vector_number(node, "factor")?)
            }
            "vector.between_points" => {
                let start = self.vector_value(node, "start")?;
                let end = self.vector_value(node, "end")?;
                let displacement = non_overflowing(end - start)?;
                let length = magnitude(displacement)?;
                let unitize = self
                    .resolve_input(node, "unitize")
                    .as_bool()
                    .ok_or("Expected a Boolean on unitize.")?;
                let vector = if unitize {
                    unit(displacement).ok_or("Points must differ to produce a unit vector.")?
                } else {
                    displacement
                };
                Ok(vec![
                    ("vec", PinValue::Vec3(vector)),
                    ("length", PinValue::Float(length)),
                ])
            }
            "vector.add" | "vector.subtract" | "vector.cross" | "vector.dot" | "vector.angle" => {
                let a = self.vector_value(node, "a")?;
                let b = self.vector_value(node, "b")?;
                match kind {
                    "vector.add" => one(a + b),
                    "vector.subtract" => one(a - b),
                    "vector.cross" => one(a.cross(b)),
                    "vector.dot" => {
                        let dot = a.dot(b);
                        if !dot.is_finite() {
                            return Err("Dot product exceeds the finite number range.".into());
                        }
                        scalar("dot", dot)
                    }
                    _ => {
                        let a = unit(a).ok_or("Angle requires a nonzero vector on a.")?;
                        let b = unit(b).ok_or("Angle requires a nonzero vector on b.")?;
                        let radians = magnitude(a.cross(b))?.atan2(a.dot(b));
                        Ok(vec![
                            ("angle_rad", PinValue::Float(radians)),
                            ("angle_deg", PinValue::Float(radians.to_degrees())),
                        ])
                    }
                }
            }
            "vector.length" => scalar("length", magnitude(self.vector_value(node, "vec")?)?),
            "vector.unitize" | "vector.amplitude" => {
                let v = self.vector_value(node, "vec")?;
                let length = if kind == "vector.unitize" {
                    1.
                } else {
                    self.vector_number(node, "length")?
                };
                if length == 0. {
                    return one(Vec3::zero());
                }
                one(unit(v).ok_or("Input vector must be nonzero to set its length.")? * length)
            }
            "vector.rotate" => {
                let v = self.vector_value(node, "vec")?;
                let axis = unit(self.vector_value(node, "axis")?)
                    .ok_or("Rotation axis must be nonzero.")?;
                let radians = self.vector_number(node, "angle_deg")?.to_radians();
                one(v.rotate_axis(axis, radians))
            }
            "plane.construct" => {
                let origin = self.vector_value(node, "origin")?;
                let x_axis = unit(self.vector_value(node, "x_axis")?)
                    .ok_or("Plane X direction must be nonzero.")?;
                let y_input = unit(self.vector_value(node, "y_axis")?)
                    .ok_or("Plane Y direction must be nonzero.")?;
                let normal =
                    unit(x_axis.cross(y_input)).ok_or("Plane directions must not be parallel.")?;
                let y_axis =
                    unit(normal.cross(x_axis)).ok_or("Plane directions must not be parallel.")?;
                let normal = x_axis.cross(y_axis);
                let plane = Plane {
                    origin,
                    x_axis,
                    y_axis,
                    normal,
                };
                Ok(vec![("plane", PinValue::Plane(plane))])
            }
            "plane.deconstruct" => {
                let Plane {
                    origin,
                    x_axis,
                    y_axis,
                    normal,
                } = self.vector_placement(node)?.frame();
                Ok(vec![
                    ("origin", PinValue::Vec3(origin)),
                    ("x_axis", PinValue::Vec3(x_axis)),
                    ("y_axis", PinValue::Vec3(y_axis)),
                    ("normal", PinValue::Vec3(normal)),
                ])
            }
            "plane.closest_point" => {
                let p = self.vector_value(node, "point")?;
                let frame = self.vector_placement(node)?;
                let uvw = frame.local_point(p).map_err(|e| e.to_string())?;
                let closest = frame
                    .world_point(Vec3::new(uvw.x, uvw.y, 0.))
                    .map_err(|e| e.to_string())?;
                Ok(vec![
                    ("point", PinValue::Vec3(closest)),
                    ("u", PinValue::Float(uvw.x)),
                    ("v", PinValue::Float(uvw.y)),
                    ("signed_distance", PinValue::Float(uvw.z)),
                ])
            }
            "list.vectors_between_points" => {
                let starts = self.vector_list(node, "starts")?;
                let ends = self.vector_list(node, "ends")?;
                let vectors = (0..longest([starts.len(), ends.len()]))
                    .map(|i| {
                        non_overflowing(
                            ends[i.min(ends.len() - 1)] - starts[i.min(starts.len() - 1)],
                        )
                    })
                    .collect::<Result<_, _>>()?;
                Ok(vec![("vectors", PinValue::Vec3List(vectors))])
            }
            "list.vector_lengths" => {
                let values = self
                    .vector_list(node, "vectors")?
                    .into_iter()
                    .map(magnitude)
                    .collect::<Result<_, _>>()?;
                Ok(vec![("lengths", PinValue::FloatList(values))])
            }
            "tree.vector_lengths" => {
                let PinValue::Vec3Tree(vectors) = self.resolve_input(node, "vectors") else {
                    return Err("Expected a Vector Tree on vectors.".into());
                };
                if !valid_tree(&vectors, |v| finite(*v)) {
                    return Err("Vector Tree requires unique paths and finite vectors.".into());
                }
                let lengths = vectors
                    .into_iter()
                    .map(|TreeBranch { path, items }| {
                        let items = items.into_iter().map(magnitude).collect::<Result<_, _>>()?;
                        Ok::<_, String>(TreeBranch { path, items })
                    })
                    .collect::<Result<_, _>>()?;
                Ok(vec![("lengths", PinValue::FloatTree(lengths))])
            }
            _ => Err(format!("Unsupported vector component {kind}.")),
        }
    }
}
