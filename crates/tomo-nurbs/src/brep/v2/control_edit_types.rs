//! Native control-net edits. Indices refer to authored NURBS poles (or
//! corresponding Greville edit points), never sampled display vertices.
use super::{command::EntityIdV2, FaceId};
use serde::{Deserialize, Serialize};
use tomo_geom::{Plane, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlDirectionV2 { U, V }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlTargetV2 {
    pub entity: EntityIdV2,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlPointEditV2 {
    pub index: usize,
    /// Absolute world coordinates, in metres.
    pub point: Vec3,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum ControlEditActionV2 {
    Move {
        points: Vec<ControlPointEditV2>,
        #[serde(default)]
        edit_points: bool,
    },
    /// Project a standalone point, or the explicit authored poles of a curve,
    /// in the same atomic edit. A standalone point has no pole indices.
    SetCoordinates {
        indices: Vec<usize>,
        axes: [bool; 3],
        world_point: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<Plane>,
    },
    /// Fraction of the original active parameter domain.
    Insert { direction: ControlDirectionV2, parameter: f64 },
    /// Shape-changing insertion at an absolute world point (not knot refinement).
    InsertPicked { direction: ControlDirectionV2, point: Vec3 },
    /// Authored pole index in the chosen parametric direction.
    Remove { direction: ControlDirectionV2, index: usize },
    /// World-oriented tensor cage; offsets use i + nx * (j + ny * k).
    Cage {
        bounds_min: Vec3,
        bounds_max: Vec3,
        counts: [usize; 3],
        offsets: Vec<Vec3>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlEditV2 {
    pub target: ControlTargetV2,
    pub action: ControlEditActionV2,
}
