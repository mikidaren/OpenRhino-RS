//! Only display samples the rational
//! edge; the actual Plane face and its masters are never replaced.
use super::*;

pub(super) fn display_periodic_planar(
    b: &BrepBodyV2,
    geometry_tol: f64,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    let proof = super::super::boolean::periodic_strip_cut::verify_planar_product(b, geometry_tol)?;
    let f = &b.faces[0];
    let ring = |id: &LoopId| -> Result<Vec<[f64; 2]>, BrepV2Error> {
        let l = b
            .loops
            .iter()
            .find(|l| &l.id == id)
            .ok_or_else(|| unsupported("periodic planar display", "missing owned rim"))?;
        let mut uv = Vec::new();
        for id in &l.coedges {
            let c =
                b.coedges.iter().find(|c| &c.id == id).ok_or_else(|| {
                    unsupported("periodic planar display", "missing directed trim")
                })?;
            let e = b.edges.iter().find(|e| e.id == c.edge).ok_or_else(|| {
                unsupported("periodic planar display", "missing exact edge master")
            })?;
            let mut samples = tessellate_edge(e, tol * 0.25)?;
            if c.orientation == Orientation::Reversed {
                samples.reverse();
            }
            // Every curve contributes its first point; the successor's
            // actual common vertex supplies the final point.
            samples.pop();
            uv.extend(samples.into_iter().map(|p| {
                let d = p - proof.frame.origin;
                [d.dot(proof.frame.x_axis), d.dot(proof.frame.y_axis)]
            }));
        }
        Ok(uv)
    };
    let outer = f
        .outer_loop
        .as_ref()
        .ok_or_else(|| unsupported("periodic planar display", "missing exterior rim"))?;
    let rims = std::iter::once(outer)
        .chain(&f.inner_loops)
        .map(ring)
        .collect::<Result<Vec<_>, _>>()?;
    let regions = super::super::surface_trim::display_regions(rims)?;
    let triangles = regions
        .iter()
        .map(|r| r.len().saturating_sub(2))
        .sum::<usize>();
    if triangles > MAX_TRIANGLES {
        return Err(deg(
            "periodic planar display exceeds the shared triangle budget",
        ));
    }
    let mut mesh = display_mesh(&b.id);
    let mut face_ids = Vec::new();
    for region in regions {
        // display_regions returns the convex outer polygon or exact scope
        // of the display-only triangulation with holes, not editable geometry.
        for i in 1..region.len() - 1 {
            let offset = mesh.positions.len() as u32;
            for [u, v] in [region[0], region[i], region[i + 1]] {
                mesh.positions
                    .push(packed(proof.frame.point_at(u, v), tol)?);
                mesh.normals.push(proof.frame.normal.to_f32());
            }
            mesh.indices.extend([offset, offset + 1, offset + 2]);
            face_ids.push(f.id.clone());
        }
    }
    finish(b, mesh, face_ids, tol)
}
