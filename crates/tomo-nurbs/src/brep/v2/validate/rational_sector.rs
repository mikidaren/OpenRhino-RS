//! Exact validation subproof; extracted without geometric changes.
use super::*;

// A convex polar-sector certificate is about the *stored rational curve*,
// not a guessed ellipse or sampled circle. One Bézier edge is bounded by
// two straight radii, and supplies the entire cap boundary between them.
fn rational_sector_cap(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<f64> {
    let f = &b.faces[fi];
    let fr = checked_plane(f)?;
    let [li] = a.face_rings[fi].as_slice() else {
        return Err(unsupported("sector cap needs one outer loop"));
    };
    let ring = &a.rings[*li];
    if ring.len() != 3 {
        return Err(unsupported(
            "sector must have one polar curve and two radii",
        ));
    }
    let mut spline = None;
    for (j, &ci) in ring.iter().enumerate() {
        let c = &b.coedges[ci];
        let edge = &b.edges[a.edge_of[ci]];
        let (va, vb) = a.directed(b, ci);
        match (&c.pcurve, &edge.curve) {
            (
                PCurve2D::NurbsCurve {
                    degree,
                    knots,
                    control_points,
                    domain,
                },
                Curve3D::NurbsCurve { curve },
            ) => {
                if spline.replace(j).is_some() {
                    return Err(unsupported("multiple curved sector edges"));
                }
                curve.validate()?;
                let p = *degree;
                let n = control_points.len();
                crate::basis::validate_knots(n, p, knots)?;
                if p < 2
                    || n - 1 != p
                    || curve.closed
                    || p != curve.degree
                    || n != curve.control_points.len()
                    || !range(*domain)
                    || (domain.min, domain.max) != (knots[p], knots[n])
                    || (edge.domain.min, edge.domain.max) != curve.domain()
                    || knots[..n].iter().any(|x| *x != domain.min)
                    || knots[n..].iter().any(|x| *x != domain.max)
                {
                    return Err(unsupported(
                        "not a complete common clamped rational Bézier span",
                    ));
                }
                let flipped;
                let e = if c.orientation == Orientation::Forward {
                    curve
                } else {
                    flipped = curve.reverse();
                    &flipped
                };
                if e.knots != *knots {
                    return Err(unsupported(
                        "different parameter basis in spatial edge and trim",
                    ));
                }
                if !control_points.iter().zip(&e.control_points).all(|(q, v)| {
                    q.weight == v.weight
                        && q.weight > 0.
                        && q.weight.is_finite()
                        && finite(v.pos * q.weight)
                        && in_d(q.position[0], f.domain.u, t)
                        && in_d(q.position[1], f.domain.v, t)
                        && fits(frame_p(fr, q.position), v.pos, t)
                }) {
                    return Err(aerr(
                        f,
                        "entire rational trim polygon/weights must lift onto actual 3D edge",
                    ));
                }
                if !fits(b.vertices[va].position, e.control_points[0].pos, t)
                    || !fits(b.vertices[vb].position, e.control_points[n - 1].pos, t)
                {
                    return Err(aerr(f, "rational edge endpoints disagree with topology"));
                }
            }
            (PCurve2D::Line { start, end, domain }, Curve3D::Line { .. }) => {
                if !range(*domain)
                    || ![*start, *end]
                        .iter()
                        .all(|p| in_d(p[0], f.domain.u, t) && in_d(p[1], f.domain.v, t))
                {
                    return Err(aerr(f, "invalid radial trim"));
                }
                let (p, q) = (frame_p(fr, *start), frame_p(fr, *end));
                if !Trace::Segment(p, q).matches(&trace_edge(edge, c.orientation, t)?, t)
                    || !fits(p, b.vertices[va].position, t)
                    || !fits(q, b.vertices[vb].position, t)
                {
                    return Err(aerr(f, "radial trim endpoints disagree"));
                }
            }
            _ => {
                return Err(unsupported(
                    "sector rim requires lines plus a parameter-matched rational trim",
                ))
            }
        }
    }
    let j = spline.ok_or_else(|| unsupported("sector has no rational polar edge"))?;
    let center = uv_on(fr, b.vertices[a.directed(b, ring[(j + 1) % 3]).1].position);
    let PCurve2D::NurbsCurve { control_points, .. } = &b.coedges[ring[j]].pcurve else {
        unreachable!()
    };
    let r = control_points
        .iter()
        .map(|q| [q.position[0] - center[0], q.position[1] - center[1]])
        .collect::<Vec<_>>();
    let sign = if f.orientation == Orientation::Forward {
        1.
    } else {
        -1.
    };
    let norm = |q: Uv| q[0].hypot(q[1]);
    let det = |x: Uv, y: Uv| x[0] * y[1] - x[1] * y[0];
    // For positive Bernstein weights, d(arg R)/dt has the sign of
    // Σ_{i<j} (j-i) B_i B_j w_i w_j det(r_i,r_j) on (0,1).
    // All these determinants must have the same strict sign, including
    // the endpoint tangents. Distinct angles ⇒ no fold/self-intersection.
    for i in 0..r.len() {
        for q in &r[i + 1..] {
            let z = sign * det(r[i], *q);
            let budget = t * (norm(r[i]) + norm(*q)) + 64. * f64::EPSILON * norm(r[i]) * norm(*q);
            if !z.is_finite() || !budget.is_finite() || z <= budget {
                return Err(unsupported(
                    "polar control directions lack a strict ordered wedge",
                ));
            }
        }
    }
    let (x, y) = (r[0], r[r.len() - 1]);
    let bis = [
        x[0] / norm(x) + y[0] / norm(y),
        x[1] / norm(x) + y[1] / norm(y),
    ];
    let len = norm(bis);
    let lower = r
        .iter()
        .map(|q| (q[0] * bis[0] + q[1] * bis[1]) / len)
        .fold(f64::INFINITY, f64::min);
    let angle = det(x, y).abs().atan2(x[0] * y[0] + x[1] * y[1]);
    // A halfspace lower bound on distance to the sector center holds for
    // all positive rational convex combinations. Use only a positive
    // lower bound for signed volume; never call this the exact area.
    let area = 0.5 * angle * lower * lower;
    if !lower.is_finite() || lower <= t || !area.is_finite() || area <= t * t {
        return Err(aerr(f, "no strictly positive polar sector area bound"));
    }
    Ok(sign * area)
}
pub(super) fn rational_sector_prism(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    if (
        b.shells.len(),
        b.faces.len(),
        b.edges.len(),
        b.vertices.len(),
    ) != (1, 5, 9, 6)
        || b.shells[0].kind != ShellKind::Outer
    {
        return Err(unsupported("unsupported rational polar sweep topology"));
    }
    // The center rail belongs only to flat side walls. It never enters the
    // curved patch or cap routines; check its domain and canonical endpoints
    // too, even if both side pcurves happen to agree with an invalid domain.
    for (i, edge) in b.edges.iter().enumerate() {
        if !matches!(edge.curve, Curve3D::NurbsCurve { .. }) {
            let (p, q) = trace_edge(edge, Orientation::Forward, t)?.ends();
            let (x, y) = a.ends[i];
            if !fits(p, b.vertices[x].position, t) || !fits(q, b.vertices[y].position, t) {
                return Err(geom(
                    TopologyId::Edge(edge.id.clone()),
                    "sector rail endpoints disagree with vertices",
                ));
            }
        }
    }
    let mut areas = vec![0.; 5];
    let mut curved = 0;
    let mut caps = 0;
    for (i, f) in b.faces.iter().enumerate() {
        match &f.surface {
            Surface3D::Plane { frame } => {
                if a.face_rings[i]
                    .iter()
                    .flat_map(|&l| a.rings[l].iter())
                    .any(|&c| matches!(b.coedges[c].pcurve, PCurve2D::NurbsCurve { .. }))
                {
                    caps += 1;
                    areas[i] = rational_sector_cap(b, a, i, t)?;
                } else {
                    checked_plane(f)?;
                    areas[i] = planar_area(b, a, i, *frame, t)?;
                }
            }
            Surface3D::NurbsSurface { surface: s } => {
                curved += 1;
                rational_patch(b, a, i, t)?;
                if s.degree_v != 1 || s.num_v != 2 || s.degree_u < 2 || s.num_u != s.degree_u + 1 {
                    return Err(unsupported(
                        "polar wall is not an affine translation of a rational Bézier section",
                    ));
                }
                let d = s.control_points[1].pos - s.control_points[0].pos;
                if !finite(d)
                    || d.length() <= t
                    || !s
                        .control_points
                        .chunks_exact(2)
                        .all(|cp| cp[0].weight == cp[1].weight && cp[1].pos - cp[0].pos == d)
                {
                    return Err(unsupported(
                        "polar wall has changing width/weights across its actual net",
                    ));
                }
            }
            _ => {
                return Err(unsupported(
                    "unsupported surface in rational sector extrusion",
                ))
            }
        }
    }
    if !(caps == 2 && curved == 1 && translated_caps(b, a, &areas, t)?) {
        return Err(unsupported(
            "rational polar faces do not bound one oriented constant section translation",
        ));
    }
    Ok(())
}
