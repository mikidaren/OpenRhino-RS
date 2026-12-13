//! Pure-Rust B-Rep mass properties, differential surface curvature and
//! plane splitting (Q-14A).
//!
//! * [`brep_mass_properties`] tessellates a [`BrepSolid`] at the
//!   caller's `u_steps x v_steps` resolution and evaluates the enclosed
//!   volume, surface area, centroid and centroidal inertia diagonal
//!   exactly for that polyhedral shell (divergence theorem over
//!   tetrahedra against the origin).  Planar faces are therefore exact
//!   at any resolution; curved faces converge with resolution.
//! * [`nurbs_surface_gaussian_mean_curvature`] returns
//!   `(K, H, k1, k2)` from the exact first/second partial derivatives
//!   (`NurbsSurface::second_derivatives`), with the mixed partial
//!   `S_uv` obtained by a three-point stencil on the analytic `S_u`.
//! * [`brep_split_with_plane`] cuts a solid by a plane: the shell is
//!   tessellated, every triangle is clipped against the half-spaces,
//!   and the section polygon on the plane is fanned into a cap face
//!   for each piece.  The pieces are rebuilt as B-Rep solids whose
//!   faces are exact degree-1 planar NURBS patches trimmed to the
//!   clipped triangles.  `front` is the positive side of `plane`
//!   (signed distance `>= 0`).  The cap is the fan of the section
//!   polygon about its centroid, which is exact for convex sections
//!   and star-shaped sections (boxes, cylinders, spheres).

use crate::brep::{BrepFace, BrepSolid};
use crate::surface::NurbsSurface;
use crate::{ControlPoint, NurbsError, NurbsResult};
use openrhino_geom::{Plane, TriMesh, Vec3};

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

// ---------------------------------------------------------------------------
// Mass properties
// ---------------------------------------------------------------------------

/// Mass properties of a B-Rep solid at unit density.
///
/// `inertia_diagonal` holds the centroidal moments of inertia about
/// the global axes, `(Ix, Iy, Iz)` with `Ix = ∫(y- cy)² + (z- cz)² dV`
/// and cyclically, where `(cx, cy, cz)` is `centroid`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrepMassProperties {
    /// Total surface area of the (tessellated) shell.
    pub area: f64,
    /// Signed-then-normalised enclosed volume (positive).
    pub volume: f64,
    /// Volume centroid.
    pub centroid: Vec3,
    /// Centroidal inertia diagonal `(Ix, Iy, Iz)` about global axes.
    pub inertia_diagonal: Vec3,
    /// Minimum corner of the tessellation bounding box.
    pub bbox_min: Vec3,
    /// Maximum corner of the tessellation bounding box.
    pub bbox_max: Vec3,
}

/// Mesh triangles as `f64` points, skipping out-of-range indices.
fn mesh_triangles(mesh: &TriMesh) -> Vec<[Vec3; 3]> {
    let mut triangles = Vec::with_capacity(mesh.indices.len() / 3);
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a < mesh.positions.len() && b < mesh.positions.len() && c < mesh.positions.len() {
            triangles.push([
                Vec3::from_f32(mesh.positions[a]),
                Vec3::from_f32(mesh.positions[b]),
                Vec3::from_f32(mesh.positions[c]),
            ]);
        }
    }
    triangles
}

/// Mass properties of an arbitrary triangle mesh (closed shell
/// assumed for a meaningful volume/centroid/inertia).
pub fn tri_mesh_mass_properties(mesh: &TriMesh) -> BrepMassProperties {
    let mut bbox_min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut bbox_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for point in &mesh.positions {
        let p = Vec3::from_f32(*point);
        bbox_min = Vec3::new(bbox_min.x.min(p.x), bbox_min.y.min(p.y), bbox_min.z.min(p.z));
        bbox_max = Vec3::new(bbox_max.x.max(p.x), bbox_max.y.max(p.y), bbox_max.z.max(p.z));
    }
    if mesh.positions.is_empty() {
        bbox_min = Vec3::zero();
        bbox_max = Vec3::zero();
    }

    let mut area = 0.0f64;
    let mut volume = 0.0f64;
    let mut first = Vec3::zero(); // ∫ r dV
    let mut second = [0.0f64; 3]; // ∫ x² dV, ∫ y² dV, ∫ z² dV
    for [a, b, c] in mesh_triangles(mesh) {
        area += b.sub(a).cross(c.sub(a)).length() * 0.5;
        // Tetrahedron (origin, a, b, c): signed volume and its moments.
        // ∫_tet x_c^2 dV = V * (Σ v_c² + (Σ v_c)²) / 20 over its four
        // vertices (the origin vertex contributes zeros).
        let tet_volume = a.dot(b.cross(c)) / 6.0;
        volume += tet_volume;
        first = first.add(a.add(b.add(c)).scale(tet_volume * 0.25));
        let coords = [
            [a.x, b.x, c.x],
            [a.y, b.y, c.y],
            [a.z, b.z, c.z],
        ];
        for (axis, values) in coords.iter().enumerate() {
            let sum: f64 = values.iter().sum();
            let sum_sq: f64 = values.iter().map(|v| v * v).sum();
            second[axis] += tet_volume * (sum_sq + sum * sum) / 20.0;
        }
    }

    // Normalise the sign so inward-wound shells still report a
    // positive volume; the centroid ratio is sign-invariant.
    if volume < 0.0 {
        volume = -volume;
        first = first.scale(-1.0);
        for value in &mut second {
            *value = -*value;
        }
    }

    let centroid = if volume > 0.0 {
        first.scale(1.0 / volume)
    } else if mesh.positions.is_empty() {
        Vec3::zero()
    } else {
        (bbox_min + bbox_max).scale(0.5)
    };

    let inertia_diagonal = if volume > 0.0 {
        let ix_origin = second[1] + second[2];
        let iy_origin = second[0] + second[2];
        let iz_origin = second[0] + second[1];
        Vec3::new(
            (ix_origin - volume * (centroid.y * centroid.y + centroid.z * centroid.z)).max(0.0),
            (iy_origin - volume * (centroid.x * centroid.x + centroid.z * centroid.z)).max(0.0),
            (iz_origin - volume * (centroid.x * centroid.x + centroid.y * centroid.y)).max(0.0),
        )
    } else {
        Vec3::zero()
    };

    BrepMassProperties {
        area,
        volume,
        centroid,
        inertia_diagonal,
        bbox_min,
        bbox_max,
    }
}

/// Mass properties of `solid`, tessellated at `u_steps x v_steps` per
/// face (each clamped to at least 1). Nonempty open joins and invalid
/// shells retain area and bounds but have no volume-dependent properties.
/// For quantity takeoff use BrepSolid::check_shell, not this mesh estimate.
pub fn brep_mass_properties(solid: &BrepSolid, u_steps: usize, v_steps: usize) -> BrepMassProperties {
    let mesh = solid.tessellate(u_steps.max(1), v_steps.max(1));
    let mut props = tri_mesh_mass_properties(&mesh);
    if !solid.faces.is_empty()
        && (!solid.closed || matches!(solid.check_shell(1e-9), crate::brep::ShellCheck::Invalid { .. }))
    {
        props.volume = f64::NAN;
        props.centroid = Vec3::new(f64::NAN, f64::NAN, f64::NAN);
        props.inertia_diagonal = props.centroid;
    }
    props
}

// ---------------------------------------------------------------------------
// Differential curvature
// ---------------------------------------------------------------------------

fn clamp_param(value: f64, domain: (f64, f64)) -> f64 {
    let (lo, hi) = domain;
    if !lo.is_finite() || !hi.is_finite() || hi < lo {
        return if value.is_finite() { value } else { 0.0 };
    }
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        0.5 * (lo + hi)
    }
}

fn fd_step(domain: (f64, f64)) -> f64 {
    let span = domain.1 - domain.0;
    if span.is_finite() && span > 0.0 {
        1.0e-4_f64.min(0.25 * span)
    } else {
        0.0
    }
}

/// Mixed partial `S_uv` by a three-point stencil on the analytic
/// `S_u` along `v` (one-sided at the `v` domain edges).
fn mixed_partial(surface: &NurbsSurface, u: f64, v: f64) -> Vec3 {
    let domain_v = surface.domain_v();
    let h = fd_step(domain_v);
    if !(h > 0.0) {
        return Vec3::zero();
    }
    let su_at = |vv: f64| surface.derivatives(u, vv).1;
    if v - h < domain_v.0 {
        (su_at(v).scale(-3.0) + su_at(v + h).scale(4.0) - su_at(v + 2.0 * h))
            .scale(1.0 / (2.0 * h))
    } else if v + h > domain_v.1 {
        (su_at(v).scale(3.0) - su_at(v - h).scale(4.0) + su_at(v - 2.0 * h))
            .scale(1.0 / (2.0 * h))
    } else {
        (su_at(v + h) - su_at(v - h)).scale(1.0 / (2.0 * h))
    }
}

/// Gaussian curvature `K`, mean curvature `H` and principal
/// curvatures `k1 >= k2` of `surface` at parameter `(u, v)`, returned
/// as `(K, H, k1, k2)`.
///
/// With `n = normalize(S_u x S_v)`, first form
/// `(E, F, G) = (S_u·S_u, S_u·S_v, S_v·S_v)` and second form
/// `(L, M, N) = (S_uu·n, S_uv·n, S_vv·n)`:
///
/// `K = (L N - M²) / (E G - F²)`,
/// `H = (E N - 2 F M + G L) / (2 (E G - F²))`,
/// `k1, k2 = H ± sqrt(max(H² - K, 0))`.
///
/// `u`/`v` are clamped to the surface domains.  At a degenerate
/// parameter (vanishing first-form determinant, e.g. a sphere pole)
/// all four values are zero.  The sign of `H`, `k1`, `k2` follows the
/// surface orientation; `K` is orientation-independent.
pub fn nurbs_surface_gaussian_mean_curvature(
    surface: &NurbsSurface,
    u: f64,
    v: f64,
) -> (f64, f64, f64, f64) {
    let uc = clamp_param(u, surface.domain_u());
    let vc = clamp_param(v, surface.domain_v());
    let (_, su, sv, suu, svv) = surface.second_derivatives(uc, vc);
    let suv = mixed_partial(surface, uc, vc);

    let normal = su.cross(sv).normalize();
    if normal == Vec3::zero() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let e = su.dot(su);
    let f = su.dot(sv);
    let g = sv.dot(sv);
    let det = e * g - f * f;
    if !det.is_finite() || !e.is_finite() || !g.is_finite() || det <= e * g * 1e-14 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let l = suu.dot(normal);
    let m = suv.dot(normal);
    let n = svv.dot(normal);
    let gaussian = (l * n - m * m) / det;
    let mean = (e * n - 2.0 * f * m + g * l) / (2.0 * det);
    if !gaussian.is_finite() || !mean.is_finite() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let disc = (mean * mean - gaussian).max(0.0).sqrt();
    (gaussian, mean, mean + disc, mean - disc)
}

// ---------------------------------------------------------------------------
// Plane split
// ---------------------------------------------------------------------------

fn validated_plane_normal(plane: &Plane) -> NurbsResult<Vec3> {
    if !finite_vec(plane.origin) || !finite_vec(plane.normal) {
        return Err(invalid("split plane origin and normal must be finite"));
    }
    let normal = plane.normal.normalize();
    if normal == Vec3::zero() {
        return Err(invalid("split plane normal must be non-zero"));
    }
    Ok(normal)
}

fn signed_distance(point: Vec3, origin: Vec3, normal: Vec3) -> f64 {
    point.sub(origin).dot(normal)
}

/// Sutherland-Hodgman clip of a convex polygon against the half-space
/// where `distance >= 0` (or `<= 0` when `keep_positive` is false).
fn clip_polygon(polygon: &[Vec3], distances: &[f64], keep_positive: bool) -> Vec<Vec3> {
    if polygon.is_empty() {
        return Vec::new();
    }
    let inside = |d: f64| if keep_positive { d >= 0.0 } else { d <= 0.0 };
    let mut out: Vec<Vec3> = Vec::with_capacity(polygon.len() + 1);
    let count = polygon.len();
    for i in 0..count {
        let current = polygon[i];
        let previous = polygon[(i + count - 1) % count];
        let d_current = distances[i];
        let d_previous = distances[(i + count - 1) % count];
        let current_in = inside(d_current);
        let previous_in = inside(d_previous);
        if current_in != previous_in {
            let t = d_previous / (d_previous - d_current);
            out.push(previous.lerp(current, t));
        }
        if current_in {
            out.push(current);
        }
    }
    out
}

fn mesh_from_triangles(name: &str, triangles: &[[Vec3; 3]]) -> TriMesh {
    let mut mesh = TriMesh::new(name);
    for [a, b, c] in triangles {
        mesh.add_triangle(*a, *b, *c);
    }
    if !triangles.is_empty() {
        mesh.compute_smooth_normals();
    }
    mesh
}

/// Splits a triangle mesh by `plane` into `(front, back)` meshes,
/// where `front` lies on the positive side of the plane normal.
/// A planar cap fans the section polygon when the plane cuts the
/// shell; when the plane misses, one piece is the whole mesh and the
/// other is empty.
pub fn split_tri_mesh_with_plane(mesh: &TriMesh, plane: &Plane) -> NurbsResult<(TriMesh, TriMesh)> {
    let normal = validated_plane_normal(plane)?;
    let triangles = mesh_triangles(mesh);
    if triangles.is_empty() {
        return Err(invalid("cannot split an empty mesh"));
    }

    let mut front: Vec<[Vec3; 3]> = Vec::new();
    let mut back: Vec<[Vec3; 3]> = Vec::new();
    let mut on_plane: Vec<Vec3> = Vec::new();
    let mut min_distance = f64::INFINITY;
    let mut max_distance = f64::NEG_INFINITY;

    for tri in &triangles {
        let distances: Vec<f64> = tri
            .iter()
            .map(|p| signed_distance(*p, plane.origin, normal))
            .collect();
        for d in &distances {
            min_distance = min_distance.min(*d);
            max_distance = max_distance.max(*d);
        }
        // Section points: vertices on the plane and edge crossings.
        for i in 0..3 {
            let a = tri[i];
            let b = tri[(i + 1) % 3];
            let (da, db) = (distances[i], distances[(i + 1) % 3]);
            if da == 0.0 {
                on_plane.push(a);
            } else if da * db < 0.0 {
                on_plane.push(a.lerp(b, da / (da - db)));
            }
        }
        for keep_positive in [true, false] {
            let clipped = clip_polygon(tri, &distances, keep_positive);
            if clipped.len() < 3 {
                continue;
            }
            let target = if keep_positive { &mut front } else { &mut back };
            for i in 1..clipped.len() - 1 {
                target.push([clipped[0], clipped[i], clipped[i + 1]]);
            }
        }
    }

    let front_name = format!("{} Front", mesh.name);
    let back_name = format!("{} Back", mesh.name);
    let tolerance = 1e-9 * (1.0 + max_distance.abs().max(min_distance.abs()));
    let cuts = min_distance < -tolerance && max_distance > tolerance;
    if !cuts {
        if max_distance <= tolerance {
            return Ok((
                TriMesh::new(front_name),
                mesh_from_triangles(&back_name, &back),
            ));
        }
        return Ok((
            mesh_from_triangles(&front_name, &front),
            TriMesh::new(back_name),
        ));
    }

    // Cap: dedupe section points, sort CCW about the plane normal
    // around their centroid, and fan.  The front piece's cap faces
    // -normal, the back piece's cap faces +normal.
    let scale = on_plane
        .iter()
        .map(|p| p.length())
        .fold(1.0_f64, f64::max);
    let dedupe_eps = 1e-6 * scale;
    let mut section: Vec<Vec3> = Vec::new();
    for point in on_plane {
        if section.iter().all(|p| p.distance(point) > dedupe_eps) {
            section.push(point);
        }
    }
    if section.len() >= 3 {
        let mut centroid = Vec3::zero();
        for point in &section {
            centroid = centroid.add(*point);
        }
        centroid = centroid.scale(1.0 / section.len() as f64);
        // Orthonormal in-plane axes, CCW about `normal`.
        let mut x_axis = plane.x_axis.sub(normal.scale(plane.x_axis.dot(normal)));
        if x_axis.length() < 1e-12 {
            let helper = if normal.y.abs() < 0.9 {
                Vec3::unit_y()
            } else {
                Vec3::unit_x()
            };
            x_axis = helper.sub(normal.scale(helper.dot(normal)));
        }
        let x_axis = x_axis.normalize();
        let y_axis = normal.cross(x_axis);
        section.sort_by(|a, b| {
            let angle = |p: &Vec3| {
                let d = p.sub(centroid);
                d.dot(y_axis).atan2(d.dot(x_axis))
            };
            angle(a).total_cmp(&angle(b))
        });
        let count = section.len();
        for i in 0..count {
            let a = section[i];
            let b = section[(i + 1) % count];
            back.push([centroid, a, b]);
            front.push([centroid, b, a]);
        }
    }

    Ok((
        mesh_from_triangles(&front_name, &front),
        mesh_from_triangles(&back_name, &back),
    ))
}

/// One exact planar triangle as a trimmed degree-1 NURBS face whose
/// surface normal follows the `(a, b, c)` winding.
fn triangle_face(a: Vec3, b: Vec3, c: Vec3) -> NurbsResult<BrepFace> {
    let surface = NurbsSurface {
        degree_u: 1,
        degree_v: 1,
        knots_u: vec![0.0, 0.0, 1.0, 1.0],
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        num_u: 2,
        num_v: 2,
        control_points: vec![
            ControlPoint { pos: a, weight: 1.0 },
            ControlPoint { pos: c, weight: 1.0 },
            ControlPoint { pos: b, weight: 1.0 },
            ControlPoint {
                pos: b.add(c).sub(a),
                weight: 1.0,
            },
        ],
    };
    BrepFace::from_uv_loops(
        surface,
        vec![vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]],
        false,
    )
}

fn brep_from_mesh(mesh: &TriMesh, name: &str, closed: bool) -> NurbsResult<BrepSolid> {
    let mut faces = Vec::new();
    for [a, b, c] in mesh_triangles(mesh) {
        if b.sub(a).cross(c.sub(a)).length() <= 1e-14 {
            continue;
        }
        faces.push(triangle_face(a, b, c)?);
    }
    let is_closed = closed && !faces.is_empty();
    Ok(BrepSolid {
        name: name.to_string(),
        faces,
        closed: is_closed,
    })
}

/// Splits `solid` by `plane` into `(front, back)` B-Rep solids, where
/// `front` lies on the positive side of the plane normal.  The shell
/// is tessellated at 24x24 per face, clipped triangle-by-triangle,
/// and capped on the plane (see module docs); planar faces and
/// sections are exact, curved faces follow the tessellation.
pub fn brep_split_with_plane(solid: &BrepSolid, plane: &Plane) -> NurbsResult<(BrepSolid, BrepSolid)> {
    validated_plane_normal(plane)?;
    if solid.faces.is_empty() {
        return Err(invalid("cannot split a B-Rep solid with no faces"));
    }
    let mesh = solid.tessellate(24, 24);
    let (front_mesh, back_mesh) = split_tri_mesh_with_plane(&mesh, plane)?;
    let front_name = format!("{} Front", solid.name);
    let back_name = format!("{} Back", solid.name);
    let front = brep_from_mesh(&front_mesh, &front_name, solid.closed)?;
    let back = brep_from_mesh(&back_mesh, &back_name, solid.closed)?;
    Ok((front, back))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::{make_box, Plane, Vec3};

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() < tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        let diff = actual.distance(expected);
        assert!(
            diff < tol,
            "expected {actual:?} ~= {expected:?} (diff {diff}, tol {tol})"
        );
    }

    fn box_234(center: Vec3) -> BrepSolid {
        BrepSolid::box_solid(center, 2.0, 3.0, 4.0)
    }

    // -- mass properties ------------------------------------------------

    #[test]
    fn box_volume_and_area_are_exact() {
        let props = brep_mass_properties(&box_234(Vec3::zero()), 4, 4);
        approx(props.volume, 24.0, 1e-9);
        approx(props.area, 2.0 * (2.0 * 3.0 + 2.0 * 4.0 + 3.0 * 4.0), 1e-9);
    }

    #[test]
    fn box_centroid_is_at_center() {
        let props = brep_mass_properties(&box_234(Vec3::new(5.0, -3.0, 2.0)), 3, 5);
        vec_approx(props.centroid, Vec3::new(5.0, -3.0, 2.0), 1e-9);
    }

    #[test]
    fn box_inertia_about_centroid_matches_formula() {
        // (w, d, h) = (2, 3, 4), V = 24:
        // Ix = V (d² + h²)/12 = 50, Iy = V (w² + h²)/12 = 40,
        // Iz = V (w² + d²)/12 = 26, independent of the centre.
        for center in [Vec3::zero(), Vec3::new(5.0, -3.0, 2.0)] {
            let props = brep_mass_properties(&box_234(center), 4, 4);
            vec_approx(props.inertia_diagonal, Vec3::new(50.0, 40.0, 26.0), 1e-6);
        }
    }

    #[test]
    fn box_bbox_spans_the_solid() {
        let props = brep_mass_properties(&box_234(Vec3::new(1.0, 1.0, 1.0)), 2, 2);
        vec_approx(props.bbox_min, Vec3::new(0.0, -0.5, -1.0), 1e-9);
        vec_approx(props.bbox_max, Vec3::new(2.0, 2.5, 3.0), 1e-9);
    }

    #[test]
    fn sphere_mass_properties_approximate_analytic() {
        let radius = 2.0;
        let solid = BrepSolid::sphere(Vec3::zero(), radius);
        let props = brep_mass_properties(&solid, 48, 48);
        let expected_volume = 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3);
        let expected_area = 4.0 * std::f64::consts::PI * radius * radius;
        assert!(
            (props.volume - expected_volume).abs() < 0.02 * expected_volume,
            "volume {} vs {expected_volume}",
            props.volume
        );
        assert!(
            (props.area - expected_area).abs() < 0.02 * expected_area,
            "area {} vs {expected_area}",
            props.area
        );
        vec_approx(props.centroid, Vec3::zero(), 0.05);
        // Solid sphere: I = (2/5) M R² about any centroidal axis.
        let expected_inertia = 0.4 * expected_volume * radius * radius;
        assert!(
            (props.inertia_diagonal.x - expected_inertia).abs() < 0.05 * expected_inertia,
            "Ix {} vs {expected_inertia}",
            props.inertia_diagonal.x
        );
    }

    #[test]
    fn cylinder_mass_properties_approximate_analytic() {
        let (radius, height) = (2.0, 5.0);
        let solid = BrepSolid::cylinder(Vec3::zero(), radius, height);
        // Both directions need many steps: on the lateral face `u` is
        // the (straight) profile and `v` is the revolution angle,
        // while on the caps `u` is the circumferential direction and
        // `v` is radial.  With only 8 steps around, the lateral shell
        // is an octagon (~10% low in volume) regardless of `u_steps`.
        let props = brep_mass_properties(&solid, 48, 48);
        let expected_volume = std::f64::consts::PI * radius * radius * height;
        let expected_area = 2.0 * std::f64::consts::PI * radius * (height + radius);
        assert!(
            (props.volume - expected_volume).abs() < 0.01 * expected_volume,
            "volume {} vs {expected_volume}",
            props.volume
        );
        assert!(
            (props.area - expected_area).abs() < 0.01 * expected_area,
            "area {} vs {expected_area}",
            props.area
        );
        vec_approx(props.centroid, Vec3::new(0.0, 0.0, height * 0.5), 0.05);
    }

    #[test]
    fn tri_mesh_mass_properties_of_box_mesh() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0));
        let props = tri_mesh_mass_properties(&mesh);
        approx(props.volume, 8.0, 1e-5);
        approx(props.area, 24.0, 1e-5);
        vec_approx(props.centroid, Vec3::new(1.0, 0.0, 0.0), 1e-5);
        // Cube 2x2x2, V = 8: I = V (2² + 2²)/12 = 16/3 per axis.
        vec_approx(
            props.inertia_diagonal,
            Vec3::new(16.0 / 3.0, 16.0 / 3.0, 16.0 / 3.0),
            1e-4,
        );
    }

    #[test]
    fn empty_solid_has_zero_mass_properties() {
        let solid = BrepSolid {
            name: "Empty".to_string(),
            faces: Vec::new(),
            closed: false,
        };
        let props = brep_mass_properties(&solid, 4, 4);
        approx(props.volume, 0.0, 1e-12);
        approx(props.area, 0.0, 1e-12);
        vec_approx(props.centroid, Vec3::zero(), 1e-12);
        vec_approx(props.inertia_diagonal, Vec3::zero(), 1e-12);
    }

    // -- curvature --------------------------------------------------------

    #[test]
    fn plane_curvature_is_zero_everywhere() {
        let plane = NurbsSurface::plane(Plane::xy(), 4.0, 3.0);
        for &(u, v) in &[(0.5, 0.5), (0.0, 0.0), (1.0, 1.0), (0.25, 0.75)] {
            let (k, h, k1, k2) = nurbs_surface_gaussian_mean_curvature(&plane, u, v);
            approx(k, 0.0, 1e-12);
            approx(h, 0.0, 1e-12);
            approx(k1, 0.0, 1e-12);
            approx(k2, 0.0, 1e-12);
        }
    }

    #[test]
    fn sphere_curvature_matches_analytic() {
        let radius = 2.0;
        let solid = BrepSolid::sphere(Vec3::zero(), radius);
        let surface = &solid.faces[0].surface;
        for &(u, v) in &[(0.5, 0.5), (0.3, 0.4), (0.7, 0.2)] {
            let (k, h, k1, k2) = nurbs_surface_gaussian_mean_curvature(surface, u, v);
            approx(k, 1.0 / (radius * radius), 1e-3);
            approx(h.abs(), 1.0 / radius, 1e-3);
            approx(k1.abs(), 1.0 / radius, 2e-3);
            approx(k2.abs(), 1.0 / radius, 2e-3);
            approx(k1 * k2, k, 1e-9);
            approx(k1 + k2, 2.0 * h, 1e-12);
        }
    }

    #[test]
    fn cylinder_curvature_is_developable() {
        let radius = 2.0;
        let solid = BrepSolid::cylinder(Vec3::zero(), radius, 5.0);
        let surface = &solid.faces[0].surface;
        for &(u, v) in &[(0.5, 0.5), (0.25, 0.3), (0.8, 0.6)] {
            let (k, h, k1, k2) = nurbs_surface_gaussian_mean_curvature(surface, u, v);
            approx(k, 0.0, 1e-9);
            approx(h.abs(), 1.0 / (2.0 * radius), 1e-6);
            let (hi, lo) = (k1.max(k2), k1.min(k2));
            approx(hi.abs(), 0.0, 1e-6);
            approx(lo.abs(), 1.0 / radius, 1e-6);
        }
    }

    #[test]
    fn sphere_pole_curvature_is_reported_zero() {
        let solid = BrepSolid::sphere(Vec3::zero(), 2.0);
        let surface = &solid.faces[0].surface;
        let (k, h, k1, k2) = nurbs_surface_gaussian_mean_curvature(surface, 0.0, 0.5);
        approx(k, 0.0, 1e-12);
        approx(h, 0.0, 1e-12);
        approx(k1, 0.0, 1e-12);
        approx(k2, 0.0, 1e-12);
    }

    // -- plane split ------------------------------------------------------

    #[test]
    fn split_box_at_midplane_halves_volume() {
        let solid = box_234(Vec3::zero());
        let plane = Plane::from_origin_normal(Vec3::zero(), Vec3::unit_z());
        let (front, back) = brep_split_with_plane(&solid, &plane).unwrap();
        assert!(front.closed && back.closed);
        let front_props = brep_mass_properties(&front, 4, 4);
        let back_props = brep_mass_properties(&back, 4, 4);
        approx(front_props.volume, 12.0, 1e-6);
        approx(back_props.volume, 12.0, 1e-6);
        approx(front_props.volume + back_props.volume, 24.0, 1e-6);
        approx(front_props.centroid.z, 1.0, 1e-6);
        approx(back_props.centroid.z, -1.0, 1e-6);
        approx(front_props.bbox_min.z, 0.0, 1e-6);
        approx(front_props.bbox_max.z, 2.0, 1e-6);
        approx(back_props.bbox_min.z, -2.0, 1e-6);
        approx(back_props.bbox_max.z, 0.0, 1e-6);
    }

    #[test]
    fn split_box_at_offset_plane_sizes_pieces() {
        let solid = box_234(Vec3::zero());
        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 1.0), Vec3::unit_z());
        let (front, back) = brep_split_with_plane(&solid, &plane).unwrap();
        approx(brep_mass_properties(&front, 4, 4).volume, 6.0, 1e-6);
        approx(brep_mass_properties(&back, 4, 4).volume, 18.0, 1e-6);
    }

    #[test]
    fn split_plane_that_misses_leaves_empty_piece() {
        let solid = box_234(Vec3::zero());
        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 10.0), Vec3::unit_z());
        let (front, back) = brep_split_with_plane(&solid, &plane).unwrap();
        assert!(front.faces.is_empty());
        assert!(!front.closed);
        approx(brep_mass_properties(&back, 4, 4).volume, 24.0, 1e-6);
    }

    #[test]
    fn split_sphere_at_equator_halves_volume() {
        let radius = 2.0;
        let solid = BrepSolid::sphere(Vec3::zero(), radius);
        let plane = Plane::from_origin_normal(Vec3::zero(), Vec3::unit_z());
        let (front, back) = brep_split_with_plane(&solid, &plane).unwrap();
        let front_volume = brep_mass_properties(&front, 16, 16).volume;
        let back_volume = brep_mass_properties(&back, 16, 16).volume;
        let expected_half = 2.0 / 3.0 * std::f64::consts::PI * radius.powi(3);
        assert!(
            (front_volume - expected_half).abs() < 0.03 * expected_half,
            "front {front_volume} vs {expected_half}"
        );
        assert!(
            (back_volume - expected_half).abs() < 0.03 * expected_half,
            "back {back_volume} vs {expected_half}"
        );
        let total = brep_mass_properties(&solid, 48, 48).volume;
        assert!(
            (front_volume + back_volume - total).abs() < 0.03 * total,
            "pieces {} vs whole {total}",
            front_volume + back_volume
        );
        assert!(brep_mass_properties(&front, 16, 16).centroid.z > 0.0);
        assert!(brep_mass_properties(&back, 16, 16).centroid.z < 0.0);
    }

    #[test]
    fn split_rejects_degenerate_inputs() {
        let solid = box_234(Vec3::zero());
        let flat = Plane {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::zero(),
        };
        assert!(brep_split_with_plane(&solid, &flat).is_err());
        let empty = BrepSolid {
            name: "Empty".to_string(),
            faces: Vec::new(),
            closed: false,
        };
        let plane = Plane::from_origin_normal(Vec3::zero(), Vec3::unit_z());
        assert!(brep_split_with_plane(&empty, &plane).is_err());
        assert!(split_tri_mesh_with_plane(&TriMesh::new(""), &plane).is_err());
    }

    #[test]
    fn split_mesh_box_halves_and_caps() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 0.5), Vec3::unit_z());
        let (front, back) = split_tri_mesh_with_plane(&mesh, &plane).unwrap();
        approx(tri_mesh_mass_properties(&front).volume, 2.0, 1e-5);
        approx(tri_mesh_mass_properties(&back).volume, 6.0, 1e-5);
    }
}
