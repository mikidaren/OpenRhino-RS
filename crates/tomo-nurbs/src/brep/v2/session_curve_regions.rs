//! Make durable native boundaries from picked analytic faces. Inputs stay unchanged.
use super::*;
use crate::brep::v2::{
    curve_2d::{curved_arrangement::{arrange_curves, arrange_with_endpoints, AuthoredSpan}, line_arrangement::arrange_lines},
    deterministic_curve_angles as angles,
    session_document::{effective_layer_state, DocumentGeometryV2, DocumentIdV2,
        DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2},
};
use std::f64::consts::FRAC_PI_2;

fn uv(plane: RigidPlacement, p: Vec3) -> Result<[f64; 2]> {
    let q = plane.local_point(p).map_err(BrepV2Error::from)?;
    if q.z.abs() > GEOMETRY_TOLERANCE {
        return Err(unsupported("region inputs must share one plane"));
    }
    Ok([q.x, q.y])
}
fn world(plane: RigidPlacement, p: [f64; 2]) -> Result<Vec3> {
    let local=Vec3::new(p[0],p[1],0.);
    let q=plane.world_point(local).map_err(BrepV2Error::from)?;
    let recovered=plane.local_point(q).map_err(BrepV2Error::from)?;
    if distance(local,recovered)? > GEOMETRY_TOLERANCE {
        return Err(unsupported("region boundary exceeds model precision at this location"));
    }
    Ok(q)
}

fn linear_region_plane(chart: KernelLocalPlaneV2, sources: &[Curve3D]) -> Result<Option<RigidPlacement>> {
    let chart = rigid_plane(chart)?;
    let mut points = Vec::new();
    for source in sources {
        match source {
            Curve3D::Line { start, end } => points.extend([*start, *end]),
            Curve3D::NurbsCurve { curve } if linear_polyline(curve) || curve.degree == 2 =>
                points.extend(curve.control_points.iter().map(|p| p.pos)),
            _ => return Err(unsupported("regions require finite lines or certified circular supports")),
        }
    }
    // Keep a usable authored chart so existing region witnesses replay unchanged.
    if points.iter().all(|&p| uv(chart, p).is_ok()) {
        return Ok(Some(chart));
    }

    // Anchor at a source endpoint, then use the longest baseline and the
    // widest triangle from that baseline instead of an arbitrary first pair.
    let origin = points[0];
    let offsets = || points.iter().copied().map(|p| p - origin);
    let x_axis = offsets().max_by(|a, b| a.dot(*a).total_cmp(&b.dot(*b))).unwrap().normalize();
    let normal = offsets().map(|v| x_axis.cross(v))
        .max_by(|a, b| a.dot(*a).total_cmp(&b.dot(*b))).unwrap().normalize();
    if normal == Vec3::zero() {
        return Ok(None); // Collinear inputs cannot enclose an area.
    }
    let y_axis = normal.cross(x_axis).normalize();
    let normal = x_axis.cross(y_axis);
    Ok(Some(RigidPlacement::try_from(Plane { origin, x_axis, y_axis, normal })
        .map_err(BrepV2Error::from)?))
}

fn linear_polyline(curve: &NurbsCurve) -> bool {
    curve.degree == 1 && curve.knots[curve.degree..=curve.control_points.len()]
        .windows(2).all(|k| k[0] < k[1])
}

fn planar(plane: RigidPlacement, source: &Curve3D) -> Result<Vec<Curve2D>> {
    let conic = match source {
        Curve3D::Line { start,end } => return Ok(vec![Curve2D::Line { start:uv(plane,*start)?,end:uv(plane,*end)? }]),
        Curve3D::Circle { frame,radius } => (*frame,*radius,None),
        Curve3D::Arc { frame,radius,angles } => (*frame,*radius,Some(*angles)),
        Curve3D::NurbsCurve { curve } if linear_polyline(curve) =>
        {
            let points = curve.control_points.iter().map(|p| uv(plane,p.pos)).collect::<Result<Vec<_>>>()?;
            return Ok(points.windows(2).map(|p| Curve2D::Line { start:p[0],end:p[1] }).collect());
        }
        _ => return Err(unsupported("regions require finite lines, linear polylines or circular supports")),
    };
    let (frame,radius,range)=conic;
    let base=plane.frame();
    if base.normal.cross(frame.normal).length()*radius > GEOMETRY_TOLERANCE {
        return Err(unsupported("circular source planes do not coincide"));
    }
    let center=uv(plane,frame.origin)?;
    let Some(range)=range else {return Ok(vec![Curve2D::Circle {center,radius,sense:CurveSense2D::Forward}])};
    let forward=base.normal.dot(frame.normal)>0.;
    let offset=if frame.x_axis==base.x_axis {0.} else {
        angles::bearing(frame.x_axis.dot(base.x_axis),frame.x_axis.dot(base.y_axis))
    };
    let phase=|at: f64| {
        let t=(offset+if forward{at}else{-at}).rem_euclid(TAU);
        if t==TAU {0.} else {t}
    };
    let (from,to)=if forward {(range.min,range.max)}else{(range.max,range.min)};
    // Lift each authored endpoint independently. Rebuilding the end from a
    // wrapped start plus sweep changes a shared endpoint by several ulps.
    let (start,end)=(phase(from),phase(to));
    for (original,local) in [(from,start),(to,end)] {
        let (s,c)=angles::sin_cos(original);
        let (ls,lc)=angles::sin_cos(local);
        let a=frame.point_at(radius*c,radius*s);
        let b=world(plane,[center[0]+radius*lc,center[1]+radius*ls])?;
        if distance(a,b)?>GEOMETRY_TOLERANCE {
            return Err(unsupported("arc endpoint cannot be preserved in the region plane"));
        }
    }
    let piece=|min,max|Curve2D::Arc{center,radius,min,max,sense:CurveSense2D::Forward};
    Ok(if start<end {vec![piece(start,end)]}
       else if start>end {
           if end==0. {vec![piece(start,TAU)]}
           else {vec![piece(start,TAU),piece(0.,end)]}
       } else {
           return Err(unsupported("arc endpoints cannot be distinguished in the region plane"));
       })
}

struct RationalPart {
    curve: Curve2D,
    authored: AuthoredSpan,
    span: rational_span::Span,
    fractions: [f64; 2],
}

impl RationalPart {
    fn parameter(&self, t: f64) -> f64 {
        let [lo, hi] = match self.curve { Curve2D::Arc { min, max, .. } => [min, max], _ => [0., 1.] };
        let [a, b] = self.fractions;
        let fraction = if t == lo { a } else if t == hi { b }
            else { (b - a).mul_add((t - lo) / (hi - lo), a) };
        self.span.parameter_at_fraction(fraction)
    }
}

fn rational_parts(plane: RigidPlacement, curve: &NurbsCurve) -> Result<Vec<RationalPart>> {
    use rational_span::Support;
    let spans = rational_span::spans(curve)
        .ok_or_else(|| unsupported("quadratic regions require certified circular or straight spans"))?;
    for p in &curve.control_points { uv(plane, p.pos)?; }
    let mut supports = Vec::<(Vec3, f64, Vec3, Vec3)>::new();
    let mut parts = Vec::new();
    for span in spans {
        let (start, end) = (uv(plane, span.start)?, uv(plane, span.end)?);
        let poles = [start, uv(plane, span.pole)?, end];
        match span.support {
            Support::Line { .. } => parts.push(RationalPart {
                curve: Curve2D::Line { start, end }, authored: AuthoredSpan { poles, endpoints: [Some(start), Some(end)] },
                span, fractions: [0., 1.],
            }),
            Support::Arc { center, radius, normal, .. } => {
                // A literal shared Bézier pole establishes adjacency. Reuse
                // the other support only if it certifies the whole next span.
                let common = supports.iter().find(|&&(c, r, a, b)| {
                    [a, b].iter().any(|p| *p == span.start || *p == span.end)
                        && span.supports_circle(c, r)
                });
                let (center, radius) = common.map_or((center, radius), |&(c, r, _, _)| (c, r));
                supports.push((center, radius, span.start, span.end));
                let center = uv(plane, center)?;
                let phase = |[x,y]: [f64; 2]| {
                    let p = angles::bearing(x-center[0], y-center[1]).rem_euclid(TAU);
                    if p == TAU || p == 0. { 0. } else { p }
                };
                let forward = normal.dot(plane.frame().normal) > 0.;
                let (start,end) = if forward { (start,end) } else { (end,start) };
                let (lo,hi) = (phase(start),phase(end));
                let fraction = |f| if forward { f } else { 1. - f };
                let mut part = |min,max,points,from,to| parts.push(RationalPart {
                    curve:Curve2D::Arc { center,radius,min,max,sense:CurveSense2D::Forward },
                    authored: AuthoredSpan { poles, endpoints: points }, span, fractions:[fraction(from),fraction(to)],
                });
                if lo < hi {
                    part(lo,hi,[Some(start),Some(end)],0.,1.);
                } else if hi == 0. && lo > 0. {
                    part(lo,TAU,[Some(start),Some(end)],0.,1.);
                } else if lo > hi {
                    let seam = (TAU-lo)/((TAU-lo)+hi);
                    let point = [radius+center[0],center[1]];
                    part(lo,TAU,[Some(start),Some(point)],0.,seam);
                    part(0.,hi,[Some(point),Some(end)],seam,1.);
                } else {
                    return Err(unsupported("quadratic arc endpoints cannot be distinguished"));
                }
            }
        }
    }
    Ok(parts)
}

// Independently authored charts can round the same *endpoint* differently.
// Canonicalize only original end-to-start pairs on one identical circle.
fn resolve_chart_seams(
    plane: RigidPlacement, sources: &[Curve3D], provenance: &[(usize,usize)], spans: &mut [Curve2D],
) -> Result<()> {
    struct End { source:usize, span:usize, t:f64, error:f64, world:Vec3 }
    let mut starts=Vec::new();
    let mut ends=Vec::new();
    let base=plane.frame();
    for (i,source) in sources.iter().enumerate() {
        let Curve3D::Arc{frame,radius,angles:range}=source else{continue;};
        let Some(first)=provenance.iter().position(|&(s,_)|s==i) else{continue;};
        let last=if provenance.get(first+1)==Some(&(i,1)){first+1}else{first};
        let (Curve2D::Arc{min,..},Curve2D::Arc{max,..})=(spans[first],spans[last]) else{unreachable!()};
        let offset=angles::bearing(frame.x_axis.dot(base.x_axis),frame.x_axis.dot(base.y_axis));
        let forward=frame.normal.dot(base.normal)>0.;
        let (from,to)=if forward {(range.min,range.max)} else {(range.max,range.min)};
        let endpoint=|span,t,phase:f64| {
            let (s,c)=angles::sin_cos(phase);
            End{source:i,span,t,world:frame.point_at(*radius*c,*radius*s),
                // Bound angular addition, turn reduction, and basis conversion
                // roundoff; this is not a geometric snap tolerance.
                error:f64::EPSILON*(offset.abs()+phase.abs()+TAU)*4.}
        };
        starts.push(endpoint(first,min,from));
        ends.push(endpoint(last,max,to));
    }
    let mut matches=Vec::new();
    let mut degree=vec![0usize;starts.len()];
    for (i,a) in ends.iter().enumerate() {
        let Curve3D::Arc {frame:fa,radius:ra,..}=sources[a.source] else{unreachable!()};
        let mut candidates=Vec::new();
        for (j,b) in starts.iter().enumerate() {
            let Curve3D::Arc {frame:fb,radius:rb,..}=sources[b.source] else{unreachable!()};
            if a.source!=b.source && fa.origin==fb.origin && ra==rb
                && (fa.x_axis!=fb.x_axis || fa.y_axis!=fb.y_axis)
                && fa.normal.cross(fb.normal).length() <= 8.*f64::EPSILON
                && (a.t-b.t).abs()<=a.error+b.error
                && distance(a.world,b.world)?<=GEOMETRY_TOLERANCE
            {
                candidates.push(j);
                degree[j]+=1;
            }
        }
        if let [j]=candidates.as_slice(){matches.push((i,*j));}
    }
    for (i,j) in matches {
        if degree[j]!=1 {continue;}
        let (a,b)=(&ends[i],&starts[j]);
        let phase=if a.source<b.source {a.t}else{b.t};
        let (Curve2D::Arc{min:lo,..},Curve2D::Arc{max:hi,..})=(spans[a.span],spans[b.span])else{unreachable!()};
        if !(lo<phase&&phase<hi) {continue;}
        if let Curve2D::Arc{max,..}=&mut spans[a.span] {*max=phase;}
        if let Curve2D::Arc{min,..}=&mut spans[b.span] {*min=phase;}
    }
    Ok(())
}

/// Circular Bézier arcs use exact rational weights; this is not a fit.
/// Roundoff in a shared control point must stay within model tolerance.
pub(super) fn boundary(plane: RigidPlacement, spans: Vec<Curve2D>, closed: bool) -> Result<Curve3D> {
    if spans.iter().all(|c| matches!(c,Curve2D::Line{..})) {
        return lifted_line_chain(spans.into_iter().map(Into::into).collect(),closed,|p| world(plane,p));
    }
    let mut poles = Vec::<ControlPoint>::new();
    let mut push = |start: Vec3, mid: Vec3, weight: f64, end: Vec3| -> Result<()> {
        if let Some(p) = poles.last() {
            if distance(p.pos,start)? > GEOMETRY_TOLERANCE {
                return Err(unsupported("native boundary endpoints do not meet"));
            }
        } else { poles.push(ControlPoint::new(start,1.)); }
        poles.push(ControlPoint::new(mid,weight));
        poles.push(ControlPoint::new(end,1.));
        Ok(())
    };
    for c in spans {
        match c {
            Curve2D::Line {start,end} => {
                let (a,b)=(world(plane,start)?,world(plane,end)?);
                push(a,a+(b-a)*0.5,1.,b)?;
            }
            Curve2D::Arc {center,radius,min,max,sense} => {
                let (from,to)=if sense==CurveSense2D::Forward {(min,max)} else {(max,min)};
                let n=((to-from).abs()/FRAC_PI_2).ceil() as usize;
                let on=|t,r| {
                    let (s,c)=angles::sin_cos(t);
                    world(plane,[center[0]+r*c,center[1]+r*s])
                };
                for i in 0..n {
                    let a=(to-from).mul_add(i as f64/n as f64,from);
                    let b=if i+1==n {to} else {(to-from).mul_add((i+1) as f64/n as f64,from)};
                    let w=angles::sin_cos((b-a)*0.5).1;
                    push(on(a,radius)?,on(a+(b-a)*0.5,radius/w)?,w,on(b,radius)?)?;
                }
            }
            _ => return Err(invalid("expected split analytic boundary")),
        }
    }
    if closed {
        let first=poles[0];
        let end=poles.last_mut().unwrap();
        if distance(first.pos,end.pos)? > GEOMETRY_TOLERANCE {
            return Err(unsupported("native region boundary does not close"));
        }
        *end=first;
    }
    let n=(poles.len()-1)/2;
    let mut knots=vec![0.;3];
    for i in 1..n {knots.extend([i as f64;2]);}
    knots.extend([n as f64;3]);
    Ok(Curve3D::NurbsCurve{curve:NurbsCurve::unchecked(2,knots,poles,closed)})
}

impl Staged<'_> {
    pub(super) fn retire_region_source(&mut self, id: &EntityIdV2) -> Result<()> {
        if self.pick_row(id)?.is_some() {
            self.retire_linked_pick(id)?;
        } else {
            self.claim(id)?;
            self.records.push(RecordDelta {
                id: id.clone(), before: self.session.entities.get(id).cloned(), after: None,
            });
        }
        Ok(())
    }

    fn apply_region_remainders(
        &mut self, id:&EntityIdV2, index:usize, prefix:&EntityIdV2, curves:Vec<Curve3D>,
    ) -> Result<()> {
        let mut remain=curves.into_iter();
        let row=self.pick_row(id)?.cloned();
        if let Some(first)=remain.next() {
            self.replace(id.clone(),first)?;
            for (part,curve) in remain.enumerate() {
                let out=EntityIdV2(format!("{}:remain:{}:{}",prefix.0,index+1,part+2));
                self.create(out.clone(),curve)?;
                if let Some(row)=&row {self.add_linked_pick(row,out,true)?;}
            }
            Ok(())
        } else {
            self.retire_region_source(id)
        }
    }

    pub(super) fn curve_boolean_regions(
        &mut self, sources: Vec<EntityIdV2>, picks: Vec<Vec3>, chart: KernelLocalPlaneV2, combine: bool,
        prefix: EntityIdV2, layer: Option<DocumentIdV2>, delete_input: RegionDeleteInput,
    ) -> Result<()> {
        valid_id(&prefix.0,"region output prefix")?;
        if sources.is_empty() || sources.iter().collect::<BTreeSet<_>>().len()!=sources.len() {
            return Err(invalid("expected distinct region input curves"));
        }
        let owner=match (self.session.document_graph(),layer) {
            (None,None)=>None,
            (Some(g),Some(layer))=>{
                let state=effective_layer_state(g,&layer)?;
                if state.locked || !state.visible {return Err(invalid("choose a writable output layer"));}
                Some(DocumentObjectV2{id:layer.clone(),name:String::new(),layer,owner:DocumentOwnerV2::Model,
                    mode:DocumentObjectModeV2::Normal, material:None,material_source:DocumentMaterialSourceV2::Layer,
                    geometry:DocumentGeometryV2::SessionEntity{id:prefix.clone()}})
            }
            _ => return Err(invalid("specify the output layer for an authored document")),
        };
        let source_curves=sources.iter().map(|id| {self.pick_row(id)?;self.source(id).cloned()}).collect::<Result<Vec<_>>>()?;
        let ellipse_knife = match source_curves.as_slice() {
            [ellipse,Curve3D::Line {start,end}] => ellipse_regions::basis(ellipse).map(|basis|(0,1,basis,*start,*end)),
            [Curve3D::Line {start,end},ellipse] => ellipse_regions::basis(ellipse).map(|basis|(1,0,basis,*start,*end)),
            _ => None,
        };
        if let Some((ellipse,knife,basis,start,end))=ellipse_knife {
            let plan=ellipse_regions::plan(&source_curves[ellipse],basis,start,end,&picks,combine,delete_input)?;
            if !plan.boundaries.is_empty() && delete_input==RegionDeleteInput::All {
                for id in sources {self.retire_region_source(&id)?;}
            } else {
                for (index,remainder) in [(ellipse, plan.ellipse_remainder),
                    (knife, plan.knife_interval.map(|cut|remaining(&source_curves[knife],vec![cut])).transpose()?)]
                {
                    if let Some(remainder)=remainder {
                        self.apply_region_remainders(&sources[index],index,&prefix,remainder)?;
                    }
                }
            }
            for (i,curve) in plan.boundaries.into_iter().enumerate() {
                let id=EntityIdV2(format!("{}:{}",prefix.0,i+1));
                self.create(id.clone(),curve)?;
                if let Some(owner)=&owner {self.add_linked_pick(owner,id,false)?;}
            }
            return Ok(());
        }
        let plane=match source_curves.iter().find_map(|c|match c{
            Curve3D::Circle{frame,..}|Curve3D::Arc{frame,..}=>Some(*frame),_=>None
        }) {
            Some(frame) => RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?,
            None => match linear_region_plane(chart, &source_curves)? {
                Some(placement) => placement,
                None => return Ok(()),
            },
        };
        let mut primitives=Vec::new();
        let mut provenance=Vec::new();
        let mut rational=Vec::new();
        for (i,c) in source_curves.iter().enumerate() {
            if let Curve3D::NurbsCurve { curve } = c {
                if curve.degree == 2 {
                    for part in rational_parts(plane, curve)? {
                        provenance.push((i, 0));
                        primitives.push(part.curve);
                        rational.push(Some(part));
                    }
                    continue;
                }
            }
            let parts=planar(plane,c)?;
            for (j,_) in parts.iter().enumerate() {
                provenance.push((i,j));
                rational.push(None);
            }
            primitives.extend(parts);
        }
        resolve_chart_seams(plane,&source_curves,&provenance,&mut primitives)?;
        let edges=primitives.len();
        if edges.saturating_mul(edges.saturating_sub(1))/2
            + edges.saturating_mul(picks.len()) > session_batch_types::MAX_BATCH_WORK {
            return Err(invalid("region intersection workload exceeds the native batch budget"));
        }
        let points=picks.into_iter().map(|p|{
            let q=plane.local_point(p).map_err(BrepV2Error::from)?;
            Ok([q.x,q.y])
        }).collect::<Result<Vec<_>>>()?;
        let mut selected=BTreeSet::new();
        let mut toggle=|id|{if !selected.remove(&id){selected.insert(id);}};
        let (loops, used)=if primitives.iter().all(|v|matches!(v,Curve2D::Line{..})){
            let lines=primitives.iter().map(|v|match *v{
                Curve2D::Line{start,end}=>[start,end],_=>unreachable!()
            }).collect::<Vec<_>>();
            let graph=arrange_lines(&lines)?;
            for p in points {if let Some(id)=graph.region_at(p){toggle(id);}}
            let selected=graph.selected_regions(&selected,combine);
            let used=selected.used_spans.into_iter().map(|s|(s.source,[s.from,s.to])).collect::<Vec<_>>();
            let loops=selected.regions.into_iter().flat_map(|r|
                std::iter::once(r.outer).chain(r.holes).map(|ring|ring.into_iter().map(|e|
                    Curve2D::Line{start:e.start,end:e.end}).collect::<Vec<_>>())).collect::<Vec<_>>();
            (loops, used)
        } else {
            let graph=if rational.iter().any(Option::is_some) {
                let endpoints = rational.iter().map(|p| p.as_ref().map(|p| p.authored)).collect::<Vec<_>>();
                arrange_with_endpoints(&primitives, &endpoints)?
            } else { arrange_curves(&primitives)? };
            for p in points {if let Some(id)=graph.region_at(p)?{toggle(id);}}
            let mut used=Vec::new();
            let loops=graph.selected(&selected,combine)?.into_iter().flat_map(|r|std::iter::once(r.outer).chain(r.holes))
                .map(|ring|ring.into_iter().map(|e|{used.push((e.source,e.parameters));e.curve}).collect()).collect();
            (loops, used)
        };
        if delete_input == RegionDeleteInput::All && !loops.is_empty() {
            for id in sources {
                self.retire_region_source(&id)?;
            }
        } else if delete_input == RegionDeleteInput::Used && !loops.is_empty() {
            let mut intervals=vec![Vec::new();sources.len()];
            for (primitive,[a,b]) in used {
                let (source,j)=provenance[primitive];
                if let Some(part) = &rational[primitive] {
                    let (a,b) = (part.parameter(a),part.parameter(b));
                    intervals[source].push([a.min(b),a.max(b)]);
                } else {
                    intervals[source].extend(source_interval(plane,&source_curves[source],j,primitives[primitive],a,b)?);
                }
            }
            for (index,id) in sources.into_iter().enumerate() {
                let intervals=std::mem::take(&mut intervals[index]);
                if intervals.is_empty() { continue; }
                self.apply_region_remainders(&id,index,&prefix,remaining(&source_curves[index],intervals)?)?;
            }
        }
        for (i,ring) in loops.into_iter().enumerate() {
            let id=EntityIdV2(format!("{}:{}",prefix.0,i+1));
            self.create(id.clone(),boundary(plane,ring,true)?)?;
            if let Some(owner)=&owner{self.add_linked_pick(owner,id,false)?;}
        }
        Ok(())
    }
}

// Convert the graph's directed span back to its original source domain.
fn source_interval(
    plane: RigidPlacement, c: &Curve3D, index: usize, primitive: Curve2D, a: f64, b: f64,
) -> Result<Vec<[f64; 2]>> {
    let normalized=|a:f64,b:f64|[a.min(b),a.max(b)];
    Ok(match c {
        Curve3D::Line { .. }=>vec![normalized(a,b)],
        Curve3D::NurbsCurve {curve}=>{
            let p=&curve.control_points[index..=index+1];
            let k=&curve.knots[index+1..=index+2];
            let scale=p[0].weight.max(p[1].weight);
            let (w0,w1)=(p[0].weight/scale,p[1].weight/scale);
            let map=|t:f64| {
                if t==0. {k[0]} else if t==1. {k[1]} else {
                    let f=(t*w0)/(t*w0+(1.-t)*w1);
                    (k[1]-k[0]).mul_add(f,k[0])
                }
            };
            vec![normalized(map(a),map(b))]
        }
        Curve3D::Arc{frame,angles:domain,..}=>{
            let Curve2D::Arc{min,max,..}=primitive else {unreachable!()};
            let forward=frame.normal.dot(plane.frame().normal)>0.;
            let (lo,hi)=(domain.min,domain.max);
            let parts=planar(plane,c)?;
            let wrap=parts.len()==2;
            let first_length=if let Curve2D::Arc{min,max,..}=parts[0]{max-min}else{unreachable!()};
            let Curve2D::Arc{min:original_min,..}=parts[index] else{unreachable!()};
            let map=|t:f64| {
                let offset=if index==0 {t-original_min} else {first_length+(t-original_min)};
                if forward {(lo+offset).clamp(lo,hi)}else{(hi-offset).clamp(lo,hi)}
            };
            let mapped=normalized(map(a),map(b));
            // Keep literal authored endpoints for a full cut.
            let mut result=mapped;
            if a.min(b)==min&&index==0 {result[usize::from(!forward)]=if forward{lo}else{hi};}
            if a.max(b)==max&&(index==1||!wrap) {result[usize::from(forward)]=if forward{hi}else{lo};}
            vec![result]
        }
        Curve3D::Circle{frame,..}=>{
            if a.min(b)==0. && a.max(b)==TAU {return Ok(vec![[0.,TAU]]);}
            let base=plane.frame();
            let offset=angles::bearing(base.x_axis.dot(frame.x_axis),base.x_axis.dot(frame.y_axis));
            let forward=frame.normal.dot(base.normal)>0.;
            let phase=|t:f64| {
                let t=if t==TAU {0.}else{t};
                let phase=(offset+if forward{t}else{-t}).rem_euclid(TAU);
                if phase==TAU{0.}else{phase}
            };
            let (start,end)=if forward{(phase(a.min(b)),phase(a.max(b)))}else{(phase(a.max(b)),phase(a.min(b)))};
            if start<end {vec![[start,end]]}
            else if start>end {
                if end==0. {vec![[start,TAU]]} else {vec![[start,TAU],[0.,end]]}
            }else{ return Err(unsupported("circular source cut cannot be distinguished")); }
        }
        _=>unreachable!(),
    })
}

fn remaining(source:&Curve3D,mut used:Vec<[f64;2]>) -> Result<Vec<Curve3D>> {
    let [lo,hi]=match source{
        Curve3D::Line{..}=>[0.,1.],
        Curve3D::Arc{angles,..}=>[angles.min,angles.max],
        Curve3D::Circle{..}=>[0.,TAU],
        Curve3D::NurbsCurve{curve}=>{let (a,b)=curve.domain();[a,b]},
        _=>unreachable!(),
    };
    used.sort_by(|a,b|a[0].total_cmp(&b[0]));
    let mut keep=Vec::new();
    let mut cursor=lo;
    for [a,b] in used {
        let (a,b)=(a.clamp(lo,hi),b.clamp(lo,hi));
        if !(a<b){return Err(unsupported("source interval cannot be distinguished"));}
        if cursor<a {keep.push([cursor,a]);}
        cursor=cursor.max(b);
    }
    if cursor<hi {keep.push([cursor,hi]);}
    if matches!(source,Curve3D::Circle{..}) && keep.len()>1
        && keep[0][0]==0. && keep.last().is_some_and(|r|r[1]==TAU)
    {
        let first=keep.remove(0);
        let last=keep.last_mut().unwrap();
        last[1]=TAU+first[1];
    }
    keep.into_iter().map(|[min,max]|Ok(match source {
        Curve3D::Line{start,end}=>Curve3D::Line{
            start:if min==0.{*start}else{start.lerp(*end,min)},
            end:if max==1.{*end}else{start.lerp(*end,max)},
        },
        Curve3D::Circle{frame,radius}|Curve3D::Arc{frame,radius,..}=>
            Curve3D::Arc{frame:*frame,radius:*radius,angles:ParameterRange{min,max}},
        Curve3D::NurbsCurve{curve}=>Curve3D::NurbsCurve{
            curve:curve.subcurve(min,max).map_err(BrepV2Error::from)?,
        },
        _=>unreachable!(),
    })).collect()
}

#[path = "session_curve_regions/rational_span.rs"]
mod rational_span;


#[path = "session_curve_regions/ellipse_regions.rs"]
mod ellipse_regions;
