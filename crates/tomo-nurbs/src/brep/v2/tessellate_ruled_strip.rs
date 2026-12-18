use super::*;
use std::collections::BTreeSet;

/// Draw validated natural panels from a common normalized U grid. Both
/// faces use the exact same packed ridge positions with their own normals.
/// Every wire follows the very same grid as the triangles it bounds.
pub(super) fn display(b: &BrepBodyV2, t: f64) -> Result<BodyDisplay, BrepV2Error> {
    let ridge = b
        .edges
        .iter()
        .find_map(|e| {
            if b.coedges.iter().any(|c| c.edge == e.id && c.twin.is_some()) {
                if let Curve3D::NurbsCurve { .. } = &e.curve {
                    return Some(e);
                }
            }
            None
        })
        .ok_or_else(|| deg("missing exact shared ridge"))?;
    let plans = b
        .faces
        .iter()
        .map(|f| {
            let Surface3D::NurbsSurface { surface } = &f.surface else {
                return Err(deg("expected ruled strip support"));
            };
            spline_grid_plan(surface, t)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let common = plans
        .iter()
        .map(|p| &p.2)
        .max_by_key(|u| u.len())
        .ok_or_else(|| deg("missing grid"))?;
    budget(common.len() - 1, plans.iter().map(|p| p.3.len() - 1).sum())?;
    // Work in normalized Bernstein parameters. An authored knot span can
    // consist of adjacent f64 values even though its geometry is unchanged.
    let normalized = polar_normalized_curve(ridge)?
        .ok_or_else(|| deg("ridge needs a bounded quadratic curve"))?;
    let packed_ridge = common
        .iter()
        .map(|&u| packed(normalized.evaluate(u), t))
        .collect::<Result<Vec<_>, _>>()?;
    let mut mesh = display_mesh(&b.id);
    let mut ids = Vec::new();
    let mut wire_ids = Vec::new();
    let mut seen = BTreeSet::new();
    for (f, (s, o, _, vs)) in b.faces.iter().zip(&plans) {
        let ring = b
            .loops
            .iter()
            .find(|r| Some(&r.id) == f.outer_loop.as_ref())
            .ok_or_else(|| deg("missing ruled loop"))?;
        let uses = ring
            .coedges
            .iter()
            .map(|id| {
                b.coedges
                    .iter()
                    .find(|c| c.id == *id)
                    .ok_or_else(|| deg("missing ruled coedge"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let shared = uses
            .iter()
            .find(|c| c.edge == ridge.id)
            .ok_or_else(|| deg("missing incident ridge"))?;
        let PCurve2D::Line { start, .. } = shared.pcurve else {
            return Err(deg("expected exact ridge chart"));
        };
        let vside = if start[1] == f.domain.v.min {
            0
        } else {
            vs.len() - 1
        };
        let part = draw_spline_grid(
            s,
            *o,
            &b.id,
            f.orientation,
            t,
            common,
            vs,
            Some((vside, &packed_ridge)),
        )?;
        check_packed_projection(&part, common.len(), vs.len())?;
        if ids.len() + part.triangle_count() > MAX_TRIANGLES {
            return Err(deg("combined ruled strip draw budget exceeded"));
        }
        for c in uses {
            if !seen.insert(&c.edge) {
                continue;
            }
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                return Err(deg("expected natural ruled edge"));
            };
            let nv = vs.len();
            let (n, index, along) = if start[1] == end[1] {
                let side = if start[1] == f.domain.v.min {
                    0
                } else {
                    nv - 1
                };
                (common.len(), (nv, side), start[0] < end[0])
            } else {
                let side = if start[0] == f.domain.u.min {
                    0
                } else {
                    common.len() - 1
                };
                (nv, (1, side * nv), start[1] < end[1])
            };
            let flip = along != (c.orientation == Orientation::Forward);
            for i in 0..n - 1 {
                let k = if flip { n - 1 - i } else { i };
                let q = if flip { k - 1 } else { k + 1 };
                let a = part.positions[k * index.0 + index.1];
                let z = part.positions[q * index.0 + index.1];
                if a == z || wire_ids.len() >= MAX_SEGMENTS {
                    return Err(deg("ruled strip wire collapses or exceeds display budget"));
                }
                mesh.edges.extend([a, z]);
                wire_ids.push(c.edge.clone());
            }
        }
        ids.extend(std::iter::repeat_n(f.id.clone(), part.triangle_count()));
        let base = mesh.positions.len() as u32;
        mesh.positions.extend(part.positions);
        mesh.normals.extend(part.normals);
        mesh.indices
            .extend(part.indices.into_iter().map(|p| p + base));
    }
    check_draw_triangles(&mesh)?;
    Ok(BodyDisplay {
        placement: b.placement,
        mesh,
        triangle_face_ids: ids,
        edge_segment_ids: wire_ids,
    })
}

// The validated shell is a graph over separate adjacent Y bands.
// f32 packing must preserve that injective projected grid, not merely
// the sign against each individual panel normal.
pub(super) fn check_packed_projection(
    mesh: &TriMesh,
    nu: usize,
    nv: usize,
) -> Result<(), BrepV2Error> {
    let row = |i, j| mesh.positions[i * nv + j];
    for j in 0..nv {
        let y = row(0, j)[1];
        if (j > 0 && row(0, j - 1)[1] >= y)
            || (1..nu).any(|i| row(i, j)[1] != y || row(i - 1, j)[0] >= row(i, j)[0])
        {
            return Err(deg(
                "f32 projection folds or collapses a ruled strip Y band",
            ));
        }
    }
    Ok(())
}

// Three distinct U curves (including the ridge once), plus two V
// rails on each panel. Check the combined budget before mesh allocation.
fn budget(nu: usize, nv_sum: usize) -> Result<(), BrepV2Error> {
    let triangles = nu.checked_mul(nv_sum).and_then(|n| n.checked_mul(2));
    let wires = nu
        .checked_mul(3)
        .zip(nv_sum.checked_mul(2))
        .and_then(|(u, v)| u.checked_add(v));
    if triangles.is_none_or(|n| n > MAX_TRIANGLES) || wires.is_none_or(|n| n > MAX_SEGMENTS) {
        return Err(deg("combined ruled strip draw or wire budget exceeded"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "ruled_strip_display_tests.rs"]
mod tests;
