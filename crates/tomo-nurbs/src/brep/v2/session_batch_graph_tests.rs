use super::*;
use crate::brep::v2::session_document::{
    BlockEditV2, DocumentDefinitionV2, DocumentEditV2, DocumentLayerV2, DocumentMaterialSourceV2,
    GroupEditV2,
};

fn uid(i: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))
}
fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}
fn root(i: u32, name: &str) -> DocumentObjectV2 {
    DocumentObjectV2 {
        id: uid(i),
        name: name.into(),
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        layer: uid(10),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        geometry: DocumentGeometryV2::SessionEntity { id: id(name) },
    }
}
fn doc_edit(s: &mut KernelSessionV2, edit: DocumentEditV2) {
    s.execute(KernelCommandV2::DocumentEdit { edit }).unwrap();
}
fn scene() -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("mixed-preview").unwrap();
    let line = |name: &str| KernelEntityV2::Curve {
        id: id(name),
        curve: Curve3D::Line {
            start: Vec3::zero(),
            end: Vec3::new(2., 0., 0.),
        },
    };
    s.import_entities_atomic_at(0, vec![line("linked"), line("member"), line("loose")])
        .unwrap();
    doc_edit(
        &mut s,
        DocumentEditV2::Initialize(DocumentLayerV2 {
            id: uid(10),
            name: "buildings".into(),
            parent: None,
            material: None,
            color: [2, 3, 4, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.2,
            visible: true,
            locked: false,
            expanded: true,
        }),
    );
    doc_edit(
        &mut s,
        DocumentEditV2::Attach(vec![root(1, "linked"), root(2, "member")]),
    );
    doc_edit(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Define {
            definition: DocumentDefinitionV2 {
                id: uid(30),
                name: "line-definition".into(),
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
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    doc_edit(
        &mut s,
        DocumentEditV2::Block(BlockEditV2::Insert {
            instance: DocumentInstanceV2 {
                id: uid(31),
                name: "occurrence".into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                definition: uid(30),
                layer: uid(10),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                native_transform: m,
                metre_transform: m,
            },
        }),
    );
    doc_edit(
        &mut s,
        DocumentEditV2::Group(GroupEditV2::Group {
            id: uid(40),
            name: "selection".into(),
            members: vec![uid(1), uid(31)],
        }),
    );
    s
}
fn preview(s: &mut KernelSessionV2, command: KernelCommandV2) -> (PreviewLeaseV2, KernelChangeV2) {
    let reply = s
        .execute(KernelCommandV2::Preview {
            owner: "batch-test".into(),
            base_revision: s.revision(),
            edit: Box::new(command),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = reply.output else {
        panic!("expected preview")
    };
    (lease, change)
}
#[test]
fn graph_batch_lease_candidate_and_receipt_are_atomic() {
    let mut s = scene();
    let raw = s.export_checkpoint_json().unwrap();
    let copy = KernelCommandV2::CopyBatch {
        copies: vec![
            BatchCopyV2 {
                source: BatchTargetV2::Entity { id: id("linked") },
                destination: BatchDestinationV2::Entity {
                    entity_id: id("fresh"),
                    object_id: Some(uid(51)),
                },
            },
            BatchCopyV2 {
                source: BatchTargetV2::Instance { id: uid(31) },
                destination: BatchDestinationV2::Instance {
                    instance_id: uid(52),
                },
            },
        ],
        transform: Some(BatchTransformV2::Move {
            world_displacement: Vec3::new(0., 5., 0.),
        }),
    };
    let (lease, change) = preview(&mut s, copy.clone());
    assert!(change.document_changed);
    assert_eq!(change.document_upserted, vec![uid(51), uid(52)]);
    assert_eq!(change.upserted, vec![id("fresh")]);
    assert_eq!(s.document_graph().unwrap().instances.len(), 1);
    let draft = s.preview_document_graph(&lease).unwrap().unwrap();
    assert_eq!(draft.instances.len(), 2);
    assert_eq!(draft.instances[1].metre_transform[1][3], 5.);
    assert_eq!(draft.groups[0].members, vec![uid(1), uid(31)]);
    assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    s.execute(KernelCommandV2::CancelPreview {
        lease: lease.clone(),
    })
    .unwrap();
    assert!(s.preview_document_graph(&lease).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    let (lease, change2) = preview(&mut s, copy);
    assert_eq!(change, change2);
    let r = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    let KernelOutputV2::Edited { change: committed } = r.output else {
        panic!("expected commit")
    };
    assert_eq!(committed, change);
    let raw = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-l2", &raw).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), raw);
    let undo = cold.execute(KernelCommandV2::Undo {}).unwrap();
    let KernelOutputV2::Edited { change } = undo.output else {
        panic!("expected undo")
    };
    assert_eq!(change.document_removed, vec![uid(51), uid(52)]);
    assert_eq!(change.removed, vec![id("fresh")]);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), s.document_graph());
    let mut corrupt: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let last = corrupt["edits"].as_array_mut().unwrap().last_mut().unwrap();
    last["document"]["instances"][0]["name"] = "forged source metadata".into();
    assert!(KernelSessionV2::import_checkpoint_json("bad-batch", &corrupt.to_string()).is_err());
    let mut mixed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let last = mixed["edits"].as_array_mut().unwrap().last_mut().unwrap();
    last["document"]["instances"][0]["metre_transform"][0][3] = 1.0.into();
    last["document"]["instances"][0]["native_transform"][0][3] = 1.0.into();
    assert!(
        KernelSessionV2::import_checkpoint_json("mixed-family-forge", &mixed.to_string()).is_err()
    );
}
