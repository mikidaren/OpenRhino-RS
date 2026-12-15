//! Conservative G2 certificate for convex planar shells and proven linear profiles.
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
    if let Some(volume) = super::profile::certified_volume(faces, tol)
        .or_else(|| super::profile::pierced::certified_volume(faces, tol))
    {
        return Valid { volume };
    }
    let mut points: Vec<Vec3> = Vec::new();
    let mut polygons = Vec::new();
    let mut unique = BTreeSet::new();
    let mut edges = BTreeMap::new();
    for (i, f) in faces.iter().enumerate() {
        let s = &f.surface;
        if !f.uv_loops.is_empty()
            || f.loops.len() != 1
            || (s.degree_u, s.degree_v, s.num_v) != (1, 1, 2)
            || !(2..=513).contains(&s.num_u)
            || s.control_points.len() != 2 * s.num_u
            || s.knots_v != [0., 0., 1., 1.]
            || s.knots_u.len() != s.num_u + 2
            || s.knots_u[..2] != [0., 0.]
            || s.knots_u[s.num_u..] != [1., 1.]
            || s.knots_u[1..=s.num_u]
                .windows(2)
                .any(|pair| !(pair[1] > pair[0]))
            || s.control_points
                .iter()
                .any(|p| !p.pos.length().is_finite() || p.weight != 1.)
        {
            return unknown(
                i,
                "trimmed, curved or periodic boundary needs exact seam checks",
            );
        }
        let boundary = &f.loops[0];
        let natural = super::boundary_edges(s);
        if !boundary.closed || boundary.edges.len() != natural.len() {
            return bad(i, None, "missing or open boundary");
        }
        for (j, (a, b)) in boundary.edges.iter().zip(&natural).enumerate() {
            if a.reversed != b.reversed || a.curve != b.curve {
                return bad(i, Some(j), "3D edge differs from natural boundary");
            }
        }
        let cp = |u: usize, v: usize| s.control_points[2 * u + v].pos;
        let (corners, fan_center) = if s.num_u == 2 {
            // The apex of a bilinear triangle collapses exactly one side.
            // Do not turn a short but nonzero missing edge into an apex.
            let q = [cp(0, 0), cp(1, 0), cp(1, 1), cp(0, 1)];
            let rim: Vec<_> = (0..4)
                .filter(|&j| q[j] != q[(j + 1) % 4])
                .map(|j| q[j])
                .collect();
            if rim.len() < 3 || natural.len() != rim.len() {
                return bad(i, None, "collapsed face");
            }
            (rim, None)
        } else {
            // The pyramid's polygonal cap is one linear fan patch, not a
            // quad. Cancel its two coincident radial seams, not the rim.
            let Some(center) = (0..2).find(|&v| (1..s.num_u).all(|u| cp(u, v) == cp(0, v))) else {
                return unknown(i, "unsupported piecewise bilinear patch");
            };
            let mut rim: Vec<_> = (0..s.num_u - 1).map(|u| cp(u, 1 - center)).collect();
            if rim.len() < 3 || rim[0] != cp(s.num_u - 1, 1 - center) || natural.len() != 3 {
                return bad(i, None, "open fan seam");
            }
            if center == 0 {
                rim.reverse();
            }
            (rim, Some(cp(0, center)))
        };
        if points.len() + corners.len() > 4096 {
            return unknown(i, "shell exceeds vertex budget");
        }
        let mut ids = Vec::with_capacity(corners.len());
        for p in corners {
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
            ids.push(id);
        }
        let mut key = ids.clone();
        key.sort_unstable();
        if key.windows(2).any(|x| x[0] == x[1]) {
            return bad(i, None, "collapsed face");
        }
        if !unique.insert(key) {
            return bad(i, None, "duplicate face");
        }
        if f.reversed {
            ids[1..].reverse();
        }
        for j in 0..ids.len() {
            let (a, b) = (ids[j], ids[(j + 1) % ids.len()]);
            let edge = if f.reversed { ids.len() - 1 - j } else { j };
            edges
                .entry((a.min(b), a.max(b)))
                .or_insert_with(Vec::new)
                .push((i, edge, a < b));
        }
        polygons.push((ids, fan_center));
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
    for (i, (ids, center)) in polygons.iter().enumerate() {
        let p: Vec<_> = ids.iter().map(|&id| points[id]).collect();
        let a = p[0];
        let n = p[1].sub(a).cross(p[2].sub(a));
        if !n.length().is_finite()
            || n.length() <= tol * tol
            || p[3..]
                .iter()
                .chain(center.iter())
                .any(|q| n.dot(q.sub(a)) != 0.)
        {
            return unknown(i, "uncertain planarity or area");
        }
        let unit = n.scale(1. / n.length());
        for j in 0..p.len() {
            let k = (j + 1) % p.len();
            let e = p[k].sub(p[j]);
            // Every other vertex must be strictly on the inside. Checking
            // only consecutive turns can accept self-crossing stars.
            for (l, q) in p.iter().chain(center.iter()).enumerate() {
                if l != j && l != k && !(unit.dot(e.cross(q.sub(p[j]))) > tol * e.length()) {
                    return bad(i, Some(j), "folded or degenerate polygon");
                }
            }
        }
        for (k, &q) in points.iter().enumerate() {
            if !ids.contains(&k) && !(unit.dot(q.sub(a)) < -tol) {
                return unknown(i, "cannot certify convex outward orientation");
            }
        }
        for pair in p[1..].windows(2) {
            six_volume += a.sub(origin).dot(pair[0].sub(a).cross(pair[1].sub(a)));
        }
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

    #[test]
    fn natural_apex_is_not_a_missing_quad_edge() {
        let apex =
            crate::surface_ops_r6::nurbs_pyramid(Vec3::zero(), 4, 2f64.sqrt(), 3., 0.).unwrap();
        let Valid { volume } = apex.check_shell(1e-9) else {
            panic!("{:?}", apex.check_shell(1e-9))
        };
        assert!((volume - 4.).abs() < 1e-12);
        assert!(BrepSolid::join(apex.faces.clone(), "pyramid").closed);
        for missing in [0, 4] {
            let mut open = apex.clone();
            open.faces.remove(missing);
            assert!(open.closed);
            assert!(matches!(
                open.check_shell(1e-9),
                Invalid {
                    reason: "naked edge",
                    ..
                }
            ));
            assert!(open.volume().is_nan());
            assert!(crate::brep_analysis::brep_mass_properties(&open, 4, 4)
                .volume
                .is_nan());
        }
        let mut damaged = block(0.);
        damaged.faces[0].loops[0].edges.pop();
        assert!(matches!(damaged.check_shell(1e-9), Invalid { face: 0, .. }));
        assert!(damaged.volume().is_nan());
    }
}
