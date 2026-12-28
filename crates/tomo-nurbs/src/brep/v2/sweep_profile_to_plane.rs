//! Straight-edged planar region swept along parallel rays to a second plane.
//! This authors shared vertices once. It is an engineering-tolerance planar
//! construction, not an exact binary64 intersection edit of existing topology.
use super::*;
use std::collections::BTreeMap;

pub fn create_extrude_profile_to_plane(
    id: BodyId,
    profile: &PlanarProfile,
    direction: Vec3,
    target_points: [Vec3; 3],
    tol: f64,
) -> R<BrepBodyV2> {
    let rings = prepare(profile, tol)?;
    let dir_len = direction.length();
    let [a, c, d] = target_points;
    let ab = c - a;
    let ac = d - a;
    let raw = ab.cross(ac);
    let nl = raw.length();
    if !finite(direction)
        || !dir_len.is_finite()
        || dir_len <= tol
        || !target_points.into_iter().all(finite)
        || !nl.is_finite()
        || nl <= tol * (ab.length() + ac.length())
    {
        return Err(invalid("invalid extrusion direction or target plane datum"));
    }
    let source_dot = direction.dot(profile.frame.normal);
    let den = raw.dot(direction);
    if source_dot.abs() <= tol * dir_len || den.abs() <= tol * nl * dir_len {
        return Err(unstable(
            "extrusion direction is tangent to a section plane",
        ));
    }
    let positive = source_dot > 0.;
    let n = if den > 0. {
        raw * (1.0 / nl)
    } else {
        -raw * (1.0 / nl)
    };
    let u = ab.normalize();
    let top_frame = Plane {
        origin: a,
        x_axis: u,
        y_axis: n.cross(u),
        normal: n,
    };
    RigidPlacement::try_from(top_frame)?;
    let mut base_frame = profile.frame;
    if positive {
        base_frame.normal = -base_frame.normal;
        base_frame.y_axis = -base_frame.y_axis;
    }
    let mut b = Builder::new(id, true)?;
    let mut edge_map = BTreeMap::<(usize, usize), EdgeId>::new();
    let mut sections = Vec::<(Vec<usize>, Vec<usize>)>::new();
    let mut points = Vec::<Vec3>::new();
    for ring in &rings {
        if ring.len() < 3
            || ring
                .iter()
                .any(|s| !matches!(s, ProfileSegment::Line { .. }))
        {
            return Err(invalid("profile-to-plane requires straight line rings"));
        }
        let count = ring.len();
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        for (i, s) in ring.iter().enumerate() {
            // Do not silently close an almost-closed input with a moved vertex.
            let ProfileSegment::Line { start, end } = *s else {
                unreachable!()
            };
            let ProfileSegment::Line { start: next, .. } = ring[(i + 1) % count] else {
                unreachable!()
            };
            if end != next {
                return Err(invalid(
                    "profile-to-plane requires shared source ring endpoints",
                ));
            }
            let uv = start;
            let p = profile.frame.point_at(uv[0], uv[1]);
            let t = raw.dot(a - p) / den;
            let q = p + direction * t;
            if !finite(p)
                || !finite(q)
                || !t.is_finite()
                || t * dir_len <= tol
                || maxabs(p).max(maxabs(q)) * 128. * f64::EPSILON >= tol
                || (q - a).dot(n).abs() > tol
            {
                return Err(unstable(
                    "profile ray must reach target in forward direction at model tolerance",
                ));
            }
            lower.push(points.len());
            points.push(p);
            upper.push(points.len());
            points.push(q);
        }
        sections.push((lower, upper));
    }
    b.body.vertices = points
        .iter()
        .enumerate()
        .map(|(i, p)| Vertex {
            id: VertexId(format!("v{i}")),
            position: *p,
        })
        .collect();
    // Author one master edge for each pair of vertex indices. All trims use
    // exactly those shared endpoints, never separately rounded side corners.
    let mut add_face = |id: FaceId, frame: Plane, loops: Vec<Vec<usize>>| -> R<()> {
        RigidPlacement::try_from(frame)?;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut uses = Vec::new();
        for indices in loops {
            let mut ring = Vec::new();
            let uv = |i: usize| -> R<Uv> {
                let p = points[i] - frame.origin;
                let q = [p.dot(frame.x_axis), p.dot(frame.y_axis)];
                if (frame.point_at(q[0], q[1]) - points[i]).length() > tol {
                    return Err(unstable(
                        "planar section chart differs from shared endpoint",
                    ));
                }
                Ok(q)
            };
            for (&i, &j) in indices.iter().zip(indices.iter().cycle().skip(1)) {
                let key = (i.min(j), i.max(j));
                let edge = edge_map
                    .entry(key)
                    .or_insert_with(|| {
                        let eid = EdgeId(format!("e{}:{}", key.0, key.1));
                        b.body.edges.push(Edge {
                            id: eid.clone(),
                            start: b.body.vertices[key.0].id.clone(),
                            end: b.body.vertices[key.1].id.clone(),
                            curve: Curve3D::Line {
                                start: points[key.0],
                                end: points[key.1],
                            },
                            domain: range(0., 1.),
                        });
                        eid
                    })
                    .clone();
                let p = uv(i)?;
                let q = uv(j)?;
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]).min(q[k]);
                    hi[k] = hi[k].max(p[k]).max(q[k]);
                }
                ring.push((
                    edge,
                    i < j,
                    PCurve2D::Line {
                        start: p,
                        end: q,
                        domain: range(0., 1.),
                    },
                ));
            }
            uses.push(ring);
        }
        b.face(
            id,
            Surface3D::Plane { frame },
            SurfaceDomain {
                u: range(lo[0], hi[0]),
                v: range(lo[1], hi[1]),
            },
            true,
            uses,
        );
        Ok(())
    };
    let ordered = |r: &[usize], reverse: bool| {
        let mut r = r.to_vec();
        if reverse {
            r.reverse();
        }
        r
    };
    add_face(
        FaceId("base".into()),
        base_frame,
        sections.iter().map(|(l, _)| ordered(l, positive)).collect(),
    )?;
    add_face(
        FaceId("top".into()),
        top_frame,
        sections
            .iter()
            .map(|(_, u)| ordered(u, !positive))
            .collect(),
    )?;
    for (k, (l, u)) in sections.iter().enumerate() {
        for i in 0..l.len() {
            let j = (i + 1) % l.len();
            let face = ordered(&[l[i], l[j], u[j], u[i]], !positive);
            let origin = points[face[0]];
            let e = points[face[1]] - origin;
            let v = points[face[2]] - origin;
            let x = e.normalize();
            let n = e.cross(v).normalize();
            let frame = Plane {
                origin,
                x_axis: x,
                y_axis: n.cross(x),
                normal: n,
            };
            add_face(FaceId(format!("side:{k}:{i}")), frame, vec![face])?;
        }
    }
    let body = b.finish(true)?;
    super::super::validate::validate(&body, tol)?;
    Ok(body)
}
