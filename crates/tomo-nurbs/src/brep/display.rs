//! Borrow one exact local solid; certify every loop before producing a
//! display derivative. No frame, mesh or triangle index owns topology.
use super::{
    prism::TOL,
    profile::{
        pierced::{PiercedFace, PiercedPrism},
        ProfilePrism,
    },
    Prism, PrismError, ShellCheck,
};
use crate::planar_display_trim::ear_clip_impl;
use tomo_geom::{TriMesh, Vec3};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub enum LocalSolid<'a> {
    Box(&'a Prism),
    Profile(&'a ProfilePrism),
    Pierced(&'a PiercedPrism),
}

impl<'a> From<&'a Prism> for LocalSolid<'a> {
    fn from(p: &'a Prism) -> Self {
        Self::Box(p)
    }
}
impl<'a> From<&'a ProfilePrism> for LocalSolid<'a> {
    fn from(p: &'a ProfilePrism) -> Self {
        Self::Profile(p)
    }
}
impl<'a> From<&'a PiercedPrism> for LocalSolid<'a> {
    fn from(p: &'a PiercedPrism) -> Self {
        Self::Pierced(p)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Loop {
    pub loop_id: String,
    pub edge_ids: Vec<String>,
    pub corners: Vec<[f64; 3]>,
}

pub(super) struct Face {
    pub face_id: String,
    pub loops: Vec<Loop>,
    pub trimmed: bool,
}

pub(super) struct Certified<'a> {
    source: LocalSolid<'a>,
    pub volume: f64,
    pub shell_id: String,
    pub faces: Vec<Face>,
}

impl<'a> LocalSolid<'a> {
    pub(super) fn certify(self) -> Result<Certified<'a>, PrismError> {
        use PrismError::*;
        let (solid, shell_id, ids) = match self {
            Self::Box(p) => {
                let t = p.topology()?;
                let faces = t
                    .faces
                    .into_iter()
                    .map(|f| Face {
                        face_id: f.face_id,
                        loops: vec![Loop {
                            loop_id: f.loop_id,
                            edge_ids: f.edge_ids.into(),
                            corners: f.corners.into(),
                        }],
                        trimmed: false,
                    })
                    .collect();
                return Ok(Certified {
                    source: self,
                    volume: t.volume,
                    shell_id: t.shell_id,
                    faces,
                });
            }
            Self::Profile(p) => {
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
            Self::Pierced(p) => {
                let t = p.topology();
                (p.solid(), t.shell_id, t.faces)
            }
        };
        let ShellCheck::Valid { volume } = solid.check_shell(TOL) else {
            return Err(InvalidShell);
        };
        if ids.len() != solid.faces.len() {
            return Err(InvalidShell);
        }
        let mut faces = Vec::new();
        for (face, id) in solid.faces.iter().zip(ids) {
            if face.loops.len() != id.loops.len() {
                return Err(InvalidShell);
            }
            let mut loops = Vec::new();
            for (rim, keys) in face.loops.iter().zip(id.loops) {
                if rim.edges.len() != keys.edge_ids.len() {
                    return Err(InvalidShell);
                }
                let corners = rim
                    .edges
                    .iter()
                    .map(|e| {
                        let p = e.start();
                        [p.x, p.y, p.z]
                    })
                    .collect();
                loops.push(Loop {
                    loop_id: keys.loop_id,
                    edge_ids: keys.edge_ids,
                    corners,
                });
            }
            faces.push(Face {
                face_id: id.face_id,
                loops,
                trimmed: !face.uv_loops.is_empty(),
            });
        }
        Ok(Certified {
            source: self,
            shell_id,
            volume,
            faces,
        })
    }
}

impl Certified<'_> {
    pub(super) fn tessellate(&self) -> Result<(TriMesh, Vec<String>), PrismError> {
        use PrismError::*;
        let solid = match self.source {
            LocalSolid::Box(p) => {
                let mesh = p.tessellate()?;
                // Existing Prism::tessellate emits two triangles per face.
                if mesh.indices.len() != 6 * self.faces.len() {
                    return Err(InvalidShell);
                }
                let ids = self
                    .faces
                    .iter()
                    .flat_map(|f| [f.face_id.clone(), f.face_id.clone()])
                    .collect();
                return Ok((mesh, ids));
            }
            LocalSolid::Profile(p) => p.solid(),
            LocalSolid::Pierced(p) => p.solid(),
        };
        let mut mesh = TriMesh::new(&solid.name);
        mesh.id.clone_from(&self.shell_id);
        let mut triangle_face_ids = Vec::new();
        let mut drawn = BTreeSet::new();
        for (face, id) in solid.faces.iter().zip(&self.faces) {
            // Flatten only for indices; neither a trim bridge nor a jump
            // between outer and inner loops is a drawable edge.
            let base = mesh.positions.len() as u32;
            let mut points = Vec::new();
            for rim in &id.loops {
                let point = |i: usize| {
                    let [x, y, z] = rim.corners[i];
                    Vec3::new(x, y, z)
                };
                for (i, key) in rim.edge_ids.iter().enumerate() {
                    let p = point(i);
                    points.push(p);
                    mesh.add_vertex(p);
                    if drawn.insert(key) {
                        mesh.add_edge(p, point((i + 1) % rim.corners.len()));
                    }
                }
            }

            let triangles = match (self.source, face.uv_loops.as_slice()) {
                (_, []) => vec![[0, 1, 2], [0, 2, 3]],
                (LocalSolid::Profile(_), [uv]) => ear_clip_impl(uv, true),
                (LocalSolid::Pierced(p), [_, _, ..]) => {
                    p.cap_triangles(&id.face_id).map_err(|_| PrecisionLoss)?
                }
                _ => return Err(InvalidShell),
            };
            if triangles.len() + 2 != points.len() + 2 * (id.loops.len() - 1) {
                return Err(PrecisionLoss);
            }
            for [a, b, c] in triangles {
                let f = |i| Vec3::from_f32(mesh.positions[base as usize + i]);
                let exact = (points[b] - points[a]).cross(points[c] - points[a]);
                let normal = (f(b) - f(a)).cross(f(c) - f(a));
                let alignment = normal.dot(exact);
                if !alignment.is_finite() || alignment <= 0. {
                    return Err(PrecisionLoss);
                }
                mesh.add_triangle_indices(base + a as u32, base + b as u32, base + c as u32);
                triangle_face_ids.push(id.face_id.clone());
            }
        }
        mesh.compute_flat_normals();
        Ok((mesh, triangle_face_ids))
    }
}
