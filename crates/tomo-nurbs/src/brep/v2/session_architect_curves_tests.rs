use super::*;
use crate::brep::v2::session_document::*;
use serde_json::{json, Value as V};
fn id(n: &str) -> EntityIdV2 {
    EntityIdV2(n.into())
}
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn xy() -> V {
    json!({"origin":p(0.,0.,0.),"x_axis":p(1.,0.,0.),"y_axis":p(0.,1.,0.),"normal":p(0.,0.,1.)})
}
fn run(s: &mut KernelSessionV2, v: V) -> Result<KernelReplyV2> {
    s.execute(serde_json::from_value(v).unwrap())
}
fn poly(s: &mut KernelSessionV2, id: &str, pts: &[(f64, f64)], closed: bool) {
    run(s,json!({"type":"polyline","id":id,"points":pts.iter().map(|(x,y)|p(*x,*y,0.)).collect::<Vec<_>>(),"closed":closed})).unwrap();
}
fn initial() -> KernelSessionV2 {
    KernelSessionV2::new("real-curve-command").unwrap()
}
fn fillet(src: &[&str], r: f64) -> V {
    json!({"type":"replace_exact","edit":{"operation":"fillet_corners","sources":src,"output_prefix":"f","chart":xy(),"radius":r}})
}
fn close_cmd(src: &[&str]) -> V {
    json!({"type":"replace_exact","edit":{"operation":"close_curve","sources":src,"output_prefix":"c"}})
}
fn div(src: &[&str], d: V, mark: bool) -> V {
    json!({"type":"divide_curve","sources":src,"output_prefix":"p","mark_ends":mark,"division":d})
}
fn contour(s: &KernelSessionV2, n: &str) -> NurbsCurve {
    match s.entity(&id(n)) {
        Some(KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        }) => curve.clone(),
        other => panic!("expected one NURBS contour, got {other:?}"),
    }
}
fn pos(s: &KernelSessionV2, n: usize) -> Vec3 {
    match s.entity(&id(&format!("p:{n}"))) {
        Some(KernelEntityV2::Point { point, .. }) => *point,
        other => panic!("expected real point, got {other:?}"),
    }
}
fn attached(s: &mut KernelSessionV2, locked: bool) {
    let uid = |i| DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"));
    let layer = DocumentLayerV2 {
        id: uid(1),
        name: "图层".into(),
        parent: None,
        material: None,
        color: [1, 2, 3, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.1,
        visible: true,
        locked,
        expanded: true,
    };
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Initialize(layer),
    })
    .unwrap();
    let obj = DocumentObjectV2 {
        id: uid(2),
        name: "原件".into(),
        layer: uid(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        geometry: DocumentGeometryV2::SessionEntity { id: id("one") },
    };
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Attach(vec![obj]),
    })
    .unwrap();
}
#[test]
fn architect_curve_fillet_is_one_exact_tangent_contour_and_cold_atomic_replacement() {
    let mut s = initial();
    poly(&mut s, "one", &[(0., 0.), (8., 0.), (8., 5.)], false);
    poly(
        &mut s,
        "two",
        &[(0., 0.), (5., 0.), (5., 5.), (0., 5.)],
        true,
    );
    attached(&mut s, false);
    let before = s.revision();
    run(&mut s, fillet(&["one", "two"], 1.)).unwrap();
    assert_eq!(s.revision(), before + 1);
    let c = contour(&s, "f:1");
    assert!(!c.closed);
    assert_eq!((c.degree, c.control_points.len()), (2, 7));
    assert_eq!(c.evaluate(1.), p(7., 0., 0.));
    assert_eq!(c.evaluate(2.), p(8., 1., 0.));
    let t = c.evaluate(1.5);
    assert!(((t.x - 7.).powi(2) + (t.y - 1.).powi(2) - 1.).abs() < 1e-13);
    assert!((t.x - 7.8).abs() < 1e-13 && (t.y - 0.4).abs() < 1e-13); // not a chord
    let handles = &c.control_points;
    assert_eq!(handles[3].pos, p(8., 0., 0.));
    assert_eq!(
        [handles[2].weight, handles[3].weight, handles[4].weight],
        [1., 1., 2.]
    );
    assert!(contour(&s, "f:2").closed);
    assert!(s.entity(&id("one")).is_none());
    let bytes = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &bytes).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), bytes);
    let g = cold.document_graph().unwrap();
    assert!(
        matches!(&g.objects[0].geometry,DocumentGeometryV2::SessionEntity{id:k} if k==&id("f:1"))
    );
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("one")).is_some() && cold.entity(&id("two")).is_some());
    assert!(cold.entity(&id("f:2")).is_none());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(contour(&cold, "f:1"), c);
}
#[test]
fn architect_curve_fillet_oblique_corners_keep_radius_tangencies_layer_and_history() {
    let plane = tomo_geom::Plane::from_origin_normal(p(14., -8., 3.), p(1., 2., 3.));
    let corner = plane.origin;
    let u = plane.x_axis;
    for angle in [37_f64, -63., 137.] {
        let mut s = initial();
        let turn = angle.to_radians();
        let v = u * turn.cos() + plane.y_axis * turn.sin();
        let first = corner - u * 10.;
        let last = corner + v * 10.;
        run(&mut s, json!({"type":"polyline", "id":"one", "points":[first, corner, last], "closed":false})).unwrap();
        attached(&mut s, false);
        let source = contour(&s, "one");
        let before = s.revision();
        let layer = s.document_graph().unwrap().objects[0].layer.clone();
        let radius = 1.25;
        let mut request = fillet(&["one"], radius);
        // A rotated work plane is accepted without reprojection of the source.
        request["edit"]["chart"] = json!({"origin":plane.origin + plane.normal * 8.,
            "x_axis":plane.x_axis, "y_axis":plane.y_axis, "normal":plane.normal});
        run(&mut s, request).unwrap();
        let c = contour(&s, "f:1");
        let span_count = if angle.abs() > 90. {2} else {1};
        let arc_end = (1 + span_count) as f64;
        let setback = radius * (turn.abs() * 0.5).tan();
        let a = corner - u * setback;
        let b = corner + v * setback;
        let center = a + plane.normal.cross(u) * (radius * turn.signum());
        assert_eq!(s.revision(), before + 1);
        assert_eq!(s.document_graph().unwrap().objects[0].layer, layer);
        assert_eq!(c.evaluate(0.), first);
        assert_eq!(c.evaluate(arc_end + 1.), last);
        assert!(c.evaluate(1.).distance(a) < 1e-12);
        assert!(c.evaluate(arc_end).distance(b) < 1e-12);
        let cps = &c.control_points;
        let start_tangent = (cps[3].pos - cps[2].pos).normalize();
        let end_index = 2 + 2 * span_count;
        let end_tangent = (cps[end_index].pos - cps[end_index - 1].pos).normalize();
        assert!(start_tangent.distance(u) < 1e-12);
        assert!(end_tangent.distance(v) < 1e-12);
        for k in 0..=48 {
            let sample = c.evaluate(1. + (arc_end - 1.) * k as f64 / 48.);
            assert!((sample.distance(center) - radius).abs() < 1e-12);
            assert!((sample - plane.origin).dot(plane.normal).abs() < 1e-12);
        }
        let checkpoint = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-fillet", &checkpoint).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(contour(&cold, "one"), source);
        assert!(cold.entity(&id("f:1")).is_none());
        assert_eq!(cold.document_graph().unwrap().objects[0].layer, layer);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(contour(&cold, "f:1"), c);
    }
}
#[test]
fn architect_curve_fillet_closed_spatial_path_and_maximal_fit_are_durable() {
    let mut s = initial();
    run(&mut s, json!({"type":"polyline","id":"one","points":[p(0.,0.,1.),p(5.,0.,2.),p(6.,5.,3.),p(0.,4.,5.)],"closed":true})).unwrap();
    poly(&mut s, "two", &[(0.,0.), (2.,0.), (2.,2.), (0.,2.)], true);
    let rev = s.revision();
    let before = s.export_checkpoint_json().unwrap();
    assert!(run(&mut s, fillet(&["one","two"], 1.001)).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    run(&mut s, fillet(&["one","two"], 1.)).unwrap();
    assert_eq!(s.revision(), rev + 1);
    let spatial = contour(&s, "f:1");
    let (lo, hi) = spatial.domain();
    assert!(spatial.closed);
    assert_eq!(spatial.evaluate(lo), spatial.evaluate(hi));
    let round = contour(&s, "f:2");
    assert!(round.closed);
    assert_eq!(round.control_points.len(), 9); // four arcs with no zero-length lines
    for n in 0..=32 {
        assert!((round.evaluate(n as f64 / 8.).distance(p(1.,1.,0.)) - 1.).abs() < 1e-12);
    }
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-spatial-fillet", &s.export_checkpoint_json().unwrap()).unwrap();
    assert_eq!(contour(&cold, "f:1"), spatial);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("one")).is_some() && cold.entity(&id("two")).is_some());
    assert!(cold.entity(&id("f:1")).is_none() && cold.entity(&id("f:2")).is_none());
}

#[test]
fn architect_curve_close_preserves_old_rational_parameterization_and_adds_exact_chord() {
    let mut s = initial();
    run(&mut s,json!({"type":"nurbs_curve","id":"one","degree":2,"knots":[0.,0.,0.,1.,1.,1.],"controls":[[0.,0.,0.,1.],[2.,4.,0.,2.],[4.,0.,0.,1.]],"closed":false})).unwrap();
    let original = contour(&s, "one");
    run(&mut s, close_cmd(&["one"])).unwrap();
    let c = contour(&s, "c:1");
    assert!(c.closed);
    for t in [0., 0.125, 0.5, 0.875, 1.] {
        assert_eq!(original.evaluate(t), c.evaluate(t));
    }
    assert_eq!(c.evaluate(2.), p(0., 0., 0.));
    let mid = c.evaluate(1.5);
    assert_eq!((mid.y, mid.z), (0., 0.));
    assert!(mid.x > 0. && mid.x < 4.);
    let closed_checkpoint = s.export_checkpoint_json().unwrap();
    assert!(matches!(run(&mut s, close_cmd(&["c:1"])).unwrap().output, KernelOutputV2::Unchanged));
    assert_eq!(s.export_checkpoint_json().unwrap(), closed_checkpoint);
    assert_eq!(contour(&s, "c:1"), c);
}
#[test]
fn architect_curve_close_tiny_gap_and_saturated_knot_keep_source_parameters() {
    let cp=|x,y,z|crate::ControlPoint::new(p(x,y,z),1.);
    for (a,b,gap) in [(0.,1.,2_f64.powi(-33)),(f64::MAX*0.5,f64::MAX,1.)] {
        let original=NurbsCurve::new(3,vec![a,a,a,a,b,b,b,b],
            vec![cp(0.,0.,0.),cp(2.,3.,4.),cp(3.,-2.,5.),cp(gap,0.,0.)],false).unwrap();
        let Curve3D::NurbsCurve { curve }=close(&Curve3D::NurbsCurve {curve:original.clone()}).unwrap() else {panic!()};
        assert!(curve.closed);
        let (lo,hi)=curve.domain();
        assert!(lo< a && hi==b || lo==a && hi>b);
        assert_eq!(curve.control_points.first().unwrap().pos,curve.control_points.last().unwrap().pos);
        for u in [a,a.midpoint(b),b] {
            assert_eq!(curve.evaluate(u),original.evaluate(u));
        }
    }
}

#[test]
fn architect_curve_close_quarter_arc_keeps_curved_edge_and_adds_chord() {
    let mut s = initial();
    let c = Curve3D::Arc {
        frame: tomo_geom::Plane::xy(),
        radius: 4.,
        angles: crate::brep::v2::ParameterRange {
            min: 0.,
            max: std::f64::consts::FRAC_PI_2,
        },
    };
    let Curve3D::NurbsCurve { curve: n } = close(&c).unwrap() else {
        panic!()
    };
    assert!(n.closed);
    assert_eq!(n.knots, [0., 0., 0., 1., 1., 2., 2., 2.]);
    assert_eq!(
        n.control_points.iter().map(|q| ctrl(q.pos, q.weight)).collect::<Vec<_>>(),
        [[4., 0., 0., 1.], [4., 4., 0., 1.], [0., 4., 0., 2.],
         [2., 2., 0., 2.], [4., 0., 0., 2.]]
    );
    let a = n.evaluate(0.5);
    assert!((a.x * a.x + a.y * a.y - 16.).abs() < 1e-12);
    let b = n.evaluate(1.5);
    assert!((b.x + b.y - 4.).abs() < 1e-12);
    assert_eq!(n.evaluate(2.), n.evaluate(0.));
    poly(&mut s, "bad", &[(0., 0.), (2., 0.), (4., 0.)], false);
    let checkpoint = s.export_checkpoint_json().unwrap();
    assert!(run(&mut s, close_cmd(&["bad"])).is_err());
    assert_eq!(checkpoint, s.export_checkpoint_json().unwrap());
}
#[test]
fn architect_curve_close_noncardinal_arcs_keeps_support_chord_and_authored_history() {
    use tomo_geom::Plane;
    for (frame, start_deg, sweep_deg) in [
        (Plane::xy(), 0_f64, 45_f64),
        (Plane::from_origin_normal(p(14., -8., 3.), p(2., -1., -3.)), 17., 60.),
        (Plane::from_origin_normal(p(-4., 9., 2.), p(1., 2., 3.)), 310., 125.),
    ] {
        let mut s = initial();
        let radius = 4.;
        let a = start_deg.to_radians();
        let b = (start_deg + sweep_deg).to_radians();
        run(&mut s, json!({"type":"arc","id":"one","placement":frame,"radius":radius,
            "angles":{"min":a,"max":b}})).unwrap();
        attached(&mut s, false);
        let original = s.entity(&id("one")).unwrap().clone();
        let original_graph = s.document_graph().unwrap().clone();
        let original_row = &original_graph.objects[0];
        let before = s.revision();
        run(&mut s, close_cmd(&["one"])).unwrap();
        assert_eq!(s.revision(), before + 1);
        assert!(s.entity(&id("one")).is_none());
        let c = contour(&s, "c:1");
        assert!(c.closed);
        assert_eq!((c.degree, c.domain()), (2, (0., 2.)));
        let start = frame.point_at(radius * a.cos(), radius * a.sin());
        let end = frame.point_at(radius * b.cos(), radius * b.sin());
        assert!(c.evaluate(0.).distance(start) < 1e-12);
        assert!(c.evaluate(1.).distance(end) < 1e-12);
        assert_eq!(c.evaluate(0.), c.evaluate(2.));
        let forward = frame.y_axis * a.cos() - frame.x_axis * a.sin();
        assert!(c.tangent(0.).distance(forward) < 1e-12);
        for k in 1..64 {
            let t = f64::from(k) / 64.;
            let radial = c.evaluate(t) - frame.origin;
            assert!(radial.dot(frame.normal).abs() < 1e-12);
            assert!((radial.length() - radius).abs() < 1e-12);
            let phase = radial.dot(frame.y_axis).atan2(radial.dot(frame.x_axis));
            assert!((phase - a).rem_euclid(std::f64::consts::TAU) < b - a);
            let q = c.evaluate(1. + t) - end;
            let chord = start - end;
            assert!(q.cross(chord).length() < 1e-11);
            assert!(q.dot(chord) > 0. && q.dot(chord) < chord.dot(chord));
        }
        let graph = s.document_graph().unwrap().clone();
        let row = &graph.objects[0];
        assert_eq!(row.layer, original_row.layer);
        assert_eq!(row.name, original_row.name);
        assert!(matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id: k } if k == &id("c:1")));
        let checkpoint = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-close-arc", &checkpoint).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entity(&id("one")), Some(&original));
        assert!(cold.entity(&id("c:1")).is_none());
        assert_eq!(cold.document_graph(), Some(&original_graph));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(contour(&cold, "c:1"), c);
        assert_eq!(cold.document_graph(), Some(&graph));
    }
}

#[test]
fn architect_curve_close_rejects_degenerate_arc_and_never_partially_replaces() {
    let bad = Curve3D::Arc {
        frame: tomo_geom::Plane::xy(),
        radius: 4.,
        angles: crate::brep::v2::ParameterRange { min: 1., max: 1. + 1e-12 },
    };
    assert!(close(&bad).is_err());
    let mut s = initial();
    run(&mut s, json!({"type":"arc","id":"one","placement":xy(),"radius":4.,
        "angles":{"min":0.1,"max":1.0}})).unwrap();
    run(&mut s, json!({"type":"line","id":"collinear","start":p(0.,0.,0.),"end":p(2.,1.,0.)})).unwrap();
    let before = s.export_checkpoint_json().unwrap();
    assert!(run(&mut s, close_cmd(&["one", "collinear"])).unwrap_err().to_string().contains("open noncollinear"));
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    run(&mut s, close_cmd(&["one"])).unwrap();
    assert!(contour(&s, "c:1").closed);
}

#[test]
fn architect_curve_divide_length_and_count_are_real_stations_not_equal_parameters() {
    let mut s = initial();
    poly(&mut s, "one", &[(0., 0.), (6., 0.), (6., 2.)], false);
    run(
        &mut s,
        div(&["one"], json!({"mode":"count","segments":4}), true),
    )
    .unwrap();
    assert_eq!(
        (pos(&s, 2), pos(&s, 3), pos(&s, 4)),
        (p(2., 0., 0.), p(4., 0., 0.), p(6., 0., 0.))
    );
    assert_eq!((pos(&s, 1), pos(&s, 5)), (p(0., 0., 0.), p(6., 2., 0.)));
    let doc = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &doc).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("p:1")).is_none() && cold.entity(&id("one")).is_some());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(pos(&cold, 4), p(6., 0., 0.));
    let mut s = initial();
    poly(&mut s, "one", &[(0., 0.), (3., 0.), (3., 5.)], false);
    run(
        &mut s,
        div(&["one"], json!({"mode":"length","spacing":2.5}), false),
    )
    .unwrap();
    assert_eq!(
        (pos(&s, 1), pos(&s, 2), pos(&s, 3)),
        (p(2.5, 0., 0.), p(3., 2., 0.), p(3., 4.5, 0.))
    );
    assert!(s.entity(&id("p:4")).is_none());
}
#[test]
fn architect_curve_divide_circle_follows_analytic_support_seam_once_multiple_sources() {
    let mut s = initial();
    run(
        &mut s,
        json!({"type":"circle","id":"circle","placement":xy(),"radius":4.}),
    )
    .unwrap();
    poly(&mut s, "chain", &[(0., 0.), (4., 0.)], false);
    run(
        &mut s,
        div(
            &["circle", "chain"],
            json!({"mode":"count","segments":8}),
            true,
        ),
    )
    .unwrap();
    assert_eq!(pos(&s, 1), p(4., 0., 0.));
    assert_eq!(pos(&s, 3), p(0., 4., 0.));
    let a = pos(&s, 2);
    assert!((a.x - 8f64.sqrt()).abs() < 1e-14 && (a.y - 8f64.sqrt()).abs() < 1e-14);
    assert_eq!(pos(&s, 9), p(0., 0., 0.));
    assert_eq!(pos(&s, 17), p(4., 0., 0.));
    assert!(s.entity(&id("p:18")).is_none());
}
#[test]
fn architect_curve_rejections_do_not_partially_publish_or_reserve_ids() {
    let mut s = initial();
    poly(&mut s, "one", &[(0., 0.), (4., 0.), (4., 3.)], false);
    poly(&mut s, "short", &[(0., 0.), (1., 0.), (1., 1.)], false);
    run(
        &mut s,
        json!({"type":"point","id":"pt","point":p(0.,0.,0.)}),
    )
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    for req in [
        fillet(&["one", "short"], 1.125),
        fillet(&["one"], 0.),
        close_cmd(&["one", "pt"]),
        div(&["one", "pt"], json!({"mode":"count","segments":4}), true),
        div(
            &["one", "short"],
            json!({"mode":"count","segments":200}),
            true,
        ),
        div(&["one"], json!({"mode":"length","spacing":0}), true),
        div(&["one"], json!({"mode":"count","segments":1}), false),
    ] {
        assert!(run(&mut s, req).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    // The formerly staged output name is still free after the failed second target.
    run(&mut s, fillet(&["one"], 0.5)).unwrap();
    let rounded = contour(&s, "f:1");
    let revision = s.revision();
    run(&mut s, div(&["f:1"], json!({"mode":"length","spacing":1.}), true)).unwrap();
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(pos(&s, 1), p(0., 0., 0.));
    assert_eq!(pos(&s, 8), p(4., 3., 0.));
    assert!(s.entity(&id("p:9")).is_none());
    // The 4 m station lies on the radius-0.5 fillet, 1 radian after
    // the first tangent point at 3.5 m, not on a chord across the arc.
    let arc_station = p(3.5 + 0.5 * 1_f64.sin(), 0.5 - 0.5 * 1_f64.cos(), 0.);
    assert!(pos(&s, 5).distance(arc_station) < GEOMETRY_TOLERANCE);
    assert_eq!(contour(&s, "f:1"), rounded);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!((1..=8).all(|i| s.entity(&id(&format!("p:{i}"))).is_none()));
    assert_eq!(contour(&s, "f:1"), rounded);
    let mut s = initial();
    poly(&mut s, "one", &[(0., 0.), (4., 0.), (4., 3.)], false);
    attached(&mut s, true);
    let before = s.export_checkpoint_json().unwrap();
    for req in [
        fillet(&["one"], 0.5),
        close_cmd(&["one"]),
        div(&["one"], json!({"mode":"count","segments":3}), true),
    ] {
        assert!(run(&mut s, req).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn architect_curve_rejects_unresolvable_short_large_radius_arc_and_overlong_output_names() {
    let mut s = initial();
    run(&mut s,json!({"type":"arc","id":"large","placement":xy(),"radius":1e12,"angles":{"min":1.,"max":1.0000000001}})).unwrap();
    poly(&mut s, "one", &[(0., 0.), (4., 0.), (4., 3.)], false);
    let old = s.export_checkpoint_json().unwrap();
    assert!(run(
        &mut s,
        div(&["large"], json!({"mode":"count","segments":4}), true)
    )
    .is_err());
    let mut bad = div(&["one"], json!({"mode":"count","segments":4}), true);
    bad["output_prefix"] = json!("x".repeat(193));
    assert!(run(&mut s, bad).is_err());
    assert_eq!(old, s.export_checkpoint_json().unwrap());
}

#[test]
fn architect_close_leaves_closed_inputs_and_named_bindings_untouched() {
    let mut s = initial();
    run(&mut s, json!({"type":"arc","id":"one","placement":xy(),"radius":3.,
        "angles":{"min":0.,"max":1.1}})).unwrap();
    run(&mut s, json!({"type":"circle","id":"circle","placement":xy(),"radius":2.})).unwrap();
    poly(&mut s, "loop", &[(0., 0.), (2., 0.), (2., 2.), (0., 2.)], true);
    attached(&mut s, false);

    let mut closed_row = s.document_graph().unwrap().objects[0].clone();
    closed_row.id = DocumentIdV2("00000000-0000-0000-0000-000000000003".into());
    closed_row.name = "Closed object".into();
    closed_row.geometry = DocumentGeometryV2::SessionEntity { id: id("circle") };
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Attach(vec![closed_row.clone()]),
    }).unwrap();
    let graph = s.document_graph().unwrap().clone();
    let circle = s.entity(&id("circle")).unwrap().clone();
    let loop_entity = s.entity(&id("loop")).unwrap().clone();
    let source = s.entity(&id("one")).unwrap().clone();
    let checkpoint = s.export_checkpoint_json().unwrap();
    let revision = s.revision();

    let noop = close_cmd(&["circle", "loop"]);
    assert!(matches!(run(&mut s, noop.clone()).unwrap().output, KernelOutputV2::Unchanged));
    assert!(matches!(run(&mut s, json!({"type":"preview","owner":"close","base_revision":revision,"edit":noop})),
        Err(KernelSessionErrorV2::PreviewUnchanged)));
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);

    let mut loose = initial();
    loose.import_entities_atomic_at(0, vec![source.clone(), circle.clone()]).unwrap();
    run(&mut loose, close_cmd(&["one", "circle"])).unwrap();
    assert!(contour(&loose, "c:1").closed);
    assert!(loose.entity(&id("c:2")).is_none());
    assert_eq!(loose.entity(&id("circle")), Some(&circle));

    let edit = close_cmd(&["circle", "one", "loop"]);
    let preview = |s: &mut KernelSessionV2| {
        let reply = run(s, json!({"type":"preview","owner":"close","base_revision":revision,"edit":edit})).unwrap();
        let KernelOutputV2::Preview { lease, change } = reply.output else { panic!("missing CloseCrv preview"); };
        assert_eq!(change.upserted, vec![id("c:2")]);
        assert_eq!(change.removed, vec![id("one")]);
        assert!(matches!(s.preview_entity(&lease, &id("c:2")).unwrap(),
            Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) if curve.closed));
        lease
    };
    let lease = preview(&mut s);
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
    let lease = preview(&mut s);
    assert_eq!(s.execute(KernelCommandV2::CommitPreview { lease }).unwrap().revision, revision + 1);
    assert_eq!(s.entity(&id("circle")), Some(&circle));
    assert_eq!(s.entity(&id("loop")), Some(&loop_entity));
    assert!(s.entity(&id("c:1")).is_none() && s.entity(&id("c:3")).is_none());
    assert!(s.entity(&id("one")).is_none());
    let after = s.document_graph().unwrap();
    assert!(after.objects.contains(&closed_row));
    let new = after.objects.iter().find(|row| {
        matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id: key } if *key == id("c:2"))
    }).unwrap();
    assert_eq!(new.layer, graph.objects[0].layer);
    assert_eq!(new.name, graph.objects[0].name);
    let mut cold = KernelSessionV2::import_checkpoint_json("mixed-close-cold", &s.export_checkpoint_json().unwrap()).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&graph));
    assert_eq!(cold.entity(&id("one")), Some(&source));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(after));
    assert_eq!(cold.entity(&id("c:2")), s.entity(&id("c:2")));
}
