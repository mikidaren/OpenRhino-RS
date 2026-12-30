//! Subtract a proven line/arc prism that crosses two opposite box faces.
//! Only the opening shell is made. The host's actual outer boundary and
//! source topology are not regenerated, and the tool's aperture masters
//! are checked after clipping.
use super::super::{
    sweep_extrude::{
        create_extrude_profile, validate_profile_rings, PlanarProfile, ProfileSegment,
    },
    *,
};
use super::ops::{finish_with_splits, preserve_all, unused_prefix, BooleanResultV2};
use std::{
    collections::BTreeMap,
    f64::consts::{FRAC_PI_2, PI},
};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "boolean.curved_through_opening";

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn components(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn with_coordinate(p: Vec3, axis: usize, value: f64) -> Vec3 {
    let mut p = components(p);
    p[axis] = value;
    Vec3::new(p[0], p[1], p[2])
}
fn coordinate(p: Vec3, axis: usize) -> f64 {
    components(p)[axis]
}
fn aligned(v: Vec3) -> Option<(usize, f64)> {
    let mut nz = components(v)
        .into_iter()
        .enumerate()
        .filter(|&(_, p)| p != 0.);
    let (axis, value) = nz.next()?;
    (nz.next().is_none() && value.is_finite()).then_some((axis, value))
}
fn direction(from: Vec3, to: Vec3) -> f64 {
    match (aligned(from), aligned(to)) {
        (Some((a, p)), Some((b, q))) if a == b => p.signum() * q.signum(),
        _ => 0.,
    }
}
fn flip(s: Orientation) -> Orientation {
    match s {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

#[derive(Clone, Copy)]
struct Cap<'a> {
    face: &'a Face,
    plane: Plane,
}
fn cap(face: &Face) -> Option<Cap<'_>> {
    let Surface3D::Plane { frame } = face.surface else {
        return None;
    };
    face.outer_loop.as_ref()?;
    Some(Cap { face, plane: frame })
}
fn cap_ring<'a>(body: &'a BrepBodyV2, c: Cap<'_>) -> R<Vec<(&'a Coedge, &'a Edge)>> {
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let owned = c
        .face
        .outer_loop
        .as_ref()
        .and_then(|id| loops.get(id))
        .ok_or_else(|| unsupported("cap outer loop is missing"))?;
    owned
        .coedges
        .iter()
        .map(|id| {
            let c = coedges
                .get(id)
                .ok_or_else(|| unsupported("cap coedge is missing"))?;
            let e = edges
                .get(&c.edge)
                .ok_or_else(|| unsupported("cap master rail is missing"))?;
            Ok((*c, *e))
        })
        .collect()
}

fn cap_profile(body: &BrepBodyV2, c: Cap<'_>) -> R<Vec<ProfileSegment>> {
    cap_ring(body, c)?
        .into_iter()
        .map(|(co, e)| match (&co.pcurve, &e.curve) {
            (PCurve2D::Line { start, end, .. }, Curve3D::Line { .. }) => Ok(ProfileSegment::Line {
                start: *start,
                end: *end,
            }),
            (
                PCurve2D::Arc {
                    center,
                    radius,
                    angles,
                    reversed,
                },
                Curve3D::Arc { .. },
            ) => {
                let (start_angle, last) = if *reversed {
                    (angles.max, angles.min)
                } else {
                    (angles.min, angles.max)
                };
                Ok(ProfileSegment::Arc {
                    center: *center,
                    radius: *radius,
                    start_angle,
                    sweep_angle: last - start_angle,
                })
            }
            _ => Err(unsupported(
                "opening cap is not bounded by owned line/arc rails",
            )),
        })
        .collect()
}

fn cap_at(body: &BrepBodyV2, axis: usize, level: f64) -> R<Cap<'_>> {
    let mut caps = body.faces.iter().filter_map(cap).filter(|c| {
        aligned(c.plane.normal).is_some_and(|(i, _)| i == axis)
            && coordinate(c.plane.origin, axis) == level
    });
    let face = caps
        .next()
        .ok_or_else(|| unsupported("missing perpendicular supporting cap"))?;
    if caps.next().is_some() {
        return Err(unsupported("ambiguous perpendicular supporting cap"));
    }
    Ok(face)
}

/// Recover the actual opposing cutter caps from the two constant-V ports of
/// one circular swept wall. Native mixed-prism validation proves the common
/// section translation of this wall and all its neighboring side walls.
fn tool_caps<'a>(tool: &'a BrepBodyV2, side: &Face, axis: usize) -> R<[Cap<'a>; 2]> {
    let r = side
        .outer_loop
        .as_ref()
        .and_then(|id| tool.loops.iter().find(|l| &l.id == id))
        .ok_or_else(|| unsupported("curved cutter loses its swept wall loop"))?;
    let mut caps = [None, None];
    for c in &r.coedges {
        let co = tool
            .coedges
            .iter()
            .find(|co| &co.id == c)
            .ok_or_else(|| unsupported("curved cutter loses its owned coedge"))?;
        let PCurve2D::Line { start, end, .. } = co.pcurve else {
            continue;
        };
        if start[1] != end[1] {
            continue;
        }
        let level = if start[1] == side.domain.v.min {
            0
        } else if start[1] == side.domain.v.max {
            1
        } else {
            continue;
        };
        let twin = co
            .twin
            .as_ref()
            .ok_or_else(|| unsupported("curved cutter has an open side port"))?;
        let ring = tool
            .loops
            .iter()
            .find(|l| l.coedges.contains(twin))
            .ok_or_else(|| unsupported("curved cutter has no cap loop at the reciprocal port"))?;
        let f = tool
            .faces
            .iter()
            .find(|f| f.outer_loop.as_ref() == Some(&ring.id))
            .and_then(cap)
            .ok_or_else(|| unsupported("curved cutter has no planar cap at the reciprocal port"))?;
        if !matches!(aligned(f.plane.normal), Some((i, _)) if i == axis)
            || !f.face.inner_loops.is_empty()
            || caps[level].replace(f).is_some()
        {
            return Err(unsupported(
                "requires two perpendicular whole tool caps with no tool void",
            ));
        }
    }
    let [Some(a), Some(b)] = caps else {
        return Err(unsupported("requires two actual cutter cap ports"));
    };
    Ok(
        if coordinate(a.plane.origin, axis) < coordinate(b.plane.origin, axis) {
            [a, b]
        } else {
            [b, a]
        },
    )
}

fn tangential_curve(c: &Curve3D, axis: usize) -> Curve3D {
    let project = |v| with_coordinate(v, axis, 0.);
    match c {
        Curve3D::Line { start, end } => Curve3D::Line {
            start: project(*start),
            end: project(*end),
        },
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => Curve3D::Arc {
            frame: Plane {
                origin: project(frame.origin),
                ..*frame
            },
            radius: *radius,
            angles: *angles,
        },
        // We only enter this proof after reading all owned line/arc trims.
        _ => c.clone(),
    }
}
fn same_projected_rail(a: &Curve3D, b: &Curve3D, axis: usize) -> bool {
    let a = tangential_curve(a, axis);
    let b = tangential_curve(b, axis);
    a == b
        || matches!((a, b),
        (Curve3D::Line { start: p, end: q }, Curve3D::Line { start: r, end: s }) if p == s && q == r)
}
fn same_aperture(a: &BrepBodyV2, ac: Cap<'_>, b: &BrepBodyV2, bc: Cap<'_>, axis: usize) -> R<()> {
    let left = cap_ring(a, ac)?;
    let right = cap_ring(b, bc)?;
    if left.len() != right.len() {
        return Err(unsupported(
            "clipped aperture changes the original rail count",
        ));
    }
    let mut paired = vec![false; right.len()];
    for (_, e) in left {
        let k = right
            .iter()
            .enumerate()
            .position(|(i, (_, f))| {
                !paired[i] && e.domain == f.domain && same_projected_rail(&e.curve, &f.curve, axis)
            })
            .ok_or_else(|| {
                unsupported("clipped aperture does not retain the actual projected tool master")
            })?;
        paired[k] = true;
    }
    Ok(())
}

fn rechart(p: &PCurve2D, from: Plane, to: Plane) -> R<PCurve2D> {
    let axes = [to.x_axis, to.y_axis];
    let [x, y] = [from.x_axis, from.y_axis].map(|v| axes.map(|axis| direction(v, axis)));
    let det = x[0] * y[1] - x[1] * y[0];
    if det.abs() != 1. {
        return Err(unsupported(
            "opening chart is not on the same cardinal support",
        ));
    }
    // The source walls' charts may contain rounded unit coefficients.
    // Match their actual oriented world axes; complete curve-on-surface
    // residuals are verified by the unchanged native validator below.
    let affine = |uv: [f64; 2]| -> [f64; 2] {
        let p = from.point_at(uv[0], uv[1]);
        let q = p - to.origin;
        axes.map(|a| q.dot(a))
    };
    Ok(match p {
        PCurve2D::Line { start, end, domain } => PCurve2D::Line {
            start: affine(*start),
            end: affine(*end),
            domain: *domain,
        },
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let phase = match x {
                [1., 0.] => 0.,
                [0., 1.] => FRAC_PI_2,
                [-1., 0.] => PI,
                [0., -1.] => -FRAC_PI_2,
                _ => return Err(unsupported("noncardinal arc chart orientation")),
            };
            let a = phase + det * angles.min;
            let b = phase + det * angles.max;
            PCurve2D::Arc {
                center: affine(*center),
                radius: *radius,
                angles: ParameterRange {
                    min: a.min(b),
                    max: a.max(b),
                },
                reversed: *reversed ^ (det < 0.),
            }
        }
        _ => {
            return Err(unsupported(
                "opening chart needs an analytic line or circular arc",
            ))
        }
    })
}

fn graft(
    stock: &BrepBodyV2,
    mut plug: BrepBodyV2,
    caps: [(Cap<'_>, FaceId, Plane); 2],
    prefix: &str,
) -> R<BrepBodyV2> {
    let rename = |s: &mut String| s.insert_str(0, prefix);
    let mut out = stock.clone();
    // Invert the removed prism. Its two cap rings become inner rings of
    // the original stock faces; only its actual side faces are installed.
    for c in &mut plug.coedges {
        c.orientation = flip(c.orientation);
        match &mut c.pcurve {
            PCurve2D::Line { start, end, .. } => std::mem::swap(start, end),
            PCurve2D::Arc { reversed, .. } => *reversed = !*reversed,
            _ => return Err(unsupported("opening contains an unsupported trim")),
        }
    }
    for l in &mut plug.loops {
        l.coedges.reverse();
    }
    for (source, id, plane) in &caps {
        let face = plug
            .faces
            .iter()
            .find(|f| f.id == *id)
            .ok_or_else(|| unsupported("opening loses its rebuilt cap face"))?;
        let lid = face
            .outer_loop
            .clone()
            .ok_or_else(|| unsupported("opening loses its rebuilt cap ring"))?;
        let ring = plug
            .loops
            .iter()
            .find(|l| l.id == lid)
            .ok_or_else(|| unsupported("opening cap ring is not owned"))?;
        for id in &ring.coedges {
            let c = plug
                .coedges
                .iter_mut()
                .find(|c| &c.id == id)
                .ok_or_else(|| unsupported("opening cap coedge is not owned"))?;
            c.pcurve = rechart(&c.pcurve, *plane, source.plane)?;
        }
        let target = out
            .faces
            .iter_mut()
            .find(|f| f.id == source.face.id)
            .ok_or_else(|| unsupported("original host cap is not retained"))?;
        target
            .inner_loops
            .push(LoopId(format!("{prefix}{}", lid.0)));
    }

    for mut co in plug.coedges {
        rename(&mut co.id.0);
        rename(&mut co.edge.0);
        if let Some(twin) = &mut co.twin {
            rename(&mut twin.0)
        }
        out.coedges.push(co);
    }
    for mut l in plug.loops {
        rename(&mut l.id.0);
        for id in &mut l.coedges {
            rename(&mut id.0)
        }
        out.loops.push(l);
    }
    for mut e in plug.edges {
        rename(&mut e.id.0);
        rename(&mut e.start.0);
        rename(&mut e.end.0);
        out.edges.push(e);
    }
    for mut v in plug.vertices {
        rename(&mut v.id.0);
        out.vertices.push(v);
    }
    for mut f in plug.faces {
        if caps.iter().any(|(_, id, _)| *id == f.id) {
            continue;
        }
        f.orientation = flip(f.orientation);
        rename(&mut f.id.0);
        if let Some(l) = &mut f.outer_loop {
            rename(&mut l.0)
        }
        for l in &mut f.inner_loops {
            rename(&mut l.0)
        }
        out.shells[0].faces.push(f.id.clone());
        out.faces.push(f);
    }
    Ok(out)
}

fn cut(
    stock: &BrepBodyV2,
    tool: &BrepBodyV2,
    wall: &Face,
    axis: usize,
    tol: f64,
) -> R<BooleanResultV2> {
    super::classify::certify_cardinal_rail_box(stock, tol)?;
    validate::validate(tool, tol)?;
    let [a, b] = tool_caps(tool, wall, axis)?;
    same_aperture(tool, a, tool, b, axis)?;
    let mut depths = stock.vertices.iter().map(|v| coordinate(v.position, axis));
    let first = depths
        .next()
        .ok_or_else(|| unsupported("host has no stock extent"))?;
    let [lo, hi] = depths.fold([first, first], |[lo, hi], p| [lo.min(p), hi.max(p)]);
    if lo - coordinate(a.plane.origin, axis) <= tol || coordinate(b.plane.origin, axis) - hi <= tol
    {
        return Err(unsupported(
            "tool caps do not strictly cross both stock faces",
        ));
    }
    let host = [cap_at(stock, axis, lo)?, cap_at(stock, axis, hi)?];
    let profile = PlanarProfile {
        frame: Plane {
            origin: with_coordinate(a.plane.origin, axis, lo),
            ..a.plane
        },
        outer: cap_profile(tool, a)?,
        holes: Vec::new(),
    };
    let plug = create_extrude_profile(
        BodyId("clipped-aperture".into()),
        &profile,
        with_coordinate(Vec3::zero(), axis, hi - lo),
        tol,
    )?;
    let clipped = [cap_at(&plug, axis, lo)?, cap_at(&plug, axis, hi)?];
    for i in 0..2 {
        same_aperture(tool, a, &plug, clipped[i], axis)?;
        let into = host[i];
        let from = clipped[i];
        let ring = cap_ring(&plug, from)?;
        let hole = ring
            .into_iter()
            .map(|(c, _)| {
                let pc = rechart(&c.pcurve, from.plane, into.plane)?;
                match pc {
                    PCurve2D::Line { start, end, .. } => Ok(ProfileSegment::Line { start, end }),
                    PCurve2D::Arc {
                        center,
                        radius,
                        angles,
                        reversed,
                    } => {
                        let (a, b) = if reversed {
                            (angles.max, angles.min)
                        } else {
                            (angles.min, angles.max)
                        };
                        Ok(ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle: a,
                            sweep_angle: b - a,
                        })
                    }
                    _ => Err(unsupported("opening contour is not an analytic ring")),
                }
            })
            .collect::<R<_>>()?;
        validate_profile_rings(
            &PlanarProfile {
                frame: into.plane,
                outer: cap_profile(stock, into)?,
                holes: vec![hole],
            },
            tol,
        )
        .map_err(|_| unsupported("opening rim is not strictly contained on both stock caps"))?;
    }
    let caps = std::array::from_fn(|i| (host[i], clipped[i].face.id.clone(), clipped[i].plane));
    let result = graft(
        stock,
        plug,
        caps,
        &unused_prefix(stock, "arch-opening", &tool.id.0),
    )?;
    finish_with_splits(
        stock,
        tool,
        vec![result],
        preserve_all(stock),
        vec![],
        vec![],
        tol,
    )
}

pub(super) fn try_difference(
    stock: &BrepBodyV2,
    tool: &BrepBodyV2,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    if stock.placement != tool.placement || stock.faces.len() != 6 {
        return None;
    }
    let (side, axis) = tool.faces.iter().find_map(|f| {
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { .. },
            displacement,
        } = f.surface
        {
            let (axis, _) = aligned(displacement)?;
            Some((f, axis))
        } else {
            None
        }
    })?;
    match cut(stock, tool, side, axis, tol) {
        Err(
            BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. },
        ) => None,
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_outside_or_edge_touching_apertures_do_not_publish_through_holes() {
        let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
        let stock =
            primitives::create_box(BodyId("stock".into()), placement, 4., 0.3, 3.7).unwrap();
        let cutter = |x, sweep| {
            let r = 0.5;
            let [left, right] = [x - r, x + r];
            let (a, b) = (0.3, 1.5);
            create_extrude_profile(
                BodyId("any-author-named-tool".into()),
                &PlanarProfile {
                    frame: Plane {
                        origin: Vec3::new(0., -1., 0.),
                        x_axis: Vec3::unit_x(),
                        y_axis: Vec3::unit_z(),
                        normal: -Vec3::unit_y(),
                    },
                    outer: vec![
                        ProfileSegment::Line {
                            start: [left, a],
                            end: [right, a],
                        },
                        ProfileSegment::Line {
                            start: [right, a],
                            end: [right, b],
                        },
                        ProfileSegment::Arc {
                            center: [x, b],
                            radius: r,
                            start_angle: 0.,
                            sweep_angle: PI,
                        },
                        ProfileSegment::Line {
                            start: [left, b],
                            end: [left, a],
                        },
                    ],
                    holes: vec![],
                },
                Vec3::new(0., sweep, 0.),
                1e-9,
            )
            .unwrap()
        };
        for tool in [
            cutter(1.3, 1.15), // does not reach the back of the wall
            cutter(0.5, 2.),   // actual rim contacts the exterior vertical edge
            cutter(5.2, 2.),   // actual tool is outside the stock outline
        ] {
            validate::validate(&tool, 1e-9).unwrap();
            assert!(try_difference(&stock, &tool, 1e-9).is_none());
        }
        let through = try_difference(&stock, &cutter(1.3, 2.), 1e-9)
            .unwrap()
            .unwrap();
        let [out] = through.bodies.as_slice() else {
            panic!("one arch wall")
        };
        let mut covering = stock;
        covering.id = BodyId("overlapping-stock".into());
        // Almost all of the arch wall still lies inside the original stock.
        // The new conservative sweep enclosure must not prove separation
        // for this very real positive-volume overlap.
        assert!(
            !super::super::mixed_separation::certify_mixed_separation(out, &covering, 1e-9)
                .unwrap()
        );
    }
}
