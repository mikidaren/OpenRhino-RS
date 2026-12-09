//! Parametric architectural panelization and thickened shells on NURBS
//! surfaces.
//!
//! Every generator samples the exact surface point
//! [`NurbsSurface::evaluate`] and analytic unit normal
//! [`NurbsSurface::normal`], so the same code works on flat, curved and
//! double-curved (saddle / dome) patches.  Frame members are built with
//! [`oriented_strut`], whose cross-section is aligned to the surface
//! normal instead of world Z, which avoids twist on vertical or strongly
//! curved panels.  Glass panes are thin prisms (`add_prism`) inset toward
//! their cell centroid.

use crate::basis::clamped_uniform_knots;
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{TriMesh, Vec3};
use std::collections::HashSet;

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn positive_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

fn unit_or(vector: Vec3, fallback: Vec3) -> Vec3 {
    let unit = vector.normalize();
    if unit != Vec3::zero() {
        unit
    } else {
        let fallback_unit = fallback.normalize();
        if fallback_unit != Vec3::zero() {
            fallback_unit
        } else {
            Vec3::unit_z()
        }
    }
}

/// Any unit vector perpendicular to `tangent` (assumed non-zero).
fn any_perpendicular(tangent: Vec3) -> Vec3 {
    let mut best = Vec3::unit_x();
    let mut best_dot = f64::INFINITY;
    for candidate in [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()] {
        let dot = candidate.dot(tangent).abs();
        if dot < best_dot {
            best_dot = dot;
            best = candidate;
        }
    }
    let perp = best.sub(tangent.scale(best.dot(tangent)));
    unit_or(perp, Vec3::unit_z())
}

fn average(points: &[Vec3]) -> Vec3 {
    if points.is_empty() {
        return Vec3::zero();
    }
    points
        .iter()
        .fold(Vec3::zero(), |acc, p| acc.add(*p))
        .scale(1.0 / points.len() as f64)
}

/// Moves every point toward `centroid` by `inset_dist`, never by more than
/// `max_fraction` of its distance to the centroid.
fn inset_toward(points: &[Vec3], centroid: Vec3, inset_dist: f64, max_fraction: f64) -> Vec<Vec3> {
    points
        .iter()
        .map(|p| {
            let to_centroid = centroid.sub(*p);
            let distance = to_centroid.length();
            if distance < 1e-12 || !distance.is_finite() {
                return *p;
            }
            let travel = inset_dist.min(distance * max_fraction).max(0.0);
            p.add(to_centroid.scale(travel / distance))
        })
        .collect()
}

/// Builds a watertight rectangular strut from `p0` to `p1` whose depth
/// direction follows `surf_normal` (projected perpendicular to the strut
/// axis) and whose width lies in the surface.  Returns `None` for a
/// degenerate (zero-length or non-finite) segment.
fn oriented_strut(
    p0: Vec3,
    p1: Vec3,
    surf_normal: Vec3,
    width: f64,
    depth: f64,
) -> Option<TriMesh> {
    let width = positive_or(width, 0.1);
    let depth = positive_or(depth, 0.1);
    let axis = p1.sub(p0);
    let length = axis.length();
    if !length.is_finite() || length < 1e-12 {
        return None;
    }
    if !p0.x.is_finite() || !p0.y.is_finite() || !p0.z.is_finite()
        || !p1.x.is_finite() || !p1.y.is_finite() || !p1.z.is_finite()
    {
        return None;
    }
    let tangent = axis.scale(1.0 / length);
    // Depth direction: surface normal made perpendicular to the axis.
    let hint = if surf_normal.length().is_finite() && surf_normal.length() > 1e-12 {
        surf_normal.normalize()
    } else {
        Vec3::unit_z()
    };
    let projected = hint.sub(tangent.scale(hint.dot(tangent)));
    let up = if projected.length() > 1e-10 {
        projected.normalize()
    } else {
        any_perpendicular(tangent)
    };
    // Side direction across the strut, then re-orthogonalised depth axis.
    let side_candidate = up.cross(tangent);
    let side = if side_candidate.length() > 1e-12 {
        side_candidate.normalize()
    } else {
        any_perpendicular(tangent)
    };
    let depth_dir = tangent.cross(side);

    let ring = |center: Vec3| -> [Vec3; 4] {
        let hw = width * 0.5;
        let hd = depth * 0.5;
        [
            center.sub(side.scale(hw)).sub(depth_dir.scale(hd)),
            center.add(side.scale(hw)).sub(depth_dir.scale(hd)),
            center.add(side.scale(hw)).add(depth_dir.scale(hd)),
            center.sub(side.scale(hw)).add(depth_dir.scale(hd)),
        ]
    };
    let c = ring(p0);
    let e = ring(p1);

    let mut mesh = TriMesh::new("Strut");
    mesh.add_quad(c[0], c[1], e[1], e[0]);
    mesh.add_quad(c[1], c[2], e[2], e[1]);
    mesh.add_quad(c[2], c[3], e[3], e[2]);
    mesh.add_quad(c[3], c[0], e[0], e[3]);
    mesh.add_quad(c[0], c[3], c[2], c[1]);
    mesh.add_quad(e[0], e[1], e[2], e[3]);
    for i in 0..4 {
        let next = (i + 1) % 4;
        mesh.add_edge(c[i], c[next]);
        mesh.add_edge(e[i], e[next]);
        mesh.add_edge(c[i], e[i]);
    }
    mesh.compute_flat_normals();
    Some(mesh)
}

/// Extrudes a planar polygon `ring` (counter-clockwise seen from
/// `normal`) into a thin closed prism of total thickness
/// `2 * half_thickness`, centred on the ring.
fn add_prism(mesh: &mut TriMesh, ring_points: &[Vec3], normal: Vec3, half_thickness: f64) {
    if ring_points.len() < 3 || !(half_thickness > 0.0) || !half_thickness.is_finite() {
        return;
    }
    let n = unit_or(normal, Vec3::unit_z());
    let offset = n.scale(half_thickness);
    let top: Vec<Vec3> = ring_points.iter().map(|p| p.add(offset)).collect();
    let bottom: Vec<Vec3> = ring_points.iter().map(|p| p.sub(offset)).collect();
    let count = ring_points.len();
    // Top cap (+normal) and bottom cap (flipped), fan-triangulated.
    for i in 1..count - 1 {
        mesh.add_triangle(top[0], top[i], top[i + 1]);
        mesh.add_triangle(bottom[0], bottom[i + 1], bottom[i]);
    }
    // Side walls, wound outward for a CCW ring.
    for i in 0..count {
        let next = (i + 1) % count;
        if top[i].distance(top[next]) > 1e-12 {
            mesh.add_quad(top[i], bottom[i], bottom[next], top[next]);
        }
    }
}

/// Sutherland clipping of a 2D polygon against an axis-aligned rectangle.
fn clip_polygon_rect(
    polygon: &[(f64, f64)],
    xmin: f64,
    xmax: f64,
    ymin: f64,
    ymax: f64,
) -> Vec<(f64, f64)> {
    let mut current: Vec<(f64, f64)> = polygon.to_vec();
    for boundary in 0..4 {
        if current.is_empty() {
            break;
        }
        let dist = |p: (f64, f64)| match boundary {
            0 => p.0 - xmin,
            1 => xmax - p.0,
            2 => p.1 - ymin,
            _ => ymax - p.1,
        };
        let mut next: Vec<(f64, f64)> = Vec::with_capacity(current.len() + 1);
        let len = current.len();
        for idx in 0..len {
            let cur = current[idx];
            let prev = current[(idx + len - 1) % len];
            let cur_in = dist(cur) >= 0.0;
            let prev_in = dist(prev) >= 0.0;
            if cur_in != prev_in {
                let dp = dist(prev);
                let dc = dist(cur);
                let denom = dp - dc;
                let t = if denom.abs() > 1e-15 { dp / denom } else { 0.0 };
                next.push((
                    prev.0 + (cur.0 - prev.0) * t,
                    prev.1 + (cur.1 - prev.1) * t,
                ));
            }
            if cur_in {
                next.push(cur);
            }
        }
        current = next;
    }
    current
}

fn dedupe_polygon(polygon: &[(f64, f64)], tol: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(polygon.len());
    for p in polygon {
        let duplicate = out.last().is_some_and(|last: &(f64, f64)| {
            (p.0 - last.0).abs() <= tol && (p.1 - last.1).abs() <= tol
        });
        if !duplicate {
            out.push(*p);
        }
    }
    while out.len() > 1 {
        let first = out[0];
        let last = *out.last().unwrap();
        if (first.0 - last.0).abs() <= tol && (first.1 - last.1).abs() <= tol {
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn polygon_area(polygon: &[(f64, f64)]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..polygon.len() {
        let a = polygon[i];
        let b = polygon[(i + 1) % polygon.len()];
        sum += a.0 * b.1 - b.0 * a.1;
    }
    (sum * 0.5).abs()
}

// ---------------------------------------------------------------------------
// Surface sampling grid
// ---------------------------------------------------------------------------

struct SurfaceGrid {
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    v_divs: usize,
}

impl SurfaceGrid {
    fn sample(surf: &NurbsSurface, u_divs: usize, v_divs: usize) -> Self {
        let (u0, u1) = surf.domain_u();
        let (v0, v1) = surf.domain_v();
        let mut points = Vec::with_capacity((u_divs + 1) * (v_divs + 1));
        let mut normals = Vec::with_capacity((u_divs + 1) * (v_divs + 1));
        for i in 0..=u_divs {
            let u = u0 + (u1 - u0) * i as f64 / u_divs as f64;
            for j in 0..=v_divs {
                let v = v0 + (v1 - v0) * j as f64 / v_divs as f64;
                points.push(surf.evaluate(u, v));
                normals.push(unit_or(surf.normal(u, v), Vec3::unit_z()));
            }
        }
        Self {
            points,
            normals,
            v_divs,
        }
    }

    fn index(&self, i: usize, j: usize) -> usize {
        i * (self.v_divs + 1) + j
    }

    fn point(&self, i: usize, j: usize) -> Vec3 {
        self.points[self.index(i, j)]
    }

    fn normal(&self, i: usize, j: usize) -> Vec3 {
        self.normals[self.index(i, j)]
    }

    fn avg_normal(&self, a: (usize, usize), b: (usize, usize)) -> Vec3 {
        unit_or(
            self.normal(a.0, a.1).add(self.normal(b.0, b.1)),
            self.normal(a.0, a.1),
        )
    }
}

fn param(domain: (f64, f64), index: usize, divs: usize) -> f64 {
    domain.0 + (domain.1 - domain.0) * index as f64 / divs.max(1) as f64
}

fn edge_key(a: (usize, usize), b: (usize, usize)) -> ((usize, usize), (usize, usize)) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

// ---------------------------------------------------------------------------
// 1. Surface from a control-point grid
// ---------------------------------------------------------------------------

/// Builds a clamped uniform rational NURBS surface directly from a
/// rectangular `num_u x num_v` grid of control points (all weights 1.0).
/// Degrees are clamped to at most `num - 1` in each direction.
pub fn surface_from_grid(
    grid: &[Vec<Vec3>],
    degree_u: usize,
    degree_v: usize,
) -> NurbsResult<NurbsSurface> {
    if grid.is_empty() {
        return Err(NurbsError::Invalid(
            "control grid must be non-empty".to_string(),
        ));
    }
    let num_u = grid.len();
    let num_v = grid[0].len();
    if num_u < 2 || num_v < 2 {
        return Err(NurbsError::Invalid(format!(
            "control grid must be at least 2x2, got {num_u}x{num_v}"
        )));
    }
    for row in grid {
        if row.len() != num_v {
            return Err(NurbsError::Invalid(format!(
                "control grid must be rectangular: expected {num_v} columns, got {}",
                row.len()
            )));
        }
        for p in row {
            if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                return Err(NurbsError::Invalid(
                    "control points must be finite".to_string(),
                ));
            }
        }
    }
    let degree_u = degree_u.min(num_u - 1);
    let degree_v = degree_v.min(num_v - 1);
    let knots_u = clamped_uniform_knots(num_u, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let mut control_points = Vec::with_capacity(num_u * num_v);
    for row in grid {
        for p in row {
            control_points.push(crate::curve::ControlPoint {
                pos: *p,
                weight: 1.0,
            });
        }
    }
    NurbsSurface::new(
        degree_u,
        degree_v,
        knots_u,
        knots_v,
        num_u,
        num_v,
        control_points,
    )
}

// ---------------------------------------------------------------------------
// 2. Thickened offset shell
// ---------------------------------------------------------------------------

/// Samples `surf` on a `(u_divs + 1) x (v_divs + 1)` grid (divisions are
/// clamped to at least 2) and builds a watertight solid shell of the given
/// total `thickness`, centred on the surface: top at `P + N * t/2`, bottom
/// at `P - N * t/2`, plus all four perimeter skirt walls.
pub fn offset_surface_shell(
    surf: &NurbsSurface,
    thickness: f64,
    u_divs: usize,
    v_divs: usize,
) -> TriMesh {
    let u_divs = u_divs.max(2);
    let v_divs = v_divs.max(2);
    let half = if thickness.is_finite() {
        thickness.abs() * 0.5
    } else {
        0.05
    };
    let grid = SurfaceGrid::sample(surf, u_divs, v_divs);
    let stride = v_divs + 1;
    let mut mesh = TriMesh::new("Offset Surface Shell");

    for i in 0..=u_divs {
        for j in 0..=v_divs {
            let p = grid.point(i, j);
            let n = grid.normal(i, j);
            mesh.add_vertex(p.add(n.scale(half)));
        }
    }
    let bottom_offset = mesh.positions.len() as u32;
    for i in 0..=u_divs {
        for j in 0..=v_divs {
            let p = grid.point(i, j);
            let n = grid.normal(i, j);
            mesh.add_vertex(p.sub(n.scale(half)));
        }
    }
    let top_idx = |i: usize, j: usize| (i * stride + j) as u32;
    let bot_idx = |i: usize, j: usize| bottom_offset + (i * stride + j) as u32;

    // Top cap (outward = surface normal side) and flipped bottom cap.
    for i in 0..u_divs {
        for j in 0..v_divs {
            let a = top_idx(i, j);
            let b = top_idx(i + 1, j);
            let c = top_idx(i + 1, j + 1);
            let d = top_idx(i, j + 1);
            mesh.add_triangle_indices(a, b, c);
            mesh.add_triangle_indices(a, c, d);
            let ba = bot_idx(i, j);
            let bb = bot_idx(i + 1, j);
            let bc = bot_idx(i + 1, j + 1);
            let bd = bot_idx(i, j + 1);
            mesh.add_triangle_indices(ba, bc, bb);
            mesh.add_triangle_indices(ba, bd, bc);
        }
    }

    // Perimeter skirt walls.  The directed perimeter loop runs
    // counter-clockwise seen from the top side, so each wall quad
    // (top_s, bottom_s, bottom_next, top_next) faces outward.
    let mut perimeter: Vec<((usize, usize), (usize, usize))> = Vec::new();
    for i in 0..u_divs {
        perimeter.push(((i, 0), (i + 1, 0)));
    }
    for j in 0..v_divs {
        perimeter.push(((u_divs, j), (u_divs, j + 1)));
    }
    for i in 0..u_divs {
        perimeter.push(((i + 1, v_divs), (i, v_divs)));
    }
    for j in 0..v_divs {
        perimeter.push(((0, j + 1), (0, j)));
    }
    for (s, next) in perimeter {
        let ts = top_idx(s.0, s.1);
        let tn = top_idx(next.0, next.1);
        let bs = bot_idx(s.0, s.1);
        let bn = bot_idx(next.0, next.1);
        mesh.add_triangle_indices(ts, bs, bn);
        mesh.add_triangle_indices(ts, bn, tn);
    }

    mesh.compute_smooth_normals();
    mesh
}

// ---------------------------------------------------------------------------
// 3. Quad panel grid
// ---------------------------------------------------------------------------

/// Builds structural mullion frames along every `u`- and `v`-isocurve
/// segment of a `u_divs x v_divs` surface grid, plus optional inset glass
/// panes centred on the surface in each cell.
pub fn panelize_quad_grid(
    surf: &NurbsSurface,
    u_divs: usize,
    v_divs: usize,
    frame_width: f64,
    frame_depth: f64,
    inset_glass: bool,
) -> (TriMesh, TriMesh) {
    let u_divs = u_divs.max(1);
    let v_divs = v_divs.max(1);
    let frame_width = positive_or(frame_width, 0.1);
    let frame_depth = positive_or(frame_depth, 0.1);
    let grid = SurfaceGrid::sample(surf, u_divs, v_divs);

    let mut frames = TriMesh::new("Quad Panel Frames").with_color([105, 110, 120]);
    // Constant-u isocurve segments (running along v).
    for i in 0..=u_divs {
        for j in 0..v_divs {
            if let Some(strut) = oriented_strut(
                grid.point(i, j),
                grid.point(i, j + 1),
                grid.avg_normal((i, j), (i, j + 1)),
                frame_width,
                frame_depth,
            ) {
                frames.merge(&strut);
            }
        }
    }
    // Constant-v isocurve segments (running along u).
    for j in 0..=v_divs {
        for i in 0..u_divs {
            if let Some(strut) = oriented_strut(
                grid.point(i, j),
                grid.point(i + 1, j),
                grid.avg_normal((i, j), (i + 1, j)),
                frame_width,
                frame_depth,
            ) {
                frames.merge(&strut);
            }
        }
    }

    let mut panels = TriMesh::new("Quad Glass Panels").with_color([130, 190, 225]);
    if inset_glass {
        for i in 0..u_divs {
            for j in 0..v_divs {
                let corners = [
                    grid.point(i, j),
                    grid.point(i + 1, j),
                    grid.point(i + 1, j + 1),
                    grid.point(i, j + 1),
                ];
                let normal_sum = grid
                    .normal(i, j)
                    .add(grid.normal(i + 1, j))
                    .add(grid.normal(i + 1, j + 1))
                    .add(grid.normal(i, j + 1));
                let normal = unit_or(normal_sum, grid.normal(i, j));
                let centroid = average(&corners);
                let inset = inset_toward(&corners, centroid, frame_width * 0.45, 0.45);
                add_prism(&mut panels, &inset, normal, frame_depth * 0.25 * 0.5);
            }
        }
        if !panels.positions.is_empty() {
            panels.compute_flat_normals();
        }
    }
    (frames, panels)
}

// ---------------------------------------------------------------------------
// 4. Diagrid
// ---------------------------------------------------------------------------

/// True architectural diamond diagrid on a `u_divs x v_divs` UV grid.
/// Diamonds are centred on grid points with `(ci + cj) % 2 == 0`; each
/// diamond's vertices are `(ci-1, cj) -> (ci, cj-1) -> (ci+1, cj) ->
/// (ci, cj+1)`, clipped cleanly to the grid rectangle so boundary centres
/// contribute closed triangles, and a full perimeter edge ring closes the
/// shell.  Optional recessed glass panes fill every diamond / boundary
/// triangle.
pub fn panelize_diagrid(
    surf: &NurbsSurface,
    u_divs: usize,
    v_divs: usize,
    strut_width: f64,
    strut_depth: f64,
    inset_glass: bool,
) -> (TriMesh, TriMesh) {
    let u_divs = u_divs.max(2);
    let v_divs = v_divs.max(2);
    let strut_width = positive_or(strut_width, 0.1);
    let strut_depth = positive_or(strut_depth, 0.15);
    let grid = SurfaceGrid::sample(surf, u_divs, v_divs);

    let inside = |i: i32, j: i32| i >= 0 && j >= 0 && i <= u_divs as i32 && j <= v_divs as i32;
    let mut edges: HashSet<((usize, usize), (usize, usize))> = HashSet::new();
    let mut glass_shapes: Vec<Vec<(usize, usize)>> = Vec::new();

    let offsets: [(i32, i32); 4] = [(-1, 0), (0, -1), (1, 0), (0, 1)];
    for ci in 0..=u_divs as i32 {
        for cj in 0..=v_divs as i32 {
            if (ci + cj) % 2 != 0 {
                continue;
            }
            let diamond: Vec<(i32, i32)> = offsets
                .iter()
                .map(|(dx, dy)| (ci + dx, cj + dy))
                .collect();
            // Original diamond edges with both ends inside the grid.
            for k in 0..4 {
                let a = diamond[k];
                let b = diamond[(k + 1) % 4];
                if inside(a.0, a.1) && inside(b.0, b.1) {
                    edges.insert(edge_key(
                        (a.0 as usize, a.1 as usize),
                        (b.0 as usize, b.1 as usize),
                    ));
                }
            }
            // Clipped diamond (full diamond, boundary triangle, ...).
            let poly_f64: Vec<(f64, f64)> = diamond
                .iter()
                .map(|p| (p.0 as f64, p.1 as f64))
                .collect();
            let clipped = clip_polygon_rect(
                &poly_f64,
                0.0,
                u_divs as f64,
                0.0,
                v_divs as f64,
            );
            let clipped = dedupe_polygon(&clipped, 1e-9);
            if clipped.len() >= 3 && polygon_area(&clipped) > 1e-9 {
                let mut shape: Vec<(usize, usize)> = Vec::with_capacity(clipped.len());
                for p in &clipped {
                    let gi = (p.0.round() as i32).clamp(0, u_divs as i32) as usize;
                    let gj = (p.1.round() as i32).clamp(0, v_divs as i32) as usize;
                    if shape.last() != Some(&(gi, gj)) {
                        shape.push((gi, gj));
                    }
                }
                while shape.len() > 1 && shape.first() == shape.last() {
                    shape.pop();
                }
                if shape.len() >= 3 {
                    glass_shapes.push(shape);
                }
            }
        }
    }

    // Perimeter edge ring so the boundary is always closed.
    for i in 0..u_divs {
        edges.insert(edge_key((i, 0), (i + 1, 0)));
        edges.insert(edge_key((i, v_divs), (i + 1, v_divs)));
    }
    for j in 0..v_divs {
        edges.insert(edge_key((0, j), (0, j + 1)));
        edges.insert(edge_key((u_divs, j), (u_divs, j + 1)));
    }

    let mut frames = TriMesh::new("Diagrid Frames").with_color([95, 100, 112]);
    for (a, b) in &edges {
        let normal = grid.avg_normal(*a, *b);
        if let Some(strut) = oriented_strut(
            grid.point(a.0, a.1),
            grid.point(b.0, b.1),
            normal,
            strut_width,
            strut_depth,
        ) {
            frames.merge(&strut);
        }
    }

    let mut panels = TriMesh::new("Diagrid Glass Panels").with_color([130, 190, 225]);
    if inset_glass {
        for shape in &glass_shapes {
            let corners: Vec<Vec3> = shape.iter().map(|p| grid.point(p.0, p.1)).collect();
            let normal_sum = shape
                .iter()
                .fold(Vec3::zero(), |acc, p| acc.add(grid.normal(p.0, p.1)));
            let normal = unit_or(normal_sum, grid.normal(shape[0].0, shape[0].1));
            let centroid = average(&corners);
            let inset = inset_toward(&corners, centroid, strut_width * 0.5, 0.4);
            let recess = normal.scale(-strut_depth * 0.12);
            let recessed: Vec<Vec3> = inset.iter().map(|p| p.add(recess)).collect();
            add_prism(&mut panels, &recessed, normal, strut_depth * 0.25 * 0.5);
        }
        if !panels.positions.is_empty() {
            panels.compute_flat_normals();
        }
    }
    (frames, panels)
}

// ---------------------------------------------------------------------------
// 5. Hexagonal grid
// ---------------------------------------------------------------------------

struct HexShape {
    normalized: Vec<(f64, f64)>,
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
}

fn hex_key(p: (f64, f64)) -> (i64, i64) {
    ((p.0 * 1e7).round() as i64, (p.1 * 1e7).round() as i64)
}

/// Maps a brick-staggered hexagonal cellular grid onto the `(u, v)` domain
/// `[u0, u1] x [v0, v1]`.  Pointy-top hexagons are laid out in staggered
/// rows inside the normalised unit square (the tiling is an affine stretch
/// of the regular hex tiling, so neighbouring cells share edges exactly),
/// clipped to the domain, and every corner is evaluated on `surf`.
/// Frame struts follow the (deduplicated) hex edges; optional inset hex
/// glass panes fill each cell.
pub fn panelize_hex_grid(
    surf: &NurbsSurface,
    u_divs: usize,
    v_divs: usize,
    frame_width: f64,
    frame_depth: f64,
    inset_glass: bool,
) -> (TriMesh, TriMesh) {
    let cols = u_divs.max(1);
    let rows = v_divs.max(1);
    let frame_width = positive_or(frame_width, 0.1);
    let frame_depth = positive_or(frame_depth, 0.12);
    let (u0, u1) = surf.domain_u();
    let (v0, v1) = surf.domain_v();

    let dx = 1.0 / cols as f64;
    let half_w = dx * 0.5;
    let half_h = 0.5 / rows as f64;
    let row_spacing = 1.5 * half_h;
    let total_height = (rows - 1) as f64 * row_spacing + 2.0 * half_h;
    let margin_y = ((1.0 - total_height) * 0.5).max(0.0);

    // Counter-clockwise pointy-top hexagon offsets.
    let offsets: [(f64, f64); 6] = [
        (0.0, -half_h),
        (half_w, -half_h * 0.5),
        (half_w, half_h * 0.5),
        (0.0, half_h),
        (-half_w, half_h * 0.5),
        (-half_w, -half_h * 0.5),
    ];

    let mut shapes: Vec<HexShape> = Vec::new();
    for row in 0..rows {
        let cy = margin_y + half_h + row as f64 * row_spacing;
        let centers_x: Vec<f64> = if row % 2 == 0 {
            (0..cols).map(|i| half_w + i as f64 * dx).collect()
        } else {
            // Staggered row, shifted by half a cell; includes the partial
            // hexagons centred on the left/right domain edges.
            (0..=cols).map(|i| i as f64 * dx).collect()
        };
        for cx in centers_x {
            let hexagon: Vec<(f64, f64)> = offsets
                .iter()
                .map(|o| (cx + o.0, cy + o.1))
                .collect();
            let clipped = clip_polygon_rect(&hexagon, 0.0, 1.0, 0.0, 1.0);
            let clipped = dedupe_polygon(&clipped, 1e-9);
            if clipped.len() < 3 || polygon_area(&clipped) < 1e-12 {
                continue;
            }
            let mut points = Vec::with_capacity(clipped.len());
            let mut normals = Vec::with_capacity(clipped.len());
            for p in &clipped {
                let u = u0 + (u1 - u0) * p.0;
                let v = v0 + (v1 - v0) * p.1;
                points.push(surf.evaluate(u, v));
                normals.push(unit_or(surf.normal(u, v), Vec3::unit_z()));
            }
            shapes.push(HexShape {
                normalized: clipped,
                points,
                normals,
            });
        }
    }

    let mut frames = TriMesh::new("Hex Panel Frames").with_color([105, 110, 120]);
    let mut seen_edges: HashSet<((i64, i64), (i64, i64))> = HashSet::new();
    for shape in &shapes {
        let count = shape.points.len();
        for k in 0..count {
            let next = (k + 1) % count;
            let ka = hex_key(shape.normalized[k]);
            let kb = hex_key(shape.normalized[next]);
            if ka == kb {
                continue;
            }
            let key = if ka <= kb { (ka, kb) } else { (kb, ka) };
            if !seen_edges.insert(key) {
                continue;
            }
            let normal = unit_or(
                shape.normals[k].add(shape.normals[next]),
                shape.normals[k],
            );
            if let Some(strut) = oriented_strut(
                shape.points[k],
                shape.points[next],
                normal,
                frame_width,
                frame_depth,
            ) {
                frames.merge(&strut);
            }
        }
    }

    let mut panels = TriMesh::new("Hex Glass Panels").with_color([130, 190, 225]);
    if inset_glass {
        for shape in &shapes {
            let centroid = average(&shape.points);
            let inset = inset_toward(&shape.points, centroid, frame_width * 0.45, 0.4);
            let normal = unit_or(average(&shape.normals), shape.normals[0]);
            add_prism(&mut panels, &inset, normal, frame_depth * 0.25 * 0.5);
        }
        if !panels.positions.is_empty() {
            panels.compute_flat_normals();
        }
    }
    (frames, panels)
}

// ---------------------------------------------------------------------------
// 6. Louvers
// ---------------------------------------------------------------------------

/// Kinetic louver blade generator.  Each of the `u_divs x v_divs` cells
/// receives one blade centred on the cell midpoint, spanning 94% of the
/// cell along the span axis (`u` when `along_u`, otherwise `v`), with
/// chord `blade_depth` and thickness `blade_thickness`.  The blade normal
/// is the surface normal rotated about the span axis by `open_angle_rad`:
/// `0.0` lies flat/closed tangent to the surface, `PI / 2` stands fully
/// perpendicular (open).
pub fn panelize_louvers(
    surf: &NurbsSurface,
    u_divs: usize,
    v_divs: usize,
    blade_depth: f64,
    blade_thickness: f64,
    open_angle_rad: f64,
    along_u: bool,
) -> TriMesh {
    let u_divs = u_divs.max(1);
    let v_divs = v_divs.max(1);
    let blade_depth = positive_or(blade_depth, 0.5);
    let blade_thickness = positive_or(blade_thickness, 0.04);
    let angle = if open_angle_rad.is_finite() {
        open_angle_rad
    } else {
        0.0
    };
    let domain_u = surf.domain_u();
    let domain_v = surf.domain_v();

    let mut mesh = TriMesh::new("Surface Louvers").with_color([155, 160, 170]);
    for i in 0..u_divs {
        for j in 0..v_divs {
            let u_a = param(domain_u, i, u_divs);
            let u_b = param(domain_u, i + 1, u_divs);
            let v_a = param(domain_v, j, v_divs);
            let v_b = param(domain_v, j + 1, v_divs);
            let um = (u_a + u_b) * 0.5;
            let vm = (v_a + v_b) * 0.5;

            let (a, b) = if along_u {
                (surf.evaluate(u_a, vm), surf.evaluate(u_b, vm))
            } else {
                (surf.evaluate(um, v_a), surf.evaluate(um, v_b))
            };
            let span_len = a.distance(b);
            if !span_len.is_finite() || span_len < 1e-12 {
                continue;
            }
            let span_dir = b.sub(a).scale(1.0 / span_len);
            let centre = surf.evaluate(um, vm);
            let surface_normal = unit_or(surf.normal(um, vm), Vec3::unit_z());
            // Blade normal: surface normal projected perpendicular to the
            // span axis, then rotated about that axis by the open angle.
            let projected =
                surface_normal.sub(span_dir.scale(surface_normal.dot(span_dir)));
            let base_normal = if projected.length() > 1e-10 {
                projected.normalize()
            } else {
                any_perpendicular(span_dir)
            };
            let blade_normal = base_normal.rotate_axis(span_dir, angle);

            let half_span = span_len * 0.94 * 0.5;
            let p0 = centre.sub(span_dir.scale(half_span));
            let p1 = centre.add(span_dir.scale(half_span));
            if let Some(blade) = oriented_strut(p0, p1, blade_normal, blade_depth, blade_thickness)
            {
                mesh.merge(&blade);
            }
        }
    }
    mesh
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn dome_grid(n: usize, half: f64, height: f64) -> Vec<Vec<Vec3>> {
        let mut grid = Vec::with_capacity(n);
        for i in 0..n {
            let mut row = Vec::with_capacity(n);
            for j in 0..n {
                let x = -half + 2.0 * half * i as f64 / (n - 1) as f64;
                let y = -half + 2.0 * half * j as f64 / (n - 1) as f64;
                let z = height * (1.0 - (x * x + y * y) / (2.0 * half * half)).max(0.0);
                row.push(Vec3::new(x, y, z));
            }
            grid.push(row);
        }
        grid
    }

    fn saddle_grid(n: usize, half: f64) -> Vec<Vec<Vec3>> {
        let mut grid = Vec::with_capacity(n);
        for i in 0..n {
            let mut row = Vec::with_capacity(n);
            for j in 0..n {
                let x = -half + 2.0 * half * i as f64 / (n - 1) as f64;
                let y = -half + 2.0 * half * j as f64 / (n - 1) as f64;
                row.push(Vec3::new(x, y, 0.35 * x * y));
            }
            grid.push(row);
        }
        grid
    }

    fn flat_grid(n: usize, half: f64) -> Vec<Vec<Vec3>> {
        let mut grid = Vec::with_capacity(n);
        for i in 0..n {
            let mut row = Vec::with_capacity(n);
            for j in 0..n {
                let x = -half + 2.0 * half * i as f64 / (n - 1) as f64;
                let y = -half + 2.0 * half * j as f64 / (n - 1) as f64;
                row.push(Vec3::new(x, y, 0.0));
            }
            grid.push(row);
        }
        grid
    }

    fn assert_valid_mesh(mesh: &TriMesh) {
        assert_eq!(
            mesh.normals.len(),
            mesh.positions.len(),
            "normals/positions length mismatch in {}",
            mesh.name
        );
        for p in &mesh.positions {
            assert!(
                p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
                "non-finite vertex in {}",
                mesh.name
            );
        }
        for idx in &mesh.indices {
            assert!(
                (*idx as usize) < mesh.positions.len(),
                "index out of range in {}",
                mesh.name
            );
        }
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!(
                (len - 1.0).abs() < 1e-4,
                "non-unit normal (len {len}) in {}",
                mesh.name
            );
        }
    }

    fn signed_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    fn bbox_size(mesh: &TriMesh) -> Vec3 {
        let bbox = mesh.bounding_box();
        bbox.max.sub(bbox.min)
    }

    #[test]
    fn surface_from_grid_builds_smooth_dome() {
        let grid = dome_grid(5, 2.0, 1.5);
        let surf = surface_from_grid(&grid, 3, 3).expect("dome surface");
        assert_eq!(surf.num_u, 5);
        assert_eq!(surf.num_v, 5);
        assert_eq!(surf.degree_u, 3);
        assert_eq!(surf.degree_v, 3);
        let (u0, u1) = surf.domain_u();
        let (v0, v1) = surf.domain_v();
        assert!((u0 - 0.0).abs() < 1e-12 && (u1 - 1.0).abs() < 1e-12);
        assert!((v0 - 0.0).abs() < 1e-12 && (v1 - 1.0).abs() < 1e-12);
        // Clamped corners interpolate the corner control points.
        let corner = surf.evaluate(0.0, 0.0);
        assert!(corner.sub(grid[0][0]).length() < 1e-9, "corner {corner:?}");
        let opposite = surf.evaluate(1.0, 1.0);
        assert!(opposite.sub(grid[4][4]).length() < 1e-9);
        // Smooth dome: centre is high and its normal points up.
        let centre = surf.evaluate(0.5, 0.5);
        assert!(centre.z > 1.0, "centre z {}", centre.z);
        let normal = surf.normal(0.5, 0.5);
        assert!(normal.z > 0.9, "centre normal {normal:?}");
        assert!((normal.length() - 1.0).abs() < 1e-9);
        // Degrees clamp to num - 1.
        let clamped = surface_from_grid(&grid, 99, 99).expect("clamped degrees");
        assert_eq!(clamped.degree_u, 4);
        assert_eq!(clamped.degree_v, 4);
        // Invalid grids are rejected.
        assert!(surface_from_grid(&[], 1, 1).is_err());
        assert!(surface_from_grid(&[vec![Vec3::zero()]], 1, 1).is_err());
        let ragged = vec![
            vec![Vec3::zero(), Vec3::unit_x()],
            vec![Vec3::zero()],
        ];
        assert!(surface_from_grid(&ragged, 1, 1).is_err());
        let non_finite = vec![
            vec![Vec3::zero(), Vec3::new(f64::NAN, 0.0, 0.0)],
            vec![Vec3::zero(), Vec3::unit_x()],
        ];
        assert!(surface_from_grid(&non_finite, 1, 1).is_err());
    }

    #[test]
    fn offset_surface_shell_has_positive_volume_and_thickness() {
        // Flat 4x4 plate: exact volume = area * thickness.
        let plane = surface_from_grid(&flat_grid(4, 2.0), 2, 2).expect("plane");
        let shell = offset_surface_shell(&plane, 0.4, 6, 5);
        assert_valid_mesh(&shell);
        let volume = signed_volume(&shell);
        assert!(volume > 0.0, "shell volume {volume}");
        assert!((volume - 16.0 * 0.4).abs() < 1e-3, "volume {volume}");
        let size = bbox_size(&shell);
        assert!((size.z - 0.4).abs() < 1e-4, "thickness {}", size.z);
        assert!((size.x - 4.0).abs() < 1e-4 && (size.y - 4.0).abs() < 1e-4);
        // Top + bottom caps and four skirt walls, 2 triangles per quad.
        assert_eq!(shell.triangle_count(), 2 * 6 * 5 + 2 * 6 * 5 + 2 * (2 * (6 + 5)));
        // Curved dome shell keeps positive volume too.
        let dome = surface_from_grid(&dome_grid(5, 2.0, 1.5), 3, 3).expect("dome");
        let dome_shell = offset_surface_shell(&dome, 0.3, 8, 8);
        assert_valid_mesh(&dome_shell);
        assert!(signed_volume(&dome_shell) > 1.0);
    }

    #[test]
    fn panelize_quad_grid_produces_frames_and_glass() {
        let dome = surface_from_grid(&dome_grid(5, 2.0, 1.5), 3, 3).expect("dome");
        let (frames, panels) = panelize_quad_grid(&dome, 4, 3, 0.08, 0.12, true);
        assert_eq!(frames.name, "Quad Panel Frames");
        assert_eq!(panels.name, "Quad Glass Panels");
        assert_valid_mesh(&frames);
        assert_valid_mesh(&panels);
        // 15 + 16 struts of 12 triangles; 12 glass prisms of 12 triangles.
        assert_eq!(frames.triangle_count(), 31 * 12);
        assert_eq!(panels.triangle_count(), 12 * 12);
        assert!(signed_volume(&frames) > 0.0);
        assert!(signed_volume(&panels) > 0.0);
        // Without inset glass the panel mesh is empty but still named.
        let (frames2, panels2) = panelize_quad_grid(&dome, 4, 3, 0.08, 0.12, false);
        assert_valid_mesh(&frames2);
        assert_eq!(panels2.name, "Quad Glass Panels");
        assert!(panels2.positions.is_empty());
        assert_eq!(panels2.triangle_count(), 0);
        assert_eq!(frames2.triangle_count(), frames.triangle_count());
    }

    #[test]
    fn panelize_diagrid_produces_struts_and_diamond_panels() {
        let dome = surface_from_grid(&dome_grid(5, 2.0, 1.5), 3, 3).expect("dome");
        let (frames, panels) = panelize_diagrid(&dome, 4, 4, 0.07, 0.12, true);
        assert_eq!(frames.name, "Diagrid Frames");
        assert_eq!(panels.name, "Diagrid Glass Panels");
        assert_valid_mesh(&frames);
        assert_valid_mesh(&panels);
        assert!(frames.triangle_count() >= 12 * 16, "frames {}", frames.triangle_count());
        // 5 full diamonds (12 tris each) + 8 boundary triangles (8 tris).
        assert_eq!(panels.triangle_count(), 5 * 12 + 8 * 8);
        assert!(signed_volume(&frames) > 0.0);
        assert!(signed_volume(&panels) > 0.0);
        let (frames2, panels2) = panelize_diagrid(&dome, 4, 4, 0.07, 0.12, false);
        assert_valid_mesh(&frames2);
        assert!(panels2.positions.is_empty());
        assert_eq!(frames2.triangle_count(), frames.triangle_count());
    }

    #[test]
    fn panelize_hex_grid_produces_hex_cells() {
        let dome = surface_from_grid(&dome_grid(5, 2.0, 1.5), 3, 3).expect("dome");
        let (frames, panels) = panelize_hex_grid(&dome, 4, 3, 0.07, 0.12, true);
        assert_eq!(frames.name, "Hex Panel Frames");
        assert_eq!(panels.name, "Hex Glass Panels");
        assert_valid_mesh(&frames);
        assert_valid_mesh(&panels);
        assert!(frames.triangle_count() > 0);
        assert!(panels.triangle_count() > 100, "panels {}", panels.triangle_count());
        assert!(signed_volume(&frames) > 0.0);
        assert!(signed_volume(&panels) > 0.0);
        // Hex corners lie on the dome: frame bbox stays near the surface.
        let size = bbox_size(&frames);
        assert!(size.x > 3.0 && size.y > 3.0 && size.z > 0.5);
        let (_frames2, panels2) = panelize_hex_grid(&dome, 4, 3, 0.07, 0.12, false);
        assert_valid_mesh(&_frames2);
        assert!(panels2.positions.is_empty());
    }

    #[test]
    fn panelize_louvers_rotates_blades_with_open_angle() {
        let plane = surface_from_grid(&flat_grid(4, 3.0), 2, 2).expect("plane");
        // Multi-cell counts: one 12-triangle blade box per cell.
        let multi = panelize_louvers(&plane, 3, 2, 0.6, 0.05, 0.0, true);
        assert_eq!(multi.triangle_count(), 6 * 12);
        assert!(signed_volume(&multi) > 0.0);
        // Single blade: bbox legs are exactly chord vs. thickness.
        let closed = panelize_louvers(&plane, 1, 1, 0.6, 0.05, 0.0, true);
        let open = panelize_louvers(&plane, 1, 1, 0.6, 0.05, std::f64::consts::FRAC_PI_2, true);
        assert_eq!(closed.name, "Surface Louvers");
        assert_valid_mesh(&closed);
        assert_valid_mesh(&open);
        assert_eq!(closed.triangle_count(), 12);
        assert_eq!(open.triangle_count(), 12);
        assert!(signed_volume(&closed) > 0.0);
        assert!(signed_volume(&open) > 0.0);
        // Closed: chord lies in the surface (y), only thickness in z.
        let closed_size = bbox_size(&closed);
        assert!((closed_size.y - 0.6).abs() < 1e-4, "closed y {}", closed_size.y);
        assert!((closed_size.z - 0.05).abs() < 1e-4, "closed z {}", closed_size.z);
        // Open 90 degrees: chord stands in z, only thickness in y.
        let open_size = bbox_size(&open);
        assert!((open_size.z - 0.6).abs() < 1e-4, "open z {}", open_size.z);
        assert!((open_size.y - 0.05).abs() < 1e-4, "open y {}", open_size.y);
        // The orientation visibly changes with the angle.
        assert!((open_size.z - closed_size.z).abs() > 0.4);
        assert!((open_size.y - closed_size.y).abs() > 0.4);
        // Blades running along v behave the same way, transposed.
        let closed_v = panelize_louvers(&plane, 1, 1, 0.6, 0.05, 0.0, false);
        let size_v = bbox_size(&closed_v);
        assert!((size_v.x - 0.6).abs() < 1e-4, "closed_v x {}", size_v.x);
        assert!((size_v.z - 0.05).abs() < 1e-4, "closed_v z {}", size_v.z);
    }

    #[test]
    fn panelization_works_on_curved_saddle_surface() {
        let saddle = surface_from_grid(&saddle_grid(5, 2.0), 3, 3).expect("saddle");
        let centre_z = saddle.evaluate(0.5, 0.5).z;
        assert!(centre_z.abs() < 1e-9, "saddle centre {centre_z}");

        let shell = offset_surface_shell(&saddle, 0.3, 6, 6);
        assert_valid_mesh(&shell);
        assert!(signed_volume(&shell) > 0.0);

        let (quad_frames, quad_panels) = panelize_quad_grid(&saddle, 3, 3, 0.07, 0.11, true);
        assert_valid_mesh(&quad_frames);
        assert_valid_mesh(&quad_panels);
        assert!(signed_volume(&quad_frames) > 0.0);
        assert!(signed_volume(&quad_panels) > 0.0);

        let (diag_frames, diag_panels) = panelize_diagrid(&saddle, 4, 4, 0.07, 0.11, true);
        assert_valid_mesh(&diag_frames);
        assert_valid_mesh(&diag_panels);
        assert!(!diag_frames.positions.is_empty());
        assert!(!diag_panels.positions.is_empty());
        assert!(signed_volume(&diag_frames) > 0.0);
        assert!(signed_volume(&diag_panels) > 0.0);

        let (hex_frames, hex_panels) = panelize_hex_grid(&saddle, 3, 3, 0.07, 0.11, true);
        assert_valid_mesh(&hex_frames);
        assert_valid_mesh(&hex_panels);
        assert!(signed_volume(&hex_frames) > 0.0);
        assert!(signed_volume(&hex_panels) > 0.0);

        let louvers = panelize_louvers(&saddle, 3, 3, 0.5, 0.05, std::f64::consts::FRAC_PI_4, true);
        assert_valid_mesh(&louvers);
        assert!(signed_volume(&louvers) > 0.0);
    }
}
