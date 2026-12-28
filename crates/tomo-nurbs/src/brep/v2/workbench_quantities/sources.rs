//! Resolve a quantity scope against real session entities and physical model
//! occurrences. Definition entities are borrowed, never flattened into edits.
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Plane;
use crate::brep::v2::{
    command::KernelEntityV2,
    session::KernelSessionV2,
    session_document::{properties::DocumentPropertyIndex, DocumentGeometryV2, DocumentGraphV2, DocumentGroupV2, DocumentIdV2, DocumentObjectV2, DocumentOwnerV2},
};

// Match native multi-root occurrence expansion budgets. The quantity report
// records incomplete coverage explicitly rather than silently dropping leaves.
const MAX_OCCURRENCE_LEAVES: usize = 32_768;
const MAX_OCCURRENCE_STEPS: usize = 262_144;
pub(super) type Mat = [[f64; 4]; 4];
const IDENTITY: Mat = [
    [1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.],
];
fn product(a: Mat, b: Mat) -> Mat {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}
fn frame(p: Plane) -> Mat {
    [
        [p.x_axis.x, p.y_axis.x, p.normal.x, p.origin.x],
        [p.x_axis.y, p.y_axis.y, p.normal.y, p.origin.y],
        [p.x_axis.z, p.y_axis.z, p.normal.z, p.origin.z],
        [0., 0., 0., 1.],
    ]
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct MeasureTarget {
    pub kind: String,
    pub id: String,
    pub body_id: Option<String>,
}
#[derive(Debug, Deserialize)]
pub struct MeasureScope {
    pub targets: Vec<MeasureTarget>,
}

pub(super) struct Source<'a> {
    pub id: String,
    pub root_id: String,
    pub root_name: String,
    pub kind: String,
    pub name: String,
    pub entity: &'a KernelEntityV2,
    pub part_id: Option<String>,
    pub object_id: Option<String>,
    pub instance_path: Vec<DocumentIdV2>,
    pub layer: Value,
    pub material: Value,
    pub definition: Value,
    pub groups: Vec<Value>,
    pub locked: bool,
    pub definition_to_world: Mat,
    pub geometry_to_world: Mat,
}
pub(super) struct Sources<'a> {
    pub rows: Vec<Source<'a>>,
    pub skipped: Vec<Value>,
}
fn entity_kind(entity: &KernelEntityV2) -> &'static str {
    match entity {
        KernelEntityV2::Body { .. } => "body",
        KernelEntityV2::Curve { .. } => "curve",
        KernelEntityV2::Point { .. } => "point",
    }
}

fn layer_info(index: &DocumentPropertyIndex<'_>, id: &DocumentIdV2) -> Value {
    let Some(layer) = index.layer(id) else { return Value::Null };
    let mut parts = vec![layer.name.as_str()];
    let mut parent = layer.parent.as_ref();
    while let Some(id) = parent {
        let Some(p) = index.layer(id) else { break };
        parts.push(&p.name);
        parent = p.parent.as_ref();
    }
    parts.reverse();
    json!({"id":id,"name":layer.name,"path":parts})
}
fn group_roots(groups: &BTreeMap<&str, &DocumentGroupV2>, start: &str) -> BTreeSet<String> {
    let mut leaves = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(id) = todo.pop() {
        if !visited.insert(id) { continue; }
        if let Some(g) = groups.get(id) {
            todo.extend(g.members.iter().map(|x| x.0.as_str()));
        } else {
            leaves.insert(id.to_owned());
        }
    }
    leaves
}

fn matches_part(t: &MeasureTarget, entity: &KernelEntityV2) -> bool {
    let Some(b) = entity.body() else { return false };
    match t.kind.as_str() {
        "face" => b.faces.iter().any(|f| f.id.0 == t.id),
        "edge" => b.edges.iter().any(|e| e.id.0 == t.id),
        _ => false,
    }
}

struct Resolver<'a> {
    properties: Option<DocumentPropertyIndex<'a>>,
    graph: Option<&'a DocumentGraphV2>,
    explicit: bool,
    // Fully qualified roots requested directly or through a group.
    whole: BTreeSet<(String, String)>,
    parts: Vec<MeasureTarget>,
    group_members: BTreeMap<String, Vec<Value>>,
    matched: BTreeSet<MeasureTarget>,
    result: Sources<'a>,
}
impl<'a> Resolver<'a> {
    fn matches_whole(&self, kind: &str, id: &str) -> bool {
        !self.explicit || self.whole.contains(&(kind.to_owned(), id.to_owned()))
            || self.whole.contains(&("groupMember".to_owned(), id.to_owned()))
    }
    fn add(&mut self, entity: &'a KernelEntityV2, object: Option<&'a DocumentObjectV2>,
        path: &[DocumentIdV2], transform: Mat, definition: Value, whole_requested: bool,
    ) {
        let entity_id = entity.id().0;
        let object_id = object.map(|o| o.id.0.clone());
        let leaf_id = object_id.as_deref().unwrap_or(&entity_id);
        let root = path.first().map(|id| id.0.as_str()).unwrap_or(&entity_id);
        let root_name = self.properties.as_ref().and_then(|index| path.first().and_then(|id| index.instance(id)))
            .map(|i|i.name.as_str()).or_else(||object.map(|o|o.name.as_str())).filter(|name| !name.is_empty()).unwrap_or(root);
        let occurrence = if path.is_empty() {
            entity_id.clone()
        } else {
            path.iter().map(|p| p.0.as_str()).chain([leaf_id]).collect::<Vec<_>>().join("/")
        };
        let parts: Vec<_> = self.parts.iter().filter(|t| {
            // A definition-local body ID alone is not an occurrence pick.
            let target = t.body_id.as_deref();
            (target == Some(occurrence.as_str()) ||
                (path.is_empty() && (target == Some(entity_id.as_str()) || target == Some(leaf_id))))
                && matches_part(t, entity)
        }).cloned().collect();

        let kind = entity_kind(entity);
        if path.is_empty() {
            for id in [entity_id.as_str(), leaf_id] {
                self.matched.insert(MeasureTarget {kind:kind.into(),id:id.into(),body_id:None});
            }
        }
        self.matched.extend(parts.iter().cloned());
        if !whole_requested && parts.is_empty() { return; }

        let mut layer = Value::Null;
        let mut material = Value::Null;
        let mut locked = false;
        if let (Some(index), Some(o)) = (self.properties.as_ref(), object) {
            let Ok(props) = index.resolve(&o.id, path) else {
                self.result.skipped.push(json!({"kind":kind,"id":occurrence,"reason":"invalidOccurrence"}));
                return;
            };
            {
                if !props.visible {
                    if self.explicit { self.result.skipped.push(json!({"kind":kind,"id":occurrence,"reason":"hidden"})); }
                    return;
                }
                layer = layer_info(index, &props.authored_layer);
                locked = props.locked;
                if let Some(m) = props.material.as_ref().and_then(|id| index.material(id)) {
                    material = json!({"id":m.id,"name":m.name,"owner":props.material_owner,"kind":props.material_kind});
                }
            }
        }
        let geometry_to_world = entity.body().map_or(transform, |b| product(transform,frame(b.placement.frame())));
        let mut groups = self.group_members.get(root).cloned().unwrap_or_default();
        for group in self.group_members.get(leaf_id).into_iter().flatten() {
            if !groups.contains(group) { groups.push(group.clone()); }
        }
        let mut emit = |part: Option<&MeasureTarget>| {
            let mut material = material.clone();
            if let (Some(g), Some(o), Some(p)) = (self.graph, object, part) {
                if p.kind == "face" {
                    if let Some(m) = g.materials.iter().find(|m| m.face_bindings.iter().any(|(id,f)| id == &o.id && f == &p.id)) {
                        material = json!({"id":m.id,"name":m.name,"owner":o.id,"kind":"face"});
                    }
                }
            }
            let part_id = part.map(|p| p.id.clone());
            let kind = part.map_or(kind, |p| p.kind.as_str()).to_owned();
            let display_name = object.map(|o| o.name.as_str()).filter(|s| !s.is_empty()).unwrap_or(&entity_id);
            self.result.rows.push(Source {
                id:part.map_or_else(|| occurrence.clone(), |p| format!("{occurrence}/{}/{}",p.kind,p.id)),
                root_id:root.into(),root_name:root_name.into(),kind,name:display_name.into(),entity,part_id,object_id:object_id.clone(),
                instance_path:path.to_vec(),layer:layer.clone(),material,definition:definition.clone(),
                groups:groups.clone(),locked,definition_to_world:transform,geometry_to_world,
            });
        };
        // Whole-root selection already contains the selected topology. Do not
        // include duplicate face/edge quantities when that root is in scope.
        if whole_requested { emit(None); } else {
            let mut emitted=BTreeSet::new();
            for part in &parts { if emitted.insert((&part.kind,&part.id)) { emit(Some(part)); } }
        }
    }
}

pub(super) fn resolve<'a>(session: &'a KernelSessionV2, scope: Option<&MeasureScope>) -> Sources<'a> {
    let graph = session.document_graph();
    let requested: BTreeSet<_> = scope.into_iter().flat_map(|s| s.targets.iter().cloned()).collect();
    let mut r = Resolver { properties:graph.map(DocumentPropertyIndex::new),graph,explicit:scope.is_some(),whole:BTreeSet::new(),
        parts:vec![],group_members:BTreeMap::new(),matched:BTreeSet::new(),
        result:Sources{rows:vec![],skipped:vec![]} };
    if let Some(g) = graph {
        let groups: BTreeMap<_,_> = g.groups.iter().map(|g|(g.id.0.as_str(),g)).collect();
        for group in &g.groups {
            let roots = group_roots(&groups,&group.id.0);
            let selected = requested.contains(&MeasureTarget{kind:"group".into(),id:group.id.0.clone(),body_id:None});
            for root in roots {
                r.group_members.entry(root.clone()).or_default().push(json!({"id":group.id,"name":group.name}));
                if selected { r.whole.insert(("groupMember".into(),root)); }
            }
            if selected { r.matched.insert(MeasureTarget{kind:"group".into(),id:group.id.0.clone(),body_id:None}); }
        }
    }
    for t in &requested {
        match t.kind.as_str() {
            "body" | "curve" | "point" | "instance" => { r.whole.insert((t.kind.clone(),t.id.clone())); }
            "face" | "edge" => r.parts.push(t.clone()),
            _=>{}
        }
    }
    let mut attached = BTreeSet::new();
    if let Some(g) = graph {
        for o in &g.objects {
            let DocumentGeometryV2::SessionEntity{id} = &o.geometry else { continue };
            attached.insert(id);
            if let Some(e) = session.entity(id) {
                let whole = r.matches_whole(entity_kind(e),&id.0) || r.matches_whole(entity_kind(e),&o.id.0);
                r.add(e,Some(o),&[],IDENTITY,Value::Null,whole);
            }
        }
        let definitions: BTreeMap<_,_> = g.definitions.iter().map(|d|(&d.id,d)).collect();
        let (mut visits, mut leaves) = (0usize,0usize);
        for i in g.instances.iter().filter(|i| matches!(i.owner,DocumentOwnerV2::Model)) {
            let whole = r.matches_whole("instance",&i.id.0);
            let has_part = r.parts.iter().any(|p| p.body_id.as_ref().is_some_and(|id| id.starts_with(&format!("{}/",i.id.0))));
            if !whole && !has_part { continue; }
            r.matched.insert(MeasureTarget{kind:"instance".into(),id:i.id.0.clone(),body_id:None});
            let Some(d)=definitions.get(&i.definition) else { continue };
            let definition = json!({"id":d.id,"name":d.name});
            // Same validated occurrence DAG/factors as Make2D: apply each
            // metre_transform once, then body placement in add().
            let mut todo = vec![(&i.id,IDENTITY,Vec::new())];
            while let Some((id,transform,path)) = todo.pop() {
                visits += 1;
                if visits > MAX_OCCURRENCE_STEPS || leaves >= MAX_OCCURRENCE_LEAVES {
                    r.result.skipped.push(json!({"kind":"instance","id":i.id.0,"reason":"occurrenceBudget"}));
                    break;
                }
                // The index borrows this active immutable graph.
                let Some(index)=r.properties.as_ref() else { continue };
                if let Some(node)=index.instance(id) {
                    if index.resolve(id,&path).is_ok_and(|p| !p.visible) {
                        if r.explicit { r.result.skipped.push(json!({"kind":"instance","id":id.0,"reason":"hidden"})); }
                        continue;
                    }
                    let Some(d)=definitions.get(&node.definition) else { continue };
                    if visits+todo.len()+d.members.len()>MAX_OCCURRENCE_STEPS {
                        r.result.skipped.push(json!({"kind":"instance","id":i.id.0,"reason":"occurrenceBudget"}));
                        break;
                    }
                    let mut path=path; path.push(id.clone());
                    let transform=product(transform,node.metre_transform);
                    todo.extend(d.members.iter().rev().map(|member|(member,transform,path.clone())));
                } else if let Some(o)=index.object(id) {
                    if let DocumentGeometryV2::DefinitionEntity{entity}= &o.geometry {
                        leaves+=1;
                        r.add(entity,Some(o),&path,transform,definition.clone(),whole);
                    }
                }
            }
        }
    }
    for (id,e) in session.entities() {
        if attached.contains(id) { continue; }
        let whole=r.matches_whole(entity_kind(e),&id.0);
        r.add(e,None,&[],IDENTITY,Value::Null,whole);
    }
    for t in requested.difference(&r.matched) {
        r.result.skipped.push(json!({"kind":t.kind,"id":t.id,"bodyId":t.body_id,"reason":"notFound"}));
    }
    r.result
}
