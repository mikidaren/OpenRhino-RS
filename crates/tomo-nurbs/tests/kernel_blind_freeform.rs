//! Deterministic native freeform and exact SubD conversion oracles.
#[path = "kernel_blind_freeform/surface.rs"]
mod surface;
#[path = "kernel_blind_freeform/subd.rs"]
mod subd;
#[path = "kernel_blind_freeform/split.rs"]
mod split;
#[path = "kernel_blind_freeform/subd_seams.rs"]
mod subd_seams;
#[path = "kernel_blind_freeform/network_blend.rs"]
mod network_blend;
#[path = "kernel_blind_freeform/seam_opening.rs"]
mod seam_opening;
#[path = "kernel_blind_freeform/sweep_offset.rs"]
mod sweep_offset;
#[path = "kernel_blind_freeform/sheet_orientation.rs"]
mod sheet_orientation;
#[path = "kernel_blind_freeform/sheet_extrusion.rs"]
mod sheet_extrusion;

#[path = "kernel_blind_freeform/periodic_strip.rs"]
mod periodic_strip;
