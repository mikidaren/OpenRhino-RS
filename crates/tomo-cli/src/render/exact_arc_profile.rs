//! Bounded display admission for native straight/analytic circular-arc
//! extrusions, including trimmed planar caps with holes. No CAD geometry is
//! changed. The kernel tessellator still checks the actual B-Rep and each
//! derived display triangle, trim and rail.
use super::*;
use std::f64::consts::FRAC_PI_2;

fn samples(span: f64, radius: f64, tol: f64) -> CliResult<usize> {
    if !span.is_finite() || !(0. < span && span <= TAU) || !radius.is_finite() || radius <= 0. {
        return Err(bad("invalid arc display interval or radius"));
    }
    let n = (span / (4. * (tol / radius)).sqrt().min(FRAC_PI_2))
        .ceil()
        .max(1.);
    if !n.is_finite() || n > MAX_RAIL_SEGMENTS as f64 {
        return Err(bad("arc profile chord budget exceeded"));
    }
    Ok(n as usize)
}

pub(super) fn admit_display(b: &BrepBodyV2, tol: f64, shell_work: usize) -> CliResult<Admission> {
    // Existing source shell/reference budgets were checked by admitted().
    // Curved walls must use one complete untrimmed rectangular arc sweep;
    // the separate curved opening-cell path does not have this fixed cost.
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut result = Admission {
        ring_work: shell_work,
        arc_profile: true,
        ..Admission::default()
    };
    let mut has_planar_arc = false;
    let mut has_arc_wall = false;
    for e in &b.edges {
        let count = match &e.curve {
            Curve3D::Line { .. } => 1,
            Curve3D::Arc { radius, .. } => samples(e.domain.max - e.domain.min, *radius, tol)?,
            _ => {
                return Err(bad(
                    "arc profile display requires line and circular-arc edge masters",
                ));
            }
        };
        result.add(Admission {
            wire_segments: count,
            ..Admission::default()
        })?;
    }
    for face in &b.faces {
        match &face.surface {
            Surface3D::Plane { .. } => {
                let mut n = 0usize;
                for id in face.outer_loop.iter().chain(&face.inner_loops) {
                    let ring = loops
                        .get(id)
                        .ok_or_else(|| bad("missing arc profile display loop"))?;
                    for id in &ring.coedges {
                        let c = coedges
                            .get(id)
                            .ok_or_else(|| bad("missing arc profile display coedge"))?;
                        n = n
                            .checked_add(match &c.pcurve {
                                PCurve2D::Line { .. } => 1,
                                PCurve2D::Arc { radius, angles, .. } => {
                                    has_planar_arc = true;
                                    samples(angles.max - angles.min, *radius, tol)?
                                }
                                _ => return Err(bad("unsupported arc profile cap trim")),
                            })
                            .ok_or_else(|| bad("arc profile cap budget overflow"))?;
                        if n > 512 {
                            return Err(bad("arc profile cap clipping budget exceeded"));
                        }
                    }
                }
                let clips = n + 2 * face.inner_loops.len();
                if !(3..=512).contains(&clips) {
                    return Err(bad("arc profile cap clipping budget exceeded"));
                }
                result.add(Admission {
                    triangles: clips,
                    points: n,
                    ring_work: clips * clips,
                    ..Admission::default()
                })?;
            }
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { angles, radius, .. },
                displacement,
            } => {
                has_arc_wall = true;
                if !face.inner_loops.is_empty()
                    || face.domain.u != *angles
                    || face.domain.v.min != 0.
                    || face.domain.v.max != 1.
                    || !displacement.length().is_finite()
                    || displacement.length() <= 0.
                {
                    return Err(bad("unsupported trimmed arc profile wall"));
                }
                let ring = face
                    .outer_loop
                    .as_ref()
                    .and_then(|id| loops.get(id))
                    .ok_or_else(|| bad("missing arc profile wall loop"))?;
                if ring.coedges.len() != 4
                    || ring.coedges.iter().any(|id| {
                        !coedges
                            .get(id)
                            .is_some_and(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
                    })
                {
                    return Err(bad(
                        "arc profile wall requires four linear parametric trims",
                    ));
                }
                let n = samples(face.domain.u.max - face.domain.u.min, *radius, tol)?;
                result.add(Admission {
                    triangles: 2 * n,
                    points: 2 * (n + 1),
                    ..Admission::default()
                })?;
            }
            _ => {
                return Err(bad(
                    "arc profile display requires planar faces and straight arc extrusions",
                ));
            }
        }
    }
    if !(has_arc_wall && has_planar_arc) {
        return Err(bad(
            "arc profile display lacks matching cap and wall support",
        ));
    }
    Ok(result)
}

/// The ruled circular-arc wall normal along an authoritative boundary
/// parameter. Only used for display creases in the new admitted profile.
pub(super) fn rail_normal(f: &Face, p: &PCurve2D) -> Option<Vec3> {
    if let Some(n) = face_normal(f) {
        return Some(n);
    }
    let Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc { frame, .. },
        displacement,
    } = &f.surface
    else {
        return None;
    };
    let PCurve2D::Line { start, end, .. } = p else {
        return None;
    };
    let u = start[0] * 0.5 + end[0] * 0.5;
    let (s, c) = u.sin_cos();
    let normal = (frame.y_axis * c - frame.x_axis * s)
        .cross(*displacement)
        .normalize();
    let normal = if f.orientation == Orientation::Forward {
        normal
    } else {
        -normal
    };
    (normal.length().is_finite() && normal.length() > 0.).then_some(normal)
}
