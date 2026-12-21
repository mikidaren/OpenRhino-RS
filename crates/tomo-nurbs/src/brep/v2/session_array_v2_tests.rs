use super::*;
use tomo_geom::Plane;

fn bid(s: impl Into<String>) -> BodyId {
    BodyId(s.into())
}
fn eid(s: impl Into<String>) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn fresh() -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("array tests").unwrap();
    s.execute(KernelCommandV2::Box {
        id: bid("stock"),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 2.,
        depth: 3.,
        height: 4.,
    })
    .unwrap();
    s
}
fn array_linear(names: &[&str], step: Vec3) -> KernelCommandV2 {
    KernelCommandV2::ArrayLinear {
        body: bid("stock"),
        new_bodies: names.iter().map(|n| bid(*n)).collect(),
        world_step: step,
    }
}
fn snapshot(s: &KernelSessionV2) -> Vec<(EntityIdV2, KernelEntityV2)> {
    s.entities()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect()
}
fn cold(s: &KernelSessionV2) -> KernelSessionV2 {
    let checkpoint = s.export_checkpoint_json().unwrap();
    let c = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
    assert_eq!(c.export_checkpoint_json().unwrap(), checkpoint);
    c
}

#[test]
fn array_actual_linear_polar_curve_and_cold_atomic_history() {
    let mut s = fresh();
    let source = s.body(&eid("stock")).unwrap().clone();
    let top = topology_refs(&source);
    let base = s.revision();
    let reply = s
        .execute_at(
            base,
            array_linear(&["x1", "x2", "x3"], Vec3::new(5., 0., 0.)),
        )
        .unwrap();
    assert_eq!(reply.revision, base + 1);
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("not an edit")
    };
    assert_eq!(change.upserted, [eid("x1"), eid("x2"), eid("x3")]);
    assert_eq!(change.topology.created.len(), 3 * top.len());
    assert!(change.topology.preserved.is_empty());
    let mut unique_nested_ids = top
        .iter()
        .map(|(_, id)| id.clone())
        .collect::<BTreeSet<_>>();
    for i in 1..=3 {
        let b = s.body(&eid(format!("x{i}"))).unwrap();
        assert_eq!(b.placement.frame().origin, Vec3::new(5. * i as f64, 0., 0.));
        assert!(topology_refs(b).is_disjoint(&top));
        for (_, nested_id) in topology_refs(b) {
            assert!(unique_nested_ids.insert(nested_id));
        }
        assert_eq!(measure::measure(b).unwrap().volume, 24.);
    }
    s.execute(KernelCommandV2::ArrayPolar {
        body: bid("x1"),
        new_bodies: vec![bid("p1"), bid("p2"), bid("p3")],
        world_pivot: Vec3::zero(),
        world_axis: Vec3::unit_z(),
        quarter_turn_step: 1,
    })
    .unwrap();
    for (id, origin, axis) in [
        ("p1", Vec3::new(0., 5., 0.), Vec3::unit_y()),
        ("p2", Vec3::new(-5., 0., 0.), -Vec3::unit_x()),
        ("p3", Vec3::new(0., -5., 0.), -Vec3::unit_y()),
    ] {
        let b = s.body(&eid(id)).unwrap();
        assert_eq!(b.placement.frame().origin, origin);
        assert_eq!(b.placement.frame().x_axis, axis);
    }
    s.execute(KernelCommandV2::Line {
        id: eid("rail"),
        start: Vec3::zero(),
        end: Vec3::new(8., 12., 16.),
    })
    .unwrap();
    s.execute(KernelCommandV2::ArrayCrv {
        body: bid("stock"),
        rail: eid("rail"),
        new_bodies: vec![bid("c1"), bid("c2"), bid("c3"), bid("c4")],
    })
    .unwrap();
    for i in 1..=4 {
        let b = s.body(&eid(format!("c{i}"))).unwrap();
        assert_eq!(b.placement.frame().origin, Vec3::new(2., 3., 4.) * i as f64);
        assert_eq!(b.placement.frame().x_axis, Vec3::unit_x());
    }
    assert_eq!(s.body(&eid("stock")).unwrap(), &source);
    let final_scene = snapshot(&s);
    let mut s = cold(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&eid("c1")).is_none() && s.entity(&eid("c4")).is_none());
    let before = s.export_checkpoint_json().unwrap();
    assert!(s
        .execute(array_linear(&["fresh", "c3"], Vec3::unit_x()))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&s), final_scene);
}

#[test]
fn array_actual_negative_unchanged_and_preview_ids_not_reserved() {
    let mut s = fresh();
    let pristine = s.export_checkpoint_json().unwrap();
    // The first two multiples of binary64 .1 are exact; the third is not.
    // Failure after preparing the earlier copies must leave no history or IDs.
    assert!(s
        .execute(array_linear(
            &["late1", "late2", "late3"],
            Vec3::new(0.1, 0., 0.)
        ))
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), pristine);
    s.execute(array_linear(&["late1", "late2"], Vec3::unit_x()))
        .unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(KernelCommandV2::Move {
        body: bid("stock"),
        world_displacement: Vec3::new(1e8, 0., 0.),
    })
    .unwrap();
    s.execute(KernelCommandV2::Line {
        id: eid("rail"),
        start: Vec3::new(1e8, 0., 0.),
        end: Vec3::new(1e8 + 1., 0., 0.),
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    for cmd in [
        array_linear(&["a", "a"], Vec3::unit_x()),
        array_linear(&["a", "stock"], Vec3::unit_x()),
        array_linear(&["a"], Vec3::zero()),
        array_linear(&["a", "b"], Vec3::new(2f64.powi(-30), 0., 0.)),
        KernelCommandV2::ArrayCrv {
            body: bid("stock"),
            rail: eid("rail"),
            new_bodies: vec![bid("a"), bid("b"), bid("c")],
        },
        KernelCommandV2::ArrayPolar {
            body: bid("stock"),
            new_bodies: vec![bid("a"), bid("b")],
            world_axis: Vec3::unit_z(),
            world_pivot: Vec3::zero(),
            quarter_turn_step: 2,
        },
    ] {
        assert!(s.execute(cmd).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    s.execute(KernelCommandV2::Preview {
        owner: "mouse".into(),
        base_revision: s.revision(),
        edit: Box::new(array_linear(&["a", "b"], Vec3::unit_x())),
    })
    .unwrap();
    let lease = s.active_preview().unwrap().clone();
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(array_linear(&["a", "b"], Vec3::unit_x()))
        .unwrap();
}

#[test]
fn array_actual_hundred_mixed_modeling_edits_and_cold_undo_redo() {
    let mut s = fresh();
    let baseline_refs = topology_refs(s.body(&eid("stock")).unwrap());
    let mut states = vec![snapshot(&s)];
    for i in 0..25 {
        let n = format!("copy{i}");
        let edits = [
            KernelCommandV2::Move {
                body: bid("stock"),
                world_displacement: Vec3::new(4., 0., 0.),
            },
            KernelCommandV2::Rotate {
                body: bid("stock"),
                world_pivot: Vec3::zero(),
                world_axis: Vec3::unit_z(),
                radians: std::f64::consts::FRAC_PI_2,
            },
            array_linear(&[&n], Vec3::new(0., 8., 0.)),
            KernelCommandV2::Remove { entity: eid(&n) },
        ];
        for edit in edits {
            let revision = s.revision();
            s.execute_at(revision, edit).unwrap();
            assert_eq!(s.revision(), revision + 1);
            assert_eq!(topology_refs(s.body(&eid("stock")).unwrap()), baseline_refs);
            states.push(snapshot(&s));
        }
    }
    assert_eq!(states.len(), 101);
    assert_eq!(s.history_depths(), (101, 0));
    let mut s = cold(&s);
    for i in (0..100).rev() {
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(snapshot(&s), states[i]);
    }
    assert_eq!(s.history_depths(), (1, 100));
    let mut s = cold(&s);
    for expected in &states[1..] {
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(&snapshot(&s), expected);
    }
    assert_eq!(s.history_depths(), (101, 0));
    assert!(s.execute(array_linear(&["copy0"], Vec3::unit_x())).is_err());
}
