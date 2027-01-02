//! Typed pin definitions and values shared by the catalog, the evaluator
//! and the desktop editor. The serde shapes match
//! `apps/desktop/src/types/blueprint.ts` exactly.

use crate::physics::PhysicsGoal;
use tomo_geom::{Curve, Plane, TriMesh, Vec3};
use tomo_nurbs::{BrepSolid, NurbsCurve, NurbsSurface};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PinType {
    Exec,
    Data, // polymorphic read-only inspector input
    Float,
    Int,
    Bool,
    String,
    Vec3,
    Plane,
    Curve,
    Geometry,
    FloatList,
    BoolList,
    Vec3List,
    FloatTree,
    BoolTree,
    Vec3Tree,
    Interval,
    CurveList,
    GeometryList,
    NurbsCurve,
    NurbsSurface,
    Brep,
    BrepList,
    PhysicsGoals,
    EdgeRefs,
    FaceRefs,
    VertexRefs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PinDirection {
    Input,
    Output,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PinDef {
    pub id: String,
    pub name: String,
    pub pin_type: PinType,
    pub direction: PinDirection,
    #[serde(default)]
    pub default_value: Option<PinValue>,
}

/// A reference to current native topology of a computed Blueprint output.
/// These are graph-local references, not document object IDs or display indices.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeTopologyReference {
    pub source_node: String,
    pub source_port: String,
    pub item: usize,
    pub topology_id: String,
}

/// An oriented scalar domain. Start and end are never reordered, and
/// a zero-length interval is a valid value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub start: f64,
    pub end: f64,
}

impl Interval {
    pub const UNIT: Self = Self { start: 0.0, end: 1.0 };

    pub fn is_finite(self) -> bool {
        self.start.is_finite() && self.end.is_finite()
    }
}

/// One authored branch, including an empty one. Both branch and item order
/// are represented by ordered vectors, never a map or a set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeBranch<T> {
    pub path: Vec<i32>,
    pub items: Vec<T>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum PinValue {
    Exec,
    Float(f64),
    Int(i64),
    Bool(bool),
    String(String),
    Vec3(Vec3),
    Plane(Plane),
    Curve(Curve),
    Geometry(TriMesh),
    FloatList(Vec<f64>),
    BoolList(Vec<bool>),
    Vec3List(Vec<Vec3>),
    FloatTree(Vec<TreeBranch<f64>>),
    BoolTree(Vec<TreeBranch<bool>>),
    Vec3Tree(Vec<TreeBranch<Vec3>>),
    Interval(Interval),
    CurveList(Vec<Curve>),
    GeometryList(Vec<TriMesh>),
    NurbsCurve(NurbsCurve),
    NurbsSurface(NurbsSurface),
    Brep(BrepSolid),
    BrepList(Vec<BrepSolid>),
    PhysicsGoals(Vec<PhysicsGoal>),
    EdgeRefs(Vec<NativeTopologyReference>),
    FaceRefs(Vec<NativeTopologyReference>),
    VertexRefs(Vec<NativeTopologyReference>),
}

impl PinValue {
    pub fn pin_type(&self) -> PinType {
        match self {
            PinValue::Exec => PinType::Exec,
            PinValue::Float(_) => PinType::Float,
            PinValue::Int(_) => PinType::Int,
            PinValue::Bool(_) => PinType::Bool,
            PinValue::String(_) => PinType::String,
            PinValue::Vec3(_) => PinType::Vec3,
            PinValue::Plane(_) => PinType::Plane,
            PinValue::Curve(_) => PinType::Curve,
            PinValue::Geometry(_) => PinType::Geometry,
            PinValue::FloatList(_) => PinType::FloatList,
            PinValue::BoolList(_) => PinType::BoolList,
            PinValue::Vec3List(_) => PinType::Vec3List,
            PinValue::FloatTree(_) => PinType::FloatTree,
            PinValue::BoolTree(_) => PinType::BoolTree,
            PinValue::Vec3Tree(_) => PinType::Vec3Tree,
            PinValue::Interval(_) => PinType::Interval,
            PinValue::CurveList(_) => PinType::CurveList,
            PinValue::GeometryList(_) => PinType::GeometryList,
            PinValue::NurbsCurve(_) => PinType::NurbsCurve,
            PinValue::NurbsSurface(_) => PinType::NurbsSurface,
            PinValue::Brep(_) => PinType::Brep,
            PinValue::BrepList(_) => PinType::BrepList,
            PinValue::PhysicsGoals(_) => PinType::PhysicsGoals,
            PinValue::EdgeRefs(_) => PinType::EdgeRefs,
            PinValue::FaceRefs(_) => PinType::FaceRefs,
            PinValue::VertexRefs(_) => PinType::VertexRefs,
        }
    }

    /// Float value, accepting both `Float` and `Int` payloads.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            PinValue::Float(v) => Some(*v),
            PinValue::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    /// Integer value, accepting both `Int` and `Float` payloads.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            PinValue::Int(v) => Some(*v),
            PinValue::Float(v) => Some(*v as i64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            PinValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            PinValue::String(v) => Some(v.as_str()),
            _ => None,
        }
    }

    pub fn as_vec3(&self) -> Option<Vec3> {
        match self {
            PinValue::Vec3(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_interval(&self) -> Option<Interval> {
        match self {
            PinValue::Interval(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_plane(&self) -> Option<&Plane> {
        match self {
            PinValue::Plane(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_curve(&self) -> Option<&Curve> {
        match self {
            PinValue::Curve(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_geometry(&self) -> Option<&TriMesh> {
        match self {
            PinValue::Geometry(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_float_list(&self) -> Option<&Vec<f64>> {
        match self {
            PinValue::FloatList(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_vec3_list(&self) -> Option<&Vec<Vec3>> {
        match self {
            PinValue::Vec3List(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_curve_list(&self) -> Option<&Vec<Curve>> {
        match self {
            PinValue::CurveList(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_geometry_list(&self) -> Option<&Vec<TriMesh>> {
        match self {
            PinValue::GeometryList(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_nurbs_curve(&self) -> Option<&NurbsCurve> {
        match self {
            PinValue::NurbsCurve(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_nurbs_surface(&self) -> Option<&NurbsSurface> {
        match self {
            PinValue::NurbsSurface(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_brep(&self) -> Option<&BrepSolid> {
        match self {
            PinValue::Brep(v) => Some(v),
            _ => None,
        }
    }

    pub fn as_brep_list(&self) -> Option<&Vec<BrepSolid>> {
        match self {
            PinValue::BrepList(v) => Some(v),
            _ => None,
        }
    }
}

/// Structural equality for a B-Rep solid. `tomo-nurbs` does not
/// derive `PartialEq` on `BrepSolid`, but every component it holds is
/// comparable, so blueprint values can still be compared exactly.
pub fn brep_solid_eq(a: &BrepSolid, b: &BrepSolid) -> bool {
    a.name == b.name
        && a.closed == b.closed
        && a.faces.len() == b.faces.len()
        && a.faces.iter().zip(b.faces.iter()).all(|(x, y)| {
            x.surface == y.surface
                && x.reversed == y.reversed
                && x.uv_loops == y.uv_loops
                && x.loops.len() == y.loops.len()
                && x.loops.iter().zip(y.loops.iter()).all(|(l, r)| {
                    l.closed == r.closed
                        && l.edges.len() == r.edges.len()
                        && l.edges
                            .iter()
                            .zip(r.edges.iter())
                            .all(|(e, f)| e.reversed == f.reversed && e.curve == f.curve)
                })
        })
}

impl PartialEq for PinValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (PinValue::Exec, PinValue::Exec) => true,
            (PinValue::Float(a), PinValue::Float(b)) => a == b,
            (PinValue::Int(a), PinValue::Int(b)) => a == b,
            (PinValue::Bool(a), PinValue::Bool(b)) => a == b,
            (PinValue::String(a), PinValue::String(b)) => a == b,
            (PinValue::Vec3(a), PinValue::Vec3(b)) => a == b,
            (PinValue::Plane(a), PinValue::Plane(b)) => a == b,
            (PinValue::Curve(a), PinValue::Curve(b)) => a == b,
            (PinValue::Geometry(a), PinValue::Geometry(b)) => a == b,
            (PinValue::FloatList(a), PinValue::FloatList(b)) => a == b,
            (PinValue::BoolList(a), PinValue::BoolList(b)) => a == b,
            (PinValue::Vec3List(a), PinValue::Vec3List(b)) => a == b,
            (PinValue::FloatTree(a), PinValue::FloatTree(b)) => a == b,
            (PinValue::BoolTree(a), PinValue::BoolTree(b)) => a == b,
            (PinValue::Vec3Tree(a), PinValue::Vec3Tree(b)) => a == b,
            (PinValue::Interval(a), PinValue::Interval(b)) => a == b,
            (PinValue::CurveList(a), PinValue::CurveList(b)) => a == b,
            (PinValue::GeometryList(a), PinValue::GeometryList(b)) => a == b,
            (PinValue::NurbsCurve(a), PinValue::NurbsCurve(b)) => a == b,
            (PinValue::NurbsSurface(a), PinValue::NurbsSurface(b)) => a == b,
            (PinValue::Brep(a), PinValue::Brep(b)) => brep_solid_eq(a, b),
            (PinValue::PhysicsGoals(a), PinValue::PhysicsGoals(b)) => a == b,
            (PinValue::EdgeRefs(a), PinValue::EdgeRefs(b)) => a == b,
            (PinValue::FaceRefs(a), PinValue::FaceRefs(b)) => a == b,
            (PinValue::VertexRefs(a), PinValue::VertexRefs(b)) => a == b,
            (PinValue::BrepList(a), PinValue::BrepList(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| brep_solid_eq(x, y))
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeCategory {
    Event,
    Input,
    Math,
    Flow,
    Curve,
    Solid,
    SubD,
    Transform,
    List,
    Output,
    /// Legacy variant retained so old serialized `NodeSpec` JSON that
    /// mentions `"FreeCAD"` still deserializes. No catalog node uses it.
    FreeCAD,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeSpec {
    pub kind: String,
    pub title: String,
    pub category: NodeCategory,
    pub is_pure: bool,
    pub description: String,
    pub inputs: Vec<PinDef>,
    pub outputs: Vec<PinDef>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_value_accessors() {
        assert_eq!(PinValue::Float(1.5).as_f64(), Some(1.5));
        assert_eq!(PinValue::Int(3).as_f64(), Some(3.0));
        assert_eq!(PinValue::Int(3).as_i64(), Some(3));
        assert_eq!(PinValue::Float(3.9).as_i64(), Some(3));
        assert_eq!(PinValue::Bool(true).as_bool(), Some(true));
        assert_eq!(PinValue::String("hi".to_string()).as_str(), Some("hi"));
        assert_eq!(
            PinValue::Vec3(Vec3::new(1.0, 2.0, 3.0)).as_vec3(),
            Some(Vec3::new(1.0, 2.0, 3.0))
        );
        assert_eq!(PinValue::Float(1.0).pin_type(), PinType::Float);
        assert_eq!(PinValue::Exec.pin_type(), PinType::Exec);
        assert_eq!(PinValue::Float(1.0).as_bool(), None);
        assert_eq!(
            PinValue::FloatList(vec![1.0, 2.0]).as_float_list(),
            Some(&vec![1.0, 2.0])
        );
        assert_eq!(
            PinValue::Vec3List(vec![Vec3::new(1.0, 2.0, 3.0)]).as_vec3_list(),
            Some(&vec![Vec3::new(1.0, 2.0, 3.0)])
        );
        assert_eq!(
            PinValue::Vec3List(vec![Vec3::zero()]).pin_type(),
            PinType::Vec3List
        );
        assert_eq!(
            PinValue::GeometryList(vec![]).pin_type(),
            PinType::GeometryList
        );
        assert_eq!(PinValue::FloatList(vec![]).as_vec3_list(), None);
    }

    #[test]
    fn pin_value_json_shape() {
        assert_eq!(
            serde_json::to_string(&PinValue::Float(2.5)).unwrap(),
            r#"{"kind":"Float","value":2.5}"#
        );
        assert_eq!(
            serde_json::to_string(&PinValue::Exec).unwrap(),
            r#"{"kind":"Exec"}"#
        );
        let round: PinValue = serde_json::from_str(r#"{"kind":"Int","value":7}"#).unwrap();
        assert_eq!(round, PinValue::Int(7));
    }

    #[test]
    fn nurbs_brep_pin_value_shapes() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 1.0, 2.0, 3.0);
        let curve = NurbsCurve::line(Vec3::zero(), Vec3::unit_x());
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);

        assert_eq!(
            PinValue::NurbsCurve(curve.clone()).pin_type(),
            PinType::NurbsCurve
        );
        assert_eq!(
            PinValue::NurbsSurface(surface.clone()).pin_type(),
            PinType::NurbsSurface
        );
        assert_eq!(PinValue::Brep(brep.clone()).pin_type(), PinType::Brep);
        assert_eq!(
            PinValue::BrepList(vec![brep.clone()]).pin_type(),
            PinType::BrepList
        );

        // Manual structural equality: identical solids compare equal,
        // different shapes do not.
        assert_eq!(PinValue::Brep(brep.clone()), PinValue::Brep(brep.clone()));
        assert_ne!(
            PinValue::Brep(brep.clone()),
            PinValue::Brep(BrepSolid::box_solid(Vec3::zero(), 9.0, 9.0, 9.0))
        );
        assert_ne!(
            PinValue::BrepList(vec![brep.clone()]),
            PinValue::Brep(brep.clone())
        );
        assert_eq!(
            PinValue::BrepList(vec![brep.clone()]),
            PinValue::BrepList(vec![brep.clone()])
        );

        // Tagged serde shape round-trips through the nurbs types.
        let json = serde_json::to_string(&PinValue::Brep(brep.clone())).unwrap();
        assert!(json.starts_with(r#"{"kind":"Brep""#), "json {json}");
        let back: PinValue = serde_json::from_str(&json).unwrap();
        assert_eq!(back, PinValue::Brep(brep.clone()));
        let curve_json = serde_json::to_string(&PinValue::NurbsCurve(curve.clone())).unwrap();
        assert!(curve_json.starts_with(r#"{"kind":"NurbsCurve""#));
        assert_eq!(
            serde_json::from_str::<PinValue>(&curve_json).unwrap(),
            PinValue::NurbsCurve(curve)
        );
        let surface_json = serde_json::to_string(&PinValue::NurbsSurface(surface.clone())).unwrap();
        assert!(surface_json.starts_with(r#"{"kind":"NurbsSurface""#));
        assert_eq!(
            serde_json::from_str::<PinValue>(&surface_json).unwrap(),
            PinValue::NurbsSurface(surface)
        );

        // Typed accessors.
        let accessor_curve = NurbsCurve::line(Vec3::zero(), Vec3::unit_x());
        let accessor_surface = NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
        assert_eq!(
            PinValue::Brep(brep).as_brep().map(|b| b.faces.len()),
            Some(6)
        );
        assert!(PinValue::NurbsCurve(accessor_curve)
            .as_nurbs_curve()
            .is_some());
        assert!(PinValue::NurbsSurface(accessor_surface)
            .as_nurbs_surface()
            .is_some());
        assert_eq!(
            PinValue::BrepList(Vec::new()).as_brep_list().map(Vec::len),
            Some(0)
        );
    }
}
