//! Portable witness for the *shared Rust* query, not an active product
//! WASM transport, UI selection, or commit-authority proof.
use serde_json::json;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    BodyId, RigidPlacement,
};

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run() -> Vec<u8> {
    let mut s = KernelSessionV2::new("hst1-portable").unwrap();
    s.execute(KernelCommandV2::Box {
        id: BodyId("wall".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4.,
        depth: 3.,
        height: 2.,
    })
    .unwrap();
    s.execute(KernelCommandV2::Point {
        id: EntityIdV2("marker".into()),
        point: Vec3::new(1., 2., 3.),
    })
    .unwrap();
    let raw = s.export_checkpoint_json().unwrap();
    let ids = [EntityIdV2("marker".into()), EntityIdV2("wall".into())];
    let report = s.query_host_context(2, &ids).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), raw);
    let cold = KernelSessionV2::import_checkpoint_json("hst1-cold", &raw).unwrap();
    assert_eq!(cold.query_host_context(2, &ids).unwrap(), report);
    let stale = cold.query_host_context(1, &ids).unwrap_err().to_string();
    let duplicate = cold
        .query_host_context(2, &[ids[0].clone(), ids[0].clone()])
        .unwrap_err()
        .to_string();
    let missing = cold
        .query_host_context(2, &[EntityIdV2("not-found".into())])
        .unwrap_err()
        .to_string();
    serde_json::to_vec(
        &json!({"report":report,"stale":stale,"duplicate":duplicate,"missing":missing}),
    )
    .unwrap()
}
