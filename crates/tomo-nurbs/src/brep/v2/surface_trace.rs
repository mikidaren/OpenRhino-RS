//! Analytic restriction of a rational tensor surface to a straight UV path.
//! Crossed knot lines split the result into rational Bernstein spans.
//! We never fit a curve through display vertices or sampled world points.
use super::*;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;
fn bad() -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "trace",
        reason: "Choose two distinct parameters on a continuous NURBS patch.".into(),
    }
}

// Bernstein coefficients of the active B-spline basis over [a,b]. The
// interval is directed and contains no internal knot. Multiplication by
// a linear factor raises degree d-1 to d.
pub(super) fn basis(k: &[f64], p: usize, a: f64, b: f64) -> (usize, Vec<Vec<f64>>) {
    let mid = a + (b - a) * 0.5;
    let span = (k.partition_point(|&x| x <= mid) - 1).clamp(p, k.len() - p - 2);
    let mut prev = vec![vec![1.]];
    for d in 1..=p {
        let mut rows = vec![vec![0.; d + 1]; d + 1];
        for (j, c) in prev.iter().enumerate() {
            let i = span + 1 - d + j;
            let width = k[i + d] - k[i];
            let x = (a - k[i]) / width;
            let y = (b - k[i]) / width;
            for (l, &v) in c.iter().enumerate() {
                let left = v * (d - l) as f64 / d as f64;
                let right = v * (l + 1) as f64 / d as f64;
                rows[j][l] += left * (1. - x);
                rows[j][l + 1] += right * (1. - y);
                rows[j + 1][l] += left * x;
                rows[j + 1][l + 1] += right * y;
            }
        }
        prev = rows;
    }
    (span - p, prev)
}
pub(super) fn choose(n: usize, k: usize) -> f64 {
    (0..k.min(n - k)).fold(1., |a, j| a * (n - j) as f64 / (j + 1) as f64)
}
/// Local-space exact trace of the UV segment on a validated tensor surface.
pub fn uv_segment(s: &NurbsSurface, a: [f64; 2], b: [f64; 2]) -> Result<NurbsCurve, BrepV2Error> {
    let (p, q) = (s.degree_u, s.degree_v);
    let degree = p + q;
    if a == b || degree > 32 {
        return Err(bad());
    }
    let mut cuts = vec![0., 1.];
    for (i, k, domain) in [(0, &s.knots_u, s.domain_u()), (1, &s.knots_v, s.domain_v())] {
        if [a[i], b[i]]
            .iter()
            .any(|&x| !(domain.0..=domain.1).contains(&x))
        {
            return Err(bad());
        }
        if a[i] != b[i] {
            for &u in k {
                let t = (u - a[i]) / (b[i] - a[i]);
                if t > 0. && t < 1. {
                    cuts.push(t)
                }
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup();
    let mut knots = vec![0.; degree + 1];
    let mut controls: Vec<ControlPoint> = vec![];
    for ts in cuts.windows(2) {
        let at = |i: usize, t: f64| {
            if t == 1. {
                b[i]
            } else {
                a[i] + (b[i] - a[i]) * t
            }
        };
        let (u, bu) = basis(&s.knots_u, p, at(0, ts[0]), at(0, ts[1]));
        let (v, bv) = basis(&s.knots_v, q, at(1, ts[0]), at(1, ts[1]));
        let mut h = vec![(Vec3::zero(), 0.); degree + 1];
        for (i, x) in bu.iter().enumerate() {
            for (j, y) in bv.iter().enumerate() {
                let cp = &s.control_points[(u + i) * s.num_v + v + j];
                for (l, &cx) in x.iter().enumerate() {
                    for (m, &cy) in y.iter().enumerate() {
                        let w = cp.weight * cx * cy * choose(p, l) * choose(q, m)
                            / choose(degree, l + m);
                        h[l + m].0 = h[l + m].0 + cp.pos * w;
                        h[l + m].1 += w;
                    }
                }
            }
        }
        for (i, (point, w)) in h.into_iter().enumerate() {
            let pos = point * (1. / w);
            if i == 0 && !controls.is_empty() {
                let last = controls.last().unwrap();
                if last.pos.distance(pos) > 1e-9 || (last.weight - w).abs() > 1e-10 * w {
                    return Err(bad());
                }
            } else {
                controls.push(ControlPoint::new(pos, w))
            }
        }
        knots.extend(std::iter::repeat_n(ts[1], degree));
    }
    knots.push(1.);
    Ok(NurbsCurve::new(degree, knots, controls, false)?)
}

// The XY map of a constant-weight spline is affine iff its controls
// reproduce the affine function at the Greville abscissae.
pub fn project_z(s: &NurbsSurface, a: Vec3, b: Vec3, t: f64) -> Option<([f64; 2], [f64; 2])> {
    let (u, v) = (s.domain_u(), s.domain_v());
    let o = s.evaluate(u.0, v.0);
    let x = s.evaluate(u.1, v.0) - o;
    let y = s.evaluate(u.0, v.1) - o;
    let det = x.cross(y).z;
    if det == 0. {
        return None;
    }
    let greville = |k: &[f64], p: usize, i: usize| k[i + 1..=i + p].iter().sum::<f64>() / p as f64;
    for (i, cp) in s.control_points.iter().enumerate() {
        let fu = (greville(&s.knots_u, s.degree_u, i / s.num_v) - u.0) / (u.1 - u.0);
        let fv = (greville(&s.knots_v, s.degree_v, i % s.num_v) - v.0) / (v.1 - v.0);
        let d = o + x * fu + y * fv - cp.pos;
        if d.x.hypot(d.y) > t || cp.weight != s.control_points[0].weight {
            return None;
        }
    }
    let uv = |p: Vec3| {
        [
            u.0 + (p - o).cross(y).z / det * (u.1 - u.0),
            v.0 + x.cross(p - o).z / det * (v.1 - v.0),
        ]
    };
    Some((uv(a), uv(b)))
}
/// Build a sheet on a full tensor patch, with a CCW outer UV rim and
/// clockwise inner rims. All boundaries are exact restrictions of the patch.
pub fn trimmed_sheet(
    source: &super::BrepBodyV2,
    rings: &[Vec<[f64; 2]>],
    tol: f64,
) -> Result<super::BrepBodyV2, BrepV2Error> {
    let bad = || BrepV2Error::InvalidParameter {
        field: "source",
        reason: "Expected one full NURBS patch".into(),
    };
    super::validate::validate(source, tol)?;
    let [f] = source.faces.as_slice() else {
        return Err(bad());
    };
    let super::Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(bad());
    };
    let (u, v) = (s.domain_u(), s.domain_v());
    let bounds = [[u.0, v.0], [u.1, v.0], [u.1, v.1], [u.0, v.1]];
    if super::surface_trim::loops(source, f)? != [bounds.to_vec()]
        || rings
            .iter()
            .flatten()
            .any(|p| !(u.0..=u.1).contains(&p[0]) || !(v.0..=v.1).contains(&p[1]))
    {
        return Err(bad());
    }
    let body = super::surface_trim::sheet(source.id.clone(), source.placement, s, rings, f)?;
    super::validate::validate(&body, tol)?;
    Ok(body)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surface_trace_crosses_knots_in_both_directions() {
        let cps = (0..4)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    ControlPoint::new(
                        Vec3::new(i as f64, j as f64, (i * j) as f64),
                        1. + (i + j) as f64 / 3.,
                    )
                })
            })
            .collect();
        let s = NurbsSurface::new(
            2,
            2,
            vec![0., 0., 0., 0.4, 1., 1., 1.],
            vec![0., 0., 0., 1., 1., 1.],
            4,
            3,
            cps,
        )
        .unwrap();
        for (a, b) in [
            ([1., 0.], [0., 1.]),
            ([0.4, 1.], [0.4, 0.]),
            ([0.1, 0.5], [0.8, 0.2]),
        ] {
            let c = uv_segment(&s, a, b).unwrap();
            for i in 0..=100 {
                let t = i as f64 / 100.;
                assert!(
                    c.evaluate(t)
                        .distance(s.evaluate(a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])))
                        < 1e-10
                )
            }
        }
    }
}
