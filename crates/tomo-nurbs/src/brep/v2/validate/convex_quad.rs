//! Exact native convex quad shell with natural bilinear planar facets.
use super::super::boolean::classify::{
    exact_plane_trim_point, exact_quad_chart_winding, strict_quad_hull,
};
use super::*;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const PATCH: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
fn err() -> BrepV2Error {
    unsupported("requires exact convex planar quadrilateral natural boundaries")
}
pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    b.vertices.len() == 8
        && b.edges.len() == 12
        && b.faces.len() == 6
        && b.coedges.len() == 24
        && b.loops.len() == 6
        && matches!(b.shells.as_slice(),[s]if s.kind==ShellKind::Outer)
}
pub(super) fn certify(b: &BrepBodyV2, a: &Links) -> Check<()> {
    if !candidate(b) {
        return Err(err());
    }
    for (i, e) in b.edges.iter().enumerate() {
        let (x, y) = a.ends[i];
        if e.domain != UNIT
            || e.curve
                != (Curve3D::Line {
                    start: b.vertices[x].position,
                    end: b.vertices[y].position,
                })
            || a.uses[i].len() != 2
        {
            return Err(err());
        }
    }
    let mut rings = Vec::new();
    for (fi, f) in b.faces.iter().enumerate() {
        let [li] = a.face_rings[fi].as_slice() else {
            return Err(err());
        };
        let cs: [usize; 4] = a.rings[*li].clone().try_into().map_err(|_| err())?;
        let mut ids = [0; 4];
        let mut uvs = [([0.; 2], [0.; 2]); 4];
        for j in 0..4 {
            let c = &b.coedges[cs[j]];
            let (x, y) = a.ends[a.edge_of[cs[j]]];
            ids[j] = if c.orientation == Orientation::Forward {
                x
            } else {
                y
            };
            let PCurve2D::Line { start, end, domain } = c.pcurve else {
                return Err(err());
            };
            if domain != UNIT {
                return Err(err());
            }
            uvs[j] = (start, end);
        }
        for j in 0..4 {
            if uvs[j].1 != uvs[(j + 1) % 4].0 {
                return Err(err());
            }
        }
        match &f.surface {
            Surface3D::Plane { frame } => {
                let cardinal = |v: Vec3| {
                    [v.x, v.y, v.z].iter().filter(|x| x.abs() == 1.).count() == 1
                        && [v.x, v.y, v.z].iter().all(|x| [-1., 0., 1.].contains(x))
                };
                if !cardinal(frame.x_axis)
                    || !cardinal(frame.y_axis)
                    || !cardinal(frame.normal)
                    || frame.x_axis.cross(frame.y_axis) != frame.normal
                {
                    return Err(err());
                }
                let lo = [f.domain.u.min, f.domain.v.min];
                let hi = [f.domain.u.max, f.domain.v.max];
                for j in 0..4 {
                    let uv = uvs[j].0;
                    if (0..2).any(|k| uv[k] < lo[k] || uv[k] > hi[k])
                        || !exact_plane_trim_point(*frame, uv, b.vertices[ids[j]].position)?
                    {
                        return Err(err());
                    }
                }
            }
            Surface3D::NurbsSurface { surface: s } => {
                if f.domain != PATCH
                    || (s.degree_u, s.degree_v, s.num_u, s.num_v) != (1, 1, 2, 2)
                    || s.knots_u != [0., 0., 1., 1.]
                    || s.knots_v != [0., 0., 1., 1.]
                    || s.control_points.len() != 4
                    || s.control_points.iter().any(|p| p.weight != 1.)
                {
                    return Err(err());
                }
                let mut corners = 0u8;
                for j in 0..4 {
                    let uv = uvs[j].0;
                    let next = uvs[j].1;
                    if uv.iter().any(|v| *v != 0. && *v != 1.)
                        || !((uv[0] == next[0]) ^ (uv[1] == next[1]))
                    {
                        return Err(err());
                    }
                    let idx = uv[0] as usize * 2 + uv[1] as usize;
                    if corners & (1 << idx) != 0
                        || s.control_points[idx].pos != b.vertices[ids[j]].position
                    {
                        return Err(err());
                    }
                    corners |= 1 << idx;
                }
                if corners != 15 {
                    return Err(err());
                }
            }
            _ => return Err(err()),
        }
        // Existing face orientation must match the material-side chart traversal.
        if !exact_quad_chart_winding(uvs.map(|u| u.0), f.orientation)? {
            return Err(err());
        }
        rings.push(ids);
    }
    strict_quad_hull(
        &b.vertices.iter().map(|v| v.position).collect::<Vec<_>>(),
        &rings,
    )
}
