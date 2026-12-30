//! Derived display of the certified height-partition solid. Each actual
//! master edge drives both incident fills and the pick strips. The native
//! face, curve and incidence records are not modified.
use super::*;
use std::collections::BTreeMap;

type R<T> = Result<T, BrepV2Error>;
type Span = (usize, u64, u64);

fn value(p: Vec3, axis: usize) -> f64 {
    [p.x, p.y, p.z][axis]
}
fn span(axis: usize, a: f64, b: f64) -> Span {
    let bits = |x: f64| if x == 0. { 0 } else { x.to_bits() };
    (axis, bits(a.min(b)), bits(a.max(b)))
}
fn pair_axis(a: Vec3, b: Vec3) -> Option<usize> {
    if a.x != b.x {
        Some(0)
    } else if a.y != b.y {
        Some(1)
    } else {
        None
    }
}
fn at(a: f64, b: f64, j: usize, n: usize) -> f64 {
    if j == n {
        b
    } else {
        a + (b - a) * (j as f64 / n as f64)
    }
}
fn point(p: Vec3, tol: f64, next: &mut usize) -> R<PolarSample> {
    let key = *next;
    *next += 1;
    Ok(PolarSample {
        key,
        xyz: packed(p, tol)?,
    })
}
fn emit(out: &mut PolarDisplay, f: &Face, tri: [u32; 3], reverse: bool) -> R<()> {
    if out.faces.len() == MAX_TRIANGLES {
        return Err(deg("height partition exceeds triangle budget"));
    }
    out.triangle(tri, f, reverse)
}

enum Chart {
    Roof(crate::NurbsSurface, Vec3),
    Flat(f64, Vec3),
}

struct Grid {
    limits: [[f64; 2]; 2],
    chart: Chart,
}

struct Display<'a> {
    body: &'a BrepBodyV2,
    indices: BTreeMap<EdgeId, usize>,
    ends: Vec<[(Vec3, PolarSample); 2]>,
    wires: Vec<Vec<PolarSample>>,
    out: PolarDisplay,
    next: usize,
    tol: f64,
}

impl<'a> Display<'a> {
    fn new(body: &'a BrepBodyV2, tol: f64) -> R<Self> {
        let mut next = 0;
        let verts = body
            .vertices
            .iter()
            .map(|v| Ok((&v.id, (v.position, point(v.position, tol, &mut next)?))))
            .collect::<R<BTreeMap<_, _>>>()?;
        let vertex = |id: &VertexId| {
            verts
                .get(id)
                .copied()
                .ok_or_else(|| deg("missing height partition vertex"))
        };
        let ends = body
            .edges
            .iter()
            .map(|e| Ok([vertex(&e.start)?, vertex(&e.end)?]))
            .collect::<R<Vec<_>>>()?;
        Ok(Self {
            body,
            indices: body
                .edges
                .iter()
                .enumerate()
                .map(|(i, e)| (e.id.clone(), i))
                .collect(),
            ends,
            wires: Vec::new(),
            out: PolarDisplay {
                mesh: display_mesh(&body.id),
                keys: vec![],
                faces: vec![],
            },
            next,
            tol,
        })
    }

    fn edges(&self, face: &Face) -> R<Vec<usize>> {
        face_coedges(self.body, face)?
            .into_iter()
            .map(|c| {
                self.indices
                    .get(&c.edge)
                    .copied()
                    .ok_or_else(|| deg("missing height partition edge"))
            })
            .collect()
    }

    fn rectangle(&self, face: &Face) -> R<[[f64; 2]; 2]> {
        let mut limits = [[f64::INFINITY, f64::NEG_INFINITY]; 2];
        for i in self.edges(face)? {
            for (p, _) in self.ends[i] {
                for (axis, ends) in limits.iter_mut().enumerate() {
                    let x = value(p, axis);
                    *ends = [ends[0].min(x), ends[1].max(x)];
                }
            }
        }
        Ok(limits)
    }

    fn sample_masters(&mut self, stations: &BTreeMap<Span, usize>) -> R<()> {
        let mut segments = 0;
        for (i, e) in self.body.edges.iter().enumerate() {
            let [(a, start), (b, end)] = self.ends[i];
            let n = match pair_axis(a, b) {
                Some(k) => *stations
                    .get(&span(k, value(a, k), value(b, k)))
                    .ok_or_else(|| deg("height partition master lacks a certified grid"))?,
                None => 1,
            };
            segments += n;
            if segments > MAX_SEGMENTS {
                return Err(deg("height partition exceeds edge sample budget"));
            }
            let mut ps = Vec::with_capacity(n + 1);
            ps.push(start);
            for j in 1..n {
                let t = j as f64 / n as f64;
                let p = match &e.curve {
                    Curve3D::Line { start, end } => start.lerp(*end, t),
                    Curve3D::NurbsCurve { curve } => curve.evaluate(t),
                    _ => return Err(deg("unexpected height partition master")),
                };
                ps.push(point(p, self.tol, &mut self.next)?);
            }
            ps.push(end);
            self.wires.push(ps);
        }
        Ok(())
    }

    fn horizontal(&mut self, face: &Face, g: Grid, stations: &BTreeMap<Span, usize>) -> R<()> {
        let [[x0, x1], [y0, y1]] = g.limits;
        let steps = |k, a, b| {
            stations
                .get(&span(k, a, b))
                .copied()
                .ok_or_else(|| deg("missing certified height partition station"))
        };
        let (nx, ny) = (steps(0, x0, x1)?, steps(1, y0, y1)?);
        if nx > MAX_TRIANGLES / 2 / ny {
            return Err(deg("height partition grid exceeds budget"));
        }
        // Canonical samples in increasing physical coordinate, keyed by
        // actual loop incidence rather than f32 coordinate coincidence.
        let mut sides: [Vec<PolarSample>; 4] = Default::default();
        for i in self.edges(face)? {
            let [(a, _), (b, _)] = self.ends[i];
            let (side, axis) = match pair_axis(a, b) {
                Some(0) if a.y == y0 => (0, 0),
                Some(1) if a.x == x1 => (1, 1),
                Some(0) if a.y == y1 => (2, 0),
                Some(1) if a.x == x0 => (3, 1),
                _ => return Err(deg("nonrectangular height partition trim")),
            };
            sides[side] = self.wires[i].clone();
            if value(a, axis) > value(b, axis) {
                sides[side].reverse();
            }
        }
        if sides
            .iter()
            .map(Vec::len)
            .ne([nx + 1, ny + 1, nx + 1, ny + 1])
        {
            return Err(deg("height partition grid does not match trim"));
        }
        let downward = matches!(&g.chart, Chart::Flat(_, n) if n.z < 0.);
        let mut vertices = Vec::with_capacity((nx + 1) * (ny + 1));
        for i in 0..=nx {
            for j in 0..=ny {
                let (p, n) = match &g.chart {
                    Chart::Roof(s, origin) => {
                        let (p, u, v) = s.derivatives(i as f64 / nx as f64, j as f64 / ny as f64);
                        let p = raster_rebase(*origin, p, self.tol)
                            .ok_or_else(|| deg("height partition sample placement drift"))?;
                        (p, u.cross(v).normalize())
                    }
                    Chart::Flat(z, n) => (Vec3::new(at(x0, x1, i, nx), at(y0, y1, j, ny), *z), *n),
                };
                let rim = if j == 0 {
                    Some(sides[0][i])
                } else if i == nx {
                    Some(sides[1][j])
                } else if j == ny {
                    Some(sides[2][i])
                } else if i == 0 {
                    Some(sides[3][j])
                } else {
                    None
                };
                let sample = if let Some(q) = rim {
                    if Vec3::from_f32(q.xyz).distance(p) > self.tol * 0.25 {
                        return Err(deg(
                            "height partition roof and physical master samples disagree",
                        ));
                    }
                    q
                } else {
                    point(p, self.tol, &mut self.next)?
                };
                vertices.push(self.out.push(sample, n));
            }
        }
        let v = |i: usize, j: usize| vertices[i * (ny + 1) + j];
        for i in 0..nx {
            for j in 0..ny {
                emit(
                    &mut self.out,
                    face,
                    [v(i, j), v(i + 1, j), v(i + 1, j + 1)],
                    downward,
                )?;
                emit(
                    &mut self.out,
                    face,
                    [v(i, j), v(i + 1, j + 1), v(i, j + 1)],
                    downward,
                )?;
            }
        }
        Ok(())
    }

    fn wall(&mut self, face: &Face, normal: Vec3) -> R<()> {
        let edges = self.edges(face)?;
        let mut horizontal = edges
            .iter()
            .filter_map(|&i| {
                let [(a, _), (b, _)] = self.ends[i];
                pair_axis(a, b).map(|k| (i, k, a, b))
            })
            .collect::<Vec<_>>();
        if horizontal.len() != 2 {
            return Err(deg("height partition wall needs two spanning masters"));
        }
        let first = |k, a: Vec3, b: Vec3| if value(a, k) < value(b, k) { a } else { b };
        horizontal
            .sort_by(|&(_, k, a, b), &(_, l, c, d)| first(k, a, b).z.total_cmp(&first(l, c, d).z));
        let [(lo, k, a, b), (hi, l, c, d)]: [_; 2] = horizontal
            .try_into()
            .map_err(|_| deg("invalid height partition wall"))?;
        if k != l || span(k, value(a, k), value(b, k)) != span(l, value(c, l), value(d, l)) {
            return Err(deg("height partition wall masters do not share a span"));
        }
        let increasing = |i: usize, a: Vec3, b: Vec3| {
            let mut p = self.wires[i].clone();
            if value(a, k) > value(b, k) {
                p.reverse();
            }
            p
        };
        let (low, high) = (increasing(lo, a, b), increasing(hi, c, d));
        let n = low.len();
        if n < 2 || high.len() != n {
            return Err(deg("height partition wall grid mismatch"));
        }
        let mut columns = Vec::<Vec<u32>>::with_capacity(n);
        for i in 0..n {
            let mut col = vec![low[i], high[i]];
            if i == 0 || i == n - 1 {
                // End rails can have multiple topological edges where a
                // neighboring wall has another level. Retain every vertex.
                let x = if i == 0 {
                    value(a, k).min(value(b, k))
                } else {
                    value(a, k).max(value(b, k))
                };
                for &j in &edges {
                    let [(p, _), (q, _)] = self.ends[j];
                    if pair_axis(p, q).is_none() && value(p, k) == x {
                        col.extend(self.wires[j].iter().copied());
                    }
                }
                col.sort_by(|a, b| a.xyz[2].total_cmp(&b.xyz[2]));
                col.dedup_by_key(|p| p.key);
                if col.first().map(|p| p.key) != Some(low[i].key)
                    || col.last().map(|p| p.key) != Some(high[i].key)
                {
                    return Err(deg("height partition wall rail leaves its strip"));
                }
            }
            columns.push(col.into_iter().map(|p| self.out.push(p, normal)).collect());
        }
        let axis = if k == 0 {
            Vec3::unit_x()
        } else {
            Vec3::unit_y()
        };
        let reverse = axis.cross(Vec3::unit_z()).dot(normal) < 0.;
        for col in columns.windows(2) {
            let (a, b) = (&col[0], &col[1]);
            for w in a.windows(2) {
                emit(&mut self.out, face, [w[0], b[0], w[1]], reverse)?;
            }
            let apex = *a
                .last()
                .ok_or_else(|| deg("empty height partition wall column"))?;
            for w in b.windows(2) {
                emit(&mut self.out, face, [apex, w[0], w[1]], reverse)?;
            }
        }
        Ok(())
    }
}

pub(super) fn display(body: &BrepBodyV2, tol: f64) -> R<BodyDisplay> {
    let mut d = Display::new(body, tol)?;
    let mut stations = BTreeMap::<Span, usize>::new();
    let mut grids = BTreeMap::new();
    for f in &body.faces {
        let (chart, counts) = match &f.surface {
            Surface3D::NurbsSurface { surface } => {
                let (s, p, us, vs) = spline_grid_plan(surface, tol)?;
                (Chart::Roof(s, p), [us.len() - 1, vs.len() - 1])
            }
            Surface3D::Plane { frame } if frame.normal.z.abs() == 1. => {
                (Chart::Flat(frame.origin.z, frame.normal), [1, 1])
            }
            _ => continue,
        };
        let limits = d.rectangle(f)?;
        for (axis, [lo, hi]) in limits.iter().copied().enumerate() {
            stations
                .entry(span(axis, lo, hi))
                .and_modify(|n| *n = (*n).max(counts[axis]))
                .or_insert(counts[axis]);
        }
        grids.insert(f.id.clone(), Grid { limits, chart });
    }
    d.sample_masters(&stations)?;
    for f in &body.faces {
        if let Some(g) = grids.remove(&f.id) {
            d.horizontal(f, g, &stations)?;
        } else if let Surface3D::Plane { frame } = f.surface {
            d.wall(f, frame.normal)?;
        } else {
            return Err(deg("unexpected height partition face chart"));
        }
    }
    d.out.finish(body, &d.wires).map(|r| r.0)
}
