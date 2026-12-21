//! Straight extrusion with strictly contained, disjoint through openings. The only saved geometry is
//! a single canonical topology graph. Legacy v4 reads one opening only.
use super::*;
use crate::planar_display_trim::{bridge_hole, ear_clip_impl, merge_hole};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "Stored")]
pub struct PiercedPrism {
    shell_id: String,
    solid: BrepSolid,
}

impl TryFrom<Stored> for PiercedPrism {
    type Error = NurbsError;
    fn try_from(s: Stored) -> NurbsResult<Self> {
        if !valid_shell_id(&s.shell_id)
            || !s.solid.closed
            || s.solid.faces.first().is_none_or(|cap| cap.loops.len() != 2)
            || certified_volume(&s.solid.faces, TOL).is_none()
        {
            return Err(invalid("uncertified pierced prism"));
        }
        Ok(Self {
            shell_id: s.shell_id,
            solid: s.solid,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PiercedTopology {
    pub shell_id: String,
    pub faces: Vec<PiercedFace>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PiercedFace {
    pub face_id: String,
    pub loops: Vec<LoopIds>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LoopIds {
    pub loop_id: String,
    pub edge_ids: Vec<String>,
}

impl From<ProfileFace> for LoopIds {
    fn from(f: ProfileFace) -> Self {
        Self {
            loop_id: f.loop_id,
            edge_ids: f.edge_ids,
        }
    }
}

struct Section {
    outer: Vec<XY>,
    holes: Vec<Vec<XY>>,
    volume: f64,
}

fn edges(p: &[XY]) -> impl Iterator<Item = (XY, XY)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

// For pairwise-disjoint simple rings a single half-open ray crossing
// count proves containment. Any contact or near-touch fails first.
fn inside(point: XY, ring: &[XY]) -> bool {
    let mut odd = false;
    for (a, b) in edges(ring) {
        if (a[1] > point[1]) != (b[1] > point[1]) && (uv_cross(a, b, point) > 0.) == (b[1] > a[1]) {
            odd = !odd;
        }
    }
    odd
}

pub(in crate::brep) const MAX_HOLES: usize = 2;
fn section<'a>(
    outer: &[XY],
    holes: impl ExactSizeIterator<Item = &'a [XY]>,
    h: f64,
    tol: f64,
) -> Option<Section> {
    if !(1..=MAX_HOLES).contains(&holes.len()) {
        return None;
    }
    let (outer, full) = checked_ring(outer, h, tol)?;
    let span = outer
        .iter()
        .map(|p| (p[0] - outer[0][0]).hypot(p[1] - outer[0][1]))
        .fold(0., f64::max);
    let eps = tol.max(128. * f64::EPSILON * span);
    let disjoint = |a: &[XY], b: &[XY]| {
        edges(a).all(|(x, y)| edges(b).all(|(z, w)| separated(x, y, z, w, eps)))
    };
    let mut accepted: Vec<(Vec<XY>, f64)> = Vec::new();
    let mut count = outer.len();
    for points in holes {
        let (mut hole, volume) = checked_ring(points, h, tol)?;
        count += hole.len();
        if count > 2 * MAX_SIDES || !disjoint(&outer, &hole) || !inside(hole[0], &outer) {
            return None;
        }
        for (other, _) in &accepted {
            if !disjoint(other, &hole) || inside(hole[0], other) || inside(other[0], &hole) {
                return None;
            }
        }
        hole[1..].reverse(); // inward-facing wall normals
        accepted.push((hole, volume));
    }
    // Deterministic seeds only at construction. Saved handles and coedge
    // seams are read from the graph, not inferred from this sort order.
    accepted.sort_by(|(a, _), (b, _)| {
        a[0][0]
            .total_cmp(&b[0][0])
            .then(a[0][1].total_cmp(&b[0][1]))
    });
    let mut volume = full;
    let mut holes = Vec::new();
    for (ring, void) in accepted {
        let next = volume - void;
        if next <= eps * span * h || next >= volume {
            return None;
        }
        holes.push(ring);
        volume = next;
    }
    Some(Section {
        outer,
        holes,
        volume,
    })
}

/// Validate a projected cap without making it authoritative. A narrow
/// opening may collapse even if every individual edge is long.
pub(in crate::brep) fn valid_projection(loops: &[Vec<XY>]) -> bool {
    match loops {
        [outer] => checked_ring(outer, 1., TOL).is_some(),
        [outer, holes @ ..] => section(outer, holes.iter().map(Vec::as_slice), 1., TOL).is_some(),
        _ => false,
    }
}

fn extract(faces: &[BrepFace]) -> Option<SectionInput> {
    let top = faces.first()?;
    if !(2..=MAX_HOLES + 1).contains(&top.loops.len())
        || top.uv_loops.len() != top.loops.len()
        || top.loops.iter().any(|l| l.edges.len() > MAX_SIDES)
        || faces.len() != top.loops.iter().map(|l| l.edges.len()).sum::<usize>() + 2
    {
        return None;
    }
    let [outer, holes @ ..] = top.loops.as_slice() else {
        return None;
    };
    let h = outer.edges.first()?.curve.control_points.first()?.pos.z;
    Some((
        raw_xy(outer)?,
        holes.iter().map(raw_xy).collect::<Option<_>>()?,
        h,
    ))
}
type SectionInput = (Vec<XY>, Vec<Vec<XY>>, f64);

pub(in crate::brep) fn certified_volume(faces: &[BrepFace], tol: f64) -> Option<f64> {
    let (outer, holes, h) = extract(faces)?;
    let s = section(&outer, holes.iter().map(Vec::as_slice), h, tol.max(TOL))?;
    let expected = build(&s.outer, &s.holes, h).ok()?;
    (faces == expected).then_some(s.volume)
}

impl PiercedPrism {
    /// The legacy single-hole constructor and reader remain single-hole.
    pub fn create(shell_id: &str, outer: &[XY], inner: &[XY], height: f64) -> NurbsResult<Self> {
        Self::from_rings(shell_id, outer, &[inner], height)
    }

    /// Transient construction and certification only. The canonical graph
    /// is the sole archive for more than one opening.
    pub(in crate::brep) fn from_rings(
        shell_id: &str,
        outer: &[XY],
        holes: &[&[XY]],
        height: f64,
    ) -> NurbsResult<Self> {
        if !valid_shell_id(shell_id) {
            return Err(invalid("invalid shell ID"));
        }
        let s = section(
            without_closure(outer),
            holes.iter().copied().map(without_closure),
            height,
            TOL,
        )
        .ok_or_else(|| {
            invalid("expected disjoint, strictly contained openings and positive height")
        })?;
        let solid = BrepSolid::join(build(&s.outer, &s.holes, height)?, "PiercedPrism");
        if !solid.closed {
            return Err(invalid("unable to certify pierced prism"));
        }
        Ok(Self {
            shell_id: shell_id.to_owned(),
            solid,
        })
    }

    pub fn solid(&self) -> &BrepSolid {
        &self.solid
    }

    pub fn resize_top(&self, face_id: &str, distance: f64) -> NurbsResult<Self> {
        self.checked_resize_top(face_id, distance)
            .map_err(|e| invalid(&e.to_string()))
    }

    pub(in crate::brep) fn checked_resize_top(
        &self,
        face_id: &str,
        distance: f64,
    ) -> Result<Self, crate::brep::PrismError> {
        use crate::brep::PrismError::*;
        let (outer, holes, height) = extract(&self.solid.faces).ok_or(InvalidShell)?;
        let next = edited_height(&self.shell_id, face_id, height, distance, || {
            self.topology().faces.iter().any(|f| f.face_id == face_id)
        })?;
        let mut edited = Self::from_rings(
            &self.shell_id,
            &outer,
            &holes.iter().map(Vec::as_slice).collect::<Vec<_>>(),
            next,
        )
        .map_err(|_| PrecisionLoss)?;
        edited.solid.name.clone_from(&self.solid.name);
        Ok(edited)
    }

    pub fn topology(&self) -> PiercedTopology {
        let loops = &self.solid.faces[0].loops;
        let outer = ring_topology(&self.shell_id, loops[0].edges.len());

        let single = |f: ProfileFace| PiercedFace {
            face_id: f.face_id.clone(),
            loops: vec![f.into()],
        };
        let mut faces: Vec<_> = outer.faces.into_iter().map(single).collect();
        for (i, ring) in loops.iter().skip(1).enumerate() {
            let prefix = if i == 0 {
                format!("{}/hole", self.shell_id)
            } else {
                format!("{}/hole/{i}", self.shell_id)
            };
            let mut hole = ring_topology(&prefix, ring.edges.len()).faces.into_iter();
            for (cap, rim) in faces[..2].iter_mut().zip(hole.by_ref()) {
                cap.loops.push(rim.into());
            }
            faces.extend(hole.map(single));
        }
        PiercedTopology {
            shell_id: self.shell_id.clone(),
            faces,
        }
    }

    /// Indices into the directed corner list of the selected cap (outer,
    /// then inner). The bridge is temporary and never becomes a B-Rep edge.
    pub fn cap_triangles(&self, face_id: &str) -> NurbsResult<Vec<[usize; 3]>> {
        let i = if face_id == format!("{}/face/z+", self.shell_id) {
            0
        } else if face_id == format!("{}/face/z-", self.shell_id) {
            1
        } else {
            return Err(invalid("expected a cap face"));
        };
        let uv = &self.solid.faces[i].uv_loops;
        let triangles = if uv.len() == 3 {
            let mut rendered: Vec<_> = self.solid.faces[i]
                .loops
                .iter()
                .map(raw_xy)
                .collect::<Option<_>>()
                .ok_or_else(|| invalid("missing trim"))?;
            for [x, y] in rendered.iter_mut().flatten() {
                *x = *x as f32 as f64;
                // Both trim domains are positive; the bottom cap reverses Y.
                *y = (if i == 0 { *y } else { -*y }) as f32 as f64;
            }
            shared_triangles(uv, &rendered)
        } else {
            strict_triangles(uv)
        };
        triangles.ok_or_else(|| invalid("cannot safely triangulate opening"))
    }
}

// Equal-height openings on a tilted plane can differ by a few ulps
// after a world -> local round trip, changing the horizontal bridge.
// Try the exact UV proposal first. Only if it fails, try indices from
// the actual display coordinates; never replace any authoritative points.
// The directed-edge certificate is combinatorial, shared by both domains.
// Require positive triangles in the other domain as well.
fn shared_triangles(uv: &[Vec<XY>], rendered: &[Vec<XY>]) -> Option<Vec<[usize; 3]>> {
    if !uv.iter().map(Vec::len).eq(rendered.iter().map(Vec::len)) {
        return None;
    }
    let proposal = |from: &[Vec<XY>], to: &[Vec<XY>]| {
        let triangles = strict_triangles(from)?;
        let points: Vec<_> = to.iter().flatten().copied().collect();
        triangles
            .iter()
            .all(|&[a, b, c]| {
                let signed = uv_cross(points[a], points[b], points[c]);
                signed.is_finite() && signed > 0.
            })
            .then_some(triangles)
    };
    proposal(uv, rendered)
        .or_else(|| proposal(rendered, uv))
        .or_else(|| {
            // Stacked windows may compete for the same horizontal bridge.
            // A quarter-turn changes only the ray, not winding or vertex order.
            let vertical: Vec<_> = rendered
                .iter()
                .map(|ring| ring.iter().map(|&[x, y]| [-y, x]).collect())
                .collect();
            proposal(&vertical, uv)
        })
}

// Every triangle must be positive and their directed boundary sum must be
// exactly the oriented trim loops. This rules out gaps, folds and hole filling
// even if the bridge proposal was poor. There is no fallback fan.
fn strict_triangles(loops: &[Vec<XY>]) -> Option<Vec<[usize; 3]>> {
    let (outer, holes) = loops.split_first()?;
    let mut merged = outer.clone();
    let mut order: Vec<_> = holes.iter().collect();
    let right = |p: &[XY]| p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
    order.sort_by(|a, b| right(b).total_cmp(&right(a)));
    for hole in order {
        let (a, b) = bridge_hole(&merged, hole)?;
        merge_hole(&mut merged, hole, a, b);
    }
    triangulate_candidate(loops, &merged)
}
fn triangulate_candidate(loops: &[Vec<XY>], merged: &[XY]) -> Option<Vec<[usize; 3]>> {
    let (_, holes) = loops.split_first()?;
    let points: Vec<_> = loops.iter().flatten().copied().collect();
    let indices: Vec<_> = merged
        .iter()
        .map(|p| points.iter().position(|q| q == p))
        .collect::<Option<_>>()?;
    let mut triangles = ear_clip_impl(merged, true);
    if triangles.len() + 2 != points.len() + 2 * holes.len() {
        return None;
    }
    let mut directed = BTreeSet::new();
    for tri in &mut triangles {
        *tri = tri.map(|i| indices[i]);
        let [a, b, c] = *tri;
        if uv_cross(points[a], points[b], points[c]) <= 0. {
            return None;
        }
        for edge in [(a, b), (b, c), (c, a)] {
            if !directed.insert(edge) {
                return None;
            }
        }
    }
    let mut start = 0;
    for ring in loops {
        let len = ring.len();
        for i in 0..len {
            if !directed.remove(&(start + i, start + (i + 1) % len)) {
                return None;
            }
        }
        start += len;
    }
    directed
        .iter()
        .all(|&(i, j)| directed.contains(&(j, i)))
        .then_some(triangles)
}

#[cfg(test)]
mod tests;
