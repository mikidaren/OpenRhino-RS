//! Source-evidenced recovery of line loops, distinct from strict DXF import.
use crate::exact_dxf_profile::ExactDxfProfileReport;
use serde::Serialize;
use std::collections::BTreeMap;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    sweep_extrude::{closed_polyline_profile, create_extrude_profile, validate_profile_rings, PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, Curve3D,
};
const NATIVE: f64 = 1e-9;

#[derive(Debug, thiserror::Error)]
pub enum DxfLineLoopError {
    #[error("line-loop tolerance must be finite and between 1 and 5 mm")]
    Tolerance,
    #[error("invalid source identity or nonfinite line endpoints")]
    Source,
    #[error("the source coordinate span cannot be indexed at the requested tolerance")]
    Index,
    #[error("native region could not be built: {0}")]
    Native(String),
}
#[derive(Debug, Clone, Serialize)]
pub struct DxfLineSource {
    pub source_record: usize,
    pub segment: usize,
    pub physical_line: usize,
    pub handle: Option<String>,
    pub layer: String,
    pub occurrence_path: Vec<usize>,
    pub start_metres: [f64; 3],
    pub end_metres: [f64; 3],
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct DxfLineEndpoint {pub source_index:usize,pub endpoint:usize}
#[derive(Debug, Clone, Serialize)]
pub struct DxfLineRepair {
    pub a:DxfLineEndpoint,pub b:DxfLineEndpoint,pub gap_metres:f64,
    pub joined_at_metres:[f64;3],pub displacement_a_metres:f64,pub displacement_b_metres:f64,
}
#[derive(Debug,Clone,Copy,Serialize)]
pub struct DxfDirectedLine{pub source_index:usize,pub reversed:bool}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize)]
#[serde(rename_all="snake_case")]
pub enum DxfLoopStatus{Closed,Open,Ambiguous,NonPlanar,InvalidProfile}
#[derive(Debug,Serialize)]
pub struct DxfLoopComponent{
    pub layer:String,pub status:DxfLoopStatus,pub lines:Vec<DxfDirectedLine>,
    pub repaired_vertices_metres:Vec<[f64;3]>,pub repairs:Vec<DxfLineRepair>,
    pub unresolved_endpoints:Vec<DxfLineEndpoint>,pub max_planarity_deviation_metres:Option<f64>,
    pub closed_profile:Option<PlanarProfile>,pub region_issue:Option<String>,
}
#[derive(Debug,Clone,Serialize)]
pub struct DxfLoopRegion{pub outer_component:usize,pub hole_components:Vec<usize>,pub profile:PlanarProfile}
#[derive(Debug,Serialize)]
pub struct DxfLineLoopReport{
    pub schema:&'static str,pub tolerance_metres:f64,pub source_omissions:usize,pub excluded_curves:usize,
    pub sources:Vec<DxfLineSource>,pub components:Vec<DxfLoopComponent>,pub regions:Vec<DxfLoopRegion>,
}
fn a(p:Vec3)->[f64;3]{[p.x,p.y,p.z]}
fn v(p:[f64;3])->Vec3{Vec3::new(p[0],p[1],p[2])}
fn endpoint(i:usize)->DxfLineEndpoint{DxfLineEndpoint{source_index:i/2,endpoint:i%2}}
fn finite(p:Vec3)->bool{a(p).iter().all(|x|x.is_finite())}
fn dist(a:Vec3,b:Vec3)->f64{let d=a-b;d.x.hypot(d.y).hypot(d.z)}
fn pair(points:&[Vec3], lo:usize, hi:usize,t:f64,pairs:&mut[Option<usize>], ambiguous:&mut[bool])->Result<(),DxfLineLoopError>{
    let mut exact=BTreeMap::<[u64;3],Vec<usize>>::new();
    for i in lo..hi {
        exact.entry(a(points[i]).map(|x|if x==0.{0}else{x.to_bits()})).or_default().push(i);
    }
    for group in exact.values(){
        match group.as_slice(){
            [i,j] if i/2!=j/2=>{pairs[*i]=Some(*j);pairs[*j]=Some(*i);}
            g if g.len()>2=>for &i in g{ambiguous[i]=true;},
            _=>()
        }
    }
    let index=|p:Vec3|->Result<[i64;3],DxfLineLoopError>{
        let mut key=[0;3];
        for (i,x) in a(p-points[lo]).into_iter().enumerate(){
            let q=(x/t).floor();
            if !q.is_finite()||q.abs()>=(1u64<<52) as f64{return Err(DxfLineLoopError::Index);}
            key[i]=q as i64;
        }
        Ok(key)
    };
    let mut cells=BTreeMap::<[i64;3],Vec<usize>>::new();
    let unresolved:Vec<_>=(lo..hi).filter(|&i|pairs[i].is_none()).collect();
    for &i in &unresolved{cells.entry(index(points[i])?).or_default().push(i);}
    let mut only=BTreeMap::new();
    for &i in &unresolved{
        if ambiguous[i]{continue;}
        let [x,y,z]=index(points[i])?;
        let mut candidate=None;
        'search:for xx in x-1..=x+1{for yy in y-1..=y+1{for zz in z-1..=z+1{
            if let Some(row)=cells.get(&[xx,yy,zz]){
                for &j in row {
                    if i/2==j/2 || dist(points[i],points[j])>t {continue;}
                    if candidate.is_some()||ambiguous[j]{ambiguous[i]=true; break 'search;}
                    candidate=Some(j);
                }
            }
        }}}
        if !ambiguous[i]{if let Some(j)=candidate{only.insert(i,j);}}
    }
    for (&i,&j) in &only {
        if !ambiguous[i]&&!ambiguous[j]&&only.get(&j)==Some(&i){pairs[i]=Some(j);}
        else {ambiguous[i]=true;}
    }
    Ok(())
}
fn at(points:&[Vec3],pairs:&[Option<usize>],i:usize)->Vec3{
    if let Some(j)=pairs[i]{let m=i.min(j);let n=i.max(j);points[m]+(points[n]-points[m])*0.5}else{points[i]}
}
fn loops(sources:&[DxfLineSource],points:&[Vec3],pairs:&[Option<usize>],ambiguous:&[bool])->Vec<DxfLoopComponent>{
    let mut visited=vec![false;sources.len()];
    let starts=(0..points.len()).filter(|i|pairs[*i].is_none()).chain(0..points.len());
    let mut out=vec![];
    for first in starts {
        if visited[first/2]{continue;}
        let mut current=first;
        let mut c=DxfLoopComponent{layer:sources[first/2].layer.clone(),status:DxfLoopStatus::Open,lines:vec![],repaired_vertices_metres:vec![],repairs:vec![],unresolved_endpoints:vec![],max_planarity_deviation_metres:None,closed_profile:None,region_issue:None};
        if pairs[first].is_none(){c.unresolved_endpoints.push(endpoint(first));}
        let closed=loop{
            visited[current/2]=true;
            c.lines.push(DxfDirectedLine{source_index:current/2,reversed:current%2!=0});
            c.repaired_vertices_metres.push(a(at(points,pairs,current)));
            let end=current^1;
            if let Some(next)=pairs[end] {
                let gap=dist(points[end],points[next]);
                if gap>0. {
                    let at=at(points,pairs,end);
                    c.repairs.push(DxfLineRepair{a:endpoint(end),b:endpoint(next),gap_metres:gap,joined_at_metres:a(at),displacement_a_metres:dist(points[end],at),displacement_b_metres:dist(points[next],at)});
                }
                if next==first{break true;}
                if visited[next/2]{break false;}
                current=next;
            }else{
                c.repaired_vertices_metres.push(a(points[end]));
                c.unresolved_endpoints.push(endpoint(end));break false;
            }
        };
        if closed{
            let world=c.repaired_vertices_metres.iter().copied().map(v).collect::<Vec<_>>();
            match closed_polyline_profile(&world,NATIVE){
                Ok((placement,mut profile))=>{
                    profile.frame=placement.frame();
                    c.max_planarity_deviation_metres=Some(world.iter().map(|p|((*p-profile.frame.origin).dot(profile.frame.normal)).abs()).fold(0.,f64::max));
                    match validate_profile_rings(&profile,NATIVE){
                        Ok(())=>{c.status=DxfLoopStatus::Closed;c.closed_profile=Some(profile);}
                        Err(e)=>{c.status=DxfLoopStatus::InvalidProfile;c.region_issue=Some(e.to_string());}
                    }
                }
                Err(e)=>{c.status=DxfLoopStatus::NonPlanar;c.region_issue=Some(e.to_string());}
            }
        }else if c.unresolved_endpoints.iter().any(|e|ambiguous[2*e.source_index+e.endpoint]){
            c.status=DxfLoopStatus::Ambiguous;
        }
        out.push(c);
    }
    out
}
fn hull(c:&DxfLoopComponent)->([f64;3],[f64;3]){
    let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
    for p in &c.repaired_vertices_metres{for i in 0..3{lo[i]=lo[i].min(p[i]);hi[i]=hi[i].max(p[i]);}}
    (lo,hi)
}
fn in_chart(points:&[[f64;3]],p:&PlanarProfile)->Option<Vec<ProfileSegment>>{
    let uv=points.iter().map(|&q|{
        let d=v(q)-p.frame.origin;
        (d.dot(p.frame.normal).abs()<=NATIVE).then(||[d.dot(p.frame.x_axis),d.dot(p.frame.y_axis)])
    }).collect::<Option<Vec<_>>>()?;
    Some(uv.iter().zip(uv.iter().cycle().skip(1)).map(|(&start,&end)|ProfileSegment::Line{start,end}).collect())
}
fn contained(outer:&PlanarProfile,inner:&DxfLoopComponent)->bool{
    let Some(ring)=in_chart(&inner.repaired_vertices_metres,outer) else{return false;};
    let mut p=outer.clone();p.holes.push(ring);validate_profile_rings(&p,NATIVE).is_ok()
}
fn uv0(p:&ProfileSegment)->[f64;2]{match *p{ProfileSegment::Line{start,..}=>start,_=>unreachable!()}}
fn boundaries_meet(left:&[ProfileSegment],right:&[ProfileSegment])->bool{
    fn orientation(p:[f64;2],q:[f64;2],r:[f64;2])->f64{(q[0]-p[0])*(r[1]-p[1])-(q[1]-p[1])*(r[0]-p[0])}
    let spans=|x:&ProfileSegment| match *x{ProfileSegment::Line{start,end}=>(start,end),_=>unreachable!()};
    for x in left{
        let(a,b)=spans(x);
        for y in right{
            let(c,d)=spans(y);
            if !(0..2).all(|i|a[i].min(b[i])<=c[i].max(d[i])+NATIVE&&c[i].min(d[i])<=a[i].max(b[i])+NATIVE){continue;}
            let ab=(b[0]-a[0]).hypot(b[1]-a[1])*NATIVE;
            let cd=(d[0]-c[0]).hypot(d[1]-c[1])*NATIVE;
            let separates=|u:f64,v:f64,t:f64|(u>t&&v>t)||(u< -t&&v< -t);
            if !separates(orientation(a,b,c),orientation(a,b,d),ab)
                && !separates(orientation(c,d,a),orientation(c,d,b),cd){return true;}
        }
    }
    false
}
fn area(p:&PlanarProfile)->f64{
    p.outer.iter().zip(p.outer.iter().cycle().skip(1)).map(|(x,y)|{let [x1,y1]=uv0(x);let [x2,y2]=uv0(y);x1*y2-x2*y1}).sum::<f64>().abs()*0.5
}
fn regions(components:&mut[DxfLoopComponent])->Vec<DxfLoopRegion>{
    let boxes=components.iter().map(hull).collect::<Vec<_>>();
    let mut order=(0..components.len()).filter(|&i|components[i].closed_profile.is_some()).collect::<Vec<_>>();
    order.sort_by(|&i,&j|components[i].layer.cmp(&components[j].layer).then(boxes[i].0[0].total_cmp(&boxes[j].0[0])).then(i.cmp(&j)));
    let mut owner=vec![None::<(usize,f64)>;components.len()];
    let mut bad=vec![false;components.len()];
    for (pos,&i) in order.iter().enumerate(){
        for &j in &order[pos+1..]{
            if components[i].layer!=components[j].layer||boxes[j].0[0]>boxes[i].1[0]+NATIVE{break;}
            if !(1..3).all(|k|boxes[j].0[k]<=boxes[i].1[k]+NATIVE&&boxes[i].0[k]<=boxes[j].1[k]+NATIVE){continue;}
            let p=components[i].closed_profile.as_ref().unwrap();let q=components[j].closed_profile.as_ref().unwrap();
            let Some(chart)=in_chart(&components[j].repaired_vertices_metres,p) else{continue;};
            if boundaries_meet(&p.outer,&chart){bad[i]=true;bad[j]=true;continue;}
            for (parent,child,profile) in [(i,j,p),(j,i,q)]{
                if (0..3).all(|k|boxes[child].0[k]>=boxes[parent].0[k]-NATIVE&&boxes[child].1[k]<=boxes[parent].1[k]+NATIVE)
                    && contained(profile,&components[child]){
                    let weight=area(profile);
                    if owner[child].is_none_or(|(_,a)|a>weight){owner[child]=Some((parent,weight));}
                }
            }
        }
    }
    let mut holes=vec![vec![];components.len()];
    for (i, parent) in owner.iter().enumerate(){if let Some((p,_))=parent{holes[*p].push(i);}}
    let mut out=vec![];
    for i in 0..components.len(){
        let Some(mut p)=components[i].closed_profile.clone() else{continue;};
        let mut depth=0;
        let mut current=i;
        let mut affected=bad[i]||holes[i].iter().any(|&h|bad[h]);
        while let Some((parent,_))=owner[current]{
            depth+=1;
            if depth>components.len(){affected=true;break;}
            affected|=bad[parent];current=parent;
        }
        if affected{
            components[i].region_issue=Some("near-touching, touching or crossing outlines are not unambiguous material regions".into());continue;
        }
        if depth%2!=0{continue;}
        for &h in &holes[i]{
            if let Some(ring)=in_chart(&components[h].repaired_vertices_metres,&p){p.holes.push(ring);}
        }
        match validate_profile_rings(&p,NATIVE){
            Ok(())=>out.push(DxfLoopRegion{outer_component:i,hole_components:holes[i].clone(),profile:p}),
            Err(e)=>components[i].region_issue=Some(e.to_string())
        }
    }
    out
}
pub fn recover_line_loops(report:&ExactDxfProfileReport,tolerance_mm:f64,layers:&[String])->Result<DxfLineLoopReport,DxfLineLoopError>{
    if !tolerance_mm.is_finite()||!(1. ..=5.).contains(&tolerance_mm){return Err(DxfLineLoopError::Tolerance);}
    let t=tolerance_mm*0.001;
    let table=report.source_records.iter().map(|r|(r.ordinal,r)).collect::<BTreeMap<_,_>>();
    let mut sources=vec![];
    let mut excluded_curves=0;
    for curve in &report.curves{
        let record=table.get(&curve.source_record).ok_or(DxfLineLoopError::Source)?;
        if !layers.is_empty()&&!layers.contains(&record.layer){continue;}
        let Curve3D::Line{start,end}=curve.curve else{excluded_curves+=1;continue;};
        if curve.boundary.is_some()||!matches!(record.kind.as_str(),"LINE"|"LWPOLYLINE"|"POLYLINE"){excluded_curves+=1;continue;}
        if !finite(start)||!finite(end)||start==end{return Err(DxfLineLoopError::Source);}
        sources.push(DxfLineSource{source_record:record.ordinal,segment:curve.segment,physical_line:record.line,handle:record.handle.clone(),layer:record.layer.clone(),occurrence_path:record.occurrence_path.clone(),start_metres:a(start),end_metres:a(end)});
    }
    sources.sort_by(|a,b|a.layer.cmp(&b.layer).then(a.source_record.cmp(&b.source_record)).then(a.segment.cmp(&b.segment)));
    let points=sources.iter().flat_map(|s|[v(s.start_metres),v(s.end_metres)]).collect::<Vec<_>>();
    let mut pairs=vec![None;points.len()];
    let mut ambiguous=vec![false;points.len()];
    let mut start=0;
    while start<sources.len(){
        let end=start+sources[start..].partition_point(|s|s.layer==sources[start].layer);
        pair(&points,2*start,2*end,t,&mut pairs,&mut ambiguous)?;
        start=end;
    }
    let mut components=loops(&sources,&points,&pairs,&ambiguous);
    let regions=regions(&mut components);
    Ok(DxfLineLoopReport{schema:"tomo.dxf-line-loops/1",tolerance_metres:t,source_omissions:report.source_records.iter().filter(|r|r.disposition=="omitted"&&(layers.is_empty()||layers.contains(&r.layer))).count(),excluded_curves,sources,components,regions})
}
pub fn extrude_loop_region(region:&DxfLoopRegion,id:BodyId,height_metres:f64)->Result<BrepBodyV2,DxfLineLoopError>{
    if !height_metres.is_finite()||height_metres<=0.{return Err(DxfLineLoopError::Native("positive finite height required".into()));}
    let native=|e:tomo_nurbs::brep::v2::BrepV2Error|DxfLineLoopError::Native(e.to_string());
    let body=create_extrude_profile(id,&region.profile,region.profile.frame.normal*height_metres,NATIVE).map_err(native)?;
    tomo_nurbs::brep::v2::validate::validate(&body,NATIVE).map_err(native)?;
    let volume=tomo_nurbs::brep::v2::measure::measure(&body).map_err(native)?.volume;
    if !volume.is_finite()||volume<=0.{return Err(DxfLineLoopError::Native("positive closed material volume required".into()));}
    Ok(body)
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{exact_curves::ExactDxfUnitPolicy, exact_dxf_profile::inspect_exact_dxf_geometry};
    use tomo_nurbs::brep::v2::session::KernelSessionV2;
    fn actual(edges:&[([f64;2],[f64;2])])->ExactDxfProfileReport{
        let mut src="0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n".to_owned();
        let theta=std::f64::consts::PI/6.;
        let at=|p:[f64;2]|[120000.15+p[0]*theta.cos()-p[1]*theta.sin(),-34500.23+p[0]*theta.sin()+p[1]*theta.cos()];
        for (i,(p,q)) in edges.iter().enumerate(){
            let [x1,y1]=at(*p);let [x2,y2]=at(*q);
            src+=&format!("0\nLINE\n5\n{:X}\n8\n0\n10\n{x1:.12}\n20\n{y1:.12}\n11\n{x2:.12}\n21\n{y2:.12}\n",100+i);
        }
        src+="0\nENDSEC\n0\nEOF\n";
        inspect_exact_dxf_geometry(src.as_bytes(),ExactDxfUnitPolicy::RequireInsunits).unwrap()
    }
    #[test]
    fn actual_rotated_gapped_outline_with_hole_is_native_and_cold(){
        let input=actual(&[
            ([4000.,3000.],[4000.,1.]),([0.,0.],[4000.,0.]),([0.,0.],[0.,3000.]),([4000.,3000.],[0.,3000.]),
            ([1000.,1000.],[2000.,1000.]),([2000.,1000.],[2000.,2000.]),([1000.,2000.],[2000.,2000.]),([1000.,2000.],[1000.,1000.]),
            ([5000.,0.],[6000.,0.]),([6000.,0.],[6000.,1000.]),([6000.,1000.],[5000.,1000.]),([5000.,1000.],[5000.,0.]),
        ]);
        assert_eq!(input.curves.len(),12);
        let report=recover_line_loops(&input,2.,&[]).unwrap();
        assert_eq!(report.regions.len(),2);
        let region=report.regions.iter().find(|r|r.hole_components.len()==1).unwrap();
        let repaired=&report.components[region.outer_component].repairs;
        assert_eq!(repaired.len(),1);
        assert!((repaired[0].gap_metres-0.001).abs()<1e-11);
        assert!((repaired[0].displacement_a_metres-0.0005).abs()<1e-11);
        assert_eq!(report.sources.len(),12);
        assert!(report.sources.iter().all(|s|s.handle.is_some()&&s.physical_line>0));
        let body=extrude_loop_region(region,BodyId("repaired".into()),3.).unwrap();
        let amount=tomo_nurbs::brep::v2::measure::measure(&body).unwrap().volume;
        assert!((amount-33.).abs()<0.004);
        let mut s=KernelSessionV2::new("repair").unwrap();
        s.import_bodies_atomic_at(0,vec![body]).unwrap();
        let cp=s.export_checkpoint_json().unwrap();
        let cold=KernelSessionV2::import_checkpoint_json("cold",&cp).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(),cp);
    }
    #[test]
    fn actual_open_gap_and_three_way_source_junction_are_not_fabricated(){
        let input=actual(&[
            ([0.,0.],[4000.,0.]),([4000.,8.],[4000.,3000.]),([4000.,3000.],[0.,3000.]),([0.,3000.],[0.,0.]),
            ([5000.,0.],[6000.,0.]),([6000.,0.],[6000.,1000.]),([6000.,0.],[7000.,1000.]),
        ]);
        let result=recover_line_loops(&input,5.,&[]).unwrap();
        assert!(result.regions.is_empty());
        assert!(result.components.iter().any(|c|c.status==DxfLoopStatus::Open));
        assert!(result.components.iter().any(|c|c.status==DxfLoopStatus::Ambiguous));
    }
}
