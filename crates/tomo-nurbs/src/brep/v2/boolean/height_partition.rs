//! Exact Boolean partition of a polynomial height graph and an over-height
//! vertical rectangular prism on a common floor. A rectilinear arrangement
//! restricts the actual Bezier roof, retains every natural edge, and
//! reconstructs one oriented closed shell of top/bottom/vertical strips.
//! No polygonized roof, tessellation, healing, or sampled side selection.
use super::super::{primitives::Builder, *};
use super::ops::{finish_with_splits, BooleanOpV2, BooleanResultV2};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
use Orientation::{Forward, Reversed};
type R<T> = Result<T, BrepV2Error>;
const OP: &str = "heightfield_boolean";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const PATCH: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
#[cfg(test)]
const K: [f64; 6] = [0., 0., 0., 1., 1., 1.];
const MAX_CELLS: usize = 9;
// The existing bounded input height-graph certificate admits degrees 1–16.
const MAX_DEGREE: usize = 16;
fn err(r: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: r.into(),
    }
}
fn add(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let (l, q) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (s.is_finite() && q - (s - l) == 0.).then_some(s)
}
fn sub(a: f64, b: f64) -> Option<f64> {
    add(a, -b)
}
fn mul(a: f64, b: f64) -> Option<f64> {
    let p = a * b;
    if a == 0. || b == 0. || a.abs() == 1. || b.abs() == 1. {
        return p.is_finite().then_some(p);
    }
    (p.is_finite()
        && p.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -p) == 0.)
        .then_some(p)
}
fn div(a: f64, b: f64) -> Option<f64> {
    let q = a / b;
    (q.is_finite() && mul(q, b)? == a).then_some(q)
}
fn station(a: f64, b: f64, i: usize, degree: usize) -> Option<f64> {
    if i == 0 || a == b {
        Some(a)
    } else if i == degree {
        Some(b)
    } else {
        add(a, div(mul(sub(b, a)?, i as f64)?, degree as f64)?)
    }
}
fn clamped_unit(knots: &[f64], degree: usize) -> bool {
    let n = degree + 1;
    knots.len() == 2 * n
        && knots[..n].iter().all(|&v| v == 0.)
        && knots[n..].iter().all(|&v| v == 1.)
}
fn clamped_knots(degree: usize) -> Vec<f64> {
    [vec![0.; degree + 1], vec![1.; degree + 1]].concat()
}
fn bezier_net(s: &NurbsSurface) -> bool {
    (1..=MAX_DEGREE).contains(&s.degree_u)
        && (1..=MAX_DEGREE).contains(&s.degree_v)
        && s.num_u == s.degree_u + 1
        && s.num_v == s.degree_v + 1
        && s.control_points.len() == s.num_u * s.num_v
        && clamped_unit(&s.knots_u, s.degree_u)
        && clamped_unit(&s.knots_v, s.degree_v)
        && s.control_points.iter().all(|p| p.weight == 1.)
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn p3(x: [f64; 3]) -> Vec3 {
    Vec3::new(x[0], x[1], x[2])
}
fn shift(p: Vec3, q: Vec3) -> Option<Vec3> {
    Some(p3([add(p.x, q.x)?, add(p.y, q.y)?, add(p.z, q.z)?]))
}
fn lerp(a: Vec3, b: Vec3, t: f64) -> Option<Vec3> {
    let f = |x, y| add(x, mul(sub(y, x)?, t)?);
    Some(Vec3::new(f(a.x, b.x)?, f(a.y, b.y)?, f(a.z, b.z)?))
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}
impl Rect {
    fn corners(self) -> [[f64; 2]; 4] {
        [
            [self.x0, self.y0],
            [self.x1, self.y0],
            [self.x1, self.y1],
            [self.x0, self.y1],
        ]
    }
    fn valid(self, t: f64) -> bool {
        t.is_finite()
            && t > 0.
            && [self.x0, self.x1, self.y0, self.y1]
                .iter()
                .all(|x| x.is_finite() && x.abs() * 128. * f64::EPSILON < t)
            && sub(self.x1, self.x0).is_some_and(|d| d > t)
            && sub(self.y1, self.y0).is_some_and(|d| d > t)
    }
    fn covers(self, q: Self) -> bool {
        self.x0 <= q.x0 && self.x1 >= q.x1 && self.y0 <= q.y0 && self.y1 >= q.y1
    }
    fn overlap(self, q: Self) -> bool {
        self.x0.max(q.x0) < self.x1.min(q.x1) && self.y0.max(q.y0) < self.y1.min(q.y1)
    }
    fn cmp(self, q: Self) -> std::cmp::Ordering {
        [self.x0, self.y0, self.x1, self.y1]
            .into_iter()
            .zip([q.x0, q.y0, q.x1, q.y1])
            .find_map(|(a, b)| {
                let c = a.total_cmp(&b);
                (!c.is_eq()).then_some(c)
            })
            .unwrap_or(std::cmp::Ordering::Equal)
    }
}
#[derive(Clone, Debug, PartialEq)]
enum Top {
    Roof(NurbsSurface),
    Constant(f64),
}
#[derive(Clone, Debug, PartialEq)]
struct Cell {
    rect: Rect,
    top: Top,
}
#[derive(Clone, Debug, PartialEq)]
struct Trace(Vec<Vec3>);
impl Trace {
    fn line(a: Vec3, b: Vec3) -> Self {
        Self(vec![a, b])
    }
    fn bezier(points: Vec<Vec3>) -> Self {
        let trace = Self(points);
        let n = trace.degree();
        // Only collapse a boundary whose entire Bernstein control net is
        // literally the degree elevation of the same affine master.
        if n > 1 && trace.0.iter().enumerate().all(|(i, p)| {
            let a = xyz(trace.start());
            let b = xyz(trace.end());
            xyz(*p).into_iter().enumerate().all(|(k, x)| station(a[k], b[k], i, n) == Some(x))
        }) {
            Self::line(trace.start(), trace.end())
        } else {
            trace
        }
    }
    fn start(&self) -> Vec3 {
        self.0[0]
    }
    fn end(&self) -> Vec3 {
        self.0[self.degree()]
    }
    fn degree(&self) -> usize {
        self.0.len() - 1
    }
    fn reverse(&self) -> Self {
        Self(self.0.iter().rev().copied().collect())
    }
    fn controls_at_degree(&self, degree: usize) -> R<Vec<Vec3>> {
        if degree == self.degree() {
            return Ok(self.0.clone());
        }
        if self.degree() != 1 {
            return Err(err("neighbor trim degrees do not share the source basis"));
        }
        let (a, b) = (xyz(self.start()), xyz(self.end()));
        (0..=degree).map(|i| {
            let p = || Some(p3([
                station(a[0], b[0], i, degree)?,
                station(a[1], b[1], i, degree)?,
                station(a[2], b[2], i, degree)?,
            ]));
            p().ok_or_else(|| err("neighbor line elevation is not exactly representable"))
        }).collect()
    }
    fn curve(&self) -> R<Curve3D> {
        if self.0.len() == 2 {
            Ok(Curve3D::Line {
                start: self.start(),
                end: self.end(),
            })
        } else {
            Ok(Curve3D::NurbsCurve {
                curve: NurbsCurve::new(
                    self.degree(),
                    clamped_knots(self.degree()),
                    self.0.iter().map(|&p| ControlPoint::new(p, 1.)).collect(),
                    false,
                )?,
            })
        }
    }
}
fn roof_rect(s: &NurbsSurface, t: f64) -> R<Rect> {
    if !bezier_net(s)
        || s.control_points.iter().any(|c| {
            !xyz(c.pos).iter().all(|x| x.is_finite() && x.abs() * 128. * f64::EPSILON < t)
                || c.pos.z <= t
        })
    {
        return Err(err("requires a positive unit-weight clamped Bézier height graph"));
    }
    let p = s.control_points[0].pos;
    let q = s.control_points[s.num_u * s.num_v - 1].pos;
    let r = Rect { x0: p.x, x1: q.x, y0: p.y, y1: q.y };
    if !r.valid(t) {
        return Err(err("invalid rectangular roof support"));
    }
    for i in 0..s.num_u {
        for j in 0..s.num_v {
            let p = s.control_points[i * s.num_v + j].pos;
            if station(r.x0, r.x1, i, s.degree_u) != Some(p.x)
                || station(r.y0, r.y1, j, s.degree_v) != Some(p.y)
            {
                return Err(err("roof projection is not exactly affine cardinal rectangle"));
            }
        }
    }
    Ok(r)
}
impl Cell {
    fn top_edges(&self) -> [Trace; 4] {
        match &self.top {
            Top::Constant(h) => {
                let p = self.rect.corners().map(|q| Vec3::new(q[0], q[1], *h));
                std::array::from_fn(|i| Trace::line(p[i], p[(i + 1) % 4]))
            }
            Top::Roof(s) => {
                let p = |i: usize, j: usize| s.control_points[i * s.num_v + j].pos;
                [
                    (0..s.num_u).map(|i| p(i, 0)).collect(),
                    (0..s.num_v).map(|j| p(s.num_u - 1, j)).collect(),
                    (0..s.num_u).rev().map(|i| p(i, s.num_v - 1)).collect(),
                    (0..s.num_v).rev().map(|j| p(0, j)).collect(),
                ].map(Trace::bezier)
            }
        }
    }
    fn validate(&self, t: f64) -> R<()> {
        if !self.rect.valid(t) {
            return Err(err("collapsed or nonfinite cell"));
        }
        match &self.top {
            Top::Roof(s) if roof_rect(s, t)? == self.rect => Ok(()),
            Top::Constant(h) if h.is_finite() && *h > t && h.abs() * 128. * f64::EPSILON < t => {
                Ok(())
            }
            _ => Err(err("cell does not have certified positive height graph")),
        }
    }
}
fn restrict(s: &NurbsSurface, source: Rect, target: Rect) -> R<NurbsSurface> {
    let fraction = |a, b, c| div(sub(c, a)?, sub(b, a)?);
    let [a, b, c, d] = [
        fraction(source.x0, source.x1, target.x0),
        fraction(source.x0, source.x1, target.x1),
        fraction(source.y0, source.y1, target.y0),
        fraction(source.y0, source.y1, target.y1),
    ]
    .map(|x| {
        x.filter(|&x| (0. ..=1.).contains(&x))
            .ok_or_else(|| err("dyadic cell restriction parameter is not representable"))
    });
    let [a, b, c, d] = [a?, b?, c?, d?];
    // A Bézier restriction's pole i is the blossom with n-i copies
    // of lo and i copies of hi. No second split ratio, degree elevation,
    // resampling or interpolation enters the restricted support.
    let trim = |row: &[Vec3], lo, hi| -> Option<Vec<Vec3>> {
        let n = row.len() - 1;
        (0..=n).map(|i| {
            let mut work = row.to_vec();
            for k in 0..n {
                let t = if k < n - i { lo } else { hi };
                for j in 0..n-k {
                    work[j] = lerp(work[j], work[j+1], t)?;
                }
            }
            Some(work[0])
        }).collect()
    };
    let mut grid = vec![Vec3::zero(); s.num_u * s.num_v];
    for j in 0..s.num_v {
        let row = (0..s.num_u).map(|i| s.control_points[i * s.num_v + j].pos).collect::<Vec<_>>();
        let col = trim(&row, a, b)
            .ok_or_else(|| err("roof U restriction coefficients not exactly representable"))?;
        for (i, p) in col.into_iter().enumerate() {
            grid[i * s.num_v + j] = p;
        }
    }
    for row in grid.chunks_exact_mut(s.num_v) {
        let col = trim(row, c, d)
            .ok_or_else(|| err("roof V restriction coefficients not exactly representable"))?;
        row.copy_from_slice(&col);
    }
    Ok(NurbsSurface::new(
        s.degree_u,
        s.degree_v,
        s.knots_u.clone(),
        s.knots_v.clone(),
        s.num_u,
        s.num_v,
        grid.into_iter().map(|p| ControlPoint::new(p, 1.)).collect(),
    )?)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key([u64; 3]);
fn key(p: Vec3) -> Key {
    Key(xyz(p).map(|v| if v == 0. { 0 } else { v.to_bits() }))
}
fn xykey(p: Vec3) -> Key {
    key(Vec3::new(p.x, p.y, 0.))
}
type EdgeKey = Vec<Key>;
fn canonical(tr: &Trace) -> (EdgeKey, Trace, bool) {
    let a = tr.0.iter().map(|&p| key(p)).collect::<Vec<_>>();
    let rev = a.first() > a.last();
    if rev {
        (a.into_iter().rev().collect(), tr.reverse(), false)
    } else {
        (a, tr.clone(), true)
    }
}
struct Build {
    b: Builder,
    vertices: BTreeMap<Key, usize>,
    edges: BTreeMap<EdgeKey, usize>,
}
impl Build {
    fn new(id: BodyId, placement: RigidPlacement) -> R<Self> {
        Ok(Self {
            b: Builder::new(id, placement)?,
            vertices: BTreeMap::new(),
            edges: BTreeMap::new(),
        })
    }
    fn vertex(&mut self, p: Vec3) -> usize {
        *self
            .vertices
            .entry(key(p))
            .or_insert_with(|| self.b.vertex(p))
    }
    fn face(&mut self, s: Surface3D, d: SurfaceDomain, ring: Vec<(Trace, PCurve2D)>) -> R<()> {
        let mut uses = vec![];
        for (tr, pc) in ring {
            let (k, tr, forward) = canonical(&tr);
            let ei = if let Some(&e) = self.edges.get(&k) {
                e
            } else {
                let a = self.vertex(tr.start());
                let z = self.vertex(tr.end());
                let ei = self.b.edge(a, z, tr.curve()?, UNIT);
                self.edges.insert(k, ei);
                ei
            };
            uses.push((ei, if forward { Forward } else { Reversed }, pc));
        }
        self.b.face(s, d, Forward, uses);
        Ok(())
    }
}
fn uv(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: UNIT,
    }
}
fn planar_chart(tr: &Trace, frame: Plane) -> R<PCurve2D> {
    // All chart axes are signed unit coordinate permutations.
    let uv_of = |p: Vec3| -> Option<[f64; 2]> {
        let q = shift(p, -frame.origin)?;
        let r = [q.dot(frame.x_axis), q.dot(frame.y_axis)];
        (frame.point_at(r[0], r[1]) == p).then_some(r)
    };
    let q =
        tr.0.iter()
            .map(|&p| uv_of(p).ok_or_else(|| err("planar boundary does not project exactly")))
            .collect::<R<Vec<_>>>()?;
    Ok(if q.len() == 2 {
        uv(q[0], q[1])
    } else {
        PCurve2D::NurbsCurve {
            degree: tr.degree(),
            knots: clamped_knots(tr.degree()),
            control_points: q
                .into_iter()
                .map(|position| WeightedUv {
                    position,
                    weight: 1.,
                })
                .collect(),
            domain: UNIT,
        }
    })
}
fn planar_face(b: &mut Build, frame: Plane, tr: Vec<Trace>) -> R<()> {
    let pcs = tr
        .iter()
        .map(|q| planar_chart(q, frame))
        .collect::<R<Vec<_>>>()?;
    let mut points = vec![];
    for c in &pcs {
        match c {
            PCurve2D::Line { start, end, .. } => points.extend([*start, *end]),
            PCurve2D::NurbsCurve { control_points, .. } => {
                points.extend(control_points.iter().map(|p| p.position))
            }
            _ => return Err(err("unexpected planar chart kind")),
        }
    }
    let span = |j| ParameterRange {
        min: points.iter().map(|p| p[j]).fold(f64::INFINITY, f64::min),
        max: points
            .iter()
            .map(|p| p[j])
            .fold(f64::NEG_INFINITY, f64::max),
    };
    b.face(
        Surface3D::Plane { frame },
        SurfaceDomain {
            u: span(0),
            v: span(1),
        },
        tr.into_iter().zip(pcs).collect(),
    )
}
fn floor_trace(side: &Trace) -> Trace {
    let at = |p: Vec3| Vec3::new(p.x, p.y, 0.);
    Trace::line(at(side.start()), at(side.end()))
}
fn compare_height(a: &Trace, b: &Trace, t: f64) -> R<i8> {
    let degree = a.degree().max(b.degree());
    let a = a.controls_at_degree(degree)?;
    let b = b.controls_at_degree(degree)?;
    if a == b {
        return Ok(0);
    }
    let mut sign = 0;
    for (p, q) in a.into_iter().zip(b) {
        if p.x != q.x || p.y != q.y {
            return Err(err("neighbor cell edges disagree in XY"));
        }
        let d = sub(p.z, q.z).ok_or_else(|| err("height separation not exactly representable"))?;
        if d.abs() <= t {
            return Err(err(
                "neighbor surfaces touch/partially cross within vertical strip",
            ));
        }
        let s = if d > 0. { 1 } else { -1 };
        if sign != 0 && s != sign {
            return Err(err("neighbor roofs cross along the strip"));
        }
        sign = s;
    }
    Ok(sign)
}
fn vertical(a: Vec3, b: Vec3, levels: &BTreeMap<Key, Vec<f64>>) -> R<Vec<Trace>> {
    if a.x != b.x || a.y != b.y || a.z == b.z {
        return Err(err("invalid vertical strip segment"));
    }
    let lo = a.z.min(b.z);
    let hi = a.z.max(b.z);
    let mut z = levels
        .get(&xykey(a))
        .ok_or_else(|| err("missing column partition"))?
        .iter()
        .copied()
        .filter(|&z| z >= lo && z <= hi)
        .collect::<Vec<_>>();
    if z.first() != Some(&lo) || z.last() != Some(&hi) {
        return Err(err("column partition omits endpoints"));
    }
    if a.z > b.z {
        z.reverse();
    }
    Ok(z.windows(2)
        .map(|w| Trace::line(Vec3::new(a.x, a.y, w[0]), Vec3::new(a.x, a.y, w[1])))
        .collect())
}
fn wall(b: &mut Build, upper: &Trace, lower: &Trace, levels: &BTreeMap<Key, Vec<f64>>) -> R<()> {
    let p = upper.start();
    let q = upper.end();
    let x = if p.x == q.x {
        Vec3::unit_y() * (q.y - p.y).signum()
    } else if p.y == q.y {
        Vec3::unit_x() * (q.x - p.x).signum()
    } else {
        return Err(err("non-cardinal strip"));
    };
    let origin = if p.x == q.x {
        Vec3::new(p.x, 0., 0.)
    } else {
        Vec3::new(0., p.y, 0.)
    };
    let frame = Plane {
        origin,
        x_axis: x,
        y_axis: Vec3::unit_z(),
        normal: x.cross(Vec3::unit_z()),
    };
    let mut ring = vec![lower.clone()];
    ring.extend(vertical(lower.end(), upper.end(), levels)?);
    ring.push(upper.reverse());
    ring.extend(vertical(upper.start(), lower.start(), levels)?);
    planar_face(b, frame, ring)
}
fn generate(id: BodyId, pose: RigidPlacement, cells: &[Cell], t: f64) -> R<BrepBodyV2> {
    if cells.is_empty() || cells.len() > MAX_CELLS {
        return Err(err("empty or excessive cell partition"));
    }
    for c in cells {
        c.validate(t)?;
    }
    let mut xs = vec![];
    let mut ys = vec![];
    for c in cells {
        xs.extend([c.rect.x0, c.rect.x1]);
        ys.extend([c.rect.y0, c.rect.y1]);
    }
    let sort = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| *a == *b);
    };
    sort(&mut xs);
    sort(&mut ys);
    // Every cell must be an elementary rectangle of the common arrangement.
    // Thus adjacent sides either coincide completely, or meet at a corner.
    for c in cells {
        if !xs.windows(2).any(|w| w == [c.rect.x0, c.rect.x1])
            || !ys.windows(2).any(|w| w == [c.rect.y0, c.rect.y1])
        {
            return Err(err(
                "cell boundaries do not form an elementary conforming grid",
            ));
        }
    }
    for (i, c) in cells.iter().enumerate() {
        if cells[..i].iter().any(|q| q.rect.overlap(c.rect)) {
            return Err(err("overlapping occupied cells"));
        }
    }
    let edge_rows = cells.iter().map(Cell::top_edges).collect::<Vec<_>>();
    let mut levels: BTreeMap<Key, Vec<f64>> = BTreeMap::new();
    for row in &edge_rows {
        for e in row {
            let p = e.start();
            let z = levels.entry(xykey(p)).or_insert_with(|| vec![0.]);
            z.push(p.z);
        }
    }
    for z in levels.values_mut() {
        sort(z);
    }
    let mut b = Build::new(id, pose)?;
    for (cell, row) in cells.iter().zip(&edge_rows) {
        if let Top::Roof(s) = &cell.top {
            let corner = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
            b.face(
                Surface3D::NurbsSurface { surface: s.clone() },
                PATCH,
                (0..4)
                    .map(|i| (row[i].clone(), uv(corner[i], corner[(i + 1) % 4])))
                    .collect(),
            )?;
        } else if let Top::Constant(h) = cell.top {
            planar_face(
                &mut b,
                Plane {
                    origin: Vec3::new(0., 0., h),
                    ..Plane::xy()
                },
                row.to_vec(),
            )?;
        }
        let frame = Plane {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_y(),
            y_axis: Vec3::unit_x(),
            normal: -Vec3::unit_z(),
        };
        planar_face(
            &mut b,
            frame,
            row.iter().rev().map(|r| floor_trace(r).reverse()).collect(),
        )?;
    }
    // Find the neighboring occupied cell by full reversed planar side.
    // At different height levels the high material owns the one exterior
    // wall; when equal there is no internal wall (only shared top rim).
    for (i, row) in edge_rows.iter().enumerate() {
        for (j, upper) in row.iter().enumerate() {
            let floor = floor_trace(upper);
            let mut other = None;
            for (k, other_row) in edge_rows.iter().enumerate() {
                if k == i {
                    continue;
                }
                for r in other_row {
                    if floor_trace(r).reverse() == floor {
                        if other.replace(r.reverse()).is_some() {
                            return Err(err("three cells claim a shared side"));
                        }
                    }
                }
            }
            if let Some(lower) = other {
                if compare_height(upper, &lower, t)? > 0 {
                    wall(&mut b, upper, &lower, &levels)?;
                }
            } else {
                wall(&mut b, upper, &floor, &levels)?;
            }
            let _ = j;
        }
    }
    b.b.finish()
}
pub(crate) fn candidate(b: &BrepBodyV2) -> bool {
    if !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {
        return false;
    }
    let roofs = b.faces.iter().filter(|f| matches!(
        &f.surface, Surface3D::NurbsSurface { surface } if bezier_net(surface)
    )).count();
    let floors = b
        .faces
        .iter()
        .filter(|f| {
            matches!(f.surface,Surface3D::Plane{frame}
        if frame.origin==Vec3::zero()&&frame.x_axis==Vec3::unit_y()&&frame.y_axis==Vec3::unit_x()
        &&frame.normal == -Vec3::unit_z()&&f.orientation==Forward)
        })
        .count();
    let constants = b
        .faces
        .iter()
        .filter(|f| {
            matches!(f.surface,Surface3D::Plane{frame}
        if frame.normal==Vec3::unit_z()&&frame.origin.z>0.)
        })
        .count();
    roofs > 0 && floors == roofs + constants
}
/// Distinguish the original rectangular stock (XY floor with reverse
/// orientation) from the partition frame. This is a dispatch hint; the
/// closed-height-graph verifier still checks the whole volume and each use.
pub(in crate::brep::v2) fn canonical_stock_hint(b: &BrepBodyV2, t: f64) -> bool {
    one_roof(b).is_some_and(|s| roof_rect(s, t).is_ok())
        && b.faces.iter().any(|f| {
            f.orientation == Reversed
                && matches!(f.surface, Surface3D::Plane { frame } if frame == Plane::xy())
        })
}
pub(crate) struct Proof {
    cells: Vec<Cell>,
}
pub(crate) fn certificate(b: &BrepBodyV2, t: f64) -> R<Proof> {
    let mut cells = vec![];
    for f in &b.faces {
        match &f.surface {
            Surface3D::NurbsSurface { surface } => cells.push(Cell {
                rect: roof_rect(surface, t)?,
                top: Top::Roof(surface.clone()),
            }),
            Surface3D::Plane { frame } if frame.normal == Vec3::unit_z() && frame.origin.z > t => {
                if *frame
                    != (Plane {
                        origin: Vec3::new(0., 0., frame.origin.z),
                        ..Plane::xy()
                    })
                {
                    return Err(err("noncanonical planar top chart"));
                }
                cells.push(Cell {
                    rect: Rect {
                        x0: f.domain.u.min,
                        x1: f.domain.u.max,
                        y0: f.domain.v.min,
                        y1: f.domain.v.max,
                    },
                    top: Top::Constant(frame.origin.z),
                });
            }
            _ => {}
        }
    }
    cells.sort_by(|a, b| a.rect.cmp(b.rect));
    let expected = generate(b.id.clone(), b.placement, &cells, t)?;
    equivalent(&expected, b)?;
    // The public caller additionally validates all IDs, reciprocal twins,
    // vertex links, Euler topology and one connected shell. The elementary
    // rectangular XY partition is injective on each positive top graph;
    // strict ordered boundary height controls prove each vertical strip
    // exactly complements its neighboring material. Therefore these face
    // coefficients and links describe the full material union, without
    // hidden internal walls, gaps, intersections or sampled classifications.
    Ok(Proof { cells })
}
fn equivalent(e: &BrepBodyV2, b: &BrepBodyV2) -> R<()> {
    let bad = || {
        err("persisted topology or exact coefficients differ from the certified height partition")
    };
    if [
        e.faces.len(),
        e.loops.len(),
        e.coedges.len(),
        e.edges.len(),
        e.vertices.len(),
        e.shells.len(),
    ] != [
        b.faces.len(),
        b.loops.len(),
        b.coedges.len(),
        b.edges.len(),
        b.vertices.len(),
        b.shells.len(),
    ] || b.shells[0].kind != ShellKind::Outer
    {
        return Err(bad());
    }
    let mut vm = std::collections::BTreeMap::new();
    for v in &e.vertices {
        let found = b
            .vertices
            .iter()
            .filter(|x| x.position == v.position)
            .collect::<Vec<_>>();
        if found.len() != 1 {
            return Err(bad());
        }
        vm.insert(&v.id, &found[0].id);
    }
    let mut em = std::collections::BTreeMap::new();
    for edge in &e.edges {
        let found = b
            .edges
            .iter()
            .filter(|x| {
                &x.start == vm[&edge.start]
                    && &x.end == vm[&edge.end]
                    && x.curve == edge.curve
                    && x.domain == edge.domain
            })
            .collect::<Vec<_>>();
        if found.len() != 1 {
            return Err(bad());
        }
        em.insert(&edge.id, &found[0].id);
    }
    for f in &e.faces {
        let found = b
            .faces
            .iter()
            .filter(|x| {
                x.surface == f.surface
                    && x.domain == f.domain
                    && x.orientation == f.orientation
                    && x.inner_loops.is_empty()
            })
            .collect::<Vec<_>>();
        if found.len() != 1 {
            return Err(bad());
        }
        let el = e
            .loops
            .iter()
            .find(|l| Some(&l.id) == f.outer_loop.as_ref())
            .ok_or_else(bad)?;
        let bl = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == found[0].outer_loop.as_ref())
            .ok_or_else(bad)?;
        if el.coedges.len() != bl.coedges.len() {
            return Err(bad());
        }
        let ec = el
            .coedges
            .iter()
            .map(|id| e.coedges.iter().find(|c| &c.id == id).ok_or_else(bad))
            .collect::<R<Vec<_>>>()?;
        let bc = bl
            .coedges
            .iter()
            .map(|id| b.coedges.iter().find(|c| &c.id == id).ok_or_else(bad))
            .collect::<R<Vec<_>>>()?;
        if !(0..ec.len()).any(|k| {
            ec.iter().enumerate().all(|(j, c)| {
                let d = bc[(j + k) % bc.len()];
                &d.edge == em[&c.edge] && d.orientation == c.orientation && d.pcurve == c.pcurve
            })
        }) {
            return Err(bad());
        }
    }
    Ok(())
}
impl Proof {
    pub(in crate::brep::v2) fn moments(&self, b: &BrepBodyV2) -> R<measure::SolidMoments> {
        let mut vol = 0.;
        let mut m = Vec3::zero();
        for c in &self.cells {
            let r = c.rect;
            let dx = r.x1 - r.x0;
            let dy = r.y1 - r.y0;
            let a = dx * dy;
            match &c.top {
                Top::Constant(h) => {
                    let v = a * h;
                    vol += v;
                    m = m + Vec3::new((r.x0 + r.x1) * 0.5, (r.y0 + r.y1) * 0.5, h * 0.5) * v;
                }
                Top::Roof(s) => {
                    let mut z = 0.;
                    let mut zu = 0.;
                    let mut zv = 0.;
                    let mut z2 = 0.;
                    fn choose(n: usize, i: usize) -> u64 {
                        // n ≤ 32 under the source graph certificate.
                        (1..=i.min(n - i)).fold(1, |acc, k| acc * (n + 1 - k) as u64 / k as u64)
                    }
                    let pair = |n: usize| {
                        let c = (0..=n).map(|i| choose(n, i)).collect::<Vec<_>>();
                        let d = (0..=2*n).map(|i| choose(2*n, i)).collect::<Vec<_>>();
                        (0..=n).map(|i| (0..=n).map(|j| {
                            (c[i] * c[j]) as f64 / ((2*n+1) as f64 * d[i+j] as f64)
                        }).collect::<Vec<_>>()).collect::<Vec<_>>()
                    };
                    let uu = pair(s.degree_u);
                    let vv = pair(s.degree_v);
                    let n = (s.num_u * s.num_v) as f64;
                    let p = |i: usize, j: usize| s.control_points[i * s.num_v + j].pos.z;
                    for (i, ui) in uu.iter().enumerate() {
                        for (j, vj) in vv.iter().enumerate() {
                            let h = p(i, j);
                            z += h / n;
                            zu += h * (i + 1) as f64 / (n * (s.num_u + 1) as f64);
                            zv += h * (j + 1) as f64 / (n * (s.num_v + 1) as f64);
                            for (k, &u) in ui.iter().enumerate() {
                                for (l, &v) in vj.iter().enumerate() {
                                    // Bernstein product integral, not sampled
                                    // points or display triangles.
                                    z2 += h * p(k, l) * u * v;
                                }
                            }
                        }
                    }
                    vol += a * z;
                    m = m + Vec3::new(
                        a * (r.x0 * z + dx * zu),
                        a * (r.y0 * z + dy * zv),
                        a * z2 * 0.5,
                    );
                }
            }
        }
        if !vol.is_finite() || vol <= 0. || !xyz(m).iter().all(|x| x.is_finite()) {
            return Err(err("unrepresentable polynomial cell integrals"));
        }
        let shortest = self
            .cells
            .iter()
            .map(|c| (c.rect.x1 - c.rect.x0).min(c.rect.y1 - c.rect.y0))
            .fold(f64::INFINITY, f64::min);
        let centroid = measure::placed(
            b.placement.frame().origin,
            b.placement.world_vector(m * (1. / vol))?,
            (shortest * 1e-6).min(1e-6),
        )?;
        Ok(measure::SolidMoments {
            volume: vol,
            centroid,
        })
    }
}
/// Exact Green integral for a verified vertical strip. Every curve has
/// affine horizontal chart coordinate; its height mean is the
/// mean of its Bernstein coefficients. Outward-rounded intervals
/// bound the actual area, including curved upper/lower trim boundaries.
pub(in crate::brep::v2) fn wall_area(b: &BrepBodyV2, f: &Face) -> R<measure::Iv> {
    use measure::Iv;
    let Surface3D::Plane { frame } = f.surface else {
        return Err(err("strip area expects planar wall"));
    };
    if frame.normal.z != 0. || f.orientation != Forward {
        return Err(err("strip area expects outward vertical plane"));
    }
    let mut area = Iv::exact(0.);
    for id in &ring(b, f)?.coedges {
        let c = coedge(b, id)?;
        let (u0, u1, mean) = match &c.pcurve {
            PCurve2D::Line { start, end, domain } if *domain == UNIT => (
                start[0],
                end[0],
                Iv::exact(start[1]).plus(Iv::exact(end[1])).scale(0.5),
            ),
            PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points,
                domain,
            } if (2..=MAX_DEGREE).contains(degree)
                && clamped_unit(knots, *degree)
                && *domain == UNIT
                && control_points.len() == *degree + 1
                && control_points.iter().all(|p| p.weight == 1.) =>
            {
                let p = control_points[0].position;
                let z = control_points[*degree].position;
                let mut sum = Iv::exact(0.);
                for (i, cp) in control_points.iter().enumerate() {
                    if station(p[0], z[0], i, *degree) != Some(cp.position[0]) {
                        return Err(err("wall trim is not an affine horizontal graph"));
                    }
                    sum = sum.plus(Iv::exact(cp.position[1]));
                }
                (p[0], z[0], sum.deweight(Iv::exact(control_points.len() as f64))?)
            }
            _ => return Err(err("unsupported strip trim")),
        };
        area = area.minus(Iv::exact(u1).minus(Iv::exact(u0)).times(mean));
    }
    if !area.lo.is_finite() || !area.hi.is_finite() || area.lo <= 0. {
        return Err(err("strip area not positively certified"));
    }
    Ok(area)
}
fn one_roof(b: &BrepBodyV2) -> Option<&NurbsSurface> {
    if b.faces.len() != 6 || !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {
        return None;
    }
    let mut roof = b.faces.iter().filter_map(|f| match &f.surface {
        Surface3D::NurbsSurface { surface } => Some(surface),
        _ => None,
    });
    let s = roof.next()?;
    roof.next().is_none().then_some(s)
}
fn local_offset(stock: &BrepBodyV2, tool: &BrepBodyV2) -> R<Vec3> {
    // A shared authored placement is exactly one common local frame. No
    // floating inverse or world-axis constraint is needed for its identity.
    if stock.placement == tool.placement {
        return Ok(Vec3::zero());
    }
    let a = stock.placement.frame();
    let b = tool.placement.frame();
    let cardinal = |p: Vec3| {
        xyz(p).iter().filter(|&&x| x.abs() == 1.).count() == 1
            && xyz(p).iter().all(|x| *x == 0. || x.abs() == 1.)
    };
    if a.x_axis != b.x_axis
        || a.y_axis != b.y_axis
        || a.normal != b.normal
        || ![a.x_axis, a.y_axis, a.normal].into_iter().all(cardinal)
    {
        return Err(err(
            "requires common exact signed cardinal world orientation",
        ));
    }
    let d = shift(b.origin, -a.origin)
        .ok_or_else(|| err("tool relative translation cannot be represented exactly"))?;
    Ok(Vec3::new(d.dot(a.x_axis), d.dot(a.y_axis), d.dot(a.normal)))
}
fn box_dims(b: &BrepBodyV2, t: f64) -> R<Vec3> {
    if b.vertices.len() != 8
        || b.faces.len() != 6
        || b.edges.len() != 12
        || !b
            .faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
    {
        return Err(err("tool is not a certified rectangular prism"));
    }
    let p = b
        .vertices
        .iter()
        .map(|v| v.position)
        .fold(Vec3::zero(), |a, p| {
            Vec3::new(a.x.max(p.x), a.y.max(p.y), a.z.max(p.z))
        });
    if xyz(p).iter().any(|&x| x <= t || !x.is_finite()) {
        return Err(err("collapsed tool dimensions"));
    }
    let expected = super::super::primitives::create_box(b.id.clone(), b.placement, p.x, p.y, p.z)?;
    equivalent(&expected, b)?;
    Ok(p)
}
fn ring<'a>(b: &'a BrepBodyV2, f: &Face) -> R<&'a Loop> {
    b.loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .ok_or_else(|| err("missing face ring owner"))
}
fn coedge<'a>(b: &'a BrepBodyV2, id: &CoedgeId) -> R<&'a Coedge> {
    b.coedges
        .iter()
        .find(|c| &c.id == id)
        .ok_or_else(|| err("missing coedge"))
}
fn edge<'a>(b: &'a BrepBodyV2, id: &EdgeId) -> R<&'a Edge> {
    b.edges
        .iter()
        .find(|e| &e.id == id)
        .ok_or_else(|| err("missing edge"))
}
fn trace(e: &Edge) -> R<Trace> {
    Ok(match &e.curve {
        Curve3D::Line { start, end } => Trace::line(*start, *end),
        Curve3D::NurbsCurve { curve }
            if (2..=MAX_DEGREE).contains(&curve.degree)
                && curve.control_points.len() == curve.degree + 1
                && clamped_unit(&curve.knots, curve.degree) =>
        {
            Trace(curve.control_points.iter().map(|c| c.pos).collect())
        }
        _ => return Err(err("unexpected lineage edge geometry")),
    })
}
fn face_points(b: &BrepBodyV2, f: &Face) -> R<Vec<Vec3>> {
    let mut points = vec![];
    for c in &ring(b, f)?.coedges {
        points.extend(trace(edge(b, &coedge(b, c)?.edge)?)?.0);
    }
    Ok(points)
}
fn parent_plane(b: &BrepBodyV2, f: &Face, offset: Vec3, points: &[Vec3]) -> R<bool> {
    let Surface3D::Plane { frame } = f.surface else {
        return Ok(false);
    };
    let mut uv = vec![];
    for id in &ring(b, f)?.coedges {
        let PCurve2D::Line { start, .. } = coedge(b, id)?.pcurve else {
            return Ok(false);
        };
        uv.push(start);
    }
    let cross = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        sub(
            mul(sub(q[0], p[0])?, sub(r[1], p[1])?)?,
            mul(sub(q[1], p[1])?, sub(r[0], p[0])?)?,
        )
    };
    for &p in points {
        let Some(q) = shift(p, -offset).and_then(|p| shift(p, -frame.origin)) else {
            return Ok(false);
        };
        if q.dot(frame.normal) != 0. {
            return Ok(false);
        }
        let r = [q.dot(frame.x_axis), q.dot(frame.y_axis)];
        for (&a, &b) in uv.iter().zip(uv.iter().cycle().skip(1)) {
            let Some(v) = cross(a, b, r) else {
                return Ok(false);
            };
            if (f.orientation == Forward && v < 0.) || (f.orientation == Reversed && v > 0.) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
fn line_contains(a: Vec3, b: Vec3, p: Vec3) -> bool {
    let Some(d) = shift(b, -a) else {
        return false;
    };
    let arr = xyz(d);
    let Some(i) = arr.iter().position(|&x| x != 0.) else {
        return false;
    };
    let Some(k) = sub(xyz(p)[i], xyz(a)[i]).and_then(|x| div(x, arr[i])) else {
        return false;
    };
    (0. ..=1.).contains(&k) && lerp(a, b, k) == Some(p)
}
fn reference(b: &BrepBodyV2, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity,
    }
}
fn lineage(
    stock: &BrepBodyV2,
    tool: &BrepBodyV2,
    offset: Vec3,
    out: &BrepBodyV2,
    op: BooleanOpV2,
    t: f64,
) -> R<BooleanResultV2> {
    use TopologyId as T;
    let sources = [(stock, Vec3::zero()), (tool, offset)];
    let mut groups: BTreeMap<(BodyId, TopologyId), Vec<TopologyRef>> = BTreeMap::new();
    let mut face_parent: BTreeMap<FaceId, (usize, FaceId)> = BTreeMap::new();
    let mut edge_parent: BTreeMap<EdgeId, (usize, EdgeId)> = BTreeMap::new();
    let mut link = |from: TopologyRef, to: TopologyRef| {
        groups.entry((from.body, from.entity)).or_default().push(to);
    };
    for f in &out.faces {
        let parent = if matches!(f.surface, Surface3D::NurbsSurface { .. }) {
            stock
                .faces
                .iter()
                .find(|p| matches!(p.surface, Surface3D::NurbsSurface { .. }))
                .map(|p| (0, p))
        } else {
            let pts = face_points(out, f)?;
            let mut parent = None;
            for (i, (body, off)) in sources.iter().enumerate() {
                for p in &body.faces {
                    if parent_plane(body, p, *off, &pts)? {
                        parent = Some((i, p));
                        break;
                    }
                }
                if parent.is_some() {
                    break;
                }
            }
            parent
        };
        let Some((i, p)) = parent else {
            return Err(err(
                "result face lacks independently certified source support ownership",
            ));
        };
        let src = sources[i].0;
        face_parent.insert(f.id.clone(), (i, p.id.clone()));
        link(
            reference(src, T::Face(p.id.clone())),
            reference(out, T::Face(f.id.clone())),
        );
        link(
            reference(src, T::Loop(ring(src, p)?.id.clone())),
            reference(out, T::Loop(ring(out, f)?.id.clone())),
        );
    }
    for e in &out.edges {
        let tr = trace(e)?;
        'source: for (i, (body, off)) in sources.iter().enumerate() {
            for parent in &body.edges {
                let Curve3D::Line { start, end } = parent.curve else {
                    continue;
                };
                let [Some(a), Some(z)] = [shift(start, *off), shift(end, *off)] else {
                    continue;
                };
                if tr.0.iter().all(|&p| line_contains(a, z, p)) {
                    edge_parent.insert(e.id.clone(), (i, parent.id.clone()));
                    link(
                        reference(body, T::Edge(parent.id.clone())),
                        reference(out, T::Edge(e.id.clone())),
                    );
                    break 'source;
                }
            }
        }
    }
    for v in &out.vertices {
        'source: for (body, off) in &sources {
            for parent in &body.vertices {
                if shift(parent.position, *off) == Some(v.position) {
                    link(
                        reference(body, T::Vertex(parent.id.clone())),
                        reference(out, T::Vertex(v.id.clone())),
                    );
                    break 'source;
                }
            }
        }
    }
    for f in &out.faces {
        let (i, parent_face) = face_parent.get(&f.id)
            .ok_or_else(|| err("missing result face lineage"))?;
        let b = sources[*i].0;
        let pf = b
            .faces
            .iter()
            .find(|p| &p.id == parent_face)
            .ok_or_else(|| err("missing source face"))?;
        let pr = ring(b, pf)?;
        for cid in &ring(out, f)?.coedges {
            let c = coedge(out, cid)?;
            let Some((owner, pe)) = edge_parent.get(&c.edge) else {
                continue;
            };
            if owner != i {
                continue;
            }
            for id in &pr.coedges {
                let pc = coedge(b, id)?;
                if &pc.edge == pe {
                    link(
                        reference(b, T::Coedge(pc.id.clone())),
                        reference(out, T::Coedge(c.id.clone())),
                    );
                    break;
                }
            }
        }
    }
    let mut merged = vec![];
    if op == BooleanOpV2::Difference {
        link(
            reference(stock, T::Body(stock.id.clone())),
            reference(out, T::Body(out.id.clone())),
        );
        link(
            reference(stock, T::Shell(stock.shells[0].id.clone())),
            reference(out, T::Shell(out.shells[0].id.clone())),
        );
    } else {
        merged.push(MergedTopology {
            from: vec![
                reference(stock, T::Body(stock.id.clone())),
                reference(tool, T::Body(tool.id.clone())),
            ],
            into: reference(out, T::Body(out.id.clone())),
        });
        merged.push(MergedTopology {
            from: vec![
                reference(stock, T::Shell(stock.shells[0].id.clone())),
                reference(tool, T::Shell(tool.shells[0].id.clone())),
            ],
            into: reference(out, T::Shell(out.shells[0].id.clone())),
        });
    }
    let mut preserved = vec![];
    let mut split = vec![];
    for ((body, entity), into) in groups {
        let from = TopologyRef { body, entity };
        if into.len() == 1 {
            preserved.push(PreservedTopology {
                from,
                to: into[0].clone(),
            });
        } else {
            split.push(SplitTopology { from, into });
        }
    }
    // Finish requires all original and result handles be accounted exactly
    // once. Shared coincident fragments choose the first true source owner;
    // consumed duplicate source material is listed as deleted, not fabricated
    // as a many-to-many lineage the public wire format cannot express.
    finish_with_splits(stock, tool, vec![out.clone()], preserved, split, merged, t)
}
// A new partition never recycles another source's nested IDs under
// the surviving body. Lineage explicitly links the old and new handles.
fn prefix_result(out: &mut BrepBodyV2, left: &BrepBodyV2, right: &BrepBodyV2) {
    let mut prefix = format!("height-partition:{}:{}:", left.id.0.len(), right.id.0.len());
    let used = |b: &BrepBodyV2, p: &str| {
        b.shells.iter().any(|x| x.id.0.starts_with(p))
            || b.faces.iter().any(|x| x.id.0.starts_with(p))
            || b.loops.iter().any(|x| x.id.0.starts_with(p))
            || b.coedges.iter().any(|x| x.id.0.starts_with(p))
            || b.edges.iter().any(|x| x.id.0.starts_with(p))
            || b.vertices.iter().any(|x| x.id.0.starts_with(p))
    };
    while used(left, &prefix) || used(right, &prefix) {
        prefix.push(':');
    }
    let name = |s: &mut String| s.insert_str(0, &prefix);
    for row in &mut out.shells {
        name(&mut row.id.0);
        for f in &mut row.faces {
            name(&mut f.0);
        }
    }
    for row in &mut out.faces {
        name(&mut row.id.0);
        if let Some(l) = &mut row.outer_loop {
            name(&mut l.0);
        }
        for l in &mut row.inner_loops {
            name(&mut l.0);
        }
    }
    for row in &mut out.loops {
        name(&mut row.id.0);
        for c in &mut row.coedges {
            name(&mut c.0);
        }
    }
    for row in &mut out.coedges {
        name(&mut row.id.0);
        name(&mut row.edge.0);
        if let Some(c) = &mut row.twin {
            name(&mut c.0);
        }
    }
    for row in &mut out.edges {
        name(&mut row.id.0);
        name(&mut row.start.0);
        name(&mut row.end.0);
    }
    for row in &mut out.vertices {
        name(&mut row.id.0);
    }
}
pub(in crate::brep::v2) fn try_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    op: BooleanOpV2,
    t: f64,
) -> Option<R<BooleanResultV2>> {
    let (stock, tool, roof) = match (one_roof(left), one_roof(right)) {
        (Some(s), None)
            if right
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. })) =>
        {
            (left, right, s)
        }
        (None, Some(s))
            if left
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
                && op != BooleanOpV2::Difference =>
        {
            (right, left, s)
        }
        _ => return None,
    };
    Some((|| {
        super::super::validate::validate(stock, t)?;
        super::super::validate::validate(tool, t)?;
        let r = roof_rect(roof, t)?;
        if r.x0 != 0. || r.y0 != 0. {
            return Err(err(
                "source heightfield must be canonical local z=0 rectangle",
            ));
        }
        let expected = super::super::sweep_extrude::create_heightfield_solid(
            stock.id.clone(),
            stock.placement.frame(),
            r.x1,
            r.y1,
            roof,
            t,
        )?;
        super::mixed_trim::same_heightfield_parent(stock, &expected)?;
        let d = local_offset(stock, tool)?;
        let dim = box_dims(tool, t)?;
        if d.z != 0.
            || dim.z
                <= roof
                    .control_points
                    .iter()
                    .map(|p| p.pos.z)
                    .fold(0., f64::max)
                    + t
        {
            return Err(err(
                "requires common floor and prism top strictly above the complete roof control hull",
            ));
        }
        let q = Rect {
            x0: d.x,
            x1: add(d.x, dim.x).ok_or_else(|| err("inexact tool footprint"))?,
            y0: d.y,
            y1: add(d.y, dim.y).ok_or_else(|| err("inexact tool footprint"))?,
        };
        if !r.overlap(q) || q.covers(r) {
            return Err(err("requires a true partial footprint crossing"));
        }
        let mut xs = vec![r.x0, r.x1, q.x0, q.x1];
        let mut ys = vec![r.y0, r.y1, q.y0, q.y1];
        let sort = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| *a == *b);
        };
        sort(&mut xs);
        sort(&mut ys);
        let mut cells = vec![];
        for x in xs.windows(2) {
            for y in ys.windows(2) {
                let rect = Rect {
                    x0: x[0],
                    x1: x[1],
                    y0: y[0],
                    y1: y[1],
                };
                let (a, b) = (r.covers(rect), q.covers(rect));
                let top = match op {
                    BooleanOpV2::Union if b => Some(Top::Constant(dim.z)),
                    BooleanOpV2::Union if a => Some(Top::Roof(restrict(roof, r, rect)?)),
                    BooleanOpV2::Difference if a && !b => Some(Top::Roof(restrict(roof, r, rect)?)),
                    BooleanOpV2::Intersection if a && b => {
                        Some(Top::Roof(restrict(roof, r, rect)?))
                    }
                    _ => None,
                };
                if let Some(top) = top {
                    cells.push(Cell { rect, top });
                }
            }
        }
        cells.sort_by(|a, b| a.rect.cmp(b.rect));
        let mut out = generate(left.id.clone(), stock.placement, &cells, t)?;
        prefix_result(&mut out, left, right);
        if !candidate(&out) {
            return Err(err(
                "result outside certified multi-cell/curved-eave partition profile",
            ));
        }
        super::super::validate::validate(&out, t)?;
        lineage(stock, tool, d, &out, op, t)
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{boolean::ops::boolean_op, measure::volume_centroid};
    fn fixture() -> (BrepBodyV2, BrepBodyV2) {
        let cp = (0..3)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    ControlPoint::new(
                        Vec3::new(
                            i as f64 * 4.,
                            j as f64 * 2.,
                            if i == 1 && j == 1 { 6. } else { 2. },
                        ),
                        1.,
                    )
                })
            })
            .collect();
        let s = NurbsSurface::new(2, 2, K.to_vec(), K.to_vec(), 3, 3, cp).unwrap();
        let a = super::super::super::sweep_extrude::create_heightfield_solid(
            BodyId("roof".into()),
            Plane::xy(),
            8.,
            4.,
            &s,
            1e-9,
        )
        .unwrap();
        let b = super::super::super::primitives::create_box(
            BodyId("cutter".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(2., 1., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            4.,
            2.,
            8.,
        )
        .unwrap();
        (a, b)
    }
    #[test]
    fn crossing_height_partition_all_three_boolean_volumes_and_lineage() {
        let (a, b) = fixture();
        for (op, want) in [
            (BooleanOpV2::Intersection, 409. / 18.),
            (BooleanOpV2::Difference, 55.5),
            (BooleanOpV2::Union, 119.5),
        ] {
            let q = boolean_op(&a, &b, op, 1e-9).unwrap_or_else(|e| panic!("{op:?}: {e}"));
            assert_eq!(q.bodies.len(), 1);
            let out = &q.bodies[0];
            assert_eq!(out.id, a.id);
            assert!(candidate(out));
            assert_eq!(out.shells[0].kind, ShellKind::Outer);
            assert!(out.coedges.iter().all(|c| c.twin.is_some()));
            let m = volume_centroid(out, 1e-9).unwrap();
            assert!((m.volume - want).abs() < 1e-10, "{op:?}: {m:?}");
            assert!((m.centroid.x - 4.).abs() < 1e-10 && (m.centroid.y - 2.).abs() < 1e-10);
            assert!(
                q.evolution.preserved.iter().any(|p| p.from.body == a.id)
                    || q.evolution.split.iter().any(|p| p.from.body == a.id)
            );
            assert!(
                q.evolution.preserved.iter().any(|p| p.from.body == b.id)
                    || q.evolution.split.iter().any(|p| p.from.body == b.id)
            );
            let mut bad = out.clone();
            let f = bad
                .faces
                .iter_mut()
                .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
                .unwrap();
            let Surface3D::NurbsSurface { surface } = &mut f.surface else {
                panic!()
            };
            surface.control_points[4].pos.x += 0.125;
            assert!(super::super::super::validate::validate(&bad, 1e-9).is_err());
        }
    }
    #[test]
    fn crossing_height_partition_reversed_union_intersection_and_typed_refusals() {
        let (a, b) = fixture();
        for op in [BooleanOpV2::Union, BooleanOpV2::Intersection] {
            let p = boolean_op(&a, &b, op, 1e-9).unwrap();
            let q = boolean_op(&b, &a, op, 1e-9).unwrap();
            let v = volume_centroid(&p.bodies[0], 1e-9).unwrap();
            let w = volume_centroid(&q.bodies[0], 1e-9).unwrap();
            assert_eq!(v, w);
            assert_eq!(q.bodies[0].id, b.id);
        }
        assert!(boolean_op(&b, &a, BooleanOpV2::Difference, 1e-9).is_err());
        let mut shifted = b.clone();
        shifted.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(2., 1., -1.),
            ..Plane::xy()
        })
        .unwrap();
        assert!(boolean_op(&a, &shifted, BooleanOpV2::Intersection, 1e-9).is_err());
    }
    #[test]
    fn crossing_height_partition_placed_session_undo_redo_and_partial_overlap() {
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2},
            session::KernelSessionV2,
        };
        let (a, b) = fixture();
        for (left, right, op, want) in [
            (a.clone(), b.clone(), BooleanOpV2::Difference, 55.5),
            (b.clone(), a.clone(), BooleanOpV2::Union, 119.5),
            (b.clone(), a.clone(), BooleanOpV2::Intersection, 409. / 18.),
        ] {
            let mut s = KernelSessionV2::new("placed-heightfield-boolean").unwrap();
            s.import_bodies_atomic_at(0, vec![left.clone(), right.clone()])
                .unwrap();
            s.execute(KernelCommandV2::Boolean {
                left: left.id.clone(),
                right: right.id.clone(),
                operation: op,
            })
            .unwrap();
            let id = EntityIdV2::from(&left.id);
            let other = EntityIdV2::from(&right.id);
            let result = s.body(&id).unwrap().clone();
            assert!(s.body(&other).is_err());
            assert!((volume_centroid(&result, 1e-9).unwrap().volume - want).abs() < 1e-10);
            let archive = s.export_checkpoint_json().unwrap();
            let mut cold =
                KernelSessionV2::import_checkpoint_json("cold-heightfield-boolean", &archive)
                    .unwrap();
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &left);
            assert_eq!(cold.body(&other).unwrap(), &right);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &result);
        }
        // Tool crosses one outer footprint side. It genuinely occupies
        // material outside the stock and simultaneously crosses its roof.
        let cutter = super::super::super::primitives::create_box(
            BodyId("crossing".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(4., 1., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            8.,
            2.,
            8.,
        )
        .unwrap();
        let vi = 188. / 9.;
        let va = 704. / 9.;
        let vb = 128.;
        for (op, want) in [
            (BooleanOpV2::Intersection, vi),
            (BooleanOpV2::Difference, va - vi),
            (BooleanOpV2::Union, va + vb - vi),
        ] {
            let out =
                boolean_op(&a, &cutter, op, 1e-9).unwrap_or_else(|e| panic!("partial {op:?}: {e}"));
            let got = volume_centroid(&out.bodies[0], 1e-9).unwrap().volume;
            assert!(
                (got - want).abs() < 1e-10,
                "partial {op:?}: {got} != {want}"
            );
            assert!(out.bodies[0].coedges.iter().all(|c| c.twin.is_some()));
        }
    }
    #[test]
    fn crossing_height_partition_certified_area_and_world_bounds() {
        let (a, b) = fixture();
        let res = boolean_op(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap();
        let body = &res.bodies[0];
        let q = measure::spline_bounds(body, 1e-9, 1e-5).unwrap();
        for (i, (lo, hi)) in [(2., 6.), (1., 3.), (0., 3.)].into_iter().enumerate() {
            assert!(
                q.min_lo[i] <= lo && q.min_hi[i] >= lo && q.max_lo[i] <= hi && q.max_hi[i] >= hi
            );
        }
        let a = measure::spline_area_bounds(body, 1e-9, 0.05).unwrap();
        assert!(a.lower > 40. && a.upper - a.lower <= 0.05);
    }
    #[test]
    fn crossing_height_partition_refuses_unrepresentable_local_extents() {
        let extreme = Cell {
            rect: Rect {
                x0: -f64::MAX,
                x1: f64::MAX,
                y0: 0.,
                y1: 1.,
            },
            top: Top::Constant(2.),
        };
        assert!(extreme.validate(1e-9).is_err());
        let huge_height = Cell {
            rect: Rect {
                x0: 0.,
                x1: 1.,
                y0: 0.,
                y1: 1.,
            },
            top: Top::Constant(1e20),
        };
        assert!(huge_height.validate(1e-9).is_err());
        let (a, b) = fixture();
        let res = boolean_op(&a, &b, BooleanOpV2::Union, 1e-9).unwrap();
        let mut body = res.bodies[0].clone();
        let top = body
            .faces
            .iter_mut()
            .find(|f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal==Vec3::unit_z()))
            .unwrap();
        top.domain.u = ParameterRange {
            min: -f64::MAX,
            max: f64::MAX,
        };
        assert!(super::super::super::validate::validate(&body, 1e-9).is_err());
    }
}

#[cfg(test)]
#[path = "height_partition_authoring_tests.rs"]
mod authoring_tests;
