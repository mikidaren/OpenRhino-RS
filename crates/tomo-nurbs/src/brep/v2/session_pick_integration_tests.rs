//! Picked curve commands through actual typed session, not sampled substitutes.
use super::session_pick_types::*;
use super::*;

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn line(name: &str, a: Vec3, b: Vec3) -> KernelEntityV2 {
    KernelEntityV2::Curve {
        id: id(name),
        curve: Curve3D::Line { start: a, end: b },
    }
}
fn scene(entities: Vec<KernelEntityV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("l3-picked-cold").unwrap();
    s.import_entities_atomic_at(0, entities).unwrap();
    s
}
fn get(s: &KernelSessionV2, name: &str) -> Curve3D {
    let Some(KernelEntityV2::Curve { curve, .. }) = s.entity(&id(name)) else {
        panic!("missing curve {name}")
    };
    curve.clone()
}
fn assert_line(s: &KernelSessionV2, name: &str, a: Vec3, b: Vec3) {
    assert_eq!(get(s, name), Curve3D::Line { start: a, end: b });
}
fn actual(s: &mut KernelSessionV2, edit: PickCurveEditV2) -> KernelChangeV2 {
    let revision = s.revision();
    let cmd = KernelCommandV2::PickCurveEdit { edit };
    assert!(cmd.is_mutating());
    let wire = serde_json::to_string(&cmd).unwrap();
    let decoded: KernelCommandV2 = serde_json::from_str(&wire).unwrap();
    assert_eq!(cmd, decoded);
    let reply = s.execute_at(revision, decoded).unwrap();
    assert_eq!(reply.revision, revision + 1);
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected edit")
    };
    change
}
fn snapshot(s: &KernelSessionV2) -> Vec<(EntityIdV2, KernelEntityV2)> {
    s.entities()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect()
}
fn emit(s: &KernelSessionV2, label: &str, names: &[&str]) {
    if let Ok(dir) = std::env::var("TOMO_L3_PICK_OUT") {
        let rows: Vec<_> = names
            .iter()
            .map(|name| serde_json::json!({"id":name,"curve":get(s,name)}))
            .collect();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{label}.json")),
            serde_json::to_vec_pretty(&rows).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn l3_actual_oblique_nonshared_picked_fillet_rational_circle_and_cold() {
    let a = p(9., 20., 12.);
    let b = p(-9., 20., -12.);
    let mut s = scene(vec![
        line("first", a * 5., a * 8.),
        line("second", b * 5., b * 8.),
    ]);
    let original = snapshot(&s);
    let before = s.export_checkpoint_json().unwrap();
    let chart = PickChartV2 {
        origin: Vec3::zero(),
        u_axis: p(3., 0., 4.),
        v_axis: Vec3::unit_y(),
    };
    let edit = |extend| PickCurveEditV2::Corner {
        first: id("first"),
        second: id("second"),
        pick_first: a * 6.5,
        pick_second: b * 6.5,
        chart: chart.clone(),
        corner: PickCornerKindV2::Fillet { radius: 75. },
        trim: true,
        join: false,
        extend,
        output: id("connector"),
    };
    // Tangency falls before both authored starts; must require explicit extension.
    assert!(s
        .execute(KernelCommandV2::PickCurveEdit { edit: edit(false) })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let change = actual(&mut s, edit(true));
    assert_eq!(change.upserted.len(), 3);
    assert!(change.removed.is_empty());
    assert_line(&s, "first", a * 4., a * 8.);
    assert_line(&s, "second", b * 4., b * 8.);
    let Curve3D::NurbsCurve { curve } = get(&s, "connector") else {
        panic!("oblique fillet must be true rational NURBS")
    };
    assert_eq!(curve.degree, 2);
    assert_eq!(curve.knots, vec![0., 0., 0., 1., 1., 1.]);
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|c| c.pos)
            .collect::<Vec<_>>(),
        vec![a * 4., Vec3::zero(), b * 4.]
    );
    assert_eq!(
        curve
            .control_points
            .iter()
            .map(|c| c.weight)
            .collect::<Vec<_>>(),
        vec![4050., 4050., 11250.]
    );
    let center = p(0., 125., 0.);
    for i in 0..=32 {
        let q = curve.evaluate(i as f64 / 32.);
        assert!(((q - center).length() - 75.).abs() < 1e-10);
        assert!((4. * q.x - 3. * q.z).abs() < 1e-10);
    }
    // Circle tangency: each independently authored retained line is
    // orthogonal to its radial vector at the exact contact point.
    assert_eq!((a * 4. - center).dot(a), 0.);
    assert_eq!((b * 4. - center).dot(b), 0.);
    emit(&s, "l3-oblique-fillet", &["first", "connector", "second"]);
    let after = snapshot(&s);
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("l3-fillet-cold", &cp).unwrap();
    assert_eq!(snapshot(&cold), after);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), original);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "l3-fillet-redo",
        &cold.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), after);
}

#[test]
fn l3_actual_affine_picked_split_trim_exact_and_atomic() {
    let origin = p(10., 20., 30.);
    let u = p(1., 2., 3.);
    let v = p(2., -1., 1.);
    let q = |a: f64, b: f64| origin + u * a + v * b;
    let chart = PickChartV2 {
        origin,
        u_axis: u,
        v_axis: v,
    };
    let mut s = scene(vec![
        line("target", q(0., 0.), q(8., 0.)),
        line("cut2", q(2., -2.), q(2., 2.)),
        line("cut6", q(6., -2.), q(6., 2.)),
    ]);
    let original = snapshot(&s);
    let cutters = vec![id("cut2"), id("cut6")];
    let before = s.export_checkpoint_json().unwrap();
    let bad = PickCurveEditV2::Split {
        target: id("target"),
        cutters: cutters.clone(),
        chart: chart.clone(),
        outputs: vec![id("s0"), id("s0"), id("s2")],
        keep_input: true,
    };
    assert!(s
        .execute(KernelCommandV2::PickCurveEdit { edit: bad })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    actual(
        &mut s,
        PickCurveEditV2::Split {
            target: id("target"),
            cutters: cutters.clone(),
            chart: chart.clone(),
            outputs: vec![id("s0"), id("s1"), id("s2")],
            keep_input: true,
        },
    );
    assert_line(&s, "target", q(0., 0.), q(8., 0.));
    for (name, a, b) in [("s0", 0., 2.), ("s1", 2., 6.), ("s2", 6., 8.)] {
        assert_line(&s, name, q(a, 0.), q(b, 0.));
    }
    let split = snapshot(&s);
    let before = s.export_checkpoint_json().unwrap();
    let bad = PickCurveEditV2::Trim {
        target: id("target"),
        cutters: cutters.clone(),
        chart: chart.clone(),
        picks: vec![q(2., 0.)],
        keep: false,
        outputs: vec![id("t0"), id("t1")],
        keep_input: false,
    };
    assert!(s
        .execute(KernelCommandV2::PickCurveEdit { edit: bad })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    actual(
        &mut s,
        PickCurveEditV2::Trim {
            target: id("target"),
            cutters,
            chart,
            picks: vec![q(4., 0.)],
            keep: false,
            outputs: vec![id("t0"), id("t1")],
            keep_input: false,
        },
    );
    assert!(s.entity(&id("target")).is_none());
    assert_line(&s, "t0", q(0., 0.), q(2., 0.));
    assert_line(&s, "t1", q(6., 0.), q(8., 0.));
    assert_line(&s, "cut2", q(2., -2.), q(2., 2.));
    assert_line(&s, "cut6", q(6., -2.), q(6., 2.));
    // Divide is a native read-only query, including both endpoints.
    let query_before = s.export_checkpoint_json().unwrap();
    let divide = KernelCommandV2::DividePickedCurve {
        target: id("t0"),
        mode: PickDivideV2::Count { count: 4 },
    };
    assert!(!divide.is_mutating());
    let output = s.execute(divide).unwrap().output;
    let KernelOutputV2::Points { points } = output else {
        panic!("expected exact divide points")
    };
    assert_eq!(
        points,
        (0..=4).map(|i| q(i as f64 * 0.5, 0.)).collect::<Vec<_>>()
    );
    assert_eq!(s.export_checkpoint_json().unwrap(), query_before);
    emit(
        &s,
        "l3-affine-split-trim",
        &["cut2", "cut6", "s0", "s1", "s2", "t0", "t1"],
    );
    let trimmed = snapshot(&s);
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("l3-affine-cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), split);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), original);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), split);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), trimmed);
}

fn xy_chart() -> PickChartV2 {
    PickChartV2 {
        origin: Vec3::zero(),
        u_axis: Vec3::unit_x(),
        v_axis: Vec3::unit_y(),
    }
}
fn closed_ring_area(c: Curve3D) -> f64 {
    let Curve3D::NurbsCurve { curve } = c else {
        panic!("expected exact degree-one ring")
    };
    assert_eq!(curve.degree, 1);
    assert!(curve.closed);
    assert!(curve
        .control_points
        .iter()
        .all(|p| p.weight == 1. && p.pos.z == 0.));
    let points: Vec<_> = curve.control_points.iter().map(|p| p.pos).collect();
    assert!(points.len() >= 4);
    // Independent Green/shoelace calculation from actual native controls.
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - a.y * b.x)
        .sum::<f64>()
        .abs()
        * 0.5
}
#[test]
fn l3_actual_crossing_picked_regions_combine_exact_area_and_boundary_refusal() {
    use super::session_curve_edit::KernelCurveRegionIdsV2;
    let mut s = KernelSessionV2::new("l3-region").unwrap();
    for (name, origin) in [("rect-a", Vec3::zero()), ("rect-b", p(2., -2., 0.))] {
        s.execute(KernelCommandV2::Rectangle {
            id: id(name),
            placement: RigidPlacement::try_from(tomo_geom::Plane {
                origin,
                ..tomo_geom::Plane::xy()
            })
            .unwrap(),
            width: 6.,
            height: 4.,
        })
        .unwrap();
    }
    let sources = vec![id("rect-a"), id("rect-b")];
    let original = snapshot(&s);
    let before = s.export_checkpoint_json().unwrap();
    let union_picks = vec![p(1., 1., 0.), p(3., 1., 0.), p(7., 1., 0.)];
    let measure_area = |s: &mut KernelSessionV2, picks: Vec<Vec3>, combine| {
        let query = KernelCommandV2::PickRegionAreas {
            sources: sources.clone(),
            chart: xy_chart(),
            picks,
            combine,
        };
        assert!(!query.is_mutating());
        let KernelOutputV2::PickAreas { areas } = s.execute(query).unwrap().output else {
            panic!("expected actual analytic area")
        };
        areas
    };
    assert_eq!(measure_area(&mut s, union_picks.clone(), true), vec![40.]);
    assert_eq!(measure_area(&mut s, vec![p(3., 1., 0.)], false), vec![8.]);
    assert_eq!(measure_area(&mut s, vec![p(1., 1., 0.)], false), vec![16.]);
    assert_eq!(measure_area(&mut s, vec![p(7., 1., 0.)], false), vec![16.]);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let make = |name: &str, picks: Vec<Vec3>, combine| PickCurveEditV2::Regions {
        sources: sources.clone(),
        chart: xy_chart(),
        picks,
        combine,
        outputs: vec![KernelCurveRegionIdsV2 {
            outer: id(name),
            holes: vec![],
        }],
    };
    let bad = make("union", vec![p(2., 1., 0.)], true); // real B boundary
    assert!(s
        .execute(KernelCommandV2::PickCurveEdit { edit: bad })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    actual(&mut s, make("union", union_picks, true));
    assert_eq!(closed_ring_area(get(&s, "union")), 40.);
    actual(&mut s, make("intersection", vec![p(3., 1., 0.)], false));
    assert_eq!(closed_ring_area(get(&s, "intersection")), 8.);
    for (original_id, entity) in &original {
        assert_eq!(s.entity(original_id), Some(entity));
    }
    emit(
        &s,
        "l3-crossing-regions",
        &["rect-a", "rect-b", "union", "intersection"],
    );
    let final_state = snapshot(&s);
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("l3-regions-cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), original);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), final_state);
}

#[test]
fn l3_actual_picked_offset_flat_round_caps_analytic_components() {
    use super::session_curve_edit::KernelOffsetCornerV2;
    let mut s = scene(vec![line("rail", Vec3::zero(), p(8., 0., 0.))]);
    let original = snapshot(&s);
    let before = s.export_checkpoint_json().unwrap();
    let offset = |cap, outputs: Vec<EntityIdV2>| PickCurveEditV2::Offset {
        sources: vec![id("rail")],
        chart: xy_chart(),
        closed: false,
        pick: p(4., 2., 0.),
        distance: 1.,
        corner: KernelOffsetCornerV2::Sharp,
        both_sides: true,
        cap,
        outputs,
    };
    assert!(s
        .execute(KernelCommandV2::PickCurveEdit {
            edit: offset(PickCapV2::Flat, vec![id("f0"), id("f1"), id("f2")])
        })
        .is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    actual(
        &mut s,
        offset(
            PickCapV2::Flat,
            (0..4).map(|i| id(&format!("f{i}"))).collect(),
        ),
    );
    for (name, a, b) in [
        ("f0", p(0., 1., 0.), p(8., 1., 0.)),
        ("f1", p(8., 1., 0.), p(8., -1., 0.)),
        ("f2", p(8., -1., 0.), p(0., -1., 0.)),
        ("f3", p(0., -1., 0.), p(0., 1., 0.)),
    ] {
        assert_line(&s, name, a, b);
    }
    let flat = snapshot(&s);
    actual(
        &mut s,
        offset(
            PickCapV2::Round,
            (0..6).map(|i| id(&format!("r{i}"))).collect(),
        ),
    );
    assert_line(&s, "r0", p(0., 1., 0.), p(8., 1., 0.));
    assert_line(&s, "r3", p(8., -1., 0.), p(0., -1., 0.));
    for (name, center, a, b) in [
        ("r1", p(8., 0., 0.), p(8., 1., 0.), p(9., 0., 0.)),
        ("r2", p(8., 0., 0.), p(9., 0., 0.), p(8., -1., 0.)),
        ("r4", Vec3::zero(), p(0., -1., 0.), p(-1., 0., 0.)),
        ("r5", Vec3::zero(), p(-1., 0., 0.), p(0., 1., 0.)),
    ] {
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = get(&s, name)
        else {
            panic!("cap must remain native circular arc")
        };
        assert_eq!(frame.origin, center);
        assert_eq!(radius, 1.);
        assert_eq!(angles.max - angles.min, std::f64::consts::FRAC_PI_2);
        let point = |t: f64| {
            frame.origin + frame.x_axis * (radius * t.cos()) + frame.y_axis * (radius * t.sin())
        };
        assert!((point(angles.min) - a).length() < 1e-12);
        assert!((point(angles.max) - b).length() < 1e-12);
    }
    assert_line(&s, "rail", Vec3::zero(), p(8., 0., 0.));
    emit(
        &s,
        "l3-offset-caps",
        &[
            "rail", "f0", "f1", "f2", "f3", "r0", "r1", "r2", "r3", "r4", "r5",
        ],
    );
    let rounded = snapshot(&s);
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("l3-offset-cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), flat);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(snapshot(&cold), original);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), flat);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(snapshot(&cold), rounded);
}
