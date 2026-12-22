//! First-class exact point behavior through real transactional entry points.
use super::session_batch_types::*;
use super::session_document::*;
use super::*;
use crate::brep::v2::projection::{ProjectionFrame, ProjectionView};
use serde_json::json;
use tomo_geom::Plane;

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.to_owned())
}
fn uid(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
}
fn xyz(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn tgt(s: &str) -> BatchTargetV2 {
    BatchTargetV2::Entity { id: id(s) }
}
fn dst(s: &str) -> BatchDestinationV2 {
    BatchDestinationV2::Entity {
        entity_id: id(s),
        object_id: None,
    }
}
fn pos(s: &KernelSessionV2, k: &str) -> Vec3 {
    match s.entity(&id(k)) {
        Some(KernelEntityV2::Point { point, .. }) => *point,
        _ => panic!("not a point"),
    }
}
fn doc(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    s.execute(KernelCommandV2::DocumentEdit { edit }).unwrap();
}
fn row(i: u32, k: &str) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: uid(i),
        name: k.into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: uid(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: id(k) },
    }
}
#[test]
fn point_wire_and_batch_reject_invalid_inputs_without_reserving_any_id() {
    let mut s = KernelSessionV2::new("named").unwrap();
    let point = json!({"x":1.25,"y":-2.5,"z":3.});
    let cmd =
        json!({"type":"point_batch","points":[{"id":"a","point":point},{"id":"b","point":point}]});
    let typed: KernelCommandV2 = serde_json::from_value(cmd.clone()).unwrap();
    assert_eq!(serde_json::to_value(&typed).unwrap(), cmd);
    for bad in [
        json!({"type":"point","id":"p","point":[1,2,3]}),
        json!({"type":"point","id":"p","point":{"x":1,"y":0,"z":1,"w":1}}),
        json!({"type":"point_batch","points":[["a",point]]}),
        json!({"type":"point_batch","points":[{"id":"a","point":point,"bogus":7}]}),
    ] {
        assert!(serde_json::from_value::<KernelCommandV2>(bad).is_err());
    }
    for bad in [
        KernelCommandV2::Point {
            id: id("a"),
            point: xyz(f64::NAN, 0., 0.),
        },
        KernelCommandV2::PointBatch { points: vec![] },
        KernelCommandV2::PointBatch {
            points: ["a", "a"]
                .map(|k| KernelPointV2 {
                    id: id(k),
                    point: Vec3::zero(),
                })
                .to_vec(),
        },
        KernelCommandV2::PointBatch {
            points: vec![
                KernelPointV2 {
                    id: id("a"),
                    point: Vec3::zero(),
                },
                KernelPointV2 {
                    id: id("b"),
                    point: xyz(0., f64::INFINITY, 0.),
                },
            ],
        },
    ] {
        assert!(s.execute(bad).is_err());
        assert_eq!((s.revision(), s.entities().count()), (0, 0));
    }
    s.execute(typed).unwrap();
    assert_eq!(s.entities().count(), 2);
    assert_eq!(s.history_depths(), (1, 0));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
    let archive = s.export_checkpoint_json().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&archive).unwrap()["schema"],
        "tomo.session-history/5"
    );
    let mut cold = KernelSessionV2::import_checkpoint_json("new", &archive).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(pos(&cold, "b"), xyz(1.25, -2.5, 3.));
}

#[test]
fn point_mixed_batch_moves_copies_arrays_and_removes_with_one_undo_per_action() {
    let mut s = KernelSessionV2::new("mixed").unwrap();
    let p = xyz(1., 2., 3.);
    s.execute(KernelCommandV2::Point {
        id: id("p"),
        point: p,
    })
    .unwrap();
    s.execute(KernelCommandV2::Line {
        id: id("l"),
        start: Vec3::zero(),
        end: Vec3::unit_x(),
    })
    .unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("b".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 1.,
        depth: 2.,
        height: 3.,
    })
    .unwrap();
    let ts = ["p", "l", "b"].map(tgt);
    let d = xyz(2., -1., 4.);
    s.execute(KernelCommandV2::TransformBatch {
        targets: ts.to_vec(),
        transform: BatchTransformV2::Move {
            world_displacement: d,
        },
    })
    .unwrap();
    assert_eq!(pos(&s, "p"), p + d);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(pos(&s, "p"), p);
    s.execute(KernelCommandV2::CopyBatch {
        copies: vec![BatchCopyV2 {
            source: tgt("p"),
            destination: dst("copy"),
        }],
        transform: Some(BatchTransformV2::Move {
            world_displacement: d,
        }),
    })
    .unwrap();
    assert_eq!(pos(&s, "copy"), p + d);
    assert_eq!(pos(&s, "p"), p);
    let targets = vec![tgt("p"), tgt("l")];
    s.execute(KernelCommandV2::ArrayBatch {
        targets: targets.clone(),
        pattern: BatchArrayPatternV2::Linear {
            world_step: d,
            copies: 2,
        },
        outputs: ["p1", "l1", "p2", "l2"].map(dst).to_vec(),
    })
    .unwrap();
    assert_eq!(pos(&s, "p2"), p + d * 2.);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&id("p2")).is_none() && s.entity(&id("l1")).is_none());
    s.execute(KernelCommandV2::RemoveBatch {
        targets: ts.to_vec(),
    })
    .unwrap();
    assert_eq!(s.entities().count(), 1);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 4);
    assert_eq!(pos(&s, "p"), p);
    let mut cache =
        SceneProjectionCacheV2::new(ProjectionFrame::new(ProjectionView::Top).unwrap(), 0.01)
            .unwrap();
    assert_eq!(cache.sync(&s).unwrap().dirty_points, 2);
    assert_eq!(cache.bounds(&id("p")).unwrap().min(), [1., 2., 3.]);
    assert!(
        matches!(cache.entry(&id("p")),Some(CachedProjection::Point{projection:Ok(v)}) if *v == [1.,2.,3.])
    );
}
#[test]
fn authored_point_survives_layer_lock_hide_group_and_block_explode_with_cold_undo() {
    let mut s = KernelSessionV2::new("site").unwrap();
    let p = xyz(1., 2., 3.);
    s.execute(KernelCommandV2::PointBatch {
        points: ["stake", "mark"]
            .map(|k| KernelPointV2 {
                id: id(k),
                point: p,
            })
            .to_vec(),
    })
    .unwrap();
    doc(
        &mut s,
        DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(1),
            name: "survey".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }),
    );
    doc(
        &mut s,
        DocumentEditV2::Attach(vec![row(2, "stake"), row(3, "mark")]),
    );
    doc(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(4),
            name: "set".into(),
            members: vec![uid(2), uid(3)],
        }),
    );
    for edit in [
        LayerEditV2::SetLocked {
            id: uid(1),
            locked: true,
        },
        LayerEditV2::SetVisibility {
            id: uid(1),
            visible: false,
        },
    ] {
        doc(&mut s, DocumentEditV2::Layer(vec![edit]));
        let rev = s.revision();
        assert!(s
            .execute(KernelCommandV2::RemoveBatch {
                targets: vec![tgt("stake")]
            })
            .is_err());
        assert_eq!(s.revision(), rev);
        s.execute(KernelCommandV2::Undo {}).unwrap();
    }
    s.execute(KernelCommandV2::Undo {}).unwrap(); // ungroup
    doc(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Define {
            definition: DocumentDefinitionV2 {
                id: uid(5),
                name: "marker".into(),
                description: String::new(),
                url: String::new(),
                url_tag: String::new(),
                units: 4,
                metres_per_unit: 1.,
                custom_unit_name: String::new(),
                members: vec![uid(2)],
            },
            model_objects: vec![uid(2)],
        }),
    );
    let m = [
        [-1., 0., 0., 8.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    doc(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Insert {
            instance: DocumentInstanceV2 {
                id: uid(6),
                name: "copy".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: uid(5),
                layer: uid(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: m,
                metre_transform: m,
            },
        }),
    );
    doc(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Explode {
            root: uid(6),
            outputs: vec![BlockExplodeOutputV2 {
                instance_path: vec![uid(6)],
                source_object: uid(2),
                object_id: uid(7),
                entity_id: id("exploded"),
            }],
        }),
    );
    assert_eq!(pos(&s, "exploded"), xyz(7., 2., 3.));
    let archive = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("reopened", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(cold.entity(&id("exploded")).is_none());
    assert_eq!(cold.document_graph().unwrap().instances[0].id, uid(6));
}

#[test]
fn checkpoint_rejects_inplace_point_to_curve_retyping() {
    let mut s = KernelSessionV2::new("original").unwrap();
    s.execute(KernelCommandV2::Point {
        id: id("p"),
        point: Vec3::zero(),
    })
    .unwrap();
    s.execute(KernelCommandV2::TransformBatch {
        targets: vec![tgt("p")],
        transform: BatchTransformV2::Move {
            world_displacement: Vec3::unit_x(),
        },
    })
    .unwrap();
    let mut v: serde_json::Value =
        serde_json::from_str(&s.export_checkpoint_json().unwrap()).unwrap();
    v["snapshots"][1] = json!({"kind":"line","id":"p","start":[0.,0.,0.],"end":[1.,0.,0.]});
    assert!(
        KernelSessionV2::import_checkpoint_json("bad", &v.to_string())
            .err()
            .unwrap()
            .to_string()
            .contains("changed entity kind")
    );
}
