//! New isolated archive-local reference only, never a project modification.
//! A verified independent selection is eligibility, not host authority.
use super::*;
use crate::brep::v2::{BodyId, ShellKind};
use std::fmt::Write as _;
type SR<T> = std::result::Result<T, KernelSessionErrorV2>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveLocalReferenceCarrier {
    LineCurve,
    PolylineCurve,
    PolynomialNurbsSurface,
    RectangularExtrusion,
    OrthogonalPolygonExtrusion,
}

/// An explicit local-coordinate copy intent. The owning host is responsible
/// for presenting the source-only/unknown context and obtaining approval. This
/// value and the verified selection do not authorize any file or project write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveLocalReferenceCopyScope {
    RawArchiveCoordinatesAsNewIsolatedReference,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArchiveLocalMaterializedDomain {
    Curve([f64; 2]),
    Surface {
        u: [f64; 2],
        v: [f64; 2],
    },
    /// Literal source parameters, not a claim about newly built B-Rep charts.
    ExtrusionSource {
        profile_parameters: [f64; 5],
        path_domain: [f64; 2],
        path_fraction: [f64; 2],
    },
    /// Summary of source polygon parameters; complete raw parameter vector
    /// is stored in ArchiveLocalPolygonExtrusionSource, not new B-Rep charts.
    OrthogonalPolygonExtrusionSource {
        vertex_count: usize,
        path_domain: [f64; 2],
        path_fraction: [f64; 2],
    },
}
#[derive(Debug, Clone, PartialEq)]
pub struct ArchiveLocalPolygonExtrusionSource {
    profile_parameters: Vec<f64>,
    path_domain: [f64; 2],
    path_fraction: [f64; 2],
}
impl ArchiveLocalPolygonExtrusionSource {
    pub fn profile_parameters(&self) -> &[f64] {
        &self.profile_parameters
    }
    pub fn path_domain(&self) -> [f64; 2] {
        self.path_domain
    }
    pub fn path_fraction(&self) -> [f64; 2] {
        self.path_fraction
    }
}

pub(super) enum Prepared<'a> {
    Line(PreparedNative3dmReferenceLine<'a>),
    Polyline(PreparedNative3dmReferencePolyline<'a>),
    Surface(PreparedNative3dmReferenceSurface<'a>),
    Extrusion(PreparedNative3dmReferenceExtrusion<'a>),
    PolygonExtrusion(PreparedNative3dmReferencePolygonExtrusion<'a>),
}

/// Local-only, non-serializable authority handle around a newly verified
/// checkpoint. Ordinary source/plugin/group/project semantics are not restored.
pub struct MaterializedArchiveLocalReference<'a> {
    source: &'a Native3dmLocalReference,
    source_sha256: [u8; 32],
    source_unit: Native3dmReferenceLengthUnit,
    source_object_id: [u8; 16],
    source_layer: (i32, [u8; 16]),
    source_domain: ArchiveLocalMaterializedDomain,
    polygon_source: Option<ArchiveLocalPolygonExtrusionSource>,
    carrier: ArchiveLocalReferenceCarrier,
    coordinate_bound_m: f64,
    entity_id: EntityIdV2,
    checkpoint: String,
    checkpoint_sha256: [u8; 32],
}

impl<'a> MaterializedArchiveLocalReference<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }
    pub fn source_unit(&self) -> Native3dmReferenceLengthUnit {
        self.source_unit
    }
    pub fn source_object_id(&self) -> [u8; 16] {
        self.source_object_id
    }
    pub fn source_layer(&self) -> (i32, [u8; 16]) {
        self.source_layer
    }
    pub fn source_domain(&self) -> ArchiveLocalMaterializedDomain {
        self.source_domain
    }
    pub fn polygon_extrusion_source(&self) -> Option<&ArchiveLocalPolygonExtrusionSource> {
        self.polygon_source.as_ref()
    }
    pub fn carrier(&self) -> ArchiveLocalReferenceCarrier {
        self.carrier
    }
    pub fn coordinate_absolute_error_bound_m(&self) -> f64 {
        self.coordinate_bound_m
    }
    pub fn entity_id(&self) -> &EntityIdV2 {
        &self.entity_id
    }
    pub fn checkpoint(&self) -> &str {
        &self.checkpoint
    }
    pub fn checkpoint_sha256(&self) -> [u8; 32] {
        self.checkpoint_sha256
    }
}

impl<'a> Native3dmIndependentSelection<'a> {
    /// Consume a source-bound independent-object selection and a local-copy
    /// scope, creating only a new in-memory draft session. This does not
    /// grant project write authority and has no writer/old session argument.
    /// The host must obtain its own one-shot approval, and must compute the
    /// checkpoint SHA with a genuine trusted local implementation.
    pub fn materialize_new_isolated_reference(
        self,
        scope: ArchiveLocalReferenceCopyScope,
        carrier: ArchiveLocalReferenceCarrier,
        checkpoint_sha: impl Fn(&[u8]) -> R<[u8; 32]>,
    ) -> SR<MaterializedArchiveLocalReference<'a>> {
        match scope {
            ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference => {}
        }
        let prepared = match carrier {
            ArchiveLocalReferenceCarrier::LineCurve => Prepared::Line(self.prepare_line()?),
            ArchiveLocalReferenceCarrier::PolylineCurve => {
                Prepared::Polyline(self.prepare_polyline()?)
            }
            ArchiveLocalReferenceCarrier::PolynomialNurbsSurface => {
                Prepared::Surface(self.prepare_surface()?)
            }
            ArchiveLocalReferenceCarrier::RectangularExtrusion
            | ArchiveLocalReferenceCarrier::OrthogonalPolygonExtrusion => {
                return Err(unsupported(
                    "use a complete typed prepared Extrusion for isolated materialization",
                )
                .into())
            }
        };
        // The prepared handle was derived only from this consumed private
        // selection and its immutable source. No public prepared DTO enters.
        let artifact = freeze_new_reference(prepared, checkpoint_sha)?;
        if artifact.source_object_id() != self.object_id()
            || artifact.source_sha256() != self.source_sha256()
            || artifact.source_layer().0 != self.layer_index()
            || Some(&artifact.source_layer().1) != self.layer_chain_leaf_to_root().first()
        {
            return Err(bad("isolated reference source binding changed").into());
        }
        Ok(artifact)
    }
}
impl<'a> PreparedNative3dmReferenceExtrusion<'a> {
    /// Use only after the trusted host's independent local new-draft review.
    /// No destination path, live project handle or transferable authorization.
    pub fn materialize_new_isolated_extrusion_reference(
        self,
        scope: ArchiveLocalReferenceCopyScope,
        checkpoint_sha: impl Fn(&[u8]) -> R<[u8; 32]>,
    ) -> SR<MaterializedArchiveLocalReference<'a>> {
        match scope {
            ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference => {}
        }
        freeze_new_reference(Prepared::Extrusion(self), checkpoint_sha)
    }
}
impl<'a> PreparedNative3dmReferencePolygonExtrusion<'a> {
    /// An isolated new draft only, after an independent trusted local review.
    pub fn materialize_new_isolated_polygon_extrusion_reference(
        self,
        scope: ArchiveLocalReferenceCopyScope,
        checkpoint_sha: impl Fn(&[u8]) -> R<[u8; 32]>,
    ) -> SR<MaterializedArchiveLocalReference<'a>> {
        match scope {
            ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference => {}
        }
        freeze_new_reference(Prepared::PolygonExtrusion(self), checkpoint_sha)
    }
}
fn draft_entity_id(object: [u8; 16]) -> EntityIdV2 {
    let mut s = String::from("reference-");
    for b in object {
        write!(&mut s, "{b:02x}").expect("format into String");
    }
    EntityIdV2(s)
}
fn curve_entity(id: EntityIdV2, c: &NurbsCurve) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id,
        curve: Curve3D::NurbsCurve { curve: c.clone() },
    }
}
pub(super) struct PlannedReferenceEntity<'a> {
    pub(super) source: &'a Native3dmLocalReference,
    pub(super) source_sha256: [u8; 32],
    pub(super) source_unit: Native3dmReferenceLengthUnit,
    pub(super) source_object_id: [u8; 16],
    pub(super) source_layer: (i32, [u8; 16]),
    pub(super) source_domain: ArchiveLocalMaterializedDomain,
    pub(super) polygon_source: Option<ArchiveLocalPolygonExtrusionSource>,
    pub(super) carrier: ArchiveLocalReferenceCarrier,
    pub(super) coordinate_bound_m: f64,
    pub(super) entity: KernelEntityV2,
}

pub(super) fn plan_reference_entity<'a>(prepared: Prepared<'a>) -> SR<PlannedReferenceEntity<'a>> {
    use ArchiveLocalMaterializedDomain as Domain;
    use ArchiveLocalReferenceCarrier as Carrier;
    let mut polygon_source = None;
    let (
        source,
        source_sha256,
        source_unit,
        source_object_id,
        source_layer,
        source_domain,
        carrier,
        coordinate_bound_m,
        entity,
    ) = match &prepared {
        Prepared::Line(p) => (
            p.source(),
            p.source_sha256(),
            p.source_unit(),
            p.object_id(),
            p.layer(),
            Domain::Curve(p.source_domain()),
            Carrier::LineCurve,
            p.coordinate_absolute_error_bound_m(),
            curve_entity(draft_entity_id(p.object_id()), p.archive_local_curve()),
        ),
        Prepared::Polyline(p) => (
            p.source(),
            p.source_sha256(),
            p.source_unit(),
            p.object_id(),
            p.layer(),
            Domain::Curve(p.source_domain()),
            Carrier::PolylineCurve,
            p.coordinate_absolute_error_bound_m(),
            curve_entity(draft_entity_id(p.object_id()), p.archive_local_curve()),
        ),
        Prepared::Surface(p) => {
            let (u0, u1) = p.archive_local_surface().domain_u();
            let (v0, v1) = p.archive_local_surface().domain_v();
            let body = native_natural_sheet(
                BodyId(draft_entity_id(p.object_id()).0),
                p.archive_local_surface(),
            )?;
            if !matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Open)
                || body.faces.len() != 1
                || body.loops.len() != 1
                || body.edges.len() != 4
                || body.coedges.len() != 4
                || body.vertices.len() != 4
            {
                return Err(unsupported(
                    "reference surface did not certify as one complete natural open sheet",
                )
                .into());
            }
            (
                p.source(),
                p.source_sha256(),
                p.source_unit(),
                p.object_id(),
                p.layer(),
                Domain::Surface {
                    u: [u0, u1],
                    v: [v0, v1],
                },
                Carrier::PolynomialNurbsSurface,
                p.coordinate_absolute_error_bound_m(),
                KernelEntityV2::Body { body },
            )
        }
        Prepared::Extrusion(p) => {
            let raw = p.source_view();
            let proof = p.independence();
            let unit = match raw.unit_system {
                2 => Native3dmReferenceLengthUnit::Millimetres,
                4 => Native3dmReferenceLengthUnit::Metres,
                _ => return Err(unsupported("unverified prepared Extrusion units").into()),
            };
            if proof.object_id() != raw.object_id
                || proof.source_sha256() == [0; 32]
                || proof.layer_index() != raw.layer_index
                || proof.layer_chain_leaf_to_root().first() != Some(&raw.layer_id)
                || proof.unrepresented_settings() != raw.source_settings_unrepresented
            {
                return Err(bad("prepared Extrusion identity changed").into());
            }
            let profile_parameters: [f64; 5] = raw
                .profile_parameters
                .as_slice()
                .try_into()
                .map_err(|_| bad("prepared rectangular Extrusion profile parameter count"))?;
            let mut body = p.archive_local_body().clone();
            body.id = BodyId(draft_entity_id(raw.object_id).0);
            crate::brep::v2::validate::validate(&body, 1e-9)?;
            (
                p.source(),
                proof.source_sha256(),
                unit,
                raw.object_id,
                (raw.layer_index, raw.layer_id),
                Domain::ExtrusionSource {
                    profile_parameters,
                    path_domain: raw.path_domain,
                    path_fraction: raw.path_fraction,
                },
                Carrier::RectangularExtrusion,
                p.coordinate_absolute_error_bound_m(),
                KernelEntityV2::Body { body },
            )
        }
        Prepared::PolygonExtrusion(p) => {
            let raw = p.source_view();
            let proof = p.independence();
            let unit = match raw.unit_system {
                2 => Native3dmReferenceLengthUnit::Millimetres,
                4 => Native3dmReferenceLengthUnit::Metres,
                _ => return Err(unsupported("unverified prepared polygon Extrusion units").into()),
            };
            if proof.object_id() != raw.object_id
                || proof.source_sha256() == [0; 32]
                || proof.layer_index() != raw.layer_index
                || proof.layer_chain_leaf_to_root().first() != Some(&raw.layer_id)
                || proof.unrepresented_settings() != raw.source_settings_unrepresented
            {
                return Err(bad("prepared polygon Extrusion identity changed").into());
            }
            let n = raw
                .profile_points_xy
                .len()
                .checked_sub(1)
                .filter(|n| (6..=64).contains(n))
                .ok_or_else(|| bad("prepared polygon Extrusion profile count"))?;
            if raw.profile_parameters.len() != n + 1 {
                return Err(bad("prepared polygon source parameter count").into());
            }
            let mut body = p.archive_local_body().clone();
            body.id = BodyId(draft_entity_id(raw.object_id).0);
            if !matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
                || (body.vertices.len(), body.edges.len(), body.faces.len())
                    != (2 * n, 3 * n, n + 2)
            {
                return Err(bad("prepared polygon Extrusion topology changed").into());
            }
            crate::brep::v2::validate::validate(&body, 1e-9)?;
            polygon_source = Some(ArchiveLocalPolygonExtrusionSource {
                profile_parameters: raw.profile_parameters.clone(),
                path_domain: raw.path_domain,
                path_fraction: raw.path_fraction,
            });
            (
                p.source(),
                proof.source_sha256(),
                unit,
                raw.object_id,
                (raw.layer_index, raw.layer_id),
                Domain::OrthogonalPolygonExtrusionSource {
                    vertex_count: n,
                    path_domain: raw.path_domain,
                    path_fraction: raw.path_fraction,
                },
                Carrier::OrthogonalPolygonExtrusion,
                p.coordinate_absolute_error_bound_m(),
                KernelEntityV2::Body { body },
            )
        }
    };
    Ok(PlannedReferenceEntity {
        source,
        source_sha256,
        source_unit,
        source_object_id,
        source_layer,
        source_domain,
        polygon_source,
        carrier,
        coordinate_bound_m,
        entity,
    })
}

fn freeze_new_reference<'a>(
    prepared: Prepared<'a>,
    checkpoint_sha: impl Fn(&[u8]) -> R<[u8; 32]>,
) -> SR<MaterializedArchiveLocalReference<'a>> {
    let PlannedReferenceEntity {
        source,
        source_sha256,
        source_unit,
        source_object_id,
        source_layer,
        source_domain,
        polygon_source,
        carrier,
        coordinate_bound_m,
        entity,
    } = plan_reference_entity(prepared)?;
    let entity_id = entity.id();
    let mut draft = KernelSessionV2::new("isolated-3dm-reference")?;
    let reply = draft.import_entities_atomic_at(0, vec![entity.clone()])?;
    if reply.base_revision != 0 || reply.revision != 1 {
        return Err(bad("reference initial revision").into());
    }
    let checkpoint = draft.export_checkpoint_json()?;
    let checkpoint_sha256 = checkpoint_sha(checkpoint.as_bytes())?;
    let cold = KernelSessionV2::import_checkpoint_json("cold-isolated-3dm-reference", &checkpoint)?;
    let cold_bytes = cold.export_checkpoint_json()?;
    if checkpoint_sha256 == [0; 32]
        || cold.revision() != 1
        || cold.history_depths() != (1, 0)
        || cold.document_graph().is_some()
        || cold.entities().count() != 1
        || cold.entity(&entity_id) != Some(&entity)
        || cold_bytes.as_bytes() != checkpoint.as_bytes()
        || checkpoint_sha(cold_bytes.as_bytes())? != checkpoint_sha256
    {
        return Err(bad("isolated 3DM reference checkpoint failed exact cold verification").into());
    }
    Ok(MaterializedArchiveLocalReference {
        source,
        source_sha256,
        source_unit,
        source_object_id,
        source_layer,
        source_domain,
        polygon_source,
        carrier,
        coordinate_bound_m,
        entity_id,
        checkpoint,
        checkpoint_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::KernelCommandV2,
        session::session_batch_types::{BatchTargetV2, BatchTransformV2},
    };

    fn local_sha(bytes: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        // Opt-in independent test only. Production must call the trusted Rust host.
        let mut p = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(bytes).unwrap();
        let o = p.wait_with_output().unwrap();
        assert!(o.status.success());
        let s = std::str::from_utf8(&o.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        Ok(std::array::from_fn(|i| {
            u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()
        }))
    }
    fn edit_and_verify(artifact: &MaterializedArchiveLocalReference<'_>) {
        let mut c =
            KernelSessionV2::import_checkpoint_json("cold-edit", artifact.checkpoint()).unwrap();
        let id = artifact.entity_id().clone();
        let before = c.entity(&id).unwrap().clone();
        let origin = Vec3::new(0., 0., 0.);
        let mut old = KernelSessionV2::new("unrelated-project").unwrap();
        old.import_entities_atomic_at(
            0,
            vec![KernelEntityV2::Point {
                id: EntityIdV2("kept-point".to_owned()),
                point: origin,
            }],
        )
        .unwrap();
        let old_bytes = old.export_checkpoint_json().unwrap();
        let rotate = artifact.source_unit() == Native3dmReferenceLengthUnit::Millimetres;
        let transform = if rotate {
            BatchTransformV2::Rotate {
                world_pivot: origin,
                world_axis: Vec3::new(0., 0., 1.),
                quarter_turns: 1,
            }
        } else {
            BatchTransformV2::Move {
                world_displacement: Vec3::new(0., 0., 2.),
            }
        };
        assert!(c
            .execute_at(
                0,
                KernelCommandV2::TransformBatch {
                    targets: vec![BatchTargetV2::Entity { id: id.clone() }],
                    transform: transform.clone()
                }
            )
            .is_err());
        assert_eq!(c.revision(), 1);
        c.execute_at(
            1,
            KernelCommandV2::TransformBatch {
                targets: vec![BatchTargetV2::Entity { id: id.clone() }],
                transform,
            },
        )
        .unwrap();
        let moved = c.entity(&id).unwrap().clone();
        assert_ne!(before, moved);
        match (&before, &moved) {
            (
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve: a },
                    ..
                },
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve: b },
                    ..
                },
            ) => {
                assert_eq!(a.knots, b.knots);
                assert_eq!(a.degree, b.degree);
                assert_eq!(a.closed, b.closed);
                assert_eq!(a.control_points.len(), b.control_points.len());
                for (p, q) in a.control_points.iter().zip(&b.control_points) {
                    assert_eq!(p.weight, q.weight);
                    if rotate {
                        assert_eq!(q.pos, Vec3::new(-p.pos.y, p.pos.x, p.pos.z));
                    } else {
                        assert!(
                            (p.pos.x - q.pos.x).abs() < 1e-12
                                && (p.pos.y - q.pos.y).abs() < 1e-12
                                && (q.pos.z - p.pos.z - 2.).abs() < 1e-12
                        );
                    }
                }
            }
            (KernelEntityV2::Body { body: a }, KernelEntityV2::Body { body: b }) => {
                let p = a.placement.world_point(origin).unwrap();
                let q = b.placement.world_point(origin).unwrap();
                if rotate {
                    assert_eq!(q, Vec3::new(-p.y, p.x, p.z));
                    let x = Vec3::new(1., 0., 0.);
                    let local = a.placement.world_point(x).unwrap();
                    assert_eq!(
                        b.placement.world_point(x).unwrap(),
                        Vec3::new(-local.y, local.x, local.z)
                    );
                } else {
                    assert!(
                        (p.x - q.x).abs() < 1e-12
                            && (p.y - q.y).abs() < 1e-12
                            && (q.z - p.z - 2.).abs() < 1e-12
                    );
                }
                let mut expected = a.clone();
                expected.placement = b.placement;
                assert_eq!(&expected, b);
            }
            _ => panic!("native edit altered reference carrier"),
        }
        c.execute_at(2, KernelCommandV2::Undo {}).unwrap();
        assert_eq!(c.entity(&id), Some(&before));
        c.execute_at(3, KernelCommandV2::Redo {}).unwrap();
        assert_eq!(c.entity(&id), Some(&moved));
        assert_eq!(c.revision(), 4);
        let bytes = c.export_checkpoint_json().unwrap();
        let again = KernelSessionV2::import_checkpoint_json("cold-redo", &bytes).unwrap();
        assert_eq!(again.export_checkpoint_json().unwrap(), bytes);
        assert_eq!(again.entity(&id), Some(&moved));
        assert_eq!(old.export_checkpoint_json().unwrap(), old_bytes);
        assert_eq!(
            local_sha(artifact.checkpoint().as_bytes()).unwrap(),
            artifact.checkpoint_sha256()
        );
    }

    #[test]
    #[ignore = "requires independent public V7/V8 m/mm fixtures and sha256sum"]
    fn independently_authored_v7_v8_reference_selection_materializes_and_edits_isolated_checkpoint()
    {
        let line_dir =
            std::path::PathBuf::from(std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").unwrap());
        let four_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR").unwrap(),
        );
        let closed_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_CLOSED_POLYLINE_DIR").unwrap(),
        );
        for v in [7, 8] {
            for (path, carrier) in [
                (
                    line_dir.join(format!("v{v}-attributes.3dm")),
                    ArchiveLocalReferenceCarrier::LineCurve,
                ),
                (
                    four_dir.join(format!("PolylineCurve-v{v}-attributes.3dm")),
                    ArchiveLocalReferenceCarrier::PolylineCurve,
                ),
                (
                    closed_dir.join(format!("closed-v{v}.3dm")),
                    ArchiveLocalReferenceCarrier::PolylineCurve,
                ),
                (
                    four_dir.join(format!("NurbsSurface-v{v}-attributes.3dm")),
                    ArchiveLocalReferenceCarrier::PolynomialNurbsSurface,
                ),
            ] {
                let bytes = std::fs::read(path).unwrap();
                let sha = local_sha(&bytes).unwrap();
                let file = open_native_3dm_local_reference(bytes.clone()).unwrap();
                let (owner, _) = file
                    .standard_text_owner_counts()
                    .find(|(o, _)| o.kind != Native3dmUserStringOwner::Layer)
                    .unwrap();
                let raw = file.peek_archive_local_geometry(owner.id).unwrap();
                let unit = match raw.unit_system {
                    2 => Native3dmReferenceLengthUnit::Millimetres,
                    4 => Native3dmReferenceLengthUnit::Metres,
                    _ => panic!("unsupported fixture unit"),
                };
                let layer = file.layer_ids[&raw.layer_index];
                let req = ArchiveLocalIndependentSelectionRequest {
                    object_id: owner.id,
                    expected_layer_id: layer,
                    expected_source_sha256: sha,
                    expected_unit: unit,
                };
                let proof = file
                    .verify_archive_local_selection_independence(&req, local_sha)
                    .unwrap();
                let artifact = proof
                    .materialize_new_isolated_reference(
                        ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference,
                        carrier,
                        local_sha,
                    )
                    .unwrap();
                assert_eq!(artifact.source_sha256(), sha);
                assert_eq!(artifact.source_object_id(), owner.id);
                assert_eq!(artifact.source_layer().1, layer);
                assert_eq!(artifact.source_unit(), unit);
                assert_eq!(artifact.carrier(), carrier);
                assert!(artifact
                    .source()
                    .table_coverage()
                    .focus_tables
                    .iter()
                    .any(|t| t.type_code == 0x10000015
                        && t.records
                            .iter()
                            .any(|r| r.coverage == Native3dmRecordCoverage::Unrepresented)));
                edit_and_verify(&artifact);
                drop(artifact);
                assert!(file.into_original_archive() == bytes);
                assert!(prepare_native_3dm_document(&bytes).is_err());
            }
        }
    }

    // Returns only a behavioral boolean. No private geometry values or IDs
    // can be formatted as an assertion failure by the local audit below.
    fn local_edit_undo_redo_check(artifact: &MaterializedArchiveLocalReference<'_>) -> bool {
        let Ok(mut c) =
            KernelSessionV2::import_checkpoint_json("local-edit-audit", artifact.checkpoint())
        else {
            return false;
        };
        let id = artifact.entity_id().clone();
        let Some(before) = c.entity(&id).cloned() else {
            return false;
        };
        let move_cmd = KernelCommandV2::TransformBatch {
            targets: vec![BatchTargetV2::Entity { id: id.clone() }],
            transform: BatchTransformV2::Rotate {
                world_pivot: Vec3::new(0., 0., 0.),
                world_axis: Vec3::new(0., 0., 1.),
                quarter_turns: 1,
            },
        };
        if c.execute_at(1, move_cmd).is_err() {
            return false;
        }
        let Some(moved) = c.entity(&id).cloned() else {
            return false;
        };
        if moved == before {
            return false;
        }
        let rotated = match (&before, &moved) {
            (
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve: a },
                    ..
                },
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { curve: b },
                    ..
                },
            ) => {
                a.degree == b.degree
                    && a.knots == b.knots
                    && a.closed == b.closed
                    && a.control_points.len() == b.control_points.len()
                    && a.control_points
                        .iter()
                        .zip(&b.control_points)
                        .all(|(p, q)| {
                            p.weight == q.weight && q.pos == Vec3::new(-p.pos.y, p.pos.x, p.pos.z)
                        })
            }
            (KernelEntityV2::Body { body: a }, KernelEntityV2::Body { body: b }) => {
                let mut equivalent = a.clone();
                equivalent.placement = b.placement;
                equivalent == *b
                    && [
                        Vec3::new(0., 0., 0.),
                        Vec3::new(1., 0., 0.),
                        Vec3::new(0., 1., 0.),
                    ]
                    .into_iter()
                    .all(|v| {
                        match (a.placement.world_point(v), b.placement.world_point(v)) {
                            (Ok(p), Ok(q)) => q == Vec3::new(-p.y, p.x, p.z),
                            _ => false,
                        }
                    })
            }
            _ => false,
        };
        if !rotated
            || c.execute_at(2, KernelCommandV2::Undo {}).is_err()
            || c.entity(&id) != Some(&before)
            || c.execute_at(3, KernelCommandV2::Redo {}).is_err()
            || c.entity(&id) != Some(&moved)
            || c.revision() != 4
        {
            return false;
        }
        let Ok(cp) = c.export_checkpoint_json() else {
            return false;
        };
        let Ok(cold) = KernelSessionV2::import_checkpoint_json("local-audit-redo", &cp) else {
            return false;
        };
        cold.entity(&id) == Some(&moved)
            && cold.export_checkpoint_json().is_ok_and(|b| b == cp)
            && local_sha(artifact.checkpoint().as_bytes())
                .is_ok_and(|sha| sha == artifact.checkpoint_sha256())
    }

    #[test]
    #[ignore = "explicit local reference fixture audit only; aggregate counts, no project or file writes"]
    fn local_archive_reference_isolated_materialization_audit() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_LOCAL_REFERENCE_PREPARE_FIXTURE_DIR").unwrap(),
        );
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "3dm"))
            .collect();
        paths.sort();
        assert!((1..=8).contains(&paths.len()));
        for (index, path) in paths.iter().enumerate() {
            let bytes = std::fs::read(path).unwrap();
            let sha = local_sha(&bytes).unwrap();
            let file = open_native_3dm_local_reference(bytes.clone()).unwrap();
            let owners: Vec<_> = file
                .standard_text_owner_counts()
                .filter(|(o, _)| o.kind == Native3dmUserStringOwner::ObjectAttributes)
                .collect();
            assert!((1..=256).contains(&owners.len()));
            assert!(bytes
                .len()
                .checked_mul(owners.len())
                .is_some_and(|n| n <= 256 * 1024 * 1024));
            let mut view_refused = 0usize;
            let mut independent_refused = 0usize;
            let mut materialize_refused = 0usize;
            let mut created = 0usize;
            let mut edited = 0usize;
            let mut counts = std::collections::BTreeMap::<&str, usize>::new();
            for (owner, _) in &owners {
                let Ok(raw) = file.peek_archive_local_geometry(owner.id) else {
                    view_refused += 1;
                    continue;
                };
                let unit = match raw.unit_system {
                    2 => Native3dmReferenceLengthUnit::Millimetres,
                    4 => Native3dmReferenceLengthUnit::Metres,
                    _ => {
                        independent_refused += 1;
                        continue;
                    }
                };
                let (carrier, category) = match raw.geometry {
                    ArchiveLocal3dmGeometry::Line { .. } => {
                        (ArchiveLocalReferenceCarrier::LineCurve, "line")
                    }
                    ArchiveLocal3dmGeometry::Polyline { closed: false, .. } => {
                        (ArchiveLocalReferenceCarrier::PolylineCurve, "open_polyline")
                    }
                    ArchiveLocal3dmGeometry::Polyline { closed: true, .. } => (
                        ArchiveLocalReferenceCarrier::PolylineCurve,
                        "closed_polyline",
                    ),
                    ArchiveLocal3dmGeometry::NurbsSurface { .. } => (
                        ArchiveLocalReferenceCarrier::PolynomialNurbsSurface,
                        "surface",
                    ),
                };
                let Some(&layer) = file.layer_ids.get(&raw.layer_index) else {
                    independent_refused += 1;
                    continue;
                };
                let req = ArchiveLocalIndependentSelectionRequest {
                    object_id: owner.id,
                    expected_layer_id: layer,
                    expected_source_sha256: sha,
                    expected_unit: unit,
                };
                let Ok(proof) = file.verify_archive_local_selection_independence(&req, local_sha)
                else {
                    independent_refused += 1;
                    continue;
                };
                let Ok(artifact) = proof.materialize_new_isolated_reference(
                    ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference,
                    carrier,
                    local_sha,
                ) else {
                    materialize_refused += 1;
                    continue;
                };
                assert!(
                    artifact.source_sha256() == sha
                        && artifact.source_object_id() == owner.id
                        && artifact.source_layer().1 == layer,
                    "source binding mismatch"
                );
                created += 1;
                *counts.entry(category).or_default() += 1;
                if local_edit_undo_redo_check(&artifact) {
                    edited += 1;
                }
            }
            assert_eq!(
                view_refused + independent_refused + materialize_refused + created,
                owners.len()
            );
            assert!(
                file.into_original_archive() == bytes,
                "source bytes changed"
            );
            assert!(
                local_sha(&std::fs::read(path).unwrap()).unwrap() == sha,
                "source changed on disk"
            );
            // Eligibility can legitimately reject all records. Do not treat
            // a vacuous zero as success: the aggregate is the actual result.
            println!("sample {} observed={} native_created={} editable_cold_undo_redo={} view_refused={} independent_refused={} materialize_refused={} native_classes={:?} isolated_only=true project_write=false",index+1,owners.len(),created,edited,view_refused,independent_refused,materialize_refused,counts);
        }
    }
}
