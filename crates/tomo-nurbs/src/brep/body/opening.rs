//! Add a rectangular opening to the named top of a straight extrusion.
//! The cut follows local -Z through the entire thickness, not world Z.
use super::split::{classify, Entity, Span};
use super::*;
use crate::brep::{prism::TOL, profile::pierced::valid_projection};

// The source shell has already certified simple rings. Four nonzero
// axis-aligned edges then identify a rectangle, independent of its seam.
fn axis_aligned_rectangle(ring: &[[f64; 2]]) -> bool {
    ring.len() == 4
        && ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .all(|(a, b)| (a[0] == b[0]) != (a[1] == b[1]))
}

impl BrepBody {
    /// Ordered local XY corners in metres. No fitting, snapping or side cuts.
    /// With one existing axis-aligned rectangular opening, allow a second
    /// one if both have clearance. No additional openings or mixed voids.
    /// The shell, both caps and every previous boundary keep their handles.
    pub fn open_rect_through(
        &self,
        face_id: &str,
        [x0, y0]: [f64; 2],
        [x1, y1]: [f64; 2],
    ) -> Result<Self> {
        if face_id != self.top_face_id() {
            return Err(if self.0.faces.iter().any(|f| f.id == face_id) {
                UnsupportedGeometry
            } else {
                PrismError::UnknownFace
            });
        }
        let wall = self.trace()?;
        let prior = match wall.top_rings() {
            [_] => None,
            [outer, inner] if axis_aligned_rectangle(inner) => Some((outer, inner)),
            _ => return Err(UnsupportedGeometry),
        };
        if ![x0, y0, x1, y1, x1 - x0, y1 - y0]
            .iter()
            .all(|v| v.is_finite())
            || x1 - x0 <= TOL
            || y1 - y0 <= TOL
        {
            return Err(PrismError::InvalidProfile);
        }

        let rect = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        if let Some((outer, inner)) = prior {
            // Use the existing section predicate, which also rejects tangent
            // or nested voids. Report a bad request, not a damaged archive.
            if !valid_projection(&[outer.clone(), inner.clone(), rect.to_vec()]) {
                return Err(PrismError::InvalidProfile);
            }
        }

        // A temporary certified rectangular insert supplies paired, closed
        // boundary cycles. It is never an additional document body.
        let plug = Self::create_profile(
            self.shell_id(),
            &rect,
            None,
            wall.height,
            self.placement(),
        )?;
        let section = plug.trace()?;
        let occupied = classify(&self.0, &wall.vertices);
        let mut fresh = (0..)
            .map(|n| format!("{}/opening/{n}", self.shell_id()))
            .filter(|id| !occupied.contains_key(id.as_str()));
        let mut names = BTreeMap::new();
        for (id, (kind, span)) in classify(&plug.0, &section.vertices) {
            // Identify supports from edge connectivity, not coordinates,
            // generated face names or storage slots. All other IDs are new.
            let target = match kind {
                Entity::Shell => self.shell_id().to_owned(),
                Entity::Face if span != Span::Both => {
                    let mut caps = occupied.iter().filter(|(_, row)| **row == (kind, span));
                    let (&cap, _) = caps.next().ok_or(InvalidShell)?;
                    if caps.next().is_some() {
                        return Err(InvalidShell);
                    }
                    cap.to_owned()
                }
                _ => fresh.next().ok_or(InvalidShell)?,
            };
            names.insert(id, target);
        }
        let mut insert = plug
            .section(&section.vertices, wall.height, self.placement(), names)?
            .0;
        // Reverse every use AND successor. Twins stay paired as the insert's
        // exterior becomes the cavity and each cap perimeter becomes a hole.
        let preceding: BTreeMap<_, _> = insert
            .coedges
            .iter()
            .map(|c| (c.next.clone(), c.id.clone()))
            .collect();
        for c in &mut insert.coedges {
            c.reversed = !c.reversed;
            c.next.clone_from(&preceding[&c.id]);
        }
        let mut result = self.0.clone();
        for face in insert.faces {
            if let Some(cap) = result.faces.iter_mut().find(|f| f.id == face.id) {
                let [lid] = face.loops.as_slice() else {
                    return Err(InvalidShell);
                };
                let rim = insert
                    .loops
                    .iter_mut()
                    .find(|r| &r.id == lid)
                    .ok_or(InvalidShell)?;
                rim.inner = true;
                cap.loops.push(lid.clone());
            } else {
                result.shell.faces.push(face.id.clone());
                result.faces.push(face);
            }
        }
        result.vertices.extend(insert.vertices);
        result.edges.extend(insert.edges);
        result.coedges.extend(insert.coedges);
        result.loops.extend(insert.loops);

        // Full pierced-section certification proves strict containment (also
        // on concave exteriors), cap winding, adjacency and frame precision.
        let cut = Self::try_from(result)?;
        cut.display()?;
        Ok(cut)
    }
}
