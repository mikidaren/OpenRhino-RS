use super::RigidPlacement;
use crate::{NurbsCurve, NurbsSurface};
use serde::{Deserialize, Serialize};
use tomo_geom::{Plane, Vec3};

pub const BREP_V2_SCHEMA: &str = "tomo.brep/2";

/// Stable entity identifiers are strings on the wire. References do not
/// depend on array order or on the precision of JavaScript numbers.
macro_rules! id {
    ($($name:ident),+ $(,)?) => {$(
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);
    )+};
}
id!(BodyId, ShellId, FaceId, LoopId, CoedgeId, EdgeId, VertexId);

/// Kind-qualified references used by topology edits across body records.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum TopologyId {
    Body(BodyId),
    Shell(ShellId),
    Face(FaceId),
    Loop(LoopId),
    Coedge(CoedgeId),
    Edge(EdgeId),
    Vertex(VertexId),
}

/// The existing B-Rep wire stays the same. SubD owns this same topology
/// graph as a control cage; its chart surfaces are NOT the smooth limit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BrepSchemaV2 {
    #[serde(rename = "tomo.brep/2")]
    V2,
    #[serde(rename = "tomo.subd/1")]
    SubD(SubdCageMetaV2),
    /// Exact factored homogeneous SectionSweep. Together with the bottom
    /// vertices and cap height this is the authoritative rational support
    /// and boundary law, not metadata about a rounded solid. Its f64 B-Rep
    /// coordinate/control records are a checked numerical view of that law.
    #[serde(rename = "tomo.brep.cayley-section/1")]
    CayleySectionSweep(CayleySectionSweepV2),
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CayleySectionSweepV2 {
    pub tan_half_angle: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubdDisplayModeV2 { Smooth, Flat }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubdCreaseV2 {
    /// Canonical unordered pair indexing the authoritative cage vertices.
    pub a: usize,
    pub b: usize,
    pub sharpness: f64,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubdCageMetaV2 {
    pub mode: SubdDisplayModeV2,
    pub creases: Vec<SubdCreaseV2>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterRange {
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceDomain {
    pub u: ParameterRange,
    pub v: ParameterRange,
}

/// Analytic supporting curves. Line parameters interpolate from start to
/// end at 0 to 1. Angular parameters are in radians, measured from the
/// frame's X axis towards its Y axis. Arc angles are unwrapped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Curve3D {
    Line {
        start: Vec3,
        end: Vec3,
    },
    Arc {
        frame: Plane,
        radius: f64,
        angles: ParameterRange,
    },
    Circle {
        frame: Plane,
        radius: f64,
    },
    Ellipse {
        frame: Plane,
        radius_x: f64,
        radius_y: f64,
    },
    NurbsCurve {
        curve: NurbsCurve,
    },
}

/// The untrimmed supporting surface. A face stores its usable parameter
/// domain and its directed trims separately. The analytic frame is in
/// body-local coordinates; its normal is the axis of surfaces of rotation.
/// Extrusion uses u for the profile parameter and v for the displacement
/// multiplier. Revolution uses u for profile and v for radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Surface3D {
    Plane {
        frame: Plane,
    },
    Cylinder {
        frame: Plane,
        radius: f64,
    },
    Cone {
        apex_frame: Plane,
        semi_angle: f64,
    },
    Sphere {
        frame: Plane,
        radius: f64,
    },
    Torus {
        frame: Plane,
        major_radius: f64,
        minor_radius: f64,
    },
    ExtrudedSurface {
        profile: Curve3D,
        displacement: Vec3,
    },
    RevolvedSurface {
        profile: Curve3D,
        axis_origin: Vec3,
        axis_direction: Vec3,
    },
    NurbsSurface {
        surface: NurbsSurface,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeightedUv {
    pub position: [f64; 2],
    pub weight: f64,
}

/// A trim in the supporting face's parameter plane, with an independent
/// domain. A periodic seam may use different UV values on its two uses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PCurve2D {
    Line {
        start: [f64; 2],
        end: [f64; 2],
        domain: ParameterRange,
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        angles: ParameterRange,
        reversed: bool,
    },
    NurbsCurve {
        degree: usize,
        knots: Vec<f64>,
        control_points: Vec<WeightedUv>,
        domain: ParameterRange,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Forward,
    Reversed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellKind {
    Open,
    Outer,
    Void,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    pub id: ShellId,
    pub kind: ShellKind,
    pub faces: Vec<FaceId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    pub id: FaceId,
    pub surface: Surface3D,
    pub domain: SurfaceDomain,
    pub orientation: Orientation,
    /// None is representable for a naturally boundaryless face.
    pub outer_loop: Option<LoopId>,
    pub inner_loops: Vec<LoopId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loop {
    pub id: LoopId,
    /// Boundary order, in the face traversal direction.
    pub coedges: Vec<CoedgeId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Coedge {
    pub id: CoedgeId,
    pub edge: EdgeId,
    /// None represents an explicit free boundary on an open shell.
    pub twin: Option<CoedgeId>,
    pub orientation: Orientation,
    pub pcurve: PCurve2D,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub id: EdgeId,
    pub start: VertexId,
    pub end: VertexId,
    pub curve: Curve3D,
    /// Increasing parameters; coedge orientation supplies traversal sense.
    pub domain: ParameterRange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vertex {
    pub id: VertexId,
    pub position: Vec3,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrepBodyV2 {
    pub schema: BrepSchemaV2,
    pub id: BodyId,
    pub placement: RigidPlacement,
    pub shells: Vec<Shell>,
    pub faces: Vec<Face>,
    pub loops: Vec<Loop>,
    pub coedges: Vec<Coedge>,
    pub edges: Vec<Edge>,
    pub vertices: Vec<Vertex>,
}

/// Body-qualified handles can identify both sides of split/union edits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyRef {
    pub body: BodyId,
    pub entity: TopologyId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreservedTopology {
    pub from: TopologyRef,
    pub to: TopologyRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitTopology {
    pub from: TopologyRef,
    pub into: Vec<TopologyRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergedTopology {
    pub from: Vec<TopologyRef>,
    pub into: TopologyRef,
}

/// Explicit remapping from before an operation to after it. Created and
/// deleted handles are reserved for entities with no lineage counterpart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyEvolution {
    pub preserved: Vec<PreservedTopology>,
    pub split: Vec<SplitTopology>,
    pub merged: Vec<MergedTopology>,
    pub created: Vec<TopologyRef>,
    pub deleted: Vec<TopologyRef>,
}
