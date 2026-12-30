//! Constant, equal face-setback chamfer on a selected straight convex edge.
//! The cutting support is constructed from the two *owned* oriented planes;
//! clipping and rebuilding both end corners uses exact line–plane incidence.
//! No world-coordinate conversion or display mesh is involved.
use crate::brep::v2::{
    edit::{self, EditedBody},
    *,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

#[path = "edge_chamfer_segmented.rs"]
mod segmented;

type ResultV2<T> = Result<T, BrepV2Error>;

fn unsupported(op: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: op,
        reason: reason.into(),
    }
}
fn ill(op: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: op,
        reason: reason.into(),
    }
}
fn unit(v: Vec3, op: &'static str) -> ResultV2<Vec3> {
    let l = v.dot(v).sqrt();
    if !l.is_finite() || l <= 64.0 * f64::EPSILON {
        return Err(ill(op, "singular edge support"));
    }
    Ok(v * (1. / l))
}

fn cardinal_rail_direction(start: Vec3, end: Vec3) -> Option<Vec3> {
    let sign = |a: f64, z: f64| if z > a { 1. } else { -1. };
    match (start.x != end.x, start.y != end.y, start.z != end.z) {
        (true, false, false) => Some(Vec3::unit_x() * sign(start.x, end.x)),
        (false, true, false) => Some(Vec3::unit_y() * sign(start.y, end.y)),
        (false, false, true) => Some(Vec3::unit_z() * sign(start.z, end.z)),
        _ => None,
    }
}

fn topology_ids(b: &BrepBodyV2) -> BTreeSet<TopologyId> {
    let mut ids = BTreeSet::from([TopologyId::Body(b.id.clone())]);
    macro_rules! collect {
        ($rows:ident,$what:ident) => {
            ids.extend(b.$rows.iter().map(|v| TopologyId::$what(v.id.clone())));
        };
    }
    collect!(shells, Shell);
    collect!(faces, Face);
    collect!(loops, Loop);
    collect!(coedges, Coedge);
    collect!(edges, Edge);
    collect!(vertices, Vertex);
    ids
}
pub(super) fn lineage(before: &BrepBodyV2, after: &BrepBodyV2) -> TopologyEvolution {
    let a = topology_ids(before);
    let b = topology_ids(after);
    let q = |id: &TopologyId| TopologyRef {
        body: before.id.clone(),
        entity: id.clone(),
    };
    TopologyEvolution {
        preserved: a
            .intersection(&b)
            .map(|id| PreservedTopology {
                from: q(id),
                to: q(id),
            })
            .collect(),
        created: b.difference(&a).map(q).collect(),
        deleted: a.difference(&b).map(q).collect(),
        ..TopologyEvolution::default()
    }
}

// STEP represents a plane by its normal and X reference direction; Y is
// reconstructed. Author the *new* planar face in that same stable frame.
// Existing face charts and existing edge parameters are left untouched.
fn stable_bevel_chart(b: &mut BrepBodyV2, id: &FaceId, cut: Plane, t: f64) -> ResultV2<()> {
    bevel_chart(b,id,cut,t,true)
}

fn bevel_chart(b: &mut BrepBodyV2, id: &FaceId, cut: Plane, t: f64, exact: bool) -> ResultV2<()> {
    const OP: &str = "chamfer_edge";
    let fi = b
        .faces
        .iter()
        .position(|f| &f.id == id)
        .ok_or_else(|| ill(OP, "missing bevel face"))?;
    let Surface3D::Plane { frame: old } = b.faces[fi].surface else {
        return Err(ill(OP, "unexpected curved bevel"));
    };
    let dir = if old.normal.dot(cut.normal) > 0. {
        cut.normal
    } else {
        -cut.normal
    };
    let mut chart = Plane {
        origin: cut.origin,
        normal: dir,
        x_axis: cut.x_axis,
        y_axis: cut.y_axis,
    };
    let canon = |f: Plane| {
        let normal = f.normal.normalize();
        let y_axis = normal.cross(f.x_axis.normalize()).normalize();
        Plane {
            origin: f.origin,
            x_axis: y_axis.cross(normal),
            y_axis,
            normal,
        }
    };
    for _ in 0..4 {
        let next = canon(chart);
        if next == chart {
            break;
        }
        chart = next;
    }
    if exact && canon(chart) != chart {
        return Err(ill(
            OP,
            "new bevel plane has no stable orthonormal output chart",
        ));
    }
    RigidPlacement::try_from(chart)?;
    let lid = b.faces[fi]
        .outer_loop
        .as_ref()
        .ok_or_else(|| ill(OP, "missing bevel ring"))?;
    let ring = b
        .loops
        .iter()
        .find(|l| &l.id == lid)
        .ok_or_else(|| ill(OP, "missing bevel ring"))?;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for cid in &ring.coedges {
        let c = b
            .coedges
            .iter_mut()
            .find(|c| &c.id == cid)
            .ok_or_else(|| ill(OP, "missing bevel use"))?;
        let e = b
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| ill(OP, "missing bevel edge"))?;
        let Curve3D::Line { start: p, end: q } = e.curve else {
            return Err(ill(OP, "expected linear bevel edge"));
        };
        let (p, q) = line_extent(e, p, q)?;
        let uv = |p: Vec3| {
            let v = p - chart.origin;
            [v.dot(chart.x_axis), v.dot(chart.y_axis)]
        };
        let (start, end) = if c.orientation == Orientation::Forward {
            (uv(p), uv(q))
        } else {
            (uv(q), uv(p))
        };
        for k in 0..2 {
            lo[k] = lo[k].min(start[k]).min(end[k]);
            hi[k] = hi[k].max(start[k]).max(end[k]);
        }
        c.pcurve = PCurve2D::Line {
            start,
            end,
            domain: ParameterRange { min: 0., max: 1. },
        };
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
    b.faces[fi].surface = Surface3D::Plane { frame: chart };
    validate::validate(b, t)
}

fn line_extent(edge: &Edge, a: Vec3, z: Vec3) -> ResultV2<(Vec3, Vec3)> {
    if edge.domain == (ParameterRange { min: 0., max: 1. }) {
        Ok((a, z))
    } else {
        edit::dyadic_line_extent(a, z, edge.domain)
    }
}

// A newly intersected vertex lies on the two exact 3D supports. Interpolating
// a shortened old UV line with a rounded fraction can differ from that
// certified vertex (e.g. -3*(5/6)+3 vs 0.5). Only recompute the *new*
// endpoint in the unchanged face frame; don't rewrite authored retained ends.
fn retrim_new_endpoints(
    before: &BrepBodyV2,
    b: &mut BrepBodyV2,
    new: &FaceId,
    t: f64,
) -> ResultV2<()> {
    let old: BTreeSet<_> = before.vertices.iter().map(|v| &v.id).collect();
    for face in b.faces.iter_mut().filter(|f| &f.id != new) {
        let Surface3D::Plane { frame } = face.surface else {
            return Err(ill("chamfer_edge", "planar source changed support"));
        };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut changed = false;
        for lid in face.outer_loop.iter().chain(&face.inner_loops) {
            let ring = b
                .loops
                .iter()
                .find(|l| &l.id == lid)
                .ok_or_else(|| ill("chamfer_edge", "missing face loop"))?;
            for cid in &ring.coedges {
                let c = b
                    .coedges
                    .iter_mut()
                    .find(|c| &c.id == cid)
                    .ok_or_else(|| ill("chamfer_edge", "missing face use"))?;
                let e = b
                    .edges
                    .iter()
                    .find(|e| e.id == c.edge)
                    .ok_or_else(|| ill("chamfer_edge", "missing face edge"))?;
                let Curve3D::Line { start: p, end: q } = e.curve else {
                    return Err(ill("chamfer_edge", "unexpected edge type"));
                };
                let (p, q) = line_extent(e, p, q)?;
                let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                    return Err(ill("chamfer_edge", "unexpected chart trim"));
                };
                let ends = if c.orientation == Orientation::Forward {
                    [(&e.start, p), (&e.end, q)]
                } else {
                    [(&e.end, q), (&e.start, p)]
                };
                for (uv, (id, pt)) in [start, end].into_iter().zip(ends) {
                    if !old.contains(id) {
                        let d = pt - frame.origin;
                        *uv = [d.dot(frame.x_axis), d.dot(frame.y_axis)];
                        changed = true;
                    }
                    for k in 0..2 {
                        lo[k] = lo[k].min(uv[k]);
                        hi[k] = hi[k].max(uv[k]);
                    }
                }
            }
        }
        if changed {
            face.domain = SurfaceDomain {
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
    }
    validate::validate(b, t)
}

/// Select by persistent ID. `setback` is distance **along each incident face**
/// perpendicular to the edge, not distance along the bisector. The face ID
/// supplied by the caller names the new bevel. Unsupported crossings, collisions
/// with unrelated corners, non-convex planar solids and uncertified curved supports fail closed.
pub fn chamfer_edge(
    body: &BrepBodyV2,
    edge: &EdgeId,
    setback: f64,
    new_face: FaceId,
    tolerance: f64,
) -> ResultV2<EditedBody> {
    validate::validate(body, tolerance)?;
    if !(setback.is_finite() && setback > tolerance) {
        return Err(BrepV2Error::InvalidParameter {
            field: "setback",
            reason: "expected a positive face distance exceeding tolerance".into(),
        });
    }
    let rail = body
        .edges
        .iter()
        .find(|e| &e.id == edge)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())))?;
    if matches!(rail.curve, Curve3D::Circle { .. }) {
        return chamfer_circular(body, edge, setback, new_face, tolerance);
    }
    chamfer_edges(body,&[(edge.clone(),setback,new_face)],tolerance)
}

/// The requested plane is derived from the selected ORIGINAL owned edge.
fn bevel_plane(body:&BrepBodyV2, edge:&EdgeId, setback:f64, tolerance:f64)->ResultV2<Plane> {
    const OP:&str="chamfer_edge";
    if !setback.is_finite() || setback<=tolerance {
        return Err(BrepV2Error::InvalidParameter{field:"setback",reason:"expected a positive resolvable face distance".into()});
    }
    let rail=body.edges.iter().find(|e|&e.id==edge).ok_or_else(||BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())))?;
    let Curve3D::Line { start, end } = rail.curve else {
        return Err(unsupported(OP, "selected edge is not straight"));
    };
    let axis = unit(end - start, OP)?;
    let uses: BTreeSet<_> = body
        .coedges
        .iter()
        .filter(|c| &c.edge == edge)
        .map(|c| &c.id)
        .collect();
    let loops: BTreeSet<_> = body
        .loops
        .iter()
        .filter(|l| l.coedges.iter().any(|id| uses.contains(id)))
        .map(|l| &l.id)
        .collect();
    let owners: Vec<_> = body
        .faces
        .iter()
        .filter(|f| {
            f.outer_loop
                .iter()
                .chain(&f.inner_loops)
                .any(|id| loops.contains(id))
        })
        .collect();
    let [f, g] = owners.as_slice() else {
        return Err(unsupported(OP, "requires two distinct incident faces"));
    };
    let outward = |f: &Face| -> ResultV2<Vec3> {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported(OP, "requires two planar supports"));
        };
        unit(
            if f.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            },
            OP,
        )
    };
    let n1 = outward(f)?;
    let n2 = outward(g)?;
    let c = n1.dot(n2);
    let tangent = unit(n1 * c - n2, OP)?;
    let other = unit(n2 * c - n1, OP)?;
    let origin = start + tangent * setback;
    let outward = unit(n1 + n2, OP)?;
    let mut cut = Plane {
        origin,
        x_axis: axis,
        y_axis: unit(outward.cross(axis), OP)?,
        normal: outward,
    };
    if RigidPlacement::try_from(cut).is_err() {
        // The authored rail can carry subtraction roundoff in a baked
        // extrusion datum. Correct only the in-plane reference direction;
        // neither the actual cut normal nor the setback origin moves.
        cut.x_axis = unit(cut.y_axis.cross(cut.normal), OP)?;
        RigidPlacement::try_from(cut)?;
    }
    // Bound cancellation before using the computed tangent feet or signed
    // distances. A large placement is harmless; a large *body chart* may
    // not resolve the requested width. Fail, rather than moving the edge.
    let mag = |p: Vec3| p.x.abs().max(p.y.abs()).max(p.z.abs());
    let scale = body
        .vertices
        .iter()
        .fold(setback.max(1.), |s, v| s.max(mag(v.position)));
    let uncertainty = scale * 256. * f64::EPSILON / (1. - c.abs()).max(f64::MIN_POSITIVE);
    if !uncertainty.is_finite() || uncertainty >= tolerance {
        return Err(ill(
            OP,
            "coordinate scale or dihedral angle cannot resolve both setback lines",
        ));
    }
    for p in [start, end] {
        for (normal, dir) in [(n1, tangent), (n2, other)] {
            let foot = p + dir * setback;
            if (foot - origin).dot(outward).abs() + uncertainty > tolerance
                || (foot - p).dot(normal).abs() + uncertainty > tolerance
                || ((foot - p).length() - setback).abs() + uncertainty > tolerance
            {
                return Err(ill(OP, "cannot certify the face-setback rails"));
            }
        }
    }
    Ok(cut)
}

/// Atomically bevel a set of real owned straight edges. All supports are
/// derived from the untouched source; a shortened or newly created rail
/// cannot become another requested target during clipping.
pub fn chamfer_edges(body:&BrepBodyV2,members:&[(EdgeId,f64,FaceId)],tolerance:f64)->ResultV2<EditedBody>{
    const OP:&str="chamfer_edges";
    validate::validate(body,tolerance)?;
    if members.is_empty() {return Err(ill(OP,"select at least one edge"));}
    let mut selected=BTreeSet::new();
    let mut new_faces=BTreeSet::new();
    let mut ends=BTreeSet::new();
    let mut planes=Vec::new();
    for (id,setback,face) in members {
        if face.0.trim().is_empty() || !selected.insert(id.clone()) {
            return Err(ill(OP,"distinct original edges and fresh bevel faces are required"));
        }
        if !new_faces.insert(face.clone()) || body.faces.iter().any(|f|&f.id==face) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Face(face.clone())));
        }
        let rail=body.edges.iter().find(|e|&e.id==id).ok_or_else(||BrepV2Error::MissingReference(TopologyId::Edge(id.clone())))?;
        ends.extend([rail.start.clone(),rail.end.clone()]);
        planes.push((face.clone(),bevel_plane(body,id,*setback,tolerance)?));
    }
    let run = segmented::detect(body, &selected, members, tolerance);
    if let Some(run) = &run {
        // All rails carry the same true cut. Perform it once, then give
        // each original rail its actual bevel face and boundary subspans.
        planes.retain(|(face, _)| face == run.first_face());
    }
    // Deterministic original support order, independently of click order.
    planes.sort_by(|a,b|a.0.cmp(&b.0));
    let mut kept=body.clone();
    let mut retired=BTreeSet::new();
    for (face,cut) in planes {
        let before=&kept;
        // Preserve the previously certified degree/STEP charts when the
        // exact path works. Use only the explicit engineering bevel
        // certificate when a valid irrational crossing needs rounding.
        let strict=|| -> ResultV2<BrepBodyV2> {
            let mut r=if members.len()==1 {
                let discard=BodyId(format!("{}:chamfer-discard",body.id.0));
                edit::split_plane(before,cut,body.id.clone(),discard,face.clone(),tolerance)?.negative
            } else {
                edit::clip_convex_owned_plane_allow_exact_contact(before,cut,face.clone(),tolerance)?
            };
            stable_bevel_chart(&mut r,&face,cut,tolerance)?;
            retrim_new_endpoints(before,&mut r,&face,tolerance)?;
            Ok(r)
        };
        let next=match strict() {
            Ok(r)=>r,
            Err(_)=>{
                let mut r=edit::clip_convex_owned_bevel(before,cut,face.clone(),tolerance)?;
                bevel_chart(&mut r,&face,cut,tolerance,false)?;
                retrim_new_endpoints(before,&mut r,&face,tolerance)?;
                r
            }
        };
        let past=topology_ids(before);
        let present=topology_ids(&next);
        if !present.is_disjoint(&retired){return Err(ill(OP,"retired staged topology cannot reappear"));}
        retired.extend(past.difference(&present).cloned());
        kept=next;
    }
    let splits = if let Some(run) = &run {
        let splits = segmented::partition(&mut kept, run)?;
        if !topology_ids(&kept).is_disjoint(&retired) {
            return Err(ill(OP, "retired staged topology cannot reappear"));
        }
        splits
    } else {
        Vec::new()
    };
    let retained:BTreeMap<_,_>=kept.vertices.iter().map(|v|(&v.id,v.position)).collect();
    if body.vertices.iter().any(|v|if ends.contains(&v.id){retained.contains_key(&v.id)}else{retained.get(&v.id)!=Some(&v.position)})
        || kept.edges.iter().any(|e|selected.contains(&e.id))
        || new_faces.iter().any(|id|!kept.faces.iter().any(|f|&f.id==id))
        || body.faces.iter().any(|f|!kept.faces.iter().any(|g|g.id==f.id)) {
        return Err(unsupported(OP,"setbacks overlap or remove unrelated support/vertices"));
    }
    validate::validate(&kept,tolerance)?;
    let mut evolution=lineage(body,&kept);
    segmented::attach_lineage(&mut evolution, splits);
    Ok(EditedBody{body:kept,evolution})
}

#[cfg(test)]
#[path = "edge_chamfer_tests.rs"]
mod tests;

// Bound the Euclidean displacement of ONE affine lift by its L1 norm.
// TwoSum recovers each rounded addition residual; fused product residuals
// certify all three coordinates. The final independent closed-shell validator
// still compares the entire analytic meridian and its circular edge masters.
fn affine_lift_within(o: Vec3, n: Vec3, v: f64, target: Vec3, t: f64) -> bool {
    let two_sum = |a: f64, b: f64| {
        let s = a + b;
        let d = s - a;
        (s, (a - (s - d)) + (b - d))
    };
    let mut upper = f64::MIN_POSITIVE; // covers underflow in recovered residuals
    for (a, k, p) in [
        (o.x, n.x, target.x),
        (o.y, n.y, target.y),
        (o.z, n.z, target.z),
    ] {
        let prod = k * v;
        let prod_err = k.mul_add(v, -prod);
        let (sum, ae) = two_sum(a, prod);
        let (delta, de) = two_sum(sum, -p);
        for x in [prod_err, ae, delta, de] {
            upper = (upper + x.abs()).next_up();
        }
    }
    upper.is_finite() && upper <= t / 128.
}

/// Two exact equal setbacks from a cylinder/disk rim intersect in a ruled
/// conical band. The origin belongs at the apex, not on either tangent ring.
/// Increasing v points from the apex towards larger circles in both cases.
fn chamfer_circular(
    b: &BrepBodyV2,
    eid: &EdgeId,
    setback: f64,
    id: FaceId,
    t: f64,
) -> ResultV2<EditedBody> {
    use super::ring_trim::ring_trim;
    let w = ring_trim(b, eid, setback, &id, t)?;
    let sign = if w.top { -1. } else { 1. };
    let unit_axis = w.frame.normal * sign;
    let pf = w.frame.origin + w.frame.normal * w.cap_z;
    let wf = w.frame.origin + w.frame.normal * w.wall_z;
    let apex = pf - unit_axis * w.cap_radius;
    let x = w.frame.x_axis;
    let p = pf + x * w.cap_radius;
    let q = wf + x * w.radius;
    // Use the same signed axial projection the neutral STEP reader derives
    // from a ring's own center. Do not quantize or replace the requested d.
    // Each lifted ring and each source setback has its own bounded residual.
    let cap_v = (pf - apex).dot(unit_axis);
    let wall_v = (wf - apex).dot(unit_axis);
    if cap_v <= t
        || wall_v - cap_v <= t
        || (cap_v - w.cap_radius).abs() > t / 128.
        || (wall_v - w.radius).abs() > t / 128.
        || !affine_lift_within(apex, unit_axis, cap_v, pf, t)
        || !affine_lift_within(apex, unit_axis, wall_v, wf, t)
        || !affine_lift_within(pf, x, w.cap_radius, p, t)
        || !affine_lift_within(wf, x, w.radius, q, t)
    {
        return Err(ill(
            "chamfer_edge",
            "conical setback exceeds its ring-incidence tolerance budget",
        ));
    }
    let surface = Surface3D::Cone {
        apex_frame: Plane {
            origin: apex,
            x_axis: x,
            y_axis: w.frame.y_axis * sign,
            normal: unit_axis,
        },
        semi_angle: std::f64::consts::FRAC_PI_4,
    };
    let (start, end) = if w.top { (q, p) } else { (p, q) };
    let band = ParameterRange {
        min: cap_v,
        max: wall_v,
    };
    w.sew(
        b,
        id,
        surface,
        band,
        Curve3D::Line { start, end },
        ParameterRange { min: 0., max: 1. },
        t,
    )
}

// Complete, coaxial linear meridians. Circular edge IDs, rather than face
// insertion order or known shape names, prove that every two neighboring
// bands share the same physical boundary. No intersections, backtracking,
// detached caps or internal overlaps are possible in a positive radial graph.
pub(crate) struct AxialBand<'a> {
    pub face: &'a Face,
    pub lo: f64,
    pub hi: f64,
    pub r0: f64,
    pub r1: f64,
}
pub(crate) struct AxialProfile<'a> {
    pub frame: Plane,
    pub bands: Vec<AxialBand<'a>>,
    pub caps: [&'a Face; 2],
}
pub(crate) fn has_frustum(b: &BrepBodyV2) -> bool {
    b.faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::Cone { .. }) && f.domain.v.min > 0.)
}
pub(crate) fn axial_profile(b: &BrepBodyV2, t: f64) -> ResultV2<AxialProfile<'_>> {
    use std::collections::BTreeMap;
    const OP: &str = "certify_axial_bands";
    let no = |msg| unsupported(OP, msg);
    let [shell] = b.shells.as_slice() else {
        return Err(no("expected one closed outer shell"));
    };
    if shell.kind != ShellKind::Outer {
        return Err(no("expected a material shell"));
    }
    let frame = b
        .faces
        .iter()
        // Prefer the unchanged cylindrical chart to a newly constructed
        // cone apex. Table reordering must not change the arithmetic origin.
        .filter_map(|f| match f.surface {
            Surface3D::Cylinder { frame, .. } => Some(((0, &f.id), frame)),
            Surface3D::Cone { apex_frame, .. } => Some(((1, &f.id), apex_frame)),
            _ => None,
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, frame)| frame)
        .ok_or_else(|| no("no axial support"))?;
    let rings = b
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let cs = b
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let es = b
        .edges
        .iter()
        .map(|e| (&e.id, e))
        .collect::<BTreeMap<_, _>>();
    let mut sides = Vec::new();
    let mut ends = Vec::new();
    for f in &b.faces {
        let l = f
            .outer_loop
            .as_ref()
            .and_then(|i| rings.get(i))
            .ok_or_else(|| no("unbounded axial face"))?;
        if !f.inner_loops.is_empty() {
            return Err(no("nonaxial hole in shell"));
        }
        let mut stops = Vec::new();
        for id in &l.coedges {
            let c = cs.get(id).ok_or_else(|| no("missing trim"))?;
            let e = es.get(&c.edge).ok_or_else(|| no("missing edge"))?;
            if let Curve3D::Circle {
                frame: circ,
                radius,
            } = e.curve
            {
                let z = (circ.origin - frame.origin).dot(frame.normal);
                if !z.is_finite()
                    || frame.origin + frame.normal * z != circ.origin
                    || circ.x_axis != frame.x_axis
                    || !(circ.normal == frame.normal && circ.y_axis == frame.y_axis
                        || circ.normal == -frame.normal && circ.y_axis == -frame.y_axis)
                    || !radius.is_finite()
                    || radius <= t
                {
                    return Err(no("circles are not exactly coaxial"));
                }
                stops.push((z, radius, &e.id, c));
            }
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        match f.surface {
            Surface3D::Plane { frame: disk } => {
                let [(z, _r, e, _c)] = stops.as_slice() else {
                    return Err(no("cap is not a single disk"));
                };
                if l.coedges.len() != 1 {
                    return Err(no("unexpected disk boundary"));
                }
                let outward = if f.orientation == Orientation::Forward {
                    disk.normal
                } else {
                    -disk.normal
                };
                ends.push((*z, *e, outward, f));
            }
            Surface3D::Cylinder { .. } | Surface3D::Cone { .. } => {
                let [(lo, r0, e0, _), (hi, r1, e1, _)] = stops.as_slice() else {
                    return Err(no("band requires two distinct circles"));
                };
                let ax = match f.surface {
                    Surface3D::Cylinder { frame, .. } => frame,
                    Surface3D::Cone { apex_frame, .. } => apex_frame,
                    _ => unreachable!(),
                };
                if !(ax.normal == frame.normal || ax.normal == -frame.normal)
                    || hi - lo <= t
                    || f.orientation != Orientation::Forward
                    || l.coedges.len() != 4
                {
                    return Err(no("singular or noncoaxial band"));
                }
                sides.push((
                    AxialBand {
                        face: f,
                        lo: *lo,
                        hi: *hi,
                        r0: *r0,
                        r1: *r1,
                    },
                    *e0,
                    *e1,
                ));
            }
            _ => return Err(no("unproven axial surface")),
        }
    }
    sides.sort_by(|a, b| a.0.lo.total_cmp(&b.0.lo));
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [low, high] = ends.as_slice() else {
        return Err(no("requires exactly two end disks"));
    };
    let first = sides
        .first()
        .ok_or_else(|| no("requires bounded meridians"))?;
    let last = sides.last().unwrap();
    if first.1 != low.1
        || last.2 != high.1
        || low.2 != -frame.normal
        || high.2 != frame.normal
        || sides.windows(2).any(|s| s[0].2 != s[1].1)
    {
        return Err(no("shared rings do not form one outward monotone shell"));
    }
    Ok(AxialProfile {
        frame,
        bands: sides.into_iter().map(|v| v.0).collect(),
        caps: [low.3, high.3],
    })
}
impl AxialProfile<'_> {
    /// Integrate pi*r(z)^2 and z*pi*r(z)^2, r linear between its owned rings.
    pub(crate) fn properties(&self, b: &BrepBodyV2) -> ResultV2<measure::MassProperties> {
        use std::f64::consts::PI;
        let n = b.placement.world_vector(self.frame.normal)?;
        let x = b.placement.world_vector(self.frame.x_axis)?;
        let y = b.placement.world_vector(self.frame.y_axis)?;
        let o = b.placement.world_vector(self.frame.origin)?;
        let ext = Vec3::new(x.x.hypot(y.x), x.y.hypot(y.y), x.z.hypot(y.z));
        let zref = self.bands[0].lo;
        let mut volume = 0.;
        let mut weighted = 0.;
        let mut area = 0.;
        let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut hi = -lo;
        for band in &self.bands {
            let AxialBand {
                lo: a,
                hi: c,
                r0: u,
                r1: v,
                ..
            } = *band;
            let h = c - a;
            let den = u * u + u * v + v * v;
            let vol = (PI / 3.) * h * den;
            let z = (a - zref) + h * ((u * u + 2. * u * v + 3. * v * v) / (4. * den));
            volume += vol;
            weighted += z * vol;
            area += PI * (u + v) * h.hypot(v - u);
            for (z, r) in [(a, u), (c, v)] {
                let center = o + n * z;
                let a = center - ext * r;
                let c = center + ext * r;
                lo = Vec3::new(lo.x.min(a.x), lo.y.min(a.y), lo.z.min(a.z));
                hi = Vec3::new(hi.x.max(c.x), hi.y.max(c.y), hi.z.max(c.z));
            }
        }
        area += PI * (self.bands[0].r0.powi(2) + self.bands.last().unwrap().r1.powi(2));
        let centroid = o + n * (zref + weighted / volume);
        if ![
            area, volume, centroid.x, centroid.y, centroid.z, lo.x, lo.y, lo.z, hi.x, hi.y, hi.z,
        ]
        .iter()
        .all(|v| v.is_finite())
            || volume <= 0.
            || area <= 0.
            || lo.x >= hi.x
            || lo.y >= hi.y
            || lo.z >= hi.z
        {
            return Err(ill(
                "axial_mass",
                "nonpositive or unrepresentable mass properties",
            ));
        }
        Ok(measure::MassProperties {
            area,
            volume,
            centroid,
            bounds: tomo_geom::BoundingBox::new(lo, hi),
        })
    }
}
/// One original rail and its independently authored setback/face identity.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChamferStarMemberV2 {
    pub edge: EdgeId,
    pub setback: f64,
    pub new_face: FaceId,
}
/// Chamfer three original rails of a convex trihedral corner using original
/// owned supports, as a single atomic staged planar intersection. No new
/// rail is mistaken for a source selection. Equal contacts are exact only.
pub fn chamfer_edge_star(
    body: &BrepBodyV2,
    members: &[ChamferStarMemberV2],
    t: f64,
) -> ResultV2<EditedBody> {
    const OP: &str = "chamfer_edge_star";
    if members.len() != 3 || !t.is_finite() || t <= 0. {
        return Err(unsupported(
            OP,
            "requires three owned rails and positive tolerance",
        ));
    }
    edit::certify_convex_owned_sources(body, t)?;
    let mut sorted = members.to_vec();
    sorted.sort_by(|a, b| a.edge.cmp(&b.edge));
    let ids: BTreeSet<_> = sorted.iter().map(|m| m.edge.clone()).collect();
    let fresh: BTreeSet<_> = sorted.iter().map(|m| m.new_face.clone()).collect();
    if ids.len() != 3
        || fresh.len() != 3
        || fresh
            .iter()
            .any(|id| id.0.trim().is_empty() || body.faces.iter().any(|f| &f.id == id))
    {
        return Err(unsupported(
            OP,
            "distinct original rails and fresh face IDs required",
        ));
    }
    let rails = sorted
        .iter()
        .map(|m| {
            body.edges
                .iter()
                .find(|e| e.id == m.edge)
                .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(m.edge.clone())))
        })
        .collect::<ResultV2<Vec<_>>>()?;
    let common: Vec<_> = [&rails[0].start, &rails[0].end]
        .into_iter()
        .filter(|id| rails[1..].iter().all(|e| &e.start == *id || &e.end == *id))
        .collect();
    let [corner] = common.as_slice() else {
        return Err(unsupported(
            OP,
            "selected rails do not share unique original corner",
        ));
    };
    let incident: BTreeSet<_> = body
        .edges
        .iter()
        .filter(|e| &e.start == *corner || &e.end == *corner)
        .map(|e| e.id.clone())
        .collect();
    if incident != ids {
        return Err(unsupported(
            OP,
            "selected rails must be complete trihedral star",
        ));
    }
    let source_ends: BTreeSet<_> = rails
        .iter()
        .flat_map(|e| [e.start.clone(), e.end.clone()])
        .collect();
    let mut planes = vec![];
    let mut owners_all = BTreeSet::new();
    let cardinal = |v: Vec3| {
        [
            Vec3::unit_x(),
            Vec3::unit_y(),
            Vec3::unit_z(),
            -Vec3::unit_x(),
            -Vec3::unit_y(),
            -Vec3::unit_z(),
        ]
        .contains(&v)
    };
    for (m, e) in sorted.iter().zip(rails) {
        if !m.setback.is_finite() || m.setback <= t {
            return Err(unsupported(OP, "positive finite setback required"));
        }
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported(OP, "only straight rails"));
        };
        // The authored line changes exactly one coordinate. Taking a norm
        // and multiplying the reciprocal can round a true unit axis below 1.
        let axis = cardinal_rail_direction(start, end)
            .ok_or_else(|| unsupported(OP, "orthogonal rails required"))?;
        let uses: BTreeSet<_> = body
            .coedges
            .iter()
            .filter(|c| c.edge == e.id)
            .map(|c| &c.id)
            .collect();
        let loops: BTreeSet<_> = body
            .loops
            .iter()
            .filter(|l| l.coedges.iter().any(|id| uses.contains(id)))
            .map(|l| &l.id)
            .collect();
        let mut owners: Vec<_> = body
            .faces
            .iter()
            .filter(|f| f.outer_loop.iter().any(|id| loops.contains(id)))
            .collect();
        owners.sort_by(|f, g| f.id.cmp(&g.id));
        let [f, g] = owners.as_slice() else {
            return Err(unsupported(OP, "two planar owners required"));
        };
        owners_all.insert(f.id.clone());
        owners_all.insert(g.id.clone());
        let outward = |f: &Face| -> ResultV2<Vec3> {
            let Surface3D::Plane { frame } = f.surface else {
                return Err(unsupported(OP, "analytic planar support required"));
            };
            let n = if f.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            };
            if !cardinal(n) {
                return Err(unsupported(OP, "orthogonal incident supports required"));
            }
            Ok(n)
        };
        let n1 = outward(f)?;
        let n2 = outward(g)?;
        if n1.dot(n2) != 0. || n1.dot(axis) != 0. || n2.dot(axis) != 0. {
            return Err(unsupported(OP, "non-orthogonal star"));
        }
        let d = super::super::projection::Dyadic::from_f64;
        let exact_delta = |p: f64, n: f64| d(p)?.sub(d(m.setback)?.mul(d(n)?)?)?.to_f64();
        let origin = Vec3::new(
            exact_delta(start.x, n2.x)?,
            exact_delta(start.y, n2.y)?,
            exact_delta(start.z, n2.z)?,
        );
        let n = unit(n1 + n2, OP)?;
        let cut = Plane {
            origin,
            x_axis: axis,
            y_axis: unit(n.cross(axis), OP)?,
            normal: n,
        };
        planes.push((m.new_face.clone(), cut));
    }
    if owners_all.len() != 3 {
        return Err(unsupported(
            OP,
            "source rails are not the three pairwise support intersections",
        ));
    }
    let mut out = body.clone();
    let mut retired = BTreeSet::new();
    for (i, (face, plane)) in planes.into_iter().enumerate() {
        let clip = if i == 2 {
            edit::clip_convex_owned_plane_with_dyadic_trim
        } else {
            edit::clip_convex_owned_plane_allow_exact_contact
        };
        let mut next = clip(&out, plane, face.clone(), t)?;
        stable_bevel_chart(&mut next, &face, plane, t)?;
        retrim_new_endpoints(&out, &mut next, &face, t)?;
        let prior = topology_ids(&out);
        let present = topology_ids(&next);
        if !present.is_disjoint(&retired) {
            return Err(unsupported(OP, "retired topology identity cannot reappear"));
        }
        retired.extend(prior.difference(&present).cloned());
        out = next;
    }
    if ids.iter().any(|id| out.edges.iter().any(|e| &e.id == id))
        || fresh
            .iter()
            .any(|id| !out.faces.iter().any(|f| &f.id == id))
        || body
            .faces
            .iter()
            .any(|f| !out.faces.iter().any(|g| g.id == f.id))
        || body.vertices.iter().any(|v| {
            !source_ends.contains(&v.id)
                && !out
                    .vertices
                    .iter()
                    .any(|w| w.id == v.id && w.position == v.position)
        })
    {
        return Err(unsupported(
            OP,
            "star cuts would remove unrelated source supports or vertices",
        ));
    }
    validate::validate(&out, t)?;
    let evolution = lineage(body, &out);
    Ok(EditedBody {
        body: out,
        evolution,
    })
}
/// Add a true triangular miter face at the common corner of equal-setback
/// three-rail chamfers. The cap is an additional exact halfspace intersection.
pub fn chamfer_edge_star_miter(
    body: &BrepBodyV2,
    members: &[ChamferStarMemberV2],
    corner_face: FaceId,
    t: f64,
) -> ResultV2<EditedBody> {
    const OP: &str = "chamfer_edge_star_miter";
    let Some(first) = members.first() else {
        return Err(unsupported(OP, "missing rails"));
    };
    let d = first.setback;
    if members.len() != 3
        || members.iter().any(|m| {
            m.setback != d
                || m.new_face == corner_face
                || corner_face.0.starts_with(&format!("{}/", m.new_face.0))
                || m.new_face.0.starts_with(&format!("{}/", corner_face.0))
        })
        || body.faces.iter().any(|f| f.id == corner_face)
        || corner_face.0.trim().is_empty()
    {
        return Err(unsupported(
            OP,
            "equal setbacks and fresh miter identity required",
        ));
    }
    let mut r = chamfer_edge_star(body, members, t)?;
    let mut rails = members
        .iter()
        .map(|m| {
            body.edges
                .iter()
                .find(|e| e.id == m.edge)
                .ok_or_else(|| unsupported(OP, "missing source rail"))
        })
        .collect::<ResultV2<Vec<_>>>()?;
    rails.sort_by(|a, b| a.id.cmp(&b.id));
    let c = [&rails[0].start, &rails[0].end]
        .into_iter()
        .find(|id| rails.iter().all(|e| &e.start == *id || &e.end == *id))
        .ok_or_else(|| unsupported(OP, "missing original corner"))?;
    let source = body
        .vertices
        .iter()
        .find(|v| &v.id == c)
        .ok_or_else(|| unsupported(OP, "missing original corner vertex"))?
        .position;
    let mut dirs = vec![];
    for e in rails {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported(OP, "nonlinear source rail"));
        };
        let (a, z) = if &e.start == c {
            (start, end)
        } else {
            (end, start)
        };
        dirs.push(
            cardinal_rail_direction(a, z)
                .ok_or_else(|| unsupported(OP, "orthogonal rails required"))?,
        );
    }
    let a = dirs[0] + dirs[1];
    let q = super::super::projection::Dyadic::from_f64;
    let at = |p: f64, v: f64| q(p)?.add(q(v)?.mul(q(d)?)?)?.to_f64();
    let origin = Vec3::new(at(source.x, a.x)?, at(source.y, a.y)?, at(source.z, a.z)?);
    let normal = unit(-(dirs[0] + dirs[1] + dirs[2]), OP)?;
    let x_axis = unit(dirs[0] - dirs[1], OP)?;
    let cut = Plane {
        origin,
        x_axis,
        y_axis: unit(normal.cross(x_axis), OP)?,
        normal,
    };
    let old = r.body;
    let mut next =
        edit::clip_convex_owned_plane_allow_exact_contact(&old, cut, corner_face.clone(), t)?;
    stable_bevel_chart(&mut next, &corner_face, cut, t)?;
    retrim_new_endpoints(&old, &mut next, &corner_face, t)?;
    let f = next
        .faces
        .iter()
        .find(|f| f.id == corner_face)
        .ok_or_else(|| unsupported(OP, "missing miter face"))?;
    let l = next
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .ok_or_else(|| unsupported(OP, "missing miter loop"))?;
    if l.coedges.len() != 3
        || next.faces.len() != old.faces.len() + 1
        || old
            .faces
            .iter()
            .any(|f| !next.faces.iter().any(|g| g.id == f.id))
    {
        return Err(unsupported(
            OP,
            "miter does not produce one genuine triangular face",
        ));
    }
    let prior = topology_ids(body);
    let before = topology_ids(&old);
    let after = topology_ids(&next);
    if prior.difference(&before).any(|id| after.contains(id)) {
        return Err(unsupported(
            OP,
            "retired original identity must not reappear",
        ));
    }
    r.evolution = lineage(body, &next);
    r.body = next;
    Ok(r)
}
