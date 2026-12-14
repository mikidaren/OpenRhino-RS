// One wire contract and one Rust call path. Browser glue only transports UTF-8.
use openrhino_nurbs::brep::{Prism, PrismError};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    shell_id: String,
    dimensions: [f64; 3],
    face_id: String,
    distance: f64,
}

fn edit(req: Request) -> Result<Value, PrismError> {
    let seed = Prism::create_box(&req.shell_id, req.dimensions)?;
    let next = seed.resize_face(&req.face_id, req.distance)?;
    let topology = next.topology()?;
    // Reopen the exact shell, not the render mesh.
    let bytes = serde_json::to_vec(&next).map_err(|_| PrismError::InvalidShell)?;
    let reopened: Prism = serde_json::from_slice(&bytes).map_err(|_| PrismError::InvalidShell)?;
    let mesh = reopened.tessellate()?;
    Ok(json!({
        "before": seed.topology()?,
        "after": topology,
        "reopened": reopened.topology()?,
        "render": {"id":mesh.id,"positions":mesh.positions,"indices":mesh.indices}
    }))
}

#[cfg_attr(
    all(target_arch = "wasm32", not(feature = "app")),
    wasm_bindgen::prelude::wasm_bindgen
)]
pub fn evaluate(input: &str) -> String {
    // Serde also permits structs as positional arrays. Only named objects are a request.
    if !input.trim_start().starts_with('{') {
        return json!({"error":"invalidRequest"}).to_string();
    }
    match serde_json::from_str(input) {
        Err(_) => json!({"error":"invalidRequest"}),
        Ok(req) => edit(req).unwrap_or_else(|error| json!({"error":error})),
    }
    .to_string()
}

#[cfg(feature = "app")]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn prism_command(input: &str) -> String {
    openrhino_nurbs::brep::prism_command_json(input)
}
