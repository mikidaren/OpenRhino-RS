//! Rhino 6.0 core transforms, UDT-style deformations and mesh analysis.
//!
//! The free functions here mirror the Rhino commands `Scale1D`,
//! `Scale2D`, `ScaleNU`, `Rotate3D`, `Bend`, `Taper`, `Stretch`,
//! `Shear`, `FlowAlongCurve`, `CageEdit` (FFD), `Orient3Pt`,
//! `ProjectToCPlane`, `Align` and `Distribute`, operating on the
//! crate's [`TriMesh`] / [`Curve`] / [`Plane`] types. Every transform
//! returns a new mesh with positions *and* wireframe edges mapped and
//! normals recomputed (flat for triangle soup, smooth for
//! shared-vertex meshes); the input mesh is never mutated.
//!
//! Deformations that have no explicit frame arguments (`bend_mesh`,
//! `taper_mesh`, `shear_mesh`, …) are defined relative to the mesh
//! bounding box, following the convention already used by
//! `twist_mesh`: bend runs along +X from the bounding-box minimum,
//! taper/shear vary linearly with normalized height in Z. Invalid
//! parameters (non-finite values, degenerate axes/planes/curves,
//! collinear orient points, mismatched FFD lattice data) are reported
//! as [`GeomError::InvalidGeometry`]; an empty mesh is returned
//! unchanged instead of failing.

use crate::curve::effective_points;
use crate::{BoundingBox, Curve, GeomError, Plane, TriMesh, Vec3};
use std::collections::HashMap;

/// Smallest length / area magnitudes treated as degenerate.
const EPS: f64 = 1e-12;

fn invalid(message: String) -> GeomError {
    GeomError::InvalidGeometry(message)
}

fn check_finite(value: f64, what: &str) -> Result<f64, GeomError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(invalid(format!("{what} must be finite, got {value}")))
    }
}

fn check_finite_vec(value: Vec3, what: &str) -> Result<Vec3, GeomError> {
    if value.x.is_finite() && value.y.is_finite() && value.z.is_finite() {
        Ok(value)
    } else {
        Err(invalid(format!("{what} must be finite, got {value:?}")))
    }
}

/// Returns `axis` normalized, or an error when it is zero-length,
/// non-finite, or pure noise.
fn unit_vector(axis: Vec3, what: &str) -> Result<Vec3, GeomError> {
    check_finite_vec(axis, what)?;
    let len = axis.length();
    if len < EPS {
        return Err(invalid(format!("{what} must not be degenerate")));
    }
    Ok(axis.scale(1.0 / len))
}

/// Validates a construction plane and returns `(origin, x_axis,
/// y_axis)` with unit, mutually orthogonal axes: `y_axis` is
/// re-orthogonalized against `x_axis`, and the implied normal is
/// `x_axis × y_axis` (right-handed), so a slightly skewed custom
/// plane still yields a clean frame.
fn plane_frame(plane: &Plane) -> Result<(Vec3, Vec3, Vec3), GeomError> {
    let origin = check_finite_vec(plane.origin, "plane origin")?;
    let x_axis = unit_vector(plane.x_axis, "plane x_axis")?;
    let y_raw = check_finite_vec(plane.y_axis, "plane y_axis")?;
    let y_ortho = y_raw - x_axis.scale(y_raw.dot(x_axis));
    let y_axis = unit_vector(y_ortho, "plane y_axis")?;
    Ok((origin, x_axis, y_axis))
}

/// Recomputes normals after deformation: flat shading for triangle
/// soup (`positions.len() == indices.len()`), smooth otherwise.
/// Meshes without triangles keep whatever normals they had.
fn recompute_normals(mesh: &mut TriMesh) {
    if mesh.indices.is_empty() || mesh.positions.is_empty() {
        return;
    }
    if mesh.positions.len() == mesh.indices.len() {
        mesh.compute_flat_normals();
    } else {
        mesh.compute_smooth_normals();
    }
}

/// Clones `mesh`, maps every vertex and wireframe-edge point through
/// `transform`, then recomputes normals.
fn map_mesh(mesh: &TriMesh, transform: impl Fn(Vec3) -> Vec3) -> TriMesh {
    let mut result = mesh.clone();
    for p in result.positions.iter_mut() {
        *p = transform(Vec3::from_f32(*p)).to_f32();
    }
    for p in result.edges.iter_mut() {
        *p = transform(Vec3::from_f32(*p)).to_f32();
    }
    recompute_normals(&mut result);
    result
}

fn scale_along_axis(
    mesh: &TriMesh,
    factor: f64,
    origin: Vec3,
    axis: Vec3,
) -> Result<TriMesh, GeomError> {
    check_finite(factor, "scale factor")?;
    check_finite_vec(origin, "scale origin")?;
    let axis = unit_vector(axis, "scale axis")?;
    Ok(map_mesh(mesh, |p| {
        p + axis.scale((p - origin).dot(axis) * (factor - 1.0))
    }))
}

/// Rhino `Scale1D`: scales `mesh` along a single axis line through
/// `origin` in direction `axis` by `factor` (1 = unchanged, 0 =
/// flattened onto the plane through `origin` normal to `axis`,
/// negative = mirrored along the axis). Only the coordinate along
/// `axis` changes; the perpendicular coordinates are preserved.
pub fn scale_1d(
    mesh: &TriMesh,
    factor: f64,
    origin: Vec3,
    axis: Vec3,
) -> Result<TriMesh, GeomError> {
    scale_along_axis(mesh, factor, origin, axis)
}

/// Rhino `Stretch`: stretches `mesh` along `axis` by `factor`,
/// anchored at `origin` (points on the plane through `origin`
/// normal to `axis` stay fixed, points further along the axis move
/// proportionally further). Geometrically the same mapping as
/// [`scale_1d`], exposed under the UDT name whose UI works with a
/// base point and a stretch direction rather than a scale centre.
pub fn stretch_mesh(
    mesh: &TriMesh,
    factor: f64,
    origin: Vec3,
    axis: Vec3,
) -> Result<TriMesh, GeomError> {
    scale_along_axis(mesh, factor, origin, axis)
}

/// Rhino `Scale2D`: scales `mesh` in the two in-plane directions of
/// the construction `plane` by `factor_u` / `factor_v` about the
/// plane origin. The coordinate along the plane normal is
/// preserved, so a flat object stays in its plane.
pub fn scale_2d(
    mesh: &TriMesh,
    factor_u: f64,
    factor_v: f64,
    plane: Plane,
) -> Result<TriMesh, GeomError> {
    check_finite(factor_u, "scale_2d factor_u")?;
    check_finite(factor_v, "scale_2d factor_v")?;
    let (origin, x_axis, y_axis) = plane_frame(&plane)?;
    let normal = x_axis.cross(y_axis);
    Ok(map_mesh(mesh, |p| {
        let rel = p - origin;
        let u = rel.dot(x_axis) * factor_u;
        let v = rel.dot(y_axis) * factor_v;
        let w = rel.dot(normal);
        origin + x_axis.scale(u) + y_axis.scale(v) + normal.scale(w)
    }))
}

/// Rhino `ScaleNU` (non-uniform scale): scales `mesh` about
/// `origin` by three independent world-axis factors
/// (`factors.x`, `factors.y`, `factors.z`). Normals are recomputed
/// from the deformed triangles rather than inverse-transposed, which
/// is exact for the flat/smooth shading used in this crate. A zero
/// factor flattens the mesh onto the corresponding plane through
/// `origin`.
pub fn scale_nu(mesh: &TriMesh, factors: Vec3, origin: Vec3) -> Result<TriMesh, GeomError> {
    check_finite_vec(factors, "scale_nu factors")?;
    check_finite_vec(origin, "scale_nu origin")?;
    Ok(map_mesh(mesh, |p| {
        let d = p - origin;
        origin + Vec3::new(d.x * factors.x, d.y * factors.y, d.z * factors.z)
    }))
}

/// Rhino `Rotate3D`: rotates `mesh` about the axis through `origin`
/// along `axis` by `angle_deg` degrees (right-hand rule). Unlike
/// [`TriMesh::rotate_axis`], which silently ignores a degenerate
/// axis, this reports it as an error.
pub fn rotate_3d(
    mesh: &TriMesh,
    origin: Vec3,
    axis: Vec3,
    angle_deg: f64,
) -> Result<TriMesh, GeomError> {
    check_finite_vec(origin, "rotate_3d origin")?;
    check_finite(angle_deg, "rotate_3d angle_deg")?;
    unit_vector(axis, "rotate_3d axis")?;
    let mut result = mesh.clone();
    result.rotate_axis(origin, axis, angle_deg);
    Ok(result)
}

/// Rhino `Bend`: bends `mesh` into a circular arc in the XY plane.
/// The arc starts at the bounding-box minimum X, the neutral axis is
/// the bounding-box centre line in Y, and the total bend
/// `angle_deg` is spread over the bounding-box X length `L`, giving a
/// neutral radius `R = L / angle(radians)`; a point at arc distance
/// `s` along X and offset `v` from the centre line lands at
/// `(x0 + (R + v)·sin(s/R), yc + (R + v)·cos(s/R) − R, z)`. A zero
/// angle is the identity. Negative angles bend the other way.
/// It is an error if the radius is so small that part of the mesh
/// would fold across the bend axis (`|R| <=` half the Y thickness).
pub fn bend_mesh(mesh: &TriMesh, angle_deg: f64) -> Result<TriMesh, GeomError> {
    check_finite(angle_deg, "bend_mesh angle_deg")?;
    let bbox = mesh.bounding_box();
    if !bbox.is_valid() || mesh.positions.is_empty() {
        return Ok(mesh.clone());
    }
    let theta = angle_deg.to_radians();
    if theta.abs() < EPS {
        return Ok(mesh.clone());
    }
    let size = bbox.size();
    if size.x < EPS {
        return Ok(mesh.clone());
    }
    let radius = size.x / theta;
    let half_thickness = size.y * 0.5;
    if radius.abs() <= half_thickness + EPS {
        return Err(invalid(
            "bend_mesh radius is too small for the mesh thickness in Y".to_string(),
        ));
    }
    let x0 = bbox.min.x;
    let yc = bbox.center().y;
    Ok(map_mesh(mesh, |p| {
        let phi = (p.x - x0) / radius;
        let r = radius + (p.y - yc);
        Vec3::new(x0 + r * phi.sin(), yc + r * phi.cos() - radius, p.z)
    }))
}

/// Rhino `Taper`: tapers `mesh` linearly along Z between its
/// bounding-box bottom and top. The bottom (`z = bbox.min.z`) keeps
/// its XY size (scale 1), the top is scaled by `top_scale` about the
/// vertical axis through the bounding-box centre — `0` collapses the
/// top onto that axis, `2` doubles it, negatives mirror it through
/// the axis. Z coordinates are unchanged. A mesh flat in Z is
/// returned unchanged.
pub fn taper_mesh(mesh: &TriMesh, top_scale: f64) -> Result<TriMesh, GeomError> {
    check_finite(top_scale, "taper_mesh top_scale")?;
    let bbox = mesh.bounding_box();
    if !bbox.is_valid() || mesh.positions.is_empty() {
        return Ok(mesh.clone());
    }
    let size = bbox.size();
    if size.z < EPS {
        return Ok(mesh.clone());
    }
    let center = bbox.center();
    let z_min = bbox.min.z;
    Ok(map_mesh(mesh, |p| {
        let t = ((p.z - z_min) / size.z).clamp(0.0, 1.0);
        let s = 1.0 + (top_scale - 1.0) * t;
        Vec3::new(
            center.x + (p.x - center.x) * s,
            center.y + (p.y - center.y) * s,
            p.z,
        )
    }))
}

/// Rhino `Shear`: shears `mesh` so X and Y offsets grow linearly
/// with height above the bounding-box bottom:
/// `x' = x + shear_x_per_z·(z − z_min)`,
/// `y' = y + shear_y_per_z·(z − z_min)`. The base layer stays fixed;
/// Z is unchanged.
pub fn shear_mesh(
    mesh: &TriMesh,
    shear_x_per_z: f64,
    shear_y_per_z: f64,
) -> Result<TriMesh, GeomError> {
    check_finite(shear_x_per_z, "shear_mesh shear_x_per_z")?;
    check_finite(shear_y_per_z, "shear_mesh shear_y_per_z")?;
    let bbox = mesh.bounding_box();
    if !bbox.is_valid() || mesh.positions.is_empty() {
        return Ok(mesh.clone());
    }
    let z_min = bbox.min.z;
    Ok(map_mesh(mesh, |p| {
        let dz = p.z - z_min;
        Vec3::new(p.x + shear_x_per_z * dz, p.y + shear_y_per_z * dz, p.z)
    }))
}

/// One polyline segment with its arc-length start offset.
struct CurveSeg {
    a: Vec3,
    b: Vec3,
    length: f64,
    start: f64,
}

fn curve_segments(curve: &Curve, what: &str) -> Result<(Vec<CurveSeg>, f64), GeomError> {
    let pts = effective_points(&curve.points, curve.closed);
    if pts.len() < 2 {
        return Err(invalid(format!("{what} curve needs at least 2 points")));
    }
    if pts
        .iter()
        .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
    {
        return Err(invalid(format!("{what} curve points must be finite")));
    }
    let mut segs = Vec::new();
    let mut acc = 0.0;
    let push = |a: Vec3, b: Vec3, segs: &mut Vec<CurveSeg>, acc: &mut f64| {
        let length = a.distance(b);
        segs.push(CurveSeg {
            a,
            b,
            length,
            start: *acc,
        });
        *acc += length;
    };
    for w in pts.windows(2) {
        push(w[0], w[1], &mut segs, &mut acc);
    }
    if curve.closed && pts.len() >= 3 {
        push(*pts.last().unwrap(), pts[0], &mut segs, &mut acc);
    }
    if acc < EPS {
        return Err(invalid(format!("{what} curve has zero length")));
    }
    Ok((segs, acc))
}

/// Point and unit tangent at arc-length `fraction` (clamped to
/// `[0, 1]`) along precomputed segments.
fn point_tangent_at_fraction(segs: &[CurveSeg], total: f64, fraction: f64) -> (Vec3, Vec3) {
    let target = fraction.clamp(0.0, 1.0) * total;
    for seg in segs {
        if seg.length < EPS {
            continue;
        }
        if target <= seg.start + seg.length || seg.start + seg.length >= total {
            let t = ((target - seg.start) / seg.length).clamp(0.0, 1.0);
            return (
                seg.a.lerp(seg.b, t),
                (seg.b - seg.a).scale(1.0 / seg.length),
            );
        }
    }
    let last = segs.iter().rfind(|s| s.length >= EPS).unwrap();
    (last.b, (last.b - last.a).scale(1.0 / last.length))
}

/// Closest point on the segments to `p`, returned with its unit
/// tangent and arc-length fraction (`[0, 1]`).
fn closest_on_curve(segs: &[CurveSeg], total: f64, p: Vec3) -> (Vec3, Vec3, f64) {
    let mut best: Option<(f64, Vec3, Vec3, f64)> = None;
    for seg in segs {
        if seg.length < EPS {
            continue;
        }
        let ab = seg.b - seg.a;
        let t = ((p - seg.a).dot(ab) / (seg.length * seg.length)).clamp(0.0, 1.0);
        let point = seg.a.lerp(seg.b, t);
        let dist2 = p.distance(point).powi(2);
        let fraction = (seg.start + t * seg.length) / total;
        if best.as_ref().is_none_or(|(d, _, _, _)| dist2 < *d) {
            best = Some((dist2, point, ab.scale(1.0 / seg.length), fraction));
        }
    }
    let (_, point, tangent, fraction) = best.expect("segments have positive total length");
    (point, tangent, fraction)
}

/// Rotates `offset` by the rotation taking unit tangent `from` to
/// unit tangent `to` (Rodrigues; opposite tangents rotate 180°
/// about an arbitrary perpendicular, parallel ones are a no-op).
fn rotate_offset(offset: Vec3, from: Vec3, to: Vec3) -> Vec3 {
    let dot = from.dot(to).clamp(-1.0, 1.0);
    if dot > 1.0 - 1e-12 {
        return offset;
    }
    if dot < -1.0 + 1e-12 {
        let helper = if from.dot(Vec3::unit_z()).abs() < 0.9 {
            Vec3::unit_z()
        } else {
            Vec3::unit_x()
        };
        let axis = helper.cross(from).normalize();
        return offset.rotate_axis(axis, std::f64::consts::PI);
    }
    let axis = from.cross(to);
    offset.rotate_axis(axis, dot.acos())
}

/// Rhino `FlowAlongCurve`: flows `mesh` from `baseline` onto
/// `target`. Each vertex is projected to its closest point on the
/// baseline (arc-length fraction `t`); it is then placed at the
/// target point at the same fraction, carrying its offset from the
/// baseline point rotated by the baseline→target tangent rotation.
/// Identical straight baselines/targets therefore give a pure
/// translation, and a 90° target turn rotates the carried offsets.
pub fn flow_along_curve(
    mesh: &TriMesh,
    baseline: &Curve,
    target: &Curve,
) -> Result<TriMesh, GeomError> {
    let (base_segs, base_total) = curve_segments(baseline, "baseline")?;
    let (target_segs, target_total) = curve_segments(target, "target")?;
    Ok(map_mesh(mesh, |p| {
        let (base_point, base_tangent, fraction) = closest_on_curve(&base_segs, base_total, p);
        let (target_point, target_tangent) =
            point_tangent_at_fraction(&target_segs, target_total, fraction);
        target_point + rotate_offset(p - base_point, base_tangent, target_tangent)
    }))
}

fn binomial(n: usize, k: usize) -> f64 {
    let k = k.min(n - k);
    let mut result = 1.0;
    for i in 1..=k {
        result *= (n - k + i) as f64 / i as f64;
    }
    result
}

/// Bernstein basis values `B_i^n(t)` for `i = 0..=n`.
fn bernstein_basis(degree: usize, t: f64) -> Vec<f64> {
    (0..=degree)
        .map(|i| binomial(degree, i) * t.powi(i as i32) * (1.0 - t).powi((degree - i) as i32))
        .collect()
}

/// Rhino `CageEdit` with a free-form deformation (FFD) lattice:
/// displaces `mesh` by a trivariate Bernstein polynomial over an
/// axis-aligned lattice. The lattice spans `lattice_origin` to
/// `lattice_origin + lattice_size` in world X/Y/Z, with polynomial
/// degrees `degrees = (dx, dy, dz)`; `displacements` holds the
/// `(dx+1)·(dy+1)·(dz+1)` control-point offsets in X-major order
/// (`index = i + (dx+1)·(j + (dy+1)·k)` for control point
/// `(i, j, k)`). Inside the lattice a vertex at normalized position
/// `(s, t, u)` moves by `Σ B_i^dx(s)·B_j^dy(t)·B_k^dz(u)·D_ijk`;
/// vertices outside the lattice are unchanged (local effect).
pub fn cage_edit_ffd(
    mesh: &TriMesh,
    lattice_origin: Vec3,
    lattice_size: Vec3,
    degrees: (usize, usize, usize),
    displacements: &[Vec3],
) -> Result<TriMesh, GeomError> {
    check_finite_vec(lattice_origin, "cage_edit_ffd lattice_origin")?;
    check_finite_vec(lattice_size, "cage_edit_ffd lattice_size")?;
    if lattice_size.x < EPS || lattice_size.y < EPS || lattice_size.z < EPS {
        return Err(invalid(
            "cage_edit_ffd lattice_size components must be positive".to_string(),
        ));
    }
    let (dx, dy, dz) = degrees;
    let expected = (dx + 1)
        .checked_mul(dy + 1)
        .and_then(|n| n.checked_mul(dz + 1))
        .ok_or_else(|| invalid("cage_edit_ffd degrees overflow".to_string()))?;
    if displacements.len() != expected {
        return Err(invalid(format!(
            "cage_edit_ffd needs {expected} displacements for degrees {degrees:?}, got {}",
            displacements.len()
        )));
    }
    for d in displacements {
        check_finite_vec(*d, "cage_edit_ffd displacement")?;
    }
    Ok(map_mesh(mesh, |p| {
        let s = (p.x - lattice_origin.x) / lattice_size.x;
        let t = (p.y - lattice_origin.y) / lattice_size.y;
        let u = (p.z - lattice_origin.z) / lattice_size.z;
        if !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) {
            return p;
        }
        let bx = bernstein_basis(dx, s);
        let by = bernstein_basis(dy, t);
        let bz = bernstein_basis(dz, u);
        let mut disp = Vec3::zero();
        for k in 0..=dz {
            for j in 0..=dy {
                for i in 0..=dx {
                    let weight = bx[i] * by[j] * bz[k];
                    if weight.abs() < EPS {
                        continue;
                    }
                    let index = i + (dx + 1) * (j + (dy + 1) * k);
                    disp = disp + displacements[index].scale(weight);
                }
            }
        }
        p + disp
    }))
}

/// Builds an orthonormal frame `(origin, x, y, z)` from three
/// points: `x` along `p1 − p0`, `z` normal to the plane they span,
/// `y = z × x`. Collinear points are an error.
fn frame_from_3pt(points: [Vec3; 3], what: &str) -> Result<(Vec3, Vec3, Vec3, Vec3), GeomError> {
    for p in points {
        check_finite_vec(p, what)?;
    }
    let x_raw = points[1] - points[0];
    let z_raw = x_raw.cross(points[2] - points[0]);
    let x_axis = unit_vector(x_raw, &format!("{what} edge 0->1"))?;
    let z_axis = unit_vector(z_raw, &format!("{what} points must not be collinear"))?;
    let y_axis = z_axis.cross(x_axis);
    Ok((points[0], x_axis, y_axis, z_axis))
}

/// Rhino `Orient3Pt`: repositions `mesh` so that its local
/// coordinates in the `source` frame (origin / +X direction /
/// XY-plane direction through the three source points) are replayed
/// in the `target` frame. The mapping is a rigid rotation plus
/// translation — distances are preserved, so `source[0..3]` land
/// exactly on `target[0..3]` when they are mutually perpendicular
/// unit steps, and in general the source points map to the target
/// frame points with the same local coordinates.
pub fn orient_3pt(
    mesh: &TriMesh,
    source: [Vec3; 3],
    target: [Vec3; 3],
) -> Result<TriMesh, GeomError> {
    let (s_origin, sx, sy, sz) = frame_from_3pt(source, "orient_3pt source points")?;
    let (t_origin, tx, ty, tz) = frame_from_3pt(target, "orient_3pt target points")?;
    Ok(map_mesh(mesh, |p| {
        let rel = p - s_origin;
        let local = Vec3::new(rel.dot(sx), rel.dot(sy), rel.dot(sz));
        t_origin + tx.scale(local.x) + ty.scale(local.y) + tz.scale(local.z)
    }))
}

/// Rhino `ProjectToCPlane`: projects every vertex of `mesh` onto
/// the construction `plane` along the plane normal (the normal
/// coordinate becomes zero; the in-plane coordinates are kept).
pub fn project_to_cplane(mesh: &TriMesh, plane: Plane) -> Result<TriMesh, GeomError> {
    let (origin, x_axis, y_axis) = plane_frame(&plane)?;
    Ok(map_mesh(mesh, |p| {
        let rel = p - origin;
        origin + x_axis.scale(rel.dot(x_axis)) + y_axis.scale(rel.dot(y_axis))
    }))
}

/// Rhino `Align`: translates every mesh in `meshes` so its
/// bounding-box centre coincides with the origin of `plane`
/// (orientation is preserved; meshes without a valid bounding box
/// — empty meshes — pass through unchanged).
pub fn align_meshes(meshes: &[TriMesh], plane: Plane) -> Result<Vec<TriMesh>, GeomError> {
    let (origin, _, _) = plane_frame(&plane)?;
    Ok(meshes
        .iter()
        .map(|mesh| {
            let mut copy = mesh.clone();
            let bbox = mesh.bounding_box();
            if bbox.is_valid() {
                copy.translate(origin - bbox.center());
            }
            copy
        })
        .collect())
}

/// Rhino `Distribute`: translates copies of `meshes` so their
/// bounding-box centres are evenly spaced along the line from
/// `start` to `end`: the first centre lands on `start`, the last on
/// `end`, intermediates are interpolated (a single mesh is centred
/// on `start`). Empty meshes pass through unchanged.
pub fn distribute_meshes(
    meshes: &[TriMesh],
    start: Vec3,
    end: Vec3,
) -> Result<Vec<TriMesh>, GeomError> {
    check_finite_vec(start, "distribute_meshes start")?;
    check_finite_vec(end, "distribute_meshes end")?;
    Ok(meshes
        .iter()
        .enumerate()
        .map(|(i, mesh)| {
            let mut copy = mesh.clone();
            let bbox = mesh.bounding_box();
            if bbox.is_valid() {
                let t = if meshes.len() <= 1 {
                    0.0
                } else {
                    i as f64 / (meshes.len() - 1) as f64
                };
                let target = start.lerp(end, t);
                copy.translate(target - bbox.center());
            }
            copy
        })
        .collect())
}

/// Angle between vectors `a` and `b` in **radians**, in `[0, π]`
/// (bare name = radians, matching the `rotate_z` /
/// `rotate_z_deg` convention of this crate; use
/// `angle_degrees = angle_between(a, b).to_degrees()` for degrees).
/// Zero or non-finite vectors define no direction and yield `0.0`.
pub fn angle_between(a: Vec3, b: Vec3) -> f64 {
    let la = a.length();
    let lb = b.length();
    if !la.is_finite() || !lb.is_finite() || la < EPS || lb < EPS {
        return 0.0;
    }
    (a.dot(b) / (la * lb)).clamp(-1.0, 1.0).acos()
}

/// Area-weighted centroid of the mesh surface: the surface-area
/// mean of the triangle centroids. An empty mesh (or one whose
/// triangles all have zero area) yields the zero vector.
pub fn area_centroid(mesh: &TriMesh) -> Vec3 {
    let mut total_area = 0.0;
    let mut acc = Vec3::zero();
    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() {
            continue;
        }
        let a = Vec3::from_f32(mesh.positions[ia]);
        let b = Vec3::from_f32(mesh.positions[ib]);
        let c = Vec3::from_f32(mesh.positions[ic]);
        let area = (b - a).cross(c - a).length() * 0.5;
        if area < EPS {
            continue;
        }
        total_area += area;
        acc = acc + (a + b + c).scale(area / 3.0);
    }
    if total_area < EPS {
        Vec3::zero()
    } else {
        acc.scale(1.0 / total_area)
    }
}

/// Centroid of the enclosed volume, computed by summing signed
/// tetrahedra from the origin: `Σ det(a,b,c)·(a+b+c)/24` divided by
/// the signed volume `Σ det(a,b,c)/6`. For an open or degenerate
/// mesh whose signed volume is ~0 the result falls back to
/// [`area_centroid`], since a volume centroid is then undefined.
pub fn volume_centroid(mesh: &TriMesh) -> Vec3 {
    let mut signed_volume = 0.0;
    let mut acc = Vec3::zero();
    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() {
            continue;
        }
        let a = Vec3::from_f32(mesh.positions[ia]);
        let b = Vec3::from_f32(mesh.positions[ib]);
        let c = Vec3::from_f32(mesh.positions[ic]);
        let det = a.dot(b.cross(c));
        signed_volume += det / 6.0;
        acc = acc + (a + b + c).scale(det / 24.0);
    }
    if signed_volume.abs() < EPS {
        area_centroid(mesh)
    } else {
        acc.scale(1.0 / signed_volume)
    }
}

/// Structural report for a [`TriMesh`]; see [`mesh_diagnostics`].
#[derive(Debug, Clone, PartialEq)]
pub struct MeshDiagnostics {
    /// Number of stored vertices (`positions.len()`; triangle-soup
    /// meshes repeat shared corners, see [`mesh_diagnostics`]).
    pub vertex_count: usize,
    /// Number of index triples (`indices.len() / 3`), including
    /// degenerate and out-of-range triples.
    pub triangle_count: usize,
    /// Number of distinct welded edges (see [`mesh_diagnostics`]).
    pub unique_edge_count: usize,
    /// Welded edges used by exactly one triangle (open borders).
    pub naked_edges: usize,
    /// Welded edges used by more than two triangles.
    pub non_manifold_edges: usize,
    /// Triangles repeated by welding to a point/segment, with
    /// (near-)zero area, or referencing a missing vertex.
    pub degenerate_triangles: usize,
    /// Total surface area of the (non-degenerate) triangles.
    pub surface_area: f64,
    /// Signed enclosed volume `Σ a·(b×c)/6` (meaningful for closed,
    /// consistently wound meshes).
    pub signed_volume: f64,
    /// Absolute enclosed volume, `|signed_volume|`.
    pub volume: f64,
    /// Area-weighted surface centroid.
    pub area_centroid: Vec3,
    /// Enclosed-volume centroid (falls back to the area centroid for
    /// open meshes).
    pub volume_centroid: Vec3,
    /// Axis-aligned bounding box of the stored vertices.
    pub bounding_box: BoundingBox,
    /// True when the mesh has at least one triangle and every welded
    /// edge is shared by exactly two triangles with no degenerate
    /// triangles — i.e. a closed, manifold surface.
    pub watertight: bool,
}

fn weld_key(p: Vec3) -> (i64, i64, i64) {
    (
        (p.x * 1_000_000.0).round() as i64,
        (p.y * 1_000_000.0).round() as i64,
        (p.z * 1_000_000.0).round() as i64,
    )
}

/// Analyses `mesh` topology and measures. Because this crate's
/// meshes are often triangle soup with duplicated corners per face,
/// vertices are first *welded* by quantized position (1e-6 grid),
/// then edges are counted on the welded indices: an edge used once
/// is naked, used by more than two triangles is non-manifold, and
/// the mesh is `watertight` when it has triangles but no naked or
/// non-manifold edges and no degenerate triangles. Degenerate
/// triangles (repeated welded vertex, near-zero area, or
/// out-of-range index) are counted and excluded from edge counts.
pub fn mesh_diagnostics(mesh: &TriMesh) -> MeshDiagnostics {
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut welded: Vec<u32> = Vec::with_capacity(mesh.positions.len());
    for p in &mesh.positions {
        let key = weld_key(Vec3::from_f32(*p));
        let next = weld.len() as u32;
        welded.push(*weld.entry(key).or_insert(next));
    }

    let triangle_count = mesh.indices.len() / 3;
    let mut degenerate_triangles = 0usize;
    let mut surface_area = 0.0;
    let mut signed_volume = 0.0;
    let mut edge_use: HashMap<(u32, u32), usize> = HashMap::new();
    let add_edge = |u: u32, v: u32, edge_use: &mut HashMap<(u32, u32), usize>| {
        let key = if u < v { (u, v) } else { (v, u) };
        *edge_use.entry(key).or_insert(0) += 1;
    };

    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() {
            degenerate_triangles += 1;
            continue;
        }
        let a = Vec3::from_f32(mesh.positions[ia]);
        let b = Vec3::from_f32(mesh.positions[ib]);
        let c = Vec3::from_f32(mesh.positions[ic]);
        signed_volume += a.dot(b.cross(c)) / 6.0;
        let area = (b - a).cross(c - a).length() * 0.5;
        let (wa, wb, wc) = (welded[ia], welded[ib], welded[ic]);
        if wa == wb || wb == wc || wa == wc || area < EPS {
            degenerate_triangles += 1;
            continue;
        }
        surface_area += area;
        add_edge(wa, wb, &mut edge_use);
        add_edge(wb, wc, &mut edge_use);
        add_edge(wc, wa, &mut edge_use);
    }

    let naked_edges = edge_use.values().filter(|&&n| n == 1).count();
    let non_manifold_edges = edge_use.values().filter(|&&n| n > 2).count();
    let watertight = triangle_count > 0
        && degenerate_triangles == 0
        && naked_edges == 0
        && non_manifold_edges == 0;

    MeshDiagnostics {
        vertex_count: mesh.positions.len(),
        triangle_count,
        unique_edge_count: edge_use.len(),
        naked_edges,
        non_manifold_edges,
        degenerate_triangles,
        surface_area,
        signed_volume,
        volume: signed_volume.abs(),
        area_centroid: area_centroid(mesh),
        volume_centroid: volume_centroid(mesh),
        bounding_box: mesh.bounding_box(),
        watertight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, mesh_volume_and_area};
    use std::f64::consts::{FRAC_PI_2, PI};

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-5, "expected {a} ~= {b}");
    }

    fn vec_approx(actual: Vec3, expected: Vec3) {
        approx(actual.x, expected.x);
        approx(actual.y, expected.y);
        approx(actual.z, expected.z);
    }

    fn at(mesh: &TriMesh, index: usize) -> Vec3 {
        Vec3::from_f32(mesh.positions[index])
    }

    /// Mesh holding bare vertices (no triangles): transforms still
    /// map the points, which keeps expectations exact.
    fn points_mesh(points: &[Vec3]) -> TriMesh {
        let mut mesh = TriMesh::new("Points");
        for p in points {
            mesh.add_vertex(*p);
        }
        mesh
    }

    fn find(mesh: &TriMesh, expected: Vec3) -> bool {
        mesh.positions
            .iter()
            .any(|p| Vec3::from_f32(*p).distance(expected) < 1e-5)
    }

    #[test]
    fn scale_1d_along_axis() {
        let mesh = points_mesh(&[Vec3::new(2.0, 5.0, 1.0), Vec3::new(1.0, 0.0, 0.0)]);
        let scaled = scale_1d(&mesh, 3.0, Vec3::new(1.0, 0.0, 0.0), Vec3::unit_x()).unwrap();
        vec_approx(at(&scaled, 0), Vec3::new(4.0, 5.0, 1.0));
        vec_approx(at(&scaled, 1), Vec3::new(1.0, 0.0, 0.0)); // on the anchor plane

        // Diagonal axis: along (1,1,0)/√2 the point (√2,0,0) has
        // parallel component (√2/2, √2/2, 0) and perpendicular
        // component (√2/2, −√2/2, 0); doubling only the parallel
        // part gives (3√2/2, √2/2, 0).
        let diag = points_mesh(&[Vec3::new(2f64.sqrt(), 0.0, 0.0)]);
        let axis = Vec3::new(1.0, 1.0, 0.0);
        let scaled = scale_1d(&diag, 2.0, Vec3::zero(), axis).unwrap();
        vec_approx(
            at(&scaled, 0),
            Vec3::new(3.0 * 2f64.sqrt() / 2.0, 2f64.sqrt() / 2.0, 0.0),
        );
        // Input untouched.
        vec_approx(at(&diag, 0), Vec3::new(2f64.sqrt(), 0.0, 0.0));
    }

    #[test]
    fn scale_1d_rejects_degenerate_axis_and_nonfinite() {
        let mesh = points_mesh(&[Vec3::zero()]);
        assert!(scale_1d(&mesh, 2.0, Vec3::zero(), Vec3::zero()).is_err());
        assert!(scale_1d(&mesh, f64::NAN, Vec3::zero(), Vec3::unit_x()).is_err());
        assert!(scale_1d(&mesh, 2.0, Vec3::zero(), Vec3::new(f64::INFINITY, 0.0, 0.0)).is_err());
    }

    #[test]
    fn scale_2d_on_xz_plane() {
        // Plane::xz: u along +X, v along +Z, normal -Y. Scaling u by
        // 2 and v by 3 must leave the Y (normal) coordinate alone.
        let mesh = points_mesh(&[Vec3::new(1.0, 5.0, 2.0)]);
        let scaled = scale_2d(&mesh, 2.0, 3.0, Plane::xz()).unwrap();
        vec_approx(at(&scaled, 0), Vec3::new(2.0, 5.0, 6.0));

        // About a raised XY plane: z distance from the plane kept.
        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 5.0), Vec3::unit_z());
        let mesh = points_mesh(&[Vec3::new(1.0, 1.0, 9.0)]);
        let scaled = scale_2d(&mesh, 2.0, 4.0, plane).unwrap();
        vec_approx(at(&scaled, 0), Vec3::new(2.0, 4.0, 9.0));
        assert!(scale_2d(
            &mesh,
            1.0,
            1.0,
            Plane {
                origin: Vec3::zero(),
                x_axis: Vec3::zero(),
                y_axis: Vec3::unit_y(),
                normal: Vec3::unit_z(),
            }
        )
        .is_err());
    }

    #[test]
    fn scale_nu_scales_volume_and_flattens() {
        let unit = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let scaled = scale_nu(&unit, Vec3::new(2.0, 3.0, 4.0), Vec3::zero()).unwrap();
        let (volume, area) = mesh_volume_and_area(&scaled);
        approx(volume, 8.0 * 24.0);
        approx(
            area,
            2.0 * (4.0 * 6.0) + 2.0 * (4.0 * 8.0) + 2.0 * (6.0 * 8.0),
        );
        let bbox = scaled.bounding_box();
        vec_approx(bbox.max, Vec3::new(2.0, 3.0, 4.0));

        // Zero factor in Z flattens onto the anchor plane z = 1.
        let flat = scale_nu(&unit, Vec3::new(1.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)).unwrap();
        assert!(flat.positions.iter().all(|p| (p[2] - 1.0).abs() < 1e-6));
        assert!(scale_nu(&unit, Vec3::new(1.0, f64::NAN, 1.0), Vec3::zero()).is_err());
    }

    #[test]
    fn rotate_3d_about_arbitrary_axis() {
        let mesh = points_mesh(&[Vec3::unit_x(), Vec3::unit_y()]);
        let rotated = rotate_3d(&mesh, Vec3::zero(), Vec3::unit_z(), 90.0).unwrap();
        vec_approx(at(&rotated, 0), Vec3::unit_y());
        vec_approx(at(&rotated, 1), Vec3::new(-1.0, 0.0, 0.0));

        let rotated = rotate_3d(&mesh, Vec3::zero(), Vec3::unit_x(), 90.0).unwrap();
        vec_approx(at(&rotated, 1), Vec3::unit_z());

        // About an offset origin: (2,0,0) around (1,0,0) by 180° -> (0,0,0).
        let mesh = points_mesh(&[Vec3::new(2.0, 0.0, 0.0)]);
        let rotated = rotate_3d(&mesh, Vec3::unit_x(), Vec3::unit_z(), 180.0).unwrap();
        vec_approx(at(&rotated, 0), Vec3::zero());

        assert!(rotate_3d(&mesh, Vec3::zero(), Vec3::zero(), 45.0).is_err());
        assert!(rotate_3d(&mesh, Vec3::zero(), Vec3::unit_z(), f64::INFINITY).is_err());
    }

    #[test]
    fn bend_mesh_curves_points_onto_arc() {
        // Triangle spanning x in [0, 2]; bending 90° over length 2
        // gives neutral radius R = 2 / (π/2) = 4/π. The far corner
        // (2,0,1) (arc distance 2, on the neutral axis) lands at
        // (R, -R, 1) relative to the start (0,0).
        let mut mesh = TriMesh::new("Bend");
        mesh.add_triangle(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 1.0),
        );
        mesh.compute_flat_normals();
        let bent = bend_mesh(&mesh, 90.0).unwrap();
        let r = 4.0 / PI;
        assert!(
            find(&bent, Vec3::new(r, -r, 1.0)),
            "bent far corner missing"
        );
        assert!(find(&bent, Vec3::zero()), "bend start must stay fixed");

        // Zero angle is the identity, including normals.
        let same = bend_mesh(&mesh, 0.0).unwrap();
        assert_eq!(same.positions, mesh.positions);
    }

    #[test]
    fn bend_mesh_rejects_too_tight_radius() {
        // 2 mm long in X but 100 mm thick in Y bent by 180° needs
        // R = 2/π << half thickness: must fold, so it is an error.
        let thick = make_box(2.0, 100.0, 2.0, Vec3::zero());
        assert!(bend_mesh(&thick, 180.0).is_err());
        assert!(bend_mesh(&thick, f64::NAN).is_err());
    }

    #[test]
    fn taper_mesh_scales_top_only() {
        let mesh = points_mesh(&[
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(-1.0, -1.0, 2.0),
            Vec3::new(1.0, 1.0, 2.0),
        ]);
        // top_scale 0 collapses the top layer onto the centre axis.
        let tapered = taper_mesh(&mesh, 0.0).unwrap();
        vec_approx(at(&tapered, 0), Vec3::new(-1.0, -1.0, 0.0));
        vec_approx(at(&tapered, 2), Vec3::new(0.0, 0.0, 2.0));
        vec_approx(at(&tapered, 3), Vec3::new(0.0, 0.0, 2.0));

        // top_scale 2 doubles the top layer; mid-height would halve.
        let tapered = taper_mesh(&mesh, 2.0).unwrap();
        vec_approx(at(&tapered, 3), Vec3::new(2.0, 2.0, 2.0));
        vec_approx(at(&tapered, 1), Vec3::new(1.0, 1.0, 0.0));
        assert!(taper_mesh(&mesh, f64::NAN).is_err());
    }

    #[test]
    fn stretch_mesh_anchors_at_origin() {
        let mesh = points_mesh(&[Vec3::new(3.0, 1.0, 0.0), Vec3::new(1.0, 9.0, 0.0)]);
        let stretched = stretch_mesh(&mesh, 3.0, Vec3::unit_x(), Vec3::unit_x()).unwrap();
        vec_approx(at(&stretched, 0), Vec3::new(7.0, 1.0, 0.0));
        vec_approx(at(&stretched, 1), Vec3::new(1.0, 9.0, 0.0));
        assert!(stretch_mesh(&mesh, 2.0, Vec3::zero(), Vec3::zero()).is_err());
    }

    #[test]
    fn shear_mesh_offsets_grow_with_height() {
        let mesh = points_mesh(&[Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 2.0)]);
        let sheared = shear_mesh(&mesh, 0.5, -0.25).unwrap();
        vec_approx(at(&sheared, 0), Vec3::new(1.0, 0.0, 0.0)); // base fixed
        vec_approx(at(&sheared, 1), Vec3::new(2.0, -0.5, 2.0));
        assert!(shear_mesh(&mesh, f64::INFINITY, 0.0).is_err());
    }

    #[test]
    fn flow_along_curve_translates_and_rotates_offsets() {
        let baseline = Curve::line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0));
        // Pure translation: same direction, shifted target.
        let shifted = Curve::line(Vec3::new(100.0, 0.0, 0.0), Vec3::new(110.0, 0.0, 0.0));
        let mesh = points_mesh(&[Vec3::new(5.0, 1.0, 0.0)]);
        let flowed = flow_along_curve(&mesh, &baseline, &shifted).unwrap();
        vec_approx(at(&flowed, 0), Vec3::new(105.0, 1.0, 0.0));

        // Target turns +90° about Z: the (0,1,0) offset carried at
        // the baseline midpoint rotates to (-1,0,0) around (0,5,0).
        let turned = Curve::line(Vec3::zero(), Vec3::new(0.0, 10.0, 0.0));
        let flowed = flow_along_curve(&mesh, &baseline, &turned).unwrap();
        vec_approx(at(&flowed, 0), Vec3::new(-1.0, 5.0, 0.0));

        // A point on the baseline start lands on the target start.
        let mesh = points_mesh(&[Vec3::new(0.0, 2.0, 0.0), Vec3::new(10.0, 0.0, 3.0)]);
        let flowed = flow_along_curve(&mesh, &baseline, &turned).unwrap();
        vec_approx(at(&flowed, 0), Vec3::new(-2.0, 0.0, 0.0));
        vec_approx(at(&flowed, 1), Vec3::new(0.0, 10.0, 3.0));
    }

    #[test]
    fn flow_along_curve_rejects_degenerate_curves() {
        let mesh = points_mesh(&[Vec3::zero()]);
        let good = Curve::line(Vec3::zero(), Vec3::unit_x());
        let point = Curve::line(Vec3::zero(), Vec3::zero());
        let empty = Curve {
            points: Vec::new(),
            closed: false,
            kind: crate::CurveKind::Polyline,
        };
        assert!(flow_along_curve(&mesh, &point, &good).is_err());
        assert!(flow_along_curve(&mesh, &good, &point).is_err());
        assert!(flow_along_curve(&mesh, &empty, &good).is_err());
    }

    #[test]
    fn cage_edit_ffd_uniform_and_gradient() {
        // Degree (1,0,0): displacement lerps from (0,0,0) at x=0 to
        // (2,0,0) at x=2 (Bernstein weights 1-s and s).
        let mesh = points_mesh(&[
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
            Vec3::new(2.0, 1.0, 1.0),
            Vec3::new(3.0, 1.0, 1.0), // outside the lattice
        ]);
        let disps = [Vec3::zero(), Vec3::new(2.0, 0.0, 0.0)];
        let deformed = cage_edit_ffd(
            &mesh,
            Vec3::zero(),
            Vec3::new(2.0, 2.0, 2.0),
            (1, 0, 0),
            &disps,
        )
        .unwrap();
        vec_approx(at(&deformed, 0), Vec3::new(2.0, 1.0, 1.0));
        vec_approx(at(&deformed, 1), Vec3::new(0.0, 1.0, 1.0));
        vec_approx(at(&deformed, 2), Vec3::new(4.0, 1.0, 1.0));
        vec_approx(at(&deformed, 3), Vec3::new(3.0, 1.0, 1.0)); // unchanged

        // Uniform control offsets move every interior point equally
        // (Bernstein weights sum to 1).
        let uniform = vec![Vec3::new(0.0, 0.0, 1.0); 8];
        let mesh = points_mesh(&[Vec3::new(1.0, 1.0, 1.0)]);
        let deformed = cage_edit_ffd(
            &mesh,
            Vec3::zero(),
            Vec3::new(2.0, 2.0, 2.0),
            (1, 1, 1),
            &uniform,
        )
        .unwrap();
        vec_approx(at(&deformed, 0), Vec3::new(1.0, 1.0, 2.0));
    }

    #[test]
    fn cage_edit_ffd_quadratic_peak() {
        // Degree 2 in X with only the middle control point lifted:
        // at s = 0.5 the weights are (1/4, 1/2, 1/4), so the centre
        // rises by half the middle offset; at s = 0 nothing moves.
        let mesh = points_mesh(&[Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0)]);
        let disps = [Vec3::zero(), Vec3::new(0.0, 0.0, 2.0), Vec3::zero()];
        let deformed = cage_edit_ffd(
            &mesh,
            Vec3::zero(),
            Vec3::new(2.0, 2.0, 2.0),
            (2, 0, 0),
            &disps,
        )
        .unwrap();
        vec_approx(at(&deformed, 0), Vec3::new(1.0, 0.0, 1.0));
        vec_approx(at(&deformed, 1), Vec3::zero());
    }

    #[test]
    fn cage_edit_ffd_rejects_bad_lattice_data() {
        let mesh = points_mesh(&[Vec3::zero()]);
        // Wrong displacement count for degree (1,1,1) (needs 8).
        assert!(cage_edit_ffd(
            &mesh,
            Vec3::zero(),
            Vec3::new(1.0, 1.0, 1.0),
            (1, 1, 1),
            &[Vec3::zero(); 7],
        )
        .is_err());
        // Non-positive lattice size.
        assert!(cage_edit_ffd(
            &mesh,
            Vec3::zero(),
            Vec3::new(1.0, 0.0, 1.0),
            (0, 0, 0),
            &[Vec3::zero()],
        )
        .is_err());
        // Non-finite displacement.
        assert!(cage_edit_ffd(
            &mesh,
            Vec3::zero(),
            Vec3::new(1.0, 1.0, 1.0),
            (0, 0, 0),
            &[Vec3::new(f64::NAN, 0.0, 0.0)],
        )
        .is_err());
    }

    #[test]
    fn orient_3pt_replays_local_coordinates() {
        // Source frame = world XY at the origin. Target frame:
        // origin (10,0,0), +X toward +Y, plane spanned toward -X,
        // so local (1,1,0) lands at (10,0,0) + (0,1,0) + (-1,0,0).
        let mesh = points_mesh(&[
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::unit_y(),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 2.0),
        ]);
        let oriented = orient_3pt(
            &mesh,
            [Vec3::zero(), Vec3::unit_x(), Vec3::unit_y()],
            [
                Vec3::new(10.0, 0.0, 0.0),
                Vec3::new(10.0, 1.0, 0.0),
                Vec3::new(9.0, 0.0, 0.0),
            ],
        )
        .unwrap();
        vec_approx(at(&oriented, 0), Vec3::new(10.0, 0.0, 0.0));
        vec_approx(at(&oriented, 1), Vec3::new(10.0, 1.0, 0.0));
        vec_approx(at(&oriented, 2), Vec3::new(9.0, 0.0, 0.0));
        vec_approx(at(&oriented, 3), Vec3::new(9.0, 1.0, 0.0));
        // Local +Z stays +Z in the target frame.
        vec_approx(at(&oriented, 4), Vec3::new(10.0, 0.0, 2.0));
    }

    #[test]
    fn orient_3pt_rejects_collinear_points() {
        let mesh = points_mesh(&[Vec3::zero()]);
        let straight = [Vec3::zero(), Vec3::unit_x(), Vec3::new(2.0, 0.0, 0.0)];
        let good = [Vec3::zero(), Vec3::unit_x(), Vec3::unit_y()];
        assert!(orient_3pt(&mesh, straight, good).is_err());
        assert!(orient_3pt(&mesh, good, straight).is_err());
    }

    #[test]
    fn project_to_cplane_flattens_along_normal() {
        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 5.0), Vec3::unit_z());
        let mesh = points_mesh(&[Vec3::new(1.0, 2.0, 99.0), Vec3::new(-3.0, 4.0, -7.0)]);
        let projected = project_to_cplane(&mesh, plane).unwrap();
        vec_approx(at(&projected, 0), Vec3::new(1.0, 2.0, 5.0));
        vec_approx(at(&projected, 1), Vec3::new(-3.0, 4.0, 5.0));

        // Onto the XZ plane: the Y coordinate is dropped.
        let projected = project_to_cplane(&mesh, Plane::xz()).unwrap();
        vec_approx(at(&projected, 0), Vec3::new(1.0, 0.0, 99.0));

        let degenerate = Plane {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_x(), // parallel to x_axis
            normal: Vec3::unit_z(),
        };
        assert!(project_to_cplane(&mesh, degenerate).is_err());
    }

    #[test]
    fn align_meshes_centres_on_plane_origin() {
        let plane = Plane::from_origin_normal(Vec3::new(100.0, 0.0, 7.0), Vec3::unit_z());
        let meshes = vec![
            make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 5.0, 5.0)),
            make_box(4.0, 2.0, 2.0, Vec3::new(-10.0, 3.0, 0.0)),
        ];
        let aligned = align_meshes(&meshes, plane).unwrap();
        assert_eq!(aligned.len(), 2);
        for mesh in &aligned {
            vec_approx(mesh.bounding_box().center(), Vec3::new(100.0, 0.0, 7.0));
        }
        // Sizes preserved (pure translation).
        vec_approx(aligned[1].bounding_box().size(), Vec3::new(4.0, 2.0, 2.0));
        assert!(align_meshes(&[], plane).unwrap().is_empty());
    }

    #[test]
    fn distribute_meshes_spaces_centres_evenly() {
        let meshes = vec![
            make_box(2.0, 2.0, 2.0, Vec3::zero()),
            make_box(2.0, 2.0, 2.0, Vec3::new(50.0, 0.0, 0.0)),
            make_box(4.0, 2.0, 2.0, Vec3::new(-30.0, 9.0, 0.0)),
        ];
        let distributed =
            distribute_meshes(&meshes, Vec3::zero(), Vec3::new(10.0, 0.0, 0.0)).unwrap();
        assert_eq!(distributed.len(), 3);
        vec_approx(distributed[0].bounding_box().center(), Vec3::zero());
        vec_approx(
            distributed[1].bounding_box().center(),
            Vec3::new(5.0, 0.0, 0.0),
        );
        vec_approx(
            distributed[2].bounding_box().center(),
            Vec3::new(10.0, 0.0, 0.0),
        );

        // A single mesh is centred on `start`.
        let single =
            distribute_meshes(&meshes[..1], Vec3::new(3.0, 4.0, 5.0), Vec3::zero()).unwrap();
        vec_approx(single[0].bounding_box().center(), Vec3::new(3.0, 4.0, 5.0));
        assert!(distribute_meshes(&meshes, Vec3::zero(), Vec3::new(f64::NAN, 0.0, 0.0)).is_err());
        assert!(distribute_meshes(&[], Vec3::zero(), Vec3::unit_x())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn angle_between_special_cases() {
        approx(angle_between(Vec3::unit_x(), Vec3::unit_x()), 0.0);
        approx(angle_between(Vec3::unit_x(), Vec3::unit_y()), FRAC_PI_2);
        approx(angle_between(Vec3::unit_x(), Vec3::new(-1.0, 0.0, 0.0)), PI);
        approx(
            angle_between(Vec3::unit_x(), Vec3::new(1.0, 1.0, 0.0)),
            PI / 4.0,
        );
        // Scale-invariant, and degenerate inputs yield 0.
        approx(angle_between(Vec3::new(0.0, 5.0, 0.0), Vec3::unit_y()), 0.0);
        approx(angle_between(Vec3::zero(), Vec3::unit_y()), 0.0);
        approx(
            angle_between(Vec3::new(f64::NAN, 0.0, 0.0), Vec3::unit_y()),
            0.0,
        );
    }

    #[test]
    fn area_and_volume_centroids_of_box() {
        let unit = make_box(2.0, 3.0, 4.0, Vec3::new(10.0, 20.0, 30.0));
        vec_approx(area_centroid(&unit), Vec3::new(10.0, 20.0, 30.0));
        vec_approx(volume_centroid(&unit), Vec3::new(10.0, 20.0, 30.0));

        // A single right triangle: area centroid is its vertex mean.
        let mut tri = TriMesh::new("Tri");
        tri.add_triangle(
            Vec3::zero(),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(0.0, 3.0, 0.0),
        );
        vec_approx(area_centroid(&tri), Vec3::new(1.0, 1.0, 0.0));
        // Open mesh: volume centroid falls back to the area centroid.
        vec_approx(volume_centroid(&tri), Vec3::new(1.0, 1.0, 0.0));
        vec_approx(area_centroid(&TriMesh::new("Empty")), Vec3::zero());
        vec_approx(volume_centroid(&TriMesh::new("Empty")), Vec3::zero());
    }

    #[test]
    fn diagnostics_watertight_box() {
        let unit = make_box(2.0, 3.0, 4.0, Vec3::zero());
        let diag = mesh_diagnostics(&unit);
        assert_eq!(diag.vertex_count, 24);
        assert_eq!(diag.triangle_count, 12);
        // Welded soup: 12 cube edges + 6 face diagonals.
        assert_eq!(diag.unique_edge_count, 18);
        assert_eq!(diag.naked_edges, 0);
        assert_eq!(diag.non_manifold_edges, 0);
        assert_eq!(diag.degenerate_triangles, 0);
        assert!(diag.watertight);
        approx(diag.surface_area, 52.0);
        approx(diag.signed_volume, 24.0);
        approx(diag.volume, 24.0);
        vec_approx(diag.bounding_box.min, Vec3::new(-1.0, -1.5, -2.0));
        vec_approx(diag.area_centroid, Vec3::zero());
        vec_approx(diag.volume_centroid, Vec3::zero());
    }

    #[test]
    fn diagnostics_open_and_degenerate_mesh() {
        // One good triangle plus one collinear (degenerate) triangle.
        let mut mesh = TriMesh::new("Open");
        mesh.add_triangle(
            Vec3::zero(),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(0.0, 4.0, 0.0),
        );
        mesh.add_triangle(
            Vec3::zero(),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
        );
        let diag = mesh_diagnostics(&mesh);
        assert_eq!(diag.triangle_count, 2);
        assert_eq!(diag.degenerate_triangles, 1);
        assert_eq!(diag.naked_edges, 3);
        assert_eq!(diag.non_manifold_edges, 0);
        assert!(!diag.watertight);
        approx(diag.surface_area, 6.0);
    }

    #[test]
    fn diagnostics_non_manifold_edge() {
        // Three triangles sharing the welded edge (0,0,0)-(1,0,0).
        let a = Vec3::zero();
        let b = Vec3::unit_x();
        let mut mesh = TriMesh::new("Fan");
        mesh.add_triangle(a, b, Vec3::new(0.0, 1.0, 0.0));
        mesh.add_triangle(b, a, Vec3::new(0.0, 0.0, 1.0));
        mesh.add_triangle(a, b, Vec3::new(0.0, -1.0, 0.0));
        let diag = mesh_diagnostics(&mesh);
        assert_eq!(diag.non_manifold_edges, 1);
        // Each triangle contributes two unshared edges.
        assert_eq!(diag.naked_edges, 6);
        assert!(!diag.watertight);
    }

    #[test]
    fn diagnostics_empty_mesh() {
        let diag = mesh_diagnostics(&TriMesh::new("Empty"));
        assert_eq!(diag.vertex_count, 0);
        assert_eq!(diag.triangle_count, 0);
        assert_eq!(diag.unique_edge_count, 0);
        assert_eq!(diag.naked_edges, 0);
        assert_eq!(diag.non_manifold_edges, 0);
        assert_eq!(diag.degenerate_triangles, 0);
        assert!(!diag.watertight);
        approx(diag.surface_area, 0.0);
        approx(diag.volume, 0.0);
        assert!(!diag.bounding_box.is_valid());
    }

    #[test]
    fn transforms_on_empty_mesh_are_noops() {
        let empty = TriMesh::new("Empty");
        assert!(scale_1d(&empty, 2.0, Vec3::zero(), Vec3::unit_x())
            .unwrap()
            .positions
            .is_empty());
        assert!(bend_mesh(&empty, 90.0).unwrap().positions.is_empty());
        assert!(taper_mesh(&empty, 0.5).unwrap().positions.is_empty());
        assert!(shear_mesh(&empty, 1.0, 1.0).unwrap().positions.is_empty());
        let baseline = Curve::line(Vec3::zero(), Vec3::unit_x());
        assert!(flow_along_curve(&empty, &baseline, &baseline)
            .unwrap()
            .positions
            .is_empty());
        // Invalid parameters are still reported for empty meshes.
        assert!(scale_1d(&empty, 2.0, Vec3::zero(), Vec3::zero()).is_err());
    }

    #[test]
    fn deformed_meshes_keep_unit_normals() {
        let unit = make_box(2.0, 3.0, 4.0, Vec3::zero());
        let deformed = [
            bend_mesh(&unit, 45.0).unwrap(),
            taper_mesh(&unit, 0.25).unwrap(),
            shear_mesh(&unit, 0.3, -0.2).unwrap(),
            scale_nu(&unit, Vec3::new(2.0, 0.5, 1.5), Vec3::zero()).unwrap(),
        ];
        for mesh in &deformed {
            assert_eq!(mesh.normals.len(), mesh.positions.len());
            assert_eq!(mesh.triangle_count(), 12);
            for n in &mesh.normals {
                let len = Vec3::from_f32(*n).length();
                assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
            }
        }
        // Wireframe edges are mapped too (still 24 points for a box).
        assert_eq!(deformed[0].edges.len(), unit.edges.len());
    }
}
