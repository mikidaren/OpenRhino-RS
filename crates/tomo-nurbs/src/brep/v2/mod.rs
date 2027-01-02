//! Versioned, analytic B-Rep interchange types.
//!
//! Geometry and topology use body-local f64 coordinates. Placement is
//! independent of topology and of derived display geometry. Constructing
//! or decoding a record does not certify its geometric or topological
//! validity; validation belongs to the kernel operation that consumes it.

mod error;
mod types;

pub use super::placement::RigidPlacement;
pub use error::BrepV2Error;
pub use types::*;

#[cfg(test)]
mod tests;

pub mod primitives;
pub mod circular_wall;
pub mod surface_trace;
mod surface_trim;
pub use surface_trim::polygonal_trimmed_sheet;
pub mod spline_trim;
mod spline_bernstein;
mod spline_direction_support;
mod circular_grid;
mod cylinder_offset;
pub mod extra_primitives;
pub mod extra_curve_ops;
mod nurbs_endpoint_clamp;
pub mod extra_surface_ops;
mod sheet_sew;
mod wave5_surface_continuity;
mod wave5_surface_rebuild;
pub mod control_edit_types;
pub mod control_lattice;
mod native_curve_controls;
mod native_surface_controls;
mod native_cage_edit;
pub mod native_subd;
mod native_subd_curve_ops;
mod native_subd_convert;
pub mod extra_subd_ops;

#[cfg(test)]
mod extra_curve_ops_tests;
#[cfg(test)]
mod extra_surface_ops_tests;
pub mod section_sweep;
pub mod rounded_rectangle_loft;
pub mod ruled_tower;
pub mod revolved_sector_solid;
pub mod hemisphere_shell;
pub mod rounded_corner_band;
pub mod sweep_extrude;
mod sweep2_cubic_equivalent;
pub mod extrude_options;
mod architectural_mm;
mod oblique_collar;
pub(crate) mod stable_angle;
mod deterministic_curve_angles;
pub mod validate;

pub mod measure;
pub mod workbench_quantities;
pub mod workbench_exchange;
pub mod scene_bvh;
pub mod projection;
pub mod spatial_bounds;
pub mod section_v2;
pub mod subd_limit;
pub mod projection_hlr;
pub mod workbench_drafting;
pub mod projection_cylinder;
pub mod tessellate;

pub mod migrate;

pub mod step_io;

mod step_round_void_cert;

#[cfg(test)]
mod step_round_void_tests;

#[cfg(test)]
mod step_round_void_cert_tests;

#[cfg(test)]
mod step_two_round_void_tests;

#[cfg(test)]
mod step_many_round_void_tests;

#[cfg(test)]
mod step_rounded_rect_tests;

mod step_rounded_void_cert;

#[cfg(test)]
mod step_rounded_void_cert_tests;

mod affine_trim;
mod roof_graph;

#[cfg(test)]
mod rational_roof_tests;

mod step_d_void_cert;

#[cfg(test)]
mod step_d_void_tests;

#[cfg(test)]
mod step_sweep2_canopy_tests;

#[cfg(test)]
mod rational_loft_tests;

#[cfg(test)]
mod affine_trim_tests;

#[cfg(test)]
mod step_capsule_mixed_holes_tests;

pub mod transform;
pub mod command;
pub mod session;
mod session_curve_create;
pub use session::session_document;
pub mod curve_2d;
pub mod edit;
pub mod edit_subobject;

pub mod boolean;

pub mod fillet;

#[cfg(test)]
mod session_wave_a_integration_tests;

#[cfg(test)]
mod session_wave_b_tests;
