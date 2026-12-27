//! Recognize line/circle supports of authored rational quadratic Bézier spans.
//! Endpoints remain literal graph events; a support evaluation cannot replace them.
use super::{angles, ControlPoint, NurbsCurve, Vec3, GEOMETRY_TOLERANCE};

#[derive(Debug, Clone, Copy)]
pub(super) enum Support {
    Line { middle: f64 },
    Arc { center: Vec3, radius: f64, normal: Vec3, sweep: f64 },
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Span {
    pub(super) start: Vec3,
    pub(super) end: Vec3,
    pub(super) support: Support,
    knots: [f64; 2],
    weights: [f64; 3],
    pub(super) pole: Vec3,
}

impl Span {
    fn recognize(p: [ControlPoint; 3], knots: [f64; 2]) -> Option<Self> {
        let [a, b, c] = p.map(|p| p.pos);
        let scale = p[0].weight.max(p[1].weight).max(p[2].weight);
        let weights = p.map(|p| p.weight / scale);
        let [w0, w1, w2] = weights;
        if !(w0 > 0. && w1 > 0. && w2 > 0.) { return None; }

        let (d, chord) = (b - a, c - a);
        let length = chord.length();
        if !(length > 0. && length.is_finite()) { return None; }
        let axis = chord * length.recip();
        let middle = d.dot(axis) / length;
        // Don't normalize the chord before the determinant; keep the
        // residual of the product being subtracted through cancellation.
        let det = |a: f64, b: f64, c: f64, d: f64| {
            let cd = c * d;
            a.mul_add(b, -cd) + (-c).mul_add(d, cd)
        };
        let transverse = Vec3::new(det(chord.y,d.z,chord.z,d.y),
            det(chord.z,d.x,chord.x,d.z), det(chord.x,d.y,chord.y,d.x));
        let perpendicular = transverse.length() / length;
        // The perpendicular displacement is exactly the middle rational
        // Bernstein coefficient times its pole offset. Its maximum is
        // w1 / (w1 + sqrt(w0*w2)), regardless of chord length.
        let ends = w0.sqrt() * w2.sqrt();
        let bow = perpendicular * (w1 / (w1 + ends));
        let support = if perpendicular <= 8. * f64::EPSILON * d.length()
            && bow <= GEOMETRY_TOLERANCE
        {
            if !(0. ..=1.).contains(&middle) { return None; }
            Support::Line { middle }
        } else {
            let w = w1 / ends;
            if !(w > 0. && w < 1.) { return None; }
            let sin2 = (1. - w) * (1. + w);
            let m = chord * 0.5;
            let center = m - (d - m) * (w * w / sin2); // relative to the first pole
            let radius = center.length();
            if !(radius > 0. && radius.is_finite()) { return None; }

            if !circle_certificate([Vec3::zero(), d, chord], weights, center, radius,
                GEOMETRY_TOLERANCE) { return None; }
            let normal = d.cross(chord).normalize();
            let sweep = 2. * angles::bearing(w, sin2.sqrt());
            Support::Arc { center: a + center, radius, normal, sweep }
        };
        Some(Self { start: a, end: c, support, knots, weights, pole: b })
    }

    /// Reuse an adjacent span's circle only when it certifies this entire
    /// original Bézier at support arithmetic roundoff, not model snap distance.
    pub(super) fn supports_circle(&self, center: Vec3, radius: f64) -> bool {
        let origin = self.start;
        let points = [Vec3::zero(), self.pole - origin, self.end - origin];
        let center = center - origin;
        let roundoff = 64. * f64::EPSILON * radius;
        circle_certificate(points, self.weights, center, radius, roundoff.min(GEOMETRY_TOLERANCE))
    }

    /// Invert the geometry fraction, not the Bézier parameter. Exact graph
    /// endpoints return the literal NURBS knot even after gauge changes.
    pub(super) fn parameter_at_fraction(&self, fraction: f64) -> f64 {
        let [a, b] = self.knots;
        if fraction == 0. { return a; }
        if fraction == 1. { return b; }
        let [w0, w1, w2] = self.weights;
        let t = match self.support {
            Support::Arc { sweep, .. } => {
                let x = w0.sqrt() * angles::sin_cos(0.5 * sweep * fraction).0;
                let y = w2.sqrt() * angles::sin_cos(0.5 * sweep * (1. - fraction)).0;
                x / (x + y)
            }
            Support::Line { middle } => {
                // Positive weights and ordered collinear poles give a monotone
                // rational quadratic. Bracket its inverse in the authored span.
                let (mut lo, mut hi) = (0., 1.);
                loop {
                    let t = lo + (hi - lo) * 0.5;
                    let s = 1. - t;
                    let (a, b, c) = (s * s * w0, 2. * s * t * w1, t * t * w2);
                    let at = (b * middle + c) / (a + b + c);
                    if at == fraction || t == lo || t == hi { break t; }
                    if at < fraction { lo = t; } else { hi = t; }
                }
            }
        };
        (b - a).mul_add(t, a)
    }
}

// Product of the degree-2 Bernstein numerator with itself minus the
// squared denominator, divided by r². Its degree-4 coefficients bound all
// original points, not just the sample or endpoint positions.
fn circle_certificate(points: [Vec3; 3], weights: [f64; 3], center: Vec3, radius: f64, tolerance: f64) -> bool {
    let vectors = points.map(|v| (v - center) * radius.recip());
    let p = |i: usize, j: usize| (vectors[i].dot(vectors[j]) - 1.) * weights[i] * weights[j];
    let q = [p(0, 0), p(0, 1), (p(0, 2) + 2. * p(1, 1)) / 3., p(1, 2), p(2, 2)];
    let min_weight = weights.into_iter().fold(1., f64::min);
    q.into_iter().all(|c| c.abs() * radius <= tolerance * min_weight * min_weight)
}

/// A quadratic C0 chain already consists of Bézier spans; use original poles
/// and knot endpoints without resampling, knot normalization or reconstruction.
pub(super) fn spans(curve: &NurbsCurve) -> Option<Vec<Span>> {
    let n = curve.control_points.len();
    if curve.degree != 2 || n < 3 || n % 2 != 1 { return None; }
    let knots = &curve.knots;
    if knots[..3] != [knots[2]; 3] || knots[n..] != [knots[n]; 3] { return None; }
    curve.control_points.windows(3).step_by(2).enumerate().map(|(i, p)| {
        let k = 2 * i + 2;
        let range = [knots[k], knots[k + 1]];
        if !(range[0] < range[1] && knots[k + 1] == knots[k + 2]) { return None; }
        Span::recognize([p[0], p[1], p[2]], range)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_inverse(curve: &NurbsCurve, span: &Span, f: f64) {
        let point = curve.point_at(span.parameter_at_fraction(f));
        let expected = match span.support {
            Support::Arc { center, radius, normal, sweep } => {
                let x = (span.start - center).normalize();
                let y = normal.cross(x);
                let (s, c) = angles::sin_cos(f * sweep);
                center + (x * c + y * s) * radius
            }
            Support::Line { .. } => span.start.lerp(span.end, f),
        };
        assert!(point.distance(expected) <= GEOMETRY_TOLERANCE, "{f}: {point:?} != {expected:?}");
    }

    #[test]
    fn extracts_actual_curve_boolean_lens_checkpoint_without_replacing_endpoints() {
        // Authoritative delete-all/lens:1 at rev8 from curve_boolean_regions_wire.
        let controls = [
            [5., 0., 7., 1.],
            [5., 2.5, 7., 0.8944271909999159],
            [3.0000000000000004, 3.999999999999999, 7., 1.],
            [1., 2.5000000000000013, 7., 0.8944271909999157],
            [1., 1.6081226496766364e-15, 7., 1.],
            [0.9999999999999982, -2.499999999999999, 7., 0.8944271909999157],
            [2.999999999999999, -3.999999999999999, 7., 1.],
            [5., -2.500000000000002, 7., 0.8944271909999157],
            [5., 0., 7., 1.],
        ].map(|[x, y, z, w]| ControlPoint::new(Vec3::new(x, y, z), w));
        let knots = vec![0., 0., 0., 1., 1., 2., 2., 3., 3., 4., 4., 4.];
        let curve = NurbsCurve::unchecked(2, knots, controls.to_vec(), true);
        let spans = spans(&curve).unwrap();
        assert_eq!(spans.len(), 4);
        for (i, span) in spans.iter().enumerate() {
            assert_eq!((span.start, span.end), (controls[2*i].pos, controls[2*i+2].pos));
            assert_eq!((span.parameter_at_fraction(0.), span.parameter_at_fraction(1.)), (i as f64, i as f64 + 1.));
            let Support::Arc { center, radius, normal, .. } = span.support else { panic!("lost a circular span"); };
            let center_x = if [0, 3].contains(&i) { 0. } else { 6. };
            assert!(center.distance(Vec3::new(center_x, 0., 7.)) <= GEOMETRY_TOLERANCE);
            assert!((radius - 5.).abs() <= GEOMETRY_TOLERANCE && normal.z > 0.);
            for f in [0.03, 0.28, 0.73, 0.98] { verify_inverse(&curve, span, f); }
        }
        assert_eq!(spans.last().unwrap().end, spans[0].start);
    }

    #[test]
    fn reverses_native_arc_and_line_parameterization_under_unequal_weights_and_gauge() {
        let arc = [Vec3::unit_x(), Vec3::new(1., 1., 0.), Vec3::unit_y()];
        let line = [Vec3::zero(), Vec3::new(0.2, 0., 0.), Vec3::unit_x()];
        for gauge in [0.0625, 1., 32.] {
            for (p, w) in [(arc, 6. * std::f64::consts::FRAC_1_SQRT_2), (line, 2.)] {
                let controls = p.into_iter().zip([4., w, 9.])
                    .map(|(p, w)| ControlPoint::new(p, w * gauge)).collect();
                let curve = NurbsCurve::unchecked(2, vec![-2., -2., -2., 7., 7., 7.], controls, false);
                for curve in [curve.clone(), curve.reverse()] {
                    let span = spans(&curve).unwrap().pop().unwrap();
                    assert_eq!(span.parameter_at_fraction(0.), -2.);
                    assert_eq!(span.parameter_at_fraction(1.), 7.);
                    assert!((span.parameter_at_fraction(0.5) - 2.5).abs() > 0.2);
                    for f in [0.02, 0.25, 0.5, 0.91] { verify_inverse(&curve, &span, f); }
                }
            }
        }
    }

    #[test]
    fn does_not_promote_other_quadratics_or_a_reversing_line_to_arc_spans() {
        for (middle, w) in [
            (Vec3::new(1., 1.1, 0.), std::f64::consts::FRAC_1_SQRT_2),
            (Vec3::new(1., 1., 0.), 1.),
            (Vec3::new(-1., 2., 0.), 0.5),
        ] {
            let curve = NurbsCurve::unchecked(2, vec![0., 0., 0., 1., 1., 1.],
                vec![ControlPoint::unweighted(Vec3::unit_x()), ControlPoint::new(middle, w),
                     ControlPoint::unweighted(Vec3::unit_y())], false);
            assert!(spans(&curve).is_none());
        }
    }
}
