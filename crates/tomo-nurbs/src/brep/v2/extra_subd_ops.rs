//! Native SubD authoring. The returned bodies own an actual quad control cage;
//! displayed limit samples are derived later by the native tessellator.
use super::{command::{EdgeTargetV2,EntityIdV2,FaceTargetV2},native_subd,BodyId,BrepBodyV2,BrepV2Error,
    Curve3D,RigidPlacement,SubdDisplayModeV2,BrepSchemaV2};
use serde::{Deserialize,Serialize};
use std::collections::BTreeMap;
use tomo_geom::{Plane,Vec3};
use tomo_subd::{SubDMesh,native_primitives, native_network, native_offset};

type R<T>=Result<T,BrepV2Error>;
fn invalid(reason:impl Into<String>)->BrepV2Error{
    BrepV2Error::InvalidParameter{field:"subd",reason:reason.into()}
}
fn mesh<T>(r:tomo_subd::SubDResult<T>)->R<T>{r.map_err(|e|invalid(e.to_string()))}
fn mode(flat:bool)->SubdDisplayModeV2{if flat{SubdDisplayModeV2::Flat}else{SubdDisplayModeV2::Smooth}}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubdSectionV2 { pub source:EntityIdV2, #[serde(default)] pub seam:f64, #[serde(default)] pub flipped:bool }
fn yes()->bool{true}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
pub enum ExtraSubdOpV2 {
    Plane {placement:RigidPlacement,width:f64,depth:f64,u_count:usize,v_count:usize,#[serde(default)]flat:bool},
    Box {placement:RigidPlacement,width:f64,depth:f64,height:f64,x_count:usize,y_count:usize,z_count:usize,#[serde(default)]flat:bool},
    Sphere {placement:RigidPlacement,radius:f64,segments:usize,#[serde(default)]flat:bool},
    Cylinder {placement:RigidPlacement,radius:f64,height:f64,radial_count:usize,height_count:usize,#[serde(default="yes")]cap:bool,#[serde(default)]flat:bool},
    Revolve {source:EntityIdV2,axis_start:Vec3,axis_end:Vec3,start_angle:f64,sweep:f64,profile_count:usize,radial_count:usize,#[serde(default)]flat:bool},
    Loft {sections:Vec<SubdSectionV2>,profile_count:usize,#[serde(default)]closed_sections:bool,#[serde(default)]flat:bool},
    MultiPipe {sources:Vec<EntityIdV2>,radius:f64,strut_divisions:usize,radial_count:usize,#[serde(default="yes")]cap:bool,#[serde(default)]flat:bool},
    Offset {sources:Vec<BodyId>,distance:f64,#[serde(default)]solid:bool,#[serde(default)]delete_input:bool},
    Extract {targets:Vec<FaceTargetV2>,tolerance:f64},
    ToNurbs {sources:Vec<BodyId>,#[serde(default)]delete_input:bool,tolerance:f64},
    Display {sources:Vec<BodyId>,flat:bool},
    SetCrease {targets:Vec<EdgeTargetV2>,hard:bool},
}
impl ExtraSubdOpV2{
    pub(super) fn source_ids(&self)->Vec<EntityIdV2>{
        match self{
            Self::Revolve{source,..}=>vec![source.clone()],
            Self::Loft{sections,..}=>sections.iter().map(|s|s.source.clone()).collect(),
            Self::MultiPipe{sources,..}=>sources.clone(),
            Self::Offset{sources,..}|Self::ToNurbs{sources,..}|Self::Display{sources,..}=>sources.iter().map(EntityIdV2::from).collect(),
            Self::Extract{targets,..}=>targets.iter().map(|t|EntityIdV2::from(&t.body)).collect(),
            Self::SetCrease{targets,..}=>targets.iter().map(|t|EntityIdV2::from(&t.body)).collect(),
            _=>vec![],
        }
    }
}
#[derive(Default)]
pub(super) struct SubdEvalV2 {pub created:Vec<BrepBodyV2>,pub updated:Vec<BrepBodyV2>,pub removed:Vec<BodyId>,pub replacements:Vec<(BodyId,usize)>}
fn next_id(prefix:&str,eval:&SubdEvalV2)->BodyId{BodyId(format!("{prefix}_{}",eval.created.len()+1))}
fn new_local(eval:&mut SubdEvalV2,prefix:&str,placement:RigidPlacement,cage:SubDMesh,flat:bool)->R<()>{
    let id=next_id(prefix,eval);
    eval.created.push(native_subd::from_cage(id,placement,&cage,mode(flat))?);Ok(())
}
fn new_world(eval:&mut SubdEvalV2,prefix:&str,mut cage:SubDMesh,flat:bool)->R<()>{
    // Do not upload large survey world coordinates as local display buffers.
    let origin=*cage.vertices.first().ok_or_else(||invalid("The SubD cage is empty."))?;
    let placement=RigidPlacement::try_from(Plane{origin,x_axis:Vec3::new(1.,0.,0.),y_axis:Vec3::new(0.,1.,0.),normal:Vec3::new(0.,0.,1.)})?;
    for p in &mut cage.vertices{*p=placement.local_point(*p)?;}
    new_local(eval,prefix,placement,cage,flat)
}
fn append_patches(eval:&mut SubdEvalV2,prefix:&str,bodies:Vec<BrepBodyV2>)->R<()>{
    for body in bodies{
        let id=next_id(prefix,eval);
        let actual=if body.id==id{body}else{
            let [face]=body.faces.as_slice() else{return Err(invalid("Conversion product is not a native sheet."));};
            let super::Surface3D::NurbsSurface{surface}=&face.surface else{return Err(invalid("Conversion product has no NURBS carrier."));};
            let mut sheet=super::extra_surface_ops::build_exact_nurbs_sheet_body(id,surface.clone(),face.orientation==super::Orientation::Reversed)?;
            sheet.placement=body.placement;sheet
        };
        eval.created.push(actual);
    }Ok(())
}
pub(super) fn evaluate_extra_subd_op(
    op:&ExtraSubdOpV2,prefix:&str,get_curve:impl Fn(&EntityIdV2)->R<Curve3D>,
    get_body:impl Fn(&BodyId)->R<BrepBodyV2>,
)->R<SubdEvalV2>{
    use ExtraSubdOpV2::*;
    let mut out=SubdEvalV2::default();
    match op{
        Plane{placement,width,depth,u_count,v_count,flat}=>
            new_local(&mut out,prefix,*placement,mesh(native_primitives::native_plane(*width,*depth,*u_count,*v_count))?,*flat)?,
        Box{placement,width,depth,height,x_count,y_count,z_count,flat}=>
            new_local(&mut out,prefix,*placement,mesh(native_primitives::native_box(*width,*depth,*height,*x_count,*y_count,*z_count))?,*flat)?,
        Sphere{placement,radius,segments,flat}=>
            new_local(&mut out,prefix,*placement,mesh(native_primitives::native_sphere(*radius,*segments))?,*flat)?,
        Cylinder{placement,radius,height,radial_count,height_count,cap,flat}=>
            new_local(&mut out,prefix,*placement,mesh(native_primitives::native_cylinder(*radius,*height,*radial_count,*height_count,*cap))?,*flat)?,
        Revolve{source,axis_start,axis_end,start_angle,sweep,profile_count,radial_count,flat}=>{
            let curve=get_curve(source)?;
            let cage=super::native_subd_curve_ops::revolve(&curve,*axis_start,*axis_end,*start_angle,*sweep,*profile_count,*radial_count)?;
            new_world(&mut out,prefix,cage,*flat)?;
        }
        Loft{sections,profile_count,closed_sections,flat}=>{
            let curves=sections.iter().map(|s|get_curve(&s.source)).collect::<R<Vec<_>>>()?;
            let rows=curves.iter().zip(sections).map(|(c,s)|(c,s.seam,s.flipped)).collect::<Vec<_>>();
            let cage=super::native_subd_curve_ops::loft(&rows,*profile_count,*closed_sections)?;
            new_world(&mut out,prefix,cage,*flat)?;
        }
        MultiPipe{sources,radius,strut_divisions,radial_count,cap,flat}=>{
            let rails=sources.iter().map(|id|super::native_subd_curve_ops::sample_rail(&get_curve(id)?,*radius)).collect::<R<Vec<_>>>()?;
            let cage=mesh(native_network::multipipe_network(&rails,*radius,*radial_count,*strut_divisions,*cap))?;
            new_world(&mut out,prefix,cage,*flat)?;
        }
        Offset{sources,distance,solid,delete_input}=>{
            for id in sources {
                let body=get_body(id)?;let cage=native_subd::to_cage(&body)?;
                let shifted=mesh(native_offset::offset_native(&cage,*distance,*solid))?;
                let flat=matches!(&body.schema,BrepSchemaV2::SubD(m) if m.mode==SubdDisplayModeV2::Flat);
                new_local(&mut out,prefix,body.placement,shifted,flat)?;
                if *delete_input{out.removed.push(id.clone());out.replacements.push((id.clone(),1));}
            }
        }
        Extract{targets,tolerance}=>{
            for (i,target) in targets.iter().enumerate(){
                let body=get_body(&target.body)?;
                let bodies=super::native_subd_convert::extract_face(&body,&target.face,&format!("{prefix}:face:{i}"),*tolerance)?;
                append_patches(&mut out,prefix,bodies)?;
            }
        }
        ToNurbs{sources,delete_input,tolerance}=>{
            for (i,id) in sources.iter().enumerate(){
                let body=get_body(id)?;
                let bodies=super::native_subd_convert::convert_all(&body,&format!("{prefix}:convert:{i}"),*tolerance)?;
                let count=bodies.len();
                append_patches(&mut out,prefix,bodies)?;
                if *delete_input{out.removed.push(id.clone());out.replacements.push((id.clone(),count));}
            }
        }
        SetCrease{targets,hard}=>{
            let mut groups = BTreeMap::<&BodyId, Vec<_>>::new();
            for target in targets {
                groups.entry(&target.body).or_default().push(&target.edge);
            }
            for (id, edges) in groups {
                out.updated.push(native_subd::set_control_edge_creases(get_body(id)?, &edges, *hard)?);
            }
        }
        Display{sources,flat}=>{
            for id in sources{
                let mut body=get_body(id)?;
                let BrepSchemaV2::SubD(meta)=&mut body.schema else{return Err(invalid("Select native SubD objects."));};
                if meta.mode!=mode(*flat){meta.mode=mode(*flat);out.updated.push(body);}
            }
        }
    }
    if out.created.is_empty()&&out.updated.is_empty()&&out.removed.is_empty()&&!matches!(op,Display{..}){
        return Err(invalid("Select the native geometry to edit."));
    }
    Ok(out)
}

/// Passive native conversion coverage/bounds. Same deterministic products
/// as the draft command, without publishing any body or history.
pub fn conversion_quality(op:&ExtraSubdOpV2,prefix:&str,get_body:impl Fn(&BodyId)->R<BrepBodyV2>)->R<Vec<serde_json::Value>>{
    use ExtraSubdOpV2::*;
    let mut rows=Vec::new();let mut index=0;
    let mut append=|mut quality:super::native_subd_convert::SubdConversionQualityV2,source:&BodyId|->R<()>{
        for covered in &mut quality.coverage{for id in &mut covered.output_ids{index+=1;*id=format!("{prefix}_{index}");}}
        rows.push(serde_json::json!({"sourceBody":source,"quality":quality}));Ok(())
    };
    match op{
        Extract{targets,tolerance}=>for (i,target) in targets.iter().enumerate(){
            let body=get_body(&target.body)?;
            let result=super::native_subd_convert::extract_face_with_quality(&body,&target.face,&format!("{prefix}:face:{i}"),*tolerance)?;
            append(result.quality,&target.body)?;
        },
        ToNurbs{sources,tolerance,..}=>for (i,id) in sources.iter().enumerate(){
            let body=get_body(id)?;
            let result=super::native_subd_convert::convert_all_with_quality(&body,&format!("{prefix}:convert:{i}"),*tolerance)?;
            append(result.quality,id)?;
        },
        _=>return Err(invalid("Choose a SubD limit conversion.")),
    }
    Ok(rows)
}
