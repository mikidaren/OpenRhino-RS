use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        bake_exact_node, evaluate_exact_node, evaluate_exact_preview_batch, ExactOutputPin,
        ExactPreviewVisualValue,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::KernelSessionV2,
        validate::validate,
        BodyId, Curve3D, ShellKind,
    },
    NurbsCurve,
};
fn n(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0.; 2],
        params: p.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
        label: None,
    }
}
fn v(x: f64, y: f64, z: f64) -> PinValue {
    PinValue::Vec3(Vec3::new(x, y, z))
}
fn f(x: f64) -> PinValue {
    PinValue::Float(x)
}
fn s(x: &str) -> PinValue {
    PinValue::String(x.into())
}
fn graph(nodes: Vec<NodeInstance>, edges: &[(&str, &str, &str, &str)]) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Roof curves".into(),
        description: String::new(),
        nodes,
        wires: edges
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
fn preview(g: &BlueprintGraph, id: &str, port: &str) -> ExactPreviewVisualValue {
    let r = evaluate_exact_preview_batch(
        g,
        &[ExactOutputPin {
            node: id.into(),
            port: port.into(),
            body: BodyId("visual".into()),
        }],
    )
    .unwrap();
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert!(r.bodies.is_empty());
    r.visuals.into_iter().next().unwrap().value
}
fn curve(g: &BlueprintGraph, id: &str, port: &str) -> Curve3D {
    let ExactPreviewVisualValue::Native(KernelEntityV2::Curve { curve, .. }) = preview(g, id, port)
    else {
        panic!("real native curve")
    };
    curve
}
fn nurbs(g: &BlueprintGraph, id: &str) -> NurbsCurve {
    let Curve3D::NurbsCurve { curve } = curve(g, id, "curve") else {
        panic!("native spline")
    };
    curve
}
fn endpoints() -> (PinValue, PinValue) {
    (v(0.15, 0.23, 5.), v(12.15, 0.23, 5.))
}
fn cat(mode: Option<&str>, sag: f64) -> NodeInstance {
    let (a, b) = endpoints();
    let mut p = vec![
        ("from", a),
        ("to", b),
        ("sag", f(sag)),
        ("samples", PinValue::Int(16)),
    ];
    if let Some(m) = mode {
        p.push(("mode", s(m)));
    }
    n("roof", "curve.catenary", &p)
}
fn para() -> NodeInstance {
    n(
        "roof",
        "curve.parabola",
        &[
            ("mode", s("span")),
            ("center", v(0.15, 0.23, 1.)),
            ("axis", v(0.6, 0.8, 0.)),
            ("up", v(0., 0., 1.)),
            ("span", f(12.)),
            ("height", f(3.)),
        ],
    )
}
fn hyper() -> NodeInstance {
    n(
        "roof",
        "curve.hyperbola",
        &[
            ("mode", s("axes")),
            ("center", v(0.15, 0.23, 1.)),
            ("axis", v(0.6, 0.8, 0.)),
            ("up", v(0., 0., 1.)),
            ("a", f(3.)),
            ("b", f(2.)),
            ("extent", f(1.6)),
        ],
    )
}
fn check_cat(c: &NurbsCurve) {
    let a = 9.315473186963_f64;
    let (lo, hi) = c.domain();
    let mut error = 0f64;
    let mut station = 0.;
    for i in 0..=20000 {
        let p = c.evaluate(lo + (hi - lo) * i as f64 / 20000.);
        let x = p.x - 0.15;
        let z = 5. - a * ((6. / a).cosh() - ((x - 6.) / a).cosh());
        error = error.max((p.z - z).abs());
        assert!(x + 1e-9 >= station);
        station = x;
    }
    println!("measured catenary error={:.9}mm", 1000. * error);
    assert!(error < 0.001);
}
#[test]
fn old_web_sag_and_rust_length_match_analytic_roof() {
    let gr = graph(vec![cat(None, 2.)], &[]);
    let c = nurbs(&gr, "roof");
    check_cat(&c);
    let (a, b) = endpoints();
    let gr = graph(
        vec![n(
            "roof",
            "curve.catenary",
            &[
                ("origin", a),
                ("end", b),
                ("length", f(12.847084143548)),
                ("count", PinValue::Int(17)),
            ],
        )],
        &[],
    );
    check_cat(&nurbs(&gr, "roof"));
}
#[test]
fn new_zero_sag_is_line_but_old_web_zero_preserves_legacy_mm() {
    let gr = graph(vec![cat(Some("sag"), 0.)], &[]);
    assert!(matches!(curve(&gr, "roof", "curve"), Curve3D::Line { .. }));
    let gr = graph(vec![cat(None, 0.)], &[]);
    let c = nurbs(&gr, "roof");
    let (a, b) = c.domain();
    assert!((c.evaluate((a + b) * 0.5).z - 4.999).abs() < 0.00001);
}
#[test]
fn old_vertical_axes_remain_distinct() {
    let from = v(0.15, 0.23, 0.);
    let to = v(0.15, 0.23, 4.);
    let gr = graph(
        vec![n(
            "roof",
            "curve.catenary",
            &[("from", from.clone()), ("to", to.clone()), ("sag", f(1.))],
        )],
        &[],
    );
    let c = nurbs(&gr, "roof");
    let (a, b) = c.domain();
    assert!((c.evaluate((a + b) * 0.5).y - 1.23).abs() < 0.001);
    let gr = graph(
        vec![n(
            "roof",
            "curve.catenary",
            &[("origin", from), ("end", to), ("length", f(5.))],
        )],
        &[],
    );
    let c = nurbs(&gr, "roof");
    let (a, b) = c.domain();
    assert!(c.evaluate((a + b) * 0.5).y < 0.23);
}
#[test]
fn oblique_parabola_and_hyperbola_are_true_conics() {
    let o = Vec3::new(0.15, 0.23, 1.);
    let u = Vec3::new(0.6, 0.8, 0.);
    let c = nurbs(&graph(vec![para()], &[]), "roof");
    assert_eq!(c.degree, 2);
    assert_eq!(c.control_points.len(), 3);
    for i in 0..=128 {
        let p = c.evaluate(i as f64 / 128.) - o;
        let x = p.dot(u);
        assert!((p.z - 3. * (1. - (x / 6.).powi(2))).abs() < 1e-11);
    }
    let c = nurbs(&graph(vec![hyper()], &[]), "roof");
    assert_eq!(c.degree, 2);
    assert_eq!(c.control_points.len(), 3);
    assert!(c.control_points.iter().all(|p| p.weight > 0.));
    for i in 0..=128 {
        let p = c.evaluate(i as f64 / 128.) - o;
        assert!(((p.dot(u) / 3.).powi(2) - (p.z / 2.).powi(2) - 1.).abs() < 1e-11);
    }
}
#[test]
fn true_roofs_drive_division_move_extrusion_atomic_bake_and_cold() {
    for (roof, offset) in [
        (cat(Some("sag"), 2.), Vec3::unit_y()),
        (para(), Vec3::new(0.8, -0.6, 0.)),
        (hyper(), Vec3::new(0.8, -0.6, 0.)),
    ] {
        let gr = graph(
            vec![
                roof,
                n(
                    "divide",
                    "list.curve_divide",
                    &[("count", PinValue::Int(7))],
                ),
                n(
                    "move",
                    "transform.move",
                    &[("offset", PinValue::Vec3(offset))],
                ),
                n(
                    "sheet",
                    "solid.extrude",
                    &[
                        ("direction", PinValue::Vec3(offset * 2.)),
                        ("cap", PinValue::Bool(false)),
                    ],
                ),
            ],
            &[
                ("roof", "curve", "divide", "curve"),
                ("roof", "curve", "move", "geometry"),
                ("move", "geometry", "sheet", "curve"),
            ],
        );
        let guide = curve(&gr, "roof", "curve");
        let ExactPreviewVisualValue::Points(p) = preview(&gr, "divide", "points") else {
            panic!("divide")
        };
        assert_eq!(p.len(), 7);
        let id = BodyId("roof-sheet".into());
        let body = evaluate_exact_node(&gr, "sheet", id.clone()).unwrap();
        validate(&body, 1e-9).unwrap();
        assert_eq!(body.shells[0].kind, ShellKind::Open);
        let mut doc = KernelSessionV2::new("roof").unwrap();
        bake_exact_node(&gr, "sheet", id.clone(), &mut doc, 0).unwrap();
        assert_eq!(doc.entities().count(), 1);
        doc.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(doc.entities().count(), 0);
        doc.execute(KernelCommandV2::Redo {}).unwrap();
        let cold =
            KernelSessionV2::import_checkpoint_json("cold", &doc.export_checkpoint_json().unwrap())
                .unwrap();
        assert_eq!(cold.body(&EntityIdV2(id.0)).unwrap(), &body);
        assert_eq!(curve(&gr, "roof", "curve"), guide);
    }
}
#[test]
fn roof_skin_loft_and_slider_wires_keep_real_curves() {
    let gr = graph(
        vec![
            cat(Some("sag"), 2.),
            n(
                "sag",
                "input.float_slider",
                &[("value", f(2.)), ("min", f(0.)), ("max", f(4.))],
            ),
            n("move", "transform.move", &[("offset", v(0., 3., 0.))]),
            n("sections", "list.collect_curves", &[]),
            n("skin", "nurbs.loft", &[]),
        ],
        &[
            ("sag", "value", "roof", "sag"),
            ("roof", "curve", "move", "geometry"),
            ("roof", "curve", "sections", "c0"),
            ("move", "geometry", "sections", "c1"),
            ("sections", "curves", "skin", "curves"),
        ],
    );
    let original = nurbs(&gr, "roof");
    check_cat(&original);
    let body = evaluate_exact_node(&gr, "skin", BodyId("skin".into())).unwrap();
    validate(&body, 1e-9).unwrap();
    assert_eq!(body.shells[0].kind, ShellKind::Open);
    let mut changed = gr.clone();
    changed.nodes[1].params.insert("value".into(), f(3.));
    let modified = nurbs(&changed, "roof");
    assert_ne!(modified, original);
    let new_body = evaluate_exact_node(&changed, "skin", BodyId("skin".into())).unwrap();
    assert_ne!(body, new_body);
    validate(&new_body, 1e-9).unwrap();
}
#[test]
fn legacy_rust_conics_keep_focus_and_xy_parameter_semantics() {
    let o = Vec3::new(0.15, 0.23, 1.);
    let gr = graph(
        vec![n(
            "roof",
            "curve.parabola",
            &[
                ("origin", PinValue::Vec3(o)),
                ("center", PinValue::Vec3(o + Vec3::unit_z() * 2.)),
                ("length", f(5.)),
                ("count", PinValue::Int(32)),
            ],
        )],
        &[],
    );
    let c = nurbs(&gr, "roof");
    assert!(c.evaluate(0.5).distance(o) < 1e-12);
    assert!(c.evaluate(1.).distance(o + Vec3::new(5., 0., 25. / 8.)) < 1e-12);
    let gr = graph(
        vec![n(
            "roof",
            "curve.hyperbola",
            &[
                ("center", PinValue::Vec3(o)),
                ("radius", f(3.)),
                ("height", f(2.)),
                ("length", f(1.)),
                ("count", PinValue::Int(32)),
            ],
        )],
        &[],
    );
    let c = nurbs(&gr, "roof");
    assert!(c.evaluate(0.5).distance(o + Vec3::new(3., 0., 0.)) < 1e-12);
    assert!(
        c.evaluate(1.)
            .distance(o + Vec3::new(3. * 1f64.cosh(), 2. * 1f64.sinh(), 0.))
            < 1e-12
    );
}
#[test]
fn reusable_roof_fixture_opens_and_evaluates_three_native_sheets() {
    let gr: BlueprintGraph = serde_json::from_str(include_str!(
        "../../../apps/desktop/proofs/fixtures/parametric-roof-curves.orbp"
    ))
    .unwrap();
    for id in ["cat_loft", "para_sheet", "hyper_sheet"] {
        let b = evaluate_exact_node(&gr, id, BodyId(id.into())).unwrap();
        validate(&b, 1e-9).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Open);
    }
    let ExactPreviewVisualValue::Points(p) = preview(&gr, "stations", "points") else {
        panic!("native station visual")
    };
    assert_eq!(p.len(), 9);
}

#[test]
fn tilted_catenary_refines_low_initial_sampling_and_preserves_small_sag() {
    let start = Vec3::new(0.15, 0.23, 2.);
    let end = Vec3::new(12.15, 5.23, 4.);
    let chord = end - start;
    let axis = chord.normalize();
    let down = (-Vec3::unit_z() - axis * axis.dot(-Vec3::unit_z())).normalize();
    for sag in [3., 0.00001] {
        let gr = graph(
            vec![n(
                "roof",
                "curve.catenary",
                &[
                    ("mode", s("sag")),
                    ("from", PinValue::Vec3(start)),
                    ("to", PinValue::Vec3(end)),
                    ("sag", f(sag)),
                    ("samples", PinValue::Int(4)),
                ],
            )],
            &[],
        );
        let c = nurbs(&gr, "roof");
        assert!(c.start_point().distance(start) < 1e-9);
        assert!(c.end_point().distance(end) < 1e-9);
        let (a, b) = c.domain();
        let middle = c.evaluate((a + b) * 0.5);
        let actual = (middle - (start + chord * 0.5)).dot(down);
        assert!((actual - sag).abs() < 0.0001, "{actual} vs {sag}");
        if sag > 1. {
            assert!(
                c.control_points.len() > 5,
                "adaptive sampling should refine the initial 5 points"
            );
        }
    }
}
