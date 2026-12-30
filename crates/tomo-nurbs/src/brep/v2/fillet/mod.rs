//! Exact analytic edge and shell editing on persistent B-Rep V2 topology.
pub mod edge_chamfer;
pub mod edge_fillet;
pub mod edge_chain;
pub mod variable_fillet;
pub mod shell_offset;
pub mod shell_open_faces;
pub mod shell_openings;
pub mod planar_wall_opening;

#[cfg(test)]
mod stage1_golden_tests;

mod ring_trim;
pub(super) mod round_band;
pub(super) mod step_fillet_cert;

pub(super) mod spherical_star;

pub(super) mod edge_fillet_rim;
pub(super) mod oblique_edge_roll;
