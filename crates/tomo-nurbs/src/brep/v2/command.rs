//! Transport-neutral Wave 2 command and receipt types. All geometry in a
//! session remains analytic; no mesh can be supplied as an editable entity.
use super::{
    curve_2d::{join_exact_curves_2d, ExactCurve2D},
    measure, BodyId, BrepBodyV2, BrepV2Error, Curve3D, EdgeId, FaceId, PCurve2D, RigidPlacement,
    TopologyEvolution,
};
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

/// A sealed shell needs a fresh nested shell ID. Open-face shelling instead
/// joins the exterior and interior at the rims; there is no nested void shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ShellBoundaryV2 {
    Sealed { void_shell: super::ShellId },
    Open { opening_faces: Vec<FaceId> },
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
    Curve { id: EntityIdV2, curve: Curve3D },
}

impl KernelEntityV2 {
    pub fn id(&self) -> EntityIdV2 {
        match self {
            Self::Body { body } => EntityIdV2::from(&body.id),
            Self::Curve { id, .. } => id.clone(),
        }
    }

    pub fn body(&self) -> Option<&BrepBodyV2> {
        match self {
            Self::Body { body } => Some(body),
            Self::Curve { .. } => None,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum KernelCommandV2 {
    Box {
        id: BodyId,
        placement: RigidPlacement,
        width: f64,
        depth: f64,
        height: f64,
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
    Line {
        id: EntityIdV2,
        start: Vec3,
        end: Vec3,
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
    Mirror {
        body: BodyId,
        local_axis: KernelTransformAxisV2,
        local_plane_coordinate: f64,
    },
    Copy {
        body: BodyId,
        new_body: BodyId,
    },
    OffsetFace {
        target: FaceTargetV2,
        signed_distance: f64,
    },
    PushPull {
        target: FaceTargetV2,
        signed_distance: f64,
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
    /// Equal setback in metres on the two incident faces, not bevel width.
    ChamferEdge {
        target: EdgeTargetV2,
        distance: f64,
        new_face: FaceId,
    },
    /// Inward shell thickness in metres. The face list, when supplied, names
    /// openings on this body, not faces of a second cutter solid.
    ShellSolid {
        body: BodyId,
        inward_thickness: f64,
        boundary: ShellBoundaryV2,
    },
    /// Positive distances grow the solid; negative distances shrink it.
    OffsetSolid {
        body: BodyId,
        signed_distance: f64,
    },
    /// Consume the two operands and replace them with the certified result set.
    /// Strictly disjoint union is a no-op; an empty intersection removes both.
    Boolean {
        operation: super::boolean::ops::BooleanOpV2,
        left: BodyId,
        right: BodyId,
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

impl KernelCommandV2 {
    /// Whether this command directly edits the document or its history.
    /// This does not promise a change: an operation may be a no-op.
    ///
    /// Preview controls are not standalone journal entries. On commit, the
    /// session adapter records the original staged command instead.
    pub fn is_mutating(&self) -> bool {
        use KernelCommandV2::*;
        match self {
            Box { .. } | Cylinder { .. } | Sphere { .. } | Cone { .. } | Line { .. }
            | ImportBrep { .. } | ImportBrepBatch { .. } | ImportStep { .. }
            | Remove { .. } | SetPlacement { .. } | Move { .. } | Rotate { .. }
            | Scale1d { .. } | Scale2d { .. } | Scale3d { .. } | Mirror { .. }
            | Copy { .. } | OffsetFace { .. } | PushPull { .. } | MoveEdge { .. }
            | Cap { .. } | Boolean { .. } | SplitSolid { .. } | CutOpening { .. }
            | FilletEdge { .. } | ChamferEdge { .. } | ShellSolid { .. } | OffsetSolid { .. }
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
}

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KernelReplyV2 {
    /// Committed revision on command entry.
    pub base_revision: u64,
    /// Committed revision after this command.
    pub revision: u64,
    pub output: KernelOutputV2,
}
