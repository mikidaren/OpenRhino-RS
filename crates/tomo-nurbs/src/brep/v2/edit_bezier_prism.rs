//! A bounded native Bezier translated prism certificate. The body
//! retains the original ruled surface control nets and spatial edge masters.
//! Caps are native planar surfaces with the same directed rational UV
//! basis. Admission reconstructs the independently certified open wall,
//! proves the complete star-shaped region, and compares every closed record.
use super::*;
use crate::NurbsCurve;

#[derive(Clone)]
pub(in crate::brep::v2) struct BezierPrismSpan {
    pub lower: NurbsCurve,
    pub lower_edge: EdgeId,
    pub upper_edge: EdgeId,
    pub wall: FaceId,
    /// In CCW profile order, relative to the increasing master parameter.
    pub forward: bool,
}
pub(in crate::brep::v2) struct BezierPrismProof {
    /// Native local lower-cap chart, centered at a proved interior point.
    /// Normal points toward the upper cap, which is a translation by delta.
    pub frame: Plane,
    pub delta: Vec3,
    pub spans: Vec<BezierPrismSpan>,
    pub bottom: FaceId,
    pub top: FaceId,
}
fn proof_error(s: &str) -> BrepV2Error {
    unsupported("closed_bezier_prism", s)
}

pub(in crate::brep::v2) fn bezier_prism_candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        && (5..=258).contains(&b.faces.len())
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            == 2
        && b.faces.iter().all(|f| {
            matches!(f.surface, Surface3D::Plane { .. })
                || (f.id.0.starts_with("wall:")
                    && matches!(f.surface, Surface3D::NurbsSurface { .. }))
        })
        && b.coedges
            .iter()
            .any(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
}
fn clamped_bezier(c: &NurbsCurve) -> bool {
    let (a, z) = c.domain();
    !c.closed
        && (1..=32).contains(&c.degree)
        && c.control_points.len() == c.degree + 1
        && c.knots.len() == 2 * (c.degree + 1)
        && a < z
        && a.is_finite()
        && z.is_finite()
        && c.knots[..=c.degree].iter().all(|&x| x == a)
        && c.knots[c.degree + 1..].iter().all(|&x| x == z)
        && c.control_points
            .iter()
            .all(|s| s.weight.is_finite() && s.weight > 0. && finite(s.pos))
        && (c.degree == 2 || c.control_points.iter().all(|p| p.weight == 1.))
}
fn uv_cross(a: Uv, b: Uv) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn uv_dot(a: Uv, b: Uv) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Each consecutive span lies in an open <π angular sector about the
/// interior point. For i<j, the sign of det(p_i,p_j) controls the term in
/// det(C,C') since the Bezier basis ratio B_j/B_i increases on (0,1).
/// Positive rational weights multiply each term by w_i*w_j/W²,
/// preserving both the sign and the strict angular derivative.
/// Nonnegative determinants and strict endpoint derivative signs prove a
/// strictly monotone ray angle on the complete span, not a sampled outline.
/// Exactly one traversal certifies a Jordan ring and an interior star center.
fn angular_winding(curves: &[Vec<Uv>], t: f64) -> R<bool> {
    let sign = uv_cross(curves[0][0], *curves[0].last().unwrap()).signum();
    let mut theta = 0.;
    for p in curves {
        let a = p[0];
        let z = *p.last().unwrap();
        let ra = a[0].hypot(a[1]);
        let rz = z[0].hypot(z[1]);
        let d = sign * uv_cross(a, z);
        if !ra.is_finite() || !rz.is_finite() || ra <= t || rz <= t || d <= t * ra.max(rz) {
            return Err(proof_error(
                "one spline span does not occupy a nondegenerate angular sector",
            ));
        }
        let mid = [a[0] / ra + z[0] / rz, a[1] / ra + z[1] / rz];
        if p.iter()
            .any(|&q| !uv_dot(mid, q).is_finite() || uv_dot(mid, q) <= t)
        {
            return Err(proof_error(
                "spline control hull crosses its interior radial half-plane",
            ));
        }
        // Use compensated product residuals for zero rounded determinant
        // comparisons: accepting the wrong sign could certify self-overlap.
        let ordered = |a: Uv, z: Uv| {
            let x = a[0] * z[1];
            let y = a[1] * z[0];
            if !x.is_finite() || !y.is_finite() {
                return false;
            }
            if x == y {
                // FMA retains the product residual before subtraction.
                (a[0].mul_add(z[1], -x) - a[1].mul_add(z[0], -y)) * sign >= 0.
            } else {
                (x - y) * sign > 0.
            }
        };
        for i in 0..p.len() {
            for j in i + 1..p.len() {
                if !ordered(p[i], p[j]) {
                    return Err(proof_error("spline control angles reverse within a span"));
                }
            }
        }
        if sign * uv_cross(a, p[1]) <= t * t || sign * uv_cross(p[p.len() - 2], z) <= t * t {
            return Err(proof_error(
                "spline has a degenerate radial derivative at a join",
            ));
        }
        theta += d.atan2(uv_dot(a, z));
    }
    // Native wall validation has already proved that all actual span ends
    // meet at the seam. The sum of strictly positive sector angles must
    // be exactly one revolution, with generous roundoff allowance, never
    // one extra pass around the origin.
    if !theta.is_finite() || (theta - TAU).abs() > 1e-7 {
        return Err(proof_error(
            "closed spline profile is not a single radial winding",
        ));
    }
    Ok(sign > 0.)
}

fn source_proof(open: &BrepBodyV2, t: f64) -> R<BezierPrismProof> {
    // This is a *real* independently certified canonical native wall, not
    // inferred from a matching face count or an already asserted family.
    validate::validate(open, t)?;
    if !crate::brep::v2::sweep_extrude::wall_candidate(open)
        || open.vertices.len() != 2 * open.faces.len()
    {
        return Err(proof_error(
            "select a closed translated planar spline boundary",
        ));
    }
    let mut spans = Vec::new();
    let edges: BTreeMap<_, _> = open.edges.iter().map(|e| (&e.id, e)).collect();
    let loops: BTreeMap<_, _> = open.loops.iter().map(|l| (&l.id, l)).collect();
    let uses: BTreeMap<_, _> = open.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut points = vec![];
    // The native open-wall proof recovers a single binary64 displacement
    // whose rounded addition reproduces every stored upper control pole.
    // Subtracting one pair can lose a bit and differs between spans.
    let d = crate::brep::v2::sweep_extrude::certified_wall_delta(open)?;
    for f in &open.faces {
        if !matches!(f.surface, Surface3D::NurbsSurface { .. }) {
            return Err(proof_error("missing original ruled tensor wall"));
        }
        let mut boundary = [None, None];
        for cid in &loops[f
            .outer_loop
            .as_ref()
            .ok_or_else(|| proof_error("missing wall loop"))?]
        .coedges
        {
            let c = uses[cid];
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                return Err(proof_error("non-natural wall trim"));
            };
            if start[1] == end[1] {
                let k = if start[1] == 0. {
                    0
                } else if start[1] == 1. {
                    1
                } else {
                    return Err(proof_error("wall cap is not a complete tensor rail"));
                };
                if boundary[k].replace(edges[&c.edge]).is_some() {
                    return Err(proof_error("repeated native rail"));
                }
            }
        }
        let [Some(lo), Some(hi)] = boundary else {
            return Err(proof_error("missing native cap rails"));
        };
        let (Curve3D::NurbsCurve { curve: lower }, Curve3D::NurbsCurve { curve: upper }) =
            (&lo.curve, &hi.curve)
        else {
            return Err(proof_error("expected source Bezier masters"));
        };
        if !clamped_bezier(lower)
            || !clamped_bezier(upper)
            || lower.degree != upper.degree
            || lower.knots != upper.knots
            || lo.domain != hi.domain
            || lower
                .control_points
                .iter()
                .zip(&upper.control_points)
                .any(|(p, q)| p.weight != q.weight || p.pos + d != q.pos)
        {
            return Err(proof_error(
                "use continuous polynomial or positive quadratic rational Bezier spans",
            ));
        }
        points.extend(lower.control_points.iter().map(|p| p.pos));
        spans.push(BezierPrismSpan {
            lower: lower.clone(),
            lower_edge: lo.id.clone(),
            upper_edge: hi.id.clone(),
            wall: f.id.clone(),
            forward: true,
        });
    }
    let mut frame = unit_plane(&points, t)?;
    if frame.normal.dot(d) < 0. {
        frame.normal = -frame.normal;
        frame.y_axis = -frame.y_axis;
    }
    if frame.normal.dot(d) <= t {
        return Err(proof_error("sweep has zero normal depth"));
    }
    let base = spans[0].lower.start_point();
    // Anchor first, then average; avoid large absolute-coordinate sums.
    frame.origin = base
        + spans
            .iter()
            .fold(Vec3::zero(), |s, w| s + (w.lower.start_point() - base))
            * (1. / spans.len() as f64);
    let rings = spans
        .iter()
        .map(|s| {
            s.lower
                .control_points
                .iter()
                .map(|q| point(frame, q.pos, t))
                .collect::<R<Vec<_>>>()
        })
        .collect::<R<Vec<_>>>()?;
    if !angular_winding(&rings, t)? {
        spans.reverse();
        for s in &mut spans {
            s.forward = false
        }
    }
    Ok(BezierPrismProof {
        frame,
        delta: d,
        spans,
        bottom: FaceId(String::new()),
        top: FaceId(String::new()),
    })
}

fn build_closed(open: &BrepBodyV2, prefix: &str, t: f64) -> R<(EditedBody, BezierPrismProof)> {
    if prefix.trim().is_empty() {
        return Err(parameter("cap", "provide a nonempty face prefix"));
    }
    let mut proof = source_proof(open, t)?;
    let mut body = open.clone();
    if !proof.spans[0].forward {
        flip_single_shell(&mut body)?;
    }
    let mut evolution = same_ids(open);
    let mut face_ids = body.faces.iter().map(|f| f.id.0.clone()).collect();
    let mut loop_ids = body.loops.iter().map(|l| l.id.0.clone()).collect();
    let mut coedge_ids = body.coedges.iter().map(|c| c.id.0.clone()).collect();
    for top in [false, true] {
        let frame = if top {
            Plane {
                origin: proof.frame.origin + proof.delta,
                ..proof.frame
            }
        } else {
            proof.frame
        };
        let face = FaceId(fresh(
            format!("{prefix}/bezier/{}", if top { "top" } else { "bottom" }),
            &mut face_ids,
        ));
        let lid = LoopId(fresh(format!("{}/loop", face.0), &mut loop_ids));
        let mut list = Vec::new();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for j in 0..proof.spans.len() {
            let ki = if top { j } else { proof.spans.len() - 1 - j };
            let s = &proof.spans[ki];
            let id = if top { &s.upper_edge } else { &s.lower_edge };
            let e = body
                .edges
                .iter()
                .find(|e| &e.id == id)
                .ok_or_else(|| proof_error("cap master missing"))?;
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                return Err(proof_error("cap master changed type"));
            };
            let k = body
                .coedges
                .iter()
                .position(|c| &c.edge == id && c.twin.is_none())
                .ok_or_else(|| proof_error("cap master is already owned"))?;
            let orientation = reverse(body.coedges[k].orientation);
            if (orientation == Orientation::Forward) != (if top { s.forward } else { !s.forward }) {
                return Err(proof_error(
                    "cap master direction differs from its certified ring",
                ));
            }
            let mut controls = curve
                .control_points
                .iter()
                .map(|p| {
                    Ok(WeightedUv {
                        position: point(frame, p.pos, t)?,
                        weight: p.weight,
                    })
                })
                .collect::<R<Vec<_>>>()?;
            // A one-span clamped basis has the same exact knots after
            // reversal; reverse only its control sequence.
            let knots = curve.knots.clone();
            if orientation == Orientation::Reversed {
                controls.reverse();
            }
            for p in &controls {
                for k in 0..2 {
                    lo[k] = lo[k].min(p.position[k]);
                    hi[k] = hi[k].max(p.position[k]);
                }
            }
            let cid = CoedgeId(fresh(format!("{}/use/{j}", lid.0), &mut coedge_ids));
            let old = body.coedges[k].id.clone();
            body.coedges[k].twin = Some(cid.clone());
            body.coedges.push(Coedge {
                id: cid.clone(),
                edge: id.clone(),
                twin: Some(old),
                orientation,
                pcurve: PCurve2D::NurbsCurve {
                    degree: curve.degree,
                    knots,
                    control_points: controls,
                    domain: e.domain,
                },
            });
            evolution.created.push(TopologyRef {
                body: body.id.clone(),
                entity: TopologyId::Coedge(cid.clone()),
            });
            list.push(cid);
        }
        let domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
        body.loops.push(Loop {
            id: lid.clone(),
            coedges: list,
        });
        evolution.created.push(TopologyRef {
            body: body.id.clone(),
            entity: TopologyId::Loop(lid.clone()),
        });
        body.faces.push(Face {
            id: face.clone(),
            surface: Surface3D::Plane { frame },
            domain,
            orientation: if top {
                Orientation::Forward
            } else {
                Orientation::Reversed
            },
            outer_loop: Some(lid),
            inner_loops: vec![],
        });
        body.shells[0].faces.push(face.clone());
        evolution.created.push(TopologyRef {
            body: body.id.clone(),
            entity: TopologyId::Face(face.clone()),
        });
        if top {
            proof.top = face;
        } else {
            proof.bottom = face;
        }
    }
    body.shells[0].kind = ShellKind::Outer;
    if body.coedges.iter().any(|c| c.twin.is_none()) {
        return Err(proof_error("not every opening is closed"));
    }
    evolution.created.sort_by(|a, b| a.entity.cmp(&b.entity));
    Ok((EditedBody { body, evolution }, proof))
}

/// Remove only the two planar cap owners to recover the actual native
/// ruled source. Existing canonical wall validation is reapplied; arbitrary
/// mixed closed tensor bodies cannot self-declare this certificate.
fn uncapped(b: &BrepBodyV2) -> R<BrepBodyV2> {
    let cap_ids: BTreeSet<_> = b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
        .map(|f| f.id.clone())
        .collect();
    if cap_ids.len() != 2 {
        return Err(proof_error("expected precisely two planar caps"));
    }
    let mut lids = BTreeSet::new();
    for f in b.faces.iter().filter(|f| cap_ids.contains(&f.id)) {
        if !f.inner_loops.is_empty()
            || !lids.insert(
                f.outer_loop
                    .clone()
                    .ok_or_else(|| proof_error("missing cap loop"))?,
            )
        {
            return Err(proof_error(
                "expected two distinct single-profile cap loops",
            ));
        }
    }
    let cap_uses: BTreeSet<_> = b
        .loops
        .iter()
        .filter(|l| lids.contains(&l.id))
        .flat_map(|l| l.coedges.iter().cloned())
        .collect();
    let mut open = b.clone();
    open.faces.retain(|f| !cap_ids.contains(&f.id));
    open.loops.retain(|l| !lids.contains(&l.id));
    open.coedges.retain(|c| !cap_uses.contains(&c.id));
    for c in &mut open.coedges {
        if c.twin.as_ref().is_some_and(|x| cap_uses.contains(x)) {
            c.twin = None;
        }
    }
    open.shells[0].faces.retain(|f| !cap_ids.contains(f));
    open.shells[0].kind = ShellKind::Open;
    Ok(open)
}

/// Give equivalent newly minted cap names their actual persisted IDs. The
/// original native wall IDs are never rewritten. Then compare full topology
/// and exact geometry with the reconstructed result (including every pcurve,
/// directed sense, twin, domain, owner and physical vertex/edge master).
fn match_cap_ids(
    expected: &mut BrepBodyV2,
    actual: &BrepBodyV2,
    proof: &mut BezierPrismProof,
) -> R<()> {
    let mut faces = BTreeMap::new();
    let mut loops = BTreeMap::new();
    let mut uses = BTreeMap::new();
    for id in [&mut proof.bottom, &mut proof.top] {
        let ef = expected
            .faces
            .iter()
            .find(|f| f.id == *id)
            .ok_or_else(|| proof_error("missing canonical cap"))?;
        // Match via the actual owning rail set, not face names or colors.
        let el = expected
            .loops
            .iter()
            .find(|l| Some(&l.id) == ef.outer_loop.as_ref())
            .ok_or_else(|| proof_error("missing canonical loop"))?;
        let ee: BTreeMap<_, _> = el
            .coedges
            .iter()
            .map(|cid| {
                expected
                    .coedges
                    .iter()
                    .find(|c| &c.id == cid)
                    .map(|c| (c.edge.clone(), c.id.clone()))
                    .ok_or_else(|| proof_error("missing canonical pcurve"))
            })
            .collect::<R<_>>()?;
        let mut found = None;
        for af in actual
            .faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
        {
            let Some(al) = actual
                .loops
                .iter()
                .find(|l| Some(&l.id) == af.outer_loop.as_ref())
            else {
                continue;
            };
            let ae: BTreeMap<_, _> = al
                .coedges
                .iter()
                .map(|cid| {
                    actual
                        .coedges
                        .iter()
                        .find(|c| &c.id == cid)
                        .map(|c| (c.edge.clone(), c.id.clone()))
                        .ok_or_else(|| proof_error("missing actual pcurve"))
                })
                .collect::<R<_>>()?;
            if ae.keys().eq(ee.keys()) && ae.len() == al.coedges.len() {
                if found.replace((af, al, ae)).is_some() {
                    return Err(proof_error("ambiguous cap owner"));
                }
            }
        }
        let (af, al, ae) = found.ok_or_else(|| {
            proof_error("actual cap boundary masters differ from the source profile")
        })?;
        faces.insert(ef.id.clone(), af.id.clone());
        loops.insert(el.id.clone(), al.id.clone());
        for (edge, cid) in ee {
            uses.insert(cid, ae[&edge].clone());
        }
        *id = af.id.clone();
    }
    for f in &mut expected.faces {
        if let Some(id) = faces.get(&f.id) {
            f.id = id.clone();
        }
        if let Some(id) = f.outer_loop.as_mut() {
            if let Some(z) = loops.get(id) {
                *id = z.clone();
            }
        }
    }
    for l in &mut expected.loops {
        if let Some(id) = loops.get(&l.id) {
            l.id = id.clone();
        }
        for id in &mut l.coedges {
            if let Some(z) = uses.get(id) {
                *id = z.clone();
            }
        }
    }
    for c in &mut expected.coedges {
        if let Some(id) = uses.get(&c.id) {
            c.id = id.clone();
        }
        if let Some(id) = c.twin.as_mut() {
            if let Some(z) = uses.get(id) {
                *id = z.clone();
            }
        }
    }
    for f in &mut expected.shells[0].faces {
        if let Some(id) = faces.get(f) {
            *f = id.clone();
        }
    }
    Ok(())
}

pub(in crate::brep::v2) fn certified_bezier_prism(b: &BrepBodyV2, t: f64) -> R<BezierPrismProof> {
    if !bezier_prism_candidate(b) {
        return Err(proof_error("not a native closed polynomial prism"));
    }
    let mut open = uncapped(b)?;
    if validate::validate(&open, t).is_err() {
        flip_single_shell(&mut open)?;
    }
    let (mut expected, mut proof) = build_closed(&open, "__closed_bezier_prism_certificate", t)?;
    match_cap_ids(&mut expected.body, b, &mut proof)?;
    // Table order is not geometrical. Allow deterministic record assembly
    // and cyclic loop start changes, but never change directed traversal.
    fn normalized(mut b: BrepBodyV2) -> BrepBodyV2 {
        b.vertices.sort_by(|a, z| a.id.cmp(&z.id));
        b.edges.sort_by(|a, z| a.id.cmp(&z.id));
        b.coedges.sort_by(|a, z| a.id.cmp(&z.id));
        b.loops.sort_by(|a, z| a.id.cmp(&z.id));
        for l in &mut b.loops {
            if let Some(i) = (0..l.coedges.len()).min_by_key(|&i| &l.coedges[i]) {
                l.coedges.rotate_left(i);
            }
        }
        b.faces.sort_by(|a, z| a.id.cmp(&z.id));
        b.shells[0].faces.sort();
        b
    }
    if normalized(expected.body) != normalized(b.clone()) {
        return Err(proof_error("actual closed cap, shared trim or side support differs from the certified polynomial sweep"));
    }
    Ok(proof)
}

pub(super) fn cap_bezier_prism(b: &BrepBodyV2, prefix: &str, t: f64) -> R<EditedBody> {
    let (edited, _) = build_closed(b, prefix, t)?;
    validate::validate(&edited.body, t)?;
    Ok(edited)
}

#[cfg(test)]
#[path = "edit_bezier_prism_tests.rs"]
mod tests;
