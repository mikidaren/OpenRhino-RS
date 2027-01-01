//! Exact circular and polygonal planar profiles and rectangular annular revolutions.
use super::*;
use std::f64::consts::TAU;

fn circle(center: [f64;2],radius:f64)->Vec<ProfileSegment>{
    vec![ProfileSegment::Arc{center,radius,start_angle:0.,sweep_angle:TAU}]
}
// Use the same certified degree-one native line-chain converter as capped
// extrusion. Arbitrary splines are not approximated by display samples.
fn polygon_profile(curve: &Curve3D, node: &str, tol: f64) -> Result<(RigidPlacement, PlanarProfile)> {
    let Curve3D::NurbsCurve { curve } = curve else {
        return Err(bad(node, "planar trim needs a closed native circle or planar line chain"));
    };
    let points = curve.control_points.iter().map(|p| p.pos).collect::<Vec<_>>();
    if !curve.closed || curve.degree != 1 || points.len() < 3
        || curve.knots.first() != curve.knots.get(1)
        || curve.knots.last() != curve.knots.get(curve.knots.len().saturating_sub(2))
        || curve.start_point().distance(points[0]) > tol
        || curve.end_point().distance(points[0]) > tol
    {
        return Err(bad(node, "planar trim needs a closed native circle or planar line chain with a real seam"));
    }
    Ok(closed_polyline_profile(&points, tol)?)
}

fn profile_vertex(
    point: [f64; 2], source: &RigidPlacement, target: &RigidPlacement, node: &str, tol: f64,
) -> Result<[f64; 2]> {
    let world = source.world_point(Vec3::new(point[0], point[1], 0.)).map_err(BrepV2Error::from)?;
    let local = target.local_point(world).map_err(BrepV2Error::from)?;
    let projected = target.world_point(Vec3::new(local.x, local.y, 0.)).map_err(BrepV2Error::from)?;
    if local.z.abs() > tol || projected.distance(world) > tol {
        return Err(bad(node, "hole is not in the outer boundary plane"));
    }
    Ok([local.x, local.y])
}

pub(super) fn planar_trimmed(r:&mut Resolution<'_>,n:&NodeInstance,id:BodyId)->Result<BrepBodyV2>{
    const T:f64=1e-9;
    let outer = native_curve::single(r,n,"outer_curve")?;
    let (placement, mut profile) = match outer {
        Curve3D::Circle { frame, radius } => (
            RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?,
            PlanarProfile { frame: Plane::xy(), outer: circle([0.,0.],radius), holes: vec![] },
        ),
        other => polygon_profile(&other, &n.id, T)?,
    };
    if let Some(sources)=native_curve::optional(r,n,"holes","curves")? {
        for hole in sources.curves {
            let ring = match hole {
                Curve3D::Circle { frame, radius } => {
                    RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
                    let c = placement.local_point(frame.origin).map_err(BrepV2Error::from)?;
                    if c.z.abs() > T || placement.frame().normal.cross(frame.normal).length()*radius > T {
                        return Err(bad(&n.id,"hole is not in the outer boundary plane"));
                    }
                    circle([c.x,c.y],radius)
                }
                other => {
                    let (source, hole_profile) = polygon_profile(&other, &n.id, T)?;
                    hole_profile.outer.into_iter().map(|segment| {
                        let ProfileSegment::Line { start, end } = segment else {
                            return Err(bad(&n.id, "native line chain contains a non-line span"));
                        };
                        Ok(ProfileSegment::Line {
                            start: profile_vertex(start, &source, &placement, &n.id, T)?,
                            end: profile_vertex(end, &source, &placement, &n.id, T)?,
                        })
                    }).collect::<Result<Vec<_>>>()?
                }
            };
            // Native profile constructors certify containment, disjoint
            // boundaries and winding in the shared plane, for all rings.
            profile.holes.push(ring);
        }
    }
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
