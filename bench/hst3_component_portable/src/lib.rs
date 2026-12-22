//! Actual shared Rust native archive witness; no desktop authority.
use serde_json::json;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    fillet::planar_wall_opening::cut_planar_wall_opening_mm,
    primitives::create_box,
    session::{
        component::{
            ColumnGridBindingV1, ComponentEditV1, ComponentRequestV1, ComponentSessionV1,
            GridCellV1, OpeningBindingV1,
        },
        session_batch_types::{BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2},
        session_document::*,
        KernelSessionV2,
    },
    BodyId, FaceId, LoopId, RigidPlacement,
};
fn id(n: u32) -> DocumentIdV2 {
    DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"))
}
fn frame(x: f64, y: f64) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, y, 0.),
        ..Plane::xy()
    })
    .unwrap()
}
fn apply(s: &ComponentSessionV1, e: ComponentEditV1) -> ComponentSessionV1 {
    s.stage(ComponentRequestV1 {
        document: s.document().clone(),
        expected_epoch: s.epoch(),
        expected_revision: s.revision(),
        expected_archive: s.export().unwrap(),
        edit: e,
    })
    .unwrap()
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run() -> Vec<u8> {
    let wall = create_box(BodyId("W0".into()), frame(0., 0.), 8., 0.2, 3.6).unwrap();
    let wall = cut_planar_wall_opening_mm(
        &wall,
        &FaceId("f3".into()),
        &FaceId("f2".into()),
        &[[900, 1200], [2400, 1200], [2400, 2700], [900, 2700]],
        LoopId("W0-window".into()),
        1e-9,
    )
    .unwrap()
    .body;
    let anchor = create_box(BodyId("C0".into()), frame(20., 0.), 0.5, 0.5, 3.6).unwrap();
    let graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 2,
        metres_per_unit: 0.001,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: id(1),
            name: "Components".into(),
            parent: None,
            material: None,
            color: [0; 4],
            plot_color: [0; 4],
            plot_weight_mm: 0.25,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        instances: vec![],
        objects: [("W0", 2), ("C0", 3)]
            .into_iter()
            .map(|(b, n)| DocumentObjectV2 {
                id: id(n),
                name: b.into(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: id(1),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity {
                    id: EntityIdV2(b.into()),
                },
            })
            .collect(),
    };
    let mut native = KernelSessionV2::new("portable-component").unwrap();
    native
        .import_document_atomic_at(
            0,
            graph,
            vec![
                KernelEntityV2::Body { body: wall },
                KernelEntityV2::Body { body: anchor },
            ],
        )
        .unwrap();
    let cells = (0..15)
        .map(|i| GridCellV1 {
            owner: if i == 0 { id(3) } else { id(20 + i) },
            body: BodyId(format!("C{i}")),
        })
        .collect::<Vec<_>>();
    native
        .execute(KernelCommandV2::ArrayBatch {
            targets: vec![BatchTargetV2::Entity {
                id: EntityIdV2("C0".into()),
            }],
            pattern: BatchArrayPatternV2::Rectangular {
                counts: [5, 3, 1],
                world_steps: [Vec3::new(8., 0., 0.), Vec3::new(0., 6., 0.), Vec3::zero()],
            },
            outputs: cells
                .iter()
                .skip(1)
                .map(|c| BatchDestinationV2::Entity {
                    entity_id: EntityIdV2::from(&c.body),
                    object_id: Some(c.owner.clone()),
                })
                .collect(),
        })
        .unwrap();
    let seed = native.export_checkpoint_json().unwrap();
    let s = ComponentSessionV1::from_seed_with_grids(
        id(100),
        &seed,
        vec![OpeningBindingV1 {
            relation: id(101),
            owner: id(2),
            body: BodyId("W0".into()),
            entry_face: FaceId("f3".into()),
            exit_face: FaceId("f2".into()),
            entry_rim: LoopId("W0-window".into()),
            exit_rim: LoopId("wall-opening:9:W0-window:exit".into()),
        }],
        vec![ColumnGridBindingV1 {
            relation: id(150),
            cells,
            counts: [5, 3],
            axes: [[1, 0, 0], [0, 1, 0]],
            pitch_mm: [8000, 6000],
        }],
    )
    .unwrap();
    let first = apply(
        &s,
        ComponentEditV1::MoveOpening {
            relation: id(101),
            displacement_mm: [0, 600],
        },
    );
    let second = apply(
        &first,
        ComponentEditV1::MoveGrid {
            relation: id(150),
            displacement_mm: [1000, 2000, 0],
        },
    );
    let raw = second.export().unwrap();
    let cold = ComponentSessionV1::open(&raw).unwrap();
    assert_eq!(cold.export().unwrap(), raw);
    let undo = apply(&cold, ComponentEditV1::Undo {});
    let redo = apply(&undo, ComponentEditV1::Redo {});
    assert_eq!(redo.epoch(), 4);
    assert_eq!(redo.revision(), 6);
    serde_json::to_vec(&json!({"seed":s.export().unwrap(),"opening":first.export().unwrap(),"grid":raw,"undo":undo.export().unwrap(),"redo":redo.export().unwrap()})).unwrap()
}
