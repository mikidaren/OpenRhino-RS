//! Size budgets for persisted projects, distinct from CAD exchange and edit batches.
//! Structural limits on graph rows, history steps and kernel entities still apply.

const MIB: usize = 1024 * 1024;

/// Unescaped native history JSON, including independently staged AI drafts.
/// Keep below the enclosing JSON/IPC boundary and well within wasm32 addressing.
pub const MAX_HISTORY_CHECKPOINT_BYTES: usize =
    tomo_nurbs::brep::v2::session::MAX_NATIVE_PROJECT_HISTORY_BYTES;

/// The complete on-disk portable or managed exact project, including the escaped
/// checkpoint, metadata and (for managed projects) the native receipt ledger.
pub const MAX_EXACT_PROJECT_ENVELOPE_BYTES: usize = 256 * MIB;

/// The former portable project limit still applies to the legacy codecs.
pub const MAX_LEGACY_PROJECT_BYTES: usize = 64 * MIB;

/// Read-only execution-log compatibility, not a native history budget.
pub const MAX_LEGACY_REPLAY_BYTES: usize = 64 * MIB;
