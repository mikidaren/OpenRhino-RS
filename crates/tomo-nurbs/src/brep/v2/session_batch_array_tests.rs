use super::*;
fn move_by(x:f64,y:f64,z:f64)->BatchTransformV2 {
    BatchTransformV2::Move {world_displacement:Vec3::new(x,y,z)}
}
#[test]
fn batch_array_stations_exact_grid_rail_and_polar() {
    let mut s=KernelSessionV2::new("stations").unwrap();
    let rect=BatchArrayPatternV2::Rectangular {
        counts:[2,3,2],
        world_steps:[Vec3::new(4.,0.,0.),Vec3::new(0.,5.,0.),Vec3::new(0.,0.,6.)]
    };
    let mut expected=vec![];
    for z in 0..2 {for y in 0..3 {for x in 0..2 {
        if x+y+z>0 {expected.push(move_by(4.*x as f64,5.*y as f64,6.*z as f64));}
    }}}
    assert_eq!(array_stations(&s,&rect).unwrap(),expected);
    let rail=EntityIdV2("rail".into());
    s.execute(KernelCommandV2::Line{id:rail.clone(),start:Vec3::new(5.,2.,1.),end:Vec3::new(13.,6.,9.)}).unwrap();
    assert_eq!(array_stations(&s,&BatchArrayPatternV2::Curve{rail,copies:4}).unwrap(),
        (1..=4).map(|i|move_by(2.*i as f64,i as f64,2.*i as f64)).collect::<Vec<_>>());
    let r=BatchArrayPatternV2::Polar{world_pivot:Vec3::zero(),world_axis:-Vec3::unit_z(),quarter_turn_step:-1,copies:3};
    assert_eq!(array_stations(&s,&r).unwrap(),[3,2,1].into_iter().map(|quarter_turns|
        BatchTransformV2::Rotate{world_pivot:Vec3::zero(),world_axis:-Vec3::unit_z(),quarter_turns}).collect::<Vec<_>>());
}
#[test]
fn batch_array_stations_reject_bad_budget_steps_and_nonexact_division() {
    let mut s=KernelSessionV2::new("stations-negative").unwrap();
    let rail=EntityIdV2("rail".into());
    s.execute(KernelCommandV2::Line{id:rail.clone(),start:Vec3::zero(),end:Vec3::unit_x()}).unwrap();
    let before=s.export_checkpoint_json().unwrap();
    for p in [
        BatchArrayPatternV2::Curve{rail,copies:3},
        BatchArrayPatternV2::Linear{world_step:Vec3::zero(),copies:1},
        BatchArrayPatternV2::Linear{world_step:Vec3::unit_x(),copies:0},
        BatchArrayPatternV2::Rectangular{counts:[2,2,1],world_steps:[Vec3::unit_x(),Vec3::unit_x(),Vec3::zero()]},
        BatchArrayPatternV2::Rectangular{counts:[u32::MAX,u32::MAX,2],world_steps:[Vec3::unit_x(),Vec3::unit_y(),Vec3::unit_z()]},
        BatchArrayPatternV2::Rectangular{counts:[1,1,1],world_steps:[Vec3::unit_x(),Vec3::unit_y(),Vec3::unit_z()]},
        BatchArrayPatternV2::Polar{world_pivot:Vec3::zero(),world_axis:Vec3::unit_z(),quarter_turn_step:2,copies:2},
        BatchArrayPatternV2::Polar{world_pivot:Vec3::zero(),world_axis:Vec3::new(1.,1.,0.),quarter_turn_step:1,copies:1}
    ] {assert!(array_stations(&s,&p).is_err());}
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
}

fn polar_wire(copies: u32, step: f64, axis: Vec3) -> serde_json::Value {
    serde_json::json!({
        "kind":"polar_angle","world_pivot":Vec3::new(2., -1., 0.),
        "world_axis":axis,"radians_step":step,"copies":copies
    })
}

#[test]
fn polar_angle_wire_stations_reject_wrap_budget_and_invalid_axes_without_writes() {
    use std::f64::consts::TAU;
    let mut s = KernelSessionV2::new("general-polar").unwrap();
    s.execute(KernelCommandV2::Line {
        id: EntityIdV2("line".into()),
        start: Vec3::unit_x(),
        end: Vec3::unit_z(),
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    let v = Vec3::new(1., 2., 3.);
    for bad in [
        polar_wire(0, TAU / 6., v),
        polar_wire(4097, 0.2, v),
        polar_wire(6, TAU / 6., v),
        polar_wire(12, -TAU / 6., v),
        polar_wire(6, (TAU - f64::EPSILON * TAU) / 6., v),
        polar_wire(12, 0.6, v),
        polar_wire(1, 0., v),
        polar_wire(1, 0.2, Vec3::zero()),
        polar_wire(1, 0.2, Vec3::new(1e300, 1e300, 1e300)),
    ] {
        let pattern: BatchArrayPatternV2 = serde_json::from_value(bad).unwrap();
        assert!(array_stations(&s, &pattern).is_err());
        let command = serde_json::json!({"type":"array_batch","targets":[{"kind":"entity","id":"line"}],
            "outputs":[{"kind":"entity","entity_id":"out"}],"pattern":pattern});
        assert!(s.execute(serde_json::from_value(command).unwrap()).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    for (copies, step) in [(5, TAU / 6.), (11, -TAU / 12.), (23, TAU / 24.)] {
        let p = serde_json::from_value(polar_wire(copies, step, v)).unwrap();
        assert_eq!(array_stations(&s, &p).unwrap().len(), copies as usize);
    }
}

#[test]
fn polar_angle_mixed_native_array_is_one_cold_undo_and_redo() {
    use std::f64::consts::TAU;
    use tomo_geom::Plane;
    let mut s = KernelSessionV2::new("polar-mixed").unwrap();
    let source = Vec3::new(3., 0., 1.);
    s.execute(KernelCommandV2::Line {
        id: EntityIdV2("line".into()),
        start: source,
        end: source + Vec3::unit_x(),
    })
    .unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("box".into()),
        placement: RigidPlacement::try_from(Plane {
            origin: source,
            ..Plane::xy()
        })
        .unwrap(),
        width: 1.,
        depth: 2.,
        height: 3.,
    })
    .unwrap();
    let axis = Vec3::new(1., 2., 3.);
    let pivot = Vec3::new(2., -1., 0.);
    let originals: Vec<_> = s
        .entities()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect();
    let outputs: Vec<_> = (1..12)
        .flat_map(|i| {
            ["line", "box"].map(move |k| {
                serde_json::json!({
                    "kind":"entity","entity_id":format!("{k}-{i}")
                })
            })
        })
        .collect();
    let cmd = serde_json::json!({"type":"array_batch","targets":[{"kind":"entity","id":"line"},{"kind":"entity","id":"box"}],
        "pattern":polar_wire(11,TAU/12.,axis),"outputs":outputs});
    let before = s.export_checkpoint_json().unwrap();
    let mut bad = cmd.clone();
    bad["outputs"][21] = outputs[0].clone();
    assert!(s.execute(serde_json::from_value(bad).unwrap()).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(serde_json::from_value(cmd).unwrap()).unwrap();
    assert_eq!((s.entities().count(), s.history_depths()), (24, (3, 0)));
    let u = axis.normalize();
    let delta = source - pivot;
    for i in 1..12 {
        let (sin, cos) = (i as f64 * TAU / 12.).sin_cos();
        let want = pivot + delta * cos + u.cross(delta) * sin + u * (u.dot(delta) * (1. - cos));
        let id = |k: &str| EntityIdV2(format!("{k}-{i}"));
        let b = s.body(&id("box")).unwrap();
        assert!((b.placement.frame().origin - want).length() < 1e-12);
        assert!((measure::measure(b).unwrap().volume - 6.).abs() < 1e-10);
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        }) = s.entity(&id("line"))
        else {
            panic!("missing exact line");
        };
        assert!((*start - want).length() < 1e-12);
        assert!(((*end - *start).length() - 1.).abs() < 1e-12);
    }
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-polar", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(
        cold.entities()
            .map(|(id, e)| (id.clone(), e.clone()))
            .collect::<Vec<_>>(),
        originals
    );
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 24);
    assert_eq!(
        cold.entities().collect::<Vec<_>>(),
        s.entities().collect::<Vec<_>>()
    );
}

#[test]
fn explicit_translation_station_validation_is_bounded_and_ordered() {
    let session = KernelSessionV2::new("native-stations").unwrap();
    let stations = |world_displacements| {
        array_stations(&session, &BatchArrayPatternV2::Translations { world_displacements })
    };
    assert_eq!(
        stations(vec![Vec3::new(3., -2., -0.), Vec3::new(-1., 0., 4.)]).unwrap(),
        vec![move_by(3., -2., 0.), move_by(-1., 0., 4.)]
    );
    for bad in [
        Vec3::new(f64::NAN, 0., 0.),
        Vec3::new(0., f64::INFINITY, 0.),
        Vec3::new(0., 0., f64::NEG_INFINITY),
        Vec3::new(-0., 0., -0.),
    ] {
        assert!(stations(vec![bad]).is_err());
    }
    assert!(stations(vec![Vec3::new(0.,-2.,-0.), Vec3::new(-0.,-2.,0.)]).is_err());
    let limit: Vec<_> = (1..=MAX_BATCH_OUTPUTS).map(|n| Vec3::new(n as f64, 0., 0.)).collect();
    assert_eq!(stations(limit.clone()).unwrap().len(), MAX_BATCH_OUTPUTS);
    let mut oversized = limit;
    oversized.push(Vec3::unit_y());
    assert!(stations(oversized).is_err());
}
