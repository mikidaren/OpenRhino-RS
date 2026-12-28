//! Full Rhino-style SubD engine for TOMO3D.
//!
//! A pure-Rust control-cage kernel: quad-dominant cages with weighted
//! semi-sharp creases, DeRose-style Catmull-Clark subdivision, the
//! Box/Smooth (`Tab`) display modes, and the modeling operations
//! behind Rhino's SubD tools (extrude, inset, bevel, bridge,
//! insert-edge-loop, reflect, ToNURBS patch extraction).
//!
//! Coordinates use the right-handed Z-up convention of
//! `tomo-geom`. Crease sharpness lives on canonical undirected
//! edges and ranges from `0.0` (smooth) to `1.0` (sharp crease).

pub mod catmull_clark;
pub mod mesh;
mod native_angles;
pub mod native_network;
pub mod native_offset;
pub use native_network::multipipe_network;
pub use native_offset::offset_native;
pub mod regular_limit;
pub mod refinement_bound;
pub use regular_limit::{regular_closed_limit_patches, regular_limit_patch, RegularLimitPatch};
pub mod ops;
pub mod ops_v9;
pub mod ops_v9_extra;

pub use catmull_clark::{subdivide, subdivide_once};
pub use mesh::*;
pub use ops::{
    bevel_edges, bridge_faces, crease_edges, delete_face, extrude_faces, inset_faces,
    insert_edge_loop, reflect, remove_all_creases, remove_crease, scale_face, set_crease,
    subdivide_cage, to_nurbs_patches,
};
pub use ops_v9::{
    quad_remesh_trimesh, subd_insert_point, subd_knife_cut, subd_loft, subd_match_target,
    subd_multipipe, subd_offset, subd_slide_edge, subd_soft_transform, subd_stitch_vertices,
    subd_sweep1,
};
pub use ops_v9_extra::*;
pub mod native_primitives;
pub use native_primitives::{native_box, native_cylinder, native_plane, native_sphere};

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Vec3;

    #[test]
    fn end_to_end_subd_workflow() {
        // Build, crease, subdivide, display, edit, convert.
        let mut cube = SubDMesh::subd_box(Vec3::zero(), 4.0, 4.0, 4.0, 2, 2, 2);
        assert!(cube.is_closed());
        let edge = cube.edges()[0];
        cube.remove_crease(edge.0, edge.1);
        cube.set_crease(edge.0, edge.1, 0.5);

        let smooth = cube.to_smooth_trimesh(2);
        let boxed = cube.to_box_trimesh();
        assert!(smooth.triangle_count() > boxed.triangle_count());
        assert_eq!(
            cube.to_trimesh(SubDDisplayMode::Smooth, 1).triangle_count(),
            cube.to_smooth_trimesh(1).triangle_count()
        );

        let extruded = cube.extrude_faces(&[0], 0.5).unwrap();
        extruded.validate().unwrap();
        let inset = cube.inset_faces(&[0], 0.2).unwrap();
        inset.validate().unwrap();

        let patches = cube.to_nurbs_patches();
        assert!(!patches.is_empty());
        assert!(patches
            .iter()
            .all(|patch| patch.len() == 4 && patch.iter().all(|row| row.len() == 4)));

        let sphere = subd_sphere(Vec3::zero(), 1.0);
        let refined = sphere.subdivide(2);
        assert_eq!(refined.face_count(), sphere.face_count() * 16);
    }
}
