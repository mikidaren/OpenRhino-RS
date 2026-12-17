//! Closed-form mass properties of full, naturally boundaryless analytic faces.
//! No display buffers participate in integration or bounds.
use super::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{BoundingBox, Plane, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    pub area: f64,
    pub volume: f64,
    /// Coordinates after the rigid body placement.
    pub centroid: Vec3,
    pub bounds: BoundingBox,
}

pub(super) enum Natural {
    Sphere(f64),
    Torus(f64, f64),
}
pub(super) fn unsupported(op: &'static str, msg: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: op,
        reason: msg.to_owned(),
    }
}
pub(super) fn natural<'a>(
    b: &'a BrepBodyV2,
    op: &'static str,
) -> Result<(&'a Face, Plane, Natural), BrepV2Error> {
    let ([shell], [f]) = (&b.shells[..], &b.faces[..]) else {
        return Err(unsupported(
            op,
            "expected one complete natural face in one shell",
        ));
    };
    if shell.kind != ShellKind::Outer
        || shell.faces.as_slice() != std::slice::from_ref(&f.id)
        || f.outer_loop.is_some()
        || !f.inner_loops.is_empty()
        || f.orientation != Orientation::Forward
        || !b.vertices.is_empty()
        || !b.loops.is_empty()
        || !b.edges.is_empty()
        || !b.coedges.is_empty()
    {
        return Err(unsupported(
            op,
            "only boundaryless outward-facing surfaces without orphan topology are supported",
        ));
    }
    let u = f.domain.u;
    let v = f.domain.v;
    // Refuse ambiguous or partial domains rather than filling the missing part.
    if u.min != 0.0 || u.max != TAU {
        return Err(unsupported(op, "expected full periodic u domain"));
    }
    let (frame, geom) = match f.surface {
        Surface3D::Sphere { frame, radius }
            if radius.is_finite() && radius > 0.0 && v.min == -FRAC_PI_2 && v.max == FRAC_PI_2 =>
        {
            (frame, Natural::Sphere(radius))
        }
        Surface3D::Torus {
            frame,
            major_radius: r,
            minor_radius: s,
        } if r.is_finite() && s.is_finite() && r > s && s > 0. && v.min == 0. && v.max == TAU => {
            (frame, Natural::Torus(r, s))
        }
        _ => {
            return Err(unsupported(
                op,
                "expected full nondegenerate sphere or ring torus",
            ))
        }
    };
    RigidPlacement::try_from(frame)?;
    Ok((f, frame, geom))
}

pub fn measure(b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
    measure_with_tolerance(b, 1e-9)
}
/// Geometry-fit tolerance for checking persisted trims is separate from display tolerance.
pub fn measure_with_tolerance(b: &BrepBodyV2, t: f64) -> Result<MassProperties, BrepV2Error> {
    let mut m = relative_properties(b, t)?;
    let e = m.bounds.max - m.bounds.min;
    let budget = e.x.min(e.y).min(e.z).mul_add(1e-6, 0.).min(1e-6);
    let o = b.placement.frame().origin;
    let add = |a: f64, v: f64| -> Result<f64, BrepV2Error> {
        let z = a + v;
        // FastTwoSum, larger term first: compare the actual rounding error,
        // not an arbitrary cut-off on the project's distance from origin.
        let lost = if a.abs() >= v.abs() {
            (z - a) - v
        } else {
            (z - v) - a
        };
        if !z.is_finite() || !lost.is_finite() || lost.abs() > budget {
            return Err(crate::brep::placement::PlacementError::PrecisionLoss.into());
        }
        Ok(z)
    };
    let point = |v: Vec3| -> Result<Vec3, BrepV2Error> {
        Ok(Vec3::new(add(o.x, v.x)?, add(o.y, v.y)?, add(o.z, v.z)?))
    };
    m.centroid = point(m.centroid)?;
    m.bounds = BoundingBox::new(point(m.bounds.min)?, point(m.bounds.max)?);
    Ok(m)
}
// First rotate into world axes near the local origin. Apply placement translation
// only once to the finished properties, where lost digits can be certified.
fn relative_properties(b: &BrepBodyV2, t: f64) -> Result<MassProperties, BrepV2Error> {
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "must be positive and finite".into(),
        });
    }
    super::validate::validate(b, t)?;
    let (frame, g) = match natural(b, "measure") {
        Ok((_, fr, g)) => (fr, g),
        Err(err) if b.faces.iter().all(|f| f.outer_loop.is_none()) => return Err(err),
        Err(_) => {
            if b.shells.len() != 1 || b.shells[0].kind != ShellKind::Outer {
                return Err(unsupported(
                    "measure",
                    "solid moments require a closed outer shell",
                ));
            }
            if b.faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
            {
                return planar(b);
            }
            let f = b
                .faces
                .iter()
                .find(|f| !matches!(f.surface, Surface3D::Plane { .. }))
                .ok_or_else(|| unsupported("measure", "missing solid support"))?;
            match f.surface {
                Surface3D::Sphere { frame, radius } => (frame, Natural::Sphere(radius)),
                Surface3D::Torus {
                    frame,
                    major_radius,
                    minor_radius,
                } => (frame, Natural::Torus(major_radius, minor_radius)),
                Surface3D::ExtrudedSurface { displacement, .. } => return swept(b, displacement),
                Surface3D::Cylinder { frame, radius } => {
                    return axial(b, frame, radius, f.domain.v.min, f.domain.v.max, false)
                }
                Surface3D::Cone {
                    apex_frame,
                    semi_angle,
                } => {
                    return axial(
                        b,
                        apex_frame,
                        semi_angle.tan() * f.domain.v.max,
                        0.,
                        f.domain.v.max,
                        true,
                    )
                }
                _ => {
                    return Err(unsupported(
                        "measure",
                        "no analytic integral for requested solid",
                    ))
                }
            }
        }
    };
    let c = b.placement.world_vector(frame.origin)?;
    let x = b.placement.world_vector(frame.x_axis)?;
    let y = b.placement.world_vector(frame.y_axis)?;
    let (a, v, e) = match g {
        Natural::Sphere(r) => (
            4. * PI * r * r,
            (4. / 3.) * PI * r * r * r,
            Vec3::new(r, r, r),
        ),
        Natural::Torus(r, s) => (
            4. * PI * PI * r * s,
            2. * PI * PI * r * s * s,
            Vec3::new(
                r * x.x.hypot(y.x) + s,
                r * x.y.hypot(y.y) + s,
                r * x.z.hypot(y.z) + s,
            ),
        ),
    };
    let lo = c - e;
    let hi = c + e;
    if !a.is_finite()
        || !v.is_finite()
        || a <= 0.
        || v <= 0.
        || ![lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
            .iter()
            .all(|s| s.is_finite())
        || lo.x >= hi.x
        || lo.y >= hi.y
        || lo.z >= hi.z
    {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "measure",
            reason: "mass properties or placed bounds exceed f64 precision".into(),
        });
    }
    Ok(MassProperties {
        area: a,
        volume: v,
        centroid: c,
        bounds: BoundingBox::new(lo, hi),
    })
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;

fn checked(a: f64, v: f64, c: Vec3, lo: Vec3, hi: Vec3) -> Result<MassProperties, BrepV2Error> {
    if [a, v, c.x, c.y, c.z, lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
        .iter()
        .any(|p| !p.is_finite())
        || a <= 0.
        || v <= 0.
        || lo.x >= hi.x
        || lo.y >= hi.y
        || lo.z >= hi.z
    {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "measure",
            reason: "non-finite, zero-size or sub-precision solid".into(),
        });
    }
    Ok(MassProperties {
        area: a,
        volume: v,
        centroid: c,
        bounds: BoundingBox::new(lo, hi),
    })
}
fn axial(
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

/// Read a face's directed UV polygons *after* the validator checks ownership,
/// traversal and edge/face coincidence. Never infer topology from proximity.
pub(super) fn uv_rings<'a>(b: &'a BrepBodyV2, f: &Face) -> Result<Vec<Vec<[f64; 2]>>, BrepV2Error> {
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

fn planar(b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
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
        let ctr = (frame.origin - reference)
            + frame.x_axis * (p[0] + x6 / (3. * a2))
            + frame.y_axis * (p[1] + y6 / (3. * a2));
        let d = (frame.origin - reference).dot(frame.normal);
        let da = d * a2 / 2.;
        area += a2.abs() / 2.;
        v3 += da;
        q4 = q4 + ctr * da;
    }
    let v = v3 / 3.;
    let c = b.placement.world_vector(reference + q4 * (0.25 / v))?;
    checked(area, v, c, bb.min, bb.max)
}

pub(super) fn trims<'a>(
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
fn swept(b: &BrepBodyV2, d: Vec3) -> Result<MassProperties, BrepV2Error> {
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
                // On an oblique circular sweep the lateral area involves an
                // elliptic integral. Do not report perimeter*height for it.
                if d.cross(fr.normal).length() > d.length() * 32. * f64::EPSILON {
                    return Err(unsupported(
                        "measure",
                        "oblique circular extrusion requires an elliptic lateral-area integral",
                    ));
                }
                side += r * dt.abs() * d.length();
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
