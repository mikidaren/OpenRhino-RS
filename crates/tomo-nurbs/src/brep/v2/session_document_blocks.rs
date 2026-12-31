//! Staged native document block edits. The owning session commits the graph
//! and geometry delta together after validating the complete candidate.
use super::super::KernelSessionErrorV2;
use super::*;
use crate::brep::v2::{projection::Dyadic, transform, BodyId, Curve3D, RigidPlacement};
use serde::{Deserialize, Serialize};
use tomo_geom::{Plane, Vec3};

#[path = "session_document_block_respace.rs"]
mod respace;
#[path = "stroke_definition.rs"]
mod pencil;
pub use respace::DefinitionAxisV2;
#[path = "session_document_wall_parameters.rs"]
mod wall_parameters;
pub use wall_parameters::{DefinitionWallThicknessBindingV1, DefinitionWallThicknessStateV1};
#[path = "session_document_fixed_window.rs"]
mod fixed_window;
pub use fixed_window::{DefinitionFixedWindowBindingV1,DefinitionFixedWindowStateV1,FixedWindowMemberV1,FixedWindowOccurrencePairV1,FixedWindowSelectedForkIdsV1};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum BlockEditV2 {
    /// Move explicitly selected model rows into a new linked definition.
    /// Geometry remains in its original canonical metre coordinates; the
    /// definition datum is identity, not an inferred selection centroid.
    Define {
        definition: DocumentDefinitionV2,
        #[serde(deserialize_with = "named_ids")]
        model_objects: Vec<DocumentIdV2>,
    },
    /// Define and place its first identity occurrence as one graph/geometry edit.
    /// The original world datum is retained; arbitrary base-point relocation is
    /// not part of this operation.
    DefineWithInitialInstance(
        #[serde(deserialize_with = "named_initial_definition")] BlockInitialDefinitionV2,
    ),
    /// Define at the selected world datum. The initial occurrence is a pure
    /// translation and every selected member is rebased in the same edit.
    DefineAtBaseWithInitialInstance(
        #[serde(deserialize_with = "named_initial_definition")] BlockInitialDefinitionV2,
    ),
    Insert {
        instance: DocumentInstanceV2,
    },
    /// Assemble ordered, explicit definitions/instances and groups as a single
    /// graph edit. The source model rows are still live until the final commit.
    AssembleBlocks {
        #[serde(deserialize_with = "named_rows")]
        blocks: Vec<BlockAssemblyEntryV2>,
        #[serde(deserialize_with = "named_rows")]
        groups: Vec<DocumentGroupV2>,
    },
    /// World picks on a live occurrence, applied once to its definition.
    Pencil {
        instance: DocumentIdV2,
        id: EntityIdV2,
        object_id: DocumentIdV2,
        start: Vec3,
        end: Vec3,
    },
    /// Replace a definition leaf's geometry, keeping its existing identity.
    EditGeometry {
        definition: DocumentIdV2,
        object: DocumentIdV2,
        #[serde(with = "super::super::history_checkpoint::document_entity_codec")]
        replacement: KernelEntityV2,
    },
    /// Edit all members of an explicitly witnessed direct definition together.
    /// Every existing direct model occurrence shares the change; no IDs are
    /// allocated or retired and no intermediate graph enters history.
    EditDefinitionGeometries {
        definition: DocumentIdV2,
        #[serde(deserialize_with = "occurrence_witness_ids")]
        expected_instances: Vec<DocumentIdV2>,
        #[serde(deserialize_with = "named_rows")]
        members: Vec<BlockGeometryReplacementV2>,
    },
    /// Edit multiple distinct direct definitions as a single document change.
    /// Every member/affected root is witnessed before any replacement is staged.
    EditDefinitionsGeometries {
        #[serde(deserialize_with = "named_rows")]
        definitions: Vec<BlockDefinitionGeometryEditV2>,
    },
    /// Symmetric edit of one explicitly bound wall in every direct instance.
    SetWallThickness {
        binding: DefinitionWallThicknessBindingV1,
        #[serde(deserialize_with = "occurrence_witness_ids")]
        expected_instances: Vec<DocumentIdV2>,
        new_thickness_mm: i64,
    },
    /// Resize a paired fixed window and its four-part host in one graph edit.
    SetFixedWindowSize {
        binding: DefinitionFixedWindowBindingV1,
        #[serde(deserialize_with = "named_rows")]
        expected_pairs: Vec<FixedWindowOccurrencePairV1>,
        width_mm: i64,
        height_mm: i64,
    },
    /// Resize just the explicitly selected paired host/window occurrence.
    /// Fork shared definitions together or reuse a uniquely owned pair.
    SetSelectedFixedWindowSize {
        binding: DefinitionFixedWindowBindingV1,
        selected: FixedWindowOccurrencePairV1,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fork_ids: Option<FixedWindowSelectedForkIdsV1>,
        width_mm: i64,
        height_mm: i64,
    },
    /// Replace one existing closed body member with explicit fresh exact bodies.
    /// All occurrences keep their definition; no material or placement is inferred.
    ReplaceDefinitionMembers {
        definition: DocumentIdV2,
        source_object: DocumentIdV2,
        expected_entity: EntityIdV2,
        #[serde(deserialize_with = "named_rows")]
        replacements: Vec<BlockReplacementMemberV2>,
    },
    /// Replace multiple explicitly named source leaves across definitions in
    /// one transaction; all surviving occurrence and object identities remain.
    ReplaceDefinitionMembersBatch {
        #[serde(deserialize_with = "named_rows")]
        definitions: Vec<BlockDefinitionReplacementV2>,
    },
    /// Revise explicit definition leaves with zero, one or many fresh native
    /// bodies. A zero replacement removes only that selected leaf; an empty
    /// definition is not admitted. All affected occurrences remain.
    ReviseDefinitionMembers {
        #[serde(deserialize_with = "named_rows")]
        definitions: Vec<BlockDefinitionReplacementV2>,
    },
    /// Fork a bounded list of selected direct model instances in one native
    /// graph transaction. Complete ordered source membership is witnessed;
    /// no other root, material, group, or original definition is rewritten.
    ForkSelectedInstances {
        #[serde(deserialize_with = "named_rows")]
        forks: Vec<BlockSelectedForkV2>,
    },
    /// Change a fixed, ordered set of existing definition-body stations on
    /// the certified 125 mm grid. All current direct instances share the edit.
    /// No new objects, raw replacements, or construction-safety inference.
    RespaceBodyStations {
        definition: DocumentIdV2,
        #[serde(deserialize_with = "named_ids")]
        ordered_objects: Vec<DocumentIdV2>,
        axis: DefinitionAxisV2,
        expected_pitch_mm: i64,
        new_pitch_mm: i64,
    },
    /// Explode one model occurrence, allocating explicit fresh identities
    /// for every resolved leaf without consuming the shared definition.
    ExplodeLevel {
        root: DocumentIdV2,
        #[serde(deserialize_with = "named_rows")]
        outputs: Vec<BlockExplodeLevelOutputV2>,
    },
    Explode {
        root: DocumentIdV2,
        #[serde(deserialize_with = "named_rows")]
        outputs: Vec<BlockExplodeOutputV2>,
    },
}
/// Named payload of the bounded atomic Block operation. The associated instance
/// uses the existing authored occurrence schema, not an implicit copy of geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockInitialDefinitionV2 {
    #[serde(deserialize_with = "named_record")]
    pub definition: DocumentDefinitionV2,
    #[serde(deserialize_with = "named_ids")]
    pub model_objects: Vec<DocumentIdV2>,
    #[serde(deserialize_with = "named_record")]
    pub instance: DocumentInstanceV2,
}
/// One ordered authored definition and its explicit model occurrences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockAssemblyEntryV2 {
    #[serde(deserialize_with = "named_record")]
    pub definition: DocumentDefinitionV2,
    #[serde(deserialize_with = "named_ids")]
    pub model_objects: Vec<DocumentIdV2>,
    #[serde(deserialize_with = "named_rows")]
    pub instances: Vec<DocumentInstanceV2>,
}
#[path = "session_document_block_assembly.rs"]
mod assemble_blocks;
fn named_record<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<T, D::Error> {
    Named::<T>::deserialize(d).map(|Named(row)| row)
}
fn named_initial_definition<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<BlockInitialDefinitionV2, D::Error> {
    named_record(d)
}
fn is_initial_identity(matrix: &[[f64; 4]; 4]) -> bool {
    matrix.iter().enumerate().all(|(i, row)| {
        row.iter().enumerate().all(|(j, &value)| {
            value.to_bits() == (if i == j { 1.0_f64 } else { 0.0_f64 }).to_bits()
        })
    })
}
fn is_initial_translation(matrix: &[[f64; 4]; 4]) -> bool {
    matrix.iter().enumerate().all(|(i,row)| row.iter().enumerate().all(|(j,&v)| {
        if i < 3 && j == 3 { v.is_finite() } else { v == if i == j { 1. } else { 0. } }
    }))
}
fn named_ids<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<DocumentIdV2>, D::Error> {
    bounded_ids::<D, MAX_BLOCK_EDIT>(d)
}
fn occurrence_witness_ids<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<DocumentIdV2>, D::Error> {
    bounded_ids::<D, MAX_OCCURRENCE_WITNESSES>(d)
}
fn bounded_ids<'de, D: Deserializer<'de>, const LIMIT: usize>(d: D) -> std::result::Result<Vec<DocumentIdV2>, D::Error> {
    // IDs are transparent strings, not named DTO rows.
    use serde::de::{Error, SeqAccess, Visitor};
    struct Ids<const LIMIT: usize>;
    impl<'de, const LIMIT: usize> Visitor<'de> for Ids<LIMIT> {
        type Value = Vec<DocumentIdV2>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("bounded document ID list")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut a: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(v) = a.next_element()? {
                if out.len() == LIMIT {
                    return Err(A::Error::custom("block member budget"));
                }
                out.push(v);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Ids::<LIMIT>)
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockExplodeLevelOutputV2 {
    pub source_member: DocumentIdV2,
    pub object_id: DocumentIdV2,
    pub entity_id: Option<EntityIdV2>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockExplodeOutputV2 {
    pub instance_path: Vec<DocumentIdV2>,
    pub source_object: DocumentIdV2,
    pub object_id: DocumentIdV2,
    pub entity_id: EntityIdV2,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockSelectedForkV2 {
    pub root: DocumentIdV2,
    pub expected_definition: DocumentIdV2,
    pub new_definition: DocumentIdV2,
    pub new_name: String,
    #[serde(deserialize_with = "named_rows")]
    pub members: Vec<BlockForkMemberV2>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockForkMemberV2 {
    pub source_object: DocumentIdV2,
    pub expected_entity: EntityIdV2,
    pub new_object: DocumentIdV2,
    #[serde(with = "super::super::history_checkpoint::document_entity_codec")]
    pub replacement: KernelEntityV2,
}
#[path = "session_document_block_fork.rs"]
mod fork_selected;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockReplacementMemberV2 {
    pub new_object: DocumentIdV2,
    pub name: String,
    #[serde(with = "super::super::history_checkpoint::document_entity_codec")]
    pub replacement: KernelEntityV2,
}
/// One ordered direct definition member with its unchanged geometry handle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockGeometryReplacementV2 {
    pub object: DocumentIdV2,
    pub expected_entity: EntityIdV2,
    #[serde(with = "super::super::history_checkpoint::document_entity_codec")]
    pub replacement: KernelEntityV2,
}
/// Complete member/occurrence witness of one definition in an atomic batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockDefinitionGeometryEditV2 {
    pub definition: DocumentIdV2,
    #[serde(deserialize_with = "occurrence_witness_ids")]
    pub expected_instances: Vec<DocumentIdV2>,
    #[serde(deserialize_with = "named_rows")]
    pub members: Vec<BlockGeometryReplacementV2>,
}
#[path = "session_document_block_edit_geometries.rs"]
mod edit_geometries;
/// One witnessed definition and its selected source leaves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockDefinitionReplacementV2 {
    pub definition: DocumentIdV2,
    #[serde(deserialize_with = "named_ids")]
    pub expected_members: Vec<DocumentIdV2>,
    /// All instance rows affected through this definition, including enclosing
    /// instance rows for nested definitions, not just one representative root.
    #[serde(deserialize_with = "occurrence_witness_ids")]
    pub expected_instances: Vec<DocumentIdV2>,
    #[serde(deserialize_with = "named_rows")]
    pub edits: Vec<BlockSourceReplacementV2>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockSourceReplacementV2 {
    pub source_object: DocumentIdV2,
    pub expected_entity: EntityIdV2,
    #[serde(deserialize_with = "named_rows")]
    pub replacements: Vec<BlockReplacementMemberV2>,
}
#[path = "session_document_block_replace_batch.rs"]
mod replace_members_batch;
#[path = "session_document_block_replace.rs"]
mod replace_members;
#[derive(Default)]
pub(super) struct BlockGeometryDelta {
    pub removed: Vec<EntityIdV2>,
    pub added: Vec<(EntityIdV2, KernelEntityV2)>,
}
const MAX_BLOCK_EDIT: usize = 4096;
// Every graph occurrence may need to be witnessed without copying or
// replacing its geometry. Actual member edits keep MAX_BLOCK_EDIT.
const MAX_OCCURRENCE_WITNESSES: usize = MAX_ROWS;
fn refuse(s: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "block edit",
        reason: s.into(),
    }
    .into()
}
fn check_leaf_replacement(entity: &KernelEntityV2, replacement: &KernelEntityV2) -> Result<()> {
    if let (Some(a), Some(b)) = (entity.body(), replacement.body()) {
        if super::super::topology_refs(a) != super::super::topology_refs(b) {
            return Err(refuse(
                "definition body edit requires stable topology identities",
            ));
        }
    } else if std::mem::discriminant(entity) != std::mem::discriminant(replacement) {
        return Err(refuse(
            "definition geometry kind cannot be silently replaced",
        ));
    }
    if entity.id() != replacement.id() {
        return Err(refuse("definition geometry handle must be preserved"));
    }
    Ok(())
}
fn grouped(g: &DocumentGraphV2, id: &DocumentIdV2) -> bool {
    g.groups.iter().any(|x| x.members.contains(id))
}
fn group_leaves(g: &DocumentGraphV2, group_id: &DocumentIdV2) -> BTreeSet<DocumentIdV2> {
    let mut leaves = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut stack = vec![group_id.clone()];
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur.clone()) {
            continue;
        }
        if let Some(group) = g.groups.iter().find(|x| x.id == cur) {
            for m in &group.members {
                if g.groups.iter().any(|x| x.id == *m) {
                    stack.push(m.clone());
                } else {
                    leaves.insert(m.clone());
                }
            }
        }
    }
    leaves
}
fn mint_explode_group_id(
    source_id: &DocumentIdV2,
    members: &[DocumentIdV2],
    taken: &mut BTreeSet<DocumentIdV2>,
) -> DocumentIdV2 {
    let fnv = |seed: u64, bytes: &[u8]| {
        bytes.iter().fold(seed, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
    };
    let mut salt = 0u64;
    loop {
        let mut h1 = fnv(0xcbf29ce484222325, b"tomo.group.explode/1");
        let mut h2 = fnv(0x9e3779b97f4a7c15, b"tomo.group.explode/2");
        h1 = fnv(fnv(h1, source_id.0.as_bytes()), &salt.to_le_bytes());
        h2 = fnv(fnv(h2, source_id.0.as_bytes()), &salt.to_le_bytes());
        for m in members {
            h1 = fnv(h1, m.0.as_bytes());
            h2 = fnv(h2, m.0.as_bytes());
        }
        let candidate = DocumentIdV2(format!(
            "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
            (h1 >> 32) as u32,
            ((h1 >> 16) & 0xffff) as u16,
            (h1 & 0x0fff) as u16,
            ((h2 >> 48) & 0x0fff) as u16,
            h2 & 0x0000_ffff_ffff_ffff
        ));
        if taken.insert(candidate.clone()) {
            return candidate;
        }
        salt = salt.wrapping_add(1);
    }
}
fn prepare_define_members(
    session: &KernelSessionV2,
    candidate: &mut DocumentGraphV2,
    definition: DocumentDefinitionV2,
    model_objects: Vec<DocumentIdV2>,
    initial_instance_id: Option<&DocumentIdV2>,
) -> Result<(BlockGeometryDelta, Vec<usize>, BTreeSet<DocumentIdV2>, BTreeSet<DocumentIdV2>)> {
    if model_objects.is_empty()
        || model_objects.len() > MAX_BLOCK_EDIT
        || definition.members != model_objects
    {
        return Err(refuse(
            "definition membership must match a nonempty ordered model selection",
        ));
    }
    let mut seen = BTreeSet::new();
    for id in &model_objects {
        if !seen.insert(id.clone()) {
            return Err(refuse("duplicate definition member selection"));
        }
    }
    let moved: BTreeSet<DocumentIdV2> = model_objects.iter().cloned().collect();
    let mut all_in_groups = BTreeSet::new();
    let mut strict_enclosing_groups = Vec::new();
    for (idx, group) in candidate.groups.iter().enumerate() {
        let leaves = group_leaves(candidate, &group.id);
        if leaves.is_empty() || leaves.is_disjoint(&moved) {
            continue;
        }
        if leaves.is_subset(&moved) {
            all_in_groups.insert(group.id.clone());
        } else if initial_instance_id.is_some() && moved.is_subset(&leaves) {
            strict_enclosing_groups.push(idx);
        } else {
            return Err(refuse(
                "duplicate or partially grouped definition member selection",
            ));
        }
    }
    let mut delta = BlockGeometryDelta::default();
    for id in &model_objects {
        if let Some(layer) = candidate
            .objects
            .iter()
            .find(|o| o.id == *id)
            .map(|o| &o.layer)
            .or_else(|| {
                candidate
                    .instances
                    .iter()
                    .find(|o| o.id == *id)
                    .map(|o| &o.layer)
            })
        {
            check_layer(candidate, layer)?;
        }
        if let Some(o) = candidate.objects.iter_mut().find(|o| o.id == *id) {
            check_model(o.mode, &o.owner, o.material_source)?;
            let DocumentGeometryV2::SessionEntity { id: model } = &o.geometry else {
                return Err(refuse("definition source must be live model geometry"));
            };
            let e = session
                .entities
                .get(model)
                .ok_or_else(|| refuse("model source missing"))?
                .clone();
            delta.removed.push(model.clone());
            o.geometry = DocumentGeometryV2::DefinitionEntity { entity: e };
            o.owner = DocumentOwnerV2::Definition {
                id: definition.id.clone(),
            };
            o.mode = DocumentObjectModeV2::DefinitionMember;
        } else if let Some(o) = candidate.instances.iter_mut().find(|o| o.id == *id) {
            check_model(o.mode, &o.owner, o.material_source)?;
            o.owner = DocumentOwnerV2::Definition {
                id: definition.id.clone(),
            };
            o.mode = DocumentObjectModeV2::DefinitionMember;
        } else {
            return Err(refuse("model selection row missing"));
        }
    }
    candidate.definitions.push(definition);
    Ok((delta, strict_enclosing_groups, moved, all_in_groups))
}
fn check_layer(graph: &DocumentGraphV2, id: &DocumentIdV2) -> Result<()> {
    let mut current = Some(id);
    for _ in 0..=MAX_TREE_DEPTH {
        let Some(id) = current else { return Ok(()) };
        let l = graph
            .layers
            .iter()
            .find(|l| l.id == *id)
            .ok_or_else(|| refuse("block row layer missing"))?;
        if !l.visible || l.locked {
            return Err(refuse("block row lies on a hidden or locked layer"));
        }
        current = l.parent.as_ref();
    }
    Err(refuse("layer hierarchy exceeds block edit budget"))
}
fn check_model(
    mode: DocumentObjectModeV2,
    owner: &DocumentOwnerV2,
    source: DocumentMaterialSourceV2,
) -> Result<()> {
    if *owner != DocumentOwnerV2::Model
        || mode != DocumentObjectModeV2::Normal
        || source == DocumentMaterialSourceV2::Parent
    {
        return Err(refuse(
            "requires an unlocked visible model row with explicit object/layer material semantics",
        ));
    }
    Ok(())
}
fn cardinal(m: [[f64; 4]; 4]) -> Result<(Plane, bool)> {
    check_document_affine(&m)?;
    let col = |j| Vec3::new(m[0][j], m[1][j], m[2][j]);
    let (x, y, z) = (col(0), col(1), col(2));
    let axis = |v: Vec3| {
        [v.x, v.y, v.z].iter().filter(|t| t.abs() == 1.).count() == 1
            && [v.x, v.y, v.z].iter().all(|t| *t == 0. || t.abs() == 1.)
    };
    if !axis(x) || !axis(y) || !axis(z) {
        return Err(refuse(
            "explosion requires a signed-cardinal rigid occurrence",
        ));
    }
    let reflected = x.cross(y) == -z;
    if !reflected && x.cross(y) != z {
        return Err(refuse("explosion axes are not a proper orthogonal frame"));
    }
    let f = Plane {
        origin: col(3),
        x_axis: if reflected { -x } else { x },
        y_axis: y,
        normal: z,
    };
    Ok((f, reflected))
}
fn exact_point(m: [[f64; 4]; 4], p: Vec3) -> Result<Vec3> {
    let v = [p.x, p.y, p.z, 1.];
    let mut out = [0.; 3];
    for i in 0..3 {
        let mut a = Dyadic::ZERO;
        for j in 0..4 {
            a = a.add(Dyadic::from_f64(m[i][j])?.mul(Dyadic::from_f64(v[j])?)?)?;
        }
        out[i] = a.to_f64()?;
    }
    Ok(Vec3::new(out[0], out[1], out[2]))
}
fn explode_entity(
    entity: &KernelEntityV2,
    leaf: &DocumentOccurrenceLeafV2,
    id: &EntityIdV2,
) -> Result<KernelEntityV2> {
    let m = leaf.geometry_to_world;
    let (frame, reflected) = cardinal(m)?;
    if reflected != leaf.orientation_reversed {
        return Err(refuse("occurrence orientation proof disagrees"));
    }
    match entity {
        KernelEntityV2::Point { point, .. } => Ok(KernelEntityV2::Point {
            id: id.clone(),
            point: exact_point(m, *point)?,
        }),
        KernelEntityV2::Body { body } => {
            let source = if reflected {
                transform::mirror_body(body, transform::TransformAxis::X, 0., GEOMETRY_TOLERANCE)?
                    .body
            } else {
                body.clone()
            };
            let mut b =
                transform::copy_body(&source, BodyId(id.0.clone()), GEOMETRY_TOLERANCE)?.body;
            b.placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
            // Every returned corner must have a representable world location.
            for v in &body.vertices {
                exact_point(m, v.position)?;
            }
            validate::validate(&b, GEOMETRY_TOLERANCE)?;
            Ok(KernelEntityV2::Body { body: b })
        }
        KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        } => {
            let curve = Curve3D::Line {
                start: exact_point(m, *start)?,
                end: exact_point(m, *end)?,
            };
            checked_import_curve(&curve)?;
            Ok(KernelEntityV2::Curve {
                id: id.clone(),
                curve,
            })
        }
        _ => Err(refuse(
            "exact explosion of this standalone curve support is not certified",
        )),
    }
}
/// The graph is the private transaction candidate; the session validates
/// and publishes the completed assembly exactly once.
pub(super) fn prepare_block_assembly(
    session: &KernelSessionV2,
    graph: &mut DocumentGraphV2,
    blocks: Vec<BlockAssemblyEntryV2>,
    groups: Vec<DocumentGroupV2>,
) -> Result<BlockGeometryDelta> {
    assemble_blocks::stage(session, graph, blocks, groups)
}

/// Move selected graph members into the new definition's coordinate system.
/// Native body topology, curve support and point identities are retained.
fn rebase_initial_members(
    original: &DocumentGraphV2,
    candidate: &mut DocumentGraphV2,
    moved: &BTreeSet<DocumentIdV2>,
    base: Vec3,
) -> Result<()> {
    use super::super::{session_batch_body, session_batch_curve, session_batch_types::BatchTransformV2};
    if base == Vec3::zero() { return Ok(()); }
    let op = BatchTransformV2::Move { world_displacement: -base };
    for row in candidate.objects.iter_mut().filter(|r| moved.contains(&r.id)) {
        let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry else {
            return Err(refuse("rebased block member must retain its native geometry"));
        };
        let shifted = match entity.as_ref() {
            KernelEntityV2::Body { body } => KernelEntityV2::Body {
                body: session_batch_body::transform_batch_body(body, &op)?,
            },
            KernelEntityV2::Curve { id, curve } => KernelEntityV2::Curve {
                id: id.clone(), curve: session_batch_curve::transform_batch_curve(curve, &op)?,
            },
            KernelEntityV2::Point { id, point } => KernelEntityV2::Point {
                id: id.clone(), point: session_batch_curve::transform_batch_point(*point, &op)?,
            },
        };
        row.geometry = DocumentGeometryV2::DefinitionEntity { entity: shifted.into() };
    }
    // Selected linked occurrences move into the definition without copying
    // or rewriting the linked definition shared by other model occurrences.
    for row in candidate.instances.iter_mut().filter(|r| moved.contains(&r.id)) {
        let old = original.instances.iter().find(|i| i.id == row.id)
            .ok_or_else(|| refuse("rebased block occurrence missing"))?;
        let shifted = batch_occurrence::transform_batch_instance(original, old, &op)?;
        row.native_transform = shifted.native_transform;
        row.metre_transform = shifted.metre_transform;
    }
    Ok(())
}

pub(super) fn prepare_block_edit(
    session: &KernelSessionV2,
    graph: &mut DocumentGraphV2,
    edit: BlockEditV2,
) -> Result<BlockGeometryDelta> {
    // Not a lossy repair/export of opaque source document data.
    if graph.source_omissions.len() > 1
        || graph
            .source_omissions
            .iter()
            .any(|x| (x.type_code, x.byte_length) != (0x10000026, 12))
    {
        return Err(refuse("block edit requires a complete authored graph"));
    }
    let based = matches!(&edit, BlockEditV2::DefineAtBaseWithInitialInstance(_));
    let mut candidate = graph.clone();
    let mut delta = BlockGeometryDelta::default();
    match edit {
        BlockEditV2::Define {
            definition,
            model_objects,
        } => {
            let (d, _, _, _) =
                prepare_define_members(session, &mut candidate, definition, model_objects, None)?;
            delta = d;
        }
        BlockEditV2::DefineWithInitialInstance(input) | BlockEditV2::DefineAtBaseWithInitialInstance(input) => {
            let BlockInitialDefinitionV2 { definition, model_objects, instance } = input;
            let existing = graph_ids(&candidate);
            if !good_uuid(&definition.id)
                || !good_uuid(&instance.id)
                || definition.id == instance.id
                || existing.contains(&definition.id)
                || existing.contains(&instance.id)
                || instance.definition != definition.id
                || instance.owner != DocumentOwnerV2::Model
                || instance.mode != DocumentObjectModeV2::Normal
                || instance.material.is_some()
                || instance.material_source != DocumentMaterialSourceV2::Layer
                || if based {
                    !is_initial_translation(&instance.native_transform) || !is_initial_translation(&instance.metre_transform)
                } else {
                    !is_initial_identity(&instance.native_transform) || !is_initial_identity(&instance.metre_transform)
                }
            {
                return Err(refuse("atomic block requires fresh UUIDs and a normal initial occurrence with layer material and the permitted datum transform"));
            }
            check_transforms(&instance, candidate.metres_per_unit)?;
            let base = Vec3::new(instance.metre_transform[0][3], instance.metre_transform[1][3], instance.metre_transform[2][3]);
            let inst_id = instance.id.clone();
            let (d, strict_enclosing, moved, all_in_groups) = prepare_define_members(
                session,
                &mut candidate,
                definition,
                model_objects,
                Some(&inst_id),
            )?;
            delta = d;
            if based { rebase_initial_members(graph, &mut candidate, &moved, base)?; }
            let insertion =
                prepare_block_edit(session, &mut candidate, BlockEditV2::Insert { instance })?;
            if !insertion.removed.is_empty() || !insertion.added.is_empty() {
                return Err(refuse(
                    "initial block occurrence must not create or consume geometry",
                ));
            }
            // If defined from a strict subset inside an enclosing group, replace
            // the moved direct members (and consumed child groups) with the new instance.
            for idx in strict_enclosing {
                let group = &mut candidate.groups[idx];
                let mut replaced = false;
                let mut next_members = Vec::new();
                for m in &group.members {
                    if moved.contains(m) || all_in_groups.contains(m) {
                        if !replaced {
                            next_members.push(inst_id.clone());
                            replaced = true;
                        }
                    } else {
                        next_members.push(m.clone());
                    }
                }
                group.members = next_members;
            }
            // Includes IDs retired by Undo/discarded history; the enclosing
            // document transaction also performs the final graph/geometry check.
            session.check_document_id_reservation(&candidate)?;
        }
        BlockEditV2::AssembleBlocks { blocks, groups } => {
            delta = assemble_blocks::stage(session, &mut candidate, blocks, groups)?;
            session.check_document_id_reservation(&candidate)?;
        }
        BlockEditV2::Insert { instance } => {
            if instance.owner != DocumentOwnerV2::Model
                || instance.mode != DocumentObjectModeV2::Normal
            {
                return Err(refuse("insert requires a new normal model occurrence"));
            }
            check_layer(&candidate, &instance.layer)?;
            candidate.instances.push(instance);
        }
        BlockEditV2::Pencil {instance,id,object_id,start,end} => {
            pencil::apply(&mut candidate,instance,id,object_id,start,end)?;
        }
        BlockEditV2::EditGeometry {
            definition,
            object,
            replacement,
        } => {
            if let Some(o) = candidate.objects.iter().find(|o| o.id == object) {
                check_layer(&candidate, &o.layer)?;
            }
            let o = candidate
                .objects
                .iter_mut()
                .find(|v| v.id == object)
                .ok_or_else(|| refuse("definition object missing"))?;
            if o.owner != (DocumentOwnerV2::Definition { id: definition })
                || o.mode != DocumentObjectModeV2::DefinitionMember
            {
                return Err(refuse("foreign definition member"));
            }
            let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
                return Err(refuse("not embedded definition geometry"));
            };
            check_leaf_replacement(entity, &replacement)?;
            o.geometry = DocumentGeometryV2::DefinitionEntity {
                entity: replacement.into(),
            };
        }
        BlockEditV2::EditDefinitionGeometries {
            definition,
            expected_instances,
            members,
        } => {
            edit_geometries::stage(session, &mut candidate, &definition, expected_instances, members)?;
        }
        BlockEditV2::EditDefinitionsGeometries { definitions } => {
            edit_geometries::stage_many(session, &mut candidate, definitions)?;
        }
        BlockEditV2::SetWallThickness { binding, expected_instances, new_thickness_mm } => {
            wall_parameters::stage(session, &mut candidate, binding, expected_instances, new_thickness_mm)?;
        }
        BlockEditV2::SetFixedWindowSize { binding, expected_pairs, width_mm, height_mm } => {
            fixed_window::stage(session, &mut candidate, binding, expected_pairs, width_mm, height_mm)?;
        }
        BlockEditV2::SetSelectedFixedWindowSize {binding,selected,fork_ids,width_mm,height_mm} => {
            fixed_window::stage_selected(session,&mut candidate,binding,selected,fork_ids,width_mm,height_mm)?;
        }
        BlockEditV2::ReplaceDefinitionMembers {
            definition,
            source_object,
            expected_entity,
            replacements,
        } => {
            replace_members::stage(
                session,
                &mut candidate,
                &definition,
                &source_object,
                &expected_entity,
                replacements,
            )?;
        }
        BlockEditV2::ReplaceDefinitionMembersBatch { definitions } => {
            replace_members_batch::stage(session, &mut candidate, definitions)?;
        }
        BlockEditV2::ReviseDefinitionMembers { definitions } => {
            replace_members_batch::stage_revise(session, &mut candidate, definitions)?;
        }
        BlockEditV2::ForkSelectedInstances { forks } => {
            fork_selected::stage(session, &mut candidate, forks)?;
        }
        BlockEditV2::RespaceBodyStations {
            definition,
            ordered_objects,
            axis,
            expected_pitch_mm,
            new_pitch_mm,
        } => {
            respace::stage(
                session,
                &mut candidate,
                &definition,
                &ordered_objects,
                axis,
                expected_pitch_mm,
                new_pitch_mm,
            )?;
        }
        BlockEditV2::ExplodeLevel { root, outputs } => {
            let parent = candidate
                .instances
                .iter()
                .find(|i| i.id == root)
                .cloned()
                .ok_or_else(|| refuse("model occurrence missing"))?;
            check_model(parent.mode, &parent.owner, parent.material_source)?;
            check_layer(&candidate, &parent.layer)?;
            let definition = candidate
                .definitions
                .iter()
                .find(|d| d.id == parent.definition)
                .ok_or_else(|| refuse("definition missing"))?
                .clone();
            if definition.members.len() != outputs.len()
                || outputs.is_empty()
                || outputs.len() > MAX_BLOCK_EDIT
            {
                return Err(refuse("direct member map count mismatch"));
            }
            let inherited = match parent.material_source {
                DocumentMaterialSourceV2::Object => parent.material.clone(),
                DocumentMaterialSourceV2::Layer => candidate
                    .layers
                    .iter()
                    .find(|l| l.id == parent.layer)
                    .and_then(|l| l.material.clone()),
                DocumentMaterialSourceV2::Parent => {
                    return Err(refuse("model occurrence inherited material"))
                }
            };
            let leaves = session.resolve_document_occurrence_leaves(&root, MAX_BLOCK_EDIT)?;
            let mut taken_ids = graph_ids(graph);
            let mut explode_map = BTreeMap::<DocumentIdV2, DocumentIdV2>::new();
            let mut exploded_object_ids = Vec::new();
            for (member, output) in definition.members.iter().zip(outputs) {
                if *member != output.source_member || !taken_ids.insert(output.object_id.clone()) {
                    return Err(refuse("direct member identity mismatch"));
                }
                if let Some(original) = candidate.objects.iter().find(|o| o.id == *member).cloned()
                {
                    check_layer(&candidate, &original.layer)?;
                    let Some(id) = output.entity_id else {
                        return Err(refuse("direct object output entity missing"));
                    };
                    let Some(leaf) = leaves
                        .iter()
                        .find(|l| l.instance_path.len() == 1 && l.object_id == *member)
                    else {
                        return Err(refuse("direct leaf missing"));
                    };
                    let DocumentGeometryV2::DefinitionEntity { entity } = &original.geometry else {
                        return Err(refuse("direct member geometry missing"));
                    };
                    let e = explode_entity(entity, leaf, &id)?;
                    let mut o = original;
                    o.id = output.object_id.clone();
                    o.owner = DocumentOwnerV2::Model;
                    o.mode = DocumentObjectModeV2::Normal;
                    if o.material_source == DocumentMaterialSourceV2::Parent {
                        o.material_source = DocumentMaterialSourceV2::Object;
                        o.material = inherited.clone();
                    }
                    o.geometry = DocumentGeometryV2::SessionEntity { id: id.clone() };
                    candidate.objects.push(o);
                    delta.added.push((id, e));
                } else if let Some(mut child) = candidate
                    .instances
                    .iter()
                    .find(|i| i.id == *member)
                    .cloned()
                {
                    check_layer(&candidate, &child.layer)?;
                    if output.entity_id.is_some() {
                        return Err(refuse(
                            "nested occurrence does not create a geometry entity",
                        ));
                    }
                    let mut composed = [[0.; 4]; 4];
                    for i in 0..4 {
                        for j in 0..4 {
                            let mut value = Dyadic::ZERO;
                            for k in 0..4 {
                                value = value.add(
                                    Dyadic::from_f64(parent.metre_transform[i][k])?
                                        .mul(Dyadic::from_f64(child.metre_transform[k][j])?)?,
                                )?;
                            }
                            composed[i][j] = value.to_f64()?;
                        }
                    }
                    check_document_affine(&composed)?;
                    child.metre_transform = composed;
                    child.native_transform = composed;
                    for i in 0..3 {
                        child.native_transform[i][3] /= candidate.metres_per_unit;
                    }
                    child.id = output.object_id.clone();
                    child.owner = DocumentOwnerV2::Model;
                    child.mode = DocumentObjectModeV2::Normal;
                    if child.material_source == DocumentMaterialSourceV2::Parent {
                        child.material_source = DocumentMaterialSourceV2::Object;
                        child.material = inherited.clone();
                    }
                    candidate.instances.push(child);
                } else {
                    return Err(refuse("direct definition member missing"));
                }
                explode_map.insert(member.clone(), output.object_id.clone());
                exploded_object_ids.push(output.object_id);
            }
            // Clone definition-local groups whose members were exploded.
            let orig_groups = graph.groups.clone();
            let mut cloned_groups = BTreeSet::new();
            loop {
                let mut progressed = false;
                for group in &orig_groups {
                    if cloned_groups.contains(&group.id)
                        || group.members.is_empty()
                        || !group.members.iter().all(|m| explode_map.contains_key(m))
                    {
                        continue;
                    }
                    let members: Vec<DocumentIdV2> = group
                        .members
                        .iter()
                        .map(|m| explode_map[m].clone())
                        .collect();
                    let new_id = mint_explode_group_id(&group.id, &members, &mut taken_ids);
                    candidate.groups.push(DocumentGroupV2 {
                        id: new_id.clone(),
                        name: format!("{} (Exploded)", group.name),
                        members,
                    });
                    explode_map.insert(group.id.clone(), new_id);
                    cloned_groups.insert(group.id.clone());
                    progressed = true;
                }
                if !progressed {
                    break;
                }
            }
            // Replace the exploded occurrence in any enclosing model groups.
            for group in &mut candidate.groups {
                if !group.members.contains(&root) {
                    continue;
                }
                let mut seen = BTreeSet::new();
                let mut next = Vec::new();
                for m in &group.members {
                    if *m == root {
                        for oid in &exploded_object_ids {
                            if seen.insert(oid.clone()) {
                                next.push(oid.clone());
                            }
                        }
                    } else if seen.insert(m.clone()) {
                        next.push(m.clone());
                    }
                }
                group.members = next;
            }
            candidate.instances.retain(|i| i.id != root);
        }
        BlockEditV2::Explode { root, outputs } => {
            if outputs.is_empty()
                || outputs.len() > MAX_BLOCK_EDIT
                || session.document_graph() != Some(graph)
            {
                return Err(refuse("explode requires the current model occurrence and an explicit bounded leaf map"));
            }
            let leaves = session.resolve_document_occurrence_leaves(&root, MAX_BLOCK_EDIT)?;
            if leaves.len() != outputs.len() {
                return Err(refuse("explode leaf map count mismatch"));
            }
            let existing_ids = graph_ids(graph);
            let mut taken_ids = existing_ids.clone();
            let mut explode_map: BTreeMap<DocumentIdV2, DocumentIdV2> = BTreeMap::new();
            let mut exploded_object_ids: Vec<DocumentIdV2> = Vec::new();
            for (leaf, out) in leaves.iter().zip(outputs) {
                if leaf.instance_path != out.instance_path
                    || leaf.object_id != out.source_object
                {
                    return Err(refuse("explode source ownership/map mismatch"));
                }
                for id in &leaf.instance_path {
                    let i = candidate
                        .instances
                        .iter()
                        .find(|x| x.id == *id)
                        .ok_or_else(|| refuse("occurrence missing"))?;
                    check_layer(&candidate, &i.layer)?;
                    if !matches!(
                        i.mode,
                        DocumentObjectModeV2::Normal | DocumentObjectModeV2::DefinitionMember
                    ) {
                        return Err(refuse("hidden or locked occurrence path"));
                    }
                }
                let original = candidate
                    .objects
                    .iter()
                    .find(|x| x.id == leaf.object_id)
                    .ok_or_else(|| refuse("leaf missing"))?;
                check_layer(&candidate, &original.layer)?;
                if original.material_source == DocumentMaterialSourceV2::Parent {
                    return Err(refuse(
                        "inherited parent material cannot be implicitly flattened",
                    ));
                }
                let DocumentGeometryV2::DefinitionEntity { entity } = &original.geometry else {
                    return Err(refuse("leaf is not definition geometry"));
                };
                let e = explode_entity(entity, leaf, &out.entity_id)?;
                let mut o = original.clone();
                if existing_ids.contains(&out.object_id) {
                    return Err(refuse("explode output document UUID must be fresh"));
                }
                taken_ids.insert(out.object_id.clone());
                explode_map.entry(leaf.object_id.clone()).or_insert_with(|| out.object_id.clone());
                exploded_object_ids.push(out.object_id.clone());
                o.id = out.object_id;
                o.owner = DocumentOwnerV2::Model;
                o.mode = DocumentObjectModeV2::Normal;
                o.geometry = DocumentGeometryV2::SessionEntity {
                    id: out.entity_id.clone(),
                };
                candidate.objects.push(o);
                delta.added.push((out.entity_id, e));
            }
            // Clone definition-local groups whose members were exploded.
            let orig_groups = graph.groups.clone();
            let mut cloned_groups = BTreeSet::new();
            loop {
                let mut progressed = false;
                for group in &orig_groups {
                    if cloned_groups.contains(&group.id)
                        || group.members.is_empty()
                        || !group.members.iter().all(|m| explode_map.contains_key(m))
                    {
                        continue;
                    }
                    let members: Vec<DocumentIdV2> = group
                        .members
                        .iter()
                        .map(|m| explode_map[m].clone())
                        .collect();
                    let new_id = mint_explode_group_id(&group.id, &members, &mut taken_ids);
                    candidate.groups.push(DocumentGroupV2 {
                        id: new_id.clone(),
                        name: format!("{} (Exploded)", group.name),
                        members,
                    });
                    explode_map.insert(group.id.clone(), new_id);
                    cloned_groups.insert(group.id.clone());
                    progressed = true;
                }
                if !progressed {
                    break;
                }
            }
            // Replace the exploded occurrence in any enclosing model groups.
            for group in &mut candidate.groups {
                if !group.members.contains(&root) {
                    continue;
                }
                let mut seen = BTreeSet::new();
                let mut next = Vec::new();
                for m in &group.members {
                    if *m == root {
                        for oid in &exploded_object_ids {
                            if seen.insert(oid.clone()) {
                                next.push(oid.clone());
                            }
                        }
                    } else if seen.insert(m.clone()) {
                        next.push(m.clone());
                    }
                }
                group.members = next;
            }
            candidate.instances.retain(|i| i.id != root);
        }
    }
    ValidatedDocumentV2::build(candidate.clone())?;
    *graph = candidate;
    Ok(delta)
}

#[cfg(test)]
#[path = "session_document_blocks_tests.rs"]
mod tests;
