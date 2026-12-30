use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
};

const T: f64 = 1e-9;
const REAR: f64 = f64::from_bits(0x4006_e147_ae14_7ae1);
const CAVITY_REAR: f64 = f64::from_bits(0x4006_e147_ae14_7a52);
const CASES: [&str; 3] = [
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/failures/kernel/survey-sub-ulp-rear-skin-difference.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/failures/kernel/survey-sub-ulp-rear-skin-intersection.json")),
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/failures/kernel/survey-sub-ulp-rear-skin-union.json")),
];

fn skin_survival(body: &BrepBodyV2) {
    let support = |y: f64| {
        body.faces.iter().find(|f| matches!(f.surface, Surface3D::Plane { frame }
            if frame.normal.y.abs() == 1. && frame.origin.y == y)).unwrap()
    };
    let rear = support(REAR);
    let bottom = support(CAVITY_REAR);
    assert_ne!(rear.id, bottom.id);
    assert!(rear.inner_loops.is_empty() && bottom.inner_loops.is_empty());
    assert_eq!(REAR.to_bits() - CAVITY_REAR.to_bits(), 143);
    let gap = REAR - CAVITY_REAR;
    assert_eq!(gap, 6.350475700855895e-14);
    assert!(gap < T && gap < body.placement.frame().origin.x.next_up() - body.placement.frame().origin.x);
    assert_eq!(body.faces.iter().map(|f| f.inner_loops.len()).sum::<usize>(), 1);
}

#[test]
fn survey_rear_skin_public_boolean_preview_measure_undo_and_cold() {
    // Independent Fraction/Decimal Cramer + signed analytic box moments
    // from the serialized operands, not from output vertices or the
    // implementation's expansion, mesher, or face integrator. The real
    // unrounded thickness is 6.351463012748854e-14 m. The local native
    // binary64 carrier keeps those distinct supports within one rounding
    // cell and never reconstructs a through opening from the rear skin.
    let moments = [
        (38.40808400000025, 105.98919999999949, Vec3::new(-8453.618906002108, -4479.623994322418, 44.191854140914714)),
        (11.156859999999751, 30.73919999999949, Vec3::new(-8452.139801425314, -4479.290130282326, 44.85)),
        (53.50495400000025, 91.15220000000052, Vec3::new(-8453.170190700945, -4479.6687849230875, 44.37755549626302)),
    ];
    let stock_id = EntityIdV2("stock".into());
    let tool_id = EntityIdV2("tool-0".into());
    for (i, fixture) in CASES.into_iter().enumerate() {
        let row: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let [stock, tool, cmd]: [KernelCommandV2; 3] = serde_json::from_value(row["commands"].clone()).unwrap();
        let mut live = KernelSessionV2::new("survey-original").unwrap();
        live.execute(stock).unwrap();
        live.execute(tool).unwrap();
        let a = live.body(&stock_id).unwrap().clone();
        let b = live.body(&tool_id).unwrap().clone();
        let p = live.execute(KernelCommandV2::Preview {
            owner: "survey-boolean".into(), base_revision: 2, edit: Box::new(cmd),
        }).unwrap();
        let KernelOutputV2::Preview { lease, change } = p.output else { panic!("expected native preview") };
        assert_eq!(change.removed, [tool_id.clone()]);
        if i != 1 {
            let stock_links = change.topology.preserved.iter().filter(|link| link.from.body == a.id);
            assert_eq!(stock_links.clone().filter(|p| matches!(p.from.entity, TopologyId::Edge(_))).count(), 12);
            assert_eq!(stock_links.filter(|p| matches!(p.from.entity, TopologyId::Vertex(_))).count(), 8);
        }
        assert_eq!(live.revision(), 2);
        assert_eq!(live.body(&stock_id).unwrap(), &a);
        assert_eq!(live.body(&tool_id).unwrap(), &b);
        let variant = live.preview_entity(&lease, &stock_id).unwrap().unwrap().body().unwrap().clone();
        assert_eq!(variant.placement, a.placement);
        validate::validate(&variant, T).unwrap();
        assert!(matches!(variant.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer));
        let expected_counts = if i == 1 { (8, 12, 6) } else { (16, 24, 11) };
        assert_eq!((variant.vertices.len(), variant.edges.len(), variant.faces.len()), expected_counts);
        let tool_lo = [0x4003_eb85_1eb8_4e62, 0xbff0_28f5_c28f_5d48, 0x3ff6_b851_eb85_1ec0];
        let tool_hi = [0x4013_5c28_f5c2_8d97, CAVITY_REAR.to_bits(), 0x4008_a3d7_0a3d_70a8];
        let stock_hi = [4.98_f64.to_bits(), REAR.to_bits(), 3.48_f64.to_bits()];
        for axis in 0..3 {
            let mut want = match (i, axis) {
                (0, 1) => vec![0, tool_hi[axis], stock_hi[axis]],
                (1, 1) => vec![0, tool_hi[axis]],
                (2, 1) => vec![tool_lo[axis], 0, stock_hi[axis]],
                (1, _) => vec![tool_lo[axis], tool_hi[axis]],
                _ => vec![0, tool_lo[axis], tool_hi[axis], stock_hi[axis]],
            };
            let mut got: Vec<_> = variant.vertices.iter().map(|p| {
                let x = [p.position.x, p.position.y, p.position.z][axis];
                if x == 0. { 0 } else { x.to_bits() }
            }).collect();
            got.sort_unstable(); got.dedup(); want.sort_unstable();
            assert_eq!(got, want, "independently rounded source stations, op {i}, axis {axis}");
        }
        let euler = variant.vertices.len() as isize - variant.edges.len() as isize + variant.faces.len() as isize
            - variant.faces.iter().map(|f| f.inner_loops.len() as isize).sum::<isize>();
        assert_eq!(euler, 2);
        assert!(variant.faces.iter().all(|f| matches!(f.surface, Surface3D::Plane { .. })));
        for e in &variant.edges {
            let v = |id| variant.vertices.iter().find(|p| &p.id == id).unwrap().position;
            assert_eq!(e.curve, Curve3D::Line { start: v(&e.start), end: v(&e.end) });
        }
        let m = measure(&variant).unwrap();
        let (v, area, c) = moments[i];
        assert!((m.volume - v).abs() < 1e-11, "volume: {m:?}");
        assert!((m.area - area).abs() < 1e-11, "area: {m:?}");
        assert!(m.centroid.distance(c) < 5e-12, "centroid: {m:?}");
        if i == 0 {
            skin_survival(&variant);
            let drawn = tessellate(&variant, 1e-3).unwrap();
            let shown: std::collections::BTreeSet<_> = drawn.triangle_face_ids.iter().collect();
            assert_eq!(shown.len(), 11, "derived display must not lose either pocket/stock face");
            assert_eq!(drawn.placement, a.placement);
            let mut counterfeit = variant.clone();
            let rear = counterfeit.faces.iter_mut().find_map(|f| match &mut f.surface {
                Surface3D::Plane { frame } if frame.normal.y == 1. && frame.origin.y == REAR => Some(frame),
                _ => None,
            }).unwrap();
            rear.origin.y = CAVITY_REAR;
            assert!(validate::validate(&counterfeit, T).is_err(), "a tolerance-close mismatch is not an exact separated face");
        }
        live.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        assert_eq!(live.body(&stock_id).unwrap(), &variant);
        assert!(live.entity(&tool_id).is_none());
        live.execute(KernelCommandV2::Undo {}).unwrap();
        let checkpoint = live.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("survey-reopen", &checkpoint).unwrap();
        assert_eq!(cold.body(&stock_id).unwrap(), &a);
        assert_eq!(cold.body(&tool_id).unwrap(), &b);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        let restored = cold.body(&stock_id).unwrap();
        assert_eq!(restored, &variant);
        if i == 0 { skin_survival(restored); }
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            // An interchange consumer may not admit this geometry. If the
            // native exporter admits it, reopening may never silently heal
            // away the native supports, trims or retained placement.
            if let Ok(step) = write_step(restored, schema) {
                assert_eq!(&read_step(&step).unwrap(), restored);
            }
        }
        if i == 0 {
            // A subsequent native edit may move the placement, not weld or
            // heal the two authoritative support planes.
            let shift = Vec3::new(0.25, 0., 0.);
            cold.execute(KernelCommandV2::Move { body: variant.id.clone(), world_displacement: shift }).unwrap();
            let moved = cold.body(&stock_id).unwrap();
            skin_survival(moved);
            assert_eq!(moved.vertices, variant.vertices);
            assert_eq!(moved.faces, variant.faces);
            assert_eq!(moved.placement.frame().origin, variant.placement.frame().origin + shift);
        }
    }
}

#[test]
fn the_same_native_opening_constructs_on_each_of_the_six_owned_sides() {
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let a = primitives::create_box(BodyId("a".into()), p, 4., 4., 4.).unwrap();
    for (n, high) in SIDES {
        let mut o = [1.; 3];
        o[n] = if high { 1. } else { -0.25 };
        let mut dims = [2.; 3];
        dims[n] = 3.25;
        let b = primitives::create_box(
            BodyId("b".into()),
            RigidPlacement::try_from(Plane { origin: point(o), ..Plane::xy() }).unwrap(),
            dims[0], dims[1], dims[2],
        ).unwrap();
        for (op, volume, area) in [
            (BooleanOpV2::Difference, 52., 120.),
            (BooleanOpV2::Intersection, 12., 32.),
            (BooleanOpV2::Union, 65., 98.),
        ] {
            let result = try_boolean(&a, &b, op, T).unwrap().unwrap();
            let m = measure(&result.bodies[0]).unwrap();
            assert!((m.volume - volume).abs() < T && (m.area - area).abs() < T, "{n}, {high}: {m:?}");
        }
    }
}

#[test]
fn rounded_support_contact_is_not_published_as_a_through_pocket() {
    let p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let a = primitives::create_box(BodyId("a".into()), p, 4., 1., 4.).unwrap();
    let make_tool = |y, d| primitives::create_box(
        BodyId("b".into()),
        RigidPlacement::try_from(Plane { origin: Vec3::new(1., y, 1.), ..Plane::xy() }).unwrap(),
        2., d, 2.,
    ).unwrap();
    let contact = make_tool(-1., 2.);
    assert!(Opening::from_inputs(&a, &contact, T).is_none(), "real contact does not make a blind opening");

    let tool = make_tool(-2f64.powi(-55), 1.);
    let open = Opening::from_inputs(&a, &tool, T).unwrap();
    assert!(open.cutter.represented(open.host, (1, 0, 0.), true).is_err(), "ordinary stock chart cannot encode its distinct rear station");
    let mut live = KernelSessionV2::new("survey-unrepresentable-chart").unwrap();
    live.import_bodies_atomic_at(0, vec![a, tool]).unwrap();
    let checkpoint = live.export_checkpoint_json().unwrap();
    let result = live.execute(KernelCommandV2::Boolean { left: BodyId("a".into()), right: BodyId("b".into()), operation: BooleanOpV2::Difference });
    assert!(result.is_err(), "a real rear wall must not silently become a through hole");
    assert_eq!(live.export_checkpoint_json().unwrap(), checkpoint);
}
