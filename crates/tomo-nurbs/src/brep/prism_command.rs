//! Stateless wire entry for native and WebAssembly transports. The host owns
//! shell-ID allocation, document revisions and Undo. Neither a display mesh
//! nor initial dimensions can substitute for the saved body on an edit.

use super::{Prism, PrismError, PrismTopology};
use tomo_geom::TriMesh;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

mod placed;
pub(super) use placed::Body as LegacyPlacedBox;
mod profile;

const VERSION: u32 = 1;
const UNIT: &str = "m";
const MAX_PRISM_INPUT: usize = 1024 * 1024;

#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Deserialize)]
struct Request<C> {
    #[serde(rename = "version")]
    _version: u32,
    unit: String,
    #[serde(flatten)]
    command: C,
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
    },
    Read {
        body: Value,
    },
    ResizeFace {
        body: Value,
        face_id: String,
        distance: f64,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum Rejection {
    InvalidRequest,
    UnsupportedVersion,
    UnsupportedUnit,
    InvalidProfile,
    InvalidBody,
    InvalidPlacement,
    #[serde(untagged)]
    Kernel(PrismError),
}

impl From<PrismError> for Rejection {
    fn from(err: PrismError) -> Self {
        Self::Kernel(err)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Success<B = Prism, T = PrismTopology> {
    version: u32,
    unit: &'static str,
    ok: bool,
    body: B,
    topology: T,
    mesh: TriMesh,
    triangle_face_ids: Vec<String>,
}

// General NURBS deserializers also allow positional structs, defaults and
// extra fields. A document body here has one exact named-field schema.
// JavaScript may write a whole-valued float as an integer.
pub(super) fn same_body(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same_body(v, w)))
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same_body(v, w))
        }
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

fn load<T: serde::de::DeserializeOwned + Serialize>(
    input: &str,
    raw: Value,
) -> Result<T, Rejection> {
    // Deserialize from the input itself, not the map (which drops duplicate keys).
    #[derive(Deserialize)]
    struct Envelope<T> {
        body: T,
    }
    let Envelope { body }: Envelope<T> =
        serde_json::from_str(input).map_err(|_| Rejection::InvalidBody)?;
    let canonical = serde_json::to_value(&body).map_err(|_| Rejection::InvalidBody)?;
    if !same_body(&raw, &canonical) {
        return Err(Rejection::InvalidBody);
    }
    Ok(body)
}

fn execute(input: &str) -> Result<Success, Rejection> {
    use Rejection::*;
    let req: Request<Command> = serde_json::from_str(input).map_err(|_| InvalidRequest)?;
    if req.unit != UNIT {
        return Err(UnsupportedUnit);
    }
    let body = match req.command {
        Command::CreateBox { shell_id, dims } => Prism::create_box(&shell_id, dims)?,
        Command::Read { body } => load(input, body)?,
        Command::ResizeFace {
            body,
            face_id,
            distance,
        } => load::<Prism>(input, body)?.resize_face(&face_id, distance)?,
    };
    let topology = body.topology()?;
    let mesh = body.tessellate()?;
    // Prism::tessellate emits exactly two triangles per certified face.
    if mesh.indices.len() != 6 * topology.faces.len() {
        return Err(PrismError::InvalidShell.into());
    }
    let triangle_face_ids = topology
        .faces
        .iter()
        .flat_map(|face| [face.face_id.clone(), face.face_id.clone()])
        .collect();
    Ok(Success {
        version: VERSION,
        unit: UNIT,
        ok: true,
        body,
        topology,
        mesh,
        triangle_face_ids,
    })
}

/// Accept one named JSON object in metres. v1 remains local-only; v2
/// requires a rigid placement; v3 is a local linear profile, v4 has one opening.
/// A body must pass its version-specific certificate. No implicit upgrades.
pub fn prism_command_json(input: &str) -> String {
    let failure = |version, error: Rejection| {
        json!({"version":version,"unit":UNIT,"ok":false,"error":error}).to_string()
    };
    // A saved 128-sided profile includes two cap trims and 128 B-Rep walls.
    if input.len() > MAX_PRISM_INPUT || !input.trim_start().starts_with('{') {
        return failure(VERSION, Rejection::InvalidRequest);
    }
    let Ok(Header { version }) = serde_json::from_str(input) else {
        return failure(VERSION, Rejection::InvalidRequest);
    };
    if !matches!(version, profile::VERSION | profile::PIERCED_VERSION) && input.len() > 128 * 1024 {
        return failure(VERSION, Rejection::InvalidRequest);
    }
    let response = match version {
        VERSION => execute(input).map(|reply| serde_json::to_string(&reply)),
        placed::VERSION => placed::execute(input).map(|reply| serde_json::to_string(&reply)),
        profile::VERSION | profile::PIERCED_VERSION => {
            profile::execute(input, version).map(|reply| serde_json::to_string(&reply))
        }
        _ => return failure(VERSION, Rejection::UnsupportedVersion),
    };
    match response {
        Ok(Ok(encoded)) => encoded,
        Ok(Err(_)) => failure(version, PrismError::PrecisionLoss.into()),
        Err(error) => failure(version, error),
    }
}

/// Decode an issued legacy Prism body without giving the caller edit authority.
pub fn prism_archive_read_json(input: &str) -> String {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    enum ArchiveOp {
        Read,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ArchiveRead {
        #[serde(rename = "version")]
        _version: u32,
        #[serde(rename = "unit")]
        _unit: String,
        #[serde(rename = "op")]
        _op: ArchiveOp,
        #[serde(rename = "body")]
        _body: serde::de::IgnoredAny,
    }

    let failure = |version| {
        json!({"version":version,"unit":UNIT,"ok":false,"error":Rejection::InvalidRequest})
            .to_string()
    };
    if input.len() > MAX_PRISM_INPUT || !input.trim_start().starts_with('{') {
        return failure(VERSION);
    }
    if serde_json::from_str::<ArchiveRead>(input).is_err() {
        let version = serde_json::from_str::<Header>(input).map_or(VERSION, |h| h.version);
        return failure(version);
    }
    // Preserve the original bytes: the version-specific decoder/certificate
    // rejects duplicate body fields and regenerates the trusted display DTO.
    prism_command_json(input)
}

#[cfg(test)]
mod tests;
