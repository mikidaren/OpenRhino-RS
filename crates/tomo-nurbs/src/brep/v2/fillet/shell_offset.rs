//! Topology-preserving miter offsets of closed planar/line material boundaries.
//! Distance is measured normally from each support plane, not radially from
//! a centroid. This is not a rolling-ball/Minkowski offset.
//! The shell-construction helpers retain their stricter convex proof.
use crate::brep::v2::edit::{
    check_distance, displaced_material_supports, displaced_supports, frame, normal, parameter,
    same_ids, unstable, unsupported, EditedBody, Graph,
};
use crate::brep::v2::{boolean::ops::void_difference, *};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;

type R<T> = Result<T, BrepV2Error>;
const OFFSET: &str = "offset_solid";
const SHELL: &str = "shell_solid";

#[path = "shell_offset_convex.rs"]
mod convex;

/// Outward-rounded upper bound for the signed distance to a unit support.
/// Subtract in the body's local chart. Reserve one ULP per arithmetic step,
/// including subtraction, to avoid accepting a numerically ambiguous gap.
pub(super) fn upper(origin: Vec3, n: Vec3, p: Vec3) -> f64 {
    let mut hi = 0.0_f64;
    for (v, o, k) in [
        (p.x, origin.x, n.x),
        (p.y, origin.y, n.y),
        (p.z, origin.z, n.z),
    ] {
        let q = v - o;
        let bound = if k >= 0. { q.next_up() } else { q.next_down() };
        hi = (hi + (bound * k).next_up()).next_up();
    }
    hi
}

/// The manifold has already passed native adjacency, orientation, lift,
/// loop, and intersection checks. Every nonincident vertex must lie strictly
/// behind every outward supporting plane. Thus each face is exposed on the
/// convex hull; co-planar subdivisions and topology transitions are refused.
fn certify(body: &BrepBodyV2, graph: &Graph, tol: f64) -> R<()> {
    graph.require_planar_closed(body, OFFSET)?;
    if body
        .faces
        .iter()
        .any(|f| f.outer_loop.is_none() || !f.inner_loops.is_empty())
    {
        return Err(unsupported(OFFSET, "requires singly bounded convex faces"));
    }
    for f in &body.faces {
        let plane = frame(f, OFFSET)?;
        let n = normal(f, OFFSET)?;
        for v in &body.vertices {
            if !graph
                .vertex_faces
                .get(&v.id)
                .is_some_and(|s| s.contains(&f.id))
            {
                let hi = upper(plane.origin, n, v.position);
                if !hi.is_finite() || hi >= -tol {
                    return Err(unstable(
                        OFFSET,
                        "nonincident point is not strictly behind a supporting face",
                    ));
                }
            }
        }
    }
    Ok(())
}

fn spherical_offset(body: &BrepBodyV2, distance: f64, tolerance: f64) -> R<Option<EditedBody>> {
    // A normal offset of a complete sphere preserves the center. Native
    // Sphere uses two bounded hemispheres; an imported body can instead
    // have one boundaryless support. Both retain their authored topology.
    let (radius, equator) = match body.faces.as_slice() {
        [Face {
            surface: Surface3D::Sphere { .. },
            ..
        }] => {
            let (_, _, measure::Natural::Sphere(radius)) = measure::natural(body, OFFSET)? else {
                unreachable!("natural support of a spherical face");
            };
            (radius, None)
        }
        [a, b] => {
            let (
                &Surface3D::Sphere { frame, radius },
                &Surface3D::Sphere {
                    frame: other,
                    radius: r,
                },
            ) = (&a.surface, &b.surface)
            else {
                return Ok(None);
            };
            let ([edge], [anchor]) = (body.edges.as_slice(), body.vertices.as_slice()) else {
                return Ok(None);
            };
            let Curve3D::Circle {
                frame: circle,
                radius: rail,
            } = edge.curve
            else {
                return Ok(None);
            };
            if frame.origin != other.origin
                || frame.origin != circle.origin
                || radius != r
                || radius != rail
                || edge.start != anchor.id
                || edge.end != anchor.id
            {
                return Ok(None);
            }
            // Full B-Rep validation proves complementary hemisphere
            // domains and each equatorial coedge's exact ownership/lift.
            (radius, Some((circle, edge.domain.min)))
        }
        _ => return Ok(None),
    };
    check_distance(distance, tolerance)?;
    validate::validate(body, tolerance)?;
    let shifted = radius + distance;
    if !shifted.is_finite() || shifted <= tolerance || shifted == radius {
        return Err(unstable(
            OFFSET,
            "spherical offset has no resolvable positive radius",
        ));
    }
    let mut out = body.clone();
    for face in &mut out.faces {
        if let Surface3D::Sphere { radius, .. } = &mut face.surface {
            *radius = shifted;
        }
    }
    if let Some((circle, angle)) = equator {
        let (sin, cos) = stable_angle::sin_cos(angle);
        out.vertices[0].position = circle.point_at(shifted * cos, shifted * sin);
        out.edges[0].curve = Curve3D::Circle {
            frame: circle,
            radius: shifted,
        };
    }
    validate::validate(&out, tolerance)?;
    Ok(Some(EditedBody {
        body: out,
        evolution: same_ids(body),
    }))
}

/// Shift every material support simultaneously, by a normal distance rather
/// than a centroid scale. On a void boundary the material normal points into
/// the cavity, so a positive offset expands stock while contracting its void.
/// Concave faces, interior loops and sealed voids retain their actual owned
/// incidence wherever the translated supports still bound a valid solid.
/// The native solver reconstructs actual masters and chart trims, while
/// full B-Rep validation checks closed components, intersections and volume.
pub fn offset_solid(body: &BrepBodyV2, signed_distance: f64, tolerance: f64) -> R<EditedBody> {
    if let Some(offset) = spherical_offset(body, signed_distance, tolerance)? {
        return Ok(offset);
    }
    // A one-face analytic cylinder can be passed by whole-sheet OffsetSrf.
    // The same support edit leaves it open, without inventing caps or volume.
    if let Some(offset) = cylinder_offset::offset(body, None, signed_distance, tolerance, OFFSET)? {
        return Ok(offset);
    }
    offset_material_supports(body, &BTreeSet::new(), signed_distance, tolerance)
}

pub(super) fn offset_material_supports(
    body: &BrepBodyV2,
    stationary: &BTreeSet<FaceId>,
    signed_distance: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(parameter("tolerance", "expected a finite positive length"));
    }
    check_distance(signed_distance, tolerance)?;
    let graph = Graph::build(body, tolerance)?;
    if body.shells.iter().any(|s| s.kind == ShellKind::Open)
        || body
            .faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || body.edges.iter().any(|e| {
            e.domain != (ParameterRange { min: 0., max: 1. })
                || !matches!(e.curve, Curve3D::Line { .. })
        })
        || body
            .coedges
            .iter()
            .any(|c| !matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        return Err(unsupported(
            OFFSET,
            "requires closed planar material boundaries with line trims",
        ));
    }
    for id in stationary {
        if !body.faces.iter().any(|f| f.id == *id) {
            return Err(BrepV2Error::MissingReference(TopologyId::Face(id.clone())));
        }
    }
    // A positive material offset erodes enclosed voids. If translated
    // cavity supports provably cannot enclose any point, retire that void
    // rather than failing an otherwise valid expansion of exterior stock.
    if stationary.is_empty() && signed_distance > 0. {
        if let Some(base) =
            convex::retire_collapsed_voids(body, &graph, signed_distance, tolerance)?
        {
            let mut result =
                offset_material_supports(&base, stationary, signed_distance, tolerance)?;
            let kept = same_ids(&base)
                .preserved
                .into_iter()
                .map(|r| r.to.entity)
                .collect::<BTreeSet<_>>();
            result.evolution.deleted.extend(
                same_ids(body)
                    .preserved
                    .into_iter()
                    .map(|r| r.to)
                    .filter(|r| !kept.contains(&r.entity)),
            );
            return Ok(result);
        }
    }
    let shifts = body
        .faces
        .iter()
        .filter(|f| !stationary.contains(&f.id))
        .map(|f| {
            let h = if f.orientation == Orientation::Forward {
                signed_distance
            } else {
                -signed_distance
            };
            (f.id.clone(), h)
        })
        .collect();
    match displaced_material_supports(body, &graph, &shifts, tolerance, OFFSET) {
        Ok(edit) => Ok(edit),
        Err(_) if stationary.is_empty() && certify(body, &graph, tolerance).is_ok() => {
            convex::rebuild(body, &graph, signed_distance, tolerance)
        }
        Err(error) => Err(error),
    }
}

/// Keep the opening planes fixed while offsetting the shell's other supports.
/// This permits an inner lipped boundary on each original opening plane.
pub(super) fn offset_selected_supports(
    body: &BrepBodyV2,
    stationary: &BTreeSet<FaceId>,
    signed_distance: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if !tolerance.is_finite() || tolerance <= 0. {
        return Err(parameter("tolerance", "expected a finite positive length"));
    }
    check_distance(signed_distance, tolerance)?;
    let graph = Graph::build(body, tolerance)?;
    certify(body, &graph, tolerance)?;
    for id in stationary {
        if !body.faces.iter().any(|f| f.id == *id) {
            return Err(BrepV2Error::MissingReference(TopologyId::Face(id.clone())));
        }
    }
    let shifts: BTreeMap<_, _> = body
        .faces
        .iter()
        .filter(|f| !stationary.contains(&f.id))
        .map(|f| {
            let s = if f.orientation == Orientation::Forward {
                signed_distance
            } else {
                -signed_distance
            };
            (f.id.clone(), s)
        })
        .collect();
    let result = displaced_supports(
        body,
        &graph,
        &shifts,
        &BTreeSet::new(),
        Vec3::zero(),
        tolerance,
        OFFSET,
    )?;
    certify(&result.body, &graph, tolerance)?;
    Ok(result)
}

/// Leave the outer material boundary and its IDs untouched. The inward
/// offset becomes a reversed void shell, not a second overlapping solid.
/// The caller reserves a fresh namespace per shell (including after undo).
/// Only the exact containment case of the existing Boolean engine is used.
pub fn shell_solid(
    body: &BrepBodyV2,
    void_shell: ShellId,
    inward_thickness: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if !inward_thickness.is_finite() || inward_thickness <= tolerance {
        return Err(parameter(
            "inward_thickness",
            "expected positive wall thickness above tolerance",
        ));
    }
    if void_shell.0.trim().is_empty()
        || void_shell.0 == body.id.0
        || body.shells.iter().any(|s| s.id == void_shell)
    {
        return Err(parameter("void_shell", "reserve a fresh nonempty shell ID"));
    }
    let mut inner =
        offset_material_supports(body, &BTreeSet::new(), -inward_thickness, tolerance)?.body;
    // Existing convex certificate remains the fast path. A concave translated
    // prism instead requires finite contour containment, not the false claim
    // that its material lies behind every infinite support plane.
    let clear = body.faces.iter().all(|f| {
        frame(f, SHELL)
            .ok()
            .zip(normal(f, SHELL).ok())
            .is_some_and(|(plane, n)| {
                inner
                    .vertices
                    .iter()
                    .all(|v| upper(plane.origin, n, v.position) < -tolerance)
            })
    });
    if !clear {
        crate::brep::v2::validate::nested_prism_clearance(
            body,
            &inner,
            &BTreeSet::new(),
            tolerance,
        )?;
    }
    // Local helper ID, never enters saved geometry or the operation history.
    inner.id = BodyId(void_shell.0.clone());
    let boolean = void_difference(body, &inner, tolerance)?;
    let [mut output]: [_; 1] = boolean
        .bodies
        .try_into()
        .map_err(|_| unstable(SHELL, "offset did not form one enclosed void"))?;
    let [_, void] = output.shells.as_mut_slice() else {
        return Err(unstable(
            SHELL,
            "offset did not form an inner and outer shell",
        ));
    };
    if void.kind != ShellKind::Void {
        return Err(unstable(SHELL, "offset did not form a material cavity"));
    }
    // Shell IDs are owned only by the body; faces have independent IDs.
    void.id = void_shell;
    crate::brep::v2::validate::validate(&output, tolerance)?;
    let mut evolution = same_ids(body);
    let kept: BTreeSet<_> = evolution.preserved.iter().map(|r| &r.to.entity).collect();
    evolution.created = same_ids(&output)
        .preserved
        .into_iter()
        .map(|r| r.to)
        .filter(|r| !kept.contains(&r.entity))
        .collect();
    Ok(EditedBody {
        body: output,
        evolution,
    })
}
#[cfg(test)]
#[path = "shell_offset_tests.rs"]
mod tests;

#[path = "shell_variable_offset.rs"]
mod shell_variable_offset;
pub use shell_variable_offset::{
    shell_solid_between, shell_solid_with_supports, shell_solid_with_supports_and_openings,
    ShellSupportDistancesV2,
};
