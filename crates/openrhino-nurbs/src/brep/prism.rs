//! Topology-preserving first slice: one axis-aligned rectangular prism.
//! The only geometry is the existing exact B-Rep. The document assigns a
//! unique, immutable shell ID. Its six supports (x-/+, y-/+, z-/+) name
//! faces and their sole outer loops; two supports name a shared edge.
//! These keys survive face-table permutations and signed parallel edits,
//! not arbitrary topology changes. Neither display samples nor coordinates
//! are persisted as identity.
use super::{boundary_edges, BrepSolid, ShellCheck};
use openrhino_geom::{BoundingBox, TriMesh, Vec3};
use serde::{Deserialize, Serialize};

/// Metres. Matches the natural boundary edge degeneracy threshold.
pub(super) const TOL: f64 = 1e-9;
const AXES: [&str; 3] = ["x", "y", "z"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prism {
    shell_id: String,
    solid: BrepSolid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum PrismError {
    #[error("invalid document shell ID")]
    InvalidShellId,
    #[error("each dimension must be finite and greater than the model tolerance")]
    InvalidDimensions,
    #[error("expected a simple outer ring and disjoint, strictly contained inner rings")]
    InvalidProfile,
    #[error("signed distance must be finite and exceed the model tolerance in magnitude")]
    InvalidDistance,
    #[error("face does not belong to this shell")]
    UnknownFace,
    #[error("edit reaches or crosses the opposite support")]
    WouldCollapse,
    #[error("expected six axis-aligned rectangular faces")]
    UnsupportedGeometry,
    #[error("boundary does not certify a closed shell")]
    InvalidShell,
    #[error("requested geometry is not representable at this scale")]
    PrecisionLoss,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrismTopology {
    pub shell_id: String,
    pub volume: f64,
    pub faces: Vec<PrismFace>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrismFace {
    pub face_id: String,
    pub loop_id: String,
    /// Edge i goes from corner i to (i+1) mod 4. Its other use is reversed.
    pub edge_ids: [String; 4],
    pub corners: [[f64; 3]; 4],
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

pub(super) fn valid_shell_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
}

impl Prism {
    /// Dimensions in metres, centred on X and Y with the base at Z = 0.
    pub fn create_box(shell_id: &str, dims: [f64; 3]) -> Result<Self, PrismError> {
        if dims.iter().any(|d| !d.is_finite() || *d <= TOL) {
            return Err(PrismError::InvalidDimensions);
        }
        let [w, d, h] = dims;
        let prism = Self {
            shell_id: shell_id.to_owned(),
            solid: BrepSolid::box_solid(Vec3::new(0., 0., h * 0.5), w, d, h),
        };
        prism.topology()?;
        Ok(prism)
    }

    fn supports(&self) -> [[f64; 3]; 2] {
        let mut b = BoundingBox::empty();
        for f in &self.solid.faces {
            for p in &f.surface.control_points {
                b.expand(p.pos);
            }
        }
        [xyz(b.min), xyz(b.max)]
    }

    /// Revalidate at every entry, including after deserialization. No sampling,
    /// proximity welding, or trust in the stored closed flag alone.
    pub fn topology(&self) -> Result<PrismTopology, PrismError> {
        use PrismError::*;
        let id = &self.shell_id;
        if !valid_shell_id(id) {
            return Err(InvalidShellId);
        }
        if !self.solid.closed {
            return Err(InvalidShell);
        }
        if self.solid.faces.len() != 6
            || self.solid.faces.iter().any(|f| {
                f.reversed || f.surface.num_u != 2 || f.surface.num_v != 2 || !f.uv_loops.is_empty()
            })
        {
            return Err(UnsupportedGeometry);
        }
        let volume = match self.solid.check_shell(TOL) {
            ShellCheck::Valid { volume } => volume,
            ShellCheck::Invalid { .. } => return Err(InvalidShell),
            ShellCheck::Unknown { .. } => return Err(UnsupportedGeometry),
        };
        let [lo, hi] = self.supports();
        let mut faces = Vec::with_capacity(6);
        for f in &self.solid.faces {
            let edges = &f.loops[0].edges;
            if edges.len() != 4 {
                return Err(UnsupportedGeometry);
            }
            let corners: [[f64; 3]; 4] = std::array::from_fn(|i| xyz(edges[i].start()));
            if corners
                .iter()
                .any(|p| (0..3).any(|k| p[k] != lo[k] && p[k] != hi[k]))
            {
                return Err(UnsupportedGeometry);
            }
            let support = |p: [f64; 3], k: usize| {
                format!("{}{}", AXES[k], if p[k] == hi[k] { '+' } else { '-' })
            };
            let axis = (0..3)
                .find(|&k| corners.iter().all(|p| p[k] == corners[0][k]))
                .ok_or(UnsupportedGeometry)?;
            let side = support(corners[0], axis);
            let edge_ids = std::array::from_fn(|i| {
                let mut key = format!("{id}/edge");
                for k in 0..3 {
                    if corners[i][k] == corners[(i + 1) % 4][k] {
                        key.push('/');
                        key.push_str(&support(corners[i], k));
                    }
                }
                key
            });
            faces.push(PrismFace {
                face_id: format!("{id}/face/{side}"),
                loop_id: format!("{id}/loop/{side}"),
                edge_ids,
                corners,
            });
        }
        Ok(PrismTopology {
            shell_id: id.clone(),
            volume,
            faces,
        })
    }

    /// Positive moves outward. Construct and certify a new solid atomically.
    pub fn resize_face(
        &self,
        frozen_face_id: &str,
        signed_distance: f64,
    ) -> Result<Self, PrismError> {
        use PrismError::*;
        let before = self.topology()?;
        if !signed_distance.is_finite() || signed_distance.abs() <= TOL {
            return Err(InvalidDistance);
        }
        let face = before
            .faces
            .iter()
            .find(|f| f.face_id == frozen_face_id)
            .ok_or(UnknownFace)?;
        let k = (0..3)
            .find(|&k| face.corners.iter().all(|p| p[k] == face.corners[0][k]))
            .ok_or(UnsupportedGeometry)?;
        let [lo, hi] = self.supports();
        let level = face.corners[0][k];
        let (sign, opposite) = if level == hi[k] {
            (1., lo[k])
        } else {
            (-1., hi[k])
        };
        let moved = level + sign * signed_distance;
        if sign * (moved - opposite) <= TOL {
            return Err(WouldCollapse);
        }
        if !moved.is_finite() || ((moved - level) * sign - signed_distance).abs() > TOL {
            return Err(PrecisionLoss);
        }
        let mut next = self.clone();
        for f in &mut next.solid.faces {
            for p in &mut f.surface.control_points {
                let mut v = xyz(p.pos);
                if v[k] == level {
                    v[k] = moved;
                    p.pos = Vec3::new(v[0], v[1], v[2]);
                }
            }
            f.loops[0].edges = boundary_edges(&f.surface);
        }
        let after = next.topology()?;
        if !before
            .faces
            .iter()
            .zip(after.faces)
            .all(|(a, b)| a.face_id == b.face_id && a.edge_ids == b.edge_ids)
        {
            return Err(InvalidShell);
        }
        Ok(next)
    }

    /// Display derivative only; triangles 2*i and 2*i+1 belong to topology.faces[i].
    pub fn tessellate(&self) -> Result<TriMesh, PrismError> {
        self.topology()?;
        let [lo, hi] = self.supports();
        if (0..3).any(|k| {
            !(lo[k] as f32).is_finite()
                || !(hi[k] as f32).is_finite()
                || lo[k] as f32 == hi[k] as f32
        }) {
            return Err(PrismError::PrecisionLoss);
        }
        let mut mesh = self.solid.tessellate(1, 1);
        mesh.id.clone_from(&self.shell_id);
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests;
