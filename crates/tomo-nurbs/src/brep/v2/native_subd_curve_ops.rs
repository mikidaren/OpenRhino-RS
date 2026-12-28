//! Native SubD construction from actual curve parameter stations. The
//! returned cage is authoritative topology, not a converted display mesh.
use super::{deterministic_curve_angles::sin_cos, BrepV2Error, Curve3D};
use std::{collections::BTreeMap, f64::consts::TAU};
use tomo_geom::Vec3;
use tomo_subd::SubDMesh;
type R<T> = Result<T, BrepV2Error>;
const TOL: f64 = 1e-9;

fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "SubD construction",
        reason: reason.into(),
    }
}
fn mesh_error(err: tomo_subd::SubDError) -> BrepV2Error {
    invalid(err.to_string())
}
fn finite(v: Vec3) -> bool {
    [v.x, v.y, v.z].iter().all(|x| x.is_finite())
}

fn closed(c: &Curve3D) -> bool {
    match c {
        Curve3D::Circle { .. } | Curve3D::Ellipse { .. } => true,
        Curve3D::NurbsCurve { curve } => curve.closed,
        _ => false,
    }
}
fn station(c: &Curve3D, t: f64) -> Vec3 {
    match c {
        Curve3D::Line { start, end } => start.lerp(*end, t),
        Curve3D::Circle { frame, radius } => {
            let (s, c) = sin_cos(t * TAU);
            frame.origin + frame.x_axis * (radius * c) + frame.y_axis * (radius * s)
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => {
            let (s, c) = sin_cos((angles.max - angles.min).mul_add(t, angles.min));
            frame.origin + frame.x_axis * (radius * c) + frame.y_axis * (radius * s)
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => {
            let (s, c) = sin_cos(t * TAU);
            frame.origin + frame.x_axis * (radius_x * c) + frame.y_axis * (radius_y * s)
        }
        Curve3D::NurbsCurve { curve } => {
            let (a, b) = curve.domain();
            curve.evaluate(if t == 1. { b } else { (b - a).mul_add(t, a) })
        }
    }
}
fn stations(c: &Curve3D, count: usize, seam: f64, flip: bool) -> R<Vec<Vec3>> {
    let ring = closed(c);
    if count == 0
        || (ring && count < 3)
        || !seam.is_finite()
        || count > 65536
        || (!ring && seam != 0.)
    {
        return Err(invalid(
            "choose a valid profile division count and closed-curve seam",
        ));
    }
    let points = (0..count + usize::from(!ring))
        .map(|i| {
            let t = i as f64 / count as f64;
            let t = if ring {
                (seam + if flip { -t } else { t }).rem_euclid(1.)
            } else if flip {
                1. - t
            } else {
                t
            };
            station(c, t)
        })
        .collect::<Vec<_>>();
    if points.iter().any(|&p| !finite(p))
        || points.windows(2).any(|w| w[0].distance(w[1]) <= TOL)
        || (ring && points[0].distance(*points.last().unwrap()) <= TOL)
    {
        return Err(invalid(
            "profile contains coincident or non-finite adjacent stations",
        ));
    }
    Ok(points)
}

fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}
fn face_area(mesh: &SubDMesh, face: &[usize]) -> f64 {
    let a = mesh.vertices[face[0]];
    let normal = (1..face.len() - 1).fold(Vec3::zero(), |n, i| {
        n + (mesh.vertices[face[i]] - a).cross(mesh.vertices[face[i + 1]] - a)
    });
    normal.length() * 0.5
}
fn validate_cage(mesh: &SubDMesh) -> R<()> {
    mesh.validate().map_err(mesh_error)?;
    if mesh.vertices.iter().any(|p| !finite(*p)) || mesh.faces.is_empty() {
        return Err(invalid("SubD cage is empty or non-finite"));
    }
    let mut incidence = BTreeMap::<(usize, usize), (usize, i32)>::new();
    for f in &mesh.faces {
        if f.len() != 4
            || f.iter().collect::<std::collections::BTreeSet<_>>().len() != 4
            || face_area(mesh, f) <= TOL * TOL
        {
            return Err(invalid("SubD cage has a collapsed face"));
        }
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            let entry = incidence.entry(edge(a, b)).or_default();
            entry.0 += 1;
            entry.1 += if a < b { 1 } else { -1 };
            if entry.0 > 2 || (entry.0 == 2 && entry.1 != 0) {
                return Err(invalid(
                    "SubD cage has a non-manifold or inconsistently oriented edge",
                ));
            }
        }
    }
    Ok(())
}

// If a collapsed rotational ring creates a true triangular pole face,
// split the complete connected polygonal cage into quads. One shared
// midpoint per edge prevents T-junctions between the pole fan and quads.
fn quadrangulate(mesh: SubDMesh) -> R<SubDMesh> {
    if mesh.faces.iter().all(|f| f.len() == 4) {
        validate_cage(&mesh)?;
        return Ok(mesh);
    }
    let mut result = SubDMesh::new(mesh.name.clone());
    result.vertices = mesh.vertices.clone();
    let mut mids = BTreeMap::new();
    for f in &mesh.faces {
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            mids.entry(edge(a, b))
                .or_insert_with(|| result.add_vertex(mesh.vertices[a].lerp(mesh.vertices[b], 0.5)));
        }
    }
    for f in &mesh.faces {
        let a = mesh.vertices[f[0]];
        let offset = f
            .iter()
            .fold(Vec3::zero(), |sum, &i| sum + (mesh.vertices[i] - a));
        let mid = result.add_vertex(a + offset * (1. / f.len() as f64));
        for i in 0..f.len() {
            let prev = f[(i + f.len() - 1) % f.len()];
            let next = f[(i + 1) % f.len()];
            result
                .add_face(&[f[i], mids[&edge(f[i], next)], mid, mids[&edge(prev, f[i])]])
                .map_err(mesh_error)?;
        }
    }
    validate_cage(&result)?;
    Ok(result)
}

pub(super) fn revolve(
    curve: &Curve3D,
    axis_start: Vec3,
    axis_end: Vec3,
    start_angle: f64,
    sweep: f64,
    profile_count: usize,
    radial_count: usize,
) -> R<SubDMesh> {
    let axis = axis_end - axis_start;
    let len = axis.length();
    let full = (sweep.abs() - TAU).abs() <= 16. * f64::EPSILON * TAU;
    if !finite(axis_start)
        || !finite(axis_end)
        || !len.is_finite()
        || len <= TOL
        || !start_angle.is_finite()
        || !sweep.is_finite()
        || sweep == 0.
        || sweep.abs() > TAU + 16. * f64::EPSILON * TAU
        || radial_count == 0
        || (full && radial_count < 3)
        || radial_count > 65536
    {
        return Err(invalid(
            "pick a nonzero world axis, one turn or less, and valid radial divisions",
        ));
    }
    let points = stations(curve, profile_count, 0., false)?;
    let angular = radial_count + usize::from(!full);
    if points.len().checked_mul(angular).unwrap_or(usize::MAX) > 1_000_000 {
        return Err(invalid(
            "requested SubD cage exceeds one million control stations",
        ));
    }
    let axis = axis * (1. / len);
    let mut mesh = SubDMesh::new("SubD Revolve");
    let mut ids = Vec::new();
    for point in points {
        let delta = point - axis_start;
        let axial = axis * delta.dot(axis);
        let center = axis_start + axial;
        let radial = delta - axial;
        if radial.length() <= TOL {
            let pole = mesh.add_vertex(center);
            ids.push(vec![pole; angular]);
        } else {
            let tangent = axis.cross(radial);
            let row = (0..angular)
                .map(|j| {
                    let t = j as f64 / radial_count as f64;
                    let (s, c) = sin_cos(sweep.mul_add(t, start_angle));
                    mesh.add_vertex(center + radial * c + tangent * s)
                })
                .collect();
            ids.push(row);
        }
    }
    let profile_bands = ids.len() - usize::from(!closed(curve));
    for i in 0..profile_bands {
        let next = (i + 1) % ids.len();
        for j in 0..radial_count {
            let k = (j + 1) % angular;
            let raw = [ids[i][j], ids[i][k], ids[next][k], ids[next][j]];
            let mut face = Vec::new();
            for v in raw {
                if !face.contains(&v) {
                    face.push(v);
                }
            }
            if face.len() == 2 {
                continue;
            } // consecutive stations lie on the axis
            if sweep < 0. {
                face.reverse();
            }
            mesh.add_face(&face).map_err(mesh_error)?;
        }
    }
    // An axial profile interval sweeps no area. Remove its unused stations
    // without changing the deterministic order of the actual cage vertices.
    let used: std::collections::BTreeSet<_> = mesh.faces.iter().flatten().copied().collect();
    if used.len() != mesh.vertices.len() {
        let mut remap = vec![usize::MAX; mesh.vertices.len()];
        mesh.vertices = used
            .into_iter()
            .enumerate()
            .map(|(new, old)| {
                remap[old] = new;
                mesh.vertices[old]
            })
            .collect();
        for face in &mut mesh.faces {
            for vertex in face {
                *vertex = remap[*vertex];
            }
        }
    }
    quadrangulate(mesh)
}

pub(super) fn loft(
    curves: &[(&Curve3D, f64, bool)],
    profile_count: usize,
    closed_sections: bool,
) -> R<SubDMesh> {
    if curves.len() < 2 || (closed_sections && curves.len() < 3) {
        return Err(invalid(
            "select ordered sections; a closed loft needs at least three",
        ));
    }
    let ring = closed(curves[0].0);
    if curves.iter().any(|(c, _, _)| closed(c) != ring) {
        return Err(invalid(
            "open and closed profile topology cannot be joined in one loft",
        ));
    }
    let mut rows = curves
        .iter()
        .map(|(c, seam, flip)| stations(c, profile_count, *seam, *flip))
        .collect::<R<Vec<_>>>()?;
    let width = rows[0].len();
    if closed_sections
        && rows[0]
            .iter()
            .zip(rows.last().unwrap())
            .all(|(a, b)| a.distance(*b) <= TOL)
    {
        rows.pop(); // same physical final section: weld instead of duplicate ring
        if rows.len() < 3 {
            return Err(invalid("closed loft needs three distinct section stations"));
        }
    }
    if rows.len().checked_mul(width).unwrap_or(usize::MAX) > 1_000_000 {
        return Err(invalid(
            "requested SubD cage exceeds one million control stations",
        ));
    }
    let mut mesh = SubDMesh::new("SubD Loft");
    let height = rows.len();
    mesh.vertices = rows.into_iter().flatten().collect();
    for i in 0..height - usize::from(!closed_sections) {
        let next = (i + 1) % height;
        for j in 0..profile_count {
            let k = (j + 1) % width;
            mesh.add_face(&[
                i * width + j,
                i * width + k,
                next * width + k,
                next * width + j,
            ])
            .map_err(mesh_error)?;
        }
    }
    validate_cage(&mesh)?;
    Ok(mesh)
}

fn point_line_distance(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let d = b - a;
    let d2 = d.dot(d);
    if d2 == 0. {
        return p.distance(a);
    }
    p.distance(a + d * ((p - a).dot(d) / d2).clamp(0., 1.))
}

fn refine_rail(
    curve: &Curve3D,
    a: f64,
    b: f64,
    tolerance: f64,
    points: &mut Vec<Vec3>,
    depth: usize,
) -> R<()> {
    let p = station(curve, a);
    let q = station(curve, b);
    let mid = a + (b - a) * 0.5;
    // Test quarter points as well as midpoint so inflection spans cannot
    // pass merely because their middle lies on the end chord.
    let probes = [0.25, 0.5, 0.75].map(|s| station(curve, (b - a).mul_add(s, a)));
    if probes
        .iter()
        .all(|v| point_line_distance(*v, p, q) <= tolerance)
        && p.distance(q) > TOL
    {
        points.push(q);
    } else {
        if depth >= 24 || points.len() >= 65536 || !(a < mid && mid < b) {
            return Err(invalid(
                "rail curvature requires an unresolved subdivision at this pipe radius",
            ));
        }
        refine_rail(curve, a, mid, tolerance, points, depth + 1)?;
        refine_rail(curve, mid, b, tolerance, points, depth + 1)?;
    }
    Ok(())
}

pub(super) fn sample_rail(curve: &Curve3D, radius: f64) -> R<Vec<Vec3>> {
    if !radius.is_finite() || radius <= 0. {
        return Err(invalid("enter a positive pipe radius"));
    }
    if let Curve3D::Line { start, end } = curve {
        if !finite(*start) || !finite(*end) || start.distance(*end) <= TOL {
            return Err(invalid("rail endpoints must be distinct and finite"));
        }
        return Ok(vec![*start, *end]);
    }
    let mut stops = match curve {
        Curve3D::NurbsCurve { curve: c } => {
            let (a, b) = c.domain();
            c.knots[c.degree..=c.control_points.len()]
                .iter()
                .map(|u| (u - a) / (b - a))
                .collect::<Vec<_>>()
        }
        _ => (0..=4).map(|i| i as f64 / 4.).collect(),
    };
    stops.dedup();
    let mut points = vec![station(curve, 0.)];
    for window in stops.windows(2) {
        let (a, b) = (window[0], window[1]);
        if let Curve3D::NurbsCurve { curve: c } = curve {
            if c.degree == 1 {
                // Linear rational span follows its actual corner vertices.
                points.push(station(curve, b));
                continue;
            }
        }
        refine_rail(curve, a, b, radius * 0.125, &mut points, 0)?;
    }
    if closed(curve) {
        let n = points.len() - 1;
        points[n] = points[0];
    }
    if points.len() < 2
        || points.iter().any(|p| !finite(*p))
        || points.windows(2).any(|v| v[0].distance(v[1]) <= TOL)
    {
        return Err(invalid(
            "rail contains coincident or non-finite consecutive stations",
        ));
    }
    Ok(points)
}

#[cfg(test)]
#[path = "native_subd_curve_ops_tests.rs"]
mod tests;
