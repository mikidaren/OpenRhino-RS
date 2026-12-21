//! Conservative positional error certificate for *finite* smooth
//! Catmull-Clark refinement. The bound covers the rounded finite control
//! mesh's bilinear cells and the exact original limit over the paired face
//! domains. It does not certify Hausdorff topology, derivatives, mass,
//! or an exact finite NURBS representation of extraordinary vertices.
use crate::{catmull_clark::subdivide_once, SubDError, SubDMesh, SubDResult};
use std::collections::{BTreeMap, BTreeSet};
fn no(s: &str) -> SubDError {
    SubDError::Unsupported(s.into())
}
const MAX: usize = 65536;
#[derive(Clone, Copy)]
struct Iv {
    lo: f64,
    hi: f64,
}
impl Iv {
    fn point(x: f64) -> SubDResult<Self> {
        if !x.is_finite() {
            return Err(no("nonfinite control"));
        }
        Ok(Self { lo: x, hi: x })
    }
    fn bound(lo: f64, hi: f64) -> SubDResult<Self> {
        let (lo, hi) = (lo.next_down(), hi.next_up());
        if !lo.is_finite() || !hi.is_finite() || lo > hi {
            return Err(no("interval arithmetic range"));
        }
        Ok(Self { lo, hi })
    }
    fn add(self, b: Self) -> SubDResult<Self> {
        Self::bound(self.lo + b.lo, self.hi + b.hi)
    }
    fn mul(self, k: usize) -> SubDResult<Self> {
        if k == 0 {
            return Self::point(0.);
        }
        Self::bound(self.lo * k as f64, self.hi * k as f64)
    }
    fn div(self, k: usize) -> SubDResult<Self> {
        if k == 0 {
            return Err(no("zero mask denominator"));
        }
        Self::bound(self.lo / k as f64, self.hi / k as f64)
    }
}
type P = [Iv; 3];
type Edge = (usize, usize);
type Faces = Vec<Vec<usize>>;
fn plus(a: P, b: P) -> SubDResult<P> {
    Ok([a[0].add(b[0])?, a[1].add(b[1])?, a[2].add(b[2])?])
}
fn scale(a: P, k: usize) -> SubDResult<P> {
    Ok([a[0].mul(k)?, a[1].mul(k)?, a[2].mul(k)?])
}
fn divide(a: P, k: usize) -> SubDResult<P> {
    Ok([a[0].div(k)?, a[1].div(k)?, a[2].div(k)?])
}
fn avg(it: impl IntoIterator<Item = P>) -> SubDResult<P> {
    let mut p = [Iv { lo: 0., hi: 0. }; 3];
    let mut n = 0;
    for x in it {
        p = plus(p, x)?;
        n += 1;
    }
    divide(p, n)
}
fn key(a: usize, b: usize) -> Edge {
    (a.min(b), a.max(b))
}
struct Topo {
    star: Vec<Vec<usize>>,
    neighbors: Vec<Vec<usize>>,
    edges: BTreeMap<Edge, Vec<(usize, usize, usize)>>,
}
fn topology(f: &Faces, n: usize) -> SubDResult<Topo> {
    if n == 0 || n > MAX || f.is_empty() || f.len() > MAX {
        return Err(no("topology budget"));
    }
    let mut t = Topo {
        star: vec![vec![]; n],
        neighbors: vec![vec![]; n],
        edges: BTreeMap::new(),
    };
    for (i, q) in f.iter().enumerate() {
        if q.len() != 4 || q.iter().any(|&v| v >= n) || q.iter().collect::<BTreeSet<_>>().len() != 4
        {
            return Err(no("requires distinct quad corners"));
        }
        for k in 0..4 {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            t.star[a].push(i);
            t.edges.entry(key(a, b)).or_default().push((i, a, b));
        }
    }
    let mut fa = vec![vec![]; f.len()];
    for (&(a, b), u) in &t.edges {
        let [(i, x, y), (j, z, w)] = u.as_slice() else {
            return Err(no("boundary or nonmanifold edge"));
        };
        if x != w || y != z || i == j {
            return Err(no("orientation or incidence mismatch"));
        }
        t.neighbors[a].push(b);
        t.neighbors[b].push(a);
        fa[*i].push(*j);
        fa[*j].push(*i);
    }
    let mut seen = BTreeSet::new();
    let mut todo = vec![0];
    while let Some(i) = todo.pop() {
        if seen.insert(i) {
            todo.extend(fa[i].iter().copied());
        }
    }
    if seen.len() != f.len() {
        return Err(no("requires one connected closed cage"));
    }
    for i in 0..n {
        let k = t.neighbors[i].len();
        if !(3..=32).contains(&k) || t.star[i].len() != k {
            return Err(no("invalid closed vertex fan"));
        }
        let mut fan = BTreeMap::<usize, BTreeSet<usize>>::new();
        for &j in &t.neighbors[i] {
            let u = &t.edges[&key(i, j)];
            fan.entry(u[0].0).or_default().insert(u[1].0);
            fan.entry(u[1].0).or_default().insert(u[0].0);
        }
        if fan.len() != k || fan.values().any(|x| x.len() != 2) {
            return Err(no("not single cyclic fan"));
        }
        let mut seen = BTreeSet::new();
        let mut todo = vec![t.star[i][0]];
        while let Some(j) = todo.pop() {
            if seen.insert(j) {
                todo.extend(fan[&j].iter().copied());
            }
        }
        if seen.len() != k {
            return Err(no("disconnected vertex fan"));
        }
    }
    Ok(t)
}
fn refine(v: &[P], f: &Faces, t: &Topo) -> SubDResult<(Vec<P>, Faces)> {
    if f.len().checked_mul(4).is_none_or(|n| n > MAX)
        || v.len()
            .checked_add(t.edges.len())
            .and_then(|n| n.checked_add(f.len()))
            .is_none_or(|n| n > MAX)
    {
        return Err(no("refinement budget"));
    }
    let fp = f
        .iter()
        .map(|q| avg(q.iter().map(|&i| v[i])))
        .collect::<SubDResult<Vec<_>>>()?;
    let mut out = Vec::new();
    for (i, &p) in v.iter().enumerate() {
        let k = t.neighbors[i].len();
        let ff = avg(t.star[i].iter().map(|&j| fp[j]))?;
        let mut mids = Vec::new();
        for &j in &t.neighbors[i] {
            mids.push(divide(plus(p, v[j])?, 2)?);
        }
        let rr = avg(mids)?;
        out.push(divide(
            plus(plus(ff, scale(rr, 2)?)?, scale(p, k - 3)?)?,
            k,
        )?);
    }
    let mut edge_ix = BTreeMap::new();
    for (&(a, b), uses) in &t.edges {
        edge_ix.insert((a, b), out.len());
        out.push(avg([v[a], v[b], fp[uses[0].0], fp[uses[1].0]])?);
    }
    let off = out.len();
    out.extend(fp);
    let mut faces = vec![];
    for (i, q) in f.iter().enumerate() {
        for j in 0..4 {
            faces.push(vec![
                q[j],
                edge_ix[&key(q[j], q[(j + 1) % 4])],
                off + i,
                edge_ix[&key(q[j], q[(j + 3) % 4])],
            ]);
        }
    }
    Ok((out, faces))
}
fn upper(v: &[P], m: &SubDMesh, t: &Topo) -> SubDResult<f64> {
    // All descendants of a cell use only nonnegative convex subdivision
    // masks in the face-star support of that cell. The actual rounded
    // finite bilinear cell and exact limit occupy the same enclosed AABB.
    let mut best = 0f64;
    for f in &m.faces {
        let ids = f
            .iter()
            .flat_map(|&i| t.star[i].iter().flat_map(|&j| m.faces[j].iter().copied()))
            .collect::<BTreeSet<_>>();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for i in ids {
            let p = m.vertices[i];
            for (j, x) in [p.x, p.y, p.z].into_iter().enumerate() {
                if !x.is_finite() {
                    return Err(no("nonfinite native refine"));
                }
                lo[j] = lo[j].min(v[i][j].lo).min(x);
                hi[j] = hi[j].max(v[i][j].hi).max(x);
            }
        }
        let mut s = 0.;
        for j in 0..3 {
            let d = (hi[j] - lo[j]).next_up();
            s = (s + (d * d).next_up()).next_up();
        }
        if !s.is_finite() {
            return Err(no("bound arithmetic range"));
        }
        let mut q = s.sqrt().next_up();
        for _ in 0..4 {
            if (q * q).next_down() >= s {
                break;
            }
            q = q.next_up();
        }
        if !q.is_finite() || (q * q).next_down() < s {
            return Err(no("unproved sqrt upper"));
        }
        best = best.max(q);
    }
    Ok(best)
}
#[derive(Debug, Clone, serde::Serialize)]
pub struct RefinementReceipt {
    pub level: usize,
    pub faces: usize,
    pub vertices: usize,
    pub positional_upper_m: f64,
    pub reached: bool,
    pub approximation: bool,
}
pub fn certified_refinement(
    m: &SubDMesh,
    target: f64,
    max_level: usize,
) -> SubDResult<RefinementReceipt> {
    if !target.is_finite()
        || target <= 0.
        || max_level > 6
        || !m.creases.is_empty()
        || m.reflect_plane.is_some()
        || m.vertices.len() > MAX
        || m.faces.len() > MAX
        || m.faces.iter().any(|q| q.len() != 4)
    {
        return Err(no("bounded smooth closed refinement profile only"));
    }
    let mut actual = m.clone();
    let mut v = m
        .vertices
        .iter()
        .map(|p| Ok([Iv::point(p.x)?, Iv::point(p.y)?, Iv::point(p.z)?]))
        .collect::<SubDResult<Vec<P>>>()?;
    for level in 0..=max_level {
        let t = topology(&actual.faces, actual.vertices.len())?;
        let b = upper(&v, &actual, &t)?;
        if b <= target || level == max_level {
            return Ok(RefinementReceipt {
                level,
                faces: actual.faces.len(),
                vertices: actual.vertices.len(),
                positional_upper_m: b,
                reached: b <= target,
                approximation: true,
            });
        }
        let (vv, ff) = refine(&v, &actual.faces, &t)?;
        actual = subdivide_once(&actual);
        if actual.faces != ff || actual.vertices.len() != vv.len() {
            return Err(no("native refinement topology divergence"));
        }
        v = vv;
    }
    Err(no("unreached refinement"))
}
#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Vec3;
    fn cube() -> SubDMesh {
        let pts = [
            [-1., -1., -1.],
            [1., -1., -1.],
            [1., 1., -1.],
            [-1., 1., -1.],
            [-1., -1., 1.],
            [1., -1., 1.],
            [1., 1., 1.],
            [-1., 1., 1.],
        ];
        SubDMesh {
            name: "extraordinary cube".into(),
            vertices: pts.map(|p| Vec3::new(p[0], p[1], p[2])).to_vec(),
            faces: vec![
                vec![0, 3, 2, 1],
                vec![4, 5, 6, 7],
                vec![0, 1, 5, 4],
                vec![1, 2, 6, 5],
                vec![2, 3, 7, 6],
                vec![3, 0, 4, 7],
            ],
            creases: Default::default(),
            reflect_plane: None,
        }
    }
    #[test]
    fn extraordinary_refinement_bound_not_exact_body() {
        let q = certified_refinement(&cube(), 0.2, 5).unwrap();
        assert!(q.reached && q.approximation);
        assert_eq!((q.level, q.faces, q.vertices), (5, 6144, 6146));
        let independent = (7255018232890825_f64 / 205195258022068224_f64).sqrt();
        assert!(q.positional_upper_m >= independent && q.positional_upper_m < 0.2);
        let fail = certified_refinement(&cube(), 0.1, 5).unwrap();
        assert!(!fail.reached && fail.approximation);
    }
    #[test]
    fn malformed_and_creased_cages_refuse_bound() {
        let mut b = cube();
        b.faces.pop();
        assert!(certified_refinement(&b, 0.1, 3).is_err());
        let mut b = cube();
        b.creases.insert((0, 1), 0.5);
        assert!(certified_refinement(&b, 0.1, 3).is_err());
        assert!(certified_refinement(&cube(), f64::NAN, 3).is_err());
        assert!(certified_refinement(&cube(), 1., 7).is_err());
    }
}
