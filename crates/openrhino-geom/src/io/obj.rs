use crate::{GeomError, TriMesh};
use std::path::Path;

// ----------------------------------------------------------------- OBJ

fn obj_name(name: &str) -> String {
    let cleaned: String = name.split_whitespace().collect::<Vec<_>>().join("_");
    if cleaned.is_empty() {
        "Mesh".to_string()
    } else {
        cleaned
    }
}

/// Exports meshes as Wavefront OBJ (`o`, `v`, `vn`, `f a//a` records).
pub fn export_obj(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::from("# OpenRhino-RS OBJ Export\n");
    let mut vertex_offset = 0usize;
    let mut normal_offset = 0usize;
    for mesh in meshes {
        out.push_str(&format!("o {}\n", obj_name(&mesh.name)));
        for p in &mesh.positions {
            out.push_str(&format!(
                "v {:.6} {:.6} {:.6}\n",
                p[0] as f64, p[1] as f64, p[2] as f64
            ));
        }
        let normals: Vec<[f32; 3]> =
            if !mesh.normals.is_empty() && mesh.normals.len() == mesh.positions.len() {
                mesh.normals.clone()
            } else {
                let mut tmp = mesh.clone();
                if tmp.indices.is_empty() {
                    tmp.normals = vec![[0.0, 0.0, 1.0]; tmp.positions.len()];
                } else {
                    tmp.compute_flat_normals();
                }
                tmp.normals
            };
        for n in &normals {
            out.push_str(&format!(
                "vn {:.6} {:.6} {:.6}\n",
                n[0] as f64, n[1] as f64, n[2] as f64
            ));
        }
        for tri in mesh.indices.chunks_exact(3) {
            let valid = tri.iter().all(|&i| (i as usize) < mesh.positions.len());
            if !valid {
                continue;
            }
            let a = vertex_offset + tri[0] as usize + 1;
            let b = vertex_offset + tri[1] as usize + 1;
            let c = vertex_offset + tri[2] as usize + 1;
            let na = normal_offset + tri[0] as usize + 1;
            let nb = normal_offset + tri[1] as usize + 1;
            let nc = normal_offset + tri[2] as usize + 1;
            out.push_str(&format!("f {a}//{na} {b}//{nb} {c}//{nc}\n"));
        }
        vertex_offset += mesh.positions.len();
        normal_offset += normals.len();
    }
    std::fs::write(path, out)?;
    Ok(())
}

fn finalize_obj_mesh(
    mesh: &mut TriMesh,
    normal_source: &[[f32; 3]],
    face_normals: &[Option<usize>],
) {
    if mesh.positions.is_empty() {
        return;
    }
    if normal_source.is_empty() {
        mesh.compute_flat_normals();
        return;
    }
    let mut normals = vec![[0.0, 0.0, 1.0]; mesh.positions.len()];
    if normal_source.len() == mesh.positions.len() {
        normals.copy_from_slice(normal_source);
    }
    for (position_index, normal_index) in mesh.indices.iter().zip(face_normals.iter()) {
        if let Some(ni) = normal_index {
            if *ni < normal_source.len() && (*position_index as usize) < normals.len() {
                normals[*position_index as usize] = normal_source[*ni];
            }
        }
    }
    mesh.normals = normals;
}

fn resolve_obj_index(index: i64, total: i64, base: i64) -> Option<usize> {
    if index == 0 {
        return None;
    }
    let global = if index > 0 { index - 1 } else { total + index };
    let local = global - base;
    if local < 0 {
        None
    } else {
        Some(local as usize)
    }
}

/// Imports Wavefront OBJ, splitting meshes on `o` records and
/// triangulating polygon faces.
pub fn import_obj(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let content = std::fs::read_to_string(path)?;
    let mut meshes: Vec<TriMesh> = Vec::new();
    let mut current = TriMesh::new("Mesh");
    let mut normal_source: Vec<[f32; 3]> = Vec::new();
    let mut face_normals: Vec<Option<usize>> = Vec::new();
    let mut total_vertices: i64 = 0;
    let mut total_normals: i64 = 0;
    let mut base_vertices: i64 = 0;
    let mut base_normals: i64 = 0;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "o" || line.starts_with("o ") {
            let name = line[1..].trim();
            let name = if name.is_empty() { "Mesh" } else { name };
            if current.positions.is_empty() {
                current.name = name.to_string();
            } else {
                finalize_obj_mesh(&mut current, &normal_source, &face_normals);
                meshes.push(current);
                base_vertices = total_vertices;
                base_normals = total_normals;
                current = TriMesh::new(name);
                normal_source.clear();
                face_normals.clear();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("v ") {
            let values: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|token| token.parse::<f64>().ok())
                .collect();
            if values.len() >= 3 {
                current
                    .positions
                    .push([values[0] as f32, values[1] as f32, values[2] as f32]);
                total_vertices += 1;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("vn ") {
            let values: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|token| token.parse::<f64>().ok())
                .collect();
            if values.len() >= 3 {
                normal_source.push([values[0] as f32, values[1] as f32, values[2] as f32]);
                total_normals += 1;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("f ") {
            let mut corners: Vec<(usize, Option<usize>)> = Vec::new();
            let mut valid = true;
            for token in rest.split_whitespace() {
                let parts: Vec<&str> = token.split('/').collect();
                let Ok(vertex_index) = parts[0].parse::<i64>() else {
                    valid = false;
                    break;
                };
                let Some(position) = resolve_obj_index(vertex_index, total_vertices, base_vertices)
                else {
                    valid = false;
                    break;
                };
                let normal = if parts.len() >= 3 {
                    parts[2]
                        .parse::<i64>()
                        .ok()
                        .and_then(|ni| resolve_obj_index(ni, total_normals, base_normals))
                } else {
                    None
                };
                corners.push((position, normal));
            }
            if valid && corners.len() >= 3 {
                for i in 1..corners.len() - 1 {
                    for &(position, normal) in &[corners[0], corners[i], corners[i + 1]] {
                        current.indices.push(position as u32);
                        face_normals.push(normal);
                    }
                }
            }
            continue;
        }
        // vt, g, s, usemtl, mtllib and unknown records are ignored.
    }

    if !current.positions.is_empty() {
        finalize_obj_mesh(&mut current, &normal_source, &face_normals);
        meshes.push(current);
    }
    Ok(meshes)
}
