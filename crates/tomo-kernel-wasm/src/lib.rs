//! Production WebAssembly transport. The native and Web entry points both
//! delegate to the same kernel. Never link fixtures or an alternate solver.
#![forbid(unsafe_code)]

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn prism_command(input: &str) -> String {
    openrhino_nurbs::brep::prism_command_json(input)
}

#[cfg(feature = "session-probe")]
pub mod session;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn body_command(input: &str) -> String {
    openrhino_nurbs::brep::body_command_json(input)
}
