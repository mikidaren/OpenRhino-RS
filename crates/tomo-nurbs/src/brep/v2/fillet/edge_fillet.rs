//! Exact constant-radius blends on certified support and end-face stars.
use super::edge_chamfer::chamfer_edge;
use crate::brep::v2::{edit::EditedBody, *};
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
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
#[path = "edge_fillet_batch.rs"]
mod batch;

/// Round an original straight, circular, or selected multi-edge solid rail.
/// Keep the existing exact single-edge path for the already certified
/// quarter-cylinder/torus profiles; engineering rail fillets are attempted
/// only on the actual original analytic supports.
pub fn fillet_edge(
    body: &BrepBodyV2,
    edge: &EdgeId,
    radius: f64,
    new_face: FaceId,
    tolerance: f64,
) -> ResultV2<EditedBody> {
    let strict = fillet_edge_strict(body, edge, radius, new_face.clone(), tolerance);
    if strict.is_ok() || !body.edges.iter().any(|e| &e.id==edge && matches!(e.curve,Curve3D::Line{..})) {
        return strict;
    }
    if let Some(roll) = super::oblique_edge_roll::try_roll(body, edge, radius, new_face.clone(), tolerance) {
        return roll;
    }
    batch::round_staged(body,&[(edge.clone(),radius,new_face)],tolerance)
}

/// One native same-body edit over source-qualified rails. Independent
/// parallel rolls are constructed from one planar staged bevel transaction;
/// a turning perimeter owns its own analytic corner-trim certificate.
pub fn fillet_edges(
    body:&BrepBodyV2,
    members:&[(EdgeId,f64,FaceId)],
    tolerance:f64,
)->ResultV2<EditedBody>{
    batch::check_members(body,members,tolerance)?;
    if let [(edge,radius,face)] = members {
        return fillet_edge(body,edge,*radius,face.clone(),tolerance);
    }
    if members.iter().all(|(id,_,_)|body.edges.iter().any(|e|&e.id==id && matches!(e.curve,Curve3D::Circle{..}))) {
        return batch::round_independent_rims(body,members,tolerance);
    }
    if super::edge_fillet_rim::owns_full_rim(body,members) {
        return super::edge_fillet_rim::fillet_rim(body,members,tolerance);
    }
    batch::round_staged(body,members,tolerance)
}

/// Round one owned edge with a constant-radius rolling ball.
///
/// Two perpendicular planar supports with normal three-face end stars produce a
/// trimmed quarter cylinder. A complete circular edge between a cylinder and
/// its normal disk produces a genuine torus patch, tangent to both owners.
/// Oblique end cuts, partial circular rails, self-contact and unsupported
/// chart representations return an error; no source geometry is mutated.
fn fillet_edge_strict(
    body: &BrepBodyV2,
    edge: &EdgeId,
    radius: f64,
    new_face: FaceId,
    tolerance: f64,
) -> ResultV2<EditedBody> {
    use std::collections::BTreeMap;
    use std::f64::consts::FRAC_PI_2 as Q;
    const OP: &str = "fillet_edge";
    if !radius.is_finite() || radius <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "radius",
            reason: "expected a finite positive radius".into(),
        });
    }
    if body
        .edges
        .iter()
        .any(|e| &e.id == edge && matches!(e.curve, Curve3D::Circle { .. }))
    {
        return super::round_band::roll(body, edge, radius, new_face, tolerance);
    }
    // A unit-radius quarter cylinder has equal tangent setbacks r. Start
    // with the certified edge cut; its exact side/end intersections are
    // the four tangent points, but the section chord is NOT the result.
    let mut out = chamfer_edge(body, edge, radius, new_face.clone(), tolerance)?;
    let b = &mut out.body;
    let target = body
        .edges
        .iter()
        .find(|e| &e.id == edge)
        .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::Edge(edge.clone())))?;
    let Curve3D::Line { start, end } = target.curve else {
        return Err(unsupported(OP, "expected straight rail"));
    };
    let mut normals = Vec::new();
    let face_for_use: BTreeMap<_, _> = b
        .faces
        .iter()
        .flat_map(|f| {
            f.outer_loop
                .iter()
                .chain(&f.inner_loops)
                .filter_map(|lid| b.loops.iter().find(|l| l.id == *lid))
                .flat_map(move |l| l.coedges.iter().map(move |c| (c.clone(), f.id.clone())))
        })
        .collect();
    let owners: BTreeSet<_> = body
        .coedges
        .iter()
        .filter(|c| &c.edge == edge)
        .map(|c| &c.id)
        .collect();
    for face in &body.faces {
        let owns = face
            .outer_loop
            .iter()
            .chain(&face.inner_loops)
            .filter_map(|id| body.loops.iter().find(|l| l.id == *id))
            .any(|l| l.coedges.iter().any(|c| owners.contains(c)));
        if owns {
            let Surface3D::Plane { frame } = face.surface else {
                return Err(unsupported(OP, "curved support"));
            };
            normals.push(if face.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            });
        }
    }
    let [x, y] = normals.as_slice() else {
        return Err(unsupported(OP, "requires two bounding planes"));
    };
    let (x, y) = if x.cross(*y).dot(end - start) > 0. {
        (*x, *y)
    } else {
        (*y, *x)
    };
    let n = x.cross(y);
    let d = end - start;
    if x.dot(y) != 0. || x.dot(x) != 1. || y.dot(y) != 1. || x.dot(d) != 0. || y.dot(d) != 0. {
        return Err(unsupported(
            OP,
            "non-orthogonal supports require a general-angle corner solution",
        ));
    }
    let center = start - (x + y) * radius;
    let frame = Plane {
        origin: center,
        x_axis: x,
        y_axis: y,
        normal: n,
    };
    RigidPlacement::try_from(frame)?;
    let u = ParameterRange { min: 0., max: Q };
    let v = ParameterRange { min: 0., max: 1. };
    let p_arc = |frame| Curve3D::Arc {
        frame,
        radius,
        angles: u,
    };
    let fa = b
        .faces
        .iter()
        .position(|f| f.id == new_face)
        .ok_or_else(|| ill(OP, "new face is missing"))?;
    let loop_id = b.faces[fa]
        .outer_loop
        .as_ref()
        .ok_or_else(|| ill(OP, "new face has no boundary"))?;
    let ring = b
        .loops
        .iter()
        .find(|l| &l.id == loop_id)
        .ok_or_else(|| ill(OP, "new face has no loop"))?
        .coedges
        .clone();
    if ring.len() != 4 {
        return Err(unsupported(
            OP,
            "three-face end stars do not bound a rectangular fillet",
        ));
    }
    let verts: BTreeMap<_, _> = b
        .vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect();
    let label = |p: Vec3| -> ResultV2<[f64; 2]> {
        for h in [0., 1.] {
            for (a, r) in [(0., x), (Q, y)] {
                if center + d * h + r * radius == p {
                    return Ok([a, h]);
                }
            }
        }
        Err(unsupported(
            OP,
            "tangent rail has no exactly representable normal end section",
        ))
    };
    for cid in ring {
        let ci = b
            .coedges
            .iter()
            .position(|c| c.id == cid)
            .ok_or_else(|| ill(OP, "missing wall coedge"))?;
        let ei = b
            .edges
            .iter()
            .position(|e| e.id == b.coedges[ci].edge)
            .ok_or_else(|| ill(OP, "missing wall edge"))?;
        let va = label(verts[&b.edges[ei].start])?;
        let vz = label(verts[&b.edges[ei].end])?;
        let fwd = b.coedges[ci].orientation == Orientation::Forward;
        let (from, to) = if fwd { (va, vz) } else { (vz, va) };
        b.coedges[ci].pcurve = PCurve2D::Line {
            start: from,
            end: to,
            domain: v,
        };
        // These section rails were created by the edit. Choose canonical
        // positive master senses in the wall chart, independently of either
        // face's traversal; keep authored source-edge parameter senses.
        let flip = va[1] > vz[1] || (va[1] == vz[1] && va[0] > vz[0]);
        if flip {
            let e = &mut b.edges[ei];
            if body.edges.iter().any(|source| source.id == e.id) {
                return Err(ill(OP, "cannot reorient an inherited rail"));
            }
            std::mem::swap(&mut e.start, &mut e.end);
            if let Curve3D::Line { start, end } = e.curve {
                e.curve = Curve3D::Line {
                    start: end,
                    end: start,
                };
            }
            for c in b.coedges.iter_mut().filter(|c| c.edge == e.id) {
                c.orientation = if c.orientation == Orientation::Forward {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                };
            }
        }
        if va[1] != vz[1] {
            continue;
        }
        let middle = center + d * va[1];
        let (rx, ry) = (x, y);
        let arc_frame = Plane {
            origin: middle,
            x_axis: rx,
            y_axis: ry,
            normal: rx.cross(ry),
        };
        b.edges[ei].curve = p_arc(arc_frame);
        b.edges[ei].domain = u;
        let twin = b.coedges[ci]
            .twin
            .clone()
            .ok_or_else(|| ill(OP, "open corner"))?;
        let tf = &face_for_use[&twin];
        let face = b
            .faces
            .iter()
            .find(|f| &f.id == tf)
            .ok_or_else(|| ill(OP, "missing corner face"))?;
        let Surface3D::Plane { frame: cap } = face.surface else {
            return Err(unsupported(OP, "corner cap is not a plane"));
        };
        if cap.normal.dot(d).abs() != d.length()
            || cap.normal.dot(x) != 0.
            || cap.normal.dot(y) != 0.
        {
            return Err(unsupported(
                OP,
                "end plane requires an elliptical rather than circular trim",
            ));
        }
        let cc = middle - cap.origin;
        let uv = [cc.dot(cap.x_axis), cc.dot(cap.y_axis)];
        // Exact basis labels avoid an atan2 branch/phase disagreement between
        // native and wasm. Rotated charts without an exact quarter phase are
        // refused rather than snapped to a coordinate axis.
        let cardinal = |w: Vec3| -> ResultV2<i8> {
            match (w.dot(cap.x_axis), w.dot(cap.y_axis)) {
                (1., 0.) => Ok(0),
                (0., 1.) => Ok(1),
                (-1., 0.) => Ok(2),
                (0., -1.) => Ok(3),
                _ => Err(unsupported(
                    OP,
                    "end chart has no certified quarter-turn parameterization",
                )),
            }
        };
        let tc = b
            .coedges
            .iter_mut()
            .find(|c| c.id == twin)
            .ok_or_else(|| ill(OP, "missing corner twin"))?;
        let (pa, pz) = if tc.orientation == Orientation::Forward {
            (cardinal(rx)?, cardinal(ry)?)
        } else {
            (cardinal(ry)?, cardinal(rx)?)
        };
        let turn = (pz - pa).rem_euclid(4);
        let (low, reversed) = match turn {
            1 => (pa, false),
            3 => (pz, true),
            _ => return Err(ill(OP, "degenerate circular corner")),
        };
        tc.pcurve = PCurve2D::Arc {
            center: uv,
            radius,
            angles: ParameterRange {
                min: f64::from(low) * Q,
                max: f64::from(low + 1) * Q,
            },
            reversed,
        };
    }
    b.faces[fa].surface = Surface3D::ExtrudedSurface {
        profile: p_arc(frame),
        displacement: d,
    };
    b.faces[fa].domain = SurfaceDomain { u, v };
    b.faces[fa].orientation = if n.dot(d) > 0. {
        Orientation::Forward
    } else {
        Orientation::Reversed
    };
    validate::validate(b, tolerance)?;
    Ok(out)
}

#[cfg(test)]
#[path = "edge_fillet_tests.rs"]
mod tests;
