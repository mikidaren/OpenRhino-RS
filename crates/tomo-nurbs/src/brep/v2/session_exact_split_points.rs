use super::*;
use crate::brep::v2::projection::Dyadic;
use crate::NurbsCurve;
#[path = "session_exact_spline_split.rs"]
mod spline;
pub(in crate::brep::v2::session) use spline::{clamp_spline_ends, forward_spline_contacts};
// Comparisons use represented Cartesian coordinates, never rounded projected
// distances. Cross multiplication accepts e.g. x=1 on the segment x=0..3.
pub(super) fn split_line(curve: &Curve3D, points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let Curve3D::Line { start, end } = curve else {
        return Err(invalid(
            "point cutter certification currently requires a straight target",
        ));
    };
    let xyz = |p: Vec3| [p.x, p.y, p.z];
    let a = xyz(*start);
    let b = xyz(*end);
    let axis = (0..3)
        .find(|&i| a[i] != b[i])
        .ok_or_else(|| invalid("collapsed line"))?;
    let sub = |p: f64, q: f64| Dyadic::from_f64(p)?.sub(Dyadic::from_f64(q)?);
    let mut sorted = points.to_vec();
    for point in &sorted {
        let q = xyz(*point);
        if !(a[axis].min(b[axis]) < q[axis] && q[axis] < a[axis].max(b[axis])) {
            return Err(invalid("split point is not strictly interior"));
        }
        for j in 0..3 {
            let l = sub(q[j], a[j])?.mul(sub(b[axis], a[axis])?)?;
            let r = sub(b[j], a[j])?.mul(sub(q[axis], a[axis])?)?;
            if l.sub(r)?.significand != 0 {
                return Err(invalid("point does not lie on the exact target line"));
            }
        }
    }
    sorted.sort_by(|p, q| {
        xyz(*p)[axis]
            .partial_cmp(&xyz(*q)[axis])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if a[axis] > b[axis] {
        sorted.reverse()
    }
    let mut nodes = vec![*start];
    nodes.extend(sorted);
    nodes.push(*end);
    nodes
        .windows(2)
        .map(|w| {
            if distance(w[0], w[1])? <= GEOMETRY_TOLERANCE {
                return Err(invalid("coincident or sub-tolerance split points"));
            }
            Ok(Curve3D::Line {
                start: w[0],
                end: w[1],
            })
        })
        .collect()
}

fn interior(a: Vec3, b: Vec3, q: Vec3) -> Result<bool> {
    let coords = |p: Vec3| [p.x, p.y, p.z];
    let (a, b, q) = (coords(a), coords(b), coords(q));
    let axis = (0..3)
        .find(|&i| a[i] != b[i])
        .ok_or_else(|| invalid("zero polyline span"))?;
    if !(a[axis].min(b[axis]) < q[axis] && q[axis] < a[axis].max(b[axis])) {
        return Ok(false);
    }
    let d = |a: f64, b: f64| Dyadic::from_f64(a)?.sub(Dyadic::from_f64(b)?);
    for j in 0..3 {
        if d(q[j], a[j])?
            .mul(d(b[axis], a[axis])?)?
            .sub(d(b[j], a[j])?.mul(d(q[axis], a[axis])?)?)?
            .significand
            != 0
        {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn split_nurbs_with_lines(c: &NurbsCurve, cutters: &[&Curve3D], points: &[Vec3]) -> Result<Vec<Curve3D>> {
    spline::split_lines(c,cutters,points)
}

pub(super) fn trim_nurbs_with_lines(c: &NurbsCurve, cutters: &[&Curve3D], picks: &[Vec3]) -> Result<Vec<Curve3D>> {
    spline::trim_lines(c,cutters,picks)
}

pub(super) fn split_nurbs(c: &NurbsCurve, points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let n = c.control_points.len();
    if c.degree == 1 && (2..=4096).contains(&n)
        && c.control_points.iter().all(|p| p.weight == 1.) && c.knots.len() == n + 2
        && c.knots[0] == c.knots[1] && c.knots[n] == c.knots[n + 1]
        && c.knots[1..=n].windows(2).all(|w| w[0] < w[1])
    {
        return split_polyline(c,points);
    }
    spline::split_points(c,points)
}

/// A clamped, degree-one, unit-weight chain has exactly its control polygon
/// as the represented locus. Keep the historical bitwise path for this basis.
fn split_polyline(c: &NurbsCurve, points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let n = c.control_points.len();
    let v = c.control_points.iter().map(|p| p.pos).collect::<Vec<_>>();
    if c.closed != (v[0] == v[n - 1]) {
        return Err(invalid("unsupported periodic polyline seam"));
    }
    let mut corners = BTreeSet::new();
    let mut cut = vec![Vec::new(); n - 1];
    if points.is_empty() || points.len() > 64 || c.closed && points.len() < 2 {
        return Err(invalid("closed chain requires at least two distinct cuts"));
    }
    for (i, &p) in points.iter().enumerate() {
        if points[..i].contains(&p) {
            return Err(invalid("duplicate point cutter"));
        }
        let mut matches = 0;
        for (j, &corner) in v[..n - usize::from(c.closed)].iter().enumerate() {
            if p == corner {
                if !c.closed && (j == 0 || j + 1 == n) {
                    return Err(invalid("split at an open endpoint"));
                }
                corners.insert(j);
                matches += 1;
            }
        }
        for (j, w) in v.windows(2).enumerate() {
            if interior(w[0], w[1], p)? {
                cut[j].push(p);
                matches += 1
            }
        }
        if matches != 1 {
            return Err(invalid(
                "point absent or corresponds to multiple polyline parameters",
            ));
        }
    }
    let mut path = vec![(v[0], corners.contains(&0))];
    for (j, w) in v.windows(2).enumerate() {
        let parts = split_line(
            &Curve3D::Line {
                start: w[0],
                end: w[1],
            },
            &cut[j],
        )?;
        for (k, p) in parts.into_iter().enumerate() {
            let Curve3D::Line { end, .. } = p else {
                return Err(invalid("invalid straight span"));
            };
            path.push((end, k < cut[j].len() || corners.contains(&(j + 1))));
        }
    }
    if c.closed {
        path.pop();
        let first = path
            .iter()
            .position(|n| n.1)
            .ok_or_else(|| invalid("closed chain missing cut"))?;
        path.rotate_left(first);
        path.push(path[0]);
    }
    let mut pieces = vec![];
    let mut chain = vec![path[0].0];
    for (index, &(p, is_cut)) in path.iter().enumerate().skip(1) {
        chain.push(p);
        if is_cut || index + 1 == path.len() {
            let out = if chain.len() == 2 {
                Curve3D::Line {
                    start: chain[0],
                    end: chain[1],
                }
            } else {
                crate::brep::v2::session_curve_create::create_polyline(chain, false)?
            };
            pieces.push(out);
            chain = vec![p];
        }
    }
    Ok(pieces)
}
