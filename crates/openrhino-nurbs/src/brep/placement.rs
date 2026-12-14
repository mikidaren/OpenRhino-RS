//! Rigid placement of a certified rectangular prism, in metres.
//!
//! Persist the frame separately alongside the existing [Prism]. Edits and
//! volume stay in its local coordinates. Never rotate the B-Rep control
//! points to infer topology, or bake the world origin into f32 buffers.
use super::{prism::TOL, Prism, PrismError, PrismTopology};
use openrhino_geom::{Plane, TriMesh, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Plane")]
pub struct RigidPlacement(Plane);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlacementError {
    #[error("expected a finite right-handed orthonormal frame")]
    InvalidFrame,
    #[error("cannot reliably represent world coordinates at this placement")]
    PrecisionLoss,
    #[error(transparent)]
    Prism(#[from] PrismError),
}

/// Derived view only. Apply the frame to *both* fill and wire buffers via
/// the object transform. Rotate normals without translation. A renderer
/// must combine the view and model in double precision before f32 upload.
#[derive(Debug)]
pub struct PlacedDisplay {
    pub placement: RigidPlacement,
    pub local_mesh: TriMesh,
    pub triangle_face_ids: Vec<String>,
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn checked(v: Vec3) -> Result<Vec3, PlacementError> {
    finite(v).then_some(v).ok_or(PlacementError::PrecisionLoss)
}

impl TryFrom<Plane> for RigidPlacement {
    type Error = PlacementError;
    fn try_from(frame: Plane) -> Result<Self, Self::Error> {
        // Dimensionless basis roundoff, not the G2 model tolerance.
        const EPS: f64 = 128. * f64::EPSILON;
        let (x, y, z) = (frame.x_axis, frame.y_axis, frame.normal);
        if finite(frame.origin)
            && [x, y, z]
                .iter()
                .all(|v| finite(*v) && (v.dot(*v) - 1.).abs() <= EPS)
            && x.dot(y).abs() <= EPS
            && x.cross(y).distance(z) <= EPS
        {
            Ok(Self(frame))
        } else {
            Err(PlacementError::InvalidFrame)
        }
    }
}

impl RigidPlacement {
    pub fn frame(self) -> Plane {
        self.0
    }
    pub fn world_vector(self, v: Vec3) -> Result<Vec3, PlacementError> {
        checked(self.0.x_axis * v.x + self.0.y_axis * v.y + self.0.normal * v.z)
    }
    pub fn world_point(self, p: Vec3) -> Result<Vec3, PlacementError> {
        checked(self.0.origin + self.world_vector(p)?)
    }
    pub fn local_point(self, p: Vec3) -> Result<Vec3, PlacementError> {
        let q = p - self.0.origin;
        checked(Vec3::new(
            q.dot(self.0.x_axis),
            q.dot(self.0.y_axis),
            q.dot(self.0.normal),
        ))
    }

    /// Translate a certified body in world metres, never along its local
    /// axes. Both frames must independently support the same local corners.
    pub fn translated(self, body: &Prism, delta: Vec3) -> Result<Self, PlacementError> {
        if !finite(delta) || delta.length() <= TOL {
            return Err(PrismError::InvalidDistance.into());
        }
        let topology = body.topology()?;
        let budget = self.check_corners(&topology)?;
        let old = self.0.origin;
        let origin = checked(old + delta)?;
        // FastTwoSum residual (subtract the larger operand first) catches
        // both swallowed moves and lost local offsets on a very long move.
        // In addition to the corner budget, require 100 ppm on each material
        // component. Ignore only sub-tolerance noise on otherwise valid moves.
        for (a, d, sum) in [
            (old.x, delta.x, origin.x),
            (old.y, delta.y, origin.y),
            (old.z, delta.z, origin.z),
        ] {
            let error = if a.abs() >= d.abs() {
                (sum - a) - d
            } else {
                (sum - d) - a
            };
            if error.abs() > budget || (d.abs() > TOL && error.abs() > 1e-4 * d.abs()) {
                return Err(PlacementError::PrecisionLoss);
            }
        }
        if origin == old {
            return Err(PlacementError::PrecisionLoss);
        }
        let next = Self::try_from(Plane { origin, ..self.0 })?;
        next.check_corners(&topology)?;
        Ok(next)
    }

    fn check_corners(self, topology: &PrismTopology) -> Result<f64, PlacementError> {
        let point = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        let mut budget = 1e-6_f64;
        for face in &topology.faces {
            let p = face.corners.map(point);
            for i in 0..4 {
                budget = budget.min(1e-6 * p[i].distance(p[(i + 1) % 4]));
            }
        }
        for corner in topology.faces.iter().flat_map(|face| face.corners) {
            let p = point(corner);
            if self.local_point(self.world_point(p)?)?.distance(p) > budget {
                return Err(PlacementError::PrecisionLoss);
            }
        }
        Ok(budget)
    }

    /// Reuse the existing local certification and tessellation. Reject
    /// placement if the f64 point round-trip alone loses more than one
    /// ppm of the shortest edge, capped at one micrometre. This display
    /// budget neither heals a seam nor relaxes shell validation.
    pub fn display(self, body: &Prism) -> Result<PlacedDisplay, PlacementError> {
        let topology = body.topology()?;
        self.check_corners(&topology)?;
        let local_mesh = body.tessellate()?;
        // Existing Prism::tessellate emits two triangles per face.
        if local_mesh.indices.len() != 6 * topology.faces.len() {
            return Err(PrismError::InvalidShell.into());
        }
        let triangle_face_ids = topology
            .faces
            .into_iter()
            .flat_map(|face| [face.face_id.clone(), face.face_id])
            .collect();
        Ok(PlacedDisplay {
            placement: self,
            local_mesh,
            triangle_face_ids,
        })
    }
}

#[cfg(test)]
mod tests;
