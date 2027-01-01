//! Fill the actual planar boundary cycles of a native B-Rep. The old
//! single-seed cap contract remains unchanged. This operation never moves
//! a vertex or replaces an edge to make an opening appear planar.
use super::*;
use crate::brep::v2::sweep_extrude::{validate_profile_rings,PlanarProfile,ProfileSegment};
use std::f64::consts::TAU;
type Uv=[f64;2];
const OP:&str="cap_all_planar_openings";

struct Cycle {shell:usize,uses:Vec<usize>,samples:Vec<Vec3>,frame:Plane}
struct Ring {uses:Vec<usize>,trim:Vec<PCurve2D>,segments:Vec<ProfileSegment>,area:f64}
fn err(s:&str)->BrepV2Error{unsupported(OP,s)}
fn unit_plane(points:&[Vec3],t:f64)->R<Plane>{
    let o=*points.first().ok_or_else(||err("missing free boundary points"))?;
    let x=points.iter().map(|p|*p-o).max_by(|a,b|a.length().total_cmp(&b.length())).ok_or_else(||err("missing plane axis"))?;
    let x=unit(x).ok_or_else(||err("free boundary does not span a plane"))?;
    let n=points.iter().map(|p|x.cross(*p-o)).max_by(|a,b|a.length().total_cmp(&b.length())).ok_or_else(||err("missing cap plane"))?;
    if n.length()<=t{return Err(err("free boundary has no nonzero planar area"))}
    let n=unit(n).ok_or_else(||err("free boundary normal is undefined"))?;
    let y=n.cross(x).normalize();
    let fr=Plane{origin:o,x_axis:x,y_axis:y,normal:x.cross(y)};
    RigidPlacement::try_from(fr)?;
    if points.iter().any(|p|!finite(*p)||(*p-o).dot(fr.normal).abs()>t){
        return Err(err("free boundary is not planar; use a surface tool for a nonplanar opening"));
    }
    Ok(fr)
}
fn point(frame:Plane,p:Vec3,t:f64)->R<Uv>{
    let q=p-frame.origin;let uv=[q.dot(frame.x_axis),q.dot(frame.y_axis)];
    if frame.point_at(uv[0],uv[1]).distance(p)>t{return Err(err("free trim does not lie on its cap plane"))}
    Ok(uv)
}
fn samples(e:&Edge)->R<Vec<Vec3>>{
    Ok(match &e.curve{
        Curve3D::Line{start,end}=>vec![start.lerp(*end,e.domain.min),start.lerp(*end,e.domain.max)],
        Curve3D::Arc{frame,radius,..}|Curve3D::Circle{frame,radius}=>{
            RigidPlacement::try_from(*frame)?;
            vec![frame.origin,frame.origin+frame.x_axis* *radius,frame.origin+frame.y_axis* *radius,
                frame.origin-frame.x_axis* *radius,frame.origin-frame.y_axis* *radius]
        }
        Curve3D::NurbsCurve{curve}=>curve.control_points.iter().map(|p|p.pos).collect(),
        _=>return Err(err("the free curve has no native planar trimming certificate")),
    })
}
fn cycles(body:&BrepBodyV2,t:f64,edges:&BTreeMap<&EdgeId,&Edge>)->R<Vec<Cycle>>{
    let by_use:BTreeMap<_,_>=body.coedges.iter().enumerate().map(|(i,c)|(&c.id,i)).collect();
    let by_loop:BTreeMap<_,_>=body.loops.iter().map(|l|(&l.id,l)).collect();
    let by_face:BTreeMap<_,_>=body.faces.iter().map(|f|(&f.id,f)).collect();
    let mut out=Vec::new();
    for (shell_id,shell) in body.shells.iter().enumerate(){
        if shell.kind!=ShellKind::Open{continue}
        let mut outgoing=BTreeMap::new();let mut incoming=BTreeSet::new();
        let mut pending=BTreeSet::new();
        for face in &shell.faces{
            let f=by_face.get(face).ok_or_else(||err("missing face owner"))?;
            for lid in f.outer_loop.iter().chain(&f.inner_loops){
                let ring=by_loop.get(lid).ok_or_else(||err("missing face loop"))?;
                for cid in &ring.coedges{
                    let i=*by_use.get(cid).ok_or_else(||err("missing boundary use"))?;
                    let c=&body.coedges[i];
                    if c.twin.is_some(){continue}
                    let e=edges.get(&c.edge).ok_or_else(||err("missing boundary master"))?;
                    let (a,z)=directed_edge(e,reverse(c.orientation));
                    if outgoing.insert(a,(z,i)).is_some()||!incoming.insert(z)||!pending.insert(i){
                        return Err(err("free boundary branches at a vertex; close the gap before capping"));
                    }
                }
            }
        }
        if pending.is_empty(){return Err(err("open shell has no free boundary cycles"))}
        while let Some(&seed)=pending.iter().next(){
            let c=&body.coedges[seed];let e=edges[&c.edge];
            let (first,_)=directed_edge(e,reverse(c.orientation));
            let mut cursor=first;
            let mut uses=Vec::new();let mut points=Vec::new();
            loop{
                let &(next,i)=outgoing.get(cursor).ok_or_else(||err("free boundary does not close"))?;
                if !pending.remove(&i){return Err(err("free loop overlaps an existing free cycle"))}
                points.extend(samples(edges[&body.coedges[i].edge])?);
                uses.push(i);cursor=next;
                if cursor==first{break}
            }
            // Stable loop start derived from the actual authored coedge IDs.
            let i=(0..uses.len()).min_by_key(|i|&body.coedges[uses[*i]].id).unwrap();
            uses.rotate_left(i);
            let frame=unit_plane(&points,t)?;
            out.push(Cycle{shell:shell_id,uses,samples:points,frame});
        }
    }
    if out.is_empty(){return Err(err("select an open shell with planar boundary holes"))}
    Ok(out)
}
fn projected_ring(body:&BrepBodyV2,edges:&BTreeMap<&EdgeId,&Edge>,cycle:&Cycle,frame:Plane,t:f64)->R<Ring>{
    let mut trim=Vec::new();let mut segments=Vec::new();
    for &i in &cycle.uses{
        let co=&body.coedges[i];let ed=edges[&co.edge];
        let reversed=co.orientation==Orientation::Forward;
        let (s,z)=if reversed{(ed.domain.max,ed.domain.min)}else{(ed.domain.min,ed.domain.max)};
        match &ed.curve{
            Curve3D::Line{start,end}=>{
                let a=point(frame,start.lerp(*end,s),t)?;let b=point(frame,start.lerp(*end,z),t)?;
                trim.push(PCurve2D::Line{start:a,end:b,domain:UNIT});
                segments.push(ProfileSegment::Line{start:a,end:b});
            }
            Curve3D::Arc{frame:fr,radius,..}|Curve3D::Circle{frame:fr,radius}=>{
                let center=point(frame,fr.origin,t)?;
                // Same physical circle: project the exact supporting basis,
                // not a sampled arc or an independently fit circle.
                let p=fr.x_axis;let q=fr.y_axis;
                if p.dot(frame.normal).abs()*radius+q.dot(frame.normal).abs()*radius>t{
                    return Err(err("circular trim is not in the cap plane"));
                }
                let phase=p.dot(frame.y_axis).atan2(p.dot(frame.x_axis));
                let sign=if fr.normal.dot(frame.normal)>0.{1.}else{-1.};
                let a=phase+sign*s;let sweep=sign*(z-s);
                let b=a+sweep;
                trim.push(PCurve2D::Arc{center,radius:*radius,angles:ParameterRange{min:a.min(b),max:a.max(b)},reversed:sweep<0.});
                if (sweep.abs()-TAU).abs()<=32.*f64::EPSILON*TAU {
                    // Split only the analytical region witness. The original
                    // single periodic master and actual topology stay intact.
                    for k in [0.,1.]{segments.push(ProfileSegment::Arc{center,radius:*radius,start_angle:a+k*sweep*0.5,sweep_angle:sweep*0.5});}
                }else{segments.push(ProfileSegment::Arc{center,radius:*radius,start_angle:a,sweep_angle:sweep});}
            }
            _=>return Err(err("free spline trim lacks a native closed planar region certificate")),
        }
    }
    let start=segments.first().ok_or_else(||err("empty cap ring"))?.at(0.);
    let area=segments.iter().map(|x|x.twice_area(start)*0.5).sum::<f64>();
    if !area.is_finite()||area.abs()<=t*t{return Err(err("free boundary encloses no nonzero area"))}
    Ok(Ring{uses:cycle.uses.clone(),trim,segments,area})
}
fn contains(outer:&Ring,inner:&Ring,frame:Plane,t:f64)->bool{
    outer.area.abs()>inner.area.abs()&&validate_profile_rings(&PlanarProfile{frame,outer:outer.segments.clone(),holes:vec![inner.segments.clone()]},t).is_ok()
}
fn fresh(prefix:String,used:&mut BTreeSet<String>)->String{
    let mut id=prefix.clone();let mut i=1;
    while !used.insert(id.clone()){id=format!("{prefix}/{i}");i+=1;}
    id
}
fn shell_signed_volume(body:&BrepBodyV2,shell:&Shell)->Option<f64>{
    let origin=body.vertices.first()?.position;
    let mut v=0.;
    for fid in &shell.faces{
        let f=body.faces.iter().find(|f|&f.id==fid)?;
        if !matches!(f.surface,Surface3D::Plane{..}){return None}
        for lid in f.outer_loop.iter().chain(&f.inner_loops){
            let l=body.loops.iter().find(|l|&l.id==lid)?;
            let mut p=Vec::new();
            for cid in &l.coedges{
                let c=body.coedges.iter().find(|c|&c.id==cid)?;
                let e=body.edges.iter().find(|e|e.id==c.edge)?;
                if !matches!(e.curve,Curve3D::Line{..}){return None}
                let (a,_)=directed_edge(e,c.orientation);
                p.push(body.vertices.iter().find(|v|&v.id==a)?.position-origin);
            }
            if p.len()<3{return None}
            for j in 1..p.len()-1{v+=p[0].dot(p[j].cross(p[j+1]))/6.;}
        }
    }
    v.is_finite().then_some(v)
}

fn flip_single_shell(body:&mut BrepBodyV2)->R<()> {
    for f in &mut body.faces {f.orientation=reverse(f.orientation);}
    for l in &mut body.loops {l.coedges.reverse();}
    for c in &mut body.coedges {
        c.orientation=reverse(c.orientation);
        match &mut c.pcurve {
            PCurve2D::Line{start,end,..}=>std::mem::swap(start,end),
            PCurve2D::Arc{reversed,..}=>*reversed=!*reversed,
            PCurve2D::NurbsCurve{degree,knots,control_points,domain}=>{
                let lo=*knots.get(*degree).ok_or_else(||err("invalid spline-trim basis"))?;
                let hi=*knots.get(control_points.len()).ok_or_else(||err("invalid spline-trim domain"))?;
                let reflect=|x:f64|lo+(hi-x);
                control_points.reverse();knots.reverse();
                for k in knots {*k=reflect(*k);}
                *domain=ParameterRange{min:reflect(domain.max),max:reflect(domain.min)};
            }
        }
    }
    Ok(())
}

/// Geometry-only closure reused by the admissibility proof for uncapped
/// analytic translated sidewalls. Structural input must already have been
/// checked in that path; the closed native solid is always validated.
pub(in crate::brep::v2) fn close_analytic_open(body:&BrepBodyV2,prefix:&str,t:f64)->R<EditedBody>{
    if !t.is_finite()||t<=0.||prefix.trim().is_empty(){return Err(parameter("cap","provide a finite positive tolerance and face prefix"))}
    let edges:BTreeMap<_,_>=body.edges.iter().map(|e|(&e.id,e)).collect();
    let cycles=cycles(body,t,&edges)?;
    let mut groups:Vec<(usize,Plane,Vec<Cycle>)>=Vec::new();
    for cycle in cycles{
        if let Some((_,_,rings))=groups.iter_mut().find(|(shell,fr,_)|*shell==cycle.shell
            &&fr.normal.cross(cycle.frame.normal).length()<=t
            &&cycle.samples.iter().all(|p|(*p-fr.origin).dot(fr.normal).abs()<=t)){
            rings.push(cycle);
        }else{groups.push((cycle.shell,cycle.frame,vec![cycle]));}
    }
    let mut after=body.clone();let mut evolution=same_ids(body);
    let mut face_ids=body.faces.iter().map(|r|r.id.0.clone()).collect();
    let mut loop_ids=body.loops.iter().map(|r|r.id.0.clone()).collect();
    let mut coedge_ids=body.coedges.iter().map(|r|r.id.0.clone()).collect();
    let mut ordinal=0;
    for (shell,frame,cycles) in groups{
        let rings=cycles.iter().map(|c|projected_ring(body,&edges,c,frame,t)).collect::<R<Vec<_>>>()?;
        let n=rings.len();
        for ring in &rings{
            validate_profile_rings(&PlanarProfile{frame,outer:ring.segments.clone(),holes:vec![]},t)?;
        }
        let parent=(0..n).map(|i|(0..n).filter(|&j|i!=j&&contains(&rings[j],&rings[i],frame,t))
            .min_by(|&a,&b|rings[a].area.abs().total_cmp(&rings[b].area.abs()))).collect::<Vec<_>>();
        let depth=(0..n).map(|i|{let mut x=i;let mut d=0;while let Some(j)=parent[x]{x=j;d+=1;}d}).collect::<Vec<_>>();
        for outer in 0..n{
            if depth[outer]%2!=0{continue}
            let inner=(0..n).filter(|i|parent[*i]==Some(outer)).collect::<Vec<_>>();
            let positive=rings[outer].area>0.;
            if inner.iter().any(|&i|(rings[i].area>0.)==positive){
                return Err(err("inner opening has the wrong orientation for the closed material"));
            }
            validate_profile_rings(&PlanarProfile{frame,outer:rings[outer].segments.clone(),holes:inner.iter().map(|i|rings[*i].segments.clone()).collect()},t)?;
            ordinal+=1;
            let face=FaceId(fresh(format!("{prefix}/cap/{ordinal}"),&mut face_ids));
            let mut face_loops=Vec::new();let mut lo=[f64::INFINITY;2];let mut hi=[f64::NEG_INFINITY;2];
            for (r_index,&ri) in std::iter::once(&outer).chain(&inner).enumerate(){
                let ring=&rings[ri];
                let id=LoopId(fresh(format!("{}/loop/{r_index}",face.0),&mut loop_ids));
                let mut coedges=Vec::new();
                for (k,(&i,trim)) in ring.uses.iter().zip(&ring.trim).enumerate(){
                    let old=&mut after.coedges[i];
                    if old.twin.is_some(){return Err(err("free boundary was already owned"))}
                    let new=CoedgeId(fresh(format!("{}/use/{k}",id.0),&mut coedge_ids));
                    old.twin=Some(new.clone());
                    let edge=old.edge.clone();let twin=Some(old.id.clone());let orientation=reverse(old.orientation);
                    after.coedges.push(Coedge{id:new.clone(),edge,twin,orientation,pcurve:trim.clone()});
                    evolution.created.push(TopologyRef{body:body.id.clone(),entity:TopologyId::Coedge(new.clone())});
                    coedges.push(new);
                }
                for s in &ring.segments{
                    let (a,z)=s.bounds();for j in 0..2{lo[j]=lo[j].min(a[j]);hi[j]=hi[j].max(z[j]);}
                }
                after.loops.push(Loop{id:id.clone(),coedges});
                evolution.created.push(TopologyRef{body:body.id.clone(),entity:TopologyId::Loop(id.clone())});
                face_loops.push(id);
            }
            let domain=SurfaceDomain{u:ParameterRange{min:lo[0],max:hi[0]},v:ParameterRange{min:lo[1],max:hi[1]}};
            after.faces.push(Face{id:face.clone(),surface:Surface3D::Plane{frame},domain,
                orientation:if positive{Orientation::Forward}else{Orientation::Reversed},
                outer_loop:Some(face_loops.remove(0)),inner_loops:face_loops});
            after.shells[shell].faces.push(face.clone());
            evolution.created.push(TopologyRef{body:body.id.clone(),entity:TopologyId::Face(face)});
        }
    }
    for i in 0..after.shells.len(){
        if after.shells[i].kind==ShellKind::Open {
            after.shells[i].kind=if after.shells.len()>1&&shell_signed_volume(&after,&after.shells[i]).is_some_and(|v|v<0.){ShellKind::Void}else{ShellKind::Outer};
        }
    }
    if after.coedges.iter().any(|c|c.twin.is_none()){return Err(err("not every free boundary was closed"))}
    evolution.created.sort_by(|a,b|a.entity.cmp(&b.entity));
    if let Err(original)=validate::validate(&after,t) {
        // An open sheet may have either global orientation. If the entire
        // newly closed single shell is inward, reverse its directed uses,
        // not the physical geometry. Only the fully validated alternative
        // can publish; two invalid orientations still return the error.
        if body.shells.len()!=1{return Err(original)}
        let mut flipped=after.clone();
        flip_single_shell(&mut flipped)?;
        if validate::validate(&flipped,t).is_err(){return Err(original)}
        after=flipped;
    }
    Ok(EditedBody{body:after,evolution})
}

/// Center a native capped Bezier prism on the unchanged source profile.
pub fn create_centered_curve_prism(
    id:BodyId,profile:crate::NurbsCurve,direction:Vec3,distance:f64,t:f64,
)->R<BrepBodyV2>{
    let axis=unit(direction).ok_or_else(||err("undefined extrusion direction"))?;
    if !distance.is_finite()||distance==0. {return Err(err("expected finite nonzero extrusion distance"));}
    let half=axis*distance.abs();
    let mut wall=crate::brep::v2::sweep_extrude::create_open_curve_extrude(id,profile,half*2.,t)?;
    let base=wall.placement.frame();
    wall.placement=RigidPlacement::try_from(Plane{origin:base.origin-half,..base})?;
    // The authored weighted route cannot reparameterize an almost-circular
    // ellipse as a circle using a geometric tolerance.
    Ok(bezier_prism::cap_bezier_prism(&wall,"centered-cap",t)?.body)
}

pub fn cap_all_planar_openings(body:&BrepBodyV2,prefix:&str,t:f64)->R<EditedBody>{
    validate::validate(body,t)?;
    if crate::brep::v2::sweep_extrude::wall_candidate(body) {
        let analytic=match analytic_swept_wall(body,t) {
            Ok(analytic)=>analytic,
            Err(_)=>return bezier_prism::cap_bezier_prism(body,prefix,t),
        };
        // Reparameterized rational line/conic spans are proven the same
        // native line/arc loci. Lower/upper edge IDs, vertices and owners stay.
        return close_analytic_open(&analytic,prefix,t);
    }
    close_analytic_open(body,prefix,t)
}

// A previously saved circle Gumball wall used rational quarter/partial
// circular conics when the open analytic carrier was not admitted.
// Recognize the complete rational representation by its three controls
// and homogeneous weights; never fit an arbitrary spline to a circle.
fn rational_arc(c:&crate::NurbsCurve,t:f64)->R<(Plane,f64,f64)>{
    c.validate()?;
    let [a,m,z]=c.control_points.as_slice() else{return Err(err("the closed spline wall is not a certified circular profile"))};
    let (lo,hi)=c.domain();
    if c.closed||c.degree!=2||c.knots.as_slice()!=[lo,lo,lo,hi,hi,hi]
        ||(a.weight-z.weight).abs()>64.*f64::EPSILON*a.weight.abs().max(z.weight.abs())
    {return Err(err("the free spline is not one circular conic span"))}
    let w=m.weight/a.weight;
    if !w.is_finite()||w<=0.||w>=1.{return Err(err("the free conic is degenerate or noncircular"))}
    let sine=(1.-w*w).sqrt();
    let chord=z.pos-a.pos;
    let r=chord.length()*0.5/sine;
    let midpoint=a.pos+chord*0.5;
    let bisector=unit(m.pos-midpoint).ok_or_else(||err("undefined circular conic tangent intersection"))?;
    let center=midpoint-bisector*(r*w);
    let x=unit(a.pos-center).ok_or_else(||err("zero circular conic radius"))?;
    let y=unit(m.pos-a.pos).ok_or_else(||err("collapsed conic tangent"))?;
    let sweep=2.*w.acos();
    let frame=Plane{origin:center,x_axis:x,y_axis:y,normal:x.cross(y)};
    RigidPlacement::try_from(frame)?;
    let expected_mid=center+(x+y*(sine/w))*r;
    let expected_end=center+(x*sweep.cos()+y*sweep.sin())*r;
    if r<=t||expected_mid.distance(m.pos)>t||expected_end.distance(z.pos)>t||
        (a.pos.distance(center)-r).abs()>t||((m.pos-midpoint).dot(chord.normalize())).abs()>t
    {return Err(err("the rational span is not a circular conic; use a general NURBS solid tool"))}
    Ok((frame,r,sweep))
}
fn straight_spline(c:&crate::NurbsCurve,t:f64)->Option<(Vec3,Vec3)>{
    let a=c.start_point();let z=c.end_point();
    let d=z-a;let l=d.length();
    if !l.is_finite()||l<=t{return None}
    let x=d*(1./l);let mut last=0.;
    for cp in &c.control_points{
        let q=cp.pos-a;let h=q.dot(x);
        if q.cross(x).length()>t||h<last-t||h>l+t{return None}
        last=h;
    }
    Some((a,z))
}
fn analytic_swept_wall(body:&BrepBodyV2,t:f64)->R<BrepBodyV2>{
    crate::brep::v2::sweep_extrude::certify_wall(body,t)?;
    let d=crate::brep::v2::sweep_extrude::certified_wall_delta(body)?;
    let mut after=body.clone();
    let edges:BTreeMap<_,_>=body.edges.iter().enumerate().map(|(i,e)|(&e.id,i)).collect();
    let loops:BTreeMap<_,_>=body.loops.iter().map(|l|(&l.id,l)).collect();
    let uses:BTreeMap<_,_>=body.coedges.iter().enumerate().map(|(i,c)|(&c.id,i)).collect();
    for (i,f) in body.faces.iter().enumerate(){
        let Surface3D::NurbsSurface{surface:s}=&f.surface else{return Err(err("not a rational ruled wall"))};
        let lower=crate::brep::surface_u_curve(s,0);
        let (lo,hi)=lower.domain();
        let ring=&loops[f.outer_loop.as_ref().ok_or_else(||err("missing ruled wall ring"))?].coedges;
        if let Some((a,z))=straight_spline(&lower,t) {
            let x=unit(z-a).ok_or_else(||err("collapsed straight wall"))?;
            let n=unit(x.cross(d)).ok_or_else(||err("degenerate straight-wall axis"))?;
            let frame=Plane{origin:a,x_axis:x,y_axis:n.cross(x),normal:n};
            RigidPlacement::try_from(frame)?;
            let corner=[point(frame,a,t)?,point(frame,z,t)?,point(frame,z+d,t)?,point(frame,a+d,t)?];
            let range=|j:usize|ParameterRange{
                min:corner.iter().map(|p|p[j]).fold(f64::INFINITY,f64::min),
                max:corner.iter().map(|p|p[j]).fold(f64::NEG_INFINITY,f64::max),
            };
            for cid in ring{
                let k=uses[cid];let c=&body.coedges[k];let e=edges[&c.edge];
                let PCurve2D::Line{start,end,domain}=c.pcurve else{return Err(err("ruled wall trim is not natural"))};
                if start[1]==end[1] {
                    after.edges[e].curve=Curve3D::Line{start:a+d*start[1],end:z+d*start[1]};
                    after.edges[e].domain=UNIT;
                }
                let lift=|uv:Uv|->R<Vec3>{
                    let p=if uv[0]==lo{a}else if uv[0]==hi{z}else{return Err(err("non-natural straight wall trim"))};
                    Ok(p+d*uv[1])
                };
                after.coedges[k].pcurve=PCurve2D::Line{start:point(frame,lift(start)?,t)?,end:point(frame,lift(end)?,t)?,domain};
            }
            after.faces[i].surface=Surface3D::Plane{frame};after.faces[i].domain=SurfaceDomain{u:range(0),v:range(1)};
            continue;
        }
        let (frame,radius,sweep)=rational_arc(&lower,t)?;
        let angles=ParameterRange{min:0.,max:sweep};
        for cid in ring {
            let k=uses[cid];let c=&body.coedges[k];let e=edges[&c.edge];
            let PCurve2D::Line{mut start,mut end,domain}=c.pcurve else{return Err(err("ruled wall trim is not natural"))};
            if start[1]==end[1] {
                if !matches!(body.edges[e].curve,Curve3D::NurbsCurve{..}){return Err(err("missing actual lower or upper rational rail"))}
                let leveled=Plane{origin:frame.origin+d*start[1],..frame};
                after.edges[e].curve=Curve3D::Arc{frame:leveled,radius,angles};
                after.edges[e].domain=angles;
            }
            for uv in [&mut start,&mut end]{
                uv[0]=if uv[0]==lo{0.}else if uv[0]==hi{sweep}else{return Err(err("unexpected interior ruled-wall trim"))};
            }
            after.coedges[k].pcurve=PCurve2D::Line{start,end,domain};
        }
        after.faces[i].surface=Surface3D::ExtrudedSurface{
            profile:Curve3D::Arc{frame,radius,angles},
            displacement:d,
        };
        after.faces[i].domain=SurfaceDomain{u:angles,v:UNIT};
    }
    Ok(after)
}

#[cfg(test)]
#[path="edit_cap_all_tests.rs"]
mod tests;

#[path="edit_bezier_prism.rs"]
mod bezier_prism;
pub(in crate::brep::v2) use bezier_prism::{bezier_prism_candidate,certified_bezier_prism,BezierPrismProof,BezierPrismSpan};
