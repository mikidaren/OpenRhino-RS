//! v3: one local, straight, singly trimmed extrusion. The render mesh and
//! owner stream are generated together, never inferred from triangle order.

use super::{load, Rejection, Request, Success, UNIT};
use crate::brep::{
    ear_clip_impl,
    prism::{valid_shell_id, TOL},
    profile::ProfilePrism,
    PrismError, ShellCheck,
};
use openrhino_geom::{TriMesh, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) const VERSION: u32 = 3;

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
struct Face {
    face_id: String,
    loop_id: String,
    edge_ids: Vec<String>,
    corners: Vec<[f64; 3]>,
}

pub(super) fn execute(input: &str) -> Result<Success<ProfilePrism, Topology>, Rejection> {
    use PrismError::*;
    let req: Request<Command> =
        serde_json::from_str(input).map_err(|_| Rejection::InvalidRequest)?;
    if req.unit != UNIT {
        return Err(Rejection::UnsupportedUnit);
    }
    let body = match req.command {
        Command::CreateProfile {
            shell_id,
            ring,
            height,
        } => {
            if !valid_shell_id(&shell_id) {
                return Err(InvalidShellId.into());
            }
            if height <= TOL {
                return Err(InvalidDimensions.into());
            }
            ProfilePrism::create(&shell_id, &ring, height).map_err(|_| Rejection::InvalidProfile)?
        }
        Command::Read { body } => load(input, body)?,
        Command::ResizeFace {
            body,
            face_id,
            distance,
        } => load::<ProfilePrism>(input, body)?.checked_resize_top(&face_id, distance)?,
    };
    let solid = body.solid();
    let ShellCheck::Valid { volume } = solid.check_shell(TOL) else {
        return Err(InvalidShell.into());
    };
    let ids = body.topology();
    let mut mesh = TriMesh::new(&solid.name);
    mesh.id.clone_from(&ids.shell_id);
    let mut triangle_face_ids = Vec::new();
    let mut faces = Vec::new();
    let mut drawn = BTreeSet::new();
    for (face, id) in solid.faces.iter().zip(ids.faces) {
        // Use shared exact edge endpoints, not separately rounded surface
        // evaluations. Certified caps have one trim; walls are planar quads.
        let points: Vec<_> = face.loops[0]
            .edges
            .iter()
            .map(|edge| edge.start())
            .collect();
        let triangles = if let Some(uv) = face.uv_loops.first() {
            ear_clip_impl(uv, true)
        } else {
            vec![[0, 1, 2], [0, 2, 3]]
        };
        if triangles.len() + 2 != points.len() {
            return Err(PrecisionLoss.into());
        }
        let base = mesh.positions.len() as u32;
        for (i, p) in points.iter().enumerate() {
            mesh.add_vertex(*p);
            if drawn.insert(id.edge_ids[i].clone()) {
                mesh.add_edge(*p, points[(i + 1) % points.len()]);
            }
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
        faces.push(Face {
            face_id: id.face_id,
            loop_id: id.loop_id,
            edge_ids: id.edge_ids,
            corners: points.iter().map(|p| [p.x, p.y, p.z]).collect(),
        });
    }
    mesh.compute_flat_normals();
    let topology = Topology {
        shell_id: ids.shell_id,
        volume,
        faces,
    };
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
