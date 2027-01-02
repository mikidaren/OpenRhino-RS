//! Certified volume and centroid.
use super::*;

fn bounded_roof_moments(b: &BrepBodyV2, tol: f64) -> Option<Result<SolidMoments, BrepV2Error>> {
    if (
        b.faces.len(),
        b.edges.len(),
        b.vertices.len(),
        b.loops.len(),
        b.coedges.len(),
    ) != (6, 12, 8, 6, 24)
    {
        return None;
    }
    let mut roofs = b.faces.iter().filter_map(|f| match &f.surface {
        Surface3D::NurbsSurface { surface } => Some((f, surface)),
        _ => None,
    });
    let (face, s) = roofs.next()?;
    if roofs.next().is_some()
        || face.orientation != Orientation::Forward
        || b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            != 5
        || (s.num_u, s.num_v, s.control_points.len()) != (3, 3, 9)
    {
        return None;
    }
    let (width, depth) = (s.control_points[6].pos.x, s.control_points[2].pos.y);
    let (eave, center, weight) = super::super::roof_graph::bounded_rational_roof(s, width, depth, tol)?;
    Some((|| {
        const OP: &str = "volume_centroid";
        full_tensor_face(b, face, s, OP)?;
        let (volume, height) = rational_roof_integrals(width, depth, eave, center, weight)?;
        let local = Vec3::new(width * 0.5, depth * 0.5, height);
        let budget = (width.min(depth).min(eave.min(center)) * 1e-6).min(1e-6);
        let centroid = placed(
            b.placement.frame().origin,
            b.placement.world_vector(local)?,
            budget,
        )?;
        Ok(SolidMoments { volume, centroid })
    })())
}

fn rational_roof_integrals(
    width: f64,
    depth: f64,
    eave: f64,
    center: f64,
    weight: f64,
) -> Result<(f64, f64), BrepV2Error> {
    const OP: &str = "volume_centroid";
    let exact = Iv::exact;
    let div = |a: Iv, d: Iv| {
        a.deweight(d)
            .map_err(|_| unsupported(OP, "rational roof moment denominator is not certified"))
    };
    // For g=4u(1-u)v(1-v), D=1+(weight-1)g, and physical XY
    // Jacobian J, integrate g^m J / D^m by its convergent power series.
    // Integrating (p-c)·grad(g) times g^k by parts gives
    // -2*integral(g^(k+1))/(k+1); boundary terms vanish since g=0
    // on the eaves. After collecting terms, the recurrence factors given
    // below are exact rational ratios between successive coefficients.
    // Sterbenz's lemma makes 1-weight exact on the admitted weight interval.
    let delta = 1. - weight;
    let series = |second: bool| -> Result<Iv, BrepV2Error> {
        let mut term = if second {
            div(exact(4.), exact(225.))?
        } else {
            div(exact(1.), exact(9.))?
        };
        let mut sum = exact(0.);
        for n in 0_u32..24 {
            sum = sum.plus(term);
            let (num, den) = if second {
                (
                    (n + 2) * (n + 3) * (n + 5),
                    (n + 1) * (2 * n + 7) * (2 * n + 7),
                )
            } else {
                ((n + 2) * (n + 4), (2 * n + 5) * (2 * n + 5))
            };
            term = term
                .times(div(exact(f64::from(num)), exact(f64::from(den)))?)
                .scale(delta);
        }
        // term is now the first omitted term. Each successive-term ratio
        // is bounded by 1/4 (first moment) or 5/12
        // (second), so doubling its outward magnitude bounds either tail.
        let tail = (2. * term.lo.abs().max(term.hi.abs())).next_up();
        Ok(sum.plus(Iv {
            lo: -tail,
            hi: tail,
        }))
    };
    let j1 = series(false)?;
    let j2 = series(true)?;
    // Normalize height to prevent an avoidable squared-height overflow.
    let scale = exact(eave.max(center));
    let e = div(exact(eave), scale)?;
    let k = div(exact(center).minus(exact(eave)), scale)?.scale(weight);
    let height_mean = e.plus(k.times(j1));
    let vertical_moment = e
        .times(e)
        .scale(0.5)
        .plus(e.times(k).times(j1))
        .plus(k.times(k).times(j2).scale(0.5));
    let volume = exact(width)
        .times(exact(depth))
        .times(scale.times(height_mean));
    let center_z = scale.times(div(vertical_moment, height_mean)?);
    let midpoint = |iv: Iv| {
        if !iv.lo.is_finite() || !iv.hi.is_finite() || iv.lo <= 0. || iv.hi - iv.lo > iv.lo * 2e-12
        {
            return Err(unsupported(
                OP,
                "rational roof moment interval is not sufficiently tight",
            ));
        }
        Ok(iv.lo + (iv.hi - iv.lo) * 0.5)
    };
    Ok((midpoint(volume)?, midpoint(center_z)?))
}

/// Volume and centroid of a supported closed shell.
///
/// Polynomial roofs use exact-degree integration; the bounded rational roof
/// uses directed moment enclosures with a proved series tail. Neither path
/// reports a roof surface area. Ordinary primitives retain their analytic
/// mass-property path.
pub fn volume_centroid(b: &BrepBodyV2, tolerance: f64) -> Result<SolidMoments, BrepV2Error> {
    if super::super::revolved_sector_solid::candidate(b) || super::super::hemisphere_shell::candidate(b) {
        let m = measure_with_tolerance(b, tolerance)?;
        return Ok(SolidMoments { volume: m.volume, centroid: m.centroid });
    }
    if super::has_open_analytic_skin(b) {
        return Err(unsupported("volume_centroid", "solid moments require a closed analytic support"));
    }
    if super::super::native_subd::candidate(b) {return Err(unsupported("volume_centroid","SubD limit is measured numerically, not an analytic solid certificate"));}
    if super::super::subd_limit::periodic::candidate(b) {
        super::super::validate::validate(b,tolerance)?;
        return super::super::subd_limit::periodic::certificate(b,tolerance)?.moments(b,tolerance);
    }

    if super::super::boolean::oblique_cylinder::candidate(b)
        && super::super::boolean::oblique_cylinder::proof(b, tolerance).is_ok()
    {
        let m = measure_with_tolerance(b, tolerance)?;
        return Ok(SolidMoments { volume: m.volume, centroid: m.centroid });
    }
    if super::super::boolean::level_graph_cone::candidate(b) {
        super::super::validate::validate(b,tolerance)?;
        return super::super::boolean::level_graph_cone::certificate(b,tolerance)?.moments(b);
    }
    if super::super::boolean::level_graph_cylinder::candidate(b) {
        super::super::validate::validate(b,tolerance)?;
        return super::super::boolean::level_graph_cylinder::certificate(b,tolerance)?.moments(b);
    }
    if super::super::boolean::height_partition::candidate(b) {
        super::super::validate::validate(b, tolerance)?;
        return super::super::boolean::height_partition::certificate(b,tolerance)?.moments(b);
    }
    if super::super::rounded_corner_band::candidate(b) {
        super::super::validate::validate(b,tolerance)?;
        return super::super::rounded_corner_band::certificate(b,tolerance)?.moments(b);
    }
    if super::super::ruled_tower::candidate(b) {
        super::super::validate::validate(b,tolerance)?;
        return super::super::ruled_tower::moments(b);
    }
    if super::super::rounded_rectangle_loft::candidate(b) {
        super::super::validate::validate(b,tolerance)?;
        return super::super::rounded_rectangle_loft::certificate(b,tolerance)?.moments(b);
    }
    if super::super::section_sweep::candidate(b) {
        super::super::validate::validate(b, tolerance)?;
        return super::super::section_sweep::certificate(b, tolerance)?.moments(b);
    }
    if let Some(moments) = super::super::fillet::variable_fillet::certified_section_moments(b, tolerance) {
        return moments;
    }
    if let Some(proof) = super::super::validate::weighted_closed_ridge_certificate(b, tolerance) {
        return closed_ridge_rational_moments::closed_ridge_rational_moments(b, proof?);
    }
    if !b
        .faces
        .iter()
        .any(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface} if !planar_tensor(surface)))
    {
        let m = measure_with_tolerance(b, tolerance)?;
        return Ok(SolidMoments {
            volume: m.volume,
            centroid: m.centroid,
        });
    }
    super::super::validate::validate(b, tolerance)?;
    if super::super::validate::closed_graph_candidate(b) {
        // The preceding shell proof gives a one-to-one affine XY projection,
        // one downward horizontal floor and a polynomial Z. Integrate actual
        // vertical columns rather than pretending the trimmed wall is a chord.
        let s = b
            .faces
            .iter()
            .find_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface: s } => Some(s),
                _ => None,
            })
            .ok_or_else(|| unsupported("volume_centroid", "missing curved roof"))?;
        let floor = b
            .faces
            .iter()
            .find_map(|f| match f.surface {
                Surface3D::Plane { frame } if frame.normal.z.abs() == 1. => Some(frame.origin.z),
                _ => None,
            })
            .ok_or_else(|| unsupported("volume_centroid", "missing horizontal floor"))?;
        let p = s.control_points[0].pos;
        let a = s.control_points[(s.num_u - 1) * s.num_v].pos - p;
        let c = s.control_points[s.num_v - 1].pos - p;
        let det = (a.x * c.y - a.y * c.x).abs();
        let (u0, u1) = s.domain_u();
        let (v0, v1) = s.domain_v();
        let wu = gauss_legendre(s.degree_u + 1)?;
        let wv = gauss_legendre(s.degree_v + 1)?;
        let mut mean = 0.;
        let mut q = Vec3::zero();
        for &(u, x) in &wu {
            for &(v, y) in &wv {
                let pt = s.evaluate(u0 + (u1 - u0) * u, v0 + (v1 - v0) * v);
                let h = pt.z - floor;
                let w = x * y * h;
                mean += w;
                q = q + Vec3::new(pt.x - p.x, pt.y - p.y, h * 0.5) * w;
            }
        }
        let volume = det * mean;
        if !volume.is_finite()
            || volume <= 0.
            || !mean.is_finite()
            || ![q.x, q.y, q.z].iter().all(|x| x.is_finite())
        {
            return Err(unsupported(
                "volume_centroid",
                "nonrepresentable curved roof moments",
            ));
        }
        return Ok(SolidMoments {
            volume,
            centroid: b
                .placement
                .world_point(Vec3::new(p.x, p.y, floor) + q * (1. / mean))?,
        });
    }
    if let Some(proof) = super::super::validate::closed_ridge_certificate(b, tolerance) {
        return closed_ridge_moments::closed_ridge_moments(b, proof?);
    }
    if b.shells.len() != 1 || b.shells[0].kind != ShellKind::Outer {
        return Err(unsupported(
            "volume_centroid",
            "requires a closed outward shell",
        ));
    }
    if let Some(s) = right_quarter_sector(b) {
        let m = place_properties(b, s.properties(b)?)?;
        return Ok(SolidMoments {
            volume: m.volume,
            centroid: m.centroid,
        });
    }
    if let Some(moments) = bounded_roof_moments(b, tolerance) {
        return moments;
    }
    let org = b
        .vertices
        .first()
        .ok_or_else(|| unsupported("volume_centroid", "no local reference vertex"))?
        .position;
    let mut v3 = 0.;
    let mut q4 = Vec3::zero();
    let mut bb = BoundingBox::empty();
    let mut npoints = 0;
    for v in &b.vertices {
        bb.expand(v.position)
    }
    for f in &b.faces {
        match &f.surface {
            Surface3D::Plane { .. } => {
                let (_, v, q) = planar_integrals(b, f, org)?;
                v3 += v;
                q4 = q4 + q;
            }
            Surface3D::NurbsSurface { surface: s } => {
                if s.degree_u == 0
                    || s.degree_v == 0
                    || s.degree_u > 16
                    || s.degree_v > 16
                    || s.control_points.is_empty()
                    || !s
                        .control_points
                        .iter()
                        .all(|p| p.weight == s.control_points[0].weight)
                {
                    return Err(unsupported(
                        "volume_centroid",
                        "non-polynomial or high-degree tensor integrand",
                    ));
                }
                full_tensor_face(b, f, s, "volume_centroid")?;
                let mut local = s.clone();
                for c in &mut local.control_points {
                    c.pos = c.pos - org;
                    c.weight = 1.;
                }
                let gu = gauss_legendre(2 * s.degree_u)?;
                let gv = gauss_legendre(2 * s.degree_v)?;
                let orient = if f.orientation == Orientation::Forward {
                    1.
                } else {
                    -1.
                };
                // S.(Su×Sv) has degree <=(3p-1,3q-1); multiplying by S
                // gives <=(4p-1,4q-1). A (2p,2q) Gauss rule integrates
                // both polynomials exactly in real arithmetic on each knot span.
                for u in local.knots_u[s.degree_u..=s.num_u]
                    .windows(2)
                    .filter(|w| w[0] < w[1])
                {
                    for v in local.knots_v[s.degree_v..=s.num_v]
                        .windows(2)
                        .filter(|w| w[0] < w[1])
                    {
                        npoints += gu.len() * gv.len();
                        if npoints > 200000 {
                            return Err(unsupported(
                                "volume_centroid",
                                "polynomial integration budget",
                            ));
                        }
                        for &(a, wa) in &gu {
                            for &(z, wz) in &gv {
                                let (p, du, dv) = local.derivatives(
                                    u[0] + (u[1] - u[0]) * a,
                                    v[0] + (v[1] - v[0]) * z,
                                );
                                let weight = orient * wa * wz * (u[1] - u[0]) * (v[1] - v[0]);
                                let flux = p.dot(du.cross(dv)) * weight;
                                v3 += flux;
                                q4 = q4 + p * flux;
                            }
                        }
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "volume_centroid",
                    "unsupported mixed shell integrand",
                ))
            }
        }
    }
    let volume = v3 / 3.;
    if !volume.is_finite() || volume <= 0. {
        return Err(unsupported("volume_centroid", "invalid integrated volume"));
    }
    let e = bb.max - bb.min;
    let scale = e.x.max(e.y).max(e.z);
    let ctr = placed(
        b.placement.frame().origin,
        b.placement.world_vector(org + q4 * (0.25 / volume))?,
        (scale * 1e-6).min(1e-6),
    )?;
    Ok(SolidMoments {
        volume,
        centroid: ctr,
    })
}
/// Gauss–Legendre abscissae and weights on [0,1], via the three-term
/// Legendre recurrence and Newton correction. n=2..32 by construction.
fn gauss_legendre(n: usize) -> Result<Vec<(f64, f64)>, BrepV2Error> {
    let recurrence = |x: f64| {
        let (mut a, mut b) = (1., x);
        for k in 2..=n {
            let c = ((2 * k - 1) as f64 * x * b - (k - 1) as f64 * a) / k as f64;
            a = b;
            b = c;
        }
        (b, n as f64 * (a - x * b) / (1. - x * x))
    };
    let mut out = vec![];
    for k in 0..n {
        let mut x = (PI * (k as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut done = false;
        for _ in 0..32 {
            let (v, d) = recurrence(x);
            let xn = x - v / d;
            if (x - xn).abs() <= 4. * f64::EPSILON {
                x = xn;
                done = true;
                break;
            }
            x = xn;
        }
        let (_, d) = recurrence(x);
        let w = 1. / ((1. - x * x) * d * d);
        if !done || !w.is_finite() {
            return Err(unsupported(
                "volume_centroid",
                "Gauss abscissae failed to converge",
            ));
        }
        out.push(((x + 1.) * 0.5, w));
    }
    Ok(out)
}

pub(in super::super) fn full_tensor_face(
    b: &BrepBodyV2,
    f: &Face,
    s: &crate::NurbsSurface,
    op: &'static str,
) -> Result<(), BrepV2Error> {
    let (u, v) = (
        (f.domain.u.min, f.domain.u.max),
        (f.domain.v.min, f.domain.v.max),
    );
    if u != s.domain_u() || v != s.domain_v() {
        return Err(unsupported(op, "partial NURBS domain"));
    }
    let rings = trims(b, f)?;
    let [r] = &rings[..] else {
        return Err(unsupported(op, "expected one rectangular patch loop"));
    };
    let corners = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
    let mut sides = std::collections::BTreeSet::new();
    for c in r {
        let PCurve2D::Line { start, end, .. } = c else {
            return Err(unsupported(op, "nonrectangular UV trim"));
        };
        let (start, end) = if f.orientation == Orientation::Forward {
            (start, end)
        } else {
            (end, start)
        };
        let side = (0..4)
            .find(|&i| corners[i] == *start && corners[(i + 1) % 4] == *end)
            .ok_or_else(|| unsupported(op, "incomplete UV rectangle"))?;
        if !sides.insert(side) {
            return Err(unsupported(op, "duplicate UV side"));
        }
    }
    if sides.len() != 4 {
        return Err(unsupported(op, "missing UV side"));
    }
    Ok(())
}

