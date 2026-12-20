use super::*;
use crate::brep::v2::{
    fillet::shell_open_faces::shell_open_faces,
    measure::measure,
    primitives::create_box,
    step_io::{read_step, write_step, StepSchema},
};

const T: f64 = 1e-9;
fn select(b: &BrepBodyV2, n: Vec3, x: f64) -> FaceId {
    b.faces
        .iter()
        .find(|f| normal(f, OP).ok() == Some(n) && frame(f, OP).unwrap().origin.x == x)
        .unwrap()
        .id
        .clone()
}
fn wall() -> (BrepBodyV2, FaceId, FaceId, FaceId) {
    let b = create_box(
        BodyId("portal-proof".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        6.,
        4.,
        3.,
    )
    .unwrap();
    let top = b
        .faces
        .iter()
        .find(|f| normal(f, OP).ok() == Some(Vec3::unit_z()))
        .unwrap()
        .id
        .clone();
    let b = shell_open_faces(&b, std::slice::from_ref(&top), 0.25, T)
        .unwrap()
        .body;
    let a = select(&b, Vec3::unit_x(), 6.);
    let z = select(&b, -Vec3::unit_x(), 5.75);
    (b, a, z, top)
}
fn rectangle(b: &BrepBodyV2, id: &FaceId, y0: f64, y1: f64, z0: f64, z1: f64) -> [Uv; 4] {
    let chart = Chart::new(b.faces.iter().find(|f| &f.id == id).unwrap()).unwrap();
    [[y0, z0], [y1, z0], [y1, z1], [y0, z1]]
        .map(|[y, z]| chart.project(Vec3::new(6., y, z)).unwrap())
}
fn apex<'a>(b: &'a BrepBodyV2, id: &FaceId) -> &'a Face {
    b.faces.iter().find(|f| &f.id == id).unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "{a:?} != {b:?}")
}
fn receipt(dir: &BrepBodyV2, older: &BrepBodyV2, evolution: &TopologyEvolution) {
    assert_eq!(evolution.preserved, same_ids(older).preserved);
    assert_eq!(evolution.created.len(), 54);
    assert!(
        evolution.split.is_empty() && evolution.merged.is_empty() && evolution.deleted.is_empty()
    );
    assert!(dir.loops.starts_with(&older.loops));
    assert!(dir.vertices.starts_with(&older.vertices));
    assert!(dir.coedges.starts_with(&older.coedges));
    assert!(dir.edges.starts_with(&older.edges));
    assert_eq!(dir.id, older.id);
}
fn exchange(b: &BrepBodyV2, k: &str) {
    for (schema, p) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
        let text = write_step(b, schema).unwrap_or_else(|e| panic!("{k} AP{p} {e:?}"));
        assert_eq!(&read_step(&text).unwrap(), b);
        assert!(text.contains("MANIFOLD_SOLID_BREP(") && !text.contains("FACETED_BREP("));
    }
}

#[test]
fn wave_b_planar_wall_opening_sequential_windows_preserve_each_old_rim_and_roundtrip() {
    let (b, a, z, top) = wall();
    let first = rectangle(&b, &a, 0.75, 1.5, 1., 2.);
    let s = cut_planar_wall_opening(&b, &a, &z, &first, LoopId("east-window-a".into()), T).unwrap();
    near(measure(&s.body).unwrap().volume, 18.875);
    receipt(&s.body, &b, &s.evolution);
    assert_eq!(apex(&s.body, &top), apex(&b, &top));
    exchange(&s.body, "window1");
    let second = rectangle(&s.body, &a, 2.5, 3.25, 1., 2.);
    let r = cut_planar_wall_opening(&s.body, &a, &z, &second, LoopId("east-window-b".into()), T)
        .unwrap();
    let mut reordered = second;
    reordered.reverse();
    reordered.rotate_left(2);
    assert_eq!(
        cut_planar_wall_opening(
            &s.body,
            &a,
            &z,
            &reordered,
            LoopId("east-window-b".into()),
            T
        )
        .unwrap(),
        r
    );
    receipt(&r.body, &s.body, &r.evolution);
    assert_eq!(apex(&r.body, &top), apex(&b, &top));
    for id in [&a, &z] {
        let old = &apex(&s.body, id).inner_loops;
        let new = &apex(&r.body, id).inner_loops;
        assert_eq!((old.len(), new.len()), (1, 2));
        assert_eq!(&new[0], &old[0]);
    }
    let holes = r
        .body
        .faces
        .iter()
        .map(|f| f.inner_loops.len())
        .sum::<usize>();
    assert_eq!(holes, 5);
    assert_eq!(r.body.faces.len(), 19);
    assert_eq!(
        r.body.vertices.len() as isize - r.body.edges.len() as isize + r.body.faces.len() as isize
            - holes as isize,
        -2
    );
    assert_eq!(
        (r.body.shells.len(), r.body.shells[0].kind),
        (1, ShellKind::Outer)
    );
    let m = measure(&r.body).unwrap();
    near(m.volume, 18.6875);
    near(m.area, 156.25);
    exchange(&r.body, "window2");
}

#[test]
fn wave_b_planar_wall_opening_refuses_old_hole_overlap_and_swallowing() {
    let (b, a, z, _) = wall();
    let first = rectangle(&b, &a, 0.75, 1.5, 1., 2.);
    let s = cut_planar_wall_opening(&b, &a, &z, &first, LoopId("old-window".into()), T)
        .unwrap()
        .body;
    let before = s.clone();
    for p in [
        rectangle(&s, &a, 0.5, 2., 0.75, 2.25), // Encloses old rim without crossing its boundary.
        rectangle(&s, &a, 1.25, 1.75, 1.25, 1.75),
        rectangle(&s, &a, 1.5 + 1e-11, 2., 1.25, 1.75), // Touches the protected tolerance band.
    ] {
        assert!(
            matches!(cut_planar_wall_opening(&s,&a,&z,&p,LoopId("bad-window".into()),T),Err(BrepV2Error::UnsupportedDegeneracy{reason,..}) if reason.contains("existing rim"))
        );
    }
    let other = rectangle(&s, &a, 2.5, 3.25, 1., 2.);
    assert!(matches!(
        cut_planar_wall_opening(&s, &a, &z, &other, LoopId("old-window".into()), T),
        Err(BrepV2Error::DuplicateId(_))
    ));
    assert_eq!(before, s);
}

#[test]
fn wave_b_planar_wall_opening_refuses_apparent_pair_when_prism_crosses_a_third_face() {
    let (b, a, z, top) = wall();
    let west = select(&b, -Vec3::unit_x(), 0.);
    let portal = rectangle(&b, &a, 1., 2., 1., 2.);
    let new = || LoopId("incorrect-wall".into());
    assert!(
        matches!(cut_planar_wall_opening(&b,&a,&west,&portal,new(),T),Err(BrepV2Error::UnsupportedDegeneracy{reason,..}) if reason.contains("third face"))
    );
    assert!(
        matches!(cut_planar_wall_opening(&b,&a,&top,&portal,new(),T),Err(BrepV2Error::UnsupportedGeometry{reason,..}) if reason.contains("opposed"))
    );
    assert!(cut_planar_wall_opening(&b, &a, &a, &portal, new(), T).is_err());
    let mut broken = b.clone();
    broken.coedges[0].twin = None;
    assert!(cut_planar_wall_opening(&broken, &a, &z, &portal, new(), T).is_err());
    let tangent = rectangle(&b, &a, 1., 2., 0.25, 1.);
    assert!(cut_planar_wall_opening(&b, &a, &z, &tangent, new(), T).is_err());
}

#[test]
fn wave_b_planar_wall_opening_command_owns_both_rims_across_cold_redo() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    use serde_json::{json, Value};

    let (stock, a, z, _) = wall();
    let key = EntityIdV2::from(&stock.id);
    let mut live = KernelSessionV2::new("portal-document").unwrap();
    live.import_bodies_atomic_at(0, vec![stock.clone()])
        .unwrap();
    let wire = |y0, y1, id: &str| {
        json!({
            "type": "cut_planar_wall_opening", "body": stock.id,
            "entry_face": a, "exit_face": z, "profile": rectangle(&stock, &a, y0, y1, 1., 2.),
            "new_outer_rim": id
        })
    };
    let first = wire(0.75, 1.5, "unique-first-rim");
    let second = wire(2.5, 3.25, "unique-second-rim");
    let decode = |v: &Value| {
        let cmd: KernelCommandV2 = serde_json::from_value(v.clone()).unwrap();
        assert!(cmd.is_mutating());
        assert_eq!(serde_json::to_value(&cmd).unwrap(), *v);
        cmd
    };
    let mut missing = first.clone();
    missing.as_object_mut().unwrap().remove("exit_face");
    let mut typo = first.clone();
    typo["entryFace"] = typo["entry_face"].clone();
    let mut bad_uv = first.clone();
    bad_uv["profile"][0] = json!([0., 1., 2.]);
    for malformed in [missing, typo, bad_uv, json!([first.clone()])] {
        assert!(serde_json::from_value::<KernelCommandV2>(malformed).is_err());
    }
    let mut before = stock.clone();
    let mut states = vec![];
    for (i, v) in [&first, &second].into_iter().enumerate() {
        let target = live.execute_at(1 + i as u64, decode(v)).unwrap();
        let KernelOutputV2::Edited { change } = target.output else {
            panic!("expected an exact body edit");
        };
        let after = live.body(&key).unwrap().clone();
        receipt(&after, &before, &change.topology);
        assert_eq!(apex(&after, &a).inner_loops.len(), i + 1);
        assert_eq!(apex(&after, &z).inner_loops.len(), i + 1);
        states.push(after.clone());
        before = after;
    }
    assert_eq!(live.revision(), 3);
    live.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(live.body(&key).unwrap(), &states[0]);
    let after_undo = live.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-portals", &after_undo).unwrap();
    // The old opening cannot be overwritten by a fresh ID; rerunning the
    // undone second command cannot recycle the now-reserved topology either.
    for invalid in [wire(0.75, 1.5, "overlaps-rim"), second.clone()] {
        for _ in 0..2 {
            assert!(cold.execute(decode(&invalid)).is_err());
            assert_eq!(cold.export_checkpoint_json().unwrap(), after_undo);
        }
    }
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &states[1]);
    near(measure(&states[1]).unwrap().volume, 18.6875);
    exchange(cold.body(&key).unwrap(), "cold-window2");
}

#[test]
fn wave_b_planar_window_in_asymmetric_double_open_shell() {
    use crate::brep::v2::fillet::shell_offset::{
        shell_solid_with_supports_and_openings, ShellSupportDistancesV2,
    };
    let stock = create_box(
        BodyId("asymmetric-elevator-core".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        6.,
        4.,
        2.,
    )
    .unwrap();
    let selected: Vec<_> = stock
        .faces
        .iter()
        .filter(|f| normal(f, OP).unwrap().z.abs() == 1.)
        .map(|f| f.id.clone())
        .collect();
    let rows: Vec<_> = stock
        .faces
        .iter()
        .map(|f| {
            let n = normal(f, OP).unwrap();
            let (inward, outward) = if n.x > 0. {
                (0.25, 0.125)
            } else if n.x < 0. {
                (0.125, 0.25)
            } else if n.y > 0. {
                (0., 0.25)
            } else if n.y < 0. {
                (0.375, 0.125)
            } else {
                (0., 0.)
            };
            ShellSupportDistancesV2 {
                face: f.id.clone(),
                inward,
                outward,
            }
        })
        .collect();
    let shell = shell_solid_with_supports_and_openings(&stock, &selected, &rows, T)
        .unwrap()
        .body;
    near(measure(&shell).unwrap().volume, 15.);
    let entry = select(&shell, Vec3::unit_x(), 6.125);
    let exit = select(&shell, -Vec3::unit_x(), 5.75);
    let chart = Chart::new(apex(&shell, &entry)).unwrap();
    let profile = [[1., 0.5], [2.5, 0.5], [2.5, 1.5], [1., 1.5]]
        .map(|[y, z]| chart.project(Vec3::new(6.125, y, z)).unwrap());
    let result = cut_planar_wall_opening(
        &shell,
        &entry,
        &exit,
        &profile,
        LoopId("east-service-window".into()),
        T,
    )
    .unwrap();
    receipt(&result.body, &shell, &result.evolution);
    for old_aperture in selected {
        assert_eq!(
            apex(&result.body, &old_aperture),
            apex(&shell, &old_aperture)
        );
    }
    let m = measure(&result.body).unwrap();
    near(m.volume, 15. - 0.375 * 1.5);
    near(m.area, 95. - 2. * 1.5 + 0.375 * 5.);
    exchange(&result.body, "asymmetric shell window AP214 and AP242");
}
