//! Exact circular authored profiles and rectangular annular revolutions.
use super::*;
use std::f64::consts::TAU;

fn circle(center: [f64;2],radius:f64)->Vec<ProfileSegment>{
    vec![ProfileSegment::Arc{center,radius,start_angle:0.,sweep_angle:TAU}]
}
pub(super) fn planar_trimmed(r:&mut Resolution<'_>,n:&NodeInstance,id:BodyId)->Result<BrepBodyV2>{
    const T:f64=1e-9;
    let Curve3D::Circle{frame:outer_frame,radius}=native_curve::single(r,n,"outer_curve")? else {
        return Err(bad(&n.id,"native planar trimmed requires a circular outer boundary"));
    };
    let placement=RigidPlacement::try_from(outer_frame).map_err(BrepV2Error::from)?;
    let mut holes=Vec::new();
    if let Some(sources)=native_curve::optional(r,n,"holes","curves")? {
        // The historical single-circle wire and a real ordered CurveList are
        // both accepted. Every circle retains its analytic radius; no sampled
        // outline or forced projection of a noncoplanar curve is constructed.
        for hole in sources.curves {
            let Curve3D::Circle{frame,radius}=hole else {
                return Err(bad(&n.id,"native planar trimmed requires circular hole boundaries"));
            };
            RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
            let c=placement.local_point(frame.origin).map_err(BrepV2Error::from)?;
            if c.z.abs()>T || outer_frame.normal.cross(frame.normal).length()*radius>T {
                return Err(bad(&n.id,"hole is not in the outer boundary plane"));
            }
            // The native profile constructor certifies containment, disjoint
            // boundaries and loop winding, including oppositely wound circles.
            holes.push(circle([c.x,c.y],radius));
        }
    }
    let profile=PlanarProfile{frame:Plane::xy(),outer:circle([0.,0.],radius),holes};
    let thickness=r.finite_scalar(n,"thickness")?;
    let mut body=if thickness==0. {
        sweep_extrude::create_planar_srf(id,&profile,T)?
    }else{
        // Preserve positive thickness growing inward, now along the actual
        // common profile normal rather than world Z.
        sweep_extrude::create_extrude_profile(id,&profile,Vec3::unit_z()*(-thickness),T)?
    };
    body.placement=placement;
    validate::validate(&body,T)?;
    Ok(body)
}
pub(super) fn revolve(r:&mut Resolution<'_>,n:&NodeInstance,id:BodyId)->Result<BrepBodyV2>{
    let source=r.shape_source(n,"curve","curve")?.ok_or_else(||bad(&n.id,"missing exact meridian"))?;
    let origin=r.point(n,"axis_origin")?;
    let axis=r.point(n,"axis_dir")?;
    let angle=r.finite_scalar(n,"angle_deg")?;
    if axis.length()<=1e-9{return Err(bad(&n.id,"invalid revolve axis"));}
    let axis=axis.normalize();
    let closed= source.kind=="curve.polyline" && r.input(&source,"closed",PinType::Bool)?.as_bool()==Some(true);
    if !closed{
        return r.shape_surface(n,id);
    }
    if angle.abs()!=360.{return Err(bad(&n.id,"native closed meridian requires a complete annular revolution"));}
    let mut points=r.closed_outline(&source)?;
    if points.len()==5 && points[0].distance(points[4])<=1e-9{points.pop();}
    if points.len()!=4{return Err(bad(&n.id,"native closed meridian currently requires an axis-aligned radial rectangle"));}
    let h0=(points[0]-origin).dot(axis);
    let ray=(points[0]-origin)-axis*h0;
    if ray.length()<=1e-9{return Err(bad(&n.id,"annular meridian meets axis"));}
    let ray=ray.normalize();
    let mut uv=Vec::new();
    for p in points{
        let q=p-origin;
        let h=q.dot(axis);
        let rad=q.dot(ray);
        if rad<=1e-9 || (q-axis*h-ray*rad).length()>1e-9{return Err(bad(&n.id,"nonradial meridian"));}
        uv.push([rad,h]);
    }
    let bounds=|i:usize| uv.iter().fold((f64::INFINITY,f64::NEG_INFINITY),|(lo,hi),p|(lo.min(p[i]),hi.max(p[i])));
    let (inner,outer)=bounds(0);
    let (bottom,top)=bounds(1);
    if outer-inner<=1e-9 || top-bottom<=1e-9{return Err(bad(&n.id,"degenerate annular meridian"));}
    let corner=|p:[f64;2]| -> Option<usize>{
        let x=if (p[0]-inner).abs()<=1e-9{0}else if(p[0]-outer).abs()<=1e-9{1}else{return None};
        let y=if (p[1]-bottom).abs()<=1e-9{0}else if(p[1]-top).abs()<=1e-9{2}else{return None};
        Some(x+y)
    };
    let corners=uv.iter().copied().map(corner).collect::<Option<Vec<_>>>().ok_or_else(||bad(&n.id,"not a rectangular radial meridian"))?;
    if corners.iter().collect::<HashSet<_>>().len()!=4 ||
        (0..4).any(|i|![1,2].contains(&(corners[i]^corners[(i+1)%4]))){return Err(bad(&n.id,"crossed radial meridian"));}
    let frame=Plane::from_origin_normal(origin+axis*bottom,axis);
    let profile=PlanarProfile{frame,outer:circle([0.,0.],outer),holes:vec![circle([0.,0.],inner)]};
    Ok(sweep_extrude::create_extrude_profile(id,&profile,axis*(top-bottom),1e-9)?)
}
