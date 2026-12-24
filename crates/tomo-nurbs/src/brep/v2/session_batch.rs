//! One prepared delta for mixed loose geometry, authored root geometry and
//! linked occurrence edits. A failed stage never publishes any slot or ID.
use super::super::projection::Dyadic;
use super::session_batch_types::*;
use super::session_document::{
    self as doc, DocumentGeometryV2, DocumentIdV2, DocumentInstanceV2, DocumentObjectModeV2,
    DocumentObjectV2, DocumentOwnerV2,
};
use super::*;

fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "mixed batch",
        reason: reason.into(),
    }
    .into()
}
fn check_visible_root(graph: &DocumentGraphV2, row: &DocumentObjectV2) -> Result<()> {
    if !matches!(row.owner, DocumentOwnerV2::Model) || row.mode != DocumentObjectModeV2::Normal {
        return Err(invalid("batch root is hidden, locked or definition-owned"));
    }
    let state = doc::effective_layer_state(graph, &row.layer)?;
    if !state.visible || state.locked {
        return Err(invalid("batch root layer is hidden or locked"));
    }
    Ok(())
}
enum Selected<'a> {
    Entity {
        record: &'a StoredEntity,
        linked: Option<&'a DocumentObjectV2>,
    },
    Instance(&'a DocumentInstanceV2),
}
struct Selection<'a> {
    session: &'a KernelSessionV2,
    graph: Option<&'a DocumentGraphV2>,
    objects: BTreeMap<&'a EntityIdV2, &'a DocumentObjectV2>,
    instances: BTreeMap<&'a DocumentIdV2, &'a DocumentInstanceV2>,
}
impl<'a> Selection<'a> {
    fn new(session: &'a KernelSessionV2) -> Self {
        let graph = session.document_graph();
        let mut objects = BTreeMap::new();
        let mut instances = BTreeMap::new();
        if let Some(g) = graph {
            for r in &g.objects {
                if let DocumentGeometryV2::SessionEntity { id } = &r.geometry {
                    objects.insert(id, r);
                }
            }
            for r in &g.instances {
                instances.insert(&r.id, r);
            }
        }
        Self {
            session,
            graph,
            objects,
            instances,
        }
    }
    fn select(&self, target: &BatchTargetV2) -> Result<Selected<'a>> {
        match target {
            BatchTargetV2::Entity { id } => {
                let record = self
                    .session
                    .entities
                    .get(id)
                    .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
                let linked = self.objects.get(id).copied();
                if let Some(row) = linked {
                    check_visible_root(
                        self.graph
                            .ok_or_else(|| invalid("document graph missing"))?,
                        row,
                    )?;
                }
                Ok(Selected::Entity { record, linked })
            }
            BatchTargetV2::Instance { id } => {
                let row = self
                    .instances
                    .get(id)
                    .copied()
                    .ok_or_else(|| invalid("batch occurrence does not exist"))?;
                doc::batch_occurrence::check_batch_instance_editable(
                    self.graph
                        .ok_or_else(|| invalid("document graph missing"))?,
                    row,
                )?;
                Ok(Selected::Instance(row))
            }
        }
    }
}
fn check_targets(targets: &[BatchTargetV2]) -> Result<()> {
    if !(1..=MAX_BATCH_TARGETS).contains(&targets.len())
        || targets.iter().collect::<BTreeSet<_>>().len() != targets.len()
    {
        return Err(invalid("expected distinct 1 to 256 batch targets"));
    }
    Ok(())
}
fn work_count(record: &KernelEntityV2) -> usize {
    match record {
        KernelEntityV2::Body { body } => topology_refs(body).len(),
        KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        } => curve.control_points.len(),
        _ => 1,
    }
}
fn add_work(total: &mut usize, more: usize) -> Result<()> {
    *total = total
        .checked_add(more)
        .ok_or_else(|| invalid("batch geometry work overflow"))?;
    if *total > MAX_BATCH_WORK {
        return Err(invalid("batch geometry work budget"));
    }
    Ok(())
}
fn normalized(op: BatchTransformV2) -> Result<BatchTransformV2> {
    match op {
        BatchTransformV2::ScaleReference {
            world_pivot,
            axes,
            reference_length,
            target_length,
        } => {
            if !axes.iter().any(|x| *x)
                || !reference_length.is_finite()
                || !target_length.is_finite()
                || reference_length <= 0.
                || target_length <= 0.
            {
                return Err(invalid(
                    "scale reference lengths must be positive finite and axes nonempty",
                ));
            }
            let factor = Dyadic::from_f64(target_length)?
                .div_exact(Dyadic::from_f64(reference_length)?)?
                .to_f64()?;
            if factor <= 0. || !factor.is_finite() {
                return Err(invalid("invalid exact scale ratio"));
            }
            let v = axes.map(|yes| if yes { factor } else { 1. });
            Ok(BatchTransformV2::Scale {
                world_pivot,
                factors: Vec3::new(v[0], v[1], v[2]),
            })
        }
        x => Ok(x),
    }
}
fn transformed(record: &KernelEntityV2, op: &BatchTransformV2) -> Result<KernelEntityV2> {
    match record {
        KernelEntityV2::Point { id, point } => Ok(KernelEntityV2::Point {
            id: id.clone(), point: session_batch_curve::transform_batch_point(*point, op)?,
        }),
        KernelEntityV2::Body { body } => {
            let b = session_batch_body::transform_batch_body(body, op)?;
            checked_placement(b.placement)?;
            validate::validate(&b, GEOMETRY_TOLERANCE)?;
            if body.id != b.id || topology_refs(body) != topology_refs(&b) {
                return Err(invalid("in-place body transform changed topology identity"));
            }
            Ok(KernelEntityV2::Body { body: b })
        }
        KernelEntityV2::Curve { id, curve } => {
            let curve = session_batch_curve::transform_batch_curve(curve, op)?;
            checked_import_curve(&curve)?;
            Ok(KernelEntityV2::Curve {
                id: id.clone(),
                curve,
            })
        }
    }
}
fn copied(
    record: &KernelEntityV2,
    id: EntityIdV2,
    op: Option<&BatchTransformV2>,
) -> Result<KernelEntityV2> {
    let e = match record {
        KernelEntityV2::Point { point, .. } => KernelEntityV2::Point { id, point: *point },
        KernelEntityV2::Body { body } => KernelEntityV2::Body {
            body: transform::copy_body(body, BodyId(id.0), GEOMETRY_TOLERANCE)?.body,
        },
        KernelEntityV2::Curve { curve, .. } => KernelEntityV2::Curve {
            id,
            curve: curve.clone(),
        },
    };
    match op {
        Some(op) => transformed(&e, op),
        None => Ok(e),
    }
}
fn check_graph_scope(graph: &DocumentGraphV2) -> Result<()> {
    // Retain the writer's explicitly known empty History wrapper, never
    // mutate around opaque source structures with unverified references.
    if graph.source_omissions.len() > 1
        || graph
            .source_omissions
            .iter()
            .any(|o| o.type_code != 0x10000026 || o.byte_length != 12)
    {
        return Err(invalid(
            "batch graph edit requires complete authored metadata",
        ));
    }
    Ok(())
}
impl KernelSessionV2 {
    /// Apply the actual authored row and effective ancestor checks to direct
    /// subobject commands as well as mixed root selection. Read-only lookups
    /// remain unaffected.
    pub(super) fn check_editable_roots<'a>(&self, ids: impl IntoIterator<Item=&'a EntityIdV2>) -> Result<()> {
        let index = Selection::new(self);
        for id in ids { index.select(&BatchTargetV2::Entity { id:id.clone() })?; }
        Ok(())
    }
    pub(super) fn finish_batch(
        &self,
        records: Vec<RecordDelta>,
        candidate: Option<DocumentGraphV2>,
    ) -> Result<Option<EntityEdit>> {
        let mut ids = BTreeSet::new();
        if records.iter().any(|r| !ids.insert(r.id.clone())) {
            return Err(invalid("duplicate geometry record in batch"));
        }
        let doc = match candidate {
            Some(g) if self.document_graph() != Some(&g) => {
                check_graph_scope(&g)?;
                let graph = ValidatedDocumentV2::build(g)?;
                self.check_document_id_reservation(graph.graph())?;
                let old = self
                    .document
                    .as_ref()
                    .ok_or_else(|| invalid("batch cannot initialize graph"))?;
                let inserted = records
                    .iter()
                    .filter(|r| r.before.is_none() && r.after.is_some())
                    .map(|r| r.id.clone())
                    .collect();
                let removed = records
                    .iter()
                    .filter(|r| r.before.is_some() && r.after.is_none())
                    .map(|r| r.id.clone())
                    .collect();
                let updated = records
                    .iter()
                    .filter(|r| r.before.is_some() && r.after.is_some())
                    .map(|r| r.id.clone())
                    .collect();
                validate_batch_document_transition(old, &graph, &inserted, &removed, &updated)?;
                let mut live: BTreeSet<_> = self.entities.keys().cloned().collect();
                for r in &records {
                    if r.after.is_some() {
                        live.insert(r.id.clone());
                    } else {
                        live.remove(&r.id);
                    }
                }
                doc::verify_live_bindings(&graph, &live)?;
                Some(Arc::new(graph))
            }
            _ => None,
        };
        if doc.is_none() && records.is_empty() {
            return Ok(None);
        }
        let document_batch = doc.is_some();
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document_before: if document_batch {
                self.document.clone()
            } else {
                None
            },
            document_mutation: document_batch,
            document_batch,
            mixed_witness: None,
            document: doc,
        }))
    }
    pub(super) fn prepare_transform_batch(
        &self,
        targets: Vec<BatchTargetV2>,
        op: BatchTransformV2,
    ) -> Result<Option<EntityEdit>> {
        check_targets(&targets)?;
        let op = normalized(op)?;
        let index = Selection::new(self);
        let mut candidate = index.graph.cloned();
        let mut records = Vec::new();
        let mut work = 0;
        let mut occurrences = BTreeMap::new();
        for target in &targets {
            match index.select(target)? {
                Selected::Entity { record, .. } => {
                    add_work(&mut work, work_count(record))?;
                    let e = transformed(record, &op)?;
                    if &e != record.as_ref() {
                        records.push(RecordDelta {
                            id: e.id(),
                            before: Some(record.clone()),
                            after: Some(Arc::new(e)),
                        })
                    }
                }
                Selected::Instance(row) => {
                    add_work(&mut work, 1)?;
                    let g = index
                        .graph
                        .ok_or_else(|| invalid("missing occurrence graph"))?;
                    let changed = doc::batch_occurrence::transform_batch_instance(g, row, &op)?;
                    occurrences.insert(row.id.clone(), changed);
                }
            }
        }
        if let Some(g) = &mut candidate {
            for row in &mut g.instances {
                if let Some(r) = occurrences.remove(&row.id) {
                    *row = r
                }
            }
        }
        self.finish_batch(records, candidate)
    }
    pub(super) fn prepare_remove_batch(
        &self,
        targets: Vec<BatchTargetV2>,
    ) -> Result<Option<EntityEdit>> {
        check_targets(&targets)?;
        let index = Selection::new(self);
        let mut candidate = index.graph.cloned();
        let mut records = Vec::new();
        let mut erased = BTreeSet::new();
        for target in &targets {
            match index.select(target)? {
                Selected::Entity { record, linked } => {
                    if let Some(r) = linked {
                        erased.insert(r.id.clone());
                    }
                    records.push(RecordDelta {
                        id: record.id(),
                        before: Some(record.clone()),
                        after: None,
                    });
                }
                Selected::Instance(r) => {
                    erased.insert(r.id.clone());
                }
            }
        }
        if let Some(g) = &mut candidate {
            g.objects.retain(|r| !erased.contains(&r.id));
            g.instances.retain(|r| !erased.contains(&r.id));
            for group in &mut g.groups {
                group.members.retain(|id| !erased.contains(id));
            }
        }
        self.finish_batch(records, candidate)
    }
    pub(super) fn prepare_copy_batch(
        &self,
        copies: Vec<BatchCopyV2>,
        op: Option<BatchTransformV2>,
    ) -> Result<Option<EntityEdit>> {
        if !(1..=MAX_BATCH_OUTPUTS).contains(&copies.len()) {
            return Err(invalid("copy output budget"));
        }
        let op = op.map(normalized).transpose()?;
        self.prepare_copy_plan(copies.into_iter().map(|c| (c, op.clone())).collect())
    }
    pub(super) fn prepare_array_batch(
        &self,
        targets: Vec<BatchTargetV2>,
        pattern: BatchArrayPatternV2,
        outputs: Vec<BatchDestinationV2>,
    ) -> Result<Option<EntityEdit>> {
        check_targets(&targets)?;
        // Nonuniform stations must not create loose geometry inside an authored
        // document. prepare_copy_plan then checks the source binding, target
        // kind, layer visibility and freshness of each explicit authored ID.
        if self.document_graph().is_some()
            && matches!(&pattern, BatchArrayPatternV2::Translations { .. })
            && outputs.iter().any(|out| matches!(out,
                BatchDestinationV2::Entity { object_id: None, .. }
            ))
        {
            return Err(invalid("translation stations require authored outputs in a document graph"));
        }
        let stations = session_batch_array::array_stations(self, &pattern)?;
        if stations.len().checked_mul(targets.len()) != Some(outputs.len())
            || !(1..=MAX_BATCH_OUTPUTS).contains(&outputs.len())
        {
            return Err(invalid(
                "array requires one explicit output per station and source",
            ));
        }
        let mut out = outputs.into_iter();
        let mut plan = Vec::new();
        for op in stations {
            for source in &targets {
                plan.push((
                    BatchCopyV2 {
                        source: source.clone(),
                        destination: out.next().ok_or_else(|| invalid("missing array output"))?,
                    },
                    Some(op.clone()),
                ));
            }
        }
        self.prepare_copy_plan(plan)
    }
    fn prepare_copy_plan(
        &self,
        plan: Vec<(BatchCopyV2, Option<BatchTransformV2>)>,
    ) -> Result<Option<EntityEdit>> {
        let index = Selection::new(self);
        let sources: BTreeSet<_> = plan.iter().map(|(c, _)| &c.source).collect();
        if sources.is_empty() || sources.len() > MAX_BATCH_TARGETS {
            return Err(invalid("copy selection budget"));
        }
        let mut graph = index.graph.cloned();
        let mut geometries = Vec::new();
        let mut geometry_ids = BTreeSet::new();
        let mut document_ids = BTreeSet::new();
        let mut work = 0;
        for (copy, op) in plan {
            match (index.select(&copy.source)?, copy.destination) {
                (
                    Selected::Entity { record, linked },
                    BatchDestinationV2::Entity {
                        entity_id,
                        object_id,
                    },
                ) => {
                    if self.allocated.contains(&entity_id)
                        || !geometry_ids.insert(entity_id.clone())
                    {
                        return Err(KernelSessionErrorV2::DuplicateEntity(entity_id));
                    }
                    if linked.is_some() != object_id.is_some() {
                        return Err(invalid("linked copy requires a fresh authored object UUID; loose copy must omit it"));
                    }
                    add_work(&mut work, work_count(record))?;
                    geometries.push(copied(record, entity_id.clone(), op.as_ref())?);
                    if let (Some(row), Some(id)) = (linked, object_id) {
                        if !document_ids.insert(id.clone()) {
                            return Err(invalid("duplicate output document UUID"));
                        }
                        let mut new = row.clone();
                        new.id = id;
                        new.geometry = DocumentGeometryV2::SessionEntity { id: entity_id };
                        // Copies are explicit new ungrouped authored roots.
                        graph
                            .as_mut()
                            .ok_or_else(|| invalid("missing graph"))?
                            .objects
                            .push(new);
                    }
                }
                (Selected::Instance(row), BatchDestinationV2::Instance { instance_id }) => {
                    if !document_ids.insert(instance_id.clone()) {
                        return Err(invalid("duplicate output document UUID"));
                    }
                    add_work(&mut work, 1)?;
                    let mut new = match op {
                        Some(op) => doc::batch_occurrence::transform_batch_instance(
                            index.graph.ok_or_else(|| invalid("missing graph"))?,
                            row,
                            &op,
                        )?,
                        None => row.clone(),
                    };
                    new.id = instance_id;
                    graph
                        .as_mut()
                        .ok_or_else(|| invalid("missing graph"))?
                        .instances
                        .push(new);
                }
                _ => return Err(invalid("source and destination kinds disagree")),
            }
        }
        let records = if geometries.is_empty() {
            Vec::new()
        } else {
            self.prepare_entity_batch(geometries.into_iter())?.records
        };
        self.finish_batch(records, graph)
    }
}

/// A graph-bearing batch changes authored object/occurrence rows, independently
/// of ordinary body/curve buffers. The metadata receipt uses UUIDs, not fake
/// session geometry handles.
pub(super) fn document_receipt(
    before: Option<&ValidatedDocumentV2>,
    after: Option<&ValidatedDocumentV2>,
    change: &mut KernelChangeV2,
) {
    let mut up = BTreeSet::new();
    let mut rm = BTreeSet::new();
    let old = before.map(ValidatedDocumentV2::graph);
    let new = after.map(ValidatedDocumentV2::graph);
    macro_rules! diff {
        ($field:ident) => {
            let a: BTreeMap<_, _> = old
                .into_iter()
                .flat_map(|g| g.$field.iter())
                .map(|r| (&r.id, r))
                .collect();
            let b: BTreeMap<_, _> = new
                .into_iter()
                .flat_map(|g| g.$field.iter())
                .map(|r| (&r.id, r))
                .collect();
            for (&id, row) in &b {
                if a.get(id).copied() != Some(*row) {
                    up.insert(id.clone());
                }
            }
            for id in a.keys() {
                if !b.contains_key(id) {
                    rm.insert((*id).clone());
                }
            }
        };
    }
    diff!(objects);
    diff!(instances);
    change.document_upserted = up.into_iter().collect();
    change.document_removed = rm.into_iter().collect();
}

/// Prove that a graph-bearing batch has only the row changes permitted by
/// this operation family. Both live staging and cold replay use these rules.
pub(super) fn validate_batch_document_transition(
    old: &ValidatedDocumentV2,
    new: &ValidatedDocumentV2,
    inserted: &BTreeSet<EntityIdV2>,
    removed: &BTreeSet<EntityIdV2>,
    updated: &BTreeSet<EntityIdV2>,
) -> Result<()> {
    let (a, b) = (old.graph(), new.graph());
    check_graph_scope(a)?;
    if a.schema != b.schema
        || a.unit_system != b.unit_system
        || a.metres_per_unit.to_bits() != b.metres_per_unit.to_bits()
        || a.source_omissions != b.source_omissions
        || a.layers != b.layers
        || a.materials != b.materials
        || a.definitions != b.definitions
    {
        return Err(invalid(
            "batch cannot change document units, definitions, layers or materials",
        ));
    }
    let removed_linked: BTreeSet<_> = old.model_ids.difference(&new.model_ids).cloned().collect();
    let added_linked: BTreeSet<_> = new.model_ids.difference(&old.model_ids).cloned().collect();
    if removed_linked != removed.intersection(&old.model_ids).cloned().collect()
        || added_linked != inserted.intersection(&new.model_ids).cloned().collect()
        || updated
            .iter()
            .any(|id| old.model_ids.contains(id) != new.model_ids.contains(id))
    {
        return Err(invalid(
            "batch geometry records do not match document bindings",
        ));
    }
    let old_objects: BTreeMap<_, _> = a.objects.iter().map(|r| (&r.id, r)).collect();
    let new_objects: BTreeMap<_, _> = b.objects.iter().map(|r| (&r.id, r)).collect();
    let old_instances: BTreeMap<_, _> = a.instances.iter().map(|r| (&r.id, r)).collect();
    let new_instances: BTreeMap<_, _> = b.instances.iter().map(|r| (&r.id, r)).collect();
    // Live batch families are either transform, copy/array, or removal.
    // A forged checkpoint must not combine mutually exclusive row transitions
    // (including recycling an object's UUID as an occurrence in one event).
    let adding = !inserted.is_empty()
        || new_objects.keys().any(|id| !old_objects.contains_key(id))
        || new_instances
            .keys()
            .any(|id| !old_instances.contains_key(id));
    let deleting = !removed.is_empty()
        || old_objects.keys().any(|id| !new_objects.contains_key(id))
        || old_instances
            .keys()
            .any(|id| !new_instances.contains_key(id));
    let changing = !updated.is_empty()
        || old_instances
            .iter()
            .any(|(id, row)| new_instances.get(id).is_some_and(|next| *next != *row));
    if [adding, deleting, changing].iter().filter(|v| **v).count() != 1 {
        return Err(invalid(
            "batch history mixes independent operation families",
        ));
    }
    let mut erased = BTreeSet::new();
    for row in &a.objects {
        match new_objects.get(&row.id) {
            Some(next) if **next == *row => {
                if let DocumentGeometryV2::SessionEntity { id } = &row.geometry {
                    if updated.contains(id) {
                        check_visible_root(a, row)?;
                    }
                }
            }
            Some(_) => return Err(invalid("batch changed retained authored object metadata")),
            None => {
                check_visible_root(a, row)?;
                erased.insert(&row.id);
            }
        }
    }
    for row in &b.objects {
        if !old_objects.contains_key(&row.id) {
            check_visible_root(b, row)?;
        }
    }
    for row in &a.instances {
        match new_instances.get(&row.id) {
            Some(next) if **next == *row => {}
            Some(next) => {
                doc::batch_occurrence::check_batch_instance_editable(a, row)?;
                let mut restored = (*next).clone();
                restored.metre_transform = row.metre_transform;
                restored.native_transform = row.native_transform;
                if restored != *row {
                    return Err(invalid("batch changed instance definition or metadata"));
                }
            }
            None => {
                doc::batch_occurrence::check_batch_instance_editable(a, row)?;
                erased.insert(&row.id);
            }
        }
    }
    for row in &b.instances {
        if !old_instances.contains_key(&row.id) {
            doc::batch_occurrence::check_batch_instance_editable(b, row)?;
        }
    }
    if a.groups.len() != b.groups.len()
        || a.groups.iter().zip(&b.groups).any(|(old, new)| {
            old.id != new.id
                || old.name != new.name
                || !old
                    .members
                    .iter()
                    .filter(|id| !erased.contains(id))
                    .eq(new.members.iter())
        })
    {
        return Err(invalid(
            "batch changed group membership other than removing deleted roots",
        ));
    }
    // Stable table order for all surviving roots.
    if !a
        .objects
        .iter()
        .filter(|r| new_objects.contains_key(&r.id))
        .map(|r| &r.id)
        .eq(b
            .objects
            .iter()
            .filter(|r| old_objects.contains_key(&r.id))
            .map(|r| &r.id))
        || !a
            .instances
            .iter()
            .filter(|r| new_instances.contains_key(&r.id))
            .map(|r| &r.id)
            .eq(b
                .instances
                .iter()
                .filter(|r| old_instances.contains_key(&r.id))
                .map(|r| &r.id))
    {
        return Err(invalid("batch reordered retained document roots"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "session_batch_graph_tests.rs"]
mod tests;
