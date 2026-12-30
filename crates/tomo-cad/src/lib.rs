//! Pure-Rust native CAD module for TOMO3D.
//!
//! Re-exports the ACI palette, binary-DWG header inspection, ASCII DXF import /
//! export and the shared scene model behind a single crate root, plus two
//! convenience wrappers used by the Tauri frontend.

pub mod aci;
pub mod dwg;
pub mod dwg_import;
pub mod dwg_native;
#[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
pub mod local_dwg;
pub mod dxf_export;
pub mod dxf_import;
pub mod exact_curves;
pub mod exact_dxf_candidate;
pub use exact_curves::exact_dxf_profile;
pub mod dxf_line_loops;
pub mod dxf_architectural_evidence;
pub mod dxf_building_evidence;
pub mod dxf_parallel_window_evidence;
pub mod dxf_stair_evidence;
pub mod dxf_axis_chain_evidence;
pub mod native_building_stair;
pub mod native_building_linear;
pub mod native_building_solid;
pub mod ifc4;
pub mod program_brief;
pub mod profession_container;
pub mod reference_lineage;
pub mod discipline_collision;
pub mod discipline_merge;
pub mod review_release;
pub mod review_release_pipeline;
pub mod review_release_store;
pub mod review_version_records;
pub mod release_exchange;
pub mod model;

pub use aci::*;
pub use dwg::*;
pub use dwg_import::parse_dwg_bytes;
pub use dxf_export::*;
pub use dxf_import::*;
pub use model::*;

/// Parse a binary DWG byte slice into a CAD document (convenience wrapper).
pub fn inspect_dwg(bytes: &[u8]) -> Result<CadDocument, CadError> {
    parse_dwg_bytes(bytes)
}

/// Parse a DXF string into a CAD document (convenience wrapper).
pub fn inspect_dxf(dxf_str: &str) -> Result<CadDocument, CadError> {
    parse_dxf_str(dxf_str)
}

/// Parse a DXF string and immediately lower it into a TOMO3D scene payload.
pub fn import_dxf_to_scene(
    dxf_str: &str,
    opts: &CadImportOptions,
) -> Result<CadScenePayload, CadError> {
    let doc = parse_dxf_str(dxf_str)?;
    try_cad_document_to_scene(&doc, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    // -----------------------------------------------------------------------
    // Test helpers
    // -----------------------------------------------------------------------

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn close_pt(a: [f64; 3], b: [f64; 3]) -> bool {
        close(a[0], b[0]) && close(a[1], b[1]) && close(a[2], b[2])
    }

    /// Wrap entity records in a minimal HEADER + ENTITIES DXF document.
    fn dxf_header_entities(header: &str, entities: &str) -> String {
        format!(
            "0\nSECTION\n2\nHEADER\n{}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
            header, entities
        )
    }

    /// Wrap entity records in an ENTITIES-only DXF document.
    fn dxf_entities(entities: &str) -> String {
        format!("0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n", entities)
    }

    /// Wrap TABLES records + entity records in a DXF document.
    fn dxf_tables_entities(tables: &str, entities: &str) -> String {
        format!(
            "0\nSECTION\n2\nTABLES\n{}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
            tables, entities
        )
    }

    /// Wrap BLOCKS records + entity records in a DXF document.
    fn dxf_blocks_entities(blocks: &str, entities: &str) -> String {
        format!(
            "0\nSECTION\n2\nBLOCKS\n{}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
            blocks, entities
        )
    }

    const SAMPLE_LINE: &str = "0\nLINE\n8\nA-WALL\n62\n1\n10\n0.0\n20\n0.0\n30\n0.0\n11\n5.0\n21\n0.0\n31\n0.0\n";

    // =======================================================================
    // 1. ACI palette (6 tests)
    // =======================================================================

    #[test]
    fn aci_standard_colors_1_through_7() {
        assert_eq!(aci_to_rgb(1), [255, 0, 0]);
        assert_eq!(aci_to_rgb(2), [255, 255, 0]);
        assert_eq!(aci_to_rgb(3), [0, 255, 0]);
        assert_eq!(aci_to_rgb(4), [0, 255, 255]);
        assert_eq!(aci_to_rgb(5), [0, 0, 255]);
        assert_eq!(aci_to_rgb(6), [255, 0, 255]);
        assert_eq!(aci_to_rgb(7), [230, 234, 240]);
    }

    #[test]
    fn aci_negative_off_layer_resolves_by_magnitude() {
        assert_eq!(aci_to_rgb(-1), aci_to_rgb(1));
        assert_eq!(aci_to_rgb(-5), [0, 0, 255]);
        assert_eq!(aci_to_hex(-1), "#FF0000");
    }

    #[test]
    fn aci_hex_format_is_uppercase_rrggbb() {
        assert_eq!(aci_to_hex(1), "#FF0000");
        assert_eq!(aci_to_hex(7), "#E6EAF0");
        assert_eq!(aci_to_hex(0), "#000000");
    }

    #[test]
    fn aci_out_of_range_and_zero_are_black() {
        assert_eq!(aci_to_rgb(0), [0, 0, 0]);
        assert_eq!(aci_to_rgb(256), [0, 0, 0]);
        assert_eq!(aci_to_rgb(-999), [0, 0, 0]);
    }

    #[test]
    fn truecolor_420_decoding() {
        assert_eq!(truecolor_to_rgb(0x33_66_99), [0x33, 0x66, 0x99]);
        assert_eq!(truecolor_to_rgb(0xFF_00_00), [255, 0, 0]);
    }

    #[test]
    fn rgb_to_aci_nearest_lookup() {
        assert_eq!(rgb_to_aci([255, 0, 0]), 1);
        assert_eq!(rgb_to_aci([0, 255, 0]), 3);
        assert_eq!(rgb_to_aci([0, 0, 255]), 5);
        // Round-trip: a palette colour maps back to itself.
        let rgb = aci_to_rgb(4);
        assert_eq!(rgb_to_aci(rgb), 4);
    }

    // =======================================================================
    // 2. Binary DWG header detection (5 tests)
    // =======================================================================

    #[test]
    fn dwg_detect_ac1015() {
        assert!(is_binary_dwg(b"AC1015\x00\x01rest"));
        let info = inspect_dwg_bytes(b"AC1015\x00\x01rest");
        assert!(info.is_dwg);
        assert_eq!(info.version_code, "AC1015");
        assert_eq!(info.release_name, "AutoCAD 2000");
        assert!(!info.supported_directly);
    }

    #[test]
    fn dwg_detect_ac1027_and_ac1032() {
        assert!(is_binary_dwg(b"AC1027junk"));
        assert!(is_binary_dwg(b"AC1032junk"));
        assert_eq!(inspect_dwg_bytes(b"AC1027junk").release_name, "AutoCAD 2013");
        assert_eq!(
            inspect_dwg_bytes(b"AC1032junk").release_name,
            "AutoCAD 2018-2026"
        );
    }

    #[test]
    fn dwg_detect_rejects_ascii_dxf_and_short_input() {
        assert!(!is_binary_dwg(b"0\nSECTION\n2\nENTITIES\n"));
        assert!(!is_binary_dwg(b"AC10"));
        let info = inspect_dwg_bytes(b"0\nSECTION");
        assert!(!info.is_dwg);
        assert!(info.hint_en.contains("DXF"));
    }

    #[test]
    fn dwg_inspection_hints_are_bilingual() {
        let info = inspect_dwg_bytes(b"AC1032data");
        assert!(info.hint_en.contains("ODA File Converter"));
        assert!(info.hint_zh.contains("DXF"));
        assert!(info.hint_zh.contains("ODA"));
    }

    #[test]
    fn parse_dxf_str_rejects_binary_dwg_bytes() {
        let result = parse_dxf_str("AC1015\x00binary-dwg-payload");
        match result {
            Err(CadError::UnsupportedBinaryDwg(info)) => {
                assert!(info.is_dwg);
                assert_eq!(info.version_code, "AC1015");
            }
            other => panic!("expected UnsupportedBinaryDwg, got {:?}", other),
        }
    }

    // =======================================================================
    // 3. $INSUNITS scaling (6 tests)
    // =======================================================================

    #[test]
    fn insunits_millimeters_and_centimeters() {
        assert_eq!(CadUnits::from_insunits(4), CadUnits::Millimeters);
        assert_eq!(CadUnits::from_insunits(5), CadUnits::Centimeters);
        assert_eq!(CadUnits::Millimeters.to_meters_factor(), 0.001);
        assert_eq!(CadUnits::Centimeters.to_meters_factor(), 0.01);
    }

    #[test]
    fn insunits_meters_inches_feet() {
        assert_eq!(CadUnits::Meters.to_meters_factor(), 1.0);
        assert_eq!(CadUnits::Inches.to_meters_factor(), 0.0254);
        assert_eq!(CadUnits::Feet.to_meters_factor(), 0.3048);
    }

    #[test]
    fn insunits_insunits_roundtrip_and_default() {
        for code in 0..=7 {
            let unit = CadUnits::from_insunits(code);
            assert_eq!(unit.to_insunits(), code);
        }
        assert_eq!(CadUnits::default(), CadUnits::Unitless);
        assert_eq!(CadUnits::from_insunits(99), CadUnits::Unitless);
        assert!(!CadUnits::Meters.label().is_empty());
    }

    #[test]
    fn parse_header_reads_insunits() {
        let dxf = dxf_header_entities("9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n", SAMPLE_LINE);
        let doc = parse_dxf_str(&dxf).unwrap();
        assert_eq!(doc.acad_version, "AC1015");
        assert_eq!(doc.units, CadUnits::Millimeters);
    }

    #[test]
    fn unit_scale_override_applied_to_scene() {
        let dxf = dxf_entities(SAMPLE_LINE);
        let doc = parse_dxf_str(&dxf).unwrap();

        let default_scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        let c = &default_scene.curves[0];
        assert!(close_pt(c.points[0], [0.0, 0.0, 0.0]));
        assert!(close_pt(c.points[1], [5.0, 0.0, 0.0]));

        let opts = CadImportOptions {
            unit_scale_override: Some(2.0),
            ..CadImportOptions::default()
        };
        let scaled = cad_document_to_scene(&doc, &opts);
        let c = &scaled.curves[0];
        assert!(close_pt(c.points[0], [0.0, 0.0, 0.0]));
        assert!(close_pt(c.points[1], [10.0, 0.0, 0.0]));
    }

    #[test]
    fn insunits_default_scale_is_one() {
        let doc = parse_dxf_str(&dxf_entities(SAMPLE_LINE)).unwrap();
        assert_eq!(doc.units.to_meters_factor(), 1.0);
    }

    // =======================================================================
    // 4. Entity parsing (12 tests)
    // =======================================================================

    #[test]
    fn parse_line_entity() {
        let doc = parse_dxf_str(&dxf_entities(SAMPLE_LINE)).unwrap();
        assert_eq!(doc.entities.len(), 1);
        match &doc.entities[0] {
            CadEntity::Line { layer, aci, start, end } => {
                assert_eq!(layer, "A-WALL");
                assert_eq!(*aci, Some(1));
                assert!(close_pt(*start, [0.0, 0.0, 0.0]));
                assert!(close_pt(*end, [5.0, 0.0, 0.0]));
            }
            other => panic!("expected Line, got {:?}", other),
        }
        assert_eq!(doc.layers.len(), 2); // "0" + "A-WALL"
    }

    #[test]
    fn parse_lwpolyline_closed() {
        let e = "0\nLWPOLYLINE\n8\nA-WALL\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n4.0\n20\n0.0\n10\n4.0\n20\n3.0\n10\n0.0\n20\n3.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Polyline { points, closed, .. } => {
                assert!(*closed);
                assert_eq!(points.len(), 4);
                assert!(close_pt(points[2], [4.0, 3.0, 0.0]));
            }
            other => panic!("expected Polyline, got {:?}", other),
        }
    }

    #[test]
    fn parse_lwpolyline_bulge_semicircle_tessellates_many_points() {
        let e = "0\nLWPOLYLINE\n8\n0\n90\n2\n70\n1\n10\n0.0\n20\n0.0\n42\n1.0\n10\n2.0\n20\n0.0\n42\n0.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Polyline { points, closed, .. } => {
                assert!(*closed);
                assert!(points.len() > 6, "expected >6 tessellation points, got {}", points.len());
            }
            other => panic!("expected Polyline, got {:?}", other),
        }
    }

    #[test]
    fn tessellate_bulge_zero_is_single_end_point() {
        let pts = tessellate_bulge_segment([0.0, 0.0], [3.0, 4.0], 0.0, 0.0, 16);
        assert_eq!(pts.len(), 1);
        assert!(close_pt(pts[0], [3.0, 4.0, 0.0]));
    }

    #[test]
    fn parse_3d_polyline_with_vertices_and_seqend() {
        let e = "0\nPOLYLINE\n8\n0\n66\n1\n70\n8\n10\n0.0\n20\n0.0\n30\n0.0\n0\nVERTEX\n8\n0\n70\n32\n10\n1.0\n20\n2.0\n30\n3.0\n0\nVERTEX\n8\n0\n70\n32\n10\n4.0\n20\n5.0\n30\n6.0\n0\nSEQEND\n8\n0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        assert_eq!(doc.entities.len(), 1);
        match &doc.entities[0] {
            CadEntity::Polyline { points, closed, .. } => {
                assert!(!*closed);
                assert_eq!(points.len(), 2);
                assert!(close_pt(points[0], [1.0, 2.0, 3.0]));
                assert!(close_pt(points[1], [4.0, 5.0, 6.0]));
            }
            other => panic!("expected Polyline, got {:?}", other),
        }
    }

    #[test]
    fn parse_circle_entity() {
        let e = "0\nCIRCLE\n8\n0\n10\n1.0\n20\n2.0\n30\n0.0\n40\n7.5\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Circle { center, radius, .. } => {
                assert!(close_pt(*center, [1.0, 2.0, 0.0]));
                assert!(close(*radius, 7.5));
            }
            other => panic!("expected Circle, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.curves[0].kind, "circle");
        assert!(scene.curves[0].closed);
        assert_eq!(scene.curves[0].points.len(), 32);
    }

    #[test]
    fn parse_arc_entity() {
        let e = "0\nARC\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n40\n10.0\n50\n0.0\n51\n90.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Arc { radius, start_deg, end_deg, .. } => {
                assert!(close(*radius, 10.0));
                assert!(close(*start_deg, 0.0));
                assert!(close(*end_deg, 90.0));
            }
            other => panic!("expected Arc, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.curves[0].kind, "arc");
        assert_eq!(scene.curves[0].points.len(), 33); // segments + 1
    }

    #[test]
    fn parse_ellipse_entity() {
        let e = "0\nELLIPSE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n2.0\n21\n0.0\n31\n0.0\n40\n0.5\n41\n0.0\n42\n6.283185307179586\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Ellipse { major_axis, minor_ratio, .. } => {
                assert!(close_pt(*major_axis, [2.0, 0.0, 0.0]));
                assert!(close(*minor_ratio, 0.5));
            }
            other => panic!("expected Ellipse, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.curves[0].kind, "ellipse");
        assert!(scene.curves[0].closed);
    }

    #[test]
    fn parse_spline_entity() {
        let e = "0\nSPLINE\n8\n0\n70\n0\n71\n3\n10\n0.0\n20\n0.0\n30\n0.0\n10\n1.0\n20\n2.0\n30\n0.0\n10\n3.0\n20\n0.0\n30\n0.0\n11\n0.0\n21\n0.0\n31\n0.0\n11\n3.0\n21\n0.0\n31\n0.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Spline { control_points, fit_points, degree, closed, .. } => {
                assert_eq!(control_points.len(), 3);
                assert_eq!(fit_points.len(), 2);
                assert_eq!(*degree, 3);
                assert!(!*closed);
            }
            other => panic!("expected Spline, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.curves[0].kind, "spline");
        assert!(scene.curves[0].points.len() > 2);
    }

    #[test]
    fn parse_point_entity() {
        let e = "0\nPOINT\n8\n0\n10\n1.5\n20\n2.5\n30\n3.5\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Point { position, .. } => assert!(close_pt(*position, [1.5, 2.5, 3.5])),
            other => panic!("expected Point, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.texts.len(), 1);
        assert_eq!(scene.texts[0].kind, "point");
    }

    #[test]
    fn parse_mixed_entities_counts_and_bounds() {
        let e = format!(
            "{}{}{}",
            SAMPLE_LINE,
            "0\nCIRCLE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n40\n1.0\n",
            "0\nPOINT\n8\nA-DOOR\n10\n10.0\n20\n10.0\n30\n0.0\n"
        );
        let doc = parse_dxf_str(&dxf_entities(&e)).unwrap();
        assert_eq!(doc.entities.len(), 3);
        assert!(doc.bounds.valid);
        assert!(close(doc.bounds.max[0], 10.0));
        let wall = doc.layers.iter().find(|l| l.name == "A-WALL").unwrap();
        assert_eq!(wall.entity_count, 1);
    }

    #[test]
    fn parse_invalid_dxf_returns_err() {
        assert!(matches!(
            parse_dxf_str("not a dxf file"),
            Err(CadError::InvalidDxf(_))
        ));
        assert!(matches!(parse_dxf_str(""), Err(CadError::InvalidDxf(_))));
    }

    // =======================================================================
    // 5. TEXT / MTEXT formatting (4 tests)
    // =======================================================================

    #[test]
    fn strip_mtext_line_break() {
        assert_eq!(strip_mtext_formatting("Hello\\PWorld"), "Hello World");
    }

    #[test]
    fn strip_mtext_font_and_braces() {
        assert_eq!(strip_mtext_formatting("{\\fArial;Room 101}"), "Room 101");
    }

    #[test]
    fn strip_mtext_escapes_degree_diameter_plusminus() {
        assert_eq!(strip_mtext_formatting("%%c500"), "Ø500");
        assert_eq!(strip_mtext_formatting("%%d"), "°");
        assert_eq!(strip_mtext_formatting("%%p"), "±");
    }

    #[test]
    fn parse_mtext_entity_strips_formatting() {
        let e = "0\nMTEXT\n8\nA-TEXT\n10\n0.0\n20\n0.0\n30\n0.0\n40\n1.0\n3\n{\\fArial;Room 101}\\P\n1\n%%c500 %%d %%p\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Text { text, .. } => assert_eq!(text, "Room 101 Ø500 ° ±"),
            other => panic!("expected Text, got {:?}", other),
        }
    }

    // =======================================================================
    // 6. 3DFACE -> scene mesh (3 tests)
    // =======================================================================

    fn face_normal(mesh: &CadSceneMesh, face: &[usize; 3]) -> [f64; 3] {
        let a = mesh.vertices[face[0]];
        let b = mesh.vertices[face[1]];
        let c = mesh.vertices[face[2]];
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    }

    #[test]
    fn face3d_quad_becomes_two_triangles() {
        let e = "0\n3DFACE\n8\nA-SLAB\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n0.0\n23\n3.0\n33\n0.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Face3D { is_triangle, .. } => assert!(!*is_triangle),
            other => panic!("expected Face3D, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.meshes.len(), 1);
        assert_eq!(scene.meshes[0].layer, "A-SLAB");
        assert_eq!(scene.meshes[0].vertices.len(), 4);
        assert_eq!(scene.meshes[0].faces.len(), 2);
    }

    #[test]
    fn face3d_triangle_becomes_one_triangle() {
        let e = "0\n3DFACE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n2.0\n21\n0.0\n31\n0.0\n12\n1.0\n22\n2.0\n32\n0.0\n13\n1.0\n23\n2.0\n33\n0.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        match &doc.entities[0] {
            CadEntity::Face3D { is_triangle, .. } => assert!(*is_triangle),
            other => panic!("expected Face3D, got {:?}", other),
        }
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.meshes[0].vertices.len(), 3);
        assert_eq!(scene.meshes[0].faces.len(), 1);
    }

    #[test]
    fn face3d_mesh_has_valid_unit_normals_and_edges() {
        let e = "0\n3DFACE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n0.0\n23\n3.0\n33\n0.0\n";
        let doc = parse_dxf_str(&dxf_entities(e)).unwrap();
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        let mesh = &scene.meshes[0];
        for face in &mesh.faces {
            // Edges reference valid vertices.
            for index in face {
                assert!(*index < mesh.vertices.len());
            }
            let n = face_normal(mesh, face);
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!(len > 0.0, "degenerate face normal");
            // Oriented outward (+Z) and unit length after normalisation.
            assert!(close(n[2] / len, 1.0), "expected +Z unit normal");
        }
    }

    // =======================================================================
    // 7. INSERT block expansion (3 tests)
    // =======================================================================

    #[test]
    fn insert_applies_translation_scale_and_90_degree_rotation() {
        let blocks = "0\nBLOCK\n8\n0\n2\nCHAIR\n70\n0\n10\n0.0\n20\n0.0\n30\n0.0\n0\nLINE\n8\n0\n10\n1.0\n20\n0.0\n30\n0.0\n11\n1.0\n21\n2.0\n31\n0.0\n0\nENDBLK\n8\n0\n";
        let insert = "0\nINSERT\n8\n0\n2\nCHAIR\n10\n10.0\n20\n20.0\n30\n0.0\n41\n2.0\n42\n2.0\n43\n2.0\n50\n90.0\n";
        let doc = parse_dxf_str(&dxf_blocks_entities(blocks, insert)).unwrap();
        assert!(doc.blocks.contains_key("CHAIR"));
        assert_eq!(doc.blocks["CHAIR"].entities.len(), 1);

        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.curves.len(), 1);
        let pts = &scene.curves[0].points;
        assert!(close_pt(pts[0], [10.0, 22.0, 0.0]), "{:?}", pts[0]);
        assert!(close_pt(pts[1], [6.0, 22.0, 0.0]), "{:?}", pts[1]);
    }

    #[test]
    fn insert_cycle_rejects_the_entire_document() {
        let blocks = "0\nBLOCK\n8\n0\n2\nLOOP\n70\n0\n10\n0.0\n20\n0.0\n30\n0.0\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n1.0\n21\n0.0\n31\n0.0\n0\nINSERT\n8\n0\n2\nLOOP\n10\n0.0\n20\n0.0\n30\n0.0\n41\n1.0\n42\n1.0\n43\n1.0\n50\n0.0\n0\nENDBLK\n8\n0\n";
        let insert = "0\nINSERT\n8\n0\n2\nLOOP\n10\n0.0\n20\n0.0\n30\n0.0\n41\n1.0\n42\n1.0\n43\n1.0\n50\n0.0\n";
        let result = import_dxf_to_scene(&dxf_blocks_entities(blocks, insert), &Default::default());
        assert!(matches!(result, Err(CadError::InvalidDxf(reason)) if reason.contains("LOOP")));
    }

    #[test]
    fn insert_missing_block_is_a_named_error_not_a_blank_scene() {
        let insert = "0\nINSERT\n8\n0\n2\nMISSING\n10\n0.0\n20\n0.0\n30\n0.0\n41\n1.0\n42\n1.0\n43\n1.0\n50\n0.0\n";
        let result = import_dxf_to_scene(&dxf_entities(insert), &Default::default());
        assert!(matches!(result, Err(CadError::InvalidDxf(reason)) if reason.contains("MISSING")));
    }

    // =======================================================================
    // 8. Georeferenced coordinates (3 tests)
    // =======================================================================

    fn geo_dxf() -> String {
        dxf_entities("0\nLINE\n8\n0\n10\n512000.0\n20\n4421000.0\n30\n0.0\n11\n512010.0\n21\n4421010.0\n31\n0.0\n")
    }

    #[test]
    fn georeferenced_bounds_detected() {
        let doc = parse_dxf_str(&geo_dxf()).unwrap();
        assert!(doc.bounds.is_georeferenced());
        let c = doc.bounds.center();
        assert!(close(c[0], 512005.0));
        assert!(close(c[1], 4421005.0));
    }

    #[test]
    fn center_to_origin_centers_geometry_and_records_offset() {
        let doc = parse_dxf_str(&geo_dxf()).unwrap();
        let opts = CadImportOptions {
            center_to_origin: true,
            ..CadImportOptions::default()
        };
        let scene = cad_document_to_scene(&doc, &opts);
        assert!(close_pt(scene.origin_offset, [512005.0, 4421005.0, 0.0]));
        let pts = &scene.curves[0].points;
        let cx = (pts[0][0] + pts[1][0]) * 0.5;
        let cy = (pts[0][1] + pts[1][1]) * 0.5;
        assert!(close(cx, 0.0));
        assert!(close(cy, 0.0));
    }

    #[test]
    fn no_centering_when_disabled() {
        let doc = parse_dxf_str(&geo_dxf()).unwrap();
        let scene = cad_document_to_scene(&doc, &CadImportOptions::default());
        assert_eq!(scene.origin_offset, [0.0, 0.0, 0.0]);
        assert!(close(scene.curves[0].points[0][0], 512000.0));
    }

    // =======================================================================
    // 9. Layer filtering and flags (3 tests)
    // =======================================================================

    #[test]
    fn include_layers_filter() {
        let e = format!(
            "{}{}",
            "0\nLINE\n8\nA-WALL\n10\n0.0\n20\n0.0\n30\n0.0\n11\n1.0\n21\n0.0\n31\n0.0\n",
            "0\nLINE\n8\nA-DOOR\n10\n0.0\n20\n0.0\n30\n0.0\n11\n1.0\n21\n0.0\n31\n0.0\n"
        );
        let doc = parse_dxf_str(&dxf_entities(&e)).unwrap();
        let opts = CadImportOptions {
            include_layers: Some(vec!["A-WALL".into()]),
            ..CadImportOptions::default()
        };
        let scene = cad_document_to_scene(&doc, &opts);
        assert_eq!(scene.curves.len(), 1);
        assert_eq!(scene.curves[0].layer, "A-WALL");
        assert!(scene.layers.iter().all(|l| l.name == "A-WALL"));
    }

    #[test]
    fn layer_flags_off_frozen_locked() {
        let tables = "0\nTABLE\n2\nLAYER\n70\n2\n0\nLAYER\n2\nA-WALL\n62\n-1\n70\n1\n6\nCONTINUOUS\n0\nLAYER\n2\nA-DOOR\n62\n3\n70\n4\n0\nENDTAB\n";
        let doc = parse_dxf_str(&dxf_tables_entities(tables, SAMPLE_LINE)).unwrap();
        let off = doc.layers.iter().find(|l| l.name == "A-WALL").unwrap();
        assert!(!off.visible);
        assert!(off.frozen);
        assert!(!off.locked);
        assert_eq!(off.aci_color, -1);

        let locked = doc.layers.iter().find(|l| l.name == "A-DOOR").unwrap();
        assert!(locked.visible);
        assert!(locked.locked);
        assert!(!locked.frozen);
    }

    #[test]
    fn layer_truecolor_420_overrides_aci() {
        let tables = "0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nA-TUNE\n62\n7\n420\n1122867\n0\nENDTAB\n";
        let doc = parse_dxf_str(&dxf_tables_entities(tables, SAMPLE_LINE)).unwrap();
        let layer = doc.layers.iter().find(|l| l.name == "A-TUNE").unwrap();
        // 1122867 == 0x112233
        assert_eq!(layer.rgb, [0x11, 0x22, 0x33]);
        assert_eq!(layer.color_hex, "#112233");
    }

    // =======================================================================
    // 10. Convenience wrappers (2 tests)
    // =======================================================================

    #[test]
    fn inspect_dxf_wrapper_parses_document() {
        let doc = inspect_dxf(&dxf_entities(SAMPLE_LINE)).unwrap();
        assert_eq!(doc.entities.len(), 1);
        assert_eq!(doc.entities[0].layer(), "A-WALL");
        assert_eq!(doc.entities[0].aci(), Some(1));
    }

    #[test]
    fn import_dxf_to_scene_wrapper() {
        let payload = import_dxf_to_scene(&dxf_entities(SAMPLE_LINE), &CadImportOptions::default())
            .unwrap();
        assert_eq!(payload.stats.entity_count, 1);
        assert_eq!(payload.stats.curve_count, 1);
        assert_eq!(payload.curves[0].layer, "A-WALL");
    }

    // =======================================================================
    // 11. Full round-trip (3 tests)
    // =======================================================================

    fn roundtrip_scene() -> CadScenePayload {
        import_dxf_to_scene(
            &dxf_entities(&format!(
                "{}{}{}{}",
                "0\nLINE\n8\nA-WALL\n10\n0.0\n20\n0.0\n30\n0.0\n11\n5.0\n21\n0.0\n31\n0.0\n",
                "0\nLWPOLYLINE\n8\nA-GLAZ\n90\n4\n70\n1\n10\n0.0\n20\n0.0\n10\n4.0\n20\n0.0\n10\n4.0\n20\n3.0\n10\n0.0\n20\n3.0\n",
                "0\n3DFACE\n8\nA-SLAB\n10\n0.0\n20\n0.0\n30\n0.0\n11\n4.0\n21\n0.0\n31\n0.0\n12\n4.0\n22\n3.0\n32\n0.0\n13\n0.0\n23\n3.0\n33\n0.0\n",
                "0\nTEXT\n8\nA-TEXT\n10\n1.0\n20\n2.0\n30\n3.0\n40\n0.5\n1\nRoom 101\n50\n0.0\n"
            )),
            &CadImportOptions::default(),
        )
        .unwrap()
    }

    #[test]
    fn roundtrip_preserves_layer_names() {
        let scene = roundtrip_scene();
        let dxf = export_scene_to_dxf(
            &scene.curves,
            &scene.meshes,
            &scene.texts,
            &scene.layers,
            &CadExportOptions::default(),
        );
        let doc = parse_dxf_str(&dxf).unwrap();
        for name in ["A-WALL", "A-GLAZ", "A-SLAB", "A-TEXT"] {
            assert!(doc.layers.iter().any(|l| l.name == name), "missing layer {}", name);
        }
    }

    #[test]
    fn roundtrip_preserves_curves() {
        let scene = roundtrip_scene();
        let dxf = export_scene_to_dxf(
            &scene.curves,
            &scene.meshes,
            &scene.texts,
            &scene.layers,
            &CadExportOptions::default(),
        );
        let doc = parse_dxf_str(&dxf).unwrap();
        let back = cad_document_to_scene(&doc, &CadImportOptions::default());

        let line = back.curves.iter().find(|c| c.layer == "A-WALL").unwrap();
        assert_eq!(line.kind, "line");
        assert!(close_pt(line.points[1], [5.0, 0.0, 0.0]));

        let poly = back.curves.iter().find(|c| c.layer == "A-GLAZ").unwrap();
        assert_eq!(poly.kind, "polyline");
        assert!(poly.closed);
        assert_eq!(poly.points.len(), 4);
    }

    #[test]
    fn roundtrip_preserves_mesh_triangles_and_text() {
        let scene = roundtrip_scene();
        let dxf = export_scene_to_dxf(
            &scene.curves,
            &scene.meshes,
            &scene.texts,
            &scene.layers,
            &CadExportOptions::default(),
        );
        let doc = parse_dxf_str(&dxf).unwrap();
        let back = cad_document_to_scene(&doc, &CadImportOptions::default());

        let mesh = back.meshes.iter().find(|m| m.layer == "A-SLAB").unwrap();
        assert_eq!(mesh.faces.len(), 2);
        let text = back.texts.iter().find(|t| t.layer == "A-TEXT").unwrap();
        assert_eq!(text.text, "Room 101");
        assert!(close(text.height, 0.5));
    }
}

/// Native vector exchange for exact B-Rep drawings.
pub mod exact_drafting_export;

/// Layered workbench projection exports in model and paper units.
pub use exact_drafting_export::drafting_vector;
