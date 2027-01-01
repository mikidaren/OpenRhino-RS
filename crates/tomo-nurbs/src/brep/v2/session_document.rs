//! Immutable, transaction-owned native document structure. A definition
//! member is not a loose model entity, and an occurrence is not a copy of its
//! geometry. The session history owns both structure and editable root objects.
use super::{
    advance, checked_import_curve, checked_point, checked_placement, valid_id, validate, EntityEdit, EntityIdV2,
    KernelEntityV2, KernelReplyV2, KernelSessionV2, Result, GEOMETRY_TOLERANCE,
};
use crate::brep::v2::BrepV2Error;
use serde::{
    de::{value::MapAccessDeserializer, MapAccess, Visitor},
    Deserialize, Deserializer, Serialize,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    marker::PhantomData,
    sync::Arc,
};

// The root batch and its layers, materials and block records must fit
// together in both live admission and the checkpoint reader.
const MAX_ROWS: usize = super::MAX_IMPORT_BATCH_BODIES + 32_768;
// Total authored model bindings, independent of the arbitrary archive import transaction.
pub(super) const MAX_AUTHORED_MODEL_ROOTS: usize = 32_768;
const MAX_LINKS: usize = 131_072;
const MAX_TREE_DEPTH: usize = 64;
const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
const NIL: &str = "00000000-0000-0000-0000-000000000000";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentGraphSchemaV2 {
    #[serde(rename = "tomo.document-graph/1")]
    V1,
}

/// Length conversions admitted by the native 3DM geometry reader. Both
/// live graph import and cold replay use the same mapping; a well-formed
/// affine pair alone cannot prove the source unit tag is correct.
pub(crate) fn native_document_unit_factor(unit: u32) -> Option<f64> {
    match unit {
        1 => Some(1e-6),   // micrometres
        2 => Some(0.001),  // millimetres
        3 => Some(0.01),   // centimetres
        4 => Some(1.),     // metres
        5 => Some(1000.),  // kilometres
        8 => Some(0.0254), // inches
        9 => Some(0.3048), // feet
        _ => None,
    }
}

/// Lowercase canonical UUID text. The separate session-geometry handles
/// deliberately keep their original, existing wire representation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DocumentIdV2(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentGraphV2 {
    pub schema: DocumentGraphSchemaV2,
    /// The source file's numeric unit enumeration, not an additional
    /// per-definition rescale of already-normalized geometry.
    pub unit_system: u32,
    pub metres_per_unit: f64,
    /// External table inventory retained as a warning, not raw opaque payload.
    #[serde(deserialize_with = "named_rows")]
    pub source_omissions: Vec<DocumentSourceOmissionV2>,
    #[serde(deserialize_with = "named_rows")]
    pub layers: Vec<DocumentLayerV2>,
    #[serde(deserialize_with = "named_rows")]
    pub materials: Vec<DocumentMaterialV2>,
    #[serde(deserialize_with = "named_rows")]
    pub groups: Vec<DocumentGroupV2>,
    #[serde(deserialize_with = "named_rows")]
    pub definitions: Vec<DocumentDefinitionV2>,
    #[serde(deserialize_with = "named_rows")]
    pub objects: Vec<DocumentObjectV2>,
    #[serde(deserialize_with = "named_rows")]
    pub instances: Vec<DocumentInstanceV2>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentSourceOmissionV2 {
    pub type_code: u32,
    pub byte_length: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentLayerV2 {
    pub id: DocumentIdV2,
    pub name: String,
    #[serde(deserialize_with = "required_nullable")]
    pub parent: Option<DocumentIdV2>,
    #[serde(deserialize_with = "required_nullable")]
    pub material: Option<DocumentIdV2>,
    /// RGB followed by transparency (zero means opaque).
    pub color: [u8; 4],
    pub plot_color: [u8; 4],
    pub plot_weight_mm: f64,
    pub visible: bool,
    pub locked: bool,
    pub expanded: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentMaterialV2 {
    /// Sparse overrides, keyed by document object UUID and exact local face ID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub face_bindings: Vec<(DocumentIdV2, String)>,
    pub id: DocumentIdV2,
    pub name: String,
    #[serde(deserialize_with = "required_nullable")]
    pub plugin_id: Option<DocumentIdV2>,
    pub ambient: [u8; 4],
    pub diffuse: [u8; 4],
    pub emission: [u8; 4],
    pub specular: [u8; 4],
    pub reflection: [u8; 4],
    pub transparent: [u8; 4],
    pub ior: f64,
    pub reflectivity: f64,
    pub shine: f64,
    pub transparency: f64,
    pub shareable: bool,
    pub disable_lighting: bool,
    pub fresnel: bool,
    pub reflection_glossiness: f64,
    pub refraction_glossiness: f64,
    pub fresnel_ior: f64,
    #[serde(deserialize_with = "required_nullable")]
    pub render_material_id: Option<DocumentIdV2>,
    pub use_texture_alpha: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentGroupV2 {
    pub id: DocumentIdV2,
    pub name: String,
    pub members: Vec<DocumentIdV2>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentDefinitionV2 {
    pub id: DocumentIdV2,
    pub name: String,
    pub description: String,
    pub url: String,
    pub url_tag: String,
    pub units: u32,
    pub metres_per_unit: f64,
    pub custom_unit_name: String,
    /// Authored ordering. Ownership and this list must agree exactly.
    pub members: Vec<DocumentIdV2>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentOwnerV2 {
    Model,
    Definition { id: DocumentIdV2 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentMaterialSourceV2 {
    Layer,
    Object,
    Parent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentObjectModeV2 {
    Normal,
    Hidden,
    Locked,
    DefinitionMember,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentGeometryV2 {
    SessionEntity {
        id: EntityIdV2,
    },
    DefinitionEntity {
        #[serde(with = "super::history_checkpoint::document_shared_entity_codec")]
        // Graph revisions share unchanged definition geometry. Replacement
        // creates a new allocation; older undo and redo revisions keep theirs.
        entity: Arc<KernelEntityV2>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentObjectV2 {
    pub id: DocumentIdV2,
    pub name: String,
    pub owner: DocumentOwnerV2,
    pub mode: DocumentObjectModeV2,
    pub layer: DocumentIdV2,
    #[serde(deserialize_with = "required_nullable")]
    pub material: Option<DocumentIdV2>,
    pub material_source: DocumentMaterialSourceV2,
    pub geometry: DocumentGeometryV2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentInstanceV2 {
    pub id: DocumentIdV2,
    pub name: String,
    pub owner: DocumentOwnerV2,
    pub mode: DocumentObjectModeV2,
    pub definition: DocumentIdV2,
    pub layer: DocumentIdV2,
    #[serde(deserialize_with = "required_nullable")]
    pub material: Option<DocumentIdV2>,
    pub material_source: DocumentMaterialSourceV2,
    pub native_transform: [[f64; 4]; 4],
    pub metre_transform: [[f64; 4]; 4],
}

#[path = "session_ifc.rs"]
mod ifc;
pub use ifc::IfcAssignment;

#[derive(Clone)]
pub(super) struct ValidatedDocumentV2 {
    pub(super) ifc: Arc<BTreeMap<DocumentIdV2, IfcAssignment>>,
    graph: DocumentGraphV2,
    pub(super) model_ids: BTreeSet<EntityIdV2>,
    // Immutable derived index; not serialized and rebuilt by strict import.
    embedded_ids: BTreeSet<EntityIdV2>,
}

/// Object rows must be named maps, not serde's positional struct arrays.
struct Named<T>(T);
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Map<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Map<T> {
            type Value = Named<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named document record")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                m: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(m)).map(Named)
            }
        }
        d.deserialize_map(Map(PhantomData))
    }
}
fn required_nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
fn named_rows<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    use serde::de::{Error, SeqAccess};
    struct Rows<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "an array of at most {MAX_ROWS} named document records")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut rows: A,
        ) -> std::result::Result<Vec<T>, A::Error> {
            let mut out = Vec::new();
            while let Some(Named(row)) = rows.next_element::<Named<T>>()? {
                if out.len() == MAX_ROWS {
                    return Err(A::Error::custom("document table exceeds row budget"));
                }
                out.push(row);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Rows(PhantomData))
}

fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "native document graph",
        reason: reason.into(),
    }
}
pub(super) fn good_uuid(id: &DocumentIdV2) -> bool {
    id.0.len() == 36
        && id.0 != NIL
        && id.0.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// Determinant with a forward error bound. It neither repairs the matrix nor
/// approximates an uncertain inverse. Reflection, shear and anisotropic scale
/// are legitimate affine placements with a certified nonzero determinant.
pub(crate) fn check_document_affine(m: &[[f64; 4]; 4]) -> std::result::Result<(), BrepV2Error> {
    document_affine_reversed(m).map(|_| ())
}

/// Certified orientation of an already represented affine factor. Uses the
/// exact same admission predicate as native document transform validation;
/// no flattened determinant, inverse or rounded matrix is published.
fn document_affine_reversed(m: &[[f64; 4]; 4]) -> std::result::Result<bool, BrepV2Error> {
    if m[3] != [0., 0., 0., 1.] || m.iter().flatten().any(|x| !x.is_finite()) {
        return Err(invalid("instance transform must be finite and affine"));
    }
    let triple = |u: f64, v: f64, w: f64| -> std::result::Result<f64, BrepV2Error> {
        if u == 0. || v == 0. || w == 0. {
            return Ok(0.);
        }
        let uv = u * v;
        let product = uv * w;
        if !uv.is_normal() || !product.is_normal() {
            return Err(invalid("instance determinant is not representable"));
        }
        Ok(product)
    };
    let [a, b, c, _] = *m;
    let terms = [
        triple(a[0], b[1], c[2])?,
        triple(a[1], b[2], c[0])?,
        triple(a[2], b[0], c[1])?,
        -triple(a[0], b[2], c[1])?,
        -triple(a[1], b[0], c[2])?,
        -triple(a[2], b[1], c[0])?,
    ];
    let sum: f64 = terms.iter().copied().sum();
    let magnitude: f64 = terms.iter().map(|v| v.abs()).sum();
    if !magnitude.is_finite()
        || magnitude < f64::MIN_POSITIVE
        || sum.abs() <= 16. * f64::EPSILON * magnitude
    {
        return Err(invalid("instance transform is singular or ill-conditioned"));
    }
    Ok(sum.is_sign_negative())
}

fn check_transforms(value: &DocumentInstanceV2, metres: f64) -> Result<()> {
    let native = &value.native_transform;
    let si = &value.metre_transform;
    check_document_affine(native)?;
    check_document_affine(si)?;
    for (i, row) in native.iter().enumerate() {
        for (j, &x) in row.iter().enumerate() {
            let expected = if i < 3 && j == 3 { x * metres } else { x };
            if !expected.is_finite()
                || (expected == 0. && x != 0.)
                || expected.to_bits() != si[i][j].to_bits()
            {
                return Err(invalid("native and SI instance transforms disagree").into());
            }
        }
    }
    Ok(())
}

/// Iterative dependency validation; does not instantiate or expand a block
/// DAG. Acyclic nested libraries can share definitions without exponential work.
fn check_dag<'a>(
    keys: impl Iterator<Item = &'a DocumentIdV2>,
    edges: impl Iterator<Item = (&'a DocumentIdV2, &'a DocumentIdV2)>,
) -> Result<()> {
    let mut waiting: BTreeMap<_, usize> = keys.map(|id| (id, 0)).collect();
    let mut outgoing = BTreeMap::<_, Vec<_>>::new();
    let mut depth = BTreeMap::new();
    for (child, prerequisite) in edges {
        *waiting
            .get_mut(child)
            .ok_or_else(|| invalid("unknown hierarchy member"))? += 1;
        outgoing.entry(prerequisite).or_default().push(child);
    }
    let mut ready: Vec<_> = waiting
        .iter()
        .filter_map(|(&id, &n)| (n == 0).then_some(id))
        .collect();
    let mut visited = 0;
    while let Some(id) = ready.pop() {
        visited += 1;
        let d = depth.get(id).copied().unwrap_or(1);
        if d > MAX_TREE_DEPTH {
            return Err(invalid("document hierarchy exceeds supported nesting").into());
        }
        if let Some(children) = outgoing.remove(id) {
            for child in children {
                let next = depth.entry(child).or_insert(1);
                *next = (*next).max(d + 1);
                let count = waiting
                    .get_mut(child)
                    .ok_or_else(|| invalid("unknown hierarchy dependency"))?;
                *count -= 1;
                if *count == 0 {
                    ready.push(child);
                }
            }
        }
    }
    if visited != waiting.len() {
        return Err(invalid("cyclic document hierarchy").into());
    }
    Ok(())
}

pub(super) fn graph_ids(graph: &DocumentGraphV2) -> BTreeSet<DocumentIdV2> {
    graph.layers.iter().map(|r| &r.id)
        .chain(graph.materials.iter().map(|r| &r.id))
        .chain(graph.groups.iter().map(|r| &r.id))
        .chain(graph.definitions.iter().map(|r| &r.id))
        .chain(graph.objects.iter().map(|r| &r.id))
        .chain(graph.instances.iter().map(|r| &r.id))
        .cloned().collect()
}

pub(super) fn graph_has_nested_groups(graph: &DocumentGraphV2) -> bool {
    let groups: BTreeSet<_> = graph.groups.iter().map(|g| &g.id).collect();
    graph.groups.iter().any(|g| g.members.iter().any(|id| groups.contains(id)))
}

pub(super) fn linked_geometry_locked(graph: &DocumentGraphV2, id: &EntityIdV2) -> Result<bool> {
    match graph.objects.iter().find(|o| matches!(&o.geometry, DocumentGeometryV2::SessionEntity {id: linked} if linked == id)) {
        Some(o) => Ok(o.mode == DocumentObjectModeV2::Locked || layers::effective_layer_state(graph, &o.layer)?.locked),
        None => Ok(false)
    }
}

pub(super) fn embedded_geometry_id(graph: &DocumentGraphV2, id: &EntityIdV2) -> bool {
    graph.objects.iter().any(|o| matches!(&o.geometry, DocumentGeometryV2::DefinitionEntity{entity} if entity.id() == *id))
}

impl ValidatedDocumentV2 {
    pub(super) fn graph(&self) -> &DocumentGraphV2 {
        &self.graph
    }
    pub(super) fn has_embedded_geometry(&self, id: &EntityIdV2) -> bool {
        self.embedded_ids.contains(id)
    }

    pub(super) fn build(graph: DocumentGraphV2) -> Result<Self> {
        Self::build_inner(graph, None)
    }

    /// Strict checkpoint replay and native append call this with actual
    /// immutable members already certified in their owning sessions. Row
    /// identity, graph structure and placement checks still apply; only the
    /// immutable geometry certificate is reused.
    pub(super) fn build_from_certified_pool(
        graph: DocumentGraphV2,
        certified: &BTreeSet<*const KernelEntityV2>,
    ) -> Result<Self> {
        Self::build_inner(graph, Some(certified))
    }

    fn build_inner(
        graph: DocumentGraphV2,
        certified: Option<&BTreeSet<*const KernelEntityV2>>,
    ) -> Result<Self> {
        let rows = [
            graph.layers.len(),
            graph.materials.len(),
            graph.groups.len(),
            graph.definitions.len(),
            graph.objects.len(),
            graph.instances.len(),
        ];
        if rows.iter().any(|&n| n > MAX_ROWS) || !(1..=MAX_ROWS).contains(&rows.iter().sum()) {
            return Err(invalid("empty or oversized document graph").into());
        }
        if !native_document_unit_factor(graph.unit_system)
            .is_some_and(|expected| expected.to_bits() == graph.metres_per_unit.to_bits())
        {
            return Err(invalid("native document unit tag and metre conversion disagree").into());
        }
        if graph.source_omissions.len() > 4096
            || graph
                .source_omissions
                .iter()
                .any(|o| o.type_code == 0 || o.byte_length > super::MAX_WIRE_COUNTER)
        {
            return Err(invalid("invalid document source omission inventory").into());
        }
        let links: usize = graph
            .groups
            .iter()
            .map(|g| g.members.len())
            .chain(graph.definitions.iter().map(|b| b.members.len()))
            .fold(0usize, usize::saturating_add);
        if links > MAX_LINKS {
            return Err(invalid("document membership budget exceeded").into());
        }
        let mut total_text: usize = 0;
        let mut valid_text = |s: &str| -> Result<()> {
            total_text = total_text.saturating_add(s.len());
            if s.contains('\0') || total_text > MAX_TEXT_BYTES {
                return Err(invalid("invalid or oversized document text").into());
            }
            Ok(())
        };
        let mut ids = BTreeSet::new();
        for (id, name) in graph
            .layers
            .iter()
            .map(|x| (&x.id, &x.name))
            .chain(graph.materials.iter().map(|x| (&x.id, &x.name)))
            .chain(graph.groups.iter().map(|x| (&x.id, &x.name)))
            .chain(graph.definitions.iter().map(|x| (&x.id, &x.name)))
            .chain(graph.objects.iter().map(|x| (&x.id, &x.name)))
            .chain(graph.instances.iter().map(|x| (&x.id, &x.name)))
        {
            valid_text(name)?;
            if !good_uuid(id) || !ids.insert(id) {
                return Err(invalid("document UUID is invalid or duplicated").into());
            }
        }

        let layers: BTreeSet<_> = graph.layers.iter().map(|v| &v.id).collect();
        let materials: BTreeSet<_> = graph.materials.iter().map(|v| &v.id).collect();
        let definitions: BTreeSet<_> = graph.definitions.iter().map(|v| &v.id).collect();
        let check_material = |id: Option<&DocumentIdV2>| -> Result<()> {
            if id.is_some_and(|id| !materials.contains(id)) {
                return Err(invalid("missing document material").into());
            }
            Ok(())
        };
        for layer in &graph.layers {
            if !layer.plot_weight_mm.is_finite()
                || layer.parent.as_ref().is_some_and(|p| !layers.contains(p))
            {
                return Err(invalid("missing parent layer or invalid plot weight").into());
            }
            check_material(layer.material.as_ref())?;
        }
        check_dag(
            layers.iter().copied(),
            graph
                .layers
                .iter()
                .filter_map(|v| Some((&v.id, v.parent.as_ref()?))),
        )?;
        let mut painted = BTreeSet::new();
        for material in &graph.materials {
            for key in &material.face_bindings {
                if !painted.insert(key) || painted.len() > MAX_LINKS || valid_id(&key.1, "face").is_err() {
                    return Err(invalid("invalid or duplicate material face binding").into());
                }
            }
            if [
                material.ior,
                material.reflectivity,
                material.shine,
                material.transparency,
                material.reflection_glossiness,
                material.refraction_glossiness,
                material.fresnel_ior,
            ]
            .into_iter()
            .any(|v| !v.is_finite())
                || material.plugin_id.as_ref().is_some_and(|id| !good_uuid(id))
                || material
                    .render_material_id
                    .as_ref()
                    .is_some_and(|id| !good_uuid(id))
            {
                return Err(invalid("invalid material properties or provenance").into());
            }
        }
        for definition in &graph.definitions {
            for s in [
                &definition.description,
                &definition.url,
                &definition.url_tag,
                &definition.custom_unit_name,
            ] {
                valid_text(s)?;
            }
            if definition.units > 25
                || !definition.metres_per_unit.is_normal()
                || definition.metres_per_unit < 0.
            {
                return Err(invalid("invalid block definition units").into());
            }
        }
        let mut owners: BTreeMap<&DocumentIdV2, &DocumentOwnerV2> = BTreeMap::new();
        let mut member_count = 0usize;
        for (id, owner, mode, layer, material) in graph
            .objects
            .iter()
            .map(|x| (&x.id, &x.owner, x.mode, &x.layer, x.material.as_ref()))
            .chain(
                graph
                    .instances
                    .iter()
                    .map(|x| (&x.id, &x.owner, x.mode, &x.layer, x.material.as_ref())),
            )
        {
            if !layers.contains(layer) {
                return Err(invalid("object or instance refers to a missing layer").into());
            }
            check_material(material)?;
            match owner {
                DocumentOwnerV2::Model if mode != DocumentObjectModeV2::DefinitionMember => (),
                DocumentOwnerV2::Definition { id }
                    if mode == DocumentObjectModeV2::DefinitionMember
                        && definitions.contains(id) =>
                {
                    member_count += 1
                }
                _ => return Err(invalid("object mode and definition ownership disagree").into()),
            }
            owners.insert(id, owner);
        }
        groups::validate_group_membership(&graph)?;
        let mut listed = BTreeSet::new();
        for definition in &graph.definitions {
            for id in &definition.members {
                if !listed.insert(id)
                    || !matches!(owners.get(id), Some(DocumentOwnerV2::Definition {id}) if id == &definition.id)
                {
                    return Err(invalid("block has missing, duplicate or foreign members").into());
                }
            }
        }
        if listed.len() != member_count {
            return Err(
                invalid("some definition-owned objects are absent from the member lists").into(),
            );
        }
        for instance in &graph.instances {
            if !definitions.contains(&instance.definition) {
                return Err(invalid("instance has no target definition").into());
            }
            check_transforms(instance, graph.metres_per_unit)?;
        }
        check_dag(
            definitions.iter().copied(),
            graph.instances.iter().filter_map(|x| match &x.owner {
                DocumentOwnerV2::Definition { id } => Some((id, &x.definition)),
                DocumentOwnerV2::Model => None,
            }),
        )?;
        let mut model_ids = BTreeSet::new();
        let mut geometry_ids = BTreeSet::new();
        for object in &graph.objects {
            let id = match (&object.owner, &object.geometry) {
                (DocumentOwnerV2::Model, DocumentGeometryV2::SessionEntity { id }) => {
                    model_ids.insert(id.clone());
                    id.clone()
                }
                (
                    DocumentOwnerV2::Definition { .. },
                    DocumentGeometryV2::DefinitionEntity { entity },
                ) => {
                    let certified = certified.is_some_and(|pool| pool.contains(&Arc::as_ptr(entity)));
                    match entity.as_ref() {
                        KernelEntityV2::Body { body } => {
                            checked_placement(body.placement)?;
                            if !certified {
                                validate::validate(body, GEOMETRY_TOLERANCE)?;
                            }
                        }
                        KernelEntityV2::Point { point, .. } if !certified => checked_point(*point)?,
                        KernelEntityV2::Curve { curve, .. } if !certified => checked_import_curve(curve)?,
                        KernelEntityV2::Point { .. } | KernelEntityV2::Curve { .. } => {}
                    }
                    entity.id()
                }
                _ => {
                    return Err(invalid(
                        "definition geometry cannot be flattened into model entities",
                    )
                    .into())
                }
            };
            valid_id(&id.0, "document geometry")?;
            if !geometry_ids.insert(id) {
                return Err(invalid("duplicate document geometry handle").into());
            }
        }
        if model_ids.len() > MAX_AUTHORED_MODEL_ROOTS {
            return Err(invalid("document root entity batch budget exceeded").into());
        }
        let embedded_ids = geometry_ids.into_iter().filter(|id| !model_ids.contains(id)).collect();
        Ok(Self { graph, model_ids, embedded_ids, ifc: Arc::default() })
    }
}

impl KernelSessionV2 {
    pub fn document_graph(&self) -> Option<&DocumentGraphV2> {
        self.document.as_deref().map(ValidatedDocumentV2::graph)
    }

    /// Checked import through structured Rust inputs. The byte-oriented native
    /// command uses the very same preparation before committing its revision.
    pub fn import_document_atomic_at(
        &mut self,
        expected_revision: u64,
        graph: DocumentGraphV2,
        model_entities: Vec<KernelEntityV2>,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        let edit = self.prepare_document_edit(graph, model_entities)?;
        let revision = advance(self.revision)?;
        let output = self.commit(edit, revision);
        Ok(KernelReplyV2 {
            base_revision: expected_revision,
            revision,
            output,
        })
    }

    pub(super) fn prepare_document_edit(
        &self,
        graph: DocumentGraphV2,
        model_entities: Vec<KernelEntityV2>,
    ) -> Result<EntityEdit> {
        self.prepare_document_edit_profile(graph, model_entities, false)
    }

    pub(super) fn prepare_document_edit_profile(
        &self,
        graph: DocumentGraphV2,
        model_entities: Vec<KernelEntityV2>,
        allow_nested_groups: bool,
    ) -> Result<EntityEdit> {
        if self.document.is_some() {
            return Err(
                invalid("a native graph is already installed; open it in a new session").into(),
            );
        }
        if !allow_nested_groups && graph_has_nested_groups(&graph) {
            return Err(invalid("native import cannot contain authored nested group relationships").into());
        }
        let graph = ValidatedDocumentV2::build(graph)?;
        if self.document_mutation_seen {
            self.check_document_id_reservation(graph.graph())?;
        }
        let incoming: BTreeSet<_> = model_entities.iter().map(KernelEntityV2::id).collect();
        if incoming != graph.model_ids || incoming.len() != model_entities.len() {
            return Err(
                invalid("document graph and incoming root geometry are not a bijection").into(),
            );
        }
        let mut edit = if model_entities.is_empty() {
            EntityEdit {
                records: Vec::new(),
                authored_evolution: None,
                document: None,
                document_before: None,
                document_mutation: false,
            document_batch: false,
            mixed_witness: None,
            }
        } else {
            self.prepare_entity_batch(model_entities.into_iter())?
        };
        let all = self.entities.keys().cloned().chain(incoming).collect();
        verify_live_bindings(&graph, &all)?;
        edit.document = Some(Arc::new(graph));
        Ok(edit)
    }

    /// Modifying an authored entity under its current ID is fine. Consuming
    /// the ID requires a graph-aware operation; do not silently orphan its
    /// metadata/group relationship or publish an uncommittable preview.
    pub(super) fn check_document_geometry_edit(&self, edit: &EntityEdit) -> Result<()> {
        if edit.document_mutation { return Ok(()); }
        if let Some(graph) = &self.document {
            for row in &edit.records {
                if row.before.is_some() && linked_geometry_locked(graph.graph(), &row.id)? {
                    return Err(invalid("operation would edit locked document geometry").into());
                }
                if row.before.is_none() && graph.has_embedded_geometry(&row.id) {
                    return Err(invalid("entity handle collides with embedded definition geometry").into());
                }
            }
            if edit
                .records
                .iter()
                .any(|r| r.after.is_none() && graph.model_ids.contains(&r.id))
            {
                return Err(invalid("operation would remove a document-linked object").into());
            }
        }
        Ok(())
    }
}

#[path = "session_document_occurrences.rs"]
mod occurrences;
pub use occurrences::{DocumentOccurrenceFactorsV2, DocumentOccurrenceLeafV2};

#[cfg(test)]
#[path = "session_document_tests.rs"]
mod tests;

#[path = "session_document_layers.rs"]
pub mod layers;
pub use layers::{LayerEditV2, LayerStateV2, effective_layer_state, apply_layer_edits, apply_layer_edit};
#[path = "session_document_groups.rs"]
mod groups;
pub use groups::GroupEditV2;
#[path = "session_document_properties.rs"]
pub mod properties;
pub use properties::{apply_property_edits, DocumentPropertyEditV2, DocumentMaterialBindingV2, DocumentEffectivePropertiesV2, DocumentEffectiveMaterialKindV2};
#[path = "session_document_blocks.rs"]
mod blocks;
pub use blocks::{BlockEditV2, BlockExplodeOutputV2, BlockExplodeLevelOutputV2, BlockInitialDefinitionV2, BlockSelectedForkV2, BlockForkMemberV2, BlockReplacementMemberV2, BlockDefinitionReplacementV2, BlockSourceReplacementV2, BlockGeometryReplacementV2, BlockDefinitionGeometryEditV2, BlockAssemblyEntryV2, DefinitionAxisV2, DefinitionWallThicknessBindingV1, DefinitionWallThicknessStateV1, DefinitionFixedWindowBindingV1, DefinitionFixedWindowStateV1, FixedWindowMemberV1, FixedWindowOccurrencePairV1, FixedWindowSelectedForkIdsV1};
#[path = "session_document_mutation.rs"]
mod mutation;
pub use mutation::{PaintV2, PaintTargetV2, AuthoredLayerCreateV2, AuthoredNewLayerCreateV2, AuthoredPrimitiveV2, DocumentEditV2, AuthoredLayerCreateBatchV2, AuthoredLayerObjectV2, AuthoredProfileV2, AuthoredLoftSectionV2};

pub(super) use mutation::{initial_bound_default_layer_graph, initial_bound_group_graph, initial_bound_mode_graph, validate_layer_provision_transition, verify_live_bindings};
pub(in crate::brep::v2) use mutation::{named_profile, loft_sections};

#[path="session_batch_occurrence.rs"]
pub(super) mod batch_occurrence;

#[path = "session_document_append.rs"]
mod append;
