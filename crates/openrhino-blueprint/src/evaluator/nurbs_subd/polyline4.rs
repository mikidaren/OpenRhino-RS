//! Guard only the opt-in Web-compatible subset. The native surface builder
//! and its exact B-Rep output stay unchanged.
use openrhino_geom::{Curve, CurveKind};

pub(super) fn check(rows: &[Curve], u: usize, v: usize) -> Result<(), &'static str> {
    if u < 3 || v < 3 {
        return Err("Use at least 3 samples on each axis.");
    }
    let n = rows.first().map_or(0, |r| r.points.len());
    if rows.len() != 4
        || !(3..=128).contains(&n)
        || rows
            .iter()
            .any(|r| r.kind != CurveKind::Polyline || !r.closed || r.points.len() != n)
    {
        return Err("Use four closed Polyline rings with the same 3–128 corners.");
    }
    if rows.iter().any(|r| {
        r.points.iter().any(|p| {
            p.z != r.points[0].z
                || [p.x, p.y, p.z]
                    .iter()
                    .any(|x| !x.is_finite() || x.abs() > 10000.)
        })
    }) {
        return Err("Use horizontal rings within ±10000 model units.");
    }
    // Strictly monotone Bezier control heights imply strictly monotone V.
    let [a, b, c, d] = std::array::from_fn(|i| rows[i].points[0].z);
    let z = [
        a,
        (-5. * a + 18. * b - 9. * c + 2. * d) / 6.,
        (2. * a - 9. * b + 18. * c - 5. * d) / 6.,
        d,
    ];
    if a == d
        || z.windows(2)
            .any(|p| (p[1] - p[0]) * (d - a).signum() <= 1e-6)
    {
        return Err("Use ordered, more evenly spaced heights.");
    }
    let base = &rows[0].points;
    let mut winding = 0.;
    for i in 0..n {
        let next = (i + 1) % n;
        let edge = base[next] - base[i];
        for (j, p) in base.iter().enumerate() {
            if j == i || j == next {
                continue;
            }
            let turn = edge.cross(*p - base[i]).z;
            if winding == 0. {
                winding = turn.signum();
            }
            if turn * winding <= 1e-10 {
                return Err("Use strictly convex rings without duplicate corners.");
            }
        }
    }
    let sizes: [f64; 4] = std::array::from_fn(|i| rows[i].points[1].distance(rows[i].points[0]));
    if sizes.iter().copied().fold(0., f64::max)
        > 2.00000001 * sizes.iter().copied().fold(f64::INFINITY, f64::min)
    {
        return Err("Limit largest/smallest scale to 2.");
    }
    for (r, size) in rows.iter().zip(sizes) {
        for (p, q) in r.points.iter().zip(base) {
            let expected = (*q - base[0]).scale(size / sizes[0]);
            if (*p - r.points[0]).distance(expected) > 1e-8 {
                return Err("Align first corners and winding. Only translations and uniform scales are supported.");
            }
        }
    }
    Ok(())
}

// The side mesh is U-major. Distinct sampled levels and nonzero horizontal
// edges must survive the native f32 representation, including at the seam.
pub(super) fn collapsed(mesh: &openrhino_geom::TriMesh, u: usize, v: usize) -> bool {
    let stride = v + 1;
    let p = &mesh.positions;
    p.len() != (u + 1) * stride
        || p.iter().enumerate().any(|(i, q)| {
            (i % stride != 0 && p[i - 1][2] == q[2])
                || (i >= stride && p[i - stride][..2] == q[..2])
        })
}
