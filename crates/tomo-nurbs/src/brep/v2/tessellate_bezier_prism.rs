//! Display-only evaluation of a certified closed Bezier translated prism.
//! Cap, side and wire samples share the same actual master station lattice.
//! This module does not author, fit, replace, or otherwise mutate a B-Rep.
use super::*;
use crate::{
    brep::v2::edit::{BezierPrismProof, BezierPrismSpan},
    NurbsCurve,
};
use std::collections::BTreeMap;

type R<T> = Result<T, BrepV2Error>;

#[derive(Clone, Copy)]
struct Station {
    u: f64,
    a: Vec3,
    b: Vec3,
}

fn rail(edge: &Edge) -> R<&NurbsCurve> {
    let Curve3D::NurbsCurve { curve } = &edge.curve else {
        return Err(deg("Bezier cap rail is not an owned NURBS master"));
    };
    let (a, b) = curve.domain();
    if edge.domain != (ParameterRange { min: a, max: b })
        || curve.degree == 0
        || curve.degree > 32
        || curve.control_points.len() != curve.degree + 1
        || curve.control_points.iter().any(|c| !c.weight.is_finite() || c.weight <= 0.)
        || curve.knots.len() != 2 * (curve.degree + 1)
        || !curve.knots[..=curve.degree].iter().all(|u| *u == a)
        || !curve.knots[curve.degree + 1..].iter().all(|u| *u == b)
    {
        return Err(deg("Bezier cap rail lacks its full single-span master"));
    }
    Ok(curve)
}

/// Split an actual polynomial Bézier control polygon at its midpoint.
/// Each accepted subspan's difference from the parameter-linear chord is
/// itself a Bézier with control points Pi - lerp(P0,Pn,i/n). The convex
/// hull bounds every parameter, not just the sampled midpoint. Apply the
/// same subdivision to both exact rail masters, not separately fitted lines.
fn split(p: &[Vec3]) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut row = p.to_vec();
    let n = row.len();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    left.push(row[0]);
    right.push(row[n - 1]);
    while row.len() > 1 {
        for i in 0..row.len() - 1 {
            row[i] = row[i] + (row[i + 1] - row[i]) * 0.5;
        }
        row.pop();
        left.push(row[0]);
        right.push(row[row.len() - 1]);
    }
    right.reverse();
    (left, right)
}

fn flat(p: &[Vec3], tol: f64) -> bool {
    let a = p[0];
    let z = p[p.len() - 1];
    let last = (p.len() - 1) as f64;
    a.distance(z) > 0.
        && p.iter()
            .enumerate()
            .all(|(i, &q)| q.distance(a + (z - a) * (i as f64 / last)) <= tol)
}

/// Bound the tensor/chord-strip deviation using both actual rail polygons.
/// The true surface is affine in the sweep parameter. The bilinear chord
/// strip differs from either of its triangles by at most a quarter of the
/// twist vector, so include an explicit twist budget. Positive derivative
/// projections also certify that the strip normals cannot turn backwards
/// through an accepted interval.
fn strip_ok(a: &[Vec3], b: &[Vec3], delta: Vec3, tol: f64) -> bool {
    let a0 = a[0];
    let a1 = a[a.len() - 1];
    let b0 = b[0];
    let b1 = b[b.len() - 1];
    if !flat(a, tol * 0.25) || !flat(b, tol * 0.25) || ((b1 - b0) - (a1 - a0)).length() > tol * 0.5
    {
        return false;
    }
    let axis = (a1 - a0).cross(delta);
    axis.length() > 0.
        && [a, b].iter().all(|p| {
            p.windows(2)
                .all(|w| (w[1] - w[0]).cross(delta).dot(axis) > 0.)
        })
}

// A positive homogeneous midpoint, kept in dehomogenized position/weight
// form to avoid multiplying large absolute positions by native weights.
fn split_weighted(p: &[Vec3], weights: &[f64]) -> (Vec<Vec3>, Vec<Vec3>, Vec<f64>, Vec<f64>) {
    let mut row = p.to_vec();
    let mut w = weights.to_vec();
    let (mut left, mut right) = (vec![row[0]], vec![row[row.len()-1]]);
    let (mut lw, mut rw) = (vec![w[0]], vec![w[w.len()-1]]);
    while row.len() > 1 {
        for i in 0..row.len()-1 {
            let a = w[i] * 0.5;
            let b = w[i+1] * 0.5;
            w[i] = a+b;
            row[i] = row[i] + (row[i+1]-row[i]) * (b/w[i]);
        }
        row.pop(); w.pop();
        left.push(row[0]); right.push(row[row.len()-1]);
        lw.push(w[0]); rw.push(w[w.len()-1]);
    }
    right.reverse(); rw.reverse();
    (left,right,lw,rw)
}

fn rational_strip_ok(a: &[Vec3], b: &[Vec3], delta: Vec3, tol: f64) -> bool {
    let chord = a[a.len()-1]-a[0];
    let axis = chord.cross(delta);
    let aligned = |p: &[Vec3]| {
        let c = p[p.len()-1]-p[0];
        let n = c.length();
        if !(n.is_finite() && n>0.) { return false; }
        let unit = c*(1./n);
        p.iter().all(|q|{
            let v = *q-p[0];
            let nearest = unit*v.dot(unit).clamp(0.,n);
            (v-nearest).length()<=tol*0.25
        }) && p.windows(2).all(|w|(w[1]-w[0]).cross(delta).dot(axis)>0.)
    };
    // The rational curve stays inside the convex hull of its positive poles.
    // Monotone chord projection visits the whole chord, and the certified
    // identical weights on translated rails preserve the common station.
    ((b[b.len()-1]-b[0])-chord).length()<=tol*0.5 && aligned(a) && aligned(b)
}

fn endpoint(body: &BrepBodyV2, e: &Edge, end: bool, master: Vec3, tol: f64) -> R<Vec3> {
    let id = if end { &e.end } else { &e.start };
    let v = body
        .vertices
        .iter()
        .find(|v| &v.id == id)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Vertex(id.clone())))?;
    // Display only: every incident face and every authoritative wire gets
    // the same owned endpoint, not independently rounded near-equal poles.
    if v.position.distance(master) > tol * 0.125 {
        return Err(deg("owned endpoint exceeds rail display budget"));
    }
    Ok(v.position)
}

fn paired(
    body: &BrepBodyV2,
    span: &BezierPrismSpan,
    lower: &Edge,
    upper: &Edge,
    delta: Vec3,
    tol: f64,
) -> R<Vec<Station>> {
    let a = rail(lower)?;
    let b = rail(upper)?;
    if a != &span.lower || a.degree != b.degree || a.knots != b.knots ||
        a.control_points.iter().zip(&b.control_points).any(|(x,y)|x.weight!=y.weight) {
        return Err(deg("certified paired rail parameterizations changed"));
    }
    let lo = a.domain().0;
    let hi = a.domain().1;
    let aa = a.control_points.iter().map(|c| c.pos).collect::<Vec<_>>();
    let bb = b.control_points.iter().map(|c| c.pos).collect::<Vec<_>>();
    let scale = aa
        .iter()
        .chain(&bb)
        .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
        .fold(0., f64::max);
    if scale * (256. * f64::EPSILON * (a.degree + 1) as f64) > tol * 0.125 {
        return Err(deg("polynomial rail scale exceeds subdivision precision"));
    }
    let mut out = vec![Station {
        u: lo,
        a: endpoint(body, lower, false, aa[0], tol)?,
        b: endpoint(body, upper, false, bb[0], tol)?,
    }];
    let weighted = a.control_points.iter().any(|p|p.weight!=1.);
    let w = if weighted {
        let max = a.control_points.iter().map(|p|p.weight).fold(0.,f64::max);
        a.control_points.iter().map(|p|p.weight/max).collect()
    }else{Vec::new()};
    let mut stack = vec![(lo, hi, aa, bb, w, 0)];
    while let Some((u, v, p, q, w, depth)) = stack.pop() {
        if if weighted {rational_strip_ok(&p,&q,delta,tol)}else{strip_ok(&p,&q,delta,tol)} {
            let mut pa = p[p.len() - 1];
            let mut pb = q[q.len() - 1];
            // Independent evaluation bounds arithmetic of the subdivision
            // and authenticates the parameter on both original masters.
            if pa.distance(a.evaluate(v)) > tol * 0.125 || pb.distance(b.evaluate(v)) > tol * 0.125
            {
                return Err(deg(
                    "polynomial station cannot be evaluated in its original rail chart",
                ));
            }
            if v == hi {
                pa = endpoint(body, lower, true, pa, tol)?;
                pb = endpoint(body, upper, true, pb, tol)?;
            }
            packed(pa, tol)?;
            packed(pb, tol)?;
            out.push(Station { u: v, a: pa, b: pb });
            if out.len() > MAX_SEGMENTS {
                return Err(deg("polynomial display exceeds segment budget"));
            }
        } else {
            let m = u + (v - u) * 0.5;
            if depth >= 54 || m <= u || m >= v {
                return Err(deg("paired polynomial chord subdivision did not converge"));
            }
            let (pl,pr,ql,qr,lw,rw) = if weighted {
                let (pl,pr,lw,rw) = split_weighted(&p,&w);
                let (ql,qr,_,_) = split_weighted(&q,&w);
                (pl,pr,ql,qr,lw,rw)
            } else {
                let (pl,pr) = split(&p);
                let (ql,qr) = split(&q);
                (pl,pr,ql,qr,Vec::new(),Vec::new())
            };
            stack.push((m, v, pr, qr, rw, depth + 1));
            stack.push((u, m, pl, ql, lw, depth + 1));
        }
    }
    Ok(out)
}

fn normal(tangent: Vec3, delta: Vec3, forward: bool) -> R<Vec3> {
    let n = tangent.cross(delta) * (if forward { 1. } else { -1. });
    let l = n.length();
    if !l.is_finite() || l <= 0. {
        return Err(deg("polynomial skin has no regular display normal"));
    }
    Ok(n * (1. / l))
}

fn triangle(
    mesh: &mut TriMesh,
    ids: &mut Vec<FaceId>,
    points: [Vec3; 3],
    normals: [Vec3; 3],
    face: &FaceId,
    tol: f64,
) -> R<()> {
    if ids.len() >= MAX_TRIANGLES {
        return Err(deg("polynomial prism triangle budget exceeded"));
    }
    let base = mesh.positions.len() as u32;
    for (p, n) in points.into_iter().zip(normals) {
        mesh.positions.push(packed(p, tol)?);
        mesh.normals.push(n.to_f32());
    }
    mesh.indices.extend([base, base + 1, base + 2]);
    ids.push(face.clone());
    Ok(())
}

/// The proof's center is an actual interior star center. After display
/// packing every radial wedge must still have positive orientation, and
/// their directed ring must make exactly one turn. Together these prove
/// the fan tiles one non-self-intersecting region with no missing sector.
fn packed_star(frame: Plane, center: Vec3, ring: &[Vec3], tol: f64) -> R<()> {
    if ring.len() < 3 {
        return Err(deg("polynomial cap has too few display boundary stations"));
    }
    let center = Vec3::from_f32(packed(center, tol)?);
    let xy = |p: Vec3| -> R<[f64; 2]> {
        let q = Vec3::from_f32(packed(p, tol)?) - center;
        Ok([q.dot(frame.x_axis), q.dot(frame.y_axis)])
    };
    let mut winding = 0;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let [x, y] = xy(a)?;
        let [z, w] = xy(b)?;
        let cross = x * w - y * z;
        if !cross.is_finite() || cross <= 0. {
            return Err(deg("display packing collapsed a planar radial wedge"));
        }
        if y <= 0. && w > 0. {
            winding += 1;
        }
    }
    if winding != 1 {
        return Err(deg("display radial ring does not make one positive turn"));
    }
    Ok(())
}

pub(super) fn display(body: &BrepBodyV2, tol: f64, proof: BezierPrismProof) -> R<BodyDisplay> {
    let mut mesh = display_mesh(&body.id);
    let mut ids = Vec::new();
    let mut wires = BTreeMap::<EdgeId, Vec<Vec3>>::new();
    let mut bottom = Vec::new();
    let mut top = Vec::new();
    for span in &proof.spans {
        let lower = body
            .edges
            .iter()
            .find(|e| e.id == span.lower_edge)
            .ok_or_else(|| deg("missing lower native rail"))?;
        let upper = body
            .edges
            .iter()
            .find(|e| e.id == span.upper_edge)
            .ok_or_else(|| deg("missing upper native rail"))?;
        let mut sample = paired(body, span, lower, upper, proof.delta, tol)?;
        let count = bottom.len() + sample.len() - 1;
        if count > MAX_TRIANGLES / 4 || count > (MAX_SEGMENTS - proof.spans.len()) / 2 {
            return Err(deg("combined polynomial prism display budget exceeded"));
        }
        let normals_a = sample
            .iter()
            .map(|s| normal(span.lower.derivative(s.u), s.b - s.a, span.forward))
            .collect::<R<Vec<_>>>()?;
        let upper_master = rail(upper)?;
        let normals_b = sample
            .iter()
            .map(|s| normal(upper_master.derivative(s.u), s.b - s.a, span.forward))
            .collect::<R<Vec<_>>>()?;
        // Increasing native master order is authoritative for wire IDs,
        // independent of the cap orientation or reversed profile traversal.
        if wires
            .insert(lower.id.clone(), sample.iter().map(|s| s.a).collect())
            .is_some()
            || wires
                .insert(upper.id.clone(), sample.iter().map(|s| s.b).collect())
                .is_some()
        {
            return Err(deg("duplicate display rail ownership"));
        }
        let mut normals_a = normals_a;
        let mut normals_b = normals_b;
        if !span.forward {
            sample.reverse();
            normals_a.reverse();
            normals_b.reverse();
        }
        for (i, s) in sample.windows(2).enumerate() {
            let (a, b, c, d) = (s[0].a, s[1].a, s[1].b, s[0].b);
            triangle(
                &mut mesh,
                &mut ids,
                [a, b, c],
                [normals_a[i], normals_a[i + 1], normals_b[i + 1]],
                &span.wall,
                tol,
            )?;
            triangle(
                &mut mesh,
                &mut ids,
                [a, c, d],
                [normals_a[i], normals_b[i + 1], normals_b[i]],
                &span.wall,
                tol,
            )?;
        }
        // Each span endpoint is exactly the shared native vertex. The next
        // span owns that corner once in the directed cap fan.
        for s in sample.iter().take(sample.len() - 1) {
            bottom.push(s.a);
            top.push(s.b);
        }
    }
    let frame = proof.frame;
    let center_a = frame.origin;
    let center_b = center_a + proof.delta;
    packed_star(frame, center_a, &bottom, tol)?;
    packed_star(frame, center_b, &top, tol)?;
    for i in 0..bottom.len() {
        let j = (i + 1) % bottom.len();
        triangle(
            &mut mesh,
            &mut ids,
            [center_a, bottom[j], bottom[i]],
            [-frame.normal; 3],
            &proof.bottom,
            tol,
        )?;
        triangle(
            &mut mesh,
            &mut ids,
            [center_b, top[i], top[j]],
            [frame.normal; 3],
            &proof.top,
            tol,
        )?;
    }
    let mut edge_segment_ids = Vec::new();
    for e in &body.edges {
        let positions = if let Some(p) = wires.remove(&e.id) {
            p
        } else {
            // Certified remaining masters are the straight authored rulings.
            if !matches!(e.curve, Curve3D::Line { .. }) {
                return Err(deg("missing polynomial skin wire sampling"));
            }
            let p = tessellate_edge(e, tol)?;
            let [a, b] = p.as_slice() else {
                return Err(deg("expected one complete ruling segment"));
            };
            vec![
                endpoint(body, e, false, *a, tol)?,
                endpoint(body, e, true, *b, tol)?,
            ]
        };
        for p in positions.windows(2) {
            let a = packed(p[0], tol)?;
            let b = packed(p[1], tol)?;
            if a == b {
                return Err(deg("display packing collapsed a native rail segment"));
            }
            if edge_segment_ids.len() >= MAX_SEGMENTS {
                return Err(deg("polynomial display wire budget exceeded"));
            }
            mesh.edges.extend([a, b]);
            edge_segment_ids.push(e.id.clone());
        }
    }
    if !wires.is_empty() {
        return Err(deg("unconsumed polynomial wire ownership"));
    }
    check_draw_triangles(&mesh)?;
    Ok(BodyDisplay {
        placement: body.placement,
        mesh,
        triangle_face_ids: ids,
        edge_segment_ids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;
    use std::collections::BTreeSet;
    const T: f64 = 0.002;

    fn cubic(delta: Vec3, reverse: bool) -> BrepBodyV2 {
        let mut cp = [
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
        if reverse {
            cp.reverse();
        }
        let c = NurbsCurve::new(
            3,
            vec![
                0., 0., 0., 0., 1., 1., 1., 2., 2., 2., 3., 3., 3., 4., 4., 4., 4.,
            ],
            cp.iter()
                .map(|p| ControlPoint::new(Vec3::new(p[0] + 0.15, p[1] + 0.23, 0.), 1.))
                .collect(),
            true,
        )
        .unwrap();
        let open = crate::brep::v2::sweep_extrude::sweep_curve_wall(
            BodyId("cubic-wall".into()),
            &c,
            delta,
            1e-9,
        )
        .unwrap();
        // The previous uncapped ruled tensor display remains its normal path.
        let open_display = super::super::tessellate(&open, T).unwrap();
        assert!(!open_display.mesh.indices.is_empty());
        crate::brep::v2::edit::cap_all_planar_openings(&open, "native-cubic-cap", 1e-9)
            .unwrap()
            .body
    }

    type P = [u32; 3];
    fn point(p: [f32; 3]) -> P {
        p.map(|x| if x == 0. { 0 } else { x.to_bits() })
    }
    fn key(a: P, b: P) -> ((P, P), i32) {
        if a < b {
            ((a, b), 1)
        } else {
            ((b, a), -1)
        }
    }

    #[test]
    fn cubic_caps_and_side_walls_share_every_drawn_authoritative_wire_segment() {
        for (delta, reverse) in [
            (Vec3::new(0., 0., 2.), false),
            (Vec3::new(0.3, 0.7, 2.), true),
        ] {
            let body = cubic(delta, reverse);
            let before = serde_json::to_vec(&body).unwrap();
            let view = super::super::tessellate(&body, T).unwrap();
            assert_eq!(before, serde_json::to_vec(&body).unwrap());
            assert_eq!(view.placement, body.placement);
            assert_eq!(
                view.triangle_face_ids
                    .iter()
                    .cloned()
                    .collect::<BTreeSet<_>>(),
                body.faces.iter().map(|f| f.id.clone()).collect()
            );
            assert_eq!(
                view.edge_segment_ids
                    .iter()
                    .cloned()
                    .collect::<BTreeSet<_>>(),
                body.edges.iter().map(|e| e.id.clone()).collect()
            );
            // Actual packed positions, not mesh indices: both cap fans and
            // every skin strip share endpoints exactly. A hidden gap or T
            // junction cannot pass this manifold drawing proof.
            let mut incidence = BTreeMap::<(P, P), Vec<(i32, FaceId)>>::new();
            for (tri, face) in view
                .mesh
                .indices
                .chunks_exact(3)
                .zip(&view.triangle_face_ids)
            {
                let [a, b, c] =
                    [tri[0], tri[1], tri[2]].map(|i| point(view.mesh.positions[i as usize]));
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    assert_ne!(p, q);
                    let (k, s) = key(p, q);
                    incidence.entry(k).or_default().push((s, face.clone()));
                }
            }
            for owners in incidence.values() {
                assert_eq!(owners.len(), 2);
                assert_eq!(owners[0].0 + owners[1].0, 0);
            }
            for (seg, id) in view.mesh.edges.chunks_exact(2).zip(&view.edge_segment_ids) {
                let (k, _) = key(point(seg[0]), point(seg[1]));
                let owners = &incidence[&k];
                assert_ne!(owners[0].1, owners[1].1, "{id:?}");
                let native_faces = body
                    .faces
                    .iter()
                    .filter(|f| {
                        f.outer_loop
                            .iter()
                            .chain(&f.inner_loops)
                            .filter_map(|lid| body.loops.iter().find(|l| &l.id == lid))
                            .any(|l| {
                                l.coedges
                                    .iter()
                                    .filter_map(|c| body.coedges.iter().find(|q| &q.id == c))
                                    .any(|q| &q.edge == id)
                            })
                    })
                    .map(|f| f.id.clone())
                    .collect::<BTreeSet<_>>();
                assert_eq!(
                    owners
                        .iter()
                        .map(|(_, f)| f.clone())
                        .collect::<BTreeSet<_>>(),
                    native_faces
                );
            }
            assert!((crate::brep::v2::measure::measure(&body).unwrap().volume - 15.9).abs() < 1e-7);
        }
    }
}
