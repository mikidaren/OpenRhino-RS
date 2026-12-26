//! Incremental straight-edge arrangement. Only the new stroke needs intersection
//! tests against an already noded network. Plane charts are derived at junctions.
use std::collections::{BTreeMap, BTreeSet};
pub type P = [f64; 3];
type Edge = (usize, usize);
pub fn sub(a: P, b: P) -> P {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn dot(a: P, b: P) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
pub fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn norm(p: P) -> f64 {
    dot(p, p).sqrt()
}
pub fn unit(p: P) -> P {
    let l = norm(p);
    p.map(|x| x / l)
}
fn key(a: usize, b: usize) -> Edge {
    (a.min(b), a.max(b))
}
fn on(p: P, a: P, b: P, t: f64) -> bool {
    let d = sub(b, a);
    let v = sub(p, a);
    let u = dot(v, d) / dot(d, d);
    norm(sub(v, d.map(|x| x * u.clamp(0., 1.)))) <= t
}
fn meet(a: P, b: P, c: P, d: P, t: f64) -> Option<P> {
    let u = sub(b, a);
    let v = sub(d, c);
    let n = cross(u, v);
    let den = dot(n, n);
    if den == 0. {
        return None;
    }
    let s = dot(cross(sub(c, a), v), n) / den;
    if !(0.0..=1.0).contains(&s) {
        return None;
    }
    let p = std::array::from_fn(|i| a[i] + s * u[i]);
    on(p, c, d, t).then_some(p)
}
#[derive(Default)]
pub struct Graph {
    pub pts: Vec<P>,
    pub edges: BTreeMap<Edge, BTreeSet<usize>>,
    pub stroke: BTreeSet<Edge>,
    pub cells: Vec<Vec<usize>>,
}
#[derive(Default)]
pub(super) struct VertexIndex {
    bins: BTreeMap<[i64; 3], Vec<usize>>,
    points: Vec<P>,
}
impl VertexIndex {
    pub(super) fn insert(&mut self, p: P, t: f64) -> usize {
        let Self { bins, points } = self;
        let bin = p.map(|x| (x / t).floor() as i64);
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    let q = [
                        bin[0].saturating_add(i),
                        bin[1].saturating_add(j),
                        bin[2].saturating_add(k),
                    ];
                    if let Some(ids) = bins.get(&q) {
                        for &idx in ids {
                            if norm(sub(points[idx], p)) <= t {
                                return idx;
                            }
                        }
                    }
                }
            }
        }
        let idx = points.len();
        points.push(p);
        bins.entry(bin).or_default().push(idx);
        idx
    }
}
impl Graph {
    pub fn build(
        lines: &[[P; 2]],
        stroke: [P; 2],
        t: f64,
        extra: impl IntoIterator<Item = P>,
    ) -> Self {
        let mut g = Self::default();
        let [a, b] = stroke;
        let mut index = VertexIndex::default();
        let mut id = |p| index.insert(p, t);
        let mut cuts = vec![id(a), id(b)];
        cuts.extend(extra.into_iter().map(&mut id));
        let mut parts = vec![];
        for (i, &[c, d]) in lines.iter().enumerate() {
            let mut nodes = vec![id(c), id(d)];
            for p in [a, b] {
                if on(p, c, d, t) {
                    nodes.push(id(p))
                }
            }
            for p in [c, d] {
                if on(p, a, b, t) {
                    cuts.push(id(p))
                }
            }
            if let Some(p) = meet(a, b, c, d, t) {
                let x = id(p);
                nodes.push(x);
                cuts.push(x)
            }
            parts.push((i, c, d, nodes));
        }
        parts.push((lines.len(), a, b, cuts));
        g.pts = index.points;
        for (i, c, d, mut nodes) in parts {
            let param = |&idx: &usize| dot(sub(g.pts[idx], c), sub(d, c));
            nodes.sort_by(|x, y| param(x).total_cmp(&param(y)));
            nodes.dedup();
            for pair in nodes.windows(2) {
                let e = key(pair[0], pair[1]);
                let sources = g.edges.entry(e).or_default();
                if i == lines.len() {
                    g.stroke.insert(e);
                } else {
                    sources.insert(i);
                }
            }
        }
        let x = unit(sub(b, a));
        let mut normals: Vec<P> = vec![];
        let touched: BTreeSet<_> = g.stroke.iter().flat_map(|&(i, j)| [i, j]).collect();
        for &(i, j) in g.edges.keys() {
            if !touched.contains(&i) && !touched.contains(&j) {
                continue;
            }
            let n = cross(x, sub(g.pts[j], g.pts[i]));
            if norm(n) <= t {
                continue;
            }
            let mut n = unit(n);
            let axis = (0..3)
                .max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs()))
                .unwrap();
            if n[axis] < 0. {
                n = n.map(|v| -v)
            }
            if normals.iter().all(|&m| norm(sub(n, m)) > 1e-12) {
                normals.push(n)
            }
        }
        let mut seen = BTreeSet::new();
        for n in normals {
            g.walk(a, x, n, t, &mut seen)
        }
        g
    }
    fn walk(&mut self, o: P, x: P, n: P, t: f64, seen: &mut BTreeSet<Vec<Edge>>) {
        let y = cross(n, x);
        let mut adj = vec![vec![]; self.pts.len()];
        let plane = |i: usize| dot(n, sub(self.pts[i], o)).abs() <= t;
        for &(a, b) in self.edges.keys() {
            if plane(a) && plane(b) {
                adj[a].push(b);
                adj[b].push(a)
            }
        }
        for (i, links) in adj.iter_mut().enumerate() {
            let angle = |j: usize| {
                let d = sub(self.pts[j], self.pts[i]);
                dot(d, y).atan2(dot(d, x))
            };
            links.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
        }
        let mut visited = BTreeSet::new();
        for &(i, j) in &self.stroke {
            for (mut a, mut b) in [(i, j), (j, i)] {
                let mut path: Vec<usize> = vec![a];
                let mut at = BTreeMap::from([(a, 0)]);
                while visited.insert((a, b)) {
                    if let Some(&start) = at.get(&b) {
                        let ring = &path[start..];
                        if ring.len() >= 3 {
                            let edges = boundary(ring);
                            let area: f64 = ring
                                .iter()
                                .zip(ring.iter().cycle().skip(1))
                                .map(|(&u, &v)| {
                                    dot(n, cross(sub(self.pts[u], o), sub(self.pts[v], o)))
                                })
                                .sum();
                            if area > t * t
                                && edges.iter().any(|e| self.stroke.contains(e))
                                && seen.insert(edges)
                            {
                                self.cells.push(ring.to_vec());
                            }
                        }
                        for v in path.drain(start + 1..) {
                            at.remove(&v);
                        }
                    } else {
                        at.insert(b, path.len());
                        path.push(b);
                    }
                    let links = &adj[b];
                    let Some(k) = links.iter().position(|&v| v == a) else {
                        break;
                    };
                    (a, b) = (b, links[(k + links.len() - 1) % links.len()]);
                }
            }
        }
    }
}
pub fn boundary(r: &[usize]) -> Vec<Edge> {
    let mut edges: Vec<_> = r
        .iter()
        .zip(r.iter().cycle().skip(1))
        .map(|(&a, &b)| key(a, b))
        .collect();
    edges.sort_unstable();
    edges
}
#[cfg(test)]
mod tests {
    use super::*;
    fn p(x: f64, y: f64) -> P {
        [x, y, x + 2. * y]
    }
    fn draw(strokes: &[[P; 2]]) -> Graph {
        let mut g = Graph::default();
        for &s in strokes {
            let lines: Vec<_> = g.edges.keys().map(|&(i, j)| [g.pts[i], g.pts[j]]).collect();
            g = Graph::build(&lines, s, 1e-9, []);
        }
        g
    }
    #[test]
    fn crossing_overlap_and_skew() {
        let a = p(0., 0.);
        let b = p(2., 0.);
        assert_eq!(draw(&[[a, b], [p(1., -1.), p(1., 1.)]]).edges.len(), 4);
        assert_eq!(draw(&[[a, b], [p(1., 0.), p(3., 0.)]]).edges.len(), 3);
        assert_eq!(draw(&[[a, b], [b, a]]).edges.len(), 1);
        assert_eq!(
            draw(&[[a, b], [[1., -1., 8.], [1., 1., 8.]]]).edges.len(),
            2
        );
    }
    #[test]
    fn oblique_split_and_dangling_end() {
        let [a, b, c, d] = [p(0., 0.), p(2., 0.), p(2., 2.), p(0., 2.)];
        let mut s = vec![[a, b], [c, d], [b, c], [d, a]];
        assert_eq!(draw(&s).cells.len(), 1);
        s.push([p(0., 1.), p(0.5, 1.)]);
        assert!(draw(&s).cells.is_empty());
        s.push([p(1., -1.), p(1., 3.)]);
        let g = draw(&s);
        assert_eq!(g.cells.len(), 2);
        assert_eq!(g.edges.len(), 11);
    }
    #[test]
    fn two_rooms_one_stroke() {
        let (a, b, c, d, e, f) = (
            p(0., 1.),
            p(1., 1.),
            p(2., 1.),
            p(0., 0.),
            p(1., 0.),
            p(2., 0.),
        );
        assert_eq!(
            draw(&[[a, b], [b, c], [d, a], [e, b], [c, f], [d, f]])
                .cells
                .len(),
            2
        );
    }
    #[test]
    fn bow_tie() {
        let (a, b, c, d) = (p(0., 0.), p(2., 0.), p(0., 2.), p(2., 2.));
        assert_eq!(draw(&[[a, b], [b, c], [c, d], [d, a]]).cells.len(), 2);
    }
}
