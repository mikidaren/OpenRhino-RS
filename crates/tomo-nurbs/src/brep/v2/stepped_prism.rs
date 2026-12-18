//! A closed two-level stepped prism without an internal mating face.
use super::*;

const OP: &str = "stepped_prism";

fn cap(z: f64) -> Plane {
    Plane {
        origin: Vec3::new(0., 0., z),
        ..Plane::xy()
    }
}
fn reverse(ring: Vec<Use>) -> Vec<Use> {
    ring.into_iter()
        .rev()
        .map(|(id, f, pc)| {
            let PCurve2D::Line { start, end, domain } = pc else {
                unreachable!("line-only podium");
            };
            (
                id,
                !f,
                PCurve2D::Line {
                    start: end,
                    end: start,
                    domain,
                },
            )
        })
        .collect()
}

fn stage(
    b: &mut Builder,
    rings: &[Vec<ProfileSegment>],
    stage: &str,
    z0: f64,
    z1: f64,
) -> R<(Vec<Vec<Use>>, Vec<Vec<Use>>)> {
    stage_by_height(b, rings, stage, z0, |_| z1)
}

fn stage_by_height(
    b: &mut Builder,
    rings: &[Vec<ProfileSegment>],
    stage: &str,
    z0: f64,
    end_level: impl Fn(usize) -> f64,
) -> R<(Vec<Vec<Use>>, Vec<Vec<Use>>)> {
    let mut bottom = Vec::new();
    let mut top = Vec::new();
    let point = |u: Uv, z| Vec3::new(u[0], u[1], z);
    for (k, r) in rings.iter().enumerate() {
        let z1 = end_level(k);
        let h = z1 - z0;
        let v = |i, upper| VertexId(format!("{stage}:{k}:{i}:{upper}"));
        let e = |i, role| EdgeId(format!("{stage}:{k}:{i}:{role}"));
        let mut low = Vec::new();
        let mut high = Vec::new();
        for (i, &segment) in r.iter().enumerate() {
            let ProfileSegment::Line { start, end } = segment else {
                return Err(unsupported(OP, "step supports line-only sections"));
            };
            let j = (i + 1) % r.len();
            if end != r[j].at(0.) {
                return Err(unsupported(OP, "adjacent section edges must meet exactly"));
            }
            let p = point(start, z0);
            let q = point(end, z0);
            let p1 = point(start, z1);
            let q1 = point(end, z1);
            let delta = q - p;
            let w = delta.x.hypot(delta.y);
            let x = if delta.y == 0. {
                Vec3::unit_x() * delta.x.signum()
            } else if delta.x == 0. {
                Vec3::unit_y() * delta.y.signum()
            } else {
                delta.normalize()
            };
            let y = Vec3::unit_z();
            b.body.vertices.extend([
                Vertex {
                    id: v(i, 0),
                    position: p,
                },
                Vertex {
                    id: v(i, 1),
                    position: p1,
                },
            ]);
            for (id, a, z, p, q) in [
                (e(i, "bottom"), v(i, 0), v(j, 0), p, q),
                (e(i, "top"), v(i, 1), v(j, 1), p1, q1),
                (e(i, "rail"), v(i, 0), v(i, 1), p, p1),
            ] {
                let (curve, domain) = line(p, q);
                b.body.edges.push(Edge {
                    id,
                    start: a,
                    end: z,
                    curve,
                    domain,
                });
            }
            low.push((e(i, "bottom"), true, uvline(start, end, true)));
            high.push((e(i, "top"), true, uvline(start, end, true)));
            let frame = Plane {
                origin: p,
                x_axis: x,
                y_axis: y,
                normal: x.cross(y),
            };
            let uv = [[0., 0.], [w, 0.], [w, h], [0., h]];
            let sides = [
                (e(i, "bottom"), true),
                (e(j, "rail"), true),
                (e(i, "top"), false),
                (e(i, "rail"), false),
            ];
            let ring = sides
                .into_iter()
                .enumerate()
                .map(|(j, (id, sense))| (id, sense, uvline(uv[j], uv[(j + 1) % 4], true)))
                .collect();
            b.face(
                FaceId(format!("{stage}:wall:{k}:{i}")),
                Surface3D::Plane { frame },
                SurfaceDomain {
                    u: range(0., w),
                    v: range(0., h),
                },
                true,
                vec![ring],
            );
        }
        bottom.push(low);
        top.push(high);
    }
    Ok((bottom, top))
}

fn prepare_step(
    profile: &PlanarProfile,
    upper: [[f64; 2]; 2],
    lower_height: f64,
    upper_height: f64,
    tol: f64,
) -> R<(f64, Vec<ProfileSegment>)> {
    tol_check(tol)?;
    if profile.frame != Plane::xy() {
        return Err(unsupported(OP, "requires a body-local XY profile"));
    }
    if profile
        .outer
        .iter()
        .chain(profile.holes.iter().flatten())
        .any(|p| !matches!(p, ProfileSegment::Line { .. }))
    {
        return Err(unsupported(OP, "step supports line-only sections"));
    }
    let top = lower_height + upper_height;
    let bv = top - lower_height;
    if !lower_height.is_finite()
        || !upper_height.is_finite()
        || !top.is_finite()
        || lower_height <= tol
        || upper_height <= tol
        || (lower_height - (top - bv)) + (upper_height - bv) != 0.
    {
        return Err(unsupported(
            OP,
            "step requires two positive representable heights",
        ));
    }
    let [[x0, y0], [x1, y1]] = upper;
    if ![x0, y0, x1, y1].iter().all(|x| x.is_finite()) || !(x1 - x0 > tol && y1 - y0 > tol) {
        return Err(invalid(
            "upper rectangle must have two positive finite dimensions",
        ));
    }
    let q = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let footprint: Vec<_> = (0..4)
        .map(|i| ProfileSegment::Line {
            start: q[i],
            end: q[(i + 1) % 4],
        })
        .collect();
    Ok((top, footprint))
}

/// Create a single closed body from a line-only lower profile and a strictly
/// contained rectangular upper plateau. The footprint has no lower-tier
/// opening inside or touching the plateau. At the joint there is one ledge
/// with an inner trim shared with the upper walls, not two overlapping caps.
/// The profile is on the local XY plane, with heights in model metres.
pub fn create_stepped_prism(
    id: BodyId,
    profile: &PlanarProfile,
    upper: [[f64; 2]; 2],
    lower_height: f64,
    upper_height: f64,
    tol: f64,
) -> R<BrepBodyV2> {
    let (top, footprint) = prepare_step(profile, upper, lower_height, upper_height, tol)?;
    let lower = prepare(profile, tol)?;
    let mut check = PlanarProfile {
        frame: profile.frame,
        outer: profile.outer.clone(),
        holes: profile.holes.clone(),
    };
    check.holes.push(footprint.clone());
    // Same physical ledge region that will be emitted, not an endpoint-only
    // placement check. This rejects touching, nested and crossing outlines.
    prepare(&check, tol)?;
    let mut b = Builder::new(id, true)?;
    let (base, mut ledge) = stage(&mut b, &lower, "lower", 0., lower_height)?;
    let (mut foot, roof) = stage(
        &mut b,
        std::slice::from_ref(&footprint),
        "upper",
        lower_height,
        top,
    )?;
    let outer = bounds(&lower[0]);
    ledge
        .push(reverse(foot.pop().ok_or_else(|| {
            unsupported(OP, "missing generated upper rim")
        })?));
    b.face(
        face_id("floor"),
        Surface3D::Plane { frame: cap(0.) },
        outer,
        false,
        base.into_iter().map(reverse).collect(),
    );
    b.face(
        face_id("ledge"),
        Surface3D::Plane {
            frame: cap(lower_height),
        },
        outer,
        true,
        ledge,
    );
    b.face(
        face_id("top"),
        Surface3D::Plane { frame: cap(top) },
        bounds(&footprint),
        true,
        roof,
    );
    let body = b.finish(true)?;
    super::super::validate::validate(&body, tol)?;
    Ok(body)
}

/// Like [create_stepped_prism], but a hole strictly inside the upper
/// footprint is a full-height shaft. A hole strictly outside it is a
/// lower-height shaft that opens onto the ledge. Crossing or touching the
/// step boundary is outside this bounded profile. A tall shaft uses the
/// actual full-height walls, with no artificial horizontal cut at the ledge.
pub fn create_stepped_prism_with_shafts(
    id: BodyId,
    profile: &PlanarProfile,
    upper: [[f64; 2]; 2],
    lower_height: f64,
    upper_height: f64,
    tol: f64,
) -> R<BrepBodyV2> {
    let (top, footprint) = prepare_step(profile, upper, lower_height, upper_height, tol)?;
    let sections = prepare(profile, tol)?;
    let mut short = Vec::new();
    let mut tall = Vec::new();
    let mut high = vec![false];
    for r in &sections[1..] {
        // This selects only a candidate class. Rechecking the whole closed
        // ring below proves its relation to the plateau and all neighbors.
        let through = inside(&footprint, r[0].at(0.), tol)?;
        high.push(through);
        if through {
            tall.push(r.clone());
        } else {
            short.push(r.clone());
        }
    }
    if tall.is_empty() {
        return create_stepped_prism(id, profile, upper, lower_height, upper_height, tol);
    }
    let mut outside = short.clone();
    outside.push(footprint.clone());
    prepare(
        &PlanarProfile {
            frame: profile.frame,
            outer: sections[0].clone(),
            holes: outside,
        },
        tol,
    )?;
    prepare(
        &PlanarProfile {
            frame: profile.frame,
            outer: footprint.clone(),
            holes: tall.clone(),
        },
        tol,
    )?;

    let mut b = Builder::new(id, true)?;
    // One source ring keeps its stable lower:k identity regardless of
    // which horizontal boundary owns the far end of that same shaft.
    let (base, far) = stage_by_height(&mut b, &sections, "lower", 0., |i| {
        if high[i] {
            top
        } else {
            lower_height
        }
    })?;
    let (mut foot, mut roof) = stage(
        &mut b,
        std::slice::from_ref(&footprint),
        "upper",
        lower_height,
        top,
    )?;
    let mut ledge = Vec::new();
    for (is_tall, ring) in high.into_iter().zip(far) {
        if is_tall {
            roof.push(ring);
        } else {
            ledge.push(ring);
        }
    }
    ledge
        .push(reverse(foot.pop().ok_or_else(|| {
            unsupported(OP, "missing generated upper rim")
        })?));
    let outer = bounds(&sections[0]);
    b.face(
        face_id("floor"),
        Surface3D::Plane { frame: cap(0.) },
        outer,
        false,
        base.into_iter().map(reverse).collect(),
    );
    b.face(
        face_id("ledge"),
        Surface3D::Plane {
            frame: cap(lower_height),
        },
        outer,
        true,
        ledge,
    );
    b.face(
        face_id("top"),
        Surface3D::Plane { frame: cap(top) },
        bounds(&footprint),
        true,
        roof,
    );
    let body = b.finish(true)?;
    super::super::validate::validate(&body, tol)?;
    Ok(body)
}

#[cfg(test)]
#[path = "stepped_prism_shaft_tests.rs"]
mod shaft_tests;

#[cfg(test)]
#[path = "stepped_prism_tests.rs"]
mod tests;

#[path = "stepped_prism_blind_well.rs"]
mod blind_well;
pub use blind_well::{create_stepped_prism_with_blind_well, BlindWell};
