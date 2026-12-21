//! Exact picked faces of bounded rectangular arrangements and nested disks.
use super::Result;
use crate::brep::v2::{
    curve_2d::{
        join_curves_2d,
        regions::{region_area_2d, room_regions_2d},
        Curve2D, CurveRegion2D, CurveSense2D,
    },
    projection::Dyadic as D,
    BrepV2Error,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
type P = [f64; 2];
#[derive(Clone, Debug)]
pub(super) struct PickRegion {
    pub outer: Vec<Curve2D>,
    pub holes: Vec<Vec<Curve2D>>,
    pub area: f64,
}
fn err(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "pick_regions",
        reason: reason.into(),
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Rect(P, P),
    Disk(P, f64),
}
fn shape(r: &[Curve2D]) -> Result<Shape> {
    join_curves_2d(r, true)?;
    if let [Curve2D::Circle { center, radius, .. }] = r {
        return Ok(Shape::Disk(*center, *radius));
    }
    if r.len() != 4 {
        return Err(err("requires one circle or four rectangle sides").into());
    }
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut pts = vec![];
    for c in r {
        let Curve2D::Line { start, end } = *c else {
            return Err(err("nonline rectangle").into());
        };
        if (start[0] == end[0]) == (start[1] == end[1]) {
            return Err(err("noncardinal or collapsed rectangle").into());
        }
        for k in 0..2 {
            lo[k] = lo[k].min(start[k]);
            hi[k] = hi[k].max(start[k]);
        }
        pts.push(start);
    }
    for (i, p) in pts.iter().enumerate() {
        if pts[..i].contains(p) || (0..2).any(|k| p[k] != lo[k] && p[k] != hi[k]) {
            return Err(err("not a full rectangle").into());
        }
    }
    Ok(Shape::Rect(lo, hi))
}
fn ring(s: Shape) -> Vec<Curve2D> {
    match s {
        Shape::Disk(center, radius) => vec![Curve2D::Circle {
            center,
            radius,
            sense: CurveSense2D::Forward,
        }],
        Shape::Rect(a, b) => {
            let p = [a, [b[0], a[1]], b, [a[0], b[1]]];
            (0..4)
                .map(|i| Curve2D::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
                .collect()
        }
    }
}
fn classify(s: Shape, p: P) -> Result<i8> {
    match s {
        Shape::Rect(a, b) => Ok(if (0..2).any(|i| p[i] < a[i] || p[i] > b[i]) {
            -1
        } else if (0..2).any(|i| p[i] == a[i] || p[i] == b[i]) {
            0
        } else {
            1
        }),
        Shape::Disk(c, r) => {
            let x = D::from_f64(p[0])?.sub(D::from_f64(c[0])?)?;
            let y = D::from_f64(p[1])?.sub(D::from_f64(c[1])?)?;
            let r = D::from_f64(r)?;
            Ok(r.mul(r)?
                .sub(x.mul(x)?.add(y.mul(y)?)?)?
                .significand
                .signum() as i8)
        }
    }
}
fn exact_area(p: &[P]) -> Result<f64> {
    let mut s = D::ZERO;
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        s = s.add(
            D::from_f64(a[0])?
                .mul(D::from_f64(b[1])?)?
                .sub(D::from_f64(a[1])?.mul(D::from_f64(b[0])?)?)?,
        )?;
    }
    Ok(s.mul(D::from_f64(0.5)?)?.to_f64()?)
}
fn lines(p: &[P]) -> Vec<Curve2D> {
    (0..p.len())
        .map(|i| Curve2D::Line {
            start: p[i],
            end: p[(i + 1) % p.len()],
        })
        .collect()
}
fn in_poly(p: P, poly: &[P]) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if a[0] == b[0] && (a[1] > p[1]) != (b[1] > p[1]) && a[0] > p[0] {
            inside = !inside
        }
    }
    inside
}
// Pairwise room validation supplies the strict nesting/disjoint certificate.
// Select each bounded face, not the room parity subset.
fn nested_regions(shapes: &[Shape], picks: &[P], combine: bool) -> Result<Vec<PickRegion>> {
    let rings: Vec<_> = shapes.iter().copied().map(ring).collect();
    room_regions_2d(&rings)?;
    let n = shapes.len();
    let mut inside = vec![vec![false; n]; n];
    for i in 0..n {
        for j in 0..n {
            if i != j {
                // One actual boundary point is enough after complete pair separation.
                let p = match shapes[i] {
                    Shape::Rect(a, _) => a,
                    Shape::Disk(c, r) => [D::from_f64(c[0])?.add(D::from_f64(r)?)?.to_f64()?, c[1]],
                };
                inside[i][j] = classify(shapes[j], p)? == 1;
            }
        }
    }
    let depth: Vec<_> = inside
        .iter()
        .map(|v| v.iter().filter(|x| **x).count())
        .collect();
    let parent: Vec<_> = (0..n)
        .map(|i| (0..n).find(|&j| inside[i][j] && depth[i] == depth[j] + 1))
        .collect();
    let mut selected = BTreeSet::new();
    for &p in picks {
        let mut best = None;
        for i in 0..n {
            match classify(shapes[i], p)? {
                0 => return Err(err("pick on source boundary").into()),
                1 => {
                    if best.is_none_or(|j| depth[i] > depth[j]) {
                        best = Some(i)
                    }
                }
                _ => {}
            }
        }
        selected.insert(best.ok_or_else(|| err("pick outside bounded faces"))?);
    }
    let mut out = vec![];
    for &i in &selected {
        if combine && parent[i].is_some_and(|j| selected.contains(&j)) {
            continue;
        }
        let mut holes = vec![];
        let mut stack = vec![i];
        while let Some(k) = stack.pop() {
            for j in 0..n {
                if parent[j] == Some(k) {
                    if combine && selected.contains(&j) {
                        stack.push(j)
                    } else {
                        holes.push(rings[j].iter().rev().map(|c| c.reversed()).collect())
                    }
                }
            }
        }
        let r = CurveRegion2D {
            outer: rings[i].clone(),
            holes,
        };
        let area = region_area_2d(&r)?.midpoint();
        out.push(PickRegion {
            outer: r.outer,
            holes: r.holes,
            area,
        });
    }
    Ok(out)
}
type I = (usize, usize);
fn neighbors((i, j): I, nx: usize, ny: usize) -> Vec<I> {
    let mut v = vec![];
    if i > 0 {
        v.push((i - 1, j))
    }
    if j > 0 {
        v.push((i, j - 1))
    }
    if i + 1 < nx {
        v.push((i + 1, j))
    }
    if j + 1 < ny {
        v.push((i, j + 1))
    }
    v
}
fn grid_regions(ss: &[Shape], picks: &[P], combine: bool) -> Result<Vec<PickRegion>> {
    let mut xs = vec![];
    let mut ys = vec![];
    for s in ss {
        let Shape::Rect(a, b) = *s else {
            return Err(err("crossing circles unsupported").into());
        };
        xs.extend([a[0], b[0]]);
        ys.extend([a[1], b[1]]);
    }
    for a in [&mut xs, &mut ys] {
        a.sort_by(f64::total_cmp);
        a.dedup_by(|a, b| *a == *b);
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    if nx * ny > 16384 {
        return Err(err("arrangement budget").into());
    }
    let mut signatures = BTreeMap::new();
    for i in 0..nx {
        for j in 0..ny {
            let v: Vec<_> = ss
                .iter()
                .enumerate()
                .filter_map(|(k, s)| {
                    let Shape::Rect(a, b) = *s else {
                        unreachable!()
                    };
                    (xs[i] >= a[0] && xs[i + 1] <= b[0] && ys[j] >= a[1] && ys[j + 1] <= b[1])
                        .then_some(k)
                })
                .collect();
            if !v.is_empty() {
                signatures.insert((i, j), v);
            }
        }
    }
    let mut faces = BTreeMap::<I, usize>::new();
    let mut sets: Vec<BTreeSet<I>> = vec![];
    for (&cell, sig) in &signatures {
        if faces.contains_key(&cell) {
            continue;
        }
        let id = sets.len();
        let mut set = BTreeSet::new();
        let mut q = VecDeque::from([cell]);
        faces.insert(cell, id);
        while let Some(c) = q.pop_front() {
            set.insert(c);
            for n in neighbors(c, nx, ny) {
                if !faces.contains_key(&n) && signatures.get(&n) == Some(sig) {
                    faces.insert(n, id);
                    q.push_back(n);
                }
            }
        }
        sets.push(set);
    }
    let mut selected = BTreeSet::new();
    for &p in picks {
        for &s in ss {
            if classify(s, p)? == 0 {
                return Err(err("pick on source boundary").into());
            }
        }
        let mut found = BTreeSet::new();
        for (&(i, j), &face) in &faces {
            if xs[i] <= p[0] && p[0] <= xs[i + 1] && ys[j] <= p[1] && p[1] <= ys[j + 1] {
                found.insert(face);
            }
        }
        if found.len() != 1 {
            return Err(err("pick not uniquely in bounded face").into());
        }
        selected.extend(found);
    }
    let groups: Vec<BTreeSet<I>> = if combine {
        vec![selected
            .iter()
            .flat_map(|&i| sets[i].iter().copied())
            .collect()]
    } else {
        selected.iter().map(|&i| sets[i].clone()).collect()
    };
    let mut out = vec![];
    for cells in groups {
        let mut edges = BTreeSet::new();
        for (i, j) in cells {
            let p = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            for k in 0..4 {
                let (a, b) = (p[k], p[(k + 1) % 4]);
                if !edges.remove(&(b, a)) {
                    edges.insert((a, b));
                }
            }
        }
        let mut next = BTreeMap::new();
        let mut incoming = BTreeSet::new();
        for (a, b) in edges {
            if next.insert(a, b).is_some() || !incoming.insert(b) {
                return Err(err("nonmanifold point contact in selected boundary").into());
            }
        }
        let mut loops = vec![];
        while let Some((&start, _)) = next.first_key_value() {
            let mut p = vec![];
            let mut c = start;
            loop {
                p.push([xs[c.0], ys[c.1]]);
                c = next.remove(&c).ok_or_else(|| err("open boundary"))?;
                if c == start {
                    break;
                }
            }
            // Remove collinear grid seams exactly; retain real corners.
            let q: Vec<_> = (0..p.len())
                .filter_map(|i| {
                    let a = p[(i + p.len() - 1) % p.len()];
                    let b = p[i];
                    let c = p[(i + 1) % p.len()];
                    (!(a[0] == b[0] && b[0] == c[0] || a[1] == b[1] && b[1] == c[1])).then_some(b)
                })
                .collect();
            let a = exact_area(&q)?;
            if a == 0. {
                return Err(err("zero-area arrangement ring").into());
            }
            loops.push((q, a));
        }
        let mut owners = vec![];
        for (p, a) in &loops {
            if *a > 0. {
                owners.push((p.clone(), *a, Vec::<Vec<P>>::new()));
            }
        }
        for (p, a) in &loops {
            if *a < 0. {
                let i = (0..owners.len())
                    .filter(|&i| in_poly(p[0], &owners[i].0))
                    .min_by(|&i, &j| owners[i].1.total_cmp(&owners[j].1))
                    .ok_or_else(|| err("hole without owner"))?;
                owners[i].2.push(p.clone());
            }
        }
        for (p, a, holes) in owners {
            let mut total = D::from_f64(a)?;
            for h in &holes {
                total = total.add(D::from_f64(exact_area(h)?)?)?;
            }
            let area = total.to_f64()?;
            if area <= 0. {
                return Err(err("invalid material area").into());
            }
            out.push(PickRegion {
                outer: lines(&p),
                holes: holes.iter().map(|h| lines(h)).collect(),
                area,
            });
        }
    }
    Ok(out)
}
pub(super) fn pick_regions(
    rings: &[Vec<Curve2D>],
    picks: &[P],
    combine: bool,
) -> Result<Vec<PickRegion>> {
    if rings.is_empty()
        || rings.len() > 128
        || picks.is_empty()
        || picks.len() > 256
        || picks.iter().flatten().any(|x| !x.is_finite())
    {
        return Err(err("bounded finite rings and picks required").into());
    }
    let mut ss = rings.iter().map(|r| shape(r)).collect::<Result<Vec<_>>>()?;
    // Canonical source ordering independent of authored input order.
    let key = |s: &Shape| match *s {
        Shape::Rect(a, b) => [a[0], a[1], b[0], b[1], 0.],
        Shape::Disk(c, r) => [c[0], c[1], r, 0., 1.],
    };
    ss.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        (0..5)
            .map(|i| a[i].total_cmp(&b[i]))
            .find(|o| !o.is_eq())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if ss.windows(2).any(|w| w[0] == w[1]) {
        return Err(err("duplicate rings").into());
    }
    if ss.iter().all(|s| matches!(s, Shape::Rect(..))) {
        grid_regions(&ss, picks, combine)
    } else {
        nested_regions(&ss, picks, combine)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crossing_and_nested() {
        let a = ring(Shape::Rect([0., 0.], [4., 4.]));
        let b = ring(Shape::Rect([2., 2.], [6., 6.]));
        let r = pick_regions(
            &[a.clone(), b.clone()],
            &[[1., 1.], [3., 3.], [5., 5.]],
            true,
        )
        .unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].area, 28.);
        assert_eq!(r[0].outer.len(), 8);
        assert_eq!(
            pick_regions(&[a.clone(), b.clone()], &[[2., 1.]], false).unwrap()[0].area,
            12.
        );
        assert!(pick_regions(&[a, b], &[[2., 3.]], true).is_err());
        let rings = [
            ring(Shape::Rect([0., 0.], [10., 10.])),
            ring(Shape::Rect([2., 2.], [8., 8.])),
            ring(Shape::Disk([5., 5.], 1.)),
        ];
        let r = pick_regions(&rings, &[[1., 1.], [3., 3.]], true).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].holes.len(), 1);
        assert!((r[0].area - (100. - std::f64::consts::PI)).abs() < 1e-12);
    }
}
