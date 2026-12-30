//! Certified extremum bounds and Bezier extraction.
use super::*;

// Half-open +x ray test with outward determinant signs. An indeterminate
// boundary classification is not evidence that an exterior vertex survives.
pub(super) fn affine_vertex_outside_hole(p: [f64; 2], hole: &[&PCurve2D]) -> Option<bool> {
    let i = Iv::exact;
    let mut inside = false;
    for c in hole {
        let PCurve2D::Line {
            start: a, end: b, ..
        } = c
        else {
            return None;
        };
        let (xmin, xmax) = (a[0].min(b[0]), a[0].max(b[0]));
        if p[1] < a[1].min(b[1]) || p[1] > a[1].max(b[1]) || p[0] > xmax {
            continue;
        }
        if a[1] == b[1] {
            if p[0] >= xmin {
                return None;
            }
            continue;
        }
        let crossing = (a[1] > p[1]) != (b[1] > p[1]);
        if p[0] < xmin {
            inside ^= crossing;
            continue;
        }
        let x = i(b[0]).minus(i(a[0]));
        let y = i(b[1]).minus(i(a[1]));
        let d = x
            .times(i(p[1]).minus(i(a[1])))
            .minus(y.times(i(p[0]).minus(i(a[0]))));
        if !d.lo.is_finite() || !d.hi.is_finite() || (d.lo <= 0. && d.hi >= 0.) {
            return None;
        }
        inside ^= crossing && ((d.lo > 0.) == (b[1] > a[1]));
    }
    Some(!inside)
}

fn affine_outer_bounds(
    b: &BrepBodyV2,
    f: &Face,
    chart: &super::super::affine_trim::Chart,
    error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    const OP: &str = "spline_bounds";
    let rings = trims(b, f)?;
    let outer = rings
        .first()
        .ok_or_else(|| unsupported(OP, "missing exterior affine polygon"))?;
    let spans = [f.domain.u, f.domain.v];
    let r = |x: f64, k: usize| {
        Iv::exact(x)
            .minus(Iv::exact(spans[k].min))
            .deweight(Iv::exact(spans[k].max).minus(Iv::exact(spans[k].min)))
            .map_err(|_| unsupported(OP, "unrepresentable affine chart coordinate"))
    };
    for ring in &rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (PCurve2D::Line { end, .. }, PCurve2D::Line { start, .. }) = (*a, *b) else {
                return Err(unsupported(
                    OP,
                    "affine bounds require straight UV trim segments",
                ));
            };
            if end != start {
                return Err(unsupported(
                    OP,
                    "affine sheet trim is not exactly closed in UV",
                ));
            }
        }
    }
    let pose = b.placement.frame();
    let (w, x, y, z) = (
        interval_vec(pose.origin),
        interval_vec(pose.x_axis),
        interval_vec(pose.y_axis),
        interval_vec(pose.normal),
    );
    let map = |p: [Iv; 3], translation: [Iv; 3]| {
        std::array::from_fn::<_, 3, _>(|j| {
            translation[j]
                .plus(x[j].times(p[0]))
                .plus(y[j].times(p[1]))
                .plus(z[j].times(p[2]))
        })
    };
    // Add the potentially large world translation only after accumulating
    // local projected terms, avoiding compounding rounding at the datum.
    let origin = map(interval_vec(chart.frame.origin), [Iv::exact(0.); 3]);
    let du = map(interval_vec(chart.du), [Iv::exact(0.); 3]);
    let dv = map(interval_vec(chart.dv), [Iv::exact(0.); 3]);
    let mut bounds = ExtremumBounds {
        min_lo: [f64::INFINITY; 3],
        min_hi: [f64::INFINITY; 3],
        max_lo: [f64::NEG_INFINITY; 3],
        max_hi: [f64::NEG_INFINITY; 3],
    };
    // Every linear functional attains its polygon extrema at exterior
    // vertices. Strictly interior holes cannot remove those vertices.
    for p in outer {
        let PCurve2D::Line { start, .. } = p else {
            return Err(unsupported(OP, "nonlinear exterior trim"));
        };
        if rings
            .iter()
            .skip(1)
            .any(|hole| affine_vertex_outside_hole(*start, hole) != Some(true))
        {
            return Err(unsupported(
                OP,
                "could not prove an exterior vertex survives every cutout",
            ));
        }
        let (u, v) = (r(start[0], 0)?, r(start[1], 1)?);
        for j in 0..3 {
            let q = origin[j]
                .plus(du[j].times(u))
                .plus(dv[j].times(v))
                .plus(w[j]);
            if !q.lo.is_finite() || !q.hi.is_finite() {
                return Err(unsupported(OP, "unrepresentable affine world extremum"));
            }
            bounds.min_lo[j] = bounds.min_lo[j].min(q.lo);
            bounds.min_hi[j] = bounds.min_hi[j].min(q.hi);
            bounds.max_lo[j] = bounds.max_lo[j].max(q.lo);
            bounds.max_hi[j] = bounds.max_hi[j].max(q.hi);
        }
    }
    for j in 0..3 {
        if !bounds.min_lo[j].is_finite()
            || !bounds.max_hi[j].is_finite()
            || (bounds.min_hi[j] - bounds.min_lo[j]).next_up() > error
            || (bounds.max_hi[j] - bounds.max_lo[j]).next_up() > error
        {
            return Err(unsupported(
                OP,
                "requested trimmed affine world bounds precision cannot be represented",
            ));
        }
    }
    Ok(bounds)
}

/// Certified AABB of the face union for validated clamped rational tensor faces and planar
/// straight-edged companions. Bounds derive from positive-weight convex
/// hulls and true patch corners, both in outward-rounded interval arithmetic.
/// Fail closed if given a more general trimming or the resource ceiling.
pub fn spline_bounds(
    b: &BrepBodyV2,
    geometry_tol: f64,
    extremum_error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    if super::super::native_subd::candidate(b) {return Err(unsupported("spline_bounds","SubD limit uses native numerical integration, not a B-Rep chart certificate"));}
    if !extremum_error.is_finite() || extremum_error <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "extremum_error",
            reason: "must be finite and positive".into(),
        });
    }
    super::super::validate::validate(b, geometry_tol)?;
    if super::super::section_sweep::factored(b) {
        let proof = super::super::section_sweep::certificate(b, geometry_tol)?;
        return factored_section_in_frame(&proof, b.placement.frame(), extremum_error);
    }
    if super::super::edit::bezier_prism_candidate(b) {
        let proof = super::super::edit::certified_bezier_prism(b, geometry_tol)?;
        return super::bezier_prism_mass::bounds(b, &proof, b.placement.frame(), extremum_error);
    }
    if let [f] = b.faces.as_slice() {
        if let Some(chart) = super::super::affine_trim::open_with_hole(b, f) {
            return affine_outer_bounds(b, f, &chart, extremum_error);
        }
        if matches!(f.surface, Surface3D::RevolvedSurface { .. }) {
            return revolution_bounds::certify(b, f, extremum_error);
        }
    }

    let frame = b.placement.frame();
    let first = spline_bounds_in_frame(b, frame, extremum_error);
    let Err(BrepV2Error::UnsupportedGeometry {
        operation: "spline_bounds",
        reason,
    }) = &first
    else {
        return first;
    };
    if !matches!(
        reason.as_str(),
        "extremum enclosure did not reach requested precision"
            | "world extrema not representable within requested precision"
    ) || frame.origin == Vec3::new(0., 0., 0.)
        || !closed_survey_roof(b, geometry_tol)
    {
        return first;
    }

    // Project each true surface into the world axes before bounding it, but
    // apply the large world translation only once, to each final enclosure.
    // Rotating a precomputed local AABB would be conservative but not tight.
    let local_frame = Plane {
        origin: Vec3::new(0., 0., 0.),
        ..frame
    };
    let mut bounds = spline_bounds_in_frame(b, local_frame, extremum_error * 0.5)?;
    for (j, o) in vec_components(frame.origin).into_iter().enumerate() {
        (bounds.min_lo[j], bounds.min_hi[j]) =
            translated_extremum(bounds.min_lo[j], bounds.min_hi[j], o, extremum_error)?;
        (bounds.max_lo[j], bounds.max_hi[j]) =
            translated_extremum(bounds.max_lo[j], bounds.max_hi[j], o, extremum_error)?;
    }
    Ok(bounds)
}

pub(super) fn closed_survey_roof(b: &BrepBodyV2, tol: f64) -> bool {
    let [shell] = b.shells.as_slice() else {
        return false;
    };
    if shell.kind != ShellKind::Outer || b.faces.len() != 6 || shell.faces.len() != 6 {
        return false;
    }
    let mut curved = b
        .faces
        .iter()
        .filter(|f| !matches!(f.surface, Surface3D::Plane { .. }));
    let Some(Face {
        surface: Surface3D::NurbsSurface { surface: s },
        ..
    }) = curved.next()
    else {
        return false;
    };
    // The generic planar bounds use each segment start as the corner.
    // Require exact UV closure in this stricter retry: tolerance-admitted
    // gaps must not make an authored line endpoint disappear.
    curved.next().is_none()
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .all(|f| {
                f.outer_loop.iter().chain(&f.inner_loops).all(|id| {
                    let Some(l) = b.loops.iter().find(|l| &l.id == id) else {
                        return false;
                    };
                    let lines: Option<Vec<_>> = l
                        .coedges
                        .iter()
                        .map(|id| match &b.coedges.iter().find(|c| &c.id == id)?.pcurve {
                            PCurve2D::Line { start, end, .. } => Some((*start, *end)),
                            _ => None,
                        })
                        .collect();
                    lines.is_some_and(|lines| {
                        !lines.is_empty()
                            && lines
                                .iter()
                                .zip(lines.iter().cycle().skip(1))
                                .all(|((_, end), (start, _))| end == start)
                    })
                })
            })
        && (s.num_u, s.num_v, s.control_points.len()) == (3, 3, 9)
        && super::super::roof_graph::bounded_rational_roof(
            s,
            s.control_points[6].pos.x,
            s.control_points[2].pos.y,
            tol,
        )
        .is_some()
}

fn sum_residual(a: f64, b: f64) -> (f64, f64) {
    // FastTwoSum: sorting makes the residual exact with IEEE-754 gradual underflow.
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let rounded = large + small;
    (rounded, small - (rounded - large))
}

pub(super) fn translated_extremum(
    lo: f64,
    hi: f64,
    origin: f64,
    error: f64,
) -> Result<(f64, f64), BrepV2Error> {
    let (a, ra) = sum_residual(lo, origin);
    let (z, rz) = sum_residual(hi, origin);
    let lower = if ra < 0. { a.next_down() } else { a };
    let upper = if rz > 0. { z.next_up() } else { z };
    let (width, rem) = sum_residual(upper, -lower);
    if lo > hi
        || !lower.is_finite()
        || !upper.is_finite()
        || lower > upper
        || !(width < error || (width == error && rem <= 0.))
    {
        return Err(unsupported(
            "spline_bounds",
            "world extrema not representable within requested precision",
        ));
    }
    Ok((lower, upper))
}

pub(super) fn spline_bounds_in_frame(
    b: &BrepBodyV2,
    fr: Plane,
    extremum_error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    let mut stack = vec![];
    let mut result = empty_extrema();
    for f in &b.faces {
        match &f.surface {
            Surface3D::NurbsSurface { surface: s } => {
                full_tensor_face(b, f, s, "spline_bounds")?;
                let controls = s
                    .control_points
                    .iter()
                    .map(|c| {
                        let p = world_iv(fr, c.pos);
                        [
                            p[0].scale(c.weight),
                            p[1].scale(c.weight),
                            p[2].scale(c.weight),
                            Iv::exact(c.weight),
                        ]
                    })
                    .collect();
                stack.extend(bezier_spans(s, controls)?.into_iter().map(|h| (h, 0)));
            }
            Surface3D::Plane { frame } => {
                // A verified graph partition's vertical wall lies on the
                // segments between its actual roof/constant top and bottom
                // boundaries. World affine extrema occur at those ends,
                // already enclosed by the complete top/floor cells.
                if super::super::boolean::height_partition::candidate(b) && frame.normal.z == 0. {
                    continue;
                }
                // UV corners, not just body vertices: validated coedge geometry
                // may differ from a vertex within modelling tolerance.
                for ring in uv_rings(b, f)? {
                    for uv in ring {
                        let local_coords = |a: f64, x: f64, y: f64| {
                            Iv::exact(a)
                                .plus(Iv::exact(x).scale(uv[0]))
                                .plus(Iv::exact(y).scale(uv[1]))
                        };
                        let (o, x, y) = (
                            vec_components(frame.origin),
                            vec_components(frame.x_axis),
                            vec_components(frame.y_axis),
                        );
                        let local: [Iv; 3] =
                            std::array::from_fn(|i| local_coords(o[i], x[i], y[i]));
                        let (o, x, y, z) = (
                            vec_components(fr.origin),
                            vec_components(fr.x_axis),
                            vec_components(fr.y_axis),
                            vec_components(fr.normal),
                        );
                        let q = std::array::from_fn(|i| {
                            Iv::exact(o[i])
                                .plus(local[0].scale(x[i]))
                                .plus(local[1].scale(y[i]))
                                .plus(local[2].scale(z[i]))
                        });
                        update_witness(&mut result, q);
                        for j in 0..3 {
                            result.min_lo[j] = result.min_lo[j].min(q[j].lo);
                            result.max_hi[j] = result.max_hi[j].max(q[j].hi);
                        }
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "spline_bounds",
                    "expected full tensor or line-trimmed plane",
                ))
            }
        }
    }
    bound_hulls(stack, result, extremum_error, false)
}

fn empty_extrema() -> ExtremumBounds {
    ExtremumBounds {
        min_lo: [f64::INFINITY; 3],
        min_hi: [f64::INFINITY; 3],
        max_lo: [f64::NEG_INFINITY; 3],
        max_hi: [f64::NEG_INFINITY; 3],
    }
}

fn update_witness(r: &mut ExtremumBounds, p: [Iv; 3]) {
    for (j, x) in p.iter().enumerate() {
        r.min_hi[j] = r.min_hi[j].min(x.hi);
        r.max_lo[j] = r.max_lo[j].max(x.lo);
    }
}

/// Linear U rulings imply any directional extreme is attained along a
/// true rail (cap extrema also lie at its endpoints). Enclose those exact
/// homogeneous curves, not the rounded view's vertices, pcurves or rails.
fn factored_section_in_frame(
    proof: &super::super::section_sweep::Proof,
    frame: Plane,
    extremum_error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    let origin = vec_components(frame.origin);
    let x = vec_components(frame.x_axis);
    let y = vec_components(frame.y_axis);
    let z = vec_components(frame.normal);
    let stack = proof.profile().iter().map(|p| {
        let controls = proof.homogeneous_row(*p).into_iter().map(|[a, b, c, w]| {
            let mut h = [w; 4];
            for i in 0..3 {
                h[i] = a.scale(x[i]).plus(b.scale(y[i])).plus(c.scale(z[i])).plus(w.scale(origin[i]));
            }
            h
        }).collect();
        (Hull { nu: 1, nv: 3, controls }, 0)
    }).collect();
    bound_hulls(stack, empty_extrema(), extremum_error, true)
}

fn bound_hulls(
    mut stack: Vec<(Hull, usize)>,
    mut result: ExtremumBounds,
    extremum_error: f64,
    rail_only: bool,
) -> Result<ExtremumBounds, BrepV2Error> {
    let mut visited = 0;
    while let Some((node, depth)) = stack.pop() {
        visited += 1;
        if visited > 32768 || depth > 70 {
            return Err(unsupported(
                "spline_bounds",
                "extremum enclosure did not reach requested precision",
            ));
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (i, p) in node.controls.iter().enumerate() {
            let q = [
                p[0].deweight(p[3])?,
                p[1].deweight(p[3])?,
                p[2].deweight(p[3])?,
            ];
            for j in 0..3 {
                lo[j] = lo[j].min(q[j].lo);
                hi[j] = hi[j].max(q[j].hi);
            }
            let (a, z) = (i / node.nv, i % node.nv);
            if (a == 0 || a + 1 == node.nu) && (z == 0 || z + 1 == node.nv) {
                update_witness(&mut result, q)
            }
        }
        let ok = (0..3).all(|j| {
            (result.min_hi[j] - lo[j]).next_up() <= extremum_error
                && (hi[j] - result.max_lo[j]).next_up() <= extremum_error
        });
        if ok {
            for j in 0..3 {
                result.min_lo[j] = result.min_lo[j].min(lo[j]);
                result.max_hi[j] = result.max_hi[j].max(hi[j]);
            }
        } else {
            let (a, z) = node.split(!rail_only && depth % 2 == 0);
            stack.push((a, depth + 1));
            stack.push((z, depth + 1));
        }
    }
    if (0..3).any(|i| {
        !(result.min_hi[i] - result.min_lo[i]).is_finite()
            || !(result.max_hi[i] - result.max_lo[i]).is_finite()
            || (result.min_hi[i] - result.min_lo[i]).next_up() > extremum_error
            || (result.max_hi[i] - result.max_lo[i]).next_up() > extremum_error
    }) {
        return Err(unsupported(
            "spline_bounds",
            "world extrema not representable within requested precision",
        ));
    }
    Ok(result)
}

/// Boehm knot insertion with outward-rounded weights and homogeneous
/// controls, repeated to Bezier multiplicity in each axis. No fitted
/// samples and no change to the authoritative knot vectors.
pub(super) fn bezier_spans(s: &crate::NurbsSurface, controls: Vec<Hbox>) -> Result<Vec<Hull>, BrepV2Error> {
    if s.num_u.checked_mul(s.num_v) != Some(controls.len())
        || controls.is_empty()
        || controls.len() > 16_384
    {
        return Err(unsupported(
            "Bezier span extraction",
            "invalid or excessive tensor control net",
        ));
    }
    let mut net = Hull {
        nu: s.num_u,
        nv: s.num_v,
        controls,
    };
    let mut work = 0;
    for (along_u, p, orig) in [
        (true, s.degree_u, &s.knots_u),
        (false, s.degree_v, &s.knots_v),
    ] {
        let mut knots = orig.clone();
        let n = if along_u { net.nu } else { net.nv };
        if p == 0
            || p > 24
            || n <= p
            || n + p + 1 != knots.len()
            || !knots[..=p].iter().all(|v| *v == knots[0])
            || !knots[n..].iter().all(|v| *v == knots[n])
        {
            return Err(unsupported(
                "Bezier span extraction",
                "requires clamped continuous knot axes",
            ));
        }
        let mut inner = knots[p + 1..n].to_vec();
        inner.dedup();
        for t in inner {
            let mut k = knots.partition_point(|a| *a <= t) - 1;
            let mut mult = k + 1 - knots.partition_point(|a| *a < t);
            if mult > p || t <= knots[p] || t >= knots[knots.len() - p - 1] {
                return Err(unsupported("Bezier span extraction", "over-saturated knot"));
            }
            while mult < p {
                let (nu, nv) = (
                    net.nu + usize::from(along_u),
                    net.nv + usize::from(!along_u),
                );
                work += nu * nv;
                if nu * nv > 65536 || work > 2_000_000 {
                    return Err(unsupported(
                        "Bezier span extraction",
                        "knot insertion budget",
                    ));
                }
                let mut next = Vec::with_capacity(nu * nv);
                for i in 0..nu {
                    for j in 0..nv {
                        let z = if along_u { i } else { j };
                        let old = |index: usize| {
                            net.controls[if along_u {
                                index * net.nv + j
                            } else {
                                i * net.nv + index
                            }]
                        };
                        let c = if z <= k - p {
                            old(z)
                        } else if z > k - mult {
                            old(z - 1)
                        } else {
                            let a = Iv::exact(t)
                                .minus(Iv::exact(knots[z]))
                                .deweight(Iv::exact(knots[z + p]).minus(Iv::exact(knots[z])))?;
                            // Relative knot weight is known to lie in [0,1].
                            let a = Iv {
                                lo: a.lo.max(0.),
                                hi: a.hi.min(1.),
                            };
                            let b = Iv::exact(1.).minus(a);
                            let (l, r) = (old(z - 1), old(z));
                            std::array::from_fn(|h| {
                                let c = l[h].times(b).plus(r[h].times(a));
                                Iv {
                                    lo: c.lo.max(l[h].lo.min(r[h].lo)),
                                    hi: c.hi.min(l[h].hi.max(r[h].hi)),
                                }
                            })
                        };
                        next.push(c);
                    }
                }
                net = Hull {
                    nu,
                    nv,
                    controls: next,
                };
                knots.insert(k + 1, t);
                k += 1;
                mult += 1;
            }
        }
    }
    let (p, q) = (s.degree_u, s.degree_v);
    if (net.nu - 1) % p != 0 || (net.nv - 1) % q != 0 {
        return Err(unsupported(
            "Bezier span extraction",
            "incomplete span refinement",
        ));
    }
    let mut spans = vec![];
    for i in (0..net.nu - 1).step_by(p) {
        for j in (0..net.nv - 1).step_by(q) {
            let mut controls = Vec::with_capacity((p + 1) * (q + 1));
            for u in i..=i + p {
                for v in j..=j + q {
                    controls.push(net.controls[u * net.nv + v]);
                }
            }
            spans.push(Hull {
                nu: p + 1,
                nv: q + 1,
                controls,
            });
        }
    }
    Ok(spans)
}

