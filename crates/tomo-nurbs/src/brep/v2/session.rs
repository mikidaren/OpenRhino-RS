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

const GEOMETRY_TOLERANCE: f64 = 1e-9;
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
                let after = Some(Arc::new(KernelEntityV2::Body { body }));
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
                    Some(Arc::new(KernelEntityV2::Body { body: result.body })),
                    Some(result.evolution),
                )))
            }
            OffsetFace {
                target,
                signed_distance,
            } => self.edit_body(target.body, |b| {
                edit::offset_face(b, &target.face, signed_distance, GEOMETRY_TOLERANCE)
            }),
            PushPull {
                target,
                signed_distance,
            } => self.edit_body(target.body, |b| {
                edit::push_pull_face(b, &target.face, signed_distance, GEOMETRY_TOLERANCE)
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
        }))
    }

    fn replace(&mut self, edit: &EntityEdit, reverse: bool) {
        // The entire prepared delta was proven before publishing any slot,
        // and no fallible geometry or access to external state follows.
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
