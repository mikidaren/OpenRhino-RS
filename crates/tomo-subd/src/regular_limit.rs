//! Exact regular Catmull-Clark limit extraction, separate from display fitting.
use crate::{edge_key, SubDError, SubDMesh, SubDResult};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
const KNOTS: [f64; 8] = [-3., -2., -1., 0., 1., 2., 3., 4.];
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RegularLimitPatch {
    pub source_face: usize,
    pub control_vertex_ids: [[usize; 4]; 4],
    pub controls: [[Vec3; 4]; 4],
    pub knots_u: [f64; 8],
    pub knots_v: [f64; 8],
    pub domain_u: [f64; 2],
    pub domain_v: [f64; 2],
}
fn no(s: &str) -> SubDError {
    SubDError::Unsupported(s.into())
}
#[derive(Clone, Copy)]
struct Use {
    face: usize,
    a: usize,
    b: usize,
}
type Edges = BTreeMap<(usize, usize), Vec<Use>>;
fn across(
    m: &SubDMesh,
    edges: &Edges,
    f: usize,
    a: usize,
    b: usize,
) -> SubDResult<(usize, usize, usize)> {
    let uses = edges
        .get(&edge_key(a, b))
        .ok_or_else(|| no("missing source edge"))?;
    if uses.len() != 2 || !uses.iter().any(|u| u.face == f && u.a == a && u.b == b) {
        return Err(no("boundary or inconsistent source edge"));
    }
    let u = uses
        .iter()
        .find(|u| u.face != f && u.a == b && u.b == a)
        .ok_or_else(|| no("nonoriented quad adjacency"))?;
    let q = &m.faces[u.face];
    let i = (0..4)
        .find(|&i| q[i] == b && q[(i + 1) % 4] == a)
        .ok_or_else(|| no("bad neighbor orientation"))?;
    Ok((u.face, q[(i + 2) % 4], q[(i + 3) % 4]))
}
/// Exact cubic uniform B-spline limit of one smooth regular Catmull-Clark quad.
/// Does not certify injective geometry, a closed solid, or all other cage faces.
pub fn regular_limit_patch(m: &SubDMesh, face_index: usize) -> SubDResult<RegularLimitPatch> {
    if face_index >= m.faces.len() {
        return Err(SubDError::InvalidFaceIndex(face_index));
    }
    if m.vertices.len() > 65536 || m.faces.len() > 65536 || m.creases.len() > 262144 {
        return Err(no("regular patch cage budget"));
    }
    if m.reflect_plane.is_some() {
        return Err(no("reflected virtual cage is not certified"));
    }
    if m.vertices
        .iter()
        .any(|v| ![v.x, v.y, v.z].into_iter().all(f64::is_finite))
    {
        return Err(no("nonfinite cage control"));
    }
    let mut edges: Edges = BTreeMap::new();
    let mut incident = vec![BTreeSet::new(); m.vertices.len()];
    for (fi, q) in m.faces.iter().enumerate() {
        if q.len() != 4 || q.iter().copied().collect::<BTreeSet<_>>().len() != 4 {
            return Err(no("strict regular extraction requires oriented quads"));
        }
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            if a >= m.vertices.len() {
                return Err(SubDError::InvalidVertexIndex(a));
            }
            if b >= m.vertices.len() {
                return Err(SubDError::InvalidVertexIndex(b));
            }
            incident[a].insert(fi);
            let v = edges.entry(edge_key(a, b)).or_default();
            if v.len() >= 2 || v.iter().any(|u| u.a == a && u.b == b) {
                return Err(no("nonmanifold or inconsistent cage edge orientation"));
            }
            v.push(Use { face: fi, a, b });
        }
    }
    for (&(a, b), &s) in &m.creases {
        if a >= b || !edges.contains_key(&(a, b)) || !s.is_finite() || !(0.0..=1.0).contains(&s) {
            return Err(no("invalid source crease record"));
        }
    }
    let q = &m.faces[face_index];
    let c = [q[0], q[1], q[2], q[3]];
    if c.iter().any(|&i| incident[i].len() != 4) {
        return Err(no("extraordinary or boundary source face corner"));
    }
    let mut sides = [(0usize, 0usize, 0usize); 4];
    for i in 0..4 {
        sides[i] = across(m, &edges, face_index, c[i], c[(i + 1) % 4])?;
    }
    let mut diagonals = [(0usize, 0usize); 4];
    let mut stencil = BTreeSet::from([face_index]);
    for i in 0..4 {
        let (prev, cur) = ((i + 3) % 4, i);
        let (f, a, _) = sides[cur];
        let (g, attached, diag) = across(m, &edges, f, c[i], a)?;
        if attached != sides[prev].2 {
            return Err(no("inconsistent regular corner link"));
        }
        if incident[c[i]] != BTreeSet::from([face_index, sides[cur].0, sides[prev].0, g]) {
            return Err(no("incomplete regular corner fan"));
        }
        diagonals[i] = (g, diag);
        if !stencil.insert(f) || !stencil.insert(g) {
            return Err(no("reused local stencil face"));
        }
    }
    let a = c[0];
    let b = c[1];
    let c2 = c[2];
    let d = c[3];
    let grid = [
        [diagonals[0].1, sides[3].2, sides[3].1, diagonals[3].1],
        [sides[0].1, a, d, sides[2].2],
        [sides[0].2, b, c2, sides[2].1],
        [diagonals[1].1, sides[1].1, sides[1].2, diagonals[2].1],
    ];
    if grid
        .iter()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>()
        .len()
        != 16
        || stencil.len() != 9
    {
        return Err(no("aliased local tensor stencil"));
    }
    let mut used = BTreeSet::new();
    for u in 0..3 {
        for v in 0..3 {
            let want = [
                grid[u][v],
                grid[u + 1][v],
                grid[u + 1][v + 1],
                grid[u][v + 1],
            ];
            let hit: Vec<_> = stencil
                .iter()
                .copied()
                .filter(|&f| {
                    let p = &m.faces[f];
                    (0..4).any(|k| (0..4).all(|j| p[(k + j) % 4] == want[j]))
                })
                .collect();
            if hit.len() != 1 || !used.insert(hit[0]) {
                return Err(no("tensor cell not an actual oriented source quad"));
            }
        }
    }
    for &fi in &stencil {
        let p = &m.faces[fi];
        for i in 0..4 {
            if m.creases
                .get(&edge_key(p[i], p[(i + 1) % 4]))
                .copied()
                .unwrap_or(0.)
                != 0.
            {
                return Err(no("crease in regular patch support"));
            }
        }
    }
    Ok(RegularLimitPatch {
        source_face: face_index,
        control_vertex_ids: grid,
        controls: grid.map(|row| row.map(|i| m.vertices[i])),
        knots_u: KNOTS,
        knots_v: KNOTS,
        domain_u: [0., 1.],
        domain_v: [0., 1.],
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    fn cage() -> SubDMesh {
        let mut v = vec![];
        let mut faces = vec![];
        for u in 0..4 {
            for w in 0..4 {
                v.push(Vec3::new(
                    u as f64,
                    w as f64,
                    (u * u + 2 * w * w + u * w) as f64,
                ));
                if u < 3 && w < 3 {
                    faces.push(vec![
                        4 * u + w,
                        4 * (u + 1) + w,
                        4 * (u + 1) + w + 1,
                        4 * u + w + 1,
                    ]);
                }
            }
        }
        SubDMesh {
            name: "regular".into(),
            vertices: v,
            faces,
            creases: HashMap::new(),
            reflect_plane: None,
        }
    }
    #[test]
    fn original_oriented_tensor_stencil() {
        let m = cage();
        let p = regular_limit_patch(&m, 4).unwrap();
        assert_eq!(
            p.control_vertex_ids,
            [[0, 1, 2, 3], [4, 5, 6, 7], [8, 9, 10, 11], [12, 13, 14, 15]]
        );
        assert_eq!(p.controls.concat(), m.vertices);
        assert_eq!(p.knots_u, KNOTS);
        let mut rotated = m.clone();
        rotated.faces[1].rotate_left(1);
        assert_eq!(regular_limit_patch(&rotated, 4).unwrap(), p);
    }
    #[test]
    fn exact_admission_refuses_invalid_and_extraordinary() {
        let m = cage();
        assert!(regular_limit_patch(&m, 0).is_err());
        let mut a = m.clone();
        a.faces[1].reverse();
        assert!(regular_limit_patch(&a, 4).is_err());
        let mut a = m.clone();
        a.creases.insert((5, 9), 0.25);
        assert!(regular_limit_patch(&a, 4).is_err());
        let mut a = m.clone();
        a.vertices[0].x = f64::NAN;
        assert!(regular_limit_patch(&a, 4).is_err());
        let mut a = m;
        a.faces[0][0] = a.faces[0][1];
        assert!(regular_limit_patch(&a, 4).is_err());
    }
}

/// Complete bounded smooth regular closed cage inventory. Each original
/// source face is extracted, never silently omitted. Geometry certification
/// is performed by the downstream exact B-Rep conversion.
pub fn regular_closed_limit_patches(m:&SubDMesh)->SubDResult<Vec<RegularLimitPatch>> {
    let n=m.faces.len();
    if !(16..=64).contains(&n)||m.vertices.len()!=n||m.reflect_plane.is_some()||m.creases.values().any(|s|*s!=0.) {
        return Err(no("bounded smooth closed regular cage required"));
    }
    let patches=(0..n).map(|i|regular_limit_patch(m,i)).collect::<SubDResult<Vec<_>>>()?;
    let mut es=BTreeMap::<(usize,usize),Vec<usize>>::new();
    let mut vv=BTreeSet::new();
    for(fi,q)in m.faces.iter().enumerate(){for k in 0..4{
        let(a,b)=(q[k],q[(k+1)%4]);vv.insert(a);es.entry(edge_key(a,b)).or_default().push(fi);
    }}
    if vv.len()!=n||es.len()!=2*n||es.values().any(|u|u.len()!=2||u[0]==u[1]) {
        return Err(no("closed cage edge/vertex inventory mismatch"));
    }
    let mut adjacency=vec![vec![];n];for u in es.values(){adjacency[u[0]].push(u[1]);adjacency[u[1]].push(u[0]);}
    let mut visited=BTreeSet::new();let mut todo=vec![0];while let Some(i)=todo.pop(){if visited.insert(i){todo.extend(adjacency[i].iter().copied());}}
    if visited.len()!=n{return Err(no("closed cage must be one connected component"));}
    Ok(patches)
}
