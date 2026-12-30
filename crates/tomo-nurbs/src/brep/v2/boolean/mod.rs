pub mod classify;
pub mod cylinder_stitch;
pub mod cylinder_trim;
pub mod ops;
mod axial_slice;
pub mod ssi_analytic;
pub mod ssi_nurbs;
pub mod stitch;
pub mod trim_split;
pub mod stitch_adapter;
#[cfg(test)]
mod golden_tests;

pub mod arrangement;
pub mod curved_opening;
mod curved_through_opening;

pub mod mixed_ssi;
pub mod mixed_trim;
pub(crate) mod periodic_strip_cut;

#[cfg(test)]
mod floor_doorway_workflow_tests;
mod mixed_separation;
pub mod coaxial_meridian;

#[cfg(test)]
mod e2_separated_boolean_oracle_tests;

pub(crate) mod height_partition;

pub(crate) mod level_graph_cylinder;
pub(crate) mod level_graph_cone;
pub(crate) mod planar_general;
mod aligned_opening;

pub(crate) mod oblique_cylinder;
