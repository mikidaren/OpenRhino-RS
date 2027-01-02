//! Standalone B-Rep sub-object extraction (Alt-drag duplicate / Copy) and
//! direct Move/Rotate/Scale rebuild on owned planar faces and straight edges.
//! Sources remain immutable until the session validates and commits.
use super::command::SubobjectTargetV2;
use super::edit::{self, same_ids, EditedBody};
use super::error::BrepV2Error;
use super::session::session_batch_types::BatchTransformV2;
use super::sweep_extrude::ProfileSegment;
use super::{
    BrepBodyV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop, LoopId,
    MergedTopology, Orientation, PCurve2D, ParameterRange, PreservedTopology, RigidPlacement,
    Shell, ShellId, ShellKind, SplitTopology, Surface3D, SurfaceDomain, TopologyEvolution,
    TopologyId, TopologyRef, Vertex, VertexId,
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
            if !factor.is_finite() || *factor == 0. {
                return Err(invalid(op, "scale factor must be finite and nonzero"));
            }
            let axis = norm(*world_axis).ok_or_else(|| invalid(op, "scale axis is zero"))?;
            let d = p - *world_pivot;
            let proj = dot(d, axis);
            if factor.abs() <= 1e-9 {
                // Keep the scaled axial coordinate instead of subtracting it
                // from the much larger unscaled projection.
                *world_pivot + ((d - axis * proj) + axis * (proj * *factor))
            } else {
                *world_pivot + d + axis * (proj * (*factor - 1.0))
            }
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
    if super::native_subd::candidate(body) {
        let f = body.placement.frame();
        let placement = RigidPlacement::try_from(Plane {
            origin: f.origin + world_displacement,
            x_axis: f.x_axis, y_axis: f.y_axis, normal: f.normal,
        })?;
        return super::native_subd::extract_cage_face(body, face_id, output_id, placement);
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

    let schema = if super::section_sweep::factored(body) {
        super::section_sweep::certificate(body, tolerance)?;
        if !matches!(face.surface, Surface3D::Plane { frame }
            if frame.origin.z == 0. && frame.normal == -Vec3::unit_z())
        {
            return Err(invalid(OP, "standalone face format cannot retain the factored SectionSweep chart"));
        }
        // Bottom support and rim are original Cartesian coordinates.
        super::BrepSchemaV2::V2
    } else {
        body.schema.clone()
    };
    let extracted = BrepBodyV2 {
        schema,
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
    if super::section_sweep::factored(body) {
        super::section_sweep::certificate(body, 1e-9)?;
        if !matches!(edge.curve, Curve3D::Line { start, end } if start.z == 0. && end.z == 0.) {
            return Err(invalid(OP, "standalone curve format cannot retain the factored SectionSweep master"));
        }
    }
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

enum RefitFace {
    Planar(Plane),
    NonPlanar,
}

fn refit_face_plane(
    body: &BrepBodyV2,
    face: &Face,
    loops_by_id: &BTreeMap<LoopId, usize>,
    coedges_by_id: &BTreeMap<CoedgeId, usize>,
    edges_by_id: &BTreeMap<EdgeId, usize>,
    verts_by_id: &BTreeMap<VertexId, usize>,
    old_plane: Plane,
    tolerance: f64,
    op: &'static str,
) -> R<RefitFace> {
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
    // Newell polygon normal over the face's CCW outer loop is already the
    // outward normal — never flip against old_plane.normal or >90 deg rotations
    // invert winding and fail validation.
    let origin = ring[0];
    let mut n = Vec3::zero();
    for i in 0..ring.len() {
        let a = ring[i] - origin;
        let b = ring[(i + 1) % ring.len()] - origin;
        n = n + cross(a, b);
    }
    let mut normal = norm(n).ok_or_else(|| unstable(op, "transformed face is degenerate"))?;
    if face.orientation == Orientation::Reversed {
        normal = -normal;
    }
    // Use the same model incidence tolerance as the rebuilt UV trims.
    // A measurable warp needs the existing split into exact planar faces.
    let mut keeps_old_chart = dot(normal, old_plane.normal) > 0.;
    let mut has_arc_trim = false;
    for lid in face.outer_loop.iter().chain(face.inner_loops.iter()) {
        for cid in &body.loops[loops_by_id[lid]].coedges {
            let c = &body.coedges[coedges_by_id[cid]];
            has_arc_trim |= matches!(c.pcurve, PCurve2D::Arc { .. });
            let e = &body.edges[edges_by_id[&c.edge]];
            for vid in [&e.start, &e.end] {
                let p = body.vertices[verts_by_id[vid]].position;
                if dot(p - origin, normal).abs() > tolerance {
                    return Ok(RefitFace::NonPlanar);
                }
                keeps_old_chart &= dot(p - old_plane.origin, old_plane.normal).abs() <= tolerance;
            }
        }
    }
    // Arc masters are untouched by the straight-edge rebuild. Keep their
    // original UV chart when the edited boundary still lies on that plane.
    if has_arc_trim && keeps_old_chart {
        return Ok(RefitFace::Planar(old_plane));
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
    Ok(RefitFace::Planar(Plane {
        origin,
        x_axis,
        y_axis,
        normal,
    }))
}

fn next_unique_id(used: &mut BTreeSet<String>, base: &str) -> String {
    if used.insert(base.to_string()) {
        return base.to_string();
    }
    let mut k = 1usize;
    loop {
        let candidate = format!("{base}_{k}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        k += 1;
    }
}

fn triangle_plane(a: Vec3, b: Vec3, c: Vec3, tol: f64) -> Option<Plane> {
    let ab = b - a;
    let ac = c - a;
    let n = cross(ab, ac);
    let area2 = dot(n, n).sqrt();
    if !area2.is_finite() || area2 <= tol * tol {
        return None;
    }
    let normal = norm(n)?;
    let x_axis = norm(ab)?;
    let y_axis = norm(cross(normal, x_axis))?;
    Some(Plane {
        origin: a,
        x_axis,
        y_axis,
        normal,
    })
}

fn update_face_pcurves_and_domain(
    body: &mut BrepBodyV2,
    fi: usize,
    frame: Plane,
    loops_by_id: &BTreeMap<LoopId, usize>,
    coedges_by_id: &BTreeMap<CoedgeId, usize>,
    edges_by_id: &BTreeMap<EdgeId, usize>,
    verts_by_id: &BTreeMap<VertexId, usize>,
    op: &'static str,
) -> R<()> {
    let same_chart = plane_of(&body.faces[fi], op)? == frame;
    body.faces[fi].surface = Surface3D::Plane { frame };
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
            let start = project_uv(frame, body.vertices[verts_by_id[a_id]].position);
            let end = project_uv(frame, body.vertices[verts_by_id[b_id]].position);
            let bounds = match body.coedges[ci].pcurve {
                PCurve2D::Line { domain, .. } => {
                    body.coedges[ci].pcurve = PCurve2D::Line { start, end, domain };
                    ProfileSegment::Line { start, end }.bounds()
                }
                PCurve2D::Arc { center, radius, angles, .. } if same_chart => ProfileSegment::Arc {
                    center,
                    radius,
                    start_angle: angles.min,
                    sweep_angle: angles.max - angles.min,
                }
                .bounds(),
                _ => return Err(unsupported(op, "cannot rebuild the face's curved pcurve in a new chart")),
            };
            for k in 0..2 {
                lo[k] = lo[k].min(bounds.0[k]);
                hi[k] = hi[k].max(bounds.1[k]);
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
    Ok(())
}

fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn body_topology_ids(body: &BrepBodyV2) -> BTreeSet<TopologyId> {
    let mut ids = BTreeSet::new();
    ids.insert(TopologyId::Body(body.id.clone()));
    for s in &body.shells {
        ids.insert(TopologyId::Shell(s.id.clone()));
    }
    for f in &body.faces {
        ids.insert(TopologyId::Face(f.id.clone()));
    }
    for l in &body.loops {
        ids.insert(TopologyId::Loop(l.id.clone()));
    }
    for c in &body.coedges {
        ids.insert(TopologyId::Coedge(c.id.clone()));
    }
    for e in &body.edges {
        ids.insert(TopologyId::Edge(e.id.clone()));
    }
    for v in &body.vertices {
        ids.insert(TopologyId::Vertex(v.id.clone()));
    }
    ids
}

fn newell_normal_vec(points: &[Vec3]) -> Vec3 {
    let mut n = Vec3::zero();
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        n.x += (a.y - b.y) * (a.z + b.z);
        n.y += (a.z - b.z) * (a.x + b.x);
        n.z += (a.x - b.x) * (a.y + b.y);
    }
    n
}

fn collapse_coincident_topology(
    body: &mut BrepBodyV2,
    moved_set: &BTreeSet<VertexId>,
    tolerance: f64,
    op: &'static str,
) -> R<(
    BTreeSet<VertexId>,
    Vec<(Vec<VertexId>, VertexId)>,
    Vec<(Vec<EdgeId>, EdgeId)>,
)> {
    let nv = body.vertices.len();
    let mut parent: Vec<usize> = (0..nv).collect();
    for i in 0..nv {
        for j in (i + 1)..nv {
            let vi = &body.vertices[i].id;
            let vj = &body.vertices[j].id;
            if !moved_set.contains(vi) && !moved_set.contains(vj) {
                continue;
            }
            // A real feature above the modelling tolerance is not coincident.
            if body.vertices[i].position.distance(body.vertices[j].position) <= tolerance {
                let ri = uf_find(&mut parent, i);
                let rj = uf_find(&mut parent, j);
                if ri != rj {
                    parent[rj] = ri;
                }
            }
        }
    }

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..nv {
        groups.entry(uf_find(&mut parent, i)).or_default().push(i);
    }

    let mut vertex_canon: BTreeMap<VertexId, VertexId> = BTreeMap::new();
    let mut vertex_merges: Vec<(Vec<VertexId>, VertexId)> = Vec::new();
    let mut affected_vertices = moved_set.clone();

    for members in groups.values() {
        if members.len() <= 1 {
            let vid = body.vertices[members[0]].id.clone();
            vertex_canon.insert(vid.clone(), vid);
            continue;
        }
        // Prefer an unmoved vertex (smallest ID), otherwise smallest ID overall.
        let mut sorted = members.clone();
        sorted.sort_by(|&a, &b| {
            let ma = moved_set.contains(&body.vertices[a].id);
            let mb = moved_set.contains(&body.vertices[b].id);
            ma.cmp(&mb)
                .then_with(|| body.vertices[a].id.0.cmp(&body.vertices[b].id.0))
        });
        let canon_idx = sorted[0];
        let canon_id = body.vertices[canon_idx].id.clone();
        let canon_pos = body.vertices[canon_idx].position;
        let mut from_ids = Vec::with_capacity(members.len());
        for &m in members {
            let vid = body.vertices[m].id.clone();
            vertex_canon.insert(vid.clone(), canon_id.clone());
            affected_vertices.insert(vid.clone());
            from_ids.push(vid);
            body.vertices[m].position = canon_pos;
        }
        from_ids.sort_by(|a, b| a.0.cmp(&b.0));
        vertex_merges.push((from_ids, canon_id));
    }

    if vertex_merges.is_empty() {
        return Ok((affected_vertices, Vec::new(), Vec::new()));
    }

    // Validate the straight masters incident to the collapse.
    for e in &body.edges {
        if affected_vertices.contains(&e.start) || affected_vertices.contains(&e.end) {
            if !matches!(e.curve, Curve3D::Line { .. }) {
                return Err(unsupported(
                    op,
                    "only straight edges support vertex-rebuild collapse",
                ));
            }
        }
    }
    let edges_idx: BTreeMap<EdgeId, usize> = body
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.clone(), i))
        .collect();
    let coedges_idx: BTreeMap<CoedgeId, usize> = body
        .coedges
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.clone(), i))
        .collect();
    let loops_idx: BTreeMap<LoopId, usize> = body
        .loops
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id.clone(), i))
        .collect();
    let verts_idx: BTreeMap<VertexId, usize> = body
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (v.id.clone(), i))
        .collect();

    // Only the outer boundary is reclassified below. An untouched hole
    // can stay on a rebuilt cap, and the normal face/shell validation
    // certifies its containment and manifoldness after the weld.
    let merged_vertices: BTreeSet<_> = vertex_merges.iter()
        .flat_map(|(from, _)| from.iter().cloned())
        .collect();
    for f in &body.faces {
        let collapses_inner_loop = f.inner_loops.iter().any(|lid| {
            body.loops[loops_idx[lid]].coedges.iter().any(|cid| {
                let e = &body.edges[edges_idx[&body.coedges[coedges_idx[cid]].edge]];
                merged_vertices.contains(&e.start) || merged_vertices.contains(&e.end)
            })
        });
        if collapses_inner_loop {
            return Err(unsupported(op, "collapsing a vertex on an inner loop is not supported"));
        }
    }

    // Track whether each original edge had both endpoints in moved_set (for keep tie-breaking).
    let edge_both_moved: BTreeMap<EdgeId, bool> = body
        .edges
        .iter()
        .map(|e| {
            (
                e.id.clone(),
                moved_set.contains(&e.start) && moved_set.contains(&e.end),
            )
        })
        .collect();

    // Remap edge endpoints through canonical vertices and detect collapsed edges.
    let mut collapsed_edges: BTreeSet<EdgeId> = BTreeSet::new();
    let mut remapped_edges = BTreeSet::new();
    for e in &mut body.edges {
        let start = &vertex_canon[&e.start];
        let end = &vertex_canon[&e.end];
        if *start != e.start || *end != e.end {
            remapped_edges.insert(e.id.clone());
            if start == end {
                collapsed_edges.insert(e.id.clone());
            }
            e.start = start.clone();
            e.end = end.clone();
        }
    }

    // Strip collapsed edges from loops and classify surviving vs degenerate faces.
    let mut surviving_face_ids: BTreeSet<FaceId> = BTreeSet::new();
    let mut surviving_loop_ids: BTreeSet<LoopId> = BTreeSet::new();
    let mut surviving_coedge_ids: BTreeSet<CoedgeId> = BTreeSet::new();
    let mut face_shell_kind: BTreeMap<FaceId, ShellKind> = BTreeMap::new();
    for s in &body.shells {
        for fid in &s.faces {
            face_shell_kind.insert(fid.clone(), s.kind.clone());
        }
    }

    let edges_by_id_now: BTreeMap<EdgeId, usize> = body
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.clone(), i))
        .collect();

    for f in &body.faces {
        let Some(outer_id) = f.outer_loop.as_ref() else {
            continue;
        };
        let li = loops_idx[outer_id];
        let kept_cids: Vec<CoedgeId> = body.loops[li]
            .coedges
            .iter()
            .filter(|cid| !collapsed_edges.contains(&body.coedges[coedges_idx[*cid]].edge))
            .cloned()
            .collect();
        if kept_cids.len() < 3 {
            continue;
        }
        let mut ring_ids = Vec::with_capacity(kept_cids.len());
        let mut ring_pos = Vec::with_capacity(kept_cids.len());
        let mut unique_ring = BTreeSet::new();
        let mut has_repeat = false;
        for cid in &kept_cids {
            let c = &body.coedges[coedges_idx[cid]];
            let e = &body.edges[edges_by_id_now[&c.edge]];
            let vid = if c.orientation == Orientation::Forward {
                e.start.clone()
            } else {
                e.end.clone()
            };
            if !unique_ring.insert(vid.clone()) {
                has_repeat = true;
                break;
            }
            ring_pos.push(body.vertices[verts_idx[&vid]].position);
            ring_ids.push(vid);
        }
        if has_repeat {
            continue;
        }
        let n = newell_normal_vec(&ring_pos);
        if norm(n).is_none() || dot(n, n).sqrt() <= tolerance {
            continue;
        }
        body.loops[li].coedges = kept_cids.clone();
        surviving_face_ids.insert(f.id.clone());
        surviving_loop_ids.insert(outer_id.clone());
        for lid in &f.inner_loops {
            surviving_loop_ids.insert(lid.clone());
            for cid in &body.loops[loops_idx[lid]].coedges {
                surviving_coedge_ids.insert(cid.clone());
            }
        }
        for cid in kept_cids {
            surviving_coedge_ids.insert(cid);
        }
    }

    // A collapsed face has no carrier for its untouched inner boundary.
    // Do not silently erase that trim when pruning the degenerate outer ring.
    if body.faces.iter().any(|f| {
        !f.inner_loops.is_empty() && !surviving_face_ids.contains(&f.id)
    }) {
        return Err(unstable(op, "transform collapses a face that owns an inner loop"));
    }

    body.faces.retain(|f| surviving_face_ids.contains(&f.id));
    body.loops.retain(|l| surviving_loop_ids.contains(&l.id));
    body.coedges
        .retain(|c| surviving_coedge_ids.contains(&c.id));
    for s in &mut body.shells {
        s.faces.retain(|fid| surviving_face_ids.contains(fid));
        if s.kind != ShellKind::Open && s.faces.len() < 4 {
            return Err(unstable(op, "transform collapses the solid"));
        }
    }
    body.shells.retain(|s| !s.faces.is_empty());

    // Equal endpoint pairs prove the same rebuilt straight line, not the
    // same curve (the two semicircles of one bore share both vertices).
    let used_edge_ids: BTreeSet<EdgeId> = body.coedges.iter().map(|c| c.edge.clone()).collect();
    let mut edge_groups: BTreeMap<(String, String), Vec<EdgeId>> = BTreeMap::new();
    for e in &body.edges {
        if !used_edge_ids.contains(&e.id) || !matches!(e.curve, Curve3D::Line { .. }) {
            continue;
        }
        let key = if e.start.0 <= e.end.0 {
            (e.start.0.clone(), e.end.0.clone())
        } else {
            (e.end.0.clone(), e.start.0.clone())
        };
        edge_groups.entry(key).or_default().push(e.id.clone());
    }

    let edge_map_before: BTreeMap<EdgeId, (VertexId, VertexId)> = body
        .edges
        .iter()
        .map(|e| (e.id.clone(), (e.start.clone(), e.end.clone())))
        .collect();
    let mut edge_canon: BTreeMap<EdgeId, EdgeId> = BTreeMap::new();
    let mut edge_merges: Vec<(Vec<EdgeId>, EdgeId)> = Vec::new();
    for mut group in edge_groups.into_values() {
        if group.len() < 2 || !group.iter().any(|id| remapped_edges.contains(id)) {
            continue;
        }
        group.sort_by(|a, b| {
            let ba = *edge_both_moved.get(a).unwrap_or(&false);
            let bb = *edge_both_moved.get(b).unwrap_or(&false);
            ba.cmp(&bb).then_with(|| a.0.cmp(&b.0))
        });
        let keep = group[0].clone();
        for eid in &group {
            edge_canon.insert(eid.clone(), keep.clone());
        }
        let mut from_sorted = group.clone();
        from_sorted.sort_by(|a, b| a.0.cmp(&b.0));
        edge_merges.push((from_sorted, keep));
    }

    for c in &mut body.coedges {
        let old_eid = c.edge.clone();
        if let Some(new_eid) = edge_canon.get(&old_eid).filter(|id| **id != old_eid) {
            let (ou, ov) = &edge_map_before[&old_eid];
            let (cu, cv) = if c.orientation == Orientation::Forward {
                (ou, ov)
            } else {
                (ov, ou)
            };
            let (ku, kv) = &edge_map_before[new_eid];
            c.edge = new_eid.clone();
            c.orientation = if cu == ku && cv == kv {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
        }
    }

    // Re-pair twins and check manifoldness across all surviving edges.
    let mut coedge_shell_kind: BTreeMap<CoedgeId, ShellKind> = BTreeMap::new();
    let loop_map: BTreeMap<LoopId, usize> = body
        .loops
        .iter()
        .enumerate()
        .map(|(i, l)| (l.id.clone(), i))
        .collect();
    for f in &body.faces {
        let kind = face_shell_kind
            .get(&f.id)
            .cloned()
            .unwrap_or(ShellKind::Outer);
        for lid in f.outer_loop.iter().chain(f.inner_loops.iter()) {
            for cid in &body.loops[loop_map[lid]].coedges {
                coedge_shell_kind.insert(cid.clone(), kind.clone());
            }
        }
    }

    let mut edge_uses: BTreeMap<EdgeId, Vec<usize>> = BTreeMap::new();
    for (ci, c) in body.coedges.iter().enumerate() {
        edge_uses.entry(c.edge.clone()).or_default().push(ci);
    }
    for c in &mut body.coedges {
        c.twin = None;
    }
    for (_eid, uses) in &edge_uses {
        match uses.as_slice() {
            &[a] => {
                let kind = coedge_shell_kind
                    .get(&body.coedges[a].id)
                    .cloned()
                    .unwrap_or(ShellKind::Outer);
                if kind != ShellKind::Open {
                    return Err(unstable(op, "transform creates a non-manifold edge"));
                }
            }
            &[a, b] => {
                if body.coedges[a].orientation == body.coedges[b].orientation {
                    return Err(unstable(op, "transform creates a non-manifold edge"));
                }
                let ida = body.coedges[a].id.clone();
                let idb = body.coedges[b].id.clone();
                body.coedges[a].twin = Some(idb);
                body.coedges[b].twin = Some(ida);
            }
            _ => return Err(unstable(op, "transform creates a non-manifold edge")),
        }
    }

    // Garbage-collect unreferenced edges and vertices.
    body.edges.retain(|e| edge_uses.contains_key(&e.id));
    let used_verts: BTreeSet<VertexId> = body
        .edges
        .iter()
        .flat_map(|e| [e.start.clone(), e.end.clone()])
        .collect();
    body.vertices.retain(|v| used_verts.contains(&v.id));

    Ok((affected_vertices, vertex_merges, edge_merges))
}

fn rebuild_planar_vertices(
    original: &BrepBodyV2,
    moved_vertices: &BTreeMap<VertexId, Vec3>,
    tolerance: f64,
    op: &'static str,
) -> R<EditedBody> {
    // A native SubD body carries the authoritative shared control cage.
    // Its bilinear charts are not independently editable planar B-Rep faces.
    // Rebuild the cage once from the selected control positions, retaining all
    // native incidence IDs, crease weights and smooth/flat mode.
    if let super::BrepSchemaV2::SubD(meta) = &original.schema {
        let mut cage = super::native_subd::to_cage(original)?;
        for (i, vertex) in original.vertices.iter().enumerate() {
            if let Some(&position) = moved_vertices.get(&vertex.id) {
                cage.vertices[i] = position;
            }
        }
        let body = super::native_subd::rebuild_same_topology(original, &cage, meta.mode)?;
        return Ok(EditedBody { evolution: same_ids(original), body });
    }

    let mut body = original.clone();
    let initial_verts: BTreeMap<_, _> = body
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (v.id.clone(), i))
        .collect();
    for (vid, pos) in moved_vertices {
        let idx = *initial_verts
            .get(vid)
            .ok_or_else(|| invalid(op, "vertex not found"))?;
        body.vertices[idx].position = *pos;
    }

    let moved_set: BTreeSet<_> = moved_vertices.keys().cloned().collect();
    let (affected_vertices, vertex_merges, edge_merges) =
        collapse_coincident_topology(&mut body, &moved_set, tolerance, op)?;
    let did_collapse = !vertex_merges.is_empty();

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

    for e in &mut body.edges {
        if !affected_vertices.contains(&e.start) && !affected_vertices.contains(&e.end) {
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
                    affected_vertices.contains(&e.start) || affected_vertices.contains(&e.end)
                })
            });
        if touches {
            dirty_faces.push(fi);
        }
    }

    let mut used_ids: BTreeSet<String> = body
        .faces
        .iter()
        .map(|x| x.id.0.clone())
        .chain(body.loops.iter().map(|x| x.id.0.clone()))
        .chain(body.edges.iter().map(|x| x.id.0.clone()))
        .chain(body.coedges.iter().map(|x| x.id.0.clone()))
        .collect();
    let mut split_faces: Vec<(FaceId, Vec<FaceId>)> = Vec::new();
    let mut created_ids: Vec<TopologyId> = Vec::new();

    for fi in dirty_faces {
        let old_plane = plane_of(&body.faces[fi], op)?;
        match refit_face_plane(
            &body,
            &body.faces[fi],
            &loops_by_id,
            &coedges_by_id,
            &edges_by_id,
            &verts_by_id,
            old_plane,
            tolerance,
            op,
        )? {
            RefitFace::Planar(new_plane) => {
                update_face_pcurves_and_domain(
                    &mut body,
                    fi,
                    new_plane,
                    &loops_by_id,
                    &coedges_by_id,
                    &edges_by_id,
                    &verts_by_id,
                    op,
                )?;
            }
            RefitFace::NonPlanar => {
                if !body.faces[fi].inner_loops.is_empty() {
                    return Err(unsupported(
                        op,
                        "non-planar face with holes cannot be triangulated",
                    ));
                }
                let outer_id = body.faces[fi]
                    .outer_loop
                    .clone()
                    .ok_or_else(|| invalid(op, "face has no outer loop"))?;
                let outer_cids = body.loops[loops_by_id[&outer_id]].coedges.clone();
                let n = outer_cids.len();
                if n < 4 {
                    return Err(unstable(op, "triangular face cannot be non-planar"));
                }
                let mut ring_verts = Vec::with_capacity(n);
                for cid in &outer_cids {
                    let c = &body.coedges[coedges_by_id[cid]];
                    let e = &body.edges[edges_by_id[&c.edge]];
                    let vid = if c.orientation == Orientation::Forward {
                        e.start.clone()
                    } else {
                        e.end.clone()
                    };
                    ring_verts.push(vid);
                }
                let ring_pos: Vec<Vec3> = ring_verts
                    .iter()
                    .map(|vid| body.vertices[verts_by_id[vid]].position)
                    .collect();
                let vpos = |idx: usize| ring_pos[idx];

                // Choose diagonals and ordered triangle coedge triples.
                // Each diagonal is (start_idx, end_idx).
                let (rot, diags): (usize, Vec<(usize, usize)>) = if n == 4 {
                    let p0 = vpos(0);
                    let p1 = vpos(1);
                    let p2 = vpos(2);
                    let p3 = vpos(3);
                    let d02_ok = p0.distance(p2) > tolerance
                        && triangle_plane(p0, p1, p2, tolerance).is_some()
                        && triangle_plane(p2, p3, p0, tolerance).is_some();
                    let d13_ok = p1.distance(p3) > tolerance
                        && triangle_plane(p1, p2, p3, tolerance).is_some()
                        && triangle_plane(p3, p0, p1, tolerance).is_some();
                    match (d02_ok, d13_ok) {
                        (true, true) => {
                            if p0.distance(p2) <= p1.distance(p3) {
                                (0, vec![(0, 2)])
                            } else {
                                (1, vec![(1, 3)])
                            }
                        }
                        (true, false) => (0, vec![(0, 2)]),
                        (false, true) => (1, vec![(1, 3)]),
                        (false, false) => {
                            return Err(unstable(op, "warped quad has no valid diagonal"))
                        }
                    }
                } else {
                    for k in 1..(n - 1) {
                        if triangle_plane(vpos(0), vpos(k), vpos(k + 1), tolerance).is_none() {
                            return Err(unstable(op, "warped face triangle is degenerate"));
                        }
                    }
                    let mut list = Vec::with_capacity(n - 3);
                    for k in 2..(n - 1) {
                        if vpos(0).distance(vpos(k)) <= tolerance {
                            return Err(unstable(op, "warped face diagonal collapses"));
                        }
                        list.push((0, k));
                    }
                    (0, list)
                };

                let orig_face_id = body.faces[fi].id.clone();
                let mut edges_by_id = edges_by_id.clone();
                let mut coedges_by_id = coedges_by_id.clone();
                let mut loops_by_id = loops_by_id.clone();

                // Build diagonal edges and twin coedges.
                // diag_pairs[d] = (coedge_fwd_start_to_end, coedge_rev_end_to_start).
                let mut diag_pairs = Vec::with_capacity(diags.len());
                for (di, (a_idx, b_idx)) in diags.iter().enumerate() {
                    let va = ring_verts[*a_idx].clone();
                    let vb = ring_verts[*b_idx].clone();
                    let pa = vpos(*a_idx);
                    let pb = vpos(*b_idx);
                    let eid = EdgeId(next_unique_id(
                        &mut used_ids,
                        &format!("{}:diag_{di}", orig_face_id.0),
                    ));
                    let cf = CoedgeId(next_unique_id(
                        &mut used_ids,
                        &format!("{}:diag_{di}_f", orig_face_id.0),
                    ));
                    let cr = CoedgeId(next_unique_id(
                        &mut used_ids,
                        &format!("{}:diag_{di}_r", orig_face_id.0),
                    ));
                    let unit_dom = ParameterRange { min: 0.0, max: 1.0 };
                    edges_by_id.insert(eid.clone(), body.edges.len());
                    body.edges.push(Edge {
                        id: eid.clone(),
                        curve: Curve3D::Line { start: pa, end: pb },
                        domain: unit_dom,
                        start: va,
                        end: vb,
                    });
                    coedges_by_id.insert(cf.clone(), body.coedges.len());
                    body.coedges.push(Coedge {
                        id: cf.clone(),
                        edge: eid.clone(),
                        orientation: Orientation::Forward,
                        pcurve: PCurve2D::Line {
                            start: [0.0, 0.0],
                            end: [1.0, 0.0],
                            domain: unit_dom,
                        },
                        twin: Some(cr.clone()),
                    });
                    coedges_by_id.insert(cr.clone(), body.coedges.len());
                    body.coedges.push(Coedge {
                        id: cr.clone(),
                        edge: eid.clone(),
                        orientation: Orientation::Reversed,
                        pcurve: PCurve2D::Line {
                            start: [1.0, 0.0],
                            end: [0.0, 0.0],
                            domain: unit_dom,
                        },
                        twin: Some(cf.clone()),
                    });
                    created_ids.push(TopologyId::Edge(eid));
                    created_ids.push(TopologyId::Coedge(cf.clone()));
                    created_ids.push(TopologyId::Coedge(cr.clone()));
                    diag_pairs.push((cf, cr));
                }

                // Assemble ordered triangle vertex indices and coedge IDs.
                let tris: Vec<([usize; 3], Vec<CoedgeId>)> = if n == 4 {
                    let i0 = rot;
                    let i1 = (rot + 1) % 4;
                    let i2 = (rot + 2) % 4;
                    let i3 = (rot + 3) % 4;
                    let (df, dr) = diag_pairs[0].clone();
                    vec![
                        (
                            [i0, i1, i2],
                            vec![outer_cids[i0].clone(), outer_cids[i1].clone(), dr],
                        ),
                        (
                            [i2, i3, i0],
                            vec![outer_cids[i2].clone(), outer_cids[i3].clone(), df],
                        ),
                    ]
                } else {
                    let mut out = Vec::with_capacity(n - 2);
                    for t in 0..(n - 2) {
                        let c0 = if t == 0 {
                            outer_cids[0].clone()
                        } else {
                            diag_pairs[t - 1].0.clone()
                        };
                        let c1 = outer_cids[t + 1].clone();
                        let c2 = if t == n - 3 {
                            outer_cids[n - 1].clone()
                        } else {
                            diag_pairs[t].1.clone()
                        };
                        out.push(([0, t + 1, t + 2], vec![c0, c1, c2]));
                    }
                    out
                };

                let mut result_face_ids = Vec::with_capacity(tris.len());
                let shell_idx = body
                    .shells
                    .iter()
                    .position(|s| s.faces.iter().any(|id| id == &orig_face_id));
                let orig_orient = body.faces[fi].orientation;

                for (ti, ([ia, ib, ic], cids)) in tris.into_iter().enumerate() {
                    let frame = triangle_plane(vpos(ia), vpos(ib), vpos(ic), tolerance)
                        .ok_or_else(|| unstable(op, "warped face triangle is degenerate"))?;
                    let target_fi = if ti == 0 {
                        let li = loops_by_id[&outer_id];
                        body.loops[li].coedges = cids;
                        result_face_ids.push(orig_face_id.clone());
                        fi
                    } else {
                        let new_lid = LoopId(next_unique_id(
                            &mut used_ids,
                            &format!("{}:tri_loop_{ti}", orig_face_id.0),
                        ));
                        let new_fid = FaceId(next_unique_id(
                            &mut used_ids,
                            &format!("{}:tri_{ti}", orig_face_id.0),
                        ));
                        loops_by_id.insert(new_lid.clone(), body.loops.len());
                        body.loops.push(Loop {
                            id: new_lid.clone(),
                            coedges: cids,
                        });
                        created_ids.push(TopologyId::Loop(new_lid.clone()));
                        let new_idx = body.faces.len();
                        body.faces.push(Face {
                            id: new_fid.clone(),
                            surface: Surface3D::Plane { frame },
                            domain: SurfaceDomain {
                                u: ParameterRange { min: 0.0, max: 1.0 },
                                v: ParameterRange { min: 0.0, max: 1.0 },
                            },
                            outer_loop: Some(new_lid),
                            inner_loops: Vec::new(),
                            orientation: orig_orient,
                        });
                        if let Some(si) = shell_idx {
                            body.shells[si].faces.push(new_fid.clone());
                        }
                        result_face_ids.push(new_fid);
                        new_idx
                    };
                    update_face_pcurves_and_domain(
                        &mut body,
                        target_fi,
                        frame,
                        &loops_by_id,
                        &coedges_by_id,
                        &edges_by_id,
                        &verts_by_id,
                        op,
                    )?;
                }
                split_faces.push((orig_face_id, result_face_ids));
            }
        }
    }

    super::validate::validate(&body, tolerance)?;
    if !did_collapse {
        let mut evolution = same_ids(original);
        if !split_faces.is_empty() {
            let body_id = body.id.clone();
            let split_set: BTreeSet<_> =
                split_faces.iter().map(|(orig, _)| orig.clone()).collect();
            evolution.preserved.retain(|p| match &p.from.entity {
                TopologyId::Face(fid) => !split_set.contains(fid),
                _ => true,
            });
            for (orig, into) in split_faces {
                evolution.split.push(SplitTopology {
                    from: TopologyRef {
                        body: body_id.clone(),
                        entity: TopologyId::Face(orig),
                    },
                    into: into
                        .into_iter()
                        .map(|fid| TopologyRef {
                            body: body_id.clone(),
                            entity: TopologyId::Face(fid),
                        })
                        .collect(),
                });
            }
            for entity in created_ids {
                evolution.created.push(TopologyRef {
                    body: body_id.clone(),
                    entity,
                });
            }
        }
        return Ok(EditedBody { evolution, body });
    }

    let body_id = body.id.clone();
    let before_ids = body_topology_ids(original);
    let after_ids = body_topology_ids(&body);
    let mut merged = Vec::new();
    let mut merged_from_set: BTreeSet<TopologyId> = BTreeSet::new();
    let mut merged_into_set: BTreeSet<TopologyId> = BTreeSet::new();
    for (from_vs, into_v) in vertex_merges {
        let into = TopologyId::Vertex(into_v);
        merged_into_set.insert(into.clone());
        let from: Vec<TopologyRef> = from_vs
            .into_iter()
            .map(|vid| {
                let ent = TopologyId::Vertex(vid);
                merged_from_set.insert(ent.clone());
                TopologyRef {
                    body: body_id.clone(),
                    entity: ent,
                }
            })
            .collect();
        merged.push(MergedTopology {
            from,
            into: TopologyRef {
                body: body_id.clone(),
                entity: into,
            },
        });
    }
    for (from_es, into_e) in edge_merges {
        let into = TopologyId::Edge(into_e);
        merged_into_set.insert(into.clone());
        let from: Vec<TopologyRef> = from_es
            .into_iter()
            .map(|eid| {
                let ent = TopologyId::Edge(eid);
                merged_from_set.insert(ent.clone());
                TopologyRef {
                    body: body_id.clone(),
                    entity: ent,
                }
            })
            .collect();
        merged.push(MergedTopology {
            from,
            into: TopologyRef {
                body: body_id.clone(),
                entity: into,
            },
        });
    }

    let split_set: BTreeSet<TopologyId> = split_faces
        .iter()
        .map(|(orig, _)| TopologyId::Face(orig.clone()))
        .collect();
    let split = split_faces
        .into_iter()
        .map(|(orig, into)| SplitTopology {
            from: TopologyRef {
                body: body_id.clone(),
                entity: TopologyId::Face(orig),
            },
            into: into
                .into_iter()
                .map(|fid| TopologyRef {
                    body: body_id.clone(),
                    entity: TopologyId::Face(fid),
                })
                .collect(),
        })
        .collect();
    let created = created_ids
        .into_iter()
        .map(|entity| TopologyRef {
            body: body_id.clone(),
            entity,
        })
        .collect();
    let deleted = before_ids
        .difference(&after_ids)
        .filter(|ent| !merged_from_set.contains(*ent))
        .cloned()
        .map(|entity| TopologyRef {
            body: body_id.clone(),
            entity,
        })
        .collect();
    let preserved = before_ids
        .intersection(&after_ids)
        .filter(|ent| !split_set.contains(*ent) && !merged_into_set.contains(*ent))
        .cloned()
        .map(|entity| {
            let r = TopologyRef {
                body: body_id.clone(),
                entity,
            };
            PreservedTopology {
                from: r.clone(),
                to: r,
            }
        })
        .collect();
    let evolution = TopologyEvolution {
        preserved,
        merged,
        split,
        created,
        deleted,
    };
    Ok(EditedBody { evolution, body })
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

pub(crate) fn translate_face_rigid(
    body: &BrepBodyV2,
    face_id: &FaceId,
    signed_distance: f64,
    tolerance: f64,
    op: &'static str,
) -> R<EditedBody> {
    edit::check_distance(signed_distance, tolerance)?;
    let face = body
        .faces
        .iter()
        .find(|f| &f.id == face_id)
        .ok_or_else(|| invalid(op, "face not found on body"))?;
    let local_n = edit::normal(face, op)?;
    let local_delta = local_n * signed_distance;
    let vids = face_vertices(body, face)?;
    let mut moved = BTreeMap::new();
    for v in &body.vertices {
        if vids.contains(&v.id) {
            moved.insert(v.id.clone(), v.position + local_delta);
        }
    }
    rebuild_planar_vertices(body, &moved, tolerance, op)
}

pub(crate) fn translate_edge_rigid(
    body: &BrepBodyV2,
    edge_id: &EdgeId,
    local_displacement: Vec3,
    tolerance: f64,
    op: &'static str,
) -> R<EditedBody> {
    if !finite(local_displacement)
        || local_displacement
            .x
            .abs()
            .max(local_displacement.y.abs())
            .max(local_displacement.z.abs())
            <= tolerance
    {
        return Err(invalid(
            op,
            "expected a finite local displacement exceeding the edit tolerance",
        ));
    }
    let edge = body
        .edges
        .iter()
        .find(|e| &e.id == edge_id)
        .ok_or_else(|| invalid(op, "edge not found on body"))?;
    let mut moved = BTreeMap::new();
    for vid in [&edge.start, &edge.end] {
        let v = body
            .vertices
            .iter()
            .find(|v| &v.id == vid)
            .ok_or_else(|| invalid(op, "edge vertex not found"))?;
        moved.insert(v.id.clone(), v.position + local_displacement);
    }
    rebuild_planar_vertices(body, &moved, tolerance, op)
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
    if !super::native_subd::candidate(body) {
        let _plane = plane_of(face, OP)?;
        if let BatchTransformV2::Move { world_displacement } = transform {
            let local_n = edit::normal(face, OP)?;
            let world_normal = body.placement.world_vector(local_n)?;
            let len = dot(*world_displacement, *world_displacement).sqrt();
            let proj = dot(*world_displacement, world_normal);
            // The length difference is quadratic in the angle and can hide
            // a real lateral move. Only the actual lateral residual may vanish.
            let tangent = *world_displacement - world_normal * proj;
            if len > tolerance && tangent.length() <= tolerance {
                if let Ok(done) = edit::push_pull_face(body, face_id, proj, tolerance) {
                    return Ok(done);
                }
            }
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

/// Transform multiple vertices, straight edges, or planar faces on one closed
/// planar B-Rep in a single rebuild so shared vertices move exactly once.
pub fn transform_subobjects(
    body: &BrepBodyV2,
    targets: &[SubobjectTargetV2],
    transform: &BatchTransformV2,
    tolerance: f64,
) -> R<EditedBody> {
    const OP: &str = "transform_subobjects";
    if targets.is_empty() {
        return Err(invalid(OP, "at least one sub-object target is required"));
    }
    let mut vids = BTreeSet::new();
    for target in targets {
        match target {
            SubobjectTargetV2::Vertex { vertex, .. } => {
                if !body.vertices.iter().any(|v| &v.id == vertex) {
                    return Err(invalid(OP, "vertex not found on body"));
                }
                vids.insert(vertex.clone());
            }
            SubobjectTargetV2::Edge { edge, .. } => {
                let e = body
                    .edges
                    .iter()
                    .find(|e| &e.id == edge)
                    .ok_or_else(|| invalid(OP, "edge not found on body"))?;
                vids.insert(e.start.clone());
                vids.insert(e.end.clone());
            }
            SubobjectTargetV2::Face { face, .. } => {
                let f = body
                    .faces
                    .iter()
                    .find(|f| &f.id == face)
                    .ok_or_else(|| invalid(OP, "face not found on body"))?;
                if !super::native_subd::candidate(body) {
                    let _plane = plane_of(f, OP)?;
                }
                vids.extend(face_vertices(body, f)?);
            }
        }
    }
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

/// Extract the world-space point of a durable B-Rep vertex, independently
/// of the display tessellation and with the original body untouched.
pub fn extract_vertex(body: &BrepBodyV2, id: &VertexId, displacement: Vec3) -> R<Vec3> {
    let vertex = body.vertices.iter().find(|v| &v.id == id)
        .ok_or_else(|| invalid("extract_vertex", "vertex not found on body"))?;
    if super::section_sweep::factored(body) {
        super::section_sweep::certificate(body, 1e-9)?;
        if vertex.position.z != 0. {
            return Err(invalid("extract_vertex", "Cartesian point format cannot retain this rational section endpoint"));
        }
    }
    let point = body.placement.world_point(vertex.position)? + displacement;
    if !finite(point) { return Err(invalid("extract_vertex", "copied point is not finite")); }
    Ok(point)
}

/// Deform only the incident topology with the same validated native rebuild
/// used by face/edge manipulation (including warped planar quadrilaterals).
pub fn transform_vertex(body: &BrepBodyV2, id: &VertexId, transform: &BatchTransformV2,
                        tolerance: f64) -> R<EditedBody> {
    const OP: &str = "transform_vertex";
    let vertex = body.vertices.iter().find(|v| &v.id == id)
        .ok_or_else(|| invalid(OP, "vertex not found on body"))?;
    let pos = map_local(body.placement, vertex.position, transform, OP)?;
    rebuild_planar_vertices(body, &BTreeMap::from([(id.clone(),pos)]), tolerance, OP)
}

pub fn target_body(target: &SubobjectTargetV2) -> &super::command::EntityIdV2 {
    match target {
        SubobjectTargetV2::Face { body, .. } | SubobjectTargetV2::Edge { body, .. } | SubobjectTargetV2::Vertex { body, .. } => body,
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

    #[test]
    fn transform_face_in_plane_twist_splits_warped_sides() {
        let b = unit_box();
        let fid = b
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.x > 0.9))
            .unwrap()
            .id
            .clone();
        let twisted = transform_face(
            &b,
            &fid,
            &BatchTransformV2::RotateAngle {
                world_pivot: Vec3::new(1.0, 0.0, 1.0),
                world_axis: Vec3::unit_x(),
                radians: 30.0_f64.to_radians(),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(twisted.body.faces.len(), 10);
        assert_eq!(twisted.evolution.split.len(), 4);
        super::super::validate::validate(&twisted.body, 1e-6).unwrap();
    }

    #[test]
    fn transform_face_tilt_on_rotated_box() {
        let angle = 30.0_f64.to_radians();
        let (s, c) = angle.sin_cos();
        let placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(2.0, 1.0, 0.0),
            x_axis: Vec3::new(c, s, 0.0),
            y_axis: Vec3::new(-s, c, 0.0),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let b = create_box(BodyId("rot_box".into()), placement, 2.0, 2.0, 2.0).unwrap();
        let fid = b
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.x > 0.9))
            .unwrap()
            .id
            .clone();
        let pivot = placement.world_point(Vec3::new(1.0, 0.0, 1.0)).unwrap();
        for local_axis in [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()] {
            let world_axis = placement.world_vector(local_axis).unwrap();
            let res = transform_face(
                &b,
                &fid,
                &BatchTransformV2::RotateAngle {
                    world_pivot: pivot,
                    world_axis,
                    radians: 20.0_f64.to_radians(),
                },
                1e-6,
            )
            .unwrap();
            super::super::validate::validate(&res.body, 1e-6).unwrap();
        }
    }

    #[test]
    fn transform_edge_diagonal_move_splits_warped_faces() {
        let b = unit_box();
        let fid = top_face(&b);
        let f = b.faces.iter().find(|x| x.id == fid).unwrap();
        let lid = f.outer_loop.as_ref().unwrap();
        let l = b.loops.iter().find(|x| &x.id == lid).unwrap();
        let cid = &l.coedges[0];
        let eid = b.coedges.iter().find(|c| &c.id == cid).unwrap().edge.clone();

        let moved = transform_edge(
            &b,
            &eid,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.4, 0.3, 0.5),
            },
            1e-6,
        )
        .unwrap();
        assert!(moved.body.faces.len() >= 6);
        super::super::validate::validate(&moved.body, 1e-6).unwrap();
    }

    #[test]
    fn transform_face_normal_move_after_scale1d_slanted_walls_keeps_six_planar_faces() {
        let b = unit_box();
        let fid = top_face(&b);
        let scaled = transform_face(
            &b,
            &fid,
            &BatchTransformV2::ScaleAxis {
                world_pivot: Vec3::new(1.0, 1.0, 2.0),
                world_axis: Vec3::unit_x(),
                factor: 0.5,
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(scaled.body.faces.len(), 6);
        super::super::validate::validate(&scaled.body, 1e-6).unwrap();

        let pushed = transform_face(
            &scaled.body,
            &fid,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.0, 0.0, 1.5),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(pushed.body.faces.len(), 6);
        super::super::validate::validate(&pushed.body, 1e-6).unwrap();
        let top_f = pushed.body.faces.iter().find(|f| f.id == fid).unwrap();
        let vs = face_vertices(&pushed.body, top_f).unwrap();
        let xs: Vec<f64> = pushed
            .body
            .vertices
            .iter()
            .filter(|v| vs.contains(&v.id))
            .map(|v| v.position.x)
            .collect();
        let zs: Vec<f64> = pushed
            .body
            .vertices
            .iter()
            .filter(|v| vs.contains(&v.id))
            .map(|v| v.position.z)
            .collect();
        let x_span = xs.iter().cloned().fold(f64::MIN, f64::max)
            - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!((x_span - 1.0).abs() < 1e-6, "expected scaled X width 1.0, got {x_span}");
        for z in zs {
            assert!((z - 3.5).abs() < 1e-6, "expected top z 3.5, got {z}");
        }
    }

    #[test]
    fn translate_face_rigid_respects_reversed_face_orientation() {
        let mut b = unit_box();
        let fid = top_face(&b);
        let fi = b.faces.iter().position(|f| f.id == fid).unwrap();
        let Surface3D::Plane { frame } = b.faces[fi].surface else {
            panic!("expected plane");
        };
        let flipped = Plane {
            origin: frame.origin,
            x_axis: frame.x_axis,
            y_axis: -frame.y_axis,
            normal: -frame.normal,
        };
        b.faces[fi].surface = Surface3D::Plane { frame: flipped };
        b.faces[fi].orientation = Orientation::Reversed;
        let outer_id = b.faces[fi].outer_loop.clone().unwrap();
        let cids = b
            .loops
            .iter()
            .find(|l| l.id == outer_id)
            .unwrap()
            .coedges
            .clone();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for cid in cids {
            let ci = b.coedges.iter().position(|c| c.id == cid).unwrap();
            let PCurve2D::Line { start, end, domain } = b.coedges[ci].pcurve else {
                panic!("expected line pcurve");
            };
            let s = [start[0], -start[1]];
            let e = [end[0], -end[1]];
            b.coedges[ci].pcurve = PCurve2D::Line {
                start: s,
                end: e,
                domain,
            };
            for k in 0..2 {
                lo[k] = lo[k].min(s[k]).min(e[k]);
                hi[k] = hi[k].max(s[k]).max(e[k]);
            }
        }
        b.faces[fi].domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
        super::super::validate::validate(&b, 1e-6).unwrap();
        let out = translate_face_rigid(&b, &fid, 1.0, 1e-6, "push_pull_face").unwrap();
        let top_f = out.body.faces.iter().find(|f| f.id == fid).unwrap();
        let vs = face_vertices(&out.body, top_f).unwrap();
        for v in out.body.vertices.iter().filter(|v| vs.contains(&v.id)) {
            assert!(
                (v.position.z - 3.0).abs() < 1e-6,
                "outward normal of flipped+reversed top face is +Z, so +1.0 moves z from 2.0 to 3.0, got {}",
                v.position.z
            );
        }
    }

    fn top_right_edge(body: &BrepBodyV2) -> EdgeId {
        body.edges
            .iter()
            .find_map(|e| match e.curve {
                Curve3D::Line { start, end }
                    if (start.x - 2.0).abs() < 1e-6
                        && (end.x - 2.0).abs() < 1e-6
                        && (start.z - 2.0).abs() < 1e-6
                        && (end.z - 2.0).abs() < 1e-6 =>
                {
                    Some(e.id.clone())
                }
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn transform_edge_horizontal_move_only_moves_edge_vertices_and_tilts_side_face() {
        let b = unit_box();
        let eid = top_right_edge(&b);
        let moved = transform_edge(
            &b,
            &eid,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(-0.5, 0.0, 0.0),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(moved.body.faces.len(), 6);
        super::super::validate::validate(&moved.body, 1e-6).unwrap();

        let top_f = moved
            .body
            .faces
            .iter()
            .find(|f| f.id == top_face(&b))
            .unwrap();
        let top_vs = face_vertices(&moved.body, top_f).unwrap();
        let xs: Vec<f64> = moved
            .body
            .vertices
            .iter()
            .filter(|v| top_vs.contains(&v.id))
            .map(|v| v.position.x)
            .collect();
        let x_span = xs.iter().cloned().fold(f64::MIN, f64::max)
            - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!((x_span - 1.5).abs() < 1e-6, "expected top face X span 1.5, got {x_span}");

        // Bottom-right vertices must stay at x = 2.0 (no whole-face shift).
        let bottom_right_count = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.z - 0.0).abs() < 1e-6 && (v.position.x - 2.0).abs() < 1e-6)
            .count();
        assert_eq!(bottom_right_count, 2);
    }

    #[test]
    fn transform_edge_vertical_move_raises_only_selected_edge() {
        let b = unit_box();
        let eid = top_right_edge(&b);
        let moved = transform_edge(
            &b,
            &eid,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.0, 0.0, 1.0),
            },
            1e-6,
        )
        .unwrap();
        assert_eq!(moved.body.faces.len(), 6);
        super::super::validate::validate(&moved.body, 1e-6).unwrap();

        let top_left_count = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.x - 0.0).abs() < 1e-6 && (v.position.z - 2.0).abs() < 1e-6)
            .count();
        let top_right_raised_count = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.x - 2.0).abs() < 1e-6 && (v.position.z - 3.0).abs() < 1e-6)
            .count();
        assert_eq!(top_left_count, 2);
        assert_eq!(top_right_raised_count, 2);
    }

    #[test]
    fn transform_subobjects_moves_shared_vertices_once_for_adjacent_faces() {
        let b = unit_box();
        let top = top_face(&b);
        let right = b
            .faces
            .iter()
            .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal.x > 0.9))
            .unwrap()
            .id
            .clone();
        let targets = [
            SubobjectTargetV2::Face {
                body: super::super::command::EntityIdV2("box".into()),
                face: top.clone(),
            },
            SubobjectTargetV2::Face {
                body: super::super::command::EntityIdV2("box".into()),
                face: right.clone(),
            },
        ];
        let moved = transform_subobjects(
            &b,
            &targets,
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.5, 0.0, 1.0),
            },
            1e-6,
        )
        .unwrap();
        super::super::validate::validate(&moved.body, 1e-6).unwrap();

        // Top-right shared vertices must move exactly once by (+0.5, 0, +1.0),
        // from (2, *, 2) to (2.5, *, 3.0) — not twice to (3.0, *, 4.0).
        let shared_moved = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.x - 2.5).abs() < 1e-6 && (v.position.z - 3.0).abs() < 1e-6)
            .count();
        let top_left_moved = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.x - 0.5).abs() < 1e-6 && (v.position.z - 3.0).abs() < 1e-6)
            .count();
        let bottom_right_moved = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.x - 2.5).abs() < 1e-6 && (v.position.z - 1.0).abs() < 1e-6)
            .count();
        let bottom_left_unmoved = moved
            .body
            .vertices
            .iter()
            .filter(|v| (v.position.x - 0.0).abs() < 1e-6 && (v.position.z - 0.0).abs() < 1e-6)
            .count();
        assert_eq!(shared_moved, 2);
        assert_eq!(top_left_moved, 2);
        assert_eq!(bottom_right_moved, 2);
        assert_eq!(bottom_left_unmoved, 2);

        assert!(transform_subobjects(
            &b,
            &[],
            &BatchTransformV2::Move {
                world_displacement: Vec3::new(0.0, 0.0, 1.0),
            },
            1e-6,
        )
        .is_err());
    }
}
