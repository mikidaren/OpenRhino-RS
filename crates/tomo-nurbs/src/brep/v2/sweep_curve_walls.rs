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
        let samples = if span.degree == 1 { 1 } else { 16 };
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

/// Recover one exact binary64 translation of all stored pole pairs.
/// Subtracting a single rounded upper pole from its lower pole may not
/// recover the original authored delta (e.g. decimal origin plus 0.3).
/// The monotonicity of IEEE addition proves existence without interpreting
/// close but inconsistent pole positions as a translation.
fn translated_component(pairs: &[(f64, f64)]) -> Option<f64> {
    use std::cmp::Ordering::*;
    fn ordered(x: f64) -> u64 {
        let bits = x.to_bits();
        if bits >> 63 == 0 {
            bits | (1 << 63)
        } else {
            !bits
        }
    }
    fn value(rank: u64) -> f64 {
        f64::from_bits(if rank >> 63 == 0 {
            !rank
        } else {
            rank & !(1 << 63)
        })
    }
    // Some pairs requiring a larger delta and others a smaller delta
    // implies there is no common solution at *any* delta: the admissible
    // intervals are disjoint because every sum is monotonic in d.
    let classify = |d: f64| -> Option<std::cmp::Ordering> {
        let mut constraint = Equal;
        for &(p, q) in pairs {
            if !p.is_finite() || !q.is_finite() {
                return None;
            }
            let cmp = (p + d).partial_cmp(&q)?;
            if cmp != Equal {
                if constraint != Equal && cmp != constraint {
                    return None;
                }
                constraint = cmp;
            }
        }
        Some(constraint)
    };
    let &(a, b) = pairs.first()?;
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let raw = b - a;
    let first = if raw.is_finite() {
        raw
    } else {
        f64::MAX.copysign(raw)
    };
    let preference = classify(first)?;
    if preference == Equal {
        return Some(first);
    }
    // Search ordered binary64 ranks, not arbitrary decimal rounding or
    // a chosen geometric tolerance. Find the closest feasible representable
    // neighbor to the prior recovered delta. At most 64 iterations.
    let mut lo = if preference == Less {
        ordered(first).checked_add(1)?
    } else {
        ordered(-f64::MAX)
    };
    let mut hi = if preference == Greater {
        ordered(first).checked_sub(1)?
    } else {
        ordered(f64::MAX)
    };
    if lo > hi {
        return None;
    }
    if preference == Less {
        while lo < hi {
            let m = lo + (hi - lo) / 2;
            if classify(value(m))? == Less {
                lo = m + 1;
            } else {
                hi = m;
            }
        }
    } else {
        while lo < hi {
            let m = lo + (hi - lo).div_ceil(2);
            if classify(value(m))? == Greater {
                hi = m - 1;
            } else {
                lo = m;
            }
        }
    }
    let d = value(lo);
    (classify(d)? == Equal).then_some(d)
}

/// Recover the common displacement of a complete native ruled tensor
/// wall. Every original stored upper coordinate must be reproduced
/// exactly by adding this finite d to its corresponding lower coordinate.
/// Full topology, support, and overlap validation is still performed by
/// certify_wall; no position, trim or stored control is changed.
pub(in crate::brep::v2) fn certified_wall_delta(b: &BrepBodyV2) -> R<Vec3> {
    let mut pairs = [Vec::new(), Vec::new(), Vec::new()];
    for f in &b.faces {
        let Surface3D::NurbsSurface { surface: s } = &f.surface else {
            return Err(invalid("invalid wall support"));
        };
        if s.num_v != 2 || s.num_u < 2 || s.num_u > 257 || s.num_u * 2 != s.control_points.len() {
            return Err(invalid("invalid wall control net"));
        }
        for p in s.control_points.chunks_exact(2) {
            for (i, (a, z)) in [
                (p[0].pos.x, p[1].pos.x),
                (p[0].pos.y, p[1].pos.y),
                (p[0].pos.z, p[1].pos.z),
            ]
            .into_iter()
            .enumerate()
            {
                pairs[i].push((a, z));
            }
        }
    }
    // Canonical ruled walls also contain complete line rulings. A rational
    // span endpoint may be rounded by evaluate/deweight differently from
    // its raw control pole, so include these native endpoint constraints.
    for e in &b.edges {
        if let Curve3D::Line { start, end } = e.curve {
            for (i, (a, z)) in [(start.x, end.x), (start.y, end.y), (start.z, end.z)]
                .into_iter()
                .enumerate()
            {
                pairs[i].push((a, z));
            }
        }
    }
    let a = pairs.each_ref().map(|p| translated_component(p));
    let [Some(x), Some(y), Some(z)] = a else {
        return Err(invalid(
            "wall pole pairs do not have one exact common translation",
        ));
    };
    Ok(Vec3::new(x, y, z))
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
    let delta = certified_wall_delta(b)?;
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
            let mut budget = 8192;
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
        let pv = p(v);
        if pv.length() <= t {
            return false;
        }
        let v = pv.normalize();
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
        // A positive-weight rational span may repeat its stored endpoint
        // pole (e.g. a straight quadratic cell when its exact midpoint
        // cannot be represented). Repeating that same position does not
        // enlarge either convex hull. For the shared-endpoint separation
        // proof, use the last/first *different* stored pole and keep every
        // other pole strictly on its original side of the dividing plane.
        // Do not skip merely close points or distinct projected-coincident
        // poles: those can indicate a genuine fold along the sweep axis.
        if let (Some(i), Some(j)) = (
            aa.iter().rposition(|c| c.pos != e),
            bb.iter().position(|c| c.pos != bb[0].pos),
        ) {
            let ta = p(e - aa[i].pos);
            let tb = p(bb[j].pos - e);
            if ta.length() > t && tb.length() > t {
                let sum = ta * (1. / ta.length()) + tb * (1. / tb.length());
                if sum.length() > t {
                    let n = sum.normalize();
                    if aa[..=i].iter().all(|c| (c.pos - e).dot(n) < -t)
                        && bb[j..].iter().all(|c| (c.pos - e).dot(n) > t)
                    {
                        return true;
                    }
                }
            }
        }
    }
    if depth >= 20 {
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
    fn adjacent_rational_arc_and_repeated_endpoint_line_have_separated_hulls() {
        let p = |x, y| Vec3::new(x, y, 0.);
        let span = |points: [(Vec3, f64); 3]| NurbsCurve::new(
            2, vec![0., 0., 0., 1., 1., 1.],
            points.into_iter().map(|(p, w)| crate::ControlPoint::new(p, w)).collect(),
            false,
        ).unwrap();
        let e = p(1., 0.);
        let arc = span([(p(0., -1.), 1.), (p(1., -1.), std::f64::consts::FRAC_1_SQRT_2), (e, 1.)]);
        // The second pole intentionally coincides with the start. With
        // positive weights this is a nonconstant, strictly directed line.
        let line = span([(e, 1.), (e, 1.), (p(1., 2.), 1.)]);
        let project = |v: Vec3| p(v.x, v.y);
        let mut budget = 8192;
        assert!(separate(&arc, &line, &project, 1e-9, true, 0, &mut budget));
        assert!(!separate(&arc, &line, &project, 1e-9, false, 0, &mut 8192));
        // A repeated endpoint does not authorize a reversing overlapping line.
        let approach = span([(p(1., -2.), 1.), (e, 1.), (e, 1.)]);
        let reverse = span([(e, 1.), (e, 1.), (p(1., -1.), 1.)]);
        assert!(!separate(&approach, &reverse, &project, 1e-9, true, 0, &mut 8192));
        // Repeated terminal controls are equally valid when both spans are
        // genuinely directed away from opposite sides of their shared endpoint.
        assert!(separate(&approach, &line, &project, 1e-9, true, 0, &mut 8192));
    }

    #[test]
    fn tilted_native_rounded_rectangle_sweeps_without_changing_repeated_poles() {
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelLocalPlaneV2},
            session::{ExactReplacementV2, KernelSessionV2},
            session::session_batch_types::{ExtrudeSourceOutputV2, ExtrudeSourceV2},
        };
        let frame = Plane {
            origin: Vec3::new(0.15, 0.23, 1.2),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::new(0., 0.6, 0.8),
            normal: Vec3::new(0., -0.8, 0.6),
        };
        let corners = [(-3., -2.), (3., -2.), (3., 2.), (-3., 2.)]
            .map(|(x, y)| frame.point_at(x, y));
        let profile = NurbsCurve::polyline(&corners, true).unwrap();
        for radius in [1., 1.25] {
            let mut session = KernelSessionV2::new("rounded-wall-repeat").unwrap();
            let input = EntityIdV2("profile".into());
            let source = EntityIdV2("fillet:1".into());
            let output = EntityIdV2("wall".into());
            session.import_entities_atomic_at(0, vec![KernelEntityV2::Curve {
                id: input.clone(), curve: Curve3D::NurbsCurve { curve: profile.clone() },
            }]).unwrap();
            let xy = Plane::xy();
            session.execute(KernelCommandV2::ReplaceExact {
                edit: ExactReplacementV2::FilletCorners {
                    sources: vec![input], output_prefix: "fillet".into(),
                    chart: KernelLocalPlaneV2 { origin: xy.origin, x_axis: xy.x_axis,
                        y_axis: xy.y_axis, normal: xy.normal }, radius,
                },
            }).unwrap();
            let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
                session.entity(&source) else { panic!("expected native composite fillet"); };
            assert!(curve.closed && curve.control_points.windows(2).any(|p| p[0].pos == p[1].pos));
            let exact_curve = curve.clone();
            session.execute(KernelCommandV2::ExtrudeSourcesBatch {
                sources: vec![ExtrudeSourceOutputV2 { source: ExtrudeSourceV2::Curve { id: source.clone() },
                    entity_id: output.clone(), object_id: None }],
                world_displacement: frame.normal * 2., layer: None,
            }).unwrap();
            let body = session.body(&output).unwrap().clone();
            assert_eq!(body.faces.len(), 8);
            assert_eq!(body.shells[0].kind, ShellKind::Open);
            crate::brep::v2::validate::validate(&body, 1e-9).unwrap();
            let display = crate::brep::v2::tessellate::tessellate(&body, 0.001).unwrap();
            assert!(display.mesh.triangle_count() > 0);
            assert_eq!(display.triangle_face_ids.len(), display.mesh.triangle_count());
            assert!(body.faces.iter().all(|f| display.triangle_face_ids.contains(&f.id)));
            assert_eq!(display.mesh.positions.len(), display.mesh.normals.len());
            assert!(display.mesh.normals.iter().all(|n| {
                (Vec3::from_f32(*n).length() - 1.).abs() < 1e-6
            }));
            let expected = KernelEntityV2::Curve { id: source.clone(), curve: Curve3D::NurbsCurve { curve: exact_curve } };
            assert_eq!(session.entity(&source), Some(&expected));
            let mut cold = KernelSessionV2::import_checkpoint_json("cold-rounded-wall", &session.export_checkpoint_json().unwrap()).unwrap();
            assert_eq!(cold.body(&output).unwrap(), &body);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert!(cold.entity(&output).is_none());
            assert_eq!(cold.entity(&source), Some(&expected));
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&output).unwrap(), &body);
        }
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

    #[test]
    fn extrude_piecewise_cubic_bezier_s_curve_along_z_and_reject_in_plane_collapse() {
        // Two-span C1 cubic Bezier S-curve (HandleCurve knot vector multiplicity 3).
        let pts = [
            (0., 0.),
            (1., 3.),
            (2., 3.),
            (3., 0.),
            (4., -3.),
            (5., -3.),
            (6., 0.),
        ];
        let curve = NurbsCurve::new(
            3,
            vec![0., 0., 0., 0., 1., 1., 1., 2., 2., 2., 2.],
            pts.into_iter()
                .map(|(x, y)| crate::ControlPoint::new(Vec3::new(x, y, 0.), 1.))
                .collect(),
            false,
        )
        .unwrap();
        let wall =
            sweep_curve_wall(BodyId("bezier-s".into()), &curve, Vec3::new(0., 0., 4.), 1e-9)
                .unwrap();
        super::super::super::validate::validate(&wall, 1e-9).unwrap();

        let err = sweep_curve_wall(BodyId("bezier-x".into()), &curve, Vec3::new(4., 0., 0.), 1e-9)
            .unwrap_err();
        let msg = format!("{err:?}");
        assert!(
            msg.contains("fold") || msg.contains("collapse") || msg.contains("self-intersects") || msg.contains("crosses"),
            "unexpected in-plane extrusion error: {msg}"
        );
    }

    #[test]
    fn cusp_join_in_separate_does_not_produce_nan_or_panic() {
        let a = NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                crate::ControlPoint::new(Vec3::new(0., 0., 0.), 1.),
                crate::ControlPoint::new(Vec3::new(1., 0., 0.), 1.),
                crate::ControlPoint::new(Vec3::new(2., 0., 0.), 1.),
            ],
            false,
        )
        .unwrap();
        let b = NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                crate::ControlPoint::new(Vec3::new(2., 0., 0.), 1.),
                crate::ControlPoint::new(Vec3::new(1., 0., 0.), 1.),
                crate::ControlPoint::new(Vec3::new(0., 0., 0.), 1.),
            ],
            false,
        )
        .unwrap();
        let project = |v: Vec3| Vec3::new(v.x, v.y, 0.);
        let mut budget = 64;
        assert!(!separate(&a, &b, &project, 1e-9, true, 0, &mut budget));
    }
}

#[cfg(test)]
mod translation_recovery_tests {
    use super::*;
    use crate::ControlPoint;

    fn decimal_cubic(delta: Vec3) -> BrepBodyV2 {
        let p = [
            [2., 0.],
            [2., 0.5],
            [0.5, 1.5],
            [0., 1.5],
            [-0.5, 1.5],
            [-2., 0.5],
            [-2., 0.],
            [-2., -0.5],
            [-0.5, -1.5],
            [0., -1.5],
            [0.5, -1.5],
            [2., -0.5],
            [2., 0.],
        ];
        let curve = NurbsCurve::new(
            3,
            vec![
                0., 0., 0., 0., 1., 1., 1., 2., 2., 2., 3., 3., 3., 4., 4., 4., 4.,
            ],
            p.iter()
                .map(|p| ControlPoint::new(Vec3::new(p[0] + 0.15, p[1] + 0.23, 0.), 1.))
                .collect(),
            true,
        )
        .unwrap();
        sweep_curve_wall(BodyId("decimal-cubic-wall".into()), &curve, delta, 1e-9).unwrap()
    }

    #[test]
    fn decimal_sheared_open_wall_rebuilds_exact_records_and_cold_display() {
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2},
            session::KernelSessionV2,
        };
        for authored in [Vec3::new(0.3, 0.7, 2.), Vec3::new(-0.3, 0.23, 2.)] {
            let body = decimal_cubic(authored);
            let Surface3D::NurbsSurface { surface: s } = &body.faces[0].surface else {
                panic!("expected native wall");
            };
            assert_ne!(s.control_points[1].pos - s.control_points[0].pos, authored);
            let delta = certified_wall_delta(&body).unwrap();
            assert!(delta.distance(authored) < 1e-14);
            for f in &body.faces {
                let Surface3D::NurbsSurface { surface: s } = &f.surface else {
                    panic!("wall support changed");
                };
                assert!(s
                    .control_points
                    .chunks_exact(2)
                    .all(|p| p[0].pos + delta == p[1].pos));
            }
            certify_wall(&body, 1e-9).unwrap();
            crate::brep::v2::validate::validate(&body, 1e-9).unwrap();
            let display = crate::brep::v2::tessellate::tessellate(&body, 0.002).unwrap();
            assert!(!display.mesh.indices.is_empty());
            let mut session = KernelSessionV2::new("decimal-shear").unwrap();
            session
                .execute(KernelCommandV2::ImportBrep {
                    archive: serde_json::to_string(&body).unwrap(),
                })
                .unwrap();
            let json = session.export_checkpoint_json().unwrap();
            let cold = KernelSessionV2::import_checkpoint_json("cold-shear", &json).unwrap();
            let after = cold.body(&EntityIdV2::from(&body.id)).unwrap();
            assert_eq!(after, &body);
            assert_eq!(cold.export_checkpoint_json().unwrap(), json);
            assert!(!crate::brep::v2::tessellate::tessellate(after, 0.002)
                .unwrap()
                .mesh
                .indices
                .is_empty());
        }
    }

    #[test]
    fn recovered_translation_preserves_exact_sum_not_tolerant_geometry() {
        for d in [0.3, -0.3, 0.123456789, 0.23, -2.91, 1e-8] {
            let pairs =
                [-4.15, -1.47, -0.23, 0.15, 1.23, 4.7, 128.125, 10000.23].map(|p| (p, p + d));
            let recovered = translated_component(&pairs).unwrap();
            assert!(pairs.iter().all(|&(a, b)| a + recovered == b));
        }
        assert!(translated_component(&[(0., 1.), (0., 1.0000000000000002)]).is_none());
        let mut b = decimal_cubic(Vec3::new(0.3, 0.7, 2.));
        let Surface3D::NurbsSurface { surface: s } = &mut b.faces[1].surface else {
            unreachable!()
        };
        s.control_points[1].pos.x += 1e-6;
        assert!(certified_wall_delta(&b).is_err());
        // Exact full-record comparison remains mandatory even if actual
        // support rows reproduce one translation.
        let mut b = decimal_cubic(Vec3::new(0.3, 0.7, 2.));
        let e = b
            .edges
            .iter_mut()
            .find(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
            .unwrap();
        let Curve3D::NurbsCurve { curve } = &mut e.curve else {
            unreachable!()
        };
        curve.control_points[1].pos.x += 1e-6;
        assert!(certified_wall_delta(&b).is_ok());
        assert!(certify_wall(&b, 1e-9).is_err());
    }
}
