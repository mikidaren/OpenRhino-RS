//! Exact surface sections, with two pcurves owned by the operand charts.
//! Supported certificates: translated rational Bézier / polynomial B-spline
//! strips, and transverse isocuts of genuinely doubly curved graph patches.
//! This does not claim a closed solid Boolean, arbitrary partial trim
//! intersection or global freeform SSI. An optional preview-promotion path
//! matches the existing marcher but never substitutes a fitted trace.
//!
//! In the strip certificate write the patches as A(t)+s*d and B(t)+r*e, with the same positive
//! longitudinal basis and weights. Height h=(d cross e) dot P is constant
//! along d and e and
//! increases (or decreases) strictly along both rows, with identical controls.
//! Monotonicity is global: for 0<t<1 the derivative of rational Bernstein
//! height is Cov(i,h_i)/(t(1-t)), under the positive normalized basis weights.
//! For a polynomial B-spline, its height derivative has strictly positive (or
//! negative) first-difference controls on all nonzero knot spans. In both cases
//! equality forces *the same* longitudinal t. In two projected world
//! coordinates the 2x2 solve has constant nonzero determinant. Applying it
//! to each control gives the exact rational s(t),r(t), and A(t)+s(t)*d.
//! The control-hull condition proves the whole cut lies strictly between both
//! sweep boundaries. A negative test at samples would not prove disjointness.

use crate::brep::v2::{BrepV2Error, Curve3D, Orientation, PCurve2D, ParameterRange, WeightedUv};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;

type Result<T> = std::result::Result<T, BrepV2Error>;
const OP: &str = "boolean.nurbs_ruled_ssi";
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

fn unsupported(s: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: s.into(),
    }
}
fn degenerate(s: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: s.into(),
    }
}
fn exact<T>() -> Result<T> {
    Err(unsupported(
        "section coefficient is not exactly representable",
    ))
}
fn add(a: f64, b: f64) -> Result<f64> {
    let p = a + b;
    let (hi, lo) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    if p.is_finite() && lo - (p - hi) == 0. {
        Ok(p)
    } else {
        exact()
    }
}
fn mul(a: f64, b: f64) -> Result<f64> {
    let p = a * b;
    if a == 0. || b == 0. {
        return Ok(0.);
    }
    // Guard against underflow of the residual of the 106-bit product.
    if p.is_finite()
        && p.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -p) == 0.
    {
        Ok(p)
    } else {
        exact()
    }
}
fn div(a: f64, b: f64) -> Result<f64> {
    let q = a / b;
    if b != 0. && q.is_finite() && mul(q, b)? == a {
        Ok(q)
    } else {
        exact()
    }
}
fn det(a: [f64; 2], b: [f64; 2]) -> Result<f64> {
    add(mul(a[0], b[1])?, -mul(a[1], b[0])?)
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn point(a: [f64; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}
fn delta(a: [f64; 3], b: [f64; 3]) -> Result<[f64; 3]> {
    Ok([add(a[0], -b[0])?, add(a[1], -b[1])?, add(a[2], -b[2])?])
}
fn knots(n: usize) -> Vec<f64> {
    [vec![0.; n + 1], vec![1.; n + 1]].concat()
}

struct Strip {
    degree: usize,
    knots: Vec<f64>,
    rail: Vec<ControlPoint>,
    d: [f64; 3],
}
fn strip(s: &NurbsSurface) -> Result<Strip> {
    let n = s.degree_u;
    if !(1..=32).contains(&n)
        || s.num_u <= n
        || s.num_u > 8192
        || s.degree_v != 1
        || s.num_v != 2
        || s.knots_v != [0., 0., 1., 1.]
        || s.control_points.len() != 2 * s.num_u
        || s.knots_u.len() != s.num_u + n + 1
    {
        return Err(unsupported(
            "requires a finite clamped spline strip swept in V",
        ));
    }
    let k = &s.knots_u;
    // Match the natural-patch validator's span floor: downstream basis
    // derivatives must remain finite for picking and exact trim consumers.
    if k.windows(2).any(|w| w[1] > w[0] && w[1] - w[0] < 1e-100) {
        return Err(unsupported(
            "U knot spacing exceeds certified derivative precision",
        ));
    }
    if !k[..=n].iter().all(|&t| t == 0.)
        || !k[s.num_u..].iter().all(|&t| t == 1.)
        || !k.windows(2).all(|w| w[0] <= w[1])
        || !k[n + 1..s.num_u].iter().all(|&t| 0. < t && t < 1.)
        || k[n + 1..s.num_u].windows(n + 1).any(|w| w[0] == w[n])
    {
        return Err(unsupported(
            "requires continuous unit-domain clamped U knots",
        ));
    }
    let mut rail = Vec::with_capacity(s.num_u);
    let mut dir = None;
    for row in s.control_points.chunks_exact(2) {
        let (a, b) = (&row[0], &row[1]);
        // Keep homogeneous products safely away from overflow and from the
        // denominator cutoff in the shared NURBS evaluator. Refuse, don't clamp.
        let in_range = |x: f64| x == 0. || (1e-32..=1e32).contains(&x.abs());
        if !(1e-32..=1e32).contains(&a.weight)
            || a.weight != b.weight
            || !xyz(a.pos).into_iter().chain(xyz(b.pos)).all(in_range)
        {
            return Err(unsupported(
                "invalid, unequal or out-of-budget weighted control data",
            ));
        }
        let v = delta(xyz(b.pos), xyz(a.pos))?;
        if *dir.get_or_insert(v) != v {
            return Err(unsupported(
                "generators must be identical across one entire patch",
            ));
        }
        rail.push(*a);
    }
    let d = dir.ok_or_else(|| unsupported("missing generators"))?;
    if d == [0.; 3] {
        return Err(degenerate("zero generator"));
    }
    Ok(Strip {
        degree: n,
        knots: k.clone(),
        rail,
        d,
    })
}

/// Directed chart use. Section orientation is relative to the shared 3D
/// master and its retained PCurve2D, increasing in the common parameter t.
#[derive(Debug, Clone, PartialEq)]
pub enum PatchBoundary {
    UvLine { start: [f64; 2], end: [f64; 2] },
    Section(Orientation),
}
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPatchChart {
    pub section: PCurve2D,
    /// Counterclockwise UV boundaries below and above the same section.
    pub loops: [[PatchBoundary; 4]; 2],
}
#[derive(Debug, Clone, PartialEq)]
pub struct NurbsSection {
    pub master: Curve3D,
    pub charts: [SplitPatchChart; 2],
}

fn chart(
    spline_degree: usize,
    spline_knots: &[f64],
    weights: &[f64],
    v: &[f64],
) -> Result<SplitPatchChart> {
    let n = v.len() - 1;
    let at = |t: f64, w: f64, j: f64| WeightedUv {
        position: [t, j],
        weight: w,
    };
    // t*W(t) has degree n+1. Merely storing t=i/n beside a nonuniform
    // rational ordinate silently changes the chart's longitudinal map.
    let (degree, control_points) =
        if weights.iter().all(|w| *w == weights[0]) && (n > spline_degree || n.is_power_of_two()) {
            (
                spline_degree,
                (0..=n)
                    .map(|i| {
                        // The B-spline controls for the affine parameter t are the
                        // Greville abscissae. Check every sum and division.
                        let sum = spline_knots[i + 1..=i + spline_degree]
                            .iter()
                            .try_fold(0., |s, &u| add(s, u))?;
                        Ok(at(div(sum, spline_degree as f64)?, 1., v[i]))
                    })
                    .collect::<Result<Vec<_>>>()?,
            )
        } else {
            let m = n + 1;
            let mut c = Vec::with_capacity(m + 1);
            for i in 0..=m {
                let a = i.saturating_sub(1);
                let b = i.min(n);
                let left = mul(i as f64, weights[a])?;
                let right = mul((m - i) as f64, weights[b])?;
                let w = add(left, right)?;
                c.push(at(
                    div(left, w)?,
                    w,
                    div(add(mul(left, v[a])?, mul(right, v[b])?)?, w)?,
                ));
            }
            (m, c)
        };
    let section = PCurve2D::NurbsCurve {
        degree,
        knots: if degree == spline_degree {
            spline_knots.to_vec()
        } else {
            knots(degree)
        },
        control_points,
        domain: UNIT,
    };
    let (p, q) = ([0., v[0]], [1., v[n]]);
    let line = |start, end| PatchBoundary::UvLine { start, end };
    use PatchBoundary::Section;
    Ok(SplitPatchChart {
        section,
        loops: [
            [
                line([0., 0.], [1., 0.]),
                line([1., 0.], q),
                Section(Orientation::Reversed),
                line(p, [0., 0.]),
            ],
            [
                Section(Orientation::Forward),
                line(q, [1., 1.]),
                line([1., 1.], [0., 1.]),
                line([0., 1.], p),
            ],
        ],
    })
}

/// Intersect full unit-domain patches in one common coordinate system.
/// Ok(None) is a certified empty intersection, never a failed numeric search.
/// Outputs are exact f64 coefficients; unsupported clipping, tangency or
/// lost coefficient bits are reported rather than approximated.
pub fn intersect_ruled_patches(a: &NurbsSurface, b: &NurbsSurface) -> Result<Option<NurbsSection>> {
    let (a, b) = (strip(a)?, strip(b)?);
    if a.rail.len() != b.rail.len()
        || a.rail
            .iter()
            .zip(&b.rail)
            .any(|(a, b)| a.weight != b.weight)
    {
        return Err(unsupported(
            "requires identical longitudinal basis and weights",
        ));
    }
    // A coordinate-axis search loses valid roof/facade cuts in oblique
    // frames. The determinant normal annihilates both generators without
    // normalization or square roots. Project along a nonzero minor.
    let mut normal = [0.; 3];
    for (k, v) in normal.iter_mut().enumerate() {
        let i = (k + 1) % 3;
        let j = (k + 2) % 3;
        *v = det([a.d[i], a.d[j]], [b.d[i], b.d[j]])?;
    }
    let Some(h) = (0..3)
        .filter(|&k| normal[k] != 0.)
        .max_by(|&i, &j| normal[i].abs().total_cmp(&normal[j].abs()))
    else {
        return Err(degenerate("parallel generators"));
    };
    let height = |x: [f64; 3]| {
        add(
            add(mul(normal[0], x[0])?, mul(normal[1], x[1])?)?,
            mul(normal[2], x[2])?,
        )
    };
    if a.degree != b.degree || a.knots != b.knots {
        return Err(unsupported("mismatched longitudinal knot vectors"));
    }
    if a.rail.len() > a.degree + 1 && a.rail.iter().any(|p| p.weight != a.rail[0].weight) {
        return Err(unsupported(
            "nonuniform rational multi-span pullback is not certified",
        ));
    }
    let mut sign = None;
    for (i, (pa, pb)) in a.rail.iter().zip(&b.rail).enumerate() {
        if height(delta(xyz(pa.pos), xyz(pb.pos))?)? != 0. {
            return Err(unsupported("longitudinal heights disagree"));
        }
        if i > 0 {
            let difference = height(delta(xyz(pa.pos), xyz(a.rail[i - 1].pos))?)?;
            if difference == 0. || *sign.get_or_insert(difference > 0.) != (difference > 0.) {
                return Err(unsupported("longitudinal height is not strictly monotone"));
            }
        }
    }
    let project = |v: [f64; 3]| [v[(h + 1) % 3], v[(h + 2) % 3]];
    let d = project(a.d);
    let e = project(b.d);
    let denominator = normal[h];
    let mut par = [Vec::new(), Vec::new()];
    let mut points = Vec::new();
    let mut weights = Vec::new();
    for (p, q) in a.rail.iter().zip(&b.rail) {
        let p0 = xyz(p.pos);
        let q0 = xyz(q.pos);
        let rhs = project(delta(q0, p0)?);
        let s = div(det(rhs, e)?, denominator)?;
        let r = div(det(rhs, d)?, denominator)?;
        let mut z = [0.; 3];
        for k in 0..3 {
            z[k] = add(p0[k], mul(s, a.d[k])?)?;
            if z[k] != add(q0[k], mul(r, b.d[k])?)? {
                return exact();
            }
        }
        points.push(ControlPoint::new(point(z), p.weight));
        weights.push(p.weight);
        par[0].push(s);
        par[1].push(r);
    }
    if par
        .iter()
        .any(|v| v.iter().all(|&x| x < 0.) || v.iter().all(|&x| x > 1.))
    {
        return Ok(None);
    }
    if par.iter().flatten().any(|&x| !(0. < x && x < 1.)) {
        return Err(unsupported(
            "intersection requires boundary root isolation or touches a generator boundary",
        ));
    }
    let master = Curve3D::NurbsCurve {
        curve: NurbsCurve::new(a.degree, a.knots.clone(), points, false)?,
    };
    Ok(Some(NurbsSection {
        master,
        charts: [
            chart(a.degree, &a.knots, &weights, &par[0])?,
            chart(b.degree, &b.knots, &weights, &par[1])?,
        ],
    }))
}
#[cfg(test)]
#[path = "ssi_nurbs_tests.rs"]
mod tests;

/// An exact transverse cut across two tensor-product graph patches. Each
/// resulting surface has a local unit V domain; the low half maps back by
/// v_source = cut_v * v_local and the high by v_source = cut_v + (1-cut_v)*v_local.
/// No solid or stitching is implied by these four surface pieces.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphPatchSplit {
    pub cut_v: f64,
    pub geometry: NurbsSection,
    pub pieces: [[NurbsSurface; 2]; 2],
}
fn strict_monotone<I: Iterator<Item = f64>>(mut values: I) -> bool {
    let Some(mut last) = values.next() else {
        return false;
    };
    let mut dir = None;
    for value in values {
        if value == last || *dir.get_or_insert(value > last) != (value > last) {
            return false;
        }
        last = value;
    }
    dir.is_some()
}
fn exact_lerp(a: f64, b: f64, t: f64) -> Result<f64> {
    if a == b {
        return Ok(a);
    }
    add(a, mul(t, add(b, -a)?)?)
}
fn eval_row(row: &[f64], t: f64) -> Result<f64> {
    let mut c = row.to_vec();
    for end in (1..c.len()).rev() {
        for k in 0..end {
            c[k] = exact_lerp(c[k], c[k + 1], t)?;
        }
    }
    Ok(c[0])
}
fn graph_halves(s: &NurbsSurface, v: f64) -> Result<([NurbsSurface; 2], Vec<ControlPoint>)> {
    let mut low = Vec::with_capacity(s.control_points.len());
    let mut high = Vec::with_capacity(s.control_points.len());
    let mut mid = Vec::with_capacity(s.num_u);
    for row in s.control_points.chunks_exact(s.num_v) {
        // A row has constant weight. Subdividing its Euclidean controls is
        // exactly homogeneous subdivision for that row, for every U basis.
        let mut tmp: Vec<_> = row.iter().map(|p| xyz(p.pos)).collect();
        let mut right = vec![*row.last().ok_or_else(|| unsupported("missing graph row"))?; s.num_v];
        let cp = |p| ControlPoint::new(point(p), row[0].weight);
        low.push(row[0]);
        for step in 1..s.num_v {
            let n = s.num_v - step;
            for j in 0..n {
                for d in 0..3 {
                    tmp[j][d] = exact_lerp(tmp[j][d], tmp[j + 1][d], v)?;
                }
            }
            low.push(cp(tmp[0]));
            right[n - 1] = cp(tmp[n - 1]);
        }
        mid.push(cp(tmp[0]));
        high.extend(right);
    }
    let make = |p| {
        NurbsSurface::new(
            s.degree_u,
            s.degree_v,
            s.knots_u.clone(),
            s.knots_v.clone(),
            s.num_u,
            s.num_v,
            p,
        )
    };
    Ok(([make(low)?, make(high)?], mid))
}

/// For a certified shared, one-to-one projection x=x(u), y=y(v), compare
/// the third coordinate at the *same* pair (u,v). A strictly signed
/// transverse derivative plus a common zero in every longitudinal control
/// row proves the intersection is one complete isoparametric curve and
/// there are no omitted branches. Returns exact source-chart pcurves and
/// exact restricted surfaces; not a numerical marching/polyline fallback.
/// Positive NURBS weights may vary along U, and both surfaces may be curved
/// along both axes. Unproved projection, contacts, partial roots or
/// unrepresentable subdivision coefficients are explicitly refused.
pub fn intersect_graph_patches(
    a: &NurbsSurface,
    b: &NurbsSurface,
) -> Result<Option<GraphPatchSplit>> {
    let (n, m) = (a.degree_u, a.degree_v);
    if !(1..=16).contains(&n)
        || !(1..=12).contains(&m)
        || a.num_u != n + 1
        || a.num_v != m + 1
        || a.knots_u != knots(n)
        || a.knots_v != knots(m)
        || b.degree_u != n
        || b.degree_v != m
        || b.num_u != a.num_u
        || b.num_v != a.num_v
        || a.knots_u != b.knots_u
        || a.knots_v != b.knots_v
        || a.control_points.len() != (n + 1) * (m + 1)
        || b.control_points.len() != a.control_points.len()
    {
        return Err(unsupported(
            "graph SSI requires compatible unit Bezier nets",
        ));
    }
    let range = |v: f64| v == 0. || (1e-32..=1e32).contains(&v.abs());
    for (ra, rb) in a
        .control_points
        .chunks_exact(m + 1)
        .zip(b.control_points.chunks_exact(m + 1))
    {
        let w = ra[0].weight;
        if !(1e-32..=1e32).contains(&w)
            || !ra
                .iter()
                .chain(rb)
                .all(|p| p.weight == w && xyz(p.pos).into_iter().all(range))
        {
            return Err(unsupported(
                "graph SSI requires matching certified row weights and finite controls",
            ));
        }
    }
    let coord = |s: &NurbsSurface, i: usize, j: usize, k: usize| {
        xyz(s.control_points[i * (m + 1) + j].pos)[k]
    };
    let axis = |k: usize, along_u: bool| {
        let varies = if along_u {
            strict_monotone((0..=n).map(|i| coord(a, i, 0, k)))
        } else {
            strict_monotone((0..=m).map(|j| coord(a, 0, j, k)))
        };
        varies
            && (0..=n).all(|i| {
                (0..=m).all(|j| {
                    let x = coord(a, i, j, k);
                    x == coord(b, i, j, k)
                        && x == if along_u {
                            coord(a, i, 0, k)
                        } else {
                            coord(a, 0, j, k)
                        }
                })
            })
    };
    let x = (0..3)
        .find(|&k| axis(k, true))
        .ok_or_else(|| unsupported("missing injective graph U coordinate"))?;
    let y = (0..3)
        .find(|&k| k != x && axis(k, false))
        .ok_or_else(|| unsupported("missing injective graph V coordinate"))?;
    let z = 3 - x - y;
    let deltas = (0..=n)
        .map(|i| {
            (0..=m)
                .map(|j| add(coord(a, i, j, z), -coord(b, i, j, z)))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    if deltas.iter().flatten().all(|&v| v > 0.) || deltas.iter().flatten().all(|&v| v < 0.) {
        return Ok(None);
    }
    let inc = deltas[0][1] > deltas[0][0];
    if !deltas.iter().all(|r| {
        r.windows(2)
            .all(|w| if inc { w[1] > w[0] } else { w[1] < w[0] })
    }) {
        return Err(degenerate(
            "cannot certify a strictly transverse graph crossing",
        ));
    }
    if !deltas.iter().all(|r| {
        if inc {
            r[0] < 0. && r[m] > 0.
        } else {
            r[0] > 0. && r[m] < 0.
        }
    }) {
        return Err(unsupported(
            "partial branch or contact with source boundary",
        ));
    }
    // Deterministic bounded dyadic search. Only a coefficient-level zero
    // is admissible, not a sample within tolerance or a best fit.
    let (mut lo, mut hi) = (0., 1.);
    let mut root = None;
    for _ in 0..32 {
        let h = (lo + hi) * 0.5;
        let value = eval_row(&deltas[0], h)?;
        if value == 0. {
            root = Some(h);
            break;
        }
        if (value < 0.) == inc {
            lo = h
        } else {
            hi = h
        }
    }
    let v = root.ok_or_else(|| {
        unsupported("no exactly representable transverse root within subdivision budget")
    })?;
    for row in deltas.iter().skip(1) {
        if eval_row(row, v)? != 0. {
            return Err(unsupported(
                "intersection is not a common certified isoparametric branch",
            ));
        }
    }
    let (pa, ra) = graph_halves(a, v)?;
    let (pb, rb) = graph_halves(b, v)?;
    if ra != rb {
        return exact();
    }
    let curve = NurbsCurve::new(n, a.knots_u.clone(), ra, false)?;
    let c = chart(1, &knots(1), &[1., 1.], &[v, v])?;
    Ok(Some(GraphPatchSplit {
        cut_v: v,
        geometry: NurbsSection {
            master: Curve3D::NurbsCurve { curve },
            charts: [c.clone(), c],
        },
        pieces: [pa, pb],
    }))
}

/// Upgrade a section discovered by the original surface marcher to an exact
/// master plus two face-owned pcurves *only* when an independent global
/// intersection certificate exists. Use this entry when promoting a preview
/// branch to geometry. The faster algebraic intersection functions above do
/// not need a preview. The returned geometry never contains marcher samples.
pub fn trace_and_certify_section(
    a: &NurbsSurface,
    b: &NurbsSurface,
    detection_tolerance: f64,
    witness_radius: f64,
) -> Result<Option<NurbsSection>> {
    if !detection_tolerance.is_finite()
        || detection_tolerance <= 0.
        || !witness_radius.is_finite()
        || witness_radius <= 0.
    {
        return Err(BrepV2Error::InvalidParameter {
            field: "surface trace tolerances",
            reason: "positive finite distances required".into(),
        });
    }
    // Marching uses a fixed grid, with surface evaluation at each sample.
    // Do not spend unbounded work on very large nets in the preview path.
    if a.control_points.len() > 256 || b.control_points.len() > 256 {
        return Err(unsupported(
            "surface budget exceeded for numerical trace promotion",
        ));
    }
    let certified = if a.degree_v == 1 && b.degree_v == 1 {
        intersect_ruled_patches(a, b)?
    } else {
        intersect_graph_patches(a, b)?.map(|g| g.geometry)
    };
    let Some(section) = certified else {
        return Ok(None);
    };
    let Curve3D::NurbsCurve { curve: master } = &section.master else {
        return Err(unsupported("missing certified curve"));
    };
    let traces = crate::ssi_unroll::nurbs_surface_surface_intersect(a, b, detection_tolerance)?;
    for trace in traces {
        // Match three interior trace seeds to the proven unique branch.
        // Matching seed samples is *not* a proof that a fit is exact; all
        // curve coefficients and PCurves were constructed independently.
        let (lo, hi) = trace.domain();
        if [0.25, 0.5, 0.75].iter().all(|t| {
            let p = trace.evaluate(lo + (hi - lo) * t);
            let (_, _, d) = master.closest_param(p);
            d.is_finite() && d <= witness_radius
        }) {
            return Ok(Some(section));
        }
    }
    Err(unsupported(
        "no legacy SSI trace matched the certified branch; no approximate geometry promoted",
    ))
}
