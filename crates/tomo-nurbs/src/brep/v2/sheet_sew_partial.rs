//! Split a long authored straight boundary at exact witness vertices of an
//! overlapping straight boundary from another planar sheet. This changes
//! topology segmentation only: the original support and line geometry stay.
use super::*;
use crate::brep::v2::projection::Dyadic;

fn xyz(v:Vec3)->[f64;3]{[v.x,v.y,v.z]}
fn dominant(a:Vec3,b:Vec3)->usize{
    let d=xyz(b-a);(0..3).max_by(|&i,&j|d[i].abs().total_cmp(&d[j].abs())).unwrap_or(0)
}
fn collinear(a:Vec3,b:Vec3,p:Vec3)->Result<bool>{
    let k=dominant(a,b);let (a,b,p)=(xyz(a),xyz(b),xyz(p));
    let diff=|a,b|Dyadic::from_f64(a)?.sub(Dyadic::from_f64(b)?);
    let d=diff(b[k],a[k])?;let t=diff(p[k],a[k])?;
    for j in 0..3{
        if diff(p[j],a[j])?.mul(d)?.sub(diff(b[j],a[j])?.mul(t)?)?.significand!=0{return Ok(false);}
    }
    Ok(true)
}
fn push_interior(cuts:&mut Vec<Vec3>,a:Vec3,b:Vec3,p:Vec3){
    let k=dominant(a,b);let (a,b,pv)=(xyz(a)[k],xyz(b)[k],xyz(p)[k]);
    if a.min(b)<pv && pv<a.max(b) && !cuts.contains(&p){cuts.push(p);}
}
pub(super) fn normalize<'a>(mut panels:Vec<Cow<'a,BrepBodyV2>>,tol:f64)->Result<Vec<Cow<'a,BrepBodyV2>>>{
    let mut lines=vec![];let mut cuts=panels.iter().map(|b|vec![Vec::<Vec3>::new();b.edges.len()]).collect::<Vec<_>>();
    for (i,b) in panels.iter().enumerate(){
        for (j,e) in b.edges.iter().enumerate(){
            let Curve3D::Line{start,end}=e.curve else{return Err(invalid("partial seam requires a straight master"));};
            lines.push((i,j,start,end));
        }
    }
    for (i,&(a,ea,p,q)) in lines.iter().enumerate(){
        for &(b,eb,r,s) in &lines[i+1..]{
            if a==b{continue;}
            let k=dominant(p,q);let [p0,q0,r0,s0]=[p,q,r,s].map(|v|xyz(v)[k]);
            if p0.min(q0).max(r0.min(s0))>=p0.max(q0).min(r0.max(s0)){continue;}
            if !collinear(p,q,r)? || !collinear(p,q,s)? {continue;}
            push_interior(&mut cuts[a][ea],p,q,r);push_interior(&mut cuts[a][ea],p,q,s);
            push_interior(&mut cuts[b][eb],r,s,p);push_interior(&mut cuts[b][eb],r,s,q);
        }
    }
    if lines.len()+cuts.iter().flatten().map(Vec::len).sum::<usize>()>2048{
        return Err(invalid("split shared seam exceeds bounded edge budget"));
    }
    for (panel,cuts) in panels.iter_mut().zip(cuts){
        if cuts.iter().any(|v|!v.is_empty()){split(panel.to_mut(),cuts,tol)?;}
    }
    Ok(panels)
}
fn unique<T:Clone+Eq>(occupied:&mut Vec<T>,make:impl Fn(usize)->T)->T{
    let mut i=0;loop{let id=make(i);if !occupied.contains(&id){occupied.push(id.clone());return id;}i+=1;}
}
fn split(body:&mut BrepBodyV2,cuts:Vec<Vec<Vec3>>,tol:f64)->Result<()>{
    let Surface3D::Plane{frame}=body.faces[0].surface else{return Err(invalid("partial seam requires a planar carrier"));};
    let mut vertex_ids=body.vertices.iter().map(|v|v.id.clone()).collect::<Vec<_>>();
    let mut edge_ids=body.edges.iter().map(|e|e.id.clone()).collect::<Vec<_>>();
    let mut coedge_ids=body.coedges.iter().map(|c|c.id.clone()).collect::<Vec<_>>();
    let old_edges=std::mem::take(&mut body.edges);
    let old_uses=std::mem::take(&mut body.coedges);
    let mut loop_replacements=BTreeMap::<CoedgeId,Vec<CoedgeId>>::new();
    for (index,(edge,mut interior)) in old_edges.into_iter().zip(cuts).enumerate(){
        let usage=old_uses.iter().find(|c|c.edge==edge.id).ok_or_else(||invalid("missing partial seam use"))?;
        if interior.is_empty(){body.edges.push(edge);body.coedges.push(usage.clone());continue;}
        let Curve3D::Line{start,end}=edge.curve else{return Err(invalid("partial seam requires a straight master"));};
        let PCurve2D::Line{start:uv0,end:uv1,..}=usage.pcurve else{return Err(invalid("partial seam requires a straight trim"));};
        let (uv0,uv1)=if usage.orientation==Orientation::Forward{(uv0,uv1)}else{(uv1,uv0)};
        let k=dominant(start,end);
        interior.sort_by(|a,b|xyz(*a)[k].total_cmp(&xyz(*b)[k]));
        if xyz(start)[k]>xyz(end)[k]{interior.reverse();}
        let mut points=vec![start];points.extend(interior);points.push(end);
        let mut vertices=vec![edge.start.clone()];
        for &point in &points[1..points.len()-1]{
            let id=if let Some(v)=body.vertices.iter().find(|v|v.position==point){v.id.clone()}else{
                let id=unique(&mut vertex_ids,|i|VertexId(format!("join:split:v:{index}:{i}")));
                body.vertices.push(Vertex{id:id.clone(),position:point});id
            };
            vertices.push(id);
        }
        vertices.push(edge.end.clone());
        let uv=points.iter().map(|&p| {
            if p==start{return Ok(uv0);}if p==end{return Ok(uv1);}
            let t=(xyz(p)[k]-xyz(start)[k])/(xyz(end)[k]-xyz(start)[k]);
            let uv=std::array::from_fn(|j|(uv1[j]-uv0[j]).mul_add(t,uv0[j]));
            // Keep the literal shared 3D endpoint. Only the pcurve chart
            // coordinate is evaluated, with the existing planar tolerance.
            if frame.point_at(uv[0],uv[1]).distance(p)>tol{return Err(invalid("shared boundary point does not map to the source trim"));}
            Ok(uv)
        }).collect::<Result<Vec<_>>>()?;
        let count=points.len()-1;let mut masters=Vec::new();
        for i in 0..count{
            if points[i].distance(points[i+1])<=tol{return Err(invalid("partial seam contains a sub-tolerance segment"));}
            let id=if i==0{edge.id.clone()}else{unique(&mut edge_ids,|j|EdgeId(format!("join:split:e:{index}:{j}")))};
            body.edges.push(Edge{id:id.clone(),start:vertices[i].clone(),end:vertices[i+1].clone(),curve:Curve3D::Line{start:points[i],end:points[i+1]},domain:UNIT});masters.push(id);
        }
        let mut replacement=vec![];
        for step in 0..count{
            let i=if usage.orientation==Orientation::Forward{step}else{count-1-step};
            let (a,b)=if usage.orientation==Orientation::Forward{(uv[i],uv[i+1])}else{(uv[i+1],uv[i])};
            let id=if step==0{usage.id.clone()}else{unique(&mut coedge_ids,|j|CoedgeId(format!("join:split:c:{index}:{j}")))};
            body.coedges.push(Coedge{id:id.clone(),edge:masters[i].clone(),orientation:usage.orientation,twin:None,pcurve:PCurve2D::Line{start:a,end:b,domain:UNIT}});
            replacement.push(id);
        }
        loop_replacements.insert(usage.id.clone(),replacement);
    }
    for ring in &mut body.loops{
        ring.coedges=std::mem::take(&mut ring.coedges).into_iter().flat_map(|id|loop_replacements.remove(&id).unwrap_or_else(||vec![id])).collect();
    }
    // Revalidate every source after segmentation, before publishing one
    // combined shell. Geometric supports/placement remain untouched.
    validate::validate(body,tol)?;
    Ok(())
}
