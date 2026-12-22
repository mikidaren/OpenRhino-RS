//! Standalone shared Rust evidence carrier, not the product WASM registry.
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_profile::source_audit::inspect_reviewed_with_source_evidence,
};
const SOURCE: &[u8] = include_bytes!("../../../crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf");
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run() -> Vec<u8> {
    let (report, excluded, audit) =
        inspect_reviewed_with_source_evidence(SOURCE, ExactDxfUnitPolicy::RequireInsunits).unwrap();
    assert_eq!(report.source_records.len(), 278);
    assert_eq!(report.curves.len(), 442);
    assert_eq!(audit.exact_omitted, 67);
    assert_eq!(audit.attributed_root_inserts.len(), 15);
    assert_eq!(audit.reachable_model_annotations.len(), 21);
    assert!(!audit.exact_profile_complete);
    serde_json::to_vec(&(report, excluded, audit)).unwrap()
}
