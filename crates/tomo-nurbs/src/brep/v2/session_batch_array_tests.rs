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

fn linear_wire(sources: &[&str], copies: u32, step: Vec3) -> KernelCommandV2 {
    use serde_json::json;
    let targets: Vec<_> = sources.iter().map(|id| json!({"kind":"entity","id":id})).collect();
    let outputs: Vec<_> = (1..=copies).flat_map(|i| sources.iter().map(move |id|
        json!({"kind":"entity","entity_id":format!("{id}-{i}")}))).collect();
    serde_json::from_value(json!({"type":"array_batch","targets":targets,"outputs":outputs,
        "pattern":{"kind":"linear","world_step":step,"copies":copies}})).unwrap()
}

#[test]
fn array_linear_30mm_renders_256_copies_and_replays_one_undo() {
    let mut s = KernelSessionV2::new("decimal-linear").unwrap();
    let line = EntityIdV2("line".into());
    s.execute(KernelCommandV2::Line {
        id: line.clone(), start: Vec3::new(-3., -4., 0.), end: Vec3::new(3., -4., 0.),
    }).unwrap();
    let original = s.entity(&line).unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let command = linear_wire(&["line"], 256, Vec3::new(0., 0.03, 0.));
    let preview = |edit: KernelCommandV2| KernelCommandV2::Preview {
        owner: "decimal-hover".into(), base_revision: 1, edit: std::boxed::Box::new(edit),
    };
    let KernelOutputV2::Preview { lease, change } = s.execute(preview(command.clone())).unwrap().output
    else { panic!("missing native array preview") };
    assert_eq!(change.upserted.len(), 256);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);

    let KernelOutputV2::Preview { lease, change } = s.execute(preview(command)).unwrap().output
    else { panic!("missing native array preview") };
    let candidate: Vec<_> = change.upserted.iter().map(|i| s.preview_entity(&lease, i).unwrap().unwrap().clone()).collect();
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!((s.revision(), s.history_depths(), s.entities().count()), (2, (2, 0), 257));
    let expected: Vec<_> = change.upserted.iter().map(|id| s.entity(id).unwrap().clone()).collect();
    assert_eq!(expected, candidate);
    let mut positions = BTreeSet::new();
    for i in 1..=256 {
        let Some(KernelEntityV2::Curve { curve: Curve3D::Line { start, end }, .. })
            = s.entity(&EntityIdV2(format!("line-{i}"))) else { panic!("missing copied line") };
        assert_eq!((start.x, end.x, start.z, end.z), (-3., 3., 0., 0.));
        assert_eq!(start.y, end.y);
        assert!(positions.insert(start.y.to_bits()));
        let ideal = Dyadic::from_f64(0.03).unwrap().mul(Dyadic::from_f64(i as f64).unwrap()).unwrap();
        let moved = Dyadic::from_f64(start.y).unwrap().sub(Dyadic::from_f64(-4.).unwrap()).unwrap();
        let err = moved.sub(ideal).unwrap();
        let residual = (err.significand as f64 * 2f64.powi(err.exponent())).abs();
        assert!(residual < 5e-16, "station {i}: residual {residual}");
    }
    let archive = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("decimal-linear-cold", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), archive);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 1);
    assert_eq!(cold.entity(&line), Some(&original));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().collect::<Vec<_>>(), s.entities().collect::<Vec<_>>());
}

#[test]
fn array_linear_signed_decimal_mixed_roots_and_existing_exact_stations() {
    use tomo_geom::Plane;
    let mut s = KernelSessionV2::new("mixed-linear").unwrap();
    let origin = Vec3::new(-1., 2., 0.);
    s.execute(KernelCommandV2::Line {
        id: EntityIdV2("line".into()), start: origin, end: origin + Vec3::unit_x(),
    }).unwrap();
    s.execute(KernelCommandV2::Point { id: EntityIdV2("point".into()), point: origin }).unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("box".into()), placement: RigidPlacement::try_from(Plane { origin, ..Plane::xy() }).unwrap(),
        width: 2., depth: 3., height: 4.,
    }).unwrap();

    let dyadic = BatchArrayPatternV2::Linear { world_step: Vec3::new(0.125, -0.25, 0.), copies: 14 };
    let (now, precision) = plan_array_stations(&s, &dyadic).unwrap();
    assert!(precision.is_none());
    assert_eq!(now, array_stations(&s, &dyadic).unwrap().into_iter().map(Some).collect::<Vec<_>>());

    let command = linear_wire(&["line", "point", "box"], 12, Vec3::new(0.03, -0.07, 0.));
    s.execute(command).unwrap();
    assert_eq!(s.history_depths(), (4, 0));
    assert_eq!(s.entities().count(), 39);
    for i in 1..=12 {
        let id = |name| EntityIdV2(format!("{name}-{i}"));
        let goal = origin + Vec3::new(0.03, -0.07, 0.) * i as f64;
        let Some(KernelEntityV2::Point { point, .. }) = s.entity(&id("point")) else { panic!("point missing") };
        let Some(KernelEntityV2::Curve { curve: Curve3D::Line { start, end }, .. }) = s.entity(&id("line")) else { panic!("line missing") };
        let body = s.body(&id("box")).unwrap();
        assert!((*point - goal).length() < 1e-12);
        assert_eq!(point, start);
        assert!((*end - (*start + Vec3::unit_x())).length() < 1e-12);
        assert_eq!(*point, body.placement.frame().origin);
        assert_eq!(body.placement.frame().x_axis, Plane::xy().x_axis);
        assert_eq!(body.placement.frame().y_axis, Plane::xy().y_axis);
        assert!((measure::measure(body).unwrap().volume - 24.).abs() < 1e-12);
    }
}

#[test]
fn array_linear_certifies_total_rounding_and_rejects_collapsed_stations_atomically() {
    let origin = f64::from_bits(0x4176_f352_c6be_afc1);
    let span = f64::from_bits(0x411e_81f3_0042_0fba);
    for (name, coordinate, step, count, expected) in [
        // At station 3, roundings +1.1642e-10m and +9.3132e-10m
        // are individually small, but even the nearest exact target
        // is +1.04774e-9m away. No binary64 point fits the tolerance.
        ("two-roundings", origin, span, 3, "nearest array coordinate exceeds engineering tolerance"),
        ("duplicate-position", 2.5, 2.5e-16, 16, "rounded array stations coincide at a source"),
        ("far-coordinate", 2f64.powi(54), 0.03, 16, "nearest array coordinate exceeds engineering tolerance"),
    ] {
        let mut s = KernelSessionV2::new(name).unwrap();
        s.execute(KernelCommandV2::Point {
            id: EntityIdV2("point".into()), point: Vec3::new(coordinate, 0., 0.),
        }).unwrap();
        let before = s.export_checkpoint_json().unwrap();
        let error = s.execute(linear_wire(&["point"], count, Vec3::new(step, 0., 0.))).unwrap_err();
        assert!(error.to_string().contains(expected), "{name}: {error}");
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn direct_array_linear_places_a_result_lost_by_double_rounding() {
    let a = f64::from_bits(0x4160_b666_c1db_fa51);
    let step = f64::from_bits(0x4123_e856_8ad7_1132);
    let mut s = KernelSessionV2::new("direct-final").unwrap();
    s.execute(KernelCommandV2::Point { id: EntityIdV2("point".into()), point: Vec3::new(a, 0., 0.) }).unwrap();
    s.execute(linear_wire(&["point"], 5, Vec3::new(step, 0., 0.))).unwrap();
    let Some(KernelEntityV2::Point { point, .. }) = s.entity(&EntityIdV2("point-5".into())) else { panic!("point missing") };
    assert_eq!(point.x, (a + step * 5.).next_up());
    let d = |p| Dyadic::from_f64(p).unwrap();
    let ideal = d(a).add(d(step).mul(d(5.)).unwrap()).unwrap();
    assert!(!displacement_fits(d(a + step * 5.), Dyadic::ZERO, ideal).unwrap());
    assert!(displacement_fits(d(point.x), Dyadic::ZERO, ideal).unwrap());
    assert_eq!(s.history_depths(), (2, 0));
}

#[test]
fn nearest_linear_ratio_and_paired_nonmetre_instance() {
    let d = |p| Dyadic::from_f64(p).unwrap();
    let half = d(2f64.powi(-53));
    let one = d(1.);
    assert_eq!(nearest_ratio(one.add(half).unwrap(), one).unwrap(), 1.);
    let next = d(1f64.next_up());
    assert_eq!(nearest_ratio(next.add(half).unwrap(), one).unwrap(), 1f64.next_up().next_up());
    assert_eq!(nearest_ratio(d(-1.), d(10.)).unwrap(), -0.1);
    assert_eq!(nearest_ratio(d(f64::from_bits(1)), d(2.)).unwrap(), 0.);
    assert_eq!(nearest_ratio(d(f64::from_bits(3)), d(2.)).unwrap(), f64::from_bits(2));
    // Millimetre-native and canonical SI matrices must remain paired.
    for i in 1..=256 {
        let shift = d(-0.03).mul(d(f64::from(i))).unwrap();
        let (native, metres) = instance_coordinate(4000., 4., 0.001, shift).unwrap();
        assert_eq!(metres.to_bits(), (native * 0.001).to_bits());
        assert!(displacement_fits(d(native).mul(d(0.001)).unwrap(), d(4000.).mul(d(0.001)).unwrap(), shift).unwrap());
        assert!(displacement_fits(d(metres), d(4.), shift).unwrap());
    }
}

#[test]
fn decimal_linked_positions_accept_wide_exponent_and_tiny_station_components() {
    let d = |p| Dyadic::from_f64(p).unwrap();
    let cases = [
        (0.0060756607350480624, -100.6600435418179, 989.),
        (0.0010000000000000002, 0.6, 257.),
        (1.0, 1e-60, 9.),
        (0.0, 1e-60, 9.),
    ];
    let units = 0.001;
    for (root, step, n) in cases {
        let metres = root * units;
        let delta = d(step).mul(d(n)).unwrap();
        let (native, si) = instance_coordinate(root, metres, units, delta).unwrap();
        assert_eq!(si.to_bits(), (native * units).to_bits());
        assert!(displacement_fits(d(si), d(metres), delta).unwrap());
        assert!(displacement_fits(d(native).mul(d(units)).unwrap(), d(root).mul(d(units)).unwrap(), delta).unwrap());
    }
    let small = d(1e-300);
    let shift = d(0.03).mul(d(9.)).unwrap();
    assert_eq!(translated(1e-300, shift).unwrap(), 0.27);
    assert_eq!(translated(-1e-300, shift).unwrap(), 0.27f64.next_down());
    assert_eq!(translated(1.0, small).unwrap(), 1.0);
}

#[test]
fn native_mm_block_arrays_257_distinct_occurrences_and_cold_replays() {
    use super::session_document::*;
    use serde_json::json;
    let id = |i: u32| DocumentIdV2(format!("00000000-0000-4000-8000-{i:012x}"));
    let units = 0.001f64;
    let root = 0.0010000000000000002f64;
    let native_transform = [[1., 0., 0., root], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]];
    let mut metre_transform = native_transform;
    metre_transform[0][3] *= units;
    let original = DocumentInstanceV2 {
        id: id(3), name: "Footing occurrence".into(), owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal, definition: id(2), layer: id(1),
        material: None, material_source: DocumentMaterialSourceV2::Layer,
        native_transform, metre_transform,
    };
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1, unit_system: 2, metres_per_unit: units, source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1), name: "Foundation".into(), parent: None, material: None, color: [0; 4], plot_color: [0; 4],
            plot_weight_mm: 0., visible: true, locked: false, expanded: true,
        }],
        materials: vec![], groups: vec![],
        definitions: vec![DocumentDefinitionV2 {
            id: id(2), name: "Shared footing".into(), description: String::new(), url: String::new(), url_tag: String::new(),
            units: 2, metres_per_unit: units, custom_unit_name: String::new(), members: vec![id(4)],
        }],
        objects: vec![DocumentObjectV2 {
            id: id(4), name: "Definition line".into(), owner: DocumentOwnerV2::Definition { id: id(2) },
            mode: DocumentObjectModeV2::DefinitionMember, layer: id(1), material: None, material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::DefinitionEntity { entity: std::sync::Arc::new(KernelEntityV2::Curve {
                id: EntityIdV2("definition-line".into()), curve: Curve3D::Line { start: Vec3::zero(), end: Vec3::unit_x() },
            }) },
        }],
        instances: vec![original.clone()],
    };
    let mut s = KernelSessionV2::new("wide-mm-instance").unwrap();
    s.import_document_atomic_at(0, graph.clone(), vec![]).unwrap();
    let expected_before = s.document_graph().unwrap().clone();
    let step = Vec3::new(0.6, 1e-60, 0.03);
    let outputs: Vec<_> = (1..=257).map(|n| json!({"kind":"instance","instance_id":id(10+n)})).collect();
    let command = serde_json::from_value(json!({
        "type":"array_batch","targets":[{"kind":"instance","id":id(3)}],
        "pattern":{"kind":"linear","copies":257,"world_step":step},"outputs":outputs,
    })).unwrap();
    s.execute(command).unwrap();
    assert_eq!(s.history_depths(), (2, 0));
    let after = s.document_graph().unwrap();
    assert_eq!(after.definitions, expected_before.definitions);
    assert_eq!(after.objects, expected_before.objects);
    assert_eq!(after.instances.len(), 258);
    assert_eq!(after.instances[0], original);
    assert_eq!(after.instances[257].native_transform[0][3], 154200.001);
    let d = |p| Dyadic::from_f64(p).unwrap();
    for (i, row) in after.instances.iter().enumerate().skip(1) {
        assert_eq!(row.id, id(10+i as u32));
        assert_eq!(row.definition, original.definition);
        assert_eq!(row.layer, original.layer);
        for (axis, value) in xyz(step).into_iter().enumerate() {
            let a = row.native_transform[axis][3];
            let si = row.metre_transform[axis][3];
            assert_eq!(si.to_bits(), (a * units).to_bits());
            let delta = d(value).mul(d(i as f64)).unwrap();
            assert!(displacement_fits(d(a).mul(d(units)).unwrap(), d(original.native_transform[axis][3]).mul(d(units)).unwrap(), delta).unwrap());
            assert!(displacement_fits(d(si), d(original.metre_transform[axis][3]), delta).unwrap());
        }
    }
    let bytes = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("mm-instance-cold", &bytes).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), bytes);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&expected_before));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(after));
}
