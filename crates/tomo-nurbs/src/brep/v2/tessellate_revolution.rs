use super::super::measure::{casteljau_half, interval_norm, Hbox, Iv};
use super::*;

type Pair = [Iv; 2];
fn point(h: Hbox) -> Result<Pair, BrepV2Error> {
    Ok([divide(h[0], h[3])?, divide(h[1], h[3])?])
}
fn divide(a: Iv, b: Iv) -> Result<Iv, BrepV2Error> {
    a.deweight(b)
        .map_err(|_| deg("nonrepresentable revolution display interval"))
}
fn abs_hi(a: Iv) -> f64 {
    a.lo.abs().max(a.hi.abs())
}
fn mid(a: Iv) -> f64 {
    a.lo + (a.hi - a.lo) * 0.5
}
fn meridian(nodes: [Hbox; 3], tolerance: f64) -> Result<Vec<Pair>, BrepV2Error> {
    let mut rows = vec![point(nodes[0])?];
    let mut stack = vec![(nodes.to_vec(), 0)];
    while let Some((h, depth)) = stack.pop() {
        let p = [point(h[0])?, point(h[1])?, point(h[2])?];
        let w = [h[0][3], h[1][3], h[2][3]];
        let a = [0, 1].map(|k| p[2][k].minus(p[0][k]));
        let d1 = [0, 1].map(|k| {
            p[1][k]
                .minus(p[0][k])
                .times(w[1])
                .scale(2.)
                .minus(a[k].times(w[0]))
        });
        let d2 = [0, 1].map(|k| {
            p[1][k]
                .minus(p[2][k])
                .times(w[1])
                .scale(2.)
                .plus(a[k].times(w[2]))
        });
        let magnitude = |x: Pair| (abs_hi(x[0]) + abs_hi(x[1])).next_up();
        let m = Iv::exact(w[0].lo.min(w[1].lo).min(w[2].lo));
        // A - W times the endpoint chord is a cubic with controls
        // [0,D1/3,D2/3,0]; the two middle bases sum to at most 3/4.
        let e = divide(Iv::exact(magnitude(d1).max(magnitude(d2))), m.scale(4.))?.hi;
        if e.is_finite() && e <= tolerance {
            if rows.len() >= MAX_SEGMENTS {
                return Err(deg("revolution meridian exceeds display budget"));
            }
            rows.push(p[2]);
        } else {
            if depth >= 40 {
                return Err(deg("revolution meridian did not reach chord tolerance"));
            }
            let (left, right) = casteljau_half(h);
            stack.push((right, depth + 1));
            stack.push((left, depth + 1));
        }
    }
    Ok(rows)
}
fn angular(count: usize) -> Result<Vec<Pair>, BrepV2Error> {
    let i = Iv::exact;
    let mut dirs = vec![[i(1.), i(0.)], [i(0.), i(1.)]];
    // Unit bisectors give exact dyadic circle subdivisions; enclose sqrt
    // instead of depending on an implementation-specific sin/cos error.
    while dirs.len() - 1 < count / 4 {
        let mut next = Vec::with_capacity(2 * dirs.len() - 1);
        for w in dirs.windows(2) {
            let s = [w[0][0].plus(w[1][0]), w[0][1].plus(w[1][1])];
            let len = interval_norm([s[0], s[1], i(0.)]);
            next.push(w[0]);
            next.push([divide(s[0], len)?, divide(s[1], len)?]);
        }
        next.push(*dirs.last().ok_or_else(|| deg("missing circle quadrant"))?);
        dirs = next;
    }
    dirs.pop(); // The last axis belongs to the next quadrant, not both.
    let mut all = Vec::with_capacity(count);
    for quadrant in 0..4 {
        for &[x, y] in &dirs {
            let neg = |q: Iv| Iv {
                lo: -q.hi,
                hi: -q.lo,
            };
            all.push(match quadrant {
                0 => [x, y],
                1 => [neg(y), x],
                2 => [neg(x), neg(y)],
                _ => [y, neg(x)],
            });
        }
    }
    Ok(all)
}
fn packed_interval(p: [Iv; 3], tol: f64) -> Result<[f32; 3], BrepV2Error> {
    let out = p.map(|a| mid(a) as f32);
    let mut e = Iv::exact(0.);
    for j in 0..3 {
        let r = p[j].minus(Iv::exact(out[j] as f64));
        e = e.plus(Iv::exact(abs_hi(r)));
    }
    if e.hi.is_finite() && e.hi <= tol * 0.25 {
        Ok(out)
    } else {
        Err(deg("f32 display rounding exceeds chord tolerance budget"))
    }
}

pub(super) fn display(b: &BrepBodyV2, f: &Face, tol: f64) -> Result<BodyDisplay, BrepV2Error> {
    let Surface3D::RevolvedSurface {
        profile: Curve3D::NurbsCurve { curve },
        axis_origin,
        axis_direction,
    } = &f.surface
    else {
        return Err(unsupported(
            "tessellate",
            "expected a NURBS revolution meridian",
        ));
    };
    let p = &curve.control_points;
    let angle = f.domain.v.max;
    let quadrants = if angle == FRAC_PI_2 {
        1
    } else if angle == PI {
        2
    } else if angle == PI + FRAC_PI_2 {
        3
    } else if angle == TAU {
        4
    } else {
        return Err(unsupported(
            "tessellate",
            "supported revolution sweeps are 90, 180, 270 and 360 degrees",
        ));
    };
    let closed_grid = quadrants == 4;
    // A degree-one two-control meridian is exactly a line
    // (positive weights only reparameterize that line). Its two endpoint
    // rows cover the full analytic cylindrical or conical patch.
    let axial = curve.degree == 1
        && p.len() == 2
        && p[0].pos.z != p[1].pos.z;
    let quadratic = curve.degree == 2
        && p.len() == 3
        && p.windows(2).all(|c| c[0].pos.z < c[1].pos.z);
    if f.domain.v.min != 0.
        || *axis_direction != Vec3::unit_z()
        || (!axial && !quadratic)
        || p.iter()
            .any(|x| x.pos.x <= axis_origin.x || x.pos.y != axis_origin.y)
    {
        return Err(unsupported(
            "tessellate",
            "expected a straight off-axis or rising off-axis quadratic revolution",
        ));
    }
    let i = Iv::exact;
    let mut radius: f64 = 0.;
    let rows = if axial {
        let r = i(p[0].pos.x).minus(i(axis_origin.x));
        let tip = i(p[1].pos.x).minus(i(axis_origin.x));
        radius = r.hi.max(tip.hi);
        vec![[r, i(p[0].pos.z)], [tip, i(p[1].pos.z)]]
    } else {
        let max_w = p.iter().map(|q| q.weight).fold(0., f64::max);
        let mut nodes = [[i(0.); 4]; 3];
        for j in 0..3 {
            let w = divide(i(p[j].weight), i(max_w))?;
            let r = i(p[j].pos.x).minus(i(axis_origin.x));
            radius = radius.max(r.hi);
            nodes[j] = [r.times(w), i(p[j].pos.z).times(w), i(0.), w];
        }
        meridian(nodes, tol * 0.25)?
    };
    let ascending = !axial || p[0].pos.z < p[1].pos.z;
    if !closed_grid {
        let ideal = Iv {
            lo: TAU.next_down(),
            hi: TAU.next_up(),
        }
        .scale(quadrants as f64 / 4.);
        if i(radius).times(i(abs_hi(ideal.minus(i(angle))))).hi > tol * 0.125 {
            return Err(deg(
                "rounded revolution angle exceeds the partial display budget",
            ));
        }
    }
    let dr = rows
        .windows(2)
        .map(|r| abs_hi(r[1][0].minus(r[0][0])))
        .fold(0f64, f64::max);
    let mut n = 4_usize;
    let sectors = loop {
        let m = n / 4 * quadrants;
        let faces = (rows.len() - 1).saturating_mul(m).saturating_mul(2);
        if faces > MAX_TRIANGLES || n > MAX_SEGMENTS {
            return Err(deg("revolution display exceeds triangle budget"));
        }
        let d = i(TAU.next_up()).scale(1. / n as f64);
        let sag = i(radius).times(d).times(d).scale(0.125);
        let diagonal = i(dr).times(d).scale(0.25);
        if sag.hi <= tol * 0.125 && diagonal.hi <= tol * 0.125 {
            break m;
        }
        n *= 2;
    };
    let columns = sectors + usize::from(!closed_grid);
    let mut dirs = angular(n)?;
    dirs.truncate(columns);
    let flip = f.orientation == Orientation::Reversed;
    let mut mesh = display_mesh(&b.id);
    let index = |r: usize, c: usize| r * columns + if closed_grid { c % columns } else { c };
    for (r, &[radius, z]) in rows.iter().enumerate() {
        let lo = rows[r.saturating_sub(1)];
        let hi = rows[(r + 1).min(rows.len() - 1)];
        let dz = mid(hi[1]) - mid(lo[1]);
        let dr = mid(hi[0]) - mid(lo[0]);
        if !dz.is_finite() || dz == 0. || (dz > 0.) != ascending {
            return Err(deg("revolution display row collapsed"));
        }
        for (c, &[u, v]) in dirs.iter().enumerate() {
            let point = packed_interval(
                [
                    i(axis_origin.x).plus(radius.times(u)),
                    i(axis_origin.y).plus(radius.times(v)),
                    z,
                ],
                tol,
            )?;
            // Anchor each packed longitude to the positive half-plane
            // of its intended ray. The pairwise angular tests then certify
            // a single winding, not merely positive local sector order.
            let dot = i(point[0] as f64)
                .minus(i(axis_origin.x))
                .times(u)
                .plus(i(point[1] as f64).minus(i(axis_origin.y)).times(v));
            if !dot.lo.is_finite() || dot.lo <= 0. {
                return Err(deg("packed revolution longitude lost its phase"));
            }
            if !closed_grid && (c == 0 || c == sectors) {
                // These two free boundaries must remain in disjoint end
                // wedges even at 270°. Local positive angular order by
                // itself only prevents reversal, not an extra winding.
                let turn = i(point[1] as f64)
                    .minus(i(axis_origin.y))
                    .times(u)
                    .minus(i(point[0] as f64).minus(i(axis_origin.x)).times(v));
                if abs_hi(turn) >= dot.lo {
                    return Err(deg("packed partial revolution lips lost disjoint phases"));
                }
            }
            if r > 0 {
                let previous = mesh.positions[index(r - 1, c)][2];
                if point[2] == previous || (point[2] > previous) != ascending {
                    return Err(deg("f32 display collapsed revolution layers"));
                }
            }
            mesh.positions.push(point);
            let n = Vec3::new(-dz * mid(u), -dz * mid(v), dr).normalize();
            mesh.normals.push((if flip { -n } else { n }).to_f32());
        }
    }
    let radial = |q: [f32; 3]| {
        [
            i(q[0] as f64).minus(i(axis_origin.x)),
            i(q[1] as f64).minus(i(axis_origin.y)),
        ]
    };
    let cross = |a: Pair, b: Pair| a[0].times(b[1]).minus(a[1].times(b[0])).lo;
    let delta = |a: Pair, b: Pair| [a[0].minus(b[0]), a[1].minus(b[1])];
    for r in 0..rows.len() - 1 {
        for c in 0..sectors {
            let a = index(r, c) as u32;
            let b = index(r + 1, c) as u32;
            let d = index(r, c + 1) as u32;
            let e = index(r + 1, c + 1) as u32;
            let [p00, p10, p01, p11] = [a, b, d, e].map(|j| radial(mesh.positions[j as usize]));
            // At intermediate heights, both triangle sections must sweep
            // positively around the axis, even after f32 rounding. Their
            // cross products are quadratic interpolations of these terms.
            if [
                cross(p00, p01),
                cross(p10, p11),
                cross(p00, delta(p11, p10)),
                cross(delta(p00, p01), p11),
            ]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.)
            {
                return Err(deg("packed revolution angular sector folded"));
            }
            mesh.indices.extend_from_slice(&if flip {
                [a, e, b, a, d, e]
            } else {
                [a, b, e, a, e, d]
            });
        }
    }
    check_draw_triangles(&mesh)?;
    let mut edge_segment_ids = Vec::new();
    for e in &b.edges {
        let add = |mesh: &mut TriMesh,
                   ids: &mut Vec<EdgeId>,
                   a: usize,
                   b: usize|
         -> Result<(), BrepV2Error> {
            if ids.len() >= MAX_SEGMENTS || mesh.positions[a] == mesh.positions[b] {
                return Err(deg(
                    "revolution wire budget exceeded or packed segment collapsed",
                ));
            }
            mesh.edges.extend([mesh.positions[a], mesh.positions[b]]);
            ids.push(e.id.clone());
            Ok(())
        };
        match &e.curve {
            Curve3D::NurbsCurve { curve: seam } => {
                let (column, forward) = if closed_grid {
                    (0, true)
                } else {
                    b.coedges
                        .iter()
                        .find_map(|use_| {
                            if use_.edge != e.id {
                                return None;
                            }
                            match use_.pcurve {
                                PCurve2D::Line { start, end, .. } if start[1] == end[1] => {
                                    let column = if start[1] == 0. {
                                        0
                                    } else if start[1] == angle {
                                        sectors
                                    } else {
                                        return None;
                                    };
                                    Some((
                                        column,
                                        (start[0] < end[0])
                                            == (use_.orientation == Orientation::Forward),
                                    ))
                                }
                                _ => None,
                            }
                        })
                        .ok_or_else(|| {
                            deg("partial revolution meridian has no associated chart boundary")
                        })?
                };
                if !forward {
                    return Err(deg(
                        "partial revolution edge parameters oppose its displayed meridian",
                    ));
                }
                if e.domain != f.domain.u || (column == 0 && seam != curve) {
                    return Err(deg("revolution seam is not the exact displayed meridian"));
                }
                if column != 0 {
                    if seam.degree != curve.degree
                        || seam.knots != curve.knots
                        || seam.closed != curve.closed
                        || seam.control_points.len() != curve.control_points.len()
                    {
                        return Err(deg("partial end meridian basis differs from the generator"));
                    }
                    let [u, v] = dirs[column];
                    for (p, z) in curve.control_points.iter().zip(&seam.control_points) {
                        let r = i(p.pos.x).minus(i(axis_origin.x));
                        let x = i(axis_origin.x).plus(r.times(u)).minus(i(z.pos.x));
                        let y = i(axis_origin.y).plus(r.times(v)).minus(i(z.pos.y));
                        let height = i(p.pos.z).minus(i(z.pos.z));
                        let e = i(abs_hi(x)).plus(i(abs_hi(y))).plus(i(abs_hi(height)));
                        if p.weight != z.weight || !e.hi.is_finite() || e.hi > tol * 0.125 {
                            return Err(deg(
                                "partial end meridian differs from its cardinal display limit",
                            ));
                        }
                    }
                }
                for r in 0..rows.len() - 1 {
                    add(
                        &mut mesh,
                        &mut edge_segment_ids,
                        index(r, column),
                        index(r + 1, column),
                    )?;
                }
            }
            _ => {
                let (frame, radius) = match &e.curve {
                    Curve3D::Circle { frame, radius } if closed_grid => (frame, *radius),
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    } if !closed_grid && angles == &e.domain => (frame, *radius),
                    _ => return Err(deg("foreign revolution display edge")),
                };
                let row = b
                    .coedges
                    .iter()
                    .find_map(|c| {
                        if c.edge != e.id {
                            return None;
                        }
                        match c.pcurve {
                            PCurve2D::Line { start, end, .. } if start[0] == end[0] => {
                                if start[0] == f.domain.u.min {
                                    Some(0)
                                } else if start[0] == f.domain.u.max {
                                    Some(rows.len() - 1)
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        }
                    })
                    .ok_or_else(|| deg("revolution rim has no certified row"))?;
                let p = if row == 0 {
                    curve.start_point()
                } else {
                    curve.end_point()
                };
                let center = Vec3::new(axis_origin.x, axis_origin.y, p.z);
                if frame.origin != center
                    || frame.normal != Vec3::unit_z()
                    || frame.x_axis != Vec3::unit_x()
                    || frame.y_axis != Vec3::unit_y()
                    || e.domain.min != 0.
                    || e.domain.max != angle
                    || radius != p.x - axis_origin.x
                {
                    return Err(deg("revolution rim is not the exact displayed orbit"));
                }
                for c in 0..sectors {
                    add(
                        &mut mesh,
                        &mut edge_segment_ids,
                        index(row, c),
                        index(row, c + 1),
                    )?;
                }
            }
        }
    }
    let triangle_face_ids = vec![f.id.clone(); mesh.triangle_count()];
    Ok(BodyDisplay {
        placement: b.placement,
        mesh,
        triangle_face_ids,
        edge_segment_ids,
    })
}

#[cfg(test)]
#[path = "tessellate_revolution_tests.rs"]
mod tests;
