//! Manifold quad control cages for intersecting SubD pipe skeletons.
use crate::{mesh::edge_key, SubDError, SubDMesh, SubDResult};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use tomo_geom::Vec3;

const TOL: f64 = 1e-9;
fn invalid(s: &str) -> SubDError {
    SubDError::InvalidParameter(s.into())
}
fn finite(p: Vec3) -> bool {
    [p.x, p.y, p.z].iter().all(|x| x.is_finite())
}
fn area(points: &[Vec3], f: &[usize]) -> Vec3 {
    let anchor = points[f[0]];
    f.iter()
        .zip(f.iter().cycle().skip(1))
        .fold(Vec3::zero(), |n, (&a, &b)| {
            n + (points[a] - anchor).cross(points[b] - anchor)
        })
}

/// Require every oriented local vertex link to be one path or one cycle.
pub(crate) fn validate_oriented(mesh: &SubDMesh) -> SubDResult<()> {
    mesh.validate()?;
    if mesh.is_empty() || mesh.vertices.iter().any(|&v| !finite(v)) {
        return Err(invalid("Expected a finite nonempty control cage."));
    }
    let mut edges: BTreeMap<(usize, usize), (usize, i32)> = BTreeMap::new();
    let mut links = vec![BTreeMap::<usize, usize>::new(); mesh.vertices.len()];
    for f in &mesh.faces {
        if f.iter().collect::<BTreeSet<_>>().len() != f.len()
            || area(&mesh.vertices, f).length() == 0.
        {
            return Err(invalid("The control cage has a collapsed face."));
        }
        for (i, &v) in f.iter().enumerate() {
            let p = f[(i + f.len() - 1) % f.len()];
            let q = f[(i + 1) % f.len()];
            if links[v].insert(p, q).is_some() {
                return Err(invalid("A control vertex has inconsistent face winding."));
            }
            let e = edges.entry(edge_key(v, q)).or_default();
            e.0 += 1;
            e.1 += if v < q { 1 } else { -1 };
        }
    }
    if edges.values().any(|&(n, s)| n > 2 || (n == 2 && s != 0)) {
        return Err(invalid(
            "The cage has nonmanifold or inconsistently oriented edges.",
        ));
    }
    for link in links {
        let incoming: BTreeSet<_> = link.values().copied().collect();
        let starts: Vec<_> = link
            .keys()
            .filter(|v| !incoming.contains(*v))
            .copied()
            .collect();
        if link.is_empty() || incoming.len() != link.len() || starts.len() > 1 {
            return Err(invalid("The cage has a disconnected vertex fan."));
        }
        let start = starts
            .first()
            .copied()
            .unwrap_or(*link.keys().next().unwrap());
        let mut seen = BTreeSet::new();
        let mut next = start;
        while let Some(&q) = link.get(&next) {
            if !seen.insert(next) {
                break;
            }
            next = q;
        }
        if seen.len() != link.len() || (starts.is_empty() && next != start) {
            return Err(invalid("The cage has a disconnected vertex fan."));
        }
    }
    if mesh.creases.keys().any(|e| !edges.contains_key(e)) {
        return Err(invalid("The cage has a crease outside its topology."));
    }
    Ok(())
}

fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let n = axis.normalize();
    let helper = if n.z.abs() < 0.85 {
        Vec3::unit_z()
    } else {
        Vec3::unit_y()
    };
    let u = helper.cross(n).normalize();
    (u, n.cross(u))
}

fn split_graph(paths: &[Vec<Vec3>]) -> SubDResult<(Vec<Vec3>, Vec<(usize, usize)>)> {
    let mut lines = Vec::<(Vec3, Vec3)>::new();
    for path in paths {
        if path.len() < 2 || path.iter().any(|&p| !finite(p)) {
            return Err(invalid("Choose finite, nonempty skeleton paths."));
        }
        for w in path.windows(2) {
            if w[0].distance(w[1]) > TOL {
                lines.push((w[0], w[1]));
            }
        }
    }
    if lines.is_empty() {
        return Err(invalid("Choose a nondegenerate skeleton."));
    }
    let mut cuts = vec![vec![0., 1.]; lines.len()];
    let projected = |a: Vec3, b: Vec3, p: Vec3| {
        let d = b - a;
        let t = (p - a).dot(d) / d.dot(d);
        (t >= 0. && t <= 1. && (a + d * t - p).length() <= TOL).then_some(t)
    };
    for i in 0..lines.len() {
        let (a, b) = lines[i];
        let u = b - a;
        for j in i + 1..lines.len() {
            let (c, d) = lines[j];
            let v = d - c;
            for p in [c, d] {
                if let Some(t) = projected(a, b, p) {
                    cuts[i].push(t);
                }
            }
            for p in [a, b] {
                if let Some(t) = projected(c, d, p) {
                    cuts[j].push(t);
                }
            }
            let cross = u.cross(v);
            let denom = cross.dot(cross);
            if denom > 0. && denom.is_finite() {
                let t = (c - a).cross(v).dot(cross) / denom;
                let s = (c - a).cross(u).dot(cross) / denom;
                if (0. ..=1.).contains(&t)
                    && (0. ..=1.).contains(&s)
                    && (a + u * t - c - v * s).length() <= TOL
                {
                    cuts[i].push(t);
                    cuts[j].push(s);
                }
            }
        }
    }
    let mut nodes = Vec::<Vec3>::new();
    let mut edges = BTreeSet::new();
    for ((a, b), mut cut) in lines.into_iter().zip(cuts) {
        cut.sort_by(f64::total_cmp);
        cut.dedup_by(|x, y| (*x - *y).abs() * (b - a).length() <= TOL);
        let mut ids = Vec::new();
        for t in cut {
            let p = a + (b - a) * t;
            let id = nodes
                .iter()
                .position(|q| q.distance(p) <= TOL)
                .unwrap_or_else(|| {
                    nodes.push(p);
                    nodes.len() - 1
                });
            ids.push(id);
        }
        for w in ids.windows(2) {
            if w[0] != w[1] {
                edges.insert(edge_key(w[0], w[1]));
            }
        }
    }
    Ok((nodes, edges.into_iter().collect()))
}

fn ring(mesh: &mut SubDMesh, center: Vec3, axis: Vec3, r: f64, n: usize) -> Vec<usize> {
    let (u, v) = basis(axis);
    (0..n)
        .map(|i| {
            let (s, c) = crate::native_angles::sin_cos(std::f64::consts::TAU * i as f64 / n as f64);
            mesh.add_vertex(center + (u * c + v * s) * r)
        })
        .collect()
}
fn center(mesh: &SubDMesh, ids: &[usize]) -> Vec3 {
    let p = mesh.vertices[ids[0]];
    p + ids
        .iter()
        .map(|&i| mesh.vertices[i] - p)
        .fold(Vec3::zero(), |a, b| a + b)
        * (1. / ids.len() as f64)
}
fn ordered(mesh: &SubDMesh, ids: &[usize], axis: Vec3) -> Vec<usize> {
    let c = center(mesh, ids);
    let (u, v) = basis(axis);
    let mut result = ids.to_vec();
    result.sort_by(|&i, &j| {
        let a = mesh.vertices[i] - c;
        let b = mesh.vertices[j] - c;
        crate::native_angles::bearing(a.dot(u), a.dot(v))
            .total_cmp(&crate::native_angles::bearing(b.dot(u), b.dot(v)))
            .then_with(|| i.cmp(&j))
    });
    result
}
fn strip(mesh: &mut SubDMesh, a: &[usize], b: &[usize], axis: Vec3) {
    let (a, b) = (ordered(mesh, a, axis), ordered(mesh, b, axis));
    let n = a.len();
    let (ca, cb) = (center(mesh, &a), center(mesh, &b));
    let score = |s: usize| {
        (0..n)
            .map(|i| {
                let d = (mesh.vertices[a[i]] - ca) - (mesh.vertices[b[(i + s) % n]] - cb);
                d.dot(d)
            })
            .sum::<f64>()
    };
    let shift = (0..n)
        .min_by(|&x, &y| score(x).total_cmp(&score(y)))
        .unwrap();
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.faces
            .push(vec![a[i], a[j], b[(j + shift) % n], b[(i + shift) % n]]);
    }
}

/// Index-preserving supporting-plane hull of separated convex collar rings.
fn hub(
    mesh: &mut SubDMesh,
    ports: &[Vec<usize>],
    origin: Vec3,
    r: f64,
) -> SubDResult<Vec<Vec<usize>>> {
    let ids: Vec<_> = ports.iter().flatten().copied().collect();
    let p: Vec<_> = ids
        .iter()
        .map(|&id| (mesh.vertices[id] - origin) * (1. / r))
        .collect();
    let mut facets = BTreeMap::<Vec<usize>, Vec3>::new();
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            for k in j + 1..p.len() {
                let n = (p[j] - p[i]).cross(p[k] - p[i]).normalize();
                if n == Vec3::zero() {
                    continue;
                }
                let mut plus = false;
                let mut minus = false;
                let mut on = Vec::new();
                for (h, &q) in p.iter().enumerate() {
                    let d = (q - p[i]).dot(n);
                    if d > 1e-8 {
                        plus = true;
                    } else if d < -1e-8 {
                        minus = true;
                    } else {
                        on.push(h);
                    }
                    if plus && minus {
                        break;
                    }
                }
                if plus && minus || (!plus && !minus) || on.len() < 3 {
                    continue;
                }
                facets.entry(on).or_insert(if plus { -n } else { n });
            }
        }
    }
    let mut mid = BTreeMap::<(usize, usize), usize>::new();
    for (idx, n) in facets {
        let mut f: Vec<_> = idx.iter().map(|&i| ids[i]).collect();
        if ports
            .iter()
            .any(|ring| f.iter().all(|id| ring.contains(id)))
        {
            continue;
        }
        f = ordered(mesh, &f, n);
        if area(&mesh.vertices, &f).dot(n) < 0. {
            f.reverse();
        }
        let c = mesh.add_vertex(center(mesh, &f));
        let mut mids = Vec::new();
        for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
            let key = edge_key(a, b);
            let q = *mid.entry(key).or_insert_with(|| {
                mesh.add_vertex(mesh.vertices[a] + (mesh.vertices[b] - mesh.vertices[a]) * 0.5)
            });
            mids.push(q);
        }
        for i in 0..f.len() {
            mesh.faces
                .push(vec![f[i], mids[i], c, mids[(i + f.len() - 1) % f.len()]]);
        }
    }
    let mut expanded = Vec::new();
    for port in ports {
        let mut result = Vec::new();
        for (&a, &b) in port.iter().zip(port.iter().cycle().skip(1)) {
            let Some(&m) = mid.get(&edge_key(a, b)) else {
                return Err(invalid("Branch collar does not bound a complete junction."));
            };
            result.extend([a, m]);
        }
        expanded.push(result);
    }
    Ok(expanded)
}

/// Propagate consistent winding through every shared edge.
fn orient(mesh: &mut SubDMesh) -> SubDResult<()> {
    let mut edges = BTreeMap::<(usize, usize), Vec<(usize, bool)>>::new();
    for (i, f) in mesh.faces.iter().enumerate() {
        for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
            edges.entry(edge_key(a, b)).or_default().push((i, a < b));
        }
    }
    let mut adj = vec![Vec::new(); mesh.faces.len()];
    let mut boundary = vec![false; mesh.faces.len()];
    for uses in edges.values() {
        match uses.as_slice() {
            [(i, d), (j, e)] => {
                adj[*i].push((*j, d == e));
                adj[*j].push((*i, d == e));
            }
            [(i, _)] => boundary[*i] = true,
            _ => return Err(invalid("Junction has a nonmanifold edge.")),
        }
    }
    let mut flip = vec![None; mesh.faces.len()];
    for start in 0..mesh.faces.len() {
        if flip[start].is_some() {
            continue;
        }
        flip[start] = Some(false);
        let mut q = VecDeque::from([start]);
        let mut component = Vec::new();
        while let Some(i) = q.pop_front() {
            component.push(i);
            let f = flip[i].unwrap();
            for &(j, same) in &adj[i] {
                let want = f ^ same;
                if let Some(old) = flip[j] {
                    if old != want {
                        return Err(invalid("Junction cannot be oriented."));
                    }
                } else {
                    flip[j] = Some(want);
                    q.push_back(j);
                }
            }
        }
        for &i in &component {
            if flip[i] == Some(true) {
                mesh.faces[i].reverse();
            }
        }
        if !component.iter().any(|&i| boundary[i]) {
            let anchor = mesh.vertices[mesh.faces[start][0]];
            let volume: f64 = component
                .iter()
                .map(|&i| {
                    let f = &mesh.faces[i];
                    (1..f.len() - 1)
                        .map(|j| {
                            (mesh.vertices[f[0]] - anchor).dot(
                                (mesh.vertices[f[j]] - anchor)
                                    .cross(mesh.vertices[f[j + 1]] - anchor),
                            )
                        })
                        .sum::<f64>()
                })
                .sum();
            if volume == 0. || !volume.is_finite() {
                return Err(invalid("The closed pipe has zero or nonfinite volume."));
            }
            if volume < 0. {
                for &i in &component {
                    mesh.faces[i].reverse();
                }
            }
        }
    }
    Ok(())
}

/// Native editable quad SubD frame; radius is approximate on the limit
/// surface. Strut divisions are longitudinal spans per skeleton segment.
pub fn multipipe_network(
    paths: &[Vec<Vec3>],
    radius: f64,
    radial: usize,
    strut_divisions: usize,
    cap: bool,
) -> SubDResult<SubDMesh> {
    if !radius.is_finite() || radius <= 0. || radial < 4 {
        return Err(invalid(
            "Enter a positive radius and at least four radial controls.",
        ));
    }
    let count_error = || invalid("The MultiPipe output count is not representable.");
    let radial = radial.div_ceil(2).checked_mul(2).ok_or_else(count_error)?;
    let (nodes, segments) = split_graph(paths)?;
    if segments.is_empty() {
        return Err(invalid("Choose a nondegenerate skeleton."));
    }
    let mut incident = vec![Vec::new(); nodes.len()];
    for (i, &(a, b)) in segments.iter().enumerate() {
        incident[a].push((i, b));
        incident[b].push((i, a));
    }
    let branched = incident.iter().any(|a| a.len() > 2);
    let radial = if branched { radial.max(6) } else { radial };
    let divisions = strut_divisions.max(1);
    let per_level = segments.len().checked_mul(radial).ok_or_else(count_error)?;
    let tube_faces = per_level.checked_mul(divisions).ok_or_else(count_error)?;
    let inner_vertices = tube_faces - per_level;
    let mut mesh = SubDMesh::new("Native SubD MultiPipe");
    mesh.faces.try_reserve_exact(tube_faces)
        .map_err(|_| invalid("The MultiPipe faces cannot be allocated."))?;
    mesh.vertices.try_reserve_exact(inner_vertices)
        .map_err(|_| invalid("The MultiPipe vertices cannot be allocated."))?;
    let mut ends = BTreeMap::<(usize, usize), Vec<usize>>::new();
    for (node, adj) in incident.iter().enumerate() {
        let p = nodes[node];
        if adj.len() == 1 {
            let (s, other) = adj[0];
            let r = ring(&mut mesh, p, nodes[other] - p, radius, radial);
            ends.insert((s, node), r.clone());
            if cap {
                let c = mesh.add_vertex(p);
                for i in (0..radial).step_by(2) {
                    mesh.faces
                        .push(vec![c, r[i], r[(i + 1) % radial], r[(i + 2) % radial]]);
                }
            }
        } else if adj.len() == 2 {
            let a = (nodes[adj[0].1] - p).normalize();
            let b = (nodes[adj[1].1] - p).normalize();
            let axis = a - b;
            if axis.length() <= TOL {
                return Err(invalid(
                    "Overlapping collinear rails need a single skeleton edge.",
                ));
            }
            let r = ring(&mut mesh, p, axis, radius, radial);
            for &(s, _) in adj {
                ends.insert((s, node), r.clone());
            }
        } else if adj.len() > 2 {
            let directions: Vec<_> = adj
                .iter()
                .map(|&(_, other)| (nodes[other] - p).normalize())
                .collect();
            let mut cot = 0f64;
            for i in 0..directions.len() {
                for j in i + 1..directions.len() {
                    let cos = directions[i].dot(directions[j]).clamp(-1., 1.);
                    if cos >= 1. {
                        return Err(invalid(
                            "Overlapping branch rays need a single skeleton edge.",
                        ));
                    }
                    cot = cot.max(((1. + cos) / (1. - cos)).sqrt());
                }
            }
            let shortest = adj
                .iter()
                .map(|&(_, other)| nodes[other].distance(p))
                .fold(f64::INFINITY, f64::min);
            let d = (radius * cot.max(1.) * 1.2).min(shortest * 0.42);
            let neck = radius.min(d / (1.2 * cot.max(1.)));
            let ports: Vec<_> = directions
                .iter()
                .map(|&axis| ring(&mut mesh, p + axis * d, axis, neck, radial / 2))
                .collect();
            let expanded = hub(&mut mesh, &ports, p, radius)?;
            for (&(s, _), r) in adj.iter().zip(expanded) {
                ends.insert((s, node), r);
            }
        }
    }
    for (i, &(a, b)) in segments.iter().enumerate() {
        let axis = (nodes[b] - nodes[a]).normalize();
        let mut prev = ends
            .remove(&(i, a))
            .ok_or_else(|| invalid("Missing tube start ring."))?;
        let last = ends
            .remove(&(i, b))
            .ok_or_else(|| invalid("Missing tube end ring."))?;
        let (ca, cb) = (center(&mesh, &prev), center(&mesh, &last));
        for j in 1..divisions {
            let t = j as f64 / divisions as f64;
            let next = ring(&mut mesh, ca + (cb - ca) * t, axis, radius, radial);
            strip(&mut mesh, &prev, &next, axis);
            prev = next;
        }
        strip(&mut mesh, &prev, &last, axis);
    }
    orient(&mut mesh)?;
    validate_oriented(&mesh)?;
    if cap && !mesh.is_closed() {
        return Err(invalid("The capped pipe has an unclosed junction."));
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: f64, y: f64, z: f64) -> Vec3 {
        Vec3::new(x, y, z)
    }
    #[test]
    fn native_multipipe_reports_unrepresentable_counts_without_changing_welded_pipe() {
        let paths = vec![vec![v(0., 0., 0.), v(4., 0., 0.)]];
        for (radial, divisions) in [(usize::MAX, 1), (usize::MAX - 1, 1), (4, usize::MAX)] {
            assert!(matches!(
                multipipe_network(&paths, 0.25, radial, divisions, true),
                Err(SubDError::InvalidParameter(_))
            ));
        }
        let pipe = multipipe_network(&paths, 0.25, 5, 2, true).unwrap();
        // Odd radial count is rounded up by the original capped-quad rule.
        assert_eq!((pipe.vertex_count(), pipe.face_count()), (20, 18));
        assert!(pipe.is_watertight());
        validate_oriented(&pipe).unwrap();
    }
    #[test]
    fn pack4_network_y_and_x_real_quad_hubs() {
        for paths in [
            vec![
                vec![v(0., 0., 0.), v(4., 0., 0.)],
                vec![v(0., 0., 0.), v(-2., 4., 0.)],
                vec![v(0., 0., 0.), v(-2., -4., 1.)],
            ],
            vec![
                vec![v(-4., 0., 0.), v(4., 0., 0.)],
                vec![v(0., -4., 0.), v(0., 4., 0.)],
            ],
        ] {
            let pipe = multipipe_network(&paths, 0.25, 8, 3, true).unwrap();
            assert!(pipe.is_closed());
            assert!(pipe.faces.iter().all(|f| f.len() == 4));
            // A single closed tube tree is genus zero. Disconnected
            // independently capped struts would have Euler characteristic
            // 2 per strut even if all their local links were valid.
            assert_eq!(
                pipe.vertex_count() as isize - pipe.edge_count() as isize
                    + pipe.face_count() as isize,
                2
            );
            validate_oriented(&pipe).unwrap();
            validate_oriented(&pipe.subdivide_once()).unwrap();
        }
    }
    #[test]
    fn pack4_network_t_endpoint_interior_and_open_cap() {
        let paths = vec![
            vec![v(-3.15, 0.23, 0.), v(4.15, 0.23, 0.)],
            vec![v(0.15, 0.23, 0.), v(0.15, 3.23, 1.)],
        ];
        let pipe = multipipe_network(&paths, 0.2, 8, 2, false).unwrap();
        assert!(!pipe.is_closed());
        assert!(pipe.faces.iter().all(|f| f.len() == 4));
        validate_oriented(&pipe).unwrap();
        let mut edges = BTreeMap::new();
        for f in &pipe.faces {
            for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
                *edges.entry(edge_key(a, b)).or_insert(0) += 1;
            }
        }
        assert_eq!(edges.values().filter(|&&n| n == 1).count(), 3 * 8);
    }
    #[test]
    fn pack4_network_bends_and_strut_divisions() {
        let path = vec![v(0., 0., 0.), v(3., 0., 0.), v(4., 2., 1.)];
        let pipe = multipipe_network(&[path], 0.2, 8, 3, false).unwrap();
        assert_eq!(pipe.faces.len(), 2 * 8 * 3);
        validate_oriented(&pipe).unwrap();
    }
    #[test]
    fn pack4_network_overlapped_struts_and_closed_cycle() {
        let overlaps = vec![
            vec![v(0., 0., 0.), v(3., 0., 0.)],
            vec![v(1., 0., 0.), v(4., 0., 0.)],
        ];
        let pipe = multipipe_network(&overlaps, 0.15, 8, 2, false).unwrap();
        assert_eq!(pipe.face_count(), 3 * 8 * 2);
        validate_oriented(&pipe).unwrap();
        let cycle = vec![
            v(0., 0., 0.),
            v(4., 0., 0.),
            v(4., 4., 0.),
            v(0., 4., 0.),
            v(0., 0., 0.),
        ];
        let pipe = multipipe_network(&[cycle], 0.2, 8, 2, false).unwrap();
        assert!(pipe.is_closed());
        assert_eq!(
            pipe.vertex_count() as isize - pipe.edge_count() as isize + pipe.face_count() as isize,
            0
        );
        validate_oriented(&pipe).unwrap();
    }
}
