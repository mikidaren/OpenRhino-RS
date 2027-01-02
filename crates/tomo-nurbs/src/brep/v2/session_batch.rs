//! One prepared delta for mixed loose geometry, authored root geometry and
//! linked occurrence edits. A failed stage never publishes any slot or ID.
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
    if !(1..=MAX_ROOT_BATCH_TARGETS).contains(&targets.len())
        || targets.iter().collect::<BTreeSet<_>>().len() != targets.len()
    {
        return Err(invalid(&format!("expected 1 to {MAX_ROOT_BATCH_TARGETS} distinct root batch targets")));
    }
    Ok(())
}
fn work_count(record: &KernelEntityV2) -> usize {
    match record {
        // Stored entities are already validated: topology identities are unique
        // within each typed table. Counting rows avoids allocating/cloning a
        // full topology set just to account for work; the later identity
        // comparison and commit still verify the actual topology refs.
        KernelEntityV2::Body { body } => [body.shells.len(),body.faces.len(),body.loops.len(),
            body.coedges.len(),body.edges.len(),body.vertices.len()]
            .into_iter().fold(1usize,usize::saturating_add),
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
/// Whole roots are processed independently into one staged EntityEdit. Keep
/// the expensive per-entity work bound and checked aggregate accounting, but
/// do not apply the Array fan-out envelope to a finite linear root selection:
/// 10,000 existing small bodies are not one huge topology operation.
fn add_root_work(total: &mut usize, more: usize) -> Result<()> {
    if more > MAX_BATCH_WORK {
        return Err(invalid("single root geometry work budget"));
    }
    *total = total
        .checked_add(more)
        .ok_or_else(|| invalid("root batch geometry work overflow"))?;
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
            let factor = target_length / reference_length;
            if !factor.is_finite() || factor <= 0. {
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
/// Apply the same validated entity transform to a detached extraction.
pub(super) fn transform_extracted_entity(record: &KernelEntityV2, op: BatchTransformV2) -> Result<KernelEntityV2> {
    transformed(record, &normalized(op)?)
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
/// Resident geometry is certified in this exact session/revision. The
/// translated copy changes only rigid placement and injectively remaps IDs.
fn copy_translated_resident(
    source: &BrepBodyV2, id: EntityIdV2, displacement: Option<Vec3>,
) -> Result<BrepBodyV2> {
    let placement = match displacement {
        None => source.placement,
        Some(delta) => match transform::translated_validated_placement(source, delta) {
            Ok(placement) => placement,
            Err(err @ BrepV2Error::UnsupportedDegeneracy { operation: "move", .. }) => {
                let frame = source.placement.frame();
                let origin = session_batch_body::checked_move_vec3(frame.origin, delta).ok_or(err)?;
                super::RigidPlacement::try_from(tomo_geom::Plane { origin, ..frame })
                    .map_err(BrepV2Error::from)?
            }
            Err(err) => return Err(err.into()),
        },
    };
    checked_placement(placement)?;
    let mut body = transform::copy_validated_body_ids(source, BodyId(id.0))?;
    body.placement = placement;
    Ok(body)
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
                    add_root_work(&mut work, work_count(record))?;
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
                    add_root_work(&mut work, 1)?;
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
        if !(1..=MAX_ROOT_COPY_OUTPUTS).contains(&copies.len()) {
            return Err(invalid("copy output budget"));
        }
        let op = op.map(normalized).transpose()?;
        let station = copies.into_iter().map(|c| (c, op.clone())).collect();
        self.prepare_copy_plan(vec![station], None, false, false)
    }
    pub(super) fn prepare_array_batch(
        &self,
        targets: Vec<BatchTargetV2>,
        pattern: BatchArrayPatternV2,
        outputs: Vec<BatchDestinationV2>,
    ) -> Result<Option<EntityEdit>> {
        check_targets(&targets)?;
        // Each destination must match its exact source binding. A mixed
        // graph may contain genuinely loose roots; keep them loose instead
        // of rejecting the whole translation or inventing authored rows.
        let translations=matches!(&pattern, BatchArrayPatternV2::Translations { .. });
        let limit=if translations { MAX_ROOT_COPY_OUTPUTS } else { MAX_BATCH_OUTPUTS };
        let (stations, direct) = session_batch_array::plan_array_stations(self, &pattern)?;
        if stations.len().checked_mul(targets.len()) != Some(outputs.len())
            || !(1..=limit).contains(&outputs.len())
        {
            return Err(invalid(
                "array requires one explicit output per station and source",
            ));
        }
        let mut out = outputs.into_iter();
        let mut plan = Vec::with_capacity(stations.len());
        for op in stations {
            let mut station = Vec::with_capacity(targets.len());
            for source in &targets {
                station.push((
                    BatchCopyV2 {
                        source: source.clone(),
                        destination: out.next().ok_or_else(|| invalid("missing array output"))?,
                    },
                    op.clone(),
                ));
            }
            plan.push(station);
        }
        self.prepare_copy_plan(plan, direct, true, translations)
    }
    fn prepare_copy_plan(
        &self,
        stations: Vec<Vec<(BatchCopyV2, Option<BatchTransformV2>)>>,
        mut direct: Option<session_batch_array::DirectLinearStations>,
        array_fanout: bool,
        translations: bool,
    ) -> Result<Option<EntityEdit>> {
        let index = Selection::new(self);
        let mut sources: BTreeMap<&BatchTargetV2, usize> = BTreeMap::new();
        for (copy, _) in stations.iter().flatten() {
            let count = sources.entry(&copy.source).or_default();
            *count = count.checked_add(1).ok_or_else(|| invalid("copy source count overflow"))?;
        }
        if sources.is_empty() || sources.len() > MAX_ROOT_BATCH_TARGETS {
            return Err(invalid("copy selection budget"));
        }
        // Fail before cloning geometry if the known bound root additions cannot
        // fit in the same real capacity enforced by ValidatedDocumentV2.
        if let Some(document) = self.document.as_ref() {
            let additions = sources.iter().try_fold(0usize, |sum, (source, count)| {
                let linked = matches!(source, BatchTargetV2::Entity { id } if index.objects.contains_key(id));
                sum.checked_add(if linked { *count } else { 0 })
            }).ok_or_else(|| invalid("copy document root count overflow"))?;
            if document.model_ids.len().checked_add(additions)
                .is_none_or(|n| n > doc::MAX_AUTHORED_MODEL_ROOTS) {
                return Err(invalid("copy would exceed the authored document root capacity"));
            }
        }
        // Direct CopyBatch can deliberately repeat a source. That is genuine
        // fan-out, not independent existing roots; preserve the existing aggregate
        // work envelope for it and ArrayBatch. Account before materialization.
        let fanout = array_fanout || sources.values().any(|count| *count > 1);
        if fanout {
            let mut total = 0usize;
            for (source, count) in &sources {
                let source_work = match index.select(source)? {
                    Selected::Entity { record, .. } => work_count(record),
                    Selected::Instance(_) => 1,
                };
                let work=source_work.checked_mul(*count)
                    .ok_or_else(|| invalid("batch geometry work overflow"))?;
                if translations {
                    // These are exact rigid clones, not general transformed
                    // arrays. Bound actual staged topology work before cloning;
                    // the completed candidate is also checked for saveability.
                    if source_work>MAX_BATCH_WORK {
                        return Err(invalid("single root translation geometry work budget"));
                    }
                    total=total.checked_add(work).ok_or_else(||invalid("translation geometry work overflow"))?;
                    if total>4*MAX_BATCH_WORK {
                        return Err(invalid(&format!("translation topology work {total} exceeds {}",4*MAX_BATCH_WORK)));
                    }
                } else {
                    add_work(&mut total, work)?;
                }
            }
        }
        let mut graph = index.graph.cloned();
        let mut records = Vec::new();
        let mut geometry_ids = BTreeSet::new();
        let mut document_ids = BTreeSet::new();
        let mut allocated_ids: BTreeSet<DocumentIdV2> = graph
            .as_ref()
            .map(doc::graph_ids)
            .unwrap_or_default();
        allocated_ids.extend(self.allocated_document.iter().cloned());
        let mut work = 0;
        for (station_idx, station) in stations.into_iter().enumerate() {
            let mut station_map: BTreeMap<DocumentIdV2, DocumentIdV2> = BTreeMap::new();
            for (copy, op) in station {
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
                        if !fanout { add_root_work(&mut work, work_count(record))?; }
                        let translation = if array_fanout && !translations { None } else {
                            match op {
                                None => Some(None),
                                Some(BatchTransformV2::Move { world_displacement }) => Some(Some(world_displacement)),
                                _ => None,
                            }
                        };
                        let edit = match (record.as_ref(), translation) {
                            (KernelEntityV2::Body { body }, Some(displacement)) => {
                                let body = copy_translated_resident(body, entity_id.clone(), displacement)?;
                                self.insert(KernelEntityV2::Body { body })?
                            }
                            _ => {
                                let copy_record = copied(record, entity_id.clone(), op.as_ref())?;
                                let copy_record = match direct.as_mut() {
                                    Some(direct) => direct.entity(station_idx, &copy.source, copy_record)?,
                                    None => copy_record,
                                };
                                match copy_record {
                                    KernelEntityV2::Body { body } => self.body_insert(body)?,
                                    KernelEntityV2::Point { point, .. } => {
                                        checked_point(point)?;
                                        self.insert(copy_record)?
                                    }
                                    KernelEntityV2::Curve { ref curve, .. } => {
                                        checked_import_curve(curve)?;
                                        self.insert(copy_record)?
                                    }
                                }
                            }
                        }.ok_or_else(|| invalid("copy did not create a native root"))?;
                        records.extend(edit.records);
                        if let (Some(row), Some(id)) = (linked, object_id) {
                            if !document_ids.insert(id.clone()) {
                                return Err(invalid("duplicate output document UUID"));
                            }
                            station_map.insert(row.id.clone(), id.clone());
                            allocated_ids.insert(id.clone());
                            let mut new = row.clone();
                            new.id = id;
                            new.geometry = DocumentGeometryV2::SessionEntity { id: entity_id };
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
                        if !fanout { add_root_work(&mut work, 1)?; }
                        let mut new = match (direct.as_mut(), op) {
                            (Some(direct), _) => direct.instance(station_idx, &copy.source, row,
                                index.graph.ok_or_else(|| invalid("missing graph"))?.metres_per_unit)?,
                            (None, Some(op)) => doc::batch_occurrence::transform_batch_instance(
                                index.graph.ok_or_else(|| invalid("missing graph"))?,
                                row,
                                &op,
                            )?,
                            (None, None) => row.clone(),
                        };
                        station_map.insert(row.id.clone(), instance_id.clone());
                        allocated_ids.insert(instance_id.clone());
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
            if let (Some(orig_graph), Some(cand_graph)) = (index.graph, graph.as_mut()) {
                let mut cloned: BTreeSet<DocumentIdV2> = BTreeSet::new();
                loop {
                    let mut progressed = false;
                    for group in &orig_graph.groups {
                        if cloned.contains(&group.id)
                            || group.members.is_empty()
                            || !group.members.iter().all(|m| station_map.contains_key(m))
                        {
                            continue;
                        }
                        let members: Vec<DocumentIdV2> = group
                            .members
                            .iter()
                            .map(|m| station_map[m].clone())
                            .collect();
                        let new_id =
                            mint_cloned_group_id(&group.id, station_idx, &members, &mut allocated_ids);
                        document_ids.insert(new_id.clone());
                        let name = next_cloned_group_name(&group.name, &cand_graph.groups);
                        cand_graph.groups.push(doc::DocumentGroupV2 {
                            id: new_id.clone(),
                            name,
                            members,
                        });
                        station_map.insert(group.id.clone(), new_id);
                        cloned.insert(group.id.clone());
                        progressed = true;
                    }
                    if !progressed {
                        break;
                    }
                }
            }
        }
        self.finish_batch(records, graph)
    }
}

fn fnv1a_64(seed: u64, bytes: &[u8]) -> u64 {
    let mut hash = seed;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn mint_cloned_group_id(
    source_id: &DocumentIdV2,
    station_idx: usize,
    members: &[DocumentIdV2],
    taken: &mut BTreeSet<DocumentIdV2>,
) -> DocumentIdV2 {
    let mut salt = 0u64;
    loop {
        let mut h1 = fnv1a_64(0xcbf29ce484222325, b"tomo.group.clone/1");
        let mut h2 = fnv1a_64(0x9e3779b97f4a7c15, b"tomo.group.clone/2");
        for part in [
            source_id.0.as_bytes(),
            &station_idx.to_le_bytes(),
            &salt.to_le_bytes(),
        ] {
            h1 = fnv1a_64(h1, part);
            h2 = fnv1a_64(h2, part);
        }
        for m in members {
            h1 = fnv1a_64(h1, m.0.as_bytes());
            h2 = fnv1a_64(h2, m.0.as_bytes());
        }
        let a = (h1 >> 32) as u32;
        let b = ((h1 >> 16) & 0xffff) as u16;
        let c = (h1 & 0x0fff) as u16;
        let d = ((h2 >> 48) & 0x0fff) as u16;
        let e = h2 & 0x0000_ffff_ffff_ffff;
        let candidate = DocumentIdV2(format!("{a:08x}-{b:04x}-4{c:03x}-8{d:03x}-{e:012x}"));
        if taken.insert(candidate.clone()) {
            return candidate;
        }
        salt = salt.wrapping_add(1);
    }
}

fn next_cloned_group_name(source_name: &str, existing: &[doc::DocumentGroupV2]) -> String {
    let exists = |name: &str| {
        let folded = name.to_ascii_lowercase();
        existing.iter().any(|g| g.name.to_ascii_lowercase() == folded)
    };
    if let Some(rest) = source_name.strip_prefix("Group ") {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            let mut n = 1usize;
            loop {
                let candidate = format!("Group {n:02}");
                if !exists(&candidate) {
                    return candidate;
                }
                n += 1;
            }
        }
    }
    let first = format!("{source_name} (Copy)");
    if !exists(&first) {
        return first;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{source_name} (Copy {n})");
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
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
    if adding {
        if b.groups.len() < a.groups.len()
            || a.groups.iter().zip(&b.groups).any(|(old, new)| old != new)
        {
            return Err(invalid(
                "batch changed existing group membership during copy",
            ));
        }
        let new_group_ids: BTreeSet<&DocumentIdV2> =
            b.groups[a.groups.len()..].iter().map(|g| &g.id).collect();
        for ng in &b.groups[a.groups.len()..] {
            if ng.members.is_empty()
                || ng.members.iter().any(|m| {
                    let is_new_obj = !old_objects.contains_key(m) && new_objects.contains_key(m);
                    let is_new_inst =
                        !old_instances.contains_key(m) && new_instances.contains_key(m);
                    !is_new_obj && !is_new_inst && !new_group_ids.contains(m)
                })
            {
                return Err(invalid(
                    "batch appended a group referencing missing or pre-existing members",
                ));
            }
        }
    } else if a.groups.len() != b.groups.len()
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
