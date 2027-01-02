//! Exact hemispherical material: two concentric sphere halves and one
//! planar annulus. The equator edges are real shared circles; the poles
//! remain natural singularities rather than artificial point edges.
use super::{primitives::Builder,*};
use std::f64::consts::{FRAC_PI_2,PI,TAU};
use tomo_geom::{BoundingBox,Plane,Vec3};
use Orientation::{Forward,Reversed};
type R<T>=Result<T,BrepV2Error>;
const UNIT:ParameterRange=ParameterRange{min:0.,max:1.};
const TURN:ParameterRange=ParameterRange{min:0.,max:TAU};
fn err(reason:&str)->BrepV2Error{BrepV2Error::UnsupportedGeometry{operation:"hemisphere_shell",reason:reason.into()}}
fn interval(upper:bool)->ParameterRange{if upper{ParameterRange{min:0.,max:FRAC_PI_2}}else{ParameterRange{min:-FRAC_PI_2,max:0.}}}
pub(super) fn open_support(b:&BrepBodyV2)->Option<(&Face,Plane,f64,bool)>{
    let ([shell],[face])=(b.shells.as_slice(),b.faces.as_slice())else{return None;};
    let Surface3D::Sphere{frame,radius}=face.surface else{return None;};
    if shell.kind!=ShellKind::Open||face.orientation!=Forward||face.outer_loop.is_none()||!face.inner_loops.is_empty()||face.domain.u!=TURN{return None;}
    let upper=if face.domain.v==interval(true){true}else if face.domain.v==interval(false){false}else{return None;};
    Some((face,frame,radius,upper))
}
pub(super) fn candidate(b:&BrepBodyV2)->bool{
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)&&
    b.faces.len()==3&&b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Sphere{..})).count()==2&&
    b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count()==1&&
    b.edges.len()==2&&b.vertices.len()==2
}
fn flipped(s:Orientation)->Orientation{if s==Forward{Reversed}else{Forward}}
fn sphere_trim(s:Orientation)->PCurve2D{
    if s==Forward{PCurve2D::Line{start:[0.,0.],end:[TAU,0.],domain:UNIT}}
    else{PCurve2D::Line{start:[TAU,0.],end:[0.,0.],domain:UNIT}}
}
fn cap_trim(radius:f64,s:Orientation)->PCurve2D{
    PCurve2D::Arc{center:[0.,0.],radius,angles:TURN,reversed:s==Reversed}
}
pub fn create(id:BodyId,placement:RigidPlacement,frame:Plane,outer:f64,inner:f64,upper:bool,t:f64)->R<BrepBodyV2>{
    RigidPlacement::try_from(frame)?;
    if !t.is_finite()||t<=0.||!outer.is_finite()||!inner.is_finite()||inner<=t||outer-inner<=t{
        return Err(err("hemisphere thickness collapses a radial boundary"));
    }
    let mut b=Builder::new(id,placement)?;
    let a=b.vertex(frame.origin+frame.x_axis*outer);let c=b.vertex(frame.origin+frame.x_axis*inner);
    let outer_edge=b.edge(a,a,Curve3D::Circle{frame,radius:outer},TURN);
    let inner_edge=b.edge(c,c,Curve3D::Circle{frame,radius:inner},TURN);
    let sense=if upper{Forward}else{Reversed};let cap=flipped(sense);
    let uv=ParameterRange{min:-outer,max:outer};
    b.face(Surface3D::Plane{frame},SurfaceDomain{u:uv,v:uv},cap,[(outer_edge,cap,cap_trim(outer,cap))]);
    b.sheet_hole(vec![(inner_edge,sense,cap_trim(inner,sense))]);
    let domain=SurfaceDomain{u:TURN,v:interval(upper)};
    b.face(Surface3D::Sphere{frame,radius:outer},domain,Forward,[(outer_edge,sense,sphere_trim(sense))]);
    b.face(Surface3D::Sphere{frame,radius:inner},domain,Reversed,[(inner_edge,cap,sphere_trim(cap))]);
    b.finish()
}
pub(super) fn certificate(b:&BrepBodyV2,t:f64)->R<(Plane,f64,f64,bool)>{
    if !candidate(b)||b.loops.len()!=4||b.coedges.len()!=4{return Err(err("incomplete analytic hemispherical shell"));}
    let Surface3D::Sphere{frame,radius:outer}=b.faces[1].surface else{return Err(err("expected outward sphere skin"));};
    let Surface3D::Sphere{radius:inner,..}=b.faces[2].surface else{return Err(err("expected inward sphere skin"));};
    let upper=b.faces[1].domain.v==interval(true);
    let mut e=create(b.id.clone(),b.placement,frame,outer,inner,upper,t)?;
    let vm=e.vertices.iter().zip(&b.vertices).map(|(e,a)|(e.id.clone(),a.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let em=e.edges.iter().zip(&b.edges).map(|(e,a)|(e.id.clone(),a.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let cm=e.coedges.iter().zip(&b.coedges).map(|(e,a)|(e.id.clone(),a.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let lm=e.loops.iter().zip(&b.loops).map(|(e,a)|(e.id.clone(),a.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    let fm=e.faces.iter().zip(&b.faces).map(|(e,a)|(e.id.clone(),a.id.clone())).collect::<std::collections::BTreeMap<_,_>>();
    for v in &mut e.vertices{v.id=vm[&v.id].clone();}
    for ed in &mut e.edges{ed.id=em[&ed.id].clone();ed.start=vm[&ed.start].clone();ed.end=vm[&ed.end].clone();}
    for c in &mut e.coedges{c.id=cm[&c.id].clone();c.edge=em[&c.edge].clone();c.twin=c.twin.as_ref().map(|id|cm[id].clone());}
    for l in &mut e.loops{l.id=lm[&l.id].clone();for c in &mut l.coedges{*c=cm[c].clone();}}
    for f in &mut e.faces{f.id=fm[&f.id].clone();f.outer_loop=f.outer_loop.as_ref().map(|id|lm[id].clone());for l in &mut f.inner_loops{*l=lm[l].clone();}}
    e.shells[0].id=b.shells[0].id.clone();for f in &mut e.shells[0].faces{*f=fm[f].clone();}
    if &e!=b{return Err(err("sphere skins, annular rim or shared circle masters do not match the analytic hemisphere certificate"));}
    Ok((frame,outer,inner,upper))
}
pub(super) fn properties(b:&BrepBodyV2,t:f64)->R<measure::MassProperties>{
    let (frame,r,s,upper)=certificate(b,t)?;
    let sign=if upper{1.}else{-1.};
    let area=PI*(3.*r*r+s*s);
    // Factor differences to preserve thin-shell accuracy.
    let d3=(r-s)*(r*r+r*s+s*s);
    let z=3./8.*(r+s)*(r*r+s*s)/(r*r+r*s+s*s);
    let volume=2.*PI/3.*d3;
    if !area.is_finite()||!volume.is_finite()||volume<=0.{return Err(err("nonrepresentable spherical shell measure"));}
    let n=b.placement.world_vector(frame.normal)?*sign;
    let o=b.placement.world_vector(frame.origin)?;
    let centroid=o+n*z;
    let ext=|v:f64|if v>=0.{r}else{r*(1.-v*v).max(0.).sqrt()};
    let min=o-Vec3::new(ext(-n.x),ext(-n.y),ext(-n.z));
    let max=o+Vec3::new(ext(n.x),ext(n.y),ext(n.z));
    Ok(measure::MassProperties{area,volume,centroid,bounds:BoundingBox::new(min,max)})
}
pub(super) fn display(b:&BrepBodyV2,tol:f64)->R<tessellate::BodyDisplay>{
    let (frame,r,s,upper,faces,cap)=if let Some((f,frame,r,upper))=open_support(b){
        (frame,r,None,upper,vec![(&f.id,r,false)],None)
    }else{
        let (frame,r,s,upper)=certificate(b,1e-9_f64.min(tol/64.))?;
        (frame,r,Some(s),upper,vec![(&b.faces[1].id,r,false),(&b.faces[2].id,s,true)],Some(&b.faces[0].id))
    };
    let sign=if upper{1.}else{-1.};
    // The same parameter-Hessian bound used for the full native sphere
    // also covers either hemisphere, including its pole. Reserve the
    // remaining error for f32 packing and keep the common annular lattice.
    let step=(1.3*(tol/r).sqrt()).next_down().min(FRAC_PI_2);
    let nu=(TAU/step).ceil().max(4.) as usize;
    let nv=(FRAC_PI_2/step).ceil().max(1.) as usize;
    if nu>131072 || nv>131072 || nu.checked_mul(nv).is_none_or(|n|n>130000){return Err(err("hemisphere chord tolerance exceeds display budget"));}
    let mut mesh=tessellate::display_mesh(&b.id);let mut ids=vec![];
    let direction=|i:usize|{let (s,c)=(TAU*(i%nu) as f64/nu as f64).sin_cos();frame.x_axis*c+frame.y_axis*s};
    for (id,radius,inner) in faces {
        let base=mesh.positions.len() as u32;
        let flip=inner!=(!upper);
        let norm_scale=if inner{-1.}else{1.};
        for j in 0..nv {
            let (s,c)=(FRAC_PI_2*j as f64/nv as f64).sin_cos();
            for i in 0..nu {
                let n=direction(i)*c+frame.normal*(s*sign);
                mesh.positions.push(tessellate::packed(frame.origin+n*radius,tol)?);mesh.normals.push((n*norm_scale).to_f32());
            }
        }
        let pole=mesh.positions.len() as u32;let n=frame.normal*sign;
        mesh.positions.push(tessellate::packed(frame.origin+n*radius,tol)?);mesh.normals.push((n*norm_scale).to_f32());
        let ix=|j:usize,i:usize|base+(j*nu+i%nu) as u32;
        let mut tri=|a:u32,b:u32,c:u32|{mesh.indices.extend(if flip{[a,c,b]}else{[a,b,c]});ids.push(id.clone());};
        for j in 0..nv-1{for i in 0..nu{let(a,b,c,d)=(ix(j,i),ix(j,i+1),ix(j+1,i+1),ix(j+1,i));tri(a,b,c);tri(a,c,d);}}
        for i in 0..nu{tri(ix(nv-1,i),ix(nv-1,i+1),pole);}
    }
    if let (Some(cap),Some(inner))=(cap,s){
        let base=mesh.positions.len() as u32;
        for i in 0..nu{for radius in [r,inner]{mesh.positions.push(tessellate::packed(frame.origin+direction(i)*radius,tol)?);mesh.normals.push((frame.normal*(-sign)).to_f32());}}
        let ix=|i:usize,j:usize|base+(2*(i%nu)+j) as u32;
        for i in 0..nu{let mut q=[ix(i,0),ix(i,1),ix(i+1,1),ix(i,0),ix(i+1,1),ix(i+1,0)];
            if !upper{for a in q.chunks_exact_mut(3){a.swap(1,2);}}mesh.indices.extend(q);ids.extend([cap.clone(),cap.clone()]);}
    }
    tessellate::finish(b,mesh,ids,tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn true_extracted_upper_lower_and_signed_hemisphere_shells() {
        let a=30_f64.to_radians();let placement=RigidPlacement::try_from(Plane{origin:Vec3::new(12.15,-4.23,7.75),x_axis:Vec3::unit_x(),y_axis:Vec3::new(0.,a.cos(),a.sin()),normal:Vec3::new(0.,-a.sin(),a.cos())}).unwrap();
        let sphere=primitives::create_sphere(BodyId("stock".into()),placement,5.).unwrap();let original=sphere.clone();
        for i in [0,1] {
            let upper=i==0;let sign=if upper{1.}else{-1.};
            let source=edit_subobject::extract_face(&sphere,&sphere.faces[i].id,BodyId(format!("sheet:{i}")),Vec3::zero(),1e-9).unwrap();
            assert_eq!(source.faces[0].surface,sphere.faces[i].surface);
            assert_eq!(source.shells[0].kind,ShellKind::Open);assert_eq!(source.edges.len(),1);assert_eq!(source.placement,placement);
            let area=measure::spline_area_bounds(&source,1e-9,1e-8).unwrap();assert!(area.lower<=50.*PI&&area.upper>=50.*PI);
            let d=tessellate::tessellate(&source,0.01).unwrap();assert!(d.mesh.positions.iter().all(|p|p[2] as f64*sign>=-1e-9));assert!(d.mesh.positions.iter().any(|p|p[2] as f64*sign==5.));
            assert!(d.triangle_face_ids.iter().all(|id|id==&source.faces[0].id));
            for (r,s,v,area,z) in [(5.,4.8,30.17604463528119,308.00174375794336,2.4506801776790654),(5.2,5.,32.689318758153,333.3858123989489,2.550653511019992)] {
                let body=create(BodyId(format!("shell:{i}:{r}:{s}")),placement,Plane::xy(),r,s,upper,1e-9).unwrap();
                validate::validate(&body,1e-9).unwrap();assert_eq!((body.faces.len(),body.edges.len(),body.vertices.len(),body.coedges.len()),(3,2,2,4));
                assert_eq!(body.faces[0].inner_loops.len(),1);
                for c in &body.coedges{let twin=body.coedges.iter().find(|x|Some(&x.id)==c.twin.as_ref()).unwrap();assert_eq!(twin.twin.as_ref(),Some(&c.id));assert_eq!(twin.edge,c.edge);assert_ne!(twin.orientation,c.orientation);}
                let p=measure::measure(&body).unwrap();assert!((p.volume-v).abs()<1e-9);assert!((p.area-area).abs()<1e-8);assert!(p.centroid.distance(placement.world_point(Vec3::new(0.,0.,sign*z)).unwrap())<1e-9);
                let m=measure::volume_centroid(&body,1e-9).unwrap();assert_eq!(m.volume,p.volume);assert_eq!(m.centroid,p.centroid);
                let d=tessellate::tessellate(&body,0.01).unwrap();assert_eq!(d.placement,placement);assert!(d.mesh.positions.iter().all(|q|q[2] as f64*sign>=-1e-9));assert!(d.triangle_face_ids.iter().any(|id|id==&body.faces[0].id));assert!(body.edges.iter().all(|e|d.edge_segment_ids.contains(&e.id)));
                let mut malformed=body.clone();if let Surface3D::Sphere{radius,..}=&mut malformed.faces[2].surface{*radius-=0.1;}assert!(validate::validate(&malformed,1e-9).is_err());
                let mut doc=session::KernelSessionV2::new("native half").unwrap();doc.import_bodies_atomic_at(0,vec![source.clone(),body.clone()]).unwrap();
                let mut cold=session::KernelSessionV2::import_checkpoint_json("cold",&doc.export_checkpoint_json().unwrap()).unwrap();
                cold.execute(command::KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.entities().count(),0);cold.execute(command::KernelCommandV2::Redo{}).unwrap();
                assert_eq!(cold.body(&command::EntityIdV2::from(&source.id)).unwrap(),&source);assert_eq!(cold.body(&command::EntityIdV2::from(&body.id)).unwrap(),&body);
            }
        }
        assert_eq!(sphere,original);
    }
}
