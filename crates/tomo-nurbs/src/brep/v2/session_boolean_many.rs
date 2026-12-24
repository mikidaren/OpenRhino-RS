//! Ordered exact union in an unpublished session. Each step feeds only its
//! certified B-Rep and authored ancestry to the next; one edit escapes.
use super::*;

const OP: &str = "boolean_many";
const MAX_TOPOLOGY: usize = 8192;
const MAX_LINKS: usize = 32768;

fn closed(body: &BrepBodyV2) -> bool {
    matches!(body.shells.as_slice(), [s] if s.kind == crate::brep::v2::ShellKind::Outer)
}
fn count(body: &BrepBodyV2) -> usize {
    1 + body.shells.len() + body.faces.len() + body.loops.len()
        + body.coedges.len() + body.edges.len() + body.vertices.len()
}
type Ancestors = BTreeMap<Key, BTreeSet<Key>>;

/// Replace intermediate keys by their *authored* original ancestors. Created
/// elements have an empty set; identical spelling is never proof of descent.
fn compose(current: &Ancestors, after: &BTreeSet<Key>, evo: &TopologyEvolution) -> Result<Ancestors> {
    let mut next = Ancestors::new();
    let mut seen = BTreeSet::new();
    let mut work = 0usize;
    let mut transport = |sources: Vec<Key>, targets: Vec<Key>| -> Result<()> {
        // Validate each hop, even when the source itself was created by an
        // intermediate step and has no surviving original ancestors.
        if let Some((_, first)) = sources.first() {
            let k = std::mem::discriminant(first);
            if sources.iter().chain(&targets).any(|(_, t)| std::mem::discriminant(t) != k) {
                return Err(invalid(OP, "native lineage changes topology kind"));
            }
        }
        let mut originals = BTreeSet::new();
        for source in sources {
            let Some(xs) = current.get(&source) else {
                return Err(invalid(OP, "missing operand in native topology lineage"));
            };
            if !seen.insert(source) { return Err(invalid(OP, "duplicate native lineage source")); }
            originals.extend(xs.iter().cloned());
        }
        for t in targets {
            work += 1 + originals.len();
            if work > MAX_LINKS { return Err(invalid(OP, "composed topology lineage exceeds limit")); }
            if !after.contains(&t) || next.insert(t, originals.clone()).is_some() {
                return Err(invalid(OP, "unknown or repeated native lineage destination"));
            }
        }
        Ok(())
    };
    for x in &evo.created { transport(vec![], vec![key(x)])?; }
    for x in &evo.deleted { transport(vec![key(x)], vec![])?; }
    for x in &evo.preserved { transport(vec![key(&x.from)], vec![key(&x.to)])?; }
    for x in &evo.split { transport(vec![key(&x.from)], x.into.iter().map(key).collect())?; }
    for x in &evo.merged { transport(x.from.iter().map(key).collect(), vec![key(&x.into)])?; }
    if seen.len() != current.len() || next.len() != after.len() {
        return Err(invalid(OP, "incomplete native lineage"));
    }
    Ok(next)
}

impl KernelSessionV2 {
    pub(super) fn prepare_boolean_many(&self, operation: BooleanOpV2, operands: Vec<BodyId>) -> Result<Option<EntityEdit>> {
        if operation != BooleanOpV2::Union || !(3..=16).contains(&operands.len()) {
            return Err(invalid(OP, "expected an ordered union of 3 through 16 solids"));
        }
        if self.document.is_some() {
            return Err(invalid(OP, "graph-owned sessions require a document-aware multi-operand union"));
        }
        let ids: Vec<_> = operands.iter().map(EntityIdV2::from).collect();
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(invalid(OP, "duplicate operand"));
        }
        let mut scratch = KernelSessionV2::new("private-ordered-boolean")?;
        let mut original = BTreeSet::new();
        for id in &ids {
            let b = self.body(id)?;
            if !closed(b) || original.len() + count(b) > MAX_TOPOLOGY {
                return Err(invalid(OP, "expected bounded solids with one closed outer shell"));
            }
            original.extend(topology_refs(b));
            scratch.entities.insert(id.clone(), Arc::clone(&self.entities[id]));
        }
        // Only the first body survives. Preserve its lifetime reservations,
        // not unrelated records or intermediate history of the real session.
        scratch.allocated.extend(ids.iter().cloned());
        for k in self.allocated_topology.range(body_key(&operands[0])..)
            .take_while(|(owner, _)| owner == &operands[0])
        {
            if scratch.allocated_topology.len() >= MAX_LINKS {
                return Err(invalid(OP, "retained body's topology reservation budget exceeded"));
            }
            scratch.allocated_topology.insert(k.clone());
        }
        let root = &ids[0];
        let mut ancestry = Ancestors::new();
        let seed = |m: &mut Ancestors, b: &BrepBodyV2| {
            for x in topology_refs(b) { m.insert(x.clone(), BTreeSet::from([x])); }
        };
        seed(&mut ancestry, scratch.body(root)?);
        for (i, rhs) in ids[1..].iter().enumerate() {
            let left = scratch.body(root)?;
            let right = scratch.body(rhs)?;
            seed(&mut ancestry, right);
            // A sewn face-touching union can have one valid outer shell. Check
            // volumetric intersection independently of result count or display.
            let overlap = placed_boolean(left, right, BooleanOpV2::Intersection)?;
            let [common] = overlap.bodies.as_slice() else {
                return Err(invalid(OP, "step lacks a single certified volumetric intersection"));
            };
            if !closed(common) || count(common) > MAX_TOPOLOGY {
                return Err(invalid(OP, "contact or unsupported intersection"));
            }
            let volume = measure::measure(common)?.volume;
            if !volume.is_finite() || volume <= 0. {
                return Err(invalid(OP, "step lacks positive intersection volume"));
            }
            let mut union = placed_boolean(left, right, BooleanOpV2::Union)?;
            let [out] = union.bodies.as_slice() else {
                return Err(invalid(OP, "step must produce exactly one connected result"));
            };
            if out.id != operands[0] || !closed(out) || count(out) > MAX_TOPOLOGY || out == left {
                return Err(invalid(OP, "step must change exactly the retained first solid"));
            }
            scratch.freshen_boolean_topology(&mut union);
            ancestry = compose(&ancestry, &topology_refs(&union.bodies[0]), &union.evolution)?;
            let edit = scratch.replace_boolean_inputs(&[root.clone(), rhs.clone()], union)?
                .ok_or_else(||invalid(OP,"unchanged private union step"))?;
            scratch.commit(edit, (i+1) as u64);
            scratch.undo.clear();
        }
        let body = scratch.body(root)?.clone();
        let after = topology_refs(&body);
        let pairs = ancestry.into_iter().flat_map(|(t,origins)| {
            origins.into_iter().map(move |s| (s,t.clone()))
        }).collect();
        let evolution = project_lineage(OP, &original, &after, pairs)?;
        self.replace_boolean_inputs(&ids, BooleanResultV2 {bodies:vec![body],evolution})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_cross_kind_native_lineage_before_building_history() {
        let old = (BodyId("a".into()), TopologyId::Edge(EdgeId("same".into())));
        let new = (BodyId("a".into()), TopologyId::Face(FaceId("same".into())));
        let current = Ancestors::from([(old.clone(), BTreeSet::new())]);
        let next = BTreeSet::from([new.clone()]);
        let forged = TopologyEvolution {
            preserved: vec![PreservedTopology { from: topology_ref(&old), to: topology_ref(&new) }],
            ..Default::default()
        };
        assert!(compose(&current, &next, &forged).is_err());
    }

    #[test]
    fn lineage_composes_only_authored_links_and_refuses_many_to_many() {
        let f = |s: &str| (BodyId("a".into()), TopologyId::Face(FaceId(s.into())));
        let (old1, old2, mid, u, v) = (f("f1"), f("f2"), f("merged"), f("u"), f("v"));
        let origin = BTreeSet::from([old1.clone(),old2.clone()]);
        let a = Ancestors::from([(mid.clone(),origin.clone())]);
        let out=BTreeSet::from([u.clone(),v.clone()]);
        let evolved=TopologyEvolution{split:vec![SplitTopology{from:topology_ref(&mid),into:out.iter().map(topology_ref).collect()}],..Default::default()};
        let projected=compose(&a,&out,&evolved).unwrap();
        let pairs=projected.into_iter().flat_map(|(dest,src)|src.into_iter().map(move|s|(s,dest.clone()))).collect();
        assert!(project_lineage(OP,&origin,&out,pairs).is_err());
        let a=Ancestors::from([(mid.clone(),origin)]);
        let evolved=TopologyEvolution{created:vec![topology_ref(&mid)],deleted:vec![topology_ref(&mid)],..Default::default()};
        assert_eq!(compose(&a,&BTreeSet::from([mid.clone()]),&evolved).unwrap()[&mid],BTreeSet::new());
    }
}
