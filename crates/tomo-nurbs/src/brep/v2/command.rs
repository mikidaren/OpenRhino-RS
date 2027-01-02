//! Transport-neutral Wave 2 command and receipt types. All geometry in a
//! session remains analytic; no mesh can be supplied as an editable entity.
use super::{
    curve_2d::{join_exact_curves_2d, ExactCurve2D},
    measure, BodyId, BrepBodyV2, BrepV2Error, Curve3D, EdgeId, FaceId, PCurve2D, RigidPlacement,
    TopologyEvolution,
};
pub use super::session::{KernelCurveBooleanOpV2, KernelCurveEditV2, KernelCurveRegionIdsV2};
use serde::{Deserialize, Serialize};
use tomo_geom::{Plane, Vec3};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityIdV2(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceTargetV2 {
    pub body: BodyId,
    pub face: FaceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeTargetV2 {
    pub body: BodyId,
    pub edge: EdgeId,
}

/// Each edge addresses the original native body-local topology. The batch
/// applies per-edge engineering radii in metres as one native transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilletEdgeMemberV2 {
    pub target: EdgeTargetV2,
    pub radius: f64,
    pub new_face: FaceId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChamferEdgeMemberV2 {
    pub target: EdgeTargetV2,
    pub distance: f64,
    pub new_face: FaceId,
}

/// Explicit two-stage selection for solid Booleans. Split preserves cutters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BooleanSetOpV2 {
    Union,
    Difference,
    Intersection,
    Split,
}

impl BooleanSetOpV2 {
    /// Outer transport envelope. The native topology and lineage budgets
    /// bound actual admitted work; Union and Intersection keep their old cap.
    pub const fn operand_limit(self) -> usize {
        match self {
            Self::Difference | Self::Split => 128,
            Self::Union | Self::Intersection => 16,
        }
    }
}

/// A sealed shell needs a fresh nested shell ID. Open-face shelling instead
/// joins the exterior and interior at the rims; there is no nested void shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShellBoundaryV2 {
    Sealed { void_shell: super::ShellId },
    Open { opening_faces: Vec<FaceId> },
}

/// One original body and its requested open or sealed shell boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShellSolidMemberV2 {
    pub body: BodyId,
    pub inward_thickness: f64,
    pub boundary: ShellBoundaryV2,
}

/// Signed engineering distance in metres, preserving the original body ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OffsetSolidMemberV2 {
    pub body: BodyId,
    pub signed_distance: f64,
}

/// The kernel discovers every eligible planar free boundary and assigns new
/// faces within this caller-minted namespace, not guessed display-edge IDs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapSolidMemberV2 {
    pub body: BodyId,
    pub face_prefix: String,
}

impl From<&BodyId> for EntityIdV2 {
    fn from(id: &BodyId) -> Self {
        Self(id.0.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum KernelEntityV2 {
    Body { body: BrepBodyV2 },
    Point { id: EntityIdV2, #[serde(deserialize_with = "super::migrate::strict_stream_v2::point")] point: Vec3 },
    Curve { id: EntityIdV2, curve: Curve3D },
}

impl KernelEntityV2 {
    pub fn id(&self) -> EntityIdV2 {
        match self {
            Self::Body { body } => EntityIdV2::from(&body.id),
            Self::Curve { id, .. } | Self::Point { id, .. } => id.clone(),
        }
    }

    pub fn body(&self) -> Option<&BrepBodyV2> {
        match self {
            Self::Body { body } => Some(body),
            Self::Curve { .. } | Self::Point { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelStepSchemaV2 {
    Ap214,
    Ap242,
}

impl From<KernelStepSchemaV2> for super::step_io::StepSchema {
    fn from(schema: KernelStepSchemaV2) -> Self {
        match schema {
            KernelStepSchemaV2::Ap214 => Self::Ap214,
            KernelStepSchemaV2::Ap242 => Self::Ap242,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelTransformAxisV2 {
    X,
    Y,
    Z,
}

impl From<KernelTransformAxisV2> for super::transform::TransformAxis {
    fn from(axis: KernelTransformAxisV2) -> Self {
        match axis {
            KernelTransformAxisV2::X => Self::X,
            KernelTransformAxisV2::Y => Self::Y,
            KernelTransformAxisV2::Z => Self::Z,
        }
    }
}

/// A lease belongs to one session namespace, interaction owner, and revision.
/// Generations are never reused in a session, including after Undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewLeaseV2 {
    pub session: String,
    pub owner: String,
    pub generation: u64,
    pub base_revision: u64,
}

/// Explicit body-local frame for a cutter, not a world-space pose. Kept
/// strict on the wire independently of Plane's other serde consumers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KernelLocalPlaneV2 {
    pub origin: Vec3,
    pub x_axis: Vec3,
    pub y_axis: Vec3,
    pub normal: Vec3,
}

impl From<KernelLocalPlaneV2> for Plane {
    fn from(p: KernelLocalPlaneV2) -> Self {
        Self {
            origin: p.origin,
            x_axis: p.x_axis,
            y_axis: p.y_axis,
            normal: p.normal,
        }
    }
}

/// Exact, read-only operations on supplied planar charts. These do not
/// create or transform scene entities, create preview leases, or fit curves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum KernelPlanarQueryV2 {
    Offset { curve: PCurve2D, distance: f64 },
    Trim { curve: PCurve2D, from: f64, to: f64 },
    Join { curves: Vec<PCurve2D>, closed: bool },
}

impl KernelPlanarQueryV2 {
    pub(super) fn evaluate(self) -> Result<Vec<PCurve2D>, BrepV2Error> {
        let result = match self {
            Self::Offset { curve, distance } => {
                vec![ExactCurve2D::try_from(curve)?.offset(distance)?]
            }
            Self::Trim { curve, from, to } => {
                vec![ExactCurve2D::try_from(curve)?.trim(from, to)?]
            }
            Self::Join { curves, closed } => {
                let inputs = curves
                    .into_iter()
                    .map(ExactCurve2D::try_from)
                    .collect::<Result<Vec<_>, _>>()?;
                join_exact_curves_2d(&inputs, closed)?
            }
        };
        result.iter().map(ExactCurve2D::to_pcurve).collect()
    }
}

const MAX_BREP_BATCH_BYTES: usize = 64 * 1024 * 1024;

/// Validate the transport envelope before allocating any model geometry.
pub(super) fn decode_brep_batch(
    archives: Vec<String>,
    max_count: usize,
) -> Result<Vec<BrepBodyV2>, BrepV2Error> {
    let invalid = |reason: &str| BrepV2Error::InvalidParameter {
        field: "batch",
        reason: reason.into(),
    };
    if archives.is_empty() || archives.len() > max_count {
        return Err(invalid(
            "batch has no bodies or exceeds the document body limit",
        ));
    }
    archives.iter().try_fold(0usize, |n, a| {
        n.checked_add(a.len())
            .filter(|&v| v <= MAX_BREP_BATCH_BYTES)
            .ok_or_else(|| invalid("batch archives exceed 64 MiB"))
    })?;
    archives
        .into_iter()
        .map(|a| super::migrate::decode_v2_json(&a))
        .collect()
}

// The owned Rust command and its JSON transport share this limit.
pub(super) const MAX_NATIVE_DOCUMENT_BYTES: usize = 64 * 1024 * 1024;

fn read_native_document_bytes<'de, D>(d: D) -> Result<Vec<u8>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct BoundedBytes;
    impl<'de> serde::de::Visitor<'de> for BoundedBytes {
        type Value = Vec<u8>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an array of native document bytes, at most 64 MiB")
        }

        fn visit_seq<A>(self, mut a: A) -> Result<Vec<u8>, A::Error>
        where
            A: serde::de::SeqAccess<'de>,
        {
            use serde::de::Error;
            if a.size_hint().is_some_and(|n| n > MAX_NATIVE_DOCUMENT_BYTES) {
                return Err(A::Error::custom("native document exceeds 64 MiB"));
            }
            let mut bytes = Vec::with_capacity(a.size_hint().unwrap_or(0).min(65536));
            while let Some(byte) = a.next_element::<u8>()? {
                if bytes.len() == MAX_NATIVE_DOCUMENT_BYTES {
                    return Err(A::Error::custom("native document exceeds 64 MiB"));
                }
                bytes.push(byte);
            }
            Ok(bytes)
        }
    }
    d.deserialize_seq(BoundedBytes)
}

#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum KernelPushPullModeV2{Extrude,Extend}

fn default_true() -> bool { true }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SubobjectTargetV2 {
    Face { body: EntityIdV2, face: FaceId },
    Edge { body: EntityIdV2, edge: EdgeId },
    Vertex { body: EntityIdV2, vertex: super::VertexId },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum KernelCommandV2 {
    ReplaceExact { edit: super::session::ExactReplacementV2 },
    EdgeSrf {
        id: BodyId,
        #[serde(deserialize_with = "super::session::read_edge_boundaries")]
        boundaries: Vec<EntityIdV2>,
    },
    EraseInsert { target: FaceTargetV2 },
    RemoveFaces { targets: Vec<FaceTargetV2> },
    HealEdge { target: EdgeTargetV2 },
    MergeAllCoplanarFaces {
        #[serde(deserialize_with = "super::session::read_merge_targets")]
        targets: Vec<EntityIdV2>,
    },
    /// Section selected native bodies by one world-space plane, preserving the inputs.
    SectionBodies {
        #[serde(deserialize_with = "super::session::read_architect_targets")]
        sources: Vec<EntityIdV2>,
        world_plane: KernelLocalPlaneV2,
        output_prefix: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<super::session_document::DocumentIdV2>,
    },
    DivideCurve {
        #[serde(deserialize_with = "super::session::read_architect_targets")]
        sources: Vec<EntityIdV2>,
        output_prefix: String,
        division: super::session::ArchitectDivisionV2,
        #[serde(default = "default_true")]
        mark_ends: bool,
    },
    ExtraCurveOp {
        op: super::extra_curve_ops::ExtraCurveOpV2,
        output_prefix: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object_ids: Option<Vec<super::session_document::DocumentIdV2>>,
    },
    ExtraSurfaceOp {
        op: super::extra_surface_ops::ExtraSurfaceOpV2,
        output_prefix: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object_ids: Option<Vec<super::session_document::DocumentIdV2>>,
    },
    ExtraSubdOp {
        op: super::extra_subd_ops::ExtraSubdOpV2,
        output_prefix: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object_ids: Option<Vec<super::session_document::DocumentIdV2>>,
    },
    ControlEdit { edits: Vec<super::control_edit_types::ControlEditV2> },
    Point {
        id: EntityIdV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::point")]
        point: Vec3,
    },
    PointBatch {
        #[serde(deserialize_with = "super::session::session_batch_types::read_batch_points")]
        points: Vec<super::session::session_batch_types::KernelPointV2>,
    },
    Box {
        id: BodyId,
        placement: RigidPlacement,
        width: f64,
        depth: f64,
        height: f64,
    },
    /// Axis-aligned native box with explicit integer-millimetre input.
    BoxMm {
        id: BodyId,
        origin_mm: [i64; 3],
        size_mm: [i64; 3],
    },
    /// Axis-aligned native box from shared definition-local integer-mm bounds.
    /// Does not recode existing geometry or round a supplied metre coordinate.
    BoxBoundsMm {
        id: BodyId,
        min_mm: [i64; 3],
        max_mm: [i64; 3],
    },
    /// Closed prism from one simple cardinal local XY outline along local +Z.
    ExtrudeOrthogonalPrismMm {
        id: BodyId,
        origin_mm: [i64; 3],
        #[serde(deserialize_with = "super::architectural_mm::read_outline")]
        outline_mm: Vec<[i64; 2]>,
        height_mm: i64,
    },
    Cylinder {
        id: BodyId,
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    Sphere {
        id: BodyId,
        placement: RigidPlacement,
        radius: f64,
    },
    Cone {
        id: BodyId,
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    Torus {
        id: BodyId,
        placement: RigidPlacement,
        major_radius: f64,
        minor_radius: f64,
    },
    Tube {
        id: BodyId,
        placement: RigidPlacement,
        outer_radius: f64,
        inner_radius: f64,
        height: f64,
    },
    TruncatedCone {
        id: BodyId,
        placement: RigidPlacement,
        bottom_radius: f64,
        top_radius: f64,
        height: f64,
    },
    Pyramid {
        id: BodyId,
        placement: RigidPlacement,
        sides: u32,
        radius: f64,
        height: f64,
        top_radius: f64,
    },
    Ellipsoid {
        id: BodyId,
        placement: RigidPlacement,
        radius_x: f64,
        radius_y: f64,
        radius_z: f64,
    },
    Paraboloid {
        id: BodyId,
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    PipeEntity {
        id: BodyId,
        rail: EntityIdV2,
        radius_start: f64,
        radius_end: f64,
        #[serde(default)]
        cap: super::extra_primitives::PipeCapV2,
    },
    /// Open exact surface around an authored body-local axis; radians are signed.
    Revolve {
        id: BodyId,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve3")]
        profile: Curve3D,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::point")]
        local_axis_origin: Vec3,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::point")]
        local_axis_direction: Vec3,
        radians: f64,
    },
    /// Open rotation-minimizing sweep; profile is supplied at the rail start.
    /// Rail radii, angles and all profile control points remain body-local.
    Sweep1 {
        id: BodyId,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve3")]
        rail: Curve3D,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve3")]
        profile: Curve3D,
    },
    /// Open two-rail skin; section must meet the two local rail starts in order.
    Sweep2 {
        id: BodyId,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve3")]
        rail1: Curve3D,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve3")]
        rail2: Curve3D,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve3")]
        section: Curve3D,
    },
    /// Exact homothetic rounded rectangular solid (two positive-scale stations).
    RoundedRectangleLoft {
        id: BodyId,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        half_width: f64,
        half_depth: f64,
        radius: f64,
        height: f64,
        top_scale: f64,
    },
    /// Exact closed tapered quarter-annular band with a positive homothety.
    RoundedCornerBandLoft {
        id: BodyId,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        center: [f64;2],
        outer_radius: f64,
        inner_radius: f64,
        height: f64,
        top_scale: f64,
        quadrant: u8,
    },
    /// Exact closed rational section sweep of a strictly convex CCW polygon.
    SectionSweep {
        id: BodyId,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve_points")]
        profile: Vec<Vec3>,
        height: f64,
        tan_half_angle: f64,
    },
    /// Capped paired extrusion of a live, exact closed conic profile.
    ExtrudeCenteredCurve {
        id: BodyId,
        source: EntityIdV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::point")]
        direction: Vec3,
        distance: f64,
    },
    ExtrudeProfileOptions {
        id:BodyId,
        profile:super::sweep_extrude::PlanarProfile,
        direction:Vec3,
        distance:f64,
        both_sides:bool,
    },
    /// Author a straight-edge planar profile to a second source-defined plane;
    /// parallel rays use model-tolerance construction, not exact SplitPlane edits.
    ExtrudeProfileToPlane {
        id: BodyId,
        profile: super::sweep_extrude::PlanarProfile,
        direction: Vec3,
        target_points: [Vec3;3],
    },
    ExtrudeProfileToBoundary {
        id:BodyId,
        profile:super::sweep_extrude::PlanarProfile,
        direction:Vec3,
        target:FaceTargetV2,
    },
    SuperLineSplit {
        id:EntityIdV2,start:Vec3,end:Vec3,
        #[serde(default,skip_serializing_if="Option::is_none")]
        layer:Option<super::session_document::DocumentIdV2>,
        #[serde(default,skip_serializing_if="Option::is_none")]
        object_id:Option<super::session_document::DocumentIdV2>,
    },
    SuperLineProject {
        id:EntityIdV2,start:Vec3,end:Vec3,direction:Vec3,
        #[serde(default)]
        split:bool,
        #[serde(default,skip_serializing_if="Option::is_none")]
        layer:Option<super::session_document::DocumentIdV2>,
        #[serde(default,skip_serializing_if="Option::is_none")]
        object_id:Option<super::session_document::DocumentIdV2>,
    },
    SuperLineTrace {
        id:EntityIdV2,start:Vec3,end:Vec3,project:bool,
        #[serde(default,skip_serializing_if="Option::is_none")]
        layer:Option<super::session_document::DocumentIdV2>,
        #[serde(default,skip_serializing_if="Option::is_none")]
        object_id:Option<super::session_document::DocumentIdV2>,
    },
    SuperLineRing {
        id:EntityIdV2,point:Vec3,
        #[serde(default,skip_serializing_if="Option::is_none")]
        layer:Option<super::session_document::DocumentIdV2>,
        #[serde(default,skip_serializing_if="Option::is_none")]
        object_id:Option<super::session_document::DocumentIdV2>,
    },
    ResizeSuperLine {
        previous: EntityIdV2, id: EntityIdV2, start: Vec3, end: Vec3,
        #[serde(default, skip_serializing_if="Option::is_none")]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default, skip_serializing_if="Option::is_none")]
        object_id: Option<super::session_document::DocumentIdV2>,
    },
    SuperLine {
        id: EntityIdV2, start: Vec3, end: Vec3,
        #[serde(default, skip_serializing_if="Option::is_none")]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default, skip_serializing_if="Option::is_none")]
        object_id: Option<super::session_document::DocumentIdV2>,
    },
    Line {
        id: EntityIdV2,
        start: Vec3,
        end: Vec3,
    },
    /// Authored straight segments encoded as one exact degree-one curve.
    Polyline {
        id: EntityIdV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::curve_points")]
        points: Vec<Vec3>,
        closed: bool,
    },
    /// Rectangle from the local datum along its +X and +Y axes.
    Rectangle {
        id: EntityIdV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        width: f64,
        height: f64,
    },
    Circle {
        id: EntityIdV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
    },
    Arc {
        id: EntityIdV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::parameter_range")]
        angles: super::ParameterRange,
    },
    /// Authored rational basis; controls are [x,y,z,weight].
    NurbsCurve {
        id: EntityIdV2,
        degree: usize,
        knots: Vec<f64>,
        controls: Vec<[f64; 4]>,
        closed: bool,
    },
    /// Explicit analytic profile and loft descriptors for independent native
    /// preview/creation, also accepted by the authored-layer transaction.
    PlanarSrf {
        id: BodyId,
        #[serde(deserialize_with = "super::session::session_document::named_profile")]
        profile: super::session::session_document::AuthoredProfileV2,
    },
    ExtrudeProfile {
        id: BodyId,
        #[serde(deserialize_with = "super::session::session_document::named_profile")]
        profile: super::session::session_document::AuthoredProfileV2,
        #[serde(deserialize_with = "super::migrate::strict_stream_v2::point")]
        displacement: Vec3,
    },
    LoftSections {
        id: BodyId,
        #[serde(deserialize_with = "super::session::session_document::loft_sections")]
        sections: Vec<super::session::session_document::AuthoredLoftSectionV2>,
    },
    /// Use the strict V2 decoder, never a legacy or permissive serde path.
    ImportBrep {
        archive: String,
    },
    /// Ordered native-import handoff. The session validates every body before
    /// publishing one revision; partial imports are never visible.
    ImportBrepBatch {
        archives: Vec<String>,
    },
    ImportStep {
        text: String,
    },
    /// An ordered all-or-nothing transaction of exact planar curve operations.
    CurveEdit {
        #[serde(deserialize_with = "super::session::read_curve_edits")]
        edits: Vec<KernelCurveEditV2>,
    },
    /// Atomically admits native geometry and its document structure.
    #[serde(rename = "import_3dm_document")]
    Import3dmDocument {
        #[serde(deserialize_with = "read_native_document_bytes")]
        bytes: Vec<u8>,
    },
    /// An independently parsed native exchange document, installed atomically.
    ImportExchangeDocument {
        graph: super::session_document::DocumentGraphV2,
        entities: Vec<KernelEntityV2>,
    },
    /// Atomic mixed model geometry and linked occurrence selection.
    RemoveBatch {
        #[serde(deserialize_with="super::session::session_batch_types::read_batch_targets")]
        targets: Vec<super::session::session_batch_types::BatchTargetV2>,
    },
    TransformBatch {
        #[serde(deserialize_with="super::session::session_batch_types::read_batch_targets")]
        targets: Vec<super::session::session_batch_types::BatchTargetV2>,
        transform: super::session::session_batch_types::BatchTransformV2,
    },
    CopyBatch {
        #[serde(deserialize_with="super::session::session_batch_types::read_batch_copies")]
        copies: Vec<super::session::session_batch_types::BatchCopyV2>,
        transform: Option<super::session::session_batch_types::BatchTransformV2>,
    },
    /// Translate selected native profiles/trimmed faces into independent
    /// analytic outputs, retaining sources in one atomic history event.
    ExtrudeSourcesBatch {
        #[serde(deserialize_with="super::session::session_batch_types::read_extrude_sources")]
        sources:Vec<super::session::session_batch_types::ExtrudeSourceOutputV2>,
        #[serde(deserialize_with="super::migrate::strict_stream_v2::point")]
        world_displacement:Vec3,
        #[serde(deserialize_with="super::session::session_batch_types::required_optional")]
        layer:Option<super::session_document::DocumentIdV2>,
    },
    /// Extract a B-Rep face or edge into a standalone open sheet or curve
    /// without modifying the source body (used by Alt-drag / sub-object Copy).
    ExtractSubobject {
        source: SubobjectTargetV2,
        output_id: EntityIdV2,
        #[serde(default)]
        world_displacement: Vec3,
        #[serde(default)]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default)]
        object_id: Option<super::session_document::DocumentIdV2>,
    },
    /// Extract an exact native face, edge, or vertex and apply the requested
    /// transform before publishing the independent copy as one edit.
    CopyTransformSubobject {
        source: SubobjectTargetV2,
        output_id: EntityIdV2,
        transform: super::session::session_batch_types::BatchTransformV2,
        #[serde(default)]
        layer: Option<super::session_document::DocumentIdV2>,
        #[serde(default)]
        object_id: Option<super::session_document::DocumentIdV2>,
    },
    /// Move, rotate, or scale a planar face or straight edge inside a closed
    /// planar B-Rep, rebuilding adjacent geometry atomically.
    MovePencilJoint { target: SubobjectTargetV2, world_displacement: Vec3 },
    TransformSubobject {
        target: SubobjectTargetV2,
        transform: super::session::session_batch_types::BatchTransformV2,
    },
    /// Transform multiple vertices, straight edges, or planar faces across one
    /// or more closed planar B-Reps in a single atomic Undo step.
    TransformSubobjects {
        targets: Vec<SubobjectTargetV2>,
        transform: super::session::session_batch_types::BatchTransformV2,
    },
    ArrayBatch {
        #[serde(deserialize_with="super::session::session_batch_types::read_batch_targets")]
        targets: Vec<super::session::session_batch_types::BatchTargetV2>,
        pattern: super::session::session_batch_types::BatchArrayPatternV2,
        #[serde(deserialize_with="super::session::session_batch_types::read_batch_outputs")]
        outputs: Vec<super::session::session_batch_types::BatchDestinationV2>,
    },
    /// Atomically edit authored native document structure.
    DocumentEdit {
        edit: super::session_document::DocumentEditV2,
    },
    Remove {
        entity: EntityIdV2,
    },
    SetPlacement {
        entity: EntityIdV2,
        placement: RigidPlacement,
    },
    Move {
        body: BodyId,
        world_displacement: Vec3,
    },
    /// Certified grid-only rigid translation; keeps all body-local B-Rep records.
    MoveMm {
        body: BodyId,
        world_displacement_mm: [i64; 3],
    },
    Rotate {
        body: BodyId,
        world_pivot: Vec3,
        world_axis: Vec3,
        radians: f64,
    },
    #[serde(rename = "scale_1d")]
    Scale1d {
        body: BodyId,
        local_pivot: Vec3,
        axis: KernelTransformAxisV2,
        factor: f64,
    },
    #[serde(rename = "scale_2d")]
    Scale2d {
        body: BodyId,
        local_pivot: Vec3,
        axes: [KernelTransformAxisV2; 2],
        factors: [f64; 2],
    },
    #[serde(rename = "scale_3d")]
    Scale3d {
        body: BodyId,
        local_pivot: Vec3,
        factors: Vec3,
    },
    Orient2Pt {body:BodyId,source:[Vec3;2],target:[Vec3;2],normal:Vec3},
    Orient3Pt {body:BodyId,source:[Vec3;3],target:[Vec3;3]},
    Scale1dReference{body:BodyId,local_pivot:Vec3,axis:KernelTransformAxisV2,reference_length:f64,target_length:f64},
    Scale2dReference{body:BodyId,local_pivot:Vec3,axes:[KernelTransformAxisV2;2],reference_length:f64,target_length:f64},
    Mirror3Pt{body:BodyId,local_plane:[Vec3;3]},
    Mirror {
        body: BodyId,
        local_axis: KernelTransformAxisV2,
        local_plane_coordinate: f64,
    },
    Copy {
        body: BodyId,
        new_body: BodyId,
    },
    /// Atomic exact copies at successive nonzero world-step distances.
    ArrayLinear {
        body:BodyId,
        #[serde(deserialize_with="read_array_ids")]
        new_bodies:Vec<BodyId>,
        #[serde(deserialize_with="super::migrate::strict_stream_v2::point")]
        world_step:Vec3,
    },
    /// Bounded exact cardinal polar array; the step is signed quarter turns.
    ArrayPolar {
        body:BodyId,
        #[serde(deserialize_with="read_array_ids")]
        new_bodies:Vec<BodyId>,
        #[serde(deserialize_with="super::migrate::strict_stream_v2::point")]
        world_pivot:Vec3,
        #[serde(deserialize_with="super::migrate::strict_stream_v2::point")]
        world_axis:Vec3,
        quarter_turn_step:i32,
    },
    /// Equally spaced copies on an authored exact straight rail.
    ArrayCrv {
        body:BodyId,
        #[serde(deserialize_with="read_array_ids")]
        new_bodies:Vec<BodyId>,
        rail:EntityIdV2,
    },
    OffsetFace {
        target: FaceTargetV2,
        signed_distance: f64,
    },
    /// Exact internal rectangle, explicitly split as a durable owned face.
    PartitionFaceRect {
        target:FaceTargetV2,
        min_uv:[f64;2],
        max_uv:[f64;2],
        new_face:FaceId,
    },
    /// Exact Split=Yes inset on an unholed rectangular planar face.
    InsetFace {
        target:FaceTargetV2,
        distance:f64,
        new_face:FaceId,
    },
    PushPull {
        target: FaceTargetV2,
        signed_distance: f64,
    },
    /// Distinguish partition extrusion from support-driven extension.
    PushPullWithMode {
        target:FaceTargetV2,
        signed_distance:f64,
        mode:KernelPushPullModeV2,
    },
    MoveEdge {
        target: EdgeTargetV2,
        local_displacement: Vec3,
    },
    Cap {
        target: EdgeTargetV2,
        new_face: FaceId,
    },
    /// Round a selected analytic edge. Radius is in model metres; the caller
    /// supplies a fresh face ID; Redo restores exactly that ID.
    FilletEdge {
        target: EdgeTargetV2,
        radius: f64,
        new_face: FaceId,
    },
    /// All supplied original edges, across one or more bodies, form one
    /// native edit. No intermediate body replacement is published.
    FilletEdges { members: Vec<FilletEdgeMemberV2> },
    /// Ordered durable edge IDs of one connected rolling-radius chain.
    FilletEdgeChain {
        body: BodyId,
        edges: Vec<EdgeId>,
        radius: f64,
        new_face: FaceId,
    },
    /// Exact affine radius in normal sections of a certified straight edge.
    /// Endpoint radii follow the master edge, not a coedge traversal.
    VariableFilletEdge {
        target: EdgeTargetV2,
        start_radius: f64,
        end_radius: f64,
        new_face: FaceId,
    },
    /// Equal setback in metres on the two incident faces, not bevel width.
    ChamferEdge {
        target: EdgeTargetV2,
        distance: f64,
        new_face: FaceId,
    },
    /// Equal-setback bevels of multiple original native edges.
    ChamferEdges { members: Vec<ChamferEdgeMemberV2> },
    /// Atomic three-rail chamfer based on original selected supports.
    ChamferEdgeStar {body:BodyId,members:Vec<super::fillet::edge_chamfer::ChamferStarMemberV2>,#[serde(default)] corner_face:Option<FaceId>},
    /// Inward shell thickness in metres. The face list, when supplied, names
    /// openings on this body, not faces of a second cutter solid.
    ShellSolid {
        body: BodyId,
        inward_thickness: f64,
        boundary: ShellBoundaryV2,
    },
    /// Multiple original closed bodies, each with its independently selected
    /// opening set or sealed cavity, committed as one native edit.
    ShellSolids { members: Vec<ShellSolidMemberV2> },
    /// All selected faces contribute to one staged shelling operation.
    ShellWithOpenings {
        body: BodyId,
        opening_faces: Vec<FaceId>,
        inward_thickness: f64,
    },
    /// Closed shell between two independently offset planar support sets.
    ShellBetween {
        body: BodyId,
        void_shell: super::ShellId,
        inward: f64,
        outward: f64,
    },
    /// Per-face distances are in model metres; every support must be named.
    ShellSupportOffsets {
        body: BodyId,
        void_shell: super::ShellId,
        supports: Vec<super::fillet::shell_offset::ShellSupportDistancesV2>,
    },
    /// Per-face inner/outer offsets with certified stationary opening supports.
    ShellSupportOffsetsWithOpenings {
        body: BodyId,
        opening_faces: Vec<FaceId>,
        supports: Vec<super::fillet::shell_offset::ShellSupportDistancesV2>,
    },
    /// Positive distances grow the solid; negative distances shrink it.
    OffsetSolid {
        body: BodyId,
        signed_distance: f64,
    },
    /// Whole-solid signed offsets across several selected original bodies.
    OffsetSolids { members: Vec<OffsetSolidMemberV2> },
    /// Cap all native planar holes on each selected open shell in one edit.
    CapSolids { members: Vec<CapSolidMemberV2> },
    /// Consume the two operands and replace them with the certified result set.
    /// Strictly disjoint union is a no-op; an empty intersection removes both.
    Boolean {
        operation: super::boolean::ops::BooleanOpV2,
        left: BodyId,
        right: BodyId,
    },
    /// Ordered native Boolean. Difference cuts the first stock with later operands.
    BooleanMany {
        operation: super::boolean::ops::BooleanOpV2,
        #[serde(deserialize_with = "read_boolean_operands")]
        operands: Vec<BodyId>,
    },
    /// Two explicit ordered sets, selected in consecutive command stages.
    /// Difference/Intersection consume tools; Split preserves the cutters.
    BooleanSets {
        operation: BooleanSetOpV2,
        #[serde(deserialize_with = "read_boolean_set")]
        targets: Vec<BodyId>,
        #[serde(deserialize_with = "read_boolean_set")]
        tools: Vec<BodyId>,
    },
    /// Split two certified open sheets in their common frame. The result
    /// slots are [NURBS, plane] × [low, high] in each source chart.
    SplitMixedSurfaces {
        patch: FaceTargetV2,
        plane: FaceTargetV2,
        outputs: [[BodyId; 2]; 2],
    },
    /// Split certified closed heightfield material by a finite planar sheet.
    /// The source solid is replaced atomically; the cutter remains unchanged.
    SplitHeightfieldByPlane {
        roof: FaceTargetV2,
        cutter: FaceTargetV2,
        outputs: [BodyId; 2],
    },
    /// Cut a straight convex opening across two opposing planar wall faces.
    /// Profile vertices use the entry face's authored local metres.
    CutPlanarWallOpening {
        body: BodyId,
        entry_face: FaceId,
        exit_face: FaceId,
        profile: Vec<[f64; 2]>,
        new_outer_rim: super::LoopId,
    },
    /// Move an existing, certified straight wall opening in entry-chart metres.
    /// The wall, both rims, the jambs and all other topology retain their IDs.
    MovePlanarWallOpening {
        body: BodyId,
        entry_face: FaceId,
        exit_face: FaceId,
        outer_rim: super::LoopId,
        displacement: [f64; 2],
    },
    /// Cut in an explicit whole-millimetre entry chart. Only certified
    /// cardinal planar/line solids with a reversible millimetre grid admit it.
    CutPlanarWallOpeningMm {
        body: BodyId,
        entry_face: FaceId,
        exit_face: FaceId,
        profile_mm: Vec<[i64; 2]>,
        new_outer_rim: super::LoopId,
    },
    /// One native edit of multiple separated apertures across a shared
    /// opposed pair of signed-cardinal body-local planar supports.
    CutPlanarWallOpeningsMm {
        body: BodyId,
        entry_face: FaceId,
        exit_face: FaceId,
        #[serde(deserialize_with = "super::fillet::planar_wall_opening::read_opening_rows")]
        openings: Vec<super::fillet::planar_wall_opening::PlanarWallOpeningMmV2>,
    },
    /// Move a whole-millimetre planar opening in its entry chart without
    /// treating an approximately on-grid metre coordinate as an exact one.
    MovePlanarWallOpeningMm {
        body: BodyId,
        entry_face: FaceId,
        exit_face: FaceId,
        outer_rim: super::LoopId,
        displacement_mm: [i64; 2],
    },
    /// Split a bounded solid by a second solid. The cutter is retained;
    /// the outside piece keeps `body`, the inside piece uses a fresh ID.
    SplitSolid {
        body: BodyId,
        cutter: BodyId,
        inside_body: BodyId,
    },
    /// Cut a bounded radial opening between coincident-axis curved faces.
    /// Angles are radians in the outer face chart. The sweep interval is
    /// normalized from 0 to 1, independent of the body's rigid placement.
    CutOpening {
        body: BodyId,
        outer_face: FaceId,
        inner_face: FaceId,
        angle_range: super::ParameterRange,
        sweep_range: super::ParameterRange,
    },
    SplitPlane {
        body: BodyId,
        local_plane: KernelLocalPlaneV2,
        negative_body: BodyId,
        positive_body: BodyId,
        section_face: FaceId,
    },
    ExportStep {
        entity: EntityIdV2,
        schema: KernelStepSchemaV2,
    },
    MassProperties {
        entity: EntityIdV2,
    },
    PlanarQuery {
        query: KernelPlanarQueryV2,
    },
    Distance {
        start: Vec3,
        end: Vec3,
    },
    // Empty struct forms still serialize as {"type":"undo"}/{"type":"redo"}.
    // Unlike unit variants, serde checks for unknown fields on these inputs.
    Undo {},
    Redo {},
    Preview {
        owner: String,
        base_revision: u64,
        edit: std::boxed::Box<KernelCommandV2>,
    },
    CommitPreview {
        lease: PreviewLeaseV2,
    },
    CancelPreview {
        lease: PreviewLeaseV2,
    },
}

impl Serialize for KernelCommandV2 {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        KernelCommandV2::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for KernelCommandV2 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::{value::MapAccessDeserializer, MapAccess, Visitor};
        struct NamedCommand;
        impl<'de> Visitor<'de> for NamedCommand {
            type Value = KernelCommandV2;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a named kernel command object")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                KernelCommandV2::deserialize(MapAccessDeserializer::new(map))
            }
        }

        // Internally tagged enums accept arrays in some serde formats. Exact
        // session commands use named records, including nested Preview.edit.
        deserializer.deserialize_map(NamedCommand)
    }
}

fn read_boolean_set<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<BodyId>, D::Error> { read_bounded_boolean_operands(d, 1) }

fn read_boolean_operands<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<BodyId>, D::Error> {
    read_bounded_boolean_operands(d, 2)
}

fn read_bounded_boolean_operands<'de, D: serde::Deserializer<'de>>(d: D, minimum: usize) -> Result<Vec<BodyId>, D::Error> {
    struct Operands(usize);
    impl<'de> serde::de::Visitor<'de> for Operands {
        type Value = Vec<BodyId>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{} through {} ordered body IDs", self.0, BooleanSetOpV2::Split.operand_limit())
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut ids = Vec::new();
            while ids.len() < BooleanSetOpV2::Split.operand_limit() {
                match seq.next_element()? {
                    Some(id) => ids.push(id),
                    None => return if ids.len() >= self.0 { Ok(ids) } else {
                        Err(serde::de::Error::custom("too few Boolean operands"))
                    },
                }
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("boolean_many operand limit"));
            }
            Ok(ids)
        }
    }
    d.deserialize_seq(Operands(minimum))
}

fn read_array_ids<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<BodyId>,D::Error>{
    struct Ids;
    impl<'de> serde::de::Visitor<'de> for Ids{
        type Value=Vec<BodyId>;
        fn expecting(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("at most 256 explicit new body IDs")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut a:A)->Result<Self::Value,A::Error>{
            if a.size_hint().is_some_and(|n|n>256){return Err(serde::de::Error::custom("array ID limit"));}
            let mut out=Vec::new();
            while out.len()<256 {match a.next_element()?{Some(id)=>out.push(id),None=>return Ok(out)}}
            if a.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("array ID limit"));}
            Ok(out)
        }
    }
    d.deserialize_seq(Ids)
}

impl KernelCommandV2 {
    /// Whether this command directly edits the document or its history.
    /// This does not promise a change: an operation may be a no-op.
    ///
    /// Preview controls are not standalone journal entries. On commit, the
    /// session adapter records the original staged command instead.
    pub fn is_mutating(&self) -> bool {
        use KernelCommandV2::*;
        match self {
            ReplaceExact { .. } | EdgeSrf { .. } | EraseInsert { .. } | RemoveFaces { .. } | HealEdge { .. } | MergeAllCoplanarFaces { .. } | DivideCurve { .. } | SectionBodies { .. } | ExtraCurveOp { .. } | ExtraSurfaceOp { .. } | ExtraSubdOp { .. } | ControlEdit { .. } | Point { .. } | PointBatch { .. } | Box { .. } | BoxMm { .. } | BoxBoundsMm { .. } | ExtrudeOrthogonalPrismMm { .. } | Cylinder { .. } | Sphere { .. } | Cone { .. } | Torus { .. } | Tube { .. } | TruncatedCone { .. } | Pyramid { .. } | Ellipsoid { .. } | Paraboloid { .. } | PipeEntity { .. } | Line { .. } | SuperLineSplit { .. } | SuperLineProject { .. } | SuperLineTrace { .. } | SuperLineRing { .. } | SuperLine { .. } | ResizeSuperLine { .. }
            | Revolve { .. } | Sweep1 { .. } | Sweep2 { .. } | SectionSweep { .. } | RoundedRectangleLoft { .. } | RoundedCornerBandLoft { .. } | ExtrudeCenteredCurve { .. } | ExtrudeProfileOptions { .. } | ExtrudeProfileToBoundary { .. } | ExtrudeProfileToPlane { .. }
            | Polyline { .. } | Rectangle { .. } | Circle { .. } | Arc { .. } | NurbsCurve { .. }
            | PlanarSrf { .. } | ExtrudeProfile { .. } | LoftSections { .. }
            | ImportBrep { .. } | ImportBrepBatch { .. } | ImportStep { .. } | Import3dmDocument { .. } | ImportExchangeDocument { .. } | CurveEdit { .. } | DocumentEdit { .. }
            | RemoveBatch { .. } | TransformBatch { .. } | CopyBatch { .. } | ArrayBatch { .. } | ExtrudeSourcesBatch { .. }
            | ExtractSubobject { .. } | CopyTransformSubobject { .. } | MovePencilJoint { .. } | TransformSubobject { .. } | TransformSubobjects { .. }
            | Remove { .. } | SetPlacement { .. } | Move { .. } | MoveMm { .. } | Rotate { .. }
            | Scale1d { .. } | Scale2d { .. } | Scale3d { .. } | Mirror { .. } | Orient2Pt { .. } | Orient3Pt { .. } | Scale1dReference { .. } | Scale2dReference { .. } | Mirror3Pt { .. }
            | Copy { .. } | ArrayLinear { .. } | ArrayPolar { .. } | ArrayCrv { .. } | OffsetFace { .. } | PartitionFaceRect { .. } | InsetFace { .. } | PushPull { .. } | PushPullWithMode { .. } | MoveEdge { .. }
            | Cap { .. } | CapSolids { .. } | Boolean { .. } | BooleanMany { .. } | BooleanSets { .. } | SplitSolid { .. } | CutOpening { .. } | CutPlanarWallOpening { .. } | MovePlanarWallOpening { .. } | CutPlanarWallOpeningMm { .. } | CutPlanarWallOpeningsMm { .. } | MovePlanarWallOpeningMm { .. }
            | SplitMixedSurfaces { .. } | SplitHeightfieldByPlane { .. }
            | FilletEdge { .. } | FilletEdges { .. } | FilletEdgeChain { .. } | VariableFilletEdge { .. } | ChamferEdge { .. } | ChamferEdges { .. } | ChamferEdgeStar { .. }
            | ShellSolid { .. } | ShellSolids { .. } | ShellWithOpenings { .. } | ShellBetween { .. }
            | ShellSupportOffsets { .. } | ShellSupportOffsetsWithOpenings { .. } | OffsetSolid { .. } | OffsetSolids { .. }
            | SplitPlane { .. } | Undo {} | Redo {} => true,
            Preview { .. } | CommitPreview { .. } | CancelPreview { .. }
            | ExportStep { .. } | MassProperties { .. } | PlanarQuery { .. }
            | Distance { .. } => false,
        }
    }
}

#[cfg(test)]
mod command_mutation_tests {
    use super::KernelCommandV2;
    use serde_json::json;

    #[test]
    fn wave_a_native_document_wire_is_named_bounded_typed_and_mutating() {
        let wire = json!({"type":"import_3dm_document","bytes":[0,42,255]});
        let command: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
        assert!(command.is_mutating());
        assert_eq!(serde_json::to_value(command).unwrap(), wire);
        for malformed in [
            json!({"type":"import_3dm_document","bytes":[256]}),
            json!({"type":"import_3dm_document","bytes":[-1]}),
            json!({"type":"import_3dm_document","bytes":"not a byte list"}),
            json!({"type":"import_3dm_document","bytes":[],"format":"unknown"}),
            json!({"type":"import_3dm_document"}),
        ] {
            assert!(serde_json::from_value::<KernelCommandV2>(malformed).is_err());
        }
        assert!(serde_json::from_str::<KernelCommandV2>(
            r#"{"type":"import_3dm_document","bytes":[0],"bytes":[1]}"#,
        ).is_err());
    }

    #[test]
    fn wave_b_commands_round_trip_as_named_mutations_and_reject_unknown_fields() {
        let edges = json!({"body":"host", "edge":"rail"});
        let patch = json!({"body":"roof", "face":"upper"});
        let plane = json!({"body":"cutter", "face":"plane"});
        for mut wire in [
            json!({"type":"fillet_edge_chain","body":"host","edges":["a","b"],"radius":0.5,"new_face":"round"}),
            json!({"type":"variable_fillet_edge","target":edges,"start_radius":0.5,"end_radius":1.0,"new_face":"round"}),
            json!({"type":"shell_with_openings","body":"host","opening_faces":["top","side"],"inward_thickness":0.25}),
            json!({"type":"shell_between","body":"host","void_shell":"cavity","inward":0.25,"outward":0.5}),
            json!({"type":"shell_support_offsets","body":"host","void_shell":"cavity","supports":[{"face":"top","inward":0.25,"outward":0.5}]}),
            json!({"type":"shell_support_offsets_with_openings","body":"host","opening_faces":["top","bottom"],"supports":[{"face":"top","inward":0.0,"outward":0.0}]}),
            json!({"type":"split_mixed_surfaces","patch":patch,"plane":plane,"outputs":[["a","b"],["c","d"]]}),
            json!({"type":"split_heightfield_by_plane","roof":patch,"cutter":plane,"outputs":["a","b"]}),
        ] {
            let encoded = serde_json::to_string(&wire).unwrap();
            let cmd: KernelCommandV2 = serde_json::from_str(&encoded).unwrap();
            assert!(cmd.is_mutating(), "{}", wire["type"]);
            assert_eq!(serde_json::to_value(&cmd).unwrap(), wire);
            wire["extra"] = json!(true);
            assert!(serde_json::from_value::<KernelCommandV2>(wire).is_err());
        }
    }

    #[test]
    fn p2b_command_mutation_policy_tracks_new_edits_but_not_queries_or_preview_leases() {
        let cases = [
            (json!({"type":"import_brep_batch","archives":[]}), true),
            (json!({"type":"boolean","operation":"difference","left":"wall","right":"tool"}), true),
            (json!({"type":"split_solid","body":"wall","cutter":"tool","inside_body":"inside"}), true),
            (json!({"type":"cut_opening","body":"wall","outer_face":"outer","inner_face":"inner",
                    "angle_range":{"min":0.3,"max":0.8},"sweep_range":{"min":0.25,"max":0.75}}), true),
            (json!({"type":"undo"}), true),
            (json!({"type":"redo"}), true),
            (json!({"type":"mass_properties","entity":"wall"}), false),
            (json!({"type":"preview","owner":"drag","base_revision":0,"edit":{"type":"undo"}}), false),
        ];
        for (wire, expected) in cases {
            let kind = wire["type"].clone();
            let command: KernelCommandV2 = serde_json::from_value(wire).unwrap();
            assert_eq!(command.is_mutating(), expected, "{kind}");
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KernelMassPropertiesV2 {
    pub area: f64,
    pub volume: f64,
    pub centroid: Vec3,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl From<measure::MassProperties> for KernelMassPropertiesV2 {
    fn from(m: measure::MassProperties) -> Self {
        Self {
            area: m.area,
            volume: m.volume,
            centroid: m.centroid,
            bounds_min: m.bounds.min,
            bounds_max: m.bounds.max,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KernelChangeV2 {
    pub upserted: Vec<EntityIdV2>,
    pub removed: Vec<EntityIdV2>,
    pub topology: TopologyEvolution,
    /// Graph metadata or definition occurrences changed. Geometry caches use
    /// the independent upserted/removed lists; old receipts omit this field.
    #[serde(default, skip_serializing_if = "is_false")]
    pub document_changed: bool,
    /// Authored object/occurrence UUIDs (not geometry handles).
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub document_upserted: Vec<super::session_document::DocumentIdV2>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub document_removed: Vec<super::session_document::DocumentIdV2>,
}

fn is_false(value: &bool) -> bool { !*value }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum KernelOutputV2 {
    Edited {
        change: KernelChangeV2,
    },
    Unchanged,
    Preview {
        lease: PreviewLeaseV2,
        change: KernelChangeV2,
    },
    PreviewCancelled,
    Step {
        text: String,
    },
    MassProperties {
        value: KernelMassPropertiesV2,
    },
    PlanarCurves {
        curves: Vec<PCurve2D>,
    },
    Distance {
        metres: f64,
    },
}

/// Direction and command family required to reconstruct an exact native edit
/// receipt from the current history slot. This is not persisted request state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelMutationReceiptKindV2 {
    TransformBatch,
    ArrayBatch,
    RemoveBatch,
    Undo,
    Redo,
}

impl KernelMutationReceiptKindV2 {
    pub fn for_command(command: &KernelCommandV2) -> Option<Self> {
        match command {
            KernelCommandV2::TransformBatch { .. } => Some(Self::TransformBatch),
            KernelCommandV2::ArrayBatch { .. } => Some(Self::ArrayBatch),
            KernelCommandV2::RemoveBatch { .. } => Some(Self::RemoveBatch),
            KernelCommandV2::Undo {} => Some(Self::Undo),
            KernelCommandV2::Redo {} => Some(Self::Redo),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KernelReplyV2 {
    /// Committed revision on command entry.
    pub base_revision: u64,
    /// Committed revision after this command.
    pub revision: u64,
    pub output: KernelOutputV2,
}
