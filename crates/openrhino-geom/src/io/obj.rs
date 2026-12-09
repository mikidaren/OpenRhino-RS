use crate::{GeomError, TriMesh};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

// ----------------------------------------------------------------- OBJ

fn obj_name(name: &str) -> String {
    let cleaned: String = name.split_whitespace().collect::<Vec<_>>().join("_");
    if cleaned.is_empty() {
        "Mesh".to_string()
    } else {
        cleaned
    }
}

/// Material name for mesh `index` in the sibling `.mtl` file.
fn material_name(index: usize) -> String {
    format!("mat_{index}")
}

/// Sibling `.mtl` path for an OBJ `path` (`model.obj` -> `model.mtl`).
fn mtl_path(path: &Path) -> PathBuf {
    path.with_extension("mtl")
}

/// File-name component referenced by the OBJ `mtllib` record.
fn mtl_file_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "model".to_string());
    format!("{stem}.mtl")
}

/// Builds the `.mtl` library text: one `newmtl mat_<idx>` per mesh with
/// its diffuse `Kd` color (mesh `color` is `[u8; 3]`, scaled to 0..1)
/// plus PBR transparency/specular records: `d` (opacity), `Ns`
/// (Blinn shininess derived from roughness), `Pm` (metalness) and
/// `Pr` (roughness, written last so it wins on re-import).
fn build_mtl(meshes: &[TriMesh]) -> String {
    let mut mtl = String::from("# OpenRhino-RS Material Library\n");
    for (index, mesh) in meshes.iter().enumerate() {
        let [r, g, b] = mesh.color;
        let opacity = if mesh.opacity.is_finite() {
            f64::from(mesh.opacity).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let roughness = if mesh.roughness.is_finite() {
            f64::from(mesh.roughness).clamp(0.0, 1.0)
        } else {
            0.55
        };
        let metalness = if mesh.metalness.is_finite() {
            f64::from(mesh.metalness).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let ns = (1.0 - roughness) * 200.0 + 10.0;
        mtl.push_str(&format!(
            "newmtl {}\nKd {:.6} {:.6} {:.6}\nd {:.4}\nNs {:.1}\nPm {:.3}\nPr {:.3}\n",
            material_name(index),
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
            opacity,
            ns,
            metalness,
            roughness,
        ));
    }
    mtl
}

/// Exports meshes as Wavefront OBJ (`o`, `v`, `vn`, `f a//a` records).
///
/// Also writes a sibling `<stem>.mtl` material library (one
/// `newmtl mat_<idx>` per mesh, diffuse `Kd` from the mesh color) and
/// references it with `mtllib <stem>.mtl` plus a `usemtl mat_<idx>`
/// record per object group, so external viewers keep per-mesh colors.
pub fn export_obj(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let mut out = String::from("# OpenRhino-RS OBJ Export\n");
    out.push_str(&format!("mtllib {}\n", mtl_file_name(path)));
    let mut vertex_offset = 0usize;
    let mut normal_offset = 0usize;
    for (index, mesh) in meshes.iter().enumerate() {
        out.push_str(&format!("o {}\n", obj_name(&mesh.name)));
        out.push_str(&format!("usemtl {}\n", material_name(index)));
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
    std::fs::write(mtl_path(path), build_mtl(meshes))?;
    Ok(())
}

/// One parsed `.mtl` material: diffuse color plus optional PBR fields
/// (each `None` until its record is seen, so partial materials keep the
/// mesh's existing/default values).
#[derive(Debug, Clone, Copy, Default)]
struct ObjMaterial {
    color: Option<[u8; 3]>,
    opacity: Option<f32>,
    roughness: Option<f32>,
    metalness: Option<f32>,
}

/// First finite float token of an MTL record value, if any.
fn mtl_first_float(rest: &str) -> Option<f32> {
    rest.split_whitespace()
        .next()
        .and_then(|token| token.parse::<f32>().ok())
        .filter(|value| value.is_finite())
}

/// Parses an MTL library (`newmtl <name>` + `Kd <r> <g> <b>`, `d`/`Tr`
/// opacity, `Pm` metalness, `Pr` roughness, `Ns` shininess) into
/// `materials`, converting 0.0..=1.0 diffuse floats to `[u8; 3]`.
/// A missing/unreadable file is silently ignored.
fn parse_mtl_file(path: &Path, materials: &mut HashMap<String, ObjMaterial>) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    let mut current_material: Option<String> = None;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("newmtl ") {
            current_material = rest.split_whitespace().next().map(str::to_string);
            if let Some(name) = &current_material {
                materials.entry(name.clone()).or_default();
            }
            continue;
        }
        let Some(name) = current_material.clone() else {
            continue;
        };
        if let Some(rest) = line.strip_prefix("Kd ") {
            let values: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|token| token.parse::<f64>().ok())
                .collect();
            if values.len() >= 3 {
                let rgb = [
                    (values[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (values[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (values[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                ];
                materials.entry(name).or_default().color = Some(rgb);
            }
            continue;
        }
        if let Some(value) = line.strip_prefix("d ").and_then(mtl_first_float) {
            materials.entry(name).or_default().opacity =
                Some(value.clamp(0.02, 1.0));
            continue;
        }
        if let Some(value) = line.strip_prefix("Tr ").and_then(mtl_first_float) {
            materials.entry(name).or_default().opacity =
                Some((1.0 - value).clamp(0.02, 1.0));
            continue;
        }
        if let Some(value) = line.strip_prefix("Pm ").and_then(mtl_first_float) {
            materials.entry(name).or_default().metalness =
                Some(value.clamp(0.0, 1.0));
            continue;
        }
        if let Some(value) = line.strip_prefix("Pr ").and_then(mtl_first_float) {
            materials.entry(name).or_default().roughness =
                Some(value.clamp(0.0, 1.0));
            continue;
        }
        if let Some(value) = line.strip_prefix("Ns ").and_then(mtl_first_float) {
            materials.entry(name).or_default().roughness =
                Some((1.0 - (value - 10.0) / 200.0).clamp(0.0, 1.0));
        }
    }
}

/// Applies the active `usemtl` material (color + PBR) to `mesh` (looked
/// up in `materials` by name, falling back to the `usemtl`-time snapshot).
fn apply_obj_material(
    mesh: &mut TriMesh,
    materials: &HashMap<String, ObjMaterial>,
    current_material: Option<&str>,
    current_mat: Option<ObjMaterial>,
) {
    let resolved = current_material
        .and_then(|name| materials.get(name).copied())
        .or(current_mat);
    if let Some(mat) = resolved {
        if let Some(rgb) = mat.color {
            mesh.color = rgb;
        }
        if let Some(opacity) = mat.opacity {
            mesh.opacity = opacity;
        }
        if let Some(roughness) = mat.roughness {
            mesh.roughness = roughness;
        }
        if let Some(metalness) = mat.metalness {
            mesh.metalness = metalness;
        }
    }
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
/// triangulating polygon faces. `mtllib`/`usemtl` diffuse (`Kd`)
/// colors and PBR records (`d`/`Tr`, `Pm`, `Pr`, `Ns`) are resolved
/// onto each mesh's `color`, `opacity`, `roughness` and `metalness`.
pub fn import_obj(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let content = std::fs::read_to_string(path)?;
    let mut meshes: Vec<TriMesh> = Vec::new();
    let mut materials: HashMap<String, ObjMaterial> = HashMap::new();
    let mut current_material: Option<String> = None;
    let mut current_mat: Option<ObjMaterial> = None;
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
                apply_obj_material(
                    &mut current,
                    &materials,
                    current_material.as_deref(),
                    current_mat,
                );
                finalize_obj_mesh(&mut current, &normal_source, &face_normals);
                meshes.push(current);
                base_vertices = total_vertices;
                base_normals = total_normals;
                current = TriMesh::new(name);
                current_material = None;
                current_mat = None;
                normal_source.clear();
                face_normals.clear();
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("mtllib ") {
            for token in rest.split_whitespace() {
                let file_name = token.trim_matches('"');
                if file_name.is_empty() {
                    continue;
                }
                let mtl_file = match path.parent() {
                    Some(parent) => parent.join(file_name),
                    None => PathBuf::from(file_name),
                };
                parse_mtl_file(&mtl_file, &mut materials);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("usemtl ") {
            if let Some(name) = rest.split_whitespace().next() {
                current_material = Some(name.to_string());
                current_mat = materials.get(name).copied();
                apply_obj_material(
                    &mut current,
                    &materials,
                    current_material.as_deref(),
                    current_mat,
                );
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
        // vt, g, s and unknown records are ignored.
    }

    if !current.positions.is_empty() {
        apply_obj_material(
            &mut current,
            &materials,
            current_material.as_deref(),
            current_mat,
        );
        finalize_obj_mesh(&mut current, &normal_source, &face_normals);
        meshes.push(current);
    }
    Ok(meshes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Vec3};

    fn temp_obj(stem: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "openrhino_obj_mtl_{}_{}.obj",
            std::process::id(),
            stem
        ))
    }

    #[test]
    fn export_writes_mtl_with_per_mesh_kd_and_round_trips() {
        let mut bronze = make_box(2.0, 3.0, 4.0, Vec3::zero());
        bronze.name = "Bronze Box".to_string();
        bronze.color = [184, 115, 51];
        let mut slate = make_box(1.0, 1.0, 1.0, Vec3::new(5.0, 0.0, 0.0));
        slate.name = "Slate".to_string();
        slate.color = [112, 128, 144];
        let meshes = vec![bronze, slate];

        let path = temp_obj("pair");
        let mtl = mtl_path(&path);
        export_obj(&meshes, &path).unwrap();

        let obj_text = std::fs::read_to_string(&path).unwrap();
        assert!(obj_text.contains("mtllib openrhino_obj_mtl_"), "{obj_text}");
        assert!(obj_text.contains(".mtl\n"), "{obj_text}");
        assert!(obj_text.contains("o Bronze_Box\n"), "{obj_text}");
        assert!(obj_text.contains("usemtl mat_0\n"), "{obj_text}");
        assert!(obj_text.contains("usemtl mat_1\n"), "{obj_text}");

        let mtl_text = std::fs::read_to_string(&mtl).unwrap();
        assert!(mtl_text.contains("newmtl mat_0\n"), "{mtl_text}");
        assert!(mtl_text.contains("newmtl mat_1\n"), "{mtl_text}");
        // 184/255, 115/255, 51/255 etc.
        assert!(mtl_text.contains("Kd 0.721569 0.450980 0.200000"), "{mtl_text}");
        assert!(mtl_text.contains("Kd 0.439216 0.501961 0.564706"), "{mtl_text}");

        // Import resolves mtllib/usemtl Kd colors and keeps the geometry.
        let imported = import_obj(&path).unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].triangle_count(), 12);
        assert_eq!(imported[1].triangle_count(), 12);
        assert_eq!(imported[0].color, [184, 115, 51]);
        assert_eq!(imported[1].color, [112, 128, 144]);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&mtl);
    }

    #[test]
    fn import_ignores_mtllib_and_usemtl_records() {
        let path = temp_obj("plain");
        std::fs::write(
            &path,
            "mtllib whatever.mtl\n\
             o Solo\n\
             usemtl mat_0\n\
             v 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 0.0\n\
             f 1//1 2//1 3//1\nvendor_extension_record ignored\n",
        )
        .unwrap();
        let imported = import_obj(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].name, "Solo");
        assert_eq!(imported[0].indices.len(), 3);
    }

    #[test]
    fn obj_mtl_color_round_trip() {
        let mut snow_white = make_box(2.0, 2.0, 2.0, Vec3::zero());
        snow_white.name = "Snow White".to_string();
        snow_white.color = [238, 240, 245];
        let mut warm_ash_wood = make_box(1.0, 2.0, 1.0, Vec3::new(4.0, 0.0, 0.0));
        warm_ash_wood.name = "Warm Ash Wood".to_string();
        warm_ash_wood.color = [188, 132, 82];
        let meshes = vec![snow_white, warm_ash_wood];

        let path = temp_obj("kd_round_trip");
        let mtl = mtl_path(&path);
        export_obj(&meshes, &path).unwrap();

        let mtl_text = std::fs::read_to_string(&mtl).unwrap();
        assert!(mtl_text.contains("Kd 0.933333 0.941176 0.960784"), "{mtl_text}");
        assert!(mtl_text.contains("Kd 0.737255 0.517647 0.321569"), "{mtl_text}");

        let imported = import_obj(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&mtl);
        assert_eq!(imported.len(), 2);
        let expected = [[238u8, 240, 245], [188, 132, 82]];
        for (mesh, expected_rgb) in imported.iter().zip(expected.iter()) {
            for channel in 0..3 {
                let diff =
                    (i32::from(mesh.color[channel]) - i32::from(expected_rgb[channel])).abs();
                assert!(
                    diff <= 1,
                    "color {:?} differs from {:?} by more than 1 per channel",
                    mesh.color,
                    expected_rgb
                );
            }
        }
    }

    #[test]
    fn obj_mtl_pbr_opacity_round_trip() {
        let glass = make_box(2.0, 2.0, 2.0, Vec3::zero())
            .with_pbr(0.42, 0.12, 0.08);
        let mut glass_mesh = glass;
        glass_mesh.name = "Glass Pane".to_string();
        glass_mesh.color = [90, 160, 220];
        let meshes = vec![glass_mesh];

        let path = temp_obj("pbr_round_trip");
        let mtl = mtl_path(&path);
        export_obj(&meshes, &path).unwrap();

        let mtl_text = std::fs::read_to_string(&mtl).unwrap();
        assert!(mtl_text.contains("newmtl mat_0\n"), "{mtl_text}");
        assert!(mtl_text.contains("\nd 0.4200\n"), "{mtl_text}");
        // Ns = (1.0 - 0.12) * 200.0 + 10.0 = 186.0
        assert!(mtl_text.contains("\nNs 186.0\n"), "{mtl_text}");
        assert!(mtl_text.contains("\nPm 0.080\n"), "{mtl_text}");
        assert!(mtl_text.contains("\nPr 0.120\n"), "{mtl_text}");

        let imported = import_obj(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&mtl);
        assert_eq!(imported.len(), 1);
        let mesh = &imported[0];
        assert!(
            (mesh.opacity - 0.42).abs() <= 1e-2,
            "opacity {} should round-trip 0.42 within 1e-2",
            mesh.opacity
        );
        assert!(
            (mesh.roughness - 0.12).abs() <= 1e-2,
            "roughness {} should round-trip 0.12 within 1e-2",
            mesh.roughness
        );
        assert!(
            (mesh.metalness - 0.08).abs() <= 1e-2,
            "metalness {} should round-trip 0.08 within 1e-2",
            mesh.metalness
        );
    }
}
