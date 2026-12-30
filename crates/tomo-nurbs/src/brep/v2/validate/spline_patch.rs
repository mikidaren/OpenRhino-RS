//! Exact validation subproof; extracted without geometric changes.
use super::*;

#[path = "weighted_ruled_spans.rs"]
mod weighted_ruled_spans;

// A rigorous finite subset of genuine NURBS: clamped, positive-weight
// rational bilinear patches. No corner triangulation or tessellation.
pub(super) fn check_homogeneous(p: &crate::ControlPoint, f: &Face) -> Check<()> {
    if !finite(p.pos) || !p.weight.is_finite() || p.weight <= 0. {
        return Err(aerr(f, "nonfinite control or nonpositive weight"));
    }
    if !finite(p.pos * p.weight) || !(1e-250..=1e250).contains(&p.weight) {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "validate",
            reason: "unrepresentable homogeneous control".into(),
        });
    }
    Ok(())
}
fn bilinear_controls<'a>(f: &Face, s: &'a crate::NurbsSurface) -> Check<&'a [crate::ControlPoint]> {
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len()) {
        return Err(aerr(f, "invalid control net dimensions"));
    }
    if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (1, 1, 2, 2) {
        return Err(unsupported(
            "NURBS patch requires a global regularity proof",
        ));
    }
    crate::basis::validate_knots(2, 1, &s.knots_u)?;
    crate::basis::validate_knots(2, 1, &s.knots_v)?;
    if ![&s.knots_u, &s.knots_v]
        .iter()
        .all(|k| k[0] == k[1] && k[2] == k[3])
    {
        return Err(unsupported("unclamped bilinear patch"));
    }
    for p in &s.control_points {
        check_homogeneous(p, f)?;
    }
    Ok(&s.control_points)
}
// On a rational bilinear patch with positive weights, the projected
// Jacobian numerator det(H,H_u,H_v) in homogeneous coordinates is itself
// bilinear. Its four corner values have the signs of successive oriented
// triangles of the projected control quad. Equal strict signs certify
// nonvanishing Jacobian everywhere. The one-to-one convex boundary and
// this regular interior give degree one, hence no self-intersection.
fn regular_bilinear(f: &Face, cp: &[crate::ControlPoint], t: f64) -> Check<()> {
    let p = [cp[0].pos, cp[2].pos, cp[3].pos, cp[1].pos];
    let check_uv = |uv: [[f64; 2]; 4]| {
        let side: Vec<_> = (0..4)
            .map(|i| {
                let (a, b, c) = (uv[i], uv[(i + 1) % 4], uv[(i + 2) % 4]);
                let mag = dist(a, b).max(dist(b, c));
                let margin = t * mag + 64. * f64::EPSILON * mag * mag;
                let z = cross(a, b, c);
                if !z.is_finite() || !margin.is_finite() || z.abs() <= margin {
                    0
                } else if z > 0. {
                    1
                } else {
                    -1
                }
            })
            .collect();
        side.iter().all(|s| *s == 1) || side.iter().all(|s| *s == -1)
    };
    for projection in 0..3 {
        let uv = p.map(|v| match projection {
            0 => [v.x, v.y],
            1 => [v.y, v.z],
            _ => [v.z, v.x],
        });
        if check_uv(uv) {
            return Ok(());
        }
    }
    let avg_u = (p[1] - p[0]) + (p[2] - p[3]);
    let avg_v = (p[3] - p[0]) + (p[2] - p[1]);
    let n = avg_u.cross(avg_v);
    let n_len = n.length();
    if n_len.is_finite() && n_len > t * t {
        let n_hat = n * (1.0 / n_len);
        let seed = if n_hat.x.abs() < 0.9 {
            Vec3::new(1., 0., 0.)
        } else {
            Vec3::new(0., 1., 0.)
        };
        let u_axis = seed.cross(n_hat).normalize();
        let v_axis = n_hat.cross(u_axis);
        if finite(u_axis) && finite(v_axis) {
            let uv = p.map(|v| {
                let d = v - p[0];
                [d.dot(u_axis), d.dot(v_axis)]
            });
            if check_uv(uv) {
                return Ok(());
            }
        }
    }
    Err(BrepV2Error::UnsupportedDegeneracy {
        operation: "validate",
        reason: format!("no regular convex projection for bilinear face {:?}", f.id),
    })
}
// Prove equality as parametrized curves over their complete interval.
fn match_iso(
    iso: &crate::NurbsCurve,
    asc: bool,
    e: &Edge,
    c: &Coedge,
    f: &Face,
    t: f64,
) -> Check<()> {
    let (p, q) = if asc {
        (
            iso.control_points[0],
            iso.control_points[iso.control_points.len() - 1],
        )
    } else {
        (
            iso.control_points[iso.control_points.len() - 1],
            iso.control_points[0],
        )
    };
    match &e.curve {
        Curve3D::NurbsCurve { curve } => {
            curve.validate()?;
            let (lo, hi) = curve.domain();
            if curve.closed
                || e.domain.min != lo
                || e.domain.max != hi
                || curve.degree != iso.degree
                || curve.control_points.len() != iso.control_points.len()
            {
                return Err(unsupported(
                    "natural isoedge and 3D edge differ in parameter basis",
                ));
            }
            let reversed = (c.orientation == Orientation::Forward) != asc;
            let reverse;
            let expected = if reversed {
                reverse = iso.reverse();
                &reverse
            } else {
                iso
            };
            if curve.knots != expected.knots {
                return Err(unsupported("differing knots on edge and UV isocurve"));
            }
            // Equal bases and positive, shared control weights: the
            // supremum deviation is bounded by the largest control
            // difference on the complete parameter interval.
            if !curve
                .control_points
                .iter()
                .zip(&expected.control_points)
                .all(|(a, b)| a.weight == b.weight && fits(a.pos, b.pos, t))
            {
                return Err(aerr(
                    f,
                    "rational edge controls or weights differ from isoparametric trim",
                ));
            }
        }
        Curve3D::Line { .. }
            if iso.degree == 1 && iso.control_points.len() == 2 && p.weight == q.weight =>
        {
            if !Trace::Segment(p.pos, q.pos).matches(&trace_edge(e, c.orientation, t)?, t) {
                return Err(aerr(f, "linear edge differs from affine isocurve"));
            }
        }
        _ => {
            return Err(unsupported(
                "unsupported 3D and rational parameter correspondence",
            ))
        }
    }
    Ok(())
}
pub(super) fn rational_patch(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<()> {
    let f = &b.faces[fi];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("not a NURBS surface"));
    };
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.num_v < 2
        || s.degree_v == 0
        || s.degree_u == 0
        || s.num_u < 2
    {
        return Err(unsupported("requires a clamped ruled tensor-product patch"));
    }
    crate::basis::validate_knots(s.num_u, s.degree_u, &s.knots_u)?;
    crate::basis::validate_knots(s.num_v, s.degree_v, &s.knots_v)?;
    let clamped = |knots: &[f64], degree: usize, num: usize| {
        knots[..=degree].iter().all(|v| *v == knots[degree])
            && knots[num..].iter().all(|v| *v == knots[num])
    };
    if !clamped(&s.knots_u, s.degree_u, s.num_u) || !clamped(&s.knots_v, s.degree_v, s.num_v) {
        return Err(unsupported("trim proof requires clamped support"));
    }
    let (umin, umax) = s.domain_u();
    let (vmin, vmax) = s.domain_v();
    if !range(ParameterRange {
        min: umin,
        max: umax,
    }) || !range(ParameterRange {
        min: vmin,
        max: vmax,
    }) {
        return Err(aerr(f, "unrepresentable NURBS parameter spans"));
    }
    for p in &s.control_points {
        check_homogeneous(p, f)?;
    }
    let us = [
        crate::brep::surface_u_curve(s, 0),
        crate::brep::surface_u_curve(s, s.num_v - 1),
    ];
    let vs = [
        crate::brep::surface_v_curve(s, 0),
        crate::brep::surface_v_curve(s, s.num_u - 1),
    ];
    let weighted_open = b.faces.len() == 1
        && b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && s.control_points.iter().any(|p| p.weight != 1.);
    if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 1, 2) {
        regular_bilinear(f, bilinear_controls(f, s)?, t)?
    } else if s.degree_v == 1 && weighted_open && s.num_u > s.degree_u + 1 {
        let rails = (0..s.num_v).map(|j| crate::brep::surface_u_curve(s,j)).collect::<Vec<_>>();
        if !weighted_ruled_spans::certifies(&rails, &s.knots_v, t) {
            return Err(unsupported("NURBS patch requires a global regularity proof"));
        }
    } else if (s.degree_v, s.num_v) == (1, 2) {
        super::super::sweep_extrude::validate_ruled_sections(&us[0], &us[1], t)?
    } else if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 2, 3)
        && b.faces.len() == 1
        && b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && s.control_points
            .iter()
            .any(|p| p.weight != s.control_points[0].weight)
    {
        // Two compatible curved Sweep2 rails are the V isocurves;
        // ruling between them is affine in U because the weights match.
        // Keep the authored axes and subsequent natural-trim proof intact.
        super::super::sweep_extrude::validate_ruled_sections(&vs[0], &vs[1], t)
            .or_else(|_| super::super::sweep_extrude::validate_rational_loft_net(s, t))?
    } else if weighted_open {
        if super::super::sweep2_cubic_equivalent::quadratic_equivalent(s, t).is_none() {
            if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 3, 4) {
                // Reuse the global rational loft certificate with the cubic
                // station axis first. This chart is only a proof witness:
                // the authored axes, trim checks, and masters stay unchanged.
                let points = (0..4)
                    .flat_map(|j| [s.control_points[j], s.control_points[4 + j]])
                    .collect();
                let proof = crate::NurbsSurface::new(
                    3, 1, s.knots_v.clone(), s.knots_u.clone(), 4, 2, points,
                )?;
                super::super::sweep_extrude::validate_rational_loft_net(&proof, t)
                    .or_else(|_| super::super::sweep_extrude::validate_rational_loft_net(s, t))?;
            } else {
                super::super::sweep_extrude::validate_rational_loft_net(s, t)?;
            }
        }
    } else {
        super::super::sweep_extrude::validate_loft_net(s, t)?
    }

    let (u0, u1) = s.domain_u();
    let (v0, v1) = s.domain_v();
    let corners = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    if (
        f.domain.u.min,
        f.domain.u.max,
        f.domain.v.min,
        f.domain.v.max,
    ) != (u0, u1, v0, v1)
    {
        return Err(unsupported("not the complete natural surface domain"));
    }
    let [li] = a.face_rings[fi].as_slice() else {
        return Err(unsupported("ruled patch has additional trim loops"));
    };
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported("ruled patch is not naturally bounded"));
    }
    let mut labels = Vec::new();

    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    for &ci in cs {
        let c = &b.coedges[ci];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("nonlinear bilinear patch pcurve"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid trim domain"));
        }
        let k = (0..4)
            .find(|&i| p == corners[i] && q == corners[(i + step) % 4])
            .ok_or_else(|| unsupported("trim does not span a single oriented natural side"))?;
        labels.push(k);
        let change_u = p[0] != q[0];
        let iso = if change_u {
            &us[usize::from(p[1] == v1)]
        } else {
            &vs[usize::from(p[0] == u1)]
        };
        let asc = if change_u { q[0] > p[0] } else { q[1] > p[1] };
        let e = &b.edges[a.edge_of[ci]];
        let (p, q) = if asc {
            (
                iso.control_points[0],
                iso.control_points[iso.control_points.len() - 1],
            )
        } else {
            (
                iso.control_points[iso.control_points.len() - 1],
                iso.control_points[0],
            )
        };
        match_iso(iso, asc, e, c, f, t)?;
        let (vi, vj) = a.directed(b, ci);
        if !fits(p.pos, b.vertices[vi].position, t) || !fits(q.pos, b.vertices[vj].position, t) {
            return Err(aerr(f, "natural edge and vertex disagree"));
        }
    }
    if (0..4).any(|i| labels[(i + 1) % 4] != (labels[i] + step) % 4) {
        return Err(aerr(f, "incorrect natural patch traversal"));
    }
    Ok(())
}
pub(in crate::brep::v2) fn ruled_strip_target(b: &BrepBodyV2) -> bool {
    b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && b.faces.len() == 2
        && b.faces.iter().all(|f| {
            matches!(&f.surface, Surface3D::NurbsSurface{surface:s}
            if (s.degree_u,s.num_u,s.degree_v,s.num_v)==(2,3,1,2))
        })
        && b.faces.iter().any(|f| {
            matches!(&f.surface, Surface3D::NurbsSurface{surface:s}
            if s.control_points.iter().any(|p|p.weight!=1.))
        })
}

pub(super) fn ruled_strip_certificate(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let failure = |reason: &str| BrepV2Error::UnsupportedGeometry {
        operation: "ruled_strip",
        reason: reason.into(),
    };
    let bad = |fi: usize, reason: &str| aerr(&b.faces[fi], reason);
    if (
        b.vertices.len(),
        b.edges.len(),
        b.loops.len(),
        b.coedges.len(),
    ) != (6, 7, 2, 8)
    {
        return Err(failure(
            "expected two natural panels joined by one persistent edge",
        ));
    }
    let net = |i: usize| match &b.faces[i].surface {
        Surface3D::NurbsSurface { surface } => surface,
        _ => unreachable!("only dispatched for two rational panels"),
    };
    for i in 0..2 {
        let s = net(i);
        if s.control_points.len() != 6
            || s.knots_u.len() != 6
            || s.knots_v != [0., 0., 1., 1.]
            || b.faces[i].orientation != Orientation::Forward
        {
            return Err(failure("expected clamped forward quadratic ruled panels"));
        }
        let u = s.knots_u[2];
        let v = s.knots_u[3];
        if s.knots_u != [u, u, u, v, v, v] || !range(ParameterRange { min: u, max: v }) {
            return Err(failure("expected one complete clamped station span"));
        }
        for j in 0..2 {
            let [a, b, c] = [
                s.control_points[j],
                s.control_points[j + 2],
                s.control_points[j + 4],
            ];
            if ![a, b, c]
                .iter()
                .all(|p| finite(p.pos) && p.pos.y == a.pos.y)
                || !(b.pos.x - a.pos.x > t && c.pos.x - b.pos.x > t)
            {
                return Err(failure(
                    "station must have constant Y and strictly increasing X",
                ));
            }
        }
        if !(s.control_points[1].pos.y - s.control_points[0].pos.y > t) {
            return Err(failure("panel folds back or has unresolved Y interval"));
        }
    }
    let (lo, hi) = if net(0).control_points[0].pos.y < net(1).control_points[0].pos.y {
        (0, 1)
    } else {
        (1, 0)
    };
    let l = net(lo);
    let h = net(hi);
    // With equal positive corresponding weights, each panel interpolates
    // its two section curves affinely in V. The two open Y bands are then
    // disjoint; at each Y, the rational X derivative has positive Bernstein
    // numerator because all three weighted control differences are positive.
    let common = [
        l.control_points[1],
        l.control_points[3],
        l.control_points[5],
    ];
    if l.knots_u != h.knots_u
        || common
            != [
                h.control_points[0],
                h.control_points[2],
                h.control_points[4],
            ]
    {
        return Err(bad(
            hi,
            "shared ruled station has different exact poles, weights or knots",
        ));
    }
    for i in 0..3 {
        if l.control_points[2 * i].weight != common[i].weight
            || h.control_points[2 * i + 1].weight != common[i].weight
        {
            return Err(failure("corresponding station weights must match exactly"));
        }
    }
    let shared = a
        .uses
        .iter()
        .enumerate()
        .filter(|(_, x)| x.len() == 2)
        .collect::<Vec<_>>();
    let [(e, uses)] = shared.as_slice() else {
        return Err(failure("expected one shared master edge"));
    };
    let edge = &b.edges[*e];
    let Curve3D::NurbsCurve { curve } = &edge.curve else {
        return Err(bad(
            lo,
            "shared ruled station must use one bounded rational master",
        ));
    };
    let [u, v] = [l.knots_u[2], l.knots_u[3]];
    if curve.degree != 2
        || curve.closed
        || curve.knots != l.knots_u
        || curve.control_points != common
        || edge.domain != (ParameterRange { min: u, max: v })
    {
        return Err(bad(
            lo,
            "shared ruled master has different exact poles, weights or knots",
        ));
    }
    let (x, y) = a.ends[*e];
    if b.vertices[x].position != common[0].pos || b.vertices[y].position != common[2].pos {
        return Err(bad(
            lo,
            "shared ruled master endpoints do not match the vertex IDs",
        ));
    }
    for (fi, orient, start, end) in [
        (lo, Orientation::Reversed, [v, 1.], [u, 1.]),
        (hi, Orientation::Forward, [u, 0.], [v, 0.]),
    ] {
        let Some(ci) = a.face_rings[fi]
            .iter()
            .flat_map(|&r| &a.rings[r])
            .copied()
            .find(|c| uses.contains(c))
        else {
            return Err(bad(fi, "natural panel is missing its owned shared edge"));
        };
        let c = &b.coedges[ci];
        if c.orientation != orient
            || c.pcurve
                != (PCurve2D::Line {
                    start,
                    end,
                    domain: ParameterRange { min: 0., max: 1. },
                })
        {
            return Err(bad(
                fi,
                "shared edge chart does not belong to this natural panel side",
            ));
        }
        rational_patch(b, a, fi, t)?;
    }
    Ok(())
}

// Open monotone surfaces of revolution use real circular endpoint orbits.
// The same meridian has *one* edge with two distinct UV uses at a full turn.
pub(super) fn revolution_patch(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let f = &b.faces[0];
    let Surface3D::RevolvedSurface {
        profile: Curve3D::NurbsCurve { curve },
        axis_origin,
        axis_direction,
    } = &f.surface
    else {
        return Err(unsupported("revolution needs a certified exact meridian"));
    };
    let n = *axis_direction;
    let o = *axis_origin;
    let angle = f.domain.v.max;
    if f.domain.v.min != 0. {
        return Err(unsupported(
            "angular interval must begin at its reference meridian",
        ));
    }
    super::super::sweep_extrude::validate_revolution_profile(curve, o, n, angle, t)?;
    let (u0, u1) = curve.domain();
    if (f.domain.u.min, f.domain.u.max) != (u0, u1) {
        return Err(unsupported(
            "partial profile trim on a surface of revolution",
        ));
    }
    let full = angle == TAU;
    let expected_points = if full { 2 } else { 4 };
    if b.vertices.len() != expected_points || b.edges.len() != if full { 3 } else { 4 } {
        return Err(aerr(f, "seam topology does not match angular domain"));
    }
    let rotated = curve.rotate_axis(o, n, angle.to_degrees());
    let corners = [[u0, 0.], [u1, 0.], [u1, angle], [u0, angle]];
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let [li] = a.face_rings[0].as_slice() else {
        return Err(unsupported("not a single full revolution chart"));
    };
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported(
            "revolution chart must have four directed trims",
        ));
    }
    let mut labels = vec![];
    let mut seam = vec![];
    for &ci in cs {
        let c = &b.coedges[ci];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("non-isoparametric revolution trim"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid pcurve parameter range"));
        }
        let k = (0..4)
            .find(|&k| p == corners[k] && q == corners[(k + step) % 4])
            .ok_or_else(|| aerr(f, "partial or reversed revolution trim"))?;
        labels.push(k);
        let e = &b.edges[a.edge_of[ci]];
        let (x, z) = if p[1] == q[1] {
            let meridian = if p[1] == 0. { curve } else { &rotated };
            let asc = p[0] < q[0];
            match_iso(meridian, asc, e, c, f, t)?;
            seam.push(ci);
            if asc {
                (meridian.start_point(), meridian.end_point())
            } else {
                (meridian.end_point(), meridian.start_point())
            }
        } else {
            let base = if p[0] == u0 {
                curve.start_point()
            } else {
                curve.end_point()
            };
            let center = o + n * (base - o).dot(n);
            let radial = base - center;
            let side = n.cross(radial);
            let h = harmonic(center, radial, side, p[1], q[1]);
            if !h.matches(&trace_edge(e, c.orientation, t)?, t) {
                return Err(aerr(
                    f,
                    "circular trim does not match actual endpoint orbit",
                ));
            }
            if c.twin.is_some() || (e.start == e.end) != full {
                return Err(aerr(
                    f,
                    "orbit must be a free boundary and periodic exactly at one turn",
                ));
            }
            h.ends()
        };
        let (vi, vj) = a.directed(b, ci);
        if !fits(x, b.vertices[vi].position, t) || !fits(z, b.vertices[vj].position, t) {
            return Err(aerr(f, "trim and seam vertex disagree"));
        }
    }
    if (0..4).any(|k| labels[(k + 1) % 4] != (labels[k] + step) % 4) || seam.len() != 2 {
        return Err(aerr(f, "incorrect revolution traversal"));
    }
    let (x, y) = (&b.coedges[seam[0]], &b.coedges[seam[1]]);
    if full
        && (x.edge != y.edge || x.twin.as_ref() != Some(&y.id) || y.twin.as_ref() != Some(&x.id))
        || !full && (x.edge == y.edge || x.twin.is_some() || y.twin.is_some())
    {
        return Err(aerr(
            f,
            "missing full-turn seam pairing or spurious partial seam",
        ));
    }
    Ok(())
}
pub(super) fn affine_nurbs_certificate(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    // Verification-only affine change of coordinates. No canonical record,
    // persistent ID, control net, knot or trim is ever modified or replaced.
    let mut metric = b.clone();
    for (i, f) in b.faces.iter().enumerate() {
        let s = match &f.surface {
            Surface3D::Plane { .. } => continue,
            Surface3D::NurbsSurface { surface } => surface,
            _ => return Err(unsupported("mixed general NURBS solid")),
        };
        let (orig, du, dv) = if let Some(chart) = super::super::affine_trim::open_with_hole(b, f) {
            (chart.frame.origin, chart.du, chart.dv)
        } else {
            let p = bilinear_controls(f, s)?;
            let orig = p[0].pos;
            let du = p[2].pos - orig;
            let dv = p[1].pos - orig;
            if p.iter().any(|q| q.weight != p[0].weight)
                || p[3].pos - p[2].pos != dv
                || p[3].pos - p[1].pos != du
            {
                return Err(unsupported("not an affine bilinear NURBS surface"));
            }
            (orig, du, dv)
        };
        let x = du.normalize();
        let n = x.cross(dv).normalize();
        let y = n.cross(x);
        let frame = Plane {
            origin: orig,
            x_axis: x,
            y_axis: y,
            normal: n,
        };
        RigidPlacement::try_from(frame)
            .map_err(|_| aerr(f, "singular or nonfinite affine NURBS support"))?;
        let (u0, u1) = s.domain_u();
        let (v0, v1) = s.domain_v();
        if f.domain.u.min < u0 || f.domain.u.max > u1 || f.domain.v.min < v0 || f.domain.v.max > v1
        {
            return Err(aerr(f, "face domain outside NURBS support"));
        }
        let uv = |q: Uv| {
            let d = du * ((q[0] - u0) / (u1 - u0)) + dv * ((q[1] - v0) / (v1 - v0));
            [d.dot(x), d.dot(y)]
        };
        let corners = [
            [f.domain.u.min, f.domain.v.min],
            [f.domain.u.max, f.domain.v.min],
            [f.domain.u.max, f.domain.v.max],
            [f.domain.u.min, f.domain.v.max],
        ]
        .map(uv);
        let bounds = |k: usize| ParameterRange {
            min: corners.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min),
            max: corners
                .iter()
                .map(|q| q[k])
                .fold(f64::NEG_INFINITY, f64::max),
        };
        metric.faces[i].domain = SurfaceDomain {
            u: bounds(0),
            v: bounds(1),
        };
        metric.faces[i].surface = Surface3D::Plane { frame };
        for &li in &a.face_rings[i] {
            for &ci in &a.rings[li] {
                let PCurve2D::Line { start, end, .. } = &mut metric.coedges[ci].pcurve else {
                    return Err(unsupported("nonlinear trim on affine NURBS support"));
                };
                if ![*start, *end]
                    .iter()
                    .all(|q| in_d(q[0], f.domain.u, 0.) && in_d(q[1], f.domain.v, 0.))
                {
                    return Err(aerr(f, "pcurve outside NURBS face domain"));
                }
                *start = uv(*start);
                *end = uv(*end);
            }
        }
    }
    for e in &mut metric.edges {
        if let Curve3D::NurbsCurve { curve } = &e.curve {
            curve.validate()?;
            let (lo, hi) = curve.domain();
            if curve.degree != 1
                || curve.control_points.len() != 2
                || curve.closed
                || curve.control_points[0].weight != curve.control_points[1].weight
                || curve.knots[0] != lo
                || curve.knots[3] != hi
            {
                return Err(unsupported("nonaffine edge parameterization"));
            }
            if !range(e.domain) || e.domain.min < lo || e.domain.max > hi {
                return Err(geom(
                    TopologyId::Edge(e.id.clone()),
                    "invalid trimmed NURBS edge interval",
                ));
            }
            let start = curve.evaluate(e.domain.min);
            let end = curve.evaluate(e.domain.max);
            e.curve = Curve3D::Line { start, end };
            e.domain = ParameterRange { min: 0., max: 1. };
        }
    }
    check_edges(&metric, a, t)?;
    planar_shell(&metric, a, 0, t)
}
