//! Certified area bounds and affine sheets.
use super::*;

#[path = "periodic_rational_area.rs"]
mod periodic_rational_area;

// Normalize only numerical integration coordinates. Do not modify
// authoritative UVs, edge directions, support control net or placement.
fn affine_sheet_integrals(
    b: &BrepBodyV2,
    f: &Face,
    chart: &super::super::affine_trim::Chart,
) -> Result<(Iv, [Iv; 2], Iv), BrepV2Error> {
    const OP: &str = "affine_sheet";
    let i = Iv::exact;
    let spans = [f.domain.u, f.domain.v];
    let chart_uv = |p: [f64; 2]| -> Result<[Iv; 2], BrepV2Error> {
        let component = |k: usize| {
            let d = i(spans[k].max).minus(i(spans[k].min));
            i(p[k])
                .minus(i(spans[k].min))
                .deweight(d)
                .map_err(|_| unsupported(OP, "unrepresentable spline parameter interval"))
        };
        Ok([component(0)?, component(1)?])
    };
    let mut twice = i(0.);
    let mut n = [i(0.); 2];
    let sign = if f.orientation == Orientation::Forward {
        1.
    } else {
        -1.
    };
    for (j, ring) in trims(b, f)?.into_iter().enumerate() {
        let mut d_ring = i(0.);
        // Geometry validation permits a tolerance between adjacent UV
        // witnesses. Exact integration must not silently bridge that gap.
        for (c, next) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (
                PCurve2D::Line { start, end, .. },
                PCurve2D::Line {
                    start: next_start, ..
                },
            ) = (*c, *next)
            else {
                return Err(unsupported(
                    OP,
                    "affine sheet integrals require straight UV trim segments",
                ));
            };
            if end != next_start {
                return Err(unsupported(
                    OP,
                    "affine sheet trim is not exactly closed in UV",
                ));
            }
            let (u, v) = (chart_uv(*start)?, chart_uv(*end)?);
            let c = u[0].times(v[1]).minus(v[0].times(u[1])).scale(sign);
            d_ring = d_ring.plus(c);
            for j in 0..2 {
                n[j] = n[j].plus(u[j].plus(v[j]).times(c));
            }
        }
        if if j == 0 {
            d_ring.lo <= 0.
        } else {
            d_ring.hi >= 0.
        } {
            return Err(unsupported(
                OP,
                "affine sheet exterior or cutout winding could not be certified",
            ));
        }
        twice = twice.plus(d_ring);
    }
    if !twice.lo.is_finite() || !twice.hi.is_finite() || twice.lo <= 0. {
        return Err(unsupported(
            OP,
            "net trimmed area cannot be proved positive",
        ));
    }
    let j = interval_norm(interval_cross(
        interval_vec(chart.du),
        interval_vec(chart.dv),
    ));
    let area = twice.scale(0.5).times(j);
    Ok((area, n, twice))
}

/// Absolute error budgets bound the area interval in m² and each world coordinate in m.
/// Unsupported shapes, extremely narrow annuli and world-coordinate
/// precision loss fail closed rather than returning a sampled centroid.
pub fn affine_sheet_bounds(
    b: &BrepBodyV2,
    geometry_tol: f64,
    area_error: f64,
    centroid_error: f64,
) -> Result<AffineSheetBounds, BrepV2Error> {
    if super::super::native_subd::candidate(b) {return Err(unsupported("affine_sheet_bounds","SubD limit uses native numerical integration, not a B-Rep chart certificate"));}
    const OP: &str = "affine_sheet";
    for (v, field) in [
        (area_error, "area_error"),
        (centroid_error, "centroid_error"),
    ] {
        if !v.is_finite() || v <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field,
                reason: "must be finite and positive".into(),
            });
        }
    }
    super::super::validate::validate(b, geometry_tol)?;
    let [f] = b.faces.as_slice() else {
        return Err(unsupported(OP, "requires one affine trimmed sheet"));
    };
    let chart = super::super::affine_trim::open_with_hole(b, f).ok_or_else(|| {
        unsupported(
            OP,
            "requires exactly affine quadratic support with polygonal holes",
        )
    })?;
    let (area, n, twice) = affine_sheet_integrals(b, f, &chart)?;
    let denom = twice.scale(3.);
    let a = n[0]
        .deweight(denom)
        .map_err(|_| unsupported(OP, "unrepresentable chart centroid"))?;
    let c = n[1]
        .deweight(denom)
        .map_err(|_| unsupported(OP, "unrepresentable chart centroid"))?;
    let (o, u, v) = (
        interval_vec(chart.frame.origin),
        interval_vec(chart.du),
        interval_vec(chart.dv),
    );
    let local = std::array::from_fn::<_, 3, _>(|j| o[j].plus(u[j].times(a)).plus(v[j].times(c)));
    let f = b.placement.frame();
    let (o, x, y, z) = (
        interval_vec(f.origin),
        interval_vec(f.x_axis),
        interval_vec(f.y_axis),
        interval_vec(f.normal),
    );
    let world = std::array::from_fn::<_, 3, _>(|j| {
        o[j].plus(x[j].times(local[0]))
            .plus(y[j].times(local[1]))
            .plus(z[j].times(local[2]))
    });
    let width = |q: Iv| (q.hi - q.lo).next_up();
    if !area.lo.is_finite()
        || !area.hi.is_finite()
        || area.lo <= 0.
        || width(area) > area_error
        || world
            .iter()
            .any(|q| !q.lo.is_finite() || !q.hi.is_finite() || width(*q) > centroid_error)
    {
        return Err(unsupported(
            OP,
            "requested affine sheet measurement precision cannot be represented",
        ));
    }
    Ok(AffineSheetBounds {
        area: AreaBounds {
            lower: area.lo,
            upper: area.hi,
        },
        centroid_lower: world.map(|q| q.lo),
        centroid_upper: world.map(|q| q.hi),
    })
}

fn bounded_revolution_area(
    curve: &crate::NurbsCurve,
    origin: Vec3,
    axis: Vec3,
    angle: f64,
    budget: f64,
) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let p = &curve.control_points;
    // A complete positive-weight degree-one meridian lies exactly on
    // the line between its two control points. In the certified radial
    // plane the lateral area is swept angle × mean radius × line length;
    // weights reparameterize the line, not the geometry.
    if curve.degree == 1 && p.len()==2 && axis==Vec3::unit_z()
        && p.iter().all(|q|q.pos.x>origin.x && q.pos.y==origin.y)
    {
        let e=Iv::exact;
        let r0=e(p[0].pos.x).minus(e(origin.x));
        let r1=e(p[1].pos.x).minus(e(origin.x));
        let line=interval_norm([e(p[1].pos.x).minus(e(p[0].pos.x)),e(0.),e(p[1].pos.z).minus(e(p[0].pos.z))]);
        let turn=Iv{lo:angle.next_down(),hi:angle.next_up()};
        let area=r0.plus(r1).scale(0.5).times(line).times(turn);
        if area.lo.is_finite() && area.hi.is_finite() && area.lo>0. && area.hi-area.lo<=budget {
            return Ok(area);
        }
        return Err(unsupported(OP,"linear meridian area exceeds requested numerical precision"));
    }
    if curve.degree != 2
        || p.len() != 3
        || axis != Vec3::unit_z()
        || p.iter().any(|q| q.pos.x <= origin.x || q.pos.y != origin.y)
        || p.windows(2).any(|q| q[1].pos.z <= q[0].pos.z)
    {
        return Err(unsupported(
            OP,
            "expected a complete off-axis quadratic revolved sheet",
        ));
    }
    let exact = Iv::exact;
    let max = p.iter().map(|q| q.weight).fold(0.0, f64::max);
    let mut w = [exact(0.); 3];
    for i in 0..3 {
        w[i] = exact(p[i].weight)
            .deweight(exact(max))
            .map_err(|_| unsupported(OP, "cannot normalize revolve weights"))?;
    }
    let radial =
        std::array::from_fn::<_, 3, _>(|i| exact(p[i].pos.x).minus(exact(origin.x)).times(w[i]));
    let diff = |i: usize, j: usize, k: f64| {
        let factor = w[i].times(w[j]).scale(k);
        [
            exact(p[j].pos.x).minus(exact(p[i].pos.x)).times(factor),
            exact(p[j].pos.z).minus(exact(p[i].pos.z)).times(factor),
        ]
    };
    let h = [diff(0, 1, 2.), diff(0, 2, 1.), diff(1, 2, 2.)];
    // With normalized meridian parameter t, r=R/W and z=Z/W;
    // the exact sheet area is θ ∫ ||R (R′W−RW′, Z′W−ZW′)||/W³ dt.
    // The pairwise vectors above are the degree-two derivative numerator
    // coefficients. Product with the positive radius numerator has degree
    // four; elevate W to that degree as well. Normalizing the knot span
    // changes derivative and integration measure by reciprocal factors.
    let mut controls = vec![[exact(0.); 4]; 5];
    for i in 0..3 {
        for j in 0..3 {
            let factor = bezier_product_weight(2, i, 2, j);
            let c = &mut controls[i + j];
            let a = radial[i].times(factor);
            for k in 0..2 {
                c[k] = c[k].plus(a.times(h[j][k]));
            }
            c[3] = c[3].plus(w[i].times(factor));
        }
    }
    let full = Iv {
        lo: TAU.next_down(),
        hi: TAU.next_up(),
    };
    // Keep the full-turn enclosure (including its bit pattern) unchanged.
    // A partial enclosure contains both the stored binary angle and the
    // ideal cardinal angle. The rest of the integral is unchanged.
    let turn = if angle == TAU {
        full
    } else {
        let fraction = if angle == FRAC_PI_2 {
            0.25
        } else if angle == PI {
            0.5
        } else if angle == PI + FRAC_PI_2 {
            0.75
        } else {
            return Err(unsupported(OP, "unsupported revolution area interval"));
        };
        let ideal = full.scale(fraction);
        Iv {
            lo: ideal.lo.min(angle),
            hi: ideal.hi.max(angle),
        }
    };
    let share = (budget / turn.hi).next_down();
    let area = integrate_rational_hull(
        Hull {
            nu: 5,
            nv: 1,
            controls,
        },
        false,
        share,
    )?;
    Ok(area.times(turn))
}

fn factored_section_bounds(
    proof: &super::super::section_sweep::Proof,
    area_error: f64,
) -> Result<AreaBounds, BrepV2Error> {
    const OP: &str = "spline_area";
    let profile = proof.profile();
    // The two congruent caps have total area exactly equal to twice the
    // bottom polygon area. Do not integrate the rounded top rim.
    let p0 = profile.first().ok_or_else(|| unsupported(OP, "missing certified profile"))?;
    let delta = |p: &Vec3, q: &Vec3| {
        [Iv::exact(p.x).minus(Iv::exact(q.x)), Iv::exact(p.y).minus(Iv::exact(q.y))]
    };
    let mut area = Iv::exact(0.);
    for q in profile[1..].windows(2) {
        let [x, y] = delta(&q[0], p0);
        let [u, v] = delta(&q[1], p0);
        area = area.plus(x.times(v).minus(y.times(u)));
    }
    let share = (0.75 * area_error / profile.len() as f64).next_down();
    for (&p, &q) in profile.iter().zip(profile.iter().cycle().skip(1)) {
        let lhs = proof.homogeneous_row(p);
        let rhs = proof.homogeneous_row(q);
        let scale = Iv::exact(lhs[2][3].hi);
        let mut weights = [Iv::exact(0.); 3];
        let mut controls = [[Iv::exact(0.); 3]; 6];
        for (j, (left, right)) in lhs.into_iter().zip(rhs).enumerate() {
            weights[j] = left[3].deweight(scale)?;
            for axis in 0..3 {
                controls[j][axis] = left[axis].deweight(left[3])?;
                controls[j + 3][axis] = right[axis].deweight(right[3])?;
            }
        }
        area = area.plus(super::area_integrals::bounded_ruled_quadratic_net_area(controls, weights, share)?);
    }
    if !area.lo.is_finite() || !area.hi.is_finite()
        || area.lo <= 0. || (area.hi - area.lo).next_up() > area_error
    {
        return Err(unsupported(OP, "factored section area did not reach requested precision"));
    }
    Ok(AreaBounds { lower: area.lo, upper: area.hi })
}

/// Enclose the area of certified polynomial tensor faces, the bounded
/// rational roof, ruled canopy, three-station loft and planar companions,
/// plus a bounded cardinal-angle revolution. Unsupported shapes or precision fail closed.
pub fn spline_area_bounds(
    b: &BrepBodyV2,
    geometry_tol: f64,
    area_error: f64,
) -> Result<AreaBounds, BrepV2Error> {
    if super::super::native_subd::candidate(b) {return Err(unsupported("spline_area_bounds","SubD limit uses native numerical integration, not a B-Rep chart certificate"));}
    if !area_error.is_finite() || area_error <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "area_error",
            reason: "must be positive and finite".into(),
        });
    }
    if let Some(proof) = super::super::validate::weighted_closed_ridge_certificate(b, geometry_tol) {
        return closed_ridge_rational_area::closed_ridge_rational_area_bounds(proof?, area_error);
    }
    super::super::validate::validate(b, geometry_tol)?;
    if let Some((_,_,radius,_))=super::super::hemisphere_shell::open_support(b) {
        let pi=Iv { lo: PI.next_down(), hi: PI.next_up() };
        let a=Iv::exact(radius).times(Iv::exact(radius)).times(pi).scale(2.);
        if !a.lo.is_finite()||!a.hi.is_finite()||a.hi-a.lo>area_error {
            return Err(unsupported("spline_area","hemisphere area exceeds requested numerical precision"));
        }
        return Ok(AreaBounds{lower:a.lo,upper:a.hi});
    }
    if super::super::revolved_sector_solid::candidate(b) {
        let (p,angle)=super::super::revolved_sector_solid::certificate(b,geometry_tol)?;
        let e=Iv::exact;let mut cap=e(0.);let mut swept=e(0.);
        let d=|a:Vec3,b:Vec3| [e(a.x).minus(e(b.x)),e(a.z).minus(e(b.z))];
        for i in 1..3 {let a=d(p[i],p[0]);let z=d(p[i+1],p[0]);cap=cap.plus(a[0].times(z[1]).minus(a[1].times(z[0])));}
        for i in 0..4 {let q=p[(i+1)%4];let a=d(q,p[i]);
            let line=interval_norm([a[0],e(0.),a[1]]);
            swept=swept.plus(e(p[i].x).plus(e(q.x)).scale(0.5).times(line));
        }
        let area=cap.plus(swept.times(Iv{lo:angle.next_down(),hi:angle.next_up()}));
        if !area.lo.is_finite()||!area.hi.is_finite()||area.lo<=0.||area.hi-area.lo>area_error {
            return Err(unsupported("spline_area","sector area exceeds requested numerical precision"));
        }
        return Ok(AreaBounds{lower:area.lo,upper:area.hi});
    }
    if super::super::section_sweep::factored(b) {
        let proof = super::super::section_sweep::certificate(b, geometry_tol)?;
        return factored_section_bounds(&proof, area_error);
    }
    use super::super::boolean::periodic_strip_cut as periodic;
    if periodic::is_planar_product(b) {
        return periodic_rational_area::planar_bounds(b, geometry_tol, area_error);
    }
    if periodic::candidate(b) {
        // A generic four-patch curve wall may have a different rational
        // outline. Only take this route when the quadrant proof succeeds.
        if let Ok((radius, weight, height)) = periodic::area_section(b, geometry_tol) {
            return periodic_rational_area::strip_bounds(radius, weight, height, area_error);
        }
    }
    if super::super::edit::bezier_prism_candidate(b) {
        let proof = super::super::edit::certified_bezier_prism(b, geometry_tol)?;
        return super::bezier_prism_mass::area_bounds(&proof, area_error);
    }
    let mut total = Iv::exact(0.);
    let mut budget = 0usize;
    let share = 0.75 * area_error / b.faces.len() as f64;
    for f in &b.faces {
        if let Some(chart) = super::super::affine_trim::open_with_hole(b, f) {
            total = total.plus(affine_sheet_integrals(b, f, &chart)?.0);
            continue;
        }
        match &f.surface {
            Surface3D::Plane { frame } => {
                if super::super::boolean::height_partition::candidate(b) && frame.normal.z == 0. {
                    total = total.plus(super::super::boolean::height_partition::wall_area(b,f)?);
                    continue;
                }
                total = total.plus(planar_area_interval(b, f, *frame)?);
            }
            Surface3D::Cylinder { radius, .. }
                if super::super::validate::finite_open_cylinder(b) =>
            {
                // The validated natural rectangle spans one or two
                // cardinal quarters. Enclose the irrational quarter-turn
                // rather than rounding its angular extent into exact PI.
                let parts = if f.domain.u.max - f.domain.u.min > FRAC_PI_2 * 1.5 {
                    2.
                } else {
                    1.
                };
                let turn = Iv {
                    lo: FRAC_PI_2.next_down(),
                    hi: FRAC_PI_2.next_up(),
                }
                .scale(parts);
                let height = Iv::exact(f.domain.v.max).minus(Iv::exact(f.domain.v.min));
                total = total.plus(Iv::exact(*radius).times(turn).times(height));
            }
            Surface3D::RevolvedSurface {
                profile: Curve3D::NurbsCurve { curve },
                axis_origin,
                axis_direction,
            } if b.faces.len() == 1
                && b.shells.len() == 1
                && b.shells[0].kind == ShellKind::Open
                && f.domain.v.min == 0.
                && [FRAC_PI_2, PI, PI + FRAC_PI_2, TAU].contains(&f.domain.v.max) =>
            {
                total = total.plus(bounded_revolution_area(
                    curve,
                    *axis_origin,
                    *axis_direction,
                    f.domain.v.max,
                    share,
                )?);
            }
            Surface3D::NurbsSurface { surface: s } => {
                if super::super::validate::ruled_strip_target(b) {
                    total = total.plus(ruled_strip_panel_area(s, share)?);
                    continue;
                }
                full_tensor_face(b, f, s, "spline_area")?;
                if !s
                    .control_points
                    .iter()
                    .all(|p| p.weight == s.control_points[0].weight)
                {
                    if b.faces.len() == 1
                        && matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Open)
                    {
                        if let Some(exact) =
                            super::super::sweep2_cubic_equivalent::quadratic_equivalent(s, geometry_tol)
                        {
                            total = total.plus(bounded_rational_canopy_area(&exact, share)?);
                            continue;
                        }
                        if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 3, 4) {
                            total = total.plus(super::area_integrals::bounded_rational_cubic_ruled_area(
                                s, share,
                            )?);
                            continue;
                        }
                    }
                    if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 2, 3)
                        && ((b.faces.len() == 1
                            && b.shells.len() == 1
                            && b.shells[0].kind == ShellKind::Open)
                            || super::super::section_sweep::candidate(b))
                    {
                        total = total.plus(bounded_rational_canopy_area(s, share)?);
                        continue;
                    }
                    if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 2, 3)
                        && b.faces.len() == 1
                        && b.shells.len() == 1
                        && b.shells[0].kind == ShellKind::Open
                    {
                        super::super::sweep_extrude::validate_three_station_rational_loft(
                            s,
                            geometry_tol,
                        )?;
                        total = total.plus(rational_loft_area(s, share)?);
                        continue;
                    }
                    if b.faces.len() != 6
                        || b.faces
                            .iter()
                            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
                            .count()
                            != 5
                        || (s.num_u, s.num_v, s.control_points.len()) != (3, 3, 9)
                    {
                        return Err(unsupported("spline_area", "unsupported rational Jacobian"));
                    }
                    let (width, depth) = (s.control_points[6].pos.x, s.control_points[2].pos.y);
                    let (eave, center, weight) =
                        super::super::roof_graph::bounded_rational_roof(s, width, depth, geometry_tol)
                            .ok_or_else(|| {
                                unsupported("spline_area", "uncertified rational roof")
                            })?;
                    total = total.plus(bounded_roof_area(
                        width,
                        depth,
                        eave,
                        center,
                        weight,
                        0.75 * area_error,
                    )?);
                    continue;
                }
                let controls = s
                    .control_points
                    .iter()
                    .map(|p| {
                        let v = interval_vec(p.pos);
                        [v[0], v[1], v[2], Iv::exact(1.)]
                    })
                    .collect();
                let spans = bezier_spans(s, controls)?;
                let share = share / spans.len() as f64;
                let mut stack = spans
                    .iter()
                    .map(|h| Ok((jacobian_hull(h)?, 0, 1.)))
                    .collect::<Result<Vec<_>, BrepV2Error>>()?;
                while let Some((h, depth, mult)) = stack.pop() {
                    budget += h.controls.len();
                    if budget > 4_000_000 || depth >= 64 {
                        return Err(unsupported(
                            "spline_area",
                            "area enclosure exceeded subdivision budget",
                        ));
                    }
                    let a = jacobian_area(&h);
                    if !a.lo.is_finite() || !a.hi.is_finite() {
                        return Err(unsupported("spline_area", "nonfinite Jacobian enclosure"));
                    }
                    if (a.hi - a.lo).next_up() <= share {
                        total = total.plus(a.scale(mult));
                    } else {
                        let (l, r) = h.split(depth % 2 == 0);
                        stack.push((l, depth + 1, 0.5 * mult));
                        stack.push((r, depth + 1, 0.5 * mult));
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "spline_area",
                    "expected polynomial tensor patch or planar companion",
                ))
            }
        }
    }
    if !total.lo.is_finite()
        || !total.hi.is_finite()
        || total.lo <= 0.
        || total.hi < total.lo
        || (total.hi - total.lo).next_up() > area_error
    {
        return Err(unsupported(
            "spline_area",
            "requested area precision cannot be represented",
        ));
    }
    Ok(AreaBounds {
        lower: total.lo,
        upper: total.hi,
    })
}

