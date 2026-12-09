//! Typed pin definitions and values shared by the catalog, the evaluator
//! and the desktop editor. The serde shapes match
//! `apps/desktop/src/types/blueprint.ts` exactly.

use openrhino_geom::{Curve, Plane, TriMesh, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PinType {
    Exec,
    Float,
    Int,
    Bool,
    String,
    Vec3,
    Plane,
    Curve,
    Geometry,
    FloatList,
    Vec3List,
    CurveList,
    GeometryList,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    Vec3List(Vec<Vec3>),
    CurveList(Vec<Curve>),
    GeometryList(Vec<TriMesh>),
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
            PinValue::Vec3List(_) => PinType::Vec3List,
            PinValue::CurveList(_) => PinType::CurveList,
            PinValue::GeometryList(_) => PinType::GeometryList,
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
        let round: PinValue =
            serde_json::from_str(r#"{"kind":"Int","value":7}"#).unwrap();
        assert_eq!(round, PinValue::Int(7));
    }
}
