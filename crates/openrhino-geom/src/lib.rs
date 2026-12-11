//! OpenRhino geometry kernel: math types, curves, triangle meshes,
//! solid constructors and STEP/IGES/OBJ/STL interchange.
//!
//! Coordinates use the right-handed Z-up CAD convention (Rhino/FreeCAD).

pub mod acoustics_v9;
pub mod adaptive_facade_v9;
pub mod arch;
pub mod arch_engineering_v9;
pub mod boolean;
pub mod building_code_v9;
pub mod crowd_pedsim_v9;
pub mod curve;
pub mod drafting_r6;
pub mod fabrication_v9;
pub mod form_finding_v9;
pub mod gap_fill_r6_8;
pub mod io;
pub mod math;
pub mod mesh;
pub mod mesh_ops_r6;
pub mod microclimate_v9;
pub mod parametric_arch_v9;
pub mod rhino8_ops;
pub mod solid;
pub mod solar_and_data_v9;
pub mod space_syntax_v9;
pub mod solid_edit_r6;
pub mod structural_v9;
pub mod subobject;
pub mod sweep;
pub mod transform_r6;
pub mod una_urban_v9;
pub mod urban_15min_v9;

pub use acoustics_v9::*;
pub use adaptive_facade_v9::*;
pub use arch::*;
pub use arch_engineering_v9::*;
pub use boolean::*;
pub use building_code_v9::*;
pub use crowd_pedsim_v9::*;
pub use curve::*;
pub use drafting_r6::*;
pub use fabrication_v9::*;
pub use form_finding_v9::*;
pub use gap_fill_r6_8::*;
pub use io::*;
pub use math::*;
pub use mesh::*;
pub use mesh_ops_r6::*;
pub use microclimate_v9::{
    compute_solar_radiation_grid, compute_utci_comfort, compute_wind_canyon,
    generate_solar_courtyard, generate_wind_streamlines, tregenza_sky_dome, SolarCourtyardResult,
    SolarGridReport, TregenzaSkyDomeReport, TregenzaSkyPatch, UtciComfortReport, WindCanyonReport,
};
pub use parametric_arch_v9::*;
pub use rhino8_ops::*;
pub use solar_and_data_v9::*;
pub use solid::*;
pub use space_syntax_v9::*;
pub use solid_edit_r6::*;
pub use structural_v9::*;
pub use subobject::*;
pub use sweep::*;
pub use transform_r6::*;
pub use una_urban_v9::*;
pub use urban_15min_v9::*;

// Heatmap / Pareto / .3dm group surface (also covered by the globs
// above, spelled out so the crate-root API stays discoverable).
pub use io::{export_3dm_with_metadata, import_3dm_with_metadata, ThreeDmGroup, ThreeDmMetadata};
pub use mesh::{colormap_space_syntax, colormap_turbo, colormap_viridis, HeatmapMetadata};
pub use una_urban_v9::{
    optimize_commercial_cluster_pareto, CommercialParetoReport, ParetoCandidate,
};

#[derive(Debug, thiserror::Error)]
pub enum GeomError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("parse error: {0}")]
    Parse(String),
    #[error("invalid geometry: {0}")]
    InvalidGeometry(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "expected {a} ~= {b}");
    }

    fn vec_approx(actual: Vec3, expected: Vec3) {
        approx(actual.x, expected.x);
        approx(actual.y, expected.y);
        approx(actual.z, expected.z);
    }

    fn normal_lengths_are_unit(mesh: &TriMesh) {
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }
    }

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    fn temp_path(extension: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_geom_test_{}_{}.{}",
            std::process::id(),
            n,
            extension
        ))
    }

    #[test]
    fn vec3_operations() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(4.0, -5.0, 6.0);
        vec_approx(a.add(b), Vec3::new(5.0, -3.0, 9.0));
        vec_approx(a.sub(b), Vec3::new(-3.0, 7.0, -3.0));
        vec_approx(a.scale(2.0), Vec3::new(2.0, 4.0, 6.0));
        approx(a.dot(b), 12.0);
        vec_approx(Vec3::unit_x().cross(Vec3::unit_y()), Vec3::unit_z());
        approx(Vec3::new(3.0, 4.0, 0.0).length(), 5.0);
        vec_approx(Vec3::new(0.0, 3.0, 0.0).normalize(), Vec3::unit_y());
        vec_approx(Vec3::zero().normalize(), Vec3::zero());
        vec_approx(a.lerp(b, 0.5), Vec3::new(2.5, -1.5, 4.5));
        approx(Vec3::zero().distance(Vec3::new(0.0, 0.0, 2.0)), 2.0);
        assert_eq!(Vec3::default(), Vec3::zero());
    }

    #[test]
    fn vec3_rotations_and_conversion() {
        vec_approx(
            Vec3::unit_x().rotate_z(std::f64::consts::FRAC_PI_2),
            Vec3::unit_y(),
        );
        vec_approx(
            Vec3::new(1.0, 0.0, 5.0).rotate_z_deg(180.0),
            Vec3::new(-1.0, 0.0, 5.0),
        );
        vec_approx(
            Vec3::unit_x().rotate_axis(Vec3::unit_z(), std::f64::consts::FRAC_PI_2),
            Vec3::unit_y(),
        );
        vec_approx(
            Vec3::unit_y().rotate_axis(Vec3::unit_x(), std::f64::consts::FRAC_PI_2),
            Vec3::unit_z(),
        );
        vec_approx(
            Vec3::new(1.0, 2.0, 3.0).rotate_axis(Vec3::zero(), 1.0),
            Vec3::new(1.0, 2.0, 3.0),
        );
        let v = Vec3::new(1.5, -2.5, 3.25);
        assert_eq!(v.to_f32(), [1.5, -2.5, 3.25]);
        vec_approx(Vec3::from_f32([1.5, -2.5, 3.25]), v);
    }

    #[test]
    fn plane_frames() {
        vec_approx(Plane::xy().point_at(2.0, 3.0), Vec3::new(2.0, 3.0, 0.0));
        vec_approx(Plane::xz().point_at(2.0, 3.0), Vec3::new(2.0, 0.0, 3.0));
        vec_approx(Plane::yz().point_at(2.0, 3.0), Vec3::new(0.0, 2.0, 3.0));

        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 10.0), Vec3::unit_z());
        approx(plane.point_at(1.0, 2.0).z, 10.0);
        approx(plane.x_axis.dot(plane.y_axis), 0.0);
        approx(plane.x_axis.dot(plane.normal), 0.0);
        approx(plane.y_axis.dot(plane.normal), 0.0);
        vec_approx(plane.x_axis.cross(plane.y_axis), plane.normal);

        let fallback = Plane::from_origin_normal(Vec3::zero(), Vec3::zero());
        vec_approx(fallback.normal, Vec3::unit_z());
    }

    #[test]
    fn bounding_box_behaviour() {
        let mut bbox = BoundingBox::empty();
        assert!(!bbox.is_valid());
        vec_approx(bbox.center(), Vec3::zero());
        vec_approx(bbox.size(), Vec3::zero());

        bbox.expand(Vec3::new(-1.0, 2.0, 0.0));
        bbox.expand(Vec3::new(3.0, -2.0, 5.0));
        assert!(bbox.is_valid());
        vec_approx(bbox.min, Vec3::new(-1.0, -2.0, 0.0));
        vec_approx(bbox.max, Vec3::new(3.0, 2.0, 5.0));
        vec_approx(bbox.center(), Vec3::new(1.0, 0.0, 2.5));
        vec_approx(bbox.size(), Vec3::new(4.0, 4.0, 5.0));

        let mut other = BoundingBox::empty();
        other.expand(Vec3::new(10.0, 0.0, -4.0));
        bbox.merge(&other);
        vec_approx(bbox.max, Vec3::new(10.0, 2.0, 5.0));
        vec_approx(bbox.min, Vec3::new(-1.0, -2.0, -4.0));
    }

    #[test]
    fn error_enum_conversions() {
        let parse = GeomError::Parse("bad token".to_string());
        assert!(parse.to_string().contains("bad token"));
        let invalid = GeomError::InvalidGeometry("degenerate".to_string());
        assert!(invalid.to_string().contains("degenerate"));
        let io: GeomError = std::io::Error::new(std::io::ErrorKind::InvalidData, "nope").into();
        assert!(matches!(io, GeomError::Io(_)));
    }

    #[test]
    fn line_curve_length_and_sample() {
        let curve = Curve::line(Vec3::zero(), Vec3::new(3.0, 4.0, 0.0));
        assert_eq!(curve.kind, CurveKind::Line);
        assert!(!curve.closed);
        approx(curve.length(), 5.0);
        let samples = curve.sample(3);
        assert_eq!(samples.len(), 3);
        vec_approx(samples[1], Vec3::new(1.5, 2.0, 0.0));
        assert!(curve.sample(0).is_empty());
        assert_eq!(curve.sample(1), vec![Vec3::zero()]);
        vec_approx(curve.centroid(), Vec3::new(1.5, 2.0, 0.0));
    }

    #[test]
    fn circle_and_polygon_curves() {
        let circle = Curve::circle(Plane::xy(), 2.0, 8);
        assert!(circle.closed);
        assert_eq!(circle.points.len(), 8);
        let expected = 32.0 * (std::f64::consts::PI / 8.0).sin();
        approx(circle.length(), expected);
        let bbox = circle.bounding_box();
        vec_approx(bbox.min, Vec3::new(-2.0, -2.0, 0.0));
        vec_approx(bbox.max, Vec3::new(2.0, 2.0, 0.0));
        vec_approx(circle.centroid(), Vec3::zero());

        let quadrants = circle.sample(4);
        vec_approx(quadrants[0], Vec3::new(2.0, 0.0, 0.0));
        vec_approx(quadrants[1], Vec3::new(0.0, 2.0, 0.0));
        vec_approx(quadrants[2], Vec3::new(-2.0, 0.0, 0.0));
        vec_approx(quadrants[3], Vec3::new(0.0, -2.0, 0.0));

        let polygon = Curve::polygon(Plane::xy(), 1.0, 6);
        assert_eq!(polygon.kind, CurveKind::Polygon);
        assert_eq!(polygon.points.len(), 6);
        vec_approx(polygon.points[0], Vec3::unit_x());
    }

    #[test]
    fn rectangle_arc_and_helix_curves() {
        let rect = Curve::rectangle(Plane::xy(), 4.0, 2.0);
        assert_eq!(rect.kind, CurveKind::Rectangle);
        assert_eq!(rect.points.len(), 4);
        approx(rect.length(), 12.0);
        vec_approx(rect.bounding_box().max, Vec3::new(2.0, 1.0, 0.0));

        let arc = Curve::arc(Plane::xy(), 3.0, 0.0, 180.0, 2);
        assert_eq!(arc.kind, CurveKind::Arc);
        assert_eq!(arc.points.len(), 3);
        vec_approx(arc.points[0], Vec3::new(3.0, 0.0, 0.0));
        vec_approx(arc.points[1], Vec3::new(0.0, 3.0, 0.0));
        vec_approx(arc.points[2], Vec3::new(-3.0, 0.0, 0.0));

        let helix = Curve::helix(Vec3::new(1.0, 2.0, 3.0), 2.0, 10.0, 2.0, 8);
        assert_eq!(helix.kind, CurveKind::Helix);
        assert_eq!(helix.points.len(), 9);
        vec_approx(helix.points[0], Vec3::new(3.0, 2.0, 3.0));
        approx(helix.points[8].z, 13.0);
        approx(helix.points[8].x, 3.0);
        assert!(helix.length() > 10.0);
    }

    #[test]
    fn nurbs_clamped_cubic_is_exact() {
        // A clamped cubic with 4 control points is a Bezier curve:
        // midpoint weights are 1/8, 3/8, 3/8, 1/8.
        let control = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
        ];
        let curve = Curve::nurbs_cubic(&control, 3, false);
        assert_eq!(curve.kind, CurveKind::Nurbs);
        assert!(!curve.closed);
        vec_approx(curve.points[0], control[0]);
        vec_approx(curve.points[1], Vec3::new(0.5, 0.75, 0.0));
        vec_approx(curve.points[2], control[3]);
    }

    #[test]
    fn nurbs_more_control_points_and_closed() {
        let mut control: Vec<Vec3> = (0..5)
            .map(|i| Vec3::new(i as f64, (i * i) as f64, 0.0))
            .collect();
        let open = Curve::nurbs_cubic(&control, 21, false);
        assert_eq!(open.points.len(), 21);
        vec_approx(open.points[0], control[0]);
        vec_approx(open.points[20], control[4]);
        assert!(open.length() > 0.0);

        control.push(Vec3::new(0.0, 0.0, 0.0));
        let closed = Curve::nurbs_cubic(&control[..4], 16, true);
        assert!(closed.closed);
        assert_eq!(closed.points.len(), 16);
        assert!(closed.length() > 0.0);
        assert!(closed.bounding_box().is_valid());
    }

    #[test]
    fn curve_transforms() {
        let circle = Curve::circle(Plane::xy(), 2.0, 16);
        let moved = circle.translate(Vec3::new(10.0, 0.0, 0.0));
        vec_approx(moved.centroid(), Vec3::new(10.0, 0.0, 0.0));

        let rotated = circle.rotate_z_deg(90.0, Vec3::new(10.0, 0.0, 0.0));
        vec_approx(rotated.centroid(), Vec3::new(10.0, -10.0, 0.0));

        let scaled = Curve::line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0))
            .scale(Vec3::new(3.0, 1.0, 1.0), Vec3::zero());
        vec_approx(scaled.points[1], Vec3::new(6.0, 0.0, 0.0));
        assert_eq!(scaled.kind, CurveKind::Line);
    }

    #[test]
    fn mesh_builders_and_normals() {
        let mesh = TriMesh::new("Base")
            .with_name("Named")
            .with_color([10, 20, 30])
            .with_layer("Steel");
        assert_eq!(mesh.name, "Named");
        assert_eq!(mesh.color, [10, 20, 30]);
        assert_eq!(mesh.layer, "Steel");
        assert!(!mesh.id.is_empty());

        let mut mesh = TriMesh::new("soup");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        mesh.add_quad(
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
        );
        mesh.add_edge(Vec3::zero(), Vec3::unit_x());
        assert_eq!(mesh.triangle_count(), 3);
        assert_eq!(mesh.vertex_count(), 7);
        assert_eq!(mesh.indices.len(), 9);
        assert_eq!(mesh.edges.len(), 2);
        mesh.compute_flat_normals();
        normal_lengths_are_unit(&mesh);
        vec_approx(Vec3::from_f32(mesh.normals[0]), Vec3::unit_z());

        let mut shared = TriMesh::new("shared");
        let a = shared.add_vertex(Vec3::zero());
        let b = shared.add_vertex(Vec3::unit_x());
        let c = shared.add_vertex(Vec3::unit_y());
        let d = shared.add_vertex(Vec3::new(0.0, 0.0, 1.0));
        shared.add_triangle_indices(a, b, c);
        shared.add_triangle_indices(a, c, d);
        shared.compute_smooth_normals();
        normal_lengths_are_unit(&shared);
    }

    #[test]
    fn mesh_transforms_and_merge() {
        let mut mesh = TriMesh::new("tri");
        mesh.add_triangle(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        );
        mesh.add_edge(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        mesh.compute_flat_normals();

        let mut moved = mesh.clone();
        moved.translate(Vec3::new(10.0, 0.0, 0.0));
        vec_approx(
            Vec3::from_f32(moved.positions[0]),
            Vec3::new(11.0, 0.0, 0.0),
        );

        let mut rotated = mesh.clone();
        rotated.rotate_z_deg(90.0, Vec3::zero());
        vec_approx(Vec3::from_f32(rotated.positions[0]), Vec3::unit_y());

        let mut scaled = mesh.clone();
        scaled.scale(Vec3::new(2.0, 3.0, 4.0), Vec3::zero());
        vec_approx(
            Vec3::from_f32(scaled.positions[0]),
            Vec3::new(2.0, 0.0, 0.0),
        );
        vec_approx(Vec3::from_f32(scaled.edges[0]), Vec3::new(2.0, 0.0, 0.0));

        let mut merged = mesh.clone();
        merged.merge(&mesh);
        assert_eq!(merged.vertex_count(), 6);
        assert_eq!(merged.triangle_count(), 2);
        assert_eq!(*merged.indices.iter().max().unwrap(), 5);
        let bbox = merged.bounding_box();
        vec_approx(bbox.min, Vec3::zero());
        vec_approx(bbox.max, Vec3::unit_x() + Vec3::unit_y() + Vec3::unit_z());
    }

    #[test]
    fn box_solid() {
        let mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.vertex_count(), 24);
        assert_eq!(mesh.edges.len(), 24); // 12 edges, 2 points each
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -1.5, -2.0));
        vec_approx(bbox.max, Vec3::new(1.0, 1.5, 2.0));
        approx(mesh_volume(&mesh), 24.0);
        normal_lengths_are_unit(&mesh);
    }

    #[test]
    fn cylinder_solid() {
        let mesh = make_cylinder(2.0, 3.0, 16, Vec3::new(10.0, 0.0, 5.0));
        assert_eq!(mesh.triangle_count(), 64);
        assert!(!mesh.edges.is_empty());
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(8.0, -2.0, 5.0));
        vec_approx(bbox.max, Vec3::new(12.0, 2.0, 8.0));
        let volume = mesh_volume(&mesh);
        assert!(volume > 35.0 && volume < 37.7, "volume {volume}");
        normal_lengths_are_unit(&mesh);
    }

    #[test]
    fn sphere_solid() {
        let mesh = make_sphere(2.0, 16, 8, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(mesh.triangle_count(), 2 * 16 * 7);
        assert!(!mesh.edges.is_empty());
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, 0.0, 1.0));
        vec_approx(bbox.max, Vec3::new(3.0, 4.0, 5.0));
        let volume = mesh_volume(&mesh);
        assert!(volume > 30.0 && volume < 33.6, "volume {volume}");
        normal_lengths_are_unit(&mesh);
    }

    #[test]
    fn cone_solid() {
        let mesh = make_cone(2.0, 3.0, 16, Vec3::new(10.0, 0.0, 5.0));
        assert_eq!(mesh.name, "Cone");
        // 16 conical side triangles + 16 bottom-cap triangles.
        assert_eq!(mesh.triangle_count(), 32);
        // Side ring + cap rim (duplicated for the sharp cap edge),
        // apex and bottom center.
        assert_eq!(mesh.vertex_count(), 34);
        // 16 base-rim edges + 4 silhouette edges, 2 points each.
        assert_eq!(mesh.edges.len(), 40);
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(8.0, -2.0, 5.0));
        vec_approx(bbox.max, Vec3::new(12.0, 2.0, 8.0));
        // Regular 16-gon pyramid: (1/3) * base_area * height ~= 12.24,
        // just under the analytic cone volume (1/3) * pi * r^2 * h.
        let volume = mesh_volume(&mesh);
        assert!(volume > 12.0 && volume < 12.6, "volume {volume}");
        let (abs_volume, area) = mesh_volume_and_area(&mesh);
        assert!((abs_volume - volume.abs()).abs() < 1e-6);
        assert!(area > 0.0);
        // Apex sits on the axis at base_center.z + height.
        assert!(
            mesh.positions
                .iter()
                .any(|p| Vec3::from_f32(*p) == Vec3::new(10.0, 0.0, 8.0)),
            "apex vertex missing"
        );
        normal_lengths_are_unit(&mesh);

        // Segment counts below 3 clamp to a triangular cone.
        let clamped = make_cone(1.0, 1.0, 0, Vec3::zero());
        assert_eq!(clamped.triangle_count(), 6);
        normal_lengths_are_unit(&clamped);
    }

    #[test]
    fn torus_solid() {
        let mesh = make_torus(2.0, 0.5, 12, 8, Vec3::new(10.0, 0.0, 5.0));
        assert_eq!(mesh.name, "Torus");
        assert_eq!(mesh.triangle_count(), 2 * 12 * 8);
        assert_eq!(mesh.vertex_count(), 12 * 8);
        // Minor rings: 12 rings x 8 segments; major rings: 8 rings x
        // 12 segments; 2 points per edge.
        assert_eq!(mesh.edges.len(), 2 * (12 * 8 + 8 * 12));
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(7.5, -2.5, 4.5));
        vec_approx(bbox.max, Vec3::new(12.5, 2.5, 5.5));
        // Analytic volume 2 * pi^2 * R * r^2 ~= 9.87; the faceted mesh
        // sits slightly below it.
        let (volume, area) = mesh_volume_and_area(&mesh);
        assert!(volume > 8.0 && volume < 9.9, "volume {volume}");
        assert!(area > 0.0);
        // Every vertex lies on the tube: its distance from the Z axis
        // through the center stays within [R - r, R + r].
        for p in &mesh.positions {
            let v = Vec3::from_f32(*p);
            let radial = ((v.x - 10.0).powi(2) + v.y.powi(2)).sqrt();
            assert!(
                radial >= 1.5 - 1e-5 && radial <= 2.5 + 1e-5,
                "radial distance {radial}"
            );
        }
        normal_lengths_are_unit(&mesh);

        let clamped = make_torus(1.0, 0.25, 0, 0, Vec3::zero());
        assert_eq!(clamped.triangle_count(), 2 * 3 * 3);
        normal_lengths_are_unit(&clamped);
    }

    #[test]
    fn plane_surface() {
        let mesh = make_plane_surface(4.0, 2.0, Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(mesh.name, "Plane");
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.vertex_count(), 4);
        assert_eq!(mesh.edges.len(), 8); // 4 border edges, 2 points each
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(8.0, 19.0, 30.0));
        vec_approx(bbox.max, Vec3::new(12.0, 21.0, 30.0));
        for n in &mesh.normals {
            vec_approx(Vec3::from_f32(*n), Vec3::unit_z());
        }
        // Open planar patch: only the area is meaningful here (the
        // signed volume of an open surface depends on the origin).
        let (_, area) = mesh_volume_and_area(&mesh);
        approx(area, 8.0);
        normal_lengths_are_unit(&mesh);
    }

    #[test]
    fn mirror_mesh_reflection() {
        let source = make_box(2.0, 2.0, 2.0, Vec3::new(3.0, 0.0, 0.0));
        let mirrored = mirror_mesh(&source, Vec3::zero(), Vec3::unit_x());
        // Source is untouched (mirror takes a shared reference).
        vec_approx(
            Vec3::from_f32(source.positions[0]),
            Vec3::new(2.0, -1.0, -1.0),
        );
        // X negated, Y/Z unchanged; bounding box flips to negative X.
        let bbox = mirrored.bounding_box();
        vec_approx(bbox.min, Vec3::new(-4.0, -1.0, -1.0));
        vec_approx(bbox.max, Vec3::new(-2.0, 1.0, 1.0));
        for (orig, copy) in source.positions.iter().zip(&mirrored.positions) {
            let o = Vec3::from_f32(*orig);
            vec_approx(
                Vec3::from_f32(*copy),
                Vec3::new(-o.x, o.y, o.z),
            );
        }
        for (orig, copy) in source.edges.iter().zip(&mirrored.edges) {
            let o = Vec3::from_f32(*orig);
            vec_approx(
                Vec3::from_f32(*copy),
                Vec3::new(-o.x, o.y, o.z),
            );
        }
        // Winding swapped per triangle: (a, b, c) -> (a, c, b).
        for (orig, copy) in source.indices.chunks_exact(3).zip(mirrored.indices.chunks_exact(3))
        {
            assert_eq!(copy, [orig[0], orig[2], orig[1]]);
        }
        // Volume and area are preserved by mirroring.
        let (src_vol, src_area) = mesh_volume_and_area(&source);
        let (mir_vol, mir_area) = mesh_volume_and_area(&mirrored);
        approx(mir_vol, src_vol);
        approx(mir_area, src_area);
        approx(mir_vol, 8.0);
        approx(mir_area, 24.0);
        normal_lengths_are_unit(&mirrored);

        // Mirroring twice restores positions and winding.
        let restored = mirror_mesh(&mirrored, Vec3::zero(), Vec3::unit_x());
        assert_eq!(restored.positions, source.positions);
        assert_eq!(restored.indices, source.indices);
    }

    #[test]
    fn mirror_mesh_offset_plane_and_zero_normal() {
        // Plane z = 10 with a +Z normal: z reflects about 10.
        let source = make_box(2.0, 4.0, 6.0, Vec3::zero());
        let mirrored = mirror_mesh(&source, Vec3::new(0.0, 0.0, 10.0), Vec3::unit_z());
        let bbox = mirrored.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -2.0, 17.0));
        vec_approx(bbox.max, Vec3::new(1.0, 2.0, 23.0));
        let (volume, _) = mesh_volume_and_area(&mirrored);
        approx(volume, 48.0);
        normal_lengths_are_unit(&mirrored);

        // Zero normal falls back to +Z (the XY plane through the origin).
        let flipped = mirror_mesh(&source, Vec3::zero(), Vec3::zero());
        let bbox = flipped.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -2.0, -3.0));
        vec_approx(bbox.max, Vec3::new(1.0, 2.0, 3.0));
        let (volume, _) = mesh_volume_and_area(&flipped);
        approx(volume, 48.0);

        // Non-unit normals are normalized before reflecting.
        let scaled = mirror_mesh(&source, Vec3::zero(), Vec3::new(5.0, 0.0, 0.0));
        let reference = mirror_mesh(&source, Vec3::zero(), Vec3::unit_x());
        assert_eq!(scaled.positions, reference.positions);
        assert_eq!(scaled.indices, reference.indices);
    }

    #[test]
    fn mesh_volume_and_area_values() {
        let unit_box = make_box(2.0, 3.0, 4.0, Vec3::zero());
        let (volume, area) = mesh_volume_and_area(&unit_box);
        approx(volume, 24.0);
        approx(area, 52.0);

        // Empty mesh.
        let empty = TriMesh::new("Empty");
        assert_eq!(mesh_volume_and_area(&empty), (0.0, 0.0));

        // Single right triangle: area 6, no enclosed volume.
        let mut tri = TriMesh::new("Tri");
        tri.add_triangle(
            Vec3::zero(),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(0.0, 4.0, 0.0),
        );
        tri.compute_flat_normals();
        let (volume, area) = mesh_volume_and_area(&tri);
        approx(volume, 0.0);
        approx(area, 6.0);
    }

    #[test]
    fn extrude_solid() {
        let profile = Curve::rectangle(Plane::xy(), 2.0, 3.0);
        let solid = extrude_curve(&profile, Vec3::new(0.0, 0.0, 4.0), true);
        assert_eq!(solid.triangle_count(), 16);
        approx(mesh_volume(&solid), 24.0);
        vec_approx(solid.bounding_box().max, Vec3::new(1.0, 1.5, 4.0));
        assert!(!solid.edges.is_empty());
        normal_lengths_are_unit(&solid);

        let sheet = extrude_curve(
            &Curve::line(Vec3::zero(), Vec3::new(2.0, 0.0, 0.0)),
            Vec3::new(0.0, 0.0, 3.0),
            false,
        );
        assert_eq!(sheet.triangle_count(), 2);
    }

    #[test]
    fn revolve_solid() {
        let profile = Curve {
            points: vec![
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 3.0),
                Vec3::new(1.0, 0.0, 3.0),
            ],
            closed: true,
            kind: CurveKind::Rectangle,
        };
        let solid = revolve_curve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0, 36);
        assert_eq!(solid.triangle_count(), 4 * 36 * 2);
        let bbox = solid.bounding_box();
        approx(bbox.min.z, 0.0);
        approx(bbox.max.z, 3.0);
        approx(bbox.max.x, 2.0);
        approx(bbox.min.x, -2.0);
        let volume = mesh_volume(&solid);
        assert!(volume > 27.0 && volume < 28.3, "volume {volume}");
        normal_lengths_are_unit(&solid);

        let half = revolve_curve(
            &Curve::line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)),
            Vec3::zero(),
            Vec3::unit_z(),
            180.0,
            8,
        );
        assert_eq!(half.triangle_count(), 16);
        assert!(half.bounding_box().min.y > -1e-6);
        approx(half.bounding_box().max.y, 2.0);
    }

    #[test]
    fn loft_solid() {
        let bottom = Curve::circle(Plane::xy(), 2.0, 16);
        let top = Curve::circle(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, 3.0), Vec3::unit_z()),
            1.0,
            16,
        );
        let solid = loft_curves(&[bottom, top], true);
        assert_eq!(solid.triangle_count(), 64);
        approx(solid.bounding_box().min.z, 0.0);
        approx(solid.bounding_box().max.z, 3.0);
        let volume = mesh_volume(&solid);
        assert!(volume > 20.5 && volume < 22.0, "volume {volume}");
        normal_lengths_are_unit(&solid);
        assert!(!solid.edges.is_empty());
    }

    #[test]
    fn pipe_solid() {
        let straight = pipe_curve(
            &Curve::line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0)),
            0.5,
            8,
            true,
        );
        assert_eq!(straight.triangle_count(), 32);
        let bbox = straight.bounding_box();
        vec_approx(bbox.min, Vec3::new(0.0, -0.5, -0.5));
        vec_approx(bbox.max, Vec3::new(10.0, 0.5, 0.5));
        let volume = mesh_volume(&straight);
        assert!(volume > 6.8 && volume < 7.2, "volume {volume}");
        normal_lengths_are_unit(&straight);

        let bent_curve = Curve {
            points: vec![
                Vec3::zero(),
                Vec3::new(5.0, 0.0, 0.0),
                Vec3::new(5.0, 5.0, 0.0),
            ],
            closed: false,
            kind: CurveKind::Polyline,
        };
        let bent = pipe_curve(&bent_curve, 0.5, 12, true);
        assert_eq!(bent.triangle_count(), 72);
        assert_eq!(bent.normals.len(), bent.positions.len());
        assert!(bent.bounding_box().is_valid());
    }

    #[test]
    fn arrays_merge_and_twist() {
        let unit_box = make_box(2.0, 2.0, 2.0, Vec3::zero());

        let linear = linear_array(&unit_box, 3, Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(linear.triangle_count(), 36);
        approx(linear.bounding_box().max.x, 21.0);
        assert!(linear_array(&unit_box, 0, Vec3::unit_x())
            .positions
            .is_empty());

        let polar = polar_array(&unit_box, 4, Vec3::zero(), 360.0);
        assert_eq!(polar.triangle_count(), 48);
        assert_eq!(polar.vertex_count(), 4 * unit_box.vertex_count());
        assert!(polar_array(&unit_box, 0, Vec3::zero(), 90.0)
            .positions
            .is_empty());

        let merged = merge_meshes(&[unit_box.clone(), unit_box.clone()], "Both");
        assert_eq!(merged.name, "Both");
        assert_eq!(merged.triangle_count(), 24);
        assert!(merge_meshes(&[], "Empty").positions.is_empty());

        // Twist: the top vertex (t = 1) rotates by the full 90 degrees
        // around the bounding-box center axis; the base (t = 0) is fixed.
        let mut ramp = TriMesh::new("ramp");
        ramp.add_triangle(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 10.0),
            Vec3::new(0.0, 1.0, 10.0),
        );
        let twisted = twist_mesh(&ramp, 90.0);
        vec_approx(
            Vec3::from_f32(twisted.positions[0]),
            Vec3::new(1.0, 0.0, 0.0),
        );
        vec_approx(
            Vec3::from_f32(twisted.positions[1]),
            Vec3::new(1.0, 1.0, 10.0),
        );
        assert_eq!(twisted.normals.len(), twisted.positions.len());

        let twisted_box = twist_mesh(&unit_box, 45.0);
        assert_eq!(twisted_box.triangle_count(), 12);
        normal_lengths_are_unit(&twisted_box);
    }

    #[test]
    fn step_ap214_round_trip() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let curves = vec![Curve::circle(Plane::xy(), 2.0, 8)];
        let text = io::to_step_ap214_string(&meshes, &curves);
        assert!(text.starts_with("ISO-10303-21;"));
        assert!(text.contains("HEADER;"));
        assert!(text.contains("AUTOMOTIVE_DESIGN"));
        for needle in [
            "CARTESIAN_POINT",
            "POLY_LOOP",
            "FACE_OUTER_BOUND",
            "ADVANCED_FACE",
            "CLOSED_SHELL",
            "FACETED_BREP",
            "POLYLINE",
            "END-ISO-10303-21;",
        ] {
            assert!(text.contains(needle), "missing {needle}");
        }

        let path = temp_path("step");
        io::export_step_ap214(&meshes, &curves, &path).unwrap();
        let (imported_meshes, imported_curves) = io::import_step_basic(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(imported_meshes.len(), 1);
        assert_eq!(imported_meshes[0].triangle_count(), 12);
        let bbox = imported_meshes[0].bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -1.5, -2.0));
        vec_approx(bbox.max, Vec3::new(1.0, 1.5, 2.0));
        normal_lengths_are_unit(&imported_meshes[0]);

        assert_eq!(imported_curves.len(), 1);
        assert!(imported_curves[0].closed);
        assert_eq!(imported_curves[0].points.len(), 8);
        vec_approx(imported_curves[0].points[0], Vec3::new(2.0, 0.0, 0.0));
    }

    #[test]
    fn iges_export_structure() {
        let meshes = vec![make_box(2.0, 2.0, 2.0, Vec3::zero())];
        let curves = vec![Curve::line(Vec3::zero(), Vec3::unit_x())];
        let text = io::to_iges_string(&meshes, &curves);

        for line in text.lines() {
            assert_eq!(
                line.chars().count(),
                80,
                "IGES line not 80 columns: {line:?}"
            );
        }
        for section in ['S', 'G', 'D', 'P', 'T'] {
            assert!(
                text.lines()
                    .any(|line| line.chars().nth(72) == Some(section)),
                "missing {section} section"
            );
        }
        assert!(text
            .lines()
            .any(|line| line[72..].starts_with('P') && line.contains("110,")));
        assert!(text
            .lines()
            .any(|line| line[72..].starts_with('P') && line.contains("106,")));
        assert!(text
            .lines()
            .any(|line| line.starts_with('S') || line[72..].starts_with('T')));

        let path = temp_path("iges");
        io::export_iges(&meshes, &curves, &path).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(written, text);
    }

    #[test]
    fn obj_round_trip_and_plain_triangle() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let path = temp_path("obj");
        io::export_obj(&meshes, &path).unwrap();
        let imported = io::import_obj(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].positions.len(), 24);
        assert_eq!(imported[0].triangle_count(), 12);
        assert_eq!(imported[0].normals.len(), imported[0].positions.len());
        vec_approx(imported[0].bounding_box().max, Vec3::new(1.0, 1.5, 2.0));

        let path = temp_path("obj");
        std::fs::write(
            &path,
            "v 0.0 0.0 0.0\nv 1.0 0.0 0.0\nv 0.0 1.0 5.0\nf 1 2 3\n",
        )
        .unwrap();
        let imported = io::import_obj(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].positions.len(), 3);
        assert_eq!(imported[0].indices.len(), 3);
    }

    #[test]
    fn stl_ascii_export() {
        let meshes = vec![make_box(2.0, 2.0, 2.0, Vec3::zero())];
        let path = temp_path("stl");
        io::export_stl_ascii(&meshes, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.starts_with("solid"));
        assert!(text.trim_end().ends_with("endsolid openrhino"));
        assert_eq!(text.matches("facet normal").count(), 12);
        assert_eq!(text.matches("vertex").count(), 36);
    }
}
