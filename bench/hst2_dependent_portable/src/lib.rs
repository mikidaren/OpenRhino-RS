//! Shared native/WASM Rust witness; not the product registry/UI adapter.
use serde_json::json;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    session::{dependent_draft::DependentDraftStepV1, KernelSessionV2},
    BodyId, FaceId, LoopId, RigidPlacement,
};

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run() -> Vec<u8> {
    let mut s = KernelSessionV2::new("dependent-portable-hst2").unwrap();
    let frame = |x, z| {
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(x, 0., z),
            ..Plane::xy()
        })
        .unwrap()
    };
    s.execute(KernelCommandV2::Box {
        id: BodyId("peer".into()),
        placement: frame(20., 0.),
        width: 1.,
        depth: 1.,
        height: 1.,
    })
    .unwrap();
    let base = s.export_checkpoint_json().unwrap();
    let steps = vec![
        DependentDraftStepV1::Box {
            id: BodyId("wall".into()),
            placement: frame(0., 0.),
            width: 8.,
            depth: 0.25,
            height: 3.5,
        },
        DependentDraftStepV1::CutPlanarOpeningNew {
            source_step: 0,
            entry_face: FaceId("f3".into()),
            exit_face: FaceId("f2".into()),
            profile: vec![[0.875, 1.25], [2.375, 1.25], [2.375, 2.75], [0.875, 2.75]],
            new_outer_rim: LoopId("window".into()),
        },
        DependentDraftStepV1::Box {
            id: BodyId("slab".into()),
            placement: frame(0., 4.),
            width: 8.,
            depth: 4.,
            height: 0.25,
        },
    ];
    let preview = s
        .preview_dependent_draft_at("isolated".into(), 1, steps)
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = &preview else {
        panic!("expected native preview")
    };
    let staged = s
        .preview_entities(
            lease,
            &[EntityIdV2("wall".into()), EntityIdV2("slab".into())],
        )
        .unwrap();
    let raw_visible = serde_json::to_value(staged).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), base);
    let reply = s
        .execute(KernelCommandV2::CommitPreview {
            lease: lease.clone(),
        })
        .unwrap();
    let committed = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-hst2", &committed).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), committed);
    let undo = cold.execute(KernelCommandV2::Undo {}).unwrap();
    let undone = cold.export_checkpoint_json().unwrap();
    assert_eq!(cold.entities().count(), 1);
    let redo = cold.execute(KernelCommandV2::Redo {}).unwrap();
    let redone = cold.export_checkpoint_json().unwrap();
    assert_eq!(cold.entities().count(), 3);
    serde_json::to_vec(&json!({"base":base,"preview":preview,"staged":raw_visible,"commit":reply,"committed":committed,"undo":undo,"undone":undone,"redo":redo,"redone":redone})).unwrap()
}
