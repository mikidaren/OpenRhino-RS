//! Packed /7 and lossless derived-reservation /8 exact history. No display geometry or weakened replay path.
use super::*;
use session_document::{
    DocumentDefinitionV2, DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGroupV2,
    DocumentIdV2, DocumentInstanceV2, DocumentLayerV2, DocumentMaterialSourceV2,
    DocumentMaterialV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    DocumentSourceOmissionV2,
};
use serde::de::SeqAccess;

const ROW_LIMIT: usize = 32_768;

/// Use the compact codec automatically for repeated large graphs or a
/// large exact geometry pool. Small archives keep their legacy framing.
pub(super) fn prefers_compact(session: &KernelSessionV2) -> bool {
    let mut graph_count = 0usize;
    let mut work = 0usize;
    for edit in session.undo.iter().chain(session.redo.iter().rev()) {
        let Some(doc) = &edit.document else { continue };
        let graph = doc.graph();
        graph_count += 1;
        work = work.saturating_add(
            graph.layers.len() + graph.materials.len() + graph.groups.len()
                + graph.definitions.len() + graph.objects.len() + graph.instances.len(),
        );
        for row in &graph.objects {
            if let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry {
                if let Some(body) = entity.body() {
                    work = work.saturating_add(body.faces.len() + body.edges.len() + body.coedges.len());
                }
            }
        }
        if graph_count >= 2 && (work >= 4096 || graph_count >= 16) {
            return true;
        }
    }
    // Loose geometry can have long histories without any document graph.
    // Account for distinct retained snapshots, not references to the same
    // immutable snapshot in adjacent edits, and approximate body size from
    // its topology tables without serializing legacy JSON as a probe.
    let mut snapshots = BTreeSet::new();
    let mut body_work = 0usize;
    for edit in session.undo.iter().chain(session.redo.iter().rev()) {
        for entity in edit.records.iter().flat_map(|r|[r.before.as_ref(),r.after.as_ref()]).flatten() {
            if snapshots.insert(Arc::as_ptr(entity)) {
                if let Some(body) = entity.body() {
                    body_work = body_work.saturating_add(
                        body.vertices.len()+body.edges.len()+body.coedges.len()
                            +body.loops.len()+body.faces.len()+body.shells.len(),
                    );
                }
                if snapshots.len() >= 4096 || body_work >= 8192 {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn is_compact(src: &str) -> Result<bool> {
    // Fast path for the canonical first field; noncanonical key ordering
    // remains accepted through a nonallocating ignored-value schema probe.
    if let Some(rest) = src.strip_prefix(r#"{"schema":"tomo.session-history/"#) {
        if matches!(rest.as_bytes(), [b'7' | b'8', b'"', ..]) {
            return Ok(true);
        }
        if matches!(rest.as_bytes(), [b'1'..=b'6', b'"', ..]) {
            return Ok(false);
        }
    }
    #[derive(Deserialize)]
    struct Header { schema: String }
    let Named(header): Named<Header> = serde_json::from_str(src).map_err(BrepV2Error::from)?;
    Ok(matches!(header.schema.as_str(), COMPACT_SCHEMA | DERIVED_RESERVATIONS_SCHEMA))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PackedSnapshot<B> {
    /// Externally tagged: read the nested body directly as a strict map,
    /// never through internally tagged serde content or a JSON Value tree.
    Body(B),
    Ordinary(Named<Snapshot>),
}

#[derive(Deserialize)]
#[serde(transparent)]
struct StrictBody(
    #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::body_record")]
    BrepBodyV2,
);

impl PackedSnapshot<StrictBody> {
    fn decode(self) -> Result<StoredEntity> {
        match self {
            Self::Body(StrictBody(body)) => {
                checked_placement(body.placement)?;
                validate::validate(&body, GEOMETRY_TOLERANCE)?;
                let entity = KernelEntityV2::Body { body };
                valid_id(&entity.id().0, "snapshot entity")?;
                Ok(Arc::new(entity))
            }
            Self::Ordinary(Named(snapshot)) => {
                check(!matches!(snapshot, Snapshot::Body{..}), "compact body must be a named body record")?;
                snapshot.decode()
            }
        }
    }
}

#[derive(Default)]
struct Pool<'a> {
    entities: Vec<&'a StoredEntity>,
    pointers: BTreeMap<*const KernelEntityV2, usize>,
    // A legacy cold-open retained separate arcs in each graph. Also intern
    // equal versions of the same durable entity when migrating that history.
    identities: BTreeMap<EntityIdV2, Vec<usize>>,
}

impl<'a> Pool<'a> {
    fn intern(&mut self, entity: &'a StoredEntity) -> usize {
        let ptr = Arc::as_ptr(entity);
        if let Some(&old) = self.pointers.get(&ptr) {
            return old;
        }
        let versions = self.identities.entry(entity.id()).or_default();
        let i = versions.iter().copied().find(|&i| self.entities[i].as_ref() == entity.as_ref())
            .unwrap_or_else(|| {
                let i = self.entities.len();
                self.entities.push(entity);
                versions.push(i);
                i
            });
        self.pointers.insert(ptr, i);
        i
    }

    fn snapshots(self) -> Result<Vec<Named<PackedSnapshot<&'a BrepBodyV2>>>> {
        self.entities.into_iter().map(|entity| {
            Ok(Named(match entity.as_ref() {
                KernelEntityV2::Body { body } => PackedSnapshot::Body(body),
                other => PackedSnapshot::Ordinary(Named(Snapshot::encode(other)?)),
            }))
        }).collect()
    }
}

trait RowId {
    fn id(&self) -> &DocumentIdV2;
}
macro_rules! rows_with_ids {
    ($($t:ty),+ $(,)?) => {$(impl RowId for $t { fn id(&self) -> &DocumentIdV2 { &self.id } })+};
}

rows_with_ids!(DocumentDefinitionV2, DocumentGroupV2, DocumentInstanceV2, DocumentLayerV2,
    DocumentMaterialV2, DocumentObjectV2, PackedObject);

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PackedGeometry {
    SessionEntity { id: EntityIdV2 },
    DefinitionEntity { snapshot: usize },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PackedObject {
    id: DocumentIdV2,
    name: String,
    owner: DocumentOwnerV2,
    mode: DocumentObjectModeV2,
    layer: DocumentIdV2,
    #[serde(deserialize_with = "nullable")]
    material: Option<DocumentIdV2>,
    material_source: DocumentMaterialSourceV2,
    geometry: PackedGeometry,
}

impl PackedObject {
    fn encode<'a>(value: &'a DocumentObjectV2, pool: &mut Pool<'a>) -> Self {
        Self {
            id: value.id.clone(), name: value.name.clone(),
            owner: value.owner.clone(), mode: value.mode, layer: value.layer.clone(),
            material: value.material.clone(), material_source: value.material_source,
            geometry: match &value.geometry {
                DocumentGeometryV2::SessionEntity {id} => PackedGeometry::SessionEntity {id:id.clone()},
                DocumentGeometryV2::DefinitionEntity {entity} => PackedGeometry::DefinitionEntity {snapshot:pool.intern(entity)},
            },
        }
    }

    fn decode(self, pool: &[StoredEntity], used: &mut [bool]) -> Result<DocumentObjectV2> {
        let geometry = match self.geometry {
            PackedGeometry::SessionEntity { id } => DocumentGeometryV2::SessionEntity { id },
            PackedGeometry::DefinitionEntity { snapshot } => {
                let entity = pool.get(snapshot).ok_or_else(|| invalid("dangling definition snapshot index"))?;
                used[snapshot] = true;
                DocumentGeometryV2::DefinitionEntity { entity: entity.clone() }
            }
        };
        Ok(DocumentObjectV2 {
            id: self.id, name: self.name, owner: self.owner, mode: self.mode,
            layer: self.layer, material: self.material, material_source: self.material_source, geometry,
        })
    }
}

fn bounded_rows<'de,D: Deserializer<'de>,T: Deserialize<'de>>(d: D) -> std::result::Result<Vec<T>, D::Error> {
    struct Rows<T>(std::marker::PhantomData<T>);
    impl<'de,T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
            f.write_str("bounded checkpoint table rows")
        }
        fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->std::result::Result<Self::Value,A::Error> {
            let mut rows = Vec::new();
            while let Some(row) = a.next_element()? {
                if rows.len() == ROW_LIMIT {
                    return Err(serde::de::Error::custom("compact checkpoint table exceeds row budget"));
                }
                rows.push(row);
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows(std::marker::PhantomData))
}
fn present_order<'de,D:Deserializer<'de>>(d:D)->std::result::Result<Option<Vec<DocumentIdV2>>,D::Error>{
    bounded_rows(d).map(Some)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize="T: Deserialize<'de>"))]
struct Table<T> {
    #[serde(default, skip_serializing_if="Vec::is_empty", deserialize_with="bounded_rows")]
    remove: Vec<DocumentIdV2>,
    #[serde(default, skip_serializing_if="Vec::is_empty", deserialize_with="bounded_rows")]
    upsert: Vec<Named<T>>,
    /// Unchanged rows preserve their order; additions append in wire order.
    /// Only an actual table reorder carries a complete permutation.
    #[serde(default, skip_serializing_if="Option::is_none", deserialize_with="present_order")]
    order: Option<Vec<DocumentIdV2>>,
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Self {remove:Vec::new(), upsert:Vec::new(), order:None}
    }
}

impl<T> Table<T> {
    fn empty(table: &Named<Self>) -> bool {
        let table = &table.0;
        table.remove.is_empty() && table.upsert.is_empty() && table.order.is_none()
    }

    fn between<'a,R:RowId+PartialEq+'a>(old:&'a [R], next:&'a [R], pack:impl FnMut(&'a R)->T) -> Named<Self> {
        Self::between_by(old,next,PartialEq::eq,pack)
    }

    fn between_by<'a,R:RowId+'a>(old:&'a [R], next:&'a [R],
        equal:impl Fn(&R,&R)->bool, mut pack:impl FnMut(&'a R)->T) -> Named<Self> {
        if old.len()==next.len() && old.iter().zip(next).all(|(a,b)|equal(a,b)) {
            return Named(Self::default());
        }
        let was: BTreeMap<_,_> = old.iter().map(|r| (r.id(),r)).collect();
        let now: BTreeSet<_> = next.iter().map(RowId::id).collect();
        let clean_order = old.iter().map(RowId::id).filter(|id|now.contains(id))
            .chain(next.iter().map(RowId::id).filter(|id|!was.contains_key(id)))
            .eq(next.iter().map(RowId::id));
        Named(Self {
            remove: old.iter().map(RowId::id).filter(|id|!now.contains(id)).cloned().collect(),
            upsert: next.iter().filter(|r|!was.get(r.id()).is_some_and(|prior|equal(prior,r))).map(|r|Named(pack(r))).collect(),
            order: (!clean_order).then(||next.iter().map(|r|r.id().clone()).collect()),
        })
    }

    fn apply<R:RowId>(self, old:Vec<R>, mut unpack:impl FnMut(T)->Result<R>) -> Result<Vec<R>> {
        let mut remove = BTreeSet::new();
        for id in self.remove {
            check(remove.insert(id), "duplicate table removal")?;
        }
        let mut indices = BTreeMap::new();
        let mut upsert = Vec::new();
        for Named(row) in self.upsert {
            let row = unpack(row)?;
            check(!remove.contains(row.id()) && indices.insert(row.id().clone(), upsert.len()).is_none(),
                "duplicate or conflicting table update")?;
            upsert.push(Some(row));
        }
        let mut next = Vec::with_capacity(old.len().saturating_add(upsert.len()).min(ROW_LIMIT));
        for row in old {
            if !remove.remove(row.id()) {
                match indices.get(row.id()) {
                    Some(&i) => next.push(upsert[i].take().ok_or_else(||invalid("duplicate base table row"))?),
                    None => next.push(row),
                }
            }
        }
        check(remove.is_empty(), "table removal targets absent row")?;
        next.extend(upsert.into_iter().flatten());
        check(next.len() <= ROW_LIMIT, "compact table exceeds row budget")?;
        if let Some(order) = self.order {
            check(order.len() == next.len(), "bad table permutation length")?;
            let mut rows: BTreeMap<_,_> = next.into_iter().map(|row| (row.id().clone(),row)).collect();
            next = order.into_iter().map(|id| rows.remove(&id).ok_or_else(||invalid("table permutation contains absent or duplicate row")))
                .collect::<Result<_>>()?;
            check(rows.is_empty(), "table permutation omits rows")?;
        }
        Ok(next)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GraphHeader {
    schema: DocumentGraphSchemaV2,
    unit_system: u32,
    metres_per_unit: f64,
    source_omissions: Vec<Named<DocumentSourceOmissionV2>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GraphPatch {
    #[serde(default, skip_serializing_if="Option::is_none", deserialize_with="present_document")]
    initial: Option<Named<GraphHeader>>,
    #[serde(default, skip_serializing_if="Table::empty")]
    layers: Named<Table<DocumentLayerV2>>,
    #[serde(default, skip_serializing_if="Table::empty")]
    materials: Named<Table<DocumentMaterialV2>>,
    #[serde(default, skip_serializing_if="Table::empty")]
    groups: Named<Table<DocumentGroupV2>>,
    #[serde(default, skip_serializing_if="Table::empty")]
    definitions: Named<Table<DocumentDefinitionV2>>,
    #[serde(default, skip_serializing_if="Table::empty")]
    objects: Named<Table<PackedObject>>,
    #[serde(default, skip_serializing_if="Table::empty")]
    instances: Named<Table<DocumentInstanceV2>>,
}

// Both inputs belong to validated, immutable session graphs. Comparing
// shared exact geometry by identity avoids walking unchanged B-Reps just
// to discover that a layer or instance placement was the only edit.
fn same_validated_object(a:&DocumentObjectV2,b:&DocumentObjectV2)->bool {
    a.id==b.id && a.name==b.name && a.owner==b.owner && a.mode==b.mode
        && a.layer==b.layer && a.material==b.material && a.material_source==b.material_source
        && match (&a.geometry,&b.geometry) {
            (DocumentGeometryV2::DefinitionEntity {entity:a},DocumentGeometryV2::DefinitionEntity {entity:b}) => Arc::ptr_eq(a,b) || a==b,
            (a,b) => a==b,
        }
}

impl GraphPatch {
    fn between<'a>(old:Option<&'a DocumentGraphV2>, graph:&'a DocumentGraphV2, pool:&mut Pool<'a>) -> Self {
        Self {
            initial: old.is_none().then(|| Named(GraphHeader {
                schema:graph.schema, unit_system:graph.unit_system, metres_per_unit:graph.metres_per_unit,
                source_omissions:graph.source_omissions.iter().cloned().map(Named).collect(),
            })),
            layers:Table::between(old.map_or(&[],|g|g.layers.as_slice()),&graph.layers,Clone::clone),
            materials:Table::between(old.map_or(&[],|g|g.materials.as_slice()),&graph.materials,Clone::clone),
            groups:Table::between(old.map_or(&[],|g|g.groups.as_slice()),&graph.groups,Clone::clone),
            definitions:Table::between(old.map_or(&[],|g|g.definitions.as_slice()),&graph.definitions,Clone::clone),
            objects:Table::between_by(old.map_or(&[],|g|g.objects.as_slice()),&graph.objects,same_validated_object,|r|PackedObject::encode(r,pool)),
            instances:Table::between(old.map_or(&[],|g|g.instances.as_slice()),&graph.instances,Clone::clone),
        }
    }

    fn apply(self, base:Option<&DocumentGraphV2>, pool:&[StoredEntity], used:&mut [bool]) -> Result<DocumentGraphV2> {
        let mut graph = match (base,self.initial) {
            (Some(old),None) => old.clone(),
            (None,Some(Named(header))) => DocumentGraphV2 {
                schema:header.schema, unit_system:header.unit_system, metres_per_unit:header.metres_per_unit,
                source_omissions:header.source_omissions.into_iter().map(|Named(row)|row).collect(),
                layers:Vec::new(), materials:Vec::new(), groups:Vec::new(), definitions:Vec::new(),
                objects:Vec::new(), instances:Vec::new(),
            },
            _ => return Err(invalid("compact graph initial/header mismatch")),
        };
        if !Table::empty(&self.layers) { graph.layers=self.layers.0.apply(graph.layers,Ok)?; }
        if !Table::empty(&self.materials) { graph.materials=self.materials.0.apply(graph.materials,Ok)?; }
        if !Table::empty(&self.groups) { graph.groups=self.groups.0.apply(graph.groups,Ok)?; }
        if !Table::empty(&self.definitions) { graph.definitions=self.definitions.0.apply(graph.definitions,Ok)?; }
        if !Table::empty(&self.objects) { graph.objects=self.objects.0.apply(graph.objects,|r|r.decode(pool,used))?; }
        if !Table::empty(&self.instances) { graph.instances=self.instances.0.apply(graph.instances,Ok)?; }
        Ok(graph)
    }
}

fn retained_reservations(session:&KernelSessionV2)->BTreeMap<&BodyId,Vec<&BrepBodyV2>> {
    let mut roots=BTreeMap::<_,Vec<_>>::new();
    let mut seen=BTreeSet::new();
    for body in session.undo.iter().chain(session.redo.iter().rev())
        .flat_map(|edit|&edit.records).filter_map(|row| row.after.as_deref().and_then(KernelEntityV2::body)) {
        if seen.insert(std::ptr::from_ref(body)) { roots.entry(&body.id).or_default().push(body); }
    }
    roots
}

fn reservation_name(id:&TopologyId)->(u8,&str) {
    match id {
        TopologyId::Body(id)=>(0,&id.0),
        TopologyId::Shell(id)=>(1,&id.0),
        TopologyId::Face(id)=>(2,&id.0),
        TopologyId::Loop(id)=>(3,&id.0),
        TopologyId::Coedge(id)=>(4,&id.0),
        TopologyId::Edge(id)=>(5,&id.0),
        TopologyId::Vertex(id)=>(6,&id.0),
    }
}

fn extend_names<'a>(body:&'a BrepBodyV2, names:&mut BTreeSet<(u8,&'a str)>) {
    names.insert((0,&body.id.0));
    names.extend(body.shells.iter().map(|r|(1,r.id.0.as_str())));
    names.extend(body.faces.iter().map(|r|(2,r.id.0.as_str())));
    names.extend(body.loops.iter().map(|r|(3,r.id.0.as_str())));
    names.extend(body.coedges.iter().map(|r|(4,r.id.0.as_str())));
    names.extend(body.edges.iter().map(|r|(5,r.id.0.as_str())));
    names.extend(body.vertices.iter().map(|r|(6,r.id.0.as_str())));
}

pub(super) fn write(session:&KernelSessionV2, out:impl std::io::Write, derived:bool) -> Result<()> {
    let mut pool = Pool::default();
    let mut edits = Vec::new();
    let mut witnessed = Vec::new();
    let mut previous = None;
    let mut witness_work=0;
    let mut live_count:usize=0;
    for edit in session.undo.iter().chain(session.redo.iter().rev()) {
        if let Some(w)=&edit.mixed_witness {
            w.charge(live_count,session.allocated_document.len(),edit.records.len(),&mut witness_work)?;
            witnessed.push(edits.len());
        }
        live_count+=edit.records.iter().filter(|r|r.before.is_none()).count();
        live_count=live_count.checked_sub(edit.records.iter().filter(|r|r.after.is_none()).count())
            .ok_or_else(||invalid("invalid live count"))?;
        let records = edit.records.iter().map(|row| Named(Delta {
            id: row.id.clone(), before: row.before.as_ref().map(|e|pool.intern(e)),
            after: row.after.as_ref().map(|e|pool.intern(e)),
        })).collect();
        let document = edit.document.as_deref().map(|doc| {
            let graph=doc.graph();
            let patch=GraphPatch::between(previous,graph,&mut pool);
            previous=Some(graph);
            Named(patch)
        });
        edits.push(Named(Edit {
            records, evolution:edit.authored_evolution.clone(), document, ifc:edit.ifc_changes(),
            document_mutation:edit.document_mutation, document_batch:edit.document_batch,
            exchange_group_import: !edit.document_mutation && edit.document.as_ref().is_some_and(|g|session_document::graph_has_nested_groups(g.graph())),
            mixed_witness:edit.mixed_witness.clone().map(Named),
        }));
    }
    let current=session.entities.values().map(|entity|pool.intern(entity)).collect();
    // Index immutable root snapshots by owner. Do not allocate another
    // document-sized set of cloned topology strings just to encode extras.
    let retained=derived.then(||retained_reservations(session));
    let mut prior_owner=None;
    let mut names=BTreeSet::new();
    let reservations=session.allocated_topology.iter().filter_map(|pair|{
        let (owner,id)=pair;
        if let Some(index)=retained.as_ref() {
            // Reservations are sorted by owner. Index only one owner's
            // topology names at a time; consider every retained version.
            if prior_owner!=Some(owner) {
                prior_owner=Some(owner);
                names.clear();
                if let Some(bodies)=index.get(owner) {
                    for body in bodies { extend_names(body,&mut names); }
                }
            }
            if names.contains(&reservation_name(id)) { return None; }
        }
        Some(topology_ref(pair))
    }).collect();
    serde_json::to_writer(out,&Archive {
        schema:if derived{DERIVED_RESERVATIONS_SCHEMA}else{COMPACT_SCHEMA}.into(), revision:session.revision, cursor:session.undo.len(),
        snapshots:pool.snapshots()?, edits, current, witnessed,
        allocated:session.allocated.iter().cloned().collect(),
        allocated_topology:reservations,
        allocated_document:session.document_mutation_seen.then(||session.allocated_document.iter().cloned().collect()),
    }).map_err(|e|BrepV2Error::from(e).into())
}

pub(super) fn read(session:KernelSessionV2, src:&str) -> Result<KernelSessionV2> {
    let Named(archive): Named<Archive<GraphPatch,PackedSnapshot<StrictBody>>> =
        serde_json::from_str(src).map_err(BrepV2Error::from)?;
    check(matches!(archive.schema.as_str(), COMPACT_SCHEMA | DERIVED_RESERVATIONS_SCHEMA), "compact checkpoint schema mismatch")?;
    KernelSessionV2::replay_checkpoint(session,archive,PackedSnapshot::decode,GraphPatch::apply)
}
