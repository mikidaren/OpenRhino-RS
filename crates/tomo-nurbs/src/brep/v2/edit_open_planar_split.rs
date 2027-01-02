//! Two genuine planar sheet fragments: preserve source support, authored
//! line/arc masters, true notches and whole hole loops. No sampled boundaries.
use super::*;
const OP:&str="split_open_planar_sheet";
type Uv=[f64;2];
#[derive(Debug,Clone,PartialEq)]
pub struct SplitOpenSheet {
    pub negative:BrepBodyV2,
    pub positive:BrepBodyV2,
    pub evolution:TopologyEvolution,
}
#[derive(Clone)]
struct End{vertex:Vertex,uv:Uv}
#[derive(Clone)]
struct Use{edge:Edge,coedge:Coedge,a:End,z:End}
fn lift_uv(a:Uv,b:Uv,t:f64)->Uv{[a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t]}
fn between(a:f64,b:f64,t:f64)->f64{a+(b-a)*t}
fn range_part(r:ParameterRange,t0:f64,t1:f64)->ParameterRange{
    ParameterRange{min:between(r.min,r.max,t0),max:between(r.min,r.max,t1)}
}
fn restrict(u:&Use,t0:f64,t1:f64,a:End,z:End)->Use{
    if t0==0.&&t1==1.{return u.clone();}
    let mut edge=u.edge.clone();let mut coedge=u.coedge.clone();
    if coedge.orientation==Orientation::Forward{
        edge.start=a.vertex.id.clone();edge.end=z.vertex.id.clone();
        edge.domain=range_part(edge.domain,t0,t1);
    }else{
        edge.start=z.vertex.id.clone();edge.end=a.vertex.id.clone();
        edge.domain=range_part(edge.domain,1.-t1,1.-t0);
    }
    coedge.pcurve=match coedge.pcurve{
        PCurve2D::Line{domain,..}=>PCurve2D::Line{start:a.uv,end:z.uv,domain:range_part(domain,t0,t1)},
        PCurve2D::Arc{center,radius,angles,reversed}=>{
            let (lo,hi)=if reversed{(1.-t1,1.-t0)}else{(t0,t1)};
            PCurve2D::Arc{center,radius,angles:range_part(angles,lo,hi),reversed}
        }
        _=>unreachable!("native line/arc boundary restriction"),
    };
    Use{edge,coedge,a,z}
}
fn add_vertex(b:&mut BrepBodyV2,v:&Vertex){
    if !b.vertices.iter().any(|x|x.id==v.id){b.vertices.push(v.clone());}
}
fn source_loop<'a>(source:&'a BrepBodyV2,id:&LoopId)->R<&'a Loop>{
    source.loops.iter().find(|l|&l.id==id).ok_or_else(||unsupported(OP,"source loop missing"))
}
fn authored_use(source:&BrepBodyV2,id:&CoedgeId)->R<(Coedge,Edge,Vertex,Vertex)>{
    let c=source.coedges.iter().find(|c|&c.id==id).ok_or_else(||unsupported(OP,"source coedge missing"))?.clone();
    let e=source.edges.iter().find(|e|e.id==c.edge).ok_or_else(||unsupported(OP,"source edge missing"))?.clone();
    let (a,z)=if c.orientation==Orientation::Forward{(&e.start,&e.end)}else{(&e.end,&e.start)};
    let vertex=|id:&VertexId|source.vertices.iter().find(|v|&v.id==id).ok_or_else(||unsupported(OP,"source vertex missing")).cloned();
    Ok((c,e.clone(),vertex(a)?,vertex(z)?))
}
fn outer_uses(source:&BrepBodyV2,face:&Face)->R<Vec<Use>>{
    let rim=source_loop(source,face.outer_loop.as_ref().ok_or_else(||unsupported(OP,"source outer rim missing"))?)?;
    let uses=rim.coedges.iter().map(|id|{
        let (coedge,edge,a,z)=authored_use(source,id)?;
        let PCurve2D::Line{start,end,..}=coedge.pcurve else{return Err(unsupported(OP,"section currently needs a linear outer rim"));};
        if !matches!(edge.curve,Curve3D::Line{..}){return Err(unsupported(OP,"section currently needs original straight master curves"));}
        Ok(Use{coedge,edge,a:End{vertex:a,uv:start},z:End{vertex:z,uv:end}})
    }).collect::<R<Vec<_>>>()?;
    // Nonconvex rings can yield more than one connected fragment per
    // half-space; the convex path returns exactly two owned sheets.
    let mut orientation=0.;
    for i in 0..uses.len(){
        let a=uses[i].a.uv;let b=uses[i].z.uv;let c=uses[(i+1)%uses.len()].z.uv;
        let det=(b[0]-a[0])*(c[1]-b[1])-(b[1]-a[1])*(c[0]-b[0]);
        if det==0.{continue;}
        if orientation==0.{orientation=det.signum();}else if det.signum()!=orientation{return Err(unsupported(OP,"concave rim needs a multi-fragment arrangement"));}
    }
    if orientation==0.{return Err(unstable(OP,"degenerate source outer rim"));}
    Ok(uses)
}
fn hole_side(source:&BrepBodyV2,id:&LoopId,coeff:[f64;3],t:f64)->R<Option<usize>>{
    let [a,b,c]=coeff;
    let signed=|u:Uv|a.mul_add(u[0],b.mul_add(u[1],c));
    let mut lo=f64::INFINITY;let mut hi=f64::NEG_INFINITY;
    let mut include=|d:f64|{lo=lo.min(d);hi=hi.max(d);};
    for id in &source_loop(source,id)?.coedges{
        let (u,_,_,_)=authored_use(source,id)?;
        match u.pcurve{
            PCurve2D::Line{start,end,..}=>{include(signed(start));include(signed(end));}
            PCurve2D::Arc{center,radius,angles,..}=>{
                let middle=signed(center);let phi=b.atan2(a);
                let at=|theta:f64|middle+radius*(a*theta.cos()+b*theta.sin());
                include(at(angles.min));include(at(angles.max));
                // The analytic derivative extrema are theta = phi + k*pi.
                let lo_k=((angles.min-phi)/std::f64::consts::PI).ceil();
                let hi_k=((angles.max-phi)/std::f64::consts::PI).floor();
                if hi_k>=lo_k{
                    let radius_projection=radius*a.hypot(b);
                    if hi_k>lo_k{include(middle-radius_projection);include(middle+radius_projection);}
                    else{include(middle+if lo_k.rem_euclid(2.)==0.{radius_projection}else{-radius_projection});}
                }
            }
            _=>return Err(unsupported(OP,"hole separation needs native line or arc trim")),
        }
    }
    if hi< -t {Ok(Some(0))}else if lo>t{Ok(Some(1))}else{Ok(None)}
}
fn signed_uv(coeff:[f64;3],uv:Uv)->f64{coeff[0].mul_add(uv[0],coeff[1].mul_add(uv[1],coeff[2]))}
fn uv_at(c:&PCurve2D,t:f64)->R<Uv>{
    match *c{
        PCurve2D::Line{start,end,..}=>Ok(lift_uv(start,end,t)),
        PCurve2D::Arc{center,radius,angles,reversed}=>{
            let theta=if reversed{between(angles.max,angles.min,t)}else{between(angles.min,angles.max,t)};
            Ok([center[0]+radius*theta.cos(),center[1]+radius*theta.sin()])
        }
        _=>Err(unsupported(OP,"section requires an authored line or circular trim")),
    }
}
fn master_at(u:&Use,t:f64)->R<Vec3>{
    let d=u.edge.domain;
    let param=if u.coedge.orientation==Orientation::Forward{between(d.min,d.max,t)}else{between(d.max,d.min,t)};
    match u.edge.curve{
        Curve3D::Line{start,end}=>Ok(start+(end-start)*param),
        Curve3D::Arc{frame,radius,..}|Curve3D::Circle{frame,radius}=>Ok(frame.point_at(radius*param.cos(),radius*param.sin())),
        _=>Err(unsupported(OP,"section requires an authored line or circular master")),
    }
}
fn hole_uses(source:&BrepBodyV2,id:&LoopId)->R<Vec<Use>>{
    source_loop(source,id)?.coedges.iter().map(|cid|{
        let (coedge,edge,a,z)=authored_use(source,cid)?;
        let a=End{vertex:a,uv:uv_at(&coedge.pcurve,0.)?};
        let z=End{vertex:z,uv:uv_at(&coedge.pcurve,1.)?};
        Ok(Use{coedge,edge,a,z})
    }).collect()
}
fn clip_hole(source:&BrepBodyV2,id:&LoopId,coeff:[f64;3],frame:Plane,section:&[End],prefix:&str,t:f64,signed:&impl Fn(Vec3)->R<f64>)->R<[Vec<Use>;2]>{
    use super::super::curve_2d::{Curve2D,CurveSense2D,curve_events::{intersect_curves,PairEvents}};
    let line=Curve2D::Line{start:section[0].uv,end:section[1].uv};
    let mut parts:[Vec<Use>;2]=[vec![],vec![]];
    let mut intersections=0;
    for u in hole_uses(source,id)?{
        let (da,dz)=(signed_uv(coeff,u.a.uv),signed_uv(coeff,u.z.uv));
        if da.abs()<=t||dz.abs()<=t{return Err(unsupported(OP,"section through an authored hole vertex needs explicit endpoint arrangement"));}
        let mut roots=vec![];
        match u.coedge.pcurve{
            PCurve2D::Line{..}=>if da.signum()!=dz.signum(){roots.push(da/(da-dz));},
            PCurve2D::Arc{center,radius,angles,reversed}=>{
                let circle=Curve2D::Circle{center,radius,sense:CurveSense2D::Forward};
                let PairEvents::Points(events)=intersect_curves(line,circle)? else{return Err(unstable(OP,"line and circle cannot share a support"));};
                for hit in events{
                    let theta=hit.parameters[1];let tau=std::f64::consts::TAU;
                    let unwrapped=theta+((angles.min-theta)/tau).ceil()*tau;
                    if unwrapped>angles.max{continue;}
                    if hit.tangent||hit.at_endpoint[0]||(unwrapped-angles.min).abs()*radius<=t||(angles.max-unwrapped).abs()*radius<=t{
                        return Err(unsupported(OP,"tangent or endpoint hole section has no transverse notch"));
                    }
                    let frac=(unwrapped-angles.min)/(angles.max-angles.min);
                    roots.push(if reversed{1.-frac}else{frac});
                }
            }
            _=>return Err(unsupported(OP,"section requires native line or circular hole trims")),
        }
        roots.sort_by(f64::total_cmp);
        let mut stations=vec![(0.,u.a.clone())];
        for r in roots{
            if !(0.<r&&r<1.){return Err(unstable(OP,"invalid authored hole parameter"));}
            let uv=uv_at(&u.coedge.pcurve,r)?;
            let position=master_at(&u,r)?;
            if position.distance(frame.point_at(uv[0],uv[1]))>t||signed(position)?.abs()>t{
                return Err(unstable(OP,"hole intersection does not lie on both original master and section"));
            }
            stations.push((r,End{uv,vertex:Vertex{id:VertexId(format!("{prefix}/{intersections}")),position}}));
            intersections+=1;
        }
        stations.push((1.,u.z.clone()));
        for pair in stations.windows(2){
            let d=signed_uv(coeff,uv_at(&u.coedge.pcurve,(pair[0].0+pair[1].0)*0.5)?);
            let side=if d>t{1}else if d< -t{0}else{return Err(unstable(OP,"section degenerates into a hole trim"));};
            parts[side].push(restrict(&u,pair[0].0,pair[1].0,pair[0].1.clone(),pair[1].1.clone()));
        }
    }
    if intersections!=2{return Err(unsupported(OP,"hole needs exactly two transverse section events"));}
    // Each side of a simple convex hole has one directed retained chain. The
    // chain starts at its incoming cut lip and ends at its outgoing lip.
    for chain in &mut parts{
        let gap=(0..chain.len()).filter(|&i|chain[i].z.vertex.id!=chain[(i+1)%chain.len()].a.vertex.id).collect::<Vec<_>>();
        if gap.len()!=1{return Err(unsupported(OP,"multiple hole fragments require a general arrangement"));}
        let first=(gap[0]+1)%chain.len();chain.rotate_left(first);
    }
    Ok(parts)
}
type Renamed=Vec<(TopologyId,TopologyId)>;
fn append_part(b:&mut BrepBodyV2,rim:&mut Loop,u:&Use,prefix:&str,renamed:&mut Renamed){
    let mut edge=u.edge.clone();let mut coedge=u.coedge.clone();
    if b.edges.iter().any(|e|e.id==edge.id){
        let eid=EdgeId(format!("{prefix}/piece/{}",b.edges.len()));
        let cid=CoedgeId(format!("{prefix}/piece/{}",b.coedges.len()));
        renamed.push((TopologyId::Edge(edge.id.clone()),TopologyId::Edge(eid.clone())));
        renamed.push((TopologyId::Coedge(coedge.id.clone()),TopologyId::Coedge(cid.clone())));
        edge.id=eid.clone();coedge.id=cid;coedge.edge=eid;
    }
    rim.coedges.push(coedge.id.clone());b.coedges.push(coedge);b.edges.push(edge);
    add_vertex(b,&u.a.vertex);add_vertex(b,&u.z.vertex);
}
fn section_fraction(a:&End,z:&End,p:&End)->f64{
    let d=[z.uv[0]-a.uv[0],z.uv[1]-a.uv[1]];
    ((p.uv[0]-a.uv[0])*d[0]+(p.uv[1]-a.uv[1])*d[1])/(d[0]*d[0]+d[1]*d[1])
}
fn append_seam(b:&mut BrepBodyV2,rim:&mut Loop,a:&End,z:&End,section:&[End],prefix:&str,single:bool,t:f64)->R<()>{
    if a.vertex.position.distance(z.vertex.position)<=t{return Err(unstable(OP,"section lip collapses"));}
    let forward=section_fraction(&section[0],&section[1],a)<section_fraction(&section[0],&section[1],z);
    let (start,end)=if forward{(a,z)}else{(z,a)};
    let name=if single{format!("{prefix}/seam")}else{format!("{prefix}/seam/{}/{}",start.vertex.id.0,end.vertex.id.0)};
    let eid=EdgeId(name.clone());let cid=CoedgeId(name);
    b.edges.push(Edge{id:eid.clone(),start:start.vertex.id.clone(),end:end.vertex.id.clone(),curve:Curve3D::Line{start:start.vertex.position,end:end.vertex.position},domain:UNIT});
    b.coedges.push(Coedge{id:cid.clone(),edge:eid,twin:None,orientation:if forward{Orientation::Forward}else{Orientation::Reversed},pcurve:PCurve2D::Line{start:a.uv,end:z.uv,domain:UNIT}});
    rim.coedges.push(cid);add_vertex(b,&a.vertex);add_vertex(b,&z.vertex);Ok(())
}
fn materialize(source:&BrepBodyV2,face:&Face,id:BodyId,parts:Vec<Use>,holes:&[LoopId],crossed:&[Vec<Use>],crossings:&[End],prefix:&str,t:f64)->R<(BrepBodyV2,Renamed)>{
    let mut b=BrepBodyV2{schema:source.schema.clone(),id,placement:source.placement,shells:source.shells.clone(),faces:vec![face.clone()],loops:vec![],coedges:vec![],edges:vec![],vertices:vec![]};
    b.faces[0].inner_loops=holes.to_vec();
    let mut rim=Loop{id:face.outer_loop.clone().ok_or_else(||unsupported(OP,"source outer rim missing"))?,coedges:vec![]};
    let mut gaps=0;
    let mut renamed=vec![];
    for i in 0..parts.len(){
        let p=&parts[i];let next=&parts[(i+1)%parts.len()];
        append_part(&mut b,&mut rim,p,prefix,&mut renamed);
        if p.z.vertex.id!=next.a.vertex.id{
            gaps+=1;
            let start=&p.z;let end=&next.a;
            let mut chains=crossed.iter().collect::<Vec<_>>();
            chains.sort_by(|a,b|section_fraction(start,end,&a[0].a).total_cmp(&section_fraction(start,end,&b[0].a)));
            let mut prev=start.clone();let mut previous_t=0.;
            for chain in chains{
                let a=&chain[0].a;let z=&chain.last().unwrap().z;
                let (ta,tz)=(section_fraction(start,end,a),section_fraction(start,end,z));
                if !(previous_t<ta&&ta<tz&&tz<1.){return Err(unsupported(OP,"section lip order is not an unambiguous hole notch"));}
                append_seam(&mut b,&mut rim,&prev,a,crossings,prefix,false,t)?;
                for use_ in chain{append_part(&mut b,&mut rim,use_,prefix,&mut renamed);}
                prev=z.clone();previous_t=tz;
            }
            append_seam(&mut b,&mut rim,&prev,end,crossings,prefix,crossed.is_empty(),t)?;
        }
    }
    if gaps!=1{return Err(unstable(OP,"expected one interrupted section rim per fragment"));}
    b.loops.push(rim);
    for id in holes{
        let loop_=source_loop(source,id)?;
        b.loops.push(loop_.clone());
        for cid in &loop_.coedges{
            let (c,e,a,z)=authored_use(source,cid)?;
            b.coedges.push(c);b.edges.push(e);add_vertex(&mut b,&a);add_vertex(&mut b,&z);
        }
    }
    validate::validate(&b,t)?;
    Ok((b,renamed))
}
fn complete_interval_lineage(source:&BrepBodyV2,body:&BrepBodyV2,extras:Renamed,evolution:&mut TopologyEvolution)->R<()>{
    for (from,to) in extras{
        let origin=TopologyRef{body:source.id.clone(),entity:from};
        let target=TopologyRef{body:body.id.clone(),entity:to};
        evolution.created.retain(|p|p!=&target);
        if let Some(row)=evolution.split.iter_mut().find(|p|p.from==origin){row.into.push(target);}
        else if let Some(i)=evolution.preserved.iter().position(|p|p.from==origin){
            let preserved=evolution.preserved.remove(i);
            evolution.split.push(SplitTopology{from:origin,into:vec![preserved.to,target]});
        }else{return Err(unstable(OP,"derived arc interval lost its source lineage"));}
    }
    Ok(())
}
/// Cut a single open planar face with a world-space plane. Strictly transverse
/// convex line outer trims, wholly retained holes and transverse line/arc notches are handled
/// without reauthoring the support or original boundary masters.
pub fn split_open_planar_sheet(
    source:&BrepBodyV2,origin:Vec3,normal:Vec3,negative_id:BodyId,positive_id:BodyId,t:f64
)->R<SplitOpenSheet>{
    if !t.is_finite()||t<=0.||!finite(origin)||!finite(normal)||negative_id==positive_id||negative_id.0.is_empty()||positive_id.0.is_empty(){return Err(parameter("section","finite plane, positive tolerance and distinct output IDs required"));}
    let scale=max_abs(normal);if scale==0.{return Err(parameter("normal","expected nonzero direction"));}
    let n=Vec3::new(normal.x/scale,normal.y/scale,normal.z/scale).normalize();
    validate::validate(source,t)?;
    let ([shell],[face])=(source.shells.as_slice(),source.faces.as_slice())else{return Err(unsupported(OP,"one native open planar face required"));};
    if shell.kind!=ShellKind::Open||source.coedges.iter().any(|c|c.twin.is_some()){return Err(unsupported(OP,"one open planar sheet required"));}
    let Surface3D::Plane{frame}=face.surface else{return Err(unsupported(OP,"planar support required"));};
    let origin_on_chart=source.placement.world_point(frame.origin)?;
    let coeff=[source.placement.world_vector(frame.x_axis)?.dot(n),source.placement.world_vector(frame.y_axis)?.dot(n),(origin_on_chart-origin).dot(n)];
    // Gradient is in metres per native chart metre.
    if !coeff.iter().all(|v|v.is_finite()) {return Err(unstable(OP,"section chart coefficients are nonfinite"));}
    if coeff[0].hypot(coeff[1])<=f64::EPSILON{return Err(unsupported(OP,"section plane is parallel to source plane"));}
    let signed=|v:Vec3|->R<f64>{
        let d=(source.placement.world_point(v)?-origin).dot(n);
        if d.is_finite(){Ok(d)}else{Err(unstable(OP,"section cannot be evaluated at this world coordinate"))}
    };
    let sides=|d:f64| if d>t{Ok(1)}else if d< -t{Ok(0)}else{Err(unsupported(OP,"section passes through an outer vertex; use a transverse cut"))};
    let uses=outer_uses(source,face)?;
    let mut prefix="sheet-section".to_owned();
    while source.edges.iter().any(|e|e.id.0.starts_with(&prefix))||source.coedges.iter().any(|c|c.id.0.starts_with(&prefix))||source.vertices.iter().any(|v|v.id.0.starts_with(&prefix)){prefix.push('_');}
    let mut parts:[Vec<Use>;2]=[vec![],vec![]];let mut crossings=vec![];
    for u in &uses{
        let da=signed(u.a.vertex.position)?;let dz=signed(u.z.vertex.position)?;
        let sa=sides(da)?;let sz=sides(dz)?;
        if sa==sz{parts[sa].push(u.clone());continue;}
        let fraction=da/(da-dz);
        if !(0.<fraction&&fraction<1.){return Err(unstable(OP,"invalid transverse crossing"));}
        let q=End{vertex:Vertex{id:VertexId(format!("{prefix}/{}",crossings.len())),position:u.a.vertex.position+(u.z.vertex.position-u.a.vertex.position)*fraction},uv:lift_uv(u.a.uv,u.z.uv,fraction)};
        if signed(q.vertex.position)?.abs()>t{return Err(unstable(OP,"section crossing exceeds geometric tolerance"));}
        parts[sa].push(restrict(u,0.,fraction,u.a.clone(),q.clone()));
        parts[sz].push(restrict(u,fraction,1.,q.clone(),u.z.clone()));
        crossings.push(q);
    }
    if crossings.len()!=2{return Err(unsupported(OP,"section must cross exactly two outer edges"));}
    let mut holes=[vec![],vec![]];let mut crossed:[Vec<Vec<Use>>;2]=[vec![],vec![]];
    for (i,h) in face.inner_loops.iter().enumerate(){
        if let Some(side)=hole_side(source,h,coeff,t)?{holes[side].push(h.clone());}
        else{
            let [negative,positive]=clip_hole(source,h,coeff,frame,&crossings,&format!("{prefix}/hole/{i}"),t,&signed)?;
            crossed[0].push(negative);crossed[1].push(positive);
        }
    }
    let [a,b]=parts;
    let (negative,extra_negative)=materialize(source,face,negative_id,a,&holes[0],&crossed[0],&crossings,&prefix,t)?;
    let (positive,extra_positive)=materialize(source,face,positive_id,b,&holes[1],&crossed[1],&crossings,&prefix,t)?;
    let mut evolution=split_lineage(source,&negative,&positive);
    complete_interval_lineage(source,&negative,extra_negative,&mut evolution)?;
    complete_interval_lineage(source,&positive,extra_positive,&mut evolution)?;
    Ok(SplitOpenSheet{negative,positive,evolution})
}
