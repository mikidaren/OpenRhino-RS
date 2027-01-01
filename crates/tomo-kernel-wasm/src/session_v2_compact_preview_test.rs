use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::{native_subd::from_cage, BodyId, RigidPlacement, SubdDisplayModeV2};

#[test]
fn compact_preview_keeps_the_real_native_subd_full_display() {
    // Native open quad control cage, not an authored triangle mesh substitute.
    let cage = serde_json::from_value(json!({
        "name":"subd test cage","vertices":[
            {"x":0.0,"y":0.0,"z":0.0},{"x":2.0,"y":0.0,"z":0.0},
            {"x":2.0,"y":3.0,"z":0.0},{"x":0.0,"y":3.0,"z":0.0}
        ],"faces":[[0,1,2,3]],"creases":[],"reflect_plane":null
    })).unwrap();
    let body = from_cage(BodyId("subd-preview".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),&cage,SubdDisplayModeV2::Flat).unwrap();
    let entity = KernelEntityV2::Body { body };
    let full = display(&entity.id(),&entity,0.001);
    assert_eq!(full["display"]["status"],"ready","{full}");
    assert_eq!(full["display"]["bodyClass"],"subd");
    assert_eq!(full["display"]["subdCage"]["vertexCount"],4);
    assert_eq!(full["display"]["topologyVertices"].as_array().unwrap().len(),4);
    assert_eq!(display_blueprint_preview_body(&entity.id(),&entity,0.001),full);
}
