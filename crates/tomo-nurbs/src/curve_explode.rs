//! Exact decomposition at geometrically distinct full-multiplicity seams.
use crate::{NurbsCurve, NurbsResult};
use tomo_geom::Vec3;

#[derive(Clone, Copy)]
struct KnotBreak {
    last: usize,
    discontinuous: bool,
}

/// Return native subcurves in traversal order and in their original knot
/// domains. A full-multiplicity knot is only a candidate: it can be a smooth
/// rational arc/ellipse subdivision or a degree-elevation artifact. A tangent
/// junction with a different geometric curvature (e.g. line–arc) is a break.
/// With no breaks the original curve, including its closed flag, is returned.
pub fn nurbs_explode_c0(curve: &NurbsCurve) -> NurbsResult<Vec<NurbsCurve>> {
    curve.validate()?;
    let p = curve.degree;
    if p == 0 {
        return Ok(vec![curve.clone()]);
    }
    let (a, b) = curve.domain();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < curve.knots.len() {
        let first = i;
        let u = curve.knots[i];
        i += 1;
        while i < curve.knots.len() && curve.knots[i] == u {
            i += 1;
        }
        if a < u && u < b && i - first >= p {
            runs.push(KnotBreak { last: i - 1, discontinuous: i - first > p });
        }
    }
    if runs.is_empty() {
        return Ok(vec![curve.clone()]);
    }

    let mut cuts = Vec::new();
    let mut start = None;
    let mut left = section(curve, start, Some(runs[0]))?;
    for (i, &at) in runs.iter().enumerate() {
        let right = section(curve, Some(at), runs.get(i + 1).copied())?;
        if at.discontinuous || is_component_break(&left, &right) {
            cuts.push(at);
        }
        left = right;
    }
    if cuts.is_empty() {
        return Ok(vec![curve.clone()]);
    }
    let mut pieces = Vec::with_capacity(cuts.len() + 1);
    for end in cuts.into_iter().map(Some).chain(std::iter::once(None)) {
        pieces.push(section(curve, start, end)?);
        start = end;
    }
    Ok(pieces)
}

/// Boehm's split extraction at a knot that already has full multiplicity:
/// no insertion arithmetic is needed, so poles and weights remain bitwise.
fn section(curve: &NurbsCurve, start: Option<KnotBreak>, end: Option<KnotBreak>) -> NurbsResult<NurbsCurve> {
    let p = curve.degree;
    let i = start.map_or(0, |s| s.last - p);
    let z = end.map_or(curve.control_points.len(), |s| s.last - p + usize::from(!s.discontinuous));
    let mut knots = match start {
        Some(s) => vec![curve.knots[s.last]; p + 1],
        None => Vec::new(),
    };
    knots.extend_from_slice(&curve.knots[start.map_or(0, |s| s.last + 1)..end.map_or(curve.knots.len(), |s| s.last + 1)]);
    if let Some(s) = end.filter(|s| !s.discontinuous) {
        knots.push(curve.knots[s.last]);
    }
    NurbsCurve::new(p, knots, curve.control_points[i..z].to_vec(), false)
}

fn length(v: Vec3) -> f64 {
    v.x.hypot(v.y).hypot(v.z)
}

fn endpoint_jet(curve: &NurbsCurve, is_start: bool) -> Option<(Vec3, Option<(Vec3, f64)>)> {
    let (a, b) = curve.domain();
    let (u, origin) = if is_start {
        (a, curve.control_points.first()?.pos)
    } else {
        (b, curve.control_points.last()?.pos)
    };
    // Anchor derivative work at the common pole, not at a distant world origin.
    let mut local = curve.translate(-origin);
    // Rational derivatives are unchanged by a common homogeneous gauge.
    // Normalize only the work copy so tiny authored weights do not send
    // an otherwise regular seam through the stationary-tangent fallback.
    let gauge = local.control_points.iter().map(|p| p.weight).fold(0., f64::max);
    for p in &mut local.control_points { p.weight /= gauge; }
    let v = local.derivative(u);
    let speed = length(v);
    if speed > 0. && speed.is_finite() {
        let tangent = Vec3::new(v.x/speed,v.y/speed,v.z/speed);
        let w = local.second_derivative(u);
        let w = Vec3::new(w.x/speed/speed,w.y/speed/speed,w.z/speed/speed);
        let scale = length(w);
        let curvature = scale.is_finite().then(|| (tangent.cross(w.cross(tangent)),scale));
        return Some((tangent,curvature));
    }
    // A stationary parameter can still have a geometric one-sided tangent.
    let d = if is_start {
        local.control_points.iter().map(|p| p.pos).find(|p| *p != Vec3::zero())
    } else {
        local.control_points.iter().rev().map(|p| -p.pos).find(|p| *p != Vec3::zero())
    }?;
    let span = length(d);
    (span > 0. && span.is_finite()).then(|| (Vec3::new(d.x/span,d.y/span,d.z/span),None))
}

fn is_component_break(left: &NurbsCurve, right: &NurbsCurve) -> bool {
    // This accounts for arithmetic noise in one-sided derivative operations,
    // not a world-unit gap or an arbitrary angular/curvature cutoff.
    let roundoff = 128. * f64::EPSILON * (left.degree + 1) as f64;
    let (Some((a, ka)), Some((b, kb))) = (endpoint_jet(left, false), endpoint_jet(right, true)) else {
        return false;
    };
    length(a-b) > roundoff || match (ka, kb) {
        (Some((a, sa)), Some((b, sb))) => length(a-b) > roundoff * sa.max(sb),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;
    use tomo_geom::Plane;

    #[test]
    fn extracts_line_and_two_span_arc_but_keeps_the_smooth_arc_knot() {
        let p = |x,y| Vec3::new(x,y,3.);
        let w = std::f64::consts::FRAC_1_SQRT_2;
        for start in [p(2.,-2.),p(3.,0.)] { // tangent and non-tangent incidence
            let curve = NurbsCurve::new(
                2, vec![0.,0.,0.,1.,1.,2.,2.,3.,3.,3.],
                [(start,1.), (start.lerp(p(2.,0.),0.5),1.), (p(2.,0.),1.),
                 (p(2.,2.),w), (p(0.,2.),1.), (p(-2.,2.),w), (p(-2.,0.),1.)]
                    .into_iter().map(|(p,w)|ControlPoint::new(p,w)).collect(), false,
            ).unwrap();
            let parts = nurbs_explode_c0(&curve).unwrap();
            assert_eq!(parts.len(),2);
            assert_eq!(parts[0],curve.subcurve(0.,1.).unwrap());
            assert_eq!(parts[1],curve.subcurve(1.,3.).unwrap());
            assert_eq!(parts[0].control_points,&curve.control_points[..=2]);
            assert_eq!(parts[1].control_points,&curve.control_points[2..]);
            for i in 0..=128 {
                let f = i as f64 / 128.;
                assert_eq!(parts[0].evaluate(f),curve.evaluate(f));
                let q = parts[1].evaluate(1.+2.*f);
                assert_eq!(q,curve.evaluate(1.+2.*f));
                assert!((q.distance(p(0.,0.))-2.).abs()<1e-12);
            }
        }
    }

    #[test]
    fn keeps_closed_smooth_circle_and_even_unevenly_parameterized_ellipse_whole() {
        let circle = NurbsCurve::circle_on_plane(Plane::xy(),2.).unwrap();
        assert_eq!(nurbs_explode_c0(&circle).unwrap(),vec![circle.clone()]);
        let mut ellipse = circle;
        for p in &mut ellipse.control_points {p.pos.x *= 1.75; p.pos.y *= 0.4;}
        ellipse.knots = vec![0.,0.,0.,0.125,0.125,0.5,0.5,0.75,0.75,1.,1.,1.];
        assert_eq!(nurbs_explode_c0(&ellipse).unwrap(),vec![ellipse]);
    }

    #[test]
    fn tiny_common_weight_gauge_preserves_breaks_and_authored_poles() {
        let p = |x,y| Vec3::new(x,y,0.);
        let make = |gauge| NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,2.,2.,2.],
            [(p(2.,-2.),1.),(p(2.,-1.),1.),(p(2.,0.),1.),(p(2.,2.),std::f64::consts::FRAC_1_SQRT_2),(p(0.,2.),1.)]
                .map(|(pos,w)|ControlPoint::new(pos,w*gauge)).to_vec(),false).unwrap();
        for gauge in [1.,1e-305] {
            let curve = make(gauge);
            let parts = nurbs_explode_c0(&curve).unwrap();
            assert_eq!(parts,[curve.subcurve(0.,1.).unwrap(),curve.subcurve(1.,2.).unwrap()]);
        }
        let mut smooth = NurbsCurve::circle_on_plane(Plane::xy(),2.).unwrap();
        for p in &mut smooth.control_points { p.weight *= 1e-305; }
        assert_eq!(nurbs_explode_c0(&smooth).unwrap(),vec![smooth]);
    }

    #[test]
    fn full_discontinuity_keeps_distinct_boundary_poles_without_filling_gap() {
        let poles = [0.,1.,3.,4.].map(|x|ControlPoint::unweighted(Vec3::new(x,0.,0.)));
        let curve = NurbsCurve::new(1,vec![0.,0.,1.,1.,2.,2.],poles.to_vec(),false).unwrap();
        let parts = nurbs_explode_c0(&curve).unwrap();
        assert_eq!(parts.len(),2);
        assert_eq!(parts[0].domain(),(0.,1.));
        assert_eq!(parts[1].domain(),(1.,2.));
        assert_eq!(parts[0].control_points,&poles[..2]);
        assert_eq!(parts[1].control_points,&poles[2..]);
    }

    #[test]
    fn retains_order_and_homogeneous_poles_across_multiple_breaks() {
        let controls = [(0.,0.,1.),(1.,0.,2.),(1.,1.,0.5),(2.,1.,1.25)]
            .into_iter().map(|(x,y,w)|ControlPoint::new(Vec3::new(x,y,0.),w)).collect();
        let curve = NurbsCurve::new(1,vec![0.,0.,1.,3.,7.,7.],controls,false).unwrap();
        let parts = nurbs_explode_c0(&curve).unwrap();
        assert_eq!(parts,[(0.,1.),(1.,3.),(3.,7.)].map(|(a,b)|curve.subcurve(a,b).unwrap()));
    }
}
