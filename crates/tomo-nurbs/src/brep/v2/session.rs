//! Canonical analytic scene and transactional command execution for V2.
use super::{
    command::{
        EntityIdV2, KernelChangeV2, KernelCommandV2, KernelEntityV2, KernelOutputV2, KernelReplyV2,
        PreviewLeaseV2,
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

#[path = "session_boolean.rs"]
mod session_boolean;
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
const MAX_IMPORT_BATCH_BODIES: usize = 4096;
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
struct EntityEdit {
    records: Vec<RecordDelta>,
    authored_evolution: Option<TopologyEvolution>,
    document: Option<Arc<ValidatedDocumentV2>>,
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
        }
    }

    fn change(&self, reverse: bool) -> KernelChangeV2 {
        let mut change = KernelChangeV2::default();
        for r in &self.records {
            let (before, after) = r.snapshots(reverse);
            if after.is_some() {
                change.upserted.push(r.id.clone());
            } else {
                change.removed.push(r.id.clone());
            }
            if self.authored_evolution.is_none() {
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
        if let Some(evolution) = &self.authored_evolution {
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

struct ActivePreview {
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
}

fn topology_ref((body, entity): &(BodyId, TopologyId)) -> TopologyRef {
    TopologyRef {
        body: body.clone(),
        entity: entity.clone(),
    }
}

fn topology_refs(body: &BrepBodyV2) -> BTreeSet<(BodyId, TopologyId)> {
    let mut ids = BTreeSet::new();
    let mut visit = |entity| ids.insert((body.id.clone(), entity));
    visit(TopologyId::Body(body.id.clone()));
    macro_rules! visit {
        ($rows:ident, $kind:ident) => {
            for row in &body.$rows {
                visit(TopologyId::$kind(row.id.clone()));
            }
        };
    }
    visit!(shells, Shell);
    visit!(faces, Face);
    visit!(loops, Loop);
    visit!(coedges, Coedge);
    visit!(edges, Edge);
    visit!(vertices, Vertex);
    ids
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

fn distance(start: Vec3, end: Vec3) -> Result<f64> {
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
        })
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

    pub fn execute(&mut self, command: KernelCommandV2) -> Result<KernelReplyV2> {
        let base_revision = self.revision;
        let output = match command {
            KernelCommandV2::Undo {} => self.undo()?,
            KernelCommandV2::Redo {} => self.redo()?,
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
            edit => match self.prepare(edit)? {
                Some(edit) => {
                    self.check_document_geometry_edit(&edit)?;
                    let revision = advance(self.revision)?;
                    self.commit(edit, revision)
                }
                None => KernelOutputV2::Unchanged,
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
        if matches!(&command, KernelCommandV2::Import3dmDocument { .. }) {
            // The viewport preview exposes geometry records only and cannot
            // faithfully preview a new static document assembly.
            return Err(KernelSessionErrorV2::NotPreviewable);
        }
        valid_id(&owner, "preview owner")?;
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.lease.owner != owner)
        {
            return Err(KernelSessionErrorV2::PreviewOwned);
        }
        let generation = advance(self.preview_generation)?;
        let edit = self
            .prepare(command)?
            .ok_or(KernelSessionErrorV2::PreviewUnchanged)?;
        if edit.document.is_some() {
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
            lease: lease.clone(),
            edit,
        });
        Ok(KernelOutputV2::Preview { lease, change })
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

    fn body_insert(&self, body: BrepBodyV2) -> Result<Option<EntityEdit>> {
        checked_placement(body.placement)?;
        validate::validate(&body, GEOMETRY_TOLERANCE)?;
        self.insert(KernelEntityV2::Body { body })
    }

    fn insert(&self, entity: KernelEntityV2) -> Result<Option<EntityEdit>> {
        let id = entity.id();
        valid_id(&id.0, "entity")?;
        if self.allocated.contains(&id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id));
        }
        Ok(Some(EntityEdit::single(
            id,
            None,
            Some(Arc::new(entity)),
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

    fn prepare(&self, command: KernelCommandV2) -> Result<Option<EntityEdit>> {
        use KernelCommandV2::*;
        match command {
            ExtrudeProfileOptions{id,profile,direction,distance,both_sides}=>{
                let body=super::extrude_options::extrude_direction(id,&profile,direction,distance,both_sides,GEOMETRY_TOLERANCE)?;
                self.insert(KernelEntityV2::Body{body})
            }
            ExtrudeProfileToBoundary{id,profile,direction,target}=>{
                let body=super::extrude_options::extrude_to_boundary(id,&profile,direction,self.body(&EntityIdV2::from(&target.body))?,&target.face,GEOMETRY_TOLERANCE)?;
                self.insert(KernelEntityV2::Body{body})
            }
            Orient2Pt{body,source,target,normal}=>self.transform_body(body,|b|transform::orient_exact::orient_2pt_cardinal(b,source,target,normal,GEOMETRY_TOLERANCE)),
            Orient3Pt{body,source,target}=>self.transform_body(body,|b|transform::orient_exact::orient_3pt_cardinal(b,source,target,GEOMETRY_TOLERANCE)),
            Scale1dReference{body,local_pivot,axis,reference_length,target_length}=>self.transform_body(body,|b|transform::orient_exact::scale_1d_reference(b,local_pivot,axis.into(),reference_length,target_length,GEOMETRY_TOLERANCE)),
            Scale2dReference{body,local_pivot,axes,reference_length,target_length}=>self.transform_body(body,|b|transform::orient_exact::scale_2d_reference(b,local_pivot,axes.map(Into::into),reference_length,target_length,GEOMETRY_TOLERANCE)),
            Mirror3Pt{body,local_plane}=>self.transform_body(body,|b|transform::orient_exact::mirror_3pt_cardinal(b,local_plane,GEOMETRY_TOLERANCE)),
            CurveEdit { edits } => self.prepare_curve_edits(edits),
            cmd @ (Revolve { .. } | Sweep1 { .. } | Sweep2 { .. } | SectionSweep { .. }) => {
                self.prepare_shape_command(cmd)
            }
            CutPlanarWallOpening { body, entry_face, exit_face, profile, new_outer_rim } => {
                valid_id(&entry_face.0, "entry face")?;
                valid_id(&exit_face.0, "exit face")?;
                valid_id(&new_outer_rim.0, "opening rim")?;
                self.edit_body(body, |b| {
                    super::fillet::planar_wall_opening::cut_planar_wall_opening(
                        b, &entry_face, &exit_face, &profile, new_outer_rim, GEOMETRY_TOLERANCE,
                    )
                })
            }
            SplitHeightfieldByPlane { roof, cutter, outputs } => {
                self.prepare_closed_heightfield_cut(roof, cutter, outputs)
            }
            SplitMixedSurfaces { patch, plane, outputs } => {
                self.prepare_mixed_cut(patch, plane, outputs)
            }
            cmd @ (Boolean { .. } | SplitSolid { .. } | CutOpening { .. }) => {
                self.prepare_boolean_command(cmd)
            }
            ImportBrepBatch { archives } => self.prepare_body_batch(super::command::decode_brep_batch(archives, MAX_IMPORT_BATCH_BODIES)?).map(Some),
            Import3dmDocument { bytes } => {
                if bytes.len() > super::command::MAX_NATIVE_DOCUMENT_BYTES {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "native document bytes",
                        reason: "native document exceeds 64 MiB".into(),
                    }
                    .into());
                }
                let (graph, entities) = crate::io_3dm_v2::prepare_native_3dm_document(&bytes)?;
                self.prepare_document_edit(graph, entities).map(Some)
            }
            Box {
                id,
                placement,
                width,
                depth,
                height,
            } => self.body_insert(primitives::create_box(
                id,
                checked_placement(placement)?,
                width,
                depth,
                height,
            )?),
            Cylinder {
                id,
                placement,
                radius,
                height,
            } => self.body_insert(primitives::create_cylinder(
                id,
                checked_placement(placement)?,
                radius,
                height,
            )?),
            Sphere {
                id,
                placement,
                radius,
            } => self.body_insert(primitives::create_sphere(
                id,
                checked_placement(placement)?,
                radius,
            )?),
            Cone {
                id,
                placement,
                radius,
                height,
            } => self.body_insert(primitives::create_cone(
                id,
                checked_placement(placement)?,
                radius,
                height,
            )?),
            Line { id, start, end } => {
                if distance(start, end)? <= GEOMETRY_TOLERANCE {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "line",
                        reason: "collapsed or sub-tolerance line".into(),
                    }
                    .into());
                }
                self.insert(KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Line { start, end },
                })
            }
            Polyline { id, points, closed } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::session_curve_create::create_polyline(points, closed)?,
            }),
            Rectangle { id, placement, width, height } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::session_curve_create::create_rectangle(placement, width, height)?,
            }),
            Circle { id, placement, radius } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::session_curve_create::create_circle(placement, radius)?,
            }),
            Arc { id, placement, radius, angles } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::session_curve_create::create_arc(placement, radius, angles)?,
            }),
            NurbsCurve { id, degree, knots, controls, closed } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::session_curve_create::create_nurbs(degree, knots, controls, closed)?,
            }),
            ImportBrep { archive } => self.body_insert(migrate::decode_v2_json(&archive)?),
            ImportStep { text } => self.body_insert(step_io::read_step(&text)?),
            Remove { entity } => {
                let before = self
                    .entities
                    .get(&entity)
                    .cloned()
                    .ok_or_else(|| KernelSessionErrorV2::MissingEntity(entity.clone()))?;
                Ok(Some(EntityEdit::single(entity, Some(before), None, None)))
            }
            SetPlacement { entity, placement } => {
                let body = self.body(&entity)?;
                let placement = checked_placement(placement)?;
                if body.placement == placement {
                    return Ok(None);
                }
                let mut body = body.clone();
                body.placement = placement;
                let after = Some(std::sync::Arc::new(KernelEntityV2::Body { body }));
                Ok(Some(EntityEdit::single(
                    entity.clone(),
                    self.entities.get(&entity).cloned(),
                    after,
                    None,
                )))
            }
            Move {
                body,
                world_displacement,
            } => self.transform_body(body, |b| {
                transform::move_body(b, world_displacement, GEOMETRY_TOLERANCE)
            }),
            Rotate {
                body,
                world_pivot,
                world_axis,
                radians,
            } => self.transform_body(body, |b| {
                transform::rotate_body(b, world_pivot, world_axis, radians, GEOMETRY_TOLERANCE)
            }),
            Scale1d {
                body,
                local_pivot,
                axis,
                factor,
            } => self.transform_body(body, |b| {
                transform::scale_1d(b, local_pivot, axis.into(), factor, GEOMETRY_TOLERANCE)
            }),
            Scale2d {
                body,
                local_pivot,
                axes,
                factors,
            } => self.transform_body(body, |b| {
                transform::scale_2d(
                    b,
                    local_pivot,
                    axes.map(Into::into),
                    factors,
                    GEOMETRY_TOLERANCE,
                )
            }),
            Scale3d {
                body,
                local_pivot,
                factors,
            } => self.transform_body(body, |b| {
                transform::scale_3d(b, local_pivot, factors, GEOMETRY_TOLERANCE)
            }),
            Mirror {
                body,
                local_axis,
                local_plane_coordinate,
            } => self.transform_body(body, |b| {
                transform::mirror_body(
                    b,
                    local_axis.into(),
                    local_plane_coordinate,
                    GEOMETRY_TOLERANCE,
                )
            }),
            Copy { body, new_body } => {
                let id = EntityIdV2::from(&new_body);
                valid_id(&id.0, "entity")?;
                if self.allocated.contains(&id) {
                    return Err(KernelSessionErrorV2::DuplicateEntity(id));
                }
                let result = transform::copy_body(
                    self.body(&EntityIdV2::from(&body))?,
                    new_body,
                    GEOMETRY_TOLERANCE,
                )?;
                if EntityIdV2::from(&result.body.id) != id {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "new_body",
                        reason: "copy returned a different stable body ID".into(),
                    }
                    .into());
                }
                Ok(Some(EntityEdit::single(
                    id,
                    None,
                    Some(std::sync::Arc::new(KernelEntityV2::Body { body: result.body })),
                    Some(result.evolution),
                )))
            }
            ArrayLinear{body,new_bodies,world_step}=>self.prepare_array_linear(body,new_bodies,world_step),
            ArrayPolar{body,new_bodies,world_pivot,world_axis,quarter_turn_step}=>self.prepare_array_polar(body,new_bodies,world_pivot,world_axis,quarter_turn_step),
            ArrayCrv{body,new_bodies,rail}=>self.prepare_array_crv(body,new_bodies,rail),
            OffsetFace {
                target,
                signed_distance,
            } => self.edit_body(target.body, |b| {
                edit::offset_face(b, &target.face, signed_distance, GEOMETRY_TOLERANCE)
            }),
            PartitionFaceRect{target,min_uv,max_uv,new_face}=>{
                valid_id(&new_face.0,"partition face")?;
                self.edit_body(target.body,|b| super::fillet::planar_wall_opening::partition_rectangle(b,&target.face,min_uv,max_uv,new_face,GEOMETRY_TOLERANCE))
            }
            InsetFace{target,distance,new_face}=>{
                valid_id(&new_face.0,"inset face")?;
                self.edit_body(target.body,|b| super::fillet::planar_wall_opening::inset_rectangle(b,&target.face,distance,new_face,GEOMETRY_TOLERANCE))
            }
            PushPull {
                target,
                signed_distance,
            } => self.edit_body(target.body, |b| {
                edit::push_pull_face(b, &target.face, signed_distance, GEOMETRY_TOLERANCE)
            }),
            PushPullWithMode{target,signed_distance,mode}=>self.edit_body(target.body,|b|match mode{
                super::command::KernelPushPullModeV2::Extrude=>edit::push_pull_partition_extrude(b,&target.face,signed_distance,GEOMETRY_TOLERANCE),
                super::command::KernelPushPullModeV2::Extend=>edit::push_pull_extend(b,&target.face,signed_distance,GEOMETRY_TOLERANCE),
            }),
            MoveEdge {
                target,
                local_displacement,
            } => self.edit_body(target.body, |b| {
                edit::move_edge(b, &target.edge, local_displacement, GEOMETRY_TOLERANCE)
            }),
            Cap { target, new_face } => self.edit_body(target.body, |b| {
                edit::cap(b, &target.edge, new_face, GEOMETRY_TOLERANCE)
            }),
            FilletEdge { target, radius, new_face } => {
                valid_id(&new_face.0, "fillet face")?;
                self.edit_body(target.body, |b| {
                    super::fillet::edge_fillet::fillet_edge(
                        b, &target.edge, radius, new_face, GEOMETRY_TOLERANCE,
                    )
                })
            }
            FilletEdgeChain { body, edges, radius, new_face } => {
                valid_id(&new_face.0, "fillet chain face")?;
                if !(2..=super::fillet::edge_chain::MAX_CHAIN_EDGES).contains(&edges.len()) {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "edge chain",
                        reason: format!("expected 2 to {} connected edges", super::fillet::edge_chain::MAX_CHAIN_EDGES),
                    }.into());
                }
                let mut unique = BTreeSet::new();
                for member in &edges {
                    valid_id(&member.0, "edge chain")?;
                    if !unique.insert(member) {
                        return Err(BrepV2Error::InvalidParameter {
                            field: "edge chain",
                            reason: "duplicate selected topology ID".into(),
                        }.into());
                    }
                }
                self.edit_body(body, |b| super::fillet::edge_chain::fillet_edge_chain(
                    b, &edges, radius, new_face, GEOMETRY_TOLERANCE,
                ))
            }
            VariableFilletEdge { target, start_radius, end_radius, new_face } => {
                valid_id(&new_face.0, "variable fillet face")?;
                let law = super::fillet::variable_fillet::SectionRadiusLawV2 { start_radius, end_radius };
                self.edit_body(target.body, |b| {
                    super::fillet::variable_fillet::variable_section_fillet_edge(
                        b, &target.edge, law, new_face, GEOMETRY_TOLERANCE,
                    )
                })
            }
            ChamferEdge { target, distance, new_face } => {
                valid_id(&new_face.0, "chamfer face")?;
                self.edit_body(target.body, |b| {
                    super::fillet::edge_chamfer::chamfer_edge(
                        b, &target.edge, distance, new_face, GEOMETRY_TOLERANCE,
                    )
                })
            }
            ChamferEdgeStar {body,members,corner_face} => {
                for m in &members {valid_id(&m.edge.0,"chamfer star rail")?;valid_id(&m.new_face.0,"chamfer star face")?;}
                if let Some(face)=corner_face {valid_id(&face.0,"chamfer miter face")?;self.edit_body(body,|b|super::fillet::edge_chamfer::chamfer_edge_star_miter(b,&members,face,GEOMETRY_TOLERANCE))}else{self.edit_body(body,|b|super::fillet::edge_chamfer::chamfer_edge_star(b,&members,GEOMETRY_TOLERANCE))}
            }
            ShellSolid { body, inward_thickness, boundary } => {
                use super::command::ShellBoundaryV2;
                match boundary {
                    ShellBoundaryV2::Sealed { void_shell } => {
                        valid_id(&void_shell.0, "void shell")?;
                        self.edit_body(body, |b| super::fillet::shell_offset::shell_solid(
                            b, void_shell, inward_thickness, GEOMETRY_TOLERANCE,
                        ))
                    }
                    ShellBoundaryV2::Open { opening_faces } => {
                        if opening_faces.is_empty() {
                            return Err(BrepV2Error::InvalidParameter {
                                field: "opening_faces",
                                reason: "open shelling requires at least one face".into(),
                            }.into());
                        }
                        self.edit_body(body, |b| super::fillet::shell_open_faces::shell_open_faces(
                            b, &opening_faces, inward_thickness, GEOMETRY_TOLERANCE,
                        ))
                    }
                }
            }
            ShellWithOpenings { body, opening_faces, inward_thickness } => {
                if !(1..=64).contains(&opening_faces.len()) {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "opening faces",
                        reason: "expected 1 to 64 opening faces".into(),
                    }.into());
                }
                let mut unique = BTreeSet::new();
                for member in &opening_faces {
                    valid_id(&member.0, "opening faces")?;
                    if !unique.insert(member) {
                        return Err(BrepV2Error::InvalidParameter {
                            field: "opening faces",
                            reason: "duplicate selected topology ID".into(),
                        }.into());
                    }
                }
                self.edit_body(body, |b| super::fillet::shell_openings::shell_openings(
                    b, &opening_faces, inward_thickness, GEOMETRY_TOLERANCE,
                ))
            }
            ShellBetween { body, void_shell, inward, outward } => {
                valid_id(&void_shell.0, "void shell")?;
                self.edit_body(body, |b| super::fillet::shell_offset::shell_solid_between(
                    b, void_shell, inward, outward, GEOMETRY_TOLERANCE,
                ))
            }
            ShellSupportOffsets { body, void_shell, supports } => {
                valid_id(&void_shell.0, "void shell")?;
                self.edit_body(body, |b| super::fillet::shell_offset::shell_solid_with_supports(
                    b, void_shell, &supports, GEOMETRY_TOLERANCE,
                ))
            }
            ShellSupportOffsetsWithOpenings { body, opening_faces, supports } => {
                if !(1..=64).contains(&opening_faces.len()) {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "opening faces",
                        reason: "expected 1 to 64 opening faces".into(),
                    }.into());
                }
                for id in &opening_faces {
                    valid_id(&id.0, "opening face")?;
                }
                self.edit_body(body, |b| {
                    super::fillet::shell_offset::shell_solid_with_supports_and_openings(
                        b, &opening_faces, &supports, GEOMETRY_TOLERANCE,
                    )
                })
            }
            OffsetSolid { body, signed_distance } => self.edit_body(body, |b| {
                super::fillet::shell_offset::offset_solid(b, signed_distance, GEOMETRY_TOLERANCE)
            }),
            SplitPlane {
                body,
                local_plane,
                negative_body,
                positive_body,
                section_face,
            } => self.prepare_split(
                body,
                local_plane.into(),
                negative_body,
                positive_body,
                section_face,
            ),
            Undo {}
            | Redo {}
            | Preview { .. }
            | CommitPreview { .. }
            | CancelPreview { .. }
            | ExportStep { .. }
            | MassProperties { .. }
            | PlanarQuery { .. }
            | Distance { .. } => Err(KernelSessionErrorV2::NotPreviewable),
        }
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
        }))
    }

    fn replace(&mut self, edit: &EntityEdit, reverse: bool) {
        // The entire prepared delta was proven before publishing any slot,
        // and no fallible geometry or access to external state follows.
        if let Some(document) = &edit.document {
            self.document = if reverse { None } else { Some(Arc::clone(document)) };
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
        let change = edit.change(false);
        for r in &edit.records {
            if r.before.is_none() {
                self.allocated.insert(r.id.clone());
            }
            if let Some(body) = r.after.as_deref().and_then(KernelEntityV2::body) {
                self.allocated_topology.extend(topology_refs(body));
            }
        }
        self.replace(&edit, false);
        self.undo.push(edit);
        self.redo.clear();
        self.finish_change(revision);
        KernelOutputV2::Edited { change }
    }

    fn undo(&mut self) -> Result<KernelOutputV2> {
        let revision = advance(self.revision)?;
        let edit = self.undo.pop().ok_or(KernelSessionErrorV2::NoUndo)?;
        let change = edit.change(true);
        self.replace(&edit, true);
        self.redo.push(edit);
        self.finish_change(revision);
        Ok(KernelOutputV2::Edited { change })
    }

    fn redo(&mut self) -> Result<KernelOutputV2> {
        let revision = advance(self.revision)?;
        let edit = self.redo.pop().ok_or(KernelSessionErrorV2::NoRedo)?;
        let change = edit.change(false);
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
mod history_checkpoint {
    use super::*;
    use serde::{
        de::{value::MapAccessDeserializer, MapAccess, Visitor},
        Deserialize, Deserializer, Serialize,
    };

    const SCHEMA: &str = "tomo.session-history/1";
    const CURVE_SCHEMA: &str = "tomo.session-history/2";
    const ANALYTIC_CURVE_SCHEMA: &str = "tomo.session-history/3";
    const DOCUMENT_SCHEMA: &str = "tomo.session-history/4";

    /// Struct derives also accept positional arrays. Check the format at each
    /// map boundary instead of round-tripping the archive through JSON Values.
    #[derive(Serialize)]
    #[serde(transparent)]
    struct Named<T>(T);

    impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            struct NamedVisitor<T>(std::marker::PhantomData<T>);

            impl<'de, T: Deserialize<'de>> Visitor<'de> for NamedVisitor<T> {
                type Value = Named<T>;

                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("a named checkpoint record")
                }

                fn visit_map<M: MapAccess<'de>>(
                    self,
                    map: M,
                ) -> std::result::Result<Self::Value, M::Error> {
                    T::deserialize(MapAccessDeserializer::new(map)).map(Named)
                }
            }

            d.deserialize_map(NamedVisitor(std::marker::PhantomData))
        }
    }

    // Unlike the implicit Option rule, this field must exist, even when null.
    fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        d: D,
    ) -> std::result::Result<Option<T>, D::Error> {
        Option::deserialize(d)
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Archive {
        schema: String,
        revision: u64,
        /// Chronological edit count applied to produce the current scene.
        cursor: usize,
        snapshots: Vec<Named<Snapshot>>,
        edits: Vec<Named<Edit>>,
        current: Vec<usize>,
        allocated: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_refs")]
        allocated_topology: Vec<TopologyRef>,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum Snapshot {
        /// Original wire bytes go through the same strict streaming reader
        /// as ImportBrep; never erase duplicate/missing nested body fields.
        Body { archive: String },
        Line {
            id: EntityIdV2,
            start: [f64; 3],
            end: [f64; 3],
        },
        NurbsCurve {
            id: EntityIdV2,
            degree: usize,
            knots: Vec<f64>,
            controls: Vec<[f64; 4]>,
            closed: bool,
        },
        Circle {
            id: EntityIdV2,
            frame: [[f64; 3]; 4],
            radius: f64,
        },
        Arc {
            id: EntityIdV2,
            frame: [[f64; 3]; 4],
            radius: f64,
            angles: [f64; 2],
        },
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Edit {
        records: Vec<Named<Delta>>,
        #[serde(deserialize_with = "read_evolution")]
        evolution: Option<TopologyEvolution>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present_document"
        )]
        document: Option<Named<DocumentGraphV2>>,
    }

    fn present_document<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Option<Named<DocumentGraphV2>>, D::Error> {
        Named::deserialize(d).map(Some)
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Delta {
        id: EntityIdV2,
        #[serde(deserialize_with = "nullable")]
        before: Option<usize>,
        #[serde(deserialize_with = "nullable")]
        after: Option<usize>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadRef {
        body: BodyId,
        entity: Named<TopologyId>,
    }

    impl From<Named<ReadRef>> for TopologyRef {
        fn from(Named(r): Named<ReadRef>) -> Self {
            Self {
                body: r.body,
                entity: r.entity.0,
            }
        }
    }

    fn read_ref<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<TopologyRef, D::Error> {
        Named::<ReadRef>::deserialize(d).map(Into::into)
    }

    fn read_refs<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Vec<TopologyRef>, D::Error> {
        Vec::<Named<ReadRef>>::deserialize(d).map(|rows| rows.into_iter().map(Into::into).collect())
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadPreserved {
        #[serde(deserialize_with = "read_ref")]
        from: TopologyRef,
        #[serde(deserialize_with = "read_ref")]
        to: TopologyRef,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadSplit {
        #[serde(deserialize_with = "read_ref")]
        from: TopologyRef,
        #[serde(deserialize_with = "read_refs")]
        into: Vec<TopologyRef>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadMerged {
        #[serde(deserialize_with = "read_refs")]
        from: Vec<TopologyRef>,
        #[serde(deserialize_with = "read_ref")]
        into: TopologyRef,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadEvolution {
        preserved: Vec<Named<ReadPreserved>>,
        split: Vec<Named<ReadSplit>>,
        merged: Vec<Named<ReadMerged>>,
        #[serde(deserialize_with = "read_refs")]
        created: Vec<TopologyRef>,
        #[serde(deserialize_with = "read_refs")]
        deleted: Vec<TopologyRef>,
    }

    fn read_evolution<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Option<TopologyEvolution>, D::Error> {
        nullable::<D, Named<ReadEvolution>>(d).map(|e| {
            e.map(|Named(e)| TopologyEvolution {
                preserved: e
                    .preserved
                    .into_iter()
                    .map(|Named(p)| PreservedTopology {
                        from: p.from,
                        to: p.to,
                    })
                    .collect(),
                split: e
                    .split
                    .into_iter()
                    .map(|Named(p)| SplitTopology {
                        from: p.from,
                        into: p.into,
                    })
                    .collect(),
                merged: e
                    .merged
                    .into_iter()
                    .map(|Named(p)| MergedTopology {
                        from: p.from,
                        into: p.into,
                    })
                    .collect(),
                created: e.created,
                deleted: e.deleted,
            })
        })
    }

    fn invalid(reason: &str) -> KernelSessionErrorV2 {
        BrepV2Error::InvalidParameter {
            field: "history checkpoint",
            reason: reason.into(),
        }
        .into()
    }

    fn check(condition: bool, reason: &str) -> Result<()> {
        if condition {
            Ok(())
        } else {
            Err(invalid(reason))
        }
    }

    fn frame_components(frame: &tomo_geom::Plane) -> [[f64; 3]; 4] {
        [frame.origin, frame.x_axis, frame.y_axis, frame.normal]
            .map(|v| [v.x, v.y, v.z])
    }

    fn analytic_frame(components: [[f64; 3]; 4]) -> tomo_geom::Plane {
        let [origin, x_axis, y_axis, normal] = components.map(|[x, y, z]| Vec3::new(x, y, z));
        tomo_geom::Plane { origin, x_axis, y_axis, normal }
    }

    fn snapshot_schema(snapshots: &[Named<Snapshot>]) -> &'static str {
        let mut ordinary_nurbs = false;
        for s in snapshots {
            match s.0 {
                Snapshot::Circle { .. } | Snapshot::Arc { .. } => return ANALYTIC_CURVE_SCHEMA,
                Snapshot::NurbsCurve { .. } => ordinary_nurbs = true,
                _ => {}
            }
        }
        if ordinary_nurbs { CURVE_SCHEMA } else { SCHEMA }
    }

    impl Snapshot {
        fn encode(entity: &KernelEntityV2) -> Result<Self> {
            let xyz = |p: &Vec3| [p.x, p.y, p.z];
            match entity {
                KernelEntityV2::Body { body } => Ok(Self::Body {
                    archive: serde_json::to_string(body).map_err(BrepV2Error::from)?,
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Line { start, end },
                } => Ok(Self::Line {
                    id: id.clone(),
                    start: xyz(start),
                    end: xyz(end),
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::NurbsCurve { curve },
                } => Ok(Self::NurbsCurve {
                    id: id.clone(),
                    degree: curve.degree,
                    knots: curve.knots.clone(),
                    controls: curve
                        .control_points
                        .iter()
                        .map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight])
                        .collect(),
                    closed: curve.closed,
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Circle { frame, radius },
                } => Ok(Self::Circle {
                    id: id.clone(),
                    frame: frame_components(frame),
                    radius: *radius,
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Arc { frame, radius, angles },
                } => Ok(Self::Arc {
                    id: id.clone(),
                    frame: frame_components(frame),
                    radius: *radius,
                    angles: [angles.min, angles.max],
                }),
                KernelEntityV2::Curve { .. } => Err(invalid("unsupported standalone curve")),
            }
        }
        fn decode(self) -> Result<StoredEntity> {
            let entity = match self {
                Self::Body { archive } => {
                    let body = migrate::decode_v2_json(&archive)?;
                    checked_placement(body.placement)?;
                    validate::validate(&body, GEOMETRY_TOLERANCE)?;
                    KernelEntityV2::Body { body }
                }
                Self::Line {
                    id,
                    start: [x, y, z],
                    end: [u, v, w],
                } => {
                    let (start, end) = (Vec3::new(x, y, z), Vec3::new(u, v, w));
                    check(
                        distance(start, end)? > GEOMETRY_TOLERANCE,
                        "collapsed line snapshot",
                    )?;
                    KernelEntityV2::Curve {
                        id,
                        curve: Curve3D::Line { start, end },
                    }
                }
                Self::NurbsCurve {
                    id,
                    degree,
                    knots,
                    controls,
                    closed,
                } => {
                    let curve = crate::curve::NurbsCurve::unchecked(
                        degree,
                        knots,
                        controls
                            .into_iter()
                            .map(|[x, y, z, w]| {
                                crate::curve::ControlPoint::new(Vec3::new(x, y, z), w)
                            })
                            .collect(),
                        closed,
                    );
                    let curve = Curve3D::NurbsCurve { curve };
                    checked_import_curve(&curve)?;
                    KernelEntityV2::Curve { id, curve }
                }
                Self::Circle { id, frame, radius } => {
                    let curve = Curve3D::Circle { frame: analytic_frame(frame), radius };
                    checked_import_curve(&curve)?;
                    KernelEntityV2::Curve { id, curve }
                }
                Self::Arc { id, frame, radius, angles: [min, max] } => {
                    let curve = Curve3D::Arc {
                        frame: analytic_frame(frame),
                        radius,
                        angles: crate::brep::v2::ParameterRange { min, max },
                    };
                    checked_import_curve(&curve)?;
                    KernelEntityV2::Curve { id, curve }
                }
            };
            valid_id(&entity.id().0, "snapshot entity")?;
            Ok(Arc::new(entity))
        }
    }

    /// Definition members have the identical strict geometry wire contract as
    /// editable session snapshots. In particular, body strings must pass the
    /// V2 streaming decoder; inline curve fields are named, not loose serde.
    pub(super) mod document_entity_codec {
        use super::*;
        use serde::{de::Error as _, ser::Error as _, Serializer};
        pub(in crate::brep::v2::session) fn serialize<S: Serializer>(
            entity: &KernelEntityV2,
            out: S,
        ) -> std::result::Result<S::Ok, S::Error> {
            Snapshot::encode(entity).map_err(S::Error::custom)?.serialize(out)
        }
        pub(in crate::brep::v2::session) fn deserialize<'de, D: Deserializer<'de>>(
            input: D,
        ) -> std::result::Result<KernelEntityV2, D::Error> {
            let Named(snapshot) = Named::<Snapshot>::deserialize(input)?;
            let entity = snapshot.decode().map_err(D::Error::custom)?;
            Arc::try_unwrap(entity).map_err(|_| D::Error::custom("unexpected shared definition snapshot"))
        }
    }

    impl KernelSessionV2 {
        /// Serializes committed entities, both history directions, the revision,
        /// and lifetime ID reservations, including discarded redo branches.
        /// An uncommitted preview is deliberately not saved.
        pub fn export_checkpoint_json(&self) -> Result<String> {
            let mut snapshots = Vec::new();
            let mut indices = BTreeMap::new();
            let mut intern = |entity: &StoredEntity| -> Result<usize> {
                if let Some(&i) = indices.get(&Arc::as_ptr(entity)) {
                    return Ok(i);
                }
                let i = snapshots.len();
                snapshots.push(Named(Snapshot::encode(entity.as_ref())?));
                indices.insert(Arc::as_ptr(entity), i);
                Ok(i)
            };
            let mut edits = Vec::new();
            for edit in self.undo.iter().chain(self.redo.iter().rev()) {
                let mut records = Vec::new();
                for row in &edit.records {
                    records.push(Named(Delta {
                        id: row.id.clone(),
                        before: row.before.as_ref().map(&mut intern).transpose()?,
                        after: row.after.as_ref().map(&mut intern).transpose()?,
                    }));
                }
                edits.push(Named(Edit {
                    records,
                    evolution: edit.authored_evolution.clone(),
                    document: edit.document.as_deref().map(|doc| Named(doc.graph().clone())),
                }));
            }
            let current = self
                .entities
                .values()
                .map(&mut intern)
                .collect::<Result<_>>()?;
            serde_json::to_string(&Archive {
                schema: if edits.iter().any(|Named(edit)| edit.document.is_some()) {
                    DOCUMENT_SCHEMA
                } else {
                    snapshot_schema(&snapshots)
                }
                .into(),
                revision: self.revision,
                cursor: self.undo.len(),
                snapshots,
                edits,
                current,
                allocated: self.allocated.iter().cloned().collect(),
                allocated_topology: self.allocated_topology.iter().map(topology_ref).collect(),
            })
            .map_err(|e| BrepV2Error::from(e).into())
        }

        /// Validate every snapshot and replay the retained timeline before
        /// returning a new document. Errors leave the caller's session alone.
        /// The host must supply a fresh incarnation, as for `new`; preview
        /// leases are neither serialized nor accepted from the old document.
        pub fn import_checkpoint_json(new_session: impl Into<String>, src: &str) -> Result<Self> {
            let mut session = Self::new(new_session)?;
            let Named(archive): Named<Archive> =
                serde_json::from_str(src).map_err(BrepV2Error::from)?;
            check(
                archive.schema == DOCUMENT_SCHEMA
                    || archive.schema == snapshot_schema(&archive.snapshots),
                "checkpoint schema does not match its snapshot kinds",
            )?;
            check(
                (archive.schema == DOCUMENT_SCHEMA)
                    == archive.edits.iter().any(|Named(e)| e.document.is_some()),
                "native graph checkpoint schema mismatch",
            )?;
            let count = archive.edits.len();
            check(archive.cursor <= count, "cursor out of bounds")?;
            let min_revision = (count as u64)
                .checked_add((count - archive.cursor) as u64)
                .ok_or_else(|| invalid("history count overflow"))?;
            check(
                (min_revision..=MAX_WIRE_COUNTER).contains(&archive.revision)
                    && archive.revision % 2 == archive.cursor as u64 % 2
                    && (count != 0 || archive.revision == 0),
                "revision inconsistent with history",
            )?;
            for id in archive.allocated {
                valid_id(&id.0, "allocated entity")?;
                check(session.allocated.insert(id), "duplicate allocated entity")?;
            }
            for TopologyRef { body, entity } in archive.allocated_topology {
                let name = match &entity {
                    TopologyId::Body(id) => {
                        check(id == &body, "body reservation owner mismatch")?;
                        &id.0
                    }
                    TopologyId::Shell(id) => &id.0,
                    TopologyId::Face(id) => &id.0,
                    TopologyId::Loop(id) => &id.0,
                    TopologyId::Coedge(id) => &id.0,
                    TopologyId::Edge(id) => &id.0,
                    TopologyId::Vertex(id) => &id.0,
                };
                // Topology names come from authored bodies. Match the exact
                // B-Rep validator's rules rather than narrowing valid documents.
                check(!name.trim().is_empty(), "empty topology identifier")?;
                check(
                    session.allocated.contains(&EntityIdV2::from(&body)),
                    "unreserved topology owner",
                )?;
                check(
                    session.allocated_topology.insert((body, entity)),
                    "duplicate topology reservation",
                )?;
            }
            for (owner, _) in &session.allocated_topology {
                check(
                    session
                        .allocated_topology
                        .contains(&(owner.clone(), TopologyId::Body(owner.clone()))),
                    "missing owner body reservation",
                )?;
            }
            let pool: Vec<_> = archive
                .snapshots
                .into_iter()
                .map(|Named(snapshot)| snapshot.decode())
                .collect::<Result<_>>()?;
            let topo: Vec<_> = pool
                .iter()
                .map(|e| e.body().map(topology_refs).unwrap_or_default())
                .collect();
            let mut used = vec![false; pool.len()];
            let mut live: BTreeMap<EntityIdV2, usize> = BTreeMap::new();
            let mut seen = BTreeSet::new();
            let mut seen_topo = BTreeSet::new();
            let mut timeline = Vec::new();
            let mut at_cursor = BTreeMap::new();
            let mut document_at_cursor = None;
            let mut live_document: Option<Arc<ValidatedDocumentV2>> = None;
            for (idx, Named(edit)) in archive.edits.into_iter().enumerate() {
                let doc = edit.document
                    .map(|Named(g)| ValidatedDocumentV2::build(g))
                    .transpose()?
                    .map(Arc::new);
                check(!edit.records.is_empty() || doc.is_some(), "empty transaction")?;
                if let Some(graph) = &doc {
                    check(live_document.is_none() && edit.evolution.is_none(),
                        "document graph cannot be overwritten or author unrelated topology evolution")?;
                    check(
                        edit.records.iter().all(|Named(r)| r.before.is_none() && r.after.is_some())
                            && edit.records.iter().map(|Named(r)| r.id.clone()).collect::<BTreeSet<_>>() == graph.model_ids,
                        "document graph and imported root geometry disagree",
                    )?;
                }
                let mut ids = BTreeSet::new();
                let mut records = Vec::new();
                for Named(row) in &edit.records {
                    check(ids.insert(&row.id), "duplicate entity in transaction")?;
                    check(
                        live.get(&row.id).copied() == row.before,
                        "broken history chain",
                    )?;
                    check(
                        session.allocated.contains(&row.id),
                        "unreserved history entity",
                    )?;
                    check(row.before.is_some() || row.after.is_some(), "empty record")?;
                    check(
                        row.after.is_some() || !live_document.as_ref().is_some_and(|d| d.model_ids.contains(&row.id)),
                        "checkpoint removed a native document-linked object",
                    )?;
                    if row.before.is_none() {
                        check(seen.insert(row.id.clone()), "reused retired entity")?;
                    }
                    for slot in [row.before, row.after].into_iter().flatten() {
                        let entity = pool
                            .get(slot)
                            .ok_or_else(|| invalid("dangling snapshot index"))?;
                        check(entity.id() == row.id, "record identity mismatch")?;
                        used[slot] = true;
                    }
                    if let Some(after) = row.after {
                        if let Some(before) = row.before {
                            check(
                                pool[before].body().is_some() == pool[after].body().is_some(),
                                "changed entity kind",
                            )?;
                        }
                        for key in &topo[after] {
                            check(
                                session.allocated_topology.contains(key),
                                "unreserved topology",
                            )?;
                            if !row.before.is_some_and(|before| topo[before].contains(key)) {
                                check(seen_topo.insert(key.clone()), "reused retired topology")?;
                            }
                        }
                    }
                    records.push(RecordDelta {
                        id: row.id.clone(),
                        before: row.before.map(|i| pool[i].clone()),
                        after: row.after.map(|i| pool[i].clone()),
                    });
                }
                // Multi-operand edits may retain an unchanged participant for
                // ancestry, but a whole no-op must not advance the revision.
                check(
                    doc.is_some() || records.iter().any(|r| r.before != r.after),
                    "no-op transaction",
                )?;
                if let Some(e) = &edit.evolution {
                    let same_kind = |a: &TopologyRef, b: &TopologyRef| {
                        std::mem::discriminant(&a.entity) == std::mem::discriminant(&b.entity)
                    };
                    check(
                        e.preserved.iter().all(|v| same_kind(&v.from, &v.to))
                            && e.split.iter().all(|v| {
                                v.into.len() >= 2 && v.into.iter().all(|to| same_kind(&v.from, to))
                            })
                            && e.merged.iter().all(|v| {
                                v.from.len() >= 2
                                    && v.from.iter().all(|from| same_kind(from, &v.into))
                            }),
                        "invalid topology evolution kinds or cardinality",
                    )?;
                    let before: BTreeSet<_> = edit
                        .records
                        .iter()
                        .filter_map(|Named(r)| r.before)
                        .flat_map(|i| topo[i].iter().cloned())
                        .collect();
                    let mut from = BTreeSet::new();
                    for r in e
                        .preserved
                        .iter()
                        .map(|p| &p.from)
                        .chain(e.split.iter().map(|p| &p.from))
                        .chain(e.merged.iter().flat_map(|p| &p.from))
                        .chain(&e.deleted)
                    {
                        let key = (r.body.clone(), r.entity.clone());
                        check(
                            live.get(&EntityIdV2::from(&r.body))
                                .is_some_and(|i| topo[*i].contains(&key))
                                && from.insert(key),
                            "unknown or duplicate source in topology evolution",
                        )?;
                    }
                    if from != before {
                        // Copy is the one existing authored operation that
                        // names a read-only participant. Prove the relationship
                        // instead of trusting extra references in the archive.
                        let [Named(r)] = edit.records.as_slice() else {
                            return Err(invalid("foreign source in topology evolution"));
                        };
                        let source = e
                            .preserved
                            .first()
                            .and_then(|v| live.get(&EntityIdV2::from(&v.from.body)))
                            .and_then(|i| pool[*i].body());
                        let Some((old, new)) = source.zip(r.after.and_then(|i| pool[i].body()))
                        else {
                            return Err(invalid("missing source topology in evolution"));
                        };
                        check(r.before.is_none(), "foreign source in topology evolution")?;
                        let copy = transform::copy_body(old, new.id.clone(), GEOMETRY_TOLERANCE)?;
                        check(
                            &copy.body == new && &copy.evolution == e,
                            "invalid copy topology evolution",
                        )?;
                    }
                }
                for Named(row) in &edit.records {
                    if let Some(i) = row.after {
                        live.insert(row.id.clone(), i);
                    } else {
                        live.remove(&row.id);
                    }
                }
                if let Some(e) = &edit.evolution {
                    let after: BTreeSet<_> = edit
                        .records
                        .iter()
                        .filter_map(|Named(r)| r.after)
                        .flat_map(|i| topo[i].iter().cloned())
                        .collect();
                    let mut to = BTreeSet::new();
                    for r in e
                        .preserved
                        .iter()
                        .map(|p| &p.to)
                        .chain(e.split.iter().flat_map(|p| &p.into))
                        .chain(e.merged.iter().map(|p| &p.into))
                        .chain(&e.created)
                    {
                        let key = (r.body.clone(), r.entity.clone());
                        check(to.insert(key), "duplicate result in topology evolution")?;
                    }
                    check(
                        to == after,
                        "unexpected or missing result in topology evolution",
                    )?;
                }
                if let Some(g) = &doc {
                    live_document = Some(Arc::clone(g));
                }
                if idx + 1 == archive.cursor {
                    at_cursor = live.clone();
                    document_at_cursor = live_document.clone();
                }
                timeline.push(EntityEdit {
                    records,
                    authored_evolution: edit.evolution,
                    document: doc,
                });
            }
            check(used.iter().all(|used| *used), "unreferenced snapshot")?;
            // With no extra undo/redo transitions there cannot have been
            // a discarded branch with additional reserved handles.
            if archive.revision == min_revision {
                check(
                    seen == session.allocated && seen_topo == session.allocated_topology,
                    "orphan allocation without a discarded branch",
                )?;
            }
            check(
                archive
                    .current
                    .iter()
                    .copied()
                    .eq(at_cursor.values().copied()),
                "current scene disagrees with history cursor",
            )?;
            session.entities = at_cursor
                .into_iter()
                .map(|(k, i)| (k, pool[i].clone()))
                .collect();
            session.document = document_at_cursor;
            session.redo = timeline.split_off(archive.cursor);
            session.redo.reverse();
            session.undo = timeline;
            session.revision = archive.revision;
            Ok(session)
        }
    }
}

#[cfg(test)]
#[path = "session_checkpoint_tests.rs"]
mod checkpoint_tests;

#[cfg(test)]
#[path = "session_fillet_tests.rs"]
mod fillet_command_tests;
