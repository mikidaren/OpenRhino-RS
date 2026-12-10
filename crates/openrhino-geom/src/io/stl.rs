use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;

use crate::{GeomError, TriMesh, Vec3};

use super::fmt_real;

// ----------------------------------------------------------------- STL

/// Facet normal of triangle `a-b-c` as `[f32; 3]` (`+Z` when the
/// triangle is degenerate).
fn facet_normal(a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let mut normal = (b - a).cross(c - a).normalize();
    if normal == Vec3::zero() {
        normal = Vec3::unit_z();
    }
    normal.to_f32()
}

fn canonical(value: f32) -> f32 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

/// Adds `point` to `mesh`, reusing an identical existing vertex.
fn push_vertex(mesh: &mut TriMesh, seen: &mut HashMap<[u32; 3], u32>, point: [f32; 3]) -> u32 {
    let point = [canonical(point[0]), canonical(point[1]), canonical(point[2])];
    let key = [point[0].to_bits(), point[1].to_bits(), point[2].to_bits()];
    if let Some(&index) = seen.get(&key) {
        return index;
    }
    let index = mesh.add_vertex(Vec3::from_f32(point));
    seen.insert(key, index);
    index
}

fn push_triangle(
    mesh: &mut TriMesh,
    seen: &mut HashMap<[u32; 3], u32>,
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
) {
    let ia = push_vertex(mesh, seen, a);
    let ib = push_vertex(mesh, seen, b);
    let ic = push_vertex(mesh, seen, c);
    mesh.add_triangle_indices(ia, ib, ic);
}

fn finish_mesh(mesh: &mut TriMesh) {
    if !mesh.positions.is_empty() {
        mesh.compute_flat_normals();
    }
}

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
            let normal = facet_normal(a, b, c);
            out.push_str(&format!(
                "  facet normal {} {} {}\n",
                fmt_real(normal[0] as f64),
                fmt_real(normal[1] as f64),
                fmt_real(normal[2] as f64)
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

/// Exports meshes as binary STL: an 80-byte header, a little-endian
/// `u32` triangle count, then 50 bytes per triangle (facet normal,
/// three vertices as little-endian `f32`s, and a zero attribute
/// byte-count `u16`). Invalid triangle indices are skipped.
pub fn export_stl_binary(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut triangle_count: usize = 0;
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            if tri
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len())
            {
                triangle_count += 1;
            }
        }
    }

    let mut file = std::fs::File::create(path)?;
    let mut header = [0u8; 80];
    let label = b"OpenRhino-RS binary STL";
    header[..label.len()].copy_from_slice(label);
    file.write_all(&header)?;
    file.write_all(&(triangle_count as u32).to_le_bytes())?;

    let mut record = [0u8; 50];
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let a = mesh.positions[ia];
            let b = mesh.positions[ib];
            let c = mesh.positions[ic];
            let normal = facet_normal(
                Vec3::from_f32(a),
                Vec3::from_f32(b),
                Vec3::from_f32(c),
            );
            let mut offset = 0;
            for value in normal.iter().chain(a.iter()).chain(b.iter()).chain(c.iter()) {
                record[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
                offset += 4;
            }
            record[offset..offset + 2].copy_from_slice(&0u16.to_le_bytes());
            file.write_all(&record)?;
        }
    }
    Ok(())
}

fn f32_at(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn import_stl_binary(bytes: &[u8], count: u32, name: &str) -> Vec<TriMesh> {
    let mut mesh = TriMesh::new(name.to_string());
    let mut seen: HashMap<[u32; 3], u32> = HashMap::new();
    for tri in 0..count as usize {
        let base = 84 + tri * 50;
        let vertex = |slot: usize| {
            let start = base + 12 + slot * 12;
            [
                f32_at(bytes, start),
                f32_at(bytes, start + 4),
                f32_at(bytes, start + 8),
            ]
        };
        push_triangle(&mut mesh, &mut seen, vertex(0), vertex(1), vertex(2));
    }
    if mesh.positions.is_empty() {
        return Vec::new();
    }
    finish_mesh(&mut mesh);
    vec![mesh]
}

fn import_stl_ascii(text: &str, name: &str) -> Result<Vec<TriMesh>, GeomError> {
    let mut mesh = TriMesh::new(name.to_string());
    let mut seen: HashMap<[u32; 3], u32> = HashMap::new();
    let mut facet: Vec<[f32; 3]> = Vec::new();
    for line in text.lines() {
        let mut tokens = line.split_whitespace();
        if tokens.next() != Some("vertex") {
            continue;
        }
        let values: Vec<f64> = tokens.filter_map(|t| t.parse::<f64>().ok()).collect();
        if values.len() < 3 || values[..3].iter().any(|v| !v.is_finite()) {
            continue;
        }
        facet.push([
            values[0] as f32,
            values[1] as f32,
            values[2] as f32,
        ]);
        if facet.len() == 3 {
            push_triangle(&mut mesh, &mut seen, facet[0], facet[1], facet[2]);
            facet.clear();
        }
    }
    if mesh.positions.is_empty() {
        if text.trim().is_empty() {
            return Err(GeomError::Parse("STL: empty file".to_string()));
        }
        if !text.to_ascii_lowercase().contains("solid") {
            return Err(GeomError::Parse(
                "STL: not an ASCII STL (no 'solid' keyword) and \
                 binary length check failed"
                    .to_string(),
            ));
        }
        return Ok(Vec::new());
    }
    finish_mesh(&mut mesh);
    Ok(vec![mesh])
}

/// Imports an STL file, auto-detecting binary vs ASCII. Binary files
/// are recognised first by validating the exact length relation
/// `84 + count * 50 == file_len` (count read at byte 80), so a
/// binary STL whose 80-byte header happens to start with `"solid"`
/// is still parsed as binary. ASCII files are parsed by their
/// `vertex` records. Identical vertices are de-duplicated and flat
/// normals are recomputed.
pub fn import_stl(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let bytes = std::fs::read(path)?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Mesh".to_string());

    if bytes.len() >= 84 {
        let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]);
        let expected = 84u64 + u64::from(count) * 50;
        if expected == bytes.len() as u64 {
            return Ok(import_stl_binary(&bytes, count, &name));
        }
    }

    let text = String::from_utf8_lossy(&bytes).into_owned();
    import_stl_ascii(&text, &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Vec3};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_path(stem: &str, ext: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_stl_{}_{}_{}.{}",
            std::process::id(),
            stem,
            n,
            ext
        ))
    }

    fn assert_box_bbox(mesh: &TriMesh) {
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x + 1.0).abs() < 1e-6, "min {:?}", bbox.min);
        assert!((bbox.min.y + 1.5).abs() < 1e-6, "min {:?}", bbox.min);
        assert!((bbox.min.z + 2.0).abs() < 1e-6, "min {:?}", bbox.min);
        assert!((bbox.max.x - 1.0).abs() < 1e-6, "max {:?}", bbox.max);
        assert!((bbox.max.y - 1.5).abs() < 1e-6, "max {:?}", bbox.max);
        assert!((bbox.max.z - 2.0).abs() < 1e-6, "max {:?}", bbox.max);
    }

    #[test]
    fn binary_header_layout_and_box_round_trip() {
        let path = temp_path("binary_box", "stl");
        let mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        export_stl_binary(std::slice::from_ref(&mesh), &path).unwrap();

        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 84 + 12 * 50);
        assert_eq!(&bytes[..23], b"OpenRhino-RS binary STL");
        assert!(bytes[23..80].iter().all(|&b| b == 0));
        let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]);
        assert_eq!(count, 12);
        // First record: normal (3 f32) + vertices (9 f32) + u16 attr 0.
        let attr = u16::from_le_bytes([bytes[84 + 48], bytes[84 + 49]]);
        assert_eq!(attr, 0);

        let imported = import_stl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].triangle_count(), 12);
        assert!(!imported[0].positions.is_empty());
        assert_eq!(imported[0].normals.len(), imported[0].positions.len());
        assert_box_bbox(&imported[0]);
    }

    #[test]
    fn binary_with_solid_header_is_detected_by_length() {
        let mut bytes = vec![0u8; 80];
        let label = b"solid this header lies, it is binary";
        bytes[..label.len()].copy_from_slice(label);
        bytes.extend_from_slice(&1u32.to_le_bytes());
        for value in [0.0f32, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
        assert_eq!(bytes.len(), 84 + 50);

        let path = temp_path("solid_binary", "stl");
        std::fs::write(&path, &bytes).unwrap();
        let imported = import_stl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].triangle_count(), 1);
        let bbox = imported[0].bounding_box();
        assert!((bbox.max.x - 2.0).abs() < 1e-6);
        assert!((bbox.max.y - 3.0).abs() < 1e-6);
    }

    #[test]
    fn ascii_export_import_round_trip() {
        let path = temp_path("ascii_box", "stl");
        let mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        export_stl_ascii(std::slice::from_ref(&mesh), &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("solid openrhino\n"), "{text}");
        assert!(text.trim_end().ends_with("endsolid openrhino"));

        let imported = import_stl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].triangle_count(), 12);
        assert_box_bbox(&imported[0]);
    }

    #[test]
    fn ascii_handcrafted_triangle_and_empty_solid() {
        let path = temp_path("ascii_tri", "stl");
        std::fs::write(
            &path,
            "solid tri\n facet normal 0 0 1\n  outer loop\n\
             vertex 0 0 0\n vertex 4 0 0\n vertex 0 5 0\n\
             endloop\n endfacet\nendsolid tri\n",
        )
        .unwrap();
        let imported = import_stl(&path).unwrap();
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].triangle_count(), 1);
        assert_eq!(imported[0].positions.len(), 3);
        let bbox = imported[0].bounding_box();
        assert!((bbox.max.x - 4.0).abs() < 1e-6);
        assert!((bbox.max.y - 5.0).abs() < 1e-6);

        std::fs::write(&path, "solid empty\nendsolid empty\n").unwrap();
        let imported = import_stl(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(imported.is_empty());
    }

    #[test]
    fn empty_binary_and_garbage_never_panic() {
        let path = temp_path("empty_bin", "stl");
        export_stl_binary(&[], &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 84);
        assert_eq!(u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]), 0);
        let imported = import_stl(&path).unwrap();
        assert!(imported.is_empty());

        std::fs::write(&path, "this is not an stl file at all").unwrap();
        assert!(import_stl(&path).is_err());

        std::fs::write(&path, "").unwrap();
        assert!(import_stl(&path).is_err());

        // Truncated binary header must error, not panic.
        let mut truncated = vec![0u8; 80];
        truncated.extend_from_slice(&7u32.to_le_bytes());
        truncated.extend_from_slice(&[1u8; 10]);
        std::fs::write(&path, &truncated).unwrap();
        assert!(import_stl(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
