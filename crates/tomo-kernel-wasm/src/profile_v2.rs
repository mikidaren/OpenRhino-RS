//! Bounded analytic profile authoring for both Native and WASM.
//! An accepted profile produces one normal v2 session command, never a mesh.
use serde::Deserialize;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    BodyId, ShellKind, BrepBodyV2,
    command::KernelCommandV2,
    sweep_extrude::{PlanarProfile, ProfileSegment, create_extrude_profile, create_planar_srf},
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
struct PlanarSrfInput {
    body_id: String,
    frame: FrameInput,
    outer: Vec<SegmentInput>,
    holes: Vec<Vec<SegmentInput>>,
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

fn bounded_input(input: &str) -> Result<(), String> {
    if input.len() > MAX_INPUT_BYTES {
        return Err("Analytic profile exceeds the request byte limit.".into());
    }
    Ok(())
}

fn profile(
    body_id: String, f: FrameInput, outer: Vec<SegmentInput>, holes: Vec<Vec<SegmentInput>>,
) -> Result<(BodyId, PlanarProfile), String> {
    if body_id.is_empty() || body_id.len() > 128 {
        return Err("Missing or oversized analytic body ID.".into());
    }
    if outer.is_empty() || holes.len() > MAX_HOLES || holes.iter().any(Vec::is_empty)
        || outer.len() + holes.iter().map(Vec::len).sum::<usize>() > MAX_SEGMENTS
    {
        return Err("Unsupported analytic profile ring or segment count.".into());
    }
    let to_ring = |segments: Vec<SegmentInput>| segments.into_iter().map(Into::into).collect();
    Ok((BodyId(body_id), PlanarProfile {
        frame: Plane {
            origin: vector(f.origin), x_axis: vector(f.x_axis),
            y_axis: vector(f.y_axis), normal: vector(f.normal),
        },
        outer: to_ring(outer),
        holes: holes.into_iter().map(to_ring).collect(),
    }))
}

fn exact_import(body: BrepBodyV2) -> Result<KernelCommandV2, String> {
    let archive = serde_json::to_string(&body)
        .map_err(|error| format!("Could not encode the certified analytic body: {error}"))?;
    Ok(KernelCommandV2::ImportBrep { archive })
}

/// Accepts only analytic UV segments, model-space metres and signed radians.
/// Submit exactly this one command via the existing document revision-CAS.
pub fn prepare_profile_extrusion_v2(input: &str) -> Result<KernelCommandV2, String> {
    bounded_input(input)?;
    let input: ProfileInput = serde_json::from_str(input)
        .map_err(|error| format!("Invalid analytic extrusion profile: {error}"))?;
    let (id, profile) = profile(input.body_id, input.frame, input.outer, input.holes)?;
    let body = create_extrude_profile(id, &profile, vector(input.displacement), TOLERANCE_METRES)
        .map_err(|error| format!("Analytic extrusion refused: {error}"))?;
    exact_import(body)
}

/// Create one independent open sheet from validated analytic rings. This
/// never reads or consumes existing geometry and does not approximate curves.
pub fn prepare_planar_srf_v2(input: &str) -> Result<KernelCommandV2, String> {
    bounded_input(input)?;
    let input: PlanarSrfInput = serde_json::from_str(input)
        .map_err(|error| format!("Invalid analytic planar profile: {error}"))?;
    let (id, profile) = profile(input.body_id, input.frame, input.outer, input.holes)?;
    let body = create_planar_srf(id, &profile, TOLERANCE_METRES)
        .map_err(|error| format!("Analytic planar profile refused: {error}"))?;
    if body.shells.len() != 1 || body.shells[0].kind != ShellKind::Open || body.faces.len() != 1 {
        return Err("PlanarSrf did not produce the expected open single sheet.".into());
    }
    exact_import(body)
}

#[cfg(test)]
#[path = "profile_v2_test.rs"]
mod tests;
