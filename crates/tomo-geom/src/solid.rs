//! Solid construction: primitives, sweeps, arrays and mesh surgery.
//!
//! Every constructor returns a [`TriMesh`] with unit normals and, where
//! meaningful, wireframe `edges` describing the feature curves.

use crate::curve::effective_points;
use crate::mesh::TriMesh;
use crate::{Curve, Vec3};

/// Twice the oriented area vector. Anchor each cross product at the
/// first vertex so survey offsets do not cancel the profile area.
fn polygon_normal(points: &[Vec3]) -> Vec3 {
    let Some((&origin, rest)) = points.split_first() else {
        return Vec3::zero();
    };
    rest.windows(2).fold(Vec3::zero(), |normal, edge| {
        normal + (edge[0] - origin).cross(edge[1] - origin)
    })
}

fn profile_points(curve: &Curve) -> Vec<Vec3> {
    effective_points(&curve.points, curve.closed)
}

fn segment_pairs(count: usize, closed_loop: bool) -> Vec<(usize, usize)> {
    if count < 2 {
        return Vec::new();
    }
    let mut pairs: Vec<(usize, usize)> = (0..count - 1).map(|i| (i, i + 1)).collect();
    if closed_loop && count >= 3 {
        pairs.push((count - 1, 0));
    }
    pairs
}

fn add_ring_edges(mesh: &mut TriMesh, ring: &[Vec3], closed_loop: bool) {
    for (i, j) in segment_pairs(ring.len(), closed_loop) {
        mesh.add_edge(ring[i], ring[j]);
    }
}

/// Fan-triangulates a planar convex-ish ring. `flip` reverses the
/// winding (used for the opposite cap / reversed profile orientation).
fn add_fan(mesh: &mut TriMesh, ring: &[Vec3], center_offset: Vec3, flip: bool) {
    if ring.len() < 3 {
        return;
    }
    let center = ring
        .iter()
        .fold(Vec3::zero(), |acc, p| acc + *p)
        .scale(1.0 / ring.len() as f64);
    let center = center + center_offset;
    let lifted: Vec<Vec3> = ring.iter().map(|p| *p + center_offset).collect();
    for i in 0..ring.len() {
        let a = lifted[i];
        let b = lifted[(i + 1) % ring.len()];
        if flip {
            mesh.add_triangle(center, b, a);
        } else {
            mesh.add_triangle(center, a, b);
        }
    }
}

/// Centered box: `[-w/2, w/2] x [-d/2, d/2] x [-h/2, h/2]` around
/// `center`, flat shaded with exactly 12 sharp edges.
pub fn make_box(width: f64, depth: f64, height: f64, center: Vec3) -> TriMesh {
    let (hw, hd, hh) = (width * 0.5, depth * 0.5, height * 0.5);
    let c = [
        center + Vec3::new(-hw, -hd, -hh), // 0
        center + Vec3::new(hw, -hd, -hh),  // 1
        center + Vec3::new(hw, hd, -hh),   // 2
        center + Vec3::new(-hw, hd, -hh),  // 3
        center + Vec3::new(-hw, -hd, hh),  // 4
        center + Vec3::new(hw, -hd, hh),   // 5
        center + Vec3::new(hw, hd, hh),    // 6
        center + Vec3::new(-hw, hd, hh),   // 7
    ];

    let mut mesh = TriMesh::new("Box");
    // Outward-facing faces (counter-clockwise seen from outside).
    mesh.add_quad(c[0], c[3], c[2], c[1]); // bottom (-Z)
    mesh.add_quad(c[4], c[5], c[6], c[7]); // top (+Z)
    mesh.add_quad(c[0], c[1], c[5], c[4]); // front (-Y)
    mesh.add_quad(c[2], c[3], c[7], c[6]); // back (+Y)
    mesh.add_quad(c[0], c[4], c[7], c[3]); // left (-X)
    mesh.add_quad(c[1], c[2], c[6], c[5]); // right (+X)

    for (a, b) in [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ] {
        mesh.add_edge(c[a], c[b]);
    }
    mesh.compute_flat_normals();
    mesh
}

/// Cylinder with base center `base_center` (base at its Z, top at
/// `base_center.z + height`), smooth sides, flat caps, rim edges and a
/// vertical seam edge.
pub fn make_cylinder(radius: f64, height: f64, segments: usize, base_center: Vec3) -> TriMesh {
    let segments = segments.max(3);
    let radius = radius.max(0.0);
    let point = |angle: f64, z: f64| {
        Vec3::new(
            base_center.x + radius * angle.cos(),
            base_center.y + radius * angle.sin(),
            z,
        )
    };
    let bottom_z = base_center.z;
    let top_z = base_center.z + height;

    let mut mesh = TriMesh::new("Cylinder");
    let mut side_bottom = Vec::with_capacity(segments);
    let mut side_top = Vec::with_capacity(segments);
    let mut cap_bottom_rim = Vec::with_capacity(segments);
    let mut cap_top_rim = Vec::with_capacity(segments);
    for j in 0..segments {
        let angle = 2.0 * std::f64::consts::PI * j as f64 / segments as f64;
        side_bottom.push(mesh.add_vertex(point(angle, bottom_z)));
        side_top.push(mesh.add_vertex(point(angle, top_z)));
        cap_bottom_rim.push(mesh.add_vertex(point(angle, bottom_z)));
        cap_top_rim.push(mesh.add_vertex(point(angle, top_z)));
    }
    let bottom_center = mesh.add_vertex(Vec3::new(base_center.x, base_center.y, bottom_z));
    let top_center = mesh.add_vertex(Vec3::new(base_center.x, base_center.y, top_z));

    for j in 0..segments {
        let next = (j + 1) % segments;
        // Side (outward).
        mesh.add_triangle_indices(side_bottom[j], side_bottom[next], side_top[next]);
        mesh.add_triangle_indices(side_bottom[j], side_top[next], side_top[j]);
        // Bottom cap (-Z) and top cap (+Z).
        mesh.add_triangle_indices(bottom_center, cap_bottom_rim[next], cap_bottom_rim[j]);
        mesh.add_triangle_indices(top_center, cap_top_rim[j], cap_top_rim[next]);
    }

    // Rim edges plus the seam at angle 0.
    for j in 0..segments {
        let next = (j + 1) % segments;
        let a0 = 2.0 * std::f64::consts::PI * j as f64 / segments as f64;
        let a1 = 2.0 * std::f64::consts::PI * next as f64 / segments as f64;
        mesh.add_edge(point(a0, bottom_z), point(a1, bottom_z));
        mesh.add_edge(point(a0, top_z), point(a1, top_z));
    }
    mesh.add_edge(point(0.0, bottom_z), point(0.0, top_z));

    mesh.compute_smooth_normals();
    mesh
}

/// UV sphere with meridian and equator wireframe edges.
pub fn make_sphere(radius: f64, u_segments: usize, v_segments: usize, center: Vec3) -> TriMesh {
    let u = u_segments.max(3);
    let v = v_segments.max(2);
    let radius = radius.max(0.0);

    let mut mesh = TriMesh::new("Sphere");
    let south = mesh.add_vertex(center + Vec3::new(0.0, 0.0, -radius));
    let north = mesh.add_vertex(center + Vec3::new(0.0, 0.0, radius));

    // Latitude rings between the poles (for v == 2 this is the equator).
    let mut rings: Vec<Vec<u32>> = Vec::new();
    let mut ring_points: Vec<Vec<Vec3>> = Vec::new();
    for i in 1..v {
        let phi = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / v as f64;
        let ring_radius = radius * phi.cos();
        let z = center.z + radius * phi.sin();
        let mut indices = Vec::with_capacity(u);
        let mut points = Vec::with_capacity(u);
        for j in 0..u {
            let theta = 2.0 * std::f64::consts::PI * j as f64 / u as f64;
            let p = Vec3::new(
                center.x + ring_radius * theta.cos(),
                center.y + ring_radius * theta.sin(),
                z,
            );
            points.push(p);
            indices.push(mesh.add_vertex(p));
        }
        rings.push(indices);
        ring_points.push(points);
    }

    // Bottom fan (south pole -> first ring), outward winding.
    if let Some(first) = rings.first() {
        for j in 0..u {
            let next = (j + 1) % u;
            mesh.add_triangle_indices(south, first[next], first[j]);
        }
    }
    // Middle bands.
    for band in 0..rings.len().saturating_sub(1) {
        let lower = &rings[band];
        let upper = &rings[band + 1];
        for j in 0..u {
            let next = (j + 1) % u;
            mesh.add_triangle_indices(lower[j], lower[next], upper[next]);
            mesh.add_triangle_indices(lower[j], upper[next], upper[j]);
        }
    }
    // Top fan (last ring -> north pole).
    if let Some(last) = rings.last() {
        for j in 0..u {
            let next = (j + 1) % u;
            mesh.add_triangle_indices(north, last[j], last[next]);
        }
    }

    // Meridian edges: pole -> ... -> pole for every longitude.
    let south_point = center + Vec3::new(0.0, 0.0, -radius);
    let north_point = center + Vec3::new(0.0, 0.0, radius);
    for j in 0..u {
        let mut previous = south_point;
        for ring in &ring_points {
            let p = ring[j];
            mesh.add_edge(previous, p);
            previous = p;
        }
        mesh.add_edge(previous, north_point);
    }
    // Equator edge loop.
    let equator: Vec<Vec3> = (0..u)
        .map(|j| {
            let theta = 2.0 * std::f64::consts::PI * j as f64 / u as f64;
            Vec3::new(
                center.x + radius * theta.cos(),
                center.y + radius * theta.sin(),
                center.z,
            )
        })
        .collect();
    add_ring_edges(&mut mesh, &equator, true);

    mesh.compute_smooth_normals();
    mesh
}

/// Cone with base center `base_center` (base circle at its Z, apex at
/// `base_center.z + height`), a smooth conical side, a flat bottom cap,
/// base rim edges and four silhouette edges from the cardinal base
/// points to the apex.
pub fn make_cone(radius: f64, height: f64, segments: usize, base_center: Vec3) -> TriMesh {
    let segments = segments.max(3);
    let radius = radius.max(0.0);
    let bottom_z = base_center.z;
    let top_z = base_center.z + height;
    let point = |angle: f64| {
        Vec3::new(
            base_center.x + radius * angle.cos(),
            base_center.y + radius * angle.sin(),
            bottom_z,
        )
    };
    let apex_point = Vec3::new(base_center.x, base_center.y, top_z);

    let mut mesh = TriMesh::new("Cone");
    let mut side_base = Vec::with_capacity(segments);
    let mut cap_rim = Vec::with_capacity(segments);
    for j in 0..segments {
        let angle = 2.0 * std::f64::consts::PI * j as f64 / segments as f64;
        side_base.push(mesh.add_vertex(point(angle)));
        cap_rim.push(mesh.add_vertex(point(angle)));
    }
    let apex = mesh.add_vertex(apex_point);
    let bottom_center = mesh.add_vertex(Vec3::new(base_center.x, base_center.y, bottom_z));

    for j in 0..segments {
        let next = (j + 1) % segments;
        // Conical side (outward) and bottom cap (-Z).
        mesh.add_triangle_indices(side_base[j], side_base[next], apex);
        mesh.add_triangle_indices(bottom_center, cap_rim[next], cap_rim[j]);
    }

    // Base rim edges plus the four cardinal silhouette edges.
    for j in 0..segments {
        let next = (j + 1) % segments;
        let a0 = 2.0 * std::f64::consts::PI * j as f64 / segments as f64;
        let a1 = 2.0 * std::f64::consts::PI * next as f64 / segments as f64;
        mesh.add_edge(point(a0), point(a1));
    }
    for k in 0..4 {
        let angle = std::f64::consts::FRAC_PI_2 * k as f64;
        mesh.add_edge(point(angle), apex_point);
    }

    mesh.compute_smooth_normals();
    mesh
}

/// Torus around the Z axis through `center` (`major_radius` to the tube
/// center circle, `minor_radius` the tube radius), with smooth normals
/// and major/minor isocurve wireframe rings.
pub fn make_torus(
    major_radius: f64,
    minor_radius: f64,
    u_segments: usize,
    v_segments: usize,
    center: Vec3,
) -> TriMesh {
    let u_segments = u_segments.max(3);
    let v_segments = v_segments.max(3);
    let major_radius = major_radius.max(0.0);
    let minor_radius = minor_radius.max(0.0);
    let point = |u: f64, v: f64| {
        let ring_radius = major_radius + minor_radius * v.cos();
        Vec3::new(
            center.x + ring_radius * u.cos(),
            center.y + ring_radius * u.sin(),
            center.z + minor_radius * v.sin(),
        )
    };

    let mut mesh = TriMesh::new("Torus");
    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(u_segments);
    let mut points_grid: Vec<Vec<Vec3>> = Vec::with_capacity(u_segments);
    for i in 0..u_segments {
        let u = 2.0 * std::f64::consts::PI * i as f64 / u_segments as f64;
        let mut indices = Vec::with_capacity(v_segments);
        let mut points = Vec::with_capacity(v_segments);
        for j in 0..v_segments {
            let v = 2.0 * std::f64::consts::PI * j as f64 / v_segments as f64;
            let p = point(u, v);
            points.push(p);
            indices.push(mesh.add_vertex(p));
        }
        grid.push(indices);
        points_grid.push(points);
    }

    for i in 0..u_segments {
        let next_i = (i + 1) % u_segments;
        for j in 0..v_segments {
            let next_j = (j + 1) % v_segments;
            let a = grid[i][j];
            let b = grid[next_i][j];
            let c = grid[next_i][next_j];
            let d = grid[i][next_j];
            mesh.add_triangle_indices(a, b, c);
            mesh.add_triangle_indices(a, c, d);
        }
    }

    // Minor rings (fixed u) and major rings (fixed v).
    for ring in &points_grid {
        add_ring_edges(&mut mesh, ring, true);
    }
    for j in 0..v_segments {
        let ring: Vec<Vec3> = (0..u_segments).map(|i| points_grid[i][j]).collect();
        add_ring_edges(&mut mesh, &ring, true);
    }

    mesh.compute_smooth_normals();
    mesh
}

/// Clean rectangular planar surface in the XY plane at `center`, with
/// +Z normals and the four border edges.
pub fn make_plane_surface(width: f64, depth: f64, center: Vec3) -> TriMesh {
    let width = width.max(0.0);
    let depth = depth.max(0.0);
    let (hw, hd) = (width * 0.5, depth * 0.5);
    let corners = [
        center + Vec3::new(-hw, -hd, 0.0),
        center + Vec3::new(hw, -hd, 0.0),
        center + Vec3::new(hw, hd, 0.0),
        center + Vec3::new(-hw, hd, 0.0),
    ];

    let mut mesh = TriMesh::new("Plane");
    let c0 = mesh.add_vertex(corners[0]);
    let c1 = mesh.add_vertex(corners[1]);
    let c2 = mesh.add_vertex(corners[2]);
    let c3 = mesh.add_vertex(corners[3]);
    mesh.add_triangle_indices(c0, c1, c2);
    mesh.add_triangle_indices(c0, c2, c3);

    for i in 0..4 {
        mesh.add_edge(corners[i], corners[(i + 1) % 4]);
    }

    mesh.compute_flat_normals();
    mesh
}

/// Extrudes a profile curve along `direction`. Closed profiles get fan
/// caps when `cap` is true. Side winding follows the profile
/// orientation relative to the extrusion direction.
pub fn extrude_curve(curve: &Curve, direction: Vec3, cap: bool) -> TriMesh {
    let mut mesh = TriMesh::new("Extrude");
    let pts = profile_points(curve);
    let closed_loop = curve.closed && pts.len() >= 3;
    if pts.len() < 2 {
        return mesh;
    }

    let flip = closed_loop && polygon_normal(&pts).dot(direction) < 0.0;
    let pairs = segment_pairs(pts.len(), closed_loop);
    for &(i, j) in &pairs {
        let (a, b) = (pts[i], pts[j]);
        if flip {
            mesh.add_quad(a, a + direction, b + direction, b);
        } else {
            mesh.add_quad(a, b, b + direction, a + direction);
        }
    }

    if closed_loop && cap {
        // add_fan(flip = false) emits triangles whose normal follows the
        // profile's polygon normal; the top cap must face along
        // `direction`, the bottom cap against it.
        add_fan(&mut mesh, &pts, direction, flip);
        add_fan(&mut mesh, &pts, Vec3::zero(), !flip);
    }

    add_ring_edges(&mut mesh, &pts, closed_loop);
    let lifted: Vec<Vec3> = pts.iter().map(|p| *p + direction).collect();
    add_ring_edges(&mut mesh, &lifted, closed_loop);
    for p in &pts {
        mesh.add_edge(*p, *p + direction);
    }

    mesh.compute_flat_normals();
    mesh
}

/// Revolves a profile curve around an axis. A full 360 degree revolve
/// wraps seamlessly; partial angles include both end profiles.
pub fn revolve_curve(
    curve: &Curve,
    axis_origin: Vec3,
    axis_dir: Vec3,
    angle_deg: f64,
    segments: usize,
) -> TriMesh {
    let mut mesh = TriMesh::new("Revolve");
    let pts = profile_points(curve);
    if pts.len() < 2 {
        return mesh;
    }
    let axis = axis_dir.normalize();
    let axis = if axis == Vec3::zero() {
        Vec3::unit_z()
    } else {
        axis
    };
    let segments = segments.max(1);
    let full = angle_deg.abs() >= 360.0 - 1e-9;
    let ring_count = if full { segments } else { segments + 1 };

    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(ring_count);
    for s in 0..ring_count {
        let angle = angle_deg.to_radians() * s as f64 / segments as f64;
        let ring: Vec<Vec3> = pts
            .iter()
            .map(|p| axis_origin + (*p - axis_origin).rotate_axis(axis, angle))
            .collect();
        rings.push(ring);
    }

    let pairs = segment_pairs(pts.len(), curve.closed && pts.len() >= 3);
    let ring_steps: Vec<(usize, usize)> = if full {
        (0..ring_count).map(|s| (s, (s + 1) % ring_count)).collect()
    } else {
        (0..ring_count.saturating_sub(1))
            .map(|s| (s, s + 1))
            .collect()
    };
    for &(s, t) in &ring_steps {
        for &(i, j) in &pairs {
            mesh.add_quad(rings[s][i], rings[t][i], rings[t][j], rings[s][j]);
        }
    }

    // Wireframe: profile on the first (and, for partial revolves, last)
    // ring, plus rails connecting corresponding profile points.
    add_ring_edges(&mut mesh, &rings[0], curve.closed && pts.len() >= 3);
    if !full {
        if let Some(last_ring) = rings.last() {
            add_ring_edges(&mut mesh, last_ring, curve.closed && pts.len() >= 3);
        }
    }
    for &(s, t) in &ring_steps {
        for k in 0..pts.len() {
            mesh.add_edge(rings[s][k], rings[t][k]);
        }
    }

    mesh.compute_flat_normals();
    mesh
}

/// Lofts through a sequence of profile curves. Every profile is
/// resampled by arc length to a common point count before connecting
/// consecutive rings. Closed lofts can be capped with end fans.
pub fn loft_curves(curves: &[Curve], cap: bool) -> TriMesh {
    let mut mesh = TriMesh::new("Loft");
    if curves.is_empty() {
        return mesh;
    }
    if curves.len() == 1 {
        add_ring_edges(&mut mesh, &profile_points(&curves[0]), curves[0].closed);
        return mesh;
    }

    let target = curves
        .iter()
        .map(|c| profile_points(c).len())
        .max()
        .unwrap_or(0);
    if target < 2 {
        return mesh;
    }
    let all_closed = curves
        .iter()
        .all(|c| c.closed && profile_points(c).len() >= 3);

    let rings: Vec<Vec<Vec3>> = curves.iter().map(|c| c.sample(target)).collect();

    let flip = if all_closed {
        let first_normal = polygon_normal(&rings[0]);
        let loft_dir = rings[rings.len() - 1]
            .iter()
            .fold(Vec3::zero(), |acc, p| acc + *p)
            .scale(1.0 / target as f64)
            - rings[0]
                .iter()
                .fold(Vec3::zero(), |acc, p| acc + *p)
                .scale(1.0 / target as f64);
        first_normal.dot(loft_dir) < 0.0
    } else {
        false
    };

    let ring_pairs = segment_pairs(target, all_closed);
    for band in 0..rings.len() - 1 {
        for &(i, j) in &ring_pairs {
            let (a, b, c, d) = (
                rings[band][i],
                rings[band][j],
                rings[band + 1][j],
                rings[band + 1][i],
            );
            if flip {
                mesh.add_quad(a, d, c, b);
            } else {
                mesh.add_quad(a, b, c, d);
            }
        }
    }

    if all_closed && cap {
        let bottom = &rings[0];
        let top = &rings[rings.len() - 1];
        if flip {
            add_fan(&mut mesh, bottom, Vec3::zero(), false);
            add_fan(&mut mesh, top, Vec3::zero(), true);
        } else {
            add_fan(&mut mesh, bottom, Vec3::zero(), true);
            add_fan(&mut mesh, top, Vec3::zero(), false);
        }
    }

    // Section edges on every ring and rails between rings.
    for ring in &rings {
        add_ring_edges(&mut mesh, ring, all_closed);
    }
    for band in 0..rings.len() - 1 {
        for k in 0..target {
            mesh.add_edge(rings[band][k], rings[band + 1][k]);
        }
    }

    mesh.compute_flat_normals();
    mesh
}

fn arbitrary_perpendicular(tangent: Vec3) -> Vec3 {
    let helper = if tangent.dot(Vec3::unit_z()).abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    helper.cross(tangent).normalize()
}

/// Sweeps a circle of `radius` along `curve` with a parallel-transport
/// (Bishop) frame. Open pipes can be capped with end fans; the spine
/// and every station ring are added as wireframe edges.
pub fn pipe_curve(curve: &Curve, radius: f64, radial_segments: usize, cap: bool) -> TriMesh {
    let mut mesh = TriMesh::new("Pipe");
    let spine = profile_points(curve);
    if spine.len() < 2 {
        return mesh;
    }
    let radial = radial_segments.max(3);
    let radius = radius.max(0.0);
    let closed_loop = curve.closed && spine.len() >= 3;
    let count = spine.len();

    // Tangents (central differences, wrapped for closed loops).
    let mut tangents: Vec<Vec3> = Vec::with_capacity(count);
    for i in 0..count {
        let prev = if closed_loop {
            spine[(i + count - 1) % count]
        } else {
            spine[i.saturating_sub(1)]
        };
        let next = if closed_loop {
            spine[(i + 1) % count]
        } else {
            spine[(i + 1).min(count - 1)]
        };
        let mut tangent = (next - prev).normalize();
        if tangent == Vec3::zero() {
            tangent = tangents.last().copied().unwrap_or_else(Vec3::unit_z);
        }
        tangents.push(tangent);
    }

    // Parallel-transport frames.
    let mut normals: Vec<Vec3> = Vec::with_capacity(count);
    let mut binormals: Vec<Vec3> = Vec::with_capacity(count);
    let initial = arbitrary_perpendicular(tangents[0]);
    normals.push(initial);
    binormals.push(tangents[0].cross(initial));
    for i in 1..count {
        let (prev_t, curr_t) = (tangents[i - 1], tangents[i]);
        let axis = prev_t.cross(curr_t);
        let sin = axis.length();
        let cos = prev_t.dot(curr_t).clamp(-1.0, 1.0);
        let transported = if sin > 1e-8 {
            normals[i - 1].rotate_axis(axis, sin.atan2(cos))
        } else {
            normals[i - 1]
        };
        let orthogonal = transported - curr_t.scale(transported.dot(curr_t));
        let normal = if orthogonal.length() > 1e-8 {
            orthogonal.normalize()
        } else {
            arbitrary_perpendicular(curr_t)
        };
        normals.push(normal);
        binormals.push(curr_t.cross(normal));
    }

    // Station rings.
    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(count);
    for i in 0..count {
        let mut ring = Vec::with_capacity(radial);
        for j in 0..radial {
            let angle = 2.0 * std::f64::consts::PI * j as f64 / radial as f64;
            let offset = normals[i].scale(angle.cos()) + binormals[i].scale(angle.sin());
            ring.push(spine[i] + offset.scale(radius));
        }
        rings.push(ring);
    }

    let station_steps: Vec<(usize, usize)> = if closed_loop {
        (0..count).map(|i| (i, (i + 1) % count)).collect()
    } else {
        (0..count - 1).map(|i| (i, i + 1)).collect()
    };
    for &(s, t) in &station_steps {
        for j in 0..radial {
            let next = (j + 1) % radial;
            mesh.add_quad(rings[s][j], rings[s][next], rings[t][next], rings[t][j]);
        }
    }

    if cap && !closed_loop {
        let start_center = spine[0];
        let end_center = spine[count - 1];
        for j in 0..radial {
            let next = (j + 1) % radial;
            mesh.add_triangle(start_center, rings[0][next], rings[0][j]);
            mesh.add_triangle(end_center, rings[count - 1][j], rings[count - 1][next]);
        }
    }

    // Spine and ring wireframe edges.
    for &(s, t) in &station_steps {
        mesh.add_edge(spine[s], spine[t]);
    }
    for ring in &rings {
        add_ring_edges(&mut mesh, ring, true);
    }

    mesh.compute_flat_normals();
    mesh
}

/// Repeats `mesh` `count` times stepping by `step` (copy 0 is the
/// original placement).
pub fn linear_array(mesh: &TriMesh, count: usize, step: Vec3) -> TriMesh {
    let mut result = TriMesh::new(array_name(&mesh.name, "LinearArray"));
    result.layer = mesh.layer.clone();
    result.color = mesh.color;
    for i in 0..count {
        let mut copy = mesh.clone();
        copy.translate(step.scale(i as f64));
        result.merge(&copy);
    }
    result
}

/// Repeats `mesh` rotated about the Z axis through `center`.
/// A full 360 degree span distributes copies evenly without duplicating
/// the start; partial spans include both end copies.
pub fn polar_array(mesh: &TriMesh, count: usize, center: Vec3, total_angle_deg: f64) -> TriMesh {
    let mut result = TriMesh::new(array_name(&mesh.name, "PolarArray"));
    result.layer = mesh.layer.clone();
    result.color = mesh.color;
    if count == 0 {
        return result;
    }
    let full = total_angle_deg.abs() >= 360.0 - 1e-9;
    for i in 0..count {
        let angle = if count == 1 {
            0.0
        } else if full {
            total_angle_deg * i as f64 / count as f64
        } else {
            total_angle_deg * i as f64 / (count - 1) as f64
        };
        let mut copy = mesh.clone();
        copy.rotate_z_deg(angle, center);
        result.merge(&copy);
    }
    result
}

fn array_name(source: &str, suffix: &str) -> String {
    if source.is_empty() {
        suffix.to_string()
    } else {
        format!("{source}_{suffix}")
    }
}

/// Twists a mesh around the vertical axis through its bounding-box
/// center. Each vertex rotates by `total_angle_deg` scaled by its
/// normalized height within the bounding box; normals are recomputed
/// (flat for triangle soup, smooth for shared-vertex meshes).
pub fn twist_mesh(mesh: &TriMesh, total_angle_deg: f64) -> TriMesh {
    let mut result = mesh.clone();
    if !mesh.name.is_empty() {
        result.name = format!("{}_Twisted", mesh.name);
    } else {
        result.name = "Twisted".to_string();
    }
    let bbox = mesh.bounding_box();
    if !bbox.is_valid() || mesh.positions.is_empty() {
        return result;
    }
    let z_min = bbox.min.z;
    let height = bbox.max.z - bbox.min.z;
    if height <= f64::EPSILON {
        return result;
    }
    let center = bbox.center();
    let twist_point = |p: Vec3| {
        let t = ((p.z - z_min) / height).clamp(0.0, 1.0);
        let pivot = Vec3::new(center.x, center.y, p.z);
        (p - pivot).rotate_z_deg(total_angle_deg * t) + pivot
    };
    for p in result.positions.iter_mut() {
        *p = twist_point(Vec3::from_f32(*p)).to_f32();
    }
    for p in result.edges.iter_mut() {
        *p = twist_point(Vec3::from_f32(*p)).to_f32();
    }
    if result.positions.len() == result.indices.len() {
        result.compute_flat_normals();
    } else {
        result.compute_smooth_normals();
    }
    result
}

/// Reflects `mesh` across the plane through `plane_origin` with the
/// given normal: positions and wireframe edges are mirrored and the
/// triangle winding is swapped `(a, b, c) -> (a, c, b)` so normals stay
/// outward, then normals are recomputed (flat for triangle soup,
/// smooth for shared-vertex meshes). A zero normal falls back to +Z.
pub fn mirror_mesh(mesh: &TriMesh, plane_origin: Vec3, plane_normal: Vec3) -> TriMesh {
    let mut result = mesh.clone();
    let normal = plane_normal.normalize();
    let normal = if normal == Vec3::zero() {
        Vec3::unit_z()
    } else {
        normal
    };
    let reflect = |p: Vec3| {
        let distance = (p - plane_origin).dot(normal);
        p - normal.scale(2.0 * distance)
    };
    for p in result.positions.iter_mut() {
        *p = reflect(Vec3::from_f32(*p)).to_f32();
    }
    for p in result.edges.iter_mut() {
        *p = reflect(Vec3::from_f32(*p)).to_f32();
    }
    for tri in result.indices.chunks_exact_mut(3) {
        tri.swap(1, 2);
    }
    if result.positions.len() == result.indices.len() {
        result.compute_flat_normals();
    } else {
        result.compute_smooth_normals();
    }
    result
}

/// Returns `(abs_signed_volume, total_surface_area)` computed from the
/// indexed triangles: `|sum(a . (b x c)) / 6|` and the summed triangle
/// areas. Out-of-range indices are skipped.
pub fn mesh_volume_and_area(mesh: &TriMesh) -> (f64, f64) {
    let mut signed_volume = 0.0;
    let mut area = 0.0;
    for tri in mesh.indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= mesh.positions.len()
            || ib >= mesh.positions.len()
            || ic >= mesh.positions.len()
        {
            continue;
        }
        let a = Vec3::from_f32(mesh.positions[ia]);
        let b = Vec3::from_f32(mesh.positions[ib]);
        let c = Vec3::from_f32(mesh.positions[ic]);
        signed_volume += a.dot(b.cross(c)) / 6.0;
        area += (b - a).cross(c - a).length() * 0.5;
    }
    (signed_volume.abs(), area)
}

/// Merges several meshes into one named mesh (indices re-based).
pub fn merge_meshes(meshes: &[TriMesh], name: &str) -> TriMesh {
    let mut result = TriMesh::new(name);
    if let Some(first) = meshes.first() {
        result.layer = first.layer.clone();
        result.color = first.color;
    }
    for mesh in meshes {
        result.merge(mesh);
    }
    if !result.positions.is_empty() && result.normals.len() != result.positions.len() {
        if result.positions.len() == result.indices.len() {
            result.compute_flat_normals();
        } else {
            result.compute_smooth_normals();
        }
    }
    result
}

#[cfg(test)]
mod survey_orientation {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Square {
        x: f64,
        y: f64,
        side: f64,
        height: f64,
    }

    fn fixture() -> Square {
        serde_json::from_str(include_str!("../tests/fixtures/survey-square.json")).unwrap()
    }

    fn square(d: f64, reverse: bool) -> Curve {
        let mut points = vec![
            Vec3::zero(),
            Vec3::new(d, 0., 0.),
            Vec3::new(d, d, 0.),
            Vec3::new(0., d, 0.),
        ];
        if reverse {
            points.reverse();
        }
        Curve::from_polyline(points, true)
    }

    #[test]
    fn signed_double_area_survives_survey_translation() {
        let Square { x, y, side, .. } = fixture();
        for reverse in [false, true] {
            for d in [side, side / 2., side / 8.] {
                let profile = square(d, reverse);
                let area = if reverse { -2. * d * d } else { 2. * d * d };
                for offset in [Vec3::zero(), Vec3::new(x, y, 0.)] {
                    let ring = profile.translate(offset);
                    assert_eq!(polygon_normal(&ring.points), Vec3::new(0., 0., area));
                    let yz: Vec<_> = ring
                        .points
                        .iter()
                        .map(|p| Vec3::new(0., p.x, p.y))
                        .collect();
                    assert_eq!(polygon_normal(&yz), Vec3::new(area, 0., 0.));
                }
            }
        }
    }

    fn check_winding(build: impl Fn(&Curve, Vec3) -> TriMesh) {
        let Square { x, y, side, height } = fixture();
        for reverse in [false, true] {
            for h in [-height, height] {
                let rise = Vec3::new(0., 0., h);
                let base = square(side, reverse);
                for offset in [Vec3::zero(), Vec3::new(x, y, 0.)] {
                    let ring = base.translate(offset);
                    let mesh = build(&ring, rise);
                    // Only Z survives the legacy world f32 cast here. It
                    // distinguishes the first side quad's two windings.
                    let z = mesh.positions[..4].iter().map(|p| p[2]).collect::<Vec<_>>();
                    let h = h as f32;
                    let expected = if reverse != (h < 0.) {
                        [0., h, h, 0.]
                    } else {
                        [0., 0., h, h]
                    };
                    assert_eq!(z, expected, "{}", mesh.name);
                    if offset == Vec3::zero() {
                        let (volume, area) = mesh_volume_and_area(&mesh);
                        assert!((volume - 0.046875).abs() < 1e-12);
                        assert!((area - 1.53125).abs() < 1e-12);
                        let y = if reverse { 1. } else { -1. };
                        assert_eq!(mesh.normals[0], [0., y, 0.]);
                    }
                }
            }
        }
    }

    #[test]
    fn extrusion_winding() {
        check_winding(|base, rise| extrude_curve(base, rise, true));
    }

    #[test]
    fn loft_winding() {
        check_winding(|base, rise| loft_curves(&[base.clone(), base.translate(rise)], true));
    }
}
