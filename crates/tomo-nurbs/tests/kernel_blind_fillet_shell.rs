//! Deterministic native-session tests of exact fillet, chamfer, shell and
//! solid-offset operations. Analytic and independent numerical oracles
//! operate on authored inputs, never the derived display mesh.
#[path = "kernel_blind_fillet_shell/shell.rs"]
mod shell;
#[path = "kernel_blind_fillet_shell/fillet.rs"]
mod fillet;
