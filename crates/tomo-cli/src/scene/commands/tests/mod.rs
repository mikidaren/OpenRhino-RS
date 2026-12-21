    use super::*;
    use tomo_geom::mesh_volume_and_area;

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        mesh_volume_and_area(mesh).0.abs()
    }

    fn approx_tol(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() < tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn box_doc() -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc
    }

    fn split_boxes(tool: &str) -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command(tool).unwrap();
        doc.meshes[0].name = "Target".into();
        doc.meshes[1].name = "Cutter".into();
        doc
    }

    fn delete_coplanar_top(mesh: &TriMesh) -> TriMesh {
        let mut result = TriMesh::new(&mesh.name);
        for i in 0..mesh.triangle_count() {
            let base = i * 3;
            let idx = [
                mesh.indices[base] as usize,
                mesh.indices[base + 1] as usize,
                mesh.indices[base + 2] as usize,
            ];
            let pts = idx.map(|k| Vec3::from_f32(mesh.positions[k]));
            let top = pts.iter().all(|p| (p.z - 2.0).abs() < 1e-6);
            if !top {
                result.add_triangle(pts[0], pts[1], pts[2]);
            }
        }
        result.compute_flat_normals();
        result
    }

    fn cli_message(doc: &mut SceneDoc, command: &str) -> String {
        doc.apply_command(command).unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn rect_doc() -> SceneDoc {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 4 4").unwrap();
        doc.apply_command("Rectangle 4 4 2,2,0").unwrap();
        doc
    }

    fn importgh_ghx_text() -> String {
        "<Archive><chunk name=\"Definition\"><chunk name=\"DefinitionObjects\">\
         <chunk name=\"Object\" index=\"0\">\
         <item name=\"InstanceGuid\">11111111-1111-1111-1111-111111111111</item>\
         <chunk name=\"Container\"><item name=\"Name\">Number Slider</item>\
         <item name=\"NickName\">H</item>\
         <chunk name=\"Slider\"><item name=\"Value\">8</item>\
         <item name=\"MinValue\">1</item><item name=\"MaxValue\">20</item>\
         <item name=\"Decimals\">0</item></chunk></chunk></chunk>\
         <chunk name=\"Object\" index=\"1\">\
         <item name=\"InstanceGuid\">22222222-2222-2222-2222-222222222222</item>\
         <chunk name=\"Container\"><item name=\"Name\">Box</item>\
         <chunk name=\"Inputs\"><chunk name=\"Param\" index=\"2\">\
         <item name=\"Name\">Height</item>\
         <item name=\"Source\" index=\"0\">11111111-1111-1111-1111-111111111111</item>\
         <item name=\"SourceIndex\" index=\"0\">0</item></chunk></chunk>\
         <chunk name=\"Outputs\"><chunk name=\"Param\" index=\"0\">\
         <item name=\"Name\">Geometry</item></chunk></chunk>\
         </chunk></chunk>\
         </chunk></chunk></Archive>"
            .to_string()
    }

    fn gzip_store_cli(data: &[u8]) -> Vec<u8> {
        fn crc32(data: &[u8]) -> u32 {
            let mut crc: u32 = 0xffff_ffff;
            for &b in data {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    let mask = (crc & 1).wrapping_neg();
                    crc = (crc >> 1) ^ (0xedb8_8320 & mask);
                }
            }
            !crc
        }
        let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
        let mut chunks: Vec<&[u8]> = data.chunks(65535).collect();
        if chunks.is_empty() {
            chunks.push(&[]);
        }
        let last = chunks.len() - 1;
        for (i, chunk) in chunks.iter().enumerate() {
            out.push(if i == last { 1 } else { 0 });
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
        out.extend_from_slice(&crc32(data).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out
    }


mod regression_1;
mod regression_2;
mod regression_3;
mod regression_4;
