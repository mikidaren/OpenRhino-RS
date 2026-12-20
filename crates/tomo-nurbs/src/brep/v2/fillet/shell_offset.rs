//! Topology-preserving miter offsets of closed, strictly convex plane/line
//! shells. The distance is measured normally from each support plane, not
//! radially from a centroid. This is not a rolling-ball/Minkowski offset.
use crate::brep::v2::edit::{
    check_distance, displaced_supports, frame, normal, parameter, same_ids, unstable, unsupported,
    EditedBody, Graph,
};
use crate::brep::v2::{boolean::ops::void_difference, *};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;

type R<T> = Result<T, BrepV2Error>;
const OFFSET: &str = "offset_solid";
const SHELL: &str = "shell_solid";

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

/// Shift *all* supporting planes simultaneously. Within a fixed trihedral
/// incidence graph every vertex follows an affine path in signed distance;
/// the off-face halfspace residuals are affine too. Strict endpoint bounds
/// plus retained edge direction rule out an intermediate hull crossing.
pub fn offset_solid(body: &BrepBodyV2, signed_distance: f64, tolerance: f64) -> R<EditedBody> {
    offset_selected_supports(body, &BTreeSet::new(), signed_distance, tolerance)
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
    let mut inner = offset_solid(body, -inward_thickness, tolerance)?.body;
    // Do not infer wall clearance merely from the success of a solver. Before
    // subtracting, certify each returned vertex is strictly behind *every*
    // original support by more than tolerance, accounting for roundoff.
    for face in &body.faces {
        let origin = frame(face, SHELL)?.origin;
        let n = normal(face, SHELL)?;
        for vertex in &inner.vertices {
            let distance = upper(origin, n, vertex.position);
            if !distance.is_finite() || distance >= -tolerance {
                return Err(unstable(SHELL, "cannot certify minimum wall clearance"));
            }
        }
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
