//! Exact finite sheet cutters and session adapter for whole-edge sewing.
use super::{invalid, Result, GEOMETRY_TOLERANCE};
use crate::brep::v2::sheet_sew::{self, frame};
use crate::brep::v2::*;
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};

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
    Ok(sheet_sew::join(parts, id, GEOMETRY_TOLERANCE)?)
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
