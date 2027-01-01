use super::*;
use crate::brep::v2::{
    command::EdgeTargetV2, native_subd, BodyId, BrepBodyV2, BrepSchemaV2, EdgeId, RigidPlacement,
};
use serde_json::json;
use tomo_geom::Plane;

fn command(targets: Vec<EdgeTargetV2>, hard: bool) -> KernelCommandV2 {
    KernelCommandV2::ExtraSubdOp {
        op: ExtraSubdOpV2::SetCrease { targets, hard },
        output_prefix: "crease".into(),
        layer: None,
        object_ids: None,
    }
}
fn creases(body: &BrepBodyV2) -> &crate::brep::v2::SubdCageMetaV2 {
    let BrepSchemaV2::SubD(meta) = &body.schema else { panic!("native control cage"); };
    meta
}
fn same_carrier(before: &BrepBodyV2, after: &BrepBodyV2) {
    let mut copy = after.clone();
    copy.schema = before.schema.clone();
    assert_eq!(&copy, before);
    assert_eq!(creases(before).mode, creases(after).mode);
}

#[test]
fn exact_e7_crease_preserves_the_native_cage_handles() {
    let mut session = KernelSessionV2::new("plane-control-crease").unwrap();
    session.execute(KernelCommandV2::ExtraSubdOp {
        op: ExtraSubdOpV2::Plane {
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 4., depth: 3., u_count: 4, v_count: 3, flat: true,
        },
        output_prefix: "grid".into(),
        layer: None,
        object_ids: None,
    }).unwrap();
    let id = EntityIdV2("grid_1".into());
    let original = session.body(&id).unwrap().clone();
    let edge = EdgeId("grid_1:subd-e7".into());
    let endpoints = original.edges.iter().find(|record| record.id == edge).unwrap();
    assert_eq!(endpoints.start.0, "grid_1:subd-v4");
    assert_eq!(endpoints.end.0, "grid_1:subd-v5");
    let targets = vec![EdgeTargetV2 { body: original.id.clone(), edge }];
    session.execute(command(targets.clone(), true)).unwrap();
    let updated = session.body(&id).unwrap();
    same_carrier(&original, updated);
    assert_eq!(creases(updated).creases.len(), 1);
    assert_eq!(native_subd::to_cage(updated).unwrap().crease_sharpness(4, 5), 1.);
    session.execute(command(targets, false)).unwrap();
    assert_eq!(session.body(&id).unwrap(), &original);
}

#[test]
fn named_layer_crease_preview_undo_redo_cold_and_remove_preserve_other_sharp_edges() {
    let mut session = KernelSessionV2::new("named-control-crease").unwrap();
    let uid = |n| session_document::DocumentIdV2(format!("c2f8be66-d15d-4645-99a1-{n:012x}"));
    let layer = uid(1);
    session.execute(serde_json::from_value(json!({
        "type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"Crease control","parent":null,"material":null,
            "color":[120,100,80,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,
            "visible":true,"locked":false,"expanded":true
        }}
    })).unwrap()).unwrap();
    for (prefix, index) in [("box", 2), ("untouched", 3)] {
        session.execute(KernelCommandV2::ExtraSubdOp {
            op: ExtraSubdOpV2::Box {
                placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
                width: 4., depth: 3., height: 2., x_count: 1, y_count: 1, z_count: 1, flat: false,
            },
            output_prefix: prefix.into(),
            layer: Some(layer.clone()),
            object_ids: Some(vec![uid(index)]),
        }).unwrap();
    }

    let id = EntityIdV2("box_1".into());
    let untouched_id = EntityIdV2("untouched_1".into());
    let untouched = session.body(&untouched_id).unwrap().clone();
    let sharp = session.body(&id).unwrap().clone();
    let edge = sharp.edges[0].id.clone();
    let targets = vec![EdgeTargetV2 { body: sharp.id.clone(), edge }];
    // Native box starts with authored sharp borders. Smooth only this one
    // edge first, leaving the other sharp records to act as a real control.
    session.execute(command(targets.clone(), false)).unwrap();
    let smooth = session.body(&id).unwrap().clone();
    same_carrier(&sharp, &smooth);
    assert_eq!(creases(&smooth).creases.len() + 1, creases(&sharp).creases.len());
    assert!(creases(&smooth).creases.iter().all(|edge| creases(&sharp).creases.contains(edge)));
    let graph = session.document_graph().unwrap().clone();
    let before = session.export_checkpoint_json().unwrap();
    let revision = session.revision();
    let depth = session.history_depths();
    let mut invalid = targets.clone();
    invalid.push(EdgeTargetV2 { body: BodyId("untouched_1".into()), edge: EdgeId("missing".into()) });
    assert!(session.execute(command(invalid, true)).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);

    let preview = |session: &mut KernelSessionV2| {
        let staged = session.execute(KernelCommandV2::Preview {
            owner: "crease-audit".into(),base_revision: revision,
            edit: Box::new(command(targets.clone(), true)),
        }).unwrap();
        let KernelOutputV2::Preview { lease, change } = staged.output else { panic!("crease preview"); };
        assert_eq!(staged.revision, revision);
        assert_eq!(change.upserted, vec![id.clone()]);
        assert!(change.removed.is_empty() && !change.document_changed);
        let candidate = session.preview_entity(&lease, &id).unwrap().unwrap().body().unwrap();
        assert_eq!(candidate, &sharp);
        assert_ne!(
            native_subd::display(&smooth, 0.01).unwrap().mesh.positions,
            native_subd::display(candidate, 0.01).unwrap().mesh.positions,
        );
        assert_eq!(session.body(&id).unwrap(), &smooth);
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        lease
    };
    let lease = preview(&mut session);
    session.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let lease = preview(&mut session);
    session.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(session.revision(), revision + 1);
    assert_eq!(session.history_depths(), (depth.0 + 1, 0));
    assert_eq!(session.document_graph(), Some(&graph));
    assert_eq!(session.body(&id).unwrap(), &sharp);
    assert_eq!(session.body(&untouched_id).unwrap(), &untouched);

    let archive = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-crease", &archive).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &smooth);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &sharp);
    cold.execute(command(targets.clone(), false)).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &smooth);
    let unchanged = cold.export_checkpoint_json().unwrap();
    assert!(matches!(cold.execute(command(targets, false)).unwrap().output, KernelOutputV2::Unchanged));
    assert_eq!(cold.export_checkpoint_json().unwrap(), unchanged);
    assert_eq!(cold.document_graph(), Some(&graph));
    assert_eq!(cold.body(&untouched_id).unwrap(), &untouched);
}
