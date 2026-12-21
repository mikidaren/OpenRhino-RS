//! Prepare exact public sweep/revolve constructions from live curve entities.
//! Canonical typed commands do the geometry and own preview/execute/history.
use serde::Deserialize;
#[path = "point_curves_v2.rs"]
mod point_curves;
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    session::KernelSessionV2,
    BodyId, Curve3D, RigidPlacement,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Feature {
    CurvePoints { body_id: BodyId, points: Vec<Vec3>, mode: point_curves::Mode, degree: Option<usize>, closed: bool },
    Revolve { body_id: BodyId, profile: EntityIdV2, origin: Vec3, axis: Vec3, radians: f64 },
    Sweep1 { body_id: BodyId, profile: EntityIdV2, rail: EntityIdV2 },
    Sweep2 { body_id: BodyId, profile: EntityIdV2, rail_a: EntityIdV2, rail_b: EntityIdV2 },
    ExtrudeCurve { body_id: BodyId, profile: EntityIdV2, frame: Plane, distance: f64, solid: Option<bool> },
    OffsetCurve { body_id: BodyId, profile: EntityIdV2, frame: Plane, side_point: Vec3, distance: Option<f64> },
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
        Feature::CurvePoints{body_id,..}|Feature::Revolve{body_id,..}|Feature::Sweep1{body_id,..}|Feature::Sweep2{body_id,..}
        |Feature::ExtrudeCurve{body_id,..}|Feature::OffsetCurve{body_id,..}=>body_id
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
        Feature::CurvePoints { body_id, points, mode, degree, closed } =>
            point_curves::prepare(EntityIdV2(body_id.0), points, mode, degree, closed)? ,
        Feature::ExtrudeCurve { body_id,profile,frame,distance,solid } =>
            extrude(body_id,curve(session,&profile)?,frame,distance,solid)?,
        Feature::OffsetCurve { body_id,profile,frame,side_point,distance } =>
            offset(EntityIdV2(body_id.0),curve(session,&profile)?,frame,side_point,distance)?,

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

const TOL: f64 = 1e-9;

fn validate_request(frame: Plane, distance: f64) -> Result<(),String> {
    RigidPlacement::try_from(frame).map_err(|e|e.to_string())?;
    if !distance.is_finite()||distance.abs()<=TOL { return Err("Supply a finite nonzero model distance.".into()); }
    Ok(())
}
fn in_plane(point:Vec3, frame:Plane)->bool {
    (point-frame.origin).dot(frame.normal).abs()<=TOL
}
fn offset(
    id: EntityIdV2, source: &Curve3D, frame: Plane, side: Vec3, distance: Option<f64>,
) -> Result<KernelCommandV2, String> {
    RigidPlacement::try_from(frame).map_err(|e| e.to_string())?;
    if !in_plane(side, frame) {
        return Err("Pick the offset side on the work plane.".into());
    }
    if distance.is_some_and(|d| !d.is_finite() || d <= TOL) {
        return Err("Supply a finite positive offset distance.".into());
    }
    let amount = |signed: f64| -> Result<f64, String> {
        if !signed.is_finite() || signed.abs() <= TOL {
            return Err("Pick either side away from the exact curve.".into());
        }
        Ok(distance.map_or(signed, |d| signed.signum() * d))
    };
    let radius = |basis: Plane, r: f64| {
        let alignment = basis.normal.dot(frame.normal);
        let radial = side.distance(basis.origin);
        if !in_plane(basis.origin, frame) || (alignment.abs() - 1.).abs() > TOL
            || !radial.is_finite() || radial <= TOL
        {
            return Err("The conic or the picked side is not defined on this work plane.".to_string());
        }
        let next = r + amount(radial - r)?;
        if next <= TOL || !next.is_finite() {
            return Err("The conic's offset collapses.".into());
        }
        Ok(next)
    };
    match source {
        Curve3D::Line { start, end } => {
            if !in_plane(*start, frame) || !in_plane(*end, frame) || start.distance(*end) <= TOL {
                return Err("The line is degenerate or off the work plane.".into());
            }
            let normal = frame.normal.cross((*end - *start).normalize());
            let delta = normal * amount((side - *start).dot(normal))?;
            Ok(KernelCommandV2::Line { id, start: *start + delta, end: *end + delta })
        }
        Curve3D::Circle { frame: basis, radius: r } => Ok(KernelCommandV2::Circle {
            id, placement: RigidPlacement::try_from(*basis).map_err(|e| e.to_string())?,
            radius: radius(*basis, *r)?,
        }),
        Curve3D::Arc { frame: basis, radius: r, angles } => Ok(KernelCommandV2::Arc {
            id, placement: RigidPlacement::try_from(*basis).map_err(|e| e.to_string())?,
            radius: radius(*basis, *r)?, angles: *angles,
        }),
        _ => Err("No exact offset is certified for this curve type.".into()),
    }
}
fn extrude(id:BodyId,source:&Curve3D,frame:Plane,distance:f64,solid:Option<bool>)->Result<KernelCommandV2,String>{
    validate_request(frame,distance)?;
    let displacement=frame.normal*distance;
    let uv=|point:Vec3|{ let v=point-frame.origin; [v.dot(frame.x_axis),v.dot(frame.y_axis)] };
    let cap=match source {
        Curve3D::Circle{frame:basis,radius}=>{
            use std::f64::consts::PI;
            Some(PlanarProfile{frame:*basis,outer:[0.,PI].map(|start_angle| ProfileSegment::Arc{
                center:[0.,0.],radius:*radius,start_angle,sweep_angle:PI,
            }).to_vec(),holes:vec![]})
        }
        Curve3D::NurbsCurve{curve} if curve.closed=>{
            if curve.degree!=1||curve.control_points.len()>257||
                curve.control_points.iter().any(|p|p.weight!=1.||!in_plane(p.pos,frame)){
                return Err("Only an exact closed planar line chain or circle can currently cap.".into());
            }
            let mut uv_points=curve.control_points.iter().map(|p|uv(p.pos)).collect::<Vec<_>>();
            if uv_points.first()!=uv_points.last(){return Err("The exact profile has an open seam.".into());}
            if uv_points.len()<4 {return Err("An exact closed line chain needs three sides.".into());}
            // The planar authoring API requires a CCW outer loop.
            let area:f64=uv_points.windows(2).map(|p|p[0][0]*p[1][1]-p[1][0]*p[0][1]).sum();
            if area<0. {uv_points.reverse();}
            Some(PlanarProfile{frame,outer:uv_points.windows(2).map(|p|ProfileSegment::Line{start:p[0],end:p[1]}).collect(),holes:vec![]})
        }
        _=>None,
    };
    if let Some(profile)=cap {
        if solid==Some(false){return Err("An uncapped closed exact profile is not yet supported.".into());}
        let body=create_extrude_profile(id,&profile,displacement,TOL).map_err(|e|e.to_string())?;
        return Ok(KernelCommandV2::ImportBrep{archive:serde_json::to_string(&body).map_err(|e|e.to_string())?});
    }
    if solid==Some(true){return Err("A solid extrusion needs a closed exact profile.".into());}
    Ok(KernelCommandV2::Sweep1{
        id,placement:RigidPlacement::try_from(Plane::xy()).map_err(|e|e.to_string())?,
        rail:Curve3D::Line{start:frame.origin,end:frame.origin+displacement},profile:source.clone(),
    })
}

#[cfg(test)]
#[path = "surface_feature_v2_curve_test.rs"]
mod curve_tests;
