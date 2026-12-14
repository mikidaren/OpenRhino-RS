//! A straight prism with one through opening. The only saved geometry is
//! the same B-Rep as ProfilePrism. Its two-loop certificate is deliberately
//! separate so the single-loop protocol cannot load or edit this shape.
use super::*;
use crate::brep::{bridge_hole, ear_clip_impl, merge_hole};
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
    inner: Vec<XY>,
    volume: f64,
}

fn edges(p: &[XY]) -> impl Iterator<Item = (XY, XY)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

fn section(outer: &[XY], inner: &[XY], h: f64, tol: f64) -> Option<Section> {
    let (outer, full) = checked_ring(outer, h, tol)?;
    let (mut inner, void) = checked_ring(inner, h, tol)?;
    let volume = full - void;
    let span = outer
        .iter()
        .map(|p| (p[0] - outer[0][0]).hypot(p[1] - outer[0][1]))
        .fold(0., f64::max);
    let eps = tol.max(128. * f64::EPSILON * span);
    if volume <= eps * span * h || volume >= full {
        return None;
    }
    // Both loops are already simple. Once their boundaries are proven
    // disjoint, one odd crossing count proves containment of the whole hole,
    // including at concave corners. Count vertices on a half-open interval.
    let p = inner[0];
    let mut inside = false;
    for (a, b) in edges(&outer) {
        if edges(&inner).any(|(c, d)| !separated(a, b, c, d, eps)) {
            return None;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) && (uv_cross(a, b, p) > 0.) == (b[1] > a[1]) {
            inside = !inside;
        }
    }
    // Clockwise top trim orients the corresponding ruled walls into the void.
    inner[1..].reverse();
    inside.then_some(Section {
        outer,
        inner,
        volume,
    })
}

/// Validate a projected cap without making it authoritative. A narrow
/// opening may collapse even if every individual edge is long.
pub(in crate::brep) fn valid_projection(loops: &[Vec<XY>]) -> bool {
    match loops {
        [outer] => checked_ring(outer, 1., TOL).is_some(),
        [outer, inner] => section(outer, inner, 1., TOL).is_some(),
        _ => false,
    }
}

fn extract(faces: &[BrepFace]) -> Option<(Vec<XY>, Vec<XY>, f64)> {
    let top = faces.first()?;
    let [outer, inner] = top.loops.as_slice() else {
        return None;
    };
    if top.uv_loops.len() != 2
        || outer.edges.len() > MAX_SIDES
        || inner.edges.len() > MAX_SIDES
        || faces.len() != outer.edges.len() + inner.edges.len() + 2
    {
        return None;
    }
    let h = outer.edges.first()?.curve.control_points.first()?.pos.z;
    Some((raw_xy(outer)?, raw_xy(inner)?, h))
}

pub(in crate::brep) fn certified_volume(faces: &[BrepFace], tol: f64) -> Option<f64> {
    let (outer, inner, h) = extract(faces)?;
    let s = section(&outer, &inner, h, tol.max(TOL))?;
    let expected = build(&s.outer, Some(&s.inner), h).ok()?;
    (faces == expected).then_some(s.volume)
}

impl PiercedPrism {
    /// Cyclic XY rings in metres, with optional exact closing samples.
    pub fn create(shell_id: &str, outer: &[XY], inner: &[XY], height: f64) -> NurbsResult<Self> {
        if !valid_shell_id(shell_id) {
            return Err(invalid("invalid shell ID"));
        }
        let s = section(without_closure(outer), without_closure(inner), height, TOL).ok_or_else(
            || invalid("expected one strictly contained opening and positive height"),
        )?;
        let solid = BrepSolid::join(build(&s.outer, Some(&s.inner), height)?, "PiercedPrism");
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
        let (outer, inner, height) = extract(&self.solid.faces).ok_or(InvalidShell)?;
        let next = edited_height(&self.shell_id, face_id, height, distance, || {
            self.topology().faces.iter().any(|f| f.face_id == face_id)
        })?;
        let mut edited =
            Self::create(&self.shell_id, &outer, &inner, next).map_err(|_| PrecisionLoss)?;
        edited.solid.name.clone_from(&self.solid.name);
        Ok(edited)
    }

    pub fn topology(&self) -> PiercedTopology {
        let loops = &self.solid.faces[0].loops;
        let outer = ring_topology(&self.shell_id, loops[0].edges.len());
        let inner = ring_topology(&format!("{}/hole", self.shell_id), loops[1].edges.len());
        let single = |f: ProfileFace| PiercedFace {
            face_id: f.face_id.clone(),
            loops: vec![f.into()],
        };
        let mut faces: Vec<_> = outer.faces.into_iter().map(single).collect();
        let mut hole = inner.faces.into_iter();
        for (cap, rim) in faces[..2].iter_mut().zip(hole.by_ref()) {
            cap.loops.push(rim.into());
        }
        faces.extend(hole.map(single));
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
        strict_triangles(&uv[0], &uv[1]).ok_or_else(|| invalid("cannot safely triangulate opening"))
    }
}

// Every triangle must be positive and their directed boundary sum must be
// exactly the two trim loops. This rules out gaps, folds and hole filling
// even if the bridge proposal was poor. There is no fallback fan.
fn strict_triangles(outer: &[XY], inner: &[XY]) -> Option<Vec<[usize; 3]>> {
    let (a, b) = bridge_hole(outer, inner)?;
    let mut merged = outer.to_vec();
    merge_hole(&mut merged, inner, a, b);
    let points: Vec<_> = outer.iter().chain(inner).copied().collect();
    let indices: Vec<_> = merged
        .iter()
        .map(|p| points.iter().position(|q| q == p))
        .collect::<Option<_>>()?;
    let mut triangles = ear_clip_impl(&merged, true);
    if triangles.len() != points.len() {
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
    for (start, len) in [(0, outer.len()), (outer.len(), inner.len())] {
        for i in 0..len {
            if !directed.remove(&(start + i, start + (i + 1) % len)) {
                return None;
            }
        }
    }
    directed
        .iter()
        .all(|&(i, j)| directed.contains(&(j, i)))
        .then_some(triangles)
}

#[cfg(test)]
mod tests;
