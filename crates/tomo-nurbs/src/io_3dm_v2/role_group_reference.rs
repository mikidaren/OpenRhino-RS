//! New source-local, derived-role document, not original archive restoration.
//! A trustworthy local host must separately approve the complete member scope.
use super::materialize_reference::{plan_reference_entity, PlannedReferenceEntity, Prepared};
use super::*;

type SR<T> = std::result::Result<T, KernelSessionErrorV2>;
type Oid = [u8; 16];

#[derive(Clone, Copy, Debug)]
pub enum RoleMembers<'a> {
    Entire,
    ExplicitSubset {
        included: &'a [Oid],
        excluded: &'a [Oid],
    },
}
pub struct RoleGroupPick<'a> {
    pub role: &'a str,
    pub all_members: &'a [Oid],
    pub members: RoleMembers<'a>,
}
pub struct ArchiveRoleDraftRequest<'a> {
    pub expected_source_sha256: [u8; 32],
    pub expected_unit: Native3dmReferenceLengthUnit,
    pub draft_nonce: Oid,
    pub roles: &'a [RoleGroupPick<'a>],
}
struct CheckedRole<'e> {
    matched: &'e Native3dmRoleLayerMatch,
    include: BTreeSet<Oid>,
    exclude: BTreeSet<Oid>,
}
fn unique_ids(x: &[Oid], max: usize) -> R<BTreeSet<Oid>> {
    if !(1..=max).contains(&x.len()) {
        return Err(bad("reference role member count"));
    }
    let set: BTreeSet<_> = x.iter().copied().collect();
    if set.len() != x.len() || set.contains(&[0; 16]) {
        return Err(bad("duplicate or nil reference role object"));
    }
    Ok(set)
}
fn check_picks<'e>(
    ev: &'e Native3dmRoleLayerEvidence<'_>,
    picks: &[RoleGroupPick<'_>],
) -> R<Vec<CheckedRole<'e>>> {
    if !(1..=16).contains(&picks.len()) {
        return Err(bad("reference role count"));
    }
    let mut out = BTreeMap::new();
    let mut total = 0usize;
    for p in picks {
        let matched = ev
            .matches()
            .iter()
            .find(|r| r.role() == p.role)
            .ok_or_else(|| bad("unknown exact reference role"))?;
        let all = unique_ids(p.all_members, 4096)?;
        if all.len() != matched.objects().len()
            || !matched
                .objects()
                .iter()
                .all(|o| all.contains(&o.object_id()))
        {
            return Err(bad("changed exact role membership"));
        }
        let (include, exclude) = match p.members {
            RoleMembers::Entire => (all, BTreeSet::new()),
            RoleMembers::ExplicitSubset { included, excluded } => {
                let i = unique_ids(included, 128)?;
                let e = unique_ids(excluded, 4096)?;
                if !i.is_disjoint(&e) || !i.union(&e).copied().eq(all.iter().copied()) {
                    return Err(bad(
                        "approved subset does not partition exact role membership",
                    ));
                }
                (i, e)
            }
        };
        total = total
            .checked_add(include.len())
            .filter(|n| *n <= 128)
            .ok_or_else(|| unsupported("isolated role draft member budget"))?;
        if out
            .insert(
                matched.role(),
                CheckedRole {
                    matched,
                    include,
                    exclude,
                },
            )
            .is_some()
        {
            return Err(bad("duplicate requested reference role"));
        }
    }
    Ok(out.into_values().collect())
}
fn plan_one<'a>(
    source: &'a Native3dmLocalReference,
    verified_sha: [u8; 32],
    unit: Native3dmReferenceLengthUnit,
    leaf: Oid,
    o: &Native3dmRoleObject,
    approved_profile: Option<ExactExtrusionProfile>,
) -> SR<PlannedReferenceEntity<'a>> {
    use Native3dmRoleObjectKind as K;
    let id = o.object_id();
    let req = ArchiveLocalIndependentSelectionRequest {
        object_id: id,
        expected_layer_id: leaf,
        expected_unit: unit,
        expected_source_sha256: verified_sha,
    };
    // The digest was verified on the same immutable source at the outer entry.
    let p = if o.kind() == K::RawExtrusionCarrier {
        match approved_profile {
            Some(ExactExtrusionProfile::Rectangular) => Prepared::Extrusion(
                source.prepare_archive_local_reference_extrusion(&req, |_| Ok(verified_sha))?,
            ),
            Some(ExactExtrusionProfile::OrthogonalPolygon) => Prepared::PolygonExtrusion(
                source.prepare_archive_local_reference_polygon_extrusion(&req, |_| {
                    Ok(verified_sha)
                })?,
            ),
            None => {
                return Err(unsupported(
                    "included role has native geometry outside isolated reference scope",
                )
                .into())
            }
        }
    } else {
        if !matches!(o.kind(), K::LineCurve | K::PolylineCurve | K::NurbsSurface) {
            return Err(unsupported(
                "included role has native geometry outside isolated reference scope",
            )
            .into());
        }
        let proof =
            source.verify_archive_local_selection_independence(&req, |_| Ok(verified_sha))?;
        match o.kind() {
            K::LineCurve => Prepared::Line(proof.prepare_line()?),
            K::PolylineCurve => Prepared::Polyline(proof.prepare_polyline()?),
            K::NurbsSurface => Prepared::Surface(proof.prepare_surface()?),
            _ => unreachable!("known exact carrier"),
        }
    };
    let row = plan_reference_entity(p)?;
    if !std::ptr::eq(row.source, source)
        || row.source_sha256 != verified_sha
        || row.source_unit != unit
        || row.source_object_id != id
        || row.source_layer.1 != leaf
    {
        return Err(bad("role geometry/source binding changed").into());
    }
    Ok(row)
}

pub struct RoleDraftMember {
    pub source_object: Oid,
    pub source_layer: Oid,
    pub derived_object: DocumentIdV2,
    pub entity_id: EntityIdV2,
    pub carrier: ArchiveLocalReferenceCarrier,
    pub domain: ArchiveLocalMaterializedDomain,
    pub coordinate_error_m: f64,
}
pub struct RoleDraftRow {
    pub role: String,
    pub source_label: String,
    pub source_layer: Oid,
    pub derived_layer: DocumentIdV2,
    pub derived_group: DocumentIdV2,
    pub included: Vec<RoleDraftMember>,
    pub explicitly_excluded: Vec<Oid>,
}
/// Data for trusted local review, not a transferable approval. No serde,
/// no project handle, and no file writer is included.
pub struct PreparedArchiveRoleDraft<'a> {
    source: &'a Native3dmLocalReference,
    sha: [u8; 32],
    nonce: Oid,
    graph: DocumentGraphV2,
    entities: Vec<KernelEntityV2>,
    rows: Vec<RoleDraftRow>,
    polygon_sources: BTreeMap<Oid, ArchiveLocalPolygonExtrusionSource>,
}
pub struct MaterializedArchiveRoleDraft<'a> {
    source: &'a Native3dmLocalReference,
    sha: [u8; 32],
    nonce: Oid,
    rows: Vec<RoleDraftRow>,
    polygon_sources: BTreeMap<Oid, ArchiveLocalPolygonExtrusionSource>,
    checkpoint: String,
    checkpoint_sha256: [u8; 32],
}
fn derive_id(
    sha: [u8; 32],
    draft: Oid,
    source_entity: Oid,
    tag: u8,
    role: &str,
    h: &impl Fn(&[u8]) -> R<[u8; 32]>,
) -> R<Oid> {
    let mut b = b"tomo3d.archive-role-draft/1\0".to_vec();
    b.extend(sha);
    b.extend(draft);
    b.extend(source_entity);
    b.push(tag);
    b.extend(
        u32::try_from(role.len())
            .map_err(|_| bad("role ID input budget"))?
            .to_le_bytes(),
    );
    b.extend(role.as_bytes());
    let out = h(&b)?;
    if out == [0; 32] {
        return Err(bad("invalid derived identity digest"));
    }
    let mut id: Oid = out[..16].try_into().expect("fixed-length digest slice");
    id[7] = (id[7] & 0x0f) | 0x80;
    id[8] = (id[8] & 0x3f) | 0x80;
    Ok(id)
}
fn source_table_omissions_for_draft(
    source: &Native3dmLocalReference,
) -> R<Vec<DocumentSourceOmissionV2>> {
    let mut out = vec![];
    let mut read = Read(&source.original);
    read.take(32)?;
    read.expect(1)?;
    loop {
        let c = read.chunk()?;
        if c.tag == 0x7fff {
            break;
        }
        // Derived role grouping does not restore original source tables.
        if c.tag & 0xffff0000 == 0x10000000
            && (c.value != 12 || matches!(c.tag, 0x10000011 | 0x10000013 | 0x10000015))
        {
            if out.len() >= 4096 {
                return Err(unsupported("reference omission budget"));
            }
            out.push(DocumentSourceOmissionV2 {
                type_code: c.tag,
                byte_length: c.value,
            });
        }
    }
    if !out.iter().any(|x| x.type_code == 0x10000011) {
        return Err(bad("missing source layer omission"));
    }
    Ok(out)
}
fn exact_extrusion_approval(selected: BTreeSet<Oid>, approved: Option<&[Oid]>) -> R<BTreeSet<Oid>> {
    match approved {
        None if selected.is_empty() => Ok(selected),
        None => Err(unsupported(
            "included role has native geometry outside isolated reference scope",
        )),
        Some(ids) => {
            let pinned = unique_ids(ids, 128)?;
            if pinned != selected {
                return Err(bad(
                    "approved Extrusion UUIDs differ from selected raw carrier set",
                ));
            }
            Ok(pinned)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExactExtrusionProfile {
    Rectangular,
    OrthogonalPolygon,
}
pub struct ArchiveExactExtrusionApproval {
    pub object_id: [u8; 16],
    pub profile: ExactExtrusionProfile,
}
enum ExtrusionAllow<'a> {
    Rectangles(&'a [Oid]),
    Typed(&'a [ArchiveExactExtrusionApproval]),
}
fn exact_extrusion_profiles(
    selected: BTreeSet<Oid>,
    allow: Option<ExtrusionAllow<'_>>,
) -> R<BTreeMap<Oid, ExactExtrusionProfile>> {
    match allow {
        None => Ok(exact_extrusion_approval(selected, None)?
            .into_iter()
            .map(|id| (id, ExactExtrusionProfile::Rectangular))
            .collect()),
        Some(ExtrusionAllow::Rectangles(ids)) => Ok(exact_extrusion_approval(selected, Some(ids))?
            .into_iter()
            .map(|id| (id, ExactExtrusionProfile::Rectangular))
            .collect()),
        Some(ExtrusionAllow::Typed(rows)) => {
            if !(1..=128).contains(&rows.len()) {
                return Err(bad("typed Extrusion approval count"));
            }
            let mut approved = BTreeMap::new();
            for r in rows {
                if r.object_id == [0; 16] || approved.insert(r.object_id, r.profile).is_some() {
                    return Err(bad("duplicate or nil typed Extrusion approval"));
                }
            }
            if !approved.keys().copied().eq(selected.iter().copied()) {
                return Err(bad(
                    "typed Extrusion approval differs from selected raw carrier set",
                ));
            }
            Ok(approved)
        }
    }
}
/// Locally approved source UUID/profile pairs. This is not project-write authority.
pub fn prepare_archive_role_draft_with_approved_extrusion_profiles<'a>(
    ev: &Native3dmRoleLayerEvidence<'a>,
    req: &ArchiveRoleDraftRequest<'_>,
    approved: &[ArchiveExactExtrusionApproval],
    h: impl Fn(&[u8]) -> R<[u8; 32]>,
) -> SR<PreparedArchiveRoleDraft<'a>> {
    prepare_archive_role_draft_impl(ev, req, Some(ExtrusionAllow::Typed(approved)), h)
}
pub fn prepare_archive_role_draft<'a>(
    ev: &Native3dmRoleLayerEvidence<'a>,
    req: &ArchiveRoleDraftRequest<'_>,
    h: impl Fn(&[u8]) -> R<[u8; 32]>,
) -> SR<PreparedArchiveRoleDraft<'a>> {
    prepare_archive_role_draft_impl(ev, req, None, h)
}
/// Call only with the exact source/draft-bound locally reviewed raw carrier UUID set.
/// This argument is not a transferable authorization or project write permission.
pub fn prepare_archive_role_draft_with_approved_extrusions<'a>(
    ev: &Native3dmRoleLayerEvidence<'a>,
    req: &ArchiveRoleDraftRequest<'_>,
    approved: &[Oid],
    h: impl Fn(&[u8]) -> R<[u8; 32]>,
) -> SR<PreparedArchiveRoleDraft<'a>> {
    prepare_archive_role_draft_impl(ev, req, Some(ExtrusionAllow::Rectangles(approved)), h)
}
fn prepare_archive_role_draft_impl<'a>(
    ev: &Native3dmRoleLayerEvidence<'a>,
    req: &ArchiveRoleDraftRequest<'_>,
    approved: Option<ExtrusionAllow<'_>>,
    h: impl Fn(&[u8]) -> R<[u8; 32]>,
) -> SR<PreparedArchiveRoleDraft<'a>> {
    let source = ev.source();
    let sha = ev.source_sha256();
    if sha == [0; 32]
        || sha != req.expected_source_sha256
        || req.draft_nonce == [0; 16]
        || h(&source.original)? != sha
    {
        return Err(bad("role source pin or draft nonce mismatch").into());
    }
    let (unit, _) = source.archive_local_units_and_settings()?;
    let expected = match req.expected_unit {
        Native3dmReferenceLengthUnit::Metres => 4,
        Native3dmReferenceLengthUnit::Millimetres => 2,
    };
    if unit != expected {
        return Err(bad("role draft unit mismatch").into());
    }
    let checked = check_picks(ev, req.roles)?;
    let selected_raw = checked
        .iter()
        .flat_map(|r| {
            r.matched.objects().iter().filter(move |o| {
                r.include.contains(&o.object_id())
                    && o.kind() == Native3dmRoleObjectKind::RawExtrusionCarrier
            })
        })
        .map(Native3dmRoleObject::object_id)
        .collect();
    let approved = exact_extrusion_profiles(selected_raw, approved)?;
    let mut reserved: BTreeSet<Oid> = source
        .layer_ids
        .values()
        .copied()
        .chain(source.source_index.objects().iter().map(|o| o.id))
        .collect();
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: unit,
        metres_per_unit: brep_import::unit_scale(unit)?,
        source_omissions: source_table_omissions_for_draft(source)?,
        layers: vec![],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    let mut entities = vec![];
    let mut rows = vec![];
    let mut polygon_sources = BTreeMap::new();
    let mut poles = 0usize;
    for pick in checked {
        let role = pick.matched.role();
        let leaf = pick.matched.layer().1;
        let layer_raw = derive_id(sha, req.draft_nonce, leaf, 0, role, &h)?;
        let group_raw = derive_id(sha, req.draft_nonce, leaf, 1, role, &h)?;
        if !reserved.insert(layer_raw) || !reserved.insert(group_raw) {
            return Err(bad("derived role identity collides").into());
        }
        let layer = document_mapping::document_id(layer_raw);
        let group = document_mapping::document_id(group_raw);
        graph.layers.push(DocumentLayerV2 {
            id: layer.clone(),
            name: format!("Reference role {role}"),
            parent: None,
            material: None,
            color: [185, 185, 185, 0],
            plot_color: [0, 0, 0, 0],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        });
        let mut members = vec![];
        let mut included = vec![];
        let selected: BTreeMap<Oid, &Native3dmRoleObject> = pick
            .matched
            .objects()
            .iter()
            .filter(|o| pick.include.contains(&o.object_id()))
            .map(|o| (o.object_id(), o))
            .collect();
        if selected.len() != pick.include.len() {
            return Err(bad("role selection changed").into());
        }
        for (original, o) in selected {
            let p = plan_one(
                source,
                sha,
                req.expected_unit,
                leaf,
                o,
                approved.get(&original).copied(),
            )?;
            let n = match &p.entity {
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve },
                    ..
                } => curve.control_points.len(),
                KernelEntityV2::Body { body }
                    if p.carrier == ArchiveLocalReferenceCarrier::RectangularExtrusion =>
                {
                    if body.vertices.len() != 8 {
                        return Err(bad("reference rectangular Extrusion incidence changed").into());
                    }
                    body.vertices.len()
                }
                KernelEntityV2::Body { body }
                    if p.carrier == ArchiveLocalReferenceCarrier::OrthogonalPolygonExtrusion =>
                {
                    let ArchiveLocalMaterializedDomain::OrthogonalPolygonExtrusionSource {
                        vertex_count: n,
                        ..
                    } = p.source_domain
                    else {
                        return Err(bad("polygon source count missing").into());
                    };
                    if (body.vertices.len(), body.edges.len(), body.faces.len())
                        != (2 * n, 3 * n, n + 2)
                    {
                        return Err(bad("polygon draft native topology changed").into());
                    }
                    body.vertices.len()
                }
                KernelEntityV2::Body { body } => match body.faces.as_slice() {
                    [f] => match &f.surface {
                        Surface3D::NurbsSurface { surface } => surface.control_points.len(),
                        _ => return Err(bad("reference sheet support changed").into()),
                    },
                    _ => return Err(bad("reference sheet incidence changed").into()),
                },
                _ => return Err(bad("unexpected role entity kind").into()),
            };
            poles = poles
                .checked_add(n)
                .filter(|x| *x <= 65_536)
                .ok_or_else(|| unsupported("role draft control budget"))?;
            let object_raw = derive_id(sha, req.draft_nonce, original, 2, role, &h)?;
            if !reserved.insert(object_raw) {
                return Err(bad("derived role object identity collides").into());
            }
            let object = document_mapping::document_id(object_raw);
            let entity_id = p.entity.id();
            graph.objects.push(DocumentObjectV2 {
                id: object.clone(),
                name: String::new(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: layer.clone(),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity {
                    id: entity_id.clone(),
                },
            });
            members.push(object.clone());
            included.push(RoleDraftMember {
                source_object: original,
                source_layer: leaf,
                derived_object: object,
                entity_id,
                carrier: p.carrier,
                domain: p.source_domain,
                coordinate_error_m: p.coordinate_bound_m,
            });
            if let Some(detail) = p.polygon_source {
                if polygon_sources.insert(original, detail).is_some() {
                    return Err(bad("duplicate polygon source evidence").into());
                }
            }
            entities.push(p.entity);
        }
        graph.groups.push(DocumentGroupV2 {
            id: group.clone(),
            name: format!("Reference role {role}"),
            members,
        });
        rows.push(RoleDraftRow {
            role: role.into(),
            source_label: pick.matched.exact_layer_name().into(),
            source_layer: leaf,
            derived_layer: layer,
            derived_group: group,
            included,
            explicitly_excluded: pick.exclude.into_iter().collect(),
        });
    }
    Ok(PreparedArchiveRoleDraft {
        source,
        sha,
        nonce: req.draft_nonce,
        graph,
        entities,
        rows,
        polygon_sources,
    })
}
impl<'a> PreparedArchiveRoleDraft<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.sha
    }
    pub fn nonce(&self) -> Oid {
        self.nonce
    }
    pub fn rows(&self) -> &[RoleDraftRow] {
        &self.rows
    }
    pub fn polygon_extrusion_source(
        &self,
        source_object: [u8; 16],
    ) -> Option<&ArchiveLocalPolygonExtrusionSource> {
        self.polygon_sources.get(&source_object)
    }

    /// Trusted host obtains and consumes the local new-draft approval before
    /// calling this utility. It accepts no prior session or destination path;
    /// the draft always starts from an empty independent native session.
    pub fn freeze_after_local_review(
        self,
        h: impl Fn(&[u8]) -> R<[u8; 32]>,
    ) -> SR<MaterializedArchiveRoleDraft<'a>> {
        let Self {
            source,
            sha,
            nonce,
            graph,
            entities,
            rows,
            polygon_sources,
        } = self;
        let mut draft = KernelSessionV2::new("isolated-native-role-draft")?;
        let reply = draft.import_document_atomic_at(0, graph.clone(), entities.clone())?;
        let checkpoint = draft.export_checkpoint_json()?;
        if checkpoint.len() > 64 * 1024 * 1024 {
            return Err(unsupported("role draft checkpoint budget").into());
        }
        let checkpoint_sha256 = h(checkpoint.as_bytes())?;
        let cold = KernelSessionV2::import_checkpoint_json("cold-role-draft", &checkpoint)?;
        let bytes = cold.export_checkpoint_json()?;
        if reply.base_revision != 0
            || reply.revision != 1
            || cold.revision() != 1
            || cold.history_depths() != (1, 0)
            || cold.document_graph() != Some(&graph)
            || cold.entities().count() != entities.len()
            || entities.iter().any(|e| cold.entity(&e.id()) != Some(e))
            || bytes.as_bytes() != checkpoint.as_bytes()
            || checkpoint_sha256 == [0; 32]
            || h(bytes.as_bytes())? != checkpoint_sha256
        {
            return Err(bad("native role draft exact cold check failed").into());
        }
        Ok(MaterializedArchiveRoleDraft {
            source,
            sha,
            nonce,
            rows,
            polygon_sources,
            checkpoint,
            checkpoint_sha256,
        })
    }
}
impl<'a> MaterializedArchiveRoleDraft<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.sha
    }
    pub fn nonce(&self) -> Oid {
        self.nonce
    }
    pub fn rows(&self) -> &[RoleDraftRow] {
        &self.rows
    }
    pub fn polygon_extrusion_source(
        &self,
        source_object: [u8; 16],
    ) -> Option<&ArchiveLocalPolygonExtrusionSource> {
        self.polygon_sources.get(&source_object)
    }

    pub fn checkpoint(&self) -> &str {
        &self.checkpoint
    }
    pub fn checkpoint_sha256(&self) -> [u8; 32] {
        self.checkpoint_sha256
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::KernelCommandV2,
        session::session_batch_types::{BatchTargetV2, BatchTransformV2},
    };
    fn sha(b: &[u8]) -> R<[u8; 32]> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let mut p = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(b).unwrap();
        let o = p.wait_with_output().unwrap();
        assert!(o.status.success());
        let s = std::str::from_utf8(&o.stdout).unwrap();
        Ok(std::array::from_fn(|i| {
            u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()
        }))
    }
    fn ids(r: &Native3dmRoleLayerMatch) -> Vec<Oid> {
        r.objects().iter().map(|o| o.object_id()).collect()
    }
    #[test]
    fn exact_typed_profile_set_requires_complete_unique_explicit_approval() {
        let a = [1; 16];
        let b = [2; 16];
        let set = BTreeSet::from([a, b]);
        let typed = [
            ArchiveExactExtrusionApproval {
                object_id: b,
                profile: ExactExtrusionProfile::OrthogonalPolygon,
            },
            ArchiveExactExtrusionApproval {
                object_id: a,
                profile: ExactExtrusionProfile::Rectangular,
            },
        ];
        let map =
            exact_extrusion_profiles(set.clone(), Some(ExtrusionAllow::Typed(&typed))).unwrap();
        assert_eq!(map[&a], ExactExtrusionProfile::Rectangular);
        assert_eq!(map[&b], ExactExtrusionProfile::OrthogonalPolygon);
        assert!(
            exact_extrusion_profiles(set.clone(), Some(ExtrusionAllow::Typed(&typed[..1])))
                .is_err()
        );
        let duplicate = [
            ArchiveExactExtrusionApproval {
                object_id: a,
                profile: ExactExtrusionProfile::Rectangular,
            },
            ArchiveExactExtrusionApproval {
                object_id: a,
                profile: ExactExtrusionProfile::OrthogonalPolygon,
            },
        ];
        assert!(
            exact_extrusion_profiles(set.clone(), Some(ExtrusionAllow::Typed(&duplicate))).is_err()
        );
        assert!(exact_extrusion_profiles(set.clone(), None).is_err());
        assert!(
            exact_extrusion_profiles(set, Some(ExtrusionAllow::Rectangles(&[a, b])))
                .unwrap()
                .values()
                .all(|p| *p == ExactExtrusionProfile::Rectangular)
        );
    }
    #[test]
    fn exact_extrusion_allow_set_refuses_implicit_extra_missing_duplicate_and_nil() {
        let a = [1; 16];
        let b = [2; 16];
        let s = BTreeSet::from([a, b]);
        assert!(exact_extrusion_approval(BTreeSet::new(), None).is_ok());
        assert!(exact_extrusion_approval(s.clone(), None).is_err());
        assert_eq!(
            exact_extrusion_approval(s.clone(), Some(&[b, a])).unwrap(),
            s
        );
        for bad in [&[a][..], &[a, a], &[a, b, [3; 16]], &[a, [0; 16]], &[]] {
            assert!(exact_extrusion_approval(s.clone(), Some(bad)).is_err());
        }
        assert!(exact_extrusion_approval(BTreeSet::new(), Some(&[a])).is_err());
    }
    #[test]
    fn role_member_set_rejects_null_duplicate_empty_and_budget_excess() {
        let a = [1u8; 16];
        let b = [2u8; 16];
        assert_eq!(
            unique_ids(&[b, a], 2)
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            vec![a, b]
        );
        assert!(unique_ids(&[], 2).is_err());
        assert!(unique_ids(&[[0; 16]], 2).is_err());
        assert!(unique_ids(&[a, a], 2).is_err());
        assert!(unique_ids(&[a, b], 1).is_err());
    }

    #[test]
    #[ignore = "requires independently authored public 1000-object role archive and sha256sum"]
    fn real_public_role_group_atomic_draft() {
        let root =
            std::path::PathBuf::from(std::env::var_os("TOMO3D_N14_PUBLIC_SOURCE_DIR").unwrap());
        let bytes = std::fs::read(root.join("n14-1000-v8.3dm")).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("n14-source-manifest.json")).unwrap())
                .unwrap();
        let pin = sha(&bytes).unwrap();
        assert_eq!(
            pin.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            manifest["sha256"]
        );
        let source = open_native_3dm_local_reference(bytes.clone()).unwrap();
        let claims: Vec<_> = manifest["claims"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| ArchiveRoleLayerClaim {
                role: r["role"].as_str().unwrap(),
                exact_layer_name: r["exact_layer_name"].as_str().unwrap(),
            })
            .collect();
        let ev = source
            .bind_archive_local_role_layers(&claims, pin, sha)
            .unwrap();
        assert_eq!(ev.matches().len(), 10);
        assert_eq!(ev.unbound_object_count(), 20);
        let first = &ev.matches()[0];
        let second = &ev.matches()[1];
        let a = ids(first);
        let b = ids(second);
        assert_eq!(a.len(), 98);
        assert_eq!(b.len(), 98);
        let role1 = RoleGroupPick {
            role: first.role(),
            all_members: &a,
            members: RoleMembers::Entire,
        };
        let role2 = RoleGroupPick {
            role: second.role(),
            all_members: &b,
            members: RoleMembers::Entire,
        };
        let one = [role1];
        let req = ArchiveRoleDraftRequest {
            expected_source_sha256: pin,
            expected_unit: Native3dmReferenceLengthUnit::Metres,
            draft_nonce: [19; 16],
            roles: &one,
        };
        let artifact = prepare_archive_role_draft(&ev, &req, sha)
            .unwrap()
            .freeze_after_local_review(sha)
            .unwrap();
        assert_eq!(artifact.rows()[0].included.len(), 98);
        let duplicate = prepare_archive_role_draft(&ev, &req, sha)
            .unwrap()
            .freeze_after_local_review(sha)
            .unwrap();
        assert_eq!(artifact.checkpoint(), duplicate.checkpoint());
        let mut session =
            KernelSessionV2::import_checkpoint_json("group-public-cold", artifact.checkpoint())
                .unwrap();
        assert_eq!(session.document_graph().unwrap().groups.len(), 1);
        assert_eq!(
            session.document_graph().unwrap().groups[0].members.len(),
            98
        );
        assert_eq!(session.entities().count(), 98);
        let graph = session.document_graph().unwrap();
        for (code, bytes) in [(0x10000011, 3188), (0x10000013, 634572), (0x10000015, 1509)] {
            assert!(graph
                .source_omissions
                .iter()
                .any(|o| o.type_code == code && o.byte_length == bytes));
        }
        let row = &artifact.rows()[0];
        let group = graph
            .groups
            .iter()
            .find(|g| g.id == row.derived_group)
            .unwrap();
        assert_eq!(
            group.members,
            row.included
                .iter()
                .map(|m| m.derived_object.clone())
                .collect::<Vec<_>>()
        );
        for m in &row.included {
            let obj = graph
                .objects
                .iter()
                .find(|o| o.id == m.derived_object)
                .unwrap();
            assert_eq!(obj.layer, row.derived_layer);
            assert_eq!(
                obj.geometry,
                DocumentGeometryV2::SessionEntity {
                    id: m.entity_id.clone()
                }
            );
            assert!(obj.material.is_none());
        }
        assert!(
            matches!(write_native_3dm_document(&session,Native3dmWriteVersion::V8),
            Err(BrepV2Error::UnsupportedInterchange(ref e)) if e.contains("opaque, unrepresented native table data"))
        );
        session.execute_at(1, KernelCommandV2::Undo {}).unwrap();
        assert_eq!(session.entities().count(), 0);
        assert!(session.document_graph().is_none());
        session.execute_at(2, KernelCommandV2::Redo {}).unwrap();
        assert_eq!(session.entities().count(), 98);
        assert_eq!(
            session.document_graph().unwrap().groups[0].members.len(),
            98
        );
        let two = [
            RoleGroupPick {
                role: first.role(),
                all_members: &a,
                members: RoleMembers::Entire,
            },
            role2,
        ];
        assert!(prepare_archive_role_draft(
            &ev,
            &ArchiveRoleDraftRequest { roles: &two, ..req },
            sha
        )
        .is_err());
        let subsets = [
            RoleGroupPick {
                role: first.role(),
                all_members: &a,
                members: RoleMembers::ExplicitSubset {
                    included: &a[..3],
                    excluded: &a[3..],
                },
            },
            RoleGroupPick {
                role: second.role(),
                all_members: &b,
                members: RoleMembers::ExplicitSubset {
                    included: &b[..4],
                    excluded: &b[4..],
                },
            },
        ];
        let sub = prepare_archive_role_draft(
            &ev,
            &ArchiveRoleDraftRequest {
                roles: &subsets,
                ..req
            },
            sha,
        )
        .unwrap()
        .freeze_after_local_review(sha)
        .unwrap();
        let mut c =
            KernelSessionV2::import_checkpoint_json("two-role-public-cold", sub.checkpoint())
                .unwrap();
        assert_eq!(c.entities().count(), 7);
        assert_eq!(c.document_graph().unwrap().groups.len(), 2);
        let before_graph = c.document_graph().unwrap().clone();
        let x = &sub.rows()[0];
        let y = &sub.rows()[1];
        let keep: Vec<_> = y
            .included
            .iter()
            .map(|m| c.entity(&m.entity_id).unwrap().clone())
            .collect();
        let before: Vec<_> = x
            .included
            .iter()
            .map(|m| c.entity(&m.entity_id).unwrap().clone())
            .collect();
        let targets = x
            .included
            .iter()
            .map(|m| BatchTargetV2::Entity {
                id: m.entity_id.clone(),
            })
            .collect();
        c.execute_at(
            1,
            KernelCommandV2::TransformBatch {
                targets,
                transform: BatchTransformV2::Move {
                    world_displacement: Vec3::new(0., 0., 2.),
                },
            },
        )
        .unwrap();
        for e in &keep {
            assert_eq!(c.entity(&e.id()), Some(e));
        }
        for e in &before {
            let KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve: old },
                ..
            } = e
            else {
                panic!("expected public curve")
            };
            let KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve: new },
                ..
            } = c.entity(&e.id()).unwrap()
            else {
                panic!("expected moved curve")
            };
            assert_eq!(old.degree, new.degree);
            assert_eq!(old.knots, new.knots);
            assert_eq!(old.closed, new.closed);
            assert_eq!(old.control_points.len(), new.control_points.len());
            for (a, b) in old.control_points.iter().zip(&new.control_points) {
                assert_eq!(a.weight, b.weight);
                assert_eq!(a.pos + Vec3::new(0., 0., 2.), b.pos);
            }
        }
        assert_eq!(c.document_graph(), Some(&before_graph));
        let changed: Vec<_> = x
            .included
            .iter()
            .map(|m| c.entity(&m.entity_id).unwrap().clone())
            .collect();
        c.execute_at(2, KernelCommandV2::Undo {}).unwrap();
        for e in &before {
            assert_eq!(c.entity(&e.id()), Some(e));
        }
        c.execute_at(3, KernelCommandV2::Redo {}).unwrap();
        for e in &changed {
            assert_eq!(c.entity(&e.id()), Some(e));
        }
        assert_eq!(c.document_graph().unwrap().groups.len(), 2);
        let incomplete = [RoleGroupPick {
            role: first.role(),
            all_members: &a[1..],
            members: RoleMembers::Entire,
        }];
        assert!(prepare_archive_role_draft(
            &ev,
            &ArchiveRoleDraftRequest {
                roles: &incomplete,
                ..req
            },
            sha
        )
        .is_err());
        let mispartition = [RoleGroupPick {
            role: first.role(),
            all_members: &a,
            members: RoleMembers::ExplicitSubset {
                included: &a[..3],
                excluded: &a[4..],
            },
        }];
        assert!(prepare_archive_role_draft(
            &ev,
            &ArchiveRoleDraftRequest {
                roles: &mispartition,
                ..req
            },
            sha
        )
        .is_err());
        assert!(prepare_archive_role_draft(
            &ev,
            &ArchiveRoleDraftRequest {
                draft_nonce: [0; 16],
                ..req
            },
            sha
        )
        .is_err());
        assert!(prepare_archive_role_draft(
            &ev,
            &ArchiveRoleDraftRequest {
                expected_source_sha256: [7; 32],
                ..req
            },
            sha
        )
        .is_err());
        assert!(source.into_original_archive() == bytes);
    }
    #[test]
    #[ignore = "requires operator-supplied private original model manifest; local only"]
    fn local_manifest_declared_role_group_drafts() {
        local_manifest_group_drafts(false);
    }
    #[test]
    #[ignore = "requires local operator-pinned original model manifest; test-only explicit profile approval"]
    fn local_manifest_declared_role_group_drafts_with_typed_profiles() {
        local_manifest_group_drafts(true);
    }
    fn local_manifest_group_drafts(typed: bool) {
        let root =
            std::path::PathBuf::from(std::env::var_os("TOMO3D_LOCAL_ROLE_BINDING_DIR").unwrap())
                .canonicalize()
                .unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
        let cards = std::fs::read_to_string(root.join("cards-01.jsonl")).unwrap();
        let mut by_id = BTreeMap::new();
        for line in cards.lines().filter(|s| !s.trim().is_empty()) {
            let card: serde_json::Value = serde_json::from_str(line).unwrap();
            assert!(by_id
                .insert(card["card_id"].as_str().unwrap().to_owned(), card)
                .is_none());
        }
        let items = manifest["items"].as_array().unwrap();
        assert!((1..=8).contains(&items.len()));
        let mut seen = BTreeSet::new();
        for (i, item) in items.iter().enumerate() {
            let roles: BTreeSet<_> = by_id[item["card_id"].as_str().unwrap()]["components"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["role"].as_str().unwrap())
                .collect();
            let claims: Vec<_> = item["role_layers"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(role, layer)| {
                    assert!(roles.contains(role.as_str()));
                    ArchiveRoleLayerClaim {
                        role,
                        exact_layer_name: layer.as_str().unwrap(),
                    }
                })
                .collect();
            let path = root
                .join(
                    std::path::Path::new(item["model_file"].as_str().unwrap())
                        .file_name()
                        .unwrap(),
                )
                .canonicalize()
                .unwrap();
            assert!(path.parent() == Some(root.as_path()) && seen.insert(path.clone()));
            let raw = std::fs::read(&path).unwrap();
            let pin = sha(&raw).unwrap();
            let actual_hex = pin.iter().map(|b| format!("{b:02x}")).collect::<String>();
            assert_eq!(
                item["verification"]["bytes"].as_u64(),
                Some(raw.len() as u64)
            );
            assert_eq!(
                item["verification"]["sha256"].as_str(),
                Some(actual_hex.as_str())
            );
            let source = open_native_3dm_local_reference(raw.clone()).unwrap();
            let ev = source
                .bind_archive_local_role_layers(&claims, pin, sha)
                .unwrap();
            let lists: Vec<_> = ev.matches().iter().map(ids).collect();
            let all: Vec<_> = ev
                .matches()
                .iter()
                .zip(&lists)
                .map(|(m, objects)| RoleGroupPick {
                    role: m.role(),
                    all_members: objects,
                    members: RoleMembers::Entire,
                })
                .collect();
            let (unit, expected_tag) = match item["units"].as_str() {
                Some("mm") => (Native3dmReferenceLengthUnit::Millimetres, 2),
                Some("m") => (Native3dmReferenceLengthUnit::Metres, 4),
                _ => panic!("unsupported manifest fixture unit"),
            };
            assert_eq!(
                source.archive_local_units_and_settings().unwrap().0,
                expected_tag
            );
            let req = ArchiveRoleDraftRequest {
                expected_source_sha256: pin,
                expected_unit: unit,
                draft_nonce: [i as u8 + 33; 16],
                roles: &all,
            };
            let supported = |o: &Native3dmRoleObject| {
                matches!(
                    o.kind(),
                    Native3dmRoleObjectKind::LineCurve
                        | Native3dmRoleObjectKind::PolylineCurve
                        | Native3dmRoleObjectKind::NurbsSurface
                )
            };
            let unsupported_count = ev
                .matches()
                .iter()
                .flat_map(|m| m.objects())
                .filter(|o| !supported(o))
                .count();
            let result_line = if unsupported_count > 0 && !typed {
                assert!(matches!(prepare_archive_role_draft(&ev,&req,sha),
                    Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedInterchange(ref reason)))
                    if reason.ends_with("included role has native geometry outside isolated reference scope")));
                format!("sample {} all_declared_role_draft=refused unsupported_members={} source_unchanged=true", i+1,unsupported_count)
            } else {
                let mut approvals = Vec::new();
                let mut expected_extrusions = BTreeMap::new();
                if typed {
                    // Explicit test-only profile assignments, after the local source audit;
                    // never a production classifier or automatic fallback/authority.
                    for row in ev.matches() {
                        for o in row
                            .objects()
                            .iter()
                            .filter(|o| o.kind() == Native3dmRoleObjectKind::RawExtrusionCarrier)
                        {
                            let raw_view = source
                                .peek_archive_local_extrusion(o.object_id())
                                .expect("local raw Extrusion missing");
                            let entry = ArchiveLocalIndependentSelectionRequest {
                                object_id: o.object_id(),
                                expected_layer_id: row.layer().1,
                                expected_unit: unit,
                                expected_source_sha256: pin,
                            };
                            let (profile, body) = match raw_view.profile_points_xy.len() {
                                5 => {
                                    let p = source
                                        .prepare_archive_local_reference_extrusion(&entry, sha)
                                        .expect("local independently prepared rectangle refused");
                                    (
                                        ExactExtrusionProfile::Rectangular,
                                        p.archive_local_body().clone(),
                                    )
                                }
                                7..=65 => {
                                    let p=source.prepare_archive_local_reference_polygon_extrusion(&entry,sha).expect("local independently prepared orthogonal polygon refused");
                                    (
                                        ExactExtrusionProfile::OrthogonalPolygon,
                                        p.archive_local_body().clone(),
                                    )
                                }
                                _ => panic!("outside tested local profile support"),
                            };
                            assert!(expected_extrusions.insert(o.object_id(), body).is_none());
                            approvals.push(ArchiveExactExtrusionApproval {
                                object_id: o.object_id(),
                                profile,
                            });
                        }
                    }
                    assert_eq!(approvals.len(), unsupported_count);
                }
                let prepared = if approvals.is_empty() {
                    prepare_archive_role_draft(&ev, &req, sha)
                } else {
                    prepare_archive_role_draft_with_approved_extrusion_profiles(
                        &ev, &req, &approvals, sha,
                    )
                };
                let a = prepared.unwrap().freeze_after_local_review(sha).unwrap();
                let mut c = KernelSessionV2::import_checkpoint_json(
                    "local-role-group-cold",
                    a.checkpoint(),
                )
                .unwrap();
                let total = lists.iter().map(Vec::len).sum::<usize>();
                assert_eq!(a.rows().len(), all.len());
                assert_eq!(c.entities().count(), total);
                for m in a.rows().iter().flat_map(|r| r.included.iter()) {
                    if let Some(mut expected) = expected_extrusions.remove(&m.source_object) {
                        expected.id = crate::brep::v2::BodyId(m.entity_id.0.clone());
                        assert_eq!(
                            c.entity(&m.entity_id).and_then(KernelEntityV2::body),
                            Some(&expected)
                        );
                        if m.carrier == ArchiveLocalReferenceCarrier::OrthogonalPolygonExtrusion {
                            let raw = source
                                .peek_archive_local_extrusion(m.source_object)
                                .unwrap();
                            let provenance = a.polygon_extrusion_source(m.source_object).unwrap();
                            assert!(
                                provenance
                                    .profile_parameters()
                                    .iter()
                                    .map(|p| p.to_bits())
                                    .eq(raw.profile_parameters.iter().map(|p| p.to_bits())),
                                "local polygon source parameters changed"
                            );
                            assert!(
                                provenance.path_domain().map(f64::to_bits)
                                    == raw.path_domain.map(f64::to_bits)
                                    && provenance.path_fraction().map(f64::to_bits)
                                        == raw.path_fraction.map(f64::to_bits),
                                "local polygon source path evidence changed"
                            );
                        }
                    }
                }
                assert!(expected_extrusions.is_empty());
                let graph = c.document_graph().unwrap().clone();
                assert_eq!(graph.groups.len(), all.len());
                assert_eq!(
                    graph.groups.iter().map(|g| g.members.len()).sum::<usize>(),
                    total
                );
                let original_entities: Vec<_> = a
                    .rows()
                    .iter()
                    .flat_map(|r| r.included.iter())
                    .map(|m| c.entity(&m.entity_id).unwrap().clone())
                    .collect();
                c.execute_at(1, KernelCommandV2::Undo {}).unwrap();
                assert!(c.document_graph().is_none());
                assert_eq!(c.entities().count(), 0);
                c.execute_at(2, KernelCommandV2::Redo {}).unwrap();
                assert_eq!(c.document_graph(), Some(&graph));
                assert_eq!(c.entities().count(), total);
                for e in &original_entities {
                    assert_eq!(c.entity(&e.id()), Some(e));
                }
                format!("sample {} all_declared_role_draft=accepted groups={} members={} unbound={} approved_extrusions={} cold_atomic_undo_redo=true isolated_only=true",i+1,all.len(),total,ev.unbound_object_count(),approvals.len())
            };
            assert!(source.into_original_archive() == raw);
            assert_eq!(sha(&std::fs::read(path).unwrap()).unwrap(), pin);
            println!("{result_line}");
        }
    }
    #[test]
    #[ignore = "requires independently authored V7/V8 mixed role fixture and sha256sum"]
    fn independent_mixed_role_requires_explicit_complete_partition() {
        let dir =
            std::path::PathBuf::from(std::env::var_os("TOMO3D_N15_MIXED_SOURCE_DIR").unwrap());
        for version in [7, 8] {
            let raw = std::fs::read(dir.join(format!("n15-v{version}.3dm"))).unwrap();
            let manifest: serde_json::Value = serde_json::from_slice(
                &std::fs::read(dir.join(format!("n15-v{version}.json"))).unwrap(),
            )
            .unwrap();
            let pin = sha(&raw).unwrap();
            assert_eq!(
                pin.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                manifest["sha256"]
            );
            assert_eq!(raw.len() as u64, manifest["bytes"].as_u64().unwrap());
            let source = open_native_3dm_local_reference(raw.clone()).unwrap();
            let claims: Vec<_> = manifest["claims"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| ArchiveRoleLayerClaim {
                    role: r["role"].as_str().unwrap(),
                    exact_layer_name: r["exact_layer_name"].as_str().unwrap(),
                })
                .collect();
            let ev = source
                .bind_archive_local_role_layers(&claims, pin, sha)
                .unwrap();
            assert_eq!(ev.archive_version(), version * 10);
            assert_eq!(ev.unbound_object_count(), 1);
            assert_eq!(ev.matches().len(), 2);
            let get = |r: &serde_json::Value| -> Vec<Oid> {
                r.as_array()
                    .unwrap()
                    .iter()
                    .map(|id| {
                        let h = id.as_str().unwrap();
                        std::array::from_fn(|i| {
                            u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap()
                        })
                    })
                    .collect()
            };
            let expected = &manifest["projected_native_expectation"];
            let known = get(&expected["known_entire"]["all_members"]);
            let mixed = get(&expected["mixed_entire"]["all_members"]);
            let include = get(&expected["mixed_subset"]["included"]);
            let exclude = get(&expected["mixed_subset"]["excluded"]);
            let good = RoleGroupPick {
                role: claims[0].role,
                all_members: &known,
                members: RoleMembers::Entire,
            };
            let unsupported = RoleGroupPick {
                role: claims[1].role,
                all_members: &mixed,
                members: RoleMembers::Entire,
            };
            let both = [good, unsupported];
            let req = ArchiveRoleDraftRequest {
                expected_source_sha256: pin,
                expected_unit: Native3dmReferenceLengthUnit::Metres,
                draft_nonce: [version as u8; 16],
                roles: &both,
            };
            assert!(matches!(prepare_archive_role_draft(&ev,&req,sha),
                Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedInterchange(ref reason))) if reason.ends_with("included role has native geometry outside isolated reference scope")));
            let chosen = [
                RoleGroupPick {
                    role: claims[0].role,
                    all_members: &known,
                    members: RoleMembers::Entire,
                },
                RoleGroupPick {
                    role: claims[1].role,
                    all_members: &mixed,
                    members: RoleMembers::ExplicitSubset {
                        included: &include,
                        excluded: &exclude,
                    },
                },
            ];
            let a = prepare_archive_role_draft(
                &ev,
                &ArchiveRoleDraftRequest {
                    roles: &chosen,
                    ..req
                },
                sha,
            )
            .unwrap()
            .freeze_after_local_review(sha)
            .unwrap();
            let c =
                KernelSessionV2::import_checkpoint_json("mixed-role-cold", a.checkpoint()).unwrap();
            assert_eq!(c.entities().count(), 4);
            assert_eq!(c.document_graph().unwrap().groups.len(), 2);
            assert_eq!(
                a.rows()
                    .iter()
                    .flat_map(|r| r.included.iter().map(|m| m.source_object))
                    .collect::<BTreeSet<_>>(),
                known.iter().chain(&include).copied().collect()
            );
            let bad = [RoleGroupPick {
                role: claims[1].role,
                all_members: &mixed,
                members: RoleMembers::ExplicitSubset {
                    included: &exclude,
                    excluded: &include,
                },
            }];
            assert!(
                matches!(prepare_archive_role_draft(&ev,&ArchiveRoleDraftRequest{roles:&bad,..req},sha),
                Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedInterchange(ref reason))) if reason.ends_with("included role has native geometry outside isolated reference scope"))
            );
            assert!(source.into_original_archive() == raw);
        }
    }
}
