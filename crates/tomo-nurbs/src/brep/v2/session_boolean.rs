//! Transactional exact solid operations. No session mutation takes place
//! until every output, its stable identity and the complete delta are known.
use super::*;
use crate::brep::v2::boolean::ops::{
    boolean_op, try_mixed_separated_identity, BooleanOpV2, BooleanResultV2,
};
use crate::brep::v2::{CoedgeId, EdgeId, FaceId, LoopId, ShellId, VertexId};

fn invalid(field: &'static str, reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
    .into()
}

#[path = "session_boolean_many.rs"]
mod many;

impl KernelSessionV2 {
    pub(super) fn prepare_boolean_command(
        &self,
        command: KernelCommandV2,
    ) -> Result<Option<EntityEdit>> {
        match command {
            KernelCommandV2::Boolean {
                left,
                right,
                operation,
            } => {
                let a = EntityIdV2::from(&left);
                let b = EntityIdV2::from(&right);
                let inputs = vec![a,b];
                self.check_editable_roots(inputs.iter())?;
                let stock=self.body(&inputs[0])?;
                let mut result = placed_boolean(stock, self.body(&inputs[1])?, operation)?;
                // Subtracting no material is an ordinary no-op. Keep both
                // original objects instead of consuming an untouched tool.
                if operation==BooleanOpV2::Difference
                    && matches!(result.bodies.as_slice(),[out] if out==stock) {
                    return Ok(None);
                }
                self.freshen_boolean_topology(&mut result);
                let edit=self.replace_boolean_inputs(&inputs,result)?;
                self.finish_solid_boolean_graph(edit, inputs, Vec::new())
            }
            KernelCommandV2::BooleanMany { operation, operands } => {
                let inputs = operands.iter().map(EntityIdV2::from).collect();
                let edit=self.prepare_boolean_many(operation, operands)?;
                self.finish_solid_boolean_graph(edit, inputs, Vec::new())
            }
            KernelCommandV2::BooleanSets { operation, targets, tools } => {
                let split=operation==crate::brep::v2::command::BooleanSetOpV2::Split;
                let mut writable:Vec<_>=targets.iter().map(EntityIdV2::from).collect();
                let mut read_only:Vec<_>=tools.iter().map(EntityIdV2::from).collect();
                if !split { writable.append(&mut read_only); }
                let edit=self.prepare_boolean_sets(operation,targets,tools)?;
                self.finish_solid_boolean_graph(edit,writable,read_only)
            }
            KernelCommandV2::SplitSolid {
                body,
                cutter,
                inside_body,
            } => {
                let writable=vec![EntityIdV2::from(&body)];
                let read_only=vec![EntityIdV2::from(&cutter)];
                self.check_editable_roots(writable.iter().chain(&read_only))?;
                let edit=self.prepare_solid_split(body,cutter,inside_body)?;
                self.finish_solid_boolean_graph(edit,writable,read_only)
            }
            KernelCommandV2::CutOpening {
                body,
                outer_face,
                inner_face,
                angle_range,
                sweep_range,
            } => {
                let id = EntityIdV2::from(&body);
                let input = self.body(&id)?;
                let out = crate::brep::v2::boolean::curved_opening::cut_radial_opening(
                    input,
                    &outer_face,
                    &inner_face,
                    angle_range,
                    sweep_range,
                    GEOMETRY_TOLERANCE,
                )?;
                if !matches!(out.bodies.as_slice(), [solid] if solid.id == body && solid != input) {
                    return Err(invalid(
                        "cut_opening",
                        "operation must return one modified target with the original entity ID",
                    ));
                }
                self.replace_boolean_inputs(&[id], out)
            }
            _ => Err(KernelSessionErrorV2::NotPreviewable),
        }
    }

    /// Build one edit for the entire result, including a legitimately empty
    /// set. Unmentioned scene records cannot be replaced or resurrected.
    fn replace_boolean_inputs(
        &self,
        inputs: &[EntityIdV2],
        result: BooleanResultV2,
    ) -> Result<Option<EntityEdit>> {
        let mut output = BTreeMap::new();
        for body in result.bodies {
            let id = EntityIdV2::from(&body.id);
            valid_id(&id.0, "entity")?;
            if !inputs.contains(&id) && self.allocated.contains(&id) {
                return Err(KernelSessionErrorV2::DuplicateEntity(id));
            }
            if !body
                .shells
                .iter()
                .any(|s| s.kind == crate::brep::v2::ShellKind::Outer)
                || body
                    .shells
                    .iter()
                    .any(|s| s.kind == crate::brep::v2::ShellKind::Open)
            {
                return Err(invalid("boolean_result", "expected closed solid output"));
            }
            validate::validate(&body, GEOMETRY_TOLERANCE)?;
            if inputs.contains(&id) {
                self.check_new_topology(self.body(&id)?, &body)?;
            }
            if output
                .insert(id.clone(), Arc::new(KernelEntityV2::Body { body }))
                .is_some()
            {
                return Err(KernelSessionErrorV2::DuplicateEntity(id));
            }
        }
        let keys: BTreeSet<_> = inputs.iter().chain(output.keys()).collect();
        let mut records = Vec::new();
        for id in keys {
            let before = self.entities.get(id);
            let after = output.get(id);
            // Keep unchanged participants when peers changed: the evolution
            // refers to both input bodies, including preserved operands.
            records.push(RecordDelta {
                id: id.clone(),
                before: before.cloned(),
                after: after.cloned(),
            });
        }
        if records.iter().all(|d| d.before == d.after) {
            return Ok(None);
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: Some(result.evolution),
            document: None,
            document_before: None,
            document_mutation: false,
            document_batch: false,
            mixed_witness: None,
        }))
    }

    fn prepare_solid_split(
        &self,
        body: BodyId,
        cutter: BodyId,
        inside_body: BodyId,
    ) -> Result<Option<EntityEdit>> {
        let source = EntityIdV2::from(&body);
        let inside_id = EntityIdV2::from(&inside_body);
        valid_id(&inside_id.0, "inside_body")?;
        if self.allocated.contains(&inside_id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(inside_id));
        }
        let a = self.body(&source)?;
        let b = self.body(&EntityIdV2::from(&cutter))?;
        let Some(result)=self.solid_split_geometry(a,b,inside_body)? else { return Ok(None); };
        self.replace_boolean_inputs(&[source], result)
    }

    /// Shared, read-only original-solid partition. The order of real native
    /// products is preserved even if their temporary IDs are allocated
    /// differently. Both BooleanSplit and replace-exact Split consume this
    /// complete result; neither may discard disconnected outside shells.
    pub(super) fn solid_split_geometry(
        &self, stock:&BrepBodyV2, cutter:&BrepBodyV2, inside_id:BodyId,
    )->Result<Option<BooleanResultV2>> {
        let outside=placed_boolean(stock,cutter,BooleanOpV2::Difference)?;
        let inside=placed_boolean(stock,cutter,BooleanOpV2::Intersection)?;
        if outside.bodies.is_empty() || inside.bodies.is_empty() {return Ok(None);}
        let mut result=many::normalize_split_products(self,stock,outside,inside,inside_id)?;
        self.freshen_boolean_topology(&mut result);
        Ok(Some(result))
    }

    /// Ensure newly synthesized Boolean/split topology IDs (e.g. `bool-f:0`,
    /// `cap:0`, `stitch-f:0`) never collide with retired identities retained
    /// in `self.allocated_topology` after Undo or chained Booleans.
    fn freshen_boolean_topology(&self, result: &mut BooleanResultV2) {
        self.freshen_generated_topology(&mut result.bodies, &mut result.evolution);
    }

    /// Native edit results may derive the same local names on different undo
    /// branches. Rename only newly introduced collisions, including every
    /// incidence and every outbound lineage reference, before publishing.
    pub(super) fn freshen_generated_topology(
        &self,
        bodies: &mut [BrepBodyV2],
        evolution: &mut TopologyEvolution,
    ) {
        let mut created_keys: BTreeSet<(BodyId, TopologyId)> = evolution
            .created
            .iter()
            .map(|r| (r.body.clone(), r.entity.clone()))
            .collect();
        // After a sequence of native operations, a synthesized destination
        // can have the spelling of a live original despite deriving solely
        // from a different original. Only an actual self-ancestry link
        // authorizes retention of that original identity.
        for p in &evolution.preserved {
            if p.from != p.to { created_keys.insert(key(&p.to)); }
        }
        for p in &evolution.split {
            created_keys.extend(p.into.iter().filter(|r|**r!=p.from).map(key));
        }
        for p in &evolution.merged {
            if !p.from.contains(&p.into) { created_keys.insert(key(&p.into)); }
        }
        let mut rename_map: BTreeMap<(BodyId, TopologyId), TopologyId> = BTreeMap::new();

        for body in bodies {
            let before_ids: BTreeSet<TopologyId> = self
                .entities
                .get(&EntityIdV2::from(&body.id))
                .and_then(|e| e.body())
                .map(|b| {
                    topology_refs(b)
                        .into_iter()
                        .filter_map(|(_, tid)| {
                            (!matches!(tid, TopologyId::Body(_))).then_some(tid)
                        })
                        .collect()
                })
                .unwrap_or_default();

            let all_ids: BTreeSet<TopologyId> = topology_refs(body)
                .into_iter()
                .filter_map(|(_, tid)| (!matches!(tid, TopologyId::Body(_))).then_some(tid))
                .collect();

            let colliding: Vec<TopologyId> = all_ids
                .iter()
                .filter(|tid| {
                    let k = (body.id.clone(), (*tid).clone());
                    self.allocated_topology.contains(&k)
                        && (!before_ids.contains(*tid) || created_keys.contains(&k))
                })
                .cloned()
                .collect();

            if colliding.is_empty() {
                continue;
            }

            let mut gen = 1_u64;
            loop {
                let ok = colliding.iter().all(|tid| {
                    let new_tid = suffix_topology_id(tid, gen).expect("non-body topology id");
                    !all_ids.contains(&new_tid)
                        && !self
                            .allocated_topology
                            .contains(&(body.id.clone(), new_tid))
                });
                if ok {
                    break;
                }
                gen += 1;
            }

            let mut local_map: BTreeMap<TopologyId, TopologyId> = BTreeMap::new();
            for tid in colliding {
                let new_tid = suffix_topology_id(&tid, gen).expect("non-body topology id");
                rename_map.insert((body.id.clone(), tid.clone()), new_tid.clone());
                local_map.insert(tid, new_tid);
            }

            let map_shell = |id: &ShellId| -> ShellId {
                match local_map.get(&TopologyId::Shell(id.clone())) {
                    Some(TopologyId::Shell(n)) => n.clone(),
                    _ => id.clone(),
                }
            };
            let map_face = |id: &FaceId| -> FaceId {
                match local_map.get(&TopologyId::Face(id.clone())) {
                    Some(TopologyId::Face(n)) => n.clone(),
                    _ => id.clone(),
                }
            };
            let map_loop = |id: &LoopId| -> LoopId {
                match local_map.get(&TopologyId::Loop(id.clone())) {
                    Some(TopologyId::Loop(n)) => n.clone(),
                    _ => id.clone(),
                }
            };
            let map_coedge = |id: &CoedgeId| -> CoedgeId {
                match local_map.get(&TopologyId::Coedge(id.clone())) {
                    Some(TopologyId::Coedge(n)) => n.clone(),
                    _ => id.clone(),
                }
            };
            let map_edge = |id: &EdgeId| -> EdgeId {
                match local_map.get(&TopologyId::Edge(id.clone())) {
                    Some(TopologyId::Edge(n)) => n.clone(),
                    _ => id.clone(),
                }
            };
            let map_vertex = |id: &VertexId| -> VertexId {
                match local_map.get(&TopologyId::Vertex(id.clone())) {
                    Some(TopologyId::Vertex(n)) => n.clone(),
                    _ => id.clone(),
                }
            };

            for s in &mut body.shells {
                s.id = map_shell(&s.id);
                for fid in &mut s.faces {
                    *fid = map_face(fid);
                }
            }
            for f in &mut body.faces {
                f.id = map_face(&f.id);
                f.outer_loop = f.outer_loop.as_ref().map(&map_loop);
                for lid in &mut f.inner_loops {
                    *lid = map_loop(lid);
                }
            }
            for l in &mut body.loops {
                l.id = map_loop(&l.id);
                for cid in &mut l.coedges {
                    *cid = map_coedge(cid);
                }
            }
            for c in &mut body.coedges {
                c.id = map_coedge(&c.id);
                c.edge = map_edge(&c.edge);
                c.twin = c.twin.as_ref().map(&map_coedge);
            }
            for e in &mut body.edges {
                e.id = map_edge(&e.id);
                e.start = map_vertex(&e.start);
                e.end = map_vertex(&e.end);
            }
            for v in &mut body.vertices {
                v.id = map_vertex(&v.id);
            }
        }

        if !rename_map.is_empty() {
            let remap = |r: &mut TopologyRef| {
                if let Some(new_tid) = rename_map.get(&(r.body.clone(), r.entity.clone())) {
                    r.entity = new_tid.clone();
                }
            };
            for r in &mut evolution.created {
                remap(r);
            }
            for p in &mut evolution.preserved {
                remap(&mut p.to);
            }
            for s in &mut evolution.split {
                for t in &mut s.into {
                    remap(t);
                }
            }
            for m in &mut evolution.merged {
                remap(&mut m.into);
            }
        }
    }
}

fn suffix_topology_id(id: &TopologyId, gen: u64) -> Option<TopologyId> {
    Some(match id {
        TopologyId::Body(_) => return None,
        TopologyId::Shell(ShellId(s)) => TopologyId::Shell(ShellId(format!("{s}:g{gen}"))),
        TopologyId::Face(FaceId(s)) => TopologyId::Face(FaceId(format!("{s}:g{gen}"))),
        TopologyId::Loop(LoopId(s)) => TopologyId::Loop(LoopId(format!("{s}:g{gen}"))),
        TopologyId::Coedge(CoedgeId(s)) => TopologyId::Coedge(CoedgeId(format!("{s}:g{gen}"))),
        TopologyId::Edge(EdgeId(s)) => TopologyId::Edge(EdgeId(format!("{s}:g{gen}"))),
        TopologyId::Vertex(VertexId(s)) => TopologyId::Vertex(VertexId(format!("{s}:g{gen}"))),
    })
}

/// The certified Boolean library works in a common frame. Account for actual
/// moved scene objects, not just geometry initially authored in that frame.
/// For signed-permutation axes this changes coordinates without rotation
/// error. Error-free addition rejects translations that erase authored bits.
fn placed_boolean(
    a: &BrepBodyV2,
    b: &BrepBodyV2,
    op: BooleanOpV2,
) -> std::result::Result<BooleanResultV2, BrepV2Error> {
    // Polynomial graph/prism Booleans certify the exact relative
    // cardinal displacement themselves; do not reframe a curved NURBS
    // operand through the older planar-only adapter.
    if let Some(result) = crate::brep::v2::boolean::level_graph_cone::try_boolean(
        a,b,op,GEOMETRY_TOLERANCE,
    ) {
        return result;
    }
    if let Some(result) = crate::brep::v2::boolean::level_graph_cylinder::try_boolean(
        a,b,op,GEOMETRY_TOLERANCE,
    ) {
        return result;
    }
    if let Some(result) = crate::brep::v2::boolean::height_partition::try_boolean(
        a, b, op, GEOMETRY_TOLERANCE,
    ) {
        return result;
    }
    // For independently placed solids, a proven world-space gap needs no
    // common chart. The narrower reframe adapter can otherwise lose a
    // low bit on an unchanged operand before the Boolean sees the gap.
    if a.placement != b.placement {
        if let Some(result) = try_mixed_separated_identity(a, b, op, GEOMETRY_TOLERANCE)? {
            return Ok(result);
        }
    }
    let strict = (|| {
        if a.placement == b.placement {
            return boolean_op(a, b, op, GEOMETRY_TOLERANCE);
        }
        let rebased = reframe(b, a.placement)?;
        let mut out = boolean_op(a, &rebased, op, GEOMETRY_TOLERANCE)?;
        for part in &mut out.bodies {
            if part == &rebased {
                *part = b.clone();
            } else if part.id == b.id {
                // A surviving operand keeps its authored pivot and frame even when trimmed.
                *part = reframe(part, b.placement)?;
            }
        }
        Ok(out)
    })();
    match strict {
        Ok(out) => Ok(out),
        Err(err) => {
            if let Some(Ok(out)) =
                crate::brep::v2::boolean::planar_general::try_boolean(a, b, op, GEOMETRY_TOLERANCE)
            {
                return Ok(out);
            }
            Err(err)
        }
    }
}

fn reframe(
    b: &BrepBodyV2,
    destination: RigidPlacement,
) -> std::result::Result<BrepBodyV2, BrepV2Error> {
    use crate::brep::v2::Surface3D;
    let refused = || BrepV2Error::UnsupportedGeometry {
        operation: "boolean_frame",
        reason: "no exact common signed-permutation placement, displacement, or supported geometry"
            .into(),
    };
    let left = destination.frame();
    let right = b.placement.frame();
    let axes = |p: tomo_geom::Plane| [p.x_axis, p.y_axis, p.normal];
    let cardinal = |axis: Vec3| {
        [axis.x, axis.y, axis.z]
            .iter()
            .all(|&v| v == 0. || v.abs() == 1.)
            && axis.dot(axis) == 1.
    };
    if !axes(left).into_iter().chain(axes(right)).all(cardinal) {
        return Err(refused());
    }
    let plus = |a: f64, b: f64| {
        let s = a + b;
        let z = s - a;
        let residual = (a - (s - z)) + (b - z);
        if s.is_finite() && residual == 0. {
            Ok(s)
        } else {
            Err(refused())
        }
    };
    let delta = Vec3::new(
        plus(right.origin.x, -left.origin.x)?,
        plus(right.origin.y, -left.origin.y)?,
        plus(right.origin.z, -left.origin.z)?,
    );
    let to_left = |d: Vec3| Vec3::new(d.dot(left.x_axis), d.dot(left.y_axis), d.dot(left.normal));
    let shift = to_left(delta);
    let dir = |p: Vec3| to_left(right.x_axis * p.x + right.y_axis * p.y + right.normal * p.z);
    let pos = |p: Vec3| {
        let d = dir(p);
        Ok::<_, BrepV2Error>(Vec3::new(
            plus(d.x, shift.x)?,
            plus(d.y, shift.y)?,
            plus(d.z, shift.z)?,
        ))
    };
    let frame = |p: &mut tomo_geom::Plane| {
        p.origin = pos(p.origin)?;
        p.x_axis = dir(p.x_axis);
        p.y_axis = dir(p.y_axis);
        p.normal = dir(p.normal);
        Ok::<_, BrepV2Error>(())
    };
    let mut rebased = b.clone();
    rebased.placement = destination;
    for v in &mut rebased.vertices {
        v.position = pos(v.position)?;
    }
    for e in &mut rebased.edges {
        match &mut e.curve {
            Curve3D::Line { start, end } => {
                *start = pos(*start)?;
                *end = pos(*end)?;
            }
            Curve3D::Arc { frame: f, .. }
            | Curve3D::Circle { frame: f, .. }
            | Curve3D::Ellipse { frame: f, .. } => frame(f)?,
            _ => return Err(refused()),
        }
    }
    for face in &mut rebased.faces {
        match &mut face.surface {
            Surface3D::Plane { frame: f } | Surface3D::Cylinder { frame: f, .. } => frame(f)?,
            _ => return Err(refused()),
        }
    }
    Ok(rebased)
}

type Key = (BodyId, TopologyId);
fn key(r: &TopologyRef) -> Key {
    (r.body.clone(), r.entity.clone())
}
fn body_key(id: &BodyId) -> Key {
    (id.clone(), TopologyId::Body(id.clone()))
}

/// TopologyEvolution is a partial bipartite matching with explicit 1:N/N:1
/// relations. Project the two exact library lineages onto only the modified
/// source; the cutter remains an independent unchanged scene entity.
fn split_outputs(
    source: &BrepBodyV2,
    outside: BooleanResultV2,
    inside: BooleanResultV2,
    inside_id: BodyId,
) -> Result<BooleanResultV2> {
    split_outputs_many(source,outside,inside,inside_id,||Err(invalid("split_solid","expected a single piece on each side")))
}

fn split_outputs_many(
    source: &BrepBodyV2,
    outside: BooleanResultV2,
    inside: BooleanResultV2,
    inside_id: BodyId,
    mut additional: impl FnMut()->Result<BodyId>,
) -> Result<BooleanResultV2> {
    let mut pairs = BTreeSet::<(Key, Key)>::new();
    let mut bodies = Vec::new();
    for (slice, first_id) in [(outside, &source.id), (inside, &inside_id)] {
        if slice.bodies.is_empty() {
            return Err(invalid("split_solid","the cutter must partition the solid into nonempty pieces"));
        }
        let mut destinations=BTreeMap::new();
        for (i,mut part) in slice.bodies.into_iter().enumerate() {
            let old=part.id.clone();
            let dest=if i==0 {first_id.clone()} else {additional()?};
            if destinations.insert(old,dest.clone()).is_some() {
                return Err(invalid("split_solid","duplicate native result identity"));
            }
            part.id=dest.clone();
            pairs.insert((body_key(&source.id), body_key(&dest)));
            bodies.push(part);
        }
        let mut link=|from:&TopologyRef,to:&TopologyRef|->Result<()> {
            if from.body!=source.id || matches!(from.entity,TopologyId::Body(_)) {return Ok(());}
            let dest=destinations.get(&to.body).ok_or_else(||invalid("split_solid","invalid result ownership in source lineage"))?;
            if matches!(to.entity,TopologyId::Body(_)) {return Err(invalid("split_solid","invalid body ancestry"));}
            pairs.insert((key(from),(dest.clone(),to.entity.clone())));
            Ok(())
        };
        for p in &slice.evolution.preserved {link(&p.from,&p.to)?;}
        for p in &slice.evolution.split {for t in &p.into {link(&p.from,t)?;}}
        for p in &slice.evolution.merged {for f in &p.from {link(f,&p.into)?;}}
    }
    let before=topology_refs(source);
    let after=bodies.iter().flat_map(topology_refs).collect();
    let evolution=project_lineage("split_solid",&before,&after,pairs)?;
    Ok(BooleanResultV2{bodies,evolution})
}

fn project_lineage(operation: &'static str, before: &BTreeSet<Key>, after: &BTreeSet<Key>,
                   pairs: BTreeSet<(Key, Key)>) -> Result<TopologyEvolution> {
    let mut by_source = BTreeMap::<Key, BTreeSet<Key>>::new();
    let mut by_target = BTreeMap::<Key, BTreeSet<Key>>::new();
    for (f, t) in pairs {
        if !before.contains(&f) || !after.contains(&t) {
            return Err(invalid(
                operation,
                "invalid exact source or result handle",
            ));
        }
        by_source.entry(f.clone()).or_default().insert(t.clone());
        by_target.entry(t).or_default().insert(f);
    }
    let mut evolution = TopologyEvolution::default();
    for f in before {
        let Some(ts) = by_source.get(f) else {
            evolution.deleted.push(topology_ref(f));
            continue;
        };
        if ts.len() > 1 {
            if ts.iter().any(|t| by_target[t].len() > 1) {
                return Err(BrepV2Error::UnsupportedGeometry {
                    operation: operation,
                    reason: "many-to-many topology lineage is not representable".into(),
                }
                .into());
            }
            evolution.split.push(SplitTopology {
                from: topology_ref(f),
                into: ts.iter().map(topology_ref).collect(),
            });
        } else if let Some(t) = ts.first() {
            if by_target[t].len() == 1 {
                evolution.preserved.push(PreservedTopology {
                    from: topology_ref(f),
                    to: topology_ref(t),
                });
            }
        }
    }
    for t in after {
        match by_target.get(t) {
            None => evolution.created.push(topology_ref(t)),
            Some(fs) if fs.len() > 1 => evolution.merged.push(MergedTopology {
                from: fs.iter().map(topology_ref).collect(),
                into: topology_ref(t),
            }),
            _ => {}
        }
    }
    Ok(evolution)
}

#[cfg(test)]
#[path = "session_boolean_tests.rs"]
mod tests;

/// Certified difference/intersection for an ephemeral, exact extruded cutter.
/// No temporary body is inserted into the session or its allocation ledger.
pub(super) fn wire_split_pair(source:&BrepBodyV2,blade:&BrepBodyV2,outside_id:BodyId,inside_id:BodyId)->Result<(BrepBodyV2,BrepBodyV2)> {
    let outside=placed_boolean(source,blade,BooleanOpV2::Difference)?;
    let inside=placed_boolean(source,blade,BooleanOpV2::Intersection)?;
    let result=split_outputs(source,outside,inside,inside_id)?;
    let [a,b]:[_;2]=result.bodies.try_into().map_err(|_|invalid("wire_cut","expected two solid products"))?;
    let a=crate::brep::v2::transform::copy_body(&a,outside_id,GEOMETRY_TOLERANCE)?.body;
    for body in [&a,&b] {
        validate::validate(body,GEOMETRY_TOLERANCE)?;
        if body.shells.iter().any(|s|s.kind==crate::brep::v2::ShellKind::Open){return Err(invalid("wire_cut","open product"))}
    }
    Ok((a,b))
}
