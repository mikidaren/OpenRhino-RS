//! Local straight extrusions with no opening (v3) or one through opening (v4).
//! Emit triangle owners alongside geometry, never infer them from ordering.

use super::{load, Rejection, Request, Success, UNIT};
use crate::brep::{
    ear_clip_impl,
    prism::{valid_shell_id, TOL},
    profile::{
        pierced::{PiercedFace, PiercedPrism},
        ProfilePrism,
    },
    PrismError, ShellCheck,
};
use openrhino_geom::{TriMesh, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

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
#[serde(rename_all = "camelCase")]
struct Loop {
    loop_id: String,
    edge_ids: Vec<String>,
    corners: Vec<[f64; 3]>,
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
    let (solid, shell_id, ids) = match &body {
        Body::Plain(p) => {
            let t = p.topology();
            let faces = t
                .faces
                .into_iter()
                .map(|f| PiercedFace {
                    face_id: f.face_id.clone(),
                    loops: vec![f.into()],
                })
                .collect();
            (p.solid(), t.shell_id, faces)
        }
        Body::Pierced(p) => {
            let t = p.topology();
            (p.solid(), t.shell_id, t.faces)
        }
    };
    let ShellCheck::Valid { volume } = solid.check_shell(TOL) else {
        return Err(InvalidShell.into());
    };
    if ids.len() != solid.faces.len() {
        return Err(InvalidShell.into());
    }
    let mut mesh = TriMesh::new(&solid.name);
    mesh.id.clone_from(&shell_id);
    let mut triangle_face_ids = Vec::new();
    let mut faces = Vec::new();
    let mut drawn = BTreeSet::new();
    for (face, id) in solid.faces.iter().zip(ids) {
        // Flatten directed corners only for index lookup. Edges always close
        // within a loop; the temporary hole bridge is never a visible seam.
        if face.loops.len() != id.loops.len() {
            return Err(InvalidShell.into());
        }
        let base = mesh.positions.len() as u32;
        let mut points = Vec::new();
        let mut loops = Vec::new();
        for (rim, keys) in face.loops.iter().zip(id.loops) {
            if rim.edges.len() != keys.edge_ids.len() {
                return Err(InvalidShell.into());
            }
            let mut corners = Vec::new();
            for (edge, key) in rim.edges.iter().zip(&keys.edge_ids) {
                let p = edge.start();
                points.push(p);
                mesh.add_vertex(p);
                corners.push([p.x, p.y, p.z]);
                if drawn.insert(key.clone()) {
                    mesh.add_edge(p, edge.end());
                }
            }
            loops.push(Loop {
                loop_id: keys.loop_id,
                edge_ids: keys.edge_ids,
                corners,
            });
        }
        let triangles = match (&body, face.uv_loops.as_slice()) {
            (_, []) => vec![[0, 1, 2], [0, 2, 3]],
            (Body::Plain(_), [uv]) => ear_clip_impl(uv, true),
            (Body::Pierced(p), [_, _]) => {
                p.cap_triangles(&id.face_id).map_err(|_| PrecisionLoss)?
            }
            _ => return Err(InvalidShell.into()),
        };
        if triangles.len() + 2 != points.len() + 2 * (loops.len() - 1) {
            return Err(PrecisionLoss.into());
        }
        for [a, b, c] in triangles {
            let f = |i| Vec3::from_f32(mesh.positions[base as usize + i]);
            let exact = (points[b] - points[a]).cross(points[c] - points[a]);
            let normal = (f(b) - f(a)).cross(f(c) - f(a));
            let alignment = normal.dot(exact);
            if !alignment.is_finite() || alignment <= 0. {
                return Err(PrecisionLoss.into());
            }
            mesh.add_triangle_indices(base + a as u32, base + b as u32, base + c as u32);
            triangle_face_ids.push(id.face_id.clone());
        }
        let face_id = id.face_id;
        faces.push(match version {
            VERSION => Face::Plain {
                face_id,
                rim: loops.pop().ok_or(InvalidShell)?,
            },
            _ => Face::Pierced { face_id, loops },
        });
    }
    mesh.compute_flat_normals();
    let topology = Topology {
        shell_id,
        volume,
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
