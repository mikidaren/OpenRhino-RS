//! Native rational intervals from certified points and finite line contacts.
use super::*;
use crate::{ControlPoint, NurbsCurve};

#[path = "session_exact_spline_point.rs"]
mod point;
#[path = "session_exact_spline_line.rs"]
mod line;
use line::{spline_line_events, LineContact, SplineLineError};
use point::{certify_saved_endpoint, certify_saved_piece, locate_spline_point, PointLocationError};

fn unsupported(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry { operation: "Split", reason: reason.into() }.into()
}

fn unresolved() -> KernelSessionErrorV2 {
    unsupported("spline split cannot be represented at model precision")
}

fn located(c: &NurbsCurve, point: Vec3) -> Result<f64> {
    locate_spline_point(c,point,GEOMETRY_TOLERANCE).map_err(|e| match e {
        PointLocationError::OffCurve => invalid("split point is outside the authored spline"),
        PointLocationError::Ambiguous => invalid("split point has multiple spline parameters"),
        PointLocationError::Unresolved => unsupported("could not isolate the spline point at model precision"),
    })
}

fn split(c: &NurbsCurve, u: f64) -> Result<(NurbsCurve,NurbsCurve)> {
    let p = c.degree;
    let k = c.knots.partition_point(|&v| v <= u)-1;
    let s = k+1-c.knots.partition_point(|&v| v < u);
    if s > p {
        // A full imported knot with coincident endpoint poles already has
        // two native sections; no insertion or new pole is needed.
        let right = k-p;
        let left = k-s+1;
        return Ok((
            NurbsCurve::new(p,c.knots[..left+p+1].to_vec(),c.control_points[..left].to_vec(),false)
                .map_err(BrepV2Error::from)?,
            NurbsCurve::new(p,c.knots[right..].to_vec(),c.control_points[right..].to_vec(),false)
                .map_err(BrepV2Error::from)?,
        ));
    }
    // Boehm refinement in affine Cartesian form. The positive weighted
    // blend is the same as interpolating w*P, but never scales a large world
    // origin by a weight. Copied poles keep their exact authored bits.
    let mut poles = c.control_points.clone();
    let mut knots = c.knots.clone();
    let seam = k-s;
    for pass in 0..p-s {
        let first = k-p+1+pass;
        let middle = (first..=seam).map(|i| {
            let alpha = (u-knots[i])/(knots[i+p]-knots[i]);
            let (a,b) = (poles[i-1],poles[i]);
            let w0 = (1.-alpha)*a.weight;
            let w1 = alpha*b.weight;
            let weight = w0+w1;
            let (a,b,t) = if w0 >= w1 { (a.pos,b.pos,w1/weight) } else { (b.pos,a.pos,w0/weight) };
            let d = b-a;
            let pos = Vec3::new(d.x.mul_add(t,a.x),d.y.mul_add(t,a.y),d.z.mul_add(t,a.z));
            ControlPoint::new(pos,weight)
        }).collect::<Vec<_>>();
        poles.splice(first..seam,middle);
        knots.insert(k+1+pass,u);
    }
    let last = seam+p;
    let mut left = knots[..=last].to_vec();
    left.push(u);
    let mut right = vec![u;p+1];
    right.extend_from_slice(&knots[last+1..]);
    Ok((
        NurbsCurve::new(p,left,poles[..=seam].to_vec(),false).map_err(BrepV2Error::from)?,
        NurbsCurve::new(p,right,poles[seam..].to_vec(),false).map_err(BrepV2Error::from)?,
    ))
}

fn interval(c: &NurbsCurve, [lo,hi]: [f64;2]) -> Result<NurbsCurve> {
    let (a,b) = c.domain();
    if !(a <= lo && lo < hi && hi <= b) { return Err(unresolved()); }
    let head = if hi == b { c.clone() } else { split(c,hi)?.0 };
    if lo == a { Ok(head) } else { Ok(split(&head,lo)?.1) }
}

fn append_clamped(tail: &NurbsCurve, head: &NurbsCurve, period: f64) -> Result<NurbsCurve> {
    let p = tail.degree;
    let t = tail.control_points.last().unwrap();
    let h = head.control_points.first().unwrap();
    if t.pos != h.pos { return Err(unresolved()); }
    let gauge = t.weight/h.weight;
    let mut poles = tail.control_points.clone();
    poles.extend(head.control_points.iter().skip(1).map(|p| crate::ControlPoint::new(p.pos,p.weight*gauge)));
    let mut knots = tail.knots[..tail.knots.len()-1].to_vec();
    knots.extend(head.knots[p+1..].iter().map(|&k| k+period));
    NurbsCurve::new(p,knots,poles,false).map_err(|_| unresolved())
}

fn extend_periodic(c: &NurbsCurve, left: bool, right: bool) -> Result<NurbsCurve> {
    let p = c.degree;
    let shift = c.control_points.len()-p;
    let (a,b) = c.domain();
    let period = b-a;
    let mut poles = Vec::new();
    let mut knots = Vec::new();
    if left {
        poles.extend_from_slice(&c.control_points[..shift]);
        knots.extend(c.knots[..shift].iter().map(|&k| k-period));
    }
    poles.extend_from_slice(&c.control_points);
    knots.extend_from_slice(&c.knots);
    if right {
        poles.extend_from_slice(&c.control_points[p..]);
        knots.extend(c.knots[c.knots.len()-shift..].iter().map(|&k| k+period));
    }
    NurbsCurve::new(p,knots,poles,false).map_err(|_| unresolved())
}

fn clamped(c: &NurbsCurve) -> bool {
    let (a,b) = c.domain();
    c.knots[..=c.degree].iter().all(|&u| u == a)
        && c.knots[c.control_points.len()..].iter().all(|&u| u == b)
}

// Refine only the first active knot to multiplicity p. Dropping the
// exterior prefix and duplicating the seam knot then clamps the original
// basis without resampling or changing any parameter in its domain.
fn clamp_start(c: &mut NurbsCurve) {
    let p=c.degree;
    let u=c.knots[p];
    let mut k=c.knots.partition_point(|&v|v<=u)-1;
    let multiplicity=k+1-c.knots.partition_point(|&v|v<u);
    for count in multiplicity..p {
        let first=k-p+1;
        let seam=k-count;
        let inserted=(first..=seam).map(|i| {
            let alpha=(u-c.knots[i])/(c.knots[i+p]-c.knots[i]);
            let (a,b)=(c.control_points[i-1],c.control_points[i]);
            let w0=(1.-alpha)*a.weight;
            let w1=alpha*b.weight;
            let weight=w0+w1;
            // Positive homogeneous blend, rebased at a stored pole so
            // the world origin is never multiplied by a new weight.
            let (anchor,other,ratio)=if w0>=w1 {(a.pos,b.pos,w1/weight)} else {(b.pos,a.pos,w0/weight)};
            let delta=other-anchor;
            let pos=Vec3::new(delta.x.mul_add(ratio,anchor.x),delta.y.mul_add(ratio,anchor.y),
                delta.z.mul_add(ratio,anchor.z));
            ControlPoint::new(pos,weight)
        }).collect::<Vec<_>>();
        c.control_points.splice(first..seam,inserted);
        c.knots.insert(k+1,u);
        k+=1;
    }
    let outside=k-p;
    c.knots[outside]=u;
    c.knots.drain(..outside);
    c.control_points.drain(..outside);
}

pub(in crate::brep::v2::session) fn clamp_spline_ends(c:&NurbsCurve) -> Result<NurbsCurve> {
    let p=c.degree;
    let n=c.control_points.len();
    let (a,b)=c.domain();
    let start=!c.knots[..=p].iter().all(|&v|v==a);
    let end=!c.knots[n..].iter().all(|&v|v==b);
    let mut result=c.clone();
    if start { clamp_start(&mut result); }
    if end {
        // Negation and reversal retain every represented knot exactly,
        // unlike reflecting them through a floating-point a+b sum.
        let reverse=|c:&mut NurbsCurve| {
            c.control_points.reverse();
            c.knots.reverse();
            for knot in &mut c.knots { *knot = -*knot; }
        };
        reverse(&mut result);
        clamp_start(&mut result);
        reverse(&mut result);
    }
    let fail=||BrepV2Error::UnsupportedGeometry {
        operation:"CloseCrv", reason:"clamped ends cannot preserve the authored curve at model precision".into(),
    };
    result.validate().map_err(|_| fail())?;
    if result.domain()!=(a,b) { return Err(fail().into()); }
    // Only poles whose support meets the endpoint knots were refined;
    // their support is entirely in the first/last p active spans.
    let spans=||c.knots[p..=n].windows(2).filter(|w|w[0]<w[1]);
    let head=start.then(||spans().take(p).last().unwrap()[1]);
    let tail=end.then(||spans().rev().take(p).last().unwrap()[0]);
    if let (Some(hi),Some(lo))=(head,tail) {
        if lo<=hi {
            certify_saved_piece(c,[a,b],&result,[a,b],GEOMETRY_TOLERANCE).map_err(|_| fail())?;
            return Ok(result);
        }
    }
    for range in head.map(|hi|[a,hi]).into_iter().chain(tail.map(|lo|[lo,b])) {
        certify_saved_piece(c,range,&result,range,GEOMETRY_TOLERANCE).map_err(|_| fail())?;
    }
    Ok(result)
}

fn certify(c: &NurbsCurve, original: [f64;2], saved: &NurbsCurve, represented: [f64;2]) -> Result<()> {
    certify_saved_piece(c,original,saved,represented,GEOMETRY_TOLERANCE).map_err(|_| unresolved())
}

fn wrapped_interval(c: &NurbsCurve, lo: f64, hi: f64) -> Result<NurbsCurve> {
    let (a,b) = c.domain();
    let period = b-a;
    let end = hi+period;
    let output = if clamped(c) {
        append_clamped(&interval(c,[lo,b])?,&interval(c,[a,hi])?,period)?
    } else {
        interval(&extend_periodic(c,false,true)?,[lo,end])?
    };
    certify(c,[lo,b],&output,[lo,b])?;
    certify(c,[a,hi],&output,[b,end])?;
    Ok(output)
}

fn saved(curve: NurbsCurve, from: Option<Vec3>, to: Option<Vec3>) -> Result<Curve3D> {
    if let Some(point) = from {
        certify_saved_endpoint(&curve,false,point,GEOMETRY_TOLERANCE).map_err(|_| unresolved())?;
    }
    if let Some(point) = to {
        certify_saved_endpoint(&curve,true,point,GEOMETRY_TOLERANCE).map_err(|_| unresolved())?;
    }
    let curve = Curve3D::NurbsCurve { curve };
    checked_import_curve(&curve)?;
    Ok(curve)
}

pub(super) fn split_points(c: &NurbsCurve, points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let cuts = points.iter().map(|&point| located(c,point).map(|u| (u,Some(point))))
        .collect::<Result<Vec<_>>>()?;
    split_stations(c,cuts)
}

/// Certified native visits to the continuation of an authored line.
pub(in crate::brep::v2::session) fn forward_spline_contacts(
    c: &NurbsCurve, inside: Vec3, endpoint: Vec3,
) -> Result<Vec<Vec3>> {
    line::spline_forward_line_points(c, inside, endpoint, GEOMETRY_TOLERANCE)
        .map_err(|e| match e {
            SplineLineError::Invalid => invalid("invalid spline or authored line support"),
            SplineLineError::Overlap => invalid("spline boundary overlaps the line continuation"),
            SplineLineError::Unresolved => BrepV2Error::UnsupportedGeometry {
                operation: "Extend",
                reason: "could not isolate the spline boundary contacts at model precision".into(),
            }.into(),
        })
}

fn line_stations(c: &NurbsCurve, cutters: &[&Curve3D]) -> Result<Vec<LineContact>> {
    let (a,b) = c.domain();
    let mut stations=Vec::new();
    for &cutter in cutters {
        let Curve3D::Line {start,end}=*cutter else{
            return Err(invalid("expected a finite straight spline cutter"));
        };
        let contacts=spline_line_events(c,start,end,GEOMETRY_TOLERANCE).map_err(|e|match e {
            SplineLineError::Invalid=>invalid("invalid spline or finite line cutter"),
            SplineLineError::Overlap=>invalid("the finite cutter overlaps a target spline interval"),
            SplineLineError::Unresolved=>unsupported("could not isolate spline and line contacts at model precision"),
        })?;
        stations.extend(contacts.into_iter().filter_map(|mut hit|{
            if c.closed && hit.u==b { hit.u=a; }
            (c.closed || (a<hit.u && hit.u<b)).then_some(hit)
        }));
    }
    stations.sort_by(|a,b|a.u.total_cmp(&b.u));
    // Distinct exact ratios are distinct roots, even if the authored
    // parameter has rounded to the same f64. Never silently swallow one.
    let mut unique: Vec<LineContact> = Vec::new();
    for hit in stations {
        if unique.iter().any(|previous|previous.same_root(&hit)) { continue; }
        if let Some(previous) = unique.last_mut().filter(|p|p.u==hit.u) {
            if previous.disjoint_root(&hit) { return Err(unresolved()); }
            previous.exact=previous.exact.or(hit.exact);
        } else {
            unique.push(hit);
        }
    }
    Ok(unique)
}

pub(super) fn split_lines(c: &NurbsCurve, cutters: &[&Curve3D], points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let stations = line_stations(c,cutters)?;
    let mut cuts=points.iter().map(|&p|located(c,p).map(|u|(u,Some(p)))).collect::<Result<Vec<_>>>()?;
    // Only identical authored parameters can collapse to one cut. The same
    // physical point on another visit still produces its own native section.
    for LineContact { u,.. } in stations {
        if !cuts.iter().any(|&(point_station,_)|point_station==u) { cuts.push((u,None)); }
    }
    split_stations(c,cuts)
}

type Station = (f64, Option<Vec3>);

struct SplitStations {
    cuts: Vec<Station>,
    wrap: Option<(Station, Station)>,
}

impl SplitStations {
    fn new(c: &NurbsCurve, mut cuts: Vec<Station>) -> Result<Self> {
        let (a,b) = c.domain();
        cuts.sort_by(|a,b| a.0.total_cmp(&b.0));
        if cuts.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err(invalid("duplicate spline cut parameter"));
        }
        let mut wrap = None;
        if c.closed {
            if cuts.len() < 2 { return Err(invalid("a closed spline split needs two distinct points")); }
            if cuts[0].0 == a { cuts.push((b,cuts[0].1)); }
            else { wrap = Some((*cuts.last().unwrap(),cuts[0])); }
        } else {
            if cuts.is_empty() || !(a < cuts[0].0 && cuts.last().unwrap().0 < b) {
                return Err(invalid("split point is not strictly interior"));
            }
            cuts.insert(0,(a,None));
            cuts.push((b,None));
        }
        Ok(Self { cuts, wrap })
    }

    fn source_parts(&self, c: &NurbsCurve, contacts: &[LineContact]) -> Vec<Vec<point::TrimRange>> {
        let (a,b) = c.domain();
        let enclosure = |u: f64| {
            if u == a || u == b { [u,u] }
            else {
                let i = contacts.binary_search_by(|hit| hit.u.total_cmp(&u)).unwrap();
                contacts[i].ownership_range()
            }
        };
        let mut out = self.cuts.windows(2)
            .map(|w| vec![[enclosure(w[0].0),enclosure(w[1].0)]])
            .collect::<Vec<_>>();
        if let Some(((lo,_),(hi,_))) = self.wrap {
            out.push(vec![[enclosure(lo),[b,b]],[[a,a],enclosure(hi)]]);
        }
        out
    }

    fn materialize(&self, c: &NurbsCurve, keep: impl Fn(usize)->bool) -> Result<Vec<Curve3D>> {
        // A picked periodic seam is an interior station of one extended lap.
        // Clamp both output ends exactly as at the other cuts, not by sampling.
        let periodic = if c.closed && self.wrap.is_none() && !clamped(c)
            && (0..self.cuts.len()-1).any(&keep)
        {
            Some(extend_periodic(c,true,true)?)
        } else { None };
        let mut out = Vec::with_capacity(self.cuts.len());
        for (_,w) in self.cuts.windows(2).enumerate().filter(|(i,_)| keep(*i)) {
            let [(lo,from),(hi,to)] = [w[0],w[1]];
            let range = [lo,hi];
            let piece = interval(periodic.as_ref().unwrap_or(c),range)?;
            certify(c,range,&piece,range)?;
            out.push(saved(piece,from,to)?);
        }
        if let Some(((lo,from),(hi,to))) = self.wrap.filter(|_|keep(self.cuts.len()-1)) {
            out.push(saved(wrapped_interval(c,lo,hi)?,from,to)?);
        }
        Ok(out)
    }
}

fn split_stations(c: &NurbsCurve, cuts: Vec<Station>) -> Result<Vec<Curve3D>> {
    SplitStations::new(c,cuts)?.materialize(c, |_| true)
}

pub(super) fn trim_lines(c: &NurbsCurve, cutters: &[&Curve3D], picks: &[Vec3]) -> Result<Vec<Curve3D>> {
    let contacts = line_stations(c,cutters)?;
    let cuts = contacts.iter().map(|hit|(hit.u,None)).collect();
    let stations = SplitStations::new(c,cuts)?;
    let source = stations.source_parts(c,&contacts);
    let mut discard = vec![false;source.len()];
    for &pick in picks {
        let part = point::nearest_split_part(c,&source,pick)
            .map_err(|_|invalid("the Trim pick does not uniquely identify a spline interval"))?;
        discard[part] = true;
    }
    stations.materialize(c,|i|!discard[i])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(x: f64,y: f64) -> Vec3 { Vec3::new(13.+x,-4.+0.6*y,7.+0.8*y) }

    fn curve(p: usize, knots: &[f64], poles: &[(Vec3,f64)], closed: bool) -> NurbsCurve {
        NurbsCurve::new(p,knots.to_vec(),poles.iter().map(|&(p,w)| ControlPoint::new(p,w)).collect(),closed).unwrap()
    }

    fn nurbs(c: &Curve3D) -> &NurbsCurve {
        let Curve3D::NurbsCurve { curve } = c else { panic!("native NURBS required") };
        curve
    }

    #[test]
    fn saved_open_pieces_keep_knot_domains_and_unchanged_authored_poles() {
        let c = curve(3,&[-3.,-3.,-3.,-3.,0.25,7.,7.,7.,7.],&[
            (p(0.,0.),0.8),(p(1.,2.),0.5),(p(3.,1.),1.),(p(4.,-1.),0.75),(p(6.,1.),2.)
        ],false);
        let [lo,hi] = [-1.125,3.625];
        let parts = split_points(&c,&[c.evaluate(hi),c.evaluate(lo)]).unwrap();
        assert_eq!(parts.len(),3);
        assert_eq!(nurbs(&parts[0]).control_points[0],c.control_points[0]);
        assert_eq!(nurbs(&parts[2]).control_points.last(),c.control_points.last());
        assert!(nurbs(&parts[1]).knots.contains(&0.25));
        for (part,want) in parts.iter().zip([[-3.,lo],[lo,hi],[hi,7.]]) {
            let c0 = nurbs(part);
            let (a,b) = c0.domain();
            assert!((a-want[0]).abs() < 1e-10 && (b-want[1]).abs() < 1e-10);
            assert!(!c0.closed);
        }
        let mut changed = nurbs(&parts[1]).clone();
        changed.control_points[1].pos = changed.control_points[1].pos + Vec3::unit_z()*0.1;
        let (lo,hi) = changed.domain();
        assert!(certify(&c,[lo,hi],&changed,[lo,hi]).is_err());
    }

    #[test]
    fn positive_clamped_and_periodic_wrapped_sections_keep_single_lap_through_seam() {
        let c = curve(2,&[-2.,-2.,-2.,2.,2.,6.,6.,6.],&[
            (p(0.,0.),1.),(p(2.,4.),0.5),(p(4.,0.),1.),(p(2.,-4.),2.),(p(0.,0.),2.)
        ],true);
        let parts = split_points(&c,&[p(2.,4./3.),p(12./7.,-16./7.)]).unwrap();
        assert_eq!(parts.len(),2);
        let wrapped = nurbs(&parts[1]);
        let (a,b) = wrapped.domain();
        assert!((a-4.).abs() < 1e-10 && (b-8.).abs() < 1e-10);
        assert!(!wrapped.closed && wrapped.evaluate(6.).distance(c.evaluate(-2.)) <= GEOMETRY_TOLERANCE);
        let seam = split_points(&c,&[p(0.,0.),p(2.,4./3.)]).unwrap();
        assert_eq!(seam.len(),2);
        assert_eq!(nurbs(&seam[0]).domain().0,-2.);
        assert_eq!(nurbs(&seam[1]).domain().1,6.);

        let (a,b,c0,d) = ((p(0.,0.),1.),(p(4.,0.),0.5),(p(4.,4.),1.),(p(0.,4.),2.));
        let c = curve(2,&[-0.5,-0.25,0.,0.25,0.5,0.75,1.,1.25,1.5],&[d,a,b,c0,d,a],true);
        let parts = split_points(&c,&[c.evaluate(0.25),c.evaluate(0.75)]).unwrap();
        assert_eq!(nurbs(&parts[0]).domain(),(0.25,0.75));
        let joined = nurbs(&parts[1]);
        assert_eq!(joined.domain(),(0.75,1.25));
        assert!(joined.evaluate(1.125).distance(c.evaluate(0.125)) <= GEOMETRY_TOLERANCE);
    }

    #[test]
    fn an_existing_full_knot_with_coincident_poles_needs_no_refinement() {
        let c = curve(2,&[-2.,-2.,-2.,2.,2.,2.,6.,6.,6.],&[
            (p(0.,0.),1.),(p(1.,1.),0.5),(p(2.,0.),1.),
            (p(2.,0.),2.),(p(3.,-1.),2.),(p(4.,0.),2.)
        ],false);
        let parts = split_points(&c,&[p(2.,0.)]).unwrap();
        assert_eq!(nurbs(&parts[0]).control_points,&c.control_points[..3]);
        assert_eq!(nurbs(&parts[1]).control_points,&c.control_points[3..]);
    }
    #[test]
    fn trim_actual_display_chord_keeps_open_ends() {
        let p=|x,y|Vec3::new(x,y,0.);
        let target=NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,1.],vec![
            ControlPoint::new(p(0.,1.),1.),ControlPoint::new(p(2.,-1.),2.),ControlPoint::new(p(4.,1.),1.)
        ],false).unwrap();
        let knife=Curve3D::Line{start:p(0.,0.),end:p(4.,0.)};
        let [a,b]=[0.5-3_f64.sqrt()/6.,0.5+3_f64.sqrt()/6.];
        for (q,ranges) in [(p(2.020840117225659,-0.3328991642244654),[(0.,a),(b,1.)]),
            (p(0.015,0.984),[(a,b),(b,1.)])] {
            let pieces=trim_lines(&target,&[&knife],&[q]).unwrap();
            assert_eq!(pieces.len(),2);
            for (piece,(u,v)) in pieces.into_iter().zip(ranges) {
                let Curve3D::NurbsCurve {curve}=piece else {panic!()};
                let (lo,hi)=curve.domain();
                assert!((lo-u).abs()<1e-9&&(hi-v).abs()<1e-9);
                for j in 0..=32 {
                    let t=(hi-lo).mul_add(f64::from(j)/32.,lo);
                    assert!(curve.evaluate(t).distance(target.evaluate(t))<1e-9);
                }
            }
        }
        let retrace=NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,1.],vec![
            ControlPoint::new(p(0.,1.),1.),ControlPoint::new(p(4.,-1.),2.),ControlPoint::new(p(0.,1.),1.)
        ],false).unwrap();
        assert!(trim_lines(&retrace,&[&knife],&[p(0.7,0.65)]).is_err());
    }
    #[test]
    fn trim_nearest_uses_true_cut_enclosure_not_the_saved_knot() {
        let p=|x,y|Vec3::new(x,y,0.);
        // The cubic has homogeneous X=6u²−3, Y=uX. It meets the
        // knife at exactly (0,0), at the irrational station sqrt(1/2).
        let cubic=curve(3,&[0.,0.,0.,0.,1.,1.,1.,1.],&[
            (p(-3.,0.),1.),(p(-1.5,-0.5),2.),(p(-0.5,-1.),2.),(p(3.,3.),1.),
        ],false);
        // The quadratic reaches the same point at the rational, but
        // non-binary, station 1/3: homogeneous X=3u−1 and Y=0.
        let quadratic=curve(2,&[0.,0.,0.,1.,1.,1.],&[
            (p(-1.,0.),1.),(p(0.25,0.),2.),(p(2.,0.),1.),
        ],false);
        let knife=Curve3D::Line{start:p(0.,-4.),end:p(0.,4.)};
        for (target,exact) in [(cubic,0.5_f64.sqrt()),(quadratic,1./3.)] {
            assert!(trim_lines(&target,&[&knife],&[Vec3::zero()]).is_err());
            for delta in [-1e-7,1e-7] {
                let pick=target.evaluate(exact+delta);
                let parts=trim_lines(&target,&[&knife],&[pick]).unwrap();
                assert_eq!(parts.len(),1);
                let (a,b)=nurbs(&parts[0]).domain();
                if delta < 0. {
                    assert!((a-exact).abs()<1e-9 && b==1.);
                }else{
                    assert!(a==0. && (b-exact).abs()<1e-9);
                }
            }
        }
    }

    #[test]
    fn trim_closed_rational_either_keeps_or_discards_real_wrapped_interval() {
        let p=|x,y|Vec3::new(x,y,0.);
        let target=NurbsCurve::new(2,vec![0.,0.,0.,0.5,0.5,1.,1.,1.],vec![
            ControlPoint::new(p(4.,0.),1.),ControlPoint::new(p(0.,4.),2.),
            ControlPoint::new(p(-4.,0.),1.),ControlPoint::new(p(0.,-4.),2.),ControlPoint::new(p(4.,0.),1.)
        ],true).unwrap();
        let knife=Curve3D::Line{start:p(0.,-4.),end:p(0.,4.)};
        for (q,expected) in [(p(-3.8,0.2),(0.75,1.25)),(p(3.8,0.2),(0.25,0.75))] {
            let pieces=trim_lines(&target,&[&knife],&[q]).unwrap();
            assert_eq!(pieces.len(),1);
            let Curve3D::NurbsCurve {curve}=&pieces[0] else {panic!()};
            let (a,b)=curve.domain();
            assert_eq!((a,b),expected);
            for j in 0..=32 {
                let u=(b-a).mul_add(f64::from(j)/32.,a);
                let t=if u>1. {u-1.}else{u};
                assert!(curve.evaluate(u).distance(target.evaluate(t))<1e-9);
            }
        }
    }
}
