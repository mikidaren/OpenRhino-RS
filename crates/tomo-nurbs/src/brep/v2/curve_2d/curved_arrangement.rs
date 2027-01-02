//! Halfedges over original finite lines and circular supports.
use super::curve_events::{angular, domain, eval, intersect_curves, split_spans, Intersection, PairEvents};
use crate::brep::v2::projection::Dyadic;
use super::{deg, finite, Curve2D, CurveSense2D, Point2, R, LINE_EDIT_TOLERANCE as TOL, TAU};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

const OP: &str = "curved_arrangement";
const F: CurveSense2D = CurveSense2D::Forward;

#[derive(Debug, Clone)]
pub struct BoundarySpan {
    pub curve: Curve2D,
    pub source: usize,
    /// Original parameters in traversal order.
    pub parameters: [f64; 2],
}

#[derive(Debug, Clone)]
pub struct CurvedRegion {
    pub outer: Vec<BoundarySpan>,
    pub holes: Vec<Vec<BoundarySpan>>,
}

pub struct CurvedArrangement {
    pub regions: Vec<CurvedRegion>,
    edges: Vec<HalfEdge>,
    outgoing: Vec<Vec<usize>>,
    left: Vec<Option<usize>>,
}

impl CurvedArrangement {
    pub fn region_at(&self, point: Point2) -> R<Option<usize>> {
        if !finite(point) { return Ok(None); }
        for (i, region) in self.regions.iter().enumerate() {
            if locate(&region.outer, point, TOL)? != Location::Inside { continue; }
            let mut inside = true;
            for hole in &region.holes {
                if locate(hole, point, TOL)? != Location::Outside { inside = false; break; }
            }
            if inside { return Ok(Some(i)); }
        }
        Ok(None)
    }

    /// Classify actual circular/straight halfedges by source boundary parity.
    /// Each original boundary is a closed authored ring. This also identifies
    /// inner holes wholly enclosed inside a second region without sampling.
    pub fn parity_regions(&self,masks:&[Vec<usize>],required:&[usize],forbidden:&[usize])->R<Vec<CurvedRegion>> {
        let outside=self.regions.len();
        let mut neighbors=vec![Vec::<(usize,&[usize])>::new();outside+1];
        for i in (0..self.edges.len()).step_by(2) {
            let a=self.left[i].unwrap_or(outside);let b=self.left[i^1].unwrap_or(outside);
            let mask=masks.get(self.edges[i].span.source).ok_or_else(||deg(OP,"missing source parity mask"))?;
            if a==b {if !mask.is_empty(){return Err(deg(OP,"open curved parity boundary"));}continue;}
            neighbors[a].push((b,mask));neighbors[b].push((a,mask));
        }
        let mut labels=vec![None;outside+1];labels[outside]=Some(BTreeSet::<usize>::new());
        let mut queue=std::collections::VecDeque::from([outside]);
        while let Some(a)=queue.pop_front(){
            let here=labels[a].clone().unwrap_or_default();
            for &(b,mask) in &neighbors[a]{
                let mut target=here.clone();
                for &i in mask{if !target.remove(&i){target.insert(i);}}
                match &labels[b]{
                    None=>{labels[b]=Some(target);queue.push_back(b);}
                    Some(v) if *v!=target=>return Err(deg(OP,"inconsistent curved boundary parity")),
                    _=>{}
                }
            }
        }
        if labels.iter().any(Option::is_none){return Err(deg(OP,"unreachable curved parity region"));}
        let selected=(0..outside).filter(|&i|labels[i].as_ref().is_some_and(|v|required.iter().all(|x|v.contains(x))&&forbidden.iter().all(|x|!v.contains(x)))).collect();
        self.selected(&selected,true)
    }

    pub fn selected(&self, ids: &BTreeSet<usize>, combine: bool) -> R<Vec<CurvedRegion>> {
        if !combine {
            return Ok(ids.iter().filter_map(|&i| self.regions.get(i).cloned()).collect());
        }
        let chosen = |e: usize| self.left[e].is_some_and(|id| ids.contains(&id));
        let keep = (0..self.edges.len()).map(|e| chosen(e) && !chosen(e ^ 1)).collect::<Vec<_>>();
        Ok(regions(&self.edges, walk(&self.outgoing, &keep)?)?.0)
    }
}

fn delta(a: Point2, b: Point2) -> Point2 { [a[0] - b[0], a[1] - b[1]] }
fn dot(a: Point2, b: Point2) -> f64 { a[0].mul_add(b[0], a[1] * b[1]) }
fn cross(a: Point2, b: Point2) -> f64 { a[0].mul_add(b[1], -a[1] * b[0]) }
fn norm(a: Point2) -> f64 { a[0].hypot(a[1]) }

fn endpoints(c: Curve2D) -> R<[Point2; 2]> {
    let [lo, hi] = domain(c);
    let [a, b] = [eval(c, lo)?, eval(c, hi)?];
    Ok(match c {
        Curve2D::Arc { sense: CurveSense2D::Reversed, .. } => [b, a],
        _ => [a, b],
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Location { Inside, Outside, Boundary }

fn locate(ring: &[BoundarySpan], p: Point2, tol: f64) -> R<Location> {
    let mut inside = false;
    for span in ring {
        let c = span.curve;
        match c {
            Curve2D::Line { start: a, end: b } => {
                let d = delta(b,a);
                let m = delta(p,a);
                let side = cross(d,m);
                if side.abs() <= tol * norm(d) && (0. ..=dot(d,d)).contains(&dot(d,m)) {
                    return Ok(Location::Boundary);
                }
                if (a[1] > p[1]) != (b[1] > p[1]) && (side > 0.) == (b[1] > a[1]) {
                    inside = !inside;
                }
            }
            Curve2D::Arc { center, radius, min, max, .. } => {
                let d = delta(p, center);
                if (norm(d) - radius).abs() <= tol && angular(c, p).is_some() {
                    return Ok(Location::Boundary);
                }
                // A horizontal ray crosses a monotone circular subspan at most once.
                // Endpoints are half-open, including the analytic y-extrema.
                let mut cuts = vec![min];
                cuts.extend([FRAC_PI_2, 3. * FRAC_PI_2].into_iter().filter(|&t| min < t && t < max));
                cuts.push(max);
                for w in cuts.windows(2) {
                    let (a,b) = (eval(c,w[0])?,eval(c,w[1])?);
                    if (a[1] > p[1]) == (b[1] > p[1]) { continue; }
                    let gap = (radius - d[1].abs()).max(0.);
                    let x = gap.sqrt() * radius.sqrt() * (1. + d[1].abs() / radius).sqrt();
                    let m = w[0] + (w[1] - w[0]) * 0.5;
                    if center[0] + if (FRAC_PI_2..3. * FRAC_PI_2).contains(&m) { -x } else { x } > p[0] {
                        inside = !inside;
                    }
                }
            }
            _ => unreachable!("circles are cut at two authored subdivision parameters"),
        }
    }
    Ok(if inside { Location::Inside } else { Location::Outside })
}

impl CurvedRegion {
    pub fn area(&self) -> R<f64> {
        let mut result = area(&self.outer)?;
        for h in &self.holes { result += area(h)?; }
        Ok(result)
    }
}

fn area(ring: &[BoundarySpan]) -> R<f64> {
    let origin = endpoints(ring[0].curve)?[0];
    let mut sum = 0.;
    for span in ring {
        let [a,b] = endpoints(span.curve)?;
        sum += match span.curve {
            Curve2D::Line { .. } => cross(delta(a,origin), delta(b,origin)),
            Curve2D::Arc { center, radius, min, max, sense } =>
                cross(delta(center,origin), delta(b,a)) + radius*radius *
                if sense == F { max-min } else { min-max },
            _ => unreachable!(),
        };
    }
    if !sum.is_finite() { return Err(deg(OP, "unrepresentable signed boundary area")); }
    Ok(sum * 0.5)
}

struct HalfEdge { span: BoundarySpan }

fn walk(outgoing: &[Vec<usize>], keep: &[bool]) -> R<Vec<Vec<usize>>> {
    let mut next = vec![None; keep.len()];
    for row in outgoing {
        let Some(mut preceding) = row.iter().copied().rfind(|&e| keep[e]) else { continue };
        for &e in row {
            if keep[e ^ 1] { next[e ^ 1] = Some(preceding); }
            if keep[e] { preceding = e; }
        }
    }
    let mut seen = vec![false; keep.len()];
    let mut result = Vec::new();
    for start in 0..keep.len() {
        if !keep[start] || seen[start] { continue; }
        let mut cycle = Vec::new();
        let mut e = start;
        while !seen[e] {
            seen[e] = true;
            cycle.push(e);
            e = next[e].ok_or_else(|| deg(OP, "unclosed curved boundary"))?;
        }
        if e != start { return Err(deg(OP, "ambiguous boundary continuation")); }
        result.push(cycle);
    }
    Ok(result)
}

fn regions(edges: &[HalfEdge], loops: Vec<Vec<usize>>) -> R<(Vec<CurvedRegion>, Vec<Option<usize>>)> {
    let mut positive = Vec::<(CurvedRegion,f64)>::new();
    let mut negative = Vec::new();
    let mut left = vec![None; edges.len()];
    for cycle in loops {
        let ring = cycle.iter().map(|&e| edges[e].span.clone()).collect::<Vec<_>>();
        let a = area(&ring)?;
        if a > 0. {
            for e in cycle { left[e] = Some(positive.len()); }
            positive.push((CurvedRegion { outer: ring, holes: vec![] },a));
        } else if a < 0. {
            negative.push((ring,cycle));
        }
    }
    for (hole, cycle) in negative {
        let mut owner: Option<(usize,f64)> = None;
        for (i,(region,a)) in positive.iter().enumerate() {
            let mut inside = false;
            let mut outside = false;
            for e in &hole {
                // Test both a vertex and analytic midspan; a touching hole may
                // have vertices on its exterior's boundary.
                let [lo,hi] = domain(e.curve);
                for p in [endpoints(e.curve)?[0], eval(e.curve,lo+(hi-lo)*0.5)?] {
                    match locate(&region.outer,p,TOL)? {
                        Location::Inside => inside = true,
                        Location::Outside => outside = true,
                        Location::Boundary => (),
                    }
                }
            }
            if inside && !outside && owner.is_none_or(|(_,b)| *a < b) { owner = Some((i,*a)); }
        }
        if let Some((i,_)) = owner {
            for e in cycle { left[e] = Some(i); }
            positive[i].0.holes.push(hole);
        }
    }
    Ok((positive.into_iter().map(|(r,_)|r).collect(),left))
}

fn tangent(span: &BoundarySpan, p: Point2) -> (Point2, f64) {
    match span.curve {
        Curve2D::Line { start,end } => (delta(end,start),0.),
        Curve2D::Arc { center,radius,sense,.. } => {
            let [x,y] = delta(p,center);
            let sign = if sense == F { 1. } else { -1. };
            ([-y*sign,x*sign],sign/radius)
        }
        _ => unreachable!(),
    }
}

/// A bounded analytic graph for finite curves without coincident supports.
/// Coincident interval overlay is not implemented here; callers with all
/// linear input can use the independent line arrangement.
pub fn arrange_curves(curves: &[Curve2D]) -> R<CurvedArrangement> {
    arrange_with_endpoints(curves, &[])
}

#[derive(Clone, Copy)]
pub(in crate::brep::v2) struct AuthoredSpan {
    pub(in crate::brep::v2) poles: [Point2; 3],
    pub(in crate::brep::v2) endpoints: [Option<Point2>; 2],
}

fn side(a: Point2, b: Point2, p: Point2) -> Option<Ordering> {
    let d = |x,y| Dyadic::from_f64(x).ok()?.sub(Dyadic::from_f64(y).ok()?).ok();
    let x = d(b[0],a[0])?.mul(d(p[1],a[1])?).ok()?;
    let y = d(b[1],a[1])?.mul(d(p[0],a[0])?).ok()?;
    Some(x.sub(y).ok()?.significand.cmp(&0))
}

/// The two positive-weight control hulls occupy opposite closed
/// half-planes through a common literal endpoint and common pole tangent.
/// Each outer pole is strictly off the tangent, so each open span is
/// strictly on its own side. Only the shared endpoint can intersect.
fn separated_contact(a: AuthoredSpan, b: AuthoredSpan) -> Option<Point2> {
    for i in [0,2] {
        for j in [0,2] {
            let p = a.poles[i];
            let tangent = a.poles[1];
            if p != b.poles[j] || tangent == p || b.poles[1] == p { continue; }
            if side(p,tangent,b.poles[1])? != Ordering::Equal { continue; }
            let x = side(p,tangent,a.poles[2-i])?;
            let y = side(p,tangent,b.poles[2-j])?;
            if x != Ordering::Equal && x == y.reverse() { return Some(p); }
        }
    }
    None
}

/// Literal certified Bézier endpoints identify source vertices, independent
/// of the roundoff incurred by evaluating each adjacent circular support.
pub(in crate::brep::v2) fn arrange_with_endpoints(
    curves: &[Curve2D], authored: &[Option<AuthoredSpan>],
) -> R<CurvedArrangement> {
    let mut vertices = Vec::new();
    let mut keys = BTreeMap::new();
    let mut vertex = |p: Point2| {
        let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
        *keys.entry(key).or_insert_with(|| { vertices.push(p); vertices.len()-1 })
    };
    let mut cuts = vec![BTreeMap::<u64,usize>::new();curves.len()];
    let authored_at = |i: usize, t: f64| {
        let [lo, hi] = domain(curves[i]);
        let end = if t == lo { 0 } else if t == hi { 1 } else { return None; };
        authored.get(i)?.as_ref()?.endpoints[end]
    };
    let mut tangencies = BTreeSet::new();
    for (i,&a) in curves.iter().enumerate() {
        // Validate every input, including singleton graphs.
        split_spans(a,&[])?;
        for (j,&b) in curves.iter().enumerate().skip(i+1) {
            let certified = authored.get(i).copied().flatten().zip(authored.get(j).copied().flatten())
                .and_then(|(a,b)| separated_contact(a,b));
            let events = if let Some(point) = certified {
                // A proxy circle may report two roots here. Original poles
                // prove there is only this endpoint; a seam-split piece may
                // not contain it at all.
                let param = |i,c| domain(c).into_iter().find(|&t| authored_at(i,t)==Some(point));
                match (param(i,a),param(j,b)) {
                    (Some(t),Some(u)) => vec![Intersection {point,parameters:[t,u],tangent:true,at_endpoint:[true,true]}],
                    _ => Vec::new(),
                }
            } else { match intersect_curves(a,b)? {
                PairEvents::Points(events) => events,
                PairEvents::SharedSupport if matches!((a,b), (Curve2D::Arc { .. },Curve2D::Arc { .. })) => {
                    let [al,ah]=domain(a);
                    let [bl,bh]=domain(b);
                    if al.max(bl)<ah.min(bh) {
                        return Err(deg(OP, "overlapping circular support interval is not implemented"));
                    }
                    continue;
                }
                PairEvents::SharedSupport => {
                    {
                        if let (Curve2D::Line {start:p,end:q},Curve2D::Line {start:r,end:s}) = (a,b) {
                            // Collinear disjoint intervals still have independent
                            // source spans; a literal common end needs no overlay.
                            let axis=usize::from((q[1]-p[1]).abs()>(q[0]-p[0]).abs());
                            let (p,q,r,s)=(p[axis],q[axis],r[axis],s[axis]);
                            if p.min(q).max(r.min(s))>=p.max(q).min(r.max(s)) {continue;}
                        }
                    }
                    return Err(deg(OP, "coincident support interval overlay is not implemented"));
                }
            }};
            for hit in events {
                let a = authored_at(i, hit.parameters[0]);
                let b = authored_at(j, hit.parameters[1]);
                if a.zip(b).is_some_and(|(a,b)| a != b) {
                    return Err(deg(OP, "certified endpoints disagree at intersection"));
                }
                let v = vertex(a.or(b).unwrap_or(hit.point));
                for (source,t) in [(i,hit.parameters[0]),(j,hit.parameters[1])] {
                    let t = if t == 0. { 0. } else { t };
                    if cuts[source].insert(t.to_bits(),v).is_some_and(|old| old != v) {
                        return Err(deg(OP, "multiple events share one source parameter"));
                    }
                }
                if hit.tangent { tangencies.insert((v,i,j)); }
            }
        }
    }
    for (i,&c) in curves.iter().enumerate() {
        let [lo,hi] = domain(c);
        let first = if let Some(&v)=cuts[i].get(&lo.to_bits()) {v}
            else { vertex(match authored_at(i,lo) { Some(p) => p, None => eval(c,lo)? }) };
        cuts[i].insert(lo.to_bits(),first);
        if matches!(c,Curve2D::Circle{..}) {
            cuts[i].insert(TAU.to_bits(),first);
            let mid: f64 = std::f64::consts::PI;
            if !cuts[i].contains_key(&mid.to_bits()) {
                cuts[i].insert(mid.to_bits(),vertex(eval(c,mid)?));
            }
        } else if !cuts[i].contains_key(&hi.to_bits()) {
            cuts[i].insert(hi.to_bits(),vertex(match authored_at(i,hi) { Some(p) => p, None => eval(c,hi)? }));
        }
    }
    let mut edges = Vec::new();
    let mut outgoing = vec![Vec::new();vertices.len()];
    for (source,&c) in curves.iter().enumerate() {
        let params = cuts[source].keys().map(|k| f64::from_bits(*k)).collect::<Vec<_>>();
        for span in split_spans(c,&params)? {
            let mut parameters = span.interval;
            if matches!(span.curve,Curve2D::Arc{sense:CurveSense2D::Reversed,..}) { parameters.reverse(); }
            let [start,end]=parameters.map(|t|cuts[source][&t.to_bits()]);
            let e=edges.len();
            outgoing[start].push(e);
            outgoing[end].push(e+1);
            edges.push(HalfEdge{span:BoundarySpan{curve:span.curve,source,parameters}});
            parameters.reverse();
            edges.push(HalfEdge{span:BoundarySpan{curve:span.curve.reversed(),source,parameters}});
        }
    }
    for (v,ring) in outgoing.iter_mut().enumerate() {
        let p=vertices[v];
        // Horizontal tangent rays leave to the side indicated by curvature.
        // Keep the approaching +X ray at the end of the circular order.
        let sector = |d: Point2, k: f64| {
            if d[1] > 0. { 1 }
            else if d[1] < 0. { 3 }
            else if d[0] > 0. { if k < 0. { 4 } else { 0 } }
            else if k < 0. { 1 } else { 2 }
        };
        ring.sort_by(|&i,&j| {
            let (a,b)=(&edges[i].span,&edges[j].span);
            let ((u,ka),(w,kb))=(tangent(a,p),tangent(b,p));
            let tangent=tangencies.contains(&(v,a.source.min(b.source),a.source.max(b.source)));
            sector(u,ka).cmp(&sector(w,kb)).then_with(|| {
                if tangent && dot(u,w)>0. { return ka.total_cmp(&kb); }
                let sign=cross(u,w);
                if sign>0. {Ordering::Less} else if sign<0. {Ordering::Greater} else {ka.total_cmp(&kb)}
            })
        });
    }
    let mut keep=vec![true;edges.len()];
    for cycle in walk(&outgoing,&keep)? {
        let all=cycle.iter().copied().collect::<BTreeSet<_>>();
        for e in cycle { if all.contains(&(e^1)) {keep[e]=false;} }
    }
    let (regions,left)=regions(&edges,walk(&outgoing,&keep)?)?;
    Ok(CurvedArrangement{regions,edges,outgoing,left})
}

#[cfg(test)]
#[path="curved_arrangement_tests.rs"]
mod tests;

#[cfg(test)]
mod authored_contact_tests {
    use super::*;

    #[test]
    fn an_exact_separating_tangent_does_not_discard_real_near_tangent_roots() {
        let a=AuthoredSpan {poles:[[1.,0.],[1.,1.],[0.,1.]],endpoints:[Some([1.,0.]),Some([0.,1.])]};
        let b=|x| AuthoredSpan {poles:[[x-1.,0.],[x-1.,1.],[x,1.]],endpoints:[Some([x-1.,0.]),Some([x,1.])]};
        assert_eq!(separated_contact(a,b(2.)),Some([1.,0.]));
        let near=2.-1e-12;
        assert_eq!(separated_contact(a,b(near)),None);
        let circle=|x| Curve2D::Circle {center:[x,0.],radius:1.,sense:F};
        let PairEvents::Points(hits)=intersect_curves(circle(0.),circle(near)).unwrap()
            else {panic!("expected two true intersections");};
        assert_eq!(hits.len(),2);
        assert!(hits.iter().all(|hit|!hit.tangent));
    }
}
