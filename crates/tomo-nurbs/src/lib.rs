//! Exact rational NURBS geometry for TOMO3D: B-spline basis
//! functions, rational curves, tensor-product surfaces and true
//! B-Rep solids exported as genuine STEP AP214 NURBS entities.
//!
//! Coordinates use the right-handed Z-up CAD convention (Rhino /
//! FreeCAD) inherited from `tomo-geom`.

pub mod analysis_r6;
pub mod basis;
pub mod brep;
pub mod brep_analysis;
pub mod curve;
pub mod curve_ops_r6;
pub mod gap_fill_r6_7;
pub mod gap_fill_r6_11;
pub mod kernel_session;
pub mod ops;
pub mod panel;
mod planar_display_trim;
pub mod project_pull;
pub mod rhino9_ops;
pub mod solid_ops_r6;
pub mod ssi_unroll;
pub mod io_3dm_v2;
pub mod step_nurbs;
pub mod surface;
pub mod surface_ops_r6;

pub use analysis_r6::*;
pub use brep::{project_curve_to_surface_uv, BrepEdge, BrepFace, BrepSolid, TrimLoop};
pub use brep_analysis::*;
pub use curve::{ControlPoint, NurbsCurve};
pub use curve_ops_r6::*;
pub use gap_fill_r6_7::*;
pub use gap_fill_r6_11::*;
pub use ops::*;
pub use project_pull::*;
pub use rhino9_ops::*;
pub use solid_ops_r6::*;
// Explicit re-exports shadow the same names glob-exported from
// `gap_fill_r6_7` (which keeps its own `nurbs_merge_srf` / `nurbs_match_srf`
// under its module path), resolving the ambiguous glob re-exports.
pub use solid_ops_r6::{nurbs_match_srf, nurbs_merge_srf};
pub use ssi_unroll::*;
// Explicit re-export shadows the same name glob-exported from
// `surface_ops_r6` (whose mesh-returning `nurbs_unroll_developable`
// stays available under its module path).
pub use ssi_unroll::nurbs_unroll_developable;
pub use ops::{
    nurbs_blend_curves, nurbs_crv_2view, nurbs_perp_frames, nurbs_rebuild_curve, CurveFrame,
};
pub use panel::{
    offset_surface_shell, panelize_diagrid, panelize_diagrid_brep, panelize_hex_grid,
    panelize_louvers, panelize_quad_grid, surface_from_grid,
};
pub use step_nurbs::{
    export_brep_step_nurbs, import_step_nurbs, parse_step_nurbs_string, to_step_nurbs_string,
    StepNurbsImport,
};
pub use surface::NurbsSurface;

/// Errors returned by the NURBS kernel.
#[derive(Debug, thiserror::Error)]
pub enum NurbsError {
    #[error("invalid NURBS parameter: {0}")]
    Invalid(String),
    #[error("geometry error: {0}")]
    Geom(#[from] tomo_geom::GeomError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Result type used throughout this crate.
pub type NurbsResult<T> = Result<T, NurbsError>;
