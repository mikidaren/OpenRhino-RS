//! Directed JoinCurves larger than the legacy general planar member list.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::{KernelCurveEditV2, KernelSessionV2},
        Curve3D,
    },
    ControlPoint, NurbsCurve,
};

fn id(s: impl Into<String>) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn point(i: usize) -> Vec3 {
    Vec3::new(i as f64, (i % 2) as f64, 0.)
}
fn chart() -> Value {
    json!({"origin":{"x":0.,"y":0.,"z":0.},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}})
}
fn join_edit(ids: &[EntityIdV2], name: &str, closed: bool) -> Value {
    json!({"operation":"join_curves","pieces":ids,"result":name,"chart":chart(),"closed":closed})
}
fn join(ids: &[EntityIdV2], name: &str, closed: bool) -> KernelCommandV2 {
    serde_json::from_str(
        &json!({"type":"curve_edit","edits":[join_edit(ids,name,closed)]}).to_string(),
    )
    .unwrap()
}
fn sources(n: usize, closed: bool) -> (Vec<KernelEntityV2>, Vec<Vec3>) {
    let mut points = (0..=n).map(point).collect::<Vec<_>>();
    if closed {
        points[n] = points[0];
    }
    let entities = points
        .windows(2)
        .enumerate()
        .map(|(i, p)| KernelEntityV2::Curve {
            id: id(format!("line-{i}")),
            curve: Curve3D::Line {
                start: p[0],
                end: p[1],
            },
        })
        .collect();
    (entities, points)
}
fn native_session(entities: &[KernelEntityV2]) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("large-directed-join").unwrap();
    for batch in entities.chunks(32768) {
        s.import_entities_atomic_at(s.revision(), batch.to_vec())
            .unwrap();
    }
    s
}
fn linked_curve(s: &KernelSessionV2, name: &str, points: &[Vec3], closed: bool) {
    let result = s.entity(&id(name)).unwrap();
    let KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    } = result
    else {
        panic!("expected native degree-one curve")
    };
    assert_eq!(curve.degree, 1);
    assert_eq!(curve.closed, closed);
    assert_eq!(
        curve.control_points,
        points
            .iter()
            .map(|p| ControlPoint::new(*p, 1.))
            .collect::<Vec<_>>()
    );
    let last = (points.len() - 1) as f64;
    assert_eq!(
        curve.knots,
        std::iter::once(0.)
            .chain((0..points.len()).map(|i| i as f64))
            .chain(std::iter::once(last))
            .collect::<Vec<_>>()
    );
}
fn exercise(n: usize, closed: bool) {
    let (original, points) = sources(n, closed);
    let ids = original.iter().map(KernelEntityV2::id).collect::<Vec<_>>();
    let mut s = native_session(&original);
    let rev = s.revision();
    let depth = s.history_depths();
    s.execute(join(&ids, "joined", closed)).unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    assert_eq!(s.entities().count(), n + 1);
    linked_curve(&s, "joined", &points, closed);
    for e in &original {
        assert_eq!(s.entity(&e.id()), Some(e));
    }
    let archive = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("large-join-cold", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), archive);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("joined")).is_none());
    assert_eq!(cold.entities().count(), n);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    linked_curve(&cold, "joined", &points, closed);
    for e in &original {
        assert_eq!(cold.entity(&e.id()), Some(e));
    }
}
#[test]
fn directed_257_open_lines_native_wire_cold() {
    exercise(257, false);
}
#[test]
fn directed_1024_closed_lines_native_wire_cold() {
    exercise(1024, true);
}
#[test]
fn standalone_native_control_capacity_is_actual() {
    exercise(65535, false);
}
#[test]
fn invalid_large_chains_reject_atomically() {
    let (mut original, _) = sources(257, false);
    let ids = original.iter().map(KernelEntityV2::id).collect::<Vec<_>>();
    let unrelated = id("nonline");
    original.push(KernelEntityV2::Curve {
        id: unrelated.clone(),
        curve: Curve3D::NurbsCurve {
            curve: NurbsCurve::new(
                1,
                vec![0., 0., 1., 1.],
                vec![
                    ControlPoint::new(point(256), 1.),
                    ControlPoint::new(point(257), 1.),
                ],
                false,
            )
            .unwrap(),
        },
    });
    let mut s = native_session(&original);
    let before = s.export_checkpoint_json_compact().unwrap();
    let mut bad = ids.clone();
    bad[200] = bad[199].clone();
    assert!(s.execute(join(&bad, "duplicate", false)).is_err());
    bad = ids.clone();
    bad.swap(255, 256);
    assert!(s.execute(join(&bad, "bad-order", false)).is_err());
    bad = ids.clone();
    bad[256] = id("missing");
    assert!(s.execute(join(&bad, "missing-end", false)).is_err());
    bad = ids.clone();
    bad[256] = unrelated;
    let err = s.execute(join(&bad, "not-line", false)).unwrap_err();
    assert!(err.to_string().contains("straight line sources"), "{err}");
    assert!(s.execute(join(&ids, "not-closed", true)).is_err());
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    s.execute(join(&ids, "good", false)).unwrap();
    assert!(s.entity(&id("good")).is_some());
}
#[test]
fn wire_and_typed_batch_limits_are_real_and_other_solvers_stay_bounded() {
    let ids = (0..65536)
        .map(|i| id(format!("curve-{i}")))
        .collect::<Vec<_>>();
    let valid = join_edit(&ids[..65535], "joined", false);
    let invalid = join_edit(&ids, "joined", false);
    assert!(serde_json::from_str::<KernelCommandV2>(
        &json!({"type":"curve_edit","edits":[invalid]}).to_string()
    )
    .is_err());
    let edit: KernelCurveEditV2 = serde_json::from_str(&valid.to_string()).unwrap();
    let mut oversized = edit.clone();
    let KernelCurveEditV2::JoinCurves { pieces, .. } = &mut oversized else {
        unreachable!()
    };
    pieces.push(ids[65535].clone());
    assert!(serde_json::from_str::<KernelCommandV2>(
        &json!({"type":"curve_edit","edits":vec![valid.clone();4]}).to_string()
    )
    .is_ok());
    assert!(serde_json::from_str::<KernelCommandV2>(
        &json!({"type":"curve_edit","edits":vec![valid;5]}).to_string()
    )
    .is_err());
    let mut s = KernelSessionV2::new("batch-limit").unwrap();
    let before = s.export_checkpoint_json_compact().unwrap();
    let err = s
        .execute(KernelCommandV2::CurveEdit {
            edits: vec![oversized],
        })
        .unwrap_err();
    assert!(
        err.to_string().contains("native curve control capacity"),
        "{err}"
    );
    let err = s
        .execute(KernelCommandV2::CurveEdit {
            edits: vec![edit; 5],
        })
        .unwrap_err();
    assert!(err.to_string().contains("control budget"), "{err}");
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    let mut oriented = join_edit(&ids[..257], "oriented", false);
    oriented["operation"] = json!("join_curves_oriented");
    oriented["allow_reverse"] = json!(true);
    oriented["tolerance"] = json!(1e-9);
    assert!(serde_json::from_str::<KernelCommandV2>(
        &json!({"type":"curve_edit","edits":[oriented]}).to_string()
    )
    .is_err());
    let ordinary = json!({"type":"replace_exact","edit":{"operation":"join","sources":&ids[..65],"result":"ordinary","chart":chart(),"closed":false}});
    assert!(serde_json::from_str::<KernelCommandV2>(&ordinary.to_string()).is_err());
}
