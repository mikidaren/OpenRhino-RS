//! Native subobject interaction with independently calculated B-Rep outcomes.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{
        EntityIdV2, FaceTargetV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2,
        KernelPushPullModeV2, SubobjectTargetV2,
    },
    measure,
    session::{session_batch_types::BatchTransformV2, KernelSessionV2},
    validate, BodyId, BrepBodyV2, FaceId, RigidPlacement, ShellKind, Surface3D,
};
fn prove(b: &BrepBodyV2, width: f64, depth: f64, w: f64) {
    let mid = width / 2.;
    validate::validate(b, 1e-9).unwrap();
    assert!(matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
    let mut top = b
        .vertices
        .iter()
        .filter(|v| v.position.z == 4.)
        .map(|v| v.position.x)
        .collect::<Vec<_>>();
    top.sort_by(f64::total_cmp);
    assert_eq!(top.len(), 4);
    for (actual, expected) in
        top.into_iter()
            .zip([mid - w / 2., mid - w / 2., mid + w / 2., mid + w / 2.])
    {
        assert!((actual - expected).abs() < 1e-10);
    }
    let m = measure::measure(b).unwrap();
    let a = depth * (width + w) + 4. * (width + w) + 2. * depth * 4_f64.hypot((width - w) / 2.);
    let v = 2. * depth * (width + w);
    let c = Vec3::new(mid, depth / 2., 4. * (width + 2. * w) / (3. * (width + w)));
    assert!((m.volume - v).abs() < 1e-8, "{m:?}");
    assert!((m.area - a).abs() < 1e-8, "{m:?}");
    assert!(m.centroid.distance(c) < 1e-10, "{m:?}");
}

fn create(width: f64, depth: f64) -> (KernelSessionV2, EntityIdV2) {
    let mut s = KernelSessionV2::new("subobject-support-workflows").unwrap();
    let id = EntityIdV2("stock".into());
    s.execute(Cmd::Box {
        id: BodyId(id.0.clone()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width,
        depth,
        height: 4.,
    })
    .unwrap();
    (s, id)
}

fn stage_commit(
    s: &mut KernelSessionV2,
    id: &EntityIdV2,
    command: Cmd,
    oracle: impl FnOnce(&BrepBodyV2),
) -> BrepBodyV2 {
    let revision = s.revision();
    let before = s.export_checkpoint_json().unwrap();
    let result = s
        .execute(Cmd::Preview {
            owner: "subobject-support".into(),
            base_revision: revision,
            edit: Box::new(command),
        })
        .unwrap();
    assert_eq!(result.revision, revision);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let KernelOutputV2::Preview { lease, .. } = result.output else {
        panic!("preview receipt")
    };
    let Some(KernelEntityV2::Body { body }) = s.preview_entity(&lease, id).unwrap() else {
        panic!("native B-Rep preview")
    };
    oracle(body);
    let proven = body.clone();
    let result = s.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(result.revision, revision + 1);
    assert_eq!(s.body(id).unwrap(), &proven);
    proven
}

fn history(s: &KernelSessionV2, id: &EntityIdV2, prior: &BrepBodyV2, next: &BrepBodyV2) {
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "cold-subobject-support",
        &s.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    assert_eq!(cold.body(id).unwrap(), next);
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(cold.body(id).unwrap(), prior);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(id).unwrap(), next);
}

#[test]
fn native_scale1d_uses_resolved_length_not_a_dimensionless_floor() {
    for (width, depth) in [(100_000., 4.), (100., 100.)] {
        let (mut s, id) = create(width, depth);
        let original = s.body(&id).unwrap().clone();
        let command = |factor| Cmd::TransformSubobject {
            target: SubobjectTargetV2::Face {
                body: id.clone(),
                face: FaceId("f1".into()),
            },
            transform: BatchTransformV2::ScaleAxis {
                world_pivot: Vec3::new(width / 2., depth / 2., 4.),
                world_axis: Vec3::new(0.3, 0., 0.),
                factor,
            },
        };
        let scaled = stage_commit(&mut s, &id, command(5e-10), |body| {
            prove(body, width, depth, width * 5e-10)
        });
        history(&s, &id, &original, &scaled);
        let archive = s.export_checkpoint_json().unwrap();
        assert!(s
            .execute(command(0.))
            .unwrap_err()
            .to_string()
            .contains("nonzero"));
        assert_eq!(s.export_checkpoint_json().unwrap(), archive);
    }
}

#[test]
fn rotate_then_extend_or_offset_preserves_all_incident_lateral_planes() {
    for is_extend in [true, false] {
        let (mut s, id) = create(4., 4.);
        let face = FaceId("f1".into());
        for (world_axis, radians) in [
            (Vec3::new(0., 0., 0.3), 0.2),
            (Vec3::new(0., 0., 0.3), -0.2),
            (Vec3::new(0.3, 0., 0.), 0.15),
        ] {
            s.execute(Cmd::TransformSubobject {
                target: SubobjectTargetV2::Face {
                    body: id.clone(),
                    face: face.clone(),
                },
                transform: BatchTransformV2::RotateAngle {
                    world_pivot: Vec3::new(2., 2., 4.),
                    world_axis,
                    radians,
                },
            })
            .unwrap();
        }
        let prior = s.body(&id).unwrap().clone();
        assert_eq!(
            (prior.vertices.len(), prior.edges.len(), prior.faces.len()),
            (8, 16, 10)
        );
        let target = FaceTargetV2 {
            body: BodyId(id.0.clone()),
            face: face.clone(),
        };
        let command = if is_extend {
            Cmd::PushPullWithMode {
                target,
                signed_distance: 0.2,
                mode: KernelPushPullModeV2::Extend,
            }
        } else {
            Cmd::OffsetFace {
                target,
                signed_distance: 0.2,
            }
        };
        let next = stage_commit(&mut s, &id, command, |b| {
            validate::validate(b, 1e-9).unwrap();
            assert_eq!(
                (b.vertices.len(), b.edges.len(), b.faces.len()),
                (8, 16, 10)
            );
            let (sine, cosine) = 0.15_f64.sin_cos();
            for v in &prior.vertices {
                let p = v.position;
                let actual = b.vertices.iter().find(|w| w.id == v.id).unwrap().position;
                let expected = if p.z == 0. {
                    p
                } else {
                    let bottom_y = if p.y < 2. { 0. } else { 4. };
                    let m = (p.y - bottom_y) / p.z;
                    let dz = 0.2 / (cosine - sine * m);
                    p + Vec3::new(0., m * dz, dz)
                };
                assert!(
                    actual.distance(expected) < 1e-12,
                    "extend={is_extend} {}: actual {actual:?}, expected {expected:?}",
                    v.id.0
                );
            }
            for old in &prior.faces {
                let new = b.faces.iter().find(|w| w.id == old.id).unwrap();
                if old.id != face {
                    assert_eq!(old.surface, new.surface);
                    continue;
                }
                let (Surface3D::Plane { frame: old }, Surface3D::Plane { frame: new }) =
                    (&old.surface, &new.surface)
                else {
                    panic!("planar cap")
                };
                assert_eq!(old.normal, new.normal);
                assert!(new.origin.distance(old.origin + old.normal * 0.2) < 1e-12);
            }
        });
        history(&s, &id, &prior, &next);
    }
}

#[test]
fn genuinely_inconsistent_owned_supports_do_not_publish_a_rigid_fallback() {
    let (mut s, id) = create(4., 4.);
    let face = FaceId("f1".into());
    s.execute(Cmd::TransformSubobject {
        target: SubobjectTargetV2::Face {
            body: id.clone(),
            face: face.clone(),
        },
        transform: BatchTransformV2::RotateAngle {
            world_pivot: Vec3::new(2., 2., 4.),
            world_axis: Vec3::new(0., 0., 0.3),
            radians: 0.2,
        },
    })
    .unwrap();
    let b = s.body(&id).unwrap();
    validate::validate(b, 1e-9).unwrap();
    let mut rank_three = false;
    for v in b.vertices.iter().filter(|v| v.position.z == 4.) {
        let normals: Vec<_> = b
            .faces
            .iter()
            .filter(|f| f.id != face)
            .filter_map(|f| {
                let ring = b
                    .loops
                    .iter()
                    .find(|l| f.outer_loop.as_ref() == Some(&l.id))
                    .unwrap();
                let touches = ring.coedges.iter().any(|cid| {
                    let coedge = b.coedges.iter().find(|c| &c.id == cid).unwrap();
                    let edge = b.edges.iter().find(|e| e.id == coedge.edge).unwrap();
                    edge.start == v.id || edge.end == v.id
                });
                let Surface3D::Plane { frame } = &f.surface else {
                    panic!("planar source")
                };
                touches.then_some(frame.normal)
            })
            .collect();
        for (i, a) in normals.iter().enumerate() {
            for (j, b) in normals.iter().enumerate().skip(i + 1) {
                for c in normals.iter().skip(j + 1) {
                    let determinant = a.x * (b.y * c.z - b.z * c.y)
                        + a.y * (b.z * c.x - b.x * c.z)
                        + a.z * (b.x * c.y - b.y * c.x);
                    rank_three |= determinant.abs() > 1e-3;
                }
            }
        }
    }
    assert!(
        rank_three,
        "three independent stationary supports force a cap corner to stay put"
    );
    let before = s.export_checkpoint_json().unwrap();
    let base_revision = s.revision();
    let target = FaceTargetV2 {
        body: BodyId(id.0),
        face,
    };
    for cmd in [
        Cmd::PushPullWithMode {
            target: target.clone(),
            signed_distance: 0.2,
            mode: KernelPushPullModeV2::Extend,
        },
        Cmd::OffsetFace {
            target,
            signed_distance: 0.2,
        },
    ] {
        let err = s
            .execute(Cmd::Preview {
                owner: "conflicting-supports".into(),
                base_revision,
                edit: Box::new(cmd),
            })
            .unwrap_err();
        assert!(
            err.to_string().contains("owned support constraints"),
            "{err}"
        );
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}
