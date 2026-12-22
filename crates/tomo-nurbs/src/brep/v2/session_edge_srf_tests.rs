use super::*;
use crate::brep::v2::{tessellate, ParameterRange, ShellKind, Surface3D};
use serde_json::json;
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn line(a: Vec3, b: Vec3) -> Curve3D {
    Curve3D::Line { start: a, end: b }
}
fn setup(cs: Vec<Curve3D>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("edges").unwrap();
    let rows = cs
        .into_iter()
        .enumerate()
        .map(|(i, c)| KernelEntityV2::Curve {
            id: id(&i.to_string()),
            curve: c,
        })
        .collect();
    s.import_entities_atomic_at(0, rows).unwrap();
    s
}
fn cmd(names: &[&str]) -> KernelCommandV2 {
    serde_json::from_value(json!({"type":"edge_srf","id":"sheet","boundaries":names})).unwrap()
}
fn result(s: &KernelSessionV2) -> &BrepBodyV2 {
    s.body(&id("sheet")).unwrap()
}
fn check(s: &KernelSessionV2, n: usize) {
    let b = result(s);
    validate::validate(b, GEOMETRY_TOLERANCE).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    assert_eq!(b.faces.len(), 1);
    assert_eq!(b.loops[0].coedges.len(), n);
    assert_eq!(b.edges.len(), n);
    let m = tessellate::tessellate(b, 0.01).unwrap();
    assert!(!m.triangle_face_ids.is_empty());
}
#[test]
fn edge_srf_triangle_preview_is_exact_same_body_on_commit_undo_cold_redo() {
    let (a, b, c) = (p(0., 0., 5.), p(4., 0., 5.), p(1., 3., 5.));
    let mut s = setup(vec![line(a, b), line(a, c), line(c, b)]);
    let before = s.export_checkpoint_json().unwrap();
    let edit = cmd(&["1", "0", "2"]);
    let pr = s
        .execute(KernelCommandV2::Preview {
            owner: "drawer".into(),
            base_revision: 1,
            edit: Box::new(edit),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = pr.output else {
        panic!()
    };
    assert_eq!(change.upserted, [id("sheet")]);
    assert!(change.removed.is_empty());
    let b = s
        .preview_entity(&lease, &id("sheet"))
        .unwrap()
        .unwrap()
        .clone();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(Some(&b), s.entity(&id("sheet")));
    check(&s, 3);
    assert!(matches!(
        result(&s).faces[0].surface,
        Surface3D::Plane { .. }
    ));
    assert_eq!(s.entities().count(), 4);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("restore", &s.export_checkpoint_json().unwrap())
            .unwrap();
    assert_eq!(cold.entities().count(), 3);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(Some(&b), cold.entity(&id("sheet")));
}
#[test]
fn edge_srf_two_connected_curves_certify_trim_not_degenerate_quad() {
    let (a, b, c) = (p(0., 0., 0.), p(3., 0., 0.), p(1., 3., 0.));
    let mut s = setup(vec![line(b, a), line(b, c)]);
    s.execute(cmd(&["0", "1"])).unwrap();
    check(&s, 3);
    for v in [a, b, c] {
        assert!(result(&s).vertices.iter().any(|q| q.position == v));
    }
}
#[test]
fn edge_srf_exact_line_arc_region_retains_analytic_edge() {
    let mut s = setup(vec![
        Curve3D::Arc {
            frame: Plane::xy(),
            radius: 2.,
            angles: ParameterRange {
                min: 0.,
                max: std::f64::consts::PI,
            },
        },
        line(p(-2., 0., 0.), p(2., 0., 0.)),
    ]);
    s.execute(cmd(&["1", "0"])).unwrap();
    check(&s, 2);
    assert!(result(&s)
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve3D::Arc { radius: 2., .. })));
}
#[test]
fn edge_srf_skew_four_line_cycle_matches_every_picked_support() {
    let (a, b, c, d) = (p(0., 0., 0.), p(4., 0., 0.), p(4., 3., 2.), p(0., 3., 0.));
    let inputs = [line(a, b), line(d, c), line(a, d), line(c, b)];
    let mut s = setup(inputs.to_vec());
    s.execute(cmd(&["1", "0", "3", "2"])).unwrap();
    check(&s, 4);
    let body = result(&s);
    assert!(matches!(
        body.faces[0].surface,
        Surface3D::NurbsSurface { .. }
    ));
    for c in inputs {
        let Curve3D::Line { start: a, end: b } = c else {
            panic!()
        };
        assert!(body.edges.iter().any(
            |e| matches!(e.curve,Curve3D::Line{start,end} if start==a&&end==b || start==b&&end==a)
        ));
    }
}
#[test]
fn edge_srf_two_compatible_polynomial_rails_keep_interior_control_points() {
    use crate::ControlPoint;
    let n = |y: f64, h: f64| {
        NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                ControlPoint::new(p(0., y, 0.), 1.),
                ControlPoint::new(p(2., y, h), 1.),
                ControlPoint::new(p(4., y, 0.), 1.),
            ],
            false,
        )
        .unwrap()
    };
    let ca = n(0., 0.5);
    let cb = n(2., 1.);
    let mut s = setup(vec![
        Curve3D::NurbsCurve { curve: ca.clone() },
        Curve3D::NurbsCurve {
            curve: cb.reverse(),
        },
    ]);
    s.execute(cmd(&["0", "1"])).unwrap();
    check(&s, 4);
    for c in [ca, cb] {
        assert!(result(&s)
            .edges
            .iter()
            .any(|e| matches!(&e.curve,Curve3D::NurbsCurve{curve} if *curve==c)));
    }
}
#[test]
fn edge_srf_disconnected_crossed_and_wrong_kind_are_atomic() {
    let a = p(0., 0., 0.);
    let b = p(2., 2., 0.);
    let c = p(0., 2., 0.);
    let d = p(2., 0., 0.);
    let mut s = setup(vec![
        line(a, b),
        line(b, c),
        line(c, d),
        line(d, a),
        line(p(2. + 1e-12, 0., 0.), a),
    ]);
    s.execute(KernelCommandV2::Point {
        id: id("p"),
        point: a,
    })
    .unwrap();
    let before = s.export_checkpoint_json().unwrap();
    for ids in [
        &["0", "1", "2", "3"][..],
        &["0", "1", "2", "4"],
        &["0", "1", "4"],
        &["0", "p"],
        &["0", "missing"],
    ] {
        assert!(s.execute(cmd(ids)).is_err(), "{ids:?}");
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    for ids in [vec!["a"], vec!["a", "a"], vec!["a", "b", "c", "d", "e"]] {
        assert!(serde_json::from_value::<KernelCommandV2>(
            json!({"type":"edge_srf","id":"x","boundaries":ids})
        )
        .is_err());
    }
}

#[test]
fn edge_srf_hidden_and_locked_boundary_never_authorizes_preview() {
    use crate::brep::v2::session_document::*;
    let uuid = |n: u8| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
    for mode in [DocumentObjectModeV2::Locked, DocumentObjectModeV2::Hidden] {
        let mut s = setup(vec![
            line(p(0., 0., 0.), p(4., 0., 0.)),
            line(p(0., 1., 0.), p(4., 1., 0.)),
        ]);
        let mut edit = |op| {
            s.execute(KernelCommandV2::DocumentEdit { edit: op })
                .unwrap();
        };
        edit(DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uuid(1),
            name: "layer".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }));
        edit(DocumentEditV2::Attach(vec![DocumentObjectV2 {
            id: uuid(2),
            name: "restricted".into(),
            owner: DocumentOwnerV2::Model,
            mode,
            layer: uuid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id("1") },
        }]));
        let before = s.export_checkpoint_json().unwrap();
        assert!(s
            .execute(KernelCommandV2::Preview {
                owner: "drawer".into(),
                base_revision: s.revision(),
                edit: Box::new(cmd(&["0", "1"]))
            })
            .is_err());
        assert!(s.active_preview().is_none());
        assert!(s.execute(cmd(&["1", "0"])).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}
#[test]
fn edge_srf_planar_crossings_or_incompatible_rail_never_change_the_source() {
    use crate::ControlPoint;
    let n = NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        vec![
            ControlPoint::unweighted(p(0., 2., 0.)),
            ControlPoint::unweighted(p(1., 2., 0.2)),
            ControlPoint::unweighted(p(2., 2., 0.)),
        ],
        false,
    )
    .unwrap();
    let mut s = setup(vec![
        line(p(0., 0., 0.), p(2., 0., 0.)),
        Curve3D::NurbsCurve { curve: n },
    ]);
    let before = s.export_checkpoint_json().unwrap();
    assert!(s.execute(cmd(&["0", "1"])).is_err());
    assert_eq!(before, s.export_checkpoint_json().unwrap());
}
