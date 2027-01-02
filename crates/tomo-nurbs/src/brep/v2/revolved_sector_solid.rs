//! Convex radial/axial sections swept about an axis. The boundary is four
//! true linear-meridian revolutions plus the two authored meridian caps.
//! Positivity of the radius and convexity of the section prove an injective
//! polar chart and a non-self-intersecting closed material, without meshes.
use super::{primitives::Builder, *};
use crate::NurbsCurve;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{BoundingBox, Plane, Vec3};
use Orientation::{Forward, Reversed};
type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry { operation: "revolved_sector_solid", reason: reason.into() }
}
fn uv(a: [f64;2], b: [f64;2]) -> PCurve2D {
    PCurve2D::Line { start: a, end: b, domain: UNIT }
}
fn radial(angle: f64) -> Vec3 {
    if angle == 0. { Vec3::unit_x() }
    else if angle == FRAC_PI_2 { Vec3::unit_y() }
    else if angle == PI { -Vec3::unit_x() }
    else if angle == 3.*FRAC_PI_2 { -Vec3::unit_y() }
    else { let (s,c)=angle.sin_cos(); Vec3::new(c,s,0.) }
}
fn orbit(p: Vec3, a:f64) -> Vec3 { radial(a)*p.x + Vec3::unit_z()*p.z }
fn det(a:Vec3,b:Vec3)->f64 { a.x*b.z-a.z*b.x }

fn prove(p:&[Vec3;4], a:f64,t:f64)->R<()> {
    if !t.is_finite() || t<=0. || !a.is_finite() || a<=0. || a>=TAU
        || p.iter().any(|q| !q.x.is_finite() || q.x<=t || q.y!=0. || !q.z.is_finite())
    {return Err(err("finite nonperiodic sector and positive radial section required"));}
    let scale=p.iter().map(|q|q.x.max(q.z.abs())).fold(1.,f64::max);
    if scale*128.*f64::EPSILON>t || p.iter().any(|q|2.*q.x*(a/2.).sin()<=t) {
        return Err(err("sector approaches its axis, seam or coordinate precision limit"));
    }
    for i in 0..4 {
        let j=(i+1)%4;let d=p[j]-p[i];
        if d.length()<=t || (0..4).filter(|k|*k!=i&&*k!=j).any(|k|det(d,p[k]-p[i])<=t*d.length()) {
            return Err(err("section must be strictly convex, simple and counterclockwise"));
        }
    }
    Ok(())
}
/// Store every analytic rim and skin explicitly; no reconstruction hints or
/// mesh vertices are needed to recreate the boundary from its native records.
pub fn create(id:BodyId,placement:RigidPlacement,p:[Vec3;4],angle:f64,t:f64)->R<BrepBodyV2> {
    prove(&p,angle,t)?;
    let mut b=Builder::new(id,placement)?;
    for a in [0.,angle] {for q in p {b.vertex(orbit(q,a));}}
    let a=ParameterRange{min:0.,max:angle};
    let d=SurfaceDomain{u:UNIT,v:a};
    let mut rails=[0;4];
    let mut lower=[0;4];let mut upper=[0;4];
    for i in 0..4 {
        let j=(i+1)%4;
        lower[i]=b.line(i,j);upper[i]=b.line(i+4,j+4);
        let frame=Plane{origin:Vec3::new(0.,0.,p[i].z),..Plane::xy()};
        rails[i]=b.edge(i,i+4,Curve3D::Arc{frame,radius:p[i].x,angles:a},a);
    }
    for i in 0..4 {
        let j=(i+1)%4;
        b.face(Surface3D::RevolvedSurface{
            profile:Curve3D::NurbsCurve{curve:NurbsCurve::line(p[i],p[j])},
            axis_origin:Vec3::zero(),axis_direction:Vec3::unit_z(),
        },d,Reversed,[
            (rails[i],Forward,uv([0.,0.],[0.,angle])),
            (upper[i],Forward,uv([0.,angle],[1.,angle])),
            (rails[j],Reversed,uv([1.,angle],[1.,0.])),
            (lower[i],Reversed,uv([1.,0.],[0.,0.])),
        ]);
    }
    let dom=SurfaceDomain{
        u:ParameterRange{min:p.iter().map(|q|q.x).fold(f64::INFINITY,f64::min),max:p.iter().map(|q|q.x).fold(f64::NEG_INFINITY,f64::max)},
        v:ParameterRange{min:p.iter().map(|q|q.z).fold(f64::INFINITY,f64::min),max:p.iter().map(|q|q.z).fold(f64::NEG_INFINITY,f64::max)},
    };
    let cap_frame=|q|Plane{origin:Vec3::zero(),x_axis:radial(q),y_axis:Vec3::unit_z(),normal:radial(q).cross(Vec3::unit_z())};
    let xy=|i:usize|[p[i].x,p[i].z];
    b.face(Surface3D::Plane{frame:cap_frame(0.)},dom,Forward,
        (0..4).map(|i|(lower[i],Forward,uv(xy(i),xy((i+1)%4)))));
    b.face(Surface3D::Plane{frame:cap_frame(angle)},dom,Reversed,
        (0..4).rev().map(|i|(upper[i],Reversed,uv(xy((i+1)%4),xy(i)))));
    b.finish()
}
pub(super) fn candidate(b:&BrepBodyV2)->bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer) &&
        b.faces.len()==6 && b.faces.iter().filter(|f|matches!(f.surface,Surface3D::RevolvedSurface{..})).count()==4 &&
        b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count()==2
}
/// Canonical radial-sector records retain authored order. Remap every ID
/// before checking every geometry field, trim, adjacency and face orientation:
/// labels cannot certify forged geometry and arbitrary ID spellings work.
pub(super) fn certificate(b:&BrepBodyV2,t:f64)->R<([Vec3;4],f64)> {
    if !candidate(b) || (b.vertices.len(),b.edges.len(),b.loops.len(),b.coedges.len())!=(8,12,6,24) {
        return Err(err("requires complete six-face sector incidence"));
    }
    let p=std::array::from_fn(|i|b.vertices[i].position);
    let angle=b.faces[0].domain.v.max;
    let mut expected=create(b.id.clone(),b.placement,p,angle,t)?;
    let vm=expected.vertices.iter().zip(&b.vertices).map(|(e,q)|(e.id.clone(),q.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let em=expected.edges.iter().zip(&b.edges).map(|(e,q)|(e.id.clone(),q.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let cm=expected.coedges.iter().zip(&b.coedges).map(|(e,q)|(e.id.clone(),q.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let lm=expected.loops.iter().zip(&b.loops).map(|(e,q)|(e.id.clone(),q.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let fm=expected.faces.iter().zip(&b.faces).map(|(e,q)|(e.id.clone(),q.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    for v in &mut expected.vertices{v.id=vm[&v.id].clone();}
    for e in &mut expected.edges{e.id=em[&e.id].clone();e.start=vm[&e.start].clone();e.end=vm[&e.end].clone();}
    for c in &mut expected.coedges{c.id=cm[&c.id].clone();c.edge=em[&c.edge].clone();c.twin=c.twin.as_ref().map(|id|cm[id].clone());}
    for l in &mut expected.loops{l.id=lm[&l.id].clone();for c in &mut l.coedges{*c=cm[c].clone();}}
    for f in &mut expected.faces{f.id=fm[&f.id].clone();f.outer_loop=f.outer_loop.as_ref().map(|id|lm[id].clone());}
    expected.shells[0].id=b.shells[0].id.clone();
    for f in &mut expected.shells[0].faces{*f=fm[f].clone();}
    if &expected!=b{return Err(err("sector surfaces, edge masters or directed trims disagree with the exact radial chart"));}
    Ok((p,angle))
}
/// Analytic radial integrals over the polygon in r,z; Jacobian r. Degree-two
/// monomials integrated exactly over its two fan triangles.
pub(super) fn properties(b:&BrepBodyV2,t:f64)->R<measure::MassProperties> {
    let (p,a)=certificate(b,t)?;
    let (mut area,mut ir,mut ir2,mut irz)=(0.,0.,0.,0.);
    for i in 1..3 {
        let q=[p[0],p[i],p[i+1]];
        let s=det(q[1]-q[0],q[2]-q[0])*0.5;
        let sr=q.iter().map(|v|v.x).sum::<f64>();let sz=q.iter().map(|v|v.z).sum::<f64>();
        area+=s;ir+=s*sr/3.;
        ir2+=s*(sr*sr+q.iter().map(|v|v.x*v.x).sum::<f64>())/12.;
        irz+=s*(sr*sz+q.iter().map(|v|v.x*v.z).sum::<f64>())/12.;
    }
    let (s,c)=a.sin_cos();
    let centroid=b.placement.world_vector(Vec3::new(ir2/ir*s/a,ir2/ir*(1.-c)/a,irz/ir))?;
    let surface=2.*area+a*(0..4).map(|i|{let j=(i+1)%4;(p[j]-p[i]).length()*(p[i].x+p[j].x)*0.5}).sum::<f64>();
    let frame=b.placement.frame();
    let mut min=[f64::INFINITY;3];let mut max=[f64::NEG_INFINITY;3];
    for (i,(x,y)) in [(frame.x_axis.x,frame.y_axis.x),(frame.x_axis.y,frame.y_axis.y),(frame.x_axis.z,frame.y_axis.z)].into_iter().enumerate() {
        let q=y.atan2(x).rem_euclid(TAU);
        for theta in [0.,a,q,(q+PI).rem_euclid(TAU)] {
            if theta>a{continue;}
            for v in p {
                let w=b.placement.world_vector(orbit(v,theta))?;
                let x=[w.x,w.y,w.z][i];min[i]=min[i].min(x);max[i]=max[i].max(x);
            }
        }
    }
    let volume=a*ir;
    if !surface.is_finite()||!volume.is_finite()||volume<=0.{return Err(err("nonrepresentable analytic moment"));}
    Ok(measure::MassProperties{area:surface,volume,centroid,bounds:BoundingBox::new(Vec3::new(min[0],min[1],min[2]),Vec3::new(max[0],max[1],max[2]))})
}
/// Derived render surface only. A common angular lattice makes all rim
/// vertices coincide, and the circle chord bound applies to the entire
/// linearly interpolated radial-axial strip.
pub(super) fn display(b:&BrepBodyV2,tol:f64)->R<tessellate::BodyDisplay> {
    let (p,a)=certificate(b,1e-9_f64.min(tol/64.))?;
    let r=p.iter().map(|q|q.x).fold(0.,f64::max);
    let n=(a/(4.*tol/r).sqrt().min(FRAC_PI_2)).ceil().max(1.) as usize;
    if n>65536{return Err(err("sector chords exceed display budget"));}
    let mut mesh=tessellate::display_mesh(&b.id);let mut ids=Vec::new();
    for i in 0..4 {
        let j=(i+1)%4;let d=p[j]-p[i];let base=mesh.positions.len() as u32;
        for k in 0..=n {
            let theta=if k==n{a}else{a*k as f64/n as f64};
            let normal=(radial(theta)*d.z-Vec3::unit_z()*d.x).normalize().to_f32();
            for q in [p[i],p[j]]{mesh.positions.push(tessellate::packed(orbit(q,theta),tol)?);mesh.normals.push(normal);}
        }
        for k in 0..n as u32{let u=base+2*k;mesh.indices.extend([u,u+2,u+3,u,u+3,u+1]);ids.extend([b.faces[i].id.clone(),b.faces[i].id.clone()]);}
    }
    for (i,theta) in [0.,a].into_iter().enumerate() {
        let base=mesh.positions.len() as u32;let normal=(radial(theta).cross(Vec3::unit_z())*if i==0{1.}else{-1.}).to_f32();
        for q in p{mesh.positions.push(tessellate::packed(orbit(q,theta),tol)?);mesh.normals.push(normal);}
        let mut tris=[base,base+1,base+2,base,base+2,base+3];
        if i==1 {for tri in tris.chunks_exact_mut(3){tri.swap(1,2);}}
        mesh.indices.extend(tris);ids.extend([b.faces[4+i].id.clone(),b.faces[4+i].id.clone()]);
    }
    tessellate::finish(b,mesh,ids,tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_conical_sector_true_normal_offset_and_rotated_measure_display() {
        let source=[Vec3::new(5.,0.,3.),Vec3::new(4.,0.,0.)];
        let normal=Vec3::new(3.,0.,-1.).normalize();
        let frame=Plane{origin:Vec3::new(12.15,-4.23,7.75),x_axis:Vec3::unit_x(),y_axis:Vec3::new(0.,30_f64.to_radians().cos(),0.5),normal:Vec3::new(0.,-0.5,30_f64.to_radians().cos())};
        let placement=RigidPlacement::try_from(frame).unwrap();
        for (d,expected) in [(0.2,4.376316940000551),(-0.2,4.56481249921594)] {
            let shift=-normal*d;let q=[source[0]+shift,source[1]+shift];
            let p=if d>0.{[source[1],source[0],q[0],q[1]]}else{[source[0],source[1],q[1],q[0]]};
            let b=create(BodyId(format!("quarter:{d}")),placement,p,FRAC_PI_2,1e-9).unwrap();
            validate::validate(&b,1e-9).unwrap();
            assert_eq!((b.faces.len(),b.vertices.len(),b.edges.len(),b.coedges.len()),(6,8,12,24));
            for c in &b.coedges {
                let twin=b.coedges.iter().find(|x|Some(&x.id)==c.twin.as_ref()).unwrap();
                assert_eq!(twin.twin.as_ref(),Some(&c.id));assert_eq!(twin.edge,c.edge);assert_ne!(twin.orientation,c.orientation);
            }
            let m=measure::measure(&b).unwrap();assert!((m.volume-expected).abs()<1e-9);
            let moments=measure::volume_centroid(&b,1e-9).unwrap();assert_eq!(moments.volume,m.volume);assert_eq!(moments.centroid,m.centroid);
            let dis=tessellate::tessellate(&b,0.002).unwrap();
            assert_eq!(dis.placement,placement);
            assert!(b.faces.iter().all(|f|dis.triangle_face_ids.contains(&f.id)));
            assert!(b.edges.iter().all(|e|dis.edge_segment_ids.contains(&e.id)));
            assert_eq!(dis.mesh.indices.len(),3*dis.triangle_face_ids.len());
            assert!(b.vertices.iter().any(|v|v.position==source[0]));
            assert!(b.vertices.iter().any(|v|v.position==source[1]));
            // Check all three independently meaningful native certificates:
            // normal thickness, tangential preservation, and exact topology.
            assert!((shift.dot(normal)+d).abs()<1e-12);
            assert!(shift.dot(source[1]-source[0]).abs()<1e-12);
            let mut forged=b.clone();if let PCurve2D::Line{end,..}=&mut forged.coedges[0].pcurve{end[1]-=0.1;}assert!(validate::validate(&forged,1e-9).is_err());
            let mut doc=session::KernelSessionV2::new("cone").unwrap();doc.import_bodies_atomic_at(0,vec![b.clone()]).unwrap();
            let mut cold=session::KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
            cold.execute(command::KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);
            cold.execute(command::KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.body(&command::EntityIdV2::from(&b.id)).unwrap(),&b);
        }
    }
}
