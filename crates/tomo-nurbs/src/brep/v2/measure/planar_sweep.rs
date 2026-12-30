//! Planar and swept-solid analytic integrals.
use super::*;

pub(super) fn axial(
    b: &BrepBodyV2,
    fr: Plane,
    r: f64,
    v0: f64,
    v1: f64,
    cone: bool,
) -> Result<MassProperties, BrepV2Error> {
    let h = v1 - v0;
    let disk = PI * r * r;
    let p = b.placement.world_vector(fr.origin + fr.normal * v0)?;
    let q = b.placement.world_vector(fr.origin + fr.normal * v1)?;
    let x = b.placement.world_vector(fr.x_axis)?;
    let y = b.placement.world_vector(fr.y_axis)?;
    let e = Vec3::new(r * x.x.hypot(y.x), r * x.y.hypot(y.y), r * x.z.hypot(y.z));
    let mut bb = BoundingBox::empty();
    let mut circle = |p: Vec3, e: Vec3| {
        bb.expand(p + e);
        bb.expand(p - e)
    };
    circle(p, if cone { Vec3::zero() } else { e });
    circle(q, e);
    let a = if cone {
        disk + PI * r * r.hypot(h)
    } else {
        2. * disk + TAU * r * h
    };
    let v = if cone { disk * (h / 3.) } else { disk * h };
    let center = b
        .placement
        .world_vector(fr.origin + fr.normal * (v0 + h * if cone { 0.75 } else { 0.5 }))?;
    checked(a, v, center, bb.min, bb.max)
}

// Native validation deliberately permits tolerance-level UV slack. The
// exact multi-shell integral must not use this as an interchange/measurement
// certificate: prove each directed linear ring closes in its actual chart,
// and that its affine endpoints bound the entire recorded surface domain.
pub(super) fn certify_tight_linear_uv(b: &BrepBodyV2, f: &Face) -> Result<(), BrepV2Error> {
    let rings = trims(b, f)?;
    let invalid = || {
        unsupported(
            "measure",
            "nested shell requires exactly bounded closed linear face charts",
        )
    };
    if rings.is_empty() {
        return Err(invalid());
    }
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for ring in rings {
        if ring.is_empty() {
            return Err(invalid());
        }
        for (&c, &next) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (
                PCurve2D::Line { start, end, .. },
                PCurve2D::Line {
                    start: next_start, ..
                },
            ) = (c, next)
            else {
                return Err(invalid());
            };
            if end != next_start {
                return Err(invalid());
            }
            for p in [start, end] {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    if lo != [f.domain.u.min, f.domain.v.min] || hi != [f.domain.u.max, f.domain.v.max] {
        return Err(invalid());
    }
    Ok(())
}

/// Read a face's directed UV polygons *after* the validator checks ownership,
/// traversal and edge/face coincidence. Never infer topology from proximity.
pub(in super::super) fn uv_rings<'a>(b: &'a BrepBodyV2, f: &Face) -> Result<Vec<Vec<[f64; 2]>>, BrepV2Error> {
    let loops: std::collections::HashMap<_, _> = b.loops.iter().map(|v| (&v.id, v)).collect();
    let coedges: std::collections::HashMap<_, _> = b.coedges.iter().map(|v| (&v.id, v)).collect();
    f.outer_loop
        .iter()
        .chain(&f.inner_loops)
        .map(|id| {
            let l = loops
                .get(id)
                .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Loop(id.clone())))?;
            l.coedges
                .iter()
                .map(|id| {
                    let c = coedges.get(id).ok_or_else(|| {
                        BrepV2Error::MissingReference(TopologyId::Coedge(id.clone()))
                    })?;
                    if let PCurve2D::Line { start, .. } = c.pcurve {
                        Ok(start)
                    } else {
                        Err(unsupported("planar boundary", "nonlinear trim"))
                    }
                })
                .collect()
        })
        .collect()
}

pub(super) fn planar(b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
    planar_shell_properties(b, false)
}

pub(super) fn planar_shell_properties(
    b: &BrepBodyV2,
    lift_anchor: bool,
) -> Result<MassProperties, BrepV2Error> {
    // Divergence theorem: V=Σ(d A)/3; Q=Σ(d A Cface)/4 where d is
    // signed plane offset from a nearby reference. The planar boundary
    // area/first moments are exact Green integrals, including signed holes.
    let reference = b
        .vertices
        .first()
        .ok_or_else(|| unsupported("measure", "missing closed planar boundary"))?
        .position;
    let mut area = 0.;
    let mut v3 = 0.;
    let mut q4 = Vec3::zero();
    let mut bb = BoundingBox::empty();
    for v in &b.vertices {
        bb.expand(b.placement.world_vector(v.position)?)
    }
    for f in &b.faces {
        let (a, v, q) = planar_integrals_relative(b, f, reference, lift_anchor)?;
        area += a;
        v3 += v;
        q4 = q4 + q;
    }
    let v = v3 / 3.;
    let c = b.placement.world_vector(reference + q4 * (0.25 / v))?;
    checked(area, v, c, bb.min, bb.max)
}

pub(in super::super) fn trims<'a>(
    b: &'a BrepBodyV2,
    f: &Face,
) -> Result<Vec<Vec<&'a PCurve2D>>, BrepV2Error> {
    let ls: std::collections::HashMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let cs: std::collections::HashMap<_, _> =
        b.coedges.iter().map(|c| (&c.id, &c.pcurve)).collect();
    f.outer_loop
        .iter()
        .chain(&f.inner_loops)
        .map(|lid| {
            let l = ls
                .get(lid)
                .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Loop(lid.clone())))?;
            l.coedges
                .iter()
                .map(|cid| {
                    cs.get(cid).copied().ok_or_else(|| {
                        BrepV2Error::MissingReference(TopologyId::Coedge(cid.clone()))
                    })
                })
                .collect()
        })
        .collect()
}

/// Exact signed Green integrals for straight + circular trims. Uses a nearby
/// UV origin. Arc first moments integrate x²dy/2 and −y²dx/2, not chords.
pub(super) fn swept(b: &BrepBodyV2, d: Vec3) -> Result<MassProperties, BrepV2Error> {
    let tol_sign = |f: &Face| {
        if f.orientation == Orientation::Forward {
            1.
        } else {
            -1.
        }
    };
    let mut cap = None;
    for f in &b.faces {
        if let Surface3D::Plane { frame } = f.surface {
            if frame.normal.dot(d) * tol_sign(f) >= 0. {
                continue;
            }
            let rings = trims(b, f)?;
            if rings
                .iter()
                .flatten()
                .any(|s| matches!(s, PCurve2D::Arc { .. }))
            {
                cap = Some((frame, rings));
                break;
            }
        }
    }
    let (fr, rings) =
        cap.ok_or_else(|| unsupported("measure", "no arc-bounded base for translated section"))?;
    let get_start = |s: &PCurve2D| match *s {
        PCurve2D::Line { start, .. } => Some(start),
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let (sn, cs) = (if reversed { angles.max } else { angles.min }).sin_cos();
            Some([center[0] + radius * cs, center[1] + radius * sn])
        }
        _ => None,
    };
    let origin = rings
        .first()
        .and_then(|r| r.first())
        .and_then(|s| get_start(s))
        .ok_or_else(|| unsupported("measure", "missing integrable profile"))?;
    let x = b.placement.world_vector(fr.x_axis)?;
    let y = b.placement.world_vector(fr.y_axis)?;
    let mut a = 0.;
    let mut mx = 0.;
    let mut my = 0.;
    let mut side = 0.;
    let mut bounds = BoundingBox::empty();
    let mut extend = |p: [f64; 2]| -> Result<(), BrepV2Error> {
        let p = fr.point_at(p[0], p[1]);
        bounds.expand(b.placement.world_vector(p)?);
        bounds.expand(b.placement.world_vector(p + d)?);
        Ok(())
    };
    for s in rings.iter().flatten() {
        match **s {
            PCurve2D::Line { start, end, .. } => {
                let (u, v, w, z) = (
                    start[0] - origin[0],
                    start[1] - origin[1],
                    end[0] - origin[0],
                    end[1] - origin[1],
                );
                a += (u * z - v * w) / 2.;
                mx += (z - v) * (u * u + u * w + w * w) / 6.;
                my -= (w - u) * (v * v + v * z + z * z) / 6.;
                side += (fr.x_axis * (w - u) + fr.y_axis * (z - v))
                    .cross(d)
                    .length();
                extend(start)?;
                extend(end)?;
            }
            PCurve2D::Arc {
                center,
                radius: r,
                angles,
                reversed,
            } => {
                let (t0, t1) = if reversed {
                    (angles.max, angles.min)
                } else {
                    (angles.min, angles.max)
                };
                let (s0, c0) = t0.sin_cos();
                let (s1, c1) = t1.sin_cos();
                let dt = t1 - t0;
                let ds = s1 - s0;
                let dc = c1 - c0;
                let cx = center[0] - origin[0];
                let cy = center[1] - origin[1];
                a += (r * cx * ds - r * cy * dc + r * r * dt) / 2.;
                let k = (s1 * c1 - s0 * c0) / 2.;
                mx += r
                    * (cx * cx * ds
                        + 2. * cx * r * (dt / 2. + k)
                        + r * r * (ds - (s1.powi(3) - s0.powi(3)) / 3.))
                    / 2.;
                my += r
                    * (-cy * cy * dc
                        + 2. * cy * r * (dt / 2. - k)
                        + r * r * (-dc + (c1.powi(3) - c0.powi(3)) / 3.))
                    / 2.;
                side += skew_arc_area(fr, d, r, angles.min, angles.max)?;
                let point = |t: f64| [center[0] + r * t.cos(), center[1] + r * t.sin()];
                extend(point(t0))?;
                extend(point(t1))?;
                for (i, j) in [(x.x, y.x), (x.y, y.y), (x.z, y.z)] {
                    if i == 0. && j == 0. {
                        continue;
                    }
                    for phase in [j.atan2(i), j.atan2(i) + PI] {
                        let da = (phase - angles.min).rem_euclid(TAU);
                        if da <= angles.max - angles.min {
                            extend(point(angles.min + da))?
                        }
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "measure",
                    "unavailable exact planar trim moment",
                ))
            }
        }
    }
    let center = fr.point_at(origin[0] + mx / a, origin[1] + my / a) + d * 0.5;
    checked(
        2. * a.abs() + side,
        a.abs() * fr.normal.dot(d).abs(),
        b.placement.world_vector(center)?,
        bounds.min,
        bounds.max,
    )
}

/// Legendre's elliptic integral of the second kind via Carlson RF/RD.
/// Duplication and the symmetric form of E: NIST DLMF §§19.25, 19.26(iii),
/// https://dlmf.nist.gov/19.25 and https://dlmf.nist.gov/19.26#iii .
/// The remaining positive RF/RD terms are bounded by their equal-argument
/// values at the smallest and largest duplicated arguments; no triangle or
/// angular polyline approximation is used for the surface area.
fn reduced_e(phi: f64, m: f64, kc: f64) -> Result<f64, BrepV2Error> {
    if phi == 0. {
        return Ok(0.);
    }
    let (s, c) = phi.sin_cos();
    let mut x = c * c;
    let mut y = x + (kc * s).powi(2);
    let mut z: f64 = 1.;
    let mut sum = 0.;
    let mut fac = 1.;
    for _ in 0..64 {
        let low = x.min(y).min(z);
        let high = x.max(y).max(z);
        if low > 0. && high - low <= 32. * f64::EPSILON * low {
            let a = (x + y + z) / 3.;
            let rf = 1. / a.sqrt();
            let rd = sum + fac * rf / a;
            let e = s * (rf - (m * s * s / 3.) * rd);
            return if e.is_finite() {
                Ok(e)
            } else {
                Err(unsupported("measure", "ill-conditioned elliptic integral"))
            };
        }
        let (sx, sy, sz) = (x.sqrt(), y.sqrt(), z.sqrt());
        let lambda = sx * sy + sx * sz + sy * sz;
        sum += fac * 3. / (sz * (z + lambda));
        fac *= 0.25;
        x = (x + lambda) * 0.25;
        y = (y + lambda) * 0.25;
        z = (z + lambda) * 0.25;
    }
    Err(unsupported(
        "measure",
        "elliptic duplication did not reach f64 convergence",
    ))
}
pub(super) fn skew_arc_area(fr: Plane, d: Vec3, r: f64, start: f64, end: f64) -> Result<f64, BrepV2Error> {
    let length = d.length();
    let dx = d.dot(fr.x_axis);
    let dy = d.dot(fr.y_axis);
    let tangent = dx.hypot(dy);
    let span = end - start;
    let m = (tangent / length).powi(2).min(1.);
    let kc = (d.dot(fr.normal) / length).abs();
    if !m.is_finite() || !kc.is_finite() || kc == 0. || span <= 0. || span > TAU {
        return Err(unsupported("measure", "degenerate oblique swept arc"));
    }
    if m <= f64::EPSILON {
        return Ok(r * length * span);
    }
    // Rebase to one period before extending by span: angle offsets may be
    // many turns away; never subtract two huge elliptic antiderivatives.
    let phase = (start.rem_euclid(PI) - dy.atan2(dx)).rem_euclid(PI);
    let complete = reduced_e(FRAC_PI_2, m, kc)?;
    let primitive = |u: f64| -> Result<f64, BrepV2Error> {
        let turns = (u / PI).floor();
        let a = u - turns * PI;
        let e = if a <= FRAC_PI_2 {
            reduced_e(a, m, kc)?
        } else {
            2. * complete - reduced_e(PI - a, m, kc)?
        };
        Ok(2. * turns * complete + e)
    };
    let value = primitive(phase + span)? - primitive(phase)?;
    if value <= 128. * f64::EPSILON * complete || !value.is_finite() {
        return Err(unsupported(
            "measure",
            "elliptic increment below f64 resolution",
        ));
    }
    Ok(r * length * value)
}

/// A 2×2 degree-1 tensor with coplanar controls contains only planar
/// geometry; positive weights may change parameters, not its straight
/// boundaries. The manifold/injectivity certificate is still required.
pub(in super::super) fn planar_tensor(s: &crate::NurbsSurface) -> bool {
    if (
        s.degree_u,
        s.degree_v,
        s.num_u,
        s.num_v,
        s.control_points.len(),
    ) != (1, 1, 2, 2, 4)
    {
        return false;
    }
    let p = s.control_points[0].pos;
    let u = s.control_points[2].pos - p;
    let v = s.control_points[1].pos - p;
    let w = s.control_points[3].pos - p;
    let n = u.cross(v);
    // No tolerance-based demotion of a genuinely warped support to a
    // plane. If the scalar triple is not exactly zero, refuse the shortcut.
    n.length() > 0. && n.dot(w) == 0.
}
pub(super) fn tensor_shell(b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
    let mut a = 0.;
    let mut v3 = 0.;
    let mut q4 = Vec3::zero();
    let mut bb = BoundingBox::empty();
    let org = b
        .vertices
        .first()
        .ok_or_else(|| unsupported("measure", "missing tensor shell vertices"))?
        .position;
    for f in &b.faces {
        let Surface3D::NurbsSurface { surface: s } = &f.surface else {
            return Err(unsupported("measure", "mixed nonplanar tensor shell"));
        };
        if !planar_tensor(s) || f.inner_loops.len() != 0 {
            return Err(unsupported(
                "measure",
                "nonplanar tensor-shell mass integral is not implemented",
            ));
        }
        let p = [0, 2, 3, 1].map(|i| s.control_points[i].pos);
        for pt in p {
            bb.expand(b.placement.world_vector(pt)?)
        }
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize();
        let sign = if f.orientation == Orientation::Forward {
            1.
        } else {
            -1.
        };
        let d = (p[0] - org).dot(n) * sign;
        for z in 1..3 {
            // Green polygon boundary moment around p0; these are exact
            // straight boundaries, not sampled NURBS or a display mesh.
            let k = (p[z] - p[0]).cross(p[z + 1] - p[0]).dot(n) * 0.5;
            let c = ((p[0] - org) + (p[z] - org) + (p[z + 1] - org)) * (1. / 3.);
            a += k;
            v3 += d * k;
            q4 = q4 + c * (d * k);
        }
    }
    let v = v3 / 3.;
    checked(
        a,
        v,
        b.placement.world_vector(org + q4 * (0.25 / v))?,
        bb.min,
        bb.max,
    )
}

pub(super) fn planar_integrals(
    b: &BrepBodyV2,
    f: &Face,
    reference: Vec3,
) -> Result<(f64, f64, Vec3), BrepV2Error> {
    planar_integrals_relative(b, f, reference, false)
}

fn planar_integrals_relative(
    b: &BrepBodyV2,
    f: &Face,
    reference: Vec3,
    lift_anchor: bool,
) -> Result<(f64, f64, Vec3), BrepV2Error> {
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported("measure", "nonplanar face"));
    };
    let rings = uv_rings(b, f)?;
    let p = *rings
        .first()
        .and_then(|r| r.first())
        .ok_or_else(|| unsupported("measure", "empty boundary"))?;
    let mut a2 = 0.;
    let mut x6 = 0.;
    let mut y6 = 0.;
    for ring in &rings {
        for (a, z) in ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .take(ring.len())
        {
            let (u, v, w, h) = (a[0] - p[0], a[1] - p[1], z[0] - p[0], z[1] - p[1]);
            let cross = u * h - w * v;
            a2 += cross;
            x6 += cross * (u + w);
            y6 += cross * (v + h);
        }
    }
    let (anchor, ctr) = if lift_anchor {
        // The nested prism certificate checks p against its persistent
        // boundary vertex (exactly on legacy orthogonal profiles, within
        // native tolerance on engineering line prisms). Never add a small
        // centroid offset to a very large arbitrary UV origin before cancellation.
        let q = frame.point_at(p[0], p[1]) - reference;
        (
            q,
            q + frame.x_axis * (x6 / (3. * a2)) + frame.y_axis * (y6 / (3. * a2)),
        )
    } else {
        let q = frame.origin - reference;
        (
            q,
            q + frame.x_axis * (p[0] + x6 / (3. * a2)) + frame.y_axis * (p[1] + y6 / (3. * a2)),
        )
    };
    let d = anchor.dot(frame.normal);
    let da = d * a2 / 2.;
    Ok((a2.abs() / 2., da, ctr * da))
}

