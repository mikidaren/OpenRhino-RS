//! Gordon surface in a common tensor basis. Every section is carried
//! through in that basis and checked as a whole rational curve.
use super::{
    build_exact_nurbs_sheet_body, curve3d_to_nurbs, invalid, BodyId, BrepBodyV2, BrepV2Error,
    Curve3D, EntityIdV2, RigidPlacement, R, TOL,
};
use crate::{
    basis::{basis_funs, find_span},
    brep::v2::{nurbs_endpoint_clamp::clamp_curve_ends, wave5_surface_rebuild::elevate_curve},
    ControlPoint, NurbsCurve, NurbsSurface,
};
use tomo_geom::{Plane, Vec3};

#[path = "network_product.rs"]
mod positive_product;

const SOURCE_INCIDENCE: &str = "Cannot retain every section in this common rational basis.";

fn network(reason: &str) -> super::BrepV2Error {
    invalid("network_srf", reason)
}

fn curve(c: &Curve3D) -> R<NurbsCurve> {
    if let Curve3D::Ellipse {
        frame,
        radius_x,
        radius_y,
    } = c
    {
        let mut circle = NurbsCurve::circle_on_plane(Plane::xy(), 1.)?;
        for p in &mut circle.control_points {
            p.pos = frame.point_at(p.pos.x * radius_x, p.pos.y * radius_y);
        }
        circle.validate()?;
        Ok(circle)
    } else {
        curve3d_to_nurbs(c)
    }
}

fn parameter(c: &NurbsCurve, p: Vec3) -> Option<f64> {
    let (a, b) = c.domain();
    if c.start_point().distance(p) <= TOL {
        return Some(a);
    }
    if c.end_point().distance(p) <= TOL {
        return Some(b);
    }
    let (t, _, d) = c.closest_param(p);
    (d <= TOL).then(|| {
        c.knots
            .iter()
            .copied()
            .find(|k| {
                (k - t).abs() <= 64. * f64::EPSILON * (b - a) && c.evaluate(*k).distance(p) <= TOL
            })
            .unwrap_or(t)
    })
}

fn uniquely_crosses<'a>(
    curves: impl Iterator<Item = (usize, &'a NurbsCurve)>,
    p: Vec3,
) -> R<usize> {
    let mut hits = curves.filter(|(_, c)| parameter(c, p).is_some());
    match (hits.next(), hits.next()) {
        (Some((i, _)), None) => Ok(i),
        _ => Err(network(
            "Each section endpoint must meet one opposite-family boundary.",
        )),
    }
}

fn boundary_pair(a: &NurbsCurve, other: &[NurbsCurve]) -> R<[usize; 2]> {
    let lo = uniquely_crosses(other.iter().enumerate(), a.start_point())?;
    let hi = uniquely_crosses(other.iter().enumerate(), a.end_point())?;
    if lo == hi {
        return Err(network(
            "The two ends of a section must reach opposite boundaries.",
        ));
    }
    Ok([lo, hi])
}

fn faces_across(c: &NurbsCurve, a: &NurbsCurve, b: &NurbsCurve) -> Option<bool> {
    let (s, e) = (c.start_point(), c.end_point());
    if parameter(a, s).is_some() && parameter(b, e).is_some() {
        Some(false)
    } else if parameter(b, s).is_some() && parameter(a, e).is_some() {
        Some(true)
    } else {
        None
    }
}

// Existing command callers can supply just a selection (or two provisional
// halves). Identify the two directions from the real boundary incidences
// and still run the same full grid certificate after grouping.
fn infer(all: &[NurbsCurve]) -> R<(Vec<NurbsCurve>, Vec<NurbsCurve>)> {
    let ends = [all[0].start_point(), all[0].end_point()];
    let lo = uniquely_crosses(all.iter().enumerate().skip(1), ends[0])?;
    let hi = uniquely_crosses(all.iter().enumerate().skip(1), ends[1])?;
    if lo == hi {
        return Err(network(
            "Could not identify two opposite network boundaries.",
        ));
    }
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for (i, c) in all.iter().enumerate() {
        if i != lo && i != hi && faces_across(c, &all[lo], &all[hi]).is_some() {
            a.push(c.clone());
        } else {
            b.push(c.clone());
        }
    }
    Ok((a, b))
}

fn remap(c: &mut NurbsCurve, lo: f64, hi: f64) {
    let (a, b) = c.domain();
    for k in &mut c.knots {
        *k = if *k == a {
            lo
        } else if *k == b {
            hi
        } else {
            lo + (hi - lo) * ((*k - a) / (b - a))
        };
    }
}

fn align(curves: &mut [NurbsCurve], a: &NurbsCurve, b: &NurbsCurve) -> R<()> {
    for c in curves {
        match faces_across(c, a, b) {
            Some(true) => *c = c.reverse(),
            Some(false) => {}
            None => {
                return Err(network(
                    "A section stops before one of the network boundaries.",
                ))
            }
        }
    }
    Ok(())
}

fn stations(curves: Vec<NurbsCurve>, transverse: &NurbsCurve) -> R<(Vec<f64>, Vec<NurbsCurve>)> {
    let mut rows = curves
        .into_iter()
        .map(|c| {
            let t = parameter(transverse, c.start_point())
                .ok_or_else(|| network("A section does not touch the network boundary."))?;
            Ok((t, c))
        })
        .collect::<R<Vec<_>>>()?;
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    if rows.first().unwrap().0 != 0.
        || rows.last().unwrap().0 != 1.
        || rows.windows(2).any(|p| p[0].0 == p[1].0)
    {
        return Err(network(
            "Sections must span the network in a distinct crossing order.",
        ));
    }
    Ok(rows.into_iter().unzip())
}

// This iteration locates an incidence; it never changes a section into
// the midpoint of two closest points. The original 3D residual must close.
fn crossing(a: &NurbsCurve, b: &NurbsCurve, mut u: f64, mut v: f64) -> R<(f64, f64)> {
    for _ in 0..32 {
        let d = a.evaluate(u) - b.evaluate(v);
        let cost = d.length();
        if cost <= TOL / 1024. {
            return Ok((u, v));
        }
        let (p, q) = (a.derivative(u), b.derivative(v));
        let wedge = p.cross(q);
        let dd = wedge.dot(wedge);
        let du = q.cross(d).dot(wedge) / dd;
        let dv = p.cross(d).dot(wedge) / dd;
        let step = (0..12)
            .map(|k| {
                let s = 2f64.powi(-k);
                ((u + du * s).clamp(0., 1.), (v + dv * s).clamp(0., 1.))
            })
            .find(|&(x, y)| a.evaluate(x).distance(b.evaluate(y)) < cost);
        let Some((x, y)) = step else {
            break;
        };
        (u, v) = (x, y);
    }
    if a.evaluate(u).distance(b.evaluate(v)) <= TOL {
        Ok((u, v))
    } else {
        Err(network(
            "Opposite network sections do not meet at a common 3D point.",
        ))
    }
}

// Split and remap spline charts, not the modeled loci, when two authored
// parameterizations place their common crossing at different fractions.
fn reparameterize(c: &NurbsCurve, from: &[f64], to: &[f64]) -> R<NurbsCurve> {
    if from == to {
        return Ok(c.clone());
    }
    if from[0] != 0. || from[from.len() - 1] != 1. || from.windows(2).any(|p| p[1] <= p[0]) {
        return Err(network(
            "The sections do not follow a common crossing order.",
        ));
    }
    let p = c.degree;
    let mut remaining = c.clone();
    let mut knots = vec![0.; p + 1];
    let mut poles = Vec::new();
    for (i, dest) in to.windows(2).enumerate() {
        let mut span;
        if i + 2 == from.len() {
            span = remaining.clone();
        } else {
            (span, remaining) = remaining.split(from[i + 1])?;
        }
        remap(&mut span, dest[0], dest[1]);
        if i != 0 {
            knots.extend(std::iter::repeat_n(dest[0], p));
        }
        knots.extend_from_slice(&span.knots[p + 1..span.control_points.len()]);
        poles.extend(span.control_points.into_iter().skip(usize::from(i != 0)));
        if i + 2 == from.len() {
            break;
        }
    }
    knots.extend(std::iter::repeat_n(1., p + 1));
    Ok(NurbsCurve::new(p, knots, poles, false)?)
}

// For small networks the cardinal functions are polynomial Lagrange
// functions in Bernstein coefficients. For larger grids the local cubic
// functions use the same derivative at each joined station (C1).
fn cardinal(nodes: &[f64], j: usize) -> R<NurbsCurve> {
    let unit = |x| ControlPoint::unweighted(Vec3::new(x, 0., 0.));
    let n = nodes.len();
    if n <= 4 {
        let mut coefficients = vec![1.];
        for (i, &v) in nodes.iter().enumerate() {
            if i == j {
                continue;
            }
            let m = coefficients.len();
            let gap = nodes[j] - v;
            let mut out = vec![0.; m + 1];
            for (k, c) in coefficients.into_iter().enumerate() {
                out[k] -= v * (m - k) as f64 / m as f64 * c / gap;
                out[k + 1] += (1. - v) * (k + 1) as f64 / m as f64 * c / gap;
            }
            coefficients = out;
        }
        let knots = [vec![0.; n], vec![1.; n]].concat();
        return Ok(NurbsCurve::new(
            n - 1,
            knots,
            coefficients.into_iter().map(unit).collect(),
            false,
        )?);
    }

    const DEGREE: usize = 3;
    let value = |i| if i == j { 1. } else { 0. };
    let slope = |i: usize| {
        let first = i.saturating_sub(1).min(n - 3);
        if !(first..first + 3).contains(&j) {
            return 0.;
        }
        let mut other = (first..first + 3).filter(|&k| k != j);
        let a = nodes[other.next().unwrap()];
        let b = nodes[other.next().unwrap()];
        ((nodes[i] - a) + (nodes[i] - b)) / ((nodes[j] - a) * (nodes[j] - b))
    };
    let mut knots = vec![0.; DEGREE + 1];
    let mut points = vec![unit(value(0))];
    for i in 0..n - 1 {
        let w = (nodes[i + 1] - nodes[i]) / 3.;
        points.extend([
            unit(value(i) + w * slope(i)),
            unit(value(i + 1) - w * slope(i + 1)),
            unit(value(i + 1)),
        ]);
        if i + 2 < n {
            knots.extend(std::iter::repeat_n(nodes[i + 1], DEGREE));
        }
    }
    knots.extend(std::iter::repeat_n(1., DEGREE + 1));
    Ok(NurbsCurve::new(DEGREE, knots, points, false)?)
}

fn common_basis(mut curves: Vec<NurbsCurve>, nodes: &[f64]) -> R<Basis> {
    let sources = curves.len();
    for j in 0..nodes.len() {
        curves.push(cardinal(nodes, j)?);
    }
    let degree = curves.iter().map(|c| c.degree).max().unwrap();
    let mut curves = curves
        .iter()
        .map(|c| elevate_curve(c, degree))
        .collect::<R<Vec<_>>>()?;
    let mut runs: Vec<(f64, usize)> = Vec::new();
    for c in &curves {
        let mut tail = c.knots.as_slice();
        while let Some(&t) = tail.first() {
            let count = tail.partition_point(|&k| k == t);
            if let Some(run) = runs.iter_mut().find(|r| r.0 == t) {
                run.1 = run.1.max(count);
            } else {
                runs.push((t, count));
            }
            tail = &tail[count..];
        }
    }
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    for c in &mut curves {
        for &(t, n) in &runs {
            let have = c.knots.iter().filter(|&&k| k == t).count();
            for _ in have..n {
                *c = c.insert_knot(t)?;
            }
        }
    }
    let hats = curves
        .split_off(sources)
        .into_iter()
        .map(|c| c.control_points.into_iter().map(|p| p.pos.x).collect())
        .collect();
    let w_scale = curves[0]
        .control_points
        .iter()
        .map(|p| p.weight)
        .fold(0., f64::max);
    let weights = curves[0]
        .control_points
        .iter()
        .map(|p| p.weight / w_scale)
        .collect();
    Ok(Basis {
        degree,
        knots: curves[0].knots.clone(),
        weights,
        curves,
        hats,
    })
}

struct Basis {
    degree: usize,
    knots: Vec<f64>,
    weights: Vec<f64>,
    curves: Vec<NurbsCurve>,
    hats: Vec<Vec<f64>>,
}

impl Basis {
    fn span(&self, t: f64) -> (usize, Vec<f64>) {
        let span = find_span(self.weights.len() - 1, self.degree, t, &self.knots);
        (
            span - self.degree,
            basis_funs(span, t, self.degree, &self.knots),
        )
    }

    fn weight_at(&self, t: f64) -> f64 {
        let (k, b) = self.span(t);
        b.iter().zip(&self.weights[k..]).map(|(x, w)| x * w).sum()
    }
}

// For two rational curves on one basis, bound the entire quotient
// difference by coefficient hulls; a common positive projective scale
// is immaterial. This also checks the actual stored surface poles.
fn certify_iso(
    along: &Basis,
    across: &Basis,
    t: f64,
    source: &NurbsCurve,
    control: impl Fn(usize, usize) -> ControlPoint,
) -> R<()> {
    let (k, b) = across.span(t);
    let mut iso = Vec::with_capacity(along.weights.len());
    for j in 0..along.weights.len() {
        let (mut n, mut w) = (Vec3::zero(), 0.);
        for (i, q) in b.iter().enumerate() {
            let cp = control(j, k + i);
            let scale = q * cp.weight;
            n = n + cp.pos * scale;
            w += scale;
        }
        iso.push((n, w));
    }
    let (mut dn, mut dw, mut p_max, mut w_min) = (0f64, 0f64, 0f64, f64::INFINITY);
    for (&(n, w), cp) in iso.iter().zip(&source.control_points) {
        let cw = iso[0].1 * (cp.weight / source.control_points[0].weight);
        if !cw.is_finite() {
            return Err(network(
                "The section weights exceed the common basis precision.",
            ));
        }
        dn = dn.max(n.distance(cp.pos * cw));
        dw = dw.max((w - cw).abs());
        p_max = p_max.max(cp.pos.length());
        w_min = w_min.min(w);
    }
    if w_min > 0. && (dn + dw * p_max) / w_min <= TOL {
        Ok(())
    } else {
        Err(network(SOURCE_INCIDENCE))
    }
}

fn gordon(
    mut a: Vec<NurbsCurve>,
    mut b: Vec<NurbsCurve>,
    anchor_loss: Option<f64>,
) -> R<NurbsSurface> {
    if a.len() < 2 || b.len() < 2 {
        return Err(network(
            "Select at least two crossing sections in each direction.",
        ));
    }
    let [bl, br] = boundary_pair(&a[0], &b)?;
    let [al, ar] = boundary_pair(&b[0], &a)?;
    align(&mut a, &b[bl], &b[br])?;
    align(&mut b, &a[al], &a[ar])?;
    let across_u = a[al].clone();
    let across_v = b[bl].clone();
    let (vs, a) = stations(a, &across_v)?;
    let (us, b) = stations(b, &across_u)?;
    let mut grid = vec![vec![Vec3::zero(); b.len()]; a.len()];
    let mut ata = vec![vec![0.; b.len()]; a.len()];
    let mut atb = vec![vec![0.; a.len()]; b.len()];
    for (i, (row, &v)) in a.iter().zip(&vs).enumerate() {
        for (j, (col, &u)) in b.iter().zip(&us).enumerate() {
            let (s, t) = crossing(row, col, u, v)?;
            grid[i][j] = row.evaluate(s);
            ata[i][j] = s;
            atb[j][i] = t;
        }
    }
    let standard = || {
        let u = common_basis(
            a.iter()
                .zip(&ata)
                .map(|(c, t)| reparameterize(c, t, &us))
                .collect::<R<Vec<_>>>()?,
            &us,
        )?;
        let v = common_basis(
            b.iter()
                .zip(&atb)
                .map(|(c, t)| reparameterize(c, t, &vs))
                .collect::<R<Vec<_>>>()?,
            &vs,
        )?;
        tensor(u, v, &grid, &us, &vs, false)
    };
    match (standard(), anchor_loss) {
        (
            Err(BrepV2Error::InvalidParameter {
                field: "network_srf",
                reason,
            }),
            Some(loss),
        ) if reason == SOURCE_INCIDENCE => gordon_positive_product(&a, &b, &us, &vs, loss),
        (result, _) => result,
    }
}

fn gordon_positive_product(
    a: &[NurbsCurve],
    b: &[NurbsCurve],
    us: &[f64],
    vs: &[f64],
    anchor_loss: f64,
) -> R<NurbsSurface> {
    // Global polynomial cardinal functions preserve the single Bézier span.
    // The multispan branch must additionally certify post-refinement traces.
    if us.len() > 4 || vs.len() > 4 {
        return Err(network(
            "The shared positive product requires single-span cardinal functions.",
        ));
    }
    if anchor_loss > TOL / 8. {
        return Err(network(
            "The local placement cannot preserve the authored traces within precision.",
        ));
    }
    // Keep both original section charts. A genuine change of station speed
    // needs exact multispan subdivision, not replacing a 3D incidence.
    // A close raw crossing is only an initial witness; the final trace
    // certificate is evaluated on the complete stored rational output.
    let mut grid = Vec::with_capacity(vs.len());
    for (i, &v) in vs.iter().enumerate() {
        let mut row = Vec::with_capacity(us.len());
        for (j, &u) in us.iter().enumerate() {
            let p = a[i].evaluate(u);
            if !(p.distance(b[j].evaluate(v)) <= TOL / 4.) {
                return Err(network(
                    "The original charts do not share these section stations.",
                ));
            }
            row.push(p);
        }
        grid.push(row);
    }
    let u = positive_product::lift_single_bezier_family(a, us.len() - 1, TOL / 4.)?;
    let v = positive_product::lift_single_bezier_family(b, vs.len() - 1, TOL / 4.)?;
    tensor(
        common_basis(u, us)?,
        common_basis(v, vs)?,
        &grid,
        us,
        vs,
        true,
    )
}

// Each stored numerator hat must be cardinal at the section stations,
// but the hats together must also reproduce the shared denominator.
// Without the latter, translating the working origin changes the interior
// by a bubble which vanishes on all the selected sections.
fn partitioned_numerator_hats(basis: &Basis, stations: &[f64]) -> Vec<Vec<f64>> {
    let mut hats = basis
        .hats
        .iter()
        .zip(stations)
        .map(|(hat, &t)| {
            let w = basis.weight_at(t);
            hat.iter().map(|&h| h * w).collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for (k, &w) in basis.weights.iter().enumerate() {
        if hats.len() == 3 {
            // The middle station is fixed under reversal. The residual
            // is zero at all nodes, so no authored curve is changed.
            hats[1][k] = w - (hats[0][k] + hats[2][k]);
        } else {
            // In this single-span route there are 2 or 4 stations here.
            // Equal dyadic shares give neither boundary preferential weight.
            let residual = (w - hats.iter().map(|hat| hat[k]).sum::<f64>())
                / hats.len() as f64;
            for hat in &mut hats {
                hat[k] += residual;
            }
        }
    }
    hats
}

fn tensor(
    u: Basis,
    v: Basis,
    grid: &[Vec<Vec3>],
    us: &[f64],
    vs: &[f64],
    certify_product: bool,
) -> R<NurbsSurface> {
    let (nu, nv) = (u.weights.len(), v.weights.len());
    let count = nu
        .checked_mul(nv)
        .filter(|&n| n <= 65_536)
        .ok_or_else(|| network("The shared tensor basis exceeds 65,536 control points."))?;
    let w_at_u = us.iter().map(|&t| u.weight_at(t)).collect::<Vec<_>>();
    let w_at_v = vs.iter().map(|&t| v.weight_at(t)).collect::<Vec<_>>();
    let product_hats = certify_product
        .then(|| (partitioned_numerator_hats(&u, us), partitioned_numerator_hats(&v, vs)));
    // Cardinal lofts of homogeneous numerator coefficients minus the
    // matching homogeneous intersection grid. Use a separable denominator
    // from the two native bases; no Greville geometry is fit or substituted.
    let mut cp = Vec::with_capacity(count);
    for (k, wu) in u.weights.iter().enumerate() {
        let mut mid = vec![Vec3::zero(); vs.len()];
        for (i, row) in grid.iter().enumerate() {
            for (j, p) in row.iter().enumerate() {
                let h = product_hats.as_ref().map_or_else(
                    || u.hats[j][k] * w_at_u[j],
                    |(u, _)| u[j][k],
                );
                mid[i] = mid[i] + *p * h;
            }
        }
        for (l, wv) in v.weights.iter().enumerate() {
            let from_u = u.curves.iter().enumerate().fold(Vec3::zero(), |p, (i, c)| {
                let h = product_hats.as_ref().map_or_else(
                    || v.hats[i][l] * w_at_v[i],
                    |(_, v)| v[i][l],
                );
                p + (c.control_points[k].pos * *wu - mid[i]) * h
            });
            let from_v = v.curves.iter().enumerate().fold(Vec3::zero(), |p, (j, c)| {
                let h = product_hats.as_ref().map_or_else(
                    || *wv * u.hats[j][k] * w_at_u[j],
                    |(u, _)| *wv * u[j][k],
                );
                p + c.control_points[l].pos * h
            });
            let weight = wu * wv;
            cp.push(ControlPoint::new((from_u + from_v) * (1. / weight), weight));
        }
    }
    if !certify_product {
        for (i, &t) in vs.iter().enumerate() {
            certify_iso(&u, &v, t, &u.curves[i], |k, l| cp[k * nv + l])?;
        }
        for (j, &t) in us.iter().enumerate() {
            certify_iso(&v, &u, t, &v.curves[j], |l, k| cp[k * nv + l])?;
        }
    }
    let surface = NurbsSurface::new(u.degree, v.degree, u.knots, v.knots, nu, nv, cp)?;
    if certify_product {
        // The chosen positive lift already carries a quarter of model
        // tolerance. The output certificate uses at most half, leaving
        // room for the certified original world-pole translation.
        for (i, &t) in vs.iter().enumerate() {
            positive_product::certify_single_span_iso(&surface, true, t, &u.curves[i], TOL / 2.)?;
        }
        for (j, &t) in us.iter().enumerate() {
            positive_product::certify_single_span_iso(&surface, false, t, &v.curves[j], TOL / 2.)?;
        }
    }
    Ok(surface)
}

pub(super) fn create<F>(id: BodyId, u: &[EntityIdV2], v: &[EntityIdV2], get: &F) -> R<BrepBodyV2>
where
    F: Fn(&EntityIdV2) -> R<Curve3D>,
{
    let mut authored_single_span = true;
    let mut all = u
        .iter()
        .chain(v)
        .map(|id| {
            let original = get(id)?;
            let c = curve(&original)?;
            let (lo, hi) = c.domain();
            // Only exact authored line/single Bézier coefficient charts
            // enter the new proof. Curves requiring endpoint insertion or
            // analytic-to-spline conversion keep the established route.
            authored_single_span &=
                matches!(original, Curve3D::Line { .. } | Curve3D::NurbsCurve { .. })
                    && !c.closed
                    && c.control_points.len() == c.degree + 1
                    && c.knots.len() == 2 * (c.degree + 1)
                    && c.knots[..=c.degree].iter().all(|&x| x == lo)
                    && c.knots[c.degree + 1..].iter().all(|&x| x == hi);
            clamp_curve_ends(&c)
        })
        .collect::<R<Vec<_>>>()?;
    if all.len() < 4 {
        return Err(network(
            "Select at least two crossing sections in each direction.",
        ));
    }
    let anchor = all[0].start_point();
    let mut anchor_loss = 0f64;
    for c in &mut all {
        remap(c, 0., 1.);
        for p in &mut c.control_points {
            let relative = p.pos - anchor;
            anchor_loss = anchor_loss.max(positive_product::anchor_rounding_loss(
                p.pos, anchor, relative,
            ));
            p.pos = relative;
        }
    }
    let anchor_loss = authored_single_span.then_some(anchor_loss);
    let surface = gordon(
        all[..u.len()].to_vec(),
        all[u.len()..].to_vec(),
        anchor_loss,
    )
    .or_else(|first| {
        let (a, b) = infer(&all)?;
        gordon(a, b, anchor_loss).map_err(|_| first)
    })?;
    let mut body = build_exact_nurbs_sheet_body(id, surface, false)?;
    body.placement = RigidPlacement::try_from(Plane {
        origin: anchor,
        ..Plane::xy()
    })?;
    Ok(body)
}
