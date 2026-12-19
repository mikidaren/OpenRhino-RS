//! Prepare exact public sweep/revolve constructions from live curve entities.
//! The kernel's existing ImportBrep preview/execute path remains the writer.
use serde::Deserialize;
use std::borrow::Cow;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    sweep_extrude::{create_revolve, create_sweep1, create_sweep2},
    BodyId, Curve3D,
};
use tomo_nurbs::NurbsCurve;

const TOLERANCE: f64 = 1e-8;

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
fn nurbs(curve:&Curve3D) -> Result<Cow<'_,NurbsCurve>,String> {
    match curve {
        Curve3D::Line { start,end } => Ok(Cow::Owned(NurbsCurve::line(*start,*end))),
        Curve3D::NurbsCurve { curve } => Ok(Cow::Borrowed(curve)),
        _ => Err("The selected curve is not a supported exact spline profile or rail.".into()),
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
    let body=match feature {
        Feature::Revolve { body_id,profile,origin,axis,radians } => {
            let profile=nurbs(curve(session,&profile)?)?;
            create_revolve(body_id,&profile,origin,axis,radians,TOLERANCE)
        }
        Feature::Sweep1 { body_id,profile,rail }=>{
            let profile=nurbs(curve(session,&profile)?)?;
            create_sweep1(body_id,curve(session,&rail)?,&profile,TOLERANCE)
        }
        Feature::Sweep2 { body_id,profile,rail_a,rail_b }=>{
            if rail_a==rail_b { return Err("Pick two distinct ordered exact rails.".into()); }
            let profile=nurbs(curve(session,&profile)?)?;
            let a=nurbs(curve(session,&rail_a)?)?;
            let b=nurbs(curve(session,&rail_b)?)?;
            create_sweep2(body_id,&a,&b,&profile,TOLERANCE)
        }
    }.map_err(|e|e.to_string())?;
    let archive=serde_json::to_string(&body).map_err(|e|e.to_string())?;
    Ok(KernelCommandV2::ImportBrep { archive })
}
