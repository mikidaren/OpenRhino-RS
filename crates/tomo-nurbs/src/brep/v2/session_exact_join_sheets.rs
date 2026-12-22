//! Stitch connected planar polygon sheets using authored vertices, edges and
//! pcurves. Only a whole, oppositely traversed common edge becomes internal.
use super::{invalid, Result, GEOMETRY_TOLERANCE};
use crate::brep::v2::*;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
#[path = "session_exact_sheet_frame.rs"]
mod frame;

#[derive(Clone)]
struct Rectangle {
    lo: [f64; 3],
    hi: [f64; 3],
    flat: usize,
    plane: Plane,
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn rectangle(b: &BrepBodyV2) -> Result<Rectangle> {
    let [shell] = b.shells.as_slice() else {
        return Err(invalid("expected one open sheet"));
    };
    let [f] = b.faces.as_slice() else {
        return Err(invalid("expected one face per joined sheet"));
    };
    let Surface3D::Plane { frame } = f.surface else {
        return Err(invalid("curved sheet stitching not certified"));
    };
    if shell.kind != ShellKind::Open
        || !f.inner_loops.is_empty()
        || b.vertices.len() != 4
        || b.edges.len() != 4
        || b.coedges.len() != 4
        || b.loops.len() != 1
    {
        return Err(invalid("expected bounded rectangular sheet without holes"));
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in &b.vertices {
        let p = xyz(v.position);
        for j in 0..3 {
            lo[j] = lo[j].min(p[j]);
            hi[j] = hi[j].max(p[j]);
        }
    }
    let axes: Vec<_> = (0..3).filter(|&j| hi[j] == lo[j]).collect();
    let &[flat] = axes.as_slice() else {
        return Err(invalid("requires a cardinal rectangular sheet"));
    };
    let normal = xyz(frame.normal);
    if normal[flat].abs() != 1.
        || (0..3).any(|j| j != flat && normal[j] != 0.)
        || xyz(frame.origin)[flat] != lo[flat]
    {
        return Err(invalid("inconsistent cardinal plane support"));
    }
    let mut corners = BTreeSet::new();
    for v in &b.vertices {
        let p = xyz(v.position);
        let mut bits = 0;
        for j in 0..3 {
            if p[j] == hi[j] {
                bits |= 1 << j
            } else if p[j] != lo[j] {
                return Err(invalid("non-corner sheet vertex"));
            }
        }
        if !corners.insert(bits) {
            return Err(invalid("coincident sheet vertices"));
        }
    }
    for e in &b.edges {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(invalid("requires straight sheet boundaries"));
        };
        let a = xyz(start);
        let z = xyz(end);
        if e.domain.min != 0.
            || e.domain.max != 1.
            || (0..3).filter(|&j| a[j] != z[j]).count() != 1
            || !b
                .vertices
                .iter()
                .any(|v| v.id == e.start && v.position == start)
            || !b
                .vertices
                .iter()
                .any(|v| v.id == e.end && v.position == end)
        {
            return Err(invalid(
                "sheet edge is not an exact complete rectangle side",
            ));
        }
    }
    Ok(Rectangle {
        lo,
        hi,
        flat,
        plane: frame,
    })
}
pub(super) fn cutter_plane(body: &BrepBodyV2, cutter: &BrepBodyV2) -> Result<Plane> {
    let cutter = frame::in_frame(cutter, body.placement)?;
    let r = rectangle(&cutter)?;
    if !body
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        || !body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(invalid(
            "finite sheet coverage requires a straight-edged polyhedron",
        ));
    }
    // A finite sheet must actually span the slice. Containment of every
    // orthogonal projected corner is stronger than containment of the section.
    if body
        .vertices
        .iter()
        .any(|v| (0..3).any(|j| j != r.flat && !(r.lo[j]..=r.hi[j]).contains(&xyz(v.position)[j])))
    {
        return Err(invalid(
            "selected finite sheet does not certify complete cutter coverage",
        ));
    }
    Ok(r.plane)
}
pub(super) fn join(parts: &[&BrepBodyV2], id: BodyId) -> Result<BrepBodyV2> {
    let Some((&first, others)) = parts.split_first() else {
        return Err(invalid("empty sheet selection"));
    };
    if parts.len() < 2
        || parts.len() > 64
        || parts
            .iter()
            .try_fold(0usize, |sum, b| sum.checked_add(b.edges.len()))
            .is_none_or(|n| n > 2048)
    {
        return Err(invalid("sheet Join exceeds bounded face/edge budget"));
    }
    for b in parts {
        stitchable(b)?;
    }
    let mut out = first.clone();
    out.id = id;
    out.shells[0].id = ShellId("join:shell".into());
    let mut panels = others
        .iter()
        .map(|b| frame::in_frame(b, first.placement))
        .collect::<Result<Vec<_>>>()?;
    while !panels.is_empty() {
        // Selection order is not connectivity. Find a panel sharing a full
        // line edge with the aggregate; each candidate is revalidated with
        // the kernel's manifold and embedded-face tests before accepting it.
        let mut next = None;
        for (i, b) in panels.iter().enumerate() {
            if !b.edges.iter().any(|e| {
                out.edges.iter().any(|old| match (&e.curve, &old.curve) {
                    (Curve3D::Line { start: a, end: z }, Curve3D::Line { start: x, end: y }) => {
                        (a == x && z == y) || (a == y && z == x)
                    }
                    _ => false,
                })
            }) {
                continue;
            }
            if let Ok(joined) = stitch(&out, b) {
                next = Some((i, joined));
                break;
            }
        }
        let Some((i, joined)) = next else {
            return Err(invalid("disconnected, overlapping, nonmanifold or orientation-incompatible sheet boundaries"));
        };
        panels.remove(i);
        out = joined;
    }
    Ok(out)
}
fn stitchable(b: &BrepBodyV2) -> Result<()> {
    if !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Open)
        || !matches!(b.faces.as_slice(),[f] if matches!(f.surface,Surface3D::Plane{..})&&f.inner_loops.is_empty()&&f.outer_loop.is_some())
        || !(3..=256).contains(&b.vertices.len())
        || b.edges.len() != b.vertices.len()
        || b.coedges.len() != b.edges.len()
        || b.loops.len() != 1
        || b.coedges
            .iter()
            .any(|u| u.twin.is_some() || !matches!(u.pcurve, PCurve2D::Line { .. }))
    {
        return Err(invalid(
            "requires bounded, single-face planar sheets with a single straight outer boundary",
        ));
    }
    for e in &b.edges {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(invalid("curved sheet seam not certified"));
        };
        if e.domain.min != 0.
            || e.domain.max != 1.
            || !b
                .vertices
                .iter()
                .any(|v| v.id == e.start && v.position == start)
            || !b
                .vertices
                .iter()
                .any(|v| v.id == e.end && v.position == end)
        {
            return Err(invalid(
                "boundary line endpoints do not match the authored vertices exactly",
            ));
        }
    }
    Ok(())
}
fn stitch(a: &BrepBodyV2, b: &BrepBodyV2) -> Result<BrepBodyV2> {
    let k = a.faces.len();
    let mut out = a.clone();
    let mut verts = BTreeMap::new();
    for (i, v) in b.vertices.iter().enumerate() {
        let id = if let Some(existing) = out.vertices.iter().find(|x| x.position == v.position) {
            existing.id.clone()
        } else {
            let id = VertexId(format!("join:{k}:v:{i}"));
            if out.vertices.iter().any(|r| r.id == id) {
                return Err(invalid("joined vertex ID collision"));
            }
            out.vertices.push(Vertex {
                id: id.clone(),
                position: v.position,
            });
            id
        };
        verts.insert(v.id.clone(), id);
    }
    let mut edges = BTreeMap::new();
    let mut count = 0;
    for (i, e) in b.edges.iter().enumerate() {
        let start = verts
            .get(&e.start)
            .ok_or_else(|| invalid("missing source vertex"))?
            .clone();
        let end = verts
            .get(&e.end)
            .ok_or_else(|| invalid("missing source vertex"))?
            .clone();
        let (id, rev, shared) = if let Some(old) = a
            .edges
            .iter()
            .find(|t| (t.start == start && t.end == end) || (t.start == end && t.end == start))
        {
            count += 1;
            (old.id.clone(), old.start == end, true)
        } else {
            let id = EdgeId(format!("join:{k}:e:{i}"));
            out.edges.push(Edge {
                id: id.clone(),
                start,
                end,
                ..e.clone()
            });
            (id, false, false)
        };
        edges.insert(e.id.clone(), (id, rev, shared));
    }
    if count == 0 {
        return Err(invalid(
            "sheet Join requires a full common edge, not partial overlap",
        ));
    }
    let mut uses = BTreeMap::new();
    for (i, u) in b.coedges.iter().enumerate() {
        let (id, flip, shared) = edges
            .get(&u.edge)
            .ok_or_else(|| invalid("missing source edge"))?;
        let orientation = match (u.orientation, flip) {
            (Orientation::Forward, true) => Orientation::Reversed,
            (Orientation::Reversed, true) => Orientation::Forward,
            (v, _) => v,
        };
        let uid = CoedgeId(format!("join:{k}:c:{i}"));
        let twin = if *shared {
            let old = out
                .coedges
                .iter_mut()
                .find(|c| &c.edge == id)
                .ok_or_else(|| invalid("missing seam use"))?;
            if old.orientation == orientation || old.twin.is_some() {
                return Err(invalid("sheet seam must have opposite traversals"));
            }
            old.twin = Some(uid.clone());
            Some(old.id.clone())
        } else {
            None
        };
        uses.insert(u.id.clone(), uid.clone());
        out.coedges.push(Coedge {
            id: uid,
            edge: id.clone(),
            twin,
            orientation,
            pcurve: u.pcurve.clone(),
        });
    }
    let lid = LoopId(format!("join:{k}:ring"));
    let f = FaceId(format!("join:{k}:face"));
    let coedges = b.loops[0]
        .coedges
        .iter()
        .map(|u| {
            uses.get(u)
                .cloned()
                .ok_or_else(|| invalid("missing sheet use"))
        })
        .collect::<Result<Vec<_>>>()?;
    out.loops.push(Loop {
        id: lid.clone(),
        coedges,
    });
    out.faces.push(Face {
        id: f.clone(),
        outer_loop: Some(lid),
        ..b.faces[0].clone()
    });
    out.shells[0].faces.push(f);
    if out.coedges.iter().all(|c| c.twin.is_some()) {
        out.shells[0].kind = ShellKind::Outer;
    }
    validate::validate(&out, GEOMETRY_TOLERANCE)?;
    Ok(out)
}

/// Prove that the complete, finite selected rectangle contains the crossing;
/// touching a corner/edge or extrapolating the sheet is not a split.
pub(super) fn intersect_line(curve: &Curve3D, sheet: &BrepBodyV2) -> Result<Vec3> {
    use crate::brep::v2::projection::Dyadic;
    let Curve3D::Line { start, end } = curve else {
        return Err(invalid(
            "finite sheet curve cutter currently requires a straight target",
        ));
    };
    let dest = RigidPlacement::try_from(Plane::xy()).map_err(|_| invalid("invalid world frame"))?;
    let sheet = frame::in_frame(sheet, dest)?;
    let r = rectangle(&sheet)?;
    let a = xyz(*start);
    let b = xyz(*end);
    let j = r.flat;
    let plane = r.lo[j];
    if !(a[j].min(b[j]) < plane && plane < a[j].max(b[j])) {
        return Err(invalid("line does not cross sheet interior"));
    }
    let delta = |x: f64, y: f64| Dyadic::from_f64(x)?.sub(Dyadic::from_f64(y)?);
    let mut hit = [0.; 3];
    for i in 0..3 {
        hit[i] = Dyadic::from_f64(a[i])?
            .add(
                delta(b[i], a[i])?
                    .mul(delta(plane, a[j])?)?
                    .div_exact(delta(b[j], a[j])?)?,
            )?
            .to_f64()?;
        if i != j && !(r.lo[i] < hit[i] && hit[i] < r.hi[i]) {
            return Err(invalid("line crossing is not inside selected finite sheet"));
        }
    }
    Ok(Vec3::new(hit[0], hit[1], hit[2]))
}
