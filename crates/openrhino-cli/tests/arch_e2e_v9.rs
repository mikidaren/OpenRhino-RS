//! End-to-end architectural suite (Q-3A, CI-safe Q-5A): every
//! built-in preset evaluates to finite geometry (always available,
//! including on GitHub Actions where the gitignored
//! `examples/**/*.blueprint.json` files do not exist), the richest
//! preset's meshes survive every CAD export format, local flagship
//! example Blueprints are additionally evaluated only when present
//! on disk, and the Rhino 7/8/9 flagship kernels (ShrinkWrap,
//! QuadRemesh, clipping drawings, global edge continuity, Elmo
//! rebuild, SubD Radiate / MultiPipe) run for real.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use openrhino_blueprint::{evaluate_graph, preset_blueprints, BlueprintGraph, EvaluationResult};
use openrhino_geom::io::{
    export_3dm, export_dxf, export_glb, export_gltf, export_pdf_2d, export_ply, export_svg_2d,
};
use openrhino_geom::{
    export_clipping_drawing_svg, export_make2d_dxf, export_make2d_svg, extract_clipping_drawing,
    make_2d_projection, make_box, shrink_wrap_meshes, ClippingSectionPlane, HatchPattern,
    Make2DView, Plane, TriMesh, Vec3,
};
use openrhino_nurbs::{elmo_rebuild_curve, global_edge_continuity, BrepSolid, NurbsCurve};
use openrhino_subd::{quad_remesh_trimesh, subd_multipipe, subd_radiate, SubDMesh};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_path(stem: &str, extension: &str) -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "openrhino_arch_e2e_{}_{}_{}.{}",
        std::process::id(),
        stem,
        n,
        extension
    ))
}

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

/// Load a flagship blueprint from `examples/` and evaluate its graph.
fn load_and_evaluate(relative: &str) -> EvaluationResult {
    let path = examples_dir().join(relative);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let graph: BlueprintGraph = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()));
    evaluate_graph(&graph)
}

fn assert_meshes_finite(meshes: &[TriMesh], context: &str) {
    assert!(!meshes.is_empty(), "{context}: expected at least one mesh");
    let triangles: usize = meshes.iter().map(|m| m.triangle_count()).sum();
    assert!(triangles > 0, "{context}: expected non-zero triangles");
    for mesh in meshes {
        for vertex in &mesh.positions {
            assert!(
                vertex.iter().all(|v| v.is_finite()),
                "{context}: non-finite vertex {vertex:?} in mesh {:?}",
                mesh.name
            );
        }
    }
}

fn total_triangles(meshes: &[TriMesh]) -> usize {
    meshes.iter().map(|m| m.triangle_count()).sum()
}

/// Evaluate every built-in preset and return the richest result
/// (most triangles). Built-in presets are compiled in, so this is
/// always available even on CI without the local example files.
fn richest_preset_result() -> EvaluationResult {
    let presets = preset_blueprints();
    assert!(
        !presets.is_empty(),
        "expected at least one built-in preset blueprint"
    );
    let mut best: Option<EvaluationResult> = None;
    let mut best_triangles = 0usize;
    for graph in &presets {
        let result = evaluate_graph(graph);
        let triangles = total_triangles(&result.meshes);
        if best.is_none() || triangles > best_triangles {
            best_triangles = triangles;
            best = Some(result);
        }
    }
    best.expect("at least one built-in preset was evaluated")
}

fn assert_file_text(path: &Path, context: &str) -> String {
    String::from_utf8_lossy(&assert_file_nonempty(path, context)).into_owned()
}

fn assert_file_nonempty(path: &Path, context: &str) -> Vec<u8> {
    let bytes = std::fs::read(path)
        .unwrap_or_else(|e| panic!("{context}: failed to read {}: {e}", path.display()));
    assert!(!bytes.is_empty(), "{context}: {} is empty", path.display());
    bytes
}

#[test]
fn e2e_all_builtin_presets_and_optional_examples() {
    // Always (including on CI): every built-in preset must evaluate
    // to non-empty, finite geometry.
    let presets = preset_blueprints();
    assert!(
        !presets.is_empty(),
        "expected at least one built-in preset blueprint"
    );
    for graph in &presets {
        let result = evaluate_graph(graph);
        assert!(
            !result.meshes.is_empty(),
            "preset {}: evaluated blueprint produced no meshes",
            graph.name
        );
        assert!(
            total_triangles(&result.meshes) > 0,
            "preset {}: expected non-zero triangles",
            graph.name
        );
        assert_meshes_finite(&result.meshes, &graph.name);
    }

    // Locally only: the gitignored flagship example files may not
    // exist (e.g. on GitHub Actions), so never panic when absent.
    let blueprints = [
        "eiffel-tower/eiffel_v2_tall.blueprint.json",
        "harbin-opera/harbin_r4.blueprint.json",
        "hazza-stadium/hazza.blueprint.json",
        "som-28and7/som.blueprint.json",
        "unite-habitation/unite.blueprint.json",
    ];
    for relative in blueprints {
        let path = examples_dir().join(relative);
        if path.exists() {
            let result = load_and_evaluate(relative);
            assert!(
                !result.meshes.is_empty(),
                "{relative}: evaluated blueprint produced no meshes"
            );
            assert!(
                total_triangles(&result.meshes) > 0,
                "{relative}: expected non-zero triangles"
            );
            assert_meshes_finite(&result.meshes, relative);
        }
    }
}

#[test]
fn e2e_multi_format_cad_export_roundtrip() {
    // Richest built-in preset: always available, even on CI.
    let result = richest_preset_result();
    assert!(
        !result.meshes.is_empty(),
        "richest preset: expected at least one mesh"
    );
    assert_meshes_finite(&result.meshes, "richest built-in preset");
    let meshes = &result.meshes;
    let curves = &result.curves;
    let mut temp_files: Vec<PathBuf> = Vec::new();

    // DXF (ASCII group-code file starting with section 0).
    let dxf = temp_path("preset", "dxf");
    export_dxf(meshes, curves, &dxf).expect("DXF export failed");
    let dxf_text = assert_file_text(&dxf, "DXF");
    assert!(
        dxf_text.starts_with('0') && dxf_text.contains("SECTION"),
        "DXF: missing 0/SECTION markers"
    );
    temp_files.push(dxf);

    // glTF (JSON text).
    let gltf = temp_path("preset", "gltf");
    export_gltf(meshes, &gltf).expect("glTF export failed");
    let gltf_text = assert_file_text(&gltf, "glTF");
    assert!(
        gltf_text.trim_start().starts_with('{'),
        "glTF: output does not start with '{{'"
    );
    temp_files.push(gltf);

    // GLB (binary glTF container).
    let glb = temp_path("preset", "glb");
    export_glb(meshes, &glb).expect("GLB export failed");
    let glb_bytes = assert_file_nonempty(&glb, "GLB");
    assert!(
        glb_bytes.len() >= 4 && &glb_bytes[0..4] == b"glTF",
        "GLB: bad magic"
    );
    temp_files.push(glb);

    // PLY (ASCII header).
    let ply = temp_path("preset", "ply");
    export_ply(meshes, &ply).expect("PLY export failed");
    let ply_text = assert_file_text(&ply, "PLY");
    assert!(ply_text.starts_with("ply"), "PLY: missing ply header");
    temp_files.push(ply);

    // SVG 2D drafting projection.
    let svg = temp_path("preset", "svg");
    export_svg_2d(meshes, curves, Make2DView::Top, false, &svg).expect("SVG export failed");
    let svg_text = assert_file_text(&svg, "SVG");
    assert!(svg_text.contains("<svg"), "SVG: missing <svg element");
    temp_files.push(svg);

    // PDF 2D drafting projection.
    let pdf = temp_path("preset", "pdf");
    export_pdf_2d(meshes, curves, Make2DView::Top, false, &pdf).expect("PDF export failed");
    let pdf_bytes = assert_file_nonempty(&pdf, "PDF");
    assert!(
        pdf_bytes.starts_with(b"%PDF-1.4"),
        "PDF: missing %PDF-1.4 header"
    );
    temp_files.push(pdf);

    // Rhino 3DM.
    let three_dm = temp_path("preset", "3dm");
    export_3dm(meshes, curves, &three_dm).expect("3DM export failed");
    let three_dm_bytes = assert_file_nonempty(&three_dm, "3DM");
    assert!(
        three_dm_bytes.starts_with(b"3D Geometry File Format"),
        "3DM: missing 3D Geometry File Format header"
    );
    temp_files.push(three_dm);

    // Make2D projection -> SVG / DXF strings written to files.
    let drawing = make_2d_projection(meshes, curves, Make2DView::Top, false);
    assert!(
        !drawing.segments.is_empty(),
        "Make2D: projection produced no segments"
    );

    let make2d_svg = temp_path("preset_make2d", "svg");
    std::fs::write(&make2d_svg, export_make2d_svg(&drawing, 297.0, 210.0))
        .expect("failed to write Make2D SVG");
    let make2d_svg_text = assert_file_text(&make2d_svg, "Make2D SVG");
    assert!(
        make2d_svg_text.contains("<svg"),
        "Make2D SVG: missing <svg element"
    );
    temp_files.push(make2d_svg);

    let make2d_dxf = temp_path("preset_make2d", "dxf");
    std::fs::write(&make2d_dxf, export_make2d_dxf(&drawing))
        .expect("failed to write Make2D DXF");
    let make2d_dxf_text = assert_file_text(&make2d_dxf, "Make2D DXF");
    assert!(
        make2d_dxf_text.starts_with('0') && make2d_dxf_text.contains("SECTION"),
        "Make2D DXF: missing 0/SECTION markers"
    );
    temp_files.push(make2d_dxf);

    // Locally only: when the Harbin Opera example is present, lock
    // in that the 2D spatial grid Make2D runs on a real large
    // building. Absent on CI (gitignored), so never panic.
    let harbin_path = examples_dir().join("harbin-opera/harbin_r4.blueprint.json");
    if harbin_path.exists() {
        let harbin = load_and_evaluate("harbin-opera/harbin_r4.blueprint.json");
        assert_meshes_finite(&harbin.meshes, "harbin-opera");
        let harbin_drawing =
            make_2d_projection(&harbin.meshes, &harbin.curves, Make2DView::Top, true);
        assert!(
            !harbin_drawing.segments.is_empty(),
            "Harbin Make2D: projection produced no segments"
        );
        assert!(
            harbin_drawing.segments.iter().any(|s| !s.hidden),
            "Harbin Make2D: expected visible segments"
        );
        for segment in &harbin_drawing.segments {
            assert!(segment.start.iter().all(|v| v.is_finite()));
            assert!(segment.end.iter().all(|v| v.is_finite()));
        }
    }

    for path in &temp_files {
        let _ = std::fs::remove_file(path);
    }
}

#[test]
fn e2e_rhino7_8_9_flagship_kernels() {
    // Rhino 8 ShrinkWrap: watertight wrap of a box.
    let wrapped = shrink_wrap_meshes(
        &[make_box(2.0, 2.0, 2.0, Vec3::zero())],
        0.5,
        0.0,
        2,
    )
    .expect("shrink_wrap_meshes failed");
    assert_meshes_finite(std::slice::from_ref(&wrapped), "ShrinkWrap");

    // Rhino 7 QuadRemesh: quad-dominant cage from a triangle box.
    let cage = quad_remesh_trimesh(&make_box(4.0, 4.0, 4.0, Vec3::zero()), 6, 2)
        .expect("quad_remesh_trimesh failed");
    cage.validate().expect("quad remesh cage is invalid");
    assert!(cage.face_count() > 0, "QuadRemesh: cage has no faces");
    assert_meshes_finite(
        std::slice::from_ref(&cage.to_box_trimesh()),
        "QuadRemesh",
    );

    // Rhino 8 clipping drawing: section plane through a box centre.
    let section = ClippingSectionPlane {
        id: "arch-e2e-section".to_string(),
        name: "Arch E2E Section".to_string(),
        plane: Plane {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        },
        depth: 10.0,
        hatch_pattern: HatchPattern::Ansi31,
        show_fill: true,
    };
    let drawing = extract_clipping_drawing(
        &[make_box(4.0, 4.0, 4.0, Vec3::zero())],
        &section,
    );
    assert!(
        !drawing.cut_curves.is_empty(),
        "Clipping: expected cut curves through the box"
    );
    for curve in &drawing.cut_curves {
        for point in &curve.points {
            assert!(
                point.x.is_finite() && point.y.is_finite() && point.z.is_finite(),
                "Clipping: non-finite cut point {point:?}"
            );
        }
    }
    let clipping_svg = export_clipping_drawing_svg(&drawing, 297.0, 210.0);
    assert!(
        clipping_svg.contains("<svg"),
        "Clipping SVG: missing <svg element"
    );

    // Rhino 9 global edge continuity over a B-Rep box.
    let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
    let report = global_edge_continuity(&[solid], 1e-3, 1.0, 4);
    assert!(
        report.worst_g0_gap.is_finite()
            && report.worst_g1_angle_deg.is_finite()
            && report.worst_g2_delta.is_finite(),
        "GlobalEdgeContinuity: non-finite metric (g0={}, g1={}, g2={})",
        report.worst_g0_gap,
        report.worst_g1_angle_deg,
        report.worst_g2_delta
    );

    // Rhino 9 Elmo: rebuild a curved NURBS curve to 8 control points.
    let curve = NurbsCurve::from_control_points(
        &[
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(2.0, 1.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
        ],
        3,
        false,
    )
    .expect("failed to build Elmo input curve");
    let rebuilt = elmo_rebuild_curve(&curve, 8, 3, 0.01).expect("elmo_rebuild_curve failed");
    assert_eq!(
        rebuilt.control_points.len(),
        8,
        "Elmo: expected 8 control points after rebuild"
    );
    let (lo, hi) = rebuilt.domain();
    for end in [lo, hi] {
        let point = rebuilt.evaluate(end);
        assert!(
            point.x.is_finite() && point.y.is_finite() && point.z.is_finite(),
            "Elmo: non-finite rebuilt endpoint {point:?}"
        );
    }

    // Rhino 9 SubD Radiate: four rotated copies of a cage.
    let cage_mesh = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
    let radiated = subd_radiate(
        &cage_mesh,
        Vec3::zero(),
        Vec3::unit_z(),
        4,
        2.0 * std::f64::consts::PI,
    )
    .expect("subd_radiate failed");
    radiated.validate().expect("radiated SubD is invalid");
    assert_eq!(
        radiated.face_count(),
        cage_mesh.face_count() * 4,
        "Radiate: expected four copies of the cage faces"
    );

    // Rhino 9 SubD MultiPipe: T-junction skeleton pipes.
    let piped = subd_multipipe(
        &[
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(4.0, 0.0, 0.0),
            ],
            vec![Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 0.0)],
        ],
        0.1,
        6,
    )
    .expect("subd_multipipe failed");
    piped.validate().expect("multipipe SubD is invalid");
    assert!(piped.face_count() > 0, "MultiPipe: cage has no faces");
    assert_meshes_finite(
        std::slice::from_ref(&piped.to_box_trimesh()),
        "MultiPipe",
    );
}
