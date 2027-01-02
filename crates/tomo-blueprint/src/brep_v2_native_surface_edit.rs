//! Native surface editing. No display vertices or mesh topology enter these operations.
use super::*;
use tomo_nurbs::brep::v2::{
    boolean::mixed_trim::split_nurbs_plane_bodies,
    command::EntityIdV2,
    session::{planar_sheet_extrusion_normal, session_batch_types::{ExtrudeSourceOutputV2, ExtrudeSourceV2}},
    spline_trim, surface_trace, Face, LoopId, Orientation, PCurve2D, ParameterRange, Surface3D,
};
#[path = "brep_v2_curved_thicken.rs"]
mod curved_thicken;

const T:f64=1e-9;
const UNIT:ParameterRange=ParameterRange{min:0.,max:1.};

fn sheet_face<'a>(body:&'a BrepBodyV2,node:&str)->Result<&'a Face>{
    validate::validate(body,T)?;
    match (body.shells.as_slice(),body.faces.as_slice()) {
        ([shell],[face]) if shell.kind==ShellKind::Open=>Ok(face),
        _=>Err(bad(node,"connect a single native open surface; closed solids have their own offset and split commands")),
    }
}
fn ring(body:&BrepBodyV2,id:&LoopId,node:&str)->Result<Vec<ProfileSegment>>{
    let loop_=body.loops.iter().find(|l|&l.id==id).ok_or_else(||bad(node,"source boundary loop is missing"))?;
    loop_.coedges.iter().map(|cid|{
        let c=body.coedges.iter().find(|c|&c.id==cid).ok_or_else(||bad(node,"source boundary coedge is missing"))?;
        Ok(match &c.pcurve {
            PCurve2D::Line{start,end,..}=>ProfileSegment::Line{start:*start,end:*end},
            PCurve2D::Arc{center,radius,angles,reversed}=>ProfileSegment::Arc{center:*center,radius:*radius,start_angle:if *reversed{angles.max}else{angles.min},sweep_angle:if *reversed{angles.min-angles.max}else{angles.max-angles.min}},
            _=>return Err(bad(node,"native planar trim requires line or arc boundary masters")),
        })
    }).collect()
}
fn source_chart(body:&BrepBodyV2,frame:Plane)->Result<RigidPlacement>{
    Ok(RigidPlacement::try_from(Plane{
        origin:body.placement.world_point(frame.origin).map_err(BrepV2Error::from)?,
        x_axis:body.placement.world_vector(frame.x_axis).map_err(BrepV2Error::from)?,
        y_axis:body.placement.world_vector(frame.y_axis).map_err(BrepV2Error::from)?,
        normal:body.placement.world_vector(frame.normal).map_err(BrepV2Error::from)?,
    }).map_err(BrepV2Error::from)?)
}
fn certified_holes(outer:&[ProfileSegment],holes:Vec<Vec<ProfileSegment>>)->std::result::Result<(),BrepV2Error>{
    sweep_extrude::validate_profile_rings(&PlanarProfile{frame:Plane::xy(),outer:outer.to_vec(),holes},T)
}
fn close(a:[f64;2],b:[f64;2])->bool{(a[0]-b[0]).hypot(a[1]-b[1])<=T}
fn reversed(segment:ProfileSegment)->ProfileSegment{match segment{
    ProfileSegment::Line{start,end}=>ProfileSegment::Line{start:end,end:start},
    ProfileSegment::Arc{center,radius,start_angle,sweep_angle}=>ProfileSegment::Arc{center,radius,start_angle:start_angle+sweep_angle,sweep_angle:-sweep_angle},
}}
fn same_ring(a:&[ProfileSegment],b:&[ProfileSegment])->bool{
    // Complete circles may have one or several exact arc uses.
    let full_circle=|ring:&[ProfileSegment]|->Option<([f64;2],f64)>{
        let ProfileSegment::Arc{center,radius,..}=*ring.first()? else{return None;};
        let mut sweep=0.;for s in ring {
            let ProfileSegment::Arc{center:c,radius:r,sweep_angle,..}=*s else{return None;};
            if !close(c,center)||(r-radius).abs()>T{return None;} sweep+=sweep_angle;
        }
        ((sweep.abs()-std::f64::consts::TAU).abs()*radius<=T).then_some((center,radius))
    };
    if let (Some((p,r)),Some((q,s)))=(full_circle(a),full_circle(b)){return close(p,q)&&(r-s).abs()<=T;}
    if a.len()!=b.len(){return false;}
    let compare=|x:&ProfileSegment,y:&ProfileSegment|match (*x,*y){
        (ProfileSegment::Line{start:a,end:b},ProfileSegment::Line{start:c,end:d})=>close(a,c)&&close(b,d),
        _=>x==y,
    };
    (0..b.len()).any(|offset|a.iter().enumerate().all(|(i,s)|compare(s,&b[(offset+i)%b.len()])))||
        (0..b.len()).any(|offset|a.iter().enumerate().all(|(i,s)|compare(s,&reversed(b[(offset+b.len()-i)%b.len()]))))
}
fn planar_trim(source:&BrepBodyV2,face:&Face,frame:Plane,uv:bool,outer:Option<Curve3D>,holes:Vec<Curve3D>,id:BodyId,node:&str)->Result<BrepBodyV2>{
    let chart=if uv{RigidPlacement::try_from(Plane::xy()).map_err(BrepV2Error::from)?}else{source_chart(source,frame)?};
    let stock_outer=ring(source,face.outer_loop.as_ref().ok_or_else(||bad(node,"source surface has no outer trim"))?,node)?;
    let stock_holes=face.inner_loops.iter().map(|l|ring(source,l,node)).collect::<Result<Vec<_>>>()?;
    let requested=outer.as_ref().map(|c|annulus::ring_in_plane(c,&chart,node,T)).transpose()?;
    let same=requested.as_ref().is_none_or(|r|same_ring(&stock_outer,r));
    let outer=if same{stock_outer.clone()}else{
        let candidate=requested.ok_or_else(||bad(node,"missing outer trim"))?;
        certified_holes(&stock_outer,vec![candidate.clone()]).map_err(|e|bad(node,format!("outer trim must stay within the source face: {e}")))?;
        candidate
    };
    let mut owned_holes=Vec::new();
    for hole in stock_holes{
        if same||certified_holes(&outer,vec![hole.clone()]).is_ok(){owned_holes.push(hole);continue;}
        // A source hole outside the retained rim must be disjoint from it.
        certified_holes(&stock_outer,vec![outer.clone(),hole]).map_err(|e|bad(node,format!("trim intersects an existing source hole: {e}")))?;
    }
    for curve in holes{
        let new=annulus::ring_in_plane(&curve,&chart,node,T)?;
        if !owned_holes.iter().any(|old|same_ring(old,&new)){owned_holes.push(new);}
    }
    let profile=PlanarProfile{frame,outer,holes:owned_holes};
    let mut body=sweep_extrude::create_planar_srf(id,&profile,T)?;
    body.placement=source.placement;
    body.faces[0].orientation=face.orientation;
    validate::validate(&body,T)?;
    Ok(body)
}
fn chart_ring(curve:&Curve3D,node:&str)->Result<Vec<ProfileSegment>>{
    annulus::ring_in_plane(curve,&RigidPlacement::try_from(Plane::xy()).map_err(BrepV2Error::from)?,node,T)
}
fn chart_orientation(mut ring:Vec<ProfileSegment>,outer:bool)->Vec<ProfileSegment>{
    let area=ring.iter().map(|s|match *s{
        ProfileSegment::Line{start,end}=>start[0]*end[1]-start[1]*end[0],
        ProfileSegment::Arc{radius,sweep_angle,..}=>radius*radius*sweep_angle,
    }).sum::<f64>();
    if (area>0.)!=outer {ring.reverse();for s in &mut ring{*s=reversed(*s);}}
    ring
}
fn chart_pcurve(s:ProfileSegment)->PCurve2D{match s{
    ProfileSegment::Line{start,end}=>PCurve2D::Line{start,end,domain:UNIT},
    ProfileSegment::Arc{center,radius,start_angle,sweep_angle}=>{
        let end=start_angle+sweep_angle;
        PCurve2D::Arc{center,radius,angles:ParameterRange{min:start_angle.min(end),max:start_angle.max(end)},reversed:sweep_angle<0.}
    }
}}
fn chart_trim(source:&BrepBodyV2,face:&Face,outer:Option<Curve3D>,holes:Vec<Curve3D>,node:&str)->Result<BrepBodyV2>{
    let Surface3D::NurbsSurface{surface}=&face.surface else{return Err(bad(node,"UV mode requires a native planar or NURBS face"));};
    let (u,v)=(surface.domain_u(),surface.domain_v());
    let rect=[[u.0,v.0],[u.1,v.0],[u.1,v.1],[u.0,v.1]];
    let boundary=match outer{Some(c)=>chart_ring(&c,node)?,None=>(0..4).map(|i|ProfileSegment::Line{start:rect[i],end:rect[(i+1)%4]}).collect()};
    let mut rings=vec![chart_orientation(boundary,true)];
    for hole in holes{rings.push(chart_orientation(chart_ring(&hole,node)?,false));}
    if rings.iter().flatten().all(|s|matches!(s,ProfileSegment::Line{..})){
        let pts=rings.iter().map(|ring|ring.iter().filter_map(|s|match s{ProfileSegment::Line{start,..}=>Some(*start),_=>None}).collect()).collect::<Vec<_>>();
        // A weighted spline with straight UV rims is covered by its own
        // native certificate when the polynomial trace certificate fails.
        if let Ok(body)=surface_trace::trimmed_sheet(source,&pts,T){return Ok(body);}
    }
    let curves=rings.into_iter().map(|ring|ring.into_iter().map(chart_pcurve).collect()).collect::<Vec<_>>();
    Ok(spline_trim::spline_trimmed_sheet(source,&curves,T)?)
}
fn thicken(source:BrepBodyV2,distance:f64,id:BodyId,node:&str)->Result<BrepBodyV2>{
    let face=sheet_face(&source,node)?;
    if distance==0. {let mut source=source;source.id=id;return Ok(source);}
    let Some(normal)=planar_sheet_extrusion_normal(&source) else {
        return Ok(curved_thicken::thicken_finite_cylinder(&source,id,distance)?);
    };
    let normal=if face.orientation==Orientation::Reversed{-normal}else{normal};
    let source_id=source.id.clone();let output=EntityIdV2(if source_id.0=="blueprint:thickened"{"blueprint:thickened:next".into()}else{"blueprint:thickened".into()});
    let mut session=KernelSessionV2::new("blueprint:surface-thickness")?;
    session.import_bodies_atomic_at(0,vec![source])?;
    session.execute(KernelCommandV2::ExtrudeSourcesBatch{sources:vec![ExtrudeSourceOutputV2{source:ExtrudeSourceV2::Sheet{body:source_id},entity_id:output.clone(),object_id:None}],world_displacement:normal*(-distance),layer:None})?;
    let mut body=session.body(&output)?.clone();body.id=id;validate::validate(&body,T)?;Ok(body)
}
pub(super) fn trim(r:&mut Resolution<'_>,n:&NodeInstance,id:BodyId)->Result<BrepBodyV2>{
    let source=r.operand_body(n,"surface")?;let face=sheet_face(&source,&n.id)?;
    let uv=r.input(n,"uv_space",PinType::Bool)?.as_bool()==Some(true);
    let outer=match native_curve::optional(r,n,"outer_curve","curve")?{Some(cs)=>{
        let [c]=cs.curves.as_slice() else{return Err(bad(&n.id,"outer trim requires a single closed native curve"));};Some(c.clone())},None=>None};
    let holes=native_curve::optional(r,n,"holes","curves")?.map(|cs|cs.curves).unwrap_or_default();
    let distance=r.finite_scalar(n,"thickness")?;
    let mut body=match &face.surface{
        Surface3D::Plane{frame}=>planar_trim(&source,face,*frame,uv,outer,holes,id.clone(),&n.id)?,
        Surface3D::NurbsSurface{..} if uv=>chart_trim(&source,face,outer,holes,&n.id)?,
        _=>return Err(bad(&n.id,"world-space trim currently needs a planar support; use explicit UV-space boundaries on a full native NURBS patch")),
    };body.id=id.clone();thicken(body,distance,id,&n.id)
}
pub(super) fn offset(r:&mut Resolution<'_>,n:&NodeInstance,id:BodyId)->Result<BrepBodyV2>{
    let source=r.operand_body(n,"brep")?;let t=r.finite_scalar(n,"thickness")?;thicken(source,t,id,&n.id)
}
pub(super) fn split_port(r:&mut Resolution<'_>,n:&NodeInstance,port:&str,id:BodyId)->Result<BrepBodyV2>{
    let (i,j)=match port{"patch_low"=>(0,0),"patch_high"=>(0,1),"plane_low"=>(1,0),"plane_high"=>(1,1),_=>return Err(bad(&n.id,"select one of the four native split outputs"))};
    if !r.surface_splits.contains_key(&n.id){
        let patch=r.operand_body(n,"patch")?;let plane=r.operand_body(n,"plane")?;
        let pf=sheet_face(&patch,&n.id)?;let cf=sheet_face(&plane,&n.id)?;
        let ids=[["patch:low","patch:high"],["plane:low","plane:high"]].map(|row|row.map(|slot|BodyId(format!("bp:split:{}:{}:{slot}",n.id.len(),n.id))));
        let result=split_nurbs_plane_bodies(&patch,&pf.id,&plane,&cf.id,ids,T)?.ok_or_else(||bad(&n.id,"the finite plane does not split this native patch"))?;
        r.surface_splits.insert(n.id.clone(),result.sheets);
    }
    let mut body=r.surface_splits[&n.id][i][j].clone();body.id=id;Ok(body)
}
