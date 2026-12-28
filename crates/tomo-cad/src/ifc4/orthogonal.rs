//! Bounded exact orthogonal nonconvex material proof for explicit IFC profile.
//! Rank cells are certificates only; no cell becomes exported geometry.
use super::Ifc4Error;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    validate, BrepBodyV2, Curve3D, Orientation, PCurve2D, ParameterRange, Surface3D,
};
type R<T> = Result<T, Ifc4Error>;
const MAX_CELLS: usize = 65_536;
const MAX_MASK: usize = 200_000;
const MAX_WORK: usize = 8_000_000;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn bad() -> Ifc4Error {
    Ifc4Error::Unsupported("unproved exact cardinal polyhedral face/region incidence")
}
fn arr(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn cardinal(v: Vec3) -> R<(usize, i8)> {
    let a = arr(v);
    let mut axis = None;
    for (i, &x) in a.iter().enumerate() {
        if x == 0. {
            continue;
        }
        if (x != 1. && x != -1.) || axis.is_some() {
            return Err(bad());
        }
        axis = Some((i, if x == 1. { 1 } else { -1 }));
    }
    axis.ok_or_else(bad)
}
// Error-free sum of binary64 values; no tolerance can replace a nonzero residual.
fn exact_add(a: f64, b: f64) -> R<f64> {
    let s = a + b;
    if !a.is_finite() || !b.is_finite() || !s.is_finite() {
        return Err(bad());
    }
    let v = s - a;
    let residual = (a - (s - v)) + (b - v);
    if residual != 0. || !residual.is_finite() {
        return Err(bad());
    }
    Ok(s)
}
fn lift(origin: Vec3, x: (usize, i8), y: (usize, i8), uv: [f64; 2]) -> R<[f64; 3]> {
    let mut p = arr(origin);
    p[x.0] = exact_add(p[x.0], uv[0] * f64::from(x.1))?;
    p[y.0] = exact_add(p[y.0], uv[1] * f64::from(y.1))?;
    Ok(p)
}
fn axis_segment(a: [usize; 3], b: [usize; 3]) -> bool {
    (0..3).filter(|&i| a[i] != b[i]).count() == 1
}
fn signed_area(ring: &[[usize; 2]]) -> i64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(p, q)| (p[0] as i64) * (q[1] as i64) - (q[0] as i64) * (p[1] as i64))
        .sum()
}
fn meet(a: [usize; 2], b: [usize; 2], c: [usize; 2], d: [usize; 2]) -> bool {
    (0..2).all(|i| a[i].min(b[i]) <= c[i].max(d[i]) && c[i].min(d[i]) <= a[i].max(b[i]))
}
fn simple(ring: &[[usize; 2]]) -> bool {
    let n = ring.len();
    if n < 4 || ring.iter().collect::<BTreeSet<_>>().len() != n {
        return false;
    }
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        if (0..2).filter(|&k| a[k] != b[k]).count() != 1 {
            return false;
        }
        for j in i + 1..n {
            let c = ring[j];
            let d = ring[(j + 1) % n];
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if !meet(a, b, c, d) {
                if adjacent {
                    return false;
                }
                continue;
            }
            if !adjacent {
                return false;
            }
            // Adjacent edges may be collinear, but cannot overlap/backtrack.
            let mut overlap = false;
            for k in 0..2 {
                let lo = a[k].min(b[k]).max(c[k].min(d[k]));
                let hi = a[k].max(b[k]).min(c[k].max(d[k]));
                if hi > lo {
                    overlap = true;
                }
            }
            if overlap {
                return false;
            }
        }
    }
    true
}
// Rank midpoint denotes the entire open elementary rectangle, not a
// floating-point sample of the geometry. All source boundaries lie on ranks.
fn contains(ring: &[[usize; 2]], u: usize, v: usize) -> bool {
    let x = 2 * u - 1;
    let y = 2 * v - 1;
    let mut inside = false;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        if a[0] == b[0] && (2 * a[1] > y) != (2 * b[1] > y) && 2 * a[0] > x {
            inside = !inside;
        }
    }
    inside
}
fn bounded_cell_count(dims: [usize; 3]) -> R<usize> {
    let n = dims
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or(Ifc4Error::ResourceLimit)?;
    if n > MAX_CELLS {
        return Err(Ifc4Error::ResourceLimit);
    }
    Ok(n)
}
fn index(c: [usize; 3], dims: [usize; 3]) -> usize {
    (c[0] * dims[1] + c[1]) * dims[2] + c[2]
}
fn connected(cells: &[bool], dims: [usize; 3], material: bool) -> bool {
    let mut q = VecDeque::new();
    let Some(i) = cells.iter().position(|&v| v == material) else {
        return false;
    };
    let z = i % dims[2];
    let y = (i / dims[2]) % dims[1];
    let x = i / (dims[1] * dims[2]);
    q.push_back([x, y, z]);
    let mut seen = vec![false; cells.len()];
    seen[i] = true;
    let mut count = 0;
    while let Some(c) = q.pop_front() {
        count += 1;
        for k in 0..3 {
            for b in [false, true] {
                let mut n = c;
                if b {
                    if c[k] + 1 >= dims[k] {
                        continue;
                    }
                    n[k] += 1;
                } else {
                    if c[k] == 0 {
                        continue;
                    }
                    n[k] -= 1;
                }
                let i = index(n, dims);
                if !seen[i] && cells[i] == material {
                    seen[i] = true;
                    q.push_back(n);
                }
            }
        }
    }
    count == cells.iter().filter(|&&v| v == material).count()
}

// Link of an elementary grid vertex is its eight adjacent octants. An
// alternating four-cell square is a nonmanifold edge; disconnected material
// or exterior octants meet only at an edge/vertex (not an embedded surface).
// Excluding both conditions gives an embedded single local link, independent
// of the native tolerance-banded separation checks.
fn octant_connected(mask: u8) -> bool {
    if mask == 0 {
        return true;
    }
    let mut seen = 1u8 << mask.trailing_zeros();
    loop {
        let prior = seen;
        for i in 0..8 {
            if (seen >> i) & 1 == 0 {
                continue;
            }
            for direction in [1, 2, 4] {
                seen |= mask & (1u8 << (i ^ direction));
            }
        }
        if seen == prior {
            return seen == mask;
        }
    }
}
fn regular_octants(mask: u8) -> bool {
    for axis in [1usize, 2, 4] {
        let u = if axis == 1 { 2 } else { 1 };
        let v = 7 ^ axis ^ u;
        for side in [0, axis] {
            let b = |i| (mask >> i) & 1;
            if b(side) == b(side | u | v) && b(side | u) == b(side | v) && b(side) != b(side | u) {
                return false;
            }
        }
    }
    octant_connected(mask) && octant_connected(!mask)
}
fn embedded_octants(cells: &[bool], dims: [usize; 3]) -> bool {
    for x in 0..dims[0] - 1 {
        for y in 0..dims[1] - 1 {
            for z in 0..dims[2] - 1 {
                let mut mask = 0u8;
                for i in 0..8 {
                    if cells[index([x + (i & 1), y + ((i >> 1) & 1), z + ((i >> 2) & 1)], dims)] {
                        mask |= 1u8 << i;
                    }
                }
                if !regular_octants(mask) {
                    return false;
                }
            }
        }
    }
    true
}

/// Prove exact rank-cell occupancy and the complete original oriented face
/// boundary. `polygons` is in the outer shell's original face order, not a
/// mesh or an approximation. Geometry remains untouched.
pub(super) fn certify(body: &BrepBodyV2, polygons: &[Vec<usize>]) -> R<()> {
    validate::validate(body, 1e-9).map_err(|_| bad())?;
    if body.vertices.len() > 128
        || body.faces.len() > 128
        || body.edges.len() > 768
        || body.coedges.len() > 768
        || body.loops.len() > 128
    {
        return Err(Ifc4Error::ResourceLimit);
    }
    let shell = body.shells.first().ok_or_else(bad)?;
    if shell.faces.len() != polygons.len() || polygons.is_empty() {
        return Err(bad());
    }
    let points = body
        .vertices
        .iter()
        .map(|v| arr(v.position))
        .collect::<Vec<_>>();
    if points.iter().flatten().any(|v| !v.is_finite()) {
        return Err(bad());
    }
    let axes: [Vec<f64>; 3] = std::array::from_fn(|i| {
        let mut v = points
            .iter()
            .map(|p| if p[i] == 0. { 0. } else { p[i] })
            .collect::<Vec<_>>();
        v.sort_by(f64::total_cmp);
        v.dedup();
        v
    });
    if axes.iter().any(|v| v.len() < 2) {
        return Err(bad());
    }
    let dims = axes.each_ref().map(|v| v.len() + 1);
    let n = bounded_cell_count(dims)?;
    let ranks = points
        .iter()
        .map(|p| {
            let mut r = [0; 3];
            for i in 0..3 {
                r[i] = axes[i]
                    .binary_search_by(|v| v.total_cmp(&p[i]))
                    .map_err(|_| bad())?;
            }
            Ok(r)
        })
        .collect::<R<Vec<_>>>()?;
    // Distinct source vertices may not be silently welded onto one point.
    if ranks.iter().collect::<BTreeSet<_>>().len() != ranks.len() {
        return Err(bad());
    }
    let ids: BTreeMap<_, _> = body
        .vertices
        .iter()
        .enumerate()
        .map(|(i, v)| (&v.id, i))
        .collect();
    let face_ids: BTreeMap<_, _> = body.faces.iter().map(|f| (&f.id, f)).collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    // One oriented source face owner per elementary rectangle on a rank plane.
    let mut mask = BTreeMap::<(usize, usize, usize, usize), i8>::new();
    let mut work = 0usize;
    for (fid, poly) in shell.faces.iter().zip(polygons) {
        let f = face_ids.get(fid).ok_or_else(bad)?;
        let Surface3D::Plane { frame } = f.surface else {
            return Err(bad());
        };
        let (a, sgn) = cardinal(frame.normal)?;
        let x = cardinal(frame.x_axis)?;
        let y = cardinal(frame.y_axis)?;
        if x.0 == a
            || y.0 == a
            || x.0 == y.0
            || frame.x_axis.cross(frame.y_axis) != frame.normal
            || !f.inner_loops.is_empty()
        {
            return Err(bad());
        }
        let sign = if f.orientation == Orientation::Forward {
            sgn
        } else {
            -sgn
        };
        let [u, v] = [(a + 1) % 3, (a + 2) % 3];
        let ring = loops
            .get(f.outer_loop.as_ref().ok_or_else(bad)?)
            .ok_or_else(bad)?;
        if ring.coedges.len() != poly.len() {
            return Err(bad());
        }
        let plane = ranks.get(*poly.first().ok_or_else(bad)?).ok_or_else(bad)?[a];
        let mut projected = Vec::with_capacity(poly.len());
        for (i, cid) in ring.coedges.iter().enumerate() {
            let c = coedges.get(cid).ok_or_else(bad)?;
            let e = edges.get(&c.edge).ok_or_else(bad)?;
            let Curve3D::Line { start, end } = e.curve else {
                return Err(bad());
            };
            let PCurve2D::Line {
                start: uv0,
                end: uv1,
                domain,
            } = c.pcurve
            else {
                return Err(bad());
            };
            if e.domain != UNIT || domain != UNIT {
                return Err(bad());
            }
            let (p, q, master_p, master_q) = if c.orientation == Orientation::Forward {
                (
                    *ids.get(&e.start).ok_or_else(bad)?,
                    *ids.get(&e.end).ok_or_else(bad)?,
                    start,
                    end,
                )
            } else {
                (
                    *ids.get(&e.end).ok_or_else(bad)?,
                    *ids.get(&e.start).ok_or_else(bad)?,
                    end,
                    start,
                )
            };
            if p != poly[i]
                || q != poly[(i + 1) % poly.len()]
                || arr(master_p) != points[p]
                || arr(master_q) != points[q]
                || ranks[p][a] != plane
                || ranks[q][a] != plane
                || points[p][a] != arr(frame.origin)[a]
                || points[q][a] != arr(frame.origin)[a]
                || !axis_segment(ranks[p], ranks[q])
                || lift(frame.origin, x, y, uv0)? != points[p]
                || lift(frame.origin, x, y, uv1)? != points[q]
            {
                return Err(bad());
            }
            for uv in [uv0, uv1] {
                if uv[0] < f.domain.u.min
                    || uv[0] > f.domain.u.max
                    || uv[1] < f.domain.v.min
                    || uv[1] > f.domain.v.max
                {
                    return Err(bad());
                }
            }
            projected.push([ranks[p][u], ranks[p][v]]);
        }
        if !simple(&projected) || signed_area(&projected).signum() != i64::from(sign) {
            return Err(bad());
        }
        let umin = projected.iter().map(|p| p[0]).min().ok_or_else(bad)?;
        let vmin = projected.iter().map(|p| p[1]).min().ok_or_else(bad)?;
        let umax = projected.iter().map(|p| p[0]).max().ok_or_else(bad)?;
        let vmax = projected.iter().map(|p| p[1]).max().ok_or_else(bad)?;
        let count = (umax - umin)
            .checked_mul(vmax - vmin)
            .and_then(|n| n.checked_mul(projected.len()))
            .ok_or(Ifc4Error::ResourceLimit)?;
        work = work.checked_add(count).ok_or(Ifc4Error::ResourceLimit)?;
        if work > MAX_WORK {
            return Err(Ifc4Error::ResourceLimit);
        }
        let prior = mask.len();
        for i in umin + 1..=umax {
            for j in vmin + 1..=vmax {
                if contains(&projected, i, j) {
                    if mask.insert((a, plane, i, j), sign).is_some() {
                        return Err(bad());
                    }
                    if mask.len() > MAX_MASK {
                        return Err(Ifc4Error::ResourceLimit);
                    }
                }
            }
        }
        if mask.len() == prior {
            return Err(bad());
        }
    }
    let mut cells = vec![false; n];
    // X-directed sweep from exterior; all elementary intervals are entire
    // material or exterior because every boundary is an authored rank plane.
    for y in 0..dims[1] {
        for z in 0..dims[2] {
            let mut state = false;
            for plane in 0..dims[0] - 1 {
                match mask.get(&(0, plane, y, z)).copied() {
                    None => {}
                    Some(-1) if !state => state = true,
                    Some(1) if state => state = false,
                    _ => return Err(bad()),
                }
                cells[index([plane + 1, y, z], dims)] = state;
            }
            if state {
                return Err(bad());
            }
        }
    }
    // Compare every adjacency on all axes with exactly one original oriented
    // face rectangle or no face. No hidden interface or missing material boundary.
    for a in 0..3 {
        let u = (a + 1) % 3;
        let v = (a + 2) % 3;
        for plane in 0..dims[a] - 1 {
            for i in 0..dims[u] {
                for j in 0..dims[v] {
                    let mut l = [0; 3];
                    l[a] = plane;
                    l[u] = i;
                    l[v] = j;
                    let mut h = l;
                    h[a] += 1;
                    let wanted = match (cells[index(l, dims)], cells[index(h, dims)]) {
                        (false, true) => Some(-1),
                        (true, false) => Some(1),
                        _ => None,
                    };
                    if mask.get(&(a, plane, i, j)).copied() != wanted {
                        return Err(bad());
                    }
                }
            }
        }
    }
    // Single connected positive material and one connected exterior (no hidden
    // cavity). A finite nonempty occupied cell has strictly positive rank spans.
    for x in 0..dims[0] {
        for y in 0..dims[1] {
            for z in 0..dims[2] {
                if (x == 0
                    || x + 1 == dims[0]
                    || y == 0
                    || y + 1 == dims[1]
                    || z == 0
                    || z + 1 == dims[2])
                    && cells[index([x, y, z], dims)]
                {
                    return Err(bad());
                }
            }
        }
    }
    if !embedded_octants(&cells, dims)
        || !connected(&cells, dims, true)
        || !connected(&cells, dims, false)
    {
        return Err(bad());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_rank_polygon_and_budget_refuse_adversarial_boundaries() {
        assert!(simple(&[[0, 0], [3, 0], [3, 2], [1, 2], [1, 3], [0, 3]]));
        assert!(!simple(&[
            [0, 0],
            [3, 0],
            [3, 3],
            [1, 3],
            [1, 1],
            [4, 1],
            [4, 4],
            [0, 4]
        ]));
        assert!(!simple(&[[0, 0], [3, 0], [1, 0], [1, 2], [0, 2]]));
        assert!(matches!(
            bounded_cell_count([65, 65, 65]),
            Err(Ifc4Error::ResourceLimit)
        ));
        assert!(matches!(
            bounded_cell_count([usize::MAX, 2, 2]),
            Err(Ifc4Error::ResourceLimit)
        ));
        assert_eq!(bounded_cell_count([8, 9, 10]).unwrap(), 720);
        assert!(regular_octants(0b1111_0000));
        assert!(regular_octants(0b1111_1110));
        assert!(!regular_octants(0b0000_1001)); // alternating edge incidence
        assert!(!regular_octants(0b1000_0001)); // point-only material touch
        assert!(!regular_octants(!0b1000_0001u8)); // point-only exterior touch
    }
}
