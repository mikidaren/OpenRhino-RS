//! Exact validation subproof; extracted without geometric changes.
use super::*;

// Project onto an actual represented direction. Its exact equality to the
// candidate edge cross product is unnecessary: a certified projection gap
// separates the entire convex hull on *any* direction.
fn projected_extents(vertices: &[Vec3], origin: Vec3, axis: Vec3) -> Option<(f64, f64)> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for p in vertices {
        let mut lo: f64 = 0.;
        let mut hi: f64 = 0.;
        for (coord, center, k) in [
            (p.x, origin.x, axis.x),
            (p.y, origin.y, axis.y),
            (p.z, origin.z, axis.z),
        ] {
            let q = coord - center;
            if !q.is_finite() {
                return None;
            }
            let (a, b) = if k >= 0. {
                (q.next_down() * k, q.next_up() * k)
            } else {
                (q.next_up() * k, q.next_down() * k)
            };
            lo = (lo + a.next_down()).next_down();
            hi = (hi + b.next_up()).next_up();
        }
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        min = min.min(lo);
        max = max.max(hi);
    }
    Some((min, max))
}

// Multiple shells need a geometric relation certificate, not just positive
// volume in each connected component. Convex polyhedra may be separated
// along supporting face normals or along directions from pairs of edges.
pub(super) fn polyhedral_components(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    struct Convex {
        planes: Vec<(Vec3, Vec3)>,
        vertices: Vec<Vec3>,
        directions: Vec<Vec3>,
        area: f64,
        volume: f64,
        void: bool,
    }
    fn margin(axis: Vec3, t: f64) -> Option<f64> {
        let l1 = ((axis.x.abs() + axis.y.abs()).next_up() + axis.z.abs()).next_up();
        if !l1.is_finite() || l1 < f64::MIN_POSITIVE {
            return None;
        }
        // Each shell's edge can differ from its stored vertices by t,
        // and its lifted trim can differ from the edge by another t.
        // Reserve those four allowances before enforcing a strict gap.
        let m = ((5. * t).next_up() * l1).next_up();
        m.is_finite().then_some(m)
    }
    fn encloses(a: &Convex, b: &Convex, t: f64) -> bool {
        a.planes.iter().all(|&(origin, axis)| {
            margin(axis, t)
                .zip(projected_extents(&b.vertices, origin, axis))
                .is_some_and(|(m, (_, hi))| hi < -m)
        })
    }
    fn separates_on(a: &Convex, b: &Convex, origin: Vec3, axis: Vec3, t: f64) -> bool {
        let (Some(m), Some((alo, ahi)), Some((blo, bhi))) = (
            margin(axis, t),
            projected_extents(&a.vertices, origin, axis),
            projected_extents(&b.vertices, origin, axis),
        ) else {
            return false;
        };
        (blo - ahi).next_down() > m || (alo - bhi).next_down() > m
    }
    fn separates(a: &Convex, b: &Convex, t: f64) -> bool {
        a.planes
            .iter()
            .any(|&(origin, axis)| separates_on(a, b, origin, axis, t))
    }
    fn cross_separates(a: &Convex, b: &Convex, t: f64) -> bool {
        // Cap the cost only of the fallback. A certified face still bypasses it.
        let work = a
            .directions
            .len()
            .saturating_mul(b.directions.len())
            .saturating_mul(a.vertices.len().saturating_add(b.vertices.len()));
        if work > 2_000_000 {
            return false;
        }
        let origin = a.vertices[0];
        for u in &a.directions {
            for v in &b.directions {
                if separates_on(a, b, origin, u.cross(*v), t) {
                    return true;
                }
            }
        }
        false
    }
    let mut sections = vec![];
    for (si, fs) in a.shell_faces.iter().enumerate() {
        let shell = &b.shells[si];
        if shell.kind == ShellKind::Open {
            return Err(unsupported("intersections across multiple open sheets"));
        }
        let void = shell.kind == ShellKind::Void;
        let sense = if void { -1. } else { 1. };
        let mut all = BTreeSet::new();
        let mut segments = BTreeSet::new();
        for &i in fs {
            if !matches!(b.faces[i].surface, Surface3D::Plane { .. }) || a.face_rings[i].len() != 1
            {
                return Err(unsupported(
                    "multi-shell certificate requires convex polyhedra",
                ));
            }
            for &c in &a.rings[a.face_rings[i][0]] {
                let (start, end) = a.directed(b, c);
                all.insert(start);
                segments.insert((start.min(end), start.max(end)));
            }
        }
        let anchor = all
            .first()
            .map(|&n| b.vertices[n].position)
            .ok_or_else(|| topo(TopologyId::Shell(shell.id.clone()), "shell has no vertices"))?;
        let mut vol3 = 0.;
        let mut area = 0.;
        let mut planes = vec![];
        for &i in fs {
            let f = &b.faces[i];
            let frame = checked_plane(f)?;
            let signed = planar_area(b, a, i, frame, t)?;
            let cs = &a.rings[a.face_rings[i][0]];
            let vs = cs.iter().map(|&c| a.directed(b, c).0).collect::<Vec<_>>();
            let n = frame.normal * (signed.signum() * sense);
            let incident = vs.iter().copied().collect::<BTreeSet<_>>();
            for &v in all.difference(&incident) {
                let d = (b.vertices[v].position - frame.origin).dot(n);
                if !d.is_finite() || d >= -t {
                    return Err(unsupported(
                        "nonconvex component or inconsistent outer/void orientation",
                    ));
                }
            }
            for j in 0..vs.len() {
                let at = |k: usize| b.vertices[vs[k % vs.len()]].position;
                let (x, y, z) = (at(j), at(j + 1), at(j + 2));
                if (y - x).cross(z - y).dot(n) * sense < -t * (y - x).length() {
                    return Err(unsupported("concave component face"));
                }
            }
            planes.push((frame.origin, n));
            area += signed.abs();
            vol3 += (frame.origin - anchor).dot(frame.normal) * signed * sense;
        }
        if !vol3.is_finite() || vol3 <= t * area {
            return Err(geom(
                TopologyId::Shell(shell.id.clone()),
                "wrong shell orientation or sub-tolerance volume",
            ));
        }
        sections.push(Convex {
            planes,
            vertices: all.iter().map(|&i| b.vertices[i].position).collect(),
            directions: segments
                .iter()
                .map(|&(i, j)| b.vertices[j].position - b.vertices[i].position)
                .collect(),
            area,
            volume: vol3 / 3.,
            void,
        });
    }
    let mut owner = vec![None; sections.len()];
    for i in 0..sections.len() {
        for j in i + 1..sections.len() {
            let (x, y) = (&sections[i], &sections[j]);
            if separates(x, y, t) || separates(y, x, t) || cross_separates(x, y, t) {
                continue;
            }
            let nested = if !x.void && y.void && encloses(x, y, t) {
                Some((j, i))
            } else if !y.void && x.void && encloses(y, x, t) {
                Some((i, j))
            } else {
                None
            };
            if let Some((hole, solid)) = nested {
                if owner[hole].replace(solid).is_some() {
                    return Err(topo(
                        TopologyId::Shell(b.shells[hole].id.clone()),
                        "ambiguous void ownership",
                    ));
                }
            } else {
                return Err(BrepV2Error::UnsupportedDegeneracy{operation:"validate",reason:"components touch, overlap, nest improperly, or lack a strict separating axis".into()});
            }
        }
    }
    let mut net: Vec<_> = sections.iter().map(|s| s.volume).collect();
    for (i, s) in sections.iter().enumerate() {
        if s.void {
            let parent = owner[i].ok_or_else(|| {
                topo(
                    TopologyId::Shell(b.shells[i].id.clone()),
                    "void is not strictly inside an outer shell",
                )
            })?;
            net[parent] -= s.volume;
        }
    }
    for (i, s) in sections.iter().enumerate() {
        if !s.void && (!net[i].is_finite() || net[i] <= t * s.area) {
            return Err(geom(
                TopologyId::Shell(b.shells[i].id.clone()),
                "nonpositive volume after subtracting voids",
            ));
        }
    }
    Ok(())
}
