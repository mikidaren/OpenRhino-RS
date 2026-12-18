//! Bounded analytic profile authoring for both Native and WASM.
//! An accepted profile produces one normal v2 session command, never a mesh.
use serde::Deserialize;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    BodyId,
    command::KernelCommandV2,
    sweep_extrude::{PlanarProfile, ProfileSegment, create_extrude_profile},
};

const MAX_INPUT_BYTES: usize = 128 * 1024;
const MAX_SEGMENTS: usize = 256;
const MAX_HOLES: usize = 32;
const TOLERANCE_METRES: f64 = 1e-9;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileInput {
    body_id: String,
    frame: FrameInput,
    outer: Vec<SegmentInput>,
    holes: Vec<Vec<SegmentInput>>,
    displacement: [f64; 3],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FrameInput {
    origin: [f64; 3],
    x_axis: [f64; 3],
    y_axis: [f64; 3],
    normal: [f64; 3],
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
enum SegmentInput {
    Line { start: [f64; 2], end: [f64; 2] },
    Arc { center: [f64; 2], radius: f64, start_angle: f64, sweep_angle: f64 },
}

impl From<SegmentInput> for ProfileSegment {
    fn from(segment: SegmentInput) -> Self {
        match segment {
            SegmentInput::Line { start, end } => Self::Line { start, end },
            SegmentInput::Arc { center, radius, start_angle, sweep_angle } =>
                Self::Arc { center, radius, start_angle, sweep_angle },
        }
    }
}

fn vector([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Accepts only analytic UV segments, model-space metres and signed radians.
/// Submit exactly this one command via the existing document revision-CAS.
pub fn prepare_profile_extrusion_v2(input: &str) -> Result<KernelCommandV2, String> {
    if input.len() > MAX_INPUT_BYTES {
        return Err("Analytic extrusion profile exceeds the request byte limit.".into());
    }
    let input: ProfileInput = serde_json::from_str(input)
        .map_err(|error| format!("Invalid analytic extrusion profile: {error}"))?;
    if input.body_id.is_empty() || input.body_id.len() > 128 {
        return Err("Missing or oversized analytic extrusion body ID.".into());
    }
    if input.outer.is_empty() || input.holes.len() > MAX_HOLES
        || input.holes.iter().any(Vec::is_empty)
        || input.outer.len() + input.holes.iter().map(Vec::len).sum::<usize>() > MAX_SEGMENTS
    {
        return Err("Unsupported analytic extrusion ring or segment count.".into());
    }
    let f = input.frame;
    let to_ring = |segments: Vec<SegmentInput>| segments.into_iter().map(Into::into).collect();
    let profile = PlanarProfile {
        frame: Plane {
            origin: vector(f.origin), x_axis: vector(f.x_axis),
            y_axis: vector(f.y_axis), normal: vector(f.normal),
        },
        outer: to_ring(input.outer),
        holes: input.holes.into_iter().map(to_ring).collect(),
    };
    let body = create_extrude_profile(
        BodyId(input.body_id), &profile, vector(input.displacement), TOLERANCE_METRES,
    )
    .map_err(|error| format!("Analytic extrusion refused: {error}"))?;
    let archive = serde_json::to_string(&body)
        .map_err(|error| format!("Could not encode the certified extrusion: {error}"))?;
    Ok(KernelCommandV2::ImportBrep { archive })
}

#[cfg(test)]
#[path = "profile_v2_test.rs"]
mod tests;
