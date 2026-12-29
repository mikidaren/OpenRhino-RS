//! Deterministic, independent-oracle blind Boolean benchmarks.
//!
//! Run: cargo test -p tomo-nurbs --test kernel_blind_boolean -- --nocapture
//! Valid inputs and deliberately invalid inputs are reported separately. A
//! controlled refusal or an unverified result is not a successful solid.
#[path = "kernel_blind_boolean/chain_scale.rs"]
mod chain_scale;
#[path = "kernel_blind_boolean/curved.rs"]
mod curved;
#[path = "kernel_blind_boolean/planar.rs"]
mod planar;
#[path = "kernel_blind_boolean/spatial.rs"]
mod spatial;
