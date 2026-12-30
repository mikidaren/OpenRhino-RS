//! Exact validation subproof; extracted without geometric changes.
use super::*;

// Reuse the same exact profile intersection and nesting predicates as the
// producer. They accept arbitrary input winding; the stored oriented face
// must additionally pass the signed-area and curve-on-surface checks here.
fn mixed_area(b: &BrepBodyV2, a: &Links, fi: usize, frame: Plane, t: f64) -> Check<f64> {
    use super::super::sweep_extrude::{validate_profile_rings, PlanarProfile, ProfileSegment};
    let f = &b.faces[fi];
    let mut rings = vec![];
    let mut total = 0.;
    if a.face_rings[fi].is_empty() {
        return Err(aerr(f, "plane requires a finite outer boundary"));
    }
    for (k, &li) in a.face_rings[fi].iter().enumerate() {
        let mut segments = vec![];
        for &ci in &a.rings[li] {
            let c = &b.coedges[ci];
            let (s, tr) = match c.pcurve {
                PCurve2D::Line { start, end, domain } if range(domain) => (
                    ProfileSegment::Line { start, end },
                    Trace::Segment(frame_p(frame, start), frame_p(frame, end)),
                ),
                PCurve2D::Arc {
                    center,
                    radius,
                    angles,
                    reversed,
                } if range(angles) => {
                    let (u, v) = if reversed {
                        (angles.max, angles.min)
                    } else {
                        (angles.min, angles.max)
                    };
                    (
                        ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle: u,
                            sweep_angle: v - u,
                        },
                        harmonic(
                            frame_p(frame, center),
                            frame.x_axis * radius,
                            frame.y_axis * radius,
                            u,
                            v,
                        ),
                    )
                }
                PCurve2D::NurbsCurve { .. } => {
                    return Err(unsupported("NURBS pcurve lifting proof"))
                }
                _ => return Err(aerr(f, "invalid pcurve interval")),
            };
            let (lo, hi) = s.bounds();
            if ![lo, hi]
                .iter()
                .all(|p| in_d(p[0], f.domain.u, t) && in_d(p[1], f.domain.v, t))
            {
                return Err(aerr(f, "pcurve escapes the finite face domain"));
            }
            if !tr.matches(&trace_edge(&b.edges[a.edge_of[ci]], c.orientation, t)?, t) {
                return Err(aerr(f, "trim deviates from the analytic edge"));
            }
            match s {
                ProfileSegment::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep_angle,
                } if sweep_angle.abs() == TAU => {
                    // A single physical periodic edge is legal. Split only
                    // the analytical region witness into two exact halves:
                    // topology IDs and canonical trims remain unchanged.
                    for u in [0., 0.5] {
                        segments.push(ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle: start_angle + u * sweep_angle,
                            sweep_angle: sweep_angle * 0.5,
                        })
                    }
                }
                _ => segments.push(s),
            }
        }
        let origin = segments[0].at(0.);
        let area = segments
            .iter()
            .map(|s| s.twice_area(origin) * 0.5)
            .sum::<f64>();
        if !area.is_finite()
            || area.abs() <= t * t
            || (area > 0.) != ((k == 0) == (f.orientation == Orientation::Forward))
        {
            return Err(aerr(f, "incorrect winding or degenerate mixed boundary"));
        }
        total += area;
        rings.push(segments);
    }
    let mut rings = rings.into_iter();
    let outer = rings
        .next()
        .ok_or_else(|| aerr(f, "missing outer boundary"))?;
    validate_profile_rings(
        &PlanarProfile {
            frame,
            outer,
            holes: rings.collect(),
        },
        t,
    )?;
    if !total.is_finite() || total.abs() <= t * t {
        return Err(aerr(f, "invalid net region area"));
    }
    Ok(total)
}
pub(super) fn cap_area(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<f64> {
    let f = &b.faces[fi];
    let frame = checked_plane(f)?;
    if a.face_rings[fi]
        .iter()
        .flat_map(|&li| a.rings[li].iter())
        .all(|&ci| matches!(b.coedges[ci].pcurve, PCurve2D::Line { .. }))
    {
        planar_area(b, a, fi, frame, t)
    } else {
        mixed_area(b, a, fi, frame, t)
    }
}
// Entire swept side rectangle, not a partial UV trim: the section certificate
// below uses this fact to establish an everywhere-regular displaced profile.
fn swept_side(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<()> {
    let f = &b.faces[fi];
    let Surface3D::ExtrudedSurface {
        ref profile,
        displacement,
    } = f.surface
    else {
        return Err(unsupported("not a translated side"));
    };
    if !finite(displacement) || displacement.length() <= t {
        return Err(aerr(f, "invalid sweep displacement"));
    }
    let [li] = a.face_rings[fi].as_slice() else {
        return Err(unsupported("side must have one rectangular boundary"));
    };
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported("side rectangle has unexpected number of trims"));
    }
    let (u, v) = (f.domain.u, f.domain.v);
    let corners = [
        [u.min, v.min],
        [u.max, v.min],
        [u.max, v.max],
        [u.min, v.max],
    ];
    let mut labels = vec![];
    for &ci in cs {
        let c = &b.coedges[ci];
        let e = &b.edges[a.edge_of[ci]];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("nonlinear swept patch trim"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid swept trim domain"));
        }
        let next = if f.orientation == Orientation::Forward {
            1
        } else {
            3
        };
        let k = (0..4)
            .find(|&i| corners[i] == p && corners[(i + next) % 4] == q)
            .ok_or_else(|| aerr(f, "trim does not follow oriented parameter rectangle"))?;
        labels.push(k);
        let trace = if p[1] == q[1] {
            let o = if p[0] < q[0] {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            trace_curve(profile, u, o, t, &e.id)?.shifted(displacement * p[1])
        } else {
            let (start, end) = trace_curve(profile, u, Orientation::Forward, t, &e.id)?.ends();
            let base = if p[0] == u.min { start } else { end };
            Trace::Segment(base + displacement * p[1], base + displacement * q[1])
        };
        if !trace.matches(&trace_edge(e, c.orientation, t)?, t) {
            return Err(aerr(f, "swept boundary and 3D trim disagree"));
        }
    }
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    if (0..4).any(|i| labels[(i + 1) % 4] != (labels[i] + step) % 4) {
        return Err(aerr(f, "repeated or out-of-order swept side"));
    }
    Ok(())
}
pub(super) fn mixed_prism_areas(b: &BrepBodyV2, a: &Links, t: f64) -> Check<Vec<f64>> {
    let mut areas = vec![0.; b.faces.len()];
    for (i, f) in b.faces.iter().enumerate() {
        match f.surface {
            Surface3D::Plane { .. } => areas[i] = cap_area(b, a, i, t)?,
            Surface3D::ExtrudedSurface { .. } => swept_side(b, a, i, t)?,
            _ => {
                return Err(unsupported(
                    "shell mixes swept and general freeform patches",
                ))
            }
        }
    }
    Ok(areas)
}
pub(super) fn mixed_prism(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let areas = mixed_prism_areas(b, a, t)?;
    if translated_caps(b, a, &areas, t)? {
        Ok(())
    } else {
        Err(unsupported(
            "swept walls do not prove a single common section translation",
        ))
    }
}
/// Try a parallel-section certificate. Each edge of one trimmed cap must
/// twin to its own quadrilateral wall, whose opposite edge twins to the
/// other cap. The two rail ends for every such edge must share one common
/// non-tangent displacement. This proves injectivity of the translated
/// section (including all holes) without a convexity or hole-count limit.
pub(super) fn translated_caps(b: &BrepBodyV2, a: &Links, areas: &[f64], t: f64) -> Check<bool> {
    Ok(translated_section(b, a, areas, None, t)?.is_some())
}

/// Return the opposite face and common direction of the same certificate
/// when a caller already knows which cap owns the V=0 sides of the sweep.
pub(super) fn translated_section(
    b: &BrepBodyV2,
    a: &Links,
    areas: &[f64],
    from: Option<usize>,
    t: f64,
) -> Check<Option<(usize, Vec3)>> {
    let n = b.faces.len();
    if n < 4 {
        return Ok(None);
    }
    let mut cf = vec![0; b.coedges.len()];
    for (fi, ls) in a.face_rings.iter().enumerate() {
        for &li in ls {
            for &ci in &a.rings[li] {
                cf[ci] = fi;
            }
        }
    }
    let opposite = |c| -> Option<usize> {
        let uses: &Vec<usize> = &a.uses[a.edge_of[c]];
        if uses.len() != 2 {
            return None;
        }
        Some(if uses[0] == c { uses[1] } else { uses[0] })
    };
    'candidate: for cap in (0..n).filter(|i| from.is_none_or(|f| f == *i)) {
        let Surface3D::Plane { frame } = b.faces[cap].surface else {
            continue;
        };
        let cs = a.face_rings[cap]
            .iter()
            .flat_map(|&li| a.rings[li].iter().copied());
        if cs.clone().count() != n - 2 {
            continue;
        }
        let mut occupied = BTreeSet::new();
        let mut target = None;
        let mut delta: Option<Vec3> = None;
        let mut mapped = BTreeMap::new();
        for c in cs {
            let Some(w) = opposite(c) else {
                continue 'candidate;
            };
            let side = cf[w];
            if !occupied.insert(side) || side == cap {
                continue 'candidate;
            }
            let [li] = a.face_rings[side].as_slice() else {
                continue 'candidate;
            };
            let ports = &a.rings[*li];
            if ports.len() != 4 {
                continue 'candidate;
            }
            let Some(j) = ports.iter().position(|&p| p == w) else {
                continue 'candidate;
            };
            let other = ports[(j + 2) % 4];
            let Some(q) = opposite(other) else {
                continue 'candidate;
            };
            let top = cf[q];
            if target.replace(top).is_some_and(|old| old != top) || top == cap {
                continue 'candidate;
            }
            let (x, y) = a.directed(b, w);
            let (y1, x1) = a.directed(b, other);
            for (v, z) in [(x, x1), (y, y1)] {
                if mapped.insert(v, z).is_some_and(|old| old != z) {
                    continue 'candidate;
                }
                let d = b.vertices[z].position - b.vertices[v].position;
                if delta.is_some_and(|first| !fits(first, d, t)) {
                    continue 'candidate;
                }
                delta.get_or_insert(d);
            }
            // The complete opposite trim (not just the endpoints) is the
            // translate of this one, with reverse traversal around the wall.
            let rev = if b.coedges[other].orientation == Orientation::Forward {
                Orientation::Reversed
            } else {
                Orientation::Forward
            };
            let left = &b.edges[a.edge_of[w]];
            let right = &b.edges[a.edge_of[other]];
            if let (Curve3D::NurbsCurve { curve: l }, Curve3D::NurbsCurve { curve: r }) =
                (&left.curve, &right.curve)
            {
                l.validate()?;
                r.validate()?;
                if (left.domain.min, left.domain.max) != l.domain()
                    || (right.domain.min, right.domain.max) != r.domain()
                {
                    continue 'candidate;
                }
                let reversed;
                let src = if b.coedges[w].orientation == rev {
                    l
                } else {
                    reversed = l.reverse();
                    &reversed
                };
                let shift = delta.unwrap();
                if src.degree != r.degree
                    || src.knots != r.knots
                    || src.control_points.len() != r.control_points.len()
                    || !src
                        .control_points
                        .iter()
                        .zip(&r.control_points)
                        .all(|(a, b)| a.weight == b.weight && fits(a.pos + shift, b.pos, t))
                {
                    continue 'candidate;
                }
            } else {
                let tr = trace_edge(left, b.coedges[w].orientation, t)?.shifted(delta.unwrap());
                if !tr.matches(&trace_edge(right, rev, t)?, t) {
                    continue 'candidate;
                }
            }
            for k in [1, 3] {
                if !matches!(
                    b.edges[a.edge_of[ports[(j + k) % 4]]].curve,
                    Curve3D::Line { .. }
                ) {
                    continue 'candidate;
                }
            }
        }
        let (Some(top), Some(d)) = (target, delta) else {
            continue;
        };
        if occupied.contains(&top)
            || a.face_rings[top].len() != a.face_rings[cap].len()
            || a.face_rings[top]
                .iter()
                .map(|&l| a.rings[l].len())
                .sum::<usize>()
                != n - 2
        {
            continue;
        }
        if mapped.values().copied().collect::<BTreeSet<_>>().len() != mapped.len() {
            continue;
        }
        let Surface3D::Plane { frame: other } = b.faces[top].surface else {
            continue;
        };
        let h = -areas[cap].signum() * frame.normal.dot(d);
        let diameter = b
            .vertices
            .iter()
            .map(|v| v.position.distance(frame.origin))
            .fold(0., f64::max);
        if h <= t
            || (frame.normal * areas[cap].signum() + other.normal * areas[top].signum()).length()
                * diameter
                > t
        {
            continue;
        }
        let vol = h * areas[cap].abs();
        if vol.is_finite() && vol > t.powi(3) {
            return Ok(Some((top, d)));
        }
    }
    Ok(None)
}
