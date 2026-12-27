//! Adaptive vector strokes from the homogeneous Bernstein control hull.
//! Sampling just mid/quarter points loses oscillatory splines whose roots
//! fall exactly on those probes. On a positive-weight span, the convex hull
//! of all deweighted controls encloses the curve, including after an affine
//! occurrence transform.
use super::{geometry::world, DrawingTransform, ParameterRange, Vec3};
use crate::NurbsCurve;
type H = [f64; 4];
fn blend(a: H, b: H, t: f64) -> H {
    if t == 0. {
        a
    } else if t == 1. {
        b
    } else {
        std::array::from_fn(|i| (1. - t) * a[i] + t * b[i])
    }
}
fn point(h: H) -> Vec3 {
    Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3])
}
fn refine(
    c: &NurbsCurve,
    m: &DrawingTransform,
    row: &[H],
    a: f64,
    b: f64,
    out: &mut Vec<(f64, Vec3)>,
    depth: u8,
) {
    let p = point(row[0]);
    let q = point(*row.last().unwrap());
    let dir = q - p;
    let ds = dir.dot(dir);
    let flat = row.iter().all(|h| {
        let x = point(*h);
        let t = if ds > 0. {
            ((x - p).dot(dir) / ds).clamp(0., 1.)
        } else {
            0.
        };
        x.distance(p + dir * t) <= 0.00005
    });
    let middle = a.midpoint(b);
    if flat || depth == 20 || middle == a || middle == b {
        out.push((b, world(m, c.evaluate(b))));
        return;
    }
    let t = (middle - a) / (b - a);
    let mut l = vec![row[0]];
    let mut r = vec![*row.last().unwrap()];
    let mut values = row.to_vec();
    for n in (1..row.len()).rev() {
        for i in 0..n {
            values[i] = blend(values[i], values[i + 1], t);
        }
        l.push(values[0]);
        r.push(values[n - 1]);
    }
    r.reverse();
    refine(c, m, &l, a, middle, out, depth + 1);
    refine(c, m, &r, middle, b, out, depth + 1);
}
pub(super) fn samples(c: &NurbsCurve, d: ParameterRange, m: &DrawingTransform) -> Vec<(f64, Vec3)> {
    let mut out = vec![(d.min, world(m, c.evaluate(d.min)))];
    let p = c.degree;
    for i in p..c.control_points.len() {
        let a = c.knots[i].max(d.min);
        let b = c.knots[i + 1].min(d.max);
        if a >= b {
            continue;
        }
        let controls: Vec<H> = c.control_points[i - p..=i]
            .iter()
            .map(|cp| {
                let v = world(m, cp.pos);
                [v.x * cp.weight, v.y * cp.weight, v.z * cp.weight, cp.weight]
            })
            .collect();
        // Blossom at (a,..,a,b,..,b) gives the Bernstein coefficient of
        // the actual subspan, including when the edge trims a partial knot span.
        let piece: Vec<H> = (0..=p)
            .map(|j| {
                let mut row = controls.clone();
                for r in 1..=p {
                    let t = if r <= p - j { a } else { b };
                    for k in (r..=p).rev() {
                        let z = i - p + k;
                        let lower = c.knots[z];
                        let upper = c.knots[z + p - r + 1];
                        let alpha = if t == lower {
                            0.
                        } else if t == upper {
                            1.
                        } else {
                            (t - lower) / (upper - lower)
                        };
                        row[k] = blend(row[k - 1], row[k], alpha);
                    }
                }
                row[p]
            })
            .collect();
        refine(c, m, &piece, a, b, &mut out, 0);
    }
    out
}
