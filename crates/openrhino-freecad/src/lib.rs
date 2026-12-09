//! Windows-first FreeCAD integration for OpenRhino-RS.
//!
//! This crate provides three building blocks:
//!
//! * [`detect`] — locate a local FreeCAD installation (headless `FreeCADCmd.exe`
//!   and/or the `FreeCAD.exe` GUI) and the user's Macro folder.
//! * [`macro_gen`] — embed/install the FreeCAD live-sync macro and generate
//!   headless Python scripts for import and boolean operations.
//! * [`bridge`] — high-level helpers to push geometry to FreeCAD, import CAD
//!   files back as triangle meshes, and run exact B-Rep booleans, with clean
//!   fallbacks when FreeCAD is not installed.

pub mod bridge;
pub mod detect;
pub mod macro_gen;

/// Errors produced by the FreeCAD bridge.
#[derive(Debug, thiserror::Error)]
pub enum FreeCadError {
    /// A filesystem or process I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Geometry import/export failed inside `openrhino-geom`.
    #[error("Geometry error: {0}")]
    Geom(#[from] openrhino_geom::GeomError),
    /// FreeCAD is required for this operation but could not be found.
    #[error("FreeCAD is not installed: {0}")]
    NotInstalled(String),
    /// FreeCAD was found but the headless script did not complete successfully.
    #[error("FreeCAD execution failed: {0}")]
    ExecutionFailed(String),
}

/// The exact B-Rep boolean operation to run in FreeCAD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BooleanOp {
    /// Fuse the two shapes (`Shape.fuse`).
    Union,
    /// Subtract the second shape from the first (`Shape.cut`).
    Difference,
    /// Keep only the overlapping volume (`Shape.common`).
    Intersection,
}

pub use bridge::*;
pub use detect::*;
pub use macro_gen::*;
