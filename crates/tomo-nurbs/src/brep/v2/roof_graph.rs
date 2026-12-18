//! Conservative body-local certificate for a bounded rational roof graph.

/// Certify a single normalized quadratic Bézier span over a rectangle at
/// local (0,0), with floor z=0 and flat eaves. Returns (eave, center, weight).
/// Ordinary shell validation still proves the four wall/eave/floor links.
pub(super) fn bounded_rational_roof(
    s: &crate::NurbsSurface,
    width: f64,
    depth: f64,
    tolerance: f64,
) -> Option<(f64, f64, f64)> {
    const KNOTS: [f64; 6] = [0., 0., 0., 1., 1., 1.];
    if (
        s.num_u,
        s.num_v,
        s.degree_u,
        s.degree_v,
        s.control_points.len(),
    ) != (3, 3, 2, 2, 9)
        || s.knots_u.as_slice() != &KNOTS[..]
        || s.knots_v.as_slice() != &KNOTS[..]
        || !tolerance.is_finite()
        || tolerance <= 0.
    {
        return None;
    }
    let eave = s.control_points[0].pos.z;
    let center = s.control_points[4].pos.z;
    let w = s.control_points[4].weight;
    let dimensions = [width, depth, eave, center];
    if !dimensions.iter().all(|x| x.is_finite() && *x > tolerance)
        || !(0.5..=1.5).contains(&w)
        || w == 1.
        || width * 0.5 * 2. != width
        || depth * 0.5 * 2. != depth
    {
        return None;
    }
    let error_budget = dimensions.into_iter().fold(0_f64, f64::max) * (128. * f64::EPSILON);
    let area = width * depth;
    if error_budget >= tolerance
        || dimensions
            .into_iter()
            .any(|d| d - tolerance <= error_budget)
        || !area.is_finite()
        || !(area * eave.max(center)).is_finite()
        || area * (eave.min(center) - error_budget) <= 0.
    {
        return None;
    }
    for (i, p) in s.control_points.iter().enumerate() {
        let middle = i == 4;
        if p.pos.x != [0., width * 0.5, width][i / 3]
            || p.pos.y != [0., depth * 0.5, depth][i % 3]
            || p.pos.z != if middle { center } else { eave }
            || p.weight != if middle { w } else { 1. }
        {
            return None;
        }
    }
    // Let c=(1/2,1/2), g=4u(1-u)v(1-v), t=w-1, D=1+t*g.
    // Normalized XY is F(p)=c+(p-c)/D. It fixes the footprint boundary
    // and preserves rays from c. The radial derivative is
    // (1+t*(g-(p-c)·∇g))/D². For a=4(u-1/2)^2,b=4(v-1/2)^2,
    // the bracket g-(p-c)·∇g=(1+a+b-3ab)/4 lies in [0,1/2] by
    // bilinear corner extrema. So D>=7/8 and the radial numerator is
    // >=3/4 throughout: injective positive graph onto the whole rectangle.
    // Z is a positive rational convex combination of control heights.
    // On each boundary g=0 and the authored unit weights make the
    // isocurve the exact complete affine eave, not just the same locus.
    Some((eave, center, w))
}
