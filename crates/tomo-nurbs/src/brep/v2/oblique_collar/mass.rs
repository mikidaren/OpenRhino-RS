//! Mass from the proved circular sections and affine conic boundaries.
//! Neither boundary tessellation nor a polyhedral volume enters the result.
use super::*;
use std::f64::consts::{FRAC_PI_4, PI};

fn circle_integral(q: f64) -> f64 {
    (q * ((1. - q) * (1. + q)).sqrt() + q.asin()) * 0.5
}
fn strip_moment(q: f64) -> f64 {
    let d = ((1. - q) * (1. + q)).sqrt();
    (q * q) * (1. + d + d * d) / (3. * (1. + d))
}

// Embedded Gauss/Kronrod on each smooth analytic branch. Tests verify the
// moments against independently integrated sections and an external solid.
fn integrate<const N: usize>(f: impl Fn(f64) -> [f64; N], a: f64, b: f64) -> R<[f64; N]> {
    const X: [f64; 8] = [
        0.9914553711208126,
        0.9491079123427585,
        0.8648644233597691,
        0.7415311855993945,
        0.5860872354676911,
        0.4058451513773972,
        0.2077849550078985,
        0.,
    ];
    const K: [f64; 8] = [
        0.02293532201052922,
        0.06309209262997855,
        0.1047900103222502,
        0.1406532597155259,
        0.1690047266392679,
        0.1903505780647854,
        0.2044329400752989,
        0.2094821410847278,
    ];
    const G: [f64; 4] = [
        0.1294849661688697,
        0.2797053914892767,
        0.3818300505051189,
        0.4179591836734694,
    ];
    let mut queue = vec![(a, b, 0)];
    let mut sum = [0.; N];
    while let Some((l, r, depth)) = queue.pop() {
        let w = (r - l) * 0.5;
        let mid = l + w;
        let at = f(mid);
        let (mut k, mut g) = (at.map(|x| x * K[7]), at.map(|x| x * G[3]));
        for i in 0..7 {
            let y = f(mid - w * X[i]);
            let z = f(mid + w * X[i]);
            for j in 0..N {
                let pair = y[j] + z[j];
                k[j] += K[i] * pair;
                if i % 2 == 1 {
                    g[j] += G[i / 2] * pair;
                }
            }
        }
        if (0..N).all(|i| k[i].is_finite() && (k[i] - g[i]).abs() <= 2e-13 * (1. + k[i].abs())) {
            for i in 0..N {
                sum[i] += w * k[i];
            }
        } else {
            if depth >= 20 || !(l < mid && mid < r) {
                return Err(err("analytic clip mass integral did not converge"));
            }
            queue.extend([(mid, r, depth + 1), (l, mid, depth + 1)]);
        }
    }
    Ok(sum)
}

pub(in crate::brep::v2) fn relative_mass(
    body: &BrepBodyV2,
    proof: Certified,
) -> R<super::super::measure::MassProperties> {
    let s = proof.shape;
    let (a, b) = (s.a / s.r, s.b / s.r);
    let low = [
        FRAC_PI_4 * s.cut,
        s.cut / 3.,
        s.cut / 3.,
        FRAC_PI_4 * s.cut * s.cut * 0.5,
    ];
    let upper = integrate(
        |p| {
            let (x, y) = ((1. - p) * a, (1. - p) * b);
            let area = circle_integral(x) + circle_integral(y) - x * y;
            let mx = strip_moment(x) + y * (0.5 - y * y / 6.) - x * x * y * 0.5;
            let my = strip_moment(y) + x * (0.5 - x * x / 6.) - x * y * y * 0.5;
            [area, mx, my, p * area]
        },
        s.cut,
        1.,
    )?;
    let [a0, mx, my, mt] = std::array::from_fn(|i| low[i] + upper[i]);
    let volume = s.r * s.r * s.h * a0;
    let origin = body.placement.world_vector(s.frame.origin)?;
    let x = body.placement.world_vector(s.frame.x_axis * s.r)?;
    let y = body.placement.world_vector(s.frame.y_axis * s.r)?;
    let rail = body.placement.world_vector(s.d)?;
    let centroid = origin + (x * mx + y * my + rail * mt) * (1. / a0);

    let (a_cut, b_cut) = ((1. - s.cut) * a, (1. - s.cut) * b);
    let floor =
        (FRAC_PI_4 - circle_integral(a_cut) - circle_integral(b_cut) + a_cut * b_cut) * s.r * s.r;
    let cutter_x = s.h * s.r * (1. - s.cut) * (circle_integral(a_cut) / a_cut - b_cut * 0.5);
    let cutter_y = s.h * s.r * (1. - s.cut) * (circle_integral(b_cut) / b_cut - a_cut * 0.5);
    let stock_sides = s.r * (s.h.hypot(s.b) + s.h.hypot(s.a));
    let wall = |theta: f64, top: f64| {
        let (q, p) = theta.sin_cos();
        top * s.h.hypot(s.a * p + s.b * q)
    };
    let [left] = integrate(|k| [wall(k, s.height(k, 0))], 0., s.lo)?;
    let [middle] = integrate(|k| [wall(k, s.cut)], s.lo, s.hi)?;
    let [right] = integrate(|k| [wall(k, s.height(k, 1))], s.hi, FRAC_PI_2)?;
    let area = s.r * s.r * FRAC_PI_4
        + floor
        + cutter_x
        + cutter_y
        + stock_sides
        + s.r * (left + middle + right);

    // All curved boundary rails are affine images of a circle, so any
    // world-coordinate extremum is at a finite endpoint or at atan2(B,A).
    let arcs = [
        (origin, x, y, 0., FRAC_PI_2),
        (origin + rail, x, y - rail * (s.r / s.b), 0., s.lo),
        (origin + rail * s.cut, x, y, s.lo, s.hi),
        (origin + rail, x - rail * (s.r / s.a), y, s.hi, FRAC_PI_2),
    ];
    let mut lows = [f64::INFINITY; 3];
    let mut highs = [f64::NEG_INFINITY; 3];
    let xyz = |p: Vec3| [p.x, p.y, p.z];
    for p in s.vertices() {
        for (i, x) in xyz(body.placement.world_vector(p)?).into_iter().enumerate() {
            lows[i] = lows[i].min(x);
            highs[i] = highs[i].max(x);
        }
    }
    for (c, x, y, l, h) in arcs {
        let [c, x, y] = [c, x, y].map(xyz);
        for i in 0..3 {
            let a = y[i].atan2(x[i]);
            for k in [a, a + PI, a - PI]
                .into_iter()
                .filter(|k| *k >= l && *k <= h)
            {
                let f = c[i] + x[i] * k.cos() + y[i] * k.sin();
                lows[i] = lows[i].min(f);
                highs[i] = highs[i].max(f);
            }
        }
    }
    let [a, b, c] = lows;
    let [i, j, k] = highs;
    super::super::measure::checked(
        area,
        volume,
        centroid,
        Vec3::new(a, b, c),
        Vec3::new(i, j, k),
    )
}
