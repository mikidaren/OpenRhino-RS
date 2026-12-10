//! Additional exchange formats: Geomview OFF, COLLADA (`.dae`) and
//! Web3D X3D (`.x3d`).
//!
//! OFF supports both export and import (indexed vertices, polygon
//! faces fan-triangulated on import, `#` comments anywhere). COLLADA
//! 1.4.1 and X3D 3.3 are export-only XML writers that emit one
//! geometry/shape per mesh with per-vertex positions and normals.

use std::path::Path;

use crate::{GeomError, TriMesh};

use super::fmt_real;

fn mesh_normals(mesh: &TriMesh) -> Vec<[f32; 3]> {
    if mesh.normals.len() == mesh.positions.len() && !mesh.positions.is_empty() {
        return mesh.normals.clone();
    }
    if mesh.positions.is_empty() {
        return Vec::new();
    }
    let mut tmp = mesh.clone();
    if tmp.indices.is_empty() {
        tmp.normals = vec![[0.0, 0.0, 1.0]; tmp.positions.len()];
    } else {
        tmp.compute_flat_normals();
    }
    tmp.normals
}

/// Valid triangles of `mesh` as index triplets (invalid indices skipped).
fn valid_triangles(mesh: &TriMesh) -> Vec<[u32; 3]> {
    mesh.indices
        .chunks_exact(3)
        .filter(|tri| tri.iter().all(|&i| (i as usize) < mesh.positions.len()))
        .map(|tri| [tri[0], tri[1], tri[2]])
        .collect()
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn float_list(values: &[[f32; 3]]) -> String {
    let mut out = String::new();
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        out.push_str(&format!(
            "{} {} {}",
            fmt_real(value[0] as f64),
            fmt_real(value[1] as f64),
            fmt_real(value[2] as f64)
        ));
    }
    out
}

// ---------------------------------------------------------------------
// Geomview OFF
// ---------------------------------------------------------------------

/// Exports meshes as Geomview OFF: all meshes merged into one indexed
/// vertex/face list (`OFF`, counts, vertices, triangulated faces).
pub fn export_off(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let vertex_count: usize = meshes.iter().map(|m| m.positions.len()).sum();
    let face_count: usize = meshes.iter().map(|m| valid_triangles(m).len()).sum();

    let mut out = String::from("# OpenRhino-RS OFF Export\nOFF\n");
    out.push_str(&format!("{vertex_count} {face_count} 0\n"));
    for mesh in meshes {
        for p in &mesh.positions {
            out.push_str(&format!(
                "{} {} {}\n",
                fmt_real(p[0] as f64),
                fmt_real(p[1] as f64),
                fmt_real(p[2] as f64)
            ));
        }
    }
    let mut offset = 0usize;
    for mesh in meshes {
        for tri in valid_triangles(mesh) {
            out.push_str(&format!(
                "3 {} {} {}\n",
                offset + tri[0] as usize,
                offset + tri[1] as usize,
                offset + tri[2] as usize
            ));
        }
        offset += mesh.positions.len();
    }
    std::fs::write(path, out)?;
    Ok(())
}

/// Imports a Geomview OFF file as a single mesh. An optional header
/// token ending in `OFF` (`OFF`, `STOFF`, `NOFF`, ...) is accepted,
/// `#` comments are stripped, and polygon faces with more than three
/// corners are fan-triangulated. Flat normals are recomputed.
pub fn import_off(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let text = std::fs::read_to_string(path)?;
    let mut tokens: Vec<&str> = Vec::new();
    for line in text.lines() {
        let uncommented = match line.find('#') {
            Some(end) => &line[..end],
            None => line,
        };
        tokens.extend(uncommented.split_whitespace());
    }
    if tokens.is_empty() {
        return Ok(Vec::new());
    }

    let mut index = 0usize;
    if tokens[0].to_ascii_uppercase().ends_with("OFF") {
        index = 1;
    }
    let parse_usize = |token: &str, what: &str| -> Result<usize, GeomError> {
        token
            .parse::<usize>()
            .map_err(|_| GeomError::Parse(format!("OFF: bad {what} {token:?}")))
    };
    if tokens.len() < index + 3 {
        return Err(GeomError::Parse("OFF: truncated header".to_string()));
    }
    let vertex_count = parse_usize(tokens[index], "vertex count")?;
    let face_count = parse_usize(tokens[index + 1], "face count")?;
    let _edge_count = parse_usize(tokens[index + 2], "edge count")?;
    index += 3;

    if tokens.len() < index + vertex_count * 3 {
        return Err(GeomError::Parse("OFF: truncated vertex data".to_string()));
    }
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        let mut point = [0.0f32; 3];
        for slot in point.iter_mut() {
            let value: f64 = tokens[index]
                .parse()
                .map_err(|_| GeomError::Parse(format!("OFF: bad vertex number {:?}", tokens[index])))?;
            if !value.is_finite() {
                return Err(GeomError::Parse(format!(
                    "OFF: non-finite vertex number {:?}",
                    tokens[index]
                )));
            }
            *slot = value as f32;
            index += 1;
        }
        positions.push(point);
    }

    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Mesh".to_string());
    let mut mesh = TriMesh::new(name);
    mesh.positions = positions;

    for _ in 0..face_count {
        if index >= tokens.len() {
            return Err(GeomError::Parse("OFF: truncated face data".to_string()));
        }
        let corner_count = parse_usize(tokens[index], "face corner count")?;
        index += 1;
        if tokens.len() < index + corner_count {
            return Err(GeomError::Parse("OFF: truncated face indices".to_string()));
        }
        let mut corners: Vec<usize> = Vec::with_capacity(corner_count);
        let mut valid = corner_count >= 3;
        for _ in 0..corner_count {
            match parse_usize(tokens[index], "face index") {
                Ok(i) if i < mesh.positions.len() => corners.push(i),
                _ => valid = false,
            }
            index += 1;
        }
        if valid {
            for i in 1..corners.len() - 1 {
                mesh.add_triangle_indices(
                    corners[0] as u32,
                    corners[i] as u32,
                    corners[i + 1] as u32,
                );
            }
        }
    }

    if mesh.positions.is_empty() {
        return Ok(Vec::new());
    }
    mesh.compute_flat_normals();
    Ok(vec![mesh])
}

// ---------------------------------------------------------------------
// COLLADA 1.4.1 (export only)
// ---------------------------------------------------------------------

/// Exports meshes as COLLADA 1.4.1 XML: one `<geometry>` per mesh
/// with position/normal `<source>` arrays, indexed `<triangles>`,
/// a visual scene instantiating every geometry, and `Z_UP` axis.
pub fn export_dae(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<COLLADA xmlns=\"http://www.collada.org/2005/11/COLLADASchema\" version=\"1.4.1\">\n",
    );
    out.push_str("<asset>\n");
    out.push_str("<created>2024-01-01T00:00:00Z</created>\n");
    out.push_str("<modified>2024-01-01T00:00:00Z</modified>\n");
    out.push_str("<unit name=\"meter\" meter=\"1\"/>\n");
    out.push_str("<up_axis>Z_UP</up_axis>\n");
    out.push_str("</asset>\n");
    out.push_str("<library_geometries>\n");

    for (i, mesh) in meshes.iter().enumerate() {
        let triangles = valid_triangles(mesh);
        let normals = mesh_normals(mesh);
        let name = if mesh.name.trim().is_empty() {
            format!("mesh_{i}")
        } else {
            mesh.name.clone()
        };
        out.push_str(&format!(
            "<geometry id=\"mesh_{i}\" name=\"{}\">\n",
            xml_escape(&name)
        ));
        out.push_str("<mesh>\n");
        for (semantic, values) in [
            ("positions", &mesh.positions),
            ("normals", &normals),
        ] {
            out.push_str(&format!(
                "<source id=\"mesh_{i}-{semantic}\">\
                 <float_array id=\"mesh_{i}-{semantic}-array\" count=\"{}\">{}</float_array>\
                 <technique_common><accessor source=\"#mesh_{i}-{semantic}\" \
                 count=\"{}\" stride=\"3\">\
                 <param name=\"X\" type=\"float\"/><param name=\"Y\" type=\"float\"/>\
                 <param name=\"Z\" type=\"float\"/></accessor></technique_common></source>\n",
                values.len() * 3,
                float_list(values),
                values.len(),
            ));
        }
        out.push_str(&format!(
            "<vertices id=\"mesh_{i}-vertices\">\
             <input semantic=\"POSITION\" source=\"#mesh_{i}-positions\"/></vertices>\n"
        ));
        out.push_str(&format!(
            "<triangles count=\"{}\">\
             <input semantic=\"VERTEX\" source=\"#mesh_{i}-vertices\" offset=\"0\"/>\
             <input semantic=\"NORMAL\" source=\"#mesh_{i}-normals\" offset=\"1\"/><p>",
            triangles.len()
        ));
        for (corner, tri) in triangles.iter().enumerate() {
            if corner > 0 {
                out.push(' ');
            }
            out.push_str(&format!(
                "{} {} {} {} {} {}",
                tri[0], tri[0], tri[1], tri[1], tri[2], tri[2]
            ));
        }
        out.push_str("</p></triangles>\n");
        out.push_str("</mesh>\n</geometry>\n");
    }

    out.push_str("</library_geometries>\n");
    out.push_str("<library_visual_scenes>\n");
    out.push_str("<visual_scene id=\"Scene\" name=\"Scene\">\n");
    for (i, mesh) in meshes.iter().enumerate() {
        let name = if mesh.name.trim().is_empty() {
            format!("mesh_{i}")
        } else {
            mesh.name.clone()
        };
        out.push_str(&format!(
            "<node id=\"node_{i}\" name=\"{}\"><instance_geometry url=\"#mesh_{i}\"/></node>\n",
            xml_escape(&name)
        ));
    }
    out.push_str("</visual_scene>\n</library_visual_scenes>\n");
    out.push_str("<scene><instance_visual_scene url=\"#Scene\"/></scene>\n");
    out.push_str("</COLLADA>\n");
    std::fs::write(path, out)?;
    Ok(())
}

// ---------------------------------------------------------------------
// X3D (export only)
// ---------------------------------------------------------------------

/// Exports meshes as Web3D X3D 3.3 XML: one `<Shape>` per mesh with a
/// diffuse `Material` from the mesh color and an `IndexedFaceSet`
/// (`-1`-separated triangles) holding `Coordinate`/`Normal` arrays.
pub fn export_x3d(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<!DOCTYPE X3D PUBLIC \"ISO//Web3D//DTD X3D 3.3//DTD\" \
         \"http://www.web3d.org/specifications/x3d-3.3.dtd\">\n",
    );
    out.push_str(
        "<X3D profile=\"Interchange\" version=\"3.3\" \
         xmlns:xsd=\"http://www.w3.org/2001/XMLSchema-instance\" \
         xsd:noNamespaceSchemaLocation=\"http://www.web3d.org/specifications/x3d-3.3.xsd\">\n",
    );
    out.push_str("<head>\n");
    out.push_str("<component name=\"Picking\" level=\"2\"/>\n");
    out.push_str("<unit category=\"length\" name=\"METER\"/>\n");
    out.push_str("<meta name=\"title\" content=\"OpenRhino-RS export\"/>\n");
    out.push_str("</head>\n<Scene>\n");

    for mesh in meshes {
        let triangles = valid_triangles(mesh);
        let normals = mesh_normals(mesh);
        let [r, g, b] = mesh.color;
        let mut coord_index = String::new();
        for (i, tri) in triangles.iter().enumerate() {
            if i > 0 {
                coord_index.push(' ');
            }
            coord_index.push_str(&format!("{} {} {} -1", tri[0], tri[1], tri[2]));
        }
        out.push_str("<Shape>\n");
        out.push_str(&format!(
            "<Appearance><Material diffuseColor=\"{} {} {}\"/></Appearance>\n",
            fmt_real(f64::from(r) / 255.0),
            fmt_real(f64::from(g) / 255.0),
            fmt_real(f64::from(b) / 255.0)
        ));
        out.push_str(&format!(
            "<IndexedFaceSet solid=\"true\" coordIndex=\"{coord_index}\">\n"
        ));
        out.push_str(&format!(
            "<Coordinate point=\"{}\"/>\n",
            float_list(&mesh.positions)
        ));
        out.push_str(&format!(
            "<Normal vector=\"{}\"/>\n",
            float_list(&normals)
        ));
        out.push_str("</IndexedFaceSet>\n</Shape>\n");
    }

    out.push_str("</Scene>\n</X3D>\n");
    std::fs::write(path, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Vec3 as V3};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_path(stem: &str, ext: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_extra_{}_{}_{}.{}",
            std::process::id(),
            stem,
            n,
            ext
        ))
    }

    fn single_triangle() -> TriMesh {
        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(
            V3::new(0.0, 0.0, 0.0),
            V3::new(2.0, 0.0, 0.0),
            V3::new(0.0, 3.0, 0.0),
        );
        mesh
    }

    #[test]
    fn off_box_round_trip() {
        let path = temp_path("box", "off");
        let mesh = make_box(2.0, 3.0, 4.0, V3::zero());
        export_off(std::slice::from_ref(&mesh), &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\nOFF\n24 12 0\n"), "{text}");

        let imported = import_off(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].positions.len(), 24);
        assert_eq!(imported[0].triangle_count(), 12);
        assert_eq!(imported[0].normals.len(), 24);
        let bbox = imported[0].bounding_box();
        assert!((bbox.min.x + 1.0).abs() < 1e-6, "{:?}", bbox.min);
        assert!((bbox.max.x - 1.0).abs() < 1e-6, "{:?}", bbox.max);
        assert!((bbox.max.z - 2.0).abs() < 1e-6, "{:?}", bbox.max);
    }

    #[test]
    fn off_handcrafted_quad_comments_and_fan() {
        let path = temp_path("quad", "off");
        std::fs::write(
            &path,
            "# leading comment\nOFF\n4 1 0\n# vertices\n\
             0 0 0\n1 0 0\n1 1 2\n0 1 0\n4 0 1 2 3 # quad face\n",
        )
        .unwrap();
        let imported = import_off(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].positions.len(), 4);
        assert_eq!(imported[0].triangle_count(), 2);
        assert_eq!(imported[0].indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(imported[0].positions[2], [1.0, 1.0, 2.0]);

        // Truncated data is a parse error, never a panic.
        std::fs::write(&path, "OFF\n3 1 0\n0 0 0\n").unwrap();
        assert!(import_off(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn dae_export_structure_two_meshes() {
        let path = temp_path("pair", "dae");
        let meshes = vec![
            make_box(2.0, 3.0, 4.0, V3::zero()),
            single_triangle(),
        ];
        export_dae(&meshes, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert!(text.starts_with("<?xml version=\"1.0\""), "{text}");
        assert!(text.contains("version=\"1.4.1\""), "{text}");
        assert!(text.contains("<up_axis>Z_UP</up_axis>"), "{text}");
        assert_eq!(text.matches("<geometry ").count(), 2, "{text}");
        assert_eq!(text.matches("<triangles ").count(), 2, "{text}");
        assert!(text.contains("<triangles count=\"12\">"), "{text}");
        assert!(text.contains("<triangles count=\"1\">"), "{text}");
        // Box: 24 vertices * 3 floats; triangle mesh: 3 * 3.
        assert!(text.contains("mesh_0-positions-array\" count=\"72\""), "{text}");
        assert!(text.contains("mesh_1-positions-array\" count=\"9\""), "{text}");
        assert!(text.contains("source=\"#mesh_0-positions\""), "{text}");
        assert!(text.contains("<p>"), "{text}");
        assert!(text.contains("<instance_geometry url=\"#mesh_1\"/>"), "{text}");
        assert!(text.trim_end().ends_with("</COLLADA>"), "{text}");
    }

    #[test]
    fn x3d_export_structure_two_meshes() {
        let path = temp_path("pair", "x3d");
        let mut tinted = single_triangle();
        tinted.color = [255, 0, 128];
        let meshes = vec![make_box(2.0, 2.0, 2.0, V3::zero()), tinted];
        export_x3d(&meshes, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert!(text.contains("<X3D profile=\"Interchange\" version=\"3.3\""), "{text}");
        assert!(text.contains("<Scene>"), "{text}");
        assert_eq!(text.matches("<IndexedFaceSet").count(), 2, "{text}");
        assert_eq!(text.matches("<Coordinate point=").count(), 2, "{text}");
        assert_eq!(text.matches("<Normal vector=").count(), 2, "{text}");
        assert!(text.contains("coordIndex=\""), "{text}");
        assert!(text.contains("-1"), "face separator missing:\n{text}");
        // 128/255 = 0.501961 diffuse blue channel of the triangle mesh.
        assert!(text.contains("diffuseColor=\"1.000000 0.000000 0.501961\""), "{text}");
        assert!(text.trim_end().ends_with("</X3D>"), "{text}");
    }

    #[test]
    fn empty_exports_and_off_empty_import() {
        let off_path = temp_path("empty", "off");
        export_off(&[], &off_path).unwrap();
        let text = std::fs::read_to_string(&off_path).unwrap();
        assert!(text.contains("OFF\n0 0 0\n"), "{text}");
        assert!(import_off(&off_path).unwrap().is_empty());
        let _ = std::fs::remove_file(&off_path);

        let dae_path = temp_path("empty", "dae");
        export_dae(&[], &dae_path).unwrap();
        let text = std::fs::read_to_string(&dae_path).unwrap();
        let _ = std::fs::remove_file(&dae_path);
        assert!(text.contains("version=\"1.4.1\""), "{text}");
        assert!(!text.contains("<geometry "), "{text}");
        assert!(text.trim_end().ends_with("</COLLADA>"), "{text}");

        let x3d_path = temp_path("empty", "x3d");
        export_x3d(&[], &x3d_path).unwrap();
        let text = std::fs::read_to_string(&x3d_path).unwrap();
        let _ = std::fs::remove_file(&x3d_path);
        assert!(text.contains("<Scene>"), "{text}");
        assert!(!text.contains("<IndexedFaceSet"), "{text}");
        assert!(text.trim_end().ends_with("</X3D>"), "{text}");
    }
}
