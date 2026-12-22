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

#[test]
fn move_authored_planar_opening_keeps_all_ids_and_uses_one_cold_undo_frame() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    use serde_json::json;

    let (stock, entry, exit, _) = wall();
    let rim = LoopId("moving-window".into());
    let other = LoopId("fixed-window".into());
    let profile = rectangle(&stock, &entry, 0.75, 1.5, 1., 2.);
    let fixed = rectangle(&stock, &entry, 2.5, 3.25, 1., 2.);
    let wanted = rectangle(&stock, &entry, 1.25, 2., 1., 2.);
    let before = cut_planar_wall_opening(&stock, &entry, &exit, &profile, rim.clone(), T)
        .unwrap()
        .body;
    let before = cut_planar_wall_opening(&before, &entry, &exit, &fixed, other.clone(), T)
        .unwrap()
        .body;
    let key = EntityIdV2::from(&stock.id);
    let mut session = KernelSessionV2::new("move-portal").unwrap();
    session
        .import_bodies_atomic_at(0, vec![before.clone()])
        .unwrap();
    let archive = session.export_checkpoint_json().unwrap();
    let command = |target: &LoopId, out: &FaceId, delta: Uv| {
        json!({
            "type": "move_planar_wall_opening", "body": stock.id,
            "entry_face": entry, "exit_face": out, "outer_rim": target, "displacement": delta,
        })
    };
    let decode = |wire: serde_json::Value| {
        let operation: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
        assert!(operation.is_mutating());
        assert_eq!(serde_json::to_value(&operation).unwrap(), wire);
        operation
    };
    let delta = [wanted[0][0] - profile[0][0], wanted[0][1] - profile[0][1]];
    let overlap = [fixed[0][0] - profile[0][0], fixed[0][1] - profile[0][1]];
    for invalid in [
        command(&rim, &exit, overlap),
        command(&rim, &entry, delta),
        command(&LoopId("unrelated-rim".into()), &exit, delta),
    ] {
        assert!(session.execute_at(1, decode(invalid)).is_err());
        assert_eq!(session.export_checkpoint_json().unwrap(), archive);
    }

    let unchanged = session
        .execute_at(1, decode(command(&rim, &exit, [0., 0.])))
        .unwrap();
    assert_eq!((unchanged.base_revision, unchanged.revision), (1, 1));
    assert_eq!(session.export_checkpoint_json().unwrap(), archive);

    let staged = session
        .execute_at(
            1,
            KernelCommandV2::Preview {
                owner: "window-move".into(),
                base_revision: 1,
                edit: Box::new(decode(command(&rim, &exit, delta))),
            },
        )
        .unwrap();
    assert_eq!(staged.revision, 1);
    assert_eq!(session.body(&key).unwrap(), &before);
    let KernelOutputV2::Preview {
        lease,
        change: staged_change,
    } = staged.output
    else {
        panic!("expected a staged exact body edit");
    };
    let edited = session
        .execute_at(1, KernelCommandV2::CommitPreview { lease })
        .unwrap();
    assert_eq!(
        edited.output,
        KernelOutputV2::Edited {
            change: staged_change
        }
    );
    let KernelOutputV2::Edited { change } = edited.output else {
        panic!("expected an exact body edit");
    };
    assert_eq!(change.topology, same_ids(&before));
    assert_eq!(session.revision(), 2);
    let after = session.body(&key).unwrap().clone();
    assert_eq!(after.placement, before.placement);
    assert_eq!(after.faces[0], before.faces[0]);
    assert_eq!(
        apex(&after, &entry).inner_loops,
        apex(&before, &entry).inner_loops
    );
    assert_eq!(
        apex(&after, &exit).inner_loops,
        apex(&before, &exit).inner_loops
    );
    assert_eq!(after.loops, before.loops);
    let indices = Index::new(&after);
    assert!(indices.loops[&rim].coedges.iter().all(
        |id| matches!(indices.uses[id].pcurve, PCurve2D::Line {start,..} if wanted.contains(&start))
    ));
    let previous = Index::new(&before);
    assert!(indices.loops[&other]
        .coedges
        .iter()
        .all(|id| indices.uses[id] == previous.uses[id]));
    near(
        measure(&after).unwrap().volume,
        measure(&before).unwrap().volume,
    );

    let saved = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-move-portal", &saved).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &before);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &after);
}

fn decode_wall_command(wire: serde_json::Value) -> crate::brep::v2::command::KernelCommandV2 {
    let operation: crate::brep::v2::command::KernelCommandV2 =
        serde_json::from_value(wire.clone()).unwrap();
    assert!(operation.is_mutating());
    assert_eq!(serde_json::to_value(&operation).unwrap(), wire);
    operation
}

#[test]
fn certified_mm_opening_accepts_150_wall_3001_height_and_600_move_without_grid_snapping() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    use serde_json::json;

    // World placement is deliberately oblique and off the body-local mm grid.
    let placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(22.1234, -8.2515, 3.0001),
        x_axis: Vec3::new(0.6, 0.8, 0.),
        y_axis: Vec3::new(-0.8, 0.6, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let body = BodyId("architectural-mm-wall".into());
    let off_grid = BodyId("one-ulp-off-grid-wall".into());
    let box_wire = |id: &BodyId, height| {
        json!({
            "type":"box","id":id,"placement":placement,"width":0.15,"depth":4.0,"height":height
        })
    };
    let key = EntityIdV2::from(&body);
    let rim = LoopId("architectural-window".into());
    let mut session = KernelSessionV2::new("integer-mm-window").unwrap();
    session
        .execute_at(0, decode_wall_command(box_wire(&body, 3.001)))
        .unwrap();
    session
        .execute_at(
            1,
            decode_wall_command(box_wire(&off_grid, 3.001_f64.next_up())),
        )
        .unwrap();
    let stock = session.body(&key).unwrap();
    let entry = select(stock, Vec3::unit_x(), 0.15);
    let exit = select(stock, -Vec3::unit_x(), 0.);
    let cut = |id: &BodyId| {
        json!({
            "type":"cut_planar_wall_opening_mm","body":id,"entry_face":entry,"exit_face":exit,
            "profile_mm":[[750,901],[1500,901],[1500,2201],[750,2201]],"new_outer_rim":rim
        })
    };
    let move_by = |displacement_mm| {
        json!({
            "type":"move_planar_wall_opening_mm","body":body,"entry_face":entry,"exit_face":exit,
            "outer_rim":rim,"displacement_mm":displacement_mm
        })
    };

    let archive = session.export_checkpoint_json().unwrap();
    assert!(matches!(
        session.execute_at(2, decode_wall_command(cut(&off_grid))),
        Err(crate::brep::v2::session::KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry {operation:"planar_wall_opening_mm",reason}
        )) if reason.contains("not a canonical whole millimetre")
    ));
    assert_eq!(session.export_checkpoint_json().unwrap(), archive);
    assert!(serde_json::from_value::<KernelCommandV2>(move_by(json!([600.5, 0]))).is_err());
    session
        .execute_at(2, decode_wall_command(cut(&body)))
        .unwrap();
    let before = session.body(&key).unwrap().clone();
    let checkpoint = session.export_checkpoint_json().unwrap();
    assert!(session
        .execute_at(3, decode_wall_command(move_by(json!([4000, 0]))))
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    let receipt = session
        .execute_at(3, decode_wall_command(move_by(json!([600, 0]))))
        .unwrap();
    let KernelOutputV2::Edited { change } = receipt.output else {
        panic!("exact mm edit expected");
    };
    assert_eq!(change.topology, same_ids(&before));
    assert_eq!((receipt.base_revision, receipt.revision), (3, 4));
    let after = session.body(&key).unwrap().clone();
    assert_eq!(after.placement, placement);
    assert_eq!(apex(&after, &entry).inner_loops, vec![rim.clone()]);
    let ix = Index::new(&after);
    let corners = [[1350, 901], [2100, 901], [2100, 2201], [1350, 2201]]
        .map(|p| p.map(|v| f64::from(v) / 1000.));
    assert!(ix.loops[&rim].coedges.iter().all(
        |id| matches!(ix.uses[id].pcurve, PCurve2D::Line {start,..} if corners.contains(&start))
    ));
    near(
        measure(&after).unwrap().volume,
        0.15 * 4. * 3.001 - 0.75 * 1.3 * 0.15,
    );
    let saved = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-mm-window", &saved).unwrap();
    assert_eq!(
        cold.export_checkpoint_json().unwrap().as_bytes(),
        saved.as_bytes()
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &before);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &after);
}

#[test]
fn w1_wall_dimensions_support_a_600_mm_window_move_across_the_long_side() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    use serde_json::json;

    // Synthetic W1 dimensional analogue. The +Y wall's authored chart is
    // (u = height, v = length); the window slides along length, not thickness.
    let body = BodyId("w1-shaped-wall".into());
    let key = EntityIdV2::from(&body);
    let rim = LoopId("w1-window".into());
    let mut session = KernelSessionV2::new("w1-window-move").unwrap();
    session
        .execute_at(
            0,
            decode_wall_command(json!({
                "type":"box","id":body,"placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
                "width":8.0,"depth":0.2,"height":3.6
            })),
        )
        .unwrap();
    let stock = session.body(&key).unwrap();
    let face_on = |outward, y| {
        stock
            .faces
            .iter()
            .find(|face| {
                normal(face, OP).ok() == Some(outward) && frame(face, OP).unwrap().origin.y == y
            })
            .unwrap()
            .id
            .clone()
    };
    let entry = face_on(Vec3::unit_y(), 0.2);
    let exit = face_on(-Vec3::unit_y(), 0.);
    session
        .execute_at(
            1,
            decode_wall_command(json!({
                "type":"cut_planar_wall_opening_mm","body":body,"entry_face":entry,"exit_face":exit,
                "profile_mm":[[900,1200],[2400,1200],[2400,2700],[900,2700]],"new_outer_rim":rim
            })),
        )
        .unwrap();
    let before = session.body(&key).unwrap().clone();
    let move_along = |millimetres| {
        decode_wall_command(json!({
            "type":"move_planar_wall_opening_mm","body":body,"entry_face":entry,"exit_face":exit,
            "outer_rim":rim,"displacement_mm":[0,millimetres]
        }))
    };
    let reply = session.execute_at(2, move_along(600)).unwrap();
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected window move");
    };
    assert_eq!(change.topology, same_ids(&before));
    assert_eq!((reply.base_revision, reply.revision), (2, 3));
    let after = session.body(&key).unwrap().clone();
    let ix = Index::new(&after);
    assert_eq!(apex(&after, &entry).inner_loops, vec![rim.clone()]);
    assert_eq!(apex(&after, &entry), apex(&before, &entry));
    assert_eq!(apex(&after, &exit), apex(&before, &exit));
    let (mut xs, mut zs) = (vec![], vec![]);
    for id in &ix.loops[&rim].coedges {
        let (p, _) = ix.endpoints(id);
        assert_eq!(p.y, 0.2);
        xs.push(p.x);
        zs.push(p.z);
    }
    xs.sort_by(f64::total_cmp);
    zs.sort_by(f64::total_cmp);
    assert_eq!(xs, [1.8, 1.8, 3.3, 3.3]);
    assert_eq!(zs, [0.9, 0.9, 2.4, 2.4]);
    let mass = session
        .execute_at(
            3,
            KernelCommandV2::MassProperties {
                entity: key.clone(),
            },
        )
        .unwrap();
    let KernelOutputV2::MassProperties { value } = mass.output else {
        panic!("expected native mass properties");
    };
    near(value.volume, 5.31);
    near(value.area, 58.94);

    // W2 sends the same portal beyond the wall. Neither revision nor the
    // reversible W1 state may be changed by a failed move.
    let saved = session.export_checkpoint_json().unwrap();
    assert!(session.execute_at(3, move_along(6000)).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), saved);
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-w1-window", &saved).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &before);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&key).unwrap(), &after);
}
