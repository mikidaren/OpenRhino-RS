use serde_json::json;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    fillet::planar_wall_opening::{cut_planar_wall_opening_mm, move_planar_wall_opening_mm},
    primitives::create_box,
    step_io::{read_step, write_step, StepSchema},
    BodyId, FaceId, LoopId, RigidPlacement,
};
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run() -> Vec<u8> {
    let initial = create_box(
        BodyId("W0".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        8.,
        0.2,
        3.6,
    )
    .unwrap();
    let entry = FaceId("f3".into());
    let exit = FaceId("f2".into());
    let rim = LoopId("W0-window".into());
    let before = cut_planar_wall_opening_mm(
        &initial,
        &entry,
        &exit,
        &[[900, 1200], [2400, 1200], [2400, 2700], [900, 2700]],
        rim.clone(),
        1e-9,
    )
    .unwrap()
    .body;
    let after = move_planar_wall_opening_mm(&before, &entry, &exit, &rim, [0, 600], 1e-9)
        .unwrap()
        .body;
    let mut placed = after.clone();
    placed.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(0., 6., 0.),
        ..Plane::xy()
    })
    .unwrap();
    let mut cases = Vec::new();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        for (name, body) in [("before", &before), ("after", &after), ("placed", &placed)] {
            let raw = write_step(body, schema).unwrap();
            let cold = read_step(&raw).unwrap();
            assert_eq!(cold, *body);
            assert_eq!(write_step(&cold, schema).unwrap(), raw);
            let moved = move_planar_wall_opening_mm(&cold, &entry, &exit, &rim, [0, 100], 1e-9)
                .unwrap()
                .body;
            cases
                .push(json!({"name":name,"step":raw,"native":body,"cold":cold,"cold_moved":moved}));
        }
    }
    serde_json::to_vec(&cases).unwrap()
}
