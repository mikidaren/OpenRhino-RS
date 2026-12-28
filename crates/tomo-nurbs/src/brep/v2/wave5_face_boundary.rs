//! Replace an owned planar face with the cut of its unchanged side supports
//! against a world-space target point or plane. Only the affected native
//! vertices, straight edge masters and UV trims are rebuilt.
use super::*;

const OP: &str = "move_face_to_boundary";
const TOLERANCE: f64 = 1e-9;

fn target_frame(
    body: &BrepBodyV2,
    old: Plane,
    point: Option<Vec3>,
    boundary: Option<Plane>,
) -> R<Plane> {
    let local_point = |p| -> R<Vec3> { Ok(body.placement.local_point(p)?) };
    match (point, boundary) {
        (Some(point), None) => {
            let distance = dot(local_point(point)? - old.origin, old.normal);
            Ok(Plane {
                origin: old.origin + old.normal * distance,
                ..old
            })
        }
        (None, Some(plane)) => {
            let basis = body.placement.frame();
            let n = plane.normal;
            let normal = Vec3::new(
                dot(n, basis.x_axis),
                dot(n, basis.y_axis),
                dot(n, basis.normal),
            )
            .normalize();
            if normal == Vec3::zero() {
                return Err(parameter(
                    "boundary",
                    "target plane needs a finite nonzero normal",
                ));
            }
            // Choose a chart origin near the replaced face without changing
            // the supplied plane, even when the reference lies far sideways.
            let distance = dot(local_point(plane.origin)? - old.origin, normal);
            Ok(Plane::from_origin_normal(
                old.origin + normal * distance,
                normal,
            ))
        }
        _ => Err(parameter(
            "boundary",
            "pick one target point or planar face",
        )),
    }
}

pub(in crate::brep::v2) fn move_face_to_boundary(
    original: &BrepBodyV2,
    face: &FaceId,
    point: Option<Vec3>,
    boundary: Option<Plane>,
) -> R<BrepBodyV2> {
    let graph = Graph::build(original, TOLERANCE)?;
    let fi = graph.face(face)?;
    let source = &original.faces[fi];
    let old = frame(source, OP)?;
    let mut target = target_frame(original, old, point, boundary)?;
    if !finite(target.origin) {
        return Err(parameter("boundary", "target plane location is not finite"));
    }
    if !original
        .shells
        .iter()
        .any(|s| s.kind != ShellKind::Open && s.faces.contains(face))
    {
        return Err(unsupported(
            OP,
            "pick an owned planar face of a closed solid",
        ));
    }

    let mut body = original.clone();
    let mut moved = BTreeSet::new();
    for (id, star) in &graph.vertex_faces {
        if !star.contains(face) {
            continue;
        }
        let vi = graph.vertices[id];
        let p = original.vertices[vi].position;
        let mut eq = Vec::with_capacity(star.len());
        for fid in star {
            let support = if fid == face {
                target
            } else {
                frame(&original.faces[graph.faces[fid]], OP)?
            };
            eq.push((support.normal, dot(support.origin - p, support.normal)));
        }
        // Solve from the old corner, not from the world origin. Redundant
        // coplanar incident faces share a constraint; a subdivided edge
        // retains its unconstrained tangential coordinate.
        let q = p + offset_incidence_delta(&eq, OP)?;
        if !finite(q) || !eq.iter().all(|&(n, h)| dot_matches(q - p, n, h, TOLERANCE)) {
            return Err(unstable(
                OP,
                "target does not meet all incident side supports",
            ));
        }
        if q != p {
            body.vertices[vi].position = q;
            moved.insert(id.clone());
        }
    }
    if moved.is_empty() {
        return Err(unstable(OP, "target plane does not move the selected face"));
    }

    // A reference face may have either handed normal. Honor the selected
    // face's existing orientation by orienting the replacement UV chart
    // according to the reconstructed outer loop, not the reference normal.
    let outer = source
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported(OP, "selected planar face needs a finite outer loop"))?;
    let loop_ = &original.loops[graph.loops[outer]];
    let directed = |coedge: &CoedgeId| {
        let use_ = &original.coedges[graph.coedges[coedge]];
        let edge = &original.edges[graph.edges[&use_.edge]];
        let (a, z) = directed_edge(edge, use_.orientation);
        (
            body.vertices[graph.vertices[a]].position,
            body.vertices[graph.vertices[z]].position,
        )
    };
    let (anchor, _) = directed(&loop_.coedges[0]);
    let signed_area = loop_
        .coedges
        .iter()
        .map(|c| {
            let (a, b) = directed(c);
            dot(cross(a - anchor, b - anchor), target.normal)
        })
        .sum::<f64>();
    if !signed_area.is_finite() || signed_area == 0. {
        return Err(unstable(OP, "target plane collapses the selected face"));
    }
    if (signed_area > 0.) != (source.orientation == Orientation::Forward) {
        target.y_axis = -target.y_axis;
        target.normal = -target.normal;
    }
    body.faces[fi].surface = Surface3D::Plane { frame: target };

    retrim_planar_boundaries(
        &mut body,
        &graph,
        &moved,
        BTreeSet::from([face.clone()]),
        Some(face),
        TOLERANCE,
        OP,
    )?;
    crate::brep::v2::validate::validate(&body, TOLERANCE)?;
    Ok(body)
}

#[cfg(test)]
#[path = "wave5_face_boundary_tests.rs"]
mod tests;
