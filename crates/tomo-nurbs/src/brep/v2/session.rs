//! Canonical analytic scene and transactional command execution for V2.
use super::{
    command::{
        EntityIdV2, KernelChangeV2, KernelCommandV2, KernelEntityV2, KernelOutputV2, KernelReplyV2,
        KernelMutationReceiptKindV2, PreviewLeaseV2,
    },
    edit, measure, migrate, primitives, step_io, transform, validate, BodyId, BrepBodyV2,
    BrepV2Error, Curve3D, MergedTopology, PreservedTopology, RigidPlacement, SplitTopology,
    TopologyEvolution, TopologyId, TopologyRef,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use tomo_geom::Vec3;

fn checked_point(p: Vec3) -> Result<()> {
    if [p.x,p.y,p.z].into_iter().all(f64::is_finite) { Ok(()) }
    else { Err(BrepV2Error::InvalidParameter { field: "point", reason: "expected finite world coordinates".into() }.into()) }
}

fn checked_import_curve(curve: &Curve3D) -> Result<()> {
    let invalid = |reason: &str| BrepV2Error::InvalidParameter {
        field: "standalone import curve",
        reason: reason.into(),
    };
    match curve {
        Curve3D::Line { start, end } if distance(*start, *end)? > GEOMETRY_TOLERANCE => Ok(()),
        Curve3D::Line { .. } => Err(invalid("collapsed or sub-tolerance line").into()),
        Curve3D::NurbsCurve { curve } => {
            if !(1..=32).contains(&curve.degree) || curve.control_points.len() > 65_536 {
                return Err(invalid("unsupported degree or excessive control count").into());
            }
            curve.validate().map_err(|err| invalid(&err.to_string()))?;
            if !(curve.knots[curve.knots.len() - 1] - curve.knots[0]).is_finite() {
                return Err(invalid("non-finite knot span").into());
            }
            let origin = curve.control_points[0].pos;
            let mut spans_distance = false;
            for p in &curve.control_points {
                spans_distance |= distance(origin, p.pos)? > GEOMETRY_TOLERANCE;
                for coordinate in [p.pos.x, p.pos.y, p.pos.z] {
                    let weighted = coordinate * p.weight;
                    if !weighted.is_finite() || (coordinate != 0.0 && weighted == 0.0) {
                        return Err(invalid("unrepresentable homogeneous coordinate").into());
                    }
                }
            }
            if !spans_distance {
                return Err(invalid("collapsed or sub-tolerance control polygon").into());
            }
            Ok(())
        }
        Curve3D::Circle { .. } | Curve3D::Arc { .. } => {
            super::session_curve_create::validate_analytic(curve).map_err(Into::into)
        }
        _ => Err(BrepV2Error::UnsupportedGeometry {
            operation: "standalone session import",
            reason: "unsupported standalone curve kind".into(),
        }
        .into()),
    }
}

#[path = "session_bound_offset.rs"]
mod bound_offset;

#[path = "session_host_context.rs"]
pub mod host_context;
#[path = "session_history_prefix.rs"]
mod history_prefix;
pub use history_prefix::ForwardHistoryPrefixV1;
#[path = "session_component.rs"]
pub mod component;

#[path = "session_dependent_draft.rs"]
pub mod dependent_draft;

#[path = "session_exact_replace.rs"]
mod session_exact_replace;
pub use session_exact_replace::ExactReplacementV2;

#[path = "session_edge_srf.rs"]
mod session_edge_srf;
pub(crate) use session_edge_srf::read_edge_boundaries;
#[path = "session_merge_coplanar.rs"]
mod merge_coplanar;
#[path = "session_architect_curves.rs"]
mod architect_curves;
pub use architect_curves::ArchitectDivisionV2;

pub(crate) fn read_merge_targets<'de, D: serde::Deserializer<'de>>(d: D)
    -> std::result::Result<Vec<EntityIdV2>, D::Error>
{
    struct Targets;
    impl<'de> serde::de::Visitor<'de> for Targets {
        type Value = Vec<EntityIdV2>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("1 to 256 distinct body or sheet IDs")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A)
            -> std::result::Result<Self::Value, A::Error>
        {
            let mut ids = Vec::new();
            let mut seen = BTreeSet::new();
            while let Some(id) = seq.next_element::<EntityIdV2>()? {
                if ids.len() == 256 || !seen.insert(id.clone()) {
                    return Err(serde::de::Error::custom("merge target limit or duplicate"));
                }
                ids.push(id);
            }
            if ids.is_empty() {
                return Err(serde::de::Error::custom("empty merge targets"));
            }
            Ok(ids)
        }
    }
    d.deserialize_seq(Targets)
}

pub(crate) fn read_architect_targets<'de, D: serde::Deserializer<'de>>(d: D)
    -> std::result::Result<Vec<EntityIdV2>, D::Error>
{
    session_curve_edit::replacement::bounded(d)
}

#[path = "session_boolean.rs"]
mod session_boolean;
#[path = "session_boolean_document.rs"]
mod boolean_document;
#[path = "session_mixed_cut.rs"]
mod session_mixed_cut;
#[path = "session_curve_edit.rs"]
mod session_curve_edit;
pub(super) use session_curve_edit::read_curve_edits;
pub use session_curve_edit::{KernelCurveBooleanOpV2, KernelCurveEditV2, KernelCurveRegionIdsV2, KernelOffsetCornerV2, KernelExtendEndV2, KernelExtendModeV2};
#[path = "session_shape_commands.rs"]
mod session_shape_commands;
#[cfg(test)]
#[path = "session_shape_commands_tests.rs"]
mod session_shape_commands_tests;

#[path = "session_batch_types.rs"]
pub mod session_batch_types;
#[path = "session_batch_body.rs"]
mod session_batch_body;
#[path = "session_batch_curve.rs"]
mod session_batch_curve;
#[path = "session_batch_array.rs"]
mod session_batch_array;
#[path = "session_batch.rs"]
mod session_batch;
#[path = "session_extrude_sources.rs"]
mod session_extrude_sources;
pub use session_extrude_sources::{planar_sheet_extrusion_normal, supports_planar_sheet_extrusion};
#[cfg(test)]
#[path = "session_batch_cache_tests.rs"]
mod session_batch_cache_tests;
#[cfg(test)]
#[path = "session_batch_integration_tests.rs"]
mod session_batch_integration_tests;

#[path = "session_mixed_witness.rs"]
mod mixed_witness;
#[path = "session_prepare.rs"]
mod session_prepare;
#[path = "session_super_line.rs"]
mod session_super_line;
#[path = "session_exchange_import.rs"]
mod session_exchange_import;
#[path = "session_edge_features.rs"]
mod session_edge_features;
#[path = "session_solid_features.rs"]
mod session_solid_features;

#[path = "session_durable_preview.rs"]
mod session_durable_preview;

#[path = "session_document.rs"]
pub mod session_document;
use session_document::{DocumentGraphV2, ValidatedDocumentV2};

#[path="session_array_v2.rs"]
mod session_array_v2;

#[path="session_spatial_v2.rs"]
mod session_spatial_v2;
pub use session_spatial_v2::{SceneProjectionCacheV2,CachedProjection,ProjectionCacheStats,IndexedKernelSessionV2,IndexedKernelReplyV2};

#[cfg(test)]
#[path="session_direct_edit_j3_tests.rs"]
mod session_direct_edit_j3_tests;

const GEOMETRY_TOLERANCE: f64 = 1e-9;
const MAX_IMPORT_BATCH_BODIES: usize = 32_768;
/// Shared desktop, Web and native file history capacity.
pub const MAX_NATIVE_PROJECT_HISTORY_BYTES: usize = 192 * 1024 * 1024;
// Transport often crosses a JavaScript host. Never emit a ticket/counter
// numeric value that this host could round to a different capability.
const MAX_WIRE_COUNTER: u64 = (1 << 53) - 1;

#[derive(Debug, thiserror::Error)]
pub enum KernelSessionErrorV2 {
    #[error("invalid {0} identifier")]
    InvalidId(&'static str),
    #[error("entity ID {0:?} has already been allocated in this session")]
    DuplicateEntity(EntityIdV2),
    #[error("topology ID {0:?} has already been allocated in this session")]
    RetiredTopology(TopologyRef),
    #[error("unknown entity {0:?}")]
    MissingEntity(EntityIdV2),
    #[error("entity {0:?} is not a body")]
    NotABody(EntityIdV2),
    #[error("expected revision {expected}, current revision {actual}")]
    StaleRevision { expected: u64, actual: u64 },
    #[error("preview is owned by another interaction")]
    PreviewOwned,
    #[error("preview lease is absent, stale, or belongs to another interaction")]
    StalePreview,
    #[error("only a mutating geometry command can be previewed")]
    NotPreviewable,
    #[error("preview geometry is identical to the committed state")]
    PreviewUnchanged,
    #[error("nothing to undo")]
    NoUndo,
    #[error("nothing to redo")]
    NoRedo,
    #[error("session counter exhausted")]
    CounterExhausted,
    #[error(transparent)]
    Geometry(#[from] BrepV2Error),
}

type Result<T> = std::result::Result<T, KernelSessionErrorV2>;
type StoredEntity = Arc<KernelEntityV2>;

#[derive(Clone)]
struct RecordDelta {
    id: EntityIdV2,
    before: Option<StoredEntity>,
    after: Option<StoredEntity>,
}

impl RecordDelta {
    fn snapshots(&self, reverse: bool) -> (&Option<StoredEntity>, &Option<StoredEntity>) {
        if reverse {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        }
    }
}

/// One revision and history item, even when an operation consumes and
/// produces more than one entity. Each entity key appears at most once.
#[derive(Clone)]
struct EntityEdit {
    records: Vec<RecordDelta>,
    authored_evolution: Option<TopologyEvolution>,
    document: Option<Arc<ValidatedDocumentV2>>,
    document_before: Option<Arc<ValidatedDocumentV2>>,
    document_mutation: bool,
    document_batch: bool,
    mixed_witness: Option<mixed_witness::MixedWitness>,
}

impl EntityEdit {
    fn single(
        id: EntityIdV2,
        before: Option<StoredEntity>,
        after: Option<StoredEntity>,
        authored_evolution: Option<TopologyEvolution>,
    ) -> Self {
        Self {
            records: vec![RecordDelta { id, before, after }],
            authored_evolution,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }
    }

    fn change(&self, reverse: bool) -> KernelChangeV2 {
        self.change_with_lineage(reverse, true)
    }

    fn change_with_lineage(&self, reverse: bool, include_lineage: bool) -> KernelChangeV2 {
        let mut change = KernelChangeV2::default();
        change.document_changed = self.document_mutation;
        if self.document_batch || self.bound_offset_rows().is_some()
            || self.mixed_witness.as_ref().is_some_and(mixed_witness::MixedWitness::can_receipt_graph_changes)
        {
            let (before,after) = if reverse { (&self.document,&self.document_before) }
                else { (&self.document_before,&self.document) };
            session_batch::document_receipt(before.as_deref(),after.as_deref(),&mut change);
        }
        for r in &self.records {
            let (before, after) = r.snapshots(reverse);
            if after.is_some() {
                change.upserted.push(r.id.clone());
            } else {
                change.removed.push(r.id.clone());
            }
            if include_lineage && self.authored_evolution.is_none() {
                let refs = |entity: &Option<StoredEntity>| {
                    entity
                        .as_ref()
                        .and_then(|r| r.body())
                        .map(topology_refs)
                        .unwrap_or_default()
                };
                let (from, to) = (refs(before), refs(after));
                change
                    .topology
                    .preserved
                    .extend(from.intersection(&to).map(|r| PreservedTopology {
                        from: topology_ref(r),
                        to: topology_ref(r),
                    }));
                change
                    .topology
                    .created
                    .extend(to.difference(&from).map(topology_ref));
                change
                    .topology
                    .deleted
                    .extend(from.difference(&to).map(topology_ref));
            }
        }
        if let Some(evolution) = self.authored_evolution.as_ref().filter(|_| include_lineage) {
            change.topology = if reverse {
                invert_evolution(evolution)
            } else {
                evolution.clone()
            };
        }
        change
    }
}

fn invert_evolution(evolution: &TopologyEvolution) -> TopologyEvolution {
    TopologyEvolution {
        preserved: evolution
            .preserved
            .iter()
            .map(|p| PreservedTopology {
                from: p.to.clone(),
                to: p.from.clone(),
            })
            .collect(),
        merged: evolution
            .split
            .iter()
            .map(|s| MergedTopology {
                from: s.into.clone(),
                into: s.from.clone(),
            })
            .collect(),
        split: evolution
            .merged
            .iter()
            .map(|m| SplitTopology {
                from: m.into.clone(),
                into: m.from.clone(),
            })
            .collect(),
        created: evolution.deleted.clone(),
        deleted: evolution.created.clone(),
    }
}

/// Ephemeral authority. Never included in an entity, journal, checkpoint or receipt for another lease.
struct OffsetPairSideWitness {
    source: EntityIdV2,
    chart: super::command::KernelLocalPlaneV2,
    sign: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OffsetPreviewSideV2 { Same, Opposite, Zero, Unknown }

struct ActivePreview {
    offset_side: Option<OffsetPairSideWitness>,
    lease: PreviewLeaseV2,
    edit: EntityEdit,
}

/// Canonical analytic entities keyed by persistent scene ID. A session
/// namespace must identify a single open document incarnation; hosts must
/// not reuse it for a newly opened document with outstanding UI callbacks.
pub struct KernelSessionV2 {
    session: String,
    revision: u64,
    preview_generation: u64,
    entities: BTreeMap<EntityIdV2, StoredEntity>,
    allocated: BTreeSet<EntityIdV2>,
    allocated_topology: BTreeSet<(BodyId, TopologyId)>,
    undo: Vec<EntityEdit>,
    redo: Vec<EntityEdit>,
    preview: Option<ActivePreview>,
    document: Option<Arc<ValidatedDocumentV2>>,
    allocated_document: BTreeSet<session_document::DocumentIdV2>,
    stroke_index: session_super_line::StrokeIndex,
    document_mutation_seen: bool,
}

fn topology_ref((body, entity): &(BodyId, TopologyId)) -> TopologyRef {
    TopologyRef {
        body: body.clone(),
        entity: entity.clone(),
    }
}

fn body_topology_ids(body: &BrepBodyV2) -> impl Iterator<Item = TopologyId> + '_ {
    std::iter::once(TopologyId::Body(body.id.clone()))
        .chain(body.shells.iter().map(|row| TopologyId::Shell(row.id.clone())))
        .chain(body.faces.iter().map(|row| TopologyId::Face(row.id.clone())))
        .chain(body.loops.iter().map(|row| TopologyId::Loop(row.id.clone())))
        .chain(body.coedges.iter().map(|row| TopologyId::Coedge(row.id.clone())))
        .chain(body.edges.iter().map(|row| TopologyId::Edge(row.id.clone())))
        .chain(body.vertices.iter().map(|row| TopologyId::Vertex(row.id.clone())))
}
fn topology_refs(body: &BrepBodyV2) -> BTreeSet<(BodyId, TopologyId)> {
    body_topology_ids(body).map(|id| (body.id.clone(), id)).collect()
}

fn valid_id(id: &str, what: &'static str) -> Result<()> {
    if id.trim().is_empty() || id.chars().any(char::is_control) {
        Err(KernelSessionErrorV2::InvalidId(what))
    } else {
        Ok(())
    }
}

fn advance(counter: u64) -> Result<u64> {
    counter
        .checked_add(1)
        .filter(|&n| n <= MAX_WIRE_COUNTER)
        .ok_or(KernelSessionErrorV2::CounterExhausted)
}

fn checked_placement(placement: RigidPlacement) -> Result<RigidPlacement> {
    let checked = RigidPlacement::try_from(placement.frame()).map_err(BrepV2Error::from)?;
    if checked != placement {
        return Err(BrepV2Error::InvalidParameter {
            field: "placement",
            reason: "placement must already be a canonical rigid frame".into(),
        }
        .into());
    }
    Ok(placement)
}

pub(super) fn distance(start: Vec3, end: Vec3) -> Result<f64> {
    let d = end - start;
    let metres = d.x.hypot(d.y).hypot(d.z);
    if [start.x, start.y, start.z, end.x, end.y, end.z, metres]
        .iter()
        .all(|v| v.is_finite())
    {
        Ok(metres)
    } else {
        Err(BrepV2Error::InvalidParameter {
            field: "points",
            reason: "nonfinite or unrepresentable point distance".into(),
        }
        .into())
    }
}

impl KernelSessionV2 {
    pub fn new(session: impl Into<String>) -> Result<Self> {
        let session = session.into();
        valid_id(&session, "session")?;
        Ok(Self {
            session,
            revision: 0,
            preview_generation: 0,
            entities: BTreeMap::new(),
            allocated: BTreeSet::new(),
            allocated_topology: BTreeSet::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            preview: None,
            document: None,
            allocated_document: BTreeSet::new(),
            stroke_index: Default::default(),
            document_mutation_seen: false,
        })
    }

    /// Namespace of this open session incarnation, distinct from its revision.
    pub fn session_id(&self) -> &str {
        &self.session
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn history_depths(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    pub fn entities(&self) -> impl Iterator<Item = (&EntityIdV2, &KernelEntityV2)> {
        self.entities.iter().map(|(id, r)| (id, r.as_ref()))
    }

    pub fn entity(&self, id: &EntityIdV2) -> Option<&KernelEntityV2> {
        self.entities.get(id).map(Arc::as_ref)
    }

    pub fn body(&self, id: &EntityIdV2) -> Result<&BrepBodyV2> {
        self.entity(id)
            .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?
            .body()
            .ok_or_else(|| KernelSessionErrorV2::NotABody(id.clone()))
    }

    /// Pick IDs are body-qualified and kind-qualified. A repeated local
    /// edge/face name in another body can never be selected by accident.
    pub fn contains_topology(&self, handle: &TopologyRef) -> bool {
        let Ok(body) = self.body(&EntityIdV2::from(&handle.body)) else {
            return false;
        };
        match &handle.entity {
            TopologyId::Body(id) => id == &body.id,
            TopologyId::Shell(id) => body.shells.iter().any(|v| &v.id == id),
            TopologyId::Face(id) => body.faces.iter().any(|v| &v.id == id),
            TopologyId::Loop(id) => body.loops.iter().any(|v| &v.id == id),
            TopologyId::Coedge(id) => body.coedges.iter().any(|v| &v.id == id),
            TopologyId::Edge(id) => body.edges.iter().any(|v| &v.id == id),
            TopologyId::Vertex(id) => body.vertices.iter().any(|v| &v.id == id),
        }
    }

    pub fn active_preview(&self) -> Option<&PreviewLeaseV2> {
        self.preview.as_ref().map(|p| &p.lease)
    }

    /// Read the staged scene under the exact lease. A staged deletion returns
    /// None, and an untouched entity retains its committed reference.
    pub fn preview_entity(
        &self,
        lease: &PreviewLeaseV2,
        id: &EntityIdV2,
    ) -> Result<Option<&KernelEntityV2>> {
        let p = self.match_preview(lease)?;
        Ok(match p.edit.records.iter().find(|r| &r.id == id) {
            Some(record) => record.after.as_deref(),
            None => self.entity(id),
        })
    }

    /// Read only the upserted entities of a single staged edit, in requested order.
    /// Untouched and removed objects are not eligible for the batch preview.
    pub fn preview_entities(
        &self,
        lease: &PreviewLeaseV2,
        ids: &[EntityIdV2],
    ) -> Result<Vec<&KernelEntityV2>> {
        let p = self.match_preview(lease)?;
        if !(1..=256).contains(&ids.len()) || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(BrepV2Error::InvalidParameter {
                field: "preview entity IDs",
                reason: "expected 1 to 256 unique staged upserts".into(),
            }.into());
        }
        ids.iter().map(|id| {
            p.edit.records.iter().find(|row| &row.id == id)
                .and_then(|row| row.after.as_deref())
                .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))
        }).collect()
    }

    /// Install a whole imported component batch as a single undoable edit.
    /// Validation, freshness and duplicate checks finish before publication.
    pub fn import_bodies_atomic_at(
        &mut self,
        expected_revision: u64,
        bodies: Vec<BrepBodyV2>,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        let edit = self.prepare_body_batch(bodies)?;
        let revision = advance(self.revision)?;
        let output = self.commit(edit, revision);
        Ok(KernelReplyV2 {
            base_revision: expected_revision,
            revision,
            output,
        })
    }

    /// Import verified exact bodies and standalone line, circle, arc, and NURBS records in
    /// one revision. Unsupported entity forms are rejected before any ID,
    /// history row or preview state is changed.
    pub fn import_entities_atomic_at(
        &mut self,
        expected_revision: u64,
        entities: Vec<KernelEntityV2>,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        let edit = self.prepare_entity_batch(entities.into_iter())?;
        let revision = advance(self.revision)?;
        let output = self.commit(edit, revision);
        Ok(KernelReplyV2 {
            base_revision: expected_revision,
            revision,
            output,
        })
    }

    fn prepare_body_batch(&self, bodies: Vec<BrepBodyV2>) -> Result<EntityEdit> {
        self.prepare_entity_batch(bodies.into_iter().map(|body| KernelEntityV2::Body { body }))
    }

    fn prepare_entity_batch(
        &self,
        entities: impl ExactSizeIterator<Item = KernelEntityV2>,
    ) -> Result<EntityEdit> {
        if !(1..=MAX_IMPORT_BATCH_BODIES).contains(&entities.len()) {
            return Err(BrepV2Error::InvalidParameter {
                field: "batch",
                reason: format!("expected 1 to {MAX_IMPORT_BATCH_BODIES} entities"),
            }
            .into());
        }
        let mut records = Vec::with_capacity(entities.len());
        let mut seen = BTreeSet::new();
        for entity in entities {
            let id = entity.id();
            if !seen.insert(id.clone()) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id));
            }
            let edit = match entity {
                KernelEntityV2::Point { point, .. } => {
                    checked_point(point)?;
                    self.insert(entity)?
                }
                KernelEntityV2::Body { body } => self.body_insert(body)?,
                KernelEntityV2::Curve { ref curve, .. } => {
                    checked_import_curve(curve)?;
                    self.insert(entity)?
                }
            }
            .ok_or_else(|| BrepV2Error::InvalidParameter {
                field: "batch",
                reason: "item does not create an entity".into(),
            })?;
            records.extend(edit.records);
        }
        Ok(EntityEdit {
            records,
            authored_evolution: None,
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        })
    }

    pub fn execute_at(
        &mut self,
        expected_revision: u64,
        command: KernelCommandV2,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        self.execute(command)
    }

    /// Internal transport optimization: the authoritative native edit/undo
    /// record is unchanged. This method is only for additive CopyBatch.
    pub fn execute_copy_batch_summary_at(
        &mut self, expected_revision: u64, command: KernelCommandV2,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        if !Self::supports_root_copy_summary(&command) {
            return Err(BrepV2Error::InvalidParameter {
                field: "copy receipt",
                reason: "summary receipt requires CopyBatch or a staged translation array".into(),
            }.into());
        }
        self.execute_with_lineage(command, false)
    }

    pub fn supports_root_copy_summary(command:&KernelCommandV2)->bool {
        matches!(command,KernelCommandV2::CopyBatch { .. } |
            KernelCommandV2::ArrayBatch { pattern:session_batch_types::BatchArrayPatternV2::Translations { .. }, .. })
    }

    /// Last native edit, reconstructed on demand from exactly the same
    /// immutable snapshots used by full execute/Undo/Redo receipts. Caller
    /// must bind kind, operation identity and exact revision.
    pub fn latest_committed_change_at(
        &self, revision: u64, include_lineage: bool,
    ) -> Option<KernelChangeV2> {
        (revision > 0 && self.revision == revision).then(|| self.undo.last()).flatten()
            .map(|edit| edit.change_with_lineage(false, include_lineage))
    }

    /// Same native preparation and commit as ordinary execute. Only the
    /// eager transport materialization of topology lineage is omitted.
    pub fn execute_mutation_summary_at(
        &mut self,
        expected_revision: u64,
        command: KernelCommandV2,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        if KernelMutationReceiptKindV2::for_command(&command).is_none() {
            return Err(BrepV2Error::InvalidParameter {
                field: "mutation receipt",
                reason: "summary requires a direct root batch or Undo/Redo".into(),
            }.into());
        }
        self.execute_with_lineage(command, false)
    }

    /// Undo's receipt is inverse and its edit now lives in the redo slot.
    /// Forward commits and redoes remain in undo. The registry separately
    /// checks the exact request identity, kind and active incarnation.
    pub fn latest_mutation_change_at(
        &self,
        revision: u64,
        kind: KernelMutationReceiptKindV2,
        include_lineage: bool,
    ) -> Option<KernelChangeV2> {
        if kind != KernelMutationReceiptKindV2::Undo {
            return self.latest_committed_change_at(revision, include_lineage);
        }
        (revision > 0 && self.revision == revision).then(|| self.redo.last()).flatten()
            .map(|edit| edit.change_with_lineage(true, include_lineage))
    }

    pub fn execute(&mut self, command: KernelCommandV2) -> Result<KernelReplyV2> {
        self.execute_with_lineage(command, true)
    }

    fn execute_with_lineage(
        &mut self, command: KernelCommandV2, include_lineage: bool,
    ) -> Result<KernelReplyV2> {
        let base_revision = self.revision;
        let output = match command {
            KernelCommandV2::Undo {} => self.undo_with_lineage(include_lineage)?,
            KernelCommandV2::Redo {} => self.redo_with_lineage(include_lineage)?,
            KernelCommandV2::Preview {
                owner,
                base_revision,
                edit,
            } => self.preview(owner, base_revision, *edit)?,
            KernelCommandV2::CommitPreview { lease } => self.commit_preview(&lease)?,
            KernelCommandV2::CancelPreview { lease } => {
                self.match_preview(&lease)?;
                self.preview = None;
                KernelOutputV2::PreviewCancelled
            }
            KernelCommandV2::ExportStep { entity, schema } => {
                let text = step_io::write_step(self.body(&entity)?, schema.into())?;
                KernelOutputV2::Step { text }
            }
            KernelCommandV2::MassProperties { entity } => {
                let value = measure::measure(self.body(&entity)?)?.into();
                KernelOutputV2::MassProperties { value }
            }
            KernelCommandV2::PlanarQuery { query } => KernelOutputV2::PlanarCurves {
                curves: query.evaluate()?,
            },
            KernelCommandV2::Distance { start, end } => KernelOutputV2::Distance {
                metres: distance(start, end)?,
            },
            edit => {
                let checked_copy = Self::supports_root_copy_summary(&edit);
                match self.prepare(edit)? {
                    Some(edit) => {
                        self.check_document_geometry_edit(&edit)?;
                        let revision = advance(self.revision)?;
                        if checked_copy {
                            self.commit_copy_with_checkpoint_budget(edit, revision, include_lineage, MAX_NATIVE_PROJECT_HISTORY_BYTES)?
                        } else {
                            self.commit_with_lineage(edit, revision, include_lineage)
                        }
                    }
                    None => KernelOutputV2::Unchanged,
                }
            },
        };
        Ok(KernelReplyV2 {
            base_revision,
            revision: self.revision,
            output,
        })
    }

    fn check_revision(&self, expected: u64) -> Result<()> {
        if self.revision != expected {
            return Err(KernelSessionErrorV2::StaleRevision {
                expected,
                actual: self.revision,
            });
        }
        Ok(())
    }

    fn match_preview(&self, lease: &PreviewLeaseV2) -> Result<&ActivePreview> {
        if lease.base_revision != self.revision {
            return Err(KernelSessionErrorV2::StalePreview);
        }
        self.preview
            .as_ref()
            .filter(|p| &p.lease == lease)
            .ok_or(KernelSessionErrorV2::StalePreview)
    }

    fn preview(
        &mut self,
        owner: String,
        expected: u64,
        command: KernelCommandV2,
    ) -> Result<KernelOutputV2> {
        self.check_revision(expected)?;
        if matches!(&command, KernelCommandV2::Import3dmDocument { .. } | KernelCommandV2::ImportExchangeDocument { .. }) {
            // The viewport preview exposes geometry records only and cannot
            // faithfully preview a new static document assembly.
            return Err(KernelSessionErrorV2::NotPreviewable);
        }
        // Compute only from the real original source/command and attach only to a successful draft.
        let side = self.freeze_offset_side(&command);
        // This typed control has a complete candidate graph, including all
        // affected definition instances. It uses the same native preview lease.
        let parameter_graph = matches!(&command, KernelCommandV2::DocumentEdit {
            edit: session_document::DocumentEditV2::Block(
                session_document::BlockEditV2::SetWallThickness { .. } | session_document::BlockEditV2::SetFixedWindowSize { .. } | session_document::BlockEditV2::SetSelectedFixedWindowSize { .. })
        });
        let receipt = self.stage_preview_internal(owner, expected, parameter_graph, |s| s.prepare(command))?;
        if let Some(draft) = self.preview.as_mut() { draft.offset_side = side; }
        Ok(receipt)
    }

    fn stage_preview(
        &mut self,
        owner: String,
        expected: u64,
        prepare: impl FnOnce(&Self) -> Result<Option<EntityEdit>>,
    ) -> Result<KernelOutputV2> {
        self.stage_preview_internal(owner, expected, false, prepare)
    }

    // Only the typed document append and parameter edit can opt in here. Ordinary
    // command previews retain their existing graph restrictions.
    fn stage_preview_internal(
        &mut self,
        owner: String,
        expected: u64,
        graph_append: bool,
        prepare: impl FnOnce(&Self) -> Result<Option<EntityEdit>>,
    ) -> Result<KernelOutputV2> {
        self.check_revision(expected)?;
        valid_id(&owner, "preview owner")?;
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.lease.owner != owner)
        {
            return Err(KernelSessionErrorV2::PreviewOwned);
        }
        let generation = advance(self.preview_generation)?;
        let edit = prepare(self)?.ok_or(KernelSessionErrorV2::PreviewUnchanged)?;
        if edit.document.is_some() && !graph_append && !edit.document_batch && edit.bound_offset_rows().is_none()
            && !edit.mixed_witness.as_ref().is_some_and(mixed_witness::MixedWitness::can_receipt_graph_changes)
        {
            return Err(KernelSessionErrorV2::NotPreviewable);
        }
        self.check_document_geometry_edit(&edit)?;
        let lease = PreviewLeaseV2 {
            session: self.session.clone(),
            owner,
            generation,
            base_revision: self.revision,
        };
        let change = edit.change(false);
        self.preview_generation = generation;
        self.preview = Some(ActivePreview {
            offset_side: None,
            lease: lease.clone(),
            edit,
        });
        Ok(KernelOutputV2::Preview { lease, change })
    }

    /// Candidate graph for a live batch lease; never changes committed graph.
    pub fn preview_document_graph(&self, lease: &PreviewLeaseV2) -> Result<Option<&DocumentGraphV2>> {
        let preview = self.match_preview(lease)?;
        Ok(preview.edit.document.as_deref().map(ValidatedDocumentV2::graph)
            .or_else(||self.document_graph()))
    }

    fn commit_preview(&mut self, lease: &PreviewLeaseV2) -> Result<KernelOutputV2> {
        self.match_preview(lease)?;
        let revision = advance(self.revision)?;
        let p = self
            .preview
            .take()
            .ok_or(KernelSessionErrorV2::StalePreview)?;
        // Publish the exact certified draft; do not compute the command twice.
        Ok(self.commit(p.edit, revision))
    }

    /// Detached, revision-bound Box display only. Reuse the same native
    /// prepare and layer validation as a real edit, without staging a lease,
    /// allocating identities, or modifying checkpoint/history.
    pub fn box_draft_candidate(&self, command: KernelCommandV2) -> Result<(EntityIdV2, Arc<KernelEntityV2>)> {
        use session_document::{AuthoredPrimitiveV2, DocumentEditV2};
        let allowed = match &command {
            KernelCommandV2::Box { .. } | KernelCommandV2::BoxMm { .. } => true,
            KernelCommandV2::DocumentEdit { edit: DocumentEditV2::CreateOnLayer(create) } =>
                matches!(&create.geometry, AuthoredPrimitiveV2::Box { .. } | AuthoredPrimitiveV2::BoxMm { .. }),
            KernelCommandV2::DocumentEdit { edit: DocumentEditV2::CreateOnNewLayer(create) } =>
                matches!(&create.geometry, AuthoredPrimitiveV2::Box { .. } | AuthoredPrimitiveV2::BoxMm { .. }),
            _ => false,
        };
        self.detached_creation_candidate(command, allowed)
    }

    /// Detached point-picker creation: never stage, allocate or update history.
    /// Keep the allowed commands explicit; edit/replacement and batch commands
    /// must continue to use their own preview/commit protocols.
    pub fn creation_draft_candidate(&self, command: KernelCommandV2) -> Result<(EntityIdV2, Arc<KernelEntityV2>)> {
        use session_document::{AuthoredPrimitiveV2, DocumentEditV2};
        let primitive_allowed = |geometry: &AuthoredPrimitiveV2| matches!(geometry,
            AuthoredPrimitiveV2::Cylinder { .. } | AuthoredPrimitiveV2::Cone { .. } |
            AuthoredPrimitiveV2::PlanarSrf { .. } | AuthoredPrimitiveV2::LoftSections { .. });
        let allowed = match &command {
            KernelCommandV2::Cylinder { .. } | KernelCommandV2::Cone { .. } |
            KernelCommandV2::PlanarSrf { .. } | KernelCommandV2::LoftSections { .. } => true,
            KernelCommandV2::DocumentEdit { edit: DocumentEditV2::CreateOnLayer(create) } => primitive_allowed(&create.geometry),
            KernelCommandV2::DocumentEdit { edit: DocumentEditV2::CreateOnNewLayer(create) } => primitive_allowed(&create.geometry),
            _ => false,
        };
        self.detached_creation_candidate(command, allowed)
    }

    fn detached_creation_candidate(&self, command: KernelCommandV2, allowed: bool) -> Result<(EntityIdV2, Arc<KernelEntityV2>)> {
        if !allowed || self.preview.is_some() {
            return Err(KernelSessionErrorV2::NotPreviewable);
        }
        let edit = self.prepare(command)?.ok_or(KernelSessionErrorV2::PreviewUnchanged)?;
        self.check_document_geometry_edit(&edit)?;
        let [row] = edit.records.as_slice() else { return Err(KernelSessionErrorV2::NotPreviewable); };
        let Some(value) = row.after.as_ref().filter(|v| row.before.is_none() && matches!(v.as_ref(), KernelEntityV2::Body { .. })) else {
            return Err(KernelSessionErrorV2::NotPreviewable);
        };
        Ok((row.id.clone(), value.clone()))
    }

    fn body_insert(&self, body: BrepBodyV2) -> Result<Option<EntityEdit>> {
        checked_placement(body.placement)?;
        validate::validate(&body, GEOMETRY_TOLERANCE)?;
        self.insert(KernelEntityV2::Body { body })
    }

    fn insert(&self, entity: KernelEntityV2) -> Result<Option<EntityEdit>> {
        self.insert_shared(Arc::new(entity))
    }
    fn insert_shared(&self, entity: Arc<KernelEntityV2>) -> Result<Option<EntityEdit>> {
        let id = entity.id();
        if self.document.as_ref().is_some_and(|g| g.has_embedded_geometry(&id)) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }

        valid_id(&id.0, "entity")?;
        if self.allocated.contains(&id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }
        Ok(Some(EntityEdit::single(
            id,
            None,
            Some(entity),
            None,
        )))
    }

    fn update_body(
        &self,
        id: &EntityIdV2,
        body: BrepBodyV2,
        authored_evolution: TopologyEvolution,
    ) -> Result<Option<EntityEdit>> {
        let original = self.body(id)?;
        if body.id != original.id {
            return Err(BrepV2Error::InvalidParameter {
                field: "body",
                reason: "replacement changed the stable body ID".into(),
            }
            .into());
        }
        if &body == original {
            return Ok(None);
        }
        self.check_new_topology(original, &body)?;
        Ok(Some(EntityEdit::single(
            id.clone(),
            self.entities.get(id).cloned(),
            Some(Arc::new(KernelEntityV2::Body { body })),
            Some(authored_evolution),
        )))
    }

    fn check_new_topology(&self, original: &BrepBodyV2, after: &BrepBodyV2) -> Result<()> {
        // Undo/Redo may restore retained handles, but new transactions do
        // not silently recycle a retired body-qualified topology identity.
        let before = topology_refs(original);
        if let Some(retired) = topology_refs(after)
            .difference(&before)
            .find(|id| self.allocated_topology.contains(*id))
        {
            return Err(KernelSessionErrorV2::RetiredTopology(topology_ref(retired)));
        }
        Ok(())
    }

    fn transform_body(
        &self,
        id: BodyId,
        op: impl FnOnce(&BrepBodyV2) -> std::result::Result<transform::TransformResult, BrepV2Error>,
    ) -> Result<Option<EntityEdit>> {
        let id = EntityIdV2::from(&id);
        let result = op(self.body(&id)?)?;
        self.update_body(&id, result.body, result.evolution)
    }

    fn edit_body(
        &self,
        id: BodyId,
        op: impl FnOnce(&BrepBodyV2) -> std::result::Result<edit::EditedBody, BrepV2Error>,
    ) -> Result<Option<EntityEdit>> {
        let id = EntityIdV2::from(&id);
        let result = op(self.body(&id)?)?;
        self.update_body(&id, result.body, result.evolution)
    }

    fn edit_protected_body(&self,id:BodyId,op:impl FnOnce(&BrepBodyV2)->std::result::Result<edit::EditedBody,BrepV2Error>)->Result<Option<EntityEdit>> {
        self.check_editable_roots([&EntityIdV2::from(&id)])?;
        self.edit_body(id,op)
    }

    fn edit_protected_body_with_fallback(
        &self,
        id: BodyId,
        op: impl FnOnce(&BrepBodyV2) -> std::result::Result<(edit::EditedBody, bool), BrepV2Error>,
    ) -> Result<Option<EntityEdit>> {
        let entity_id = EntityIdV2::from(&id);
        self.check_editable_roots([&entity_id])?;
        let (mut result, used_fallback) = op(self.body(&entity_id)?)?;
        if used_fallback
            && (!result.evolution.split.is_empty() || !result.evolution.created.is_empty())
        {
            self.freshen_generated_topology(
                std::slice::from_mut(&mut result.body),
                &mut result.evolution,
            );
        }
        self.update_body(&entity_id, result.body, result.evolution)
    }

    fn prepare_split(
        &self,
        body: BodyId,
        plane: tomo_geom::Plane,
        negative: BodyId,
        positive: BodyId,
        section_face: super::FaceId,
    ) -> Result<Option<EntityEdit>> {
        let source = EntityIdV2::from(&body);
        let ids = [EntityIdV2::from(&negative), EntityIdV2::from(&positive)];
        if ids[0] == ids[1] {
            return Err(KernelSessionErrorV2::DuplicateEntity(ids[0].clone()));
        }
        for id in &ids {
            valid_id(&id.0, "entity")?;
            if id != &source && self.allocated.contains(id) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id.clone()));
            }
        }
        valid_id(&section_face.0, "section face")?;
        let original = self.body(&source)?;
        let source_record = self.entities.get(&source).cloned();
        let split = edit::split_plane(
            original,
            plane,
            negative,
            positive,
            section_face,
            GEOMETRY_TOLERANCE,
        )?;
        let mut records = Vec::with_capacity(3);
        for (id, half) in ids.iter().zip([split.negative, split.positive]) {
            if EntityIdV2::from(&half.id) != *id {
                return Err(BrepV2Error::InvalidParameter {
                    field: "output_body",
                    reason: "split returned a different stable body ID".into(),
                }
                .into());
            }
            let before = if id == &source {
                self.check_new_topology(original, &half)?;
                source_record.clone()
            } else {
                None
            };
            records.push(RecordDelta {
                id: id.clone(),
                before,
                after: Some(Arc::new(KernelEntityV2::Body { body: half })),
            });
        }
        if !ids.contains(&source) {
            records.push(RecordDelta {
                id: source,
                before: source_record,
                after: None,
            });
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: Some(split.evolution),
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }

    fn replace(&mut self, edit: &EntityEdit, reverse: bool) {
        self.stroke_index.changed(&edit.records);
        // The entire prepared delta was proven before publishing any slot,
        // and no fallible geometry or access to external state follows.
        if let Some(document) = &edit.document {
            self.document = if reverse { edit.document_before.clone() } else { Some(Arc::clone(document)) };
        }
        for r in &edit.records {
            let (_, value) = r.snapshots(reverse);
            if let Some(entity) = value {
                self.entities.insert(r.id.clone(), Arc::clone(entity));
            } else {
                self.entities.remove(&r.id);
            }
        }
    }

    fn finish_change(&mut self, revision: u64) {
        self.revision = revision;
        self.preview = None;
    }

    fn commit(&mut self, edit: EntityEdit, revision: u64) -> KernelOutputV2 {
        self.commit_with_lineage(edit, revision, true)
    }

    fn commit_with_lineage(
        &mut self, mut edit: EntityEdit, revision: u64, include_lineage: bool,
    ) -> KernelOutputV2 {
        if let (Some(old), Some(next)) = (&edit.document_before, &mut edit.document) {
            if !old.ifc.is_empty() && next.ifc.is_empty() {
                Arc::make_mut(next).inherit_ifc(old);
            }
        }
        let change = edit.change_with_lineage(false, include_lineage);
        if let Some(graph) = &edit.document {
            self.allocated_document.extend(session_document::graph_ids(graph.graph()));
        }
        self.document_mutation_seen |= edit.document_mutation;
        for r in &edit.records {
            if r.before.is_none() {
                self.allocated.insert(r.id.clone());
            }
            if let Some(body) = r.after.as_deref().and_then(KernelEntityV2::body) {
                self.allocated_topology.extend(body_topology_ids(body).map(|id| (body.id.clone(), id)));
            }
        }
        self.replace(&edit, false);
        self.undo.push(edit);
        self.redo.clear();
        self.finish_change(revision);
        KernelOutputV2::Edited { change }
    }

    fn undo_with_lineage(&mut self, include_lineage: bool) -> Result<KernelOutputV2> {
        let revision = advance(self.revision)?;
        let edit = self.undo.pop().ok_or(KernelSessionErrorV2::NoUndo)?;
        let change = edit.change_with_lineage(true, include_lineage);
        self.replace(&edit, true);
        self.redo.push(edit);
        self.finish_change(revision);
        Ok(KernelOutputV2::Edited { change })
    }

    fn redo_with_lineage(&mut self, include_lineage: bool) -> Result<KernelOutputV2> {
        let revision = advance(self.revision)?;
        let edit = self.redo.pop().ok_or(KernelSessionErrorV2::NoRedo)?;
        let change = edit.change_with_lineage(false, include_lineage);
        self.replace(&edit, false);
        self.undo.push(edit);
        self.finish_change(revision);
        Ok(KernelOutputV2::Edited { change })
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

/// On-disk document history, not a UI interaction lease. Snapshot indices
/// share immutable geometry between adjacent edits and the current scene.
#[path = "session_history_checkpoint.rs"]
mod history_checkpoint;

#[cfg(test)]
#[path = "session_checkpoint_tests.rs"]
mod checkpoint_tests;

#[cfg(test)]
#[path = "session_fillet_tests.rs"]
mod fillet_command_tests;

#[cfg(test)]
#[path = "session_point_tests.rs"]
mod session_point_tests;

#[path = "session_wall_thickness.rs"]
mod wall_thickness;
pub use wall_thickness::MAX_WALL_THICKNESS_EDITS;
