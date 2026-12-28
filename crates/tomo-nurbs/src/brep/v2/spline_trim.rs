//! Rational Bezier spans on single-span tensor patchs. All splitting takes
//! place in homogeneous coordinates, independently of the display grid.
use super::surface_trace::choose;
use super::*;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;
type P = [f64; 2];
type W = WeightedUv;
type Span = Vec<W>;
type Ring = Vec<Span>;
pub(super) type Region = Vec<Ring>;
type R<T> = Result<T, BrepV2Error>;
const EPS: f64 = 1e-12;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
fn bad() -> BrepV2Error {
    BrepV2Error::InvalidParameter{field:"spline trim",reason:"Use simple oriented rims on a bilinear height field and cross the boundary transversely.".into()}
}
fn point(position: P) -> W {
    W {
        position,
        weight: 1.,
    }
}
fn line(a: P, b: P) -> Span {
    vec![point(a), point(b)]
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn near(a: P, b: P) -> bool {
    let d = sub(a, b);
    dot(d, d) <= EPS * EPS
}
fn mix(a: W, b: W, t: f64) -> W {
    let x = a.weight * (1. - t);
    let y = b.weight * t;
    let weight = x + y;
    W {
        position: std::array::from_fn(|i| (x * a.position[i] + y * b.position[i]) / weight),
        weight,
    }
}
fn split(c: &[W], t: f64) -> (Span, Span) {
    let mut r = c.to_vec();
    let mut l = vec![c[0]];
    let mut right = vec![*c.last().unwrap()];
    for i in 1..c.len() {
        for j in (i..c.len()).rev() {
            r[j] = mix(r[j - 1], r[j], t)
        }
        l.push(r[i]);
        right.push(*r.last().unwrap());
    }
    right.reverse();
    (l, right)
}
fn knots(d: usize) -> Vec<f64> {
    [vec![0.; d + 1], vec![1.; d + 1]].concat()
}
fn expand(c: &PCurve2D) -> R<Ring> {
    match c {
        PCurve2D::Line { start, end, .. } => Ok(vec![line(*start, *end)]),
        PCurve2D::NurbsCurve {
            degree,
            knots: k,
            control_points: cp,
            domain,
        } => {
            let d = *degree;
            if !(1..=16).contains(&d)
                || cp.len() <= d
                || k.len() != cp.len() + d + 1
                || cp.iter().any(|p| !(p.weight > 0. && p.weight.is_finite()))
                || !k.windows(2).all(|x| x[0].is_finite() && x[0] <= x[1])
                || !k.last().unwrap().is_finite()
                || domain.min < k[d]
                || domain.max > k[cp.len()]
                || domain.max <= domain.min
            {
                return Err(bad());
            }
            if k == &knots(d) && *domain == UNIT {
                return Ok(vec![cp.clone()]);
            }
            let mut out = vec![];
            for pair in k[d..=cp.len()].windows(2) {
                let (a, b) = (pair[0].max(domain.min), pair[1].min(domain.max));
                if b <= a {
                    continue;
                }
                let (first, rows) = surface_trace::basis(k, d, a, b);
                let mut span = vec![];
                for i in 0..=d {
                    let mut p = [0., 0.];
                    let mut weight = 0.;
                    for (j, row) in rows.iter().enumerate() {
                        let q = cp[first + j];
                        let w = q.weight * row[i];
                        weight += w;
                        for z in 0..2 {
                            p[z] += q.position[z] * w
                        }
                    }
                    if weight <= 0. {
                        return Err(bad());
                    }
                    span.push(W {
                        position: p.map(|v| v / weight),
                        weight,
                    })
                }
                out.push(span)
            }
            Ok(out)
        }
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let sweep = angles.max - angles.min;
            if !(sweep > 0. && sweep <= std::f64::consts::TAU && *radius > 0.) {
                return Err(bad());
            }
            let n = (sweep / std::f64::consts::FRAC_PI_2).ceil() as usize;
            let step = if *reversed { -sweep } else { sweep } / n as f64;
            let start = if *reversed { angles.max } else { angles.min };
            let at = |a: f64, w: f64| W {
                position: [
                    center[0] + radius * a.cos() / w,
                    center[1] + radius * a.sin() / w,
                ],
                weight: w,
            };
            Ok((0..n)
                .map(|i| {
                    let a = start + i as f64 * step;
                    vec![
                        at(a, 1.),
                        at(a + step * 0.5, (step * 0.5).cos()),
                        at(a + step, 1.),
                    ]
                })
                .collect())
        }
    }
}
fn expand_ring<'a>(r: impl IntoIterator<Item = &'a PCurve2D>) -> R<Ring> {
    let mut out = vec![];
    for c in r {
        out.extend(expand(c)?)
    }
    if out.is_empty() {
        return Err(bad());
    }
    for i in 0..out.len() {
        let next = out[(i + 1) % out.len()][0].position;
        let end = out[i].last_mut().unwrap();
        if !near(end.position, next) {
            return Err(bad());
        }
        end.position = next
    }
    Ok(out)
}
pub(super) fn read(b: &BrepBodyV2, f: &Face) -> R<Region> {
    if f.outer_loop.is_none() {
        let r = surface_trim::loops(b, f)?.remove(0);
        return Ok(vec![(0..4).map(|i| line(r[i], r[(i + 1) % 4])).collect()]);
    }
    measure::trims(b, f)?.into_iter().map(expand_ring).collect()
}
pub(super) fn bilinear(s: &NurbsSurface) -> bool {
    s.degree_u == 1
        && s.degree_v == 1
        && s.control_points
            .iter()
            .all(|p| p.weight == s.control_points[0].weight)
}
fn chart(s: &NurbsSurface) -> R<()> {
    if s.knots_u != knots(s.degree_u)
        || s.knots_v != knots(s.degree_v)
        || s.control_points.iter().any(|p| p.weight <= 0.)
    {
        return Err(bad());
    }
    Ok(())
}
// Certify an injective chart independently of world orientation. In the
// dual corner frame, U and V derivatives stay in disjoint open cones.
// For rational patches the derivative numerator is dN - S*dW. Bound
// its linear projections by the control hull of S.
fn certify_chart(s: &NurbsSurface) -> R<()> {
    let net = &s.control_points;
    let origin = net[0].pos;
    let x = net[(s.num_u - 1) * s.num_v].pos - origin;
    let y = net[s.num_v - 1].pos - origin;
    let normal = x.cross(y);
    let u = y.cross(normal);
    let v = normal.cross(x);
    for (stride, axis) in [(s.num_v, u + v), (s.num_v, u - v), (1, v + u), (1, v - u)] {
        let scalar = |p: &ControlPoint| (p.pos - origin).dot(axis);
        let lo = net.iter().map(scalar).fold(f64::INFINITY, f64::min);
        let hi = net.iter().map(scalar).fold(f64::NEG_INFINITY, f64::max);
        for i in stride..net.len() {
            if stride == 1 && i % s.num_v == 0 {
                continue;
            }
            let (a, b) = (&net[i - stride], &net[i]);
            let worst = if b.weight >= a.weight { hi } else { lo };
            if !((scalar(b) - worst) * b.weight > (scalar(a) - worst) * a.weight) {
                return Err(bad());
            }
        }
    }
    Ok(())
}
// Compose each homogeneous tensor basis with the rational UV path.
// The denominator is shared, so no fitting or interpolation of 3D edges.
fn tensor_lift(s: &NurbsSurface, c: &[W]) -> R<NurbsCurve> {
    let [u, v, w] = components(c);
    let basis = |p: Vec<f64>, degree: usize| {
        let q: Vec<_> = w.iter().zip(&p).map(|(a, b)| a - b).collect();
        let powers = |a: &[f64]| {
            let mut rows = vec![vec![1.]];
            for i in 0..degree {
                rows.push(product(&rows[i], a))
            }
            rows
        };
        let (x, y) = (powers(&p), powers(&q));
        (0..=degree)
            .map(|i| {
                product(&x[i], &y[degree - i])
                    .into_iter()
                    .map(|a| a * choose(degree, i))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let degree = (c.len() - 1) * (s.degree_u + s.degree_v);
    let mut net = vec![(Vec3::zero(), 0.); degree + 1];
    let (bu, bv) = (basis(u, s.degree_u), basis(v, s.degree_v));
    for (i, x) in bu.iter().enumerate() {
        for (j, y) in bv.iter().enumerate() {
            let p = &s.control_points[i * s.num_v + j];
            for ((pos, weight), b) in net.iter_mut().zip(product(x, y)) {
                let a = b * p.weight;
                *pos = *pos + p.pos * a;
                *weight += a;
            }
        }
    }
    Ok(NurbsCurve::new(
        degree,
        knots(degree),
        net.into_iter()
            .map(|(p, w)| ControlPoint::new(p * (1. / w), w))
            .collect(),
        false,
    )?)
}
// Product of two Bernstein polynomials, with degree elevation implicit.
fn product(a: &[f64], b: &[f64]) -> Vec<f64> {
    let (m, n) = (a.len() - 1, b.len() - 1);
    let mut h = vec![0.; m + n + 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            h[i + j] += x * y * choose(m, i) * choose(n, j) / choose(m + n, i + j)
        }
    }
    h
}
fn components(c: &[W]) -> [Vec<f64>; 3] {
    std::array::from_fn(|i| {
        c.iter()
            .map(|q| q.weight * if i == 2 { 1. } else { q.position[i] })
            .collect()
    })
}
fn lift(s: &NurbsSurface, c: &[W]) -> R<NurbsCurve> {
    if !bilinear(s) {
        return tensor_lift(s, c);
    }
    let [u, v, w] = components(c);
    let (ww, uw, vw, uv) = (
        product(&w, &w),
        product(&u, &w),
        product(&v, &w),
        product(&u, &v),
    );
    let p = |i: usize| s.control_points[i].pos;
    let a = p(0);
    let x = p(2) - a;
    let y = p(1) - a;
    let z = p(3) - a - x - y;
    let cp = (0..ww.len())
        .map(|i| {
            ControlPoint::new(
                a + (x * uw[i] + y * vw[i] + z * uv[i]) * (1. / ww[i]),
                ww[i],
            )
        })
        .collect();
    Ok(NurbsCurve::new(
        ww.len() - 1,
        knots(ww.len() - 1),
        cp,
        false,
    )?)
}

// Isolate transverse roots by Bernstein sign variations. A root at a
// subdivision boundary belongs to both halves and is emitted once.
fn roots(h: &[f64]) -> R<Vec<f64>> {
    fn rec(h: &[f64], a: f64, b: f64, out: &mut Vec<f64>) -> R<()> {
        let (mut pos, mut neg) = (false, false);
        for &x in h {
            pos |= x > 0.;
            neg |= x < 0.
        }
        if !pos && !neg {
            return Err(bad());
        }
        if h[0] == 0. {
            out.push(a)
        }
        if *h.last().unwrap() == 0. {
            out.push(b)
        }
        if !pos || !neg {
            return Ok(());
        }
        let m = (a + b) * 0.5;
        if b - a < 1e-14 {
            out.push(m);
            return Ok(());
        }
        let mut left = h.to_vec();
        let mut right = vec![*h.last().unwrap()];
        for i in 1..h.len() {
            for j in (i..h.len()).rev() {
                left[j] = (left[j] + left[j - 1]) * 0.5
            }
            right.push(*left.last().unwrap())
        }
        right.reverse();
        rec(&left, a, m, out)?;
        rec(&right, m, b, out)
    }
    let mut out = vec![];
    rec(h, 0., 1., &mut out)?;
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < EPS);
    Ok(out)
}
fn divide(c: &[W], cuts: &[f64]) -> Ring {
    let mut tail = c.to_vec();
    let mut prev = 0.;
    let mut pieces = vec![];
    for &t in cuts {
        if t <= EPS || t >= 1. - EPS {
            continue;
        }
        let (a, b) = split(&tail, (t - prev) / (1. - prev));
        pieces.push(a);
        tail = b;
        prev = t;
    }
    pieces.push(tail);
    pieces
}
#[derive(Clone, Copy)]
struct Section {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
}
impl Section {
    fn polynomial(self, span: &[W]) -> Vec<f64> {
        let [u, v, w] = components(span);
        let x: Vec<_> = (0..span.len())
            .map(|i| self.a * w[i] + self.b * u[i] + self.c * v[i])
            .collect();
        if self.d == 0. {
            return x;
        }
        product(&x, &w)
            .into_iter()
            .zip(product(&u, &v))
            .map(|(s, t)| s + self.d * t)
            .collect()
    }
    fn axis(self) -> usize {
        if self.c.abs() >= self.b.abs() {
            0
        } else {
            1
        }
    }
    fn path(self, p: P, q: P) -> R<Span> {
        if self.d == 0. {
            return Ok(line(p, q));
        }
        let axis = self.axis();
        let other = 1 - axis;
        let den = |x: P| (if axis == 0 { self.c } else { self.b }) + self.d * x[axis];
        let (a, b) = (den(p), den(q));
        if a * b <= 0. {
            return Err(bad());
        }
        let mut mid = [0.; 2];
        mid[axis] = (p[axis] * b + q[axis] * a) / (a + b);
        mid[other] = (p[other] * a + q[other] * b) / (a + b);
        Ok(vec![
            point(p),
            W {
                position: mid,
                weight: (a + b) / (2. * a),
            },
            W {
                position: q,
                weight: b / a,
            },
        ])
    }
    fn contacts(self, rings: &Region) -> R<(Region, Vec<Span>)> {
        let (result, points) = crossings(
            rings,
            self.axis(),
            |c| Ok(self.polynomial(c)),
            |p| self.a + self.b * p[0] + self.c * p[1] + self.d * p[0] * p[1],
        )?;
        let mut spans = vec![];
        for pair in points.chunks_exact(2) {
            spans.push(self.path(pair[0], pair[1])?)
        }
        Ok((result, spans))
    }
}
fn crossings(
    rings: &Region,
    axis: usize,
    coefficients: impl Fn(&Span) -> R<Vec<f64>>,
    value: impl Fn(P) -> f64,
) -> R<(Region, Vec<P>)> {
    let mut result = vec![];
    let mut points = vec![];
    for ring in rings {
        let mut pieces = vec![];
        let mut signs = vec![];
        for span in ring {
            let cuts = roots(&coefficients(span)?)?;
            for sub in divide(span, &cuts) {
                let mid = split(&sub, 0.5).0.last().unwrap().position;
                signs.push(value(mid) > 0.);
                pieces.push(sub)
            }
        }
        for i in 0..pieces.len() {
            if signs[i] != signs[(i + pieces.len() - 1) % pieces.len()] {
                points.push(pieces[i][0].position)
            }
        }
        result.push(pieces);
    }

    points.sort_by(|p, q| p[axis].total_cmp(&q[axis]));
    if points.len() % 2 != 0 {
        return Err(bad());
    }
    Ok((result, points))
}
// The section plane is a graph in one UV coordinate if its homogeneous
// control net has a strictly monotone derivative along the other.
struct PlaneCut<'a> {
    s: &'a NurbsSurface,
    o: Vec3,
    n: Vec3,
}
impl PlaneCut<'_> {
    fn signed(&self, p: P) -> f64 {
        (self.s.evaluate(p[0], p[1]) - self.o).dot(self.n)
    }
    fn coeffs(&self, c: &Span) -> R<Vec<f64>> {
        Ok(lift(self.s, c)?
            .control_points
            .iter()
            .map(|p| (p.pos - self.o).dot(self.n) * p.weight)
            .collect())
    }
    fn axis(&self) -> R<usize> {
        let s = self.s;
        let h: Vec<_> = s
            .control_points
            .iter()
            .map(|p| (p.pos - self.o).dot(self.n) * p.weight)
            .collect();
        let mut best = None;
        for (axis, stride) in [(0, 1), (1, s.num_v)] {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for i in stride..h.len() {
                if stride == 1 && i % s.num_v == 0 {
                    continue;
                }
                let d = h[i] - h[i - stride];
                lo = lo.min(d);
                hi = hi.max(d);
            }
            let score = lo.max(-hi);
            if score > 0. && best.is_none_or(|(prev, _)| score > prev) {
                best = Some((score, axis))
            }
        }
        best.map(|(_, a)| a).ok_or_else(bad)
    }
    fn section(&self, rings: &Region) -> R<(Region, Vec<Ring>)> {
        let axis = self.axis()?;
        let (cut, points) = crossings(rings, axis, |c| self.coeffs(c), |p| self.signed(p))?;
        let mut paths = vec![];
        for pair in points.chunks_exact(2) {
            let mut path = vec![];
            self.fit(axis, pair[0], pair[1], &mut path)?;
            paths.push(path)
        }
        Ok((cut, paths))
    }
    // Interpolate endpoint tangents. The Bernstein hull of the lifted
    // edge certifies the entire segment against the source plane.
    fn fit(&self, axis: usize, p: P, q: P, out: &mut Ring) -> R<()> {
        let k = 1 - axis;
        let h = (q[axis] - p[axis]) / 3.;
        if h <= EPS {
            return Err(bad());
        }
        let handle = |mut a: P, t: f64| {
            let (_, du, dv) = self.s.derivatives(a[0], a[1]);
            let g = [du.dot(self.n), dv.dot(self.n)];
            a[axis] += t;
            a[k] -= t * g[axis] / g[k];
            point(a)
        };
        let c = vec![point(p), handle(p, h), handle(q, -h), point(q)];
        if c.iter()
            .all(|a| a.position.iter().all(|v| (0. ..=1.).contains(v)))
            && lift(self.s, &c)?
                .control_points
                .iter()
                .all(|a| (a.pos - self.o).dot(self.n).abs() <= 1e-9)
        {
            out.push(c);
            return Ok(());
        }
        let mut mid = p;
        mid[axis] = (p[axis] + q[axis]) * 0.5;
        mid[k] = 0.;
        let left = self.signed(mid);
        mid[k] = 1.;
        if left * self.signed(mid) > 0. {
            return Err(bad());
        }
        let (mut a, mut b) = (0., 1.);
        while b - a > 1e-15 {
            mid[k] = (a + b) * 0.5;
            let v = self.signed(mid);
            if v == 0. {
                break;
            }
            if v * left > 0. {
                a = mid[k]
            } else {
                b = mid[k]
            }
        }
        self.fit(axis, p, mid, out)?;
        self.fit(axis, mid, q, out)
    }
}
pub(super) fn trace(rings: &Region, p: P, q: P) -> R<Vec<(P, P)>> {
    let d = sub(q, p);
    let len = dot(d, d);
    if len == 0. {
        return Ok(vec![]);
    }
    let section = Section {
        a: cross(p, d),
        b: -d[1],
        c: d[0],
        d: 0.,
    };
    let mut out = vec![];
    for piece in section.contacts(rings)?.1 {
        let t = |x: P| dot(sub(x, p), d) / len;
        let (mut a, mut b) = (piece[0].position, piece[1].position);
        if t(a) > t(b) {
            std::mem::swap(&mut a, &mut b)
        }
        if t(a) >= 1. - EPS || t(b) <= EPS {
            continue;
        }
        if t(a) < -EPS {
            a = p
        }
        if t(b) > 1. + EPS {
            b = q
        }
        out.push((a, b))
    }
    Ok(out)
}
fn inside(r: &Ring, p: P) -> R<bool> {
    let section = Section {
        a: -p[1],
        b: 0.,
        c: 1.,
        d: 0.,
    };
    Ok(section
        .contacts(&vec![r.clone()])?
        .1
        .iter()
        .any(|s| s[0].position[0] < p[0] && p[0] < s[1].position[0]))
}
pub(super) fn partition(rings: &Region, hits: &[(P, P)]) -> R<Vec<Region>> {
    let (p, q) = hits[0];
    let d = sub(q, p);
    let (cut, _) = Section {
        a: cross(p, d),
        b: -d[1],
        c: d[0],
        d: 0.,
    }
    .contacts(rings)?;
    connect(
        cut,
        &hits
            .iter()
            .map(|&(p, q)| vec![line(p, q)])
            .collect::<Vec<_>>(),
    )
}
fn connect(cut: Region, strokes: &[Ring]) -> R<Vec<Region>> {
    let ends: Vec<_> = strokes
        .iter()
        .flat_map(|r| [r[0][0].position, r.last().unwrap().last().unwrap().position])
        .collect();
    let mut paths = vec![None; ends.len()];
    let mut holes = vec![];
    for (index, r) in cut.into_iter().enumerate() {
        let nodes: Vec<_> = r
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                ends.iter()
                    .position(|&x| near(c[0].position, x))
                    .map(|k| (i, k))
            })
            .collect();
        if nodes.is_empty() {
            if index == 0 {
                return Err(bad());
            }
            holes.push(r);
            continue;
        }
        for j in 0..nodes.len() {
            let (a, k) = nodes[j];
            let (b, next) = nodes[(j + 1) % nodes.len()];
            let n = if b > a { b - a } else { r.len() + b - a };
            let mut path = r.iter().cycle().skip(a).take(n).cloned().collect::<Ring>();
            let stroke = &strokes[next / 2];
            if next % 2 == 0 {
                path.extend(stroke.iter().cloned())
            } else {
                path.extend(
                    stroke
                        .iter()
                        .rev()
                        .map(|c| c.iter().rev().copied().collect()),
                )
            }
            paths[k] = Some((path, next ^ 1));
        }
    }
    if paths.iter().any(Option::is_none) {
        return Err(bad());
    }
    let mut parts = vec![];
    for i in 0..paths.len() {
        if paths[i].is_none() {
            continue;
        }
        let mut path = vec![];
        let mut k = i;
        loop {
            let (piece, next) = paths[k].take().ok_or_else(bad)?;
            path.extend(piece);
            k = next;
            if k == i {
                break;
            }
        }
        for j in 0..path.len() {
            let end = path[(j + 1) % path.len()][0].position;
            path[j].last_mut().unwrap().position = end;
        }
        parts.push(vec![path])
    }
    if parts.len() < 2 {
        return Err(bad());
    }
    for h in holes {
        let mut owner = None;
        for (i, part) in parts.iter().enumerate() {
            if inside(&part[0], h[0][0].position)? {
                owner = Some(i);
                break;
            }
        }
        parts[owner.ok_or_else(bad)?].push(h)
    }
    Ok(parts)
}

// A monotone control polygon and separating lines between control hulls
// certify that replacing each span by its chord preserves loop topology.
// The chords never enter the saved B-rep.
fn certified(rings: &Region) -> R<()> {
    let mut proof = rings.clone();
    let mut work = 0;
    loop {
        let mut refine = std::collections::BTreeSet::new();
        let mut rows = vec![];
        for (i, r) in proof.iter().enumerate() {
            if r.is_empty() {
                return Err(bad());
            }
            for (j, c) in r.iter().enumerate() {
                let a = c[0].position;
                let b = c.last().unwrap().position;
                if !near(b, r[(j + 1) % r.len()][0].position) || near(a, b) {
                    return Err(bad());
                }
                let d = sub(b, a);
                if c.windows(2)
                    .any(|w| dot(sub(w[1].position, w[0].position), d) < 0.)
                {
                    refine.insert((i, j));
                }
                rows.push((i, j, c))
            }
        }
        for (idx, &(i, j, a)) in rows.iter().enumerate() {
            for &(u, v, b) in &rows[idx + 1..] {
                work += 1;
                if work > session::session_batch_types::MAX_BATCH_WORK {
                    return Err(bad());
                }
                let adjacent = i == u && (v == j + 1 || j == 0 && v + 1 == proof[i].len());
                let first = |p: &Span| p[0].position;
                let last = |p: &Span| p.last().unwrap().position;
                let da = sub(last(a), first(a));
                let db = sub(last(b), first(b));
                // At a corner, the unit tangent bisector separates the two
                // hulls independently of the lengths of the incident spans.
                let bisect = |x: &Span, y: &Span| {
                    let dx = sub(last(x), x[x.len() - 2].position);
                    let dy = sub(y[1].position, first(y));
                    std::array::from_fn(|k| dx[k] * dot(dy, dy).sqrt() + dy[k] * dot(dx, dx).sqrt())
                };
                let axes = [
                    bisect(a, b),
                    bisect(b, a),
                    da,
                    db,
                    [-da[1], da[0]],
                    [-db[1], db[0]],
                    [da[0] + db[0], da[1] + db[1]],
                ];
                let separate = |x: &Span, y: &Span, axis: P| {
                    let (lo, hi) = (
                        x.iter()
                            .map(|p| dot(p.position, axis))
                            .fold(f64::NEG_INFINITY, f64::max),
                        y.iter()
                            .map(|p| dot(p.position, axis))
                            .fold(f64::INFINITY, f64::min),
                    );
                    lo < hi
                        || adjacent
                            && near(last(x), first(y))
                            && x[..x.len() - 1]
                                .iter()
                                .all(|p| dot(sub(p.position, last(x)), axis) < 0.)
                            && y[1..]
                                .iter()
                                .all(|p| dot(sub(p.position, first(y)), axis) > 0.)
                };
                if !axes
                    .into_iter()
                    .any(|axis| separate(a, b, axis) || separate(b, a, axis))
                {
                    if a.len() == 2 && b.len() == 2 {
                        return Err(bad());
                    }
                    if a.len() > 2 {
                        refine.insert((i, j));
                    }
                    if b.len() > 2 {
                        refine.insert((u, v));
                    }
                }
            }
        }
        if refine.is_empty() {
            break;
        }
        for (i, j) in refine.into_iter().rev() {
            let (l, r) = split(&proof[i][j], 0.5);
            proof[i].splice(j..=j, [l, r]);
        }
    }
    let polygon = proof
        .iter()
        .map(|r| r.iter().map(|s| s[0].position).collect())
        .collect::<Vec<_>>();
    surface_trim::validate_region(&polygon)
}
pub(super) fn sheet(
    id: BodyId,
    placement: RigidPlacement,
    s: &NurbsSurface,
    rings: &Region,
    f: &Face,
) -> R<BrepBodyV2> {
    chart(s)?;
    certify_chart(s)?;
    if rings.is_empty()
        || rings
            .iter()
            .flatten()
            .flatten()
            .any(|p| p.position.iter().any(|x| !(0. ..=1.).contains(x)))
    {
        return Err(bad());
    }
    certified(rings)?;
    let mut b = primitives::Builder::new(id, placement)?;
    for (index, r) in rings.iter().enumerate() {
        let ids: Vec<_> = r
            .iter()
            .map(|c| b.vertex(s.evaluate(c[0].position[0], c[0].position[1])))
            .collect();
        let mut edges = vec![];
        for (i, c) in r.iter().enumerate() {
            let e = b.edge(
                ids[i],
                ids[(i + 1) % r.len()],
                Curve3D::NurbsCurve { curve: lift(s, c)? },
                UNIT,
            );
            let degree = c.len() - 1;
            edges.push((
                e,
                Orientation::Forward,
                PCurve2D::NurbsCurve {
                    degree,
                    knots: knots(degree),
                    control_points: c.clone(),
                    domain: UNIT,
                },
            ));
        }
        if index == 0 {
            b.face(f.surface.clone(), f.domain, f.orientation, edges)
        } else {
            b.sheet_hole(edges)
        }
    }
    let mut part = b.finish_sheet();
    part.faces[0].id = f.id.clone();
    part.shells[0].faces[0] = f.id.clone();
    Ok(part)
}
/// Straight and rational B-spline pcurves, or circular arcs, on a full
/// tensor patch. Internal trim knots become exact Bernstein boundaries.
pub fn spline_trimmed_sheet(source: &BrepBodyV2, rims: &[Vec<PCurve2D>], t: f64) -> R<BrepBodyV2> {
    validate::validate(source, t)?;
    let [f] = source.faces.as_slice() else {
        return Err(bad());
    };
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    if surface_trim::loops(source, f)? != [vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]] {
        return Err(bad());
    }
    let rings = rims.iter().map(expand_ring).collect::<R<_>>()?;
    let b = sheet(source.id.clone(), source.placement, s, &rings, f)?;
    validate::validate(&b, t)?;
    Ok(b)
}
pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.faces.as_slice(),[f] if matches!(f.surface,Surface3D::NurbsSurface{..})&&f.outer_loop.is_some())
        && matches!(b.shells.as_slice(),[sh] if sh.kind==ShellKind::Open)
        && !b.coedges.is_empty()
        && b.coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
        && b.edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
}
pub(super) fn verify(b: &BrepBodyV2) -> R<()> {
    let f = &b.faces[0];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    NurbsSurface::new(
        s.degree_u,
        s.degree_v,
        s.knots_u.clone(),
        s.knots_v.clone(),
        s.num_u,
        s.num_v,
        s.control_points.clone(),
    )?;
    if f.domain.u != UNIT
        || f.domain.v != UNIT
        || sheet(b.id.clone(), b.placement, s, &read(b, f)?, f)? != *b
    {
        return Err(bad());
    }
    Ok(())
}
pub(super) fn display(b: &BrepBodyV2, t: f64) -> R<Vec<Vec<P>>> {
    let f = &b.faces[0];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    let scale = s
        .control_points
        .iter()
        .map(|p| p.pos.distance(s.control_points[0].pos))
        .fold(0., f64::max);
    let mut out = vec![];
    for r in read(b, f)? {
        let mut ring = vec![];
        let mut stack = r;
        stack.reverse();
        while let Some(c) = stack.pop() {
            let a = c[0].position;
            let d = sub(c.last().unwrap().position, a);
            let err = c
                .iter()
                .map(|q| cross(sub(q.position, a), d).abs())
                .fold(0., f64::max);
            if err * scale * 4. > t * dot(d, d).sqrt() {
                let (l, r) = split(&c, 0.5);
                stack.push(r);
                stack.push(l)
            } else {
                ring.push(a)
            }
        }
        out.push(ring)
    }
    Ok(out)
}
fn projection(
    body: &BrepBodyV2,
    f: &Face,
    ends: [Vec3; 2],
    direction: Vec3,
) -> R<(Region, Vec<Ring>, Vec3, Vec3, f64)> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    chart(s)?;
    let o = body.placement.local_point(ends[0])?;
    let edge = body.placement.local_point(ends[1])? - o;
    let frame = body.placement.frame();
    let d = Vec3::new(
        direction.dot(frame.x_axis),
        direction.dot(frame.y_axis),
        direction.dot(frame.normal),
    );
    let n = edge.cross(d).normalize();
    let along = d.cross(n);
    let length = edge.dot(along);
    let rings = read(body, f)?;
    let (cut, paths) = if bilinear(s) {
        let cp = |i: usize| s.control_points[i].pos;
        let section = Section {
            a: (cp(0) - o).dot(n),
            b: (cp(2) - cp(0)).dot(n),
            c: (cp(1) - cp(0)).dot(n),
            d: (cp(3) - cp(2) - cp(1) + cp(0)).dot(n),
        };

        let (cut, spans) = section.contacts(&rings)?;
        (cut, spans.into_iter().map(|c| vec![c]).collect())
    } else {
        PlaneCut { s, o, n }.section(&rings)?
    };
    Ok((cut, paths, o, along, length))
}
pub(super) fn cut_projected(
    body: &BrepBodyV2,
    f: &Face,
    ends: [Vec3; 2],
    direction: Vec3,
) -> R<(f64, Vec<Region>)> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    let (cut, paths, o, along, length) = projection(body, f, ends, direction)?;
    let mut score = f64::INFINITY;
    let axis = (ends[1] - ends[0]).normalize();
    for path in &paths {
        for span in path {
            let c = lift(s, span)?;
            let a = body.placement.world_point(c.evaluate(0.5))? - ends[0];
            score = score.min(a.cross(axis).length());
            for limit in [0., length] {
                let h: Vec<_> = c
                    .control_points
                    .iter()
                    .map(|p| ((p.pos - o).dot(along) - limit) * p.weight)
                    .collect();
                let mut cuts = roots(&h)?;
                cuts.insert(0, 0.);
                cuts.push(1.);
                for r in cuts.windows(2) {
                    let x = (c.evaluate((r[0] + r[1]) * 0.5) - o).dot(along);
                    if x < -1e-9 || x > length + 1e-9 {
                        return Err(bad());
                    }
                }
            }
        }
    }
    Ok((score, connect(cut, &paths)?))
}
pub(super) fn project(
    body: &BrepBodyV2,
    f: &Face,
    ends: [Vec3; 2],
    direction: Vec3,
) -> R<Vec<NurbsCurve>> {
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    let (_, paths, o, along, length) = projection(body, f, ends, direction)?;
    let mut out = vec![];
    for path in paths.into_iter().flatten() {
        let curve = lift(s, &path)?;
        let mut cuts = vec![];
        for limit in [0., length] {
            let h: Vec<_> = curve
                .control_points
                .iter()
                .map(|p| ((p.pos - o).dot(along) - limit) * p.weight)
                .collect();
            cuts.extend(roots(&h)?);
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < EPS);
        for part in divide(&path, &cuts) {
            let mut c = lift(s, &part)?;
            let value = (c.evaluate(0.5) - o).dot(along);
            if value < 0. || value > length {
                continue;
            }
            if (c.evaluate(1.) - c.evaluate(0.)).dot(along) < 0. {
                c = c.reverse();
            }
            for p in &mut c.control_points {
                p.pos = body.placement.world_point(p.pos)?
            }
            out.push(c)
        }
    }
    Ok(out)
}

// On a bilinear patch, horizontal rulings are straight. Sweep between
// consecutive trim vertices so each connected span is a trapezoid.
// This avoids intersecting near-parallel ear diagonals with a second grid.
pub(super) fn strips(
    rings: &[Vec<P>],
    twist: f64,
    t: f64,
    steps: Option<[f64; 2]>,
    budget: usize,
) -> R<Vec<[P; 3]>> {
    let mut levels: Vec<_> = rings.iter().flatten().map(|p| p[1]).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() <= EPS);
    let mut triangles = vec![];
    let mut crossings = vec![];
    for level in levels.windows(2) {
        let (lo, hi) = (level[0], level[1]);
        crossings.clear();
        for ring in rings {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (a, b) = if a[1] < b[1] { (a, b) } else { (b, a) };
                if a[1] > lo + EPS || b[1] < hi - EPS || b[1] - a[1] <= EPS {
                    continue;
                }
                let at = |y: f64| {
                    if (y - a[1]).abs() <= EPS {
                        a[0]
                    } else if (y - b[1]).abs() <= EPS {
                        b[0]
                    } else {
                        a[0] + (b[0] - a[0]) * ((y - a[1]) / (b[1] - a[1]))
                    }
                };
                crossings.push([at(lo), at(hi)]);
            }
        }
        crossings.sort_by(|a, b| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
        if crossings.len() % 2 != 0 {
            return Err(bad());
        }
        for span in crossings.chunks_exact(2) {
            let (l, r) = (span[0], span[1]);
            // The interpolation error of D*u*v is bounded by
            // |D|*range(u)*range(v)/4 (covariance on triangle vertices).
            let slope = (l[1] - l[0]).abs().max((r[1] - r[0]).abs());
            let rows = (2. * twist * (hi - lo) * slope / t).sqrt().ceil().max(1.) as usize;
            let width = (r[1] - l[1]).max(r[0] - l[0]);
            let cols = (2. * twist * (hi - lo) * width / (t * rows as f64))
                .ceil()
                .max(1.) as usize;
            let (rows, cols) = if let Some([du, dv]) = steps {
                (
                    (2. * slope / du).max((hi - lo) / dv).ceil().max(1.) as usize,
                    (2. * width / du).ceil().max(1.) as usize,
                )
            } else {
                (rows, cols)
            };
            if rows > (budget - triangles.len()) / 2 / cols {
                return Err(bad());
            }
            let row = |i: usize| {
                let v = i as f64 / rows as f64;
                let x = l[0] * (1. - v) + l[1] * v;
                let z = r[0] * (1. - v) + r[1] * v;
                move |j: usize| {
                    [
                        x + (z - x) * (j as f64 / cols as f64),
                        lo * (1. - v) + hi * v,
                    ]
                }
            };
            for i in 0..rows {
                let (a, b) = (row(i), row(i + 1));
                for j in 0..cols {
                    if a(j) != a(j + 1) {
                        triangles.push([a(j), a(j + 1), b(j)])
                    }
                    if b(j) != b(j + 1) {
                        triangles.push([b(j), a(j + 1), b(j + 1)])
                    }
                }
            }
        }
    }
    Ok(triangles)
}
