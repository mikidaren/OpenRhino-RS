//! Prepare exact public sweep/revolve constructions from live curve entities.
//! Canonical typed commands do the geometry and own preview/execute/history.
use serde::Deserialize;
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    BodyId, Curve3D, RigidPlacement,
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Feature {
    Revolve { body_id: BodyId, profile: EntityIdV2, origin: Vec3, axis: Vec3, radians: f64 },
    Sweep1 { body_id: BodyId, profile: EntityIdV2, rail: EntityIdV2 },
    Sweep2 { body_id: BodyId, profile: EntityIdV2, rail_a: EntityIdV2, rail_b: EntityIdV2 },
}
fn curve<'a>(session:&'a KernelSessionV2, id:&EntityIdV2) -> Result<&'a Curve3D,String> {
    match session.entity(id) {
        Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve),
        _ => Err("Pick a live exact curve in this document.".into()),
    }
}
pub(crate) fn prepare_surface_feature(session:&KernelSessionV2, raw:&str) -> Result<KernelCommandV2,String> {
    let feature:Feature=serde_json::from_str(raw).map_err(|e|e.to_string())?;
    let body_id=match &feature {
        Feature::Revolve{body_id,..}|Feature::Sweep1{body_id,..}|Feature::Sweep2{body_id,..}=>body_id
    };
    if body_id.0.is_empty() || body_id.0.len()>128 || body_id.0.trim()!=body_id.0 || body_id.0.chars().any(char::is_control)
        || session.entity(&EntityIdV2::from(body_id)).is_some()
    {
        return Err("A fresh exact body ID is required.".into());
    }
    // Session curve entities and requested axes already use world SI
    // coordinates. Identity placement leaves the authored basis unchanged.
    let placement=RigidPlacement::try_from(Plane::xy()).map_err(|e|e.to_string())?;
    Ok(match feature {
        Feature::Revolve { body_id,profile,origin,axis,radians } => KernelCommandV2::Revolve {
            id:body_id,placement,profile:curve(session,&profile)?.clone(),
            local_axis_origin:origin,local_axis_direction:axis,radians,
        },
        Feature::Sweep1 { body_id,profile,rail } => KernelCommandV2::Sweep1 {
            id:body_id,placement,rail:curve(session,&rail)?.clone(),profile:curve(session,&profile)?.clone(),
        },
        Feature::Sweep2 { body_id,profile,rail_a,rail_b } => {
            if rail_a==rail_b { return Err("Pick two distinct ordered exact rails.".into()); }
            KernelCommandV2::Sweep2 { id:body_id,placement,
                rail1:curve(session,&rail_a)?.clone(),rail2:curve(session,&rail_b)?.clone(),
                section:curve(session,&profile)?.clone() }
        }
    })
}
