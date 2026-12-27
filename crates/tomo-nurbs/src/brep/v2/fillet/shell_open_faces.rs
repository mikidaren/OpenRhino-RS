//! Hollow one convex, straight-edged cell through selected planar faces.
//! In contrast to bridging two uniformly scaled shells, the actual aperture is
//! on the selected face's original plane. The outer loop keeps its authored
//! identity and the reversed inner polygon trims the same face to a planar rim.
use super::shell_offset::{offset_selected_supports, upper};
use crate::brep::v2::{
    edit::{frame, normal, parameter, same_ids, unstable, unsupported, EditedBody},
    *,
};
use std::collections::{BTreeMap, BTreeSet};

const OP: &str = "shell_open_faces";
type R<T> = Result<T, BrepV2Error>;

fn invert(o: Orientation) -> Orientation {
    match o {
        Orientation::Forward => Orientation::Reversed,
        Orientation::Reversed => Orientation::Forward,
    }
}

// Reject face selections sharing even a vertex. Each retained annulus must
// have a strictly interior hole, and the rims must be disjoint. Adjacent
// openings would require a different patch (not two self-touching annuli).
fn isolate_openings(b: &BrepBodyV2, selected: &BTreeSet<FaceId>) -> R<()> {
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let mut occupied = BTreeSet::new();
    for f in b.faces.iter().filter(|f| selected.contains(&f.id)) {
        let lid = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| unsupported(OP, "opening lacks an outer loop"))?;
        let mut ring = BTreeSet::new();
        for cid in &loops[lid].coedges {
            let e = edges[&coedges[cid].edge];
            ring.insert(&e.start);
            ring.insert(&e.end);
        }
        if ring.iter().any(|v| occupied.contains(v)) {
            return Err(unsupported(
                OP,
                "selected openings touch; separate rim loops required",
            ));
        }
        occupied.extend(ring);
    }
    Ok(())
}

/// Offset retained planar supports inward while leaving the selected support
/// planes stationary. Supported inputs are certified convex, trihedral cells
/// with a fixed support incidence under this displacement. One or more
/// mutually nonincident faces may be opened. Errors return no partial edit.
pub fn shell_open_faces(
    body: &BrepBodyV2,
    opening_faces: &[FaceId],
    inward_thickness: f64,
    tolerance: f64,
) -> R<EditedBody> {
    if !inward_thickness.is_finite() || inward_thickness <= tolerance {
        return Err(parameter(
            "inward_thickness",
            "expected a positive thickness above tolerance",
        ));
    }
    if opening_faces.is_empty() || opening_faces.len() >= body.faces.len() {
        return Err(parameter("opening_faces", "select some but not all faces"));
    }
    let selected: BTreeSet<_> = opening_faces.iter().cloned().collect();
    if selected.len() != opening_faces.len() {
        return Err(parameter(
            "opening_faces",
            "expected a nonempty list without duplicates",
        ));
    }
    // This first authenticates references, complete input/output topology,
    // strict convexity, trihedral solves, normals and absence of collapses.
    let inner = offset_selected_supports(body, &selected, -inward_thickness, tolerance)?.body;
    sew_open_faces(body, inner, &selected, tolerance)
}

/// Convex material retains the existing supporting-plane clearance check;
/// a concave translated prism needs its finite projected contour instead.
pub(super) fn certify_open_clearance(
    body: &BrepBodyV2,
    inner: &BrepBodyV2,
    selected: &BTreeSet<FaceId>,
    tolerance: f64,
) -> R<()> {
    let clear = body
        .faces
        .iter()
        .filter(|f| !selected.contains(&f.id))
        .all(|f| {
            frame(f, OP)
                .ok()
                .zip(normal(f, OP).ok())
                .is_some_and(|(plane, n)| {
                    inner
                        .vertices
                        .iter()
                        .all(|v| upper(plane.origin, n, v.position) < -tolerance)
                })
        });
    if !clear {
        crate::brep::v2::validate::nested_prism_clearance(body, inner, selected, tolerance)?;
    }
    Ok(())
}

/// Assemble disjoint aperture rims from two already certified convex support
/// hulls with identical authored incidence and coplanar selected supports.
/// Callers must validate the selection and certify each prepared hull.
pub(super) fn sew_open_faces(
    body: &BrepBodyV2,
    mut inner: BrepBodyV2,
    selected: &BTreeSet<FaceId>,
    tolerance: f64,
) -> R<EditedBody> {
    isolate_openings(body, selected)?;
    certify_open_clearance(body, &inner, selected, tolerance)?;

    let mut out = body.clone();
    let mut used = BTreeSet::new();
    macro_rules! ids {
        ($($rows:ident),*) => {$(used.extend(body.$rows.iter().map(|r| r.id.0.as_str()));)*};
    }
    ids!(faces, loops, coedges, edges, vertices, shells);
    let mut prefix = String::from("shell:inside:");
    while used
        .range(prefix.as_str()..)
        .next()
        .is_some_and(|s| s.starts_with(&prefix))
    {
        prefix.push(':');
    }
    let rename = |s: &mut String| s.insert_str(0, &prefix);
    let outer_index: BTreeMap<_, _> = body
        .faces
        .iter()
        .enumerate()
        .map(|(i, f)| (&f.id, i))
        .collect();
    for mut f in inner.faces {
        let lid = f
            .outer_loop
            .as_mut()
            .ok_or_else(|| unsupported(OP, "inner wall lacks a boundary"))?;
        rename(&mut lid.0);
        if selected.contains(&f.id) {
            let rim = &mut out.faces[outer_index[&f.id]];
            if rim.surface != f.surface {
                return Err(unstable(
                    OP,
                    "opening and original rim do not share the same chart",
                ));
            }
            rim.inner_loops.push(lid.clone());
        } else {
            rename(&mut f.id.0);
            f.orientation = invert(f.orientation);
            out.shells[0].faces.push(f.id.clone());
            out.faces.push(f);
        }
    }
    for l in &mut inner.loops {
        rename(&mut l.id.0);
        l.coedges.reverse();
        for cid in &mut l.coedges {
            rename(&mut cid.0);
        }
    }
    for c in &mut inner.coedges {
        rename(&mut c.id.0);
        rename(&mut c.edge.0);
        if let Some(twin) = &mut c.twin {
            rename(&mut twin.0);
        }
        c.orientation = invert(c.orientation);
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            return Err(unsupported(OP, "nonlinear opening trim"));
        };
        std::mem::swap(start, end);
    }
    for e in &mut inner.edges {
        rename(&mut e.id.0);
        rename(&mut e.start.0);
        rename(&mut e.end.0);
    }
    for v in &mut inner.vertices {
        rename(&mut v.id.0);
    }
    out.loops.extend(inner.loops);
    out.coedges.extend(inner.coedges);
    out.edges.extend(inner.edges);
    out.vertices.extend(inner.vertices);
    validate::validate(&out, tolerance)?;
    let mut evolution = same_ids(body);
    let prior: BTreeSet<_> = evolution.preserved.iter().map(|p| &p.to.entity).collect();
    evolution.created = same_ids(&out)
        .preserved
        .into_iter()
        .map(|p| p.to)
        .filter(|r| !prior.contains(&r.entity))
        .collect();
    Ok(EditedBody {
        body: out,
        evolution,
    })
}
#[cfg(test)]
#[path = "shell_open_faces_tests.rs"]
mod tests;
