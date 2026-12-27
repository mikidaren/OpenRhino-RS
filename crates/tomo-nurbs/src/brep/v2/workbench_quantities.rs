//! Native, read-only project quantities in SI units.
mod geometry;
mod report;
mod sources;
pub use geometry::{metrics, Matrix, Metrics, Part, Quantity};
pub use report::report;
pub use sources::{MeasureScope, MeasureTarget};
pub fn point_distance(start: tomo_geom::Vec3, end: tomo_geom::Vec3) -> Option<f64> {
    super::session::distance(start, end).ok()
}
