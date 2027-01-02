//! Preserve true circular/arc aperture boundaries and annular mullions.
//! Exact line arrangements consolidate coincident grid/trim intervals before
//! the curved halfedge overlay. No circle is converted into chords.
use super::*;
use tomo_nurbs::brep::v2::curve_2d::{Curve2D,CurveSense2D,curved_arrangement::{arrange_curves,CurvedRegion}};
use std::f64::consts::{TAU,FRAC_PI_2};

type Curves=Vec<Vec<Curve2D>>;
const F:CurveSense2D=CurveSense2D::Forward;

fn source_rings(body:&BrepBodyV2,face:&Face)->Result<Curves>{
    let mut result=vec![];
    for lid in face.outer_loop.iter().chain(&face.inner_loops){
        let ring=body.loops.iter().find(|l|&l.id==lid).ok_or_else(||bad(&body.id.0,"missing facade analytic trim"))?;
        let mut curves=vec![];
        for cid in &ring.coedges{
            let c=body.coedges.iter().find(|c|&c.id==cid).ok_or_else(||bad(&body.id.0,"missing facade analytic edge"))?;
            match c.pcurve{
                PCurve2D::Line{start,end,..}=>curves.push(Curve2D::Line{start,end}),
                PCurve2D::Arc{center,radius,angles,..}=>{
                    let span=angles.max-angles.min;
                    if (span-TAU).abs()<=1e-12{curves.push(Curve2D::Circle{center,radius,sense:F});continue;}
                    let lo=angles.min.rem_euclid(TAU);let hi=lo+span;
                    if hi<=TAU{curves.push(Curve2D::Arc{center,radius,min:lo,max:hi,sense:F});}
                    else{
                        curves.push(Curve2D::Arc{center,radius,min:lo,max:TAU,sense:F});
                        let max=hi-TAU;if max>0.{curves.push(Curve2D::Arc{center,radius,min:0.,max,sense:F});}
                    }
                }
                _=>return Err(bad(&body.id.0,"planar facade trim requires genuine line or circular arc pcurves")),
            }
        }
        // Native full circle profiles carry two distinct arc masters and a
        // seam. Preserve their underlying analytic circle without introducing
        // duplicate coincident intervals in the arrangement.
        if let Some(Curve2D::Arc{center,radius,..})=curves.first().copied(){
            let lengths=curves.iter().map(|c|match *c{
                Curve2D::Arc{center:p,radius:r,min,max,..} if p==center&&r==radius=>Some(max-min),_=>None
            }).collect::<Option<Vec<_>>>();
            if lengths.is_some_and(|v|(v.iter().sum::<f64>()-TAU).abs()<1e-12){
                curves=vec![Curve2D::Circle{center,radius,sense:F}];
            }
        }
        result.push(curves);
    }
    if result.is_empty(){return Err(bad(&body.id.0,"analytic facade requires an outer rim"));}
    Ok(result)
}
fn point(c:Uv,r:f64,t:f64)->Uv{[c[0]+r*t.cos(),c[1]+r*t.sin()]}
fn curve_bounds(c:Curve2D)->[Uv;2]{
    match c{
        Curve2D::Line{start,end}=>bounds(&[start,end]),
        Curve2D::Circle{center,radius,..}=>[[center[0]-radius,center[1]-radius],[center[0]+radius,center[1]+radius]],
        Curve2D::Arc{center,radius,min,max,..}=>{
            let mut p=vec![point(center,radius,min),point(center,radius,max)];
            for t in [0.,FRAC_PI_2,2.*FRAC_PI_2,3.*FRAC_PI_2,TAU]{if min<=t&&t<=max{p.push(point(center,radius,t));}}
            bounds(&p)
        }
    }
}
fn line_ring(points:&[Uv])->Vec<Curve2D>{edges(points).map(|[start,end]|Curve2D::Line{start,end}).collect()}
fn as_polygon(c:&[Curve2D])->Option<Vec<Uv>>{
    c.iter().map(|c|match *c{Curve2D::Line{start,..}=>Some(start),_=>None}).collect()
}
// A convex polygon or complete circle has a monotonically nested
// mitered/inflated inset. The original boundary adds no material constraint.
fn convex_or_circle(r:&[Curve2D])->bool{
    if matches!(r,[Curve2D::Circle{..}]){return true;}
    let Some(p)=as_polygon(r)else{return false;};
    let sign=area(&p).signum();
    (0..p.len()).all(|i|{
        let (a,b,c)=(p[i],p[(i+1)%p.len()],p[(i+2)%p.len()]);
        sign*((b[0]-a[0])*(c[1]-b[1])-(b[1]-a[1])*(c[0]-b[0]))>=0.
    })
}
fn material_at(p:Uv,rings:&Curves)->Option<bool>{
    let mut inside_outer=false;
    for (i,r) in rings.iter().enumerate(){
        let hit=if let [Curve2D::Circle{center,radius,..}]=r.as_slice(){(p[0]-center[0]).hypot(p[1]-center[1])<*radius}
        else if let Some(poly)=as_polygon(r){inside(p,&vec![poly])}
        else{return None;};
        if i==0{inside_outer=hit;}else if hit{return Some(false);}
    }
    Some(inside_outer)
}
fn append_groups(groups:&Curves,cell:&[Uv],original:Option<&Curves>)->Result<Vec<CurvedRegion>>{
    let mut line_data=vec![];let mut line_labels=vec![];let mut curves=vec![];let mut masks=vec![];
    let mut all=groups.iter().collect::<Vec<_>>();
    let mut required=vec![0];let mut forbidden=(1..groups.len()).collect::<Vec<_>>();
    // Insets must never introduce glass outside the original source, even
    // when a very narrow concave corner changes offset topology.
    if let Some(original)=original{
        required.push(all.len());forbidden.extend(all.len()+1..all.len()+original.len());
        all.extend(original.iter());
    }
    required.push(all.len());let cell_ring=line_ring(cell);all.push(&cell_ring);
    for (group,ring) in all.into_iter().enumerate(){
        for &curve in ring{
            match curve{Curve2D::Line{start,end}=>{line_data.push([start,end]);line_labels.push(group);}
                _=>{curves.push(curve);masks.push(vec![group]);}}
        }
    }
    // Curved arrangement's line carriers must not overlap. Split all shared
    // finite line intervals on the exact line arrangement first; preserve
    // coincident boundary ownership by XOR of their actual group labels.
    for edge in arrange_lines(&line_data)?.split_edges(){
        let mut owners=BTreeSet::new();
        for span in edge.sources{let g=line_labels[span.source];if !owners.remove(&g){owners.insert(g);}}
        if !owners.is_empty(){
            curves.push(Curve2D::Line{start:edge.start,end:edge.end});masks.push(owners.into_iter().collect());
        }
    }
    Ok(arrange_curves(&curves)?.parity_regions(&masks,&required,&forbidden)?)
}
fn profiles(region:&CurvedRegion)->Vec<Vec<ProfileSegment>>{
    std::iter::once(&region.outer).chain(&region.holes).map(|r|r.iter().map(|e|segment(e.curve)).collect()).collect()
}
fn segment(curve:Curve2D)->ProfileSegment{
    match curve{
        Curve2D::Line{start,end}=>ProfileSegment::Line{start,end},
        Curve2D::Arc{center,radius,min,max,sense}=>ProfileSegment::Arc{center,radius,start_angle:if sense==F{min}else{max},sweep_angle:if sense==F{max-min}else{min-max}},
        Curve2D::Circle{center,radius,sense}=>ProfileSegment::Arc{center,radius,start_angle:0.,sweep_angle:if sense==F{TAU}else{-TAU}}
    }
}
fn inset_source(rings:&Curves,inset:f64)->Result<Curves>{
    if inset==0.{return Ok(rings.clone());}
    let mut out=vec![];
    for (i,r) in rings.iter().enumerate(){
        if let [Curve2D::Circle{center,radius,..}]=r.as_slice(){
            let radius=radius+if i==0{-inset}else{inset};
            if radius<=T{return Ok(vec![]);}
            out.push(vec![Curve2D::Circle{center:*center,radius,sense:F}]);
        }else if let Some(mut poly)=as_polygon(r){
            if (area(&poly)>0.)!=(i==0){poly.reverse();}
            let Some(offset)=inset_ring(&poly,inset)else{return Ok(vec![]);};
            out.push(line_ring(&offset));
        }else{
            return Err(bad("facade","nonzero glass inset on mixed line/arc rim requires a certified mixed-chain offset; use zero to keep its exact authored boundary"));
        }
    }
    Ok(out)
}
fn append_rail(body:&BrepBodyV2,frame:Plane,up:Vec3,segment:ProfileSegment,layout:&mut Layout,seen:&mut BTreeSet<RailKey>)->Result<()>{
    let (a,b,mid,arc)=match segment{
        ProfileSegment::Line{start,end}=>(world(body,frame,start)?,world(body,frame,end)?,None,None),
        ProfileSegment::Arc{center,radius,start_angle,sweep_angle}=>{
            let a=world(body,frame,point(center,radius,start_angle))?;
            let b=world(body,frame,point(center,radius,start_angle+sweep_angle))?;
            let mid=world(body,frame,point(center,radius,start_angle+sweep_angle/2.))?;
            (a,b,Some(mid),Some(ArcRail{frame,placement:body.placement,center,radius,start:start_angle,sweep:sweep_angle}))
        }
    };
    if arc.is_none()&&a.distance(b)<=T{return Ok(());}
    if seen.insert(rail_key(a,b,mid)){
        if layout.rails.len()>=MAX_EXACT_BLUEPRINT_BODIES{return Err(bad(&body.id.0,"native facade frame count exceeds document capacity"));}
        layout.rails.push(Rail{start:a,end:b,up,arc});
    }
    Ok(())
}
pub(super) fn append(body:&BrepBodyV2,face:&Face,frame:Plane,u:usize,v:usize,inset:f64,layout:&mut Layout,seen:&mut BTreeSet<RailKey>)->Result<()>{
    let rims=source_rings(body,face)?;
    let face_box=rims[0].iter().map(|&c|curve_bounds(c)).fold([[f64::INFINITY;2],[f64::NEG_INFINITY;2]],|mut a,b|{
        for i in 0..2{a[0][i]=a[0][i].min(b[0][i]);a[1][i]=a[1][i].max(b[1][i]);}a
    });
    let rim_boxes=rims.iter().flatten().map(|&c|curve_bounds(c)).collect::<Vec<_>>();
    let inset_rims=inset_source(&rims,inset)?;
    // Convex inner offsets and enlarged convex holes already constrain the
    // glass to the original material. Avoid redundant nested analytic
    // boundaries; irregular rims keep the explicit original intersection.
    let original=if rims.iter().all(|r|convex_or_circle(r)){None}else{Some(&rims)};
    let up=body.placement.world_vector(frame.normal*(if face.orientation==Orientation::Forward{1.}else{-1.})).map_err(BrepV2Error::from)?;
    let param=|i:i32,j:i32|[face_box[0][0]+(face_box[1][0]-face_box[0][0])*i as f64/u as f64,face_box[0][1]+(face_box[1][1]-face_box[0][1])*j as f64/v as f64];
    for i in 0..=u as i32{
        for j in 0..=v as i32{
            if (i+j)%2!=0{continue;}
            let cell=vec![param(i-1,j),param(i,j-1),param(i+1,j),param(i,j+1)];
            let b=bounds(&cell);
            let simple=(!rim_boxes.iter().any(|&x|overlaps(b,x))).then(||material_at(param(i,j),&rims)).flatten();
            let regions=match simple{
                Some(false)=>continue,
                Some(true)=>vec![vec![line_ring(&cell).into_iter().map(segment).collect::<Vec<_>>()]],
                None=>append_groups(&rims,&cell,None)?.iter().map(profiles).collect(),
            };
            for region in &regions{for &s in region.iter().flatten(){append_rail(body,frame,up,s,layout,seen)?;}}
            let panes=if inset==0.{regions}else if inset_rims.is_empty(){vec![]}else if let Some(inset_cell)=inset_ring(&cell,inset){
                append_groups(&inset_rims,&inset_cell,original)?.iter().map(profiles).collect()
            }else{vec![]};
            for rings in panes{
                if layout.panes.len()>=MAX_EXACT_BLUEPRINT_BODIES{return Err(bad(&body.id.0,"native facade glass count exceeds document capacity"));}
                layout.panes.push(Pane{frame,placement:body.placement,rings,reversed:face.orientation==Orientation::Reversed});
            }
        }
    }
    Ok(())
}
