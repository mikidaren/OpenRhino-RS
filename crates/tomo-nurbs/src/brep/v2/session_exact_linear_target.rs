//! Finite linear boundary contacts on an authored closed path. The caller
//! supplies native vertices without a duplicate closing vertex, not samples.
use super::*;
use crate::brep::v2::{measure::Iv, projection::Dyadic};

pub(in crate::brep::v2::session) fn ordinary_closed_linear(source: &Curve3D) -> Option<&NurbsCurve> {
    let Curve3D::NurbsCurve { curve } = source else { return None };
    let n = curve.control_points.len();
    (curve.closed
        && curve.degree == 1
        && n >= 4
        && curve.knots[0] == curve.knots[1]
        && curve.knots[n] == curve.knots[n + 1]
        && curve.knots[1..=n].windows(2).all(|w| w[0] < w[1])
        && curve.control_points[0].pos == curve.control_points[n - 1].pos
        && curve.control_points.iter().all(|p| p.weight == 1.))
        .then_some(curve)
}

fn source_runs(source: &NurbsCurve, cutters: &[&Curve3D]) -> Result<Vec<Vec<Vec3>>> {
    let vertices = source.control_points[..source.control_points.len() - 1]
        .iter().map(|p| p.pos).collect::<Vec<_>>();
    let boundaries = cutters.iter().map(|c| match c {
        Curve3D::Line { start, end } => Ok(vec![[*start, *end]]),
        // Only the finite loci of the knife matter. Degree-one weights do
        // not change which points lie on a native straight span.
        Curve3D::NurbsCurve { curve } if curve.degree == 1 => Ok(curve.control_points
            .windows(2).enumerate()
            .filter(|(i, p)| curve.knots[i + 1] < curve.knots[i + 2] && p[0].pos != p[1].pos)
            .map(|(_, p)| [p[0].pos, p[1].pos]).collect()),
        _ => Err(unsupported("closed linear targets need finite linear cutter spans")),
    }).collect::<Result<Vec<_>>>()?;
    split_closed_linear_runs(&vertices, &boundaries)
}

fn native_curves(runs: Vec<Vec<Vec3>>) -> Result<Vec<Curve3D>> {
    runs.into_iter().map(|points| match points.as_slice() {
        [start, end] => {
            let out = Curve3D::Line { start: *start, end: *end };
            checked_import_curve(&out)?;
            Ok(out)
        }
        _ => {
            let closed = points.first() == points.last();
            Ok(crate::brep::v2::session_curve_create::create_polyline(points, closed)?)
        }
    }).collect()
}

pub(super) fn split_closed_linear(source: &NurbsCurve, cutters: &[&Curve3D]) -> Result<Vec<Curve3D>> {
    native_curves(source_runs(source, cutters)?)
}

pub(in crate::brep::v2::session) fn trim_closed_linear(
    source: &NurbsCurve,
    cutters: &[&Curve3D],
    frame: KernelLocalPlaneV2,
    picks: &[[f64; 2]],
    world_picks: &[Vec3],
) -> Result<Vec<Curve3D>> {
    let chart = rigid_plane(frame)?;
    let runs = source_runs(source, cutters)?;
    if !world_picks.is_empty() {
        return native_curves(keep_linear_runs(runs, world_picks)?);
    }
    // Legacy viewport picks carry only UV. Compare the precise projected
    // spans, but never replace the 3D output with its projection.
    let projected = runs.iter().map(|run| run.iter().map(|&p| {
        let local = chart.local_point(p).map_err(BrepV2Error::from)?;
        Ok(Vec3::new(local.x, local.y, 0.))
    }).collect::<Result<Vec<_>>>()).collect::<Result<Vec<_>>>()?;
    let picks = picks.iter().map(|&[x, y]| Vec3::new(x, y, 0.)).collect::<Vec<_>>();
    let removed = discarded_runs(&projected, &picks)?;
    native_curves(retained(runs, &removed))
}

#[derive(Clone, Copy)]
struct Stop {
    edge: usize,
    t: f64,
    point: Vec3,
    exact: Option<Station>,
}

// Reduced odd numerator/denominator and separate power of two.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Station(u128, u128, i32);

enum Contact {
    None,
    // Source station, exact station identity, strict interior of the cutter.
    Point(f64, Option<Station>, bool),
    Overlap([f64; 2]),
}

fn norm(p: Vec3) -> f64 {
    let scale = p.x.abs().max(p.y.abs()).max(p.z.abs());
    if scale == 0. {
        return 0.;
    }
    let v = Vec3::new(p.x / scale, p.y / scale, p.z / scale);
    scale * v.length()
}

fn unit(v: Vec3, length: f64) -> Vec3 {
    Vec3::new(v.x / length, v.y / length, v.z / length)
}

fn at(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    if t <= 0.5 { a + (b - a) * t } else { b + (a - b) * (1. - t) }
}

fn xyz(v: Vec3) -> [f64; 3] { [v.x,v.y,v.z] }
const PAIRS: [(usize,usize);3] = [(1,2),(2,0),(0,1)];

fn exact_delta(a: Vec3, b: Vec3) -> Result<[Dyadic;3]> {
    let (a,b) = (xyz(a),xyz(b));
    let d = |i:usize| Dyadic::from_f64(b[i])?.sub(Dyadic::from_f64(a[i])?);
    Ok([d(0)?,d(1)?,d(2)?])
}

fn exact_cross_at(u: [Dyadic;3], v: [Dyadic;3], k: usize) -> Result<Dyadic> {
    let (i,j) = PAIRS[k];
    Ok(u[i].mul(v[j])?.sub(u[j].mul(v[i])?)?)
}

fn exact_station(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Result<Option<Station>> {
    let (u,v,q) = (exact_delta(a,b)?,exact_delta(c,d)?,exact_delta(a,c)?);
    let n = [exact_cross_at(u,v,0)?,exact_cross_at(u,v,1)?,exact_cross_at(u,v,2)?];
    let Some(k) = n.iter().position(|x| x.significand != 0) else { return Ok(None); };
    // An equal projected ratio alone is not a 3D contact witness.
    let height = q[0].mul(n[0])?.add(q[1].mul(n[1])?)?.add(q[2].mul(n[2])?)?;
    if height.significand != 0 { return Ok(None); }
    let (t,s) = (exact_cross_at(q,v,k)?,exact_cross_at(q,u,k)?);
    let den = n[k];
    let finite = |x: Dyadic| -> Result<bool> {
        Ok((x.significand == 0 || x.significand.signum() == den.significand.signum())
            && x.sub(den)?.significand.signum() != den.significand.signum())
    };
    if !finite(t)? || !finite(s)? || t.significand == 0 { return Ok(None); }
    let (num, div) = (t.significand.unsigned_abs(),den.significand.unsigned_abs());
    let (mut a, mut b) = (num,div);
    while b != 0 { (a,b) = (b,a % b); }
    Ok(Some(Station(num/a,div/a,t.exponent()-den.exponent())))
}

fn parallel(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Result<bool> {
    let components = |a,b| {
        let (a,b) = (xyz(a),xyz(b));
        std::array::from_fn::<_, 3, _>(|i| if a[i] == b[i] { Iv::exact(0.) }
            else { Iv::exact(b[i]).plus(Iv::exact(-a[i])) })
    };
    let (u,v) = (components(a,b),components(c,d));
    if PAIRS.into_iter().any(|(i,j)| {
        let p = u[i].times(v[j]);
        let q = u[j].times(v[i]);
        p.lo > q.hi || p.hi < q.lo
    }) {
        return Ok(false);
    }
    // At cancellation use the exact endpoint differences, not rounded
    // unit vectors: multiplying a real direction by a scale cannot
    // turn a coincident interval into an isolated cut.
    let (u,v) = (exact_delta(a,b)?,exact_delta(c,d)?);
    for k in 0..3 {
        if exact_cross_at(u,v,k)?.significand != 0 { return Ok(false); }
    }
    Ok(true)
}

fn cross(a: Vec3, b: Vec3) -> [f64; 3] {
    let (a,b) = (xyz(a),xyz(b));
    PAIRS.map(|(i,j)| {
        let rhs = a[j]*b[i];
        a[i].mul_add(b[j],-rhs) + (-a[j]).mul_add(b[i],rhs)
    })
}

fn major(v: [f64;3]) -> usize {
    (0..3).max_by(|&i,&j| v[i].abs().total_cmp(&v[j].abs())).unwrap()
}

fn contact([a, b]: [Vec3; 2], [c, d]: [Vec3; 2]) -> Result<Contact> {
    // Exclude disjoint finite bounds, not distant world coordinates.
    if [(a.x,b.x,c.x,d.x), (a.y,b.y,c.y,d.y), (a.z,b.z,c.z,d.z)]
        .into_iter().any(|(a,b,c,d)| c.min(d) - a.max(b) > GEOMETRY_TOLERANCE
            || a.min(b) - c.max(d) > GEOMETRY_TOLERANCE)
    {
        return Ok(Contact::None);
    }
    let (ab, cd, q) = (b - a, d - c, c - a);
    let (l, m) = (norm(ab), norm(cd));
    if !(l.is_finite() && m.is_finite() && l > 0. && m > 0.) {
        return Err(invalid("expected finite noncollapsed linear spans"));
    }
    let (u, v) = (unit(ab, l), unit(cd, m));
    if parallel(a,b,c,d)? {
        if norm(q.cross(u)) > GEOMETRY_TOLERANCE || norm((d - a).cross(u)) > GEOMETRY_TOLERANCE {
            return Ok(Contact::None);
        }
        let delta = xyz(ab);
        let i = major(delta);
        let x = xyz(q)[i]/delta[i];
        let y = (xyz(d)[i]-xyz(a)[i])/delta[i];
        let (lo, hi) = (x.min(y).max(0.), x.max(y).min(1.));
        return Ok(if lo < hi { Contact::Overlap([lo, hi]) }
            else if lo == hi { Contact::Point(lo,None,false) } else { Contact::None });
    }
    // The dominant component gives an affine intersection parameter near
    // parallelism without taking a difference of rounded unit directions.
    // The full 3D residual below still decides whether the spans meet.
    let den = cross(ab,cd);
    let i = major(den);
    let raw = (cross(q,cd)[i]/den[i],cross(q,ab)[i]/den[i]);
    let (t,s) = if den[i].is_finite() && raw.0.is_finite() && raw.1.is_finite() {
        raw
    } else {
        // Keep the scaled solve for products outside the binary64 range.
        let cross = u.cross(v);
        let den = norm(cross);
        if den == 0. { return Err(unsupported("linear contact cannot be represented at model precision")); }
        let n = unit(cross,den);
        ((q.cross(v).dot(n)/l)/den,(q.cross(u).dot(n)/m)/den)
    };
    if !t.is_finite() || !s.is_finite() {
        return Ok(Contact::None);
    }
    let (ct, cs) = (t.clamp(0., 1.), s.clamp(0., 1.));
    if (t - ct).abs() * l > GEOMETRY_TOLERANCE
        || (s - cs).abs() * m > GEOMETRY_TOLERANCE
    {
        return Ok(Contact::None);
    }
    let p = at(a, b, ct);
    let knife = at(c, d, cs);
    if !(p.distance(knife) <= GEOMETRY_TOLERANCE
        && norm((p - a).cross(u)) <= GEOMETRY_TOLERANCE
        && norm((knife - c).cross(v)) <= GEOMETRY_TOLERANCE)
    {
        return Ok(Contact::None);
    }

    // At a shared knife vertex derive the address from that stored vertex,
    // not from either adjacent edge's individually rounded intersection.
    let vertex = if cs * m <= GEOMETRY_TOLERANCE && p.distance(c) <= GEOMETRY_TOLERANCE {
        Some(c)
    } else if (1. - cs) * m <= GEOMETRY_TOLERANCE && p.distance(d) <= GEOMETRY_TOLERANCE {
        Some(d)
    } else {
        None
    };
    let t = vertex.map_or(ct, |v| ((v - a).dot(u) / l).clamp(0., 1.));
    let knife = vertex.unwrap_or(knife);
    let canonical = at(a, b, t);
    if !(canonical.distance(knife) <= GEOMETRY_TOLERANCE) {
        return Err(unsupported("linear contact cannot be represented at model precision"));
    }
    let t = if t * l <= GEOMETRY_TOLERANCE && a.distance(knife) <= GEOMETRY_TOLERANCE { 0. }
        else if (1. - t) * l <= GEOMETRY_TOLERANCE && b.distance(knife) <= GEOMETRY_TOLERANCE { 1. }
        else { t };
    // Endpoints already have a literal path address. An interior exact
    // station is additional identity, not a tolerance weld or a new gate.
    let exact = if 0. < t && t < 1. { exact_station(a,b,c,d).ok().flatten() } else { None };
    Ok(Contact::Point(t,exact,0.<s && s<1.))
}

fn spatial_line_bounds(start:Vec3,end:Vec3,cutters:&[&Curve3D],split:bool) -> Result<Vec<f64>> {
    let mut cuts = Vec::new();
    for cutter in cutters {
        let Curve3D::Line { start: a, end: b } = **cutter else {
            return Err(unsupported(if split {"spatial straight-line Split needs straight line cutters"}
                else {"spatial straight-line Trim needs straight line cutters"}));
        };
        match contact([start,end],[a,b])? {
            Contact::Point(t,station,cutter_interior) if 0.<t && t<1. => {
                if split && !cutter_interior {return Err(invalid("cutter endpoint contact"));}
                cuts.push((t,station));
            }
            Contact::Point(..) if split=>return Err(invalid("target endpoint contact")),
            Contact::Overlap(..) if split=>return Err(invalid("collinear cutter support")),
            _=>(),
        }
    }
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.is_none().cmp(&b.1.is_none())));
    let mut exact = BTreeSet::new();
    cuts.retain(|(_, s)| s.is_none_or(|s| exact.insert(s)));
    cuts.dedup_by(|a, b| a.0 == b.0 && !a.1.zip(b.1).is_some_and(|(x, y)| x != y));
    if cuts.is_empty() {
        return Err(invalid(if split {"no interior intersection with a finite Split cutter"}
            else {"no interior intersection with a finite Trim cutter"}));
    }
    Ok(std::iter::once(0.).chain(cuts.into_iter().map(|(t, _)| t))
        .chain(std::iter::once(1.)).collect())
}

pub(super) fn split_spatial_line(source:&Curve3D,cutters:&[&Curve3D]) -> Result<Vec<Curve3D>> {
    let Curve3D::Line {start,end}=*source else {
        return Err(unsupported("expected a native straight Split target"));
    };
    let bounds=spatial_line_bounds(start,end,cutters,true)?;
    let nodes=bounds.into_iter().map(|t| {
        if t==0. {start} else if t==1. {end} else {at(start,end,t)}
    }).collect::<Vec<_>>();
    nodes.windows(2).map(|p| {
        if p[0]==p[1] {return Err(unsupported("distinct Split stations cannot be represented at model precision"));}
        let out=Curve3D::Line {start:p[0],end:p[1]};
        checked_import_curve(&out)?;
        Ok(out)
    }).collect()
}

/// Intersect finite native lines in world space. The viewport chart only
/// interprets legacy cursor coordinates; it never supplies cutter geometry.
pub(in crate::brep::v2::session) fn trim_spatial_line(
    source: &Curve3D, cutters: &[&Curve3D], frame: KernelLocalPlaneV2,
    picks: &[[f64; 2]], world_picks: &[Vec3],
) -> Result<Vec<Curve3D>> {
    let Curve3D::Line { start, end } = *source else {
        return Err(unsupported("expected a native straight Trim target"));
    };
    let chart = rigid_plane(frame)?;
    let bounds=spatial_line_bounds(start,end,cutters,false)?;
    let project = |q| -> Result<Vec3> {
        let q = chart.local_point(q).map_err(BrepV2Error::from)?;
        Ok(Vec3::new(q.x, q.y, 0.))
    };
    let (a, b) = if world_picks.is_empty() { (project(start)?, project(end)?) } else { (start, end) };
    let length = norm(b - a);
    if !length.is_finite() || length == 0. {
        return Err(invalid("edge-on line Trim needs a world-space pick"));
    }
    let direction = unit(b - a, length);
    let mut removed = BTreeSet::new();
    for (i, &[x, y]) in picks.iter().enumerate() {
        let position = world_picks.get(i).copied().unwrap_or_else(|| Vec3::new(x, y, 0.));
        checked_point(position)?;
        let t = (position - a).dot(direction) / length;
        if !t.is_finite() {
            return Err(invalid("cannot resolve finite Trim source parameter"));
        }
        let j = bounds.partition_point(|&u| u < t);
        let guard = 8. * f64::EPSILON * t.abs().max(1.);
        if bounds.get(j).is_some_and(|u| (u - t).abs() <= guard)
            || j > 0 && (bounds[j - 1] - t).abs() <= guard
        {
            return Err(invalid("ambiguous pick at split node"));
        }
        if j == 0 || j == bounds.len() {
            return Err(invalid("pick outside the trimmed source"));
        }
        removed.insert(j - 1);
    }
    let nodes: Vec<_> = bounds.into_iter().map(|t| {
        if t == 0. { start } else if t == 1. { end } else { at(start, end, t) }
    }).collect();
    if nodes.windows(2).any(|p| p[0] == p[1]) {
        return Err(unsupported("distinct Trim stations cannot be represented at model precision"));
    }
    nodes.windows(2).enumerate().filter(|(i, _)| !removed.contains(i)).map(|(_, p)| {
        let out = Curve3D::Line { start: p[0], end: p[1] };
        checked_import_curve(&out)?;
        Ok(out)
    }).collect()
}

fn address(vertices: &[Vec3], edge: usize, t: f64, exact: Option<Station>) -> Stop {
    let next = (edge + 1) % vertices.len();
    if t == 1. {
        Stop { edge: next, t: 0., point: vertices[next], exact:None }
    } else {
        Stop { edge, t: if t == 0. { 0. } else { t }, point: at(vertices[edge], vertices[next], t), exact }
    }
}

/// Each boundary is a collection of its actual finite spans. Contacts at the
/// source seam have one path address, but distinct visits to a self-crossing
/// are kept separate. Coincident intervals do not add isolated cuts.
fn split_closed_linear_runs(
    vertices: &[Vec3],
    boundaries: &[Vec<[Vec3; 2]>],
) -> Result<Vec<Vec<Vec3>>> {
    let n = vertices.len();
    if n < 3 {
        return Err(invalid("expected a closed linear target"));
    }
    let mut stops = Vec::new();
    for boundary in boundaries {
        let mut local = Vec::new();
        let mut overlaps = Vec::new();
        for edge in 0..n {
            let span = [vertices[edge], vertices[(edge + 1) % n]];
            for &knife in boundary {
                match contact(span, knife)? {
                    Contact::None => {}
                    Contact::Point(t,exact,_) => local.push(address(vertices, edge, t, exact)),
                    Contact::Overlap(limits) => overlaps.push((edge, limits)),
                }
            }
        }
        stops.extend(local.into_iter().filter(|hit| !overlaps.iter().any(|&(edge, [lo, hi])|
            (hit.edge == edge && lo <= hit.t && hit.t <= hi)
                || (hi == 1. && hit.t == 0. && hit.edge == (edge + 1) % n))));
    }
    stops.sort_by(|a,b| a.edge.cmp(&b.edge).then(a.t.total_cmp(&b.t))
        .then(a.exact.is_none().cmp(&b.exact.is_none())));
    let mut exact = BTreeSet::new();
    stops.retain(|s| s.exact.is_none_or(|t| exact.insert((s.edge,t))));
    stops.dedup_by(|a,b| a.edge == b.edge && a.t == b.t
        && !a.exact.zip(b.exact).is_some_and(|(a,b)| a != b));
    if stops.len() < 2 {
        return Err(invalid("closed target needs two distinct finite contacts"));
    }

    let mut runs = Vec::with_capacity(stops.len());
    for i in 0..stops.len() {
        let (from, to) = (stops[i], stops[(i + 1) % stops.len()]);
        let end = to.edge + if i + 1 == stops.len() { n } else { 0 };
        let mut points = vec![from.point];
        for vertex in (from.edge + 1)..=end {
            if vertex < end || to.t > 0. {
                points.push(vertices[vertex % n]);
            }
        }
        points.push(to.point);
        runs.push(points);
    }
    Ok(runs)
}

/// A world hit selects the nearest actual finite span of the immutable
/// split. Multiple nearest spans in one run still name the same interval.
fn keep_linear_runs(runs: Vec<Vec<Vec3>>, picks: &[Vec3]) -> Result<Vec<Vec<Vec3>>> {
    let removed = discarded_runs(&runs, picks)?;
    Ok(retained(runs, &removed))
}

fn discarded_runs(runs: &[Vec<Vec3>], picks: &[Vec3]) -> Result<BTreeSet<usize>> {
    let mut removed = BTreeSet::new();
    for &pick in picks {
        checked_point(pick)?;
        let distances = runs.iter().map(|run| run.windows(2).map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let length = norm(b - a);
            if length == 0. { return pick.distance(a); }
            let fraction = ((pick - a).dot(unit(b - a, length)) / length).clamp(0., 1.);
            pick.distance(at(a, b, fraction))
        }).fold(f64::INFINITY, f64::min)).collect::<Vec<_>>();
        let best = distances.iter().copied().fold(f64::INFINITY, f64::min);
        let mut candidates = distances.iter().enumerate()
            .filter(|&(_, &d)| d - best <= GEOMETRY_TOLERANCE);
        let (part, _) = candidates.next().ok_or_else(|| invalid("no finite Trim interval at pick"))?;
        if candidates.next().is_some() {
            return Err(invalid("ambiguous pick at split node or crossing"));
        }
        removed.insert(part);
    }
    Ok(removed)
}

fn retained(runs: Vec<Vec<Vec3>>, removed: &BTreeSet<usize>) -> Vec<Vec<Vec3>> {
    runs.into_iter().enumerate().filter_map(|(i, part)|
        (!removed.contains(&i)).then_some(part)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_finite_knives_on_a_tilted_rectangle_preserve_the_wrapped_run() {
        let p = |x, y| Vec3::new(13. + x, -4. + 0.6 * y, 7. + 0.8 * y);
        let vertices = [p(0.,0.),p(4.,0.),p(4.,3.),p(0.,3.)];
        let knives = [vec![[p(2.,-1.),p(2.,0.5)]], vec![[p(2.,2.5),p(2.,4.)]]];
        let runs = split_closed_linear_runs(&vertices, &knives).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(&runs[0][1..3], &[vertices[1],vertices[2]]);
        assert_eq!(&runs[1][1..3], &[vertices[3],vertices[0]]);
        for (run, ends) in runs.iter().zip([[p(2.,0.),p(2.,3.)],[p(2.,3.),p(2.,0.)]]) {
            assert!(run[0].distance(ends[0]) <= GEOMETRY_TOLERANCE);
            assert!(run[3].distance(ends[1]) <= GEOMETRY_TOLERANCE);
        }
        assert!(keep_linear_runs(runs.clone(), &[p(2.,0.)]).is_err());
        assert_eq!(keep_linear_runs(runs.clone(), &[p(4.,1.)]).unwrap(), vec![runs[1].clone()]);
        assert!(split_closed_linear_runs(&vertices, &knives[..1]).is_err());
    }

    #[test]
    fn a_shared_vertex_at_the_source_seam_is_one_cut() {
        let p = |x, y| Vec3::new(x, y, 0.);
        let vertices = [p(0.,0.),p(4.,0.),p(4.,3.),p(0.,3.)];
        let knife = [vec![[p(-2.,-3.),p(0.,0.)],[p(0.,0.),p(3.,4.5)]]];
        let runs = split_closed_linear_runs(&vertices, &knife).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0][0], vertices[0]);
        assert_eq!(runs[1].last(), Some(&vertices[0]));
    }

    #[test]
    fn a_shared_knife_vertex_inside_a_source_edge_does_not_add_a_piece() {
        let p = |x, y| Vec3::new(13. + x, -4. + 0.6 * y, 7. + 0.8 * y);
        let vertices = [p(0.,0.),p(4.,0.),p(4.,3.),p(0.,3.)];
        let knife = [vec![[p(1.,-2.),p(2.,0.)],[p(2.,0.),p(2.5,4.)]]];
        let runs = split_closed_linear_runs(&vertices, &knife).unwrap();
        assert_eq!(runs.len(), 2);
        assert!(runs[0][0].distance(p(2.,0.)) <= GEOMETRY_TOLERANCE);
        assert_eq!(runs[1].last(), Some(&runs[0][0]));
    }
}
