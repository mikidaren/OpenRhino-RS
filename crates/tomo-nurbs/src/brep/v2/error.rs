use super::TopologyId;

/// Shared failure vocabulary for v2 operations.
#[derive(Debug, thiserror::Error)]
pub enum BrepV2Error {
    #[error("invalid parameter {field}: {reason}")]
    InvalidParameter { field: &'static str, reason: String },
    #[error("duplicate topology identifier {0:?}")]
    DuplicateId(TopologyId),
    #[error("topology reference not found: {0:?}")]
    MissingReference(TopologyId),
    #[error("invalid topology at {entity:?}: {reason}")]
    InvalidTopology { entity: TopologyId, reason: String },
    #[error("invalid geometry at {entity:?}: {reason}")]
    InvalidGeometry { entity: TopologyId, reason: String },
    #[error("unsupported geometry for {operation}: {reason}")]
    UnsupportedGeometry {
        operation: &'static str,
        reason: String,
    },
    #[error("unsupported degeneracy for {operation}: {reason}")]
    UnsupportedDegeneracy {
        operation: &'static str,
        reason: String,
    },
    #[error("unsupported interchange data: {0}")]
    UnsupportedInterchange(String),
    #[error(transparent)]
    Placement(#[from] crate::brep::placement::PlacementError),
    #[error(transparent)]
    Nurbs(#[from] crate::NurbsError),
    #[error(transparent)]
    Serialization(#[from] serde_json::Error),
}
