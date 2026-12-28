//! TOMO authored native object identity V1. Only labels and a pure translation are
//! carried in metadata. All surfaces, curves and incidences come from ON_Brep.
//! The digest is an agreement check for this file, not authentication.
use super::*;
use crate::brep::v2::{validate, BodyId, BrepBodyV2, CoedgeId, EdgeId, FaceId, LoopId, RigidPlacement, ShellId, VertexId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tomo_geom::Plane;

pub(super) const KEY:&str="TOMO3D.Identity.PlanarBrep.1";
pub(super) const ENTITY_KEY:&str="TOMO3D.Identity.Entity.1";
pub(super) const MAX_JSON:usize=48*1024;
const MAX_LABELS:usize=4096;

#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    owner:[u8;16], units:u32, class_sha256:[u8;32], entity:String, translation:[f64;3],
    vertices:Vec<String>, edges:Vec<String>, coedges:Vec<String>, loops:Vec<String>,
    faces:Vec<String>, shells:Vec<String>,
    // Native ON_Brep stores face table order only. A TOMO shell may retain
    // a distinct traversal order after Boolean assembly. This metadata is
    // row indices, not replacement geometry or new incidence.
    #[serde(default,skip_serializing_if="Option::is_none")]
    shell_face_order:Option<Vec<Vec<usize>>>,
}
fn label(s:&str)->bool {
    (1..=96).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()||b"_.:-".contains(&b))
}
fn fail()->BrepV2Error { unsupported("unverified native authored B-Rep identity") }
fn check_label_set(ids:&[String])->bool {
    // Native feature edits derive opaque topology IDs with slash-delimited
    // ownership names (e.g. body/rim/edge). These labels are never file paths.
    // Keep the document entity ID contract unchanged and the total JSON bound.
    !ids.is_empty()
        && ids.iter().all(|s|(1..=256).contains(&s.len())&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"_.:-/".contains(&b)))
        && ids.iter().collect::<BTreeSet<_>>().len()==ids.len()
}
fn bounded_body(b:&BrepBodyV2)->bool{
    [b.vertices.len(),b.edges.len(),b.coedges.len(),b.loops.len(),b.faces.len(),b.shells.len()].into_iter()
        .try_fold(0usize,|s,n|s.checked_add(n)).is_some_and(|n|n<=MAX_LABELS)
}
fn shift(p:&mut Vec3,d:Vec3)->R<()>{
    let moved=*p+d;
    if ![moved.x,moved.y,moved.z].into_iter().all(f64::is_finite) || moved-d!=*p {return Err(fail())}
    *p=moved;Ok(())
}
fn translate(b:&mut BrepBodyV2,d:Vec3)->R<()>{
    for v in &mut b.vertices{shift(&mut v.position,d)?;}
    for e in &mut b.edges{
        let Curve3D::Line{start,end}=&mut e.curve else{return Err(fail())};
        shift(start,d)?;shift(end,d)?;
    }
    for f in &mut b.faces{
        let Surface3D::Plane{frame}=&mut f.surface else{return Err(fail())};
        shift(&mut frame.origin,d)?;
    }
    Ok(())
}
// Untouched native objects reconstruct the standard row identities directly.
// After a real topology edit the source UUID can remain the same while
// its actual topology labels do not. Placement alone is not authorization
// to change the established ordinary native-root/occurrence contract. Retain these actual identities in the
// existing bounded digest-bound label metadata, never as hidden geometry.
pub(super) fn requires_root_identity(b:&BrepBodyV2,archive:[u8;16])->bool{
    let owner=super::write_document::entity_text(archive);
    if b.id.0!=owner||b.shells.iter().flat_map(|shell|shell.faces.iter()).ne(b.faces.iter().map(|face|&face.id)){return true}
    macro_rules! changed {($rows:ident,$kind:literal)=>{b.$rows.iter().enumerate().any(|(i,r)|r.id.0!=format!("{}:{}:{}",owner,$kind,i))}}
    changed!(vertices,"v")||changed!(edges,"e")||changed!(coedges,"t")||changed!(loops,"l")||changed!(shells,"s")
        ||b.faces.iter().enumerate().any(|(i,f)|{
            if f.id.0==format!("{owner}:f:{i}"){return false}
            let prefix=format!("{owner}:face:");
            !f.id.0.strip_prefix(&prefix).is_some_and(|s|s.len()==32&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))
        })
}
fn world_bake_needed(b:&BrepBodyV2)->bool{
    let f=b.placement.frame();let xy=Plane::xy();
    let shifted=|p:Vec3| p+f.origin-f.origin!=p;
    f.x_axis!=xy.x_axis||f.y_axis!=xy.y_axis||f.normal!=xy.normal
        || b.vertices.iter().any(|v|shifted(v.position))
        || b.edges.iter().any(|e|match &e.curve{
            Curve3D::Line{start,end}=>shifted(*start)||shifted(*end),
            _=>true,
        })
        || b.faces.iter().any(|f|match &f.surface{
            Surface3D::Plane{frame}=>shifted(frame.origin),
            _=>true,
        })
}
fn bake_world(b:&mut BrepBodyV2)->R<()>{
    let f=b.placement.frame();
    let vec=|p:Vec3|f.x_axis*p.x+f.y_axis*p.y+f.normal*p.z;
    let point=|p:Vec3|f.origin+vec(p);
    let frame=|p:&mut Plane|{p.origin=point(p.origin);p.x_axis=vec(p.x_axis);p.y_axis=vec(p.y_axis);p.normal=vec(p.normal);};
    let curve=|c:&mut Curve3D|->R<()>{match c{
        Curve3D::Line{start,end}=>{*start=point(*start);*end=point(*end);},
        Curve3D::Arc{frame:p,..}|Curve3D::Circle{frame:p,..}|Curve3D::Ellipse{frame:p,..}=>frame(p),
        Curve3D::NurbsCurve{curve}=>for p in &mut curve.control_points{p.pos=point(p.pos);},
    } Ok(())};
    for v in &mut b.vertices {v.position=point(v.position);}
    for e in &mut b.edges {curve(&mut e.curve)?;}
    for face in &mut b.faces {match &mut face.surface {
        Surface3D::Plane{frame:p}|Surface3D::Cylinder{frame:p,..}|Surface3D::Sphere{frame:p,..}=>frame(p),
        Surface3D::ExtrudedSurface{profile,displacement}=>{curve(profile)?;*displacement=vec(*displacement);},
        Surface3D::NurbsSurface{surface}=>for p in &mut surface.control_points {p.pos=point(p.pos);},
        _=>return Err(fail()),
    }}
    Ok(())
}
pub(super) fn to_world(b:&BrepBodyV2)->R<BrepBodyV2>{
    let f=b.placement.frame();let xy=Plane::xy();
    if !bounded_body(b){return Err(fail())}
    validate::validate(b,1e-9)?;
    let mut world=b.clone();
    if world_bake_needed(b){bake_world(&mut world)?;}else{translate(&mut world,f.origin)?;}
    world.placement=RigidPlacement::try_from(xy)?;
    validate::validate(&world,1e-9)?;Ok(world)
}
// Standard 3DM may own a world-space B-Rep rather than TOMO's local shape
// and rigid placement. This is intentionally narrower than generic tolerant
// archive equality: all persistent topology, trim senses, curve/surface
// families, knot vectors, weights and natural domains must survive. Only
// actual world metric coefficients (including Euclidean plane UVs) admit the
// same 1e-9 m engineering tolerance as the native modeled body certificate.
const WORLD_TOL:f64=1e-9;
fn near(a:Vec3,b:Vec3)->bool{a.distance(b)<=WORLD_TOL}
fn scalar_near(a:f64,b:f64)->bool{(a-b).abs()<=WORLD_TOL}
fn range_near(a:crate::brep::v2::ParameterRange,b:crate::brep::v2::ParameterRange)->bool{
    scalar_near(a.min,b.min)&&scalar_near(a.max,b.max)
}
fn frame_near(a:Plane,b:Plane,extent:f64)->bool{
    let axis_tol=1e-12_f64.min(WORLD_TOL/extent.max(1.));
    near(a.origin,b.origin)&&a.x_axis.distance(b.x_axis)<=axis_tol
        &&a.y_axis.distance(b.y_axis)<=axis_tol&&a.normal.distance(b.normal)<=axis_tol
}
fn poles_near(a:&[ControlPoint],b:&[ControlPoint])->bool{
    a.len()==b.len()&&a.iter().zip(b).all(|(a,b)|a.weight==b.weight&&near(a.pos,b.pos))
}
pub(super) fn curves_near(a:&Curve3D,b:&Curve3D)->bool{
    match (a,b){
        (Curve3D::Line{start:p,end:q},Curve3D::Line{start:r,end:s})=>near(*p,*r)&&near(*q,*s),
        (Curve3D::Arc{frame:f,radius:r,angles:a},Curve3D::Arc{frame:g,radius:s,angles:b})=>
            a==b&&scalar_near(*r,*s)&&frame_near(*f,*g,r.abs().max(s.abs())),
        (Curve3D::Circle{frame:f,radius:r},Curve3D::Circle{frame:g,radius:s})=>scalar_near(*r,*s)&&frame_near(*f,*g,r.abs().max(s.abs())),
        (Curve3D::NurbsCurve{curve:a},Curve3D::NurbsCurve{curve:b})=>
            a.degree==b.degree&&a.knots==b.knots&&a.closed==b.closed&&poles_near(&a.control_points,&b.control_points),
        _=>false,
    }
}
fn surfaces_near(a:&crate::brep::v2::Face,b:&crate::brep::v2::Face)->bool{
    use crate::brep::v2::SurfaceDomain;
    let domain=|d:SurfaceDomain|[d.u.min.abs(),d.u.max.abs(),d.v.min.abs(),d.v.max.abs()].into_iter().fold(1.0_f64,f64::max);
    match (&a.surface,&b.surface){
        (Surface3D::Plane{frame:f},Surface3D::Plane{frame:g})=>
            range_near(a.domain.u,b.domain.u)&&range_near(a.domain.v,b.domain.v)&&frame_near(*f,*g,domain(a.domain).max(domain(b.domain))),
        (Surface3D::Cylinder{frame:f,radius:r},Surface3D::Cylinder{frame:g,radius:s})
        |(Surface3D::Sphere{frame:f,radius:r},Surface3D::Sphere{frame:g,radius:s})=>
            a.domain==b.domain&&scalar_near(*r,*s)&&frame_near(*f,*g,domain(a.domain).max(domain(b.domain)).max(r.abs()).max(s.abs())),
        (Surface3D::ExtrudedSurface{profile:p,displacement:x},Surface3D::ExtrudedSurface{profile:q,displacement:y})=>
            a.domain==b.domain&&curves_near(p,q)&&near(*x,*y),
        (Surface3D::NurbsSurface{surface:p},Surface3D::NurbsSurface{surface:q})=>
            a.domain==b.domain&&p.degree_u==q.degree_u&&p.degree_v==q.degree_v&&p.num_u==q.num_u&&p.num_v==q.num_v
                &&p.knots_u==q.knots_u&&p.knots_v==q.knots_v&&poles_near(&p.control_points,&q.control_points),
        _=>false,
    }
}
fn plane_trim_near(a:&crate::brep::v2::PCurve2D,b:&crate::brep::v2::PCurve2D)->bool{
    use crate::brep::v2::PCurve2D;
    let near_uv=|a:&[f64;2],b:&[f64;2]|scalar_near(a[0],b[0])&&scalar_near(a[1],b[1]);
    match (a,b){
        (PCurve2D::Line{start:p,end:q,domain:a},PCurve2D::Line{start:r,end:s,domain:b})=>
            a==b&&near_uv(p,r)&&near_uv(q,s),
        (PCurve2D::Arc{center:p,radius:r,angles:a,reversed:x},PCurve2D::Arc{center:q,radius:s,angles:b,reversed:y})=>
            a==b&&x==y&&near_uv(p,q)&&scalar_near(*r,*s),
        _=>false,
    }
}
pub(super) fn verified_world_baked_equivalent(source:&BrepBodyV2,readback:&BrepBodyV2)->bool{
    if readback.placement.frame()!=Plane::xy(){return false}
    let Ok(a)=to_world(source) else{return false};
    let b=readback;
    if validate::validate(b,WORLD_TOL).is_err()||a.schema!=b.schema||a.id!=b.id||a.shells!=b.shells||a.loops!=b.loops
        ||a.vertices.len()!=b.vertices.len()||a.edges.len()!=b.edges.len()||a.coedges.len()!=b.coedges.len()||a.faces.len()!=b.faces.len(){
        return false;
    }
    if a.shells.iter().all(|s|s.kind==crate::brep::v2::ShellKind::Outer){
        let (Ok(am),Ok(bm))=(crate::brep::v2::measure::measure(&a),crate::brep::v2::measure::measure(b))else{return false};
        let area=am.area.max(bm.area).max(1.);
        if !(am.volume>0.&&bm.volume>0.&&(am.volume-bm.volume).abs()<=WORLD_TOL*area
            &&(am.area-bm.area).abs()<=WORLD_TOL*area.sqrt()&&near(am.centroid,bm.centroid)){
            return false;
        }
    }
    let planar_trims:BTreeSet<_>=a.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..}))
        .flat_map(|f|f.outer_loop.iter().chain(&f.inner_loops))
        .filter_map(|id|a.loops.iter().find(|l|&l.id==id))
        .flat_map(|l|l.coedges.iter()).collect();
    a.vertices.iter().zip(&b.vertices).all(|(a,b)|a.id==b.id&&near(a.position,b.position))
        &&a.edges.iter().zip(&b.edges).all(|(a,b)|a.id==b.id&&a.start==b.start&&a.end==b.end&&a.domain==b.domain&&curves_near(&a.curve,&b.curve))
        &&a.faces.iter().zip(&b.faces).all(|(a,b)|a.id==b.id&&a.orientation==b.orientation&&a.outer_loop==b.outer_loop&&a.inner_loops==b.inner_loops&&surfaces_near(a,b))
        &&a.coedges.iter().zip(&b.coedges).all(|(a,b)|a.id==b.id&&a.edge==b.edge&&a.twin==b.twin&&a.orientation==b.orientation&&
            if planar_trims.contains(&a.id){plane_trim_near(&a.pcurve,&b.pcurve)}else{a.pcurve==b.pcurve})
}
/// Standard object attributes retain the live TOMO handle independently of
/// the native UUID. Only the handle/owner/units/class digest are metadata.
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EntityIdentity {
    owner:[u8;16], units:u32, class_sha256:[u8;32], entity:String,
}
impl EntityIdentity {
    pub(super) fn encode(entity:&str,owner:[u8;16],units:u32,class:&[u8])->R<String>{
        if !label(entity){return Err(fail())}
        serde_json::to_string(&Self{owner,units,class_sha256:Sha256::digest(class).into(),entity:entity.into()}).map_err(|_|fail())
    }
    pub(super) fn restore(value:&str,owner:[u8;16],units:u32,class:&[u8])->R<String>{
        let h:Self=serde_json::from_str(value).map_err(|_|fail())?;
        if !label(&h.entity)||h.owner!=owner||h.units!=units||h.class_sha256!=<[u8;32]>::from(Sha256::digest(class)){return Err(fail())}
        Ok(h.entity)
    }
}
impl Identity{
    pub(super) fn bound(value:&str,owner:[u8;16],units:u32,class:&[u8])->R<()>{
        let h:Self=serde_json::from_str(value).map_err(|_|fail())?;h.check()?;
        if h.owner!=owner||h.units!=units||h.class_sha256!=<[u8;32]>::from(Sha256::digest(class)){return Err(fail())}
        Ok(())
    }

    pub(super) fn new(b:&BrepBodyV2,owner:[u8;16],units:u32,class:&[u8])->R<Self>{
        if !bounded_body(b){return Err(fail())}
        // Curved or rotated records are actual world-space geometry. The
        // identity metadata remaps labels, not a private geometric checkpoint.
        // Non-metre native files may introduce a sub-nanometre conversion
        // rounding term; retain the genuine world-space geometry rather than
        // invert that term through the source local placement.
        let t=if world_bake_needed(b)||units!=4{Vec3::zero()}else{b.placement.frame().origin};
        macro_rules! ids {($k:ident)=>{b.$k.iter().map(|r|r.id.0.clone()).collect()}}
        let shell_face_order=if b.shells.iter().flat_map(|shell|shell.faces.iter()).ne(b.faces.iter().map(|face|&face.id)){
            let index:BTreeMap<_,_>=b.faces.iter().enumerate().map(|(i,f)|(&f.id,i)).collect();
            Some(b.shells.iter().map(|shell|shell.faces.iter().map(|face|index.get(face).copied().ok_or_else(fail)).collect::<R<Vec<_>>>()).collect::<R<Vec<_>>>()?)
        }else{None};
        let hint=Self{owner,units,class_sha256:Sha256::digest(class).into(),entity:b.id.0.clone(),translation:[t.x,t.y,t.z],
            vertices:ids!(vertices),edges:ids!(edges),coedges:ids!(coedges),loops:ids!(loops),faces:ids!(faces),shells:ids!(shells),shell_face_order};
        hint.check()?;Ok(hint)
    }
    fn check(&self)->R<()> {
        let all=[&self.vertices,&self.edges,&self.coedges,&self.loops,&self.faces,&self.shells];
        if self.owner==[0;16]||!label(&self.entity)||!self.translation.into_iter().all(f64::is_finite)||
            all.iter().map(|v|v.len()).sum::<usize>()>MAX_LABELS||!all.iter().all(|ids|check_label_set(ids)){return Err(fail())}
        if let Some(order)=&self.shell_face_order{
            if order.len()!=self.shells.len()||order.iter().any(Vec::is_empty)
                ||order.iter().map(Vec::len).sum::<usize>()!=self.faces.len()
                ||order.iter().flatten().copied().collect::<BTreeSet<_>>()!= (0..self.faces.len()).collect(){return Err(fail())}
        }
        Ok(())
    }
    pub(super) fn json(&self)->R<String>{
        let s=serde_json::to_string(self).map_err(|_|fail())?;
        if s.len()>MAX_JSON{return Err(fail())}Ok(s)
    }
    pub(super) fn restore(s:&str,owner:[u8;16],units:u32,class:&[u8],b:&mut BrepBodyV2)->R<String>{
        if s.len()>MAX_JSON||!bounded_body(b){return Err(fail())}
        let h:Self=serde_json::from_str(s).map_err(|_|fail())?;h.check()?;
        let digest:[u8;32]=Sha256::digest(class).into();
        if h.owner!=owner||h.units!=units||h.class_sha256!=digest||b.placement.frame()!=Plane::xy(){return Err(fail())}
        // The class already passed the strict native geometry decoder. Its row
        // order is the writer's actual slot order; never infer a label by shape.
        macro_rules! map {($k:ident,$t:ident)=>{{
            if b.$k.len()!=h.$k.len(){return Err(fail())}
            b.$k.iter().zip(&h.$k).map(|(r,id)|(r.id.clone(),$t(id.clone()))).collect::<BTreeMap<_,_>>()
        }}}
        let vs=map!(vertices,VertexId);let es=map!(edges,EdgeId);let cs=map!(coedges,CoedgeId);
        let ls=map!(loops,LoopId);let fs=map!(faces,FaceId);let ss=map!(shells,ShellId);
        macro_rules! bind {($v:expr,$m:ident)=>{{$v=$m.get(&$v).cloned().ok_or_else(fail)?;}}}
        for v in &mut b.vertices{bind!(v.id,vs);}
        for e in &mut b.edges{bind!(e.id,es);bind!(e.start,vs);bind!(e.end,vs);}
        for c in &mut b.coedges{bind!(c.id,cs);bind!(c.edge,es);if let Some(t)=&mut c.twin{bind!(*t,cs);}}
        for l in &mut b.loops{bind!(l.id,ls);for t in &mut l.coedges{bind!(*t,cs);}}
        for f in &mut b.faces{bind!(f.id,fs);if let Some(i)=&mut f.outer_loop{bind!(*i,ls);}for i in &mut f.inner_loops{bind!(*i,ls);}}
        for sh in &mut b.shells{bind!(sh.id,ss);for f in &mut sh.faces{bind!(*f,fs);}}
        if let Some(order)=&h.shell_face_order{
            // Only restore order, never change native shell membership.
            for (shell,indices) in b.shells.iter_mut().zip(order){
                let ordered=indices.iter().map(|&i|FaceId(h.faces[i].clone())).collect::<Vec<_>>();
                if shell.faces.iter().collect::<BTreeSet<_>>()!=ordered.iter().collect::<BTreeSet<_>>(){return Err(fail())}
                shell.faces=ordered;
            }
        }
        let [x,y,z]=h.translation;
        if Vec3::new(x,y,z)!=Vec3::zero(){translate(b,Vec3::new(-x,-y,-z))?;}
        b.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(x,y,z),..Plane::xy()})?;
        b.id=BodyId(h.entity.clone());validate::validate(b,1e-9)?;Ok(h.entity)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::brep::v2::{command::KernelCommandV2,primitives::create_box};
    use serde_json::json;
    const OBJ:&str="3fcd3344-5ca3-4858-b891-75327a13550b";
    const LAYER:&str="bf605d11-f64c-4809-82a3-00c10fb876d1";
    fn box_body()->BrepBodyV2{
        create_box(BodyId("body_64283ce8".into()),RigidPlacement::try_from(
            Plane{origin:Vec3::new(-2.,-1.5,-0.125),..Plane::xy()}
        ).unwrap(),4.,3.,0.25).unwrap()
    }
    fn seeded(attach:bool)->KernelSessionV2{
        seeded_body(box_body(),attach)
    }
    fn seeded_body(shape:BrepBodyV2,attach:bool)->KernelSessionV2{
        let mut s=KernelSessionV2::new("authored-mapping").unwrap();
        let entity_id=shape.id.0.clone();
        s.import_entities_atomic_at(0,vec![KernelEntityV2::Body{body:shape}]).unwrap();
        let mut edit=|v|{let cmd:KernelCommandV2=serde_json::from_value(json!({"type":"document_edit","edit":v})).unwrap();
            s.execute(cmd).unwrap();};
        edit(json!({"kind":"initialize","edit":{"id":LAYER,"name":"QA-Slab-L02","parent":null,"material":null,
            "color":[214,128,64,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.0,"visible":true,"locked":false,"expanded":true}}));
        if attach{edit(json!({"kind":"attach","edit":[{"id":OBJ,"name":"","owner":{"kind":"model"},"mode":"normal",
            "layer":LAYER,"material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":entity_id}}]}));}
        s
    }
    fn pack5_natural_sheet(id:&str,degree:usize,warped:bool)->BrepBodyV2{
        let n=degree+1;let mut knots=vec![0.;n];knots.extend(vec![1.;n]);
        let controls=(0..n).flat_map(|u|(0..n).map(move |v|{
            let (x,y)=(u as f64*0.5,v as f64*0.75);
            let z=if warped{0.125*x*y+0.0625*x*x}else{0.};
            crate::ControlPoint::unweighted(Vec3::new(x,y,z))
        })).collect();
        let surface=crate::NurbsSurface::new(degree,degree,knots.clone(),knots,n,n,controls).unwrap();
        crate::brep::v2::extra_surface_ops::build_exact_nurbs_sheet_body(BodyId(id.into()),surface,false).unwrap()
    }
    #[test]
    fn pack5_native_natural_sheet_self_3dm_exact_affine_and_bicubic(){
        for (id,degree,warped) in [("sharp-panel",1,false),("warped-panel",1,true),("regular-limit",3,true)]{
            let body=pack5_natural_sheet(id,degree,warped);
            let before=seeded_body(body.clone(),true);let checkpoint=before.export_checkpoint_json().unwrap();
            for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
                let bytes=write_native_3dm_document(&before,version).unwrap();
                let mut cold=KernelSessionV2::new("pack5-cold-sheet").unwrap();
                let (doc,_)=import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
                assert_eq!(doc.objects.len(),1);
                let restored=cold.body(&EntityIdV2(id.into())).unwrap();
                assert_eq!(restored,&body, "{id}");
                assert_eq!(cold.document_graph().unwrap().objects,before.document_graph().unwrap().objects);
                assert_eq!(cold.document_graph().unwrap().layers,before.document_graph().unwrap().layers);
                let crate::brep::v2::Surface3D::NurbsSurface{surface}= &restored.faces[0].surface else{panic!("lost native tensor class")};
                assert_eq!((surface.degree_u,surface.degree_v),(degree,degree));
                assert_eq!(before.export_checkpoint_json().unwrap(),checkpoint);
            }
        }
    }
    #[test]
    fn pack5_authored_block_linked_members_self_3dm() {
        const DEF:&str="1abe26dd-63f6-4e70-8c80-48560dc51988";
        const I1:&str="a0bbcb69-6d8a-4c07-ac22-dd4c9518ce01";
        const I2:&str="a0bbcb69-6d8a-4c07-ac22-dd4c9518ce02";
        const LINE:&str="fcc7013d-5381-47c5-89e8-39835d589e15";
        let mut before=seeded(true);
        before.import_entities_atomic_at(before.revision(),vec![KernelEntityV2::Curve{
            id:EntityIdV2("authored-guide-line".into()),
            curve:Curve3D::Line{start:Vec3::new(0.25,0.5,0.),end:Vec3::new(2.,0.5,0.)}
        }]).unwrap();
        let attach:KernelCommandV2=serde_json::from_value(json!({"type":"document_edit","edit":{"kind":"attach","edit":[
            {"id":LINE,"name":"Guide","owner":{"kind":"model"},"mode":"normal","layer":LAYER,
             "material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"authored-guide-line"}}
        ]}})).unwrap();
        before.execute(attach).unwrap();
        let instance=|id:&str,x:f64|{let m=[[1.,0.,0.,x],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
            json!({"id":id,"name":"Housing equipment","owner":{"kind":"model"},"mode":"normal","definition":DEF,
                "layer":LAYER,"material":null,"material_source":"layer","native_transform":m,"metre_transform":m})};
        let def=json!({"id":DEF,"name":"Kit","description":"","url":"","url_tag":"","units":0,
            "metres_per_unit":1.0,"custom_unit_name":"","members":[OBJ,LINE]});
        let mut execute=|v|{let cmd:KernelCommandV2=serde_json::from_value(json!({"type":"document_edit","edit":{"kind":"block","edit":v}})).unwrap();
            before.execute(cmd).unwrap();};
        execute(json!({"operation":"define_with_initial_instance","definition":def,"model_objects":[OBJ,LINE],"instance":instance(I1,0.)}));
        execute(json!({"operation":"insert","instance":instance(I2,5.)}));
        let graph=before.document_graph().unwrap().clone();
        assert_eq!(graph.instances.len(),2);
        assert_eq!(graph.objects.len(),2);
        assert_eq!(before.entities().count(),0);
        let checkpoint=before.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
            let bytes=write_native_3dm_document(&before,version).unwrap();
            let mut cold=KernelSessionV2::new("pack5-cold-block").unwrap();
            import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
            assert_eq!(cold.entities().count(),0);
            let mut restored=cold.document_graph().unwrap().clone();
            // The writer emits a standard empty History table; the reader
            // records its 12-byte framing in the transport inventory. No
            // opaque source data or actual geometry may be omitted.
            assert_eq!(restored.source_omissions.iter().map(|o|(o.type_code,o.byte_length)).collect::<Vec<_>>(),
                vec![(0x10000026,12)]);
            restored.source_omissions.clear();
            assert_eq!(restored,graph);
            assert_eq!(before.export_checkpoint_json().unwrap(),checkpoint);
        }
    }
    #[test]
    fn pack5_natural_sheet_marker_alone_does_not_certify_bad_edge(){
        let mut bad_sheet=pack5_natural_sheet("bad-rim",3,true);
        let crate::brep::v2::Curve3D::NurbsCurve{curve}= &mut bad_sheet.edges[0].curve else{panic!()};
        curve.control_points[1].pos.z+=0.1;
        // The old interactive marker is intentionally lightweight. The new
        // exchange proof must independently refuse an inconsistent rim.
        let before=seeded_body(bad_sheet,true);let checkpoint=before.export_checkpoint_json().unwrap();
        assert!(write_native_3dm_document(&before,Native3dmWriteVersion::V8).is_err());
        assert_eq!(before.export_checkpoint_json().unwrap(),checkpoint);
    }

    #[test]
    fn native_authored_id_attached_world_box_cold_v7_v8(){
        let before=seeded(true);let frozen=before.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
            let bytes=write_native_3dm_document(&before,version).unwrap();
            let mut cold=KernelSessionV2::new("cold-identity").unwrap();
            let (file,_)=import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
            assert_eq!(file.objects.len(),1);
            assert_eq!(document_mapping::document_id(file.objects[0].id).0,OBJ);
            assert_eq!(cold.entity(&EntityIdV2("body_64283ce8".into())),before.entity(&EntityIdV2("body_64283ce8".into())));
            assert_eq!(cold.document_graph().unwrap().objects,before.document_graph().unwrap().objects);
            assert_eq!(cold.document_graph().unwrap().layers,before.document_graph().unwrap().layers);
        }
        assert_eq!(before.export_checkpoint_json().unwrap(),frozen);
    }
    #[test]
    fn industrial_architectural_scene_cold_native_roundtrip_v7_v8() {
        use crate::brep::v2::{command::KernelEntityV2,primitives::{create_cylinder,create_sphere},
            sweep_extrude::{create_extrude_profile,PlanarProfile,ProfileSegment},measure::measure,session_document::*};
        let pose=|o:Vec3,a:f64|RigidPlacement::try_from(Plane{origin:o,x_axis:Vec3::new(a.cos(),a.sin(),0.),y_axis:Vec3::new(-a.sin(),a.cos(),0.),normal:Vec3::unit_z()}).unwrap();
        let source=seeded_body(create_box(BodyId("decimal-box".into()),pose(Vec3::new(0.15,0.23,0.),0.),2.1,3.,4.).unwrap(),true);
        let polygon=|p:[[f64;2];4]|(0..4).map(|i|ProfileSegment::Line{start:p[i],end:p[(i+1)%4]}).collect::<Vec<_>>();
        let mut wall=create_extrude_profile(BodyId("window-wall".into()),&PlanarProfile{frame:Plane::xy(),outer:polygon([[0.,0.],[6.,0.],[6.,3.],[0.,3.]]),holes:vec![polygon([[1.,1.],[1.,2.],[2.,2.],[2.,1.]])]},Vec3::new(0.,0.,0.25),1e-9).unwrap();
        wall.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(8.,2.,0.),x_axis:Vec3::unit_x(),y_axis:Vec3::unit_z(),normal:-Vec3::unit_y()}).unwrap();
        let shapes=vec![
            create_box(BodyId("rotated-box".into()),pose(Vec3::new(4.,0.23,0.),std::f64::consts::PI/6.),2.,3.,4.).unwrap(),
            wall,
            create_cylinder(BodyId("column-cylinder".into()),pose(Vec3::new(16.,0.25,0.),0.),2.,3.).unwrap(),
            create_sphere(BodyId("sphere-solid".into()),pose(Vec3::new(24.,0.,3.),0.),2.).unwrap(),
        ];
        let mut entities=source.entities().map(|(_,e)|e.clone()).collect::<Vec<_>>();
        entities.extend(shapes.into_iter().map(|body|KernelEntityV2::Body{body}));
        entities.push(KernelEntityV2::Curve{id:EntityIdV2("arbitrary-live-spline".into()),curve:Curve3D::NurbsCurve{curve:NurbsCurve::from_points(&[Vec3::new(0.,8.,0.),Vec3::new(1.,10.,1.),Vec3::new(4.,9.,3.)],2,false).unwrap()}});
        let mut graph=source.document_graph().unwrap().clone();
        let layer_id=DocumentIdV2("00000000-0000-4000-8000-000000000020".into());
        let mut layer=graph.layers[0].clone();layer.id=layer_id.clone();layer.name="Architectural reference curves".into();graph.layers.push(layer);
        graph.objects.clear();
        for (i,e) in entities.iter().enumerate(){
            graph.objects.push(DocumentObjectV2{id:DocumentIdV2(format!("00000000-0000-4000-8000-{i:012x}",i=i+40)),name:e.id().0,owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
                layer:if i%2==0{graph.layers[0].id.clone()}else{layer_id.clone()},material:None,material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::SessionEntity{id:e.id()}});
        }
        for (unit,factor) in [(2,0.001),(3,0.01),(4,1.),(9,0.3048),(8,0.0254)]{
        let mut graph=graph.clone();graph.unit_system=unit;graph.metres_per_unit=factor;
        let mut s=KernelSessionV2::new("industrial-3dm").unwrap();
        s.import_document_atomic_at(0,graph.clone(),entities.clone()).unwrap();
        let frozen=s.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
            let data=write_native_3dm_document(&s,version).unwrap_or_else(|e|panic!("unit {unit}: {e}"));
            write_fixture(&format!("industrial-3dm-unit-{unit}"),version,&data);
            let mut cold=KernelSessionV2::new("industrial-cold").unwrap();
            let (file,_)=import_native_3dm_document_at(&data,&mut cold,0).unwrap();
            assert_eq!(file.objects.len(),6);
            assert_eq!(file.unit_system,unit);
            assert_eq!(cold.document_graph().unwrap().metres_per_unit,factor);
            assert_eq!(cold.document_graph().unwrap().objects,graph.objects);
            assert_eq!(cold.document_graph().unwrap().layers,graph.layers);
            for entity in &entities{
                let after=cold.entity(&entity.id()).unwrap();
                match (entity,after){
                    (KernelEntityV2::Body{body:a},KernelEntityV2::Body{body:b})=>{
                        validate::validate(b,1e-9).unwrap();
                        let (a,b)=(measure(a).unwrap(),measure(b).unwrap());
                        assert!((a.volume-b.volume).abs()<1e-8&&a.bounds.min.distance(b.bounds.min)<1e-8&&a.bounds.max.distance(b.bounds.max)<1e-8);
                    },
                    (KernelEntityV2::Curve{curve:a,..},KernelEntityV2::Curve{curve:b,..})=>assert!(curves_near(a,b)),
                    (a,b)=>assert_eq!(a,b),
                }
            }
        }
        assert_eq!(s.export_checkpoint_json().unwrap(),frozen);
        }
    }

    #[test]
    fn native_ui_boolean_window_wall_preserves_shell_traversal_order(){
        use crate::brep::v2::measure::measure;
        let mut s=KernelSessionV2::new("b3-boolean-window-wall").unwrap();
        let layer="00000000-0000-0000-0000-000000000002";
        let mut execute=|command:serde_json::Value|s.execute(serde_json::from_value::<KernelCommandV2>(command).unwrap()).unwrap();
        execute(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{"id":layer,"name":"Facade","parent":null,"material":null,"color":[45,120,180,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true}}}));
        let stock=|id:&str,uuid:&str,x:f64,y:f64,z:f64,width:f64,depth:f64,height:f64|
            json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{"object_id":uuid,"layer":layer,"geometry":{"type":"box","id":id,"placement":{"origin":{"x":x,"y":y,"z":z},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}},"width":width,"depth":depth,"height":height}}}});
        execute(stock("wall-opening","00000000-0000-0000-0000-00000000000c",8.,0.,0.,4.,0.5,3.));
        execute(stock("window-cutter","00000000-0000-0000-0000-00000000000d",9.,-0.5,1.,1.,1.5,1.));
        execute(json!({"type":"boolean_sets","operation":"difference","targets":["wall-opening"],"tools":["window-cutter"]}));
        let id=EntityIdV2("wall-opening".into());
        assert!(s.entity(&EntityIdV2("window-cutter".into())).is_none());
        let source=s.entity(&id).unwrap().body().unwrap();
        assert_ne!(source.shells[0].faces,source.faces.iter().map(|f|f.id.clone()).collect::<Vec<_>>());
        assert_eq!(source.faces.iter().filter(|f|!f.inner_loops.is_empty()).count(),2);
        assert!((measure(source).unwrap().volume-5.5).abs()<1e-9);
        let before=s.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8] {
            let bytes=write_native_3dm_document(&s,version).unwrap();
            write_fixture("ui-boolean-window-wall",version,&bytes);
            let mut cold=KernelSessionV2::new("b3-boolean-window-cold").unwrap();
            import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
            let after=cold.entity(&id).unwrap().body().unwrap();
            validate::validate(after,1e-9).unwrap();
            assert_eq!(after.shells,source.shells);
            assert_eq!(after.faces.iter().map(|f|&f.id).collect::<Vec<_>>(),source.faces.iter().map(|f|&f.id).collect::<Vec<_>>());
            assert_eq!(after.edges.iter().map(|e|&e.id).collect::<Vec<_>>(),source.edges.iter().map(|e|&e.id).collect::<Vec<_>>());
            assert!((measure(after).unwrap().volume-5.5).abs()<1e-9);
            assert_eq!(cold.document_graph().unwrap().objects,s.document_graph().unwrap().objects);
        }
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
    }

    // Opt-in generic fixtures for a separate OpenNURBS reader. Ordinary tests
    // never write output files or require this path.
    fn write_fixture(name:&str,version:Native3dmWriteVersion,bytes:&[u8]){
        if let Some(path)=std::env::var_os("TOMO_PACKAGE_A_3DM_FIXTURES"){
            let dir=std::path::PathBuf::from(path);
            assert!(dir.is_absolute() && dir.is_dir());
            let v=match version{Native3dmWriteVersion::V7=>"v7",Native3dmWriteVersion::V8=>"v8"};
            std::fs::write(dir.join(format!("{name}-{v}.3dm")),bytes).unwrap();
        }
    }
    #[test]
    fn native_rounded_box_actual_arc_surface_and_ids_cold_v7_v8(){
        use crate::brep::v2::{fillet::edge_fillet::fillet_edge,measure::measure};
        let xy=Plane::xy();
        for (origin,angle,radius) in [(Vec3::zero(),0.0_f64,0.5),(Vec3::new(0.15,0.23,0.),std::f64::consts::PI/6.,0.2)] {
            let mut stock=create_box(BodyId("body_64283ce8".into()),RigidPlacement::try_from(xy).unwrap(),4.,3.,2.).unwrap();
            let edge=stock.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.x==0.&&start.y==0.&&end.x==0.&&end.y==0.)).unwrap().id.clone();
            // Native fillet is computed on the exact local shape, then authored
            // placement puts it on the architectural decimal/rotated location.
            stock=fillet_edge(&stock,&edge,radius,FaceId("rounded_face".into()),1e-9).unwrap().body;
            stock.placement=RigidPlacement::try_from(Plane{
                origin,x_axis:Vec3::new(angle.cos(),angle.sin(),0.),
                y_axis:Vec3::new(-angle.sin(),angle.cos(),0.),..xy
            }).unwrap();
            // A different but still valid closed solid cannot satisfy the
            // authored world-space comparison merely because its IDs match.
            let mut displaced=to_world(&stock).unwrap();
            displaced.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(1e-5,0.,0.),..xy}).unwrap();
            assert!(!verified_world_baked_equivalent(&stock,&to_world(&displaced).unwrap()));
            let expected=24.-2.*radius*radius*(1.-std::f64::consts::FRAC_PI_4);
            assert!((measure(&stock).unwrap().volume-expected).abs()<1e-9);
            let before=seeded_body(stock.clone(),true);
            let frozen=before.export_checkpoint_json().unwrap();
            for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
                let bytes=write_native_3dm_document(&before,version).unwrap();
                write_fixture(if angle==0. {"rail"} else {"rail-rotated-decimal"},version,&bytes);
                let mut cold=KernelSessionV2::new("cold-rounded").unwrap();
                let (file,_)=import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
                assert_eq!(file.objects.len(),1);
                assert_eq!(document_mapping::document_id(file.objects[0].id).0,OBJ);
                let Some(KernelEntityV2::Body{body})=cold.entity(&EntityIdV2("body_64283ce8".into())) else {panic!("native rounded body not restored");};
                validate::validate(body,1e-9).unwrap();
                assert!((measure(body).unwrap().volume-expected).abs()<1e-9);
                assert_eq!(body.edges.iter().filter(|e|matches!(e.curve,Curve3D::Arc{..})).count(),2);
                assert_eq!(body.faces.iter().filter(|f|matches!(f.surface,Surface3D::ExtrudedSurface{..})).count(),1);
                assert_eq!(body.vertices.iter().map(|v|&v.id).collect::<Vec<_>>(),stock.vertices.iter().map(|v|&v.id).collect::<Vec<_>>());
                assert_eq!(body.edges.iter().map(|e|&e.id).collect::<Vec<_>>(),stock.edges.iter().map(|e|&e.id).collect::<Vec<_>>());
                assert_eq!(body.faces.iter().map(|f|&f.id).collect::<Vec<_>>(),stock.faces.iter().map(|f|&f.id).collect::<Vec<_>>());
                assert_eq!(cold.document_graph().unwrap().objects,before.document_graph().unwrap().objects);
                assert_eq!(cold.document_graph().unwrap().layers,before.document_graph().unwrap().layers);
                let placed=to_world(&stock).unwrap();
                for (a,b) in placed.vertices.iter().zip(&body.vertices){assert!(a.position.distance(b.position)<1e-9);}
            }
            assert_eq!(before.export_checkpoint_json().unwrap(),frozen);
        }
    }
    #[test]
    fn native_rational_top_rim_actual_curves_and_graph_cold_v7_v8(){
        use crate::brep::v2::{fillet::edge_fillet::fillet_edges,measure::measure};
        let stock=create_box(BodyId("body_64283ce8".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),4.,3.,2.).unwrap();
        let radius=0.2;
        let members=stock.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start.z==2.&&end.z==2.))
            .enumerate().map(|(i,e)|(e.id.clone(),radius,FaceId(format!("rim-{i}")))).collect::<Vec<_>>();
        let rounded=fillet_edges(&stock,&members,1e-9).unwrap().body;
        let p=std::f64::consts::PI;
        let expected=24.-14.*radius*radius*(1.-p/4.)+4.*radius.powi(3)*(5./3.-p/2.);
        assert!((measure(&rounded).unwrap().volume-expected).abs()<1e-9);
        let before=seeded_body(rounded.clone(),true);
        let frozen=before.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
            let bytes=write_native_3dm_document(&before,version).unwrap();
            write_fixture("rim",version,&bytes);
            let mut cold=KernelSessionV2::new("cold-rational-rim").unwrap();
            import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
            let Some(KernelEntityV2::Body{body})=cold.entity(&EntityIdV2("body_64283ce8".into())) else {panic!("native rational body not restored");};
            validate::validate(body,1e-9).unwrap();
            assert!((measure(body).unwrap().volume-expected).abs()<1e-9);
            assert_eq!(body.edges.iter().filter(|e|matches!(e.curve,Curve3D::NurbsCurve{..})).count(),4);
            assert_eq!(body.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface} if (surface.degree_u,surface.degree_v)==(2,1))).count(),4);
            assert_eq!(body.vertices.iter().map(|v|&v.id).collect::<Vec<_>>(),rounded.vertices.iter().map(|v|&v.id).collect::<Vec<_>>());
            assert_eq!(body.edges.iter().map(|e|&e.id).collect::<Vec<_>>(),rounded.edges.iter().map(|e|&e.id).collect::<Vec<_>>());
            assert_eq!(body.faces.iter().map(|f|&f.id).collect::<Vec<_>>(),rounded.faces.iter().map(|f|&f.id).collect::<Vec<_>>());
            assert_eq!(cold.document_graph().unwrap().objects,before.document_graph().unwrap().objects);
            assert_eq!(cold.document_graph().unwrap().layers,before.document_graph().unwrap().layers);
        }
        assert_eq!(before.export_checkpoint_json().unwrap(),frozen);
    }
    #[test]
    fn native_chamfered_decimal_box_cold_v7_v8(){
        use crate::brep::v2::{fillet::edge_chamfer::chamfer_edge,measure::measure};
        let mut stock=create_box(BodyId("body_64283ce8".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),4.,3.,2.).unwrap();
        let edge=stock.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.x==0.&&start.y==0.&&end.x==0.&&end.y==0.)).unwrap().id.clone();
        stock=chamfer_edge(&stock,&edge,0.2,FaceId("bevel".into()),1e-9).unwrap().body;
        stock.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(0.15,0.23,0.),..Plane::xy()}).unwrap();
        let expected=24.-0.2*0.2;
        assert!((measure(&stock).unwrap().volume-expected).abs()<1e-9);
        let before=seeded_body(stock.clone(),true);
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8] {
            let bytes=write_native_3dm_document(&before,version).unwrap();
            write_fixture("chamfer-decimal",version,&bytes);
            let mut cold=KernelSessionV2::new("cold-bevel").unwrap();
            import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
            let Some(KernelEntityV2::Body{body})=cold.entity(&EntityIdV2("body_64283ce8".into())) else {panic!("native chamfer not restored");};
            validate::validate(body,1e-9).unwrap();
            assert!((measure(body).unwrap().volume-expected).abs()<1e-9);
            assert_eq!(body.faces.iter().map(|f|&f.id).collect::<Vec<_>>(),stock.faces.iter().map(|f|&f.id).collect::<Vec<_>>());
            assert_eq!(cold.document_graph().unwrap().objects,before.document_graph().unwrap().objects);
        }
    }
    #[test]
    fn imported_standard_native_body_can_be_edited_and_exported_again_with_real_topology_ids(){
        use crate::brep::v2::measure::measure;
        // Build one actual canonical ON_Brep first, so its entity handle comes
        // from the archive UUID, not TOMO authored-identity metadata.
        let box0=create_box(BodyId("initial-template".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),4.,3.,2.).unwrap();
        let encoded=super::super::write_geometry::encode_geometry(&Native3dmGeometry::Body(box0),4).unwrap();
        let raw=encoded.class_record.into_bytes();
        let mut reader=Read(&raw);let (_,data)=class(reader.expect(CLASS).unwrap()).unwrap();reader.done().unwrap();
        let archive=super::super::write_document::uuid(&crate::brep::v2::session::session_document::DocumentIdV2(OBJ.into())).unwrap();
        let (canonical,_)=super::super::brep_import::body(data,archive,4).unwrap();
        assert!(!requires_root_identity(&canonical,archive));
        let mut ordinary_placed=canonical.clone();
        ordinary_placed.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(1e7,2.,3.),..Plane::xy()}).unwrap();
        assert!(!requires_root_identity(&ordinary_placed,archive));
        let id=EntityIdV2(canonical.id.0.clone());
        let authored=seeded_body(canonical,true);
        let original=write_native_3dm_document(&authored,Native3dmWriteVersion::V8).unwrap();
        assert!(read_native_3dm(&original).unwrap().objects[0].restored_entity.is_none());
        for (kind,dimension,expected) in [
            ("fillet_edges","radius",24.-2.*0.2*0.2*(1.-std::f64::consts::FRAC_PI_4)),
            ("chamfer_edges","distance",24.-0.2*0.2),
        ] {
            let mut opened=KernelSessionV2::new("imported-stock").unwrap();
            import_native_3dm_document_at(&original,&mut opened,0).unwrap();
            let before=opened.body(&id).unwrap();
            let edge=before.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.x==0.&&start.y==0.&&end.x==0.&&end.y==0.)).unwrap().id.clone();
            let mut member=json!({"target":{"body":id.0.clone(),"edge":edge.0.clone()},"new_face":"m3-imported-feature"});
            member[dimension]=json!(0.2);
            let edit:KernelCommandV2=serde_json::from_value(json!({"type":kind,"members":[member]})).unwrap();
            opened.execute(edit).unwrap();
            let edited=opened.body(&id).unwrap();
            assert!(requires_root_identity(edited,archive));
            assert!(edited.edges.iter().all(|e|e.id!=edge));
            assert!((measure(edited).unwrap().volume-expected).abs()<1e-9);
            let frozen=opened.export_checkpoint_json().unwrap();
            for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8] {
                let bytes=write_native_3dm_document(&opened,version).unwrap();
                write_fixture(if kind=="fillet_edges"{"imported-fillet"}else{"imported-chamfer"},version,&bytes);
                let mut cold=KernelSessionV2::new("edited-import-cold").unwrap();
                let (file,_)=import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
                assert_eq!(file.objects[0].restored_entity.as_deref(),Some(id.0.as_str()));
                let actual=cold.body(&id).unwrap();
                validate::validate(actual,1e-9).unwrap();
                assert!((measure(actual).unwrap().volume-expected).abs()<1e-9);
                assert_eq!(actual.faces.iter().map(|f|&f.id).collect::<Vec<_>>(),edited.faces.iter().map(|f|&f.id).collect::<Vec<_>>());
                assert_eq!(actual.edges.iter().map(|e|&e.id).collect::<Vec<_>>(),edited.edges.iter().map(|e|&e.id).collect::<Vec<_>>());
                assert_eq!(actual.vertices.iter().map(|v|&v.id).collect::<Vec<_>>(),edited.vertices.iter().map(|v|&v.id).collect::<Vec<_>>());
                assert_eq!(cold.document_graph().unwrap().objects,opened.document_graph().unwrap().objects);
                assert_eq!(cold.document_graph().unwrap().layers,opened.document_graph().unwrap().layers);
            }
            assert_eq!(opened.export_checkpoint_json().unwrap(),frozen);
        }
    }
    #[test]
    fn native_authored_id_unattached_no_fabricated_row(){
        let s=seeded(false);let saved=s.export_checkpoint_json().unwrap();
        assert!(write_native_3dm_document(&s,Native3dmWriteVersion::V8).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(),saved);
    }
    #[test]
    fn native_authored_id_rejects_wrong_owner_geometry_units_duplicate_ids_and_extra_coordinates(){
        let b=box_body();let owner=[1;16];let cls=b"actual-class-bytes";
        let good=Identity::new(&b,owner,4,cls).unwrap().json().unwrap();
        for (o,u,c) in [([2;16],4,&cls[..]),(owner,2,&cls[..]),(owner,4,&b"different"[..])]{
            assert!(Identity::restore(&good,o,u,c,&mut to_world(&b).unwrap()).is_err());
        }
        let mut v:serde_json::Value=serde_json::from_str(&good).unwrap();v["edges"][0]=v["edges"][1].clone();
        assert!(Identity::restore(&v.to_string(),owner,4,cls,&mut to_world(&b).unwrap()).is_err());
        let mut v:serde_json::Value=serde_json::from_str(&good).unwrap();v["replacement_vertices"]=json!([]);
        assert!(Identity::restore(&v.to_string(),owner,4,cls,&mut to_world(&b).unwrap()).is_err());
    }
}
