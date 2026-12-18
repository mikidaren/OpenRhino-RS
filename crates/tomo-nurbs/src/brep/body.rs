//! Canonical single-shell straight extrusion, in local metres. Only vertex
//! records own positions; edges are directed segments, faces planar regions.
//! All references are durable identifiers, never row or triangle indices.
//! Legacy solids, plane patches, UV curves and render buffers are derivatives.
use super::{
    display::{Certified, LocalSolid},
    placement::{PlacedDisplay, RigidPlacement},
    prism::valid_shell_id,
    profile::{pierced::PiercedPrism, ProfilePrism},
    Prism, PrismError,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use PrismError::{InvalidShell, PrecisionLoss, UnsupportedGeometry};

#[cfg(test)]
mod tests;
mod box_side;
mod opening;
pub mod split;
#[cfg(feature = "planar-step-proof")]
mod step;
mod validate;
mod wire;
mod world;
pub use wire::body_command_json;

type Id = String;
type Point = [f64; 3];
type Result<T> = std::result::Result<T, PrismError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "Archive")]
pub struct BrepBody(Archive);

#[derive(Debug, Clone, Serialize, Deserialize)]
enum Format {
    #[serde(rename = "tomo.brep/1")]
    Body,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Archive {
    format: Format,
    placement: RigidPlacement,
    shell: Shell,
    vertices: Vec<Vertex>,
    edges: Vec<Edge>,
    coedges: Vec<Coedge>,
    loops: Vec<Loop>,
    faces: Vec<Face>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Shell {
    id: Id,
    faces: Vec<Id>,
    top_face: Id,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Vertex {
    id: Id,
    point: Point,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Edge {
    id: Id,
    start: Id,
    end: Id,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Coedge {
    id: Id,
    edge: Id,
    reversed: bool,
    next: Id,
    twin: Id,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Loop {
    id: Id,
    inner: bool,
    first: Id,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Face {
    id: Id,
    loops: Vec<Id>,
}

impl TryFrom<Archive> for BrepBody {
    type Error = PrismError;
    fn try_from(archive: Archive) -> Result<Self> {
        let body = Self(archive);
        body.verify(|_, _, _| Ok(()))?;
        Ok(body)
    }
}

// No proximity weld. Both signs of zero denote the same exact endpoint.
fn key(p: Point) -> [u64; 3] {
    p.map(|v| if v == 0. { 0 } else { v.to_bits() })
}

impl BrepBody {
    /// Construct the same graph as a validated legacy import, without
    /// serializing a legacy body or dispatching a legacy operation.
    pub fn create_box(shell_id: &str, dims: [f64; 3], placement: RigidPlacement) -> Result<Self> {
        if !valid_shell_id(shell_id) {
            return Err(PrismError::InvalidShellId);
        }
        Self::assemble((&Prism::create_box(shell_id, dims)?).into(), placement)
    }

    /// Cyclic XY rings in metres. None means solid; Some requires one
    /// nonempty, strictly contained opening. No guess from winding or area.
    pub fn create_profile(
        shell_id: &str,
        outer: &[[f64; 2]],
        inner: Option<&[[f64; 2]]>,
        height: f64,
        placement: RigidPlacement,
    ) -> Result<Self> {
        Self::create_profile_rings(shell_id, outer, inner.as_slice(), height, placement)
    }

    /// At most two inner rings, each simple, strictly inside and disjoint.
    pub fn create_profile_rings(
        shell_id: &str,
        outer: &[[f64; 2]],
        holes: &[&[[f64; 2]]],
        height: f64,
        placement: RigidPlacement,
    ) -> Result<Self> {
        if !valid_shell_id(shell_id) {
            return Err(PrismError::InvalidShellId);
        }
        if !height.is_finite() || height <= super::prism::TOL {
            return Err(PrismError::InvalidDimensions);
        }
        match holes {
            [] => {
                let local = ProfilePrism::create(shell_id, outer, height)
                    .map_err(|_| PrismError::InvalidProfile)?;
                Self::assemble((&local).into(), placement)
            }
            _ => {
                let local = PiercedPrism::from_rings(shell_id, outer, holes, height)
                    .map_err(|_| PrismError::InvalidProfile)?;
                Self::assemble((&local).into(), placement)
            }
        }
    }

    pub fn from_v4(body: &PiercedPrism, placement: RigidPlacement) -> Result<Self> {
        Self::assemble(body.into(), placement)
    }
    pub fn from_profile(body: &ProfilePrism, placement: RigidPlacement) -> Result<Self> {
        Self::assemble(body.into(), placement)
    }
    /// Only boxes with base on local z=0 in this first extrusion family.
    pub fn from_box(body: &Prism, placement: RigidPlacement) -> Result<Self> {
        Self::assemble(body.into(), placement)
    }

    // Read constructor names exactly once. Existing face, loop and edge handles
    // survive; allocate the formerly implicit vertices and oriented uses.
    fn assemble(source: LocalSolid<'_>, placement: RigidPlacement) -> Result<Self> {
        let t = source.certify()?;
        let shell = Shell {
            id: t.shell_id.clone(),
            top_face: format!("{}/face/z+", t.shell_id),
            faces: Vec::new(),
        };
        let mut a = Archive {
            format: Format::Body,
            placement,
            shell,
            vertices: vec![],
            edges: vec![],
            coedges: vec![],
            loops: vec![],
            faces: vec![],
        };
        let mut vertices = BTreeMap::new();
        let mut edges = BTreeMap::new();
        for f in t.faces {
            let mut face = Face {
                id: f.face_id,
                loops: vec![],
            };
            for (k, rim) in f.loops.into_iter().enumerate() {
                let mut corners = Vec::new();
                for point in rim.corners {
                    let id = vertices.entry(key(point)).or_insert_with(|| {
                        let id = format!("{}/vertex/{}", a.shell.id, a.vertices.len());
                        a.vertices.push(Vertex {
                            id: id.clone(),
                            point,
                        });
                        id
                    });
                    corners.push(id.clone());
                }
                let n = corners.len();
                let uses: Vec<_> = rim
                    .edge_ids
                    .iter()
                    .map(|e| format!("{}/use/{}", rim.loop_id, e))
                    .collect();
                for (i, id) in rim.edge_ids.into_iter().enumerate() {
                    let (start, end) = (&corners[i], &corners[(i + 1) % n]);
                    let mut c = Coedge {
                        id: uses[i].clone(),
                        edge: id.clone(),
                        next: uses[(i + 1) % n].clone(),
                        reversed: false,
                        twin: String::new(),
                    };
                    if let Some(&first) = edges.get(&id) {
                        let peer: &mut Coedge = &mut a.coedges[first];
                        peer.twin.clone_from(&c.id);
                        c.twin.clone_from(&peer.id);
                        c.reversed = true;
                    } else {
                        edges.insert(id.clone(), a.coedges.len());
                        a.edges.push(Edge {
                            id,
                            start: start.clone(),
                            end: end.clone(),
                        });
                    }
                    a.coedges.push(c);
                }
                face.loops.push(rim.loop_id.clone());
                a.loops.push(Loop {
                    id: rim.loop_id,
                    inner: k != 0,
                    first: uses[0].clone(),
                });
            }
            a.shell.faces.push(face.id.clone());
            a.faces.push(face);
        }
        a.try_into()
    }

    pub fn shell_id(&self) -> &str {
        &self.0.shell.id
    }
    pub fn top_face_id(&self) -> &str {
        &self.0.shell.top_face
    }
    pub fn placement(&self) -> RigidPlacement {
        self.0.placement
    }
    pub fn with_placement(&self, placement: RigidPlacement) -> Result<Self> {
        let mut a = self.0.clone();
        a.placement = placement;
        a.try_into()
    }
    pub fn volume(&self) -> Result<f64> {
        self.verify(|t, _, _| Ok(t.volume))
    }

    pub fn resize_face(&self, face_id: &str, distance: f64) -> Result<Self> {
        let a = &self.0;
        let top = self.trace()?;
        let base_edit = face_id != a.shell.top_face;
        if base_edit {
            use split::{Entity, Span};
            match split::classify(a, &top.vertices).get(face_id) {
                Some((Entity::Face, Span::Base)) => (),
                Some((Entity::Face, Span::Both)) => {
                    return self.resize_box_side(&top, face_id, distance);
                }
                Some((Entity::Face, _)) => return Err(UnsupportedGeometry),
                _ => return Err(PrismError::UnknownFace),
            }
        }
        let next = super::profile::checked_height(top.height, distance)?;
        let mut edited = a.clone();
        if base_edit {
            edited.placement = self.base_resize_placement(&top, next)?;
        }
        for v in &mut edited.vertices {
            if top.vertices.contains(v.id.as_str()) {
                v.point[2] = next;
            }
        }
        edited.try_into()
    }

    fn base_resize_placement(
        &self,
        top: &validate::Trace<'_>,
        height: f64,
    ) -> Result<RigidPlacement> {
        let old = self.placement();
        // Base vertices stay at local z=0. Compensate by the effective
        // represented height change, not a second rounding of the input.
        let shift = old.frame().normal * (top.height - height);
        let moved = self.translated(shift)?.placement();
        let points: BTreeMap<_, _> = self
            .0
            .vertices
            .iter()
            .map(|v| {
                let [x, y, z] = v.point;
                (v.id.as_str(), Vec3::new(x, y, z))
            })
            .collect();
        let shortest = self.0.edges.iter().fold(height, |len, edge| {
            len.min(points[edge.start.as_str()].distance(points[edge.end.as_str()]))
        });
        let budget = super::placement::corner_budget(shortest);
        // Test the shared support both relatively and in represented world
        // coordinates. Independent frame validation alone cannot prove it
        // held still when the new origin was rounded.
        let residual = (moved.frame().origin - old.frame().origin).distance(shift);
        if !residual.is_finite() || residual > budget {
            return Err(PrecisionLoss);
        }
        for id in &top.vertices {
            let p = points[*id];
            let before = old.world_point(p).map_err(|_| PrecisionLoss)?;
            let after = moved
                .world_point(Vec3::new(p.x, p.y, height))
                .map_err(|_| PrecisionLoss)?;
            if before.distance(after) > budget {
                return Err(PrecisionLoss);
            }
        }
        Ok(moved)
    }

    /// Shift in world metres without rewriting any local vertex or topology.
    pub fn translated(&self, delta: tomo_geom::Vec3) -> Result<Self> {
        let placement = self.verify(|t, _, _| {
            self.placement()
                .shift_checked(t, delta)
                .map_err(|err| match err {
                    super::placement::PlacementError::Prism(e) => e,
                    _ => PrecisionLoss,
                })
        })?;
        let mut moved = self.clone();
        moved.0.placement = placement;
        Ok(moved)
    }

    pub fn display(&self) -> Result<PlacedDisplay> {
        self.display_and_faces().map(|(view, _)| view)
    }

    /// One segment per canonical edge, unlike a render mesh's wire order.
    pub(crate) fn display_edges(&self) -> Result<(Vec<[f32; 3]>, Vec<String>)> {
        let vertices: BTreeMap<_, _> = self.0.vertices.iter()
            .map(|vertex| (vertex.id.as_str(), vertex.point)).collect();
        let mut segments = Vec::with_capacity(2 * self.0.edges.len());
        let mut owners = Vec::with_capacity(self.0.edges.len());
        for edge in &self.0.edges {
            for id in [&edge.start, &edge.end] {
                let point = vertices.get(id.as_str()).ok_or(InvalidShell)?;
                let rendered = point.map(|coordinate| coordinate as f32);
                if !rendered.iter().all(|coordinate| coordinate.is_finite()) {
                    return Err(PrecisionLoss);
                }
                segments.push(rendered);
            }
            if segments[segments.len() - 2] == segments[segments.len() - 1] {
                return Err(PrecisionLoss);
            }
            owners.push(edge.id.clone());
        }
        Ok((segments, owners))
    }

    fn display_and_faces(&self) -> Result<(PlacedDisplay, Vec<validate::FaceView<'_>>)> {
        self.verify(|t, owners, faces| {
            let (local_mesh, mut triangle_face_ids) = t.tessellate()?;
            for owner in &mut triangle_face_ids {
                *owner = owners.get(owner).ok_or(InvalidShell)?.clone();
            }
            Ok((
                PlacedDisplay {
                    placement: self.placement(),
                    volume: t.volume,
                    local_mesh,
                    triangle_face_ids,
                },
                faces,
            ))
        })
    }
}
