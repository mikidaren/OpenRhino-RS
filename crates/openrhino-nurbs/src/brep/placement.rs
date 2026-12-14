//! Rigid placement of a certified straight prism, in metres.
//!
//! Persist the frame separately alongside the existing local B-Rep. Edits and
//! volume stay in its local coordinates. Never rotate the B-Rep control
//! points to infer topology, or bake the world origin into f32 buffers.
pub use super::display::LocalSolid;
#[cfg(test)]
use super::Prism;
use super::{display::Certified, prism::TOL, PrismError};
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
    /// Certified in the local B-Rep (m³), invariant under rigid placement.
    pub volume: f64,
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

// One ppm of the shortest local edge, capped at one micrometre.
pub(super) fn corner_budget(length: f64) -> f64 {
    (1e-6 * length).min(1e-6)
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
    pub fn translated<'a>(
        self,
        body: impl Into<LocalSolid<'a>>,
        delta: Vec3,
    ) -> Result<Self, PlacementError> {
        if !finite(delta) || delta.length() <= TOL {
            return Err(PrismError::InvalidDistance.into());
        }
        let topology = body.into().certify()?;
        self.shift_checked(&topology, delta)
    }

    pub(super) fn shift_checked(
        self,
        topology: &Certified<'_>,
        delta: Vec3,
    ) -> Result<Self, PlacementError> {
        if !finite(delta) || delta.length() <= TOL {
            return Err(PrismError::InvalidDistance.into());
        }
        let budget = self.check_corners(topology)?;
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
        next.check_corners(topology)?;
        Ok(next)
    }

    pub(super) fn check_corners(self, topology: &Certified<'_>) -> Result<f64, PlacementError> {
        let point = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
        let mut budget = 1e-6_f64;
        let mut worst = 0.0_f64;
        for face in &topology.faces {
            let mut projected = Vec::new();
            let mut rounded = Vec::new();
            for rim in &face.loops {
                let mut exact_xy = Vec::new();
                let mut display_xy = Vec::new();
                for (i, &corner) in rim.corners.iter().enumerate() {
                    let p = point(corner);
                    // The last corner closes this loop, never the next loop.
                    let q = point(rim.corners[(i + 1) % rim.corners.len()]);
                    budget = budget.min(corner_budget(p.distance(q)));
                    let back = self.local_point(self.world_point(p)?)?;
                    worst = worst.max(back.distance(p));
                    if face.trimmed {
                        exact_xy.push([back.x, back.y]);
                        display_xy.push([p.x as f32 as f64, p.y as f32 as f64]);
                    }
                }
                if face.trimmed {
                    projected.push(exact_xy);
                    rounded.push(display_xy);
                }
            }
            if face.trimmed
                && (!super::profile::pierced::valid_projection(&projected)
                    || !super::profile::pierced::valid_projection(&rounded))
            {
                return Err(PlacementError::PrecisionLoss);
            }
        }
        if worst > budget {
            return Err(PlacementError::PrecisionLoss);
        }
        Ok(budget)
    }

    /// Reuse the existing local certification and tessellation. Reject
    /// placement if the f64 point round-trip alone loses more than one
    /// ppm of the shortest edge, capped at one micrometre. This display
    /// budget neither heals a seam nor relaxes shell validation.
    pub fn display<'a>(
        self,
        body: impl Into<LocalSolid<'a>>,
    ) -> Result<PlacedDisplay, PlacementError> {
        let topology = body.into().certify()?;
        self.check_corners(&topology)?;
        let (local_mesh, triangle_face_ids) = topology.tessellate()?;
        Ok(PlacedDisplay {
            volume: topology.volume,
            placement: self,
            local_mesh,
            triangle_face_ids,
        })
    }
}

#[cfg(test)]
mod tests;
