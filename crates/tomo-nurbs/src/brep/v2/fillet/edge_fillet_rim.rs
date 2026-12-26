//! A closed normal-prism rim: each selected rail is an exact rational
//! quarter-cylinder bounded by true cylinder/cylinder mitre ellipses.
//! Natural tensor charts use the same degree-two weighted conic on both
//! sides of every mitre; no approximate angle-chart trim is needed.
use super::edge_chamfer::lineage;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use crate::brep::v2::{edit::EditedBody, primitives::Builder, *};
use std::{collections::{BTreeMap, BTreeSet}, f64::consts::{FRAC_PI_2 as Q, FRAC_1_SQRT_2 as W, PI}};
use tomo_geom::{Plane, Vec3, BoundingBox};
type R<T> = Result<T, BrepV2Error>;
const UNIT:ParameterRange=ParameterRange{min:0.,max:1.};
const KV:[f64;4]=[0.,0.,1.,1.];
const KU:[f64;6]=[0.,0.,0.,1.,1.,1.];
fn bad(s:&str)->BrepV2Error {BrepV2Error::UnsupportedGeometry{operation:"fillet_rim",reason:s.into()}}
fn range(min:f64,max:f64)->ParameterRange {ParameterRange{min,max}}
fn frame(o:Vec3,x:Vec3,y:Vec3)->Plane {Plane{origin:o,x_axis:x,y_axis:y,normal:x.cross(y)}}
fn pc(a:[f64;2],b:[f64;2])->PCurve2D {PCurve2D::Line{start:a,end:b,domain:UNIT}}
fn dom(u:ParameterRange,v:ParameterRange)->SurfaceDomain{SurfaceDomain{u,v}}
fn forward(reversed:bool)->Orientation {if reversed{Orientation::Reversed}else{Orientation::Forward}}
fn outward(f:&Face)->Option<(Vec3,Vec3)> {
    match f.surface {
        Surface3D::Plane{frame}=>Some((frame.origin,frame.normal*(if f.orientation==Orientation::Forward{1.}else{-1.}))),
        _=>None
    }
}
fn ring_edges<'a>(b:&'a BrepBodyV2,f:&Face)->Option<Vec<&'a Coedge>> {
    if !f.inner_loops.is_empty(){return None}
    b.loops.iter().find(|l|Some(&l.id)==f.outer_loop.as_ref())?.coedges.iter().map(|cid|b.coedges.iter().find(|c|&c.id==cid)).collect()
}
fn ring_points(b:&BrepBodyV2,f:&Face)->Option<Vec<Vec3>>{
    ring_edges(b,f)?.iter().map(|co|{
        let ed=b.edges.iter().find(|ed|ed.id==co.edge)?;
        let key=if co.orientation==Orientation::Forward{&ed.start}else{&ed.end};
        Some(b.vertices.iter().find(|v|&v.id==key)?.position)
    }).collect()
}
pub fn owns_full_rim(b:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)])->bool{
    if members.len()<3{return false}
    let ids:BTreeSet<_>=members.iter().map(|m|&m.0).collect();
    ids.len()==members.len()&&b.faces.iter().any(|f|outward(f).is_some()&&ring_edges(b,f).is_some_and(|cs|cs.len()==ids.len()&&cs.iter().all(|c|ids.contains(&c.edge))))
}

#[derive(Clone)]
pub(in crate::brep::v2) struct Rim {
    pub bottom: Vec<Vec3>, // CCW around upward normal, one simple convex polygon
    pub normal: Vec3,
    pub height: f64,
    pub radius: f64,
    pub mitres: Vec<Vec3>,
    pub sides: Vec<Vec3>,
}
impl Rim {
    fn new(mut bottom:Vec<Vec3>, normal:Vec3,height:f64,radius:f64,t:f64)->R<Self>{
        let n=bottom.len();
        if n<3||!height.is_finite()||!radius.is_finite()||radius<=0.||height-radius<=t||!t.is_finite()||t<=0.||
            (normal.length()-1.).abs()>t || bottom.iter().any(|p|![p.x,p.y,p.z].iter().all(|v|v.is_finite())){
            return Err(bad("positive radius must leave a nonzero wall height and closed cap"));
        }
        let center=bottom[0];
        if bottom.iter().any(|p|(*p-center).dot(normal).abs()>t){return Err(bad("opposite cap is not planar"))}
        let signed=(1..n-1).map(|i|(bottom[i]-center).cross(bottom[i+1]-center).dot(normal)).sum::<f64>();
        if signed<0.{bottom[1..].reverse();}
        let sides=(0..n).map(|i|{
            let d=bottom[(i+1)%n]-bottom[i];
            let len=d.length();
            if !len.is_finite()||len<=t{return Err(bad("cap contains a collapsed edge"))}
            Ok((d*(1./len)).cross(normal))
        }).collect::<R<Vec<_>>>()?;
        // Strict convexity is a global halfspace condition, not merely
        // adjacent turn signs (which could admit a winding star polygon).
        for i in 0..n{
            if bottom.iter().enumerate().any(|(j,p)|j!=i&&j!=(i+1)%n&&(*p-bottom[i]).dot(sides[i])>=-t){
                return Err(bad("rim requires a nondegenerate convex normal prism"));
            }
        }
        let mut mitres=Vec::new();
        for i in 0..n{
            let a=sides[(i+n-1)%n];
            let z=sides[i];
            let den=1.+a.dot(z);
            if den<=t{return Err(bad("adjacent supports meet in a degenerate corner"))}
            let m=(a+z)*(1./den);
            if !m.length().is_finite(){return Err(bad("unrepresentable mitre"))}
            mitres.push(m);
        }
        let inset:Vec<_>=(0..n).map(|i|bottom[i]-mitres[i]*radius).collect();
        for i in 0..n{
            let j=(i+1)%n;
            let dir=(bottom[j]-bottom[i]).normalize();
            if (inset[j]-inset[i]).dot(dir)<=t||inset.iter().enumerate().any(|(k,p)|k!=i&&k!=j&&(*p-bottom[i]).dot(sides[i])>=-radius-t){
                return Err(bad("radius consumes a cap edge; reduce the radius"));
            }
        }
        Ok(Self{bottom,normal,height,radius,mitres,sides})
    }
    pub fn points(&self,i:usize)->[Vec3;3]{
        let p=self.bottom[i]+self.normal*self.height;
        [p-self.normal*self.radius,p,p-self.mitres[i]*self.radius]
    }
    pub fn seam(&self,i:usize,theta:f64)->Vec3{
        let (s,c)=theta.sin_cos();
        self.bottom[i]+self.normal*(self.height-self.radius+self.radius*s)+self.mitres[i]*(self.radius*(c-1.))
    }
    fn controls(&self,i:usize)->[ControlPoint;3]{
        let [a,b,z]=self.points(i);
        [ControlPoint::new(a,1.),ControlPoint::new(b,W),ControlPoint::new(z,1.)]
    }
    fn template(&self,id:BodyId,placement:RigidPlacement)->R<BrepBodyV2>{
        let n=self.bottom.len();
        let mut b=Builder::new(id,placement)?;
        let mut vertices=self.bottom.clone();
        vertices.extend((0..n).map(|i|self.points(i)[0]));
        vertices.extend((0..n).map(|i|self.points(i)[2]));
        for v in &vertices {b.vertex(*v);}
        let mut masters=BTreeMap::new();
        let key=|a:usize,z:usize|(a.min(z),a.max(z));
        for i in 0..n {
            let a=i+n; let z=i+2*n;
            let curve=NurbsCurve::new(2,KU.to_vec(),self.controls(i).to_vec(),false)?;
            let index=b.edge(a,z,Curve3D::NurbsCurve{curve},UNIT);
            masters.insert(key(a,z),(index,a,z));
        }
        let mut add_face=|surf:Surface3D,dom:SurfaceDomain,ring:&[usize],uv:&[[f64;2]]|->R<()>{
            let uses=(0..ring.len()).map(|i|{
                let a=ring[i];let z=ring[(i+1)%ring.len()];
                let (edge,x,y)=*masters.entry(key(a,z)).or_insert_with(||{
                    let (x,y)=key(a,z);(b.line(x,y),x,y)
                });
                (edge,forward((a,z)!=(x,y)),pc(uv[i],uv[(i+1)%ring.len()]))
            }).collect::<Vec<_>>();
            b.face(surf,dom,Orientation::Forward,uses);Ok(())
        };
        let plane_face=|ring:&[usize],add:&mut dyn FnMut(Surface3D,SurfaceDomain,&[usize],&[[f64;2]])->R<()>|->R<()>{
            let o=vertices[ring[0]];
            let x=(vertices[ring[1]]-o).normalize();
            let n=(vertices[ring[1]]-o).cross(vertices[ring[2]]-o).normalize();
            let y=n.cross(x);
            let fr=frame(o,x,y);
            let uv=ring.iter().map(|i|{let d=vertices[*i]-o;[d.dot(x),d.dot(y)]}).collect::<Vec<_>>();
            let r=|j:usize| range(uv.iter().map(|p|p[j]).fold(f64::INFINITY,f64::min),uv.iter().map(|p|p[j]).fold(f64::NEG_INFINITY,f64::max));
            add(Surface3D::Plane{frame:fr},dom(r(0),r(1)),ring,&uv)
        };
        // Bottom faces down; each side bottom edge runs CCW looking up.
        plane_face(&(0..n).rev().collect::<Vec<_>>(),&mut add_face)?;
        plane_face(&(2*n..3*n).collect::<Vec<_>>(),&mut add_face)?;
        for i in 0..n{
            let j=(i+1)%n;
            plane_face(&[i,j,j+n,i+n],&mut add_face)?;
        }
        for i in 0..n{
            let j=(i+1)%n;
            let a=self.controls(i);let z=self.controls(j);
            // u traverses mid->top and v traverses j->i. At mid,
            // du × dv points out of the actual side support (normal).
            let controls=(0..3).flat_map(|k|[z[k],a[k]]).collect::<Vec<_>>();
            let surface=NurbsSurface::new(2,1,KU.to_vec(),KV.to_vec(),3,2,controls)?;
            add_face(Surface3D::NurbsSurface{surface},dom(UNIT,UNIT),
                &[j+n,j+2*n,i+2*n,i+n],&[[0.,0.],[1.,0.],[1.,1.],[0.,1.]])?;
        }
        b.finish()
    }
}

fn source(b:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)],t:f64)->R<(Rim,Vec<FaceId>,Vec<EdgeId>)>{
    validate::validate(b,t)?;
    let n=members.len();
    if !owns_full_rim(b,members)||!matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        ||b.faces.len()!=n+2||b.vertices.len()!=2*n||b.edges.len()!=3*n||b.edges.iter().any(|e|!matches!(e.curve,Curve3D::Line{..})){
        return Err(bad("select all outer rails of one convex normal-prism cap"));
    }
    let sel:BTreeSet<_>=members.iter().map(|m|&m.0).collect();
    let cap=b.faces.iter().find(|f|ring_edges(b,f).is_some_and(|cs|cs.len()==n&&cs.iter().all(|c|sel.contains(&c.edge))))
        .ok_or_else(||bad("cap does not own selected rails"))?;
    let (_,normal)=outward(cap).ok_or_else(||bad("cap must be planar"))?;
    let top=ring_points(b,cap).ok_or_else(||bad("missing cap ring"))?;
    let height=b.vertices.iter().map(|v|(top[0]-v.position).dot(normal)).fold(f64::NEG_INFINITY,f64::max);
    let r=members[0].1;
    if members.iter().any(|m|m.1!=r){return Err(bad("adjacent cap edges need one common radius"))}
    let mut bottom=Vec::new();
    for p in top {
        let q=p-normal*height;
        let mut matches=b.vertices.iter().filter(|v|v.position.distance(q)<=t);
        let actual=matches.next().ok_or_else(||bad("side edges do not connect translated cap vertices"))?;
        if matches.next().is_some(){return Err(bad("collapsed normal prism vertex"))}
        bottom.push(actual.position);
    }
    let rim=Rim::new(bottom,normal,height,r,t)?;
    let lower=b.faces.iter().find(|f|outward(f).is_some_and(|(o,n)|(n+normal).length()<=t&&(o-rim.bottom[0]).dot(n).abs()<=t))
        .ok_or_else(||bad("missing opposing normal-prism cap"))?;
    let mut faces=vec![lower.id.clone(),cap.id.clone()];
    let mut rails=Vec::new();
    for i in 0..n {
        let p=rim.bottom[i]+normal*height;let q=rim.bottom[(i+1)%n]+normal*height;
        let ed=b.edges.iter().find(|e|sel.contains(&e.id)&&matches!(e.curve,Curve3D::Line{start,end} if (start.distance(p)<=t&&end.distance(q)<=t)||(end.distance(p)<=t&&start.distance(q)<=t)))
            .ok_or_else(||bad("trim no longer owns selected rail"))?;
        let side=b.faces.iter().find(|f|f.id!=cap.id&&ring_edges(b,f).is_some_and(|cs|cs.len()==4&&cs.iter().any(|c|c.edge==ed.id)))
            .ok_or_else(||bad("missing normal side support"))?;
        if !outward(side).is_some_and(|(_,ns)|(ns-rim.sides[i]).length()<=t){return Err(bad("selected cap has non-normal side support"))}
        faces.push(side.id.clone());rails.push(ed.id.clone());
    }
    Ok((rim,faces,rails))
}
fn near(a:Vec3,b:Vec3,t:f64)->bool{a.distance(b)<=t}
fn segment_contains(a:Vec3,z:Vec3,p:Vec3,t:f64)->bool{
    let d=z-a;let l=d.length();
    l>t&&(p-a).cross(d*(1./l)).length()<=t&&(p-a).dot(d*(1./l))>=-t&&(p-z).dot(d*(1./l))<=t
}
fn remap(before:&BrepBodyV2,after:&mut BrepBodyV2,members:&[(EdgeId,f64,FaceId)],faces:&[FaceId],rails:&[EdgeId],t:f64)->R<()>{
    let prefix=&members[0].2.0;
    let generated=|kind:&str,id:&str,occupied:&dyn Fn(&str)->bool|{
        let base=format!("{prefix}/rim/{kind}/{id}");
        let mut candidate=base.clone();
        let mut i=1;
        while occupied(&candidate) {candidate=format!("{base}/{i}");i+=1}
        candidate
    };
    let vm:BTreeMap<_,_>=after.vertices.iter().map(|v|{
        let id=before.vertices.iter().find(|q|near(q.position,v.position,t)).map(|q|q.id.clone()).unwrap_or_else(||VertexId(generated("v",&v.id.0,&|id|before.vertices.iter().any(|v|v.id.0==id))));
        (v.id.clone(),id)
    }).collect();
    let mut em=BTreeMap::new();
    for ed in &mut after.edges {
        let src=match ed.curve{
            Curve3D::Line{start,end}=>before.edges.iter().find(|e|!rails.contains(&e.id)&&matches!(e.curve,Curve3D::Line{start:a,end:z} if segment_contains(a,z,start,t)&&segment_contains(a,z,end,t))),
            _=>None
        };
        let id=src.map(|e|e.id.clone()).unwrap_or_else(||EdgeId(generated("e",&ed.id.0,&|id|before.edges.iter().any(|v|v.id.0==id))));
        if let (Some(src),Curve3D::Line{start,end})=(src,&mut ed.curve){
            if matches!(src.curve,Curve3D::Line{start:a,end:z} if (z-a).dot(*end-*start)<0.){
                std::mem::swap(start,end);std::mem::swap(&mut ed.start,&mut ed.end);
                for c in after.coedges.iter_mut().filter(|c|c.edge==ed.id){c.orientation=forward(c.orientation==Orientation::Forward)}
            }
        }
        em.insert(ed.id.clone(),id);
    }
    let mut fm=BTreeMap::new();let mut lm=BTreeMap::new();let mut cm=BTreeMap::new();
    for (i,f) in after.faces.iter().enumerate(){
        let old=faces.get(i).and_then(|id|before.faces.iter().find(|f|&f.id==id));
        let id=if let Some(old)=old{old.id.clone()}else{members.iter().find(|m|m.0==rails[i-faces.len()]).ok_or_else(||bad("missing assigned face ID"))?.2.clone()};
        fm.insert(f.id.clone(),id);
        let lid=f.outer_loop.as_ref().ok_or_else(||bad("missing output ring"))?;
        lm.insert(lid.clone(),old.and_then(|o|o.outer_loop.clone()).unwrap_or_else(||LoopId(generated("l",&lid.0,&|id|before.loops.iter().any(|v|v.id.0==id)))));
        for co in ring_edges(after,f).ok_or_else(||bad("missing output coedge"))?{
            let existing=old.and_then(|o|ring_edges(before,o)).and_then(|cs|cs.into_iter().find(|c|c.edge==em[&co.edge]));
            cm.insert(co.id.clone(),existing.map(|c|c.id.clone()).unwrap_or_else(||CoedgeId(generated("c",&co.id.0,&|id|before.coedges.iter().any(|v|v.id.0==id)))));
        }
    }
    for v in &mut after.vertices{v.id=vm[&v.id].clone();}
    for e in &mut after.edges{e.id=em[&e.id].clone();e.start=vm[&e.start].clone();e.end=vm[&e.end].clone();}
    for c in &mut after.coedges{c.id=cm[&c.id].clone();c.edge=em[&c.edge].clone();c.twin=c.twin.as_ref().map(|id|cm[id].clone());}
    for l in &mut after.loops{l.id=lm[&l.id].clone();for id in &mut l.coedges{*id=cm[id].clone();}}
    for f in &mut after.faces{f.id=fm[&f.id].clone();f.outer_loop=f.outer_loop.as_ref().map(|id|lm[id].clone());}
    after.shells[0].id=before.shells[0].id.clone();
    for id in &mut after.shells[0].faces{*id=fm[id].clone();}
    Ok(())
}

/// An equal-radius rolling rim with shared exact miter seam curves.
pub fn fillet_rim(b:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)],t:f64)->R<EditedBody>{
    if members.iter().any(|m|b.faces.iter().any(|f|f.id==m.2))||members.iter().map(|m|&m.2).collect::<BTreeSet<_>>().len()!=members.len(){
        return Err(bad("new rolling face IDs must be distinct"))
    }
    let (rim,faces,rails)=source(b,members,t)?;
    let mut body=rim.template(b.id.clone(),b.placement)?;
    remap(b,&mut body,members,&faces,&rails,t)?;
    validate::validate(&body,t)?;
    let mut evolution=lineage(b,&body);
    let ref_of=|id:EdgeId|TopologyRef{body:b.id.clone(),entity:TopologyId::Edge(id)};
    for i in 0..rails.len(){
        let j=(i+1)%rails.len();
        let mut into=Vec::new();
        for station in [0,2] {
            let a=rim.points(i)[station];let z=rim.points(j)[station];
            let ed=body.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if (near(start,a,t)&&near(end,z,t))||(near(end,a,t)&&near(start,z,t))))
                .ok_or_else(||bad("missing tangent rail"))?;
            into.push(ref_of(ed.id.clone()));
        }
        let from=ref_of(rails[i].clone());
        if !evolution.deleted.contains(&from)||into.iter().any(|to|!evolution.created.contains(to)){
            return Err(bad("native rim lineage must retire the original rail and create two real tangents"));
        }
        evolution.deleted.retain(|x|x!=&from);
        evolution.created.retain(|x|!into.contains(x));
        evolution.split.push(SplitTopology{from,into});
    }
    Ok(EditedBody{evolution,body})
}

// Recognize the incidence family structurally; its geometry is subsequently
// reconstructed and checked against every actual stored support and trim.
pub(in crate::brep::v2) fn candidate(b:&BrepBodyV2)->bool{
    let m=b.faces.iter().filter(|f|matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if (s.degree_u,s.degree_v,s.num_u,s.num_v)==(2,1,3,2))).count();
    m>=3&&b.faces.len()==2*m+2&&b.vertices.len()==3*m&&b.edges.len()==5*m
        &&b.edges.iter().filter(|e|matches!(&e.curve,Curve3D::NurbsCurve{curve:c} if c.degree==2&&c.control_points.len()==3)).count()==m
        &&b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count()==m+2
}
fn cp_match(a:&[ControlPoint],b:&[ControlPoint],t:f64)->bool{
    a.len()==b.len()&&a.iter().zip(b).all(|(a,b)|a.weight==b.weight&&near(a.pos,b.pos,t))
}
fn curve_match(a:&Curve3D,b:&Curve3D,reverse:bool,t:f64)->bool{
    match(a,b){
        (Curve3D::Line{start:x,end:z},Curve3D::Line{start:p,end:q})=>
            if reverse{near(*x,*q,t)&&near(*z,*p,t)}else{near(*x,*p,t)&&near(*z,*q,t)},
        (Curve3D::NurbsCurve{curve:a},Curve3D::NurbsCurve{curve:b})=>{
            let b=if reverse{b.reverse()}else{b.clone()};
            !a.closed&&!b.closed&&a.degree==b.degree&&a.knots==b.knots&&cp_match(&a.control_points,&b.control_points,t)
        }
        _=>false
    }
}
fn surface_match(a:&Face,b:&Face,t:f64)->bool{
    match(&a.surface,&b.surface){
        (Surface3D::Plane{..},Surface3D::Plane{..})=>outward(a).zip(outward(b)).is_some_and(|((p,n),(q,m))|near(n,m,t)&&(p-q).dot(n).abs()<=t),
        (Surface3D::NurbsSurface{surface:a_s},Surface3D::NurbsSurface{surface:b_s})=>
            a.orientation==b.orientation&&a.domain==b.domain
                &&(a_s.degree_u,a_s.degree_v,a_s.num_u,a_s.num_v)==(b_s.degree_u,b_s.degree_v,b_s.num_u,b_s.num_v)
                &&a_s.knots_u==b_s.knots_u&&a_s.knots_v==b_s.knots_v&&cp_match(&a_s.control_points,&b_s.control_points,t),
        _=>false
    }
}
pub(in crate::brep::v2) struct Proof {pub rim:Rim, pub faces:Vec<FaceId>}
pub(in crate::brep::v2) fn certificate(b:&BrepBodyV2,t:f64)->R<Proof>{
    if !candidate(b)||!matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)||b.loops.len()!=b.faces.len()
        || b.coedges.len()!=2*b.edges.len(){return Err(bad("not a closed mitered natural rim"))}
    for face in &b.faces {
        for d in [face.domain.u,face.domain.v] {
            if !d.min.is_finite() || !d.max.is_finite() || d.min>=d.max {
                return Err(bad("invalid rolling face parameter range"));
            }
        }
        if let Surface3D::Plane{frame}=face.surface { RigidPlacement::try_from(frame)?; }
    }
    let roll_edges:BTreeSet<_>=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::NurbsSurface{..}))
        .flat_map(|f|ring_edges(b,f).unwrap_or_default().into_iter().map(|c|c.edge.clone())).collect();
    let base=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})&&ring_edges(b,f).is_some_and(|cs|cs.iter().all(|c|!roll_edges.contains(&c.edge)))).collect::<Vec<_>>();
    let [bottom]=base.as_slice() else{return Err(bad("missing unique basal polygon"))};
    let top=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})&&ring_edges(b,f).is_some_and(|cs|cs.iter().all(|c|roll_edges.contains(&c.edge)))).collect::<Vec<_>>();
    let [cap]=top.as_slice() else{return Err(bad("missing unique rolling cap"))};
    let (o,down)=outward(bottom).ok_or_else(||bad("base is not planar"))?;
    let (p,up)=outward(cap).ok_or_else(||bad("cap is not planar"))?;
    if (down+up).length()>t{return Err(bad("cap and base must be opposite planes"))}
    let h=(p-o).dot(up);
    let curve=b.edges.iter().find_map(|e|if let Curve3D::NurbsCurve{curve}=&e.curve{Some(curve)}else{None}).ok_or_else(||bad("missing common conic seam"))?;
    let lower=(curve.control_points[0].pos-o).dot(up).min((curve.control_points[2].pos-o).dot(up));
    let rim=Rim::new(ring_points(b,bottom).ok_or_else(||bad("missing base ring"))?,up,h,h-lower,t)?;
    let expected=rim.template(b.id.clone(),b.placement)?;
    let map_vertices=expected.vertices.iter().map(|v|{
        let hits=b.vertices.iter().filter(|w|near(v.position,w.position,t)).collect::<Vec<_>>();
        let [w]=hits.as_slice() else{return Err(bad("nonbijective rim vertex lattice"))};
        Ok((v.id.clone(),w.id.clone()))
    }).collect::<R<BTreeMap<_,_>>>()?;
    if map_vertices.values().collect::<BTreeSet<_>>().len()!=expected.vertices.len(){return Err(bad("duplicate rim vertex"))}
    let mut edges=BTreeMap::new();
    for e in &expected.edges{
        let hits=b.edges.iter().filter_map(|a|{
            if a.domain!=e.domain{return None}
            if a.start==map_vertices[&e.start]&&a.end==map_vertices[&e.end]&&curve_match(&a.curve,&e.curve,false,t){Some((a.id.clone(),false))}
            else if a.end==map_vertices[&e.start]&&a.start==map_vertices[&e.end]&&curve_match(&a.curve,&e.curve,true,t){Some((a.id.clone(),true))}
            else{None}
        }).collect::<Vec<_>>();
        let [hit]=hits.as_slice() else{return Err(bad("shared mitre master is not the exact native conic or tangent line"))};
        edges.insert(e.id.clone(),hit.clone());
    }
    if edges.values().map(|e|&e.0).collect::<BTreeSet<_>>().len()!=expected.edges.len(){return Err(bad("duplicate rim master"))}
    let mut faces=Vec::new();
    for f in &expected.faces {
        let hits=b.faces.iter().filter(|a|surface_match(a,f,t)).collect::<Vec<_>>();
        let [a]=hits.as_slice() else{return Err(bad("invalid cylindrical support or planar cap"))};
        if faces.contains(&a.id){return Err(bad("duplicate rolling support"))}
        let ec=ring_edges(&expected,f).ok_or_else(||bad("missing natural expected ring"))?;
        let ac=ring_edges(b,a).ok_or_else(||bad("missing natural rolling ring"))?;
        if ec.len()!=ac.len(){return Err(bad("rolling trim has incorrect edge count"))}
        let mut found=false;
        for offset in 0..ac.len(){
            let mut good=true;
            for (i,e) in ec.iter().enumerate(){
                let c=ac[(i+offset)%ac.len()];
                let (edge,rev)=&edges[&e.edge];
                if &c.edge!=edge||c.orientation!=if *rev{forward(e.orientation==Orientation::Forward)}else{e.orientation}{good=false;break;}
                let PCurve2D::Line{start,end,domain}=c.pcurve else {good=false;break};
                if domain!=UNIT{good=false;break;}
                match a.surface{
                    Surface3D::Plane{frame}=>{
                        let master=b.edges.iter().find(|ed|ed.id==c.edge).ok_or_else(||bad("missing actual plane edge"))?;
                        let Curve3D::Line{start:p,end:q}=master.curve else {good=false;break};
                        let (p,q)=if c.orientation==Orientation::Forward{(p,q)}else{(q,p)};
                        if !near(frame.point_at(start[0],start[1]),p,t)||!near(frame.point_at(end[0],end[1]),q,t)
                            || [start,end].iter().any(|p|p[0]<a.domain.u.min-t||p[0]>a.domain.u.max+t||p[1]<a.domain.v.min-t||p[1]>a.domain.v.max+t){good=false;break}
                    }
                    _=>if c.pcurve!=e.pcurve{good=false;break}
                }
            }
            if good{found=true;break;}
        }
        if !found{return Err(bad("rim trim does not lift through its actual paired master"))}
        faces.push(a.id.clone());
    }
    Ok(Proof{rim,faces})
}

impl Proof {
    pub fn properties(&self,b:&BrepBodyV2)->R<measure::MassProperties>{
        let w=&self.rim;
        let o=w.bottom[0];
        let x=(w.bottom[1]-o).normalize();
        let y=w.normal.cross(x);
        let n=w.bottom.len();
        let mut area=[0.;3];let mut mx=[0.;4];let mut my=[0.;4];
        // Shoelace/Green polynomial at inward offset d: each station moves
        // affinely, so area is quadratic and first moments cubic in d.
        for i in 0..n {
            let j=(i+1)%n;
            let p=w.bottom[i]-o;let q=w.bottom[j]-o;
            let px=[p.dot(x),-w.mitres[i].dot(x)];let py=[p.dot(y),-w.mitres[i].dot(y)];
            let qx=[q.dot(x),-w.mitres[j].dot(x)];let qy=[q.dot(y),-w.mitres[j].dot(y)];
            for k in 0..2 {for l in 0..2{
                let c=px[k]*qy[l]-py[k]*qx[l];
                area[k+l]+=c*0.5;
                for h in 0..2{mx[k+l+h]+=c*(px[h]+qx[h])/6.;my[k+l+h]+=c*(py[h]+qy[h])/6.;}
            }}
        }
        let r=w.radius;let h=w.height-r;
        let j=[1.,1.-PI/4.,5./3.-PI/2.,3.-15.*PI/16.];
        // d=r*(1−sqrt(1−s²)) on 0≤s≤1. Its moments are analytic;
        // ∫s*(1−sqrt(1−s²))^k = 1/((k+1)(k+2)).
        let integrate=|c:&[f64]|c[0]*h+c.iter().enumerate().map(|(i,a)|a*r.powi(i as i32+1)*j[i]).sum::<f64>();
        let volume=integrate(&area);
        let z_moment=area[0]*h*h/2.+area.iter().enumerate().map(|(i,a)|{
            a*r.powi(i as i32+1)*(h*j[i]+r/((i+1)*(i+2)) as f64)
        }).sum::<f64>();
        let local=o+x*(integrate(&mx)/volume)+y*(integrate(&my)/volume)+w.normal*(z_moment/volume);
        let p0=(0..n).map(|i|w.bottom[i].distance(w.bottom[(i+1)%n])).sum::<f64>();
        let pr=(0..n).map(|i|w.points(i)[2].distance(w.points((i+1)%n)[2])).sum::<f64>();
        let a=area[0]+area[0]+area[1]*r+area[2]*r*r+p0*h+r*(pr*Q+p0-pr);
        let place=b.placement.frame();
        let rot=|p:Vec3|place.x_axis*p.x+place.y_axis*p.y+place.normal*p.z;
        let mut lo=Vec3::new(f64::INFINITY,f64::INFINITY,f64::INFINITY);
        let mut hi=Vec3::new(f64::NEG_INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY);
        let mut extend=|p:Vec3|{lo=Vec3::new(lo.x.min(p.x),lo.y.min(p.y),lo.z.min(p.z));hi=Vec3::new(hi.x.max(p.x),hi.y.max(p.y),hi.z.max(p.z));};
        for i in 0..n{
            extend(rot(w.bottom[i]));
            let center=rot(w.bottom[i]+w.normal*h-w.mitres[i]*r);
            let aa=rot(w.mitres[i]*r);let bb=rot(w.normal*r);
            extend(center+aa);extend(center+bb);
            for (u,v) in [(aa.x,bb.x),(aa.y,bb.y),(aa.z,bb.z)]{
                let theta=v.atan2(u);
                for z in [theta,theta+PI,theta-PI]{
                    if z>0.&&z<Q{extend(center+aa*z.cos()+bb*z.sin())}
                }
            }
        }
        if !volume.is_finite()||volume<=0.||!a.is_finite()||a<=0.{return Err(bad("degenerate rim properties"))}
        Ok(measure::MassProperties{area:a,volume,centroid:rot(local),bounds:BoundingBox::new(lo,hi)})
    }
}

#[cfg(test)]
#[path="edge_fillet_rim_tests.rs"]
mod tests;
