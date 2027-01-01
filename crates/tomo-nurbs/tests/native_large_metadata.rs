//! Large native whole-object organization uses actual authored roots, not
//! interaction chunk sizes. Every edit is one transaction and changes no B-Rep.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2},
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentEditV2, DocumentGeometryV2, DocumentGraphV2, DocumentGroupV2, DocumentIdV2,
        DocumentLayerV2, DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2,
        DocumentOwnerV2, DocumentPropertyEditV2, GroupEditV2, LayerEditV2,
    },
    BodyId, RigidPlacement,
};

fn id(n: u64) -> DocumentIdV2 {
    DocumentIdV2(format!("a1587000-44af-4f59-a724-{n:012x}"))
}
fn layer(n: u64, name: &str) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id: id(n),
        name: name.into(),
        parent: None,
        material: None,
        color: [124, 132, 187, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn geometry(s: &KernelSessionV2) -> Vec<(EntityIdV2, KernelEntityV2)> {
    s.entities()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect()
}
fn graph(s: &KernelSessionV2) -> Option<DocumentGraphV2> {
    s.document_graph().cloned()
}
fn run(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    let before = s.revision();
    let depth = s.history_depths();
    // Exercise the public serialized command shape as used by the UI.
    let wire = serde_json::to_string(&KernelCommandV2::DocumentEdit { edit }).unwrap();
    let command = serde_json::from_str(&wire).unwrap();
    let reply = s.execute_at(before, command).unwrap();
    assert_eq!(reply.revision, before + 1);
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected one edit")
    };
    assert!(change.document_changed);
    assert_eq!(s.history_depths(), (depth.0 + 1, 0));
}
fn source(count: usize) -> (KernelSessionV2, Vec<DocumentObjectV2>) {
    let mut s = KernelSessionV2::new("large-metadata").unwrap();
    let roots = (0..count)
        .map(|i| {
            let name = format!("native-box-{i}");
            let pose = RigidPlacement::try_from(Plane {
                origin: Vec3::new((i % 32) as f64 * 3., (i / 32) as f64 * 3., 0.),
                ..Plane::xy()
            })
            .unwrap();
            let body = create_box(BodyId(name.clone()), pose, 1., 1., 1.).unwrap();
            let row = DocumentObjectV2 {
                id: id(100 + i as u64),
                name: name.clone(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity {
                    id: EntityIdV2(name),
                },
            };
            (body, row)
        })
        .collect::<Vec<_>>();
    let (bodies, rows): (Vec<_>, Vec<_>) = roots.into_iter().unzip();
    s.import_bodies_atomic_at(0, bodies).unwrap();
    assert_eq!(s.history_depths(), (1, 0));
    (s, rows)
}
fn cold_replay(
    s: &KernelSessionV2,
    states: &[Option<DocumentGraphV2>],
    geoms: &[(EntityIdV2, KernelEntityV2)],
) {
    let archive = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("large-cold", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), archive);
    assert_eq!(graph(&cold), *states.last().unwrap());
    assert_eq!(geometry(&cold), geoms);
    for state in states[..states.len() - 1].iter().rev() {
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(graph(&cold), *state);
        assert_eq!(geometry(&cold), geoms);
    }
    assert_eq!(cold.history_depths(), (1, states.len() - 1));
    let undone = cold.export_checkpoint_json_compact().unwrap();
    let mut redo = KernelSessionV2::import_checkpoint_json("large-cold-undo", &undone).unwrap();
    for state in states.iter().skip(1) {
        redo.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(graph(&redo), *state);
        assert_eq!(geometry(&redo), geoms);
    }
    assert_eq!(redo.history_depths(), s.history_depths());
}
fn exercise(count: usize, first_mode: DocumentObjectModeV2) {
    let (mut s, rows) = source(count);
    let geoms = geometry(&s);
    let initial = s.export_checkpoint_json_compact().unwrap();
    let targets = rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    let mut states = vec![None];
    run(
        &mut s,
        DocumentEditV2::BindAndSetMode {
            initialize: Some(layer(1, "Default")),
            attachments: rows.clone(),
            targets: targets.clone(),
            mode: first_mode,
        },
    );
    assert_eq!(s.document_graph().unwrap().objects.len(), count);
    assert!(s
        .document_graph()
        .unwrap()
        .objects
        .iter()
        .all(|r| r.mode == first_mode));
    states.push(graph(&s));
    let restore = targets
        .iter()
        .map(|target| {
            if first_mode == DocumentObjectModeV2::Hidden {
                DocumentPropertyEditV2::SetVisibility {
                    target: target.clone(),
                    visible: true,
                }
            } else {
                DocumentPropertyEditV2::SetLocked {
                    target: target.clone(),
                    locked: false,
                }
            }
        })
        .collect();
    run(&mut s, DocumentEditV2::Properties(restore));
    states.push(graph(&s));
    assert!(s
        .document_graph()
        .unwrap()
        .objects
        .iter()
        .all(|r| r.mode == DocumentObjectModeV2::Normal));
    for (command, expected) in [
        (
            targets
                .iter()
                .map(|target| DocumentPropertyEditV2::SetVisibility {
                    target: target.clone(),
                    visible: false,
                })
                .collect(),
            DocumentObjectModeV2::Hidden,
        ),
        (
            targets
                .iter()
                .map(|target| DocumentPropertyEditV2::SetVisibility {
                    target: target.clone(),
                    visible: true,
                })
                .collect(),
            DocumentObjectModeV2::Normal,
        ),
        (
            targets
                .iter()
                .map(|target| DocumentPropertyEditV2::SetLocked {
                    target: target.clone(),
                    locked: true,
                })
                .collect(),
            DocumentObjectModeV2::Locked,
        ),
        (
            targets
                .iter()
                .map(|target| DocumentPropertyEditV2::SetLocked {
                    target: target.clone(),
                    locked: false,
                })
                .collect(),
            DocumentObjectModeV2::Normal,
        ),
    ] {
        run(&mut s, DocumentEditV2::Properties(command));
        assert!(s
            .document_graph()
            .unwrap()
            .objects
            .iter()
            .all(|r| r.mode == expected));
        states.push(graph(&s));
    }
    run(
        &mut s,
        DocumentEditV2::Layer(vec![LayerEditV2::Create {
            layer: layer(2, "Destination"),
        }]),
    );
    states.push(graph(&s));
    run(
        &mut s,
        DocumentEditV2::Properties(
            targets
                .iter()
                .map(|target| DocumentPropertyEditV2::ChangeLayer {
                    target: target.clone(),
                    layer: id(2),
                })
                .collect(),
        ),
    );
    assert!(s
        .document_graph()
        .unwrap()
        .objects
        .iter()
        .all(|r| r.layer == id(2)));
    states.push(graph(&s));
    run(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: id(10),
            name: "Large native group".into(),
            members: targets.clone(),
        }),
    );
    assert_eq!(s.document_graph().unwrap().groups[0].members, targets);
    states.push(graph(&s));
    run(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Ungroup { id: id(10) }),
    );
    assert!(s.document_graph().unwrap().groups.is_empty());
    states.push(graph(&s));
    assert_eq!(
        s.document_graph()
            .unwrap()
            .objects
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>(),
        targets
    );
    assert_eq!(geometry(&s), geoms);
    let before = s.export_checkpoint_json_compact().unwrap();
    let revision = s.revision();
    let history = s.history_depths();
    let mut late = targets
        .iter()
        .take(count - 1)
        .map(|target| DocumentPropertyEditV2::SetVisibility {
            target: target.clone(),
            visible: false,
        })
        .collect::<Vec<_>>();
    late.push(DocumentPropertyEditV2::SetVisibility {
        target: id(999999),
        visible: false,
    });
    assert!(s
        .execute_at(
            revision,
            KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Properties(late)
            }
        )
        .is_err());
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    assert_eq!(s.history_depths(), history);
    let mut duplicate = targets
        .iter()
        .map(|target| DocumentPropertyEditV2::SetLocked {
            target: target.clone(),
            locked: true,
        })
        .collect::<Vec<_>>();
    duplicate.push(duplicate[0].clone());
    assert!(s
        .execute_at(
            revision,
            KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Properties(duplicate)
            }
        )
        .is_err());
    assert_eq!(s.export_checkpoint_json_compact().unwrap(), before);
    cold_replay(&s, &states, &geoms);
    let mut g = KernelSessionV2::import_checkpoint_json("large-first-group", &initial).unwrap();
    run(
        &mut g,
        DocumentEditV2::BindAndGroup {
            initialize: Some(layer(1, "Default")),
            attachments: rows,
            group: DocumentGroupV2 {
                id: id(10),
                name: "Initial group".into(),
                members: targets.clone(),
            },
        },
    );
    assert_eq!(g.document_graph().unwrap().groups[0].members, targets);
    cold_replay(&g, &[None, graph(&g)], &geoms);
}
#[test]
fn native_257_boxes_metadata_once_and_cold() {
    exercise(257, DocumentObjectModeV2::Hidden)
}
#[test]
fn native_1024_boxes_metadata_once_and_cold() {
    exercise(1024, DocumentObjectModeV2::Locked)
}

#[test]
fn native_full_layer_visibility_and_lock_batch_is_one_history_entry() {
    let mut s = KernelSessionV2::new("large-layers").unwrap();
    run(&mut s, DocumentEditV2::Initialize(layer(1, "Default")));
    for chunk in (2..=1024u64).collect::<Vec<_>>().chunks(256) {
        run(
            &mut s,
            DocumentEditV2::Layer(
                chunk
                    .iter()
                    .map(|&n| LayerEditV2::Create {
                        layer: layer(n, &format!("Layer {n}")),
                    })
                    .collect(),
            ),
        );
    }
    let before = graph(&s);
    let depth = s.history_depths();
    let ids = (1..=1024u64).map(id).collect::<Vec<_>>();
    run(
        &mut s,
        DocumentEditV2::Layer(
            ids.iter()
                .map(|id| LayerEditV2::SetVisibility {
                    id: id.clone(),
                    visible: false,
                })
                .collect(),
        ),
    );
    assert!(s
        .document_graph()
        .unwrap()
        .layers
        .iter()
        .all(|l| !l.visible));
    run(
        &mut s,
        DocumentEditV2::Layer(
            ids.iter()
                .map(|id| LayerEditV2::SetLocked {
                    id: id.clone(),
                    locked: true,
                })
                .collect(),
        ),
    );
    let frozen = graph(&s);
    assert!(s.document_graph().unwrap().layers.iter().all(|l| l.locked));
    run(
        &mut s,
        DocumentEditV2::Layer(
            ids.iter()
                .map(|id| LayerEditV2::SetVisibility {
                    id: id.clone(),
                    visible: true,
                })
                .collect(),
        ),
    );
    run(
        &mut s,
        DocumentEditV2::Layer(
            ids.iter()
                .map(|id| LayerEditV2::SetLocked {
                    id: id.clone(),
                    locked: false,
                })
                .collect(),
        ),
    );
    assert_eq!(graph(&s), before);
    assert_eq!(s.history_depths(), (depth.0 + 4, 0));
    let archive = s.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("large-layers-cold", &archive).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(graph(&cold), frozen);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(graph(&cold), before);
}
