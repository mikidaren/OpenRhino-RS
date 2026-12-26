//! Native constant-radius normal-ended line rail rolls. Derive every
//! rolling cross-section from original owned support planes, stage all
//! bevels before adding any curved face, then replace only their chord
//! masters by true circular arcs with both owner charts. No display mesh.
use super::{ill,unsupported,ResultV2};
use crate::brep::v2::{edit::EditedBody, stable_angle, *};
use std::collections::{BTreeMap,BTreeSet};
use std::f64::consts::{FRAC_PI_2 as Q, TAU};
use tomo_geom::{Plane,Vec3};

const OP:&str="fillet_edges";
const UNIT:ParameterRange=ParameterRange{min:0.,max:1.};

pub(super) fn check_members(
    body:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)],t:f64,
)->ResultV2<()>{
    if members.is_empty() || !t.is_finite() || t<=0. {
        return Err(BrepV2Error::InvalidParameter{field:"fillet edges",reason:"select at least one solid edge and a positive tolerance".into()});
    }
    let mut edges=BTreeSet::new();
    let mut faces=BTreeSet::new();
    for (edge,radius,face) in members {
        if !radius.is_finite() || *radius<=0. {
            return Err(BrepV2Error::InvalidParameter{field:"radius",reason:"expected a finite positive radius".into()});
        }
        if !edges.insert(edge) {
            return Err(BrepV2Error::InvalidParameter{field:"fillet edges",reason:"select each source edge once".into()});
        }
        if !body.edges.iter().any(|e|&e.id==edge) {
            return Err(BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())));
        }
        if !faces.insert(face) || face.0.trim().is_empty() || body.faces.iter().any(|f|&f.id==face) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Face(face.clone())));
        }
    }
    Ok(())
}

fn unit(v:Vec3)->ResultV2<Vec3>{
    let l=v.length();
    if !l.is_finite() || l<=64.*f64::EPSILON {return Err(ill(OP,"singular rolling support direction"));}
    Ok(v*(1./l))
}

/// One circular sweep exactly tangent to the two source planes. Use the
/// external normal turn alpha; equal face setback is r*tan(alpha/2).
/// In the perpendicular rail section C=P-r*(n1+n2)/(1+n1.n2).
struct Roll {
    edge:EdgeId,
    face:FaceId,
    radius:f64,
    setback:f64,
    frame:Plane,
    other:Vec3,
    angle:f64,
    displacement:Vec3,
}

impl Roll {
    fn from_owned(body:&BrepBodyV2,edge:&EdgeId,radius:f64,face:&FaceId,t:f64)->ResultV2<Self>{
        let rail=body.edges.iter().find(|e|&e.id==edge)
            .ok_or_else(||BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())))?;
        let Curve3D::Line{start,end}=rail.curve else {
            return Err(unsupported(OP,"selected rail requires a straight or independently certified circular support"));
        };
        let displacement=end-start;
        let length=displacement.length();
        if !length.is_finite() || length<=t {
            return Err(ill(OP,"selected edge has no resolvable length"));
        }
        let axis=unit(displacement)?;
        let owners:BTreeSet<_>=body.coedges.iter().filter(|c|&c.edge==edge).map(|c|&c.id).collect();
        let mut normals=Vec::new();
        for f in &body.faces {
            if f.outer_loop.iter().chain(&f.inner_loops)
                .filter_map(|id|body.loops.iter().find(|l|&l.id==id))
                .any(|l|l.coedges.iter().any(|id|owners.contains(id))) {
                let Surface3D::Plane{frame}=f.surface else {
                    return Err(unsupported(OP,"rolling a straight edge requires two owned planar supports"));
                };
                let direction=if f.orientation==Orientation::Forward {frame.normal} else {-frame.normal};
                let normal=unit(direction)?;
                // Project off only validated incidence roundoff. The complete
                // original edge must still lie on each support, rather than
                // fitting a plane from display vertices.
                if normal.dot(displacement).abs()>t
                    || (start-frame.origin).dot(normal).abs()>t
                    || (end-frame.origin).dot(normal).abs()>t {
                    return Err(ill(OP,"source edge is not incident to its owned support"));
                }
                normals.push(unit(normal-axis*normal.dot(axis))?);
            }
        }
        let [a,b]=normals.as_slice() else{return Err(unsupported(OP,"expected two distinct bounding planes"))};
        let (x,other)=if a.cross(*b).dot(axis)>0. {(*a,*b)} else {(*b,*a)};
        let y=unit(axis.cross(x))?;
        let normal=x.cross(y);
        let cosine=x.dot(other).clamp(-1.,1.);
        let sine=y.dot(other);
        let denominator=1.+cosine;
        if sine<=64.*f64::EPSILON || denominator<=64.*f64::EPSILON {
            return Err(ill(OP,"the two support planes do not define a resolvable convex rolling angle"));
        }
        let angle=stable_angle::atan2(sine,cosine);
        let setback=radius*sine/denominator;
        let center=start-(x+other)*(radius/denominator);
        let frame=Plane{origin:center,x_axis:x,y_axis:y,normal};
        RigidPlacement::try_from(frame)?;
        if !setback.is_finite() || setback<=0.
            || ((center-start).dot(x)+radius).abs()>t
            || ((center-start).dot(other)+radius).abs()>t
            || (frame.origin+x*radius-(start+(x*cosine-other)* (setback/sine))).length()>t
            || (frame.origin+other*radius-(start+(other*cosine-x)*(setback/sine))).length()>t
        {
            return Err(ill(OP,"the requested radius cannot resolve both tangent lines"));
        }
        Ok(Self{edge:edge.clone(),face:face.clone(),radius,setback,frame,other,angle,displacement})
    }

    fn arc(&self,h:f64)->Curve3D{
        Curve3D::Arc{
            frame:Plane{origin:self.frame.origin+self.displacement*h,..self.frame},
            radius:self.radius,angles:ParameterRange{min:0.,max:self.angle},
        }
    }

    fn label(&self,p:Vec3,t:f64)->ResultV2<[f64;2]>{
        let mut labels=Vec::new();
        for h in [0.,1.] {
            let center=self.frame.origin+self.displacement*h;
            for (a,radial) in [(0.,self.frame.x_axis),(self.angle,self.other)] {
                if (center+radial*self.radius).distance(p)<=t {labels.push([a,h]);}
            }
        }
        let [label]=labels.as_slice() else{
            return Err(unsupported(OP,"selected rails need compatible normal end sections or an explicit miter join"));
        };
        Ok(*label)
    }
}

fn cap_trim(roll:&Roll,cap:Plane,center:Vec3,forward:bool,t:f64)->ResultV2<PCurve2D>{
    // Circular end trim only if the cap is normal to the rail. An oblique
    // cap genuinely needs an elliptical 3D edge; never present a fake arc.
    let axis=unit(roll.displacement)?;
    if cap.normal.cross(axis).length()>t
        || (center-cap.origin).dot(cap.normal).abs()>t {
        return Err(unsupported(OP,"oblique end support requires an elliptic rolling trim"));
    }
    let q=center-cap.origin;
    let center=[q.dot(cap.x_axis),q.dot(cap.y_axis)];
    let x=roll.frame.x_axis;
    // Keep the historical cardinal phase exactly when admissible. General
    // directions use their actual local angle, with the correct chart sense.
    let cardinal=|n:Vec3|match (n.dot(cap.x_axis),n.dot(cap.y_axis)) {
        (1.,0.)=>Some(0i8),(0.,1.)=>Some(1),(-1.,0.)=>Some(2),(0.,-1.)=>Some(3),_=>None,
    };
    if roll.angle==Q {
        if let (Some(a),Some(b))=(cardinal(x),cardinal(roll.other)) {
            let (pa,pz)=if forward{(a,b)}else{(b,a)};
            let (low,reversed)=match (pz-pa).rem_euclid(4){1=>(pa,false),3=>(pz,true),_=>return Err(ill(OP,"collapsed circular section"))};
            return Ok(PCurve2D::Arc{center,radius:roll.radius,angles:ParameterRange{min:f64::from(low)*Q,max:f64::from(low+1)*Q},reversed});
        }
    }
    let from=stable_angle::atan2(x.dot(cap.y_axis),x.dot(cap.x_axis));
    let to=from+roll.angle*roll.frame.normal.dot(cap.normal).signum();
    let (start,end)=if forward{(from,to)}else{(to,from)};
    let sign=(end-start).signum();
    let low=start.min(end).rem_euclid(TAU);
    let high=low+(end-start).abs();
    Ok(PCurve2D::Arc{center,radius:roll.radius,angles:ParameterRange{min:low,max:high},reversed:sign<0.})
}

/// A convex round extends beyond its former planar chord; retain the cap
/// chart and include the true curved boundary extrema in its finite domain.
fn extend_cap_chart(body:&mut BrepBodyV2,face:&FaceId,trim:&PCurve2D)->ResultV2<()>{
    let PCurve2D::Arc{center,radius,angles,..}=trim else {return Err(ill(OP,"expected a circular cap trim"))};
    let position=|a:f64|{let (s,c)=stable_angle::sin_cos(a);[center[0]+radius*c,center[1]+radius*s]};
    let (a,b)=(position(angles.min),position(angles.max));
    let mut lo=[a[0].min(b[0]),a[1].min(b[1])];
    let mut hi=[a[0].max(b[0]),a[1].max(b[1])];
    for i in 0..4 {
        let angle=f64::from(i)*Q;
        if (angle-angles.min).rem_euclid(TAU)<=angles.max-angles.min {
            let p=position(angle);
            for k in 0..2 {lo[k]=lo[k].min(p[k]);hi[k]=hi[k].max(p[k]);}
        }
    }
    let f=body.faces.iter_mut().find(|f|&f.id==face).ok_or_else(||ill(OP,"missing cap owner"))?;
    f.domain.u.min=f.domain.u.min.min(lo[0]);
    f.domain.v.min=f.domain.v.min.min(lo[1]);
    f.domain.u.max=f.domain.u.max.max(hi[0]);
    f.domain.v.max=f.domain.v.max.max(hi[1]);
    Ok(())
}

fn convert_roll(original:&BrepBodyV2,b:&mut BrepBodyV2,roll:&Roll,t:f64)->ResultV2<()>{
    let fa=b.faces.iter().position(|f|f.id==roll.face).ok_or_else(||ill(OP,"missing staged bevel face"))?;
    let loop_id=b.faces[fa].outer_loop.as_ref().ok_or_else(||ill(OP,"missing staged bevel loop"))?;
    let ring=b.loops.iter().find(|l|&l.id==loop_id).ok_or_else(||ill(OP,"missing staged bevel loop"))?.coedges.clone();
    if ring.len()!=4 || !b.faces[fa].inner_loops.is_empty(){
        return Err(unsupported(OP,"interacting bevels require an analytic corner join rather than an independent rail roll"));
    }
    let face_for_use:BTreeMap<_,_>=b.faces.iter().flat_map(|f|f.outer_loop.iter().chain(&f.inner_loops)
        .filter_map(|id|b.loops.iter().find(|l|&l.id==id))
        .flat_map(move|l|l.coedges.iter().map(move|c|(c.clone(),f.id.clone())))).collect();
    let verts:BTreeMap<_,_>=b.vertices.iter().map(|v|(v.id.clone(),v.position)).collect();
    let domain=ParameterRange{min:0.,max:roll.angle};
    for cid in ring {
        let ci=b.coedges.iter().position(|c|c.id==cid).ok_or_else(||ill(OP,"missing staged wall use"))?;
        let ei=b.edges.iter().position(|e|e.id==b.coedges[ci].edge).ok_or_else(||ill(OP,"missing staged wall master"))?;
        let va=roll.label(verts[&b.edges[ei].start],t)?;
        let vz=roll.label(verts[&b.edges[ei].end],t)?;
        let diagonal=va[0]!=vz[0] && va[1]!=vz[1];
        if diagonal || va==vz {return Err(ill(OP,"staged bevel trims are not a rolling section rectangle"))}
        let forward=b.coedges[ci].orientation==Orientation::Forward;
        let (from,to)=if forward{(va,vz)}else{(vz,va)};
        b.coedges[ci].pcurve=PCurve2D::Line{start:from,end:to,domain:UNIT};
        let flip=va[1]>vz[1] || (va[1]==vz[1] && va[0]>vz[0]);
        if flip {
            let e=&mut b.edges[ei];
            if original.edges.iter().any(|e0|e0.id==e.id) {return Err(ill(OP,"cannot reorient inherited edge identity"));}
            let Curve3D::Line{start,end}=e.curve else{return Err(ill(OP,"expected staged linear bevel master"))};
            std::mem::swap(&mut e.start,&mut e.end);
            e.curve=Curve3D::Line{start:end,end:start};
            for c in b.coedges.iter_mut().filter(|c|c.edge==e.id) {
                c.orientation=if c.orientation==Orientation::Forward{Orientation::Reversed}else{Orientation::Forward};
            }
        }
        if va[1]!=vz[1]{continue}
        // Both cap twins share the real 3D circular master, not an
        // approximating section chord. No other original edge is rounded.
        let Curve3D::Arc{frame,..}=roll.arc(va[1]) else {unreachable!()};
        b.edges[ei].curve=roll.arc(va[1]);
        b.edges[ei].domain=domain;
        let twin=b.coedges[ci].twin.clone().ok_or_else(||ill(OP,"unsewn rolling corner"))?;
        let cap_id=face_for_use.get(&twin).ok_or_else(||ill(OP,"missing cap use owner"))?;
        let f=b.faces.iter().find(|f|&f.id==cap_id).ok_or_else(||ill(OP,"missing cap support"))?;
        let Surface3D::Plane{frame:cap}=f.surface else{return Err(unsupported(OP,"corner cap requires its analytic plane"))};
        let tc=b.coedges.iter_mut().find(|c|c.id==twin).ok_or_else(||ill(OP,"missing cap twin"))?;
        let trim=cap_trim(roll,cap,frame.origin,tc.orientation==Orientation::Forward,t)?;
        tc.pcurve=trim.clone();
        extend_cap_chart(b,cap_id,&trim)?;
    }
    b.faces[fa].surface=Surface3D::ExtrudedSurface{profile:roll.arc(0.),displacement:roll.displacement};
    b.faces[fa].domain=SurfaceDomain{u:domain,v:UNIT};
    b.faces[fa].orientation=if roll.frame.normal.dot(roll.displacement)>0.{
        Orientation::Forward
    }else{Orientation::Reversed};
    Ok(())
}

pub(super) fn round_staged(body:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)],t:f64)->ResultV2<EditedBody>{
    check_members(body,members,t)?;
    validate::validate(body,t)?;
    let rolls=members.iter().map(|(edge,r,face)|Roll::from_owned(body,edge,*r,face,t)).collect::<ResultV2<Vec<_>>>()?;
    let bevels=rolls.iter().map(|r|(r.edge.clone(),r.setback,r.face.clone())).collect::<Vec<_>>();
    let mut edited=super::super::edge_chamfer::chamfer_edges(body,&bevels,t)?;
    for roll in &rolls {
        convert_roll(body,&mut edited.body,roll,t)?;
    }
    validate::validate(&edited.body,t)?;
    // The staged cut's authored topology is exactly the final incidence
    // graph; conversion changes only curve/face geometry at new bevel IDs.
    Ok(edited)
}

pub(super) fn round_independent_rims(body:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)],t:f64)->ResultV2<EditedBody>{
    let mut b=body.clone();
    for (edge,radius,face) in members {
        b=super::super::round_band::roll(&b,edge,*radius,face.clone(),t)?.body;
    }
    validate::validate(&b,t)?;
    let evolution=super::super::edge_chamfer::lineage(body,&b);
    Ok(EditedBody{body:b,evolution})
}
