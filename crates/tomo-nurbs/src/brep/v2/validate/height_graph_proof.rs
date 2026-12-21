//! Exact validation subproof; extracted without geometric changes.
use super::*;

// An exact freeform roof may bulge or dip and need not have coplanar
// eaves. B-spline linear precision (Greville controls) proves the XY map
// affine and one-to-one everywhere. A positive lower bound on all control
// heights keeps the entire roof above the floor. Each wall is independently
// tied to its actual top, bottom and two vertical edges.
pub(in crate::brep::v2) fn closed_graph_candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[x] if x.kind==ShellKind::Outer)
        && (
            b.faces.len(),
            b.edges.len(),
            b.coedges.len(),
            b.vertices.len(),
        ) == (6, 12, 24, 8)
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            == 1
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
            .count()
            == 1
        && b.coedges
            .iter()
            .filter(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .count()
            == 1
}
pub(super) fn height_graph(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("not a height graph"));
    };
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.degree_u == 0
        || s.degree_v == 0
        || s.num_u < 2
        || s.num_v < 2
    {
        return Err(aerr(f, "invalid heightfield control net"));
    }
    // A curved wall is admissible only when its actual ordered spline is a full
    // roof restriction and the planar use independently verifies its projection.
    let curved = b
        .edges
        .iter()
        .position(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }));
    if curved.is_some() && !closed_graph_candidate(b) {
        return Err(unsupported("uncertified closed curved eave"));
    }
    if b.faces
        .iter()
        .enumerate()
        .any(|(j, g)| j != i && !matches!(g.surface, Surface3D::Plane { .. }))
        || b.edges
            .iter()
            .enumerate()
            .any(|(j, e)| Some(j) != curved && !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(unsupported(
            "height graph requires straight perimeter and planar neighbors",
        ));
    }
    fn abscissae(knots: &[f64], num: usize, p: usize) -> Check<(Vec<f64>, Vec<f64>)> {
        crate::basis::validate_knots(num, p, knots)?;
        let (lo, hi) = (knots[p], knots[num]);
        let span = hi - lo;
        if !span.is_finite()
            || knots[..=p].iter().any(|v| *v != lo)
            || knots[num..].iter().any(|v| *v != hi)
            || knots[p + 1..num].windows(p + 1).any(|w| w[0] == w[p])
        {
            return Err(unsupported("nonclamped or discontinuous heightfield"));
        }
        let scale = |v: f64| (v - lo) / span;
        let g = (0..num)
            .map(|i| knots[i + 1..=i + p].iter().map(|&x| scale(x)).sum::<f64>() / p as f64)
            .collect::<Vec<_>>();
        let weights = (0..num)
            .map(|i| (knots[i + p + 1] - knots[i]) / ((p + 1) as f64) / span)
            .collect::<Vec<_>>();
        if !g.iter().all(|v| v.is_finite()) || !weights.iter().all(|v| v.is_finite() && *v > 0.) {
            return Err(unsupported("unrepresentable Greville parameterization"));
        }
        Ok((g, weights))
    }
    let (gu, wu) = abscissae(&s.knots_u, s.num_u, s.degree_u)?;
    let (gv, wv) = abscissae(&s.knots_v, s.num_v, s.degree_v)?;
    let (u0, u1) = s.domain_u();
    let (v0, v1) = s.domain_v();
    if (u0, u1, v0, v1)
        != (
            f.domain.u.min,
            f.domain.u.max,
            f.domain.v.min,
            f.domain.v.max,
        )
    {
        return Err(unsupported("incomplete heightfield domain"));
    }
    let c = &s.control_points;
    let w = c[0].weight;
    let rational = c.iter().any(|p| p.weight != w);
    if !(1e-250..1e250).contains(&w)
        || c.iter()
            .any(|p| !finite(p.pos) || !finite(p.pos * p.weight))
    {
        return Err(unsupported("unrepresentable heightfield controls"));
    }
    let pts = [
        c[0].pos,
        c[(s.num_u - 1) * s.num_v].pos,
        c[c.len() - 1].pos,
        c[s.num_v - 1].pos,
    ];
    let du = pts[1] - pts[0];
    let dv = pts[3] - pts[0];
    if rational
        && (b.shells[0].kind != ShellKind::Outer
            || pts[0].x != 0.
            || pts[0].y != 0.
            || du.y != 0.
            || dv.x != 0.
            || super::super::roof_graph::bounded_rational_roof(s, du.x, dv.y, t).is_none())
    {
        return Err(unsupported(
            "unequal weights require a certified bounded rational roof",
        ));
    }
    let det = du.x * dv.y - du.y * dv.x;
    let oriented = if f.orientation == Orientation::Forward {
        det
    } else {
        -det
    };
    if !oriented.is_finite() || oriented <= t * (du.x.hypot(du.y) + dv.x.hypot(dv.y)) {
        return Err(unsupported("inward or collapsed projected roof"));
    }
    let mut nonlinear_sides = BTreeSet::new();
    let mut min_h = f64::INFINITY;
    for (iu, &u) in gu.iter().enumerate() {
        for (iv, &v) in gv.iter().enumerate() {
            let p = c[iu * s.num_v + iv].pos;
            let xy = pts[0] + du * u + dv * v;
            if p.x != xy.x || p.y != xy.y {
                return Err(unsupported(
                    "control projection not the exact Greville affine grid",
                ));
            }
            let z = if iu == 0 {
                Some(pts[0].lerp(pts[3], v).z)
            } else if iu + 1 == s.num_u {
                Some(pts[1].lerp(pts[2], v).z)
            } else if iv == 0 {
                Some(pts[0].lerp(pts[1], u).z)
            } else if iv + 1 == s.num_v {
                Some(pts[3].lerp(pts[2], u).z)
            } else {
                None
            };
            if z.is_some_and(|z| z != p.z) {
                nonlinear_sides.insert(if iu == 0 {
                    3
                } else if iu + 1 == s.num_u {
                    1
                } else if iv == 0 {
                    0
                } else {
                    2
                });
                if curved.is_none() {
                    return Err(unsupported(
                        "boundary controls cannot certify straight eaves",
                    ));
                }
            }
            min_h = min_h.min(p.z);
        }
    }
    let [li] = a.face_rings[i].as_slice() else {
        return Err(unsupported("height graph has non-natural trims"));
    };
    let corners = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported(
            "height graph lacks its four distinct natural sides",
        ));
    }
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let mut labels = vec![];
    check_edges_except(b, a, t, curved)?;
    let mut bound_curved = false;
    for &ci in cs {
        let u = &b.coedges[ci];
        let PCurve2D::Line { start, end, domain } = u.pcurve else {
            return Err(unsupported("nonlinear heightfield pcurve"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid trim interval"));
        }
        let k = (0..4)
            .find(|&k| start == corners[k] && end == corners[(k + step) % 4])
            .ok_or_else(|| unsupported("partial roof boundary"))?;
        labels.push(k);
        let next = (k + step) % 4;
        let side = if step == 1 { k } else { next };
        if Some(a.edge_of[ci]) == curved {
            if nonlinear_sides.len() != 1
                || !nonlinear_sides.contains(&side)
                || bound_curved
                || domain != (ParameterRange { min: 0., max: 1. })
            {
                return Err(unsupported("mismatched curved roof boundary"));
            }
            let e = &b.edges[a.edge_of[ci]];
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                return Err(unsupported("expected curved roof eave"));
            };
            let iso = match side {
                0 => crate::brep::surface_u_curve(s, 0),
                1 => crate::brep::surface_v_curve(s, s.num_u - 1),
                2 => crate::brep::surface_u_curve(s, s.num_v - 1),
                _ => crate::brep::surface_v_curve(s, 0),
            };
            // Natural sides 2,3 run against the surface parameters for forward winding.
            let reversed = (side >= 2) ^ (step != 1) ^ (u.orientation == Orientation::Reversed);
            let oracle = if reversed { iso.reverse() } else { iso };
            if curve != &oracle || e.domain != domain {
                return Err(unsupported(
                    "closed eave is not the complete exact roof isocurve",
                ));
            }
            bound_curved = true;
        } else if !Trace::Segment(pts[k], pts[(k + step) % 4])
            .matches(&trace_edge(&b.edges[a.edge_of[ci]], u.orientation, t)?, t)
        {
            return Err(aerr(f, "analytic boundary support disagrees with 3D eave"));
        }
    }
    if bound_curved != curved.is_some() {
        return Err(unsupported("missing closed curved eave"));
    }
    if (0..4).any(|k| labels[(k + 1) % 4] != (labels[k] + step) % 4) {
        return Err(aerr(f, "out-of-order roof trims"));
    }
    if b.shells[0].kind == ShellKind::Open && b.faces.len() == 1 {
        return Ok(());
    }
    if (b.faces.len(), b.edges.len(), b.vertices.len()) != (6, 12, 8)
        || b.shells[0].kind != ShellKind::Outer
    {
        return Err(unsupported(
            "expected one clean roof, floor and four vertical walls",
        ));
    }
    let mut cf = vec![0; b.coedges.len()];
    let mut floor = None;
    for j in 0..b.faces.len() {
        let [l] = a.face_rings[j].as_slice() else {
            return Err(unsupported("trimmed multi-loop heightfield faces"));
        };
        let ring = &a.rings[*l];
        if ring.len() != 4 {
            return Err(unsupported("heightfield has non-quadrilateral faces"));
        }
        for &c in ring {
            cf[c] = j
        }
        if i == j {
            continue;
        }
        let fr = checked_plane(&b.faces[j])?;
        let n = if curved.is_some_and(|eid| ring.iter().any(|&ci| a.edge_of[ci] == eid)) {
            let face = &b.faces[j];
            let uses: [&Coedge; 4] = std::array::from_fn(|n| &b.coedges[ring[n]]);
            super::super::boolean::mixed_trim::certify_owned_graph_ring(b, face, uses, t)?;
            fr.normal
        } else {
            let area = planar_area(b, a, j, fr, t)?;
            fr.normal * area.signum()
        };
        if n == -Vec3::unit_z() {
            if floor.replace((j, fr.origin.z)).is_some() {
                return Err(aerr(f, "multiple candidate floors"));
            }
        } else if n.z != 0. {
            return Err(unsupported("wall is not vertical or floor is inward"));
        }
    }
    let (floor, floor_z) = floor.ok_or_else(|| unsupported("no downward horizontal floor"))?;
    if rational && floor_z != 0. {
        return Err(unsupported(
            "bounded rational roof requires a local z=0 floor",
        ));
    }
    if min_h - floor_z <= t {
        return Err(unsupported("roof control hull does not clear floor"));
    }
    let opp = |ci: usize| {
        let uses = &a.uses[a.edge_of[ci]];
        if uses[0] == ci {
            uses[1]
        } else {
            uses[0]
        }
    };
    let mut walls = BTreeSet::new();
    for &ci in cs {
        let w = opp(ci);
        let j = cf[w];
        if j == i || j == floor || !walls.insert(j) {
            return Err(aerr(f, "missing distinct wall for eave"));
        }
        let side = &a.rings[a.face_rings[j][0]];
        let k = side
            .iter()
            .position(|&n| n == w)
            .ok_or_else(|| aerr(f, "wall incidence missing"))?;
        let lower = side[(k + 2) % 4];
        if cf[opp(lower)] != floor {
            return Err(aerr(f, "wall opposite edge does not belong to floor"));
        }
        let (x, y) = a.directed(b, w);
        let (y0, x0) = a.directed(b, lower);
        for (high, low) in [(x, x0), (y, y0)] {
            let (h, l) = (b.vertices[high].position, b.vertices[low].position);
            if h.x != l.x || h.y != l.y || (l.z - floor_z).abs() > t || h.z - l.z <= t {
                return Err(unsupported(
                    "rail does not certify a strictly vertical roof/floor correspondence",
                ));
            }
        }
    }
    if rational {
        // The projected graph certificate covers the entire rectangular
        // footprint once. Positive rational basis weights bound height from
        // below by the minimum control height; the integral of that lower
        // envelope proves positive volume, but is not the actual volume.
        let area_below = oriented.next_down();
        let clearance_below = (min_h - floor_z).next_down();
        let volume_below = (area_below * clearance_below).next_down();
        let threshold_above = ((t * t).next_up() * t).next_up();
        if !volume_below.is_finite() || volume_below <= threshold_above {
            return Err(aerr(f, "cannot certify positive rational roof volume"));
        }
        return Ok(());
    }
    // Analytic tensor basis integrals, including uneven interior knots.
    let mut mean = 0.;
    for (i, &u) in wu.iter().enumerate() {
        for (j, &v) in wv.iter().enumerate() {
            mean += (c[i * s.num_v + j].pos.z - floor_z) * u * v
        }
    }
    let volume = oriented * mean;
    if !volume.is_finite() || volume <= t.powi(3) {
        Err(aerr(f, "unrepresentable or nonpositive spline roof volume"))
    } else {
        Ok(())
    }
}
