use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin, ExactOutputPin,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2}, measure::measure, session::KernelSessionV2, BodyId, ShellKind,
};

fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0.; 2],
        params: params
            .iter()
            .map(|(p, v)| ((*p).into(), v.clone()))
            .collect(),
        label: None,
    }
}

fn graph(nodes: Vec<NodeInstance>, wires: &[(&str, &str, &str, &str)]) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Native Blueprint shapes".into(),
        description: String::new(),
        nodes,
        wires: wires
            .iter()
            .map(|&(a, x, b, y)| Wire {
                id: format!("{a}.{x}/{b}.{y}"),
                from_node: a.into(),
                from_pin: x.into(),
                to_node: b.into(),
                to_pin: y.into(),
            })
            .collect(),
    }
}

fn output(node: &str) -> ExactOutputPin {
    ExactOutputPin {
        node: node.into(),
        port: "geometry".into(),
        body: BodyId("preview:member".into()),
    }
}

#[test]
fn native_beam_group_matches_ordered_point_lists_and_bakes_every_rod() {
    let starts = [Vec3::new(0.15, 0.23, 0.4), Vec3::new(4.3, 2.2, 1.4)];
    let ends = [
        Vec3::new(0.75, 2.734, 3.1),
        Vec3::new(2.5, -0.5, 4.9),
        Vec3::new(1., 0., 6.),
    ];
    let displacement = Vec3::new(0.3, -0.2, 0.58);
    let (w, d) = (0.24, 0.38);
    let g = graph(
        vec![
            node(
                "lattice",
                "list.beams_between",
                &[
                    ("starts", PinValue::Vec3List(starts.to_vec())),
                    ("ends", PinValue::Vec3List(ends.to_vec())),
                    ("width", PinValue::Float(w)),
                    ("depth", PinValue::Float(d)),
                ],
            ),
            node(
                "move",
                "transform.move",
                &[("offset", PinValue::Vec3(displacement))],
            ),
        ],
        &[("lattice", "geometry", "move", "geometry")],
    );
    let preview = evaluate_exact_preview_batch(&g, &[output("move")]).unwrap();
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    assert_eq!(preview.groups.len(), 1);
    assert_eq!(preview.bodies.len(), ends.len());
    assert_eq!(
        preview.groups[0].members,
        preview
            .bodies
            .iter()
            .map(|b| b.id.clone())
            .collect::<Vec<_>>()
    );
    for (i, (body, end)) in preview.bodies.iter().zip(ends).enumerate() {
        let start = starts[i.min(starts.len() - 1)];
        let span = start.distance(end);
        assert_eq!(body.faces.len(), 6);
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        let section_center = Vec3::new(w / 2., d / 2., 0.);
        assert!(
            body.placement
                .world_point(section_center)
                .unwrap()
                .distance(start + displacement)
                < 1e-9
        );
        assert!(
            body.placement
                .world_point(section_center + Vec3::unit_z() * span)
                .unwrap()
                .distance(end + displacement)
                < 1e-9
        );
        assert!((measure(body).unwrap().volume - span * w * d).abs() < 1e-9);
    }

    let ids: Vec<_> = (0..ends.len())
        .map(|i| BodyId(format!("authored:{i}")))
        .collect();
    let pins: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, body)| ExactBakePin {
            node: "move",
            port: "geometry",
            body,
            item: Some(i),
        })
        .collect();
    assert!(evaluate_exact_bake_pins(&g, &pins[1..]).is_err());
    let baked = evaluate_exact_bake_pins(&g, &pins).unwrap();
    let mut session = KernelSessionV2::new("nest-lattice").unwrap();
    session.import_bodies_atomic_at(0, baked.clone()).unwrap();
    assert_eq!(session.revision(), 1);
    let checkpoint = session.export_checkpoint_json().unwrap();
    let mut session =
        KernelSessionV2::import_checkpoint_json("cold-nest-lattice", &checkpoint).unwrap();
    for body in baked {
        assert_eq!(session.body(&EntityIdV2::from(&body.id)).unwrap(), &body);
    }
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(session.entities().count(), ids.len());
}

#[test]
fn beam_group_propagates_empty_point_list_as_no_members() {
    let g = graph(
        vec![node(
            "empty",
            "list.beams_between",
            &[("ends", PinValue::Vec3List(vec![Vec3::new(1., 1., 1.)]))],
        )],
        &[],
    );
    let preview = evaluate_exact_preview_batch(&g, &[output("empty")]).unwrap();
    assert!(preview.diagnostics.is_empty());
    assert_eq!(preview.groups.len(), 1);
    assert!(preview.groups[0].members.is_empty());
    assert!(preview.bodies.is_empty());
}

#[test]
fn native_single_beam_reuses_the_same_sloped_placement() {
    let (start, end) = (Vec3::new(1.15, 0.23, 0.4), Vec3::new(3.734, 2.18, 2.82));
    let (w, d) = (0.22, 0.31);
    let g = graph(
        vec![node(
            "rod",
            "solid.beam",
            &[
                ("start", PinValue::Vec3(start)),
                ("end", PinValue::Vec3(end)),
                ("width", PinValue::Float(w)),
                ("depth", PinValue::Float(d)),
            ],
        )],
        &[],
    );
    let preview = evaluate_exact_preview_batch(&g, &[output("rod")]).unwrap();
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    let body = &preview.bodies[0];
    let span = start.distance(end);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
    assert!((measure(body).unwrap().volume - span * w * d).abs() < 1e-9);
    let center = Vec3::new(w / 2., d / 2., 0.);
    assert!(body.placement.world_point(center).unwrap().distance(start) < 1e-9);
    assert!(
        body.placement
            .world_point(center + Vec3::unit_z() * span)
            .unwrap()
            .distance(end)
            < 1e-9
    );
}
