//! Display-only derivation from certified convex planar quad boundaries.
//! No native surface, trim, vertex, placement or object identity is rewritten.
use super::*;

/// Only the mixed natural bilinear/planar quad carrier is added here; ordinary
/// planar bodies keep their existing display route and representation.
pub fn convex_quad_display_bounds(
    body: &BrepBodyV2,
    tol: f64,
) -> Result<Option<[usize; 3]>, BrepV2Error> {
    check_tol(tol)?;
    if body.vertices.len() != 8
        || body.edges.len() != 12
        || body.faces.len() != 6
        || body.coedges.len() != 24
        || body.loops.len() != 6
        || !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
        || !body
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
    {
        return Ok(None);
    }
    // Independent exact certificate verifies natural degree-(1,1) support,
    // line masters, UV corners, outward rings and strict planar convex hull.
    if super::super::validate::certify_convex_quad_boundary(body).is_err() {
        return Ok(None);
    }
    Ok(Some([12, 24, 12]))
}

/// Produce only transient body-local display triangles with original face/edge
/// ownership. Two triangles tile each certified strictly convex planar quad.
pub fn tessellate_convex_quad_boundary(
    body: &BrepBodyV2,
    tol: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    if convex_quad_display_bounds(body, tol)?.is_none() {
        return Err(deg("expected certified mixed convex quad boundary"));
    }
    let mut mesh = display_mesh(&body.id);
    let mut ids = Vec::with_capacity(12);
    for f in &body.faces {
        let ring = face_coedges(body, f)?;
        if ring.len() != 4 {
            return Err(deg("quad boundary ring arity changed"));
        }
        let mut positions = Vec::with_capacity(4);
        for c in ring {
            let e = body
                .edges
                .iter()
                .find(|e| e.id == c.edge)
                .ok_or_else(|| deg("quad boundary master missing"))?;
            let v = if c.orientation == Orientation::Forward {
                &e.start
            } else {
                &e.end
            };
            positions.push(
                body.vertices
                    .iter()
                    .find(|p| &p.id == v)
                    .ok_or_else(|| deg("quad boundary vertex missing"))?
                    .position,
            );
        }
        let n = (positions[1] - positions[0])
            .cross(positions[2] - positions[0])
            .normalize();
        if !n.x.is_finite() || !n.y.is_finite() || !n.z.is_finite() || n.dot(n) < 0.5 {
            return Err(deg("quad display normal invalid"));
        }
        let k = mesh.positions.len() as u32;
        for p in positions {
            mesh.positions.push(packed(p, tol)?);
            mesh.normals.push(n.to_f32());
        }
        mesh.indices
            .extend_from_slice(&[k, k + 1, k + 2, k, k + 2, k + 3]);
        ids.extend([f.id.clone(), f.id.clone()]);
    }
    finish(body, mesh, ids, tol)
}
