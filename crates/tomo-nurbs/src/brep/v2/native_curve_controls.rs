//! Native curve control edits. The authoring basis, not the tessellated
//! display polygon, defines every pole index and parameter.
use super::{
    control_edit_types::{ControlDirectionV2, ControlEditActionV2, ControlPointEditV2},
    extra_curve_ops::curve3d_to_nurbs,
    BrepV2Error, Curve3D,
};
use crate::{
    basis::{basis_funs, find_span},
    ControlPoint, NurbsCurve,
};
use tomo_geom::Vec3;

#[path = "native_picked_control_insert.rs"]
pub(super) mod picked_insert;

type R<T> = Result<T, BrepV2Error>;
fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "curve control",
        reason: reason.into(),
    }
}
fn finite(v: Vec3) -> bool {
    [v.x, v.y, v.z].iter().all(|x| x.is_finite())
}

pub(super) fn curve_controls(input: &Curve3D) -> R<NurbsCurve> {
    if let Curve3D::Ellipse {
        frame,
        radius_x,
        radius_y,
    } = input
    {
        let mut curve = NurbsCurve::circle_on_plane(*frame, 1.)?;
        for pole in &mut curve.control_points {
            let offset = pole.pos - frame.origin;
            pole.pos = frame.origin
                + frame.x_axis * (offset.dot(frame.x_axis) * radius_x)
                + frame.y_axis * (offset.dot(frame.y_axis) * radius_y);
        }
        curve.validate()?;
        Ok(curve)
    } else {
        curve3d_to_nurbs(input)
    }
}

fn periodic_stride(c: &NurbsCurve) -> Option<usize> {
    let p = c.degree;
    let n = c.control_points.len();
    let m = n - p;
    let (a, b) = c.domain();
    let span = b - a;
    (c.closed
        && p > 0
        && m > p
        && c.control_points[..p] == c.control_points[m..]
        && c.knots
            .iter()
            .zip(&c.knots[m..])
            .all(|(&x, &y)| ((y - x) - span).abs() <= 8. * f64::EPSILON * span))
    .then_some(m)
}

fn clamped_closed(c: &NurbsCurve) -> bool {
    let (a, b) = c.domain();
    c.closed
        && c.knots[..=c.degree].iter().all(|&u| u == a)
        && c.knots[c.control_points.len()..].iter().all(|&u| u == b)
}

pub(super) fn canonical_control_count(c: &NurbsCurve) -> usize {
    periodic_stride(c).unwrap_or_else(|| c.control_points.len() - usize::from(clamped_closed(c)))
}
pub(super) fn canonical_control_index(c: &NurbsCurve, index: usize) -> usize {
    index % canonical_control_count(c)
}
pub(super) fn greville_parameter(c: &NurbsCurve, index: usize) -> f64 {
    let index = canonical_control_index(c, index);
    let (a, b) = c.domain();
    let p = c.degree;
    if p == 0 {
        return c.knots[index];
    }
    let u = a + c.knots[index + 1..=index + p]
        .iter()
        .map(|x| (x - a) / p as f64)
        .sum::<f64>();
    if periodic_stride(c).is_some() {
        a + (u - a).rem_euclid(b - a)
    } else {
        u.clamp(a, b)
    }
}

fn aliases(c: &NurbsCurve) -> R<usize> {
    let m = canonical_control_count(c);
    if c.closed && m == c.control_points.len() {
        return Err(invalid("closed curve has no shared or periodic seam"));
    }
    Ok(m)
}

fn canonical_weighted_rows(c: &NurbsCurve, u: f64) -> Vec<f64> {
    let n = c.control_points.len();
    let p = c.degree;
    let count = canonical_control_count(c);
    let span = find_span(n - 1, p, u, &c.knots);
    let mut row = vec![0.; count];
    for (i, b) in basis_funs(span, u, p, &c.knots).into_iter().enumerate() {
        let index = span - p + i;
        row[index % count] += b * c.control_points[index].weight;
    }
    let w = row.iter().sum::<f64>();
    row.iter_mut().for_each(|x| *x /= w);
    row
}

fn solve<const N: usize>(mut a: Vec<Vec<f64>>, mut rhs: Vec<[f64; N]>) -> R<Vec<[f64; N]>> {
    let n = a.len();
    for k in 0..n {
        let pivot = (k..n)
            .max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))
            .unwrap();
        let d = a[pivot][k];
        if !d.is_finite() || d == 0. {
            return Err(invalid(
                "edit stations do not define independent spline constraints",
            ));
        }
        a.swap(k, pivot);
        rhs.swap(k, pivot);
        let d = a[k][k];
        for x in &mut a[k][k..] {
            *x /= d;
        }
        for x in &mut rhs[k] {
            *x /= d;
        }
        let pivot_row = a[k].clone();
        let pivot_rhs = rhs[k];
        for i in 0..n {
            if i == k {
                continue;
            }
            let f = a[i][k];
            if f == 0. {
                continue;
            }
            for j in k..n {
                a[i][j] -= f * pivot_row[j];
            }
            for j in 0..N {
                rhs[i][j] -= f * pivot_rhs[j];
            }
        }
    }
    if rhs.iter().flatten().any(|v| !v.is_finite()) {
        return Err(invalid("spline edit is not representable"));
    }
    Ok(rhs)
}

fn move_controls(
    c: &NurbsCurve,
    points: &[ControlPointEditV2],
    edit_points: bool,
) -> R<NurbsCurve> {
    let count = aliases(c)?;
    let mut targets = std::collections::BTreeMap::new();
    for edit in points {
        if edit.index >= c.control_points.len() || !finite(edit.point) {
            return Err(invalid(
                "pick an existing control point and a finite target",
            ));
        }
        let index = edit.index % count;
        if let Some(prior) = targets.insert(index, edit.point) {
            if prior != edit.point {
                return Err(invalid("one seam control has conflicting targets"));
            }
        }
    }
    let mut result = c.clone();
    if !edit_points {
        for (i, cp) in result.control_points.iter_mut().enumerate() {
            if let Some(point) = targets.get(&(i % count)) {
                cp.pos = *point;
            }
        }
    } else {
        // Solve A*dP = dC at the selected native Greville stations.
        // The minimum-norm pole displacement only changes contributing
        // coordinates; rational weights and authored knots are untouched.
        let rows: Vec<_> = targets
            .keys()
            .map(|&i| canonical_weighted_rows(c, greville_parameter(c, i)))
            .collect();
        let gram = rows
            .iter()
            .map(|a| {
                rows.iter()
                    .map(|b| a.iter().zip(b).map(|(a, b)| a * b).sum())
                    .collect()
            })
            .collect();
        let deltas = targets
            .iter()
            .map(|(&i, &point)| {
                let d = point - c.evaluate(greville_parameter(c, i));
                [d.x, d.y, d.z]
            })
            .collect();
        let multipliers = solve(gram, deltas)?;
        for (i, pole) in result.control_points.iter_mut().enumerate() {
            let d = rows
                .iter()
                .zip(&multipliers)
                .fold(Vec3::zero(), |sum, (row, [x, y, z])| {
                    sum + Vec3::new(*x, *y, *z) * row[i % count]
                });
            pole.pos = pole.pos + d;
        }
        for (&i, &point) in &targets {
            if result
                .evaluate(greville_parameter(&result, i))
                .distance(point)
                > 1e-9
            {
                return Err(invalid(
                    "requested edit point cannot be represented at model precision",
                ));
            }
        }
    }
    result.validate()?;
    Ok(result)
}

fn insert(c: &NurbsCurve, fraction: f64) -> R<NurbsCurve> {
    if !(fraction > 0. && fraction < 1.) {
        return Err(invalid("pick a knot inside the curve"));
    }
    let (a, b) = c.domain();
    insert_at(c, (b - a).mul_add(fraction, a))
}

fn insert_at(c: &NurbsCurve, u: f64) -> R<NurbsCurve> {
    let (a, b) = c.domain();
    let period = b - a;
    if let Some(m) = periodic_stride(c) {
        let p = c.degree;
        let n = 3 * m + p;
        // Three complete laps; insertion is repeated in every neighboring
        // lap before extracting the original active domain.
        let knots = (0..n + p + 1)
            .map(|i| c.knots[i % m] + ((i / m) as f64 - 1.) * period)
            .collect();
        let controls = (0..n).map(|i| c.control_points[i % m]).collect();
        let mut laps = NurbsCurve::new(p, knots, controls, false)?;
        for phase in [u - period, u, u + period] {
            laps = laps.insert_knot(phase)?;
        }
        let first = laps.knots.partition_point(|&k| k < a) - p;
        let last = laps.knots.partition_point(|&k| k < b);
        let mut controls = laps.control_points[first..last].to_vec();
        let stride = controls.len() - p;
        for i in stride..controls.len() {
            controls[i] = controls[i - stride];
        }
        Ok(NurbsCurve::new(
            p,
            laps.knots[first..last + p + 1].to_vec(),
            controls,
            true,
        )?)
    } else {
        Ok(c.insert_knot(u)?)
    }
}

/// A one-knot refinement on an ordinary control line. Preserve the two
/// unaffected authored blocks and the exact common weight of equal-weight
/// Boehm pairs; neither identity needs a homogeneous round trip.
pub(super) fn refine_control_line(curve: &NurbsCurve, u: f64) -> R<NurbsCurve> {
    let mut refined = curve.insert_knot(u)?;
    let p = curve.degree;
    let k = find_span(curve.control_points.len() - 1, p, u, &curve.knots);
    let s = curve.knots.iter().filter(|&&k| k == u).count();
    let (first, last) = (k - p + 1, k - s);
    let dst = &mut refined.control_points;
    let src = &curve.control_points;
    dst[..first].copy_from_slice(&src[..first]);
    dst[last + 1..].copy_from_slice(&src[last..]);
    for i in first..=last {
        let (a, b) = (src[i - 1], src[i]);
        if a.weight == b.weight {
            let lo = curve.knots[i];
            let span = curve.knots[i + p] - lo;
            let f = if span == 0. { 0. } else { (u - lo) / span };
            dst[i] = ControlPoint::new(a.pos * (1. - f) + b.pos * f, a.weight);
        }
    }
    Ok(refined)
}

fn homogeneous(c: &NurbsCurve, u: f64, anchor: Vec3) -> [f64; 4] {
    let p = c.degree;
    let span = find_span(c.control_points.len() - 1, p, u, &c.knots);
    let mut h = [0.; 4];
    for (i, b) in basis_funs(span, u, p, &c.knots).into_iter().enumerate() {
        let cp = c.control_points[span - p + i];
        let w = b * cp.weight;
        let q = cp.pos - anchor;
        h[0] += w * q.x;
        h[1] += w * q.y;
        h[2] += w * q.z;
        h[3] += w;
    }
    h
}

fn remove(c: &NurbsCurve, index: usize) -> R<NurbsCurve> {
    let count = aliases(c)?;
    let p = c.degree;
    if index >= c.control_points.len() || c.control_points.len() <= p + 1 {
        return Err(invalid("select a removable interior curve control"));
    }
    let index = index % count;
    let periodic = periodic_stride(c).is_some();
    let (a, b) = c.domain();
    if !periodic && (index == 0 || index == c.control_points.len() - 1) {
        let n = c.control_points.len();
        if c.closed || c.knots[..=p].iter().any(|&k| k != a)
            || c.knots[n..].iter().any(|&k| k != b)
        {
            return Err(invalid("Choose an endpoint on an open clamped curve."));
        }
        let first = index == 0;
        let inside = |&i: &usize| c.knots[i] > a && c.knots[i] < b;
        let knot = if first {
            (p + 1..n).find(inside)
        } else {
            (p + 1..n).rev().find(inside)
        }.ok_or_else(|| invalid("curve has no removable interior knot"))?;
        // Keep the endpoint clamped. Removing the nearest interior knot
        // shifts the far control and knot indices together without refitting.
        let mut knots = c.knots.clone();
        knots.remove(knot);
        let mut points = c.control_points.clone();
        points.remove(index);
        return Ok(NurbsCurve::new(p, knots, points, false)?);
    }
    let g = greville_parameter(c, index);
    let mut knots = c.knots.clone();
    let n = c.control_points.len();
    let knot = (p + 1..n)
        .filter(|&i| knots[i] > a && knots[i] < b)
        .min_by(|&i, &j| (knots[i] - g).abs().total_cmp(&(knots[j] - g).abs()))
        .ok_or_else(|| invalid("curve has no removable interior knot"))?;
    if periodic {
        let mut active = knots[p..=n].to_vec();
        active.remove(knot - p);
        let m = active.len() - 1;
        if m <= p {
            return Err(invalid(
                "periodic curve needs more independent controls than its degree",
            ));
        }
        let period = b - a;
        knots = (0..m + 2 * p + 1)
            .map(|i| {
                let j = i as isize - p as isize;
                active[j.rem_euclid(m as isize) as usize] + j.div_euclid(m as isize) as f64 * period
            })
            .collect();
    } else {
        knots.remove(knot);
    }
    let new_n = knots.len() - p - 1;
    let unknown = if periodic { new_n - p } else { new_n };
    let anchor = c.control_points[0].pos;
    let parameter = |i: usize| {
        let g = a + knots[i + 1..=i + p]
            .iter()
            .map(|k| (k - a) / p as f64)
            .sum::<f64>();
        if periodic {
            a + (g - a).rem_euclid(b - a)
        } else {
            g.clamp(a, b)
        }
    };
    // A reduced native basis interpolates the original homogeneous Greville
    // values. This reproduces exact inverse insertion when the smaller spline
    // space contains the source; other removals are intentional shape edits.
    let mut rows = Vec::with_capacity(unknown);
    let mut rhs = Vec::with_capacity(unknown);
    for i in 0..unknown {
        let u = parameter(i);
        let span = find_span(new_n - 1, p, u, &knots);
        let mut row = vec![0.; unknown];
        for (j, x) in basis_funs(span, u, p, &knots).into_iter().enumerate() {
            row[(span - p + j) % unknown] += x;
        }
        rows.push(row);
        rhs.push(homogeneous(c, u, anchor));
    }
    let h = solve(rows.clone(), rhs)?;
    let mut poles: Vec<_> = if h.iter().all(|a| a[3] > 0.) {
        h.iter()
            .map(|v| ControlPoint::new(anchor + Vec3::new(v[0], v[1], v[2]) * (1. / v[3]), v[3]))
            .collect()
    } else {
        // A non-removable rational knot can demand negative interpolating
        // weights. Keep the positive weights of the surviving pole net and
        // solve in that rational basis, rather than substituting unit weights.
        let weights: Vec<_> = c.control_points[..if periodic { count } else { n }]
            .iter()
            .enumerate()
            .filter_map(|(i, cp)| (i != index).then_some(cp.weight))
            .collect();
        let rows = rows
            .into_iter()
            .map(|mut row| {
                for (a, w) in row.iter_mut().zip(&weights) {
                    *a *= w;
                }
                let sum = row.iter().sum::<f64>();
                for a in &mut row {
                    *a /= sum;
                }
                row
            })
            .collect();
        let rhs = (0..unknown)
            .map(|i| {
                let d = c.evaluate(parameter(i)) - anchor;
                [d.x, d.y, d.z]
            })
            .collect();
        solve(rows, rhs)?
            .into_iter()
            .zip(weights)
            .map(|([x, y, z], w)| ControlPoint::new(anchor + Vec3::new(x, y, z), w))
            .collect()
    };
    if periodic {
        poles.extend_from_within(..p);
    } else if clamped_closed(c) {
        poles[new_n - 1].pos = poles[0].pos;
    }
    Ok(NurbsCurve::new(p, knots, poles, c.closed)?)
}

pub(super) fn edit_curve(input: &Curve3D, action: &ControlEditActionV2) -> R<Curve3D> {
    let curve = curve_controls(input)?;
    let edited = match action {
        ControlEditActionV2::Move {
            points,
            edit_points,
        } => move_controls(&curve, points, *edit_points)?,
        ControlEditActionV2::Insert {
            direction: ControlDirectionV2::U,
            parameter,
        } => insert(&curve, *parameter)?,
        ControlEditActionV2::InsertPicked { direction: ControlDirectionV2::U, point } => {
            let (u, _, _) = curve.closest_param(*point);
            let multiplicity = picked_insert::station(&curve, u)?;
            let refined = if periodic_stride(&curve).is_some() {
                insert_at(&curve, u)?
            } else {
                refine_control_line(&curve, u)?
            };
            let index = picked_insert::curve_index(&refined, u, multiplicity);
            move_controls(&refined, &[ControlPointEditV2 { index, point: *point }], false)?
        }
        ControlEditActionV2::Remove {
            direction: ControlDirectionV2::U,
            index,
        } => remove(&curve, *index)?,
        _ => {
            return Err(invalid(
                "choose the curve's U direction and a curve control edit",
            ))
        }
    };
    if edited == curve {
        return Ok(input.clone());
    }
    Ok(Curve3D::NurbsCurve { curve: edited })
}

#[cfg(test)]
#[path = "native_curve_controls_tests.rs"]
mod tests;
