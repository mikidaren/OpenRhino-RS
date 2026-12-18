//! One stateless protocol for canonical local bodies. Only migration selects
//! a historical reader. Document identity, revision and Undo belong to the host.
use super::{
    split::{Entity, Half, Origin, SplitHistory, Successors},
    validate::FaceView,
    BrepBody, PrismError,
};
use crate::brep::{
    placement::RigidPlacement,
    prism_command::{same_body, LegacyPlacedBox},
    profile::{pierced::PiercedPrism, ProfilePrism},
    Prism,
};
use tomo_geom::{Plane, TriMesh, Vec3};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};

const PROTOCOL: u32 = 1;
const UNIT: &str = "m";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    protocol_version: u32,
    unit: String,
    #[serde(flatten)]
    command: Command,
}

#[derive(Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Command {
    CreateBox {
        shell_id: String,
        dims: [f64; 3],
        #[serde(default, deserialize_with = "present")]
        placement: Option<Value>,
    },
    CreateProfile {
        shell_id: String,
        outer: Vec<[f64; 2]>,
        #[serde(default, deserialize_with = "present")]
        inner: Option<Vec<[f64; 2]>>,
        #[serde(default, deserialize_with = "present")]
        inner_rings: Option<Vec<Vec<[f64; 2]>>>,
        height: f64,
        #[serde(default, deserialize_with = "present")]
        placement: Option<Value>,
    },
    CreateWorldProfile {
        shell_id: String,
        outer: Vec<[f64; 3]>,
        #[serde(default)]
        inner_rings: Vec<Vec<[f64; 3]>>,
        height: f64,
        placement: Value,
    },
    Migrate {
        source_version: u32,
        archive: Value,
    },
    Read {
        body: Value,
    },
    ResizeFace {
        body: Value,
        face_id: String,
        distance: f64,
    },
    // Both handles are explicit. The body is a candidate base, not an
    // implicit target selected by face spelling, scene order or a mesh.
    OpenRectThrough {
        body: Value,
        shell_id: String,
        face_id: String,
        local_min: [f64; 2],
        local_max: [f64; 2],
    },
    #[cfg(feature = "planar-step-proof")]
    ExportPlanarStep {
        body: Value,
    },
    SplitThickness {
        body: Value,
        z: f64,
        lower_shell_id: String,
        upper_shell_id: String,
    },
    Translate {
        body: Value,
        delta: [f64; 3],
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Failure {
    InvalidRequest,
    UnsupportedVersion,
    UnsupportedUnit,
    UnsupportedSource,
    InvalidBody,
    InvalidPlacement,
    #[serde(untagged)]
    Kernel(PrismError),
}
impl From<PrismError> for Failure {
    fn from(e: PrismError) -> Self {
        Self::Kernel(e)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Topology<'a> {
    shell_id: &'a str,
    top_face_id: &'a str,
    volume: f64,
    faces: Vec<FaceView<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Reply<'a> {
    protocol_version: u32,
    unit: &'static str,
    ok: bool,
    body: &'a BrepBody,
    local_topology: Topology<'a>,
    local_mesh: TriMesh,
    triangle_face_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SplitReply<'a> {
    protocol_version: u32,
    unit: &'static str,
    ok: bool,
    lower: Reply<'a>,
    upper: Reply<'a>,
    identity: Identity<'a>,
}

// IDs are opaque data, never JSON property names. A split has two named
// descendants, with no selection default. Created cuts have no old owner.
#[derive(Serialize, Default)]
struct Identity<'a> {
    preserved: Vec<Single<'a>>,
    split: Vec<Branch<'a>>,
    created: Vec<Single<'a>>,
}

#[derive(Serialize)]
struct Single<'a> {
    id: &'a str,
    kind: Entity,
    half: Half,
}

#[derive(Serialize)]
struct Branch<'a> {
    source: &'a str,
    kind: Entity,
    lower: &'a str,
    upper: &'a str,
}

fn identity(history: &SplitHistory) -> Result<Identity<'_>, Failure> {
    let mut out = Identity::default();
    for (id, &(half, kind, ref origin)) in &history.after {
        let row = Single { id, kind, half };
        match origin {
            Origin::Preserved if history.before.get(id) == Some(&Successors::Preserved(half)) => {
                out.preserved.push(row)
            }
            Origin::Created if !history.before.contains_key(id) => out.created.push(row),
            Origin::Fragment { .. } if !history.before.contains_key(id) => {}
            _ => return Err(Failure::InvalidBody),
        }
    }
    for (source, next) in &history.before {
        if let Successors::Split { lower, upper } = next {
            let kind = match (history.after.get(lower), history.after.get(upper)) {
                (
                    Some((Half::Lower, a, Origin::Fragment { source: l })),
                    Some((Half::Upper, b, Origin::Fragment { source: u })),
                ) if a == b && l == source && u == source => *a,
                _ => return Err(Failure::InvalidBody),
            };
            out.split.push(Branch {
                source,
                kind,
                lower,
                upper,
            });
        }
    }
    if out.preserved.len() + out.split.len() != history.before.len()
        || out.preserved.len() + 2 * out.split.len() + out.created.len() != history.after.len()
    {
        return Err(Failure::InvalidBody);
    }
    Ok(out)
}

// Read typed fields from the original stream so duplicate keys cannot vanish
// into a map. Then require the named representation, including the frame.
fn decode<T: DeserializeOwned + Serialize>(input: &str, raw: Value) -> Result<T, Failure> {
    #[derive(Deserialize)]
    struct Record<T> {
        #[serde(alias = "archive", alias = "placement")]
        body: T,
    }
    let Record { body }: Record<T> =
        serde_json::from_str(input).map_err(|_| Failure::InvalidBody)?;
    checked_record(body, raw)
}

fn checked_record<T: Serialize>(body: T, raw: Value) -> Result<T, Failure> {
    let canonical = serde_json::to_value(&body).map_err(|_| Failure::InvalidBody)?;
    if !same_body(&raw, &canonical) {
        return Err(Failure::InvalidBody);
    }
    Ok(body)
}

impl BrepBody {
    /// Read one named archive without a command envelope. As in `read`, parse
    /// the original bytes first so an intermediate JSON map cannot hide duplicates.
    pub fn from_archive_json(input: &str) -> super::Result<Self> {
        let invalid = PrismError::InvalidShell;
        let body: Self = serde_json::from_str(input).map_err(|_| invalid)?;
        let raw = serde_json::from_str(input).map_err(|_| invalid)?;
        checked_record(body, raw).map_err(|_| invalid)
    }
}

// Omission permits a default. Explicit null must not remove a hole or pose.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn frame(input: &str, raw: Option<Value>) -> Result<RigidPlacement, Failure> {
    match raw {
        None => RigidPlacement::try_from(Plane::xy()).map_err(|_| Failure::InvalidPlacement),
        Some(value) => decode(input, value).map_err(|_| Failure::InvalidPlacement),
    }
}

fn migrate(input: &str, source: u32, archive: Value) -> Result<BrepBody, Failure> {
    let identity = RigidPlacement::try_from(Plane::xy()).map_err(|_| Failure::InvalidBody)?;
    match source {
        1 => BrepBody::from_box(&decode::<Prism>(input, archive)?, identity),
        2 => decode::<LegacyPlacedBox>(input, archive)?.migrate(),
        3 => BrepBody::from_profile(&decode::<ProfilePrism>(input, archive)?, identity),
        4 => BrepBody::from_v4(&decode::<PiercedPrism>(input, archive)?, identity),
        _ => return Err(Failure::UnsupportedSource),
    }
    .map_err(|_| Failure::InvalidBody)
}

fn parse_request(input: &str) -> Result<Request, Failure> {
    use Failure::*;
    if input.len() > 4 * 1024 * 1024 || !input.trim_start().starts_with('{') {
        return Err(InvalidRequest);
    }
    let req: Request = serde_json::from_str(input).map_err(|_| InvalidRequest)?;
    if req.protocol_version != PROTOCOL {
        return Err(UnsupportedVersion);
    }
    if req.unit != UNIT {
        return Err(UnsupportedUnit);
    }
    Ok(req)
}

fn execute(input: &str) -> Result<String, Failure> {
    use Failure::*;
    let req = parse_request(input)?;
    let body = match req.command {
        Command::CreateBox {
            shell_id,
            dims,
            placement,
        } => BrepBody::create_box(&shell_id, dims, frame(input, placement)?)?,
        Command::CreateProfile {
            shell_id,
            outer,
            inner,
            inner_rings,
            height,
            placement,
        } => {
            let holes = match (inner, inner_rings) {
                (Some(_), Some(_)) => return Err(InvalidRequest),
                (Some(one), None) => vec![one],
                (None, many) => many.unwrap_or_default(),
            };
            BrepBody::create_profile_rings(
                &shell_id,
                &outer,
                &holes.iter().map(Vec::as_slice).collect::<Vec<_>>(),
                height,
                frame(input, placement)?,
            )?
        }
        Command::CreateWorldProfile {
            shell_id,
            outer,
            inner_rings,
            height,
            placement,
        } => BrepBody::create_world_profile(
            &shell_id,
            &outer,
            &inner_rings.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            height,
            frame(input, Some(placement))?,
        )?,
        Command::Migrate {
            source_version,
            archive,
        } => migrate(input, source_version, archive)?,
        Command::Read { body } => decode(input, body)?,
        Command::ResizeFace {
            body,
            face_id,
            distance,
        } => decode::<BrepBody>(input, body)?.resize_face(&face_id, distance)?,
        Command::OpenRectThrough {
            body,
            shell_id,
            face_id,
            local_min,
            local_max,
        } => {
            let base = decode::<BrepBody>(input, body)?;
            if base.shell_id() != shell_id {
                return Err(InvalidRequest);
            }
            base.open_rect_through(&face_id, local_min, local_max)?
        }
        #[cfg(feature = "planar-step-proof")]
        Command::ExportPlanarStep { body } => {
            let body: BrepBody = decode(input, body)?;
            let step = body.planar_step_ap214()?;
            if step.len() > 1024 * 1024 || !step.is_ascii() {
                return Err(InvalidBody);
            }
            // Read-only result. Never echo the graph, produce a display mesh
            // or accept a host path via this geometry protocol.
            return Ok(json!({
                "protocolVersion": PROTOCOL, "unit": UNIT, "ok": true,
                "shellId": body.shell_id(), "step": step,
            })
            .to_string());
        }
        Command::SplitThickness {
            body,
            z,
            lower_shell_id,
            upper_shell_id,
        } => {
            let parts = decode::<BrepBody>(input, body)?.split_at_height(
                z,
                &lower_shell_id,
                &upper_shell_id,
            )?;
            // Build both normal read results before serializing any success.
            return serde_json::to_string(&SplitReply {
                protocol_version: PROTOCOL,
                unit: UNIT,
                ok: true,
                lower: reply(&parts.lower)?,
                upper: reply(&parts.upper)?,
                identity: identity(&parts.history)?,
            })
            .map_err(|_| InvalidBody);
        }
        Command::Translate {
            body,
            delta: [x, y, z],
        } => decode::<BrepBody>(input, body)?.translated(Vec3::new(x, y, z))?,
    };
    serde_json::to_string(&reply(&body)?).map_err(|_| InvalidBody)
}

fn reply(body: &BrepBody) -> Result<Reply<'_>, Failure> {
    let (display, faces) = body.display_and_faces()?;
    Ok(Reply {
        protocol_version: PROTOCOL,
        unit: UNIT,
        ok: true,
        body,
        local_topology: Topology {
            shell_id: body.shell_id(),
            top_face_id: body.top_face_id(),
            volume: display.volume,
            faces,
        },
        local_mesh: display.local_mesh,
        triangle_face_ids: display.triangle_face_ids,
    })
}

/// A shape-independent protocol. Archive format and migration reader versions
/// are separate from protocolVersion. Never infer a type from mesh data.
pub fn body_command_json(input: &str) -> String {
    wire_reply(execute(input))
}

fn wire_reply(result: Result<String, Failure>) -> String {
    result.unwrap_or_else(|error| {
        json!({"protocolVersion":PROTOCOL,"unit":UNIT,"ok":false,"error":error}).to_string()
    })
}

mod archive_read;

#[cfg(test)]
mod tests;
