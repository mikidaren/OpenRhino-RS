use super::*;
use crate::brep::v2::command::KernelStepSchemaV2;
use serde_json::json;
use tomo_geom::Plane;

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn placement(x: f64) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, 0., 0.),
        ..Plane::xy()
    })
    .unwrap()
}
fn box_cmd(name: &str, height: f64) -> KernelCommandV2 {
    KernelCommandV2::Box {
        id: BodyId(name.into()),
        placement: placement(0.),
        width: 3.,
        depth: 2.,
        height,
    }
}
fn set_placement(body: &str, x: f64) -> KernelCommandV2 {
    KernelCommandV2::SetPlacement {
        entity: id(body),
        placement: placement(x),
    }
}
fn snapshot(s: &KernelSessionV2) -> (u64, (usize, usize), Option<PreviewLeaseV2>, Vec<u8>) {
    (
        s.revision(),
        s.history_depths(),
        s.active_preview().cloned(),
        serde_json::to_vec(&s.entities().collect::<Vec<_>>()).unwrap(),
    )
}
fn preview(s: &mut KernelSessionV2, owner: &str, cmd: KernelCommandV2) -> Result<PreviewLeaseV2> {
    let r = s.execute(KernelCommandV2::Preview {
        owner: owner.into(),
        base_revision: s.revision(),
        edit: Box::new(cmd),
    })?;
    let KernelOutputV2::Preview { lease, .. } = r.output else {
        panic!("expected preview")
    };
    assert_eq!(r.base_revision, r.revision);
    Ok(lease)
}

#[test]
fn wave2_session_strict_wire_undo_redo_stable_ids_and_real_step() {
    let mut s = KernelSessionV2::new("doc/open1").unwrap();
    let cmd = box_cmd("host", 4.);
    let wire = serde_json::to_value(&cmd).unwrap();
    assert_eq!(wire["type"], "box");
    s.execute(serde_json::from_value(wire.clone()).unwrap())
        .unwrap();
    let mut unknown = wire;
    unknown["mesh"] = json!([]);
    assert!(serde_json::from_value::<KernelCommandV2>(unknown).is_err());
    let original = s.body(&id("host")).unwrap().clone();
    let pick = TopologyRef {
        body: original.id.clone(),
        entity: TopologyId::Edge(original.edges[0].id.clone()),
    };
    assert!(s.contains_topology(&pick));
    let wrong_body = TopologyRef {
        body: BodyId("other".into()),
        ..pick.clone()
    };
    assert!(!s.contains_topology(&wrong_body));

    for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
        let r = s
            .execute(KernelCommandV2::ExportStep {
                entity: id("host"),
                schema,
            })
            .unwrap();
        assert_eq!((r.base_revision, r.revision), (1, 1));
        let KernelOutputV2::Step { text } = r.output else {
            panic!("expected STEP")
        };
        assert!(text.contains("MANIFOLD_SOLID_BREP("));
        assert_eq!(step_io::read_step(&text).unwrap(), original);
    }
    let m = s
        .execute(KernelCommandV2::MassProperties { entity: id("host") })
        .unwrap();
    let KernelOutputV2::MassProperties { value } = m.output else {
        panic!("expected mass properties")
    };
    assert_eq!(value.volume, 24.);
    assert_eq!(s.history_depths(), (1, 0));

    let r = s.execute(set_placement("host", 10.)).unwrap();
    let KernelOutputV2::Edited { change } = r.output else {
        panic!("expected edit")
    };
    assert_eq!((r.base_revision, r.revision), (1, 2));
    assert!(change
        .topology
        .preserved
        .iter()
        .any(|p| p.from == pick && p.to == pick));
    let placed = s.body(&id("host")).unwrap().clone();
    assert_eq!(placed.placement, placement(10.));
    assert!(s.contains_topology(&pick));

    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &original);
    let before = snapshot(&s);
    assert!(s.execute(box_cmd("bad", -5.)).is_err());
    assert!(s.execute(box_cmd("host", 4.)).is_err());
    assert!(s
        .execute(KernelCommandV2::ImportBrep {
            archive: "{".into()
        })
        .is_err());
    assert!(s.execute_at(2, KernelCommandV2::Redo {}).is_err());
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.history_depths(), (1, 1));
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &placed);

    let held = s.body(&id("host")).unwrap().clone();
    s.execute(KernelCommandV2::Remove { entity: id("host") })
        .unwrap();
    assert!(!s.contains_topology(&pick));
    let before = snapshot(&s);
    assert!(matches!(
        s.execute(box_cmd("host", 4.)),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert_eq!(snapshot(&s), before);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &held);
    assert!(s.contains_topology(&pick));
}

#[test]
fn wave2_session_preview_ownership_and_revisions_are_atomic() {
    let mut s = KernelSessionV2::new("doc/incarnation-one").unwrap();
    s.execute(box_cmd("host", 4.)).unwrap();
    let lease = preview(&mut s, "move drag", set_placement("host", 10.)).unwrap();
    assert_eq!(s.body(&id("host")).unwrap().placement, placement(0.));
    assert_eq!(
        s.preview_entity(&lease, &id("host"))
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .placement,
        placement(10.)
    );
    let before = snapshot(&s);
    assert!(matches!(
        preview(&mut s, "async palette", set_placement("host", 20.)),
        Err(KernelSessionErrorV2::PreviewOwned)
    ));
    assert!(preview(&mut s, "move drag", box_cmd("bad", -1.)).is_err());
    assert!(preview(&mut s, "move drag", set_placement("host", 0.)).is_err());
    let mut forged = lease.clone();
    forged.session = "doc/incarnation-two".into();
    assert!(s
        .execute(KernelCommandV2::CommitPreview { lease: forged })
        .is_err());
    assert_eq!(snapshot(&s), before);

    let newest = preview(&mut s, "move drag", set_placement("host", 12.)).unwrap();
    assert_eq!(newest.generation, lease.generation + 1);
    assert!(s.execute(KernelCommandV2::CancelPreview { lease }).is_err());
    let before = snapshot(&s);
    assert!(preview(&mut s, "move drag", KernelCommandV2::Undo {}).is_err());
    assert_eq!(snapshot(&s), before);
    let draft = s
        .preview_entity(&newest, &id("host"))
        .unwrap()
        .unwrap()
        .clone();
    let r = s
        .execute(KernelCommandV2::CommitPreview {
            lease: newest.clone(),
        })
        .unwrap();
    assert_eq!((r.base_revision, r.revision), (1, 2));
    assert_eq!(s.entity(&id("host")), Some(&draft));
    assert_eq!(s.history_depths(), (2, 0));
    assert!(s
        .execute(KernelCommandV2::CommitPreview { lease: newest })
        .is_err());

    let stale = preview(&mut s, "move drag", set_placement("host", 99.)).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.revision(), 3);
    assert!(s.active_preview().is_none());
    assert!(s
        .execute(KernelCommandV2::CommitPreview { lease: stale })
        .is_err());
    assert_eq!(s.history_depths(), (1, 1));
    let latest = preview(&mut s, "move drag", set_placement("host", 20.)).unwrap();
    s.execute(KernelCommandV2::CancelPreview { lease: latest })
        .unwrap();
    assert_eq!((s.revision(), s.history_depths()), (3, (1, 1)));
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap().placement, placement(12.));
}

#[test]
fn wave2_session_share_curve_body_table_and_never_retarget_a_removed_id() {
    let mut s = KernelSessionV2::new("doc/open1").unwrap();
    let line = KernelCommandV2::Line {
        id: id("arc-run"),
        start: Vec3::zero(),
        end: Vec3::unit_x(),
    };
    s.execute(line.clone()).unwrap();
    assert!(matches!(
        s.entity(&id("arc-run")),
        Some(KernelEntityV2::Curve { .. })
    ));
    assert!(matches!(
        s.execute(box_cmd("arc-run", 4.)),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert!(matches!(
        s.body(&id("arc-run")),
        Err(KernelSessionErrorV2::NotABody(_))
    ));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&id("arc-run")).is_none());
    let before = snapshot(&s);
    assert!(matches!(
        s.execute(line),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert_eq!(snapshot(&s), before);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(matches!(
        s.entity(&id("arc-run")),
        Some(KernelEntityV2::Curve { .. })
    ));
}

fn changed(reply: KernelReplyV2) -> KernelChangeV2 {
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected geometry change: {reply:?}");
    };
    change
}

#[test]
fn wave2_session_transform_copy_lineage_survives_exact_preview_undo_and_redo() {
    let mut s = KernelSessionV2::new("transform/copy").unwrap();
    s.execute(box_cmd("host", 4.)).unwrap();
    s.execute(KernelCommandV2::Sphere {
        id: BodyId("sphere".into()),
        placement: placement(0.),
        radius: 1.,
    })
    .unwrap();
    let original = s.body(&id("host")).unwrap().clone();
    let copy = KernelCommandV2::Copy {
        body: BodyId("host".into()),
        new_body: BodyId("copy".into()),
    };
    assert_eq!(serde_json::to_value(&copy).unwrap()["type"], "copy");
    let lease = preview(&mut s, "copy tool", copy.clone()).unwrap();
    let held = s
        .preview_entity(&lease, &id("copy"))
        .unwrap()
        .unwrap()
        .clone();
    assert!(s.entity(&id("copy")).is_none());

    let before = snapshot(&s);
    assert!(matches!(
        s.execute(KernelCommandV2::Scale3d {
            body: BodyId("sphere".into()),
            local_pivot: Vec3::zero(),
            factors: Vec3::new(2., 3., 4.),
        }),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        )),
    ));
    assert!(matches!(
        s.execute_at(1, copy.clone()),
        Err(KernelSessionErrorV2::StaleRevision {
            expected: 1,
            actual: 2
        })
    ));
    assert_eq!(snapshot(&s), before);
    let forward = changed(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap());
    assert_eq!(s.entity(&id("copy")), Some(&held));
    assert_eq!(s.body(&id("host")).unwrap(), &original);
    assert_eq!(forward.upserted, [id("copy")]);
    assert!(forward.removed.is_empty() && forward.topology.created.is_empty());
    let map = &forward.topology.preserved;
    assert_eq!(map.len(), topology_refs(&original).len());
    assert!(map.iter().all(|m| m.from.body.0 == "host"
        && m.to.body.0 == "copy"
        && m.from.entity != m.to.entity
        && s.contains_topology(&m.from)
        && s.contains_topology(&m.to)));
    assert!(map
        .iter()
        .any(|m| matches!(m.from.entity, TopologyId::Face(_))
            && matches!(m.to.entity, TopologyId::Face(_))));
    assert!(map
        .iter()
        .any(|m| matches!(m.from.entity, TopologyId::Edge(_))
            && matches!(m.to.entity, TopologyId::Edge(_))));

    let inverse = changed(s.execute(KernelCommandV2::Undo {}).unwrap());
    assert!(s.entity(&id("copy")).is_none());
    assert_eq!(inverse.removed, [id("copy")]);
    assert_eq!(inverse.topology, invert_evolution(&forward.topology));
    assert_eq!(s.body(&id("host")).unwrap(), &original);
    let before = snapshot(&s);
    assert!(matches!(
        s.execute(copy),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert_eq!(snapshot(&s), before);
    let redo = changed(s.execute(KernelCommandV2::Redo {}).unwrap());
    assert_eq!(redo, forward);
    assert_eq!(s.entity(&id("copy")), Some(&held));
}

#[test]
fn wave2_session_transform_routes_rigid_local_scale_and_mirror_without_new_ids() {
    use crate::brep::v2::command::KernelTransformAxisV2 as Axis;
    let mut s = KernelSessionV2::new("transform/all").unwrap();
    let host = || BodyId("host".into());
    s.execute(box_cmd("host", 4.)).unwrap();
    let original = s.body(&id("host")).unwrap().clone();
    let topologies = topology_refs(&original);
    let cmds = [
        (
            KernelCommandV2::Move {
                body: host(),
                world_displacement: Vec3::new(5., 0., 0.),
            },
            24.,
        ),
        (
            KernelCommandV2::Rotate {
                body: host(),
                world_pivot: Vec3::zero(),
                world_axis: Vec3::unit_z(),
                radians: std::f64::consts::FRAC_PI_2,
            },
            24.,
        ),
        (
            KernelCommandV2::Scale1d {
                body: host(),
                local_pivot: Vec3::zero(),
                axis: Axis::X,
                factor: 2.,
            },
            48.,
        ),
        (
            KernelCommandV2::Scale2d {
                body: host(),
                local_pivot: Vec3::zero(),
                axes: [Axis::Y, Axis::Z],
                factors: [3., 0.5],
            },
            72.,
        ),
        (
            KernelCommandV2::Scale3d {
                body: host(),
                local_pivot: Vec3::zero(),
                factors: Vec3::new(1., 0.5, 2.),
            },
            72.,
        ),
        (
            KernelCommandV2::Mirror {
                body: host(),
                local_axis: Axis::X,
                local_plane_coordinate: 0.,
            },
            72.,
        ),
    ];
    for (i, (command, expected_volume)) in cmds.into_iter().enumerate() {
        let json = serde_json::to_vec(&command).unwrap();
        let parsed = serde_json::from_slice(&json).unwrap();
        let r = s.execute(parsed).unwrap();
        assert_eq!((r.base_revision, r.revision), (1 + i as u64, 2 + i as u64));
        let c = changed(r);
        assert_eq!(c.topology.preserved.len(), topologies.len());
        assert!(c.topology.preserved.iter().all(|m| m.from == m.to));
        let b = s.body(&id("host")).unwrap();
        assert_eq!(topology_refs(b), topologies);
        assert_eq!(measure::measure(b).unwrap().volume, expected_volume);
        if i < 2 {
            assert_eq!(b.vertices, original.vertices);
        }
        if i == 1 {
            assert_eq!(b.placement.frame().origin, Vec3::new(0., 5., 0.));
        }
    }
    assert!(s
        .body(&id("host"))
        .unwrap()
        .vertices
        .iter()
        .all(|v| v.position.x <= 0.));
    let held = s.body(&id("host")).unwrap().clone();
    let before = snapshot(&s);
    let r = s
        .execute(KernelCommandV2::Move {
            body: host(),
            world_displacement: Vec3::zero(),
        })
        .unwrap();
    assert!(matches!(r.output, KernelOutputV2::Unchanged));
    assert_eq!(snapshot(&s), before);
    for _ in 0..6 {
        s.execute(KernelCommandV2::Undo {}).unwrap();
    }
    assert_eq!(s.body(&id("host")).unwrap(), &original);
    for _ in 0..6 {
        s.execute(KernelCommandV2::Redo {}).unwrap();
    }
    assert_eq!(s.body(&id("host")).unwrap(), &held);
}

#[test]
fn wave2_session_support_edits_bind_body_and_topology_id_in_one_revision() {
    use crate::brep::v2::command::{EdgeTargetV2, FaceTargetV2};
    use crate::brep::v2::{FaceId, Surface3D};
    let mut s = KernelSessionV2::new("edit/support").unwrap();
    s.execute(box_cmd("host", 4.)).unwrap();
    let host = BodyId("host".into());
    let b = s.body(&id("host")).unwrap();
    let top = b
        .faces
        .iter()
        .find_map(|f| match f.surface {
            Surface3D::Plane { frame } if frame.normal == Vec3::unit_z() => Some(f.id.clone()),
            _ => None,
        })
        .unwrap();
    let target = FaceTargetV2 {
        body: host.clone(),
        face: top.clone(),
    };
    let lease = preview(
        &mut s,
        "offset gesture",
        KernelCommandV2::OffsetFace {
            target: target.clone(),
            signed_distance: 1.,
        },
    )
    .unwrap();
    let before = snapshot(&s);
    assert!(s
        .execute(KernelCommandV2::PushPull {
            target: FaceTargetV2 {
                body: host.clone(),
                face: FaceId("missing".into())
            },
            signed_distance: 1.,
        })
        .is_err());
    assert!(s
        .execute_at(
            0,
            KernelCommandV2::PushPull {
                target: target.clone(),
                signed_distance: 1.
            }
        )
        .is_err());
    assert_eq!(snapshot(&s), before);
    let change = changed(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap());
    assert!(change
        .topology
        .preserved
        .iter()
        .any(|p| p.from.entity == TopologyId::Face(top.clone()) && p.from == p.to));
    assert_eq!(
        measure::measure(s.body(&id("host")).unwrap())
            .unwrap()
            .volume,
        30.
    );

    s.execute(KernelCommandV2::PushPull {
        target,
        signed_distance: 1.,
    })
    .unwrap();
    let previous = s.body(&id("host")).unwrap().clone();
    assert_eq!(measure::measure(&previous).unwrap().volume, 36.);
    let edge = previous
        .edges
        .iter()
        .find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if start.x == 3.
                    && end.x == 3.
                    && start.z == 6.
                    && end.z == 6.
                    && start.y != end.y =>
            {
                Some(e.id.clone())
            }
            _ => None,
        })
        .unwrap();
    let pick = TopologyRef {
        body: host.clone(),
        entity: TopologyId::Edge(edge.clone()),
    };
    let changed_edge = changed(
        s.execute(KernelCommandV2::MoveEdge {
            target: EdgeTargetV2 { body: host, edge },
            local_displacement: Vec3::new(1., 0., 1.),
        })
        .unwrap(),
    );
    assert!(changed_edge
        .topology
        .preserved
        .iter()
        .any(|p| p.from == pick && p.from == p.to));
    assert_eq!(
        measure::measure(s.body(&id("host")).unwrap())
            .unwrap()
            .volume,
        56.
    );
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &previous);
    assert!(s.contains_topology(&pick));
}

#[test]
fn wave2_session_cap_commit_undo_and_stale_leases_keep_exact_owned_edges() {
    use crate::brep::v2::command::EdgeTargetV2;
    use crate::brep::v2::{FaceId, ShellKind, Surface3D};

    // Known actual open topology: remove the upper analytic box face and its
    // directed uses, not its shared master edges or persistent vertices.
    let session_body = BodyId("open-room".into());
    let mut open = primitives::create_box(session_body.clone(), placement(0.), 3., 2., 4.).unwrap();
    let missing_face = open
        .faces
        .iter()
        .find(|f| {
            matches!(
                f.surface, Surface3D::Plane { frame } if frame.normal == Vec3::unit_z()
            )
        })
        .unwrap()
        .clone();
    let missing_loop = missing_face.outer_loop.unwrap();
    let missing_uses = open
        .loops
        .iter()
        .find(|l| l.id == missing_loop)
        .unwrap()
        .coedges
        .clone();
    open.faces.retain(|f| f.id != missing_face.id);
    open.loops.retain(|l| l.id != missing_loop);
    open.coedges.retain(|c| !missing_uses.contains(&c.id));
    for c in &mut open.coedges {
        if c.twin.as_ref().is_some_and(|t| missing_uses.contains(t)) {
            c.twin = None;
        }
    }
    open.shells[0].faces.retain(|id| *id != missing_face.id);
    open.shells[0].kind = ShellKind::Open;
    validate::validate(&open, GEOMETRY_TOLERANCE).unwrap();
    let edge = open
        .coedges
        .iter()
        .find(|c| c.twin.is_none())
        .unwrap()
        .edge
        .clone();

    let mut s = KernelSessionV2::new("session/cap").unwrap();
    s.execute(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(&open).unwrap(),
    })
    .unwrap();
    let cap = |name: &str| KernelCommandV2::Cap {
        target: EdgeTargetV2 {
            body: session_body.clone(),
            edge: edge.clone(),
        },
        new_face: FaceId(name.into()),
    };
    let stale = preview(&mut s, "cap tool", cap("cancelled-cap")).unwrap();
    let held = preview(&mut s, "cap tool", cap("actual-cap")).unwrap();
    let unchanged = snapshot(&s);
    assert!(s
        .execute(KernelCommandV2::CommitPreview { lease: stale })
        .is_err());
    assert_eq!(snapshot(&s), unchanged);
    assert_eq!(s.body(&id("open-room")).unwrap(), &open);
    let draft = s
        .preview_entity(&held, &id("open-room"))
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(draft.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        (draft.edges.as_slice(), draft.vertices.as_slice()),
        (open.edges.as_slice(), open.vertices.as_slice())
    );
    assert_eq!(measure::measure(&draft).unwrap().volume, 24.);

    let r = s
        .execute(KernelCommandV2::CommitPreview {
            lease: held.clone(),
        })
        .unwrap();
    assert_eq!((r.base_revision, r.revision), (1, 2));
    let committed = changed(r);
    assert_eq!(committed.topology.created.len(), 6);
    assert!(committed
        .topology
        .created
        .iter()
        .all(|c| c.body == session_body && s.contains_topology(c)));
    assert_eq!(s.body(&id("open-room")).unwrap(), &draft);
    let undone = changed(s.execute(KernelCommandV2::Undo {}).unwrap());
    assert_eq!(undone.topology.deleted, committed.topology.created);
    assert_eq!(s.body(&id("open-room")).unwrap(), &open);
    assert!(committed
        .topology
        .created
        .iter()
        .all(|c| !s.contains_topology(c)));

    let unchanged = snapshot(&s);
    assert!(s
        .execute(KernelCommandV2::CommitPreview { lease: held })
        .is_err());
    assert!(matches!(
        s.execute(cap("actual-cap")),
        Err(KernelSessionErrorV2::RetiredTopology(_))
    ));
    assert_eq!(snapshot(&s), unchanged);
    // A never-committed preview must not reserve its candidate FaceId.
    let fresh = preview(&mut s, "cap tool", cap("cancelled-cap")).unwrap();
    s.execute(KernelCommandV2::CancelPreview { lease: fresh })
        .unwrap();
    assert_eq!(s.history_depths(), (1, 1));
    let redone = changed(s.execute(KernelCommandV2::Redo {}).unwrap());
    assert_eq!(redone, committed);
    assert_eq!(s.body(&id("open-room")).unwrap(), &draft);
}

fn split_fixture() -> BrepBodyV2 {
    use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
    let bottom = [[0., 0.], [4., 0.], [1., 3.]];
    let mut body = create_extrude_profile(
        BodyId("split-source".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..3)
                .map(|i| ProfileSegment::Line {
                    start: bottom[i],
                    end: bottom[(i + 1) % 3],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 2.),
        GEOMETRY_TOLERANCE,
    )
    .unwrap();
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(32., -8., 4.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    body
}

fn split_cmd(x: f64, negative: &str, positive: &str) -> KernelCommandV2 {
    use crate::brep::v2::{command::KernelLocalPlaneV2, FaceId};
    let q = 0.5_f64.sqrt();
    KernelCommandV2::SplitPlane {
        body: BodyId("split-source".into()),
        local_plane: KernelLocalPlaneV2 {
            origin: Vec3::new(x, 0., 0.),
            x_axis: Vec3::new(q, 0., -q),
            y_axis: Vec3::unit_y(),
            normal: Vec3::new(q, 0., q),
        },
        negative_body: BodyId(negative.into()),
        positive_body: BodyId(positive.into()),
        section_face: FaceId("split-section".into()),
    }
}

fn import_fixture(s: &mut KernelSessionV2, body: &BrepBodyV2) {
    s.execute(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(body).unwrap(),
    })
    .unwrap();
}

#[test]
fn wave2_session_split_two_fresh_outputs_are_one_exact_history_item() {
    use crate::brep::v2::FaceId;
    let mut s = KernelSessionV2::new("session/split/new").unwrap();
    let source = split_fixture();
    import_fixture(&mut s, &source);
    let line = |name| KernelCommandV2::Line {
        id: id(name),
        start: Vec3::zero(),
        end: Vec3::unit_x(),
    };
    s.execute(line("live-collision")).unwrap();
    s.execute(line("retired-collision")).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!((s.revision(), s.history_depths()), (4, (2, 1)));

    let source_id = id("split-source");
    let (negative, positive) = (id("negative"), id("positive"));
    let command = split_cmd(2.5, &negative.0, &positive.0);
    let mut raw = serde_json::to_value(&command).unwrap();
    assert_eq!(raw["type"], "split_plane");
    assert_eq!(
        serde_json::from_value::<KernelCommandV2>(raw.clone()).unwrap(),
        command
    );
    raw["local_plane"]["invented"] = json!(42);
    assert!(serde_json::from_value::<KernelCommandV2>(raw).is_err());

    let older = preview(&mut s, "split tool", command.clone()).unwrap();
    let live = preview(&mut s, "split tool", command.clone()).unwrap();
    let before = snapshot(&s);
    assert!(s.preview_entity(&live, &source_id).unwrap().is_none());
    assert_eq!(s.body(&source_id).unwrap(), &source);
    assert!(s.entity(&negative).is_none() && s.entity(&positive).is_none());
    let halves = [&negative, &positive].map(|id| {
        s.preview_entity(&live, id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone()
    });
    assert!((measure::measure(&halves[0]).unwrap().volume - 5.5).abs() < 1e-10);
    assert!((measure::measure(&halves[1]).unwrap().volume - 6.5).abs() < 1e-10);
    assert!((measure::measure(&source).unwrap().volume - 12.).abs() < 1e-10);

    for name in ["live-collision", "retired-collision"] {
        assert!(matches!(
            s.execute(split_cmd(2.5, "otherwise-free", name)),
            Err(KernelSessionErrorV2::DuplicateEntity(e)) if e == id(name),
        ));
    }
    assert!(matches!(
        s.execute(split_cmd(2.5, "duplicate", "duplicate")),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert!(matches!(
        preview(
            &mut s,
            "split tool",
            split_cmd(20., "otherwise-free", "other-free")
        ),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
    assert!(matches!(
        s.execute_at(3, command.clone()),
        Err(KernelSessionErrorV2::StaleRevision {
            expected: 3,
            actual: 4
        })
    ));
    assert!(s
        .execute(KernelCommandV2::CommitPreview { lease: older })
        .is_err());
    assert_eq!(snapshot(&s), before);

    let r = s
        .execute(KernelCommandV2::CommitPreview { lease: live })
        .unwrap();
    assert_eq!(
        (r.base_revision, r.revision, s.history_depths()),
        (4, 5, (3, 0))
    );
    let f = changed(r);
    assert_eq!(f.upserted, [negative.clone(), positive.clone()]);
    assert_eq!(f.removed, [source_id.clone()]);
    assert!(s.entity(&source_id).is_none());
    for (id, expected) in [&negative, &positive].into_iter().zip(&halves) {
        assert_eq!(s.body(id).unwrap(), expected);
        assert_eq!(s.body(id).unwrap().placement, source.placement);
    }
    let body_map = f
        .topology
        .split
        .iter()
        .find(|v| v.from.entity == TopologyId::Body(source.id.clone()))
        .unwrap();
    assert_eq!(body_map.from.body, source.id);
    assert_eq!(
        body_map
            .into
            .iter()
            .map(|r| r.body.0.as_str())
            .collect::<Vec<_>>(),
        ["negative", "positive"]
    );
    assert!(body_map.into.iter().all(|h| s.contains_topology(h)));
    assert_eq!(
        f.topology
            .split
            .iter()
            .filter(|r| matches!(r.from.entity, TopologyId::Edge(_)))
            .count(),
        5
    );
    let sections: Vec<_> = f
        .topology
        .created
        .iter()
        .filter(|r| r.entity == TopologyId::Face(FaceId("split-section".into())))
        .collect();
    assert_eq!(sections.len(), 2);
    assert!(sections.iter().all(|r| s.contains_topology(r)));

    let u = changed(s.execute(KernelCommandV2::Undo {}).unwrap());
    assert_eq!(u.upserted, [source_id.clone()]);
    assert_eq!(u.removed, [negative.clone(), positive.clone()]);
    assert!(u
        .topology
        .merged
        .iter()
        .any(|m| m.from == body_map.into && m.into == body_map.from));
    assert!(u
        .topology
        .deleted
        .iter()
        .any(|r| r.entity == TopologyId::Face(FaceId("split-section".into()))));
    assert_eq!(s.body(&source_id).unwrap(), &source);
    let before = snapshot(&s);
    assert!(matches!(
        s.execute(command),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert_eq!(snapshot(&s), before);
    assert_eq!(changed(s.execute(KernelCommandV2::Redo {}).unwrap()), f);
    assert_eq!(s.body(&negative).unwrap(), &halves[0]);
    assert_eq!(s.body(&positive).unwrap(), &halves[1]);

    let copy = KernelCommandV2::Copy {
        body: BodyId(negative.0.clone()),
        new_body: BodyId("child-copy".into()),
    };
    let k = changed(s.execute(copy.clone()).unwrap());
    assert!(k
        .topology
        .preserved
        .iter()
        .all(|m| m.from.body.0 == negative.0 && m.to.body.0 == "child-copy"));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let before = snapshot(&s);
    assert!(matches!(
        s.execute(copy),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.body(&positive).unwrap(), &halves[1]);
}

#[test]
fn wave2_session_split_keeps_a_requested_source_id_and_cannot_reuse_its_section() {
    let mut s = KernelSessionV2::new("session/split/retain").unwrap();
    let source = split_fixture();
    import_fixture(&mut s, &source);
    let source_id = id("split-source");
    let command = split_cmd(2.5, "negative", "split-source");
    let lease = preview(&mut s, "split tool", command).unwrap();
    let retained = s
        .preview_entity(&lease, &source_id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(s.body(&source_id).unwrap(), &source);
    assert!((measure::measure(&retained).unwrap().volume - 6.5).abs() < 1e-10);
    let f = changed(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap());
    assert_eq!(f.upserted, [id("negative"), source_id.clone()]);
    assert!(f.removed.is_empty());
    assert_eq!(s.body(&source_id).unwrap(), &retained);
    let u = changed(s.execute(KernelCommandV2::Undo {}).unwrap());
    assert_eq!(u.upserted, [source_id.clone()]);
    assert_eq!(u.removed, [id("negative")]);
    assert_eq!(s.body(&source_id).unwrap(), &source);
    let before = snapshot(&s);
    assert!(matches!(
        s.execute(split_cmd(2.5, "fresh-alternative", "split-source")),
        Err(KernelSessionErrorV2::RetiredTopology(ref r)) if r.body == source.id
            && matches!(r.entity, TopologyId::Face(ref f) if f.0 == "split-section")
    ));
    assert_eq!(snapshot(&s), before);
    assert_eq!(changed(s.execute(KernelCommandV2::Redo {}).unwrap()), f);
    assert_eq!(s.body(&source_id).unwrap(), &retained);
}

#[test]
fn wave2_session_undo_redo_wire_rejects_extras_but_keeps_valid_shape() {
    for (kind, cmd) in [
        ("undo", KernelCommandV2::Undo {}),
        ("redo", KernelCommandV2::Redo {}),
    ] {
        assert_eq!(serde_json::to_value(&cmd).unwrap(), json!({"type": kind}));
        assert_eq!(
            serde_json::from_value::<KernelCommandV2>(json!({"type": kind})).unwrap(),
            cmd
        );
        assert!(
            serde_json::from_value::<KernelCommandV2>(json!({"type": kind, "extra": true}))
                .is_err()
        );
        let bad_text = format!(r#"{{"type":"{kind}","extra":true}}"#);
        assert!(serde_json::from_str::<KernelCommandV2>(&bad_text).is_err());
    }
}

#[test]
fn wave2_session_planar_query_exact_wire_has_no_scene_history_or_lease_effect() {
    use crate::brep::v2::{
        command::KernelPlanarQueryV2 as Query, PCurve2D, ParameterRange, WeightedUv,
    };

    let mut s = KernelSessionV2::new("session/planar-query").unwrap();
    s.execute(box_cmd("host", 4.)).unwrap();
    s.execute(box_cmd("second", 3.)).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let lease = preview(&mut s, "move drag", set_placement("host", 10.)).unwrap();
    let before = snapshot(&s);
    let generation = s.preview_generation;
    let allocation = (s.allocated.clone(), s.allocated_topology.clone());
    let line = |start, end| PCurve2D::Line {
        start,
        end,
        domain: ParameterRange { min: 0., max: 1. },
    };
    let weighted = |position| WeightedUv {
        position,
        weight: 1.,
    };
    let nurbs = PCurve2D::NurbsCurve {
        degree: 2,
        knots: vec![2., 2., 2., 6., 6., 6.],
        control_points: vec![weighted([0., 0.]), weighted([2., 4.]), weighted([4., 0.])],
        domain: ParameterRange { min: 2., max: 6. },
    };
    let clipped = PCurve2D::NurbsCurve {
        degree: 2,
        knots: vec![3., 3., 3., 5., 5., 5.],
        control_points: vec![
            weighted([1., 1.5]),
            weighted([2., 2.5]),
            weighted([3., 1.5]),
        ],
        domain: ParameterRange { min: 3., max: 5. },
    };
    let chain = vec![
        line([-1., -1.], [0., 0.]),
        nurbs.clone(),
        line([4., 0.], [-1., -1.]),
    ];
    for (rhs, expected) in [
        (
            Query::Offset {
                curve: line([0., 0.], [4., 0.]),
                distance: 1.,
            },
            vec![line([0., 1.], [4., 1.])],
        ),
        (
            Query::Trim {
                curve: nurbs.clone(),
                from: 3.,
                to: 5.,
            },
            vec![clipped],
        ),
        (
            Query::Join {
                curves: chain.clone(),
                closed: true,
            },
            chain.clone(),
        ),
    ] {
        let wire = serde_json::to_value(KernelCommandV2::PlanarQuery { query: rhs }).unwrap();
        assert_eq!(wire["type"], "planar_query");
        let result = s
            .execute(serde_json::from_value(wire.clone()).unwrap())
            .unwrap();
        assert_eq!((result.base_revision, result.revision), (3, 3));
        assert_eq!(
            result.output,
            KernelOutputV2::PlanarCurves { curves: expected }
        );
        let mut bad = wire;
        bad["query"]["sample_mesh"] = json!(true);
        assert!(serde_json::from_value::<KernelCommandV2>(bad).is_err());
        assert_eq!(snapshot(&s), before);
    }

    let unsupported = KernelCommandV2::PlanarQuery {
        query: Query::Offset {
            curve: nurbs,
            distance: 1.,
        },
    };
    assert!(matches!(
        s.execute(unsupported.clone()),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry {
                operation: "offset_curve_2d",
                ..
            }
        ))
    ));
    assert!(matches!(
        preview(&mut s, "move drag", unsupported),
        Err(KernelSessionErrorV2::NotPreviewable)
    ));
    let mut disconnected = chain;
    disconnected[2] = line([4_f64.next_up(), 0.], [-1., -1.]);
    assert!(matches!(
        s.execute(KernelCommandV2::PlanarQuery {
            query: Query::Join {
                curves: disconnected,
                closed: true
            },
        }),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry {
                operation: "join_curves_2d",
                ..
            }
        ))
    ));
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.preview_generation, generation);
    assert_eq!(
        (s.allocated.clone(), s.allocated_topology.clone()),
        allocation
    );
    assert_eq!(s.active_preview(), Some(&lease));
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(s.body(&id("second")).is_ok());
}

#[test]
fn push_pull_after_scale1d_slanted_walls_preview_commit_undo_redo() {
    use crate::brep::v2::command::{FaceTargetV2, SubobjectTargetV2};
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;
    use crate::brep::v2::{FaceId, Surface3D};

    let mut s = KernelSessionV2::new("scale1d-pushpull").unwrap();
    let host = BodyId("host".into());
    s.execute(KernelCommandV2::Box {
        id: host.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 4.,
        height: 4.,
    })
    .unwrap();
    let top = s
        .body(&id("host"))
        .unwrap()
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.z > 0.9))
        .unwrap()
        .id
        .clone();

    s.execute(KernelCommandV2::TransformSubobject {
        target: SubobjectTargetV2::Face {
            body: id("host"),
            face: top.clone(),
        },
        transform: BatchTransformV2::ScaleAxis {
            world_pivot: Vec3::new(2., 2., 4.),
            world_axis: Vec3::unit_x(),
            factor: 0.5,
        },
    })
    .unwrap();
    let after_scale = s.body(&id("host")).unwrap().clone();
    assert_eq!(after_scale.faces.len(), 6);

    let target = FaceTargetV2 {
        body: host.clone(),
        face: top.clone(),
    };
    let lease = preview(
        &mut s,
        "push_pull slanted +2",
        KernelCommandV2::PushPull {
            target: target.clone(),
            signed_distance: 2.,
        },
    )
    .unwrap();
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    let after_up = s.body(&id("host")).unwrap().clone();
    assert_eq!(after_up.faces.len(), 6);
    super::super::validate::validate(&after_up, 1e-6).unwrap();

    s.execute(KernelCommandV2::PushPull {
        target,
        signed_distance: -1.,
    })
    .unwrap();
    let after_down = s.body(&id("host")).unwrap().clone();
    assert_eq!(after_down.faces.len(), 6);
    super::super::validate::validate(&after_down, 1e-6).unwrap();

    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &after_up);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &after_scale);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&id("host")).unwrap(), &after_up);

    // Degenerate zero distance and missing face still fail.
    assert!(s
        .execute(KernelCommandV2::PushPull {
            target: FaceTargetV2 {
                body: host.clone(),
                face: top,
            },
            signed_distance: 0.,
        })
        .is_err());
    assert!(s
        .execute(KernelCommandV2::PushPull {
            target: FaceTargetV2 {
                body: host,
                face: FaceId("missing".into()),
            },
            signed_distance: 1.,
        })
        .is_err());
}

#[test]
fn post_pull_triangulated_star_refuses_inconsistent_support_offsets_atomically() {
    use crate::brep::v2::command::{FaceTargetV2, KernelPushPullModeV2, SubobjectTargetV2};
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;
    use crate::brep::v2::Surface3D;

    let mut s = KernelSessionV2::new("triangulated-edits").unwrap();
    let host = BodyId("host".into());
    s.execute(KernelCommandV2::Box {
        id: host.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 4.,
        height: 4.,
    })
    .unwrap();
    let top = s
        .body(&id("host"))
        .unwrap()
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.z > 0.9))
        .unwrap()
        .id
        .clone();

    s.execute(KernelCommandV2::TransformSubobject {
        target: SubobjectTargetV2::Face {
            body: id("host"),
            face: top.clone(),
        },
        transform: BatchTransformV2::RotateAngle {
            world_pivot: Vec3::new(2., 2., 4.),
            world_axis: Vec3::unit_z(),
            radians: 25_f64.to_radians(),
        },
    })
    .unwrap();
    assert!(s.body(&id("host")).unwrap().faces.len() > 6);

    let target = FaceTargetV2 {
        body: host.clone(),
        face: top.clone(),
    };
    s.execute(KernelCommandV2::PushPull {
        target: target.clone(),
        signed_distance: 1.0,
    })
    .unwrap();
    super::super::validate::validate(s.body(&id("host")).unwrap(), 1e-6).unwrap();

    let pulled = s.body(&id("host")).unwrap();
    let cap = pulled.faces.iter().find(|f| f.id == top).unwrap();
    let Surface3D::Plane { frame } = cap.surface else { panic!("planar top"); };
    assert!((frame.origin.z - 5.).abs() < 1e-12);
    // Inspect actual ordered edge/coedge ownership, not just the face count.
    // At least one top corner has three independent stationary side planes:
    // their only common displacement is zero, contradicting the cap shift.
    assert!(pulled.vertices.iter().filter(|v| (v.position.z - 5.).abs() < 1e-12).any(|v| {
        let sides: Vec<_> = pulled.faces.iter().filter(|f| f.id != top).filter_map(|f| {
            let ring = pulled.loops.iter().find(|l| f.outer_loop.as_ref() == Some(&l.id)).unwrap();
            let incident = ring.coedges.iter().any(|cid| {
                let use_ = pulled.coedges.iter().find(|c| &c.id == cid).unwrap();
                let edge = pulled.edges.iter().find(|e| use_.edge == e.id).unwrap();
                edge.start == v.id || edge.end == v.id
            });
            let Surface3D::Plane { frame } = f.surface else { panic!("planar side"); };
            incident.then_some(frame.normal)
        }).collect();
        sides.iter().enumerate().any(|(i, a)| {
            sides.iter().enumerate().skip(i + 1).any(|(j, b)| {
                sides.iter().skip(j + 1).any(|c| a.dot(b.cross(*c)).abs() > 0.01)
            })
        }) && sides.iter().any(|n| (n.z * 0.5).abs() > 0.01)
    }));
    let archive = s.export_checkpoint_json().unwrap();
    let revision = s.revision();
    for edit in [
        KernelCommandV2::OffsetFace { target: target.clone(), signed_distance: 0.5 },
        KernelCommandV2::PushPullWithMode {
            target, signed_distance: -0.25, mode: KernelPushPullModeV2::Extend,
        },
    ] {
        let err = s.execute(KernelCommandV2::Preview {
            owner: "inconsistent-pulled-star".into(),
            base_revision: revision,
            edit: Box::new(edit),
        }).unwrap_err();
        assert!(err.to_string().contains("owned support constraints"), "{err}");
        assert_eq!(s.export_checkpoint_json().unwrap(), archive);
    }
}

#[test]
fn direct_edits_on_a_compatible_support_star_remain_exact() {
    use crate::brep::v2::command::{EdgeTargetV2, FaceTargetV2, KernelPushPullModeV2};

    let mut s = KernelSessionV2::new("compatible-support-edits").unwrap();
    let host = BodyId("host".into());
    s.execute(KernelCommandV2::Box {
        id: host.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4., depth: 4., height: 4.,
    }).unwrap();
    let target = FaceTargetV2 { body: host.clone(), face: crate::brep::v2::FaceId("f1".into()) };
    s.execute(KernelCommandV2::OffsetFace {
        target: target.clone(), signed_distance: 0.5,
    }).unwrap();
    let b = s.body(&id("host")).unwrap();
    super::super::validate::validate(b, 1e-9).unwrap();
    assert_eq!(b.vertices.iter().filter(|v| v.position.z == 4.5).count(), 4);
    s.execute(KernelCommandV2::PushPullWithMode {
        target, signed_distance: -0.25, mode: KernelPushPullModeV2::Extend,
    }).unwrap();
    let b = s.body(&id("host")).unwrap();
    super::super::validate::validate(b, 1e-9).unwrap();
    assert_eq!(b.vertices.iter().filter(|v| v.position.z == 4.25).count(), 4);
    let bottom = &b.vertices.iter().find(|v| v.position == Vec3::zero()).unwrap().id;
    let top = &b.vertices.iter().find(|v| v.position == Vec3::new(0., 0., 4.25)).unwrap().id;
    let edge = b.edges.iter().find(|e|
        (&e.start == bottom && &e.end == top) || (&e.end == bottom && &e.start == top)
    ).unwrap().id.clone();
    s.execute(KernelCommandV2::MoveEdge {
        target: EdgeTargetV2 { body: host, edge },
        local_displacement: Vec3::new(0.25, 0.125, 0.),
    }).unwrap();
    let b = s.body(&id("host")).unwrap();
    super::super::validate::validate(b, 1e-9).unwrap();
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
    for x in [0.25, 4.] {
        for y in [0.125, 4.] {
            for z in [0., 4.25] {
                assert_eq!(b.vertices.iter().filter(|v| v.position == Vec3::new(x,y,z)).count(), 1);
            }
        }
    }
    let mass = super::super::measure::measure(b).unwrap();
    assert!((mass.volume - 3.75 * 3.875 * 4.25).abs() < 1e-9);
}

#[test]
fn edge_collapse_horizontal_box_to_triangular_prism_preview_commit_undo_redo() {
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;

    let mut s = KernelSessionV2::new("edge-collapse-horiz").unwrap();
    let host = BodyId("host".into());
    s.execute(KernelCommandV2::Box {
        id: host.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 4.,
        height: 4.,
    })
    .unwrap();
    let top_right_edge = s
        .body(&id("host"))
        .unwrap()
        .edges
        .iter()
        .find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if (start.x - 4.).abs() < 1e-6
                    && (end.x - 4.).abs() < 1e-6
                    && (start.z - 4.).abs() < 1e-6
                    && (end.z - 4.).abs() < 1e-6 =>
            {
                Some(e.id.clone())
            }
            _ => None,
        })
        .unwrap();

    let lease = preview(
        &mut s,
        "collapse top-right edge left",
        KernelCommandV2::TransformSubobject {
            target: SubobjectTargetV2::Edge {
                body: id("host"),
                edge: top_right_edge,
            },
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::new(-4., 0., 0.),
            },
        },
    )
    .unwrap();
    let change = changed(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap());
    let prism = s.body(&id("host")).unwrap().clone();
    assert_eq!(prism.faces.len(), 5);
    super::super::validate::validate(&prism, 1e-6).unwrap();
    let vol = measure::measure(&prism).unwrap().volume;
    assert!((vol - 32.0).abs() < 1e-6, "expected volume 32.0, got {vol}");
    assert!(
        change.topology.deleted.iter().any(|r| matches!(r.entity, TopologyId::Face(_))),
        "expected collapsed top face in evolution.deleted"
    );
    assert!(
        !change.topology.merged.is_empty(),
        "expected merged vertices/edges in evolution.merged"
    );

    s.execute(KernelCommandV2::Undo {}).unwrap();
    let restored = s.body(&id("host")).unwrap();
    assert_eq!(restored.faces.len(), 6);
    assert!((measure::measure(restored).unwrap().volume - 64.0).abs() < 1e-6);

    s.execute(KernelCommandV2::Redo {}).unwrap();
    let redone = s.body(&id("host")).unwrap();
    assert_eq!(redone.faces.len(), 5);
    assert!((measure::measure(redone).unwrap().volume - 32.0).abs() < 1e-6);
}

#[test]
fn edge_collapse_vertical_box_to_right_wedge() {
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;

    let mut s = KernelSessionV2::new("edge-collapse-vert").unwrap();
    let host = BodyId("host".into());
    s.execute(KernelCommandV2::Box {
        id: host.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 4.,
        height: 4.,
    })
    .unwrap();
    let top_right_edge = s
        .body(&id("host"))
        .unwrap()
        .edges
        .iter()
        .find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if (start.x - 4.).abs() < 1e-6
                    && (end.x - 4.).abs() < 1e-6
                    && (start.z - 4.).abs() < 1e-6
                    && (end.z - 4.).abs() < 1e-6 =>
            {
                Some(e.id.clone())
            }
            _ => None,
        })
        .unwrap();

    s.execute(KernelCommandV2::TransformSubobject {
        target: SubobjectTargetV2::Edge {
            body: id("host"),
            edge: top_right_edge,
        },
        transform: BatchTransformV2::Move {
            world_displacement: Vec3::new(0., 0., -4.),
        },
    })
    .unwrap();
    let wedge = s.body(&id("host")).unwrap();
    assert_eq!(wedge.faces.len(), 5);
    super::super::validate::validate(wedge, 1e-6).unwrap();
    let vol = measure::measure(wedge).unwrap().volume;
    assert!((vol - 32.0).abs() < 1e-6, "expected wedge volume 32.0, got {vol}");
}

#[test]
fn gumball_edge_collapse_preserves_remote_holed_prism_caps() {
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;
    use crate::brep::v2::sweep_extrude::ProfileSegment;
    use super::session_document::AuthoredProfileV2;

    fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
        points.iter().copied()
            .zip(points.iter().copied().cycle().skip(1))
            .map(|(start, end)| ProfileSegment::Line { start, end })
            .collect()
    }
    let outer = ring(&[[0., 0.], [10., 0.], [10., 10.], [0., 10.]]);
    let mut s = KernelSessionV2::new("edge-collapse-holed-caps").unwrap();
    let setup = |s: &mut KernelSessionV2, name: &str, hole: &[[f64; 2]]| {
        s.execute(KernelCommandV2::ExtrudeProfile {
            id: BodyId(name.into()),
            profile: AuthoredProfileV2 {
                frame: RigidPlacement::try_from(Plane::xy()).unwrap(),
                outer: outer.clone(),
                holes: if hole.is_empty() { vec![] } else { vec![ring(hole)] },
            },
            displacement: Vec3::new(0., 0., 2.),
        }).unwrap();
        let body = s.body(&id(name)).unwrap();
        let vertical_edge = |y| body.edges.iter().find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if start.x == 10. && end.x == 10. && start.y == y && end.y == y
                    && (start.z - end.z).abs() == 2. => Some(e.id.clone()),
            _ => None,
        }).unwrap();
        let (moving, kept) = (vertical_edge(0.), vertical_edge(10.));
        (KernelCommandV2::TransformSubobject {
            target: SubobjectTargetV2::Edge { body: id(name), edge: moving.clone() },
            transform: BatchTransformV2::Move { world_displacement: Vec3::new(0., 10., 0.) },
        }, moving, kept)
    };

    let (control, _, _) = setup(&mut s, "control", &[]);
    s.execute(control).unwrap();
    assert!((measure::measure(s.body(&id("control")).unwrap()).unwrap().volume - 100.).abs() < 1e-8);

    // This hole survives the same diagonal cut boundary y=x, with a
    // strictly positive clearance. The other fixture's hole does not.
    let (motion, moving, kept) = setup(&mut s, "valid", &[[2., 6.], [2., 7.], [3., 7.], [3., 6.]]);
    let (bad, _, _) = setup(&mut s, "outside", &[[6., 2.], [6., 3.], [7., 3.], [7., 2.]]);
    let cp = s.export_checkpoint_json().unwrap();
    assert!(preview(&mut s, "hole outside surviving face", bad).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    let before = s.body(&id("valid")).unwrap().clone();
    assert!((measure::measure(&before).unwrap().volume - 198.).abs() < 1e-8);
    let hole_loops = |b: &BrepBodyV2| b.faces.iter().filter(|f| !f.inner_loops.is_empty())
        .map(|f| (f.id.clone(), f.inner_loops.clone())).collect::<Vec<_>>();

    let lease = preview(&mut s, "collapse edge without touching the hole", motion).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    let change = changed(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap());
    let body = s.body(&id("valid")).unwrap();
    super::super::validate::validate(body, 1e-6).unwrap();
    assert_eq!((body.vertices.len(), body.edges.len(), body.faces.len()), (14, 21, 9));
    assert_eq!(hole_loops(body), hole_loops(&before));
    assert_eq!(hole_loops(body).len(), 2);
    for v in before.vertices.iter().filter(|v| v.position.x == 2. || v.position.x == 3.) {
        assert!(body.vertices.iter().any(|w| w.id == v.id && w.position == v.position));
    }
    assert!(change.topology.merged.iter().any(|merge| {
        merge.into.entity == TopologyId::Edge(kept.clone())
            && merge.from.iter().any(|r| r.entity == TopologyId::Edge(moving.clone()))
    }));
    assert!((measure::measure(body).unwrap().volume - 98.).abs() < 1e-8);
    let after = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("edge-collapse-holed-cold", &after).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), after);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id("valid")).unwrap(), &before);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id("valid")).unwrap(), body);
}

#[test]
fn edge_collapse_preserves_remote_analytic_circle_hole() {
    use super::session_document::AuthoredProfileV2;
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;
    use crate::brep::v2::sweep_extrude::ProfileSegment;
    use crate::brep::v2::{PCurve2D, Surface3D};
    use std::f64::consts::{FRAC_PI_4, PI, TAU};

    let square = [[0., 0.], [10., 0.], [10., 10.], [0., 10.]];
    let mut s = KernelSessionV2::new("edge-collapse-analytic-bore").unwrap();
    let install = |s: &mut KernelSessionV2, name: &str, center| {
        s.execute(KernelCommandV2::ExtrudeProfile {
            id: BodyId(name.into()),
            profile: AuthoredProfileV2 {
                frame: RigidPlacement::try_from(Plane::xy()).unwrap(),
                outer: square.iter().zip(square.iter().cycle().skip(1))
                    .map(|(&start, &end)| ProfileSegment::Line { start, end }).collect(),
                holes: vec![vec![ProfileSegment::Arc {
                    center, radius: 0.5, start_angle: FRAC_PI_4, sweep_angle: -TAU,
                }]],
            },
            displacement: Vec3::new(0., 0., 2.),
        }).unwrap();
        let body = s.body(&id(name)).unwrap();
        validate::validate(body, GEOMETRY_TOLERANCE).unwrap();
        let edge = body.edges.iter().find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if start.x == 10. && end.x == 10. && start.y == 0. && end.y == 0.
                    && (end.z - start.z).abs() == 2. => Some(e.id.clone()),
            _ => None,
        }).unwrap();
        KernelCommandV2::TransformSubobject {
            target: SubobjectTargetV2::Edge { body: id(name), edge },
            transform: BatchTransformV2::Move { world_displacement: Vec3::new(0., 10., 0.) },
        }
    };
    let motion = install(&mut s, "valid-bore", [2., 7.]);
    // Both arc endpoints are inside y >= x after collapse, but the
    // circular span meets and crosses y = x. Endpoint-only trim is wrong.
    let crossing = install(&mut s, "crossing-bore", [4., 4.5]);
    let original = s.body(&id("valid-bore")).unwrap().clone();
    assert_eq!((original.vertices.len(), original.edges.len(), original.faces.len()), (12, 18, 8));
    assert!((measure::measure(&original).unwrap().volume - (200. - PI / 2.)).abs() < 1e-8);
    let checkpoint = s.export_checkpoint_json().unwrap();

    let lease = preview(&mut s, "collapse outer edge, retain analytic bore", motion).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
    let change = changed(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap());
    let body = s.body(&id("valid-bore")).unwrap().clone();
    validate::validate(&body, GEOMETRY_TOLERANCE).unwrap();
    assert_eq!((body.vertices.len(), body.edges.len(), body.faces.len()), (10, 15, 7));
    let mass = measure::measure(&body).unwrap();
    assert!((mass.volume - (100. - PI / 2.)).abs() < 1e-8);
    assert!((mass.area - (140. + 20. * 2_f64.sqrt() + 1.5 * PI)).abs() < 1e-8);
    let arcs: Vec<_> = original.edges.iter().filter(|e| matches!(e.curve, Curve3D::Arc { .. })).collect();
    assert_eq!(arcs.len(), 4);
    for e in &arcs {
        assert!(body.edges.iter().any(|kept| kept == *e));
    }
    for pair in arcs.chunks_exact(2) {
        // Same undirected endpoint pair, different exact arc supports.
        assert_ne!(pair[0].curve, pair[1].curve);
        assert!(pair[0].start == pair[1].end && pair[0].end == pair[1].start);
    }
    assert_eq!(change.topology.merged.iter().filter(|m| matches!(&m.into.entity, TopologyId::Edge(_))).count(), 1);
    let curved_uv: Vec<_> = original.coedges.iter()
        .filter(|c| matches!(c.pcurve, PCurve2D::Arc { .. })).collect();
    assert_eq!(curved_uv.len(), 4);
    for c in curved_uv {
        assert!(body.coedges.contains(c), "original curved pcurve changed: {:?}", c.id);
    }
    for f in &original.faces {
        match f.surface {
            Surface3D::ExtrudedSurface { .. } => assert!(body.faces.contains(f)),
            Surface3D::Plane { .. } if !f.inner_loops.is_empty() => {
                let kept = body.faces.iter().find(|g| g.id == f.id).unwrap();
                assert_eq!(kept.surface, f.surface);
                assert_eq!(kept.inner_loops, f.inner_loops);
                assert_eq!(kept.orientation, f.orientation);
            }
            _ => {}
        }
    }
    let checkpoint = s.export_checkpoint_json().unwrap();
    let refused = preview(&mut s, "analytic bore crosses surviving diagonal", crossing).unwrap_err();
    assert!(matches!(&refused, KernelSessionErrorV2::Geometry(
        BrepV2Error::InvalidParameter { field: "profile", reason })
        if reason == "loops touch, overlap, or intersect"), "{refused:?}");
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-analytic-bore", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id("valid-bore")).unwrap(), &original);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id("valid-bore")).unwrap(), &body);
}

#[test]
fn edge_collapse_does_not_discard_unselected_hole_of_open_face() {
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;
    use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
    use crate::brep::v2::{ShellKind, Surface3D};

    fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
        points.iter().copied().zip(points.iter().copied().cycle().skip(1))
            .map(|(start, end)| ProfileSegment::Line { start, end }).collect()
    }
    let setup = |s: &mut KernelSessionV2, name: &str, holed: bool| {
        let body = BodyId(name.into());
        let mut open = create_extrude_profile(
            body.clone(),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: ring(&[[0., 0.], [10., 0.], [10., 10.], [0., 10.]]),
                holes: if holed {
                    vec![ring(&[[2., 6.], [2., 7.], [3., 7.], [3., 6.]])]
                } else {
                    vec![]
                },
            },
            Vec3::new(0., 0., 2.),
            GEOMETRY_TOLERANCE,
        ).unwrap();

        // Authentic two-face open B-Rep: keep the upper cap and its x=0
        // neighbor, with the shared edge, pcurves and topology intact.
        open.faces.retain(|f| f.id.0 == "top" || matches!(
            f.surface, Surface3D::Plane { frame } if frame.normal.x < -0.99
                && frame.origin.x == 0.
        ));
        assert_eq!(open.faces.len(), 2);
        open.loops.retain(|l| open.faces.iter().any(|f|
            f.outer_loop.as_ref() == Some(&l.id) || f.inner_loops.contains(&l.id)
        ));
        open.coedges.retain(|c| open.loops.iter().any(|l| l.coedges.contains(&c.id)));
        let coedges: std::collections::BTreeSet<_> =
            open.coedges.iter().map(|c| c.id.clone()).collect();
        for c in &mut open.coedges {
            if c.twin.as_ref().is_some_and(|t| !coedges.contains(t)) {
                c.twin = None;
            }
        }
        open.edges.retain(|e| open.coedges.iter().any(|c| c.edge == e.id));
        open.vertices.retain(|v| open.edges.iter().any(|e| e.start == v.id || e.end == v.id));
        open.shells[0].faces = open.faces.iter().map(|f| f.id.clone()).collect();
        open.shells[0].kind = ShellKind::Open;
        validate::validate(&open, GEOMETRY_TOLERANCE).unwrap();
        let edge = open.edges.iter().find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if start.x == 10. && end.x == 10. && start.z == 2. && end.z == 2. =>
                Some(e.id.clone()),
            _ => None,
        }).unwrap();
        s.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&open).unwrap(),
        }).unwrap();
        (open, KernelCommandV2::TransformSubobject {
            target: SubobjectTargetV2::Edge { body: id(name), edge },
            transform: BatchTransformV2::Move { world_displacement: Vec3::new(-10., 0., 0.) },
        })
    };

    let mut s = KernelSessionV2::new("edge-collapse-open-caps").unwrap();
    let (_, control) = setup(&mut s, "unholed", false);
    s.execute(control).unwrap();
    let remaining = s.body(&id("unholed")).unwrap();
    assert_eq!((remaining.faces.len(), remaining.edges.len()), (1, 4));
    validate::validate(remaining, GEOMETRY_TOLERANCE).unwrap();

    let (before, motion) = setup(&mut s, "holed", true);
    assert_eq!(before.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>(), 1);
    let checkpoint = s.export_checkpoint_json().unwrap();
    let attempted = preview(&mut s, "collapse boundary of open holed cap", motion);
    match attempted {
        Ok(lease) => {
            s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
            let result = s.body(&id("holed")).unwrap();
            panic!("collapse published: {} faces, {} inner loops", result.faces.len(),
                result.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>());
        }
        Err(KernelSessionErrorV2::Geometry(BrepV2Error::InvalidParameter { field, reason })) => {
            assert_eq!(field, "transform_edge");
            assert_eq!(reason, "transform collapses a face that owns an inner loop");
        }
        Err(other) => panic!("unexpected collapse result: {other:?}"),
    }
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(s.body(&id("holed")).unwrap(), &before);
}

#[test]
fn edge_collapse_rejects_zero_volume_solid() {
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;

    let mut s = KernelSessionV2::new("edge-collapse-reject").unwrap();
    let host = BodyId("host".into());
    s.execute(KernelCommandV2::Box {
        id: host.clone(),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 4.,
        height: 4.,
    })
    .unwrap();
    let top_right_edge = s
        .body(&id("host"))
        .unwrap()
        .edges
        .iter()
        .find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if (start.x - 4.).abs() < 1e-6
                    && (end.x - 4.).abs() < 1e-6
                    && (start.z - 4.).abs() < 1e-6
                    && (end.z - 4.).abs() < 1e-6 =>
            {
                Some(e.id.clone())
            }
            _ => None,
        })
        .unwrap();

    s.execute(KernelCommandV2::TransformSubobject {
        target: SubobjectTargetV2::Edge {
            body: id("host"),
            edge: top_right_edge,
        },
        transform: BatchTransformV2::Move {
            world_displacement: Vec3::new(-4., 0., 0.),
        },
    })
    .unwrap();
    let before = snapshot(&s);
    let ridge_edge = s
        .body(&id("host"))
        .unwrap()
        .edges
        .iter()
        .find_map(|e| match e.curve {
            Curve3D::Line { start, end }
                if (start.x - 0.).abs() < 1e-6
                    && (end.x - 0.).abs() < 1e-6
                    && (start.z - 4.).abs() < 1e-6
                    && (end.z - 4.).abs() < 1e-6 =>
            {
                Some(e.id.clone())
            }
            _ => None,
        })
        .unwrap();
    assert!(s
        .execute(KernelCommandV2::TransformSubobject {
            target: SubobjectTargetV2::Edge {
                body: id("host"),
                edge: ridge_edge,
            },
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::new(0., 0., -4.),
            },
        })
        .is_err());
    assert_eq!(snapshot(&s), before);
}

#[test]
fn transform_subobjects_multi_body_is_atomic_single_undo() {
    use crate::brep::v2::command::SubobjectTargetV2;
    use crate::brep::v2::session::session_batch_types::BatchTransformV2;
    use crate::brep::v2::types::Surface3D;

    let mut s = KernelSessionV2::new("multi-subobj-undo").unwrap();
    for (name, ox) in [("a", 0.0), ("b", 10.0)] {
        s.execute(KernelCommandV2::Box {
            id: BodyId(name.into()),
            placement: RigidPlacement::try_from(Plane {
                origin: Vec3::new(ox, 0.0, 0.0),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_y(),
                normal: Vec3::unit_z(),
            })
            .unwrap(),
            width: 2.0,
            depth: 2.0,
            height: 2.0,
        })
        .unwrap();
    }
    let before_entities = snapshot(&s).3;
    let before_depths = s.history_depths();
    let top_face = |sess: &KernelSessionV2, name: &str| {
        sess.body(&id(name))
            .unwrap()
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.z > 0.9))
            .unwrap()
            .id
            .clone()
    };
    let fa = top_face(&s, "a");
    let fb = top_face(&s, "b");
    s.execute(KernelCommandV2::TransformSubobjects {
        targets: vec![
            SubobjectTargetV2::Face {
                body: id("a"),
                face: fa,
            },
            SubobjectTargetV2::Face {
                body: id("b"),
                face: fb,
            },
        ],
        transform: BatchTransformV2::Move {
            world_displacement: Vec3::new(0.0, 0.0, 1.5),
        },
    })
    .unwrap();
    assert_eq!(s.history_depths(), (before_depths.0 + 1, 0));
    for name in ["a", "b"] {
        let max_z = s
            .body(&id(name))
            .unwrap()
            .vertices
            .iter()
            .map(|v| v.position.z)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((max_z - 3.5).abs() < 1e-6, "body {name} max_z={max_z}");
    }
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.history_depths(), (before_depths.0, 1));
    assert_eq!(snapshot(&s).3, before_entities);
}
