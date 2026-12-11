//! Comprehensive fast CAD interchange suite: every pure-Rust format is
//! exported and (where an importer exists) imported back, verifying
//! vertex, triangle, curve and solid fidelity. Importer-less formats
//! (PDF, COLLADA, X3D are export-only) are verified structurally. All
//! temp files are cleaned up by the [`TempFile`] guard.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use openrhino_geom::drafting_r6::Make2DView;
use openrhino_geom::io::{
    export_3dm, export_dae, export_dxf, export_glb, export_gltf, export_iges, export_obj,
    export_off, export_pdf_2d, export_ply, export_stl_ascii, export_stl_binary, export_step_ap214,
    export_svg_2d, export_x3d, import_3dm, import_dxf, import_gltf_or_glb, import_iges, import_obj,
    import_off, import_ply, import_stl, import_svg, import_step_basic,
};
use openrhino_geom::{make_box, BoundingBox, Curve, Plane, TriMesh, Vec3};
use openrhino_nurbs::{export_brep_step_nurbs, import_step_nurbs, BrepSolid};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Temp file that deletes itself on drop, even when an assertion fails.
struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn new(stem: &str, extension: &str) -> Self {
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "openrhino_io_suite_{}_{}_{}.{}",
            std::process::id(),
            stem,
            n,
            extension
        ));
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn approx(actual: f64, expected: f64, tolerance: f64, context: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{context}: expected {actual} ~= {expected} (tol {tolerance})"
    );
}

fn sample_mesh() -> TriMesh {
    let mut mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
    mesh.name = "RoundTripBox".to_string();
    mesh.layer = "Solids".to_string();
    mesh.color = [40, 80, 120];
    mesh
}

fn sample_curve() -> Curve {
    Curve::circle(Plane::xy(), 1.5, 8)
}

fn combined_bounds(meshes: &[TriMesh]) -> BoundingBox {
    let mut bounds = BoundingBox::empty();
    for mesh in meshes {
        for position in &mesh.positions {
            bounds.expand(Vec3::from_f32(*position));
        }
    }
    bounds
}

/// Asserts the imported meshes reconstruct the 2x3x4 sample box.
fn assert_box_mesh_roundtrip(meshes: &[TriMesh], context: &str) {
    assert!(!meshes.is_empty(), "{context}: no mesh imported");
    let triangles: usize = meshes.iter().map(TriMesh::triangle_count).sum();
    assert!(triangles > 0, "{context}: no triangles imported");
    for mesh in meshes {
        for vertex in &mesh.positions {
            assert!(
                vertex.iter().all(|v| v.is_finite()),
                "{context}: non-finite vertex {vertex:?}"
            );
        }
    }
    let bounds = combined_bounds(meshes);
    assert!(bounds.is_valid(), "{context}: invalid bounds");
    approx(bounds.min.x, -1.0, 1e-4, context);
    approx(bounds.min.y, -1.5, 1e-4, context);
    approx(bounds.min.z, -2.0, 1e-4, context);
    approx(bounds.max.x, 1.0, 1e-4, context);
    approx(bounds.max.y, 1.5, 1e-4, context);
    approx(bounds.max.z, 2.0, 1e-4, context);
}

#[test]
fn obj_roundtrip() {
    let file = TempFile::new("box", "obj");
    let source = sample_mesh();
    export_obj(std::slice::from_ref(&source), file.path()).unwrap();
    let imported = import_obj(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "OBJ");
    assert_eq!(
        imported.iter().map(TriMesh::triangle_count).sum::<usize>(),
        source.triangle_count()
    );
}

#[test]
fn stl_ascii_roundtrip() {
    let file = TempFile::new("box", "stl");
    let source = sample_mesh();
    export_stl_ascii(std::slice::from_ref(&source), file.path()).unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    assert!(text.starts_with("solid"));
    let imported = import_stl(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "STL ASCII");
    assert_eq!(
        imported.iter().map(TriMesh::triangle_count).sum::<usize>(),
        source.triangle_count()
    );
}

#[test]
fn stl_binary_roundtrip() {
    let file = TempFile::new("box", "stl");
    let source = sample_mesh();
    export_stl_binary(std::slice::from_ref(&source), file.path()).unwrap();
    let bytes = std::fs::read(file.path()).unwrap();
    let declared = u32::from_le_bytes(bytes[80..84].try_into().unwrap());
    assert_eq!(declared as usize, source.triangle_count());
    let imported = import_stl(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "STL binary");
}

#[test]
fn ply_roundtrip() {
    let file = TempFile::new("box", "ply");
    let source = sample_mesh();
    export_ply(std::slice::from_ref(&source), file.path()).unwrap();
    let imported = import_ply(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "PLY");
    assert_eq!(
        imported.iter().map(TriMesh::triangle_count).sum::<usize>(),
        source.triangle_count()
    );
}

#[test]
fn dxf_roundtrip_meshes_and_curves() {
    let file = TempFile::new("mix", "dxf");
    let mesh = sample_mesh();
    let curve = sample_curve();
    export_dxf(&[mesh], &[curve], file.path()).unwrap();
    let (meshes, curves) = import_dxf(file.path()).unwrap();
    assert_box_mesh_roundtrip(&meshes, "DXF");
    assert!(!curves.is_empty(), "DXF: curve lost");
    assert!(curves.iter().any(|c| c.closed), "DXF: closed circle lost");
}

#[test]
fn gltf_roundtrip() {
    let file = TempFile::new("box", "gltf");
    let source = sample_mesh();
    export_gltf(std::slice::from_ref(&source), file.path()).unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    assert!(text.contains("\"asset\""));
    assert!(text.contains("data:application/octet-stream;base64,"));
    let imported = import_gltf_or_glb(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "glTF");
}

#[test]
fn glb_roundtrip() {
    let file = TempFile::new("box", "glb");
    let source = sample_mesh();
    export_glb(std::slice::from_ref(&source), file.path()).unwrap();
    let bytes = std::fs::read(file.path()).unwrap();
    assert_eq!(&bytes[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 2);
    let imported = import_gltf_or_glb(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "GLB");
}

#[test]
fn three_dm_roundtrip_meshes_and_curves() {
    let file = TempFile::new("mix", "3dm");
    let mesh = sample_mesh();
    let curve = sample_curve();
    export_3dm(&[mesh.clone()], &[curve], file.path()).unwrap();
    let bytes = std::fs::read(file.path()).unwrap();
    assert!(
        bytes.starts_with(b"3D Geometry File Format"),
        "3DM: missing OpenNURBS header"
    );
    let (meshes, curves) = import_3dm(file.path()).unwrap();
    assert_box_mesh_roundtrip(&meshes, "3DM");
    assert_eq!(meshes[0].name, mesh.name);
    assert_eq!(meshes[0].layer, mesh.layer);
    assert_eq!(meshes[0].color, mesh.color);
    approx(f64::from(meshes[0].opacity), f64::from(mesh.opacity), 1e-6, "3DM opacity");
    assert_eq!(curves.len(), 1, "3DM: curve lost");
    assert!(curves[0].closed);
}

#[test]
fn step_ap214_nurbs_roundtrip_solid() {
    let file = TempFile::new("box", "step");
    let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
    let original = solid.bounding_box();
    export_brep_step_nurbs(&[solid], &[], file.path()).unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    assert!(text.starts_with("ISO-10303-21;"));
    assert!(text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));

    let imported = import_step_nurbs(file.path()).unwrap();
    assert_eq!(imported.solids.len(), 1, "STEP NURBS: solid lost");
    assert_eq!(imported.solids[0].faces.len(), 6, "STEP NURBS: faces lost");
    let roundtrip = imported.solids[0].bounding_box();
    approx(roundtrip.min.x, original.min.x, 1e-4, "STEP NURBS min.x");
    approx(roundtrip.min.y, original.min.y, 1e-4, "STEP NURBS min.y");
    approx(roundtrip.min.z, original.min.z, 1e-4, "STEP NURBS min.z");
    approx(roundtrip.max.x, original.max.x, 1e-4, "STEP NURBS max.x");
    approx(roundtrip.max.y, original.max.y, 1e-4, "STEP NURBS max.y");
    approx(roundtrip.max.z, original.max.z, 1e-4, "STEP NURBS max.z");
}

#[test]
fn step_ap214_mesh_roundtrip() {
    let file = TempFile::new("box", "step");
    let mesh = sample_mesh();
    let curve = sample_curve();
    export_step_ap214(&[mesh], &[curve], file.path()).unwrap();
    let (meshes, curves) = import_step_basic(file.path()).unwrap();
    assert_box_mesh_roundtrip(&meshes, "STEP AP214 mesh");
    assert!(!curves.is_empty(), "STEP AP214: curve lost");
}

#[test]
fn iges_roundtrip_meshes_and_curves() {
    let file = TempFile::new("mix", "igs");
    let mesh = sample_mesh();
    let curve = sample_curve();
    export_iges(&[mesh], &[curve], file.path()).unwrap();
    let (meshes, curves) = import_iges(file.path()).unwrap();
    assert!(!meshes.is_empty(), "IGES: mesh lost");
    let triangles: usize = meshes.iter().map(TriMesh::triangle_count).sum();
    assert!(triangles > 0, "IGES: no triangles");
    assert!(!curves.is_empty(), "IGES: curve lost");
}

#[test]
fn off_roundtrip() {
    let file = TempFile::new("box", "off");
    let source = sample_mesh();
    export_off(std::slice::from_ref(&source), file.path()).unwrap();
    let imported = import_off(file.path()).unwrap();
    assert_box_mesh_roundtrip(&imported, "OFF");
    assert_eq!(
        imported.iter().map(TriMesh::triangle_count).sum::<usize>(),
        source.triangle_count()
    );
}

#[test]
fn svg_2d_roundtrip() {
    let file = TempFile::new("draft", "svg");
    let mesh = sample_mesh();
    let curve = sample_curve();
    export_svg_2d(
        std::slice::from_ref(&mesh),
        std::slice::from_ref(&curve),
        Make2DView::Top,
        false,
        file.path(),
    )
    .unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    assert!(text.contains("<svg"));
    let curves = import_svg(file.path()).unwrap();
    assert!(!curves.is_empty(), "SVG: no curves imported");
    assert!(
        curves.iter().all(|c| c.points.iter().all(|p| p.z == 0.0)),
        "SVG: curves must stay in the XY plane"
    );
}

#[test]
fn pdf_2d_export_is_a_valid_document() {
    let file = TempFile::new("draft", "pdf");
    export_pdf_2d(
        &[sample_mesh()],
        &[sample_curve()],
        Make2DView::Top,
        false,
        file.path(),
    )
    .unwrap();
    let bytes = std::fs::read(file.path()).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.starts_with("%PDF-1.4"), "PDF: bad header");
    assert!(text.trim_end().ends_with("%%EOF"), "PDF: bad trailer");
    for needle in ["/Type /Catalog", "/Type /Page", "xref", "trailer"] {
        assert!(text.contains(needle), "PDF: missing {needle}");
    }
    // The drawing content stream strokes the projected segments.
    assert!(text.contains(" m\n") && text.contains(" l\nS\n"), "PDF: no stroked paths");
}

#[test]
fn collada_dae_export_contains_geometry() {
    let file = TempFile::new("box", "dae");
    let source = sample_mesh();
    export_dae(std::slice::from_ref(&source), file.path()).unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    assert!(text.starts_with("<?xml"));
    for needle in [
        "<COLLADA",
        "Z_UP",
        "<library_geometries>",
        "<float_array",
        "<triangles count=\"12\">",
        "<visual_scene",
        "</COLLADA>",
    ] {
        assert!(text.contains(needle), "DAE: missing {needle}");
    }
}

#[test]
fn x3d_export_contains_geometry() {
    let file = TempFile::new("box", "x3d");
    let source = sample_mesh();
    export_x3d(std::slice::from_ref(&source), file.path()).unwrap();
    let text = std::fs::read_to_string(file.path()).unwrap();
    assert!(text.starts_with("<?xml"));
    for needle in [
        "<X3D",
        "<Scene>",
        "<IndexedFaceSet",
        "<Coordinate point=",
        "<Normal vector=",
        "</X3D>",
    ] {
        assert!(text.contains(needle), "X3D: missing {needle}");
    }
    // 12 triangles, each closed with -1 in the coordIndex list.
    let coord_index = text
        .split("coordIndex=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("X3D: missing coordIndex");
    assert_eq!(
        coord_index
            .split_whitespace()
            .filter(|token| *token == "-1")
            .count(),
        12
    );
}
