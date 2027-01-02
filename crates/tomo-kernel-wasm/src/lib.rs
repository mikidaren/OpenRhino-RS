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
pub mod persistence_limits;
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


mod blueprint_exact_v2;

/// Stateless exact Blueprint display projection. Both product hosts call the
/// same Rust evaluator; this endpoint has no document write capability.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn evaluate_exact_blueprint_v2(request: &str) -> String {
    session_v2::evaluate_blueprint_display_v2(request)
}

/// Stateless read-only public formula values, shared by both product hosts.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn describe_blueprint_parameters_v1(graph: &str) -> String {
    blueprint_exact_v2::describe_authored_parameters(graph)
}

/// Rewrite copied formula references using the production formula parser.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn remap_blueprint_parameter_formulas_v1(request: &str) -> String {
    blueprint_exact_v2::remap_authored_parameters(request)
}
/// Declared body output pins from the same catalogue on both hosts.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn exact_blueprint_body_ports_v2() -> String {
    use tomo_blueprint::PinType;
    let ports: std::collections::BTreeMap<_, Vec<_>> = tomo_blueprint::node_catalog()
        .into_iter()
        .filter_map(|spec| {
            let native_array_list=matches!(spec.kind.as_str(),"list.array_2d" | "list.collect_geometry");
            let out: Vec<_> = spec.outputs.into_iter()
                .filter(|p| matches!(p.pin_type, PinType::Geometry | PinType::Brep | PinType::BrepList) ||
                    (native_array_list&&p.id=="list"&&p.pin_type==PinType::GeometryList))
                .map(|p| p.id)
                .collect();
            (!out.is_empty()).then_some((spec.kind,out))
        })
        .collect();
    serde_json::to_string(&ports).expect("catalogue strings serialize")
}

/// Explicit, read-only DXF review using the same exact preparation as the native CLI.
/// Browser callers can pass File bytes directly, without a guessed path or an
/// active session handle. The returned candidate may not be auto-adopted.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn prepare_reviewed_dxf_v2(bytes: &[u8]) -> String {
    use tomo_cad::{
        exact_curves::ExactDxfUnitPolicy,
        exact_dxf_candidate::{prepare_reviewed_dxf, MAX_REVIEWED_DXF_BYTES},
    };
    let reject = |message: &str| {
        serde_json::json!({
            "ok": false, "error": {"code": "reviewedDxfRejected", "message": message},
        })
        .to_string()
    };
    let candidate = match prepare_reviewed_dxf(bytes, ExactDxfUnitPolicy::RequireInsunits) {
        Ok(candidate) => candidate,
        Err(error) => return reject(&error.to_string()),
    };
    // Use the same canonical JSON value as local CLI publication while
    // never putting the explicit source-evidence object on this route.
    let candidate = match serde_json::to_value(candidate) {
        Ok(value) => value,
        Err(_) => return reject("reviewed partial DXF candidate could not be serialized"),
    };
    #[derive(serde::Serialize)]
    struct Reply<T> {
        ok: bool,
        candidate: T,
    }
    match serde_json::to_string(&Reply {
        ok: true,
        candidate,
    }) {
        Ok(reply) if reply.len() <= MAX_REVIEWED_DXF_BYTES => reply,
        Ok(_) => reject("reviewed partial DXF candidate exceeds reply budget"),
        Err(_) => reject("reviewed partial DXF candidate could not be serialized"),
    }
}

/// Pure-Rust native whole-file DWG parser (R2000–R2026) shared by Web/WASM and Desktop.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn parse_dwg_v1(bytes: &[u8]) -> String {
    match tomo_cad::parse_dwg_bytes(bytes) {
        Ok(document) => serde_json::json!({
            "ok": true,
            "document": document,
        })
        .to_string(),
        Err(error) => serde_json::json!({
            "ok": false,
            "error": error.to_string(),
        })
        .to_string(),
    }
}

/// Stateless native point-curve rubberband. The result is a read-only
/// polyline sample, not a modelling command or document authorization.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn preview_point_curve_v2(input: &str) -> String {
    surface_feature_v2::point_curves::preview(input)
}

#[cfg(test)]
mod dwg_wasm_tests {
    use super::parse_dwg_v1;

    #[test]
    fn parse_dwg_v1_rejects_truncated_input_cleanly() {
        let reply: serde_json::Value = serde_json::from_str(&parse_dwg_v1(b"AC1032")).unwrap();
        assert_eq!(reply["ok"], false);
        assert!(reply["error"].as_str().unwrap_or("").len() > 0);
    }
}

mod step_asset;

/// Read-only furniture projection shared by desktop and web. No session is opened.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn project_step_asset_v1(text: &str) -> String {
    match step_asset::project(text) {
        Ok(asset) => serde_json::to_string(&asset).expect("serializable display buffers"),
        Err(error) => serde_json::json!({"error":error}).to_string(),
    }
}
