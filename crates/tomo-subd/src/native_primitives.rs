//! Native editable SubD primitive cages in a construction-plane local frame.
//! Unlike the historical cylinder convenience builder, capped cylinders are
//! all-quadrilateral and preserve an oriented manifold boundary.
use crate::{edge_key, SubDError, SubDMesh, SubDResult};
use std::f64::consts::TAU;
use tomo_geom::Vec3;

const MAX_FACES: usize = 65_536;
fn invalid(message: impl Into<String>) -> SubDError {
    SubDError::InvalidParameter(message.into())
}
fn finite_extent(values: &[f64]) -> SubDResult<()> {
    if values.iter().all(|v| v.is_finite() && *v != 0.) {
        Ok(())
    } else {
        Err(invalid("Primitive dimensions must be finite and nonzero."))
    }
}
fn count(value: Option<usize>) -> SubDResult<()> {
    if value.is_some_and(|n| n > 0 && n <= MAX_FACES) {
        Ok(())
    } else {
        Err(invalid(format!(
            "Use positive segment counts with at most {MAX_FACES} cage faces."
        )))
    }
}
fn grid_counts(x: usize, y: usize, z: usize) -> SubDResult<()> {
    if x == 0 || y == 0 || z == 0 {
        return Err(invalid("Segment counts must be positive."));
    }
    count(
        x.checked_mul(y)
            .and_then(|xy| x.checked_mul(z).and_then(|xz| xy.checked_add(xz)))
            .and_then(|a| y.checked_mul(z).and_then(|yz| a.checked_add(yz)))
            .and_then(|n| n.checked_mul(2)),
    )
}

/// Open welded rectangular cage spanning local (0,0,0) to (width,depth,0).
/// Signed extents choose the opposite corner, with a consistent +Z face normal.
pub fn native_plane(width: f64, depth: f64, u: usize, v: usize) -> SubDResult<SubDMesh> {
    finite_extent(&[width, depth])?;
    count(u.checked_mul(v))?;
    Ok(SubDMesh::subd_plane(
        Vec3::new(width * 0.5, depth * 0.5, 0.),
        width.abs(),
        depth.abs(),
        u,
        v,
    ))
}

/// Closed welded box, local origin at the user's first base corner; signed
/// dimensions determine the opposite corner while preserving outward winding.
pub fn native_box(
    width: f64,
    depth: f64,
    height: f64,
    x: usize,
    y: usize,
    z: usize,
) -> SubDResult<SubDMesh> {
    finite_extent(&[width, depth, height])?;
    grid_counts(x, y, z)?;
    Ok(SubDMesh::subd_box(
        Vec3::new(width * 0.5, depth * 0.5, height * 0.5),
        width.abs(),
        depth.abs(),
        height.abs(),
        x,
        y,
        z,
    ))
}

/// Quad-cube sphere with no triangle poles or sharp edges. The requested
/// count is the number of spans on each side of the cube. `radius` is the
/// authored cage radius; the Catmull-Clark limit is genuinely curved and is
/// not claimed to be an exact analytic sphere.
pub fn native_sphere(radius: f64, segments: usize) -> SubDResult<SubDMesh> {
    if !radius.is_finite() || radius <= 0. {
        return Err(invalid("Sphere radius must be positive and finite."));
    }
    grid_counts(segments, segments, segments)?;
    // Project the welded unit cube without risking overflow from 2*radius.
    let mut mesh = SubDMesh::subd_box(Vec3::zero(), 2., 2., 2., segments, segments, segments);
    for p in &mut mesh.vertices {
        *p = p.normalize() * radius;
    }
    mesh.creases.clear();
    mesh.name = "SubD Sphere".into();
    Ok(mesh)
}

/// A circular quad cage whose base centre is the construction-plane origin.
/// An odd boundary cannot bound an all-quad disk (edge incidence parity),
/// so explicitly refine each angular segment into two for odd capped cages.
/// An open cylinder retains its exact requested radial count. Height segments
/// are never changed. For an even boundary of at least six edges, each cap
/// is a manifold fan of quads, pairing two adjacent rim sectors around one
/// extraordinary centre vertex. Four edges use a single quad per cap.
pub fn native_cylinder(
    radius: f64,
    height: f64,
    radial: usize,
    height_segments: usize,
    cap: bool,
) -> SubDResult<SubDMesh> {
    if !radius.is_finite() || radius <= 0. {
        return Err(invalid("Cylinder radius must be positive and finite."));
    }
    finite_extent(&[height])?;
    if radial < 3 || height_segments == 0 {
        return Err(invalid(
            "Use at least three radial segments and one height segment.",
        ));
    }
    let n = if cap && radial % 2 != 0 {
        radial
            .checked_mul(2)
            .ok_or_else(|| invalid("Radial segment count is too large."))?
    } else {
        radial
    };
    let cap_faces = if !cap {
        0
    } else if n == 4 {
        2
    } else {
        n
    };
    count(
        n.checked_mul(height_segments)
            .and_then(|side| side.checked_add(cap_faces)),
    )?;
    let mut mesh = SubDMesh::new("SubD Cylinder");
    for j in 0..=height_segments {
        let z = height * (j as f64 / height_segments as f64);
        for i in 0..n {
            let t = TAU * (i as f64 / n as f64);
            let (sin, cos) = crate::native_angles::sin_cos(t);
            mesh.add_vertex(Vec3::new(radius * cos, radius * sin, z));
        }
    }
    for j in 0..height_segments {
        for i in 0..n {
            let next = (i + 1) % n;
            mesh.faces.push(vec![
                j * n + i,
                j * n + next,
                (j + 1) * n + next,
                (j + 1) * n + i,
            ]);
        }
    }
    for j in [0, height_segments] {
        let offset = j * n;
        // Ring crease matches the existing cylinder's crisp rim semantics.
        for i in 0..n {
            mesh.creases
                .insert(edge_key(offset + i, offset + (i + 1) % n), 1.);
        }
        if !cap {
            continue;
        }
        if n == 4 {
            let mut face = (offset..offset + 4).collect::<Vec<_>>();
            if j == 0 {
                face.reverse();
            }
            mesh.faces.push(face);
        } else {
            let center = mesh.add_vertex(Vec3::new(0., 0., if j == 0 { 0. } else { height }));
            for i in (0..n).step_by(2) {
                let mut face = vec![
                    center,
                    offset + i,
                    offset + (i + 1) % n,
                    offset + (i + 2) % n,
                ];
                if j == 0 {
                    face.reverse();
                }
                mesh.faces.push(face);
            }
        }
    }
    // A signed negative height reverses the handedness of the extrusion.
    if height < 0. {
        for face in &mut mesh.faces {
            face.reverse();
        }
    }
    Ok(mesh)
}

#[cfg(test)]
#[path = "native_primitives_tests.rs"]
mod tests;
