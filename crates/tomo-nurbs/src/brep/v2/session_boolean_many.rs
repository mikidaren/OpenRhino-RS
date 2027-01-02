//! Ordered native solid Booleans in an unpublished result set. Every step
//! carries its certified B-Rep and authored ancestry; one edit escapes.
use super::*;
use crate::brep::v2::command::BooleanSetOpV2;

const OP: &str = "boolean_many";
const MAX_TOPOLOGY: usize = 8192;
const MAX_LINKS: usize = 32768;

fn closed(body: &BrepBodyV2) -> bool {
    body.shells.iter().any(|s| s.kind == crate::brep::v2::ShellKind::Outer)
        && body.shells.iter().all(|s| s.kind != crate::brep::v2::ShellKind::Open)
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

/// A private result and its links back to original topology. Intermediate
/// IDs need not survive; every hop names actual native topology.
#[derive(Clone)]
struct Part {
    body: BrepBodyV2,
    ancestry: Ancestors,
}

impl Part {
    fn original(body: &BrepBodyV2) -> Self {
        Self {
            body: body.clone(),
            ancestry: topology_refs(body).into_iter()
                .map(|k| (k.clone(), BTreeSet::from([k]))).collect(),
        }
    }

    fn rekey(&mut self, id: BodyId) {
        self.body.id = id.clone();
        self.ancestry = std::mem::take(&mut self.ancestry).into_iter().map(|((_, tid), src)| {
            let tid = match tid {
                TopologyId::Body(_) => TopologyId::Body(id.clone()),
                other => other,
            };
            ((id.clone(), tid), src)
        }).collect();
    }
}

fn carry(parts: &[&Part], result: BooleanResultV2) -> Result<Vec<Part>> {
    let mut ancestry = Ancestors::new();
    for part in parts {
        for (k, src) in &part.ancestry {
            if ancestry.insert(k.clone(), src.clone()).is_some() {
                return Err(invalid(OP, "duplicate live topology in Boolean inputs"));
            }
        }
    }
    let after: BTreeSet<_> = result.bodies.iter().flat_map(topology_refs).collect();
    let mut composed = compose(&ancestry, &after, &result.evolution)?;
    let mut outputs = Vec::new();
    for body in result.bodies {
        if !closed(&body) {
            return Err(invalid(OP, "Boolean produced an open solid"));
        }
        let refs = topology_refs(&body).into_iter().map(|k| {
            let src = composed.remove(&k).ok_or_else(|| invalid(OP, "missing result ancestry"))?;
            Ok((k, src))
        }).collect::<Result<Ancestors>>()?;
        outputs.push(Part { body, ancestry: refs });
    }
    if !composed.is_empty() || outputs.iter().map(|p| count(&p.body)).sum::<usize>() > MAX_TOPOLOGY {
        return Err(invalid(OP, "Boolean result exceeds bounded topology"));
    }
    Ok(outputs)
}

fn combine(a: &Part, b: &Part, op: BooleanOpV2) -> Result<Vec<Part>> {
    carry(&[a,b], placed_boolean(&a.body,&b.body,op)?)
}

/// Union may yield multiple disconnected components. Revisit all components
/// after each actual merge so a later bridging operand can connect two
/// previously disjoint pieces. An unchanged pair never poisons a legal set.
fn union_parts(mut inputs: Vec<Part>) -> Result<Vec<Part>> {
    let mut i = 0;
    while i < inputs.len() {
        let mut j = i + 1;
        while j < inputs.len() {
            let a = &inputs[i];
            let b = &inputs[j];
            let result = placed_boolean(&a.body, &b.body, BooleanOpV2::Union)?;
            if result.bodies.len() == 2
                && result.bodies.iter().any(|body| body == &a.body)
                && result.bodies.iter().any(|body| body == &b.body)
            {
                j += 1;
                continue;
            }
            if result.bodies.len() >= 2 {
                return Err(invalid(OP, "union did not resolve the interacting components"));
            }
            let result = carry(&[a,b], result)?;
            inputs.remove(j);
            inputs.splice(i..=i, result);
            i = 0;
            j = i + 1;
            if inputs.is_empty() { break; }
        }
        i += 1;
    }
    Ok(inputs)
}

struct Allocator<'a> {
    session: &'a KernelSessionV2,
    minted: BTreeSet<BodyId>,
    ordinal: usize,
}
impl Allocator<'_> {
    fn mint(&mut self) -> BodyId {
        loop {
            self.ordinal += 1;
            // Bounded, deterministic and independent of an operand's length.
            let id = BodyId(format!("boolean-result-{}-{}", self.session.revision, self.ordinal));
            let entity=EntityIdV2::from(&id);
            let embedded=self.session.document.as_ref().is_some_and(|g|
                session_document::embedded_geometry_id(g.graph(),&entity));
            if !embedded && !self.session.allocated.contains(&entity) && self.minted.insert(id.clone()) { return id; }
        }
    }
}

/// The public topology receipt represents only 1:N or N:1 ancestry. True
/// composed many-to-many links arise when a common tool participates in
/// several independent target results. Preserve every representable link;
/// prune only contested destinations, without inventing any new ancestry.
fn representable_ancestry(
    pairs: BTreeSet<(Key,Key)>, preferred: &[BodyId],
) -> BTreeSet<(Key,Key)> {
    let mut by_source=BTreeMap::<Key,usize>::new();
    let mut by_target=BTreeMap::<Key,Vec<Key>>::new();
    for (source,target) in &pairs {
        *by_source.entry(source.clone()).or_default()+=1;
        by_target.entry(target.clone()).or_default().push(source.clone());
    }
    let mut represented=BTreeSet::new();
    for (target,sources) in by_target {
        if sources.len()<2 || sources.iter().all(|source|by_source[source]==1) {
            represented.extend(sources.into_iter().map(|source|(source,target.clone())));
            continue;
        }
        // Keep a proven original identity if it actually participates.
        let own=sources.iter().find(|source|**source==target);
        // At body granularity a newly minted product also needs a genuine
        // donor for object/layer metadata. Prefer the selected stock order,
        // not the spelling of a generated ID. The link must already exist.
        let donor=own.or_else(|| {
            if matches!(&target.1,TopologyId::Body(_)) {
                preferred.iter().find_map(|id|sources.iter().find(|source|&source.0==id))
                    .or_else(||sources.first())
            } else {
                None
            }
        });
        if let Some(source)=donor {represented.insert((source.clone(),target));}
        // An ambiguous rebuilt face/edge/etc. without self ancestry is
        // emitted as new topology by project_lineage; omitted source
        // handles are retired. Never guess a surviving subobject or paint.
    }
    represented
}

/// Distinct outer shells are physically disconnected native B-Reps, not one
/// compound display object. Preserve the actual incidence graph of each
/// shell and allocate only its body ID; no geometry is reconstituted.
fn disconnected_parts(part: Part, allocator: &mut Allocator<'_>) -> Result<Vec<Part>> {
    use crate::brep::v2::ShellKind;
    if part.body.shells.len()<=1 || part.body.shells.iter().any(|s|s.kind!=ShellKind::Outer) {
        return Ok(vec![part]);
    }
    let mut results=Vec::new();
    for (i,shell) in part.body.shells.iter().enumerate() {
        let mut body=part.body.clone();
        body.shells=vec![shell.clone()];
        body.faces.retain(|f|shell.faces.contains(&f.id));
        let loops:BTreeSet<_>=body.faces.iter().flat_map(|f|f.outer_loop.iter().chain(&f.inner_loops)).cloned().collect();
        body.loops.retain(|l|loops.contains(&l.id));
        let coedges:BTreeSet<_>=body.loops.iter().flat_map(|l|l.coedges.iter()).cloned().collect();
        body.coedges.retain(|c|coedges.contains(&c.id));
        let edges:BTreeSet<_>=body.coedges.iter().map(|c|c.edge.clone()).collect();
        body.edges.retain(|e|edges.contains(&e.id));
        let vertices:BTreeSet<_>=body.edges.iter().flat_map(|e|[e.start.clone(),e.end.clone()]).collect();
        body.vertices.retain(|v|vertices.contains(&v.id));
        validate::validate(&body,GEOMETRY_TOLERANCE)?;
        let ancestry=topology_refs(&body).into_iter().map(|r|{
            let src=part.ancestry.get(&r).ok_or_else(||invalid(OP,"unowned component topology"))?.clone();
            Ok((r,src))
        }).collect::<Result<Ancestors>>()?;
        let mut result=Part{body,ancestry};
        if i>0 {result.rekey(allocator.mint());}
        results.push(result);
    }
    Ok(results)
}

/// Binary Split retains the explicit caller-supplied inside ID and assigns
/// additional native components fresh IDs from the same session ledger.
pub(super) fn normalize_split_products(
    session:&KernelSessionV2, source:&BrepBodyV2, outside:BooleanResultV2,
    inside:BooleanResultV2, inside_id:BodyId,
)->Result<BooleanResultV2>{
    let mut allocator=Allocator{session,minted:BTreeSet::from([inside_id.clone()]),ordinal:0};
    let result=split_outputs_many(source,outside,inside,inside_id,||Ok(allocator.mint()))?;
    let original=Part::original(source);
    let mut parts=Vec::new();
    for product in carry(&[&original],result)? {
        parts.extend(disconnected_parts(product,&mut allocator)?);
    }
    let after=parts.iter().flat_map(|p|topology_refs(&p.body)).collect();
    let pairs=parts.iter().flat_map(|p|p.ancestry.iter()).flat_map(|(t,src)|src.iter().map(move|s|(s.clone(),t.clone()))).collect();
    let evolution=project_lineage("split_solid",&topology_refs(source),&after,pairs)?;
    Ok(BooleanResultV2{bodies:parts.into_iter().map(|p|p.body).collect(),evolution})
}

impl KernelSessionV2 {
    pub(super) fn prepare_boolean_many(&self, operation: BooleanOpV2, operands: Vec<BodyId>) -> Result<Option<EntityEdit>> {
        if operands.len()<2 {
            return Err(invalid(OP, "select at least two distinct solids"));
        }
        let mut targets=operands;
        let tools=targets.split_off(1);
        // Ordered intersection of all operands equals intersection of first
        // stock with every remaining tool. Union uses both sets indiscriminately.
        let operation=match operation {
            BooleanOpV2::Union=>BooleanSetOpV2::Union,
            BooleanOpV2::Difference=>BooleanSetOpV2::Difference,
            BooleanOpV2::Intersection=>BooleanSetOpV2::Intersection,
        };
        self.prepare_boolean_sets(operation, targets, tools)
    }

    pub(super) fn prepare_boolean_sets(&self, operation: BooleanSetOpV2, targets: Vec<BodyId>, tools: Vec<BodyId>) -> Result<Option<EntityEdit>> {
        let operand_count=targets.len().saturating_add(tools.len());
        let limit=operation.operand_limit();
        if targets.is_empty() || tools.is_empty() || operand_count>limit {
            return Err(invalid(OP, &format!("select one or more solids in each set, up to {limit} total for this operation")));
        }
        let large_cut=operand_count>BooleanSetOpV2::Union.operand_limit();
        let mut ids: Vec<_> = targets.iter().chain(&tools).map(EntityIdV2::from).collect();
        if ids.iter().collect::<BTreeSet<_>>().len()!=ids.len() {
            return Err(invalid(OP, "duplicate Boolean operand"));
        }
        self.check_editable_roots(ids.iter())?;
        let mut parts = ids.iter().map(|id| self.body(id).map(Part::original)).collect::<Result<Vec<_>>>()?;
        if parts.iter().any(|p| !closed(&p.body))
            || parts.iter().map(|p| count(&p.body)).sum::<usize>() > MAX_TOPOLOGY {
            return Err(invalid(OP,"expected bounded closed solid inputs"));
        }
        let cutters = parts.split_off(targets.len());
        let split=operation==BooleanSetOpV2::Split;
        let mut allocator=Allocator{session:self,minted:BTreeSet::new(),ordinal:0};
        let mut outputs = if operation==BooleanSetOpV2::Union {
            parts.extend(cutters);
            union_parts(parts)?
        } else {
            let mut outputs=Vec::new();
            let mut used=BTreeSet::new();
            let mut finished_topology=0;
            for target in parts {
                let mut active=vec![target];
                for cutter in &cutters {
                    let mut next=Vec::new();
                    let mut next_topology=finished_topology;
                    for part in &active {
                        let start=next.len();
                        if split {
                            let outside=placed_boolean(&part.body,&cutter.body,BooleanOpV2::Difference)?;
                            let inside=placed_boolean(&part.body,&cutter.body,BooleanOpV2::Intersection)?;
                            // A disjoint/containing cutter does not partition
                            // this stock; preserve it and continue other cuts.
                            if outside.bodies.is_empty() || inside.bodies.is_empty() {
                                next.push(part.clone());
                            } else {
                                let inside_id=allocator.mint();
                                let result=split_outputs_many(&part.body,outside,inside,inside_id,||Ok(allocator.mint()))?;
                                for product in carry(&[part],result)? {
                                    next.extend(disconnected_parts(product,&mut allocator)?);
                                }
                            }
                        } else {
                            let op=if operation==BooleanSetOpV2::Difference {BooleanOpV2::Difference} else {BooleanOpV2::Intersection};
                            // A previous cutter can be the retained native
                            // result (containment). Each tool ID is distinct.
                            for product in combine(part,cutter,op)? {
                                next.extend(disconnected_parts(product,&mut allocator)?);
                            }
                        }
                        if large_cut {
                            next_topology+=next[start..].iter().map(|p|count(&p.body)).sum::<usize>();
                            if next_topology>MAX_TOPOLOGY {
                                return Err(invalid(OP,"Boolean result exceeds bounded topology"));
                            }
                        }
                    }
                    active=next;
                    if active.is_empty() { break; }
                }
                if large_cut {finished_topology+=active.iter().map(|p|count(&p.body)).sum::<usize>();}
                for mut part in active {
                    // Multiple target intersections can retain the same
                    // tool identity. Use each native ID at most once and
                    // remap subsequent genuine products, including lineage.
                    if !used.insert(part.body.id.clone()) {
                        part.rekey(allocator.mint());
                        used.insert(part.body.id.clone());
                    }
                    outputs.push(part);
                }
            }
            outputs
        };
        // Retain cutters when not a single stock changed; this is a legal
        // no-op, not an edit that discards only the tool selection.
        if operation==BooleanSetOpV2::Difference && outputs.len()==targets.len()
            && targets.iter().all(|id|self.body(&EntityIdV2::from(id)).is_ok_and(|old|
                outputs.iter().any(|part| &part.body==old))) { return Ok(None); }
        if split { ids.truncate(targets.len()); }
        let original = ids.iter().map(|id|self.body(id).map(topology_refs)).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect::<BTreeSet<_>>();
        if outputs.iter().map(|p|count(&p.body)).sum::<usize>()>MAX_TOPOLOGY {
            return Err(invalid(OP,"Boolean result exceeds bounded topology"));
        }
        let after=outputs.iter().flat_map(|p|topology_refs(&p.body)).collect();
        let pairs=outputs.iter().flat_map(|p|p.ancestry.iter()).flat_map(|(t,src)|src.iter().map(move|s|(s.clone(),t.clone()))).collect();
        let evolution=project_lineage(OP,&original,&after,representable_ancestry(pairs,&targets))?;
        let mut result=BooleanResultV2{bodies:outputs.drain(..).map(|p|p.body).collect(),evolution};
        self.freshen_boolean_topology(&mut result);
        self.replace_boolean_inputs(&ids,result)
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
    fn ambiguous_composed_body_links_are_projected_without_false_ancestry() {
        let key=|id:&str|body_key(&BodyId(id.into()));
        let (a,b,tool,new)=(key("a"),key("b"),key("tool"),key("new"));
        let pairs=BTreeSet::from([(a.clone(),a.clone()),(tool.clone(),a.clone()),
            (b.clone(),new.clone()),(tool.clone(),new.clone())]);
        let actual=representable_ancestry(pairs.clone(),&[BodyId("a".into()),BodyId("b".into())]);
        assert!(actual.is_subset(&pairs));
        assert_eq!(actual,BTreeSet::from([(a.clone(),a),(b,new)]));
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

#[cfg(test)]
mod positive_sets {
    use super::*;
    use crate::brep::v2::primitives::create_box;
    use tomo_geom::Plane;

    fn scene(rows: &[(&str,[f64;3],[f64;3])]) -> KernelSessionV2 {
        let mut session=KernelSessionV2::new("actual-boolean-set").unwrap();
        for (name,origin,size) in rows {
            let p=RigidPlacement::try_from(Plane{origin:Vec3::new(origin[0],origin[1],origin[2]),..Plane::xy()}).unwrap();
            let b=create_box(BodyId((*name).into()),p,size[0],size[1],size[2]).unwrap();
            session.execute(KernelCommandV2::ImportBrep{archive:serde_json::to_string(&b).unwrap()}).unwrap();
        }
        session
    }
    fn cmd(value:serde_json::Value) -> KernelCommandV2 {serde_json::from_value(value).unwrap()}
    fn wire(op:&str,targets:&[&str],tools:&[&str]) -> KernelCommandV2 {
        cmd(serde_json::json!({"type":"boolean_sets","operation":op,"targets":targets,"tools":tools}))
    }
    fn state(s:&KernelSessionV2)->Vec<String>{
        s.entities().map(|r|serde_json::to_string(&r).unwrap()).collect()
    }
    fn volume(s:&KernelSessionV2,id:&str)->f64{
        let b=s.body(&EntityIdV2(id.into())).unwrap();
        validate::validate(b,GEOMETRY_TOLERANCE).unwrap();
        measure::measure(b).unwrap().volume
    }
    fn atomic(s:&mut KernelSessionV2, command:KernelCommandV2) {
        let before=state(s);
        let rev=s.revision();
        let old=s.history_depths();
        let KernelOutputV2::Preview{lease,change}=s.execute(KernelCommandV2::Preview {
            owner:"set-preview".into(),base_revision:rev,edit:Box::new(command)
        }).unwrap().output else {panic!("no native preview")};
        assert_eq!(before,state(s));
        let KernelOutputV2::Edited{change:published}=s.execute(KernelCommandV2::CommitPreview{lease}).unwrap().output else {panic!("no native edit")};
        assert_eq!(change,published);
        assert_eq!(s.revision(),rev+1);
        assert_eq!(s.history_depths().0,old.0+1);
        let after=state(s);
        let archive=s.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("fresh",&archive).unwrap();
        assert_eq!(state(&cold),after);
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert_eq!(state(&cold),before);
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(state(&cold),after);
    }

    #[test]
    fn three_union_late_bridge_atomic() {
        let mut s=scene(&[("a",[0.,0.,0.],[2.,1.,1.]),("b",[3.,0.,0.],[2.,1.,1.]),("c",[1.,0.,0.],[3.,1.,1.])]);
        atomic(&mut s,cmd(serde_json::json!({"type":"boolean_many","operation":"union","operands":["a","b","c"]})));
        assert_eq!(s.entities().count(),1);
        assert!((volume(&s,"a")-5.).abs()<1e-8);
    }

    #[test]
    fn ordered_three_intersection_retains_native_contained_rhs() {
        let mut s=scene(&[("a",[0.,0.,0.],[10.,10.,10.]),("b",[1.,1.,1.],[7.,7.,7.]),("c",[2.,2.,2.],[3.,3.,3.])]);
        atomic(&mut s,cmd(serde_json::json!({"type":"boolean_many","operation":"intersection","operands":["a","b","c"]})));
        assert_eq!(s.entities().count(),1);
        assert!((volume(&s,"c")-27.).abs()<1e-9);
    }

    #[test]
    fn empty_intersection_consumes_full_selection() {
        let mut s=scene(&[("a",[0.,0.,0.],[3.,3.,3.]),("b",[7.,0.,0.],[2.,2.,2.]),("c",[10.,0.,0.],[1.,1.,1.])]);
        atomic(&mut s,cmd(serde_json::json!({"type":"boolean_many","operation":"intersection","operands":["a","b","c"]})));
        assert_eq!(s.entities().count(),0);
    }

    #[test]
    fn common_cutter_intersection_of_two_stocks_has_truthful_body_ancestry() {
        let stock=[("a",[0.15,0.23,0.],[4.,4.,4.]),("b",[6.15,0.23,0.],[4.,4.,4.]),("tool",[2.15,-1.,1.],[6.,6.,2.])];
        let mut s=scene(&stock);
        atomic(&mut s,wire("intersection",&["a","b"],&["tool"]));
        assert_eq!(s.entities().count(),2);
        assert!((volume(&s,"a")-16.).abs()<1e-8);
        assert!((volume(&s,"b")-16.).abs()<1e-8);
        assert!(s.entity(&EntityIdV2("tool".into())).is_none());
    }

    #[test]
    fn common_cutter_difference_keeps_two_independently_editable_stocks() {
        let stock=[("a",[0.15,0.23,0.],[4.,4.,4.]),("b",[6.15,0.23,0.],[4.,4.,4.]),("tool",[2.15,-1.,1.],[6.,6.,2.])];
        let mut s=scene(&stock);
        atomic(&mut s,wire("difference",&["a","b"],&["tool"]));
        assert_eq!(s.entities().count(),2);
        assert!((volume(&s,"a")-48.).abs()<1e-8);
        assert!((volume(&s,"b")-48.).abs()<1e-8);
    }

    #[test]
    fn seventeen_cutters_via_public_wire_preserve_atomic_native_history() {
        let mut owned=vec![("wall".to_string(),[0.125,-0.25,0.],[40.,1.,4.])];
        for i in 0..17 {
            owned.push((format!("tool{i}"),[2.*(i+1) as f64-0.375,-1.25,1.5],[1.,3.,1.]));
        }
        owned.push(("sentinel".into(),[50.,0.,0.],[1.,1.,1.]));
        let rows=owned.iter().map(|(n,p,s)|(n.as_str(),*p,*s)).collect::<Vec<_>>();
        let tools=owned[1..18].iter().map(|(n,_,_)|n.as_str()).collect::<Vec<_>>();
        let mut s=scene(&rows);
        atomic(&mut s,wire("difference",&["wall"],&tools));
        assert_eq!(s.entities().count(),2);
        assert!((volume(&s,"wall")-143.).abs()<1e-8);
        assert_eq!(volume(&s,"sentinel"),1.);
    }

    #[test]
    fn ordered_difference_two_through_window_cutters_is_one_edit() {
        let mut s=scene(&[("wall",[0.15,0.23,0.],[8.,1.,4.]),("window1",[1.15,-1.,1.],[1.,4.,1.]),("window2",[4.15,-1.,1.],[1.,4.,1.]),("sentinel",[22.,0.,0.],[1.,1.,1.])]);
        atomic(&mut s,wire("difference",&["wall"],&["window1","window2"]));
        assert_eq!(s.entities().count(),2);
        assert!((volume(&s,"wall")-30.).abs()<1e-6);
        assert_eq!(volume(&s,"sentinel"),1.);
    }

    #[test]
    fn difference_without_material_overlap_preserves_every_object() {
        let mut s=scene(&[("a",[0.,0.,0.],[4.,1.,1.]),("b",[4.,0.,0.],[1.,1.,1.]),("c",[7.,0.,0.],[1.,1.,1.])]);
        let before=s.export_checkpoint_json().unwrap();
        assert_eq!(s.execute(wire("difference",&["a"],&["b","c"])).unwrap().output,KernelOutputV2::Unchanged);
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
    }

    #[test]
    fn binary_split_disconnected_outside_components_remain_independent_solids() {
        let mut s=scene(&[("stock",[0.,0.,0.],[8.,3.,3.]),("cutter",[3.,-1.,-1.],[2.,6.,6.])]);
        atomic(&mut s,cmd(serde_json::json!({"type":"split_solid","body":"stock","cutter":"cutter","inside_body":"inside"})));
        assert_eq!(s.entities().count(),4);
        assert_eq!(volume(&s,"cutter"),72.);
        assert!((volume(&s,"inside")-18.).abs()<1e-9);
        let mut outside=Vec::new();
        for (id,e) in s.entities() {
            if !["cutter","inside"].contains(&id.0.as_str()) {
                let body=e.body().unwrap();
                assert_eq!(body.shells.len(),1);
                outside.push(measure::measure(body).unwrap().volume);
            }
        }
        assert_eq!(outside.len(),2);
        assert!(outside.iter().all(|v|(*v-27.).abs()<1e-9));
    }

    #[test]
    fn multiple_cutter_split_keeps_tools_and_partitions_stock_once() {
        let mut s=scene(&[("a",[0.,0.,0.],[8.,3.,3.]),("b",[-1.,-1.,-1.],[3.,6.,6.]),("c",[6.,-1.,-1.],[3.,6.,6.])]);
        atomic(&mut s,wire("split",&["a"],&["b","c"]));
        assert_eq!(s.entities().count(),5);
        assert_eq!(volume(&s,"b"),108.);
        assert_eq!(volume(&s,"c"),108.);
        let stock_volume=s.entities().filter(|(id,_)| !["b","c"].contains(&id.0.as_str()))
            .map(|(_,entity)|measure::measure(entity.body().unwrap()).unwrap().volume).sum::<f64>();
        assert!((stock_volume-72.).abs()<1e-9);
    }
}
