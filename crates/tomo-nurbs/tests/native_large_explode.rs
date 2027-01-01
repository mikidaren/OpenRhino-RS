//! Independent whole-root Explode can scale to the actual one-journal budget.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        primitives::create_box,
        session::{ExactReplacementV2, KernelSessionV2},
        session_document::{
            DocumentEditV2, DocumentGeometryV2, DocumentIdV2, DocumentLayerV2,
            DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
        },
        BodyId, Curve3D, RigidPlacement, ShellKind,
    },
    ControlPoint, NurbsCurve,
};

fn entity_id(s: impl Into<String>) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn doc_id(n: usize) -> DocumentIdV2 {
    DocumentIdV2(format!("a1593000-44af-4f59-a724-{n:012x}"))
}
fn line_chain(id: EntityIdV2, segments: usize, x: f64) -> KernelEntityV2 {
    let poles = (0..=segments)
        .map(|i| ControlPoint::new(Vec3::new(x + i as f64, (i % 2) as f64, 0.), 1.))
        .collect();
    let knots = std::iter::once(0.)
        .chain((0..=segments).map(|i| i as f64))
        .chain(std::iter::once(segments as f64))
        .collect();
    KernelEntityV2::Curve {
        id,
        curve: Curve3D::NurbsCurve {
            curve: NurbsCurve::new(1, knots, poles, false).unwrap(),
        },
    }
}
fn explode(ids: &[EntityIdV2], curves_only: bool, prefix: &str) -> KernelCommandV2 {
    // Test precisely the JSON command used by the browser/CLI, not just a typed Rust call.
    let wire = serde_json::json!({"type":"replace_exact","edit":{
        "operation":if curves_only {"explode_curves"}else{"explode_objects"},
        "sources":ids,"output_prefix":prefix,
    }});
    serde_json::from_str(&wire.to_string()).unwrap()
}
fn source(count: usize, body_count: usize) -> (KernelSessionV2, Vec<KernelEntityV2>) {
    let entities = (0..count)
        .map(|i| {
            let id = entity_id(format!("root-{i}"));
            if i < body_count {
                let pose = RigidPlacement::try_from(Plane {
                    origin: Vec3::new((i % 32) as f64 * 4., (i / 32) as f64 * 4., 0.),
                    ..Plane::xy()
                })
                .unwrap();
                KernelEntityV2::Body {
                    body: create_box(BodyId(id.0.clone()), pose, 1., 2., 3.).unwrap(),
                }
            } else {
                line_chain(id, 3, i as f64 * 10.)
            }
        })
        .collect::<Vec<_>>();
    let s = authored_scene(&entities);
    (s, entities)
}
fn authored_scene(entities: &[KernelEntityV2]) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("large-explode").unwrap();
    s.import_entities_atomic_at(0, entities.to_vec()).unwrap();
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Initialize(DocumentLayerV2 {
            id: doc_id(1),
            name: "Explode roots".into(),
            parent: None,
            material: None,
            color: [128, 128, 182, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }),
    })
    .unwrap();
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Attach(
            entities
                .iter()
                .enumerate()
                .map(|(i, e)| DocumentObjectV2 {
                    id: doc_id(i + 10),
                    name: format!("root-{i}"),
                    owner: DocumentOwnerV2::Model,
                    mode: DocumentObjectModeV2::Normal,
                    layer: doc_id(1),
                    material: None,
                    material_source: DocumentMaterialSourceV2::Layer,
                    geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
                })
                .collect(),
        ),
    })
    .unwrap();
    s
}
fn exercise(count: usize, body_count: usize) {
    let (mut s, original) = source(count, body_count);
    let sources = original.iter().map(KernelEntityV2::id).collect::<Vec<_>>();
    let before = s.export_checkpoint_json_compact().unwrap();
    let before_graph = s.document_graph().unwrap().clone();
    let rev = s.revision();
    let depth = s.history_depths();
    let mut bad = sources.clone();
    bad.push(sources[count - 1].clone());
    assert!(s
        .execute(explode(&bad, body_count == 0, "duplicate"))
        .is_err());
    bad = sources.clone();
    bad.push(entity_id("not-found"));
    assert!(s
        .execute(explode(&bad, body_count == 0, "missing"))
        .is_err());
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    s.execute(explode(&sources, body_count == 0, "opened"))
        .unwrap();
    assert_eq!(s.revision(), rev + 1);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
    let expected = body_count * 6 + (count - body_count) * 3;
    assert_eq!(s.entities().count(), expected);
    assert_eq!(s.document_graph().unwrap().objects.len(), expected);
    assert!(s
        .document_graph()
        .unwrap()
        .objects
        .iter()
        .all(|o| o.layer == doc_id(1) && o.mode == DocumentObjectModeV2::Normal));
    for (i, e) in original.iter().enumerate() {
        assert!(s.entity(&e.id()).is_none());
        match e {
            KernelEntityV2::Body { body } => {
                for (j, face) in body.faces.iter().enumerate() {
                    let out = s.body(&entity_id(format!("opened:{i}:{j}"))).unwrap();
                    assert_eq!(out.faces, vec![face.clone()]);
                    assert_eq!(out.placement, body.placement);
                    assert_eq!(out.shells[0].kind, ShellKind::Open);
                }
            }
            KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            } => {
                for (j, poles) in curve.control_points.windows(2).enumerate() {
                    let id = entity_id(format!("opened:{i}:{j}"));
                    assert_eq!(
                        s.entity(&id),
                        Some(&KernelEntityV2::Curve {
                            id,
                            curve: Curve3D::Line {
                                start: poles[0].pos,
                                end: poles[1].pos
                            }
                        })
                    );
                }
            }
            _ => unreachable!(),
        }
    }
    let after = s.export_checkpoint_json_compact().unwrap();
    let after_graph = s.document_graph().unwrap().clone();
    let after_entities = s.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-large-explode", &after).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), after);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&before_graph));
    for e in &original {
        assert_eq!(cold.entity(&e.id()), Some(e));
    }
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after_graph));
    assert_eq!(
        cold.entities().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
        after_entities
    );
}
#[test]
fn explode_65_boxes_wire_atomic() {
    exercise(65, 65);
}
#[test]
fn explode_257_boxes_wire_atomic() {
    exercise(257, 257);
}
#[test]
fn explode_257_curves_wire_atomic() {
    exercise(257, 0);
}
#[test]
fn explode_257_mixed_wire_atomic() {
    exercise(257, 128);
}
#[test]
fn true_source_and_output_history_budgets_reject_without_write() {
    let ids = (0..32769)
        .map(|i| entity_id(format!("root-{i}")))
        .collect::<Vec<_>>();
    for operation in ["explode_objects", "explode_curves"] {
        let valid = serde_json::json!({"type":"replace_exact","edit":{"operation":operation,"sources":&ids[..32768],"output_prefix":"opened"}});
        assert!(serde_json::from_str::<KernelCommandV2>(&valid.to_string()).is_ok());
        let invalid = serde_json::json!({"type":"replace_exact","edit":{"operation":operation,"sources":ids,"output_prefix":"opened"}});
        assert!(serde_json::from_str::<KernelCommandV2>(&invalid.to_string()).is_err());
    }
    let mut s = KernelSessionV2::new("large-explode-overflow").unwrap();
    let curve_id = entity_id("long-polyline");
    // A valid 32,769-control degree-one curve has 32,768 spans. Retiring the
    // source adds one more record than the native compact journal can replay.
    s.import_entities_atomic_at(0, vec![line_chain(curve_id.clone(), 32768, 0.)])
        .unwrap();
    let before = s.export_checkpoint_json_compact().unwrap();
    assert!(s.execute(explode(&[curve_id], true, "overflow")).is_err());
    let typed = KernelCommandV2::ReplaceExact {
        edit: ExactReplacementV2::ExplodeCurves {
            sources: ids,
            output_prefix: "typed-overflow".into(),
        },
    };
    assert!(s.execute(typed).is_err());
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    // Pairwise ordinary Join is intentionally unchanged.
    let join = serde_json::json!({"type":"replace_exact","edit":{"operation":"join","sources":(0..65).map(|i|format!("p{i}")).collect::<Vec<_>>(),"result":"joined","closed":false,"chart":{"origin":{"x":0.,"y":0.,"z":0.},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}}}});
    assert!(serde_json::from_str::<KernelCommandV2>(&join.to_string()).is_err());
}

#[test]
fn explode_1024_boxes_saved_and_cold() {
    exercise(1024, 1024);
}

#[test]
fn authored_4096_box_replay_budget_rejects_before_publication() {
    let (mut s, original) = source(4096, 4096);
    let ids = original.iter().map(KernelEntityV2::id).collect::<Vec<_>>();
    let before = s.export_checkpoint_json_compact().unwrap();
    let revision = s.revision();
    let depth = s.history_depths();
    // 28,672 journal records are valid by themselves, but this authored
    // replacement exceeds the existing real cumulative replay-work budget.
    let err = s.execute(explode(&ids, false, "reusable")).unwrap_err();
    assert!(
        err.to_string().contains("save/replay work capacity"),
        "{err}"
    );
    assert_eq!(s.revision(), revision);
    assert_eq!(s.history_depths(), depth);
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    // The early failure reserved neither geometry nor document output IDs.
    s.execute(explode(&ids[..1], false, "reusable")).unwrap();
    assert!(s.body(&entity_id("reusable:0:0")).is_some());
    let archive = s.export_checkpoint_json_compact().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-after-rejection", &archive).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph().unwrap().objects.len(), 4096);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph().unwrap().objects.len(), 4101);
}

#[test]
fn explode_replay_budget_accounts_for_undo_history_and_discarded_redo() {
    // The existing model counts every source in a witness, even a harmless
    // line that is unchanged by Explode. This preserves the genuine current
    // work accounting and tests cumulative limits without inventing huge geometry.
    let (_, mut entities) = source(2, 2);
    let mut lines = Vec::new();
    for i in 0..2047 {
        let id = entity_id(format!("unchanged-line-{i}"));
        lines.push(id.clone());
        entities.push(KernelEntityV2::Curve {
            id,
            curve: Curve3D::Line {
                start: Vec3::new(i as f64 * 2., 0., 10.),
                end: Vec3::new(i as f64 * 2. + 1., 0., 10.),
            },
        });
    }
    let mut s = authored_scene(&entities);
    let mut first = vec![entity_id("root-0")];
    first.extend(lines.clone());
    let mut second = vec![entity_id("root-1")];
    second.extend(lines);
    s.execute(explode(&first, false, "first")).unwrap();
    let archive = s.export_checkpoint_json_compact().unwrap();
    let err = s.execute(explode(&second, false, "branch")).unwrap_err();
    assert!(
        err.to_string().contains("save/replay work capacity"),
        "{err}"
    );
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), archive);
    // Undo moves the first witness to Redo; a new Explode discards that row,
    // not its lifetime output IDs. The future export uses precisely this history.
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(explode(&second, false, "branch")).unwrap();
    assert_eq!(s.history_depths().1, 0);
    let archive = s.export_checkpoint_json_compact().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold-explode-branch", &archive).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.body(&entity_id("root-1")).is_some());
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(cold.body(&entity_id("branch:0:0")).is_some());
    assert!(cold.body(&entity_id("root-0")).is_some());
}
