//! An uncapped wall is a strip of rational ruled patches, with a shared
//! ruling at each join (including the periodic seam), not a collection of
//! independent rectangular sheets. Knot insertion preserves the locus.
use super::*;
use crate::NurbsCurve;

pub(in crate::brep::v2) fn sweep_curve_wall(
    id: BodyId,
    curve: &NurbsCurve,
    delta: Vec3,
    t: f64,
) -> R<BrepBodyV2> {
    curve.validate()?;
    tol_check(t)?;
    let (lo, hi) = curve.domain();
    let closed = curve.start_point().distance(curve.end_point()) <= t;
    if curve.closed && !closed {
        return Err(invalid(
            "Closed curve endpoints do not meet; repair the seam.",
        ));
    }
    let mut cuts: Vec<_> = curve
        .knots
        .iter()
        .copied()
        .filter(|u| *u > lo && *u < hi)
        .collect();
    cuts.dedup();
    if closed && cuts.len() < 2 {
        cuts.extend([lo + (hi - lo) / 3., lo + 2. * (hi - lo) / 3.]);
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
    }
    if cuts.len() >= 256 {
        return Err(unsupported(
            "curve wall",
            "Curve exceeds the current 256-patch working budget.",
        ));
    }
    let mut rest = curve.clone();
    let mut spans = Vec::with_capacity(cuts.len() + 1);
    for u in cuts {
        let (left, right) = rest.split(u)?;
        spans.push(left);
        rest = right;
    }
    spans.push(rest);

    build_spans(id, &spans, closed, delta, t)
}

fn build_spans(
    id: BodyId,
    spans: &[NurbsCurve],
    closed: bool,
    delta: Vec3,
    t: f64,
) -> R<BrepBodyV2> {
    let last = spans.last().ok_or_else(|| invalid("missing wall spans"))?;
    let n = spans.len();
    let mut b = Builder::new(id, false)?;
    let vertices = if closed { n } else { n + 1 };
    for i in 0..vertices {
        let p = spans
            .get(i)
            .map(|s| s.start_point())
            .unwrap_or_else(|| last.end_point());
        for (level, position) in [(0, p), (1, p + delta)] {
            b.body.vertices.push(Vertex {
                id: vertex_id(0, i, level),
                position,
            });
        }
        let (curve, domain) = line(p, p + delta);
        b.body.edges.push(Edge {
            id: edge_id(0, i, "ruling"),
            start: vertex_id(0, i, 0),
            end: vertex_id(0, i, 1),
            curve,
            domain,
        });
    }
    let mut trace = Vec::new();
    let axis = delta.normalize();
    let seed = if axis.z.abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let x = seed.cross(axis).normalize();
    let y = axis.cross(x);
    for (i, span) in spans.iter().enumerate() {
        let top = span.translate(delta);
        validate_ruled_sections(span, &top, t)?;
        let (a, z) = span.domain();
        let j = (i + 1) % vertices;
        for (level, c, tag) in [(0, span, "lower"), (1, &top, "upper")] {
            let (curve, domain) = nurbs(c.clone());
            b.body.edges.push(Edge {
                id: edge_id(0, i, tag),
                start: vertex_id(0, i, level),
                end: vertex_id(0, j, level),
                curve,
                domain,
            });
        }
        let corners = [[a, 0.], [z, 0.], [z, 1.], [a, 1.]];
        let edges = [
            (edge_id(0, i, "lower"), true),
            (edge_id(0, j, "ruling"), true),
            (edge_id(0, i, "upper"), false),
            (edge_id(0, i, "ruling"), false),
        ];
        let uses = edges
            .into_iter()
            .enumerate()
            .map(|(k, (edge, forward))| {
                (
                    edge,
                    forward,
                    uvline(corners[k], corners[(k + 1) % 4], true),
                )
            })
            .collect();
        b.face(
            face_id(&format!("wall:{i}")),
            Surface3D::NurbsSurface {
                surface: crate::NurbsSurface::extrude(span, delta),
            },
            SurfaceDomain {
                u: range(a, z),
                v: range(0., 1.),
            },
            true,
            vec![uses],
        );
        let samples = if span.degree == 1 { 1 } else { 8 };
        for k in 0..samples {
            let p = span.evaluate(a + (z - a) * (k as f64 / samples as f64));
            trace.push([p.dot(x), p.dot(y)]);
        }
    }
    let p = last.end_point();
    trace.push([p.dot(x), p.dot(y)]);
    // Same transverse crossing screen as the single-patch translation path,
    // but do not mistake the intended cyclic neighbour for a self-crossing.
    let last = trace.len() - 2;
    for i in 0..last {
        for j in i + 2..=last {
            if !(closed && i == 0 && j == last)
                && seg_dist_2d(trace[i], trace[i + 1], trace[j], trace[j + 1]) <= t
            {
                return Err(unsupported("curve wall","The swept curve crosses itself; choose another direction or repair its outline."));
            }
        }
    }
    b.finish(false)
}

/// A candidate is not a certificate. Rebuild every ruled tensor patch, vertex,
/// natural trim, edge and twin from the stored lower curves and one common
/// translation. Check disjointness of projected control hulls independently.
pub(in crate::brep::v2) fn wall_candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Open)
        && (2..=256).contains(&b.faces.len())
        && b.faces.iter().all(|f| {
            f.id.0.starts_with("wall:") && matches!(f.surface, Surface3D::NurbsSurface { .. })
        })
}

pub(in crate::brep::v2) fn certify_wall(b: &BrepBodyV2, t: f64) -> R<()> {
    let spans = b
        .faces
        .iter()
        .map(|f| {
            let Surface3D::NurbsSurface { surface: s } = &f.surface else {
                return Err(invalid("invalid wall support"));
            };
            if s.num_v != 2
                || s.num_u < 2
                || s.num_u > 257
                || s.num_u * 2 != s.control_points.len()
                || s.degree_u == 0
                || s.degree_u >= s.num_u
            {
                return Err(invalid("invalid wall control net"));
            }
            let c = crate::brep::surface_u_curve(s, 0);
            certified_spline(&c, t, "curve wall")?;
            Ok(c)
        })
        .collect::<R<Vec<_>>>()?;
    let Surface3D::NurbsSurface { surface: s } = &b.faces[0].surface else {
        unreachable!()
    };
    let delta = s.control_points[1].pos - s.control_points[0].pos;
    if !finite(delta) || delta.length() <= t {
        return Err(invalid("invalid wall translation"));
    }
    let closed = b.vertices.len() == spans.len() * 2;
    let mut expected = build_spans(b.id.clone(), &spans, closed, delta, t)?;
    expected.placement = b.placement;
    if expected != *b {
        return Err(invalid(
            "wall topology or surface differs from its ruled spans",
        ));
    }
    let axis = delta.normalize();
    let project = |v: Vec3| v - axis * v.dot(axis);
    for (i, a) in spans.iter().enumerate() {
        for (j, z) in spans.iter().enumerate().skip(i + 1) {
            let adjacent = j == i + 1 || (closed && i == 0 && j + 1 == spans.len());
            let (a, z) = if adjacent && j != i + 1 {
                (z, a)
            } else {
                (a, z)
            };
            let mut budget = 2048;
            if !separate(a, z, &project, t, adjacent, 0, &mut budget) {
                return Err(unsupported(
                    "curve wall",
                    "Swept curve overlaps or is too close to resolve; try a different direction.",
                ));
            }
        }
    }
    Ok(())
}

fn separate(
    a: &NurbsCurve,
    b: &NurbsCurve,
    p: &impl Fn(Vec3) -> Vec3,
    t: f64,
    join: bool,
    depth: usize,
    budget: &mut usize,
) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    let aa = &a.control_points;
    let bb = &b.control_points;
    let mean = |c: &[crate::ControlPoint]| {
        c.iter().fold(Vec3::zero(), |v, x| v + p(x.pos)) * (1. / c.len() as f64)
    };
    let d = mean(bb) - mean(aa);
    let separated = |v: Vec3| {
        let v = p(v).normalize();
        let hi = aa
            .iter()
            .map(|c| c.pos.dot(v))
            .fold(f64::NEG_INFINITY, f64::max);
        let lo = bb
            .iter()
            .map(|c| c.pos.dot(v))
            .fold(f64::INFINITY, f64::min);
        lo - hi > t
    };
    if separated(d) {
        return true;
    }
    if join {
        let e = aa.last().unwrap().pos;
        if e.distance(bb[0].pos) > t {
            return false;
        }
        let n =
            (p(e - aa[aa.len() - 2].pos).normalize() + p(bb[1].pos - e).normalize()).normalize();
        if aa[..aa.len() - 1].iter().all(|c| (c.pos - e).dot(n) < -t)
            && bb[1..].iter().all(|c| (c.pos - e).dot(n) > t)
        {
            return true;
        }
    }
    if depth >= 16 {
        return false;
    }
    if depth % 2 == 0 {
        let (u, v) = a.domain();
        let Ok((l, r)) = a.split(u + (v - u) * 0.5) else {
            return false;
        };
        separate(&l, b, p, t, false, depth + 1, budget)
            && separate(&r, b, p, t, join, depth + 1, budget)
    } else {
        let (u, v) = b.domain();
        let Ok((l, r)) = b.split(u + (v - u) * 0.5) else {
            return false;
        };
        separate(a, &l, p, t, join, depth + 1, budget)
            && separate(a, &r, p, t, false, depth + 1, budget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosswise_sweep_requires_distinct_nonadjacent_wall_spans() {
        let points = [(-1., -1.), (1., 1.), (-1., 1.), (1., -1.), (-1., -1.)];
        let c = NurbsCurve::new(
            1,
            vec![0., 0., 1., 2., 3., 4., 4.],
            points
                .into_iter()
                .map(|(x, y)| crate::ControlPoint::new(Vec3::new(x, y, 0.), 1.))
                .collect(),
            true,
        )
        .unwrap();
        assert!(sweep_curve_wall(BodyId("crossing".into()), &c, Vec3::unit_z(), 1e-9).is_err());
    }

    #[test]
    fn revalidate_cold_wall_controls_not_an_id_based_certificate() {
        let c = crate::nurbs_ellipse(Plane::xy(), 4., 2.).unwrap();
        let mut b =
            sweep_curve_wall(BodyId("ring".into()), &c, Vec3::new(1., 0., -2.), 1e-9).unwrap();
        super::super::super::validate::validate(&b, 1e-9).unwrap();
        // Break the interior top pole without touching the end vertices or the source.
        if let Surface3D::NurbsSurface { surface } = &mut b.faces[1].surface {
            surface.control_points[3].pos.z += 0.25;
        }
        assert!(super::super::super::validate::validate(&b, 1e-9).is_err());
    }
}
