//! The host translates only TOMOAI's closed typed desktop-session proposal.
//! Native selected ID, revision and versions are owned by the actual desktop.
use super::{AgentDocumentScope, AgentSource};
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::native_review_pin::NativeSelectedEditV2;

pub(super) fn packet(scope: &AgentDocumentScope, run: &str, prompt: &str) -> Result<Value, String> {
    let AgentSource {
        document_id,
        revision,
        selection_ids,
        selection_version,
        plane_version,
    } = &scope.source;
    let (Some(selection_version), Some(plane_version)) = (*selection_version, *plane_version)
    else {
        return Err("Actual selection and construction-plane versions required".into());
    };
    if selection_ids.len() != 1 {
        return Err("Select one loose native body".into());
    }
    Ok(
        json!({"schema":"tomoai.desktop-session/1","request_id":run,"input":prompt,
        "capability":{"protocolMajor":1,"hostVersion":"TOMO3D-native-desktop","operations":["move","move_mm","array_linear"],"maxNew":256,"preview":true,"undo":true,"writeAuthorized":true},
        "snapshot":{"session":run,"document":document_id,"revision":revision,"selectionVersion":selection_version,"planeVersion":plane_version,"selectionCount":1,"selectionEditable":true,"selectionExact":true},
        "selection_scope":{"kind":"loose_body","layer_state":"not_applicable"}}),
    )
}
pub(super) fn bind(status: &Value, snapshot: &Value) -> Result<NativeSelectedEditV2, String> {
    let p = &status["selected_review"]["proposal"];
    if status["state"] != "selected_proposal_ready"
        || p["kind"] != "host_preview_required"
        || &p["expected_context"] != snapshot
        || p["selection_scope"] != json!({"kind":"loose_body","layer_state":"not_applicable"})
        || p["requires"]
            != json!({"native_preview":true,"explicit_confirmation":true,"single_undo":true})
    {
        return Err("TOMOAI selected proposal or native snapshot mismatch".into());
    }
    let i = &p["intent"]["intent"];
    if i["schema"] != "tomoai.intent/1"
        || i["source"] != "single_selected_body"
        || i["frame"] != "world"
        || i["operation"] != p["intent"]["operation"]
    {
        return Err("Unsupported selected intent".into());
    }
    let vector = |key: &str| -> Result<[f64; 3], String> {
        let d: [f64; 3] =
            serde_json::from_value(i[key].clone()).map_err(|_| "Selected vector missing")?;
        if d.iter().any(|v| !v.is_finite()) || d.iter().all(|v| *v == 0.0) {
            return Err("Selected vector invalid".into());
        }
        Ok(d)
    };
    match i["operation"].as_str() {
        Some("move") => {
            let d = vector("delta_mm")?;
            let n = &p["summary"]["nativeBinding"];
            if d.iter().all(|v| v.fract() == 0.0) {
                if d.iter().any(|v| v.abs() > (1_i64 << 26) as f64) {
                    return Err("Move exceeds native local range".into());
                }
                let mm = d.map(|v| v as i64);
                if n["command"] != "move_mm"
                    || n["world_displacement_mm"] != json!(mm)
                    || n["fallback_allowed"] != false
                {
                    return Err("Exact move binding mismatch".into());
                }
                Ok(NativeSelectedEditV2::MoveMm(mm))
            } else {
                let metres = d.map(|v| v / 1000.);
                if n["command"] != "move"
                    || n["fallback_allowed"] != false
                    || n["world_displacement_m"] != json!(metres)
                {
                    return Err("Native move binding mismatch".into());
                }
                Ok(NativeSelectedEditV2::Move(metres))
            }
        }
        Some("array_linear") => {
            let step_m = vector("step_mm")?.map(|v| v / 1000.);
            let total = i["total_including_source"]
                .as_u64()
                .filter(|v| (2..=257).contains(v))
                .ok_or("Selected array count outside offered capability")?;
            Ok(NativeSelectedEditV2::LinearArray {
                step_m,
                total: total as u32,
            })
        }
        _ => Err("Selected operation not offered by native owner".into()),
    }
}
