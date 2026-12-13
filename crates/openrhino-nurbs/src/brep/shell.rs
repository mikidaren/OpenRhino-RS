//! Conservative G2 certificate for untrimmed, convex planar quad shells.
//! Never infer a watertight boundary from the number of faces or a mesh.
use super::{BrepFace, BrepSolid, Vec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShellCheck {
    /// Direct f64 boundary integral; no tessellation or vertex welding.
    Valid {
        volume: f64,
    },
    Invalid {
        face: usize,
        edge: Option<usize>,
        reason: &'static str,
    },
    Unknown {
        face: usize,
        reason: &'static str,
    },
}

impl BrepSolid {
    /// Recheck actual faces, including after deserialization. Face and edge
    /// indices are zero-based (face 0 is the insertion point for empty input).
    /// Tolerance is a length in model units, not permission to heal a gap.
    pub fn check_shell(&self, tolerance: f64) -> ShellCheck {
        check(&self.faces, tolerance)
    }
}

pub(super) fn check(faces: &[BrepFace], tol: f64) -> ShellCheck {
    use ShellCheck::*;
    let unknown = |face, reason| Unknown { face, reason };
    let bad = |face, edge, reason| Invalid { face, edge, reason };
    if faces.is_empty() {
        return bad(0, None, "empty shell");
    }
    if !tol.is_finite() || tol <= 0.0 || faces.len() > 512 {
        return unknown(0, "invalid tolerance or shell exceeds convex check budget");
    }
    let mut points: Vec<Vec3> = Vec::new();
    let mut polygons = Vec::new();
    let mut unique = BTreeSet::new();
    let mut edges = BTreeMap::new();
    for (i, f) in faces.iter().enumerate() {
        let s = &f.surface;
        if !f.uv_loops.is_empty()
            || f.loops.len() != 1
            || (s.degree_u, s.degree_v, s.num_u, s.num_v) != (1, 1, 2, 2)
            || s.control_points.len() != 4
            || s.knots_u != [0., 0., 1., 1.]
            || s.knots_v != [0., 0., 1., 1.]
        {
            return unknown(
                i,
                "trimmed, curved or periodic boundary needs exact seam checks",
            );
        }
        let boundary = &f.loops[0];
        if !boundary.closed || boundary.edges.len() != 4 {
            return bad(i, None, "missing or open boundary");
        }
        let corners = [0, 2, 3, 1].map(|j| s.control_points[j].pos);
        if s.control_points
            .iter()
            .any(|p| !p.pos.length().is_finite() || p.weight != 1.)
        {
            return unknown(i, "unsupported control point or weight");
        }
        let mut ids = [0; 4];
        for j in 0..4 {
            let e = &boundary.edges[j];
            let c = &e.curve;
            if c.degree != 1
                || c.control_points.len() != 2
                || c.closed
                || c.knots != [0., 0., 1., 1.]
                || c.control_points.iter().any(|p| p.weight != 1.)
                || c.control_points[e.reversed as usize].pos != corners[j]
                || c.control_points[(!e.reversed) as usize].pos != corners[(j + 1) % 4]
            {
                return unknown(i, "3D edge differs from natural boundary");
            }
            let p = corners[j];
            let mut id = points.len();
            for (k, &q) in points.iter().enumerate() {
                if p == q {
                    id = k;
                    break;
                }
                if p.distance(q) <= tol {
                    return unknown(i, "ambiguous near-coincident vertices");
                }
            }
            if id == points.len() {
                points.push(p);
            }
            ids[j] = id;
        }
        let mut key = ids;
        key.sort_unstable();
        if key.windows(2).any(|x| x[0] == x[1]) {
            return bad(i, None, "collapsed face");
        }
        if !unique.insert(key) {
            return bad(i, None, "duplicate face");
        }
        if f.reversed {
            ids.swap(1, 3);
        }
        for j in 0..4 {
            let (a, b) = (ids[j], ids[(j + 1) % 4]);
            let edge = if f.reversed { 3 - j } else { j };
            edges
                .entry((a.min(b), a.max(b)))
                .or_insert_with(Vec::new)
                .push((i, edge, a < b));
        }
        polygons.push(ids);
    }
    let mut neighbors = vec![Vec::new(); faces.len()];
    for incidents in edges.values() {
        let (i, j, dir) = incidents[0];
        if incidents.len() != 2 {
            return bad(
                i,
                Some(j),
                if incidents.len() == 1 {
                    "naked edge"
                } else {
                    "non-manifold edge"
                },
            );
        }
        let (k, _, other) = incidents[1];
        if dir == other {
            return bad(i, Some(j), "inconsistent winding");
        }
        neighbors[i].push(k);
        neighbors[k].push(i);
    }
    let mut pending = vec![0];
    let mut seen = vec![false; faces.len()];
    while let Some(i) = pending.pop() {
        if !seen[i] {
            seen[i] = true;
            pending.extend(neighbors[i].iter().copied());
        }
    }
    if let Some(i) = seen.iter().position(|&b| !b) {
        return bad(i, None, "disconnected shells");
    }
    // Strict supporting planes rule out folds and intersecting faces.
    // Exact planarity required: a tolerance-sized warp is not a flat quad.
    let origin = points[0];
    let mut six_volume = 0.;
    for (i, ids) in polygons.iter().enumerate() {
        let p = ids.map(|id| points[id]);
        let [a, b, c, d] = p;
        let n = b.sub(a).cross(c.sub(a));
        if !n.length().is_finite() || n.length() <= tol * tol || n.dot(d.sub(a)) != 0. {
            return unknown(i, "uncertain planarity or area");
        }
        let unit = n.scale(1. / n.length());
        for j in 0..4 {
            let e = p[(j + 1) % 4].sub(p[j]);
            let next = p[(j + 2) % 4].sub(p[(j + 1) % 4]);
            if !(unit.dot(e.cross(next)) > tol * e.length()) {
                return bad(i, Some(j), "folded or degenerate quad");
            }
        }
        for (k, &q) in points.iter().enumerate() {
            if !ids.contains(&k) && !(unit.dot(q.sub(a)) < -tol) {
                return unknown(i, "cannot certify convex outward orientation");
            }
        }
        six_volume += a.sub(origin).dot(n.add(c.sub(a).cross(d.sub(a))));
    }
    if !six_volume.is_finite() || six_volume <= 0. {
        return unknown(0, "unstable volume");
    }
    Valid {
        volume: six_volume / 6.,
    }
}

#[cfg(test)]
mod g2 {
    use super::{BrepSolid, ShellCheck::*, Vec3};
    fn block(x: f64) -> BrepSolid {
        BrepSolid::box_solid(Vec3::new(x, 0., 0.), 1., 2., 3.)
    }

    #[test]
    fn exact_translated_box() {
        let s = BrepSolid::join(block(100000000.).faces, "box");
        assert!(s.closed);
        assert_eq!(s.volume(), 6.);
        assert_eq!(s.check_shell(1e-9), Valid { volume: 6. });
    }

    #[test]
    fn missing_duplicate_and_flipped() {
        let mut f = block(0.).faces;
        let last = f.pop().unwrap();
        let open = BrepSolid::join(f.clone(), "open");
        assert!(!open.closed && open.volume().is_nan());
        let props = crate::brep_analysis::brep_mass_properties(&open, 2, 2);
        assert!(props.area > 0. && props.volume.is_nan() && props.centroid.x.is_nan());
        assert!(matches!(
            open.check_shell(1e-9),
            Invalid {
                reason: "naked edge",
                ..
            }
        ));
        f.push(last);
        f.push(f[0].clone());
        let dup = BrepSolid::join(f.clone(), "duplicated");
        assert!(!dup.closed);
        assert!(matches!(
            dup.check_shell(1e-9),
            Invalid {
                reason: "duplicate face",
                ..
            }
        ));
        f.pop();
        f[2].reversed = true;
        let flipped = BrepSolid::join(f, "flipped");
        assert!(matches!(
            flipped.check_shell(1e-9),
            Invalid {
                reason: "inconsistent winding",
                ..
            }
        ));
    }

    #[test]
    fn four_sheets_and_two_boxes() {
        let detached = BrepSolid::join(
            (0..4)
                .map(|i| block(3. * i as f64).faces.remove(0))
                .collect(),
            "sheets",
        );
        assert!(!detached.closed);
        assert!(matches!(detached.check_shell(1e-9), Invalid { .. }));
        let mut f = block(0.).faces;
        f.extend(block(2.).faces);
        let pair = BrepSolid::join(f, "two boxes");
        assert!(!pair.closed);
        assert!(matches!(
            pair.check_shell(1e-9),
            Invalid {
                reason: "disconnected shells",
                ..
            }
        ));
    }

    #[test]
    fn periodic_seams_not_certified_from_chords() {
        let torus = BrepSolid::torus(Vec3::zero(), 4., 1.);
        let joined = BrepSolid::join(torus.faces, "torus");
        assert!(!joined.closed);
        assert!(matches!(joined.check_shell(1e-9), Unknown { face: 0, .. }));
    }

    #[test]
    fn sub_tolerance_gap_is_not_healed() {
        let mut b = block(0.);
        b.faces[0] = block(1e-10).faces.remove(0);
        let gap = BrepSolid::join(b.faces, "gap");
        assert!(!gap.closed);
        assert!(matches!(gap.check_shell(1e-9), Unknown { .. }));
    }

    #[test]
    fn edge_shared_by_four_faces() {
        let mut faces = block(0.).faces;
        faces.extend(BrepSolid::box_solid(Vec3::new(1., 2., 0.), 1., 2., 3.).faces);
        let joined = BrepSolid::join(faces, "edge contact");
        assert!(!joined.closed);
        assert!(matches!(
            joined.check_shell(1e-9),
            Invalid {
                reason: "non-manifold edge",
                ..
            }
        ));
    }

    #[test]
    fn stale_closed_flag_is_not_a_certificate() {
        let mut solid = block(0.);
        solid.faces.pop();
        assert!(solid.closed && solid.volume().is_nan());
    }
}
