//! Production WebAssembly transport. The native and Web entry points both
//! delegate to the same kernel. Never link fixtures or an alternate solver.
#![forbid(unsafe_code)]

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn prism_command(input: &str) -> String {
    tomo_nurbs::brep::prism_command_json(input)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn prism_archive_read(input: &str) -> String {
    tomo_nurbs::brep::prism_archive_read_json(input)
}

#[cfg(feature = "handles")]
pub mod session;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn body_command(input: &str) -> String {
    tomo_nurbs::brep::body_command_json(input)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn body_archive_read(input: &str) -> String {
    tomo_nurbs::brep::body::BrepBody::archive_read_command_json(input)
}

// A module instance belongs to its Worker. Both desktop and Web enter
// the same session command dispatcher; legacy body reads stay stateless.
thread_local! {
    static LIVE_SESSION: std::cell::RefCell<tomo_nurbs::kernel_session::KernelSession> =
        std::cell::RefCell::new(tomo_nurbs::kernel_session::KernelSession::default());
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn session_command(input: &str) -> String {
    LIVE_SESSION.with(|session| {
        tomo_nurbs::kernel_session::run_session_command(&mut session.borrow_mut(), input)
    })
}

mod profile_v2;
mod surface_feature_v2;
mod session_v2_checkpoint;
pub mod session_v2;
thread_local! {
    static LIVE_SESSION_V2: std::cell::RefCell<session_v2::KernelDocumentRegistryV2> =
        std::cell::RefCell::new(session_v2::KernelDocumentRegistryV2::default());
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn session_command_v2(input: &str) -> String {
    LIVE_SESSION_V2.with(|session| {
        session_v2::run_session_command_v2(&mut session.borrow_mut(), input)
    })
}
