//! `tomo-blueprint` — a UE-Blueprint-inspired parametric graph engine.
//!
//! White exec pins drive construction/output order, while pure
//! data/math/curve/solid/transform nodes evaluate lazily on demand with
//! memoization, like UE Blueprint pure functions. Values are flat typed
//! values plus lists; there is no Grasshopper DataTree complexity.

pub mod authoring_compat;
pub mod catalog;
pub mod evaluator;
pub mod gh_import;
pub mod graph;
mod parameter_formulas;
pub mod parameter_surface;
pub mod physics;
pub mod plugins;
pub mod presets;
pub mod types;

pub use authoring_compat::migrate_native_primitive_authoring;
pub use catalog::node_catalog;
pub use evaluator::evaluate_graph;
pub use gh_import::*;
pub use graph::*;
pub use parameter_surface::*;
pub use plugins::*;
pub use presets::preset_blueprints;
pub use types::*;
