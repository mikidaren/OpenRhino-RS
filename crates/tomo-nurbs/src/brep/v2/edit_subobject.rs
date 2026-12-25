//! Standalone B-Rep sub-object extraction (Alt-drag duplicate / Copy) and
//! direct Move/Rotate/Scale rebuild on owned planar faces and straight edges.
//! Sources remain immutable until the session validates and commits.
use super::command::SubobjectTargetV2;
use super::edit::{self, same_ids, EditedBody};
use super::error::BrepV2Error;
use super::session::session_batch_types::BatchTransformV2;
use super::{
    BrepBodyV2, Coedge, Curve3D, Edge, EdgeId, Face, FaceId, Loop, Orientation, PCurve2D,
    ParameterRange, RigidPlacement, Shell, ShellId, ShellKind, Surface3D, SurfaceDomain, Vertex,
    VertexId,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

type R<T> = std::result::Result<T, BrepV2Error>;

fn invalid(op: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: op,
        reason: reason.into(),
    }
}

fn unsupported(op: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: op,
        reason: reason.into(),
    }
}

fn unstable(op: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: op,
        reason: reason.into(),
    }
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn norm(a: Vec3) -> Option<Vec3> {
    let l = dot(a, a).sqrt();
    (l.is_finite() && l > 1e-12).then(|| a * (1.0 / l))
}

fn rotate_around_axis(v: Vec3, axis_unit: Vec3, radians: f64) -> Vec3 {
    let (s, c) = radians.sin_cos();
    let k_dot_v = dot(axis_unit, v);
    v * c + cross(axis_unit, v) * s + axis_unit * (k_dot_v * (1.0 - c))
}

fn apply_world_transform(p: Vec3, transform: &BatchTransformV2, op: &'static str) -> R<Vec3> {
    let out = match transform {
        BatchTransformV2::Move { world_displacement } => {
            if !finite(*world_displacement) {
                return Err(invalid(op, "displacement must be finite"));
            }
            p + *world_displacement
        }
        BatchTransformV2::Rotate {
            world_pivot,
            world_axis,
            quarter_turns,
        } => {
            let axis = norm(*world_axis).ok_or_else(|| invalid(op, "rotation axis is zero"))?;
            let angle = (*quarter_turns as f64) * std::f64::consts::FRAC_PI_2;
            *world_pivot + rotate_around_axis(p - *world_pivot, axis, angle)
        }
        BatchTransformV2::RotateAngle {
            world_pivot,
            world_axis,
            radians,
        } => {
            if !radians.is_finite() {
                return Err(invalid(op, "rotation angle must be finite"));
            }
            let axis = norm(*world_axis).ok_or_else(|| invalid(op, "rotation axis is zero"))?;
            *world_pivot + rotate_around_axis(p - *world_pivot, axis, *radians)
        }
        BatchTransformV2::Scale {
            world_pivot,
            factors,
        } => {
            if !finite(*factors)
                || factors.x.abs() <= 1e-9
                || factors.y.abs() <= 1e-9
                || factors.z.abs() <= 1e-9
            {
                return Err(invalid(op, "scale factors must be finite and nonzero"));
            }
            let d = p - *world_pivot;
            *world_pivot + Vec3::new(d.x * factors.x, d.y * factors.y, d.z * factors.z)
        }
        BatchTransformV2::ScaleAxis {
            world_pivot,
            world_axis,
            factor,
        } => {
            if !factor.is_finite() || factor.abs() <= 1e-9 {
                return Err(invalid(op, "scale factor must be finite and nonzero"));
            }
            let axis = norm(*world_axis).ok_or_else(|| invalid(op, "scale axis is zero"))?;
            let d = p - *world_pivot;
            let proj = dot(d, axis);
            *world_pivot + d + axis * (proj * (*factor - 1.0))
        }
        BatchTransformV2::ScalePlane {
            world_pivot,
            world_normal,
            factor,
        } => {
            if !factor.is_finite() || factor.abs() <= 1e-9 {
                return Err(invalid(op, "scale factor must be finite and nonzero"));
            }
            let n = norm(*world_normal).ok_or_else(|| invalid(op, "scale normal is zero"))?;
            let d = p - *world_pivot;
            let along = n * dot(d, n);
            let in_plane = d - along;
            *world_pivot + along + in_plane * *factor
        }
        BatchTransformV2::ScaleReference {
            world_pivot,
            axes,
            reference_length,
            target_length,
        } => {
            if !reference_length.is_finite()
                || !target_length.is_finite()
                || reference_length.abs() <= 1e-9
                || target_length.abs() <= 1e-9
            {
                return Err(invalid(op, "reference and target lengths must be nonzero"));
            }
            let f = target_length / reference_length;
            let d = p - *world_pivot;
            *world_pivot
                + Vec3::new(
                    if axes[0] { d.x * f } else { d.x },
                    if axes[1] { d.y * f } else { d.y },
                    if axes[2] { d.z * f } else { d.z },
                )
        }
        _ => {
            return Err(unsupported(
                op,
                "unsupported transform kind for sub-object editing",
            ))
        }
    };
    if !finite(out) {
        return Err(unstable(op, "transformed point is non-finite"));
    }
    Ok(out)
}

fn map_local(
    placement: RigidPlacement,
    local_pt: Vec3,
    transform: &BatchTransformV2,
    op: &'static str,
) -> R<Vec3> {
    let world = placement.world_point(local_pt)?;
    let moved = apply_world_transform(world, transform, op)?;
    Ok(placement.local_point(moved)?)
}

/// Extract one face from a B-Rep body into a standalone open single-face sheet
/// translated by `world_displacement` (zero displacement copies in place).
pub fn extract_face(
    body: &BrepBodyV2,
    face_id: &FaceId,
    output_id: super::BodyId,
    world_displacement: Vec3,
    tolerance: f64,
) -> R<BrepBodyV2> {
    const OP: &str = "extract_face";
    if !finite(world_displacement) {
        return Err(invalid(OP, "displacement must be finite"));
    }
    let face = body
        .faces
        .iter()
        .find(|f| &f.id == face_id)
        .ok_or_else(|| invalid(OP, "face not found on body"))?
        .clone();

    let loop_ids: Vec<_> = face
        .outer_loop
        .iter()
        .chain(face.inner_loops.iter())
        .cloned()
        .collect();
    let loop_set: BTreeSet<_> = loop_ids.iter().cloned().collect();
    let loops: Vec<Loop> = body
        .loops
        .iter()
        .filter(|l| loop_set.contains(&l.id))
        .cloned()
        .collect();
    if loops.len() != loop_set.len() {
        return Err(invalid(OP, "face references a missing loop"));
    }

    let coedge_set: BTreeSet<_> = loops
        .iter()
        .flat_map(|l| l.coedges.iter().cloned())
        .collect();
    let coedges: Vec<Coedge> = body
        .coedges
        .iter()
        .filter(|c| coedge_set.contains(&c.id))
        .map(|c| {
            let mut copy = c.clone();
            copy.twin = None;
            copy
        })
        .collect();
    if coedges.len() != coedge_set.len() {
        return Err(invalid(OP, "loop references a missing coedge"));
    }

    let edge_set: BTreeSet<_> = coedges.iter().map(|c| c.edge.clone()).collect();
    let edges: Vec<Edge> = body
        .edges
        .iter()
        .filter(|e| edge_set.contains(&e.id))
        .cloned()
        .collect();
    if edges.len() != edge_set.len() {
        return Err(invalid(OP, "coedge references a missing edge"));
    }

    let vertex_set: BTreeSet<_> = edges
        .iter()
        .flat_map(|e| [e.start.clone(), e.end.clone()])
        .collect();
    let vertices: Vec<Vertex> = body
        .vertices
        .iter()
        .filter(|v| vertex_set.contains(&v.id))
        .cloned()
        .collect();
    if vertices.len() != vertex_set.len() {
        return Err(invalid(OP, "edge references a missing vertex"));
    }

    let f = body.placement.frame();
    let placement = RigidPlacement::try_from(Plane {
        origin: f.origin + world_displacement,
        x_axis: f.x_axis,
        y_axis: f.y_axis,
        normal: f.normal,
    })?;

    let extracted = BrepBodyV2 {
        schema: body.schema.clone(),
        id: output_id,
        placement,
        shells: vec![Shell {
            id: ShellId("shell:open".into()),
            kind: ShellKind::Open,
            faces: vec![face.id.clone()],
        }],
        faces: vec![face],
        loops,
        coedges,
        edges,
        vertices,
    };
    super::validate::validate(&extracted, tolerance)?;
    Ok(extracted)
}

/// Extract one edge from a B-Rep body into a standalone world-space `Curve3D`
/// translated by `world_displacement` (zero displacement copies in place).
pub fn extract_edge(
    body: &BrepBodyV2,
    edge_id: &EdgeId,
    world_displacement: Vec3,
) -> R<Curve3D> {
    const OP: &str = "extract_edge";
    if !finite(world_displacement) {
        return Err(invalid(OP, "displacement must be finite"));
    }
    let edge = body
        .edges
        .iter()
        .find(|e| &e.id == edge_id)
        .ok_or_else(|| invalid(OP, "edge not found on body"))?;
    let p = body.placement;
    let map_pt = |pt: Vec3| -> R<Vec3> { Ok(p.world_point(pt)? + world_displacement) };
    let map_frame = |f: Plane| -> R<Plane> {
        Ok(Plane {
            origin: map_pt(f.origin)?,
            x_axis: p.world_vector(f.x_axis)?,
            y_axis: p.world_vector(f.y_axis)?,
            normal: p.world_vector(f.normal)?,
        })
    };
    match &edge.curve {
        Curve3D::Line { start, end } => Ok(Curve3D::Line {
            start: map_pt(*start)?,
            end: map_pt(*end)?,
        }),
        Curve3D::Circle { frame, radius } => Ok(Curve3D::Circle {
            frame: map_frame(*frame)?,
            radius: *radius,
        }),
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => Ok(Curve3D::Arc {
            frame: map_frame(*frame)?,
            radius: *radius,
            angles: *angles,
        }),
        Curve3D::NurbsCurve { curve } => {
            let mut copy = curve.clone();
            for cp in &mut copy.control_points {
                cp.pos = map_pt(cp.pos)?;
            }
            Ok(Curve3D::NurbsCurve { curve: copy })
        }
        _ => Err(unsupported(
            OP,
            "edge curve type cannot be extracted as a standalone curve",
        )),
    }
}

fn plane_of(face: &Face, op: &'static str) -> R<Plane> {
    match face.surface {
        Surface3D::Plane { frame } => Ok(frame),
        _ => Err(unsupported(op, "only planar faces support direct rebuild")),
    }
}

fn project_uv(frame: Plane, p: Vec3) -> [f64; 2] {
    let d = p - frame.origin;
    [dot(d, frame.x_axis), dot(d, frame.y_axis)]
}

fn refit_face_plane(
    body: &BrepBodyV2,
    face: &Face,
    loops_by_id: &BTreeMap<super::LoopId, usize>,
    coedges_by_id: &BTreeMap<super::CoedgeId, usize>,
    edges_by_id: &BTreeMap<EdgeId, usize>,
    verts_by_id: &BTreeMap<VertexId, usize>,
    old_plane: Plane,
    tolerance: f64,
    op: &'static str,
) -> R<Plane> {
    let outer_id = face
        .outer_loop
        .as_ref()
        .ok_or_else(|| invalid(op, "face has no outer loop"))?;
    let outer = &body.loops[loops_by_id[outer_id]];
    let mut ring: Vec<Vec3> = Vec::with_capacity(outer.coedges.len());
    for cid in &outer.coedges {
        let c = &body.coedges[coedges_by_id[cid]];
        let e = &body.edges[edges_by_id[&c.edge]];
        let vid = if c.orientation == Orientation::Forward {
            &e.start
        } else {
            &e.end
        };
        ring.push(body.vertices[verts_by_id[vid]].position);
    }
    if ring.len() < 3 {
        return Err(unstable(op, "face outer loop has fewer than 3 vertices"));
    }
    // Newell polygon normal (stable for arbitrary planar n-gons).
    let mut n = Vec3::zero();
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        n.x += (a.y - b.y) * (a.z + b.z);
        n.y += (a.z - b.z) * (a.x + b.x);
        n.z += (a.x - b.x) * (a.y + b.y);
    }
    let mut normal = norm(n).ok_or_else(|| unstable(op, "transformed face is degenerate"))?;
    if dot(normal, old_plane.normal) < 0.0 {
        normal = normal * -1.0;
    }
    let origin = ring[0];
    // Verify every vertex of outer and inner loops stays coplanar within tolerance.
    let plane_tol = tolerance.max(1e-6) * 16.0;
    for lid in face.outer_loop.iter().chain(face.inner_loops.iter()) {
        for cid in &body.loops[loops_by_id[lid]].coedges {
            let c = &body.coedges[coedges_by_id[cid]];
            let e = &body.edges[edges_by_id[&c.edge]];
            for vid in [&e.start, &e.end] {
                let p = body.vertices[verts_by_id[vid]].position;
                if dot(p - origin, normal).abs() > plane_tol {
                    return Err(unsupported(
                        op,
                        "transform would make an adjacent planar face non-planar",
                    ));
                }
            }
        }
    }
    let ref_edge = ring
        .windows(2)
        .find_map(|w| norm(w[1] - w[0]))
        .unwrap_or(old_plane.x_axis);
    let x_proj = ref_edge - normal * dot(ref_edge, normal);
    let x_axis = norm(x_proj)
        .or_else(|| norm(old_plane.x_axis - normal * dot(old_plane.x_axis, normal)))
        .or_else(|| {
            let seed = if normal.x.abs() < 0.9 {
                Vec3::unit_x()
            } else {
                Vec3::unit_y()
            };
            norm(seed - normal * dot(seed, normal))
        })
        .ok_or_else(|| unstable(op, "cannot construct face basis"))?;
    let y_axis = norm(cross(normal, x_axis))
        .ok_or_else(|| unstable(op, "cannot construct face Y axis"))?;
    Ok(Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    })
}

fn rebuild_planar_vertices(
    original: &BrepBodyV2,
    moved_vertices: &BTreeMap<VertexId, Vec3>,
    tolerance: f64,
    op: &'static str,
) -> R<EditedBody> {
    let mut body = original.clone();
    let verts_by_id: BTreeMap<_, _> = body
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (v.id.clone(), i))
        .collect();
    let edges_by_id: BTreeMap<_, _> = body
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.clone(), i))
        .collect();
    let coedges_by_id: BTreeMap<_, _> = body
        .coedges
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.clone(), i))
        .collect();
    let loops_by_id: BTreeMap<_, _> = body
        .loops
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id.clone(), i))
        .collect();

    for (vid, pos) in moved_vertices {
        let idx = *verts_by_id
            .get(vid)
            .ok_or_else(|| invalid(op, "vertex not found"))?;
        body.vertices[idx].position = *pos;
    }

    let moved_set: BTreeSet<_> = moved_vertices.keys().cloned().collect();
    for e in &mut body.edges {
        if !moved_set.contains(&e.start) && !moved_set.contains(&e.end) {
            continue;
        }
        let a = body.vertices[verts_by_id[&e.start]].position;
        let b = body.vertices[verts_by_id[&e.end]].position;
        if a.distance(b) <= tolerance {
            return Err(unstable(op, "transform collapses an edge"));
        }
        match e.curve {
            Curve3D::Line { .. } => {
                e.curve = Curve3D::Line { start: a, end: b };
            }
            _ => {
                return Err(unsupported(
                    op,
                    "only straight edges support vertex-rebuild transforms",
                ))
            }
        }
    }

    let mut dirty_faces = Vec::new();
    for (fi, f) in body.faces.iter().enumerate() {
        let touches = f
            .outer_loop
            .iter()
            .chain(f.inner_loops.iter())
            .any(|lid| {
                body.loops[loops_by_id[lid]].coedges.iter().any(|cid| {
                    let e = &body.edges[edges_by_id[&body.coedges[coedges_by_id[cid]].edge]];
                    moved_set.contains(&e.start) || moved_set.contains(&e.end)
                })
            });
        if touches {
            dirty_faces.push(fi);
        }
    }

    for fi in dirty_faces {
        let old_plane = plane_of(&body.faces[fi], op)?;
        let new_plane = refit_face_plane(
            &body,
            &body.faces[fi],
            &loops_by_id,
            &coedges_by_id,
            &edges_by_id,
            &verts_by_id,
            old_plane,
            tolerance,
            op,
        )?;
        body.faces[fi].surface = Surface3D::Plane { frame: new_plane };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let loop_ids: Vec<_> = body.faces[fi]
            .outer_loop
            .iter()
            .chain(body.faces[fi].inner_loops.iter())
            .cloned()
            .collect();
        for lid in loop_ids {
            let cids = body.loops[loops_by_id[&lid]].coedges.clone();
            for cid in cids {
                let ci = coedges_by_id[&cid];
                let ei = edges_by_id[&body.coedges[ci].edge];
                let orient = body.coedges[ci].orientation;
                let (a_id, b_id) = if orient == Orientation::Forward {
                    (&body.edges[ei].start, &body.edges[ei].end)
                } else {
                    (&body.edges[ei].end, &body.edges[ei].start)
                };
                let start = project_uv(new_plane, body.vertices[verts_by_id[a_id]].position);
                let end = project_uv(new_plane, body.vertices[verts_by_id[b_id]].position);
                let PCurve2D::Line { domain, .. } = body.coedges[ci].pcurve else {
                    return Err(unsupported(op, "face coedge is not a line pcurve"));
                };
                body.coedges[ci].pcurve = PCurve2D::Line { start, end, domain };
                for k in 0..2 {
                    lo[k] = lo[k].min(start[k]).min(end[k]);
                    hi[k] = hi[k].max(start[k]).max(end[k]);
                }
            }
        }
        body.faces[fi].domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
    }

    super::validate::validate(&body, tolerance)?;
    Ok(EditedBody {
        evolution: same_ids(original),
        body,
    })
}

fn face_vertices(body: &BrepBodyV2, face: &Face) -> R<BTreeSet<VertexId>> {
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let mut out = BTreeSet::new();
    for lid in face.outer_loop.iter().chain(face.inner_loops.iter()) {
        let l = loops
            .get(lid)
            .ok_or_else(|| invalid("transform_face", "missing loop"))?;
        for cid in &l.coedges {
            let c = coedges
                .get(cid)
                .ok_or_else(|| invalid("transform_face", "missing coedge"))?;
            let e = edges
                .get(&c.edge)
                .ok_or_else(|| invalid("transform_face", "missing edge"))?;
            out.insert(e.start.clone());
            out.insert(e.end.clone());
        }
    }
    Ok(out)
}

/// Transform one planar face inside a closed planar B-Rep using Move, Rotate,
/// or Scale and rebuild incident edges/planes/pcurves atomically.
pub fn transform_face(
    body: &BrepBodyV2,
    face_id: &FaceId,
    transform: &BatchTransformV2,
    tolerance: f64,
) -> R<EditedBody> {
    const OP: &str = "transform_face";
    let face = body
        .faces
        .iter()
        .find(|f| &f.id == face_id)
        .ok_or_else(|| invalid(OP, "face not found on body"))?;
    let plane = plane_of(face, OP)?;
    if let BatchTransformV2::Move { world_displacement } = transform {
        let world_normal = body.placement.world_vector(plane.normal)?;
        let len = dot(*world_displacement, *world_displacement).sqrt();
        let proj = dot(*world_displacement, world_normal);
        if len > tolerance && (proj.abs() - len).abs() <= tolerance.max(len * 1e-6) {
            return edit::offset_face(body, face_id, proj, tolerance);
        }
    }
    let vids = face_vertices(body, face)?;
    let mut moved = BTreeMap::new();
    for v in &body.vertices {
        if vids.contains(&v.id) {
            moved.insert(
                v.id.clone(),
                map_local(body.placement, v.position, transform, OP)?,
            );
        }
    }
    rebuild_planar_vertices(body, &moved, tolerance, OP)
}

/// Transform one straight edge inside a closed planar B-Rep using Move, Rotate,
/// or Scale and rebuild incident faces/edges/pcurves atomically.
pub fn transform_edge(
    body: &BrepBodyV2,
    edge_id: &EdgeId,
    transform: &BatchTransformV2,
    tolerance: f64,
) -> R<EditedBody> {
    const OP: &str = "transform_edge";
    let edge = body
        .edges
        .iter()
        .find(|e| &e.id == edge_id)
        .ok_or_else(|| invalid(OP, "edge not found on body"))?;
    if let BatchTransformV2::Move { world_displacement } = transform {
        let f = body.placement.frame();
        let local_delta = Vec3::new(
            dot(*world_displacement, f.x_axis),
            dot(*world_displacement, f.y_axis),
            dot(*world_displacement, f.normal),
        );
        if let Ok(done) = edit::move_edge(body, edge_id, local_delta, tolerance) {
            return Ok(done);
        }
    }
    let mut moved = BTreeMap::new();
    for vid in [&edge.start, &edge.end] {
        let v = body
            .vertices
            .iter()
            .find(|v| &v.id == vid)
            .ok_or_else(|| invalid(OP, "edge vertex not found"))?;
        moved.insert(
            v.id.clone(),
            map_local(body.placement, v.position, transform, OP)?,
        );
    }
    rebuild_planar_vertices(body, &moved, tolerance, OP)
}

pub fn target_body(target: &SubobjectTargetV2) -> &super::command::EntityIdV2 {
    match target {
        SubobjectTargetV2::Face { body, .. } | SubobjectTargetV2::Edge { body, .. } => body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::primitives::create_box;
    use crate::brep::v2::BodyId;

    fn unit_box() -> BrepBodyV2 {
        create_box(
            BodyId("box".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.0,
            2.0,
            2.0,
        )
        .unwrap()
    }

    fn top_face(body: &BrepBodyV2) -> FaceId {
        body.faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.z > 0.9))
            .unwrap()
            .id
            .clone()
    }

    #[test]
    fn extract_face_in_place_and_displaced_produces_open_sheet() {
        let b = unit_box();
        let fid = top_face(&b);
        for d in [Vec3::zero(), Vec3::new(4.0, 0.0, 1.0)] {
            let sheet = extract_face(&b, &fid, BodyId("copy".into()), d, 1e-6).unwrap();
            assert_eq!(sheet.shells[0].kind, ShellKind::Open);
            assert_eq!(sheet.faces.len(), 1);
            assert!((sheet.placement.frame().origin - (b.placement.frame().origin + d)).length() < 1e-9);
        }
    }

    #[test]
    fn extract_edge_translates_world_line() {
        let b = unit_box();
        let eid = b.edges[0].id.clone();
        let c = extract_edge(&b, &eid, Vec3::new(3.0, 0.0, 0.0)).unwrap();
        let Curve3D::Line { start, end } = c else {
            panic!("expected line")
        };
        let Curve3D::Line {
            start: s0,
            end: e0,
        } = b.edges[0].curve
        else {
            panic!("expected source line")
        };
        assert!((start - (s0 + Vec3::new(3.0, 0.0, 0.0))).length() < 1e-9);
        assert!((end - (e0 + Vec3::new(3.0, 0.0, 0.0))).length() < 1e-9);
    }

    #[test]
    fn transform_face_move_scale_and_rotate_rebuild_valid_brep() {
        let b = unit_box();
        let fid = top_face(&b);

        // Pure normal move
        let moved = transform_face(
            &b,
            &fid,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.0, 0.0, 1.5),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(moved.body.faces.len(), 6);

        // Uniform scale around top face center -> valid frustum!
        let scaled = transform_face(
            &b,
            &fid,
            &BatchTransformV2::Scale {
                world_pivot: Vec3::new(0.0, 0.0, 1.0),
                factors: Vec3::new(0.5, 0.5, 1.0),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(scaled.body.faces.len(), 6);

        // Tilt top face 15 deg around Y axis -> valid sloped roof solid!
        let rotated = transform_face(
            &b,
            &fid,
            &BatchTransformV2::RotateAngle {
                world_pivot: Vec3::new(0.0, 0.0, 1.0),
                world_axis: Vec3::unit_y(),
                radians: 15.0_f64.to_radians(),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(rotated.body.faces.len(), 6);
    }

    #[test]
    fn transform_edge_lifts_top_edge_cleanly() {
        let b = unit_box();
        let fid = top_face(&b);
        let f = b.faces.iter().find(|x| x.id == fid).unwrap();
        let lid = f.outer_loop.as_ref().unwrap();
        let l = b.loops.iter().find(|x| &x.id == lid).unwrap();
        let cid = &l.coedges[0];
        let eid = b.coedges.iter().find(|c| &c.id == cid).unwrap().edge.clone();

        let lifted = transform_edge(
            &b,
            &eid,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.0, 0.0, 0.5),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(lifted.body.faces.len(), 6);
    }
}
