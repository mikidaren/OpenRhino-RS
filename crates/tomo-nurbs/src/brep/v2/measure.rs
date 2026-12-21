//! Analytic mass properties for certified planar shells, primitives and translated sections.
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
    place_properties(b, relative_properties(b, t)?)
}
fn place_properties(b: &BrepBodyV2, mut m: MassProperties) -> Result<MassProperties, BrepV2Error> {
    let e = m.bounds.max - m.bounds.min;
    let budget = e.x.min(e.y).min(e.z).mul_add(1e-6, 0.).min(1e-6);
    let o = b.placement.frame().origin;
    m.centroid = placed(o, m.centroid, budget)?;
    m.bounds = BoundingBox::new(
        placed(o, m.bounds.min, budget)?,
        placed(o, m.bounds.max, budget)?,
    );
    Ok(m)
}
pub(super) fn placed(o: Vec3, v: Vec3, budget: f64) -> Result<Vec3, BrepV2Error> {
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
    Ok(Vec3::new(add(o.x, v.x)?, add(o.y, v.y)?, add(o.z, v.z)?))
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
    if super::subd_limit::periodic::candidate(b) {
        return Err(unsupported("measure","closed periodic polynomial surface area requires certified area interval"));
    }
    if super::fillet::spherical_star::candidate(b) {
        return super::fillet::spherical_star::properties(b,t);
    }
    if super::validate::spherical_seam_candidate(b) {
        return Err(unsupported(
            "measure",
            "finite spherical seam requires certified trimmed mass properties",
        ));
    }
    if let Some(band) = super::fillet::round_band::support(b) {
        return band.measure(b);
    }
    if super::fillet::edge_chamfer::has_frustum(b) {
        return super::fillet::edge_chamfer::axial_profile(b, t)?.properties(b);
    }
    if super::boolean::curved_opening::candidate(b) {
        return super::boolean::curved_opening::relative_mass(b, t, relative_properties);
    }
    if super::validate::verified_orthogonal_box_void(b, t)
        || super::validate::sealed_cardinal_box_void(b, t).is_some_and(|proof| proof.is_ok())
    {
        return planar_shell_properties(b, true);
    }
    // The generic multi-shell validator has already proved the two convex
    // polyhedra, inward/outward signs, and strict containment. Summing the
    // actual oriented Green integrals thus subtracts the void, instead of
    // measuring each shell as positive material. Vertex bounds suffice for
    // purely linear boundaries; do not infer bounds of a curved trim.
    if b.shells.len() == 2
        && b.shells.iter().any(|s| s.kind == ShellKind::Outer)
        && b.shells.iter().any(|s| s.kind == ShellKind::Void)
        && b.faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }) && f.inner_loops.is_empty())
        && b.edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        && b.coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        for f in &b.faces {
            certify_tight_linear_uv(b, f)?;
        }
        return planar_shell_properties(b, false);
    }
    if let Some((_, _, frame, r)) = super::validate::hemisphere_support(b) {
        let o = b.placement.world_vector(frame.origin)?;
        let n = b.placement.world_vector(frame.normal)?;
        let x = vec_components(b.placement.world_vector(frame.x_axis)?);
        let y = vec_components(b.placement.world_vector(frame.y_axis)?);
        let z = vec_components(n);
        // An axial extreme of a half-ball is either its pole along that
        // world coordinate (if feasible), or the projected equator.
        let extent = |j: usize| r * (x[j] * x[j] + y[j] * y[j]).sqrt();
        let full = |j: usize| r * (x[j] * x[j] + y[j] * y[j] + z[j] * z[j]).sqrt();
        let lo = |j| if z[j] <= 0. { full(j) } else { extent(j) };
        let hi = |j| if z[j] >= 0. { full(j) } else { extent(j) };
        return checked(
            3. * PI * r * r,
            (2. * PI / 3.) * r * r * r,
            o + n * (3. * r / 8.),
            o - Vec3::new(lo(0), lo(1), lo(2)),
            o + Vec3::new(hi(0), hi(1), hi(2)),
        );
    }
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
                Surface3D::NurbsSurface { .. } => {
                    return match right_quarter_sector(b) {
                        Some(s) => s.properties(b),
                        None => tensor_shell(b),
                    };
                }
                Surface3D::ExtrudedSurface { .. } => {
                    // A line extrusion is itself planar; a valid chart
                    // may interchange its along-cap and axial axes. Only
                    // a circular support witnesses the cap separation.
                    let (wall, direction) = b
                        .faces
                        .iter()
                        .find_map(|wall| match wall.surface {
                            Surface3D::ExtrudedSurface {
                                profile: Curve3D::Arc { .. } | Curve3D::Circle { .. },
                                displacement,
                            } => Some((wall, displacement)),
                            _ => None,
                        })
                        .ok_or_else(|| unsupported("measure", "no circular swept wall witness"))?;
                    // validate matches the complete v-boundaries to the
                    // paired cap trims and proves common rail translation.
                    // direction is dS/dv, not the cap-to-cap vector; its
                    // sign simply selects which cap is the start section.
                    let sweep = direction * (wall.domain.v.max - wall.domain.v.min);
                    let length = sweep.length();
                    if !length.is_finite() || length <= 0. {
                        return Err(BrepV2Error::UnsupportedDegeneracy {
                            operation: "measure",
                            reason: "complete sweep displacement is not representable".into(),
                        });
                    }
                    return swept(b, sweep);
                }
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

pub(super) fn checked(
    a: f64,
    v: f64,
    c: Vec3,
    lo: Vec3,
    hi: Vec3,
) -> Result<MassProperties, BrepV2Error> {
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

// Native validation deliberately permits tolerance-level UV slack. The
// exact multi-shell integral must not use this as an interchange/measurement
// certificate: prove each directed linear ring closes in its actual chart,
// and that its affine endpoints bound the entire recorded surface domain.
fn certify_tight_linear_uv(b: &BrepBodyV2, f: &Face) -> Result<(), BrepV2Error> {
    let rings = trims(b, f)?;
    let invalid = || {
        unsupported(
            "measure",
            "nested convex shell requires exactly bounded closed linear face charts",
        )
    };
    let [ring] = rings.as_slice() else {
        return Err(invalid());
    };
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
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
    if lo != [f.domain.u.min, f.domain.v.min] || hi != [f.domain.u.max, f.domain.v.max] {
        return Err(invalid());
    }
    Ok(())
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
    planar_shell_properties(b, false)
}

fn planar_shell_properties(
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
fn skew_arc_area(fr: Plane, d: Vec3, r: f64, start: f64, end: f64) -> Result<f64, BrepV2Error> {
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
pub(super) fn planar_tensor(s: &crate::NurbsSurface) -> bool {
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
fn tensor_shell(b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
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

fn planar_integrals(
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
        // The orthogonal shell certificate proves p lifts exactly to
        // its persistent vertex. Never add a small centroid offset to
        // a very large, arbitrary in-plane UV origin before cancellation.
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidMoments {
    pub volume: f64,
    pub centroid: Vec3,
}

fn bounded_roof_moments(b: &BrepBodyV2, tol: f64) -> Option<Result<SolidMoments, BrepV2Error>> {
    if (
        b.faces.len(),
        b.edges.len(),
        b.vertices.len(),
        b.loops.len(),
        b.coedges.len(),
    ) != (6, 12, 8, 6, 24)
    {
        return None;
    }
    let mut roofs = b.faces.iter().filter_map(|f| match &f.surface {
        Surface3D::NurbsSurface { surface } => Some((f, surface)),
        _ => None,
    });
    let (face, s) = roofs.next()?;
    if roofs.next().is_some()
        || face.orientation != Orientation::Forward
        || b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            != 5
        || (s.num_u, s.num_v, s.control_points.len()) != (3, 3, 9)
    {
        return None;
    }
    let (width, depth) = (s.control_points[6].pos.x, s.control_points[2].pos.y);
    let (eave, center, weight) = super::roof_graph::bounded_rational_roof(s, width, depth, tol)?;
    Some((|| {
        const OP: &str = "volume_centroid";
        full_tensor_face(b, face, s, OP)?;
        let (volume, height) = rational_roof_integrals(width, depth, eave, center, weight)?;
        let local = Vec3::new(width * 0.5, depth * 0.5, height);
        let budget = (width.min(depth).min(eave.min(center)) * 1e-6).min(1e-6);
        let centroid = placed(
            b.placement.frame().origin,
            b.placement.world_vector(local)?,
            budget,
        )?;
        Ok(SolidMoments { volume, centroid })
    })())
}

fn rational_roof_integrals(
    width: f64,
    depth: f64,
    eave: f64,
    center: f64,
    weight: f64,
) -> Result<(f64, f64), BrepV2Error> {
    const OP: &str = "volume_centroid";
    let exact = Iv::exact;
    let div = |a: Iv, d: Iv| {
        a.deweight(d)
            .map_err(|_| unsupported(OP, "rational roof moment denominator is not certified"))
    };
    // For g=4u(1-u)v(1-v), D=1+(weight-1)g, and physical XY
    // Jacobian J, integrate g^m J / D^m by its convergent power series.
    // Integrating (p-c)·grad(g) times g^k by parts gives
    // -2*integral(g^(k+1))/(k+1); boundary terms vanish since g=0
    // on the eaves. After collecting terms, the recurrence factors given
    // below are exact rational ratios between successive coefficients.
    // Sterbenz's lemma makes 1-weight exact on the admitted weight interval.
    let delta = 1. - weight;
    let series = |second: bool| -> Result<Iv, BrepV2Error> {
        let mut term = if second {
            div(exact(4.), exact(225.))?
        } else {
            div(exact(1.), exact(9.))?
        };
        let mut sum = exact(0.);
        for n in 0_u32..24 {
            sum = sum.plus(term);
            let (num, den) = if second {
                (
                    (n + 2) * (n + 3) * (n + 5),
                    (n + 1) * (2 * n + 7) * (2 * n + 7),
                )
            } else {
                ((n + 2) * (n + 4), (2 * n + 5) * (2 * n + 5))
            };
            term = term
                .times(div(exact(f64::from(num)), exact(f64::from(den)))?)
                .scale(delta);
        }
        // term is now the first omitted term. Each successive-term ratio
        // is bounded by 1/4 (first moment) or 5/12
        // (second), so doubling its outward magnitude bounds either tail.
        let tail = (2. * term.lo.abs().max(term.hi.abs())).next_up();
        Ok(sum.plus(Iv {
            lo: -tail,
            hi: tail,
        }))
    };
    let j1 = series(false)?;
    let j2 = series(true)?;
    // Normalize height to prevent an avoidable squared-height overflow.
    let scale = exact(eave.max(center));
    let e = div(exact(eave), scale)?;
    let k = div(exact(center).minus(exact(eave)), scale)?.scale(weight);
    let height_mean = e.plus(k.times(j1));
    let vertical_moment = e
        .times(e)
        .scale(0.5)
        .plus(e.times(k).times(j1))
        .plus(k.times(k).times(j2).scale(0.5));
    let volume = exact(width)
        .times(exact(depth))
        .times(scale.times(height_mean));
    let center_z = scale.times(div(vertical_moment, height_mean)?);
    let midpoint = |iv: Iv| {
        if !iv.lo.is_finite() || !iv.hi.is_finite() || iv.lo <= 0. || iv.hi - iv.lo > iv.lo * 2e-12
        {
            return Err(unsupported(
                OP,
                "rational roof moment interval is not sufficiently tight",
            ));
        }
        Ok(iv.lo + (iv.hi - iv.lo) * 0.5)
    };
    Ok((midpoint(volume)?, midpoint(center_z)?))
}

/// Volume and centroid of a supported closed shell.
///
/// Polynomial roofs use exact-degree integration; the bounded rational roof
/// uses directed moment enclosures with a proved series tail. Neither path
/// reports a roof surface area. Ordinary primitives retain their analytic
/// mass-property path.
pub fn volume_centroid(b: &BrepBodyV2, tolerance: f64) -> Result<SolidMoments, BrepV2Error> {
    if super::subd_limit::periodic::candidate(b) {
        super::validate::validate(b,tolerance)?;
        return super::subd_limit::periodic::certificate(b,tolerance)?.moments(b,tolerance);
    }

    if super::boolean::level_graph_cone::candidate(b) {
        super::validate::validate(b,tolerance)?;
        return super::boolean::level_graph_cone::certificate(b,tolerance)?.moments(b);
    }
    if super::boolean::level_graph_cylinder::candidate(b) {
        super::validate::validate(b,tolerance)?;
        return super::boolean::level_graph_cylinder::certificate(b,tolerance)?.moments(b);
    }
    if super::boolean::height_partition::candidate(b) {
        super::validate::validate(b, tolerance)?;
        return super::boolean::height_partition::certificate(b,tolerance)?.moments(b);
    }
    if super::section_sweep::candidate(b) {
        super::validate::validate(b, tolerance)?;
        return super::section_sweep::certificate(b, tolerance)?.moments(b);
    }
    if let Some(moments) = super::fillet::variable_fillet::certified_section_moments(b, tolerance) {
        return moments;
    }
    if let Some(proof) = super::validate::weighted_closed_ridge_certificate(b, tolerance) {
        return closed_ridge_rational_moments::closed_ridge_rational_moments(b, proof?);
    }
    if !b
        .faces
        .iter()
        .any(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface} if !planar_tensor(surface)))
    {
        let m = measure_with_tolerance(b, tolerance)?;
        return Ok(SolidMoments {
            volume: m.volume,
            centroid: m.centroid,
        });
    }
    super::validate::validate(b, tolerance)?;
    if super::validate::closed_graph_candidate(b) {
        // The preceding shell proof gives a one-to-one affine XY projection,
        // one downward horizontal floor and a polynomial Z. Integrate actual
        // vertical columns rather than pretending the trimmed wall is a chord.
        let s = b
            .faces
            .iter()
            .find_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface: s } => Some(s),
                _ => None,
            })
            .ok_or_else(|| unsupported("volume_centroid", "missing curved roof"))?;
        let floor = b
            .faces
            .iter()
            .find_map(|f| match f.surface {
                Surface3D::Plane { frame } if frame.normal.z.abs() == 1. => Some(frame.origin.z),
                _ => None,
            })
            .ok_or_else(|| unsupported("volume_centroid", "missing horizontal floor"))?;
        let p = s.control_points[0].pos;
        let a = s.control_points[(s.num_u - 1) * s.num_v].pos - p;
        let c = s.control_points[s.num_v - 1].pos - p;
        let det = (a.x * c.y - a.y * c.x).abs();
        let (u0, u1) = s.domain_u();
        let (v0, v1) = s.domain_v();
        let wu = gauss_legendre(s.degree_u + 1)?;
        let wv = gauss_legendre(s.degree_v + 1)?;
        let mut mean = 0.;
        let mut q = Vec3::zero();
        for &(u, x) in &wu {
            for &(v, y) in &wv {
                let pt = s.evaluate(u0 + (u1 - u0) * u, v0 + (v1 - v0) * v);
                let h = pt.z - floor;
                let w = x * y * h;
                mean += w;
                q = q + Vec3::new(pt.x - p.x, pt.y - p.y, h * 0.5) * w;
            }
        }
        let volume = det * mean;
        if !volume.is_finite()
            || volume <= 0.
            || !mean.is_finite()
            || ![q.x, q.y, q.z].iter().all(|x| x.is_finite())
        {
            return Err(unsupported(
                "volume_centroid",
                "nonrepresentable curved roof moments",
            ));
        }
        return Ok(SolidMoments {
            volume,
            centroid: b
                .placement
                .world_point(Vec3::new(p.x, p.y, floor) + q * (1. / mean))?,
        });
    }
    if let Some(proof) = super::validate::closed_ridge_certificate(b, tolerance) {
        return closed_ridge_moments::closed_ridge_moments(b, proof?);
    }
    if b.shells.len() != 1 || b.shells[0].kind != ShellKind::Outer {
        return Err(unsupported(
            "volume_centroid",
            "requires a closed outward shell",
        ));
    }
    if let Some(s) = right_quarter_sector(b) {
        let m = place_properties(b, s.properties(b)?)?;
        return Ok(SolidMoments {
            volume: m.volume,
            centroid: m.centroid,
        });
    }
    if let Some(moments) = bounded_roof_moments(b, tolerance) {
        return moments;
    }
    let org = b
        .vertices
        .first()
        .ok_or_else(|| unsupported("volume_centroid", "no local reference vertex"))?
        .position;
    let mut v3 = 0.;
    let mut q4 = Vec3::zero();
    let mut bb = BoundingBox::empty();
    let mut npoints = 0;
    for v in &b.vertices {
        bb.expand(v.position)
    }
    for f in &b.faces {
        match &f.surface {
            Surface3D::Plane { .. } => {
                let (_, v, q) = planar_integrals(b, f, org)?;
                v3 += v;
                q4 = q4 + q;
            }
            Surface3D::NurbsSurface { surface: s } => {
                if s.degree_u == 0
                    || s.degree_v == 0
                    || s.degree_u > 16
                    || s.degree_v > 16
                    || s.control_points.is_empty()
                    || !s
                        .control_points
                        .iter()
                        .all(|p| p.weight == s.control_points[0].weight)
                {
                    return Err(unsupported(
                        "volume_centroid",
                        "non-polynomial or high-degree tensor integrand",
                    ));
                }
                full_tensor_face(b, f, s, "volume_centroid")?;
                let mut local = s.clone();
                for c in &mut local.control_points {
                    c.pos = c.pos - org;
                    c.weight = 1.;
                }
                let gu = gauss_legendre(2 * s.degree_u)?;
                let gv = gauss_legendre(2 * s.degree_v)?;
                let orient = if f.orientation == Orientation::Forward {
                    1.
                } else {
                    -1.
                };
                // S.(Su×Sv) has degree <=(3p-1,3q-1); multiplying by S
                // gives <=(4p-1,4q-1). A (2p,2q) Gauss rule integrates
                // both polynomials exactly in real arithmetic on each knot span.
                for u in local.knots_u[s.degree_u..=s.num_u]
                    .windows(2)
                    .filter(|w| w[0] < w[1])
                {
                    for v in local.knots_v[s.degree_v..=s.num_v]
                        .windows(2)
                        .filter(|w| w[0] < w[1])
                    {
                        npoints += gu.len() * gv.len();
                        if npoints > 200000 {
                            return Err(unsupported(
                                "volume_centroid",
                                "polynomial integration budget",
                            ));
                        }
                        for &(a, wa) in &gu {
                            for &(z, wz) in &gv {
                                let (p, du, dv) = local.derivatives(
                                    u[0] + (u[1] - u[0]) * a,
                                    v[0] + (v[1] - v[0]) * z,
                                );
                                let weight = orient * wa * wz * (u[1] - u[0]) * (v[1] - v[0]);
                                let flux = p.dot(du.cross(dv)) * weight;
                                v3 += flux;
                                q4 = q4 + p * flux;
                            }
                        }
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "volume_centroid",
                    "unsupported mixed shell integrand",
                ))
            }
        }
    }
    let volume = v3 / 3.;
    if !volume.is_finite() || volume <= 0. {
        return Err(unsupported("volume_centroid", "invalid integrated volume"));
    }
    let e = bb.max - bb.min;
    let scale = e.x.max(e.y).max(e.z);
    let ctr = placed(
        b.placement.frame().origin,
        b.placement.world_vector(org + q4 * (0.25 / volume))?,
        (scale * 1e-6).min(1e-6),
    )?;
    Ok(SolidMoments {
        volume,
        centroid: ctr,
    })
}
/// Gauss–Legendre abscissae and weights on [0,1], via the three-term
/// Legendre recurrence and Newton correction. n=2..32 by construction.
fn gauss_legendre(n: usize) -> Result<Vec<(f64, f64)>, BrepV2Error> {
    let recurrence = |x: f64| {
        let (mut a, mut b) = (1., x);
        for k in 2..=n {
            let c = ((2 * k - 1) as f64 * x * b - (k - 1) as f64 * a) / k as f64;
            a = b;
            b = c;
        }
        (b, n as f64 * (a - x * b) / (1. - x * x))
    };
    let mut out = vec![];
    for k in 0..n {
        let mut x = (PI * (k as f64 + 0.75) / (n as f64 + 0.5)).cos();
        let mut done = false;
        for _ in 0..32 {
            let (v, d) = recurrence(x);
            let xn = x - v / d;
            if (x - xn).abs() <= 4. * f64::EPSILON {
                x = xn;
                done = true;
                break;
            }
            x = xn;
        }
        let (_, d) = recurrence(x);
        let w = 1. / ((1. - x * x) * d * d);
        if !done || !w.is_finite() {
            return Err(unsupported(
                "volume_centroid",
                "Gauss abscissae failed to converge",
            ));
        }
        out.push(((x + 1.) * 0.5, w));
    }
    Ok(out)
}

pub(super) fn full_tensor_face(
    b: &BrepBodyV2,
    f: &Face,
    s: &crate::NurbsSurface,
    op: &'static str,
) -> Result<(), BrepV2Error> {
    let (u, v) = (
        (f.domain.u.min, f.domain.u.max),
        (f.domain.v.min, f.domain.v.max),
    );
    if u != s.domain_u() || v != s.domain_v() {
        return Err(unsupported(op, "partial NURBS domain"));
    }
    let rings = trims(b, f)?;
    let [r] = &rings[..] else {
        return Err(unsupported(op, "expected one rectangular patch loop"));
    };
    let corners = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
    let mut sides = std::collections::BTreeSet::new();
    for c in r {
        let PCurve2D::Line { start, end, .. } = c else {
            return Err(unsupported(op, "nonrectangular UV trim"));
        };
        let (start, end) = if f.orientation == Orientation::Forward {
            (start, end)
        } else {
            (end, start)
        };
        let side = (0..4)
            .find(|&i| corners[i] == *start && corners[(i + 1) % 4] == *end)
            .ok_or_else(|| unsupported(op, "incomplete UV rectangle"))?;
        if !sides.insert(side) {
            return Err(unsupported(op, "duplicate UV side"));
        }
    }
    if sides.len() != 4 {
        return Err(unsupported(op, "missing UV side"));
    }
    Ok(())
}

/// For each world axis the *true* minimum is in [min_lo,min_hi], and
/// the true maximum is in [max_lo,max_hi]. A requested error is a bound
/// on each interval's width, not a guessed number of display samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtremumBounds {
    pub min_lo: [f64; 3],
    pub min_hi: [f64; 3],
    pub max_lo: [f64; 3],
    pub max_hi: [f64; 3],
}

#[derive(Clone, Copy)]
pub(super) struct Iv {
    pub(super) lo: f64,
    pub(super) hi: f64,
}
impl Iv {
    pub(super) fn exact(a: f64) -> Self {
        Self { lo: a, hi: a }
    }
    pub(super) fn plus(self, b: Self) -> Self {
        Self {
            lo: (self.lo + b.lo).next_down(),
            hi: (self.hi + b.hi).next_up(),
        }
    }
    pub(super) fn scale(self, b: f64) -> Self {
        if b == 0. {
            return Self::exact(0.);
        }
        let a = self.lo * b;
        let z = self.hi * b;
        Self {
            lo: a.min(z).next_down(),
            hi: a.max(z).next_up(),
        }
    }
    fn half(self, b: Self) -> Self {
        self.scale(0.5).plus(b.scale(0.5))
    }
    pub(super) fn deweight(self, w: Self) -> Result<Self, BrepV2Error> {
        if w.lo <= 0. || !w.hi.is_finite() {
            return Err(unsupported(
                "spline_bounds",
                "homogeneous interval crossed zero weight",
            ));
        }
        let q = [
            self.lo / w.lo,
            self.lo / w.hi,
            self.hi / w.lo,
            self.hi / w.hi,
        ];
        if !q.iter().all(|x| x.is_finite()) {
            return Err(unsupported("spline_bounds", "non-finite world interval"));
        }
        Ok(Self {
            lo: q.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
            hi: q
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        })
    }
}
pub(super) type Hbox = [Iv; 4];
fn vec_components(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn world_iv(fr: Plane, p: Vec3) -> [Iv; 3] {
    let o = vec_components(fr.origin);
    let x = vec_components(fr.x_axis);
    let y = vec_components(fr.y_axis);
    let z = vec_components(fr.normal);
    std::array::from_fn(|i| {
        Iv::exact(o[i])
            .plus(Iv::exact(x[i]).scale(p.x))
            .plus(Iv::exact(y[i]).scale(p.y))
            .plus(Iv::exact(z[i]).scale(p.z))
    })
}
pub(super) fn casteljau_half(mut row: Vec<Hbox>) -> (Vec<Hbox>, Vec<Hbox>) {
    let mut a = vec![row[0]];
    let mut z = vec![row[row.len() - 1]];
    while row.len() > 1 {
        for i in 0..row.len() - 1 {
            row[i] = std::array::from_fn(|k| row[i][k].half(row[i + 1][k]))
        }
        row.pop();
        a.push(row[0]);
        z.push(row[row.len() - 1]);
    }
    z.reverse();
    (a, z)
}
struct Hull {
    nu: usize,
    nv: usize,
    controls: Vec<Hbox>,
}
impl Hull {
    fn split(&self, along_u: bool) -> (Self, Self) {
        let mut a = self.controls.clone();
        let mut b = a.clone();
        let (n, m) = if along_u {
            (self.nv, self.nu)
        } else {
            (self.nu, self.nv)
        };
        for i in 0..n {
            let index = |j: usize| {
                if along_u {
                    j * self.nv + i
                } else {
                    i * self.nv + j
                }
            };
            let (l, r) = casteljau_half((0..m).map(|j| self.controls[index(j)]).collect());
            for j in 0..m {
                a[index(j)] = l[j];
                b[index(j)] = r[j];
            }
        }
        (
            Self {
                nu: self.nu,
                nv: self.nv,
                controls: a,
            },
            Self {
                nu: self.nu,
                nv: self.nv,
                controls: b,
            },
        )
    }
}
// Half-open +x ray test with outward determinant signs. An indeterminate
// boundary classification is not evidence that an exterior vertex survives.
fn affine_vertex_outside_hole(p: [f64; 2], hole: &[&PCurve2D]) -> Option<bool> {
    let i = Iv::exact;
    let mut inside = false;
    for c in hole {
        let PCurve2D::Line {
            start: a, end: b, ..
        } = c
        else {
            return None;
        };
        let (xmin, xmax) = (a[0].min(b[0]), a[0].max(b[0]));
        if p[1] < a[1].min(b[1]) || p[1] > a[1].max(b[1]) || p[0] > xmax {
            continue;
        }
        if a[1] == b[1] {
            if p[0] >= xmin {
                return None;
            }
            continue;
        }
        let crossing = (a[1] > p[1]) != (b[1] > p[1]);
        if p[0] < xmin {
            inside ^= crossing;
            continue;
        }
        let x = i(b[0]).minus(i(a[0]));
        let y = i(b[1]).minus(i(a[1]));
        let d = x
            .times(i(p[1]).minus(i(a[1])))
            .minus(y.times(i(p[0]).minus(i(a[0]))));
        if !d.lo.is_finite() || !d.hi.is_finite() || (d.lo <= 0. && d.hi >= 0.) {
            return None;
        }
        inside ^= crossing && ((d.lo > 0.) == (b[1] > a[1]));
    }
    Some(!inside)
}

fn affine_outer_bounds(
    b: &BrepBodyV2,
    f: &Face,
    chart: &super::affine_trim::Chart,
    error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    const OP: &str = "spline_bounds";
    let rings = trims(b, f)?;
    let outer = rings
        .first()
        .ok_or_else(|| unsupported(OP, "missing exterior affine polygon"))?;
    let spans = [f.domain.u, f.domain.v];
    let r = |x: f64, k: usize| {
        Iv::exact(x)
            .minus(Iv::exact(spans[k].min))
            .deweight(Iv::exact(spans[k].max).minus(Iv::exact(spans[k].min)))
            .map_err(|_| unsupported(OP, "unrepresentable affine chart coordinate"))
    };
    for ring in &rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (PCurve2D::Line { end, .. }, PCurve2D::Line { start, .. }) = (*a, *b) else {
                return Err(unsupported(
                    OP,
                    "affine bounds require straight UV trim segments",
                ));
            };
            if end != start {
                return Err(unsupported(
                    OP,
                    "affine sheet trim is not exactly closed in UV",
                ));
            }
        }
    }
    let pose = b.placement.frame();
    let (w, x, y, z) = (
        interval_vec(pose.origin),
        interval_vec(pose.x_axis),
        interval_vec(pose.y_axis),
        interval_vec(pose.normal),
    );
    let map = |p: [Iv; 3], translation: [Iv; 3]| {
        std::array::from_fn::<_, 3, _>(|j| {
            translation[j]
                .plus(x[j].times(p[0]))
                .plus(y[j].times(p[1]))
                .plus(z[j].times(p[2]))
        })
    };
    // Add the potentially large world translation only after accumulating
    // local projected terms, avoiding compounding rounding at the datum.
    let origin = map(interval_vec(chart.frame.origin), [Iv::exact(0.); 3]);
    let du = map(interval_vec(chart.du), [Iv::exact(0.); 3]);
    let dv = map(interval_vec(chart.dv), [Iv::exact(0.); 3]);
    let mut bounds = ExtremumBounds {
        min_lo: [f64::INFINITY; 3],
        min_hi: [f64::INFINITY; 3],
        max_lo: [f64::NEG_INFINITY; 3],
        max_hi: [f64::NEG_INFINITY; 3],
    };
    // Every linear functional attains its polygon extrema at exterior
    // vertices. Strictly interior holes cannot remove those vertices.
    for p in outer {
        let PCurve2D::Line { start, .. } = p else {
            return Err(unsupported(OP, "nonlinear exterior trim"));
        };
        if rings
            .iter()
            .skip(1)
            .any(|hole| affine_vertex_outside_hole(*start, hole) != Some(true))
        {
            return Err(unsupported(
                OP,
                "could not prove an exterior vertex survives every cutout",
            ));
        }
        let (u, v) = (r(start[0], 0)?, r(start[1], 1)?);
        for j in 0..3 {
            let q = origin[j]
                .plus(du[j].times(u))
                .plus(dv[j].times(v))
                .plus(w[j]);
            if !q.lo.is_finite() || !q.hi.is_finite() {
                return Err(unsupported(OP, "unrepresentable affine world extremum"));
            }
            bounds.min_lo[j] = bounds.min_lo[j].min(q.lo);
            bounds.min_hi[j] = bounds.min_hi[j].min(q.hi);
            bounds.max_lo[j] = bounds.max_lo[j].max(q.lo);
            bounds.max_hi[j] = bounds.max_hi[j].max(q.hi);
        }
    }
    for j in 0..3 {
        if !bounds.min_lo[j].is_finite()
            || !bounds.max_hi[j].is_finite()
            || (bounds.min_hi[j] - bounds.min_lo[j]).next_up() > error
            || (bounds.max_hi[j] - bounds.max_lo[j]).next_up() > error
        {
            return Err(unsupported(
                OP,
                "requested trimmed affine world bounds precision cannot be represented",
            ));
        }
    }
    Ok(bounds)
}

/// Certified AABB of the face union for validated clamped rational tensor faces and planar
/// straight-edged companions. Bounds derive from positive-weight convex
/// hulls and true patch corners, both in outward-rounded interval arithmetic.
/// Fail closed if given a more general trimming or the resource ceiling.
pub fn spline_bounds(
    b: &BrepBodyV2,
    geometry_tol: f64,
    extremum_error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    if !extremum_error.is_finite() || extremum_error <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "extremum_error",
            reason: "must be finite and positive".into(),
        });
    }
    super::validate::validate(b, geometry_tol)?;
    if let [f] = b.faces.as_slice() {
        if let Some(chart) = super::affine_trim::open_with_hole(b, f) {
            return affine_outer_bounds(b, f, &chart, extremum_error);
        }
        if matches!(f.surface, Surface3D::RevolvedSurface { .. }) {
            return revolution_bounds::certify(b, f, extremum_error);
        }
    }

    let frame = b.placement.frame();
    let first = spline_bounds_in_frame(b, frame, extremum_error);
    let Err(BrepV2Error::UnsupportedGeometry {
        operation: "spline_bounds",
        reason,
    }) = &first
    else {
        return first;
    };
    if !matches!(
        reason.as_str(),
        "extremum enclosure did not reach requested precision"
            | "world extrema not representable within requested precision"
    ) || frame.origin == Vec3::new(0., 0., 0.)
        || !closed_survey_roof(b, geometry_tol)
    {
        return first;
    }

    // Project each true surface into the world axes before bounding it, but
    // apply the large world translation only once, to each final enclosure.
    // Rotating a precomputed local AABB would be conservative but not tight.
    let local_frame = Plane {
        origin: Vec3::new(0., 0., 0.),
        ..frame
    };
    let mut bounds = spline_bounds_in_frame(b, local_frame, extremum_error * 0.5)?;
    for (j, o) in vec_components(frame.origin).into_iter().enumerate() {
        (bounds.min_lo[j], bounds.min_hi[j]) =
            translated_extremum(bounds.min_lo[j], bounds.min_hi[j], o, extremum_error)?;
        (bounds.max_lo[j], bounds.max_hi[j]) =
            translated_extremum(bounds.max_lo[j], bounds.max_hi[j], o, extremum_error)?;
    }
    Ok(bounds)
}

fn closed_survey_roof(b: &BrepBodyV2, tol: f64) -> bool {
    let [shell] = b.shells.as_slice() else {
        return false;
    };
    if shell.kind != ShellKind::Outer || b.faces.len() != 6 || shell.faces.len() != 6 {
        return false;
    }
    let mut curved = b
        .faces
        .iter()
        .filter(|f| !matches!(f.surface, Surface3D::Plane { .. }));
    let Some(Face {
        surface: Surface3D::NurbsSurface { surface: s },
        ..
    }) = curved.next()
    else {
        return false;
    };
    // The generic planar bounds use each segment start as the corner.
    // Require exact UV closure in this stricter retry: tolerance-admitted
    // gaps must not make an authored line endpoint disappear.
    curved.next().is_none()
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .all(|f| {
                f.outer_loop.iter().chain(&f.inner_loops).all(|id| {
                    let Some(l) = b.loops.iter().find(|l| &l.id == id) else {
                        return false;
                    };
                    let lines: Option<Vec<_>> = l
                        .coedges
                        .iter()
                        .map(|id| match &b.coedges.iter().find(|c| &c.id == id)?.pcurve {
                            PCurve2D::Line { start, end, .. } => Some((*start, *end)),
                            _ => None,
                        })
                        .collect();
                    lines.is_some_and(|lines| {
                        !lines.is_empty()
                            && lines
                                .iter()
                                .zip(lines.iter().cycle().skip(1))
                                .all(|((_, end), (start, _))| end == start)
                    })
                })
            })
        && (s.num_u, s.num_v, s.control_points.len()) == (3, 3, 9)
        && super::roof_graph::bounded_rational_roof(
            s,
            s.control_points[6].pos.x,
            s.control_points[2].pos.y,
            tol,
        )
        .is_some()
}

fn sum_residual(a: f64, b: f64) -> (f64, f64) {
    // FastTwoSum: sorting makes the residual exact with IEEE-754 gradual underflow.
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    let rounded = large + small;
    (rounded, small - (rounded - large))
}

fn translated_extremum(
    lo: f64,
    hi: f64,
    origin: f64,
    error: f64,
) -> Result<(f64, f64), BrepV2Error> {
    let (a, ra) = sum_residual(lo, origin);
    let (z, rz) = sum_residual(hi, origin);
    let lower = if ra < 0. { a.next_down() } else { a };
    let upper = if rz > 0. { z.next_up() } else { z };
    let (width, rem) = sum_residual(upper, -lower);
    if lo > hi
        || !lower.is_finite()
        || !upper.is_finite()
        || lower > upper
        || !(width < error || (width == error && rem <= 0.))
    {
        return Err(unsupported(
            "spline_bounds",
            "world extrema not representable within requested precision",
        ));
    }
    Ok((lower, upper))
}

#[cfg(test)]
#[path = "measure_survey_roof_tests.rs"]
mod survey_roof_tests;

fn spline_bounds_in_frame(
    b: &BrepBodyV2,
    fr: Plane,
    extremum_error: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    let mut stack = vec![];
    let mut result = ExtremumBounds {
        min_lo: [f64::INFINITY; 3],
        min_hi: [f64::INFINITY; 3],
        max_lo: [f64::NEG_INFINITY; 3],
        max_hi: [f64::NEG_INFINITY; 3],
    };
    let update_witness = |r: &mut ExtremumBounds, p: [Iv; 3]| {
        for (j, x) in p.iter().enumerate() {
            r.min_hi[j] = r.min_hi[j].min(x.hi);
            r.max_lo[j] = r.max_lo[j].max(x.lo)
        }
    };
    for f in &b.faces {
        match &f.surface {
            Surface3D::NurbsSurface { surface: s } => {
                full_tensor_face(b, f, s, "spline_bounds")?;
                let controls = s
                    .control_points
                    .iter()
                    .map(|c| {
                        let p = world_iv(fr, c.pos);
                        [
                            p[0].scale(c.weight),
                            p[1].scale(c.weight),
                            p[2].scale(c.weight),
                            Iv::exact(c.weight),
                        ]
                    })
                    .collect();
                stack.extend(bezier_spans(s, controls)?.into_iter().map(|h| (h, 0)));
            }
            Surface3D::Plane { frame } => {
                // A verified graph partition's vertical wall lies on the
                // segments between its actual roof/constant top and bottom
                // boundaries. World affine extrema occur at those ends,
                // already enclosed by the complete top/floor cells.
                if super::boolean::height_partition::candidate(b) && frame.normal.z == 0. {
                    continue;
                }
                // UV corners, not just body vertices: validated coedge geometry
                // may differ from a vertex within modelling tolerance.
                for ring in uv_rings(b, f)? {
                    for uv in ring {
                        let local_coords = |a: f64, x: f64, y: f64| {
                            Iv::exact(a)
                                .plus(Iv::exact(x).scale(uv[0]))
                                .plus(Iv::exact(y).scale(uv[1]))
                        };
                        let (o, x, y) = (
                            vec_components(frame.origin),
                            vec_components(frame.x_axis),
                            vec_components(frame.y_axis),
                        );
                        let local: [Iv; 3] =
                            std::array::from_fn(|i| local_coords(o[i], x[i], y[i]));
                        let (o, x, y, z) = (
                            vec_components(fr.origin),
                            vec_components(fr.x_axis),
                            vec_components(fr.y_axis),
                            vec_components(fr.normal),
                        );
                        let q = std::array::from_fn(|i| {
                            Iv::exact(o[i])
                                .plus(local[0].scale(x[i]))
                                .plus(local[1].scale(y[i]))
                                .plus(local[2].scale(z[i]))
                        });
                        update_witness(&mut result, q);
                        for j in 0..3 {
                            result.min_lo[j] = result.min_lo[j].min(q[j].lo);
                            result.max_hi[j] = result.max_hi[j].max(q[j].hi);
                        }
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "spline_bounds",
                    "expected full tensor or line-trimmed plane",
                ))
            }
        }
    }
    let mut visited = 0;
    while let Some((node, depth)) = stack.pop() {
        visited += 1;
        if visited > 32768 || depth > 70 {
            return Err(unsupported(
                "spline_bounds",
                "extremum enclosure did not reach requested precision",
            ));
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (i, p) in node.controls.iter().enumerate() {
            let q = [
                p[0].deweight(p[3])?,
                p[1].deweight(p[3])?,
                p[2].deweight(p[3])?,
            ];
            for j in 0..3 {
                lo[j] = lo[j].min(q[j].lo);
                hi[j] = hi[j].max(q[j].hi);
            }
            let (a, z) = (i / node.nv, i % node.nv);
            if (a == 0 || a + 1 == node.nu) && (z == 0 || z + 1 == node.nv) {
                update_witness(&mut result, q)
            }
        }
        let ok = (0..3).all(|j| {
            (result.min_hi[j] - lo[j]).next_up() <= extremum_error
                && (hi[j] - result.max_lo[j]).next_up() <= extremum_error
        });
        if ok {
            for j in 0..3 {
                result.min_lo[j] = result.min_lo[j].min(lo[j]);
                result.max_hi[j] = result.max_hi[j].max(hi[j]);
            }
        } else {
            let (a, z) = node.split(depth % 2 == 0);
            stack.push((a, depth + 1));
            stack.push((z, depth + 1));
        }
    }
    if (0..3).any(|i| {
        !(result.min_hi[i] - result.min_lo[i]).is_finite()
            || !(result.max_hi[i] - result.max_lo[i]).is_finite()
            || (result.min_hi[i] - result.min_lo[i]).next_up() > extremum_error
            || (result.max_hi[i] - result.max_lo[i]).next_up() > extremum_error
    }) {
        return Err(unsupported(
            "spline_bounds",
            "world extrema not representable within requested precision",
        ));
    }
    Ok(result)
}

/// Closed interval enclosing the true surface area (model units squared).
/// The interval reflects numerical and analytic uncertainty; it is not a
/// mesh-area estimate or a claim that general curved area is elementary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaBounds {
    pub lower: f64,
    pub upper: f64,
}

impl Iv {
    pub(super) fn minus(self, b: Self) -> Self {
        Self {
            lo: (self.lo - b.hi).next_down(),
            hi: (self.hi - b.lo).next_up(),
        }
    }
    pub(super) fn times(self, b: Self) -> Self {
        let q = [
            self.lo * b.lo,
            self.lo * b.hi,
            self.hi * b.lo,
            self.hi * b.hi,
        ];
        // Overflow or NaN is rejected at the enclosure boundary.
        if !q.iter().all(|a| a.is_finite()) {
            return Self {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
            };
        }
        Self {
            lo: q.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
            hi: q
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        }
    }
}
fn interval_vec(p: Vec3) -> [Iv; 3] {
    vec_components(p).map(Iv::exact)
}
fn interval_cross(a: [Iv; 3], b: [Iv; 3]) -> [Iv; 3] {
    std::array::from_fn(|i| {
        a[(i + 1) % 3]
            .times(b[(i + 2) % 3])
            .minus(a[(i + 2) % 3].times(b[(i + 1) % 3]))
    })
}
pub(super) fn interval_norm(p: [Iv; 3]) -> Iv {
    let mut l: f64 = 0.;
    let mut h: f64 = 0.;
    for a in p {
        let min = if a.lo <= 0. && a.hi >= 0. {
            0.
        } else {
            a.lo.abs().min(a.hi.abs())
        };
        let max = a.lo.abs().max(a.hi.abs());
        l = (l + (min * min).next_down()).next_down();
        h = (h + (max * max).next_up()).next_up();
    }
    Iv {
        lo: l.max(0.).sqrt().next_down().max(0.),
        hi: h.sqrt().next_up(),
    }
}
fn binomial(n: usize, k: usize) -> u64 {
    let k = k.min(n - k);
    let mut x = 1;
    for i in 1..=k {
        x = x * (n + 1 - i) as u64 / i as u64;
    }
    x
}
fn bezier_product_weight(p: usize, i: usize, q: usize, j: usize) -> Iv {
    // Under degree limit all three integer coefficients convert exactly.
    let v = (binomial(p, i) * binomial(q, j)) as f64 / binomial(p + q, i + j) as f64;
    Iv {
        lo: v.next_down(),
        hi: v.next_up(),
    }
}
/// Polynomial Jacobian vector C = S_u × S_v represented as a tensor
/// Bernstein net on normalized UV. For any cell, Jensen gives the lower
/// bound |average(C)|, and the convex basis gives upper average(|C_i|).
/// Subdivision tightens both without tessellating the surface.
fn jacobian_hull(h: &Hull) -> Result<Hull, BrepV2Error> {
    let (p, q) = (h.nu - 1, h.nv - 1);
    if !(1..=10).contains(&p) || !(1..=10).contains(&q) {
        return Err(unsupported(
            "spline_area",
            "polynomial Jacobian degree exceeds budget",
        ));
    }
    let cp = |i: usize, j: usize| h.controls[i * (q + 1) + j];
    let mut data = vec![[Iv::exact(0.); 4]; 4 * p * q];
    for i in 0..p {
        for j in 0..=q {
            let u = std::array::from_fn(|k| cp(i + 1, j)[k].minus(cp(i, j)[k]).scale(p as f64));
            for l in 0..=p {
                for h in 0..q {
                    let v =
                        std::array::from_fn(|k| cp(l, h + 1)[k].minus(cp(l, h)[k]).scale(q as f64));
                    let cross = interval_cross(u, v);
                    let w = bezier_product_weight(p - 1, i, p, l).times(bezier_product_weight(
                        q,
                        j,
                        q - 1,
                        h,
                    ));
                    let c = &mut data[(i + l) * (2 * q) + j + h];
                    for k in 0..3 {
                        c[k] = c[k].plus(cross[k].times(w));
                    }
                }
            }
        }
    }
    Ok(Hull {
        nu: 2 * p,
        nv: 2 * q,
        controls: data,
    })
}
fn jacobian_area(h: &Hull) -> Iv {
    let mut mean = [Iv::exact(0.); 3];
    let mut upper = Iv::exact(0.);
    for p in &h.controls {
        let n = [p[0], p[1], p[2]];
        let norm = interval_norm(n);
        upper = upper.plus(norm);
        for i in 0..3 {
            mean[i] = mean[i].plus(n[i])
        }
    }
    let count = h.controls.len() as f64;
    let inv = Iv {
        lo: (1. / count).next_down(),
        hi: (1. / count).next_up(),
    };
    Iv {
        lo: interval_norm(mean.map(|i| i.times(inv))).lo,
        hi: upper.times(inv).hi,
    }
}
fn planar_area_interval(b: &BrepBodyV2, f: &Face, fr: Plane) -> Result<Iv, BrepV2Error> {
    let rings = uv_rings(b, f)?;
    let p = rings
        .first()
        .and_then(|r| r.first())
        .ok_or_else(|| unsupported("spline_area", "empty polygon"))?;
    let delta = |a: [f64; 2]| {
        [
            Iv::exact(a[0]).minus(Iv::exact(p[0])),
            Iv::exact(a[1]).minus(Iv::exact(p[1])),
        ]
    };
    let mut sum = Iv::exact(0.);
    for r in &rings {
        for (&a, &z) in r.iter().zip(r.iter().cycle().skip(1)) {
            let a = delta(a);
            let z = delta(z);
            sum = sum.plus(a[0].times(z[1]).minus(a[1].times(z[0])));
        }
    }
    let k = if f.orientation == Orientation::Reversed {
        -0.5
    } else {
        0.5
    };
    Ok(sum.scale(k).times(interval_norm(interval_cross(
        interval_vec(fr.x_axis),
        interval_vec(fr.y_axis),
    ))))
}
fn bounded_roof_area(
    width: f64,
    depth: f64,
    eave: f64,
    center: f64,
    weight: f64,
    budget: f64,
) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let one = exact(1.);
    let slope = exact(center).minus(exact(eave)).scale(weight);
    let footprint = exact(width).times(exact(depth));
    // Sterbenz: weight minus one is exact on the certified interval.
    let delta = weight - 1.;
    if !budget.is_finite() || budget < footprint.hi * (128. * f64::EPSILON) {
        return Err(unsupported(
            OP,
            "requested rational area precision cannot be represented",
        ));
    }
    // The norm is symmetric about both midlines. On the reflected quarter
    // x=2|u-1/2|, y=2|v-1/2|, area's factor 4 cancels the Jacobian 1/4.
    // With a=x²,b=y², f=(1-a)(1-b)/4, D=1+delta*f and
    // Q=1+delta*(1+a+b-3ab)/4, the exact cross-vector (up to signs)
    // is (depth*s*|f_u|, width*s*|f_v|, width*depth*Q)/D³.
    // Ranges below use interval arithmetic on each whole dyadic cell, not
    // sample quadrature. Q's bilinear extrema over a,b occur at corners.
    let q = |a: f64, b: f64| {
        one.plus(exact(a))
            .plus(exact(b))
            .minus(exact(a).times(exact(b)).scale(3.))
            .scale(0.25 * delta)
            .plus(one)
    };
    for pow in 4..=10 {
        let n = 1_u32 << pow;
        let inv = 1. / f64::from(n);
        let block = inv * inv; // exact dyadic cell area
        let cells = (0..n)
            .map(|i| {
                let x = Iv {
                    lo: f64::from(i) * inv,
                    hi: f64::from(i + 1) * inv,
                };
                let a = x.times(x);
                (x, a, one.minus(a))
            })
            .collect::<Vec<_>>();
        let mut result = exact(0.);
        for &(x, a, ax) in &cells {
            let mut row = exact(0.);
            for &(y, b, by) in &cells {
                let f = ax.times(by).scale(0.25);
                let den = one.plus(f.scale(delta));
                let den = Iv {
                    lo: den.lo.max(0.875),
                    hi: den.hi.min(1.125),
                };
                let den3 = den.times(den).times(den);
                let corners = [q(a.lo, b.lo), q(a.lo, b.hi), q(a.hi, b.lo), q(a.hi, b.hi)];
                let norm_factor = Iv {
                    lo: corners
                        .iter()
                        .map(|c| c.lo)
                        .fold(f64::INFINITY, f64::min)
                        .max(0.75),
                    hi: corners
                        .iter()
                        .map(|c| c.hi)
                        .fold(f64::NEG_INFINITY, f64::max)
                        .min(1.25),
                };
                let len = interval_norm([
                    slope.times(x.times(by)).scale(depth),
                    slope.times(y.times(ax)).scale(width),
                    footprint.times(norm_factor),
                ]);
                let bound = len.deweight(den3).map_err(|_| {
                    unsupported(OP, "rational area Jacobian interval not representable")
                })?;
                row = row.plus(bound.scale(block));
            }
            result = result.plus(row);
        }
        if result.lo.is_finite()
            && result.hi.is_finite()
            && (result.hi - result.lo).next_up() <= budget
        {
            return Ok(result);
        }
    }
    Err(unsupported(
        OP,
        "rational roof area enclosure exceeded subdivision budget",
    ))
}

fn rational_panel_bound(h: &Hull, w: Iv, weight_v: bool) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let divide = |a: Iv, b: Iv| {
        a.deweight(b)
            .map_err(|_| unsupported(OP, "cannot enclose the canopy area denominator"))
    };
    let m = jacobian_area(h);
    let baseline = divide(m, w.times(w).times(w))?;
    let c = Iv::exact(w.lo + 0.5 * (w.hi - w.lo));
    let d = divide(w, c)?.minus(Iv::exact(1.));
    let r = d.lo.abs().max(d.hi.abs());
    if r > 0.25 {
        return Ok(baseline);
    }
    // Approximate the denominator as a *polynomial with a proven error*,
    // not with point samples. Around the exact f64 center c,
    // W^-3 = (4-3W/c)/c^3 + error, |error|<=6r^2/(c^3(1-r)^5).
    // The polynomial stays positive for r<=1/4, so its product with N
    // is eligible for the same Bernstein mean-norm enclosures.
    let c3 = c.times(c).times(c);
    let one_minus_r = Iv::exact(1.).minus(Iv::exact(r));
    let d2 = one_minus_r.times(one_minus_r);
    let err = divide(
        Iv::exact(r).times(Iv::exact(r)).scale(6.),
        c3.times(d2).times(d2).times(one_minus_r),
    )?
    .hi;
    let mut p = [Iv::exact(0.); 5];
    for (j, a) in p.iter_mut().enumerate() {
        *a = divide(
            Iv::exact(4.)
                .minus(divide(h.controls[if weight_v { j } else { j * h.nv }][3], c)?.scale(3.)),
            c3,
        )?;
    }
    let nu = h.nu + if weight_v { 0 } else { 4 };
    let nv = h.nv + if weight_v { 4 } else { 0 };
    let mut controls = vec![[Iv::exact(0.); 4]; nu * nv];
    for u in 0..h.nu {
        for v in 0..h.nv {
            let index = if weight_v { v } else { u };
            for (j, &pj) in p.iter().enumerate() {
                let factor = pj.times(bezier_product_weight(4, index, 4, j));
                let dest = if weight_v {
                    u * nv + v + j
                } else {
                    (u + j) * nv + v
                };
                let n = &h.controls[u * h.nv + v];
                for k in 0..3 {
                    controls[dest][k] = controls[dest][k].plus(n[k].times(factor));
                }
            }
        }
    }
    let value = jacobian_area(&Hull { nu, nv, controls });
    let margin = Iv::exact(m.hi).scale(err).hi;
    Ok(Iv {
        lo: baseline.lo.max((value.lo - margin).next_down()),
        hi: baseline.hi.min((value.hi + margin).next_up()),
    })
}

fn bounded_rational_canopy_area(s: &crate::NurbsSurface, budget: f64) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let raw = std::array::from_fn::<_, 3, _>(|i| s.control_points[i].weight);
    let normalizer = raw.into_iter().fold(0.0, f64::max);
    let mut w = [exact(0.); 3];
    for (i, value) in raw.into_iter().enumerate() {
        if s.control_points[i + 3].weight != value {
            return Err(unsupported(
                OP,
                "weighted canopy rails do not share weights",
            ));
        }
        w[i] = exact(value)
            .deweight(exact(normalizer))
            .map_err(|_| unsupported(OP, "cannot normalize canopy weights"))?;
    }
    let p: [[Iv; 3]; 6] = std::array::from_fn(|i| interval_vec(s.control_points[i].pos));
    let difference =
        |a: usize, b: usize| std::array::from_fn::<_, 3, _>(|j| p[b][j].minus(p[a][j]));
    let ruling = std::array::from_fn::<_, 3, _>(|i| difference(i, i + 3).map(|x| x.times(w[i])));
    let derivative = |i| {
        [
            difference(i, i + 1).map(|x| x.times(w[0]).times(w[1]).scale(2.)),
            difference(i, i + 2).map(|x| x.times(w[0]).times(w[2])),
            difference(i + 1, i + 2).map(|x| x.times(w[1]).times(w[2]).scale(2.)),
        ]
    };
    // With normalized station t, C=(A+uR)/W, where A and R are
    // weighted quadratic point/offset polynomials and W is the common
    // denominator. C_u × C_t = N/W^3 with N = R × ((1-u)H0+uH1),
    // H_i=(A_i'W-A_i W') a quadratic with the three pairwise differences
    // above. Elevate W to degree four to split it together with N, without
    // swapping any authored U/V direction or using a sampled metric.
    let mut controls = vec![[exact(0.); 4]; 10];
    for side in 0..2 {
        let h = derivative(side * 3);
        for i in 0..3 {
            for j in 0..3 {
                let factor = bezier_product_weight(2, i, 2, j);
                let c = &mut controls[side * 5 + i + j];
                let cross = interval_cross(ruling[i], h[j]);
                for k in 0..3 {
                    c[k] = c[k].plus(cross[k].times(factor));
                }
                c[3] = c[3].plus(w[i].times(factor));
            }
        }
    }
    integrate_rational_hull(
        Hull {
            nu: 2,
            nv: 5,
            controls,
        },
        true,
        budget,
    )
}

fn ruled_strip_panel_area(s: &crate::NurbsSurface, budget: f64) -> Result<Iv, BrepV2Error> {
    // Integrate the same complete rectangle after exchanging chart axes;
    // the Jacobian norm and exact positive weights are unchanged.
    let p = [0, 2, 4, 1, 3, 5].map(|i| s.control_points[i]);
    let evaluation_order =
        crate::NurbsSurface::new(1, 2, s.knots_v.clone(), s.knots_u.clone(), 2, 3, p.to_vec())?;
    bounded_rational_canopy_area(&evaluation_order, budget)
}

fn integrate_rational_hull(initial: Hull, weight_v: bool, budget: f64) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let floor = jacobian_area(&initial).lo;
    if !budget.is_finite() || budget < floor * (128. * f64::EPSILON) {
        return Err(unsupported(
            OP,
            "requested rational patch area precision cannot be represented",
        ));
    }
    let mut stack = vec![(initial, 0, 1.)];
    let mut area = Iv::exact(0.);
    let mut count = 0;
    while let Some((h, depth, factor)) = stack.pop() {
        count += 1;
        if count > 262_144 || depth >= 60 {
            return Err(unsupported(
                OP,
                "rational patch area exceeded subdivision budget",
            ));
        }
        let den = Iv {
            lo: h
                .controls
                .iter()
                .map(|c| c[3].lo)
                .fold(f64::INFINITY, f64::min),
            hi: h
                .controls
                .iter()
                .map(|c| c[3].hi)
                .fold(f64::NEG_INFINITY, f64::max),
        };
        let v = rational_panel_bound(&h, den, weight_v)?;
        if v.lo.is_finite() && v.hi.is_finite() && (v.hi - v.lo).next_up() <= budget {
            area = area.plus(v.scale(factor));
        } else {
            // A revolution reduces to one parameter. Tensor patches keep
            // the existing split sequence, favoring a V-varying weight axis.
            let (a, b) = h.split(
                h.nv == 1
                    || if weight_v {
                        depth % 3 == 2
                    } else {
                        depth % 2 == 0
                    },
            );
            stack.push((b, depth + 1, factor * 0.5));
            stack.push((a, depth + 1, factor * 0.5));
        }
    }
    Ok(area)
}

fn rational_loft_area(s: &crate::NurbsSurface, budget: f64) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let raw = [
        s.control_points[0].weight,
        s.control_points[3].weight,
        s.control_points[6].weight,
    ];
    let max = raw.into_iter().fold(0.0, f64::max);
    let mut w = [exact(0.); 3];
    for i in 0..3 {
        w[i] = exact(raw[i])
            .deweight(exact(max))
            .map_err(|_| unsupported(OP, "cannot normalize loft weights"))?;
    }
    let p = std::array::from_fn::<_, 9, _>(|i| interval_vec(s.control_points[i].pos));
    let d = |a: usize, b: usize| std::array::from_fn::<_, 3, _>(|j| p[b][j].minus(p[a][j]));
    let hu = |i, j| match i {
        0 => d(j, 3 + j).map(|x| x.times(w[0]).times(w[1]).scale(2.)),
        1 => d(j, 6 + j).map(|x| x.times(w[0]).times(w[2])),
        _ => d(3 + j, 6 + j).map(|x| x.times(w[1]).times(w[2]).scale(2.)),
    };
    let av = |i, j| d(3 * i + j, 3 * i + j + 1).map(|x| x.times(w[i]).scale(2.));
    // W(U) is independent of V. Q=(A_u W-A W_u)×A_v is bidegree
    // (4,3); the U-derivative numerator is only quadratic because the
    // cubic terms cancel. The analytic cross-product is Q/W³.
    let mut controls = vec![[exact(0.); 4]; 20];
    for i in 0..3 {
        for k in 0..3 {
            let u = bezier_product_weight(2, i, 2, k);
            for j in 0..3 {
                let h = hu(i, j);
                for l in 0..2 {
                    let a = av(k, l);
                    let uv = u.times(bezier_product_weight(2, j, 1, l));
                    let c = &mut controls[(i + k) * 4 + j + l];
                    let n = interval_cross(h, a);
                    for x in 0..3 {
                        c[x] = c[x].plus(n[x].times(uv));
                    }
                }
            }
        }
    }
    // Elevate W from degree two to four by multiplying by the Bernstein
    // constant one, and copy it across V so the same split tracks W and Q.
    let mut w4 = [exact(0.); 5];
    for i in 0..3 {
        for j in 0..3 {
            w4[i + j] = w4[i + j].plus(w[i].times(bezier_product_weight(2, i, 2, j)));
        }
    }
    for (i, w) in w4.into_iter().enumerate() {
        for j in 0..4 {
            controls[i * 4 + j][3] = w;
        }
    }
    integrate_rational_hull(
        Hull {
            nu: 5,
            nv: 4,
            controls,
        },
        false,
        budget,
    )
}

/// Certified area and world area-centroid of an exact trimmed affine sheet.
/// The centroid is for the remaining surface, not for a closed solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AffineSheetBounds {
    pub area: AreaBounds,
    pub centroid_lower: [f64; 3],
    pub centroid_upper: [f64; 3],
}

// Normalize only numerical integration coordinates. Do not modify
// authoritative UVs, edge directions, support control net or placement.
fn affine_sheet_integrals(
    b: &BrepBodyV2,
    f: &Face,
    chart: &super::affine_trim::Chart,
) -> Result<(Iv, [Iv; 2], Iv), BrepV2Error> {
    const OP: &str = "affine_sheet";
    let i = Iv::exact;
    let spans = [f.domain.u, f.domain.v];
    let chart_uv = |p: [f64; 2]| -> Result<[Iv; 2], BrepV2Error> {
        let component = |k: usize| {
            let d = i(spans[k].max).minus(i(spans[k].min));
            i(p[k])
                .minus(i(spans[k].min))
                .deweight(d)
                .map_err(|_| unsupported(OP, "unrepresentable spline parameter interval"))
        };
        Ok([component(0)?, component(1)?])
    };
    let mut twice = i(0.);
    let mut n = [i(0.); 2];
    let sign = if f.orientation == Orientation::Forward {
        1.
    } else {
        -1.
    };
    for (j, ring) in trims(b, f)?.into_iter().enumerate() {
        let mut d_ring = i(0.);
        // Geometry validation permits a tolerance between adjacent UV
        // witnesses. Exact integration must not silently bridge that gap.
        for (c, next) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (
                PCurve2D::Line { start, end, .. },
                PCurve2D::Line {
                    start: next_start, ..
                },
            ) = (*c, *next)
            else {
                return Err(unsupported(
                    OP,
                    "affine sheet integrals require straight UV trim segments",
                ));
            };
            if end != next_start {
                return Err(unsupported(
                    OP,
                    "affine sheet trim is not exactly closed in UV",
                ));
            }
            let (u, v) = (chart_uv(*start)?, chart_uv(*end)?);
            let c = u[0].times(v[1]).minus(v[0].times(u[1])).scale(sign);
            d_ring = d_ring.plus(c);
            for j in 0..2 {
                n[j] = n[j].plus(u[j].plus(v[j]).times(c));
            }
        }
        if if j == 0 {
            d_ring.lo <= 0.
        } else {
            d_ring.hi >= 0.
        } {
            return Err(unsupported(
                OP,
                "affine sheet exterior or cutout winding could not be certified",
            ));
        }
        twice = twice.plus(d_ring);
    }
    if !twice.lo.is_finite() || !twice.hi.is_finite() || twice.lo <= 0. {
        return Err(unsupported(
            OP,
            "net trimmed area cannot be proved positive",
        ));
    }
    let j = interval_norm(interval_cross(
        interval_vec(chart.du),
        interval_vec(chart.dv),
    ));
    let area = twice.scale(0.5).times(j);
    Ok((area, n, twice))
}

/// Absolute error budgets bound the area interval in m² and each world coordinate in m.
/// Unsupported shapes, extremely narrow annuli and world-coordinate
/// precision loss fail closed rather than returning a sampled centroid.
pub fn affine_sheet_bounds(
    b: &BrepBodyV2,
    geometry_tol: f64,
    area_error: f64,
    centroid_error: f64,
) -> Result<AffineSheetBounds, BrepV2Error> {
    const OP: &str = "affine_sheet";
    for (v, field) in [
        (area_error, "area_error"),
        (centroid_error, "centroid_error"),
    ] {
        if !v.is_finite() || v <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field,
                reason: "must be finite and positive".into(),
            });
        }
    }
    super::validate::validate(b, geometry_tol)?;
    let [f] = b.faces.as_slice() else {
        return Err(unsupported(OP, "requires one affine trimmed sheet"));
    };
    let chart = super::affine_trim::open_with_hole(b, f).ok_or_else(|| {
        unsupported(
            OP,
            "requires exactly affine quadratic support with polygonal holes",
        )
    })?;
    let (area, n, twice) = affine_sheet_integrals(b, f, &chart)?;
    let denom = twice.scale(3.);
    let a = n[0]
        .deweight(denom)
        .map_err(|_| unsupported(OP, "unrepresentable chart centroid"))?;
    let c = n[1]
        .deweight(denom)
        .map_err(|_| unsupported(OP, "unrepresentable chart centroid"))?;
    let (o, u, v) = (
        interval_vec(chart.frame.origin),
        interval_vec(chart.du),
        interval_vec(chart.dv),
    );
    let local = std::array::from_fn::<_, 3, _>(|j| o[j].plus(u[j].times(a)).plus(v[j].times(c)));
    let f = b.placement.frame();
    let (o, x, y, z) = (
        interval_vec(f.origin),
        interval_vec(f.x_axis),
        interval_vec(f.y_axis),
        interval_vec(f.normal),
    );
    let world = std::array::from_fn::<_, 3, _>(|j| {
        o[j].plus(x[j].times(local[0]))
            .plus(y[j].times(local[1]))
            .plus(z[j].times(local[2]))
    });
    let width = |q: Iv| (q.hi - q.lo).next_up();
    if !area.lo.is_finite()
        || !area.hi.is_finite()
        || area.lo <= 0.
        || width(area) > area_error
        || world
            .iter()
            .any(|q| !q.lo.is_finite() || !q.hi.is_finite() || width(*q) > centroid_error)
    {
        return Err(unsupported(
            OP,
            "requested affine sheet measurement precision cannot be represented",
        ));
    }
    Ok(AffineSheetBounds {
        area: AreaBounds {
            lower: area.lo,
            upper: area.hi,
        },
        centroid_lower: world.map(|q| q.lo),
        centroid_upper: world.map(|q| q.hi),
    })
}

fn bounded_revolution_area(
    curve: &crate::NurbsCurve,
    origin: Vec3,
    axis: Vec3,
    angle: f64,
    budget: f64,
) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let p = &curve.control_points;
    if curve.degree != 2
        || p.len() != 3
        || axis != Vec3::unit_z()
        || p.iter().any(|q| q.pos.x <= origin.x || q.pos.y != origin.y)
        || p.windows(2).any(|q| q[1].pos.z <= q[0].pos.z)
    {
        return Err(unsupported(
            OP,
            "expected a complete off-axis quadratic revolved sheet",
        ));
    }
    let exact = Iv::exact;
    let max = p.iter().map(|q| q.weight).fold(0.0, f64::max);
    let mut w = [exact(0.); 3];
    for i in 0..3 {
        w[i] = exact(p[i].weight)
            .deweight(exact(max))
            .map_err(|_| unsupported(OP, "cannot normalize revolve weights"))?;
    }
    let radial =
        std::array::from_fn::<_, 3, _>(|i| exact(p[i].pos.x).minus(exact(origin.x)).times(w[i]));
    let diff = |i: usize, j: usize, k: f64| {
        let factor = w[i].times(w[j]).scale(k);
        [
            exact(p[j].pos.x).minus(exact(p[i].pos.x)).times(factor),
            exact(p[j].pos.z).minus(exact(p[i].pos.z)).times(factor),
        ]
    };
    let h = [diff(0, 1, 2.), diff(0, 2, 1.), diff(1, 2, 2.)];
    // With normalized meridian parameter t, r=R/W and z=Z/W;
    // the exact sheet area is θ ∫ ||R (R′W−RW′, Z′W−ZW′)||/W³ dt.
    // The pairwise vectors above are the degree-two derivative numerator
    // coefficients. Product with the positive radius numerator has degree
    // four; elevate W to that degree as well. Normalizing the knot span
    // changes derivative and integration measure by reciprocal factors.
    let mut controls = vec![[exact(0.); 4]; 5];
    for i in 0..3 {
        for j in 0..3 {
            let factor = bezier_product_weight(2, i, 2, j);
            let c = &mut controls[i + j];
            let a = radial[i].times(factor);
            for k in 0..2 {
                c[k] = c[k].plus(a.times(h[j][k]));
            }
            c[3] = c[3].plus(w[i].times(factor));
        }
    }
    let full = Iv {
        lo: TAU.next_down(),
        hi: TAU.next_up(),
    };
    // Keep the full-turn enclosure (including its bit pattern) unchanged.
    // A partial enclosure contains both the stored binary angle and the
    // ideal cardinal angle. The rest of the integral is unchanged.
    let turn = if angle == TAU {
        full
    } else {
        let fraction = if angle == FRAC_PI_2 {
            0.25
        } else if angle == PI {
            0.5
        } else if angle == PI + FRAC_PI_2 {
            0.75
        } else {
            return Err(unsupported(OP, "unsupported revolution area interval"));
        };
        let ideal = full.scale(fraction);
        Iv {
            lo: ideal.lo.min(angle),
            hi: ideal.hi.max(angle),
        }
    };
    let share = (budget / turn.hi).next_down();
    let area = integrate_rational_hull(
        Hull {
            nu: 5,
            nv: 1,
            controls,
        },
        false,
        share,
    )?;
    Ok(area.times(turn))
}

/// Enclose the area of certified polynomial tensor faces, the bounded
/// rational roof, ruled canopy, three-station loft and planar companions,
/// plus a bounded cardinal-angle revolution. Unsupported shapes or precision fail closed.
pub fn spline_area_bounds(
    b: &BrepBodyV2,
    geometry_tol: f64,
    area_error: f64,
) -> Result<AreaBounds, BrepV2Error> {
    if !area_error.is_finite() || area_error <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "area_error",
            reason: "must be positive and finite".into(),
        });
    }
    if let Some(proof) = super::validate::weighted_closed_ridge_certificate(b, geometry_tol) {
        return closed_ridge_rational_area::closed_ridge_rational_area_bounds(proof?, area_error);
    }
    super::validate::validate(b, geometry_tol)?;
    let mut total = Iv::exact(0.);
    let mut budget = 0usize;
    let share = 0.75 * area_error / b.faces.len() as f64;
    for f in &b.faces {
        if let Some(chart) = super::affine_trim::open_with_hole(b, f) {
            total = total.plus(affine_sheet_integrals(b, f, &chart)?.0);
            continue;
        }
        match &f.surface {
            Surface3D::Plane { frame } => {
                if super::boolean::height_partition::candidate(b) && frame.normal.z == 0. {
                    total = total.plus(super::boolean::height_partition::wall_area(b,f)?);
                    continue;
                }
                total = total.plus(planar_area_interval(b, f, *frame)?);
            }
            Surface3D::RevolvedSurface {
                profile: Curve3D::NurbsCurve { curve },
                axis_origin,
                axis_direction,
            } if b.faces.len() == 1
                && b.shells.len() == 1
                && b.shells[0].kind == ShellKind::Open
                && f.domain.v.min == 0.
                && [FRAC_PI_2, PI, PI + FRAC_PI_2, TAU].contains(&f.domain.v.max) =>
            {
                total = total.plus(bounded_revolution_area(
                    curve,
                    *axis_origin,
                    *axis_direction,
                    f.domain.v.max,
                    share,
                )?);
            }
            Surface3D::NurbsSurface { surface: s } => {
                if super::validate::ruled_strip_target(b) {
                    total = total.plus(ruled_strip_panel_area(s, share)?);
                    continue;
                }
                full_tensor_face(b, f, s, "spline_area")?;
                if !s
                    .control_points
                    .iter()
                    .all(|p| p.weight == s.control_points[0].weight)
                {
                    if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 2, 3)
                        && ((b.faces.len() == 1
                            && b.shells.len() == 1
                            && b.shells[0].kind == ShellKind::Open)
                            || super::section_sweep::candidate(b))
                    {
                        total = total.plus(bounded_rational_canopy_area(s, share)?);
                        continue;
                    }
                    if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 2, 3)
                        && b.faces.len() == 1
                        && b.shells.len() == 1
                        && b.shells[0].kind == ShellKind::Open
                    {
                        super::sweep_extrude::validate_three_station_rational_loft(
                            s,
                            geometry_tol,
                        )?;
                        total = total.plus(rational_loft_area(s, share)?);
                        continue;
                    }
                    if b.faces.len() != 6
                        || b.faces
                            .iter()
                            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
                            .count()
                            != 5
                        || (s.num_u, s.num_v, s.control_points.len()) != (3, 3, 9)
                    {
                        return Err(unsupported("spline_area", "unsupported rational Jacobian"));
                    }
                    let (width, depth) = (s.control_points[6].pos.x, s.control_points[2].pos.y);
                    let (eave, center, weight) =
                        super::roof_graph::bounded_rational_roof(s, width, depth, geometry_tol)
                            .ok_or_else(|| {
                                unsupported("spline_area", "uncertified rational roof")
                            })?;
                    total = total.plus(bounded_roof_area(
                        width,
                        depth,
                        eave,
                        center,
                        weight,
                        0.75 * area_error,
                    )?);
                    continue;
                }
                let controls = s
                    .control_points
                    .iter()
                    .map(|p| {
                        let v = interval_vec(p.pos);
                        [v[0], v[1], v[2], Iv::exact(1.)]
                    })
                    .collect();
                let spans = bezier_spans(s, controls)?;
                let share = share / spans.len() as f64;
                let mut stack = spans
                    .iter()
                    .map(|h| Ok((jacobian_hull(h)?, 0, 1.)))
                    .collect::<Result<Vec<_>, BrepV2Error>>()?;
                while let Some((h, depth, mult)) = stack.pop() {
                    budget += h.controls.len();
                    if budget > 4_000_000 || depth >= 64 {
                        return Err(unsupported(
                            "spline_area",
                            "area enclosure exceeded subdivision budget",
                        ));
                    }
                    let a = jacobian_area(&h);
                    if !a.lo.is_finite() || !a.hi.is_finite() {
                        return Err(unsupported("spline_area", "nonfinite Jacobian enclosure"));
                    }
                    if (a.hi - a.lo).next_up() <= share {
                        total = total.plus(a.scale(mult));
                    } else {
                        let (l, r) = h.split(depth % 2 == 0);
                        stack.push((l, depth + 1, 0.5 * mult));
                        stack.push((r, depth + 1, 0.5 * mult));
                    }
                }
            }
            _ => {
                return Err(unsupported(
                    "spline_area",
                    "expected polynomial tensor patch or planar companion",
                ))
            }
        }
    }
    if !total.lo.is_finite()
        || !total.hi.is_finite()
        || total.lo <= 0.
        || total.hi < total.lo
        || (total.hi - total.lo).next_up() > area_error
    {
        return Err(unsupported(
            "spline_area",
            "requested area precision cannot be represented",
        ));
    }
    Ok(AreaBounds {
        lower: total.lo,
        upper: total.hi,
    })
}

/// Boehm knot insertion with outward-rounded weights and homogeneous
/// controls, repeated to Bezier multiplicity in each axis. No fitted
/// samples and no change to the authoritative knot vectors.
fn bezier_spans(s: &crate::NurbsSurface, controls: Vec<Hbox>) -> Result<Vec<Hull>, BrepV2Error> {
    if s.num_u.checked_mul(s.num_v) != Some(controls.len())
        || controls.is_empty()
        || controls.len() > 16_384
    {
        return Err(unsupported(
            "Bezier span extraction",
            "invalid or excessive tensor control net",
        ));
    }
    let mut net = Hull {
        nu: s.num_u,
        nv: s.num_v,
        controls,
    };
    let mut work = 0;
    for (along_u, p, orig) in [
        (true, s.degree_u, &s.knots_u),
        (false, s.degree_v, &s.knots_v),
    ] {
        let mut knots = orig.clone();
        let n = if along_u { net.nu } else { net.nv };
        if p == 0
            || p > 24
            || n <= p
            || n + p + 1 != knots.len()
            || !knots[..=p].iter().all(|v| *v == knots[0])
            || !knots[n..].iter().all(|v| *v == knots[n])
        {
            return Err(unsupported(
                "Bezier span extraction",
                "requires clamped continuous knot axes",
            ));
        }
        let mut inner = knots[p + 1..n].to_vec();
        inner.dedup();
        for t in inner {
            let mut k = knots.partition_point(|a| *a <= t) - 1;
            let mut mult = k + 1 - knots.partition_point(|a| *a < t);
            if mult > p || t <= knots[p] || t >= knots[knots.len() - p - 1] {
                return Err(unsupported("Bezier span extraction", "over-saturated knot"));
            }
            while mult < p {
                let (nu, nv) = (
                    net.nu + usize::from(along_u),
                    net.nv + usize::from(!along_u),
                );
                work += nu * nv;
                if nu * nv > 65536 || work > 2_000_000 {
                    return Err(unsupported(
                        "Bezier span extraction",
                        "knot insertion budget",
                    ));
                }
                let mut next = Vec::with_capacity(nu * nv);
                for i in 0..nu {
                    for j in 0..nv {
                        let z = if along_u { i } else { j };
                        let old = |index: usize| {
                            net.controls[if along_u {
                                index * net.nv + j
                            } else {
                                i * net.nv + index
                            }]
                        };
                        let c = if z <= k - p {
                            old(z)
                        } else if z > k - mult {
                            old(z - 1)
                        } else {
                            let a = Iv::exact(t)
                                .minus(Iv::exact(knots[z]))
                                .deweight(Iv::exact(knots[z + p]).minus(Iv::exact(knots[z])))?;
                            // Relative knot weight is known to lie in [0,1].
                            let a = Iv {
                                lo: a.lo.max(0.),
                                hi: a.hi.min(1.),
                            };
                            let b = Iv::exact(1.).minus(a);
                            let (l, r) = (old(z - 1), old(z));
                            std::array::from_fn(|h| {
                                let c = l[h].times(b).plus(r[h].times(a));
                                Iv {
                                    lo: c.lo.max(l[h].lo.min(r[h].lo)),
                                    hi: c.hi.min(l[h].hi.max(r[h].hi)),
                                }
                            })
                        };
                        next.push(c);
                    }
                }
                net = Hull {
                    nu,
                    nv,
                    controls: next,
                };
                knots.insert(k + 1, t);
                k += 1;
                mult += 1;
            }
        }
    }
    let (p, q) = (s.degree_u, s.degree_v);
    if (net.nu - 1) % p != 0 || (net.nv - 1) % q != 0 {
        return Err(unsupported(
            "Bezier span extraction",
            "incomplete span refinement",
        ));
    }
    let mut spans = vec![];
    for i in (0..net.nu - 1).step_by(p) {
        for j in (0..net.nv - 1).step_by(q) {
            let mut controls = Vec::with_capacity((p + 1) * (q + 1));
            for u in i..=i + p {
                for v in j..=j + q {
                    controls.push(net.controls[u * net.nv + v]);
                }
            }
            spans.push(Hull {
                nu: p + 1,
                nv: q + 1,
                controls,
            });
        }
    }
    Ok(spans)
}

/// Nominal quarter-circle certification uses an exact, stored f64 control
/// equivalence, not a distance fit. In each radial plane, write coordinates
/// relative to O as P0=R e0, P1=R(e0+e1), P2=R e1 with orthogonal unit
/// signed coordinate axes. With B_i the quadratic Bernstein polynomials,
/// homogeneous control weights (1, sqrt(1/2), 1) give
/// Nx²+Ny²=R²D² identically: set a=1-t, b=t, then
/// Nx/R=a²+sqrt(2)ab, Ny/R=b²+sqrt(2)ab and
/// D=a²+sqrt(2)ab+b². Axial weights repeat, so the net is a straight
/// orthogonal translation of that entire circle segment, not a loft fit.
///
/// sqrt(1/2) is irrational. Require exactly the canonical rounded constant;
/// do not accept any nearby coefficient via geometric tolerance. To bound
/// encoding error, let C=(B0 P0+w B1 P1+B2 P2)/D. Then
/// dC/dw=B1[B0(P1-P0)+B2(P1-P2)]/D². On the weight rounding interval
/// D>=1/2, |dC/dw|<=2R and |d²C/(dt dw)|<=28R. Thus the true stored
/// radius (a monotone polar arc) differs by at most 2R*|delta w| at any
/// angle, and curved length by at most 28R*|delta w|, where |delta w|
/// <=2^-54. Sector area and radial moment follow the squared/cubed
/// radial bounds. This is a roundoff-scale representation error, not
/// a claimed real-arithmetic identity for a dyadic approximation to sqrt(1/2).
struct RightQuarterSector {
    center: Vec3,
    e0: Vec3,
    e1: Vec3,
    axial: Vec3,
    radius: f64,
    height: f64,
}

impl RightQuarterSector {
    fn properties(&self, b: &BrepBodyV2) -> Result<MassProperties, BrepV2Error> {
        let Self {
            center,
            e0,
            e1,
            axial,
            radius: r,
            height: h,
        } = *self;
        let o = b.placement.world_vector(center)?;
        let x = b.placement.world_vector(e0)?;
        let y = b.placement.world_vector(e1)?;
        let d = b.placement.world_vector(axial)?;
        let max = |a: f64, c: f64| {
            if a >= 0. && c >= 0. {
                r * a.hypot(c)
            } else {
                r * a.max(c).max(0.)
            }
        };
        let lower = Vec3::new(-max(-x.x, -y.x), -max(-x.y, -y.y), -max(-x.z, -y.z));
        let upper = Vec3::new(max(x.x, y.x), max(x.y, y.y), max(x.z, y.z));
        let dlo = Vec3::new(d.x.min(0.), d.y.min(0.), d.z.min(0.));
        let dhi = Vec3::new(d.x.max(0.), d.y.max(0.), d.z.max(0.));
        let cap = (PI / 4.) * r * r;
        let budget = r.min(h).mul_add(1e-6, 0.).min(1e-6);
        checked(
            2. * cap + h * r * (2. + FRAC_PI_2),
            cap * h,
            placed(o, (x + y) * (r * (4. / (3. * PI))) + d * 0.5, budget)?,
            placed(o, lower + dlo, budget)?,
            placed(o, upper + dhi, budget)?,
        )
    }
}

/// Only used after the shared manifold and orientation validator has
/// succeeded. This narrower certificate requires exact correspondence
/// across every cap/wall, despite the validator's usual fit tolerance.
fn right_quarter_sector(b: &BrepBodyV2) -> Option<RightQuarterSector> {
    use std::f64::consts::FRAC_1_SQRT_2 as W;
    if (
        b.shells.len(),
        b.faces.len(),
        b.edges.len(),
        b.vertices.len(),
    ) != (1, 5, 9, 6)
        || b.shells[0].kind != ShellKind::Outer
    {
        return None;
    }
    let f = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))?;
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return None;
    };
    let clamped = |p: ParameterRange| [p.min, p.min, p.min, p.max, p.max, p.max];
    let (u, v) = (f.domain.u, f.domain.v);
    if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (2, 1, 3, 2)
        || s.knots_u.as_slice() != clamped(u)
        || s.knots_v.as_slice() != [v.min, v.min, v.max, v.max]
        || !s
            .control_points
            .iter()
            .map(|p| p.weight)
            .eq([1., 1., W, W, 1., 1.])
        || full_tensor_face(b, f, s, "measure").is_err()
    {
        return None;
    }
    let cp: [Vec3; 6] = std::array::from_fn(|i| s.control_points[i].pos);
    let (i, di) = axis_difference(cp[2], cp[0])?;
    let (j, dj) = axis_difference(cp[2], cp[4])?;
    let (k, dk) = axis_difference(cp[1], cp[0])?;
    let r = di.abs();
    let h = dk.abs();
    if i == j || i == k || j == k || dj.abs() != r || !r.is_normal() || !h.is_normal() {
        return None;
    }
    for row in [2, 4] {
        if axis_difference(cp[row + 1], cp[row]) != Some((k, dk)) {
            return None;
        }
    }
    // cp0=P0, cp2=tangent, cp4=P2. Choose the missing corner's
    // coordinates directly, avoiding a rounded inferred center.
    let mut c = vec_components(cp[0]);
    c[j] = vec_components(cp[4])[j];
    let center = Vec3::new(c[0], c[1], c[2]);
    c[k] = vec_components(cp[1])[k];
    let top = Vec3::new(c[0], c[1], c[2]);
    let corners = [center, cp[0], cp[4], top, cp[1], cp[5]];
    let vertex = |id: &VertexId| {
        let p = b.vertices.iter().find(|p| &p.id == id)?.position;
        corners.iter().position(|q| *q == p)
    };
    // Expected edge indices: four radii, three generators, two arcs.
    let edges = [
        [0, 1],
        [0, 2],
        [3, 4],
        [3, 5],
        [0, 3],
        [1, 4],
        [2, 5],
        [1, 2],
        [4, 5],
    ];
    let mut by_kind = [None; 9];
    for e in &b.edges {
        let [a, z] = [vertex(&e.start)?, vertex(&e.end)?];
        let kind = edges
            .iter()
            .position(|pair| *pair == [a, z] || *pair == [z, a])?;
        if by_kind[kind].replace(e).is_some() {
            return None;
        }
        match (&e.curve, kind) {
            (Curve3D::Line { start, end }, 0..=6)
                if *start == corners[a]
                    && *end == corners[z]
                    && e.domain.min == 0.
                    && e.domain.max == 1. => {}
            (Curve3D::NurbsCurve { curve }, 7..=8) => {
                let tangent = cp[2 + (kind - 7)];
                if curve.closed
                    || curve.degree != 2
                    || curve.knots.as_slice() != clamped(e.domain)
                    || !curve.control_points.iter().map(|p| (p.pos, p.weight)).eq([
                        (corners[a], 1.),
                        (tangent, W),
                        (corners[z], 1.),
                    ])
                {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let face_edges = [
        [5, 6, 7, 8].as_slice(),
        &[0, 1, 7],
        &[2, 3, 8],
        &[0, 2, 4, 5],
        &[1, 3, 4, 6],
    ];
    let mut face_seen = [false; 5];
    for face in &b.faces {
        let ring = b
            .loops
            .iter()
            .find(|r| Some(&r.id) == face.outer_loop.as_ref())?;
        if !face.inner_loops.is_empty() || ring.coedges.len() > 4 {
            return None;
        }
        let mut actual = Vec::with_capacity(4);
        for id in &ring.coedges {
            let co = b.coedges.iter().find(|co| &co.id == id)?;
            let kind = by_kind
                .iter()
                .position(|e| e.is_some_and(|e| e.id == co.edge))?;
            let e = by_kind[kind]?;
            if face.id != f.id {
                let Surface3D::Plane { frame } = face.surface else {
                    return None;
                };
                if !planar_sector_lift(frame, co, e) {
                    return None;
                }
            }
            actual.push(kind);
        }
        actual.sort_unstable();
        let kind = face_edges.iter().position(|x| *x == actual.as_slice())?;
        if (kind == 0) != (face.id == f.id) || face_seen[kind] {
            return None;
        }
        face_seen[kind] = true;
    }
    let axis = |i, v| {
        let mut a = [0.; 3];
        a[i] = v;
        Vec3::new(a[0], a[1], a[2])
    };
    Some(RightQuarterSector {
        center,
        e0: axis(j, dj.signum()),
        e1: axis(i, di.signum()),
        axial: axis(k, dk),
        radius: r,
        height: h,
    })
}

fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let lost = if a.abs() >= b.abs() {
        (s - a) - b
    } else {
        (s - b) - a
    };
    (s.is_finite() && lost == 0.).then_some(s)
}
fn axis_difference(a: Vec3, b: Vec3) -> Option<(usize, f64)> {
    let mut diff = None;
    for (i, (a, b)) in vec_components(a)
        .into_iter()
        .zip(vec_components(b))
        .enumerate()
    {
        if a != b && diff.replace((i, exact_sum(a, -b)?)).is_some() {
            return None;
        }
    }
    diff
}

fn planar_sector_lift(fr: Plane, co: &Coedge, e: &Edge) -> bool {
    let basis = |v: Vec3| {
        let (j, s) = axis_difference(v, Vec3::zero())?;
        (s.abs() == 1.).then_some((j, s))
    };
    let (Some((j, s)), Some((k, t))) = (basis(fr.x_axis), basis(fr.y_axis)) else {
        return false;
    };
    if j == k {
        return false;
    }
    let lift = |p: [f64; 2]| {
        let mut q = vec_components(fr.origin);
        q[j] = exact_sum(q[j], s * p[0])?;
        q[k] = exact_sum(q[k], t * p[1])?;
        Some(Vec3::new(q[0], q[1], q[2]))
    };
    let forward = co.orientation == Orientation::Forward;
    match (&co.pcurve, &e.curve) {
        (PCurve2D::Line { start, end, .. }, Curve3D::Line { start: p, end: q }) => {
            [lift(*start), lift(*end)]
                == if forward {
                    [Some(*p), Some(*q)]
                } else {
                    [Some(*q), Some(*p)]
                }
        }
        (
            PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points,
                domain,
            },
            Curve3D::NurbsCurve { curve },
        ) => {
            *degree == 2
                && knots.as_slice()
                    == [
                        domain.min, domain.min, domain.min, domain.max, domain.max, domain.max,
                    ]
                && control_points.len() == 3
                && control_points.iter().enumerate().all(|(i, p)| {
                    let c = &curve.control_points[if forward { i } else { 2 - i }];
                    lift(p.position) == Some(c.pos) && p.weight == c.weight
                })
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "revolve_area_tests.rs"]
mod revolve_area_tests;

#[cfg(test)]
#[path = "affine_sheet_measure_tests.rs"]
mod affine_sheet_measure_tests;

#[cfg(test)]
#[path = "affine_sheet_bounds_tests.rs"]
mod affine_sheet_bounds_tests;

#[cfg(test)]
#[path = "partial_revolution_area_tests.rs"]
mod partial_revolution_area_tests;

#[path = "revolution_bounds.rs"]
mod revolution_bounds;

#[path = "closed_ridge_moments.rs"]
mod closed_ridge_moments;

#[path = "closed_ridge_rational_moments.rs"]
mod closed_ridge_rational_moments;

#[cfg(test)]
#[test]
fn exact_public_rational_ridge_moments_from_the_checked_native_body() {
    use crate::brep::v2::validate::{
        closed_ridge_cert_tests::fixture, experimental_rational_ridge_proof,
    };
    let body = fixture(1.5);
    let proof = experimental_rational_ridge_proof(&body, 1e-9).unwrap();
    let m = closed_ridge_rational_moments::closed_ridge_rational_moments(&body, proof).unwrap();
    assert!((m.volume - 8.394854965300789).abs() < 1e-12);
    assert!((m.centroid.z - 1.0507386261923538).abs() < 1e-12);
    assert_eq!(volume_centroid(&body, 1e-9).unwrap(), m);
}

#[path = "closed_ridge_rational_area.rs"]
mod closed_ridge_rational_area;

#[cfg(test)]
#[test]
fn rational_closed_ridge_area_receive_exact_native_proof_without_a_mesh() {
    use crate::brep::v2::validate::{
        closed_ridge_cert_tests::fixture, weighted_closed_ridge_certificate,
    };
    let b = fixture(1.5);
    let proof = weighted_closed_ridge_certificate(&b, 1e-9)
        .unwrap()
        .unwrap();
    let area = closed_ridge_rational_area::closed_ridge_rational_area_bounds(proof, 0.02).unwrap();
    assert!(area.lower <= 24.163697654372555 && area.upper >= 24.163697654372555);
    assert!(area.upper - area.lower <= 0.02, "{area:?}");
    let public = spline_area_bounds(&b, 1e-9, 0.02).unwrap();
    assert_eq!(
        [public.lower.to_bits(), public.upper.to_bits()],
        [area.lower.to_bits(), area.upper.to_bits()]
    );
    assert!(matches!(
        spline_area_bounds(&b, 1e-9, 1e-16),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "spline_area",
            ..
        })
    ));
}
