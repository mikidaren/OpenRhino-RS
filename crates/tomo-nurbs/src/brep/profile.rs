//! Exact boundary for one simple XY polygon extruded from zero to a
//! positive local height. The two trimmed caps are each one face, including
//! at concave corners. No mesh, tessellation or duplicate profile is stored.

use super::prism::{valid_shell_id, TOL};
use super::{ruled_wall, BrepFace, BrepSolid, TrimLoop};
use crate::planar_display_trim::{uv_cross, uv_signed_area};
use crate::{NurbsCurve, NurbsError, NurbsResult};
use tomo_geom::Vec3;
use serde::{Deserialize, Serialize};

pub mod pierced;

const MAX_SIDES: usize = 128;
type XY = [f64; 2];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "Stored")]
pub struct ProfilePrism {
    shell_id: String,
    solid: BrepSolid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Stored {
    shell_id: String,
    solid: BrepSolid,
}

impl TryFrom<Stored> for ProfilePrism {
    type Error = NurbsError;
    fn try_from(s: Stored) -> NurbsResult<Self> {
        if !valid_shell_id(&s.shell_id)
            || !s.solid.closed
            || certified_volume(&s.solid.faces, TOL).is_none()
        {
            return Err(invalid("uncertified profile prism"));
        }
        Ok(Self {
            shell_id: s.shell_id,
            solid: s.solid,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProfileTopology {
    pub shell_id: String,
    /// In the same order as the certified B-Rep faces.
    pub faces: Vec<ProfileFace>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProfileFace {
    pub face_id: String,
    pub loop_id: String,
    /// Traversal order of the single outer loop. Each ID occurs twice
    /// on the shell with opposite directed endpoints.
    pub edge_ids: Vec<String>,
}

fn invalid(msg: &str) -> NurbsError {
    NurbsError::Invalid(msg.into())
}

impl ProfilePrism {
    /// Metres. Accept 3..=128 vertices, with an optional exact closing
    /// sample. Normalize winding and seam once; never weld a near miss.
    pub fn create(shell_id: &str, ring: &[XY], height: f64) -> NurbsResult<Self> {
        if !valid_shell_id(shell_id) {
            return Err(invalid("invalid shell ID"));
        }
        let (rim, _) = checked_ring(without_closure(ring), height, TOL)
            .ok_or_else(|| invalid("invalid or ambiguous closed profile or height"))?;
        let solid = BrepSolid::join(build(&rim, &[], height)?, "ProfilePrism");
        if !solid.closed {
            return Err(invalid("unable to certify profile prism"));
        }
        Ok(Self {
            shell_id: shell_id.to_owned(),
            solid,
        })
    }

    pub fn solid(&self) -> &BrepSolid {
        &self.solid
    }

    /// A positive signed distance raises the top. Profile edits, side faces,
    /// inner loops and arbitrary extrude directions are not supported.
    pub fn resize_top(&self, face_id: &str, distance: f64) -> NurbsResult<Self> {
        self.checked_resize_top(face_id, distance)
            .map_err(|e| invalid(&e.to_string()))
    }

    pub(super) fn checked_resize_top(
        &self,
        face_id: &str,
        distance: f64,
    ) -> Result<Self, super::PrismError> {
        use super::PrismError::*;
        let (ring, height) = extract(&self.solid.faces).ok_or(InvalidShell)?;
        let next = edited_height(&self.shell_id, face_id, height, distance, || {
            self.topology().faces.iter().any(|f| f.face_id == face_id)
        })?;
        let mut edited = Self::create(&self.shell_id, &ring, next).map_err(|_| PrecisionLoss)?;
        edited.solid.name.clone_from(&self.solid.name);
        Ok(edited)
    }

    /// IDs refer to canonical contour segments, never triangle indices.
    pub fn topology(&self) -> ProfileTopology {
        ring_topology(&self.shell_id, self.solid.faces.len() - 2)
    }
}

fn edited_height(
    shell_id: &str,
    face_id: &str,
    height: f64,
    distance: f64,
    known_face: impl FnOnce() -> bool,
) -> Result<f64, super::PrismError> {
    use super::PrismError::*;
    if face_id != format!("{}/face/z+", shell_id) {
        return Err(if known_face() {
            UnsupportedGeometry
        } else {
            UnknownFace
        });
    }
    checked_height(height, distance)
}

pub(super) fn checked_height(height: f64, distance: f64) -> Result<f64, super::PrismError> {
    use super::PrismError::*;
    if !distance.is_finite() || distance.abs() <= TOL {
        return Err(InvalidDistance);
    }
    let next = height + distance;
    if next <= TOL {
        return Err(WouldCollapse);
    }
    if !next.is_finite() || ((next - height) - distance).abs() > TOL {
        return Err(PrecisionLoss);
    }
    Ok(next)
}

fn ring_topology(s: &str, n: usize) -> ProfileTopology {
    let face = |role: &str, edge_ids| ProfileFace {
        face_id: format!("{s}/face/{role}"),
        loop_id: format!("{s}/loop/{role}"),
        edge_ids,
    };
    let edge = |role: &str, i: usize| format!("{s}/edge/{role}/{i}");
    let mut faces = vec![
        face("z+", (0..n).map(|i| edge("z+", i)).collect()),
        face("z-", (0..n).rev().map(|i| edge("z-", i)).collect()),
    ];
    for i in 0..n {
        faces.push(face(
            &format!("wall/{i}"),
            vec![
                edge("z-", i),
                edge("rise", (i + 1) % n),
                edge("z+", i),
                edge("rise", i),
            ],
        ));
    }
    ProfileTopology {
        shell_id: s.to_owned(),
        faces,
    }
}

fn without_closure(ring: &[XY]) -> &[XY] {
    if ring.len() > 1 && ring.first() == ring.last() {
        &ring[..ring.len() - 1]
    } else {
        ring
    }
}

// Separating axis test for two non-adjacent segments. Ambiguous near
// contact counts as an intersection; neither endpoint is ever moved.
fn separated(a: XY, b: XY, c: XY, d: XY, tol: f64) -> bool {
    for k in 0..2 {
        if a[k].max(b[k]) + tol < c[k].min(d[k]) || c[k].max(d[k]) + tol < a[k].min(b[k]) {
            return true;
        }
    }
    let outside = |a: XY, b: XY, c: XY, d: XY| {
        let margin = tol * (b[0] - a[0]).hypot(b[1] - a[1]);
        let (s, t) = (uv_cross(a, b, c), uv_cross(a, b, d));
        s.min(t) > margin || s.max(t) < -margin
    };
    outside(a, b, c, d) || outside(c, d, a, b)
}

fn checked_ring(points: &[XY], h: f64, tol: f64) -> Option<(Vec<XY>, f64)> {
    let n = points.len();
    if !(3..=MAX_SIDES).contains(&n)
        || !h.is_finite()
        || h <= tol
        || points
            .iter()
            .any(|&[x, y]| !Vec3::new(x, y, h).length().is_finite())
    {
        return None;
    }
    let mut p = points.to_vec();
    // JS and JSON may spell negative zero as zero; it must not change the seam.
    for v in p.iter_mut().flatten() {
        if *v == 0. {
            *v = 0.;
        }
    }
    let start = p
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])))?
        .0;
    p.rotate_left(start);
    let q: Vec<_> = p.iter().map(|a| [a[0] - p[0][0], a[1] - p[0][1]]).collect();
    let span = q.iter().flatten().fold(0_f64, |m, x| m.max(x.abs()));
    let eps = tol.max(128. * f64::EPSILON * span);
    let area = uv_signed_area(&q);
    if !area.is_finite() || area.abs() <= eps * span || !(area * h).is_finite() {
        return None;
    }
    for i in 0..n {
        let (a, b, c) = (q[i], q[(i + 1) % n], q[(i + 2) % n]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let next_len = (c[0] - b[0]).hypot(c[1] - b[1]);
        if len <= eps || uv_cross(a, b, c).abs() <= eps * len.max(next_len) {
            return None;
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if !separated(a, b, q[j], q[(j + 1) % n], eps) {
                return None;
            }
        }
    }
    if area < 0. {
        p[1..].reverse();
    }
    Some((p, area.abs() * h))
}

fn build(ring: &[XY], holes: &[Vec<XY>], height: f64) -> NurbsResult<Vec<BrepFace>> {
    let mut bounds = super::BoundingBox::empty();
    for &[x, y] in ring {
        bounds.expand(Vec3::new(x, y, 0.))
    }
    let (a, b) = (bounds.min, bounds.max);
    let cap = |z: f64, up: bool| -> NurbsResult<BrepFace> {
        let (y0, y1) = if up { (a.y, b.y) } else { (b.y, a.y) };
        let row = |y| NurbsCurve::line(Vec3::new(a.x, y, z), Vec3::new(b.x, y, z));
        let surface = ruled_wall(&row(y1), &row(y0))?;
        let trim = |ring: &[XY]| {
            let mut points: Vec<_> = ring.iter().map(|&[x, y]| Vec3::new(x, y, z)).collect();
            if !up {
                points[1..].reverse();
            }
            let uv = points
                .iter()
                .map(|p| [(p.x - a.x) / (b.x - a.x), (p.y - y0) / (y1 - y0)])
                .collect();
            // Use the exact same endpoints as the walls, not rounded UV evaluations.
            (TrimLoop::from_points(points), uv)
        };
        let (loops, uv_loops) = std::iter::once(ring)
            .chain(holes.iter().map(Vec::as_slice))
            .map(trim)
            .unzip();
        Ok(BrepFace {
            surface,
            loops,
            reversed: false,
            uv_loops,
        })
    };
    let mut faces = vec![cap(height, true)?, cap(0., false)?];
    for ring in std::iter::once(ring).chain(holes.iter().map(Vec::as_slice)) {
        for i in 0..ring.len() {
            let ([x, y], [u, v]) = (ring[i], ring[(i + 1) % ring.len()]);
            let row = |z| NurbsCurve::line(Vec3::new(x, y, z), Vec3::new(u, v, z));
            faces.push(BrepFace::new(ruled_wall(&row(height), &row(0.))?));
        }
    }
    Ok(faces)
}

// Read raw control points without evaluating untrusted splines.
fn extract(faces: &[BrepFace]) -> Option<(Vec<XY>, f64)> {
    let top = faces.first()?;
    if top.uv_loops.len() != 1 || !(5..=MAX_SIDES + 2).contains(&faces.len()) {
        return None;
    }
    let edges = &top.loops.first()?.edges;
    if edges.len() != faces.len() - 2 {
        return None;
    }
    let h = edges.first()?.curve.control_points.first()?.pos.z;
    Some((raw_xy(&top.loops[0])?, h))
}

fn raw_xy(boundary: &TrimLoop) -> Option<Vec<XY>> {
    boundary
        .edges
        .iter()
        .map(|edge| {
            let p = edge.curve.control_points.first()?.pos;
            Some([p.x, p.y])
        })
        .collect()
}

/// Strict replay from the top ring proves the two opposed caps, every
/// directed seam and each ruled wall. Exact face equality includes trims,
/// knots, weights, ordering and flags. Never certify a general trimmed shell.
pub(super) fn certified_volume(faces: &[BrepFace], tol: f64) -> Option<f64> {
    let (points, h) = extract(faces)?;
    let (ring, volume) = checked_ring(&points, h, tol.max(TOL))?;
    let expected = build(&ring, &[], h).ok()?;
    (faces == expected).then_some(volume)
}

#[cfg(test)]
mod tests;
