use crate::{GeomError, TriMesh, Vec3};
use std::path::Path;

use super::fmt_real;

// ----------------------------------------------------------------- STL

/// Exports meshes as ASCII STL with per-facet normals.
pub fn export_stl_ascii(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::from("solid openrhino\n");
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let a = Vec3::from_f32(mesh.positions[ia]);
            let b = Vec3::from_f32(mesh.positions[ib]);
            let c = Vec3::from_f32(mesh.positions[ic]);
            let mut normal = (b - a).cross(c - a).normalize();
            if normal == Vec3::zero() {
                normal = Vec3::unit_z();
            }
            out.push_str(&format!(
                "  facet normal {} {} {}\n",
                fmt_real(normal.x),
                fmt_real(normal.y),
                fmt_real(normal.z)
            ));
            out.push_str("    outer loop\n");
            for p in [a, b, c] {
                out.push_str(&format!(
                    "      vertex {} {} {}\n",
                    fmt_real(p.x),
                    fmt_real(p.y),
                    fmt_real(p.z)
                ));
            }
            out.push_str("    endloop\n");
            out.push_str("  endfacet\n");
        }
    }
    out.push_str("endsolid openrhino\n");
    std::fs::write(path, out)?;
    Ok(())
}
