//! Native planar UV overlay. Lines in this chart are the actual authored
//! trims, not a display-derived approximation. Cells are whole trimmed faces.
use super::*;
use tomo_nurbs::brep::v2::{
    Face, Orientation, PCurve2D, Surface3D,
    curve_2d::line_arrangement::{arrange_lines, LineRegion},
};
use std::collections::BTreeSet;
#[path="brep_v2_diagrid_analytic.rs"]
mod analytic;

type Uv=[f64;2];
type Rings=Vec<Vec<Uv>>;
const T:f64=1e-9;
#[derive(Clone)]
pub(super) struct Pane {
    frame:Plane,
    placement:RigidPlacement,
    rings:Vec<Vec<ProfileSegment>>,
    reversed:bool,
}
pub(super) struct Rail { start:Vec3,end:Vec3,up:Vec3,arc:Option<ArcRail> }
struct ArcRail {frame:Plane,placement:RigidPlacement,center:Uv,radius:f64,start:f64,sweep:f64}
type RailKey=([u64;3],[u64;3],Option<[u64;3]>);
fn key(p:Vec3)->[u64;3]{[p.x,p.y,p.z].map(|x|{let q=(x/T).round();if q==0.{0}else{q.to_bits()}})}
fn rail_key(a:Vec3,b:Vec3,mid:Option<Vec3>)->RailKey{
    let (a,b)=(key(a),key(b));(a.min(b),a.max(b),mid.map(key))
}
pub(super) struct Layout { pub(super) panes:Vec<Pane>,pub(super) rails:Vec<Rail> }

fn loops(body:&BrepBodyV2,face:&Face)->Result<Rings>{
    face.outer_loop.iter().chain(&face.inner_loops).map(|lid| {
        let ring=body.loops.iter().find(|l|&l.id==lid).ok_or_else(||bad(&body.id.0,"missing facade trim loop"))?;
        ring.coedges.iter().map(|cid| {
            let use_=body.coedges.iter().find(|c|&c.id==cid).ok_or_else(||bad(&body.id.0,"missing facade trim edge"))?;
            let PCurve2D::Line{start,..}=use_.pcurve else{return Err(bad(&body.id.0,"native planar diagrid currently requires polygonal trims; circular/rational rims need analytic clipping"));};
            Ok(start)
        }).collect()
    }).collect()
}
fn edges(ring:&[Uv])->impl Iterator<Item=[Uv;2]>+'_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1)).map(|(a,b)|[a,b])
}
fn area(ring:&[Uv])->f64 {
    let p=ring[0];edges(ring).map(|[a,b]|(a[0]-p[0])*(b[1]-p[1])-(a[1]-p[1])*(b[0]-p[0])).sum::<f64>()*0.5
}
fn bounds(points:&[Uv])->[Uv;2] {
    points.iter().fold([[f64::INFINITY;2],[f64::NEG_INFINITY;2]],|mut b,p|{
        for j in 0..2{b[0][j]=b[0][j].min(p[j]);b[1][j]=b[1][j].max(p[j]);}b
    })
}
fn overlaps(a:[Uv;2],b:[Uv;2])->bool {
    (0..2).all(|i|a[0][i]<=b[1][i] && b[0][i]<=a[1][i])
}
fn inside(point:Uv,rings:&Rings)->bool {
    rings.iter().flat_map(|r|edges(r)).fold(false,|inside,[a,b]|
        inside ^ ((a[1]>point[1])!=(b[1]>point[1]) && point[0] < a[0]+(b[0]-a[0])*(point[1]-a[1])/(b[1]-a[1])))
}
fn region_rings(region:LineRegion)->Rings{
    std::iter::once(region.outer).chain(region.holes).map(|r|r.into_iter().map(|e|e.start).collect()).collect()
}
fn overlay(a:&Rings,b:&Rings)->Result<Vec<Rings>>{
    let mut lines=vec![];let mut masks=vec![];
    // Canonical line direction makes a shared grid edge produce the same
    // intersection witness regardless of which neighbor is being processed.
    for (rings,mask) in [(a,1_u8),(b,2_u8)]{
        for edge in rings.iter().flat_map(|r|edges(r)){
            let [mut a,mut b]=edge;
            if a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).is_gt(){std::mem::swap(&mut a,&mut b);}
            if a==b{continue;}
            lines.push([a,b]);masks.push(mask);
        }
    }
    Ok(arrange_lines(&lines)?.parity_regions(&masks,3)?.into_iter().map(region_rings).collect())
}
fn clip_cell(cell:Vec<Uv>,rims:&Rings,rim_edges:&[([Uv;2],[Uv;2])])->Result<Vec<Rings>>{
    let bbox=bounds(&cell);
    if !rim_edges.iter().any(|(_,b)|overlaps(bbox,*b)){
        if inside(cell[0],rims){return Ok(vec![vec![cell]]);}return Ok(vec![]);
    }
    overlay(rims,&vec![cell])
}
// Mitered physical clearance in metre-parametrized planar UV. Intersect the
// inward offset with the original region to guarantee no panel leaves it.
// Collapsed narrow rails consume the pane rather than substituting a mesh.
fn inset_ring(ring:&[Uv],d:f64)->Option<Vec<Uv>>{
    let n=ring.len();
    let normal=|a:Uv,b:Uv|{let x=b[0]-a[0];let y=b[1]-a[1];let len=x.hypot(y);[-y/len,x/len]};
    let mut out=vec![];
    for i in 0..n{
        let p=ring[i];let a=normal(ring[(i+n-1)%n],p);let b=normal(p,ring[(i+1)%n]);
        let denom=1.+a[0]*b[0]+a[1]*b[1];
        if denom<=1e-12{return None;}
        out.push([p[0]+d*(a[0]+b[0])/denom,p[1]+d*(a[1]+b[1])/denom]);
    }
    if area(&out)*area(ring)<=0. {return None;}
    for ([a,b],[c,d]) in edges(ring).zip(edges(&out)){
        if (b[0]-a[0])*(d[0]-c[0])+(b[1]-a[1])*(d[1]-c[1])<=T*T{return None;}
    }
    Some(out)
}
fn inset_regions(rings:&Rings,d:f64)->Result<Vec<Rings>>{
    if d==0.{return Ok(vec![rings.clone()]);}
    let Some(out)=rings.iter().map(|r|inset_ring(r,d)).collect::<Option<Rings>>()else{return Ok(vec![]);};
    overlay(rings,&out)
}
fn world(body:&BrepBodyV2,frame:Plane,p:Uv)->Result<Vec3>{
    Ok(body.placement.world_point(frame.point_at(p[0],p[1])).map_err(BrepV2Error::from)?)
}
fn reverse_segment(s:ProfileSegment)->ProfileSegment{
    match s{ProfileSegment::Line{start,end}=>ProfileSegment::Line{start:end,end:start},ProfileSegment::Arc{center,radius,start_angle,sweep_angle}=>ProfileSegment::Arc{center,radius,start_angle:start_angle+sweep_angle,sweep_angle:-sweep_angle}}
}
impl Pane {
    pub(super) fn body(&self,id:BodyId)->Result<BrepBodyV2>{
        let mut frame=self.frame;let mut rings=self.rings.clone();
        if self.reversed {
            frame.y_axis=-frame.y_axis;frame.normal=-frame.normal;
            for ring in &mut rings{
                for s in &mut *ring{
                    *s=match *s{
                        ProfileSegment::Line{mut start,mut end}=>{start[1]=-start[1];end[1]=-end[1];ProfileSegment::Line{start,end}},
                        ProfileSegment::Arc{mut center,radius,start_angle,sweep_angle}=>{center[1]=-center[1];ProfileSegment::Arc{center,radius,start_angle:-start_angle,sweep_angle:-sweep_angle}}
                    };
                }
                ring.reverse();for s in &mut *ring{*s=reverse_segment(*s);}
            }
        }
        let profile=PlanarProfile{frame,outer:rings.remove(0),holes:rings};
        let mut body=sweep_extrude::create_planar_srf(id,&profile,T)?;
        body.placement=self.placement;validate::validate(&body,T)?;Ok(body)
    }
}
impl Rail {
    pub(super) fn body(&self,node:&str,id:BodyId,width:f64,depth:f64)->Result<BrepBodyV2>{
        let Some(a)=&self.arc else{return native_beams::straight_member(node,id,self.start,self.end,native_beams::StraightSection::Rectangle{width,depth,up:self.up});};
        let inner=a.radius-width/2.;let outer=a.radius+width/2.;
        if inner<=T{return Err(bad(node,"curved facade rail width consumes its inner radius"));}
        let (lo,hi)=if a.sweep>0.{(a.start,a.start+a.sweep)}else{(a.start+a.sweep,a.start)};
        let point=|r:f64,t:f64|[a.center[0]+r*t.cos(),a.center[1]+r*t.sin()];
        let mut frame=a.frame;frame.origin=frame.origin-frame.normal*(depth/2.);
        let profile=PlanarProfile{frame,outer:vec![
            ProfileSegment::Arc{center:a.center,radius:outer,start_angle:lo,sweep_angle:hi-lo},
            ProfileSegment::Line{start:point(outer,hi),end:point(inner,hi)},
            ProfileSegment::Arc{center:a.center,radius:inner,start_angle:hi,sweep_angle:lo-hi},
            ProfileSegment::Line{start:point(inner,lo),end:point(outer,lo)},
        ],holes:vec![]};
        let mut body=sweep_extrude::create_extrude_profile(id,&profile,frame.normal*depth,T)?;
        body.placement=a.placement;validate::validate(&body,T)?;Ok(body)
    }
}
pub(super) fn layout(bodies:&[BrepBodyV2],u:usize,v:usize,inset:f64)->Result<Layout>{
    let mut out=Layout{panes:vec![],rails:vec![]};
    let mut seen=BTreeSet::new();
    for body in bodies {
        validate::validate(body,T)?;
        for face in &body.faces{
            let Surface3D::Plane{frame}=face.surface else{return Err(bad(&body.id.0,"native planar diagrid requires actual planar faces; use the separate analytic revolution path for revolved surfaces"));};
            let analytic=face.outer_loop.iter().chain(&face.inner_loops).filter_map(|id|body.loops.iter().find(|l|&l.id==id)).flat_map(|l|&l.coedges)
                .filter_map(|id|body.coedges.iter().find(|c|&c.id==id)).any(|c|matches!(c.pcurve,PCurve2D::Arc{..}));
            if analytic {analytic::append(body,face,frame,u,v,inset,&mut out,&mut seen)?;continue;}
            let mut rims=loops(body,face)?;
            if rims.is_empty(){return Err(bad(&body.id.0,"facade face requires an outer trim"));}
            // Normalize region traversal so each ring has material left.
            for (i,r) in rims.iter_mut().enumerate(){if (area(r)>0.)!=(i==0){r.reverse();}}
            let bb=bounds(&rims[0]);
            let rim_edges=rims.iter().flat_map(|r|edges(r)).map(|e|(e,bounds(&e))).collect::<Vec<_>>();
            let param=|i:i32,j:i32|[bb[0][0]+(bb[1][0]-bb[0][0])*i as f64/u as f64,bb[0][1]+(bb[1][1]-bb[0][1])*j as f64/v as f64];
            let up=body.placement.world_vector(frame.normal*(if face.orientation==Orientation::Forward{1.}else{-1.})).map_err(BrepV2Error::from)?;
            for i in 0..=u as i32{
                for j in 0..=v as i32{
                    if (i+j)%2!=0{continue;}
                    let cell=vec![param(i-1,j),param(i,j-1),param(i+1,j),param(i,j+1)];
                    for region in clip_cell(cell,&rims,&rim_edges)?{
                        for [a,b] in region.iter().flat_map(|ring|edges(ring)){
                            let a=world(body,frame,a)?;let b=world(body,frame,b)?;
                            if a.distance(b)>T && seen.insert(rail_key(a,b,None)){
                                if out.rails.len()>=MAX_EXACT_BLUEPRINT_BODIES{return Err(bad(&body.id.0,"native facade frame count exceeds document capacity"));}
                                out.rails.push(Rail{start:a,end:b,up,arc:None});
                            }
                        }
                        for pane in inset_regions(&region,inset)?{
                            if out.panes.len()>=MAX_EXACT_BLUEPRINT_BODIES{return Err(bad(&body.id.0,"native facade glass count exceeds document capacity"));}
                            out.panes.push(Pane{frame,placement:body.placement,rings:pane.iter().map(|ring|edges(ring).map(|[start,end]|ProfileSegment::Line{start,end}).collect()).collect(),reversed:face.orientation==Orientation::Reversed});
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}
