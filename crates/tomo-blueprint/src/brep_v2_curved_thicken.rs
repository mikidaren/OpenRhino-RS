//! Exact radial thickness of a finite cylindrical sheet. The source is
//! immutable; the native ring-sector extrusion creates the closed material.
use tomo_nurbs::brep::v2::{
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, Orientation, ShellKind, Surface3D,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
};

const TOL: f64 = 1e-9;

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry { operation: "blueprint_curved_thicken", reason: reason.into() }
}
fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter { field: "thickness", reason: reason.into() }
}

// Preserve the symbolic quadrant endpoints of the current native finite
// cylinder certificate rather than nudging a source meridian by roundoff.
fn radial(radius: f64, angle: f64) -> [f64; 2] {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    if angle == 0. || angle == TAU { [radius, 0.] }
    else if angle == FRAC_PI_2 { [0., radius] }
    else if angle == PI { [-radius, 0.] }
    else if angle == PI+FRAC_PI_2 { [0., -radius] }
    else { let (s,c)=angle.sin_cos(); [radius*c,radius*s] }
}

/// The source must already have the native natural-cylinder open-sheet
/// certificate. Positive thickness moves *against* the oriented source
/// normal (matching legacy Offset Shell); negative grows in the other
/// direction. The output uses exact arc extrusions, not sampled geometry.
/// A rational/NURBS looking like a cylinder is NOT admitted by sampling.
pub(super) fn thicken_finite_cylinder(
    source: &BrepBodyV2, id: BodyId, thickness: f64,
) -> Result<BrepBodyV2, BrepV2Error> {
    if !thickness.is_finite() || thickness == 0. {
        return Err(invalid("enter a finite nonzero signed thickness"));
    }
    validate(source,TOL)?;
    let ([shell],[face])=(source.shells.as_slice(),source.faces.as_slice()) else {
        return Err(unsupported("requires one certified finite analytic cylindrical sheet"));
    };
    if shell.kind != ShellKind::Open || face.outer_loop.is_none() || !face.inner_loops.is_empty() {
        return Err(unsupported("requires one bounded open cylindrical patch without trimmed holes"));
    }
    // Native validation already establishes the directed full-patch trim proof.
    // Store the true lower rim's frame, radius and angular domain, as well
    // as the actual signed orientation of the source normal.
    let orientation=match face.orientation {Orientation::Forward=>1.,Orientation::Reversed=>-1.};
    if let Surface3D::Sphere{frame,radius}=&face.surface {
        use tomo_nurbs::brep::v2::hemisphere_shell;
        let upper=face.domain.v.min==0. && face.domain.v.max==std::f64::consts::FRAC_PI_2;
        let lower=face.domain.v.min==-std::f64::consts::FRAC_PI_2 && face.domain.v.max==0.;
        if !(upper||lower){return Err(unsupported("requires an extracted complete native hemispherical sheet"));}
        let shifted=*radius-thickness*orientation;
        let body=hemisphere_shell::create(id,source.placement,*frame,radius.max(shifted),radius.min(shifted),upper,TOL)?;
        validate(&body,TOL)?;return Ok(body);
    }
    let (frame,radius,start,end,height,sign)= match &face.surface {
        Surface3D::Cylinder{frame,radius}=>(
            tomo_geom::Plane{origin:frame.origin+frame.normal*face.domain.v.min,..*frame},
            *radius,face.domain.u.min,face.domain.u.max,face.domain.v.max-face.domain.v.min,orientation),
        Surface3D::RevolvedSurface{profile:Curve3D::NurbsCurve{curve},axis_direction,axis_origin}=>{
            // Two control points and degree one are a native exact straight
            // meridian certificate, regardless of positive weights. No sampled
            // cylinder fitting, no degree2+ or arbitrary offset claim.
            let [p,q]=curve.control_points.as_slice() else {
                return Err(unsupported("requires a straight axial revolution meridian"));
            };
            if curve.degree!=1 || curve.closed {
                return Err(unsupported("requires a straight axial revolution meridian"));
            }
            let axis=*axis_direction;
            let delta=q.pos-p.pos;
            let dz=delta.dot(axis);
            let h=dz.abs();
            if h<=TOL {
                return Err(unsupported("revolution meridian must have nonzero axial height"));
            }
            // Roundoff-level check only, independent of modelling tolerance;
            // prevents passing a genuinely tapered/conical profile as a cylinder.
            // The exact pair of native arc supports must additionally have the
            // same stored radius and direction, and matching start/end angles.
            let roundoff=128.*f64::EPSILON*delta.length().max(1.);
            if delta.cross(axis).length()>roundoff {
                return thicken_conical(source,id,thickness,orientation,p.pos,q.pos,*axis_origin,axis,face.domain.v);
            }
            let rims=source.edges.iter().filter_map(|e| match &e.curve {
                Curve3D::Arc{frame,radius,angles}=>Some((*frame,*radius,angles.min,angles.max)),_=>None
            }).collect::<Vec<_>>();
            let [(a,ra,amin,amax),(b,rb,bmin,bmax)]=rims.as_slice() else {
                return Err(unsupported("requires two actual circular boundary arcs"));
            };
            if ra!=rb || amin!=bmin || amax!=bmax ||
                (*amin,*amax)!=(face.domain.v.min,face.domain.v.max) ||
                a.x_axis.distance(b.x_axis)>128.*f64::EPSILON ||
                a.normal.distance(axis)>128.*f64::EPSILON ||
                b.normal.distance(axis)>128.*f64::EPSILON ||
                a.y_axis.distance(b.y_axis)>128.*f64::EPSILON {
                return Err(unsupported("native orbit rims do not establish one coaxial constant radius"));
            }
            let between=b.origin-a.origin;
            let along=between.dot(axis);
            if (along.abs()-h).abs()>TOL || between.cross(axis).length()>TOL {
                return Err(unsupported("native orbit centres do not establish the same axial sweep"));
            }
            // dS/du × dS/dv points outward for descending meridian,
            // inward for ascending (axis may itself be reversed by angle).
            (if along>0. {*a}else{*b},*ra,*amin,*amax,h,-dz.signum()*orientation)
        },
        _=>return Err(unsupported("requires a certified analytic cylinder or straight axial revolution, not a sampled or generic NURBS approximation")),
    };
    let sweep=end-start;
    // A closed full-circle material needs an outer ring plus a hole rather
    // than an annular-sector seam. Current finite source certificate does
    // not admit a periodic whole-sheet; leave that separate native route.
    if !(sweep>0. && sweep<std::f64::consts::TAU) {
        return Err(unsupported("requires a finite nonperiodic analytic cylindrical patch"));
    }
    let shifted=radius-thickness*sign;
    if !shifted.is_finite() || shifted<=TOL || shifted==radius {
        return Err(invalid("offset would collapse the cylindrical radius or is not representable"));
    }
    let inner=radius.min(shifted); let outer=radius.max(shifted);
    let profile=PlanarProfile{
        frame,
        outer:vec![
            ProfileSegment::Arc{center:[0.,0.],radius:outer,start_angle:start,sweep_angle:sweep},
            ProfileSegment::Line{start:radial(outer,end),end:radial(inner,end)},
            ProfileSegment::Arc{center:[0.,0.],radius:inner,start_angle:end,sweep_angle:-sweep},
            ProfileSegment::Line{start:radial(inner,start),end:radial(outer,start)},
        ],holes:vec![],
    };
    let mut body=create_extrude_profile(id,&profile,frame.normal*height,TOL)?;
    body.placement=source.placement;
    validate(&body,TOL)?;
    Ok(body)
}

// Preserve the true normal distance of a straight meridian, not a
// radial-only shift. The convex meridian section sweeps into exact native
// surfaces, with shared arc masters and meridional caps.
fn thicken_conical(source:&BrepBodyV2,id:BodyId,thickness:f64,orientation:f64,p: tomo_geom::Vec3,q:tomo_geom::Vec3,origin:tomo_geom::Vec3,axis:tomo_geom::Vec3,angles:tomo_nurbs::brep::v2::ParameterRange)->Result<BrepBodyV2,BrepV2Error>{
    use tomo_geom::{Plane,Vec3};
    use tomo_nurbs::brep::v2::RigidPlacement;
    if angles.min!=0. {return Err(unsupported("conical sheet must start at its native meridian"));}
    let z0=(p-origin).dot(axis);let z1=(q-origin).dot(axis);
    let r0=(p-origin-axis*z0).length();
    if r0<=TOL{return Err(invalid("source reaches its axis"));}
    let x=(p-origin-axis*z0)*(1./r0);let y=axis.cross(x);
    let radial=q-origin-axis*z1;let r1=radial.dot(x);
    if (radial-x*r1).length()>TOL || r1<=TOL{return Err(unsupported("straight meridian must stay in one axial plane and off axis"));}
    let a=Vec3::new(r0,0.,z0);let b=Vec3::new(r1,0.,z1);let d=b-a;
    let n=Vec3::new(-d.z,0.,d.x).normalize();
    let offset=n*(-thickness*orientation);
    let c=b+offset;let e=a+offset;
    let cross=d.x*offset.z-d.z*offset.x;
    let section=if cross>0.{[a,b,c,e]}else{[b,a,e,c]};
    let old=source.placement;
    let placement=RigidPlacement::try_from(Plane{origin:old.world_point(origin)?,x_axis:old.world_vector(x)?,y_axis:old.world_vector(y)?,normal:old.world_vector(axis)?})?;
    let body=tomo_nurbs::brep::v2::revolved_sector_solid::create(id,placement,section,angles.max,TOL)?;
    validate(&body,TOL)?;Ok(body)
}

#[cfg(test)]
#[path="brep_v2_curved_thicken_tests.rs"]
mod tests;
