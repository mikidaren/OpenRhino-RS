use crate::NurbsCurve;
use tomo_geom::Vec3;

fn extent(p: Vec3) -> f64 { p.x.abs().max(p.y.abs()).max(p.z.abs()) }

fn shared(a: &NurbsCurve, b: &NurbsCurve) -> bool {
    a.control_points.len() == b.control_points.len()
        && a.control_points.iter().zip(&b.control_points).all(|(x,y)|
            x.weight == y.weight && x.weight.is_finite() && x.weight > 0.)
}

/// Verifies a continuous degree-one V ruling between rational U sections
/// with a common denominator. Exact Bézier restrictions are proof-only.
pub(super) fn certifies(rails: &[NurbsCurve], knots_v: &[f64], t: f64) -> bool {
    let [a, .., b] = rails else { return false; };
    let p = a.degree;
    let n = a.control_points.len();
    let nv = rails.len();
    let (lo, hi) = a.domain();
    if p == 0 || !(hi - lo).is_finite() || knots_v.len() != nv + 2
        || a.knots[..=p].iter().any(|&k| k != lo)
        || a.knots[n..].iter().any(|&k| k != hi)
        || a.knots[p+1..n].windows(p+1).any(|k| k[0] == k[p])
        || rails.iter().any(|r| r.closed || r.degree != p || r.knots != a.knots || !shared(a,r))
    { return false; }
    let v_span = knots_v[nv] - knots_v[1];
    let widths = knots_v[1..=nv].windows(2).map(|w| (w[1] - w[0]) / v_span).collect::<Vec<_>>();
    if !v_span.is_finite() || widths.iter().any(|&w| !(w > 0. && w.is_finite())) { return false; }

    let w_min = a.control_points.iter().map(|c| c.weight).fold(f64::INFINITY, f64::min);
    let w_max = a.control_points.iter().map(|c| c.weight).fold(0., f64::max);
    let far = rails.iter().flat_map(|r| &r.control_points).map(|c| extent(c.pos)).fold(0., f64::max);
    // Up to two Boehm splits to restrict a span. Keep the numerical
    // allowance outward in the geometry proof, not in trim matching.
    let roundoff = far * (w_max / w_min) * (128.0f64.max(32. * (2. * p as f64 + 1.))) * f64::EPSILON;
    if w_min < 1e-100 || w_max > 1e100 || !roundoff.is_finite() || roundoff >= t { return false; }
    let (p0, p1, q0, q1) = (
        a.control_points[0].pos, a.control_points[n - 1].pos,
        b.control_points[0].pos, b.control_points[n - 1].pos,
    );
    let x0 = (p1 - p0) + (q1 - q0);
    let len = x0.length();
    if !len.is_finite() || len <= t { return false; }
    let x = x0 * (1. / len);
    let d = (q0 - p0) + (q1 - p1);
    let y0 = d - x * d.dot(x);
    let len = y0.length();
    if !len.is_finite() || len <= t { return false; }
    let y = y0 * (1. / len);

    let (mut skew, mut advance, mut lateral) = (0f64, f64::INFINITY, 0f64);
    for span in a.knots[p..=n].windows(2) {
        let (u, v) = (span[0], span[1]);
        if u == v { continue; }
        if v - u < 1e-100 { return false; }
        let mut previous: Option<NurbsCurve> = None;
        for (j, rail) in rails.iter().enumerate() {
            let Ok(piece) = rail.subcurve(u, v) else { return false; };
            if piece.control_points.len() != p + 1 { return false; }
            // For positive rational Bernstein weights the U derivative is
            // a positive combination of forward differences: B_j/B_i is
            // increasing for j>i. The same cone covers affine V blends.
            for pair in piece.control_points.windows(2) {
                let d = pair[1].pos - pair[0].pos;
                let dx = d.dot(x);
                if !dx.is_finite() || dx <= t { return false; }
                skew = skew.max((d.dot(y).abs() + roundoff) / (dx - roundoff));
            }
            if let Some(prior) = previous.as_ref() {
                if prior.knots != piece.knots || !shared(prior,&piece) { return false; }
                // Two rails are affine in their *actual* degree-one V span.
                // Use the derivative on the normalized full V domain;
                // comparing raw displacements mixes short and long spans.
                let w = widths[j - 1];
                for (a,b) in prior.control_points.iter().zip(&piece.control_points) {
                    let d = b.pos - a.pos;
                    advance = advance.min((d.dot(y) - roundoff) / w);
                    lateral = lateral.max((d.dot(x).abs() + roundoff) / w);
                }
            }
            previous = Some(piece);
        }
    }
    // These are the same two cones in all spans. They bound the local
    // derivatives and all integrated U/V displacements, so the projected
    // Jacobian is positive and no two distinct UV points coincide.
    skew.is_finite() && advance.is_finite() && lateral.is_finite() && advance > skew * lateral + t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;

    #[test]
    fn section_cones_verify_all_unequal_v_spans_and_reject_a_late_fold() {
        let rail = |y: f64| {
            NurbsCurve::new(3, vec![0.,0.,0.,0.,1.,1.,1.,1.], [
                (0.,y,1.), (1.,y+1.1,0.75), (3.,y-0.3,1.25), (4.,y+0.5,1.),
            ].into_iter().map(|(x,y,w)|ControlPoint::new(Vec3::new(x,y,0.),w)).collect(), false)
                .unwrap().insert_knot(0.365).unwrap().insert_knot(0.411).unwrap().insert_knot(0.79).unwrap()
        };
        let v = [0., 0.05, 0.07, 0.19, 0.3, 0.75, 1.];
        let mut knots = vec![0.]; knots.extend(v); knots.push(1.);
        let sections = v.map(|v| rail(3.*v));
        assert!(certifies(&sections, &knots, 1e-8));
        let mut v_fold = sections.clone();
        v_fold[3] = v_fold[3].translate(Vec3::new(0.6,-4.8,0.));
        assert!(!certifies(&v_fold, &knots, 1e-8));
        let mut u_fold = sections.clone();
        u_fold[6].control_points[5].pos.x -= 6.;
        assert!(!certifies(&u_fold, &knots, 1e-8));
        let mut changed_weight = sections.clone();
        changed_weight[2].control_points[4].weight += 1e-4;
        assert!(!certifies(&changed_weight, &knots, 1e-8));
        knots[3] = knots[2];
        assert!(!certifies(&sections, &knots, 1e-8));
    }
}
