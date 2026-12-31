//! The static node catalog: one [`NodeSpec`] per blueprint node kind.

use tomo_geom::{Curve, CurveKind, TriMesh, Vec3};

use crate::types::{NodeCategory, NodeSpec, PinDef, PinDirection, PinType, PinValue};

fn humanize(id: &str) -> String {
    id.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn input(id: &str, pin_type: PinType, default_value: Option<PinValue>) -> PinDef {
    PinDef {
        id: id.to_string(),
        name: humanize(id),
        pin_type,
        direction: PinDirection::Input,
        default_value,
    }
}

fn output(id: &str, pin_type: PinType, default_value: Option<PinValue>) -> PinDef {
    PinDef {
        id: id.to_string(),
        name: humanize(id),
        pin_type,
        direction: PinDirection::Output,
        default_value,
    }
}

fn f(v: f64) -> Option<PinValue> {
    Some(PinValue::Float(v))
}

fn i(v: i64) -> Option<PinValue> {
    Some(PinValue::Int(v))
}

fn b(v: bool) -> Option<PinValue> {
    Some(PinValue::Bool(v))
}

fn s(v: &str) -> Option<PinValue> {
    Some(PinValue::String(v.to_string()))
}

fn v(x: f64, y: f64, z: f64) -> Option<PinValue> {
    Some(PinValue::Vec3(Vec3::new(x, y, z)))
}

fn empty_curve() -> Option<PinValue> {
    Some(PinValue::Curve(Curve {
        points: Vec::new(),
        closed: false,
        kind: CurveKind::Polyline,
    }))
}

fn empty_geometry() -> Option<PinValue> {
    Some(PinValue::Geometry(TriMesh::new("")))
}

fn empty_float_list() -> Option<PinValue> {
    Some(PinValue::FloatList(Vec::new()))
}

fn empty_vec3_list() -> Option<PinValue> {
    Some(PinValue::Vec3List(Vec::new()))
}

fn empty_curve_list() -> Option<PinValue> {
    Some(PinValue::CurveList(Vec::new()))
}

fn empty_geometry_list() -> Option<PinValue> {
    Some(PinValue::GeometryList(Vec::new()))
}

fn spec(
    kind: &str,
    title: &str,
    category: NodeCategory,
    is_pure: bool,
    description: &str,
    inputs: Vec<PinDef>,
    outputs: Vec<PinDef>,
) -> NodeSpec {
    NodeSpec {
        kind: kind.to_string(),
        title: title.to_string(),
        category,
        is_pure,
        description: description.to_string(),
        inputs,
        outputs,
    }
}

mod foundation;
mod vectors;
mod point_trees;
mod curves;
mod native_curve_edit;
mod solids;
mod exact_nurbs;
mod panelization;
mod architectural_primitives;
mod subd;
mod transforms;
mod native_edits;
mod native_topology;
mod lists;
mod outputs;
mod rhino_research;
mod parametric_engineering;
mod physics;
mod physics_mesh;
mod urban_microclimate;
mod structural_acoustics;
mod city_facade_crowd;

pub fn node_catalog() -> Vec<NodeSpec> {
    // Construct bounded batches to preserve the Windows debug stack.
    let mut nodes = foundation::nodes();
    nodes.extend(vectors::nodes());
    nodes.extend(point_trees::nodes());
    nodes.extend(curves::nodes());
    nodes.extend(native_curve_edit::nodes());
    nodes.extend(solids::nodes());
    nodes.extend(exact_nurbs::nodes());
    nodes.extend(panelization::nodes());
    nodes.extend(architectural_primitives::nodes());
    nodes.extend(subd::nodes());
    nodes.extend(transforms::nodes());
    nodes.extend(native_edits::nodes());
    nodes.extend(native_topology::nodes());
    nodes.extend(lists::nodes());
    nodes.extend(outputs::nodes());
    nodes.extend(rhino_research::nodes());
    nodes.extend(parametric_engineering::nodes());
    nodes.extend(physics::nodes());
    nodes.extend(physics_mesh::nodes());
    nodes.extend(urban_microclimate::nodes());
    nodes.extend(structural_acoustics::nodes());
    nodes.extend(city_facade_crowd::nodes());
    nodes
}

#[cfg(test)]
mod tests;
