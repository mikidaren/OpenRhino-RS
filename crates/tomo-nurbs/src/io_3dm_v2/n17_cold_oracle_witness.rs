//! Copy as a test-only sibling of the N17 role_group/materialize modules.
//! The integration test supplies the public fixture-generated artifacts.
//! No production mode, shell command, live session or destination path.
use super::*;
use crate::brep::v2::{
    boolean::classify::{CertifiedSolid, PointLocation},
    measure, validate, BrepBodyV2, Orientation, ShellKind,
};
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct ExtrusionOracle {
    schema: String,
    archives: Vec<OracleArchive>,
}

#[derive(Deserialize)]
pub(super) struct OracleArchive {
    pub(super) version: u32,
    pub(super) source_sha256: String,
    source_bytes: usize,
    pub(super) cases: Vec<OracleCase>,
}

#[derive(Deserialize)]
pub(super) struct OracleCase {
    ordinal: usize,
    pub(super) source_object_uuid_archive_order: String,
    source_layer_uuid_archive_order: String,
    source_layer_index: i32,
    pub(super) role: String,
    pub(super) layer_name: String,
    unit_system: u32,
    start_frame_archive: Frame,
    end_frame_archive: Frame,
    path_curve_domain: [f64; 2],
    source_profiles: Vec<SourceProfile>,
    corners_m: Vec<[f64; 3]>,
    aabb_m: Bounds,
    outward_caps: Caps,
    centroid_m: [f64; 3],
    analytic_volume_m3: f64,
    expected_locations: Vec<Probe>,
}

#[derive(Deserialize)]
struct Frame {
    x: [f64; 3],
    y: [f64; 3],
    z: [f64; 3],
    origin: [f64; 3],
}
#[derive(Deserialize)]
struct SourceProfile {
    profile_curve_domain: [f64; 2],
    profile_nurbs_knots: Vec<f64>,
    points_archive: Vec<[f64; 3]>,
}
#[derive(Deserialize)]
struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}
#[derive(Deserialize)]
struct Caps {
    start: [f64; 3],
    end: [f64; 3],
}
#[derive(Deserialize)]
struct Probe {
    kind: String,
    point_m: [f64; 3],
    expect: String,
}

impl ExtrusionOracle {
    pub(super) fn archive(bytes: &[u8], version: u32) -> OracleArchive {
        let d: Self = serde_json::from_slice(bytes).expect("public independent oracle JSON");
        assert_eq!(d.schema, "tomo3d.public-n17-extrusion-oracle/1");
        d.archives
            .into_iter()
            .find(|a| a.version == version)
            .expect("public V7/V8 oracle")
    }
}
pub(super) fn hex<const N: usize>(s: &str) -> [u8; N] {
    assert_eq!(s.len(), 2 * N);
    std::array::from_fn(|i| {
        u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("public oracle source pin")
    })
}
fn v(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}
fn approx(p: Vec3, q: Vec3, epsilon: f64) {
    assert!(
        p.distance(q) <= epsilon,
        "public oracle point/frame mismatch: {p:?} != {q:?}"
    );
}

fn check_bindings(
    source: &Native3dmLocalReference,
    source_bytes: &[u8],
    source_sha: [u8; 32],
    oracle: &OracleArchive,
) {
    assert_eq!(source.archive_version(), oracle.version * 10);
    assert_eq!(source_bytes.len(), oracle.source_bytes);
    assert_eq!(source_sha, hex(&oracle.source_sha256));
    assert_eq!(oracle.cases.len(), 24);
}

fn check_source_and_body(source: &Native3dmLocalReference, c: &OracleCase, body: &BrepBodyV2) {
    const POS_EPS: f64 = 2e-12;
    let oid = hex(&c.source_object_uuid_archive_order);
    let raw = source
        .peek_archive_local_extrusion(oid)
        .expect("true source Extrusion view");
    assert_eq!(raw.object_id, oid);
    assert_eq!(raw.layer_index, c.source_layer_index);
    assert_eq!(raw.layer_id, hex(&c.source_layer_uuid_archive_order));
    assert_eq!(raw.unit_system, c.unit_system);
    assert_eq!(
        raw.path_line_endpoints,
        [c.start_frame_archive.origin, c.end_frame_archive.origin]
    );
    assert_eq!(raw.path_fraction, [0., 1.]);
    assert!(!raw.transposed);
    assert!(raw.capped_start && raw.capped_end);
    assert_eq!(raw.up, c.start_frame_archive.y);
    assert_eq!(raw.path_domain, c.path_curve_domain);
    assert_eq!(c.source_profiles.len(), 2);
    for s in &c.source_profiles {
        assert_eq!(raw.profile_parameters, s.profile_nurbs_knots);
        assert_eq!(
            [
                raw.profile_parameters[0],
                *raw.profile_parameters.last().unwrap()
            ],
            s.profile_curve_domain
        );
        assert_eq!(raw.profile_points_xy.len(), s.points_archive.len());
    }

    let frame = body.placement.frame();
    // Use the independent Rhino path-to-profile transform prediction rather
    // than deriving signed axes or a midpoint from the result body.
    approx(
        frame.origin,
        v(c.start_frame_archive.origin) * 0.001,
        POS_EPS,
    );
    assert_eq!(frame.x_axis, v(c.start_frame_archive.x));
    assert_eq!(frame.y_axis, v(c.start_frame_archive.y));
    assert_eq!(frame.normal, v(c.start_frame_archive.z));
    assert_eq!(frame.x_axis.cross(frame.y_axis), frame.normal);
    assert_eq!(body.shells.len(), 1);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        (
            body.vertices.len(),
            body.edges.len(),
            body.faces.len(),
            body.coedges.len()
        ),
        (8, 12, 6, 24)
    );
    validate::validate(body, 1e-9).expect("cold native closed BRep invalid");

    let corners: Vec<_> = body
        .vertices
        .iter()
        .map(|q| body.placement.world_point(q.position).unwrap())
        .collect();
    let native_set: BTreeSet<_> = c
        .corners_m
        .iter()
        .map(|&expected| {
            let hits: Vec<_> = corners
                .iter()
                .enumerate()
                .filter(|(_, q)| q.distance(v(expected)) <= POS_EPS)
                .collect();
            assert_eq!(hits.len(), 1, "source-to-native vertex bijection");
            hits[0].0
        })
        .collect();
    assert_eq!(native_set.len(), 8, "native-to-source vertex bijection");
    let props = measure::measure(body).expect("native cold mass properties");
    approx(props.bounds.min, v(c.aabb_m.min), POS_EPS);
    approx(props.bounds.max, v(c.aabb_m.max), POS_EPS);
    approx(props.centroid, v(c.centroid_m), POS_EPS);
    assert!(
        (props.volume - c.analytic_volume_m3).abs() <= 1e-18 + 1e-9 * c.analytic_volume_m3,
        "analytic volume disagreement"
    );

    let mut caps = [false; 2];
    for face in &body.faces {
        let Surface3D::Plane { frame: plane } = &face.surface else {
            panic!("nonnative planar cap or side")
        };
        let normal = body.placement.world_vector(plane.normal).unwrap()
            * if face.orientation == Orientation::Forward {
                1.
            } else {
                -1.
            };
        if normal.dot(frame.normal).abs() < 0.999999999 {
            continue;
        }
        let i = usize::from(normal.dot(frame.normal) > 0.);
        assert!(!caps[i], "duplicate cap face");
        caps[i] = true;
        let p = body.placement.world_point(plane.origin).unwrap();
        let (expected_normal, cap_origin) = if i == 0 {
            (c.outward_caps.start, c.start_frame_archive.origin)
        } else {
            (c.outward_caps.end, c.end_frame_archive.origin)
        };
        approx(normal, v(expected_normal), 1e-12);
        assert!(
            (p - v(cap_origin) * 0.001).dot(frame.normal).abs() <= POS_EPS,
            "cap plane location differs"
        );
    }
    assert_eq!(caps, [true, true]);
    // Absolute-coordinate probes intentionally asymmetric along X/Y/Z and
    // both caps. Do not classify probes generated from the prepared body.
    let solid = CertifiedSolid::from_body(body, 1e-9).expect("native material classifier");
    for probe in &c.expected_locations {
        let want = match probe.expect.as_str() {
            "inside" => PointLocation::Inside,
            "outside" => PointLocation::Outside,
            "boundary" => PointLocation::Boundary,
            _ => panic!("invalid independent oracle label"),
        };
        assert_eq!(
            solid
                .classify_world(v(probe.point_m))
                .expect("native world material probe"),
            want,
            "public version/ordinal probe {} {}",
            c.ordinal,
            probe.kind
        );
    }
}

pub(super) fn assert_n17_cold_single(
    artifact: &MaterializedArchiveLocalReference<'_>,
    source_bytes: &[u8],
    oracle: &OracleArchive,
    hash: impl Fn(&[u8]) -> [u8; 32],
) {
    check_bindings(
        artifact.source(),
        source_bytes,
        artifact.source_sha256(),
        oracle,
    );
    let case = oracle
        .cases
        .iter()
        .find(|c| hex::<16>(&c.source_object_uuid_archive_order) == artifact.source_object_id())
        .unwrap();
    assert_eq!(
        artifact.source_layer(),
        (
            case.source_layer_index,
            hex(&case.source_layer_uuid_archive_order)
        )
    );
    assert_eq!(hash(source_bytes), artifact.source_sha256());
    assert_eq!(
        hash(artifact.checkpoint().as_bytes()),
        artifact.checkpoint_sha256()
    );
    let cold = KernelSessionV2::import_checkpoint_json(
        "n17-single-independent-cold",
        artifact.checkpoint(),
    )
    .unwrap();
    assert_eq!(cold.revision(), 1);
    assert_eq!(cold.history_depths(), (1, 0));
    assert!(cold.document_graph().is_none());
    assert_eq!(cold.entities().count(), 1);
    assert_eq!(
        cold.export_checkpoint_json().unwrap().as_bytes(),
        artifact.checkpoint().as_bytes()
    );
    let body = cold
        .entity(artifact.entity_id())
        .and_then(KernelEntityV2::body)
        .expect("cold single native solid");
    check_source_and_body(artifact.source(), case, body);
}

pub(super) fn assert_n17_cold_role_group(
    artifact: &MaterializedArchiveRoleDraft<'_>,
    source_bytes: &[u8],
    oracle: &OracleArchive,
    hash: impl Fn(&[u8]) -> [u8; 32],
) {
    check_bindings(
        artifact.source(),
        source_bytes,
        artifact.source_sha256(),
        oracle,
    );
    assert_eq!(hash(source_bytes), artifact.source_sha256());
    assert_eq!(
        hash(artifact.checkpoint().as_bytes()),
        artifact.checkpoint_sha256()
    );
    let cold = KernelSessionV2::import_checkpoint_json(
        "n17-group-independent-cold",
        artifact.checkpoint(),
    )
    .unwrap();
    assert_eq!(cold.revision(), 1);
    assert_eq!(cold.history_depths(), (1, 0));
    assert_eq!(cold.entities().count(), 24);
    assert_eq!(
        cold.export_checkpoint_json().unwrap().as_bytes(),
        artifact.checkpoint().as_bytes()
    );
    let graph = cold
        .document_graph()
        .expect("isolated explicit role document");
    assert!(
        graph.definitions.is_empty() && graph.instances.is_empty() && graph.materials.is_empty()
    );
    assert!(!graph.source_omissions.is_empty()); // Never interpreted whole archive.
    assert_eq!(graph.groups.len(), 2);
    assert_eq!(graph.objects.len(), 24);
    assert_eq!(artifact.rows().len(), 2);
    let mut source_ids = BTreeSet::new();
    let mut native_ids = BTreeSet::new();
    for row in artifact.rows() {
        let expected: BTreeMap<_, _> = oracle
            .cases
            .iter()
            .filter(|c| c.role == row.role)
            .map(|c| (hex::<16>(&c.source_object_uuid_archive_order), c))
            .collect();
        assert_eq!(expected.len(), 12);
        assert_eq!(row.included.len(), 12);
        assert!(row.explicitly_excluded.is_empty());
        let group = graph
            .groups
            .iter()
            .find(|g| g.id == row.derived_group)
            .expect("named native group");
        assert_eq!(
            group.members.iter().collect::<BTreeSet<_>>(),
            row.included
                .iter()
                .map(|r| &r.derived_object)
                .collect::<BTreeSet<_>>()
        );
        assert_eq!(group.members.len(), 12);
        for member in &row.included {
            let case = expected
                .get(&member.source_object)
                .expect("known exact role+source member");
            assert!(source_ids.insert(member.source_object));
            assert!(native_ids.insert(member.entity_id.clone()));
            assert_eq!(row.source_layer, hex(&case.source_layer_uuid_archive_order));
            assert_eq!(member.source_layer, row.source_layer);
            let obj = graph
                .objects
                .iter()
                .find(|o| o.id == member.derived_object)
                .unwrap();
            assert_eq!(obj.layer, row.derived_layer);
            assert!(obj.material.is_none());
            assert!(
                matches!(obj.owner, DocumentOwnerV2::Model)
                    && obj.mode == DocumentObjectModeV2::Normal
            );
            assert!(
                matches!(&obj.geometry,DocumentGeometryV2::SessionEntity{id} if id==&member.entity_id)
            );
            let body = cold
                .entity(&member.entity_id)
                .and_then(KernelEntityV2::body)
                .expect("cold group native solid");
            check_source_and_body(artifact.source(), case, body);
        }
    }
    assert_eq!(source_ids.len(), 24);
    assert_eq!(native_ids.len(), 24);
}

fn actual_sha(bytes: &[u8]) -> [u8; 32] {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut p = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("independent shasum");
    p.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success());
    hex(std::str::from_utf8(&out.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap())
}
#[test]
#[ignore = "requires independently authored role-bearing V7/V8 cardinal Extrusion archives and local sha256sum"]
fn independent_rectangular_extrusion_single_and_explicit_group_cold_oracle() {
    use crate::brep::v2::{
        command::KernelCommandV2,
        session::session_batch_types::{BatchTargetV2, BatchTransformV2},
    };
    let dir =
        std::path::PathBuf::from(std::env::var_os("TOMO3D_N17_PUBLIC_ROLE_ORACLE_DIR").unwrap());
    let oracle_bytes = std::fs::read(dir.join("independent-oracle.json")).unwrap();
    assert_eq!(
        actual_sha(&oracle_bytes),
        hex("e059817cd9bc76ac4a32bfa6de0012852f2a74fd04b22ab934a4fd434c4e795e")
    );
    let digest = |b: &[u8]| Ok(actual_sha(b));
    for version in [7, 8] {
        let source_bytes =
            std::fs::read(dir.join(format!("role-cardinal24-v{version}.3dm"))).unwrap();
        let sha = actual_sha(&source_bytes);
        assert_eq!(
            sha,
            hex(if version == 7 {
                "c7ef07354d44c3fe13d31b06595d70d0535e8bfbb546db7c849c96d7c99449a7"
            } else {
                "b98b576ab078ddb482260b90db893ffe6e0f5a21ecd720bf25644c62080f955d"
            })
        );
        let file = open_native_3dm_local_reference(source_bytes.clone()).unwrap();
        let oracle = ExtrusionOracle::archive(&oracle_bytes, version);
        let mut roles: BTreeMap<&str, (&str, Vec<[u8; 16]>)> = BTreeMap::new();
        for case in &oracle.cases {
            let oid = hex::<16>(&case.source_object_uuid_archive_order);
            let leaf = hex::<16>(&case.source_layer_uuid_archive_order);
            let raw = file.peek_archive_local_extrusion(oid).unwrap();
            let req = ArchiveLocalIndependentSelectionRequest {
                object_id: oid,
                expected_layer_id: leaf,
                expected_unit: Native3dmReferenceLengthUnit::Millimetres,
                expected_source_sha256: sha,
            };
            let prepared = file
                .prepare_archive_local_reference_extrusion(&req, digest)
                .unwrap();
            let mut exact = prepared.archive_local_body().clone();
            let r = prepared
                .materialize_new_isolated_extrusion_reference(
                    ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference,
                    digest,
                )
                .unwrap();
            exact.id = crate::brep::v2::BodyId(r.entity_id().0.clone());
            assert_eq!(
                r.carrier(),
                ArchiveLocalReferenceCarrier::RectangularExtrusion
            );
            assert_eq!(
                r.source_domain(),
                ArchiveLocalMaterializedDomain::ExtrusionSource {
                    profile_parameters: raw.profile_parameters.as_slice().try_into().unwrap(),
                    path_domain: raw.path_domain,
                    path_fraction: raw.path_fraction
                }
            );
            let mut cold =
                KernelSessionV2::import_checkpoint_json("n17-edit", r.checkpoint()).unwrap();
            assert_eq!(
                cold.entity(r.entity_id()),
                Some(&KernelEntityV2::Body {
                    body: exact.clone()
                })
            );
            assert_n17_cold_single(&r, &source_bytes, &oracle, actual_sha);
            let move_cmd = KernelCommandV2::TransformBatch {
                targets: vec![BatchTargetV2::Entity {
                    id: r.entity_id().clone(),
                }],
                transform: BatchTransformV2::Rotate {
                    world_pivot: Vec3::new(0., 0., 0.),
                    world_axis: Vec3::new(0., 0., 1.),
                    quarter_turns: 1,
                },
            };
            assert!(cold.execute_at(0, move_cmd.clone()).is_err());
            cold.execute_at(1, move_cmd).unwrap();
            let rotated = cold.entity(r.entity_id()).unwrap().body().unwrap().clone();
            let mut expected = exact.clone();
            expected.placement = rotated.placement;
            assert_eq!(expected, rotated);
            let p = exact.placement.frame().origin;
            let q = rotated.placement.frame().origin;
            assert_eq!(q, Vec3::new(-p.y, p.x, p.z));
            assert!(
                (measure::measure(&exact).unwrap().volume
                    - measure::measure(&rotated).unwrap().volume)
                    .abs()
                    <= 1e-18
            );
            cold.execute_at(2, KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.entity(r.entity_id()).unwrap().body(), Some(&exact));
            cold.execute_at(3, KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.entity(r.entity_id()).unwrap().body(), Some(&rotated));
            let after = cold.export_checkpoint_json().unwrap();
            let again = KernelSessionV2::import_checkpoint_json("n17-redo-cold", &after).unwrap();
            assert_eq!(again.export_checkpoint_json().unwrap(), after);
            let e = roles
                .entry(&case.role)
                .or_insert((&case.layer_name, vec![]));
            assert_eq!(e.0, case.layer_name);
            e.1.push(oid);
        }
        assert_eq!(roles.len(), 2);
        let claims: Vec<_> = roles
            .iter()
            .map(|(role, (layer, _))| ArchiveRoleLayerClaim {
                role,
                exact_layer_name: layer,
            })
            .collect();
        let picks: Vec<_> = roles
            .iter()
            .map(|(role, (_, ids))| RoleGroupPick {
                role,
                all_members: ids,
                members: RoleMembers::Entire,
            })
            .collect();
        let approved: Vec<_> = roles
            .values()
            .flat_map(|(_, ids)| ids.iter().copied())
            .collect();
        let evidence = file
            .bind_archive_local_role_layers(&claims, sha, digest)
            .unwrap();
        let req = ArchiveRoleDraftRequest {
            expected_source_sha256: sha,
            expected_unit: Native3dmReferenceLengthUnit::Millimetres,
            draft_nonce: [version as u8; 16],
            roles: &picks,
        };
        assert!(prepare_archive_role_draft(&evidence, &req, digest).is_err());
        assert!(prepare_archive_role_draft_with_approved_extrusions(
            &evidence,
            &req,
            &approved[..23],
            digest
        )
        .is_err());
        let mut bad = approved.clone();
        bad.push([1; 16]);
        assert!(
            prepare_archive_role_draft_with_approved_extrusions(&evidence, &req, &bad, digest)
                .is_err()
        );
        let prepared =
            prepare_archive_role_draft_with_approved_extrusions(&evidence, &req, &approved, digest)
                .unwrap();
        let artifact = prepared.freeze_after_local_review(digest).unwrap();
        assert_n17_cold_role_group(&artifact, &source_bytes, &oracle, actual_sha);
        let mut c =
            KernelSessionV2::import_checkpoint_json("n17-group-undo", artifact.checkpoint())
                .unwrap();
        let graph = c.document_graph().unwrap().clone();
        c.execute_at(1, KernelCommandV2::Undo {}).unwrap();
        assert!(c.document_graph().is_none());
        assert_eq!(c.entities().count(), 0);
        c.execute_at(2, KernelCommandV2::Redo {}).unwrap();
        assert_eq!(c.document_graph(), Some(&graph));
        assert_eq!(c.entities().count(), 24);
        assert_eq!(
            actual_sha(
                &std::fs::read(dir.join(format!("role-cardinal24-v{version}.3dm"))).unwrap()
            ),
            sha
        );
    }
}
