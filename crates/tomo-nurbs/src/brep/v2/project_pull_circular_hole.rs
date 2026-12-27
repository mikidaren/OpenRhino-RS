//! Closest locus of a line whose planar feet lie in a certified circular hole.
use crate::brep::v2::{measure::Iv, projection::Dyadic, BrepV2Error};
use crate::{ControlPoint, NurbsCurve};
use tomo_geom::Vec3;

type R<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];
type Box2 = [Iv; 2];

fn unavailable(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry { operation: "Pull", reason: reason.into() }
}

fn neg(v: Iv) -> Iv { Iv { lo: -v.hi, hi: -v.lo } }
fn sub(a: Iv, b: Iv) -> Iv { a.plus(neg(b)) }
fn dot(a: Box2, b: Box2) -> Iv { a[0].times(b[0]).plus(a[1].times(b[1])) }
fn det(a: Box2, b: Box2) -> Iv { sub(a[0].times(b[1]), a[1].times(b[0])) }
fn error(x: Iv, stored: f64) -> f64 {
    (x.lo - stored).abs().max((x.hi - stored).abs()).next_up()
}

fn unit(q: Box2) -> R<(Box2, Iv)> {
    let scale = q.iter().map(|p| p.lo.abs().max(p.hi.abs())).fold(0., f64::max);
    let q = [q[0].deweight(Iv::exact(scale))?, q[1].deweight(Iv::exact(scale))?];
    let square = dot(q, q);
    let norm = Iv { lo: square.lo.max(0.).sqrt().next_down(), hi: square.hi.sqrt().next_up() };
    Ok(([q[0].deweight(norm)?, q[1].deweight(norm)?], norm.scale(scale)))
}

fn exact_radial(center: Uv, foot: Uv) -> R<[Dyadic; 2]> {
    let d = |i:usize| Dyadic::from_f64(foot[i])?.sub(Dyadic::from_f64(center[i])?);
    Ok([d(0)?,d(1)?])
}

fn sign(bounds: Iv, center: Uv, feet: [Uv; 2], across: bool) -> R<i8> {
    if bounds.lo > 0. { return Ok(1); }
    if bounds.hi < 0. { return Ok(-1); }
    // A true right angle or collinearity must not depend on f64 cancellation.
    let [x,y] = exact_radial(center,feet[0])?;
    let [u,v] = exact_radial(center,feet[1])?;
    let s = if across { x.mul(v)?.sub(y.mul(u)?)? } else { x.mul(u)?.add(y.mul(v)?)? };
    Ok(s.significand.signum() as i8)
}

fn in_disk(norm: Iv, center: Uv, foot: Uv, radius: f64) -> R<bool> {
    if norm.hi <= radius { return Ok(true); }
    if norm.lo > radius { return Ok(false); }
    let [x,y] = exact_radial(center,foot)?;
    let r = Dyadic::from_f64(radius)?;
    Ok(x.mul(x)?.add(y.mul(y)?)?.sub(r.mul(r)?)?.significand <= 0)
}

fn pole(center: Uv, radius: f64, direction: Box2) -> (Vec3, f64) {
    let uv: Box2 = std::array::from_fn(|i|
        Iv::exact(center[i]).plus(direction[i].scale(radius)));
    let [x,y] = uv.map(|p| p.lo.midpoint(p.hi));
    (Vec3::new(x,y,0.), (error(uv[0],x) + error(uv[1],y)).next_up())
}

/// The caller certifies that the actual finite coedges cover this whole
/// circular inner loop. `None` means the source was not proved wholly in
/// its disk; let the ordinary trim path handle it. Returned poles use face UV.
///
/// The nearest locus is a circular arc, not a rational map in the source's
/// line parameter. Its parameter follows the source bearing in order.
pub(super) fn pull_line_in_circular_hole(
    center: Uv, radius: f64, feet: [Uv; 2], chart_bounds: Option<[Box2; 2]>, tolerance: f64,
) -> R<Option<(NurbsCurve, f64)>> {
    let radial = feet.map(|p| std::array::from_fn(|i| {
        if p[i] == center[i] { Iv::exact(0.) } else { sub(Iv::exact(p[i]),Iv::exact(center[i])) }
    }));
    // A source foot outside the disk belongs to another closest-point case.
    // Do not report an axis ambiguity until this hole owns the entire source.
    if radial.iter().flatten().any(|p| p.lo > radius || p.hi < -radius) { return Ok(None); }
    let at_axis = |i: usize| feet[i] == center;
    let normalized = |i| if at_axis(i) { Ok(([Iv::exact(0.); 2], Iv::exact(0.))) }
        else { unit(radial[i]) };
    let [(a,ra),(b,rb)] = [normalized(0)?,normalized(1)?];
    if !(in_disk(ra,center,feet[0],radius).unwrap_or(false)
        && in_disk(rb,center,feet[1],radius).unwrap_or(false))
    {
        return Ok(None);
    }
    let orientation = sign(det(a,b), center, feet, true)?;
    let alignment = sign(dot(a,b), center, feet, false)?;
    if at_axis(0) || at_axis(1) || orientation == 0 && alignment <= 0 {
        return Err(unavailable("the source reaches the hole center, which has no unique nearest point"));
    }
    if orientation == 0 {
        return Err(unavailable("the nearest locus on the circular hole is only a point"));
    }
    if let Some(bounds) = chart_bounds {
        let [x,y] = bounds.map(|q| std::array::from_fn(|i| sub(q[i],Iv::exact(center[i]))));
        let zero = |v: Iv| v.lo <= 0. && v.hi >= 0.;
        let turn = det(x,y);
        if x.into_iter().all(zero) || y.into_iter().all(zero)
            || dot(x,y).lo <= 0. && zero(turn)
        {
            return Err(unavailable("the nearest side at the hole center is unresolved at chart precision"));
        }
    }

    // The bearing is monotone because det(v0,v1) is nonzero. All source
    // rays lie in a sweep below pi. For a wide sweep use the signed normal
    // to b-a, not a+b, to obtain its midpoint even near opposite directions.
    let rays = if alignment < 0 {
        let mid = [sub(b[1],a[1]),sub(a[0],b[0])].map(|v| v.scale(f64::from(orientation)));
        vec![a,unit(mid)?.0,b]
    } else { vec![a,b] };
    let (first, _) = pole(center,radius,a);
    let mut controls = vec![ControlPoint::unweighted(first)];
    let mut knots = vec![0.,0.,0.];
    let mut error_bound: f64 = 0.;
    for (i, pair) in rays.windows(2).enumerate() {
        let (a,b) = (pair[0],pair[1]);
        let den = Iv::exact(1.).plus(dot(a,b));
        let square = den.scale(0.5);
        let weight = Iv { lo:square.lo.sqrt().next_down(), hi:square.hi.sqrt().next_up() };
        let w = weight.lo.midpoint(weight.hi);
        let middle = [a[0].plus(b[0]).deweight(den)?,a[1].plus(b[1]).deweight(den)?];
        let (mid, em) = pole(center,radius,middle);
        let (end, ee) = pole(center,radius,b);
        let (_, es) = pole(center,radius,a);
        // Exact segment poles are within sqrt(2)*R of the center. Changing
        // only the middle weight changes any rational point by at most
        // its error times 3R / min(1,w). Add the maximum pole displacement.
        let weight_error = ((radius * error(weight,w)).next_up() * (3. / w.min(1.)).next_up()).next_up();
        error_bound = error_bound.max((es.max(em).max(ee) + weight_error).next_up());
        if !(error_bound <= tolerance) {
            return Err(unavailable("the nearest circular arc exceeds chart precision"));
        }
        controls.push(ControlPoint::new(mid,w));
        controls.push(ControlPoint::unweighted(end));
        let t = (i+1) as f64 / (rays.len()-1) as f64;
        knots.extend([t,t]);
    }
    knots.push(1.);
    if first.distance(controls.last().unwrap().pos) <= tolerance {
        return Err(unavailable("the nearest arc endpoints are not distinguishable"));
    }
    NurbsCurve::new(2,knots,controls,false).map(|curve| Some((curve,error_bound)))
        .map_err(|_| unavailable("the nearest circular arc is not representable"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_wide_hole_pulls_follow_exact_weighted_circle_in_source_order() {
        for (ends, degree_two_spans) in [
            ([[1.85,2.15],[2.15,2.15]],1),
            ([[1.65,2.1],[2.35,2.1]],2),
            ([[1.5,2.],[2.,2.5]],1),
        ] {
            let center = Vec3::new(2.,2.,0.);
            let run = |ends| pull_line_in_circular_hole([2.,2.],0.5,ends,None,1e-9).unwrap().unwrap().0;
            let c = run(ends);
            assert_eq!(c.degree,2);
            assert_eq!(c.control_points.len(),2*degree_two_spans+1);
            assert_eq!(c.knots, if degree_two_spans == 1 { vec![0.,0.,0.,1.,1.,1.] }
                else { vec![0.,0.,0.,0.5,0.5,1.,1.,1.] });
            let nearest = |[x,y]: Uv| {
                let v = Vec3::new(x,y,0.)-center;
                center+v.normalize()*0.5
            };
            assert!(c.start_point().distance(nearest(ends[0])) < 1e-12);
            assert!(c.end_point().distance(nearest(ends[1])) < 1e-12);
            if ends[0][1] == ends[1][1] {
                assert!(c.evaluate(0.5).distance(Vec3::new(2.,2.5,0.)) < 1e-12);
            }
            let reversed = run([ends[1],ends[0]]);
            let sense = (c.start_point()-center).cross(c.end_point()-center).z.signum();
            let mut previous = c.start_point()-center;
            for i in 0..=64 {
                let t = f64::from(i)/64.;
                let p = c.evaluate(t);
                let radial = p-center;
                assert!((radial.dot(radial)-0.25).abs() < 1e-12);
                if i != 0 { assert!(previous.cross(radial).z * sense > 0.); }
                previous = radial;
                assert!(p.distance(reversed.evaluate(1.-t)) < 1e-12);
            }
            // Homogeneous Bernstein coefficients of x²+y²-R²w² vanish.
            // Finite evaluation above checks orientation, not this identity.
            for span in c.control_points.windows(3).step_by(2) {
                let h = [0,1,2].map(|i| ((span[i].pos-center)*span[i].weight,span[i].weight));
                let bc = [1.,2.,1.];
                for k in 0..=4 {
                    let coeff = (0..3).filter(|i| k >= *i && k-*i < 3).map(|i| {
                        let j = k-i;
                        bc[i]*bc[j]*(h[i].0.dot(h[j].0)-0.25*h[i].1*h[j].1)
                    }).sum::<f64>();
                    assert!(coeff.abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn hole_pull_separates_center_ambiguity_point_and_outside_source() {
        let pull = |feet| pull_line_in_circular_hole([2.,2.],0.5,feet,None,1e-9);
        assert!(pull([[1.7,2.],[2.3,2.]]).unwrap_err().to_string().contains("no unique"));
        assert!(pull([[2.,2.],[2.3,2.]]).unwrap_err().to_string().contains("no unique"));
        assert!(pull([[2.1,2.],[2.3,2.]]).unwrap_err().to_string().contains("only a point"));
        assert!(pull([[2.,2.],[2.6,2.]]).unwrap().is_none());
    }
}
