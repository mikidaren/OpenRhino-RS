//! Public independently authored mixed source/control oracle only, no provider/project.
use super::*;
use crate::brep::v2::{command::KernelCommandV2, measure, validate, BodyId, BrepBodyV2, ShellKind};
use serde_json::Value;
fn hash(b: &[u8]) -> R<[u8; 32]> {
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
    let s = std::str::from_utf8(&o.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    Ok(hex(s))
}
fn hex<const N: usize>(s: &str) -> [u8; N] {
    assert_eq!(s.len(), N * 2);
    std::array::from_fn(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
}
fn point(v: &Value) -> Vec3 {
    let a = v.as_array().unwrap();
    Vec3::new(
        a[0].as_f64().unwrap(),
        a[1].as_f64().unwrap(),
        a[2].as_f64().unwrap(),
    )
}
fn expected_profile(v: &Value) -> ExactExtrusionProfile {
    match v["observed_profile_family"].as_str().unwrap() {
        "rectangle" => ExactExtrusionProfile::Rectangular,
        "simple_concave_orthogonal_polygon" => ExactExtrusionProfile::OrthogonalPolygon,
        _ => panic!("unknown public source oracle family"),
    }
}
fn actual_cap_class(body: &BrepBodyV2, world: Vec3) -> &'static str {
    let f = body.placement.frame();
    let d = world - f.origin;
    let q = [d.dot(f.x_axis), d.dot(f.y_axis), d.dot(f.normal)];
    const EPS: f64 = 1e-9;
    let max = body
        .vertices
        .iter()
        .map(|v| v.position.z)
        .fold(f64::NEG_INFINITY, f64::max);
    if q[2] < -EPS || q[2] > max + EPS {
        return "outside";
    }
    let mut visits = 0;
    let mut inside = false;
    for e in &body.edges {
        let p = body
            .vertices
            .iter()
            .find(|v| v.id == e.start)
            .unwrap()
            .position;
        let r = body
            .vertices
            .iter()
            .find(|v| v.id == e.end)
            .unwrap()
            .position;
        if p.z != 0. || r.z != 0. {
            continue;
        }
        visits += 1;
        assert!((p.x == r.x) != (p.y == r.y));
        let x = q[0];
        let y = q[1];
        if (p.x == r.x
            && (x - p.x).abs() <= EPS
            && y >= p.y.min(r.y) - EPS
            && y <= p.y.max(r.y) + EPS)
            || (p.y == r.y
                && (y - p.y).abs() <= EPS
                && x >= p.x.min(r.x) - EPS
                && x <= p.x.max(r.x) + EPS)
        {
            return "boundary";
        }
        if p.x == r.x && p.x > x && ((p.y > y) != (r.y > y)) {
            inside = !inside;
        }
    }
    assert_eq!(visits, body.vertices.len() / 2);
    if !inside {
        "outside"
    } else if q[2].abs() <= EPS || (q[2] - max).abs() <= EPS {
        "boundary"
    } else {
        "inside"
    }
}
fn check_body(b: &BrepBodyV2, c: &Value) {
    validate::validate(b, 1e-9).unwrap();
    assert!(matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer));
    let n = c["topology"]["vertices"].as_u64().unwrap() as usize;
    assert_eq!(
        (b.vertices.len(), b.edges.len(), b.faces.len()),
        (
            n,
            c["topology"]["edges"].as_u64().unwrap() as usize,
            c["topology"]["faces"].as_u64().unwrap() as usize
        )
    );
    let frame = b.placement.frame();
    let oracle = &c["frame_start"];
    assert_eq!(frame.origin, point(&oracle["O"]));
    assert_eq!(frame.x_axis, point(&oracle["X"]));
    assert_eq!(frame.y_axis, point(&oracle["Y"]));
    assert_eq!(frame.normal, point(&oracle["Z"]));
    let m = measure::measure(b).unwrap();
    assert!((m.volume - c["volume_m3"].as_f64().unwrap()).abs() < 1e-7);
    assert!((m.area - c["surface_area_m2"].as_f64().unwrap()).abs() < 1e-7);
    assert!(m.centroid.distance(point(&c["centroid_world_m"])) < 1e-8);
    assert!(
        m.bounds.min.distance(point(&c["aabb_world_m"]["min"])) < 1e-8
            && m.bounds.max.distance(point(&c["aabb_world_m"]["max"])) < 1e-8
    );
    let h = b
        .vertices
        .iter()
        .map(|v| v.position.z)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut caps = [false, false];
    for face in &b.faces {
        let Surface3D::Plane { frame: plane } = &face.surface else {
            panic!("expected actual planar prism face")
        };
        if plane.normal.z.abs() < 0.999999999 {
            continue;
        }
        let i = if plane.origin.z.abs() <= 1e-9 {
            0
        } else {
            assert!((plane.origin.z - h).abs() <= 1e-9);
            1
        };
        assert!(!caps[i]);
        caps[i] = true;
        let n = plane.normal
            * if face.orientation == crate::brep::v2::Orientation::Forward {
                1.
            } else {
                -1.
            };
        let world = b.placement.world_vector(n).unwrap();
        let want = point(&c["cap_outward_world"][if i == 0 { "bottom" } else { "top" }]);
        assert!(world.distance(want) < 1e-12);
    }
    assert_eq!(caps, [true, true]);
    for p in c["analytic_material_probes"].as_array().unwrap() {
        assert_eq!(
            actual_cap_class(b, point(&p["point_m"])),
            p["expected"].as_str().unwrap()
        );
    }
}
#[test]
#[ignore = "requires independently authored public mixed rectangular and orthogonal polygon V7/V8 role sources"]
fn independent_mixed_typed_extrusion_profiles_single_and_group() {
    let dir = std::path::PathBuf::from(std::env::var_os("TOMO3D_N19_PUBLIC_MIXED_DIR").unwrap());
    for version in [7, 8] {
        let b = std::fs::read(dir.join(format!("n19-mixed-v{version}.3dm"))).unwrap();
        let oracle_bytes = std::fs::read(dir.join(format!("n19-mixed-v{version}.json"))).unwrap();
        assert_eq!(
            hash(&oracle_bytes).unwrap(),
            hex(if version == 7 {
                "f6d19df35840fae86b5fe643b1c8c0e4bbef3621f1565a84979625c3a8181496"
            } else {
                "d9b8366cd1098da99383b1c7f9cb6aa76653a932fd65e920582d88b503b07577"
            })
        );
        let oracle: Value = serde_json::from_slice(&oracle_bytes).unwrap();
        let pin = hash(&b).unwrap();
        assert_eq!(
            pin,
            hex(if version == 7 {
                "d7b6990e3e1d20bd17fc001e9c2576f2a7258084ea194c21fbcaf3b581ab7c0f"
            } else {
                "0db401994436464f7e0ced0fbe11c38d1569f94489e0f26050ffbf7ad1da537b"
            })
        );
        assert_eq!(pin, hex(oracle["source_sha256"].as_str().unwrap()));
        assert_eq!(b.len(), oracle["source_bytes"].as_u64().unwrap() as usize);
        let source = open_native_3dm_local_reference(b.clone()).unwrap();
        let cases = oracle["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 4);
        let mut by_role: BTreeMap<&str, Vec<[u8; 16]>> = BTreeMap::new();
        let mut approvals = vec![];
        let mut solids = BTreeMap::new();
        for c in cases {
            let oid = hex(c["source_object_uuid_archive_order"].as_str().unwrap());
            let leaf = hex(c["source_layer_uuid_archive_order"].as_str().unwrap());
            let req = ArchiveLocalIndependentSelectionRequest {
                object_id: oid,
                expected_layer_id: leaf,
                expected_unit: Native3dmReferenceLengthUnit::Metres,
                expected_source_sha256: pin,
            };
            let raw = source.peek_archive_local_extrusion(oid).unwrap();
            let profile = expected_profile(c);
            let scope = ArchiveLocalReferenceCopyScope::RawArchiveCoordinatesAsNewIsolatedReference;
            let (artifact, original) = match profile {
                ExactExtrusionProfile::Rectangular => {
                    assert!(source
                        .prepare_archive_local_reference_polygon_extrusion(&req, hash)
                        .is_err());
                    let p = source
                        .prepare_archive_local_reference_extrusion(&req, hash)
                        .unwrap();
                    let b = p.archive_local_body().clone();
                    (
                        p.materialize_new_isolated_extrusion_reference(scope, hash)
                            .unwrap(),
                        b,
                    )
                }
                ExactExtrusionProfile::OrthogonalPolygon => {
                    assert!(source
                        .prepare_archive_local_reference_extrusion(&req, hash)
                        .is_err());
                    let p = source
                        .prepare_archive_local_reference_polygon_extrusion(&req, hash)
                        .unwrap();
                    let b = p.archive_local_body().clone();
                    (
                        p.materialize_new_isolated_polygon_extrusion_reference(scope, hash)
                            .unwrap(),
                        b,
                    )
                }
            };
            assert_eq!(artifact.source_sha256(), pin);
            assert_eq!(artifact.source_object_id(), oid);
            if profile == ExactExtrusionProfile::OrthogonalPolygon {
                let p = artifact.polygon_extrusion_source().unwrap();
                assert_eq!(p.profile_parameters(), raw.profile_parameters);
                assert_eq!(p.path_domain(), raw.path_domain);
                assert_eq!(p.path_fraction(), raw.path_fraction);
            }
            let cold =
                KernelSessionV2::import_checkpoint_json("n19-public-single", artifact.checkpoint())
                    .unwrap();
            assert_eq!(cold.revision(), 1);
            let b = cold.entity(artifact.entity_id()).unwrap().body().unwrap();
            let mut e = original.clone();
            e.id = BodyId(artifact.entity_id().0.clone());
            assert_eq!(b, &e);
            check_body(b, c);
            by_role
                .entry(c["role"].as_str().unwrap())
                .or_default()
                .push(oid);
            solids.insert(oid, original);
            approvals.push(ArchiveExactExtrusionApproval {
                object_id: oid,
                profile,
            });
        }
        let claims: Vec<_> = oracle["roles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| ArchiveRoleLayerClaim {
                role: r["role"].as_str().unwrap(),
                exact_layer_name: r["exact_layer_name"].as_str().unwrap(),
            })
            .collect();
        let evidence = source
            .bind_archive_local_role_layers(&claims, pin, hash)
            .unwrap();
        let picks: Vec<_> = by_role
            .iter()
            .map(|(r, ids)| RoleGroupPick {
                role: r,
                all_members: ids,
                members: RoleMembers::Entire,
            })
            .collect();
        let req = ArchiveRoleDraftRequest {
            expected_source_sha256: pin,
            expected_unit: Native3dmReferenceLengthUnit::Metres,
            draft_nonce: [version as u8; 16],
            roles: &picks,
        };
        let ids: Vec<_> = approvals.iter().map(|a| a.object_id).collect();
        assert!(prepare_archive_role_draft(&evidence, &req, hash).is_err());
        assert!(
            prepare_archive_role_draft_with_approved_extrusions(&evidence, &req, &ids, hash)
                .is_err()
        );
        assert!(prepare_archive_role_draft_with_approved_extrusion_profiles(
            &evidence,
            &req,
            &approvals[..3],
            hash
        )
        .is_err());
        let swapped: Vec<_> = approvals
            .iter()
            .map(|a| ArchiveExactExtrusionApproval {
                object_id: a.object_id,
                profile: match a.profile {
                    ExactExtrusionProfile::Rectangular => ExactExtrusionProfile::OrthogonalPolygon,
                    ExactExtrusionProfile::OrthogonalPolygon => ExactExtrusionProfile::Rectangular,
                },
            })
            .collect();
        assert!(prepare_archive_role_draft_with_approved_extrusion_profiles(
            &evidence, &req, &swapped, hash
        )
        .is_err());
        let artifact = prepare_archive_role_draft_with_approved_extrusion_profiles(
            &evidence, &req, &approvals, hash,
        )
        .unwrap()
        .freeze_after_local_review(hash)
        .unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("n19-public-group", artifact.checkpoint())
                .unwrap();
        let graph = cold.document_graph().unwrap().clone();
        assert_eq!(graph.groups.len(), 2);
        assert_eq!(cold.entities().count(), 4);
        for row in artifact.rows() {
            assert_eq!(row.included.len(), 2);
            let source_ids: BTreeSet<_> = row.included.iter().map(|m| m.source_object).collect();
            assert_eq!(
                source_ids,
                by_role[row.role.as_str()].iter().copied().collect()
            );
            let g = graph
                .groups
                .iter()
                .find(|g| g.id == row.derived_group)
                .unwrap();
            assert_eq!(
                g.members.iter().cloned().collect::<BTreeSet<_>>(),
                row.included
                    .iter()
                    .map(|m| m.derived_object.clone())
                    .collect()
            );
            for m in &row.included {
                let obj = graph
                    .objects
                    .iter()
                    .find(|o| o.id == m.derived_object)
                    .unwrap();
                assert_eq!(obj.layer, row.derived_layer);
                assert!(
                    matches!(&obj.geometry,DocumentGeometryV2::SessionEntity{id} if id==&m.entity_id)
                );
                let mut expected = solids.remove(&m.source_object).unwrap();
                expected.id = BodyId(m.entity_id.0.clone());
                let b = cold.entity(&m.entity_id).unwrap().body().unwrap();
                assert_eq!(b, &expected);
                let c = cases
                    .iter()
                    .find(|c| {
                        hex::<16>(c["source_object_uuid_archive_order"].as_str().unwrap())
                            == m.source_object
                    })
                    .unwrap();
                check_body(b, c);
                if expected_profile(c) == ExactExtrusionProfile::OrthogonalPolygon {
                    let raw = source
                        .peek_archive_local_extrusion(m.source_object)
                        .unwrap();
                    assert_eq!(
                        artifact
                            .polygon_extrusion_source(m.source_object)
                            .unwrap()
                            .profile_parameters(),
                        raw.profile_parameters
                    );
                }
            }
        }
        assert!(solids.is_empty());
        cold.execute_at(1, KernelCommandV2::Undo {}).unwrap();
        assert!(cold.document_graph().is_none());
        assert_eq!(cold.entities().count(), 0);
        cold.execute_at(2, KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&graph));
        assert_eq!(cold.entities().count(), 4);
        assert!(source.into_original_archive() == b);
    }
}
