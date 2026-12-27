//! Standard ON_Brep representation of the native analytic sphere. OpenNURBS
//! uses a full revolved semicircle, one meridian seam and two singular trims;
//! TOMO uses two hemispheres sharing their equator. The extra archive seam and
//! poles are chart topology, not a tessellation or stored private geometry.
use super::*;
use crate::brep::v2::{BrepBodyV2, ShellKind};
use std::f64::consts::FRAC_PI_2;

const MERIDIAN:ParameterRange=ParameterRange{min:-FRAC_PI_2,max:FRAC_PI_2};

pub(super) fn sphere_brep(b:&BrepBodyV2,scale:Units)->Option<R<EncodedChunk>>{
    let [a,z]=b.faces.as_slice() else{return None};
    let (Surface3D::Sphere{frame,radius},Surface3D::Sphere{frame:f,radius:r})=(&a.surface,&z.surface) else{return None};
    if frame!=f||radius!=r||a.domain.u!=FULL||z.domain.u!=FULL||
        a.domain.v!= (ParameterRange{min:0.,max:FRAC_PI_2})||
        z.domain.v!= (ParameterRange{min:-FRAC_PI_2,max:0.})||
        b.vertices.len()!=1||b.edges.len()!=1||b.coedges.len()!=2||b.loops.len()!=2||
        !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {return None}
    Some((||{
        crate::brep::v2::validate::validate(b,1e-9)?;
        if b.placement.frame()!=Plane::xy(){return Err(unsupported("sphere requires its native world placement"))}
        encode(*frame,*radius,Units{engineering:true,..scale})
    })())
}

fn encode(frame:Plane,radius:f64,scale:Units)->R<EncodedChunk>{
    let section=Plane{origin:frame.origin,x_axis:frame.x_axis,y_axis:frame.normal,normal:-frame.y_axis};
    let south=scale.point(frame.origin-frame.normal*radius)?;
    let north=scale.point(frame.origin+frame.normal*radius)?;
    let rad=Vec3::new(radius,radius,radius);
    let lo=scale.point(frame.origin-rad)?;
    let hi=scale.point(frame.origin+rad)?;
    let uv=[Vec3::new(0.,-FRAC_PI_2,0.),Vec3::new(TAU,-FRAC_PI_2,0.),
        Vec3::new(TAU,FRAC_PI_2,0.),Vec3::new(0.,FRAC_PI_2,0.)];
    encode_class(brep_import::CLASS_BREP,GEOMETRY_RECORD_LIMIT,|w|{
        w.raw(&[0x33])?;
        // Literal native 2D trim curves and native 3D seam.
        row_array(w,0x10,4,|a|{for i in 0..4{slot(a,LINE_UUID,|r|line_data(r,uv[i],uv[(i+1)%4],UNIT,2))?;}Ok(())})?;
        row_array(w,0x10,1,|a|slot(a,ARC_UUID,|r|arc_data(r,section,radius,MERIDIAN,scale)))?;
        row_array(w,0x10,1,|a|slot(a,REV_UUID,|r|{
            // Public ON_RevSurface v2 standard record: axis, angular and
            // parameter domains, bbox, transpose flag, section curve.
            r.raw(&[0x20])?;
            point(r,scale.point(frame.origin)?)?;
            point(r,north)?;
            interval(r,FULL)?;interval(r,FULL)?;
            point(r,lo)?;point(r,hi)?;
            word(r,0)?;r.raw(&[1])?;
            r.class(ARC_UUID,|q|arc_data(q,section,radius,MERIDIAN,scale))
        }))?;
        row_array(w,0x10,2,|a|{
            for (i,p) in [south,north].into_iter().enumerate(){count(a,i)?;point(a,p)?;refs(a,&[0])?;real(a,0.)?;}
            Ok(())
        })?;
        row_array(w,0x10,1,|a|{
            count(a,0)?;count(a,0)?;word(a,0)?;interval(a,MERIDIAN)?;
            count(a,0)?;count(a,1)?;refs(a,&[1,3])?;real(a,0.)?;interval(a,MERIDIAN)
        })?;
        row_array(w,0x10,4,|a|{
            // OpenNURBS singular trims have no 3D edge (-1), and both vertex
            // references indicate the single actual pole. East/west seam
            // share the real meridian with opposite traversal.
            for (i,(edge,ends,rev,kind,iso)) in [
                (u32::MAX,[0,0],false,4,4),(0,[0,1],false,3,5),
                (u32::MAX,[1,1],false,4,6),(0,[1,0],true,3,3)
            ].into_iter().enumerate(){
                count(a,i)?;count(a,i)?;interval(a,UNIT)?;word(a,edge)?;
                count(a,ends[0])?;count(a,ends[1])?;word(a,u32::from(rev))?;
                word(a,kind)?;word(a,iso)?;count(a,0)?;reals(a,&[0.,0.])?;
                interval(a,UNIT)?;a.raw(&[0;32])?;reals(a,&[0.,0.])?;
            }
            Ok(())
        })?;
        row_array(w,0x10,1,|a|{count(a,0)?;refs(a,&[0,1,2,3])?;word(a,1)?;count(a,0)})?;
        row_array(w,0x12,1,|a|{
            count(a,0)?;refs(a,&[0])?;count(a,0)?;word(a,0)?;word(a,0)?;
            a.raw(&[0;16])?;a.raw(&[0])
        })?;
        point(w,lo)?;point(w,hi)?;
        w.long(ANON,|a|a.raw(&[0]))?;
        w.long(ANON,|a|a.raw(&[0]))?;
        word(w,1)?;
        w.long(ANON,|a|a.raw(&[1,0,0,0,1,0,0,0,0]))
    })
}
