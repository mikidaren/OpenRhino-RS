//! Local straight extrusions with no opening (v3) or one through opening (v4).
//! Emit triangle owners alongside geometry, never infer them from ordering.

use super::{load, Rejection, Request, Success, UNIT};
use crate::brep::{
    display::{LocalSolid, Loop},
    prism::{valid_shell_id, TOL},
    profile::{pierced::PiercedPrism, ProfilePrism},
    PrismError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) const VERSION: u32 = 3;
pub(super) const PIERCED_VERSION: u32 = 4;

// Serialize only. The explicit protocol version selects a concrete body
// deserializer and certificate, never a best-effort untagged decode.
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Body {
    Plain(ProfilePrism),
    Pierced(PiercedPrism),
}

#[derive(Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Command {
    CreateProfile {
        shell_id: String,
        ring: Vec<[f64; 2]>,
        height: f64,
    },
    CreatePiercedProfile {
        shell_id: String,
        outer: Vec<[f64; 2]>,
        inner: Vec<[f64; 2]>,
        height: f64,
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Topology {
    shell_id: String,
    volume: f64,
    faces: Vec<Face>,
}

#[derive(Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
enum Face {
    Plain {
        face_id: String,
        #[serde(flatten)]
        rim: Loop,
    },
    Pierced {
        face_id: String,
        loops: Vec<Loop>,
    },
}

fn check_create(shell_id: &str, height: f64) -> Result<(), PrismError> {
    if !valid_shell_id(shell_id) {
        return Err(PrismError::InvalidShellId);
    }
    if height <= TOL {
        return Err(PrismError::InvalidDimensions);
    }
    Ok(())
}

pub(super) fn execute(input: &str, version: u32) -> Result<Success<Body, Topology>, Rejection> {
    use PrismError::*;
    let req: Request<Command> =
        serde_json::from_str(input).map_err(|_| Rejection::InvalidRequest)?;
    if req.unit != UNIT {
        return Err(Rejection::UnsupportedUnit);
    }
    let body = match (version, req.command) {
        (
            VERSION,
            Command::CreateProfile {
                shell_id,
                ring,
                height,
            },
        ) => {
            check_create(&shell_id, height)?;
            Body::Plain(
                ProfilePrism::create(&shell_id, &ring, height)
                    .map_err(|_| Rejection::InvalidProfile)?,
            )
        }
        (
            PIERCED_VERSION,
            Command::CreatePiercedProfile {
                shell_id,
                outer,
                inner,
                height,
            },
        ) => {
            check_create(&shell_id, height)?;
            Body::Pierced(
                PiercedPrism::create(&shell_id, &outer, &inner, height)
                    .map_err(|_| Rejection::InvalidProfile)?,
            )
        }
        (VERSION, Command::Read { body }) => Body::Plain(load(input, body)?),
        (PIERCED_VERSION, Command::Read { body }) => Body::Pierced(load(input, body)?),
        (
            VERSION,
            Command::ResizeFace {
                body,
                face_id,
                distance,
            },
        ) => {
            Body::Plain(load::<ProfilePrism>(input, body)?.checked_resize_top(&face_id, distance)?)
        }
        (
            PIERCED_VERSION,
            Command::ResizeFace {
                body,
                face_id,
                distance,
            },
        ) => Body::Pierced(
            load::<PiercedPrism>(input, body)?.checked_resize_top(&face_id, distance)?,
        ),
        _ => return Err(Rejection::InvalidRequest),
    };
    let local = match &body {
        Body::Plain(p) => LocalSolid::Profile(p),
        Body::Pierced(p) => LocalSolid::Pierced(p),
    }
    .certify()?;
    let (mesh, triangle_face_ids) = local.tessellate()?;
    let mut faces = Vec::new();
    for face in local.faces {
        let face_id = face.face_id;
        let mut loops = face.loops;
        faces.push(match version {
            VERSION => Face::Plain {
                face_id,
                rim: loops.pop().ok_or(InvalidShell)?,
            },
            _ => Face::Pierced { face_id, loops },
        });
    }
    let topology = Topology {
        shell_id: local.shell_id,
        volume: local.volume,
        faces,
    };
    Ok(Success {
        version,
        unit: UNIT,
        ok: true,
        body,
        topology,
        mesh,
        triangle_face_ids,
    })
}
