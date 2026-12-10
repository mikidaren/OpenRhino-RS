//! Browser boundary for the native loft kernel.
use openrhino_geom::{Curve, TriMesh};
use openrhino_nurbs::loft_preview::LoftPreview;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct LoftRequest {
    curves: Vec<Curve>,
    smooth_sections: bool,
    auto_align: bool,
    u_steps: usize,
    v_steps: usize,
    chord_error: f64,
    rings: usize,
    seams: usize,
}

#[derive(Serialize)]
struct LoftResponse {
    mesh: TriMesh,
    rings: Vec<Curve>,
    seams: Vec<Curve>,
}

fn evaluate(input: &str) -> Result<String, String> {
    let r: LoftRequest = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let loft = LoftPreview::from_sections(&r.curves, r.smooth_sections, r.auto_align)
        .map_err(|e| e.to_string())?;
    let rings = r.rings.min(128);
    let seams = r.seams.min(128);
    let response = LoftResponse {
        mesh: loft.tessellate(r.u_steps, r.v_steps, r.chord_error),
        rings: (1..=rings)
            .map(|i| loft.iso_curve(true, i as f64 / (rings + 1) as f64, r.u_steps.max(96)))
            .collect(),
        seams: (0..seams)
            .map(|i| loft.iso_curve(false, i as f64 / seams as f64, r.v_steps.max(64)))
            .collect(),
    };
    serde_json::to_string(&response).map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn loft_json(input: &str) -> Result<String, JsValue> {
    evaluate(input).map_err(|message| JsValue::from_str(&message))
}
