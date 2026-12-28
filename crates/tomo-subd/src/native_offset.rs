//! Native signed control-point offsets and boundary-wall thickening.
use crate::{mesh::edge_key, native_network::validate_oriented, SubDError, SubDMesh, SubDResult};
use std::collections::BTreeMap;
use tomo_geom::Vec3;

fn invalid(msg: &str) -> SubDError {
    SubDError::InvalidParameter(msg.into())
}
fn finite(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.is_finite())
}

fn area(vertices: &[Vec3], face: &[usize]) -> Vec3 {
    let anchor = vertices[face[0]];
    face.iter()
        .zip(face.iter().cycle().skip(1))
        .fold(Vec3::zero(), |n, (&a, &b)| {
            n + (vertices[a] - anchor).cross(vertices[b] - anchor)
        })
}

/// Signed distance along the area-weighted native cage normal. This is
/// ControlPoints offset, not a constant-distance analytic limit-surface offset.
pub fn offset_native(cage: &SubDMesh, distance: f64, solid: bool) -> SubDResult<SubDMesh> {
    if !distance.is_finite() || distance == 0. {
        return Err(invalid("Enter a finite nonzero offset distance."));
    }
    validate_oriented(cage)?;
    let mut sums = vec![Vec3::zero(); cage.vertices.len()];
    let areas: Vec<_> = cage.faces.iter().map(|f| area(&cage.vertices, f)).collect();
    for (face, &normal) in cage.faces.iter().zip(&areas) {
        for &i in face {
            sums[i] = sums[i] + normal;
        }
    }
    let directions: Vec<_> = sums.iter().map(|p| p.normalize()).collect();
    if directions.iter().any(|&p| p == Vec3::zero() || !finite(p)) {
        return Err(invalid("The cage has an ambiguous control normal."));
    }
    let moved: Vec<_> = cage
        .vertices
        .iter()
        .zip(directions)
        .map(|(&p, n)| p + n * distance)
        .collect();
    if moved.iter().any(|&p| !finite(p)) {
        return Err(invalid("Offset exceeds finite coordinate range."));
    }
    let midpoint: Vec<_> = cage
        .vertices
        .iter()
        .zip(&moved)
        .map(|(&a, &b)| a + (b - a) * 0.5)
        .collect();
    // Projected area along the actual linear swept edit is a quadratic;
    // checking its interior minimum catches a collapse even when the
    // final face has regained positive area after turning inside-out.
    for (f, &a) in cage.faces.iter().zip(&areas) {
        let n = a.normalize();
        let q0 = a.dot(n);
        let q1 = area(&moved, f).dot(n);
        let qh = area(&midpoint, f).dot(n);
        let quadratic = 2. * (q1 + q0 - 2. * qh);
        let linear = q1 - q0 - quadratic;
        let mut minimum = q0.min(q1);
        if quadratic > 0. {
            let t = -linear / (2. * quadratic);
            if t > 0. && t < 1. {
                minimum = minimum.min(q0 + linear * t + quadratic * t * t);
            }
        }
        if !minimum.is_finite() || minimum <= 0. {
            return Err(invalid(
                "Offset would fold or collapse a control face; reduce the distance.",
            ));
        }
    }
    let mut out = cage.clone();
    if !solid || cage.is_closed() {
        out.vertices = moved;
    } else {
        let n = cage.vertices.len();
        out.vertices.extend(moved);
        out.faces.clear();
        let mut edges = BTreeMap::new();
        for f in &cage.faces {
            let mut reversed = f.clone();
            reversed.reverse();
            out.faces.push(reversed);
            for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
                edges
                    .entry(edge_key(a, b))
                    .and_modify(|e: &mut (usize, usize, usize)| e.2 += 1)
                    .or_insert((a, b, 1));
            }
        }
        for f in &cage.faces {
            out.faces.push(f.iter().map(|&i| i + n).collect());
        }
        for (_, (a, b, count)) in edges {
            if count == 1 {
                out.faces.push(vec![a, b, b + n, a + n]);
                // Preserve the original and offset rim as hard cap edges.
                out.creases.insert(edge_key(a, b), 1.);
                out.creases.insert(edge_key(a + n, b + n), 1.);
            }
        }
        for (&(a, b), &w) in &cage.creases {
            out.creases.entry(edge_key(a + n, b + n)).or_insert(w);
        }
        if distance < 0. {
            for f in &mut out.faces {
                f.reverse();
            }
        }
    }
    validate_oriented(&out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Vec3;
    fn v(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }
    fn sheet() -> SubDMesh {
        let mut c = SubDMesh::new("sloped");
        c.vertices = vec![
            v(0.15, 0.23, 0.),
            v(2.15, 0.23, 1.),
            v(2.15, 3.23, 1.),
            v(0.15, 3.23, 0.),
        ];
        c.faces = vec![vec![0, 1, 2, 3]];
        c
    }
    #[test]
    fn pack4_offset_signed_sheet_and_watertight_solid() {
        let source = sheet();
        for d in [0.23, -0.37] {
            let moved = offset_native(&source, d, false).unwrap();
            assert_eq!(moved.faces, source.faces);
            let normal = (source.vertices[1] - source.vertices[0])
                .cross(source.vertices[2] - source.vertices[0])
                .normalize();
            for (&old, &new) in source.vertices.iter().zip(&moved.vertices) {
                assert!((new - old - normal * d).length() < 1e-12);
            }
            let solid = offset_native(&source, d, true).unwrap();
            assert!(solid.is_closed());
            assert_eq!(solid.faces.len(), 6);
            assert_eq!(solid.creases.len(), 8);
            let origin = solid.vertices[0];
            let signed: f64 = solid
                .faces
                .iter()
                .map(|f| {
                    (1..f.len() - 1)
                        .map(|i| {
                            (solid.vertices[f[0]] - origin).dot(
                                (solid.vertices[f[i]] - origin)
                                    .cross(solid.vertices[f[i + 1]] - origin),
                            ) / 6.
                        })
                        .sum::<f64>()
                })
                .sum();
            assert!(signed > 0.);
        }
    }
    #[test]
    fn pack4_offset_closed_box_preserves_creases_and_signed_size() {
        let box_ = SubDMesh::subd_box(v(0.15, 0.23, 0.12), 3., 4., 5., 1, 1, 1);
        let outside = offset_native(&box_, 0.2, true).unwrap();
        let inside = offset_native(&box_, -0.2, false).unwrap();
        assert!(outside.is_closed() && inside.is_closed());
        assert_eq!(outside.faces, box_.faces);
        assert_eq!(outside.creases, box_.creases);
        assert!(outside.bounding_box().max.x > box_.bounding_box().max.x);
        assert!(inside.bounding_box().max.x < box_.bounding_box().max.x);
    }
    #[test]
    fn pack4_offset_curved_cage_preserves_native_topology() {
        let mut c = sheet();
        c.vertices[2].z += 0.5;
        let output = offset_native(&c, 0.2, true).unwrap();
        assert_eq!(output.faces.len(), 6);
        assert!(output.is_closed());
        for (a, b) in c.vertices.iter().zip(&output.vertices[4..]) {
            assert!(((*b - *a).length() - 0.2).abs() < 1e-12);
        }
    }
}
