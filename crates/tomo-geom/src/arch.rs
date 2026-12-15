//! General-purpose architectural and extreme detailing primitives.
//!
//! All coordinates are right-handed Z-up (`X` = length/width,
//! `Y` = depth, `Z` = vertical height). Every constructor returns a
//! valid closed/clean [`TriMesh`] with outward unit normals and zero
//! NaNs: non-finite or non-positive input dimensions are sanitised to
//! zero (yielding an empty but valid mesh when a core dimension is
//! missing) rather than propagating NaNs into vertex positions.

use crate::{TriMesh, Vec3};

const EPS: f64 = 1e-12;

fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

fn positive_dim(value: f64) -> f64 {
    let value = finite_or_zero(value);
    if value > 0.0 {
        value
    } else {
        0.0
    }
}

fn clean_origin(origin: Vec3) -> Vec3 {
    Vec3::new(
        finite_or_zero(origin.x),
        finite_or_zero(origin.y),
        finite_or_zero(origin.z),
    )
}

/// Adds an axis-aligned box (`min`..`max`) as 12 outward-facing
/// flat-shaded triangles plus its 12 wireframe edges.
/// Degenerate (zero-thickness) boxes are skipped entirely.
fn add_box(mesh: &mut TriMesh, min: Vec3, max: Vec3) {
    if max.x - min.x <= EPS || max.y - min.y <= EPS || max.z - min.z <= EPS {
        return;
    }
    let c = [
        Vec3::new(min.x, min.y, min.z), // 0
        Vec3::new(max.x, min.y, min.z), // 1
        Vec3::new(max.x, max.y, min.z), // 2
        Vec3::new(min.x, max.y, min.z), // 3
        Vec3::new(min.x, min.y, max.z), // 4
        Vec3::new(max.x, min.y, max.z), // 5
        Vec3::new(max.x, max.y, max.z), // 6
        Vec3::new(min.x, max.y, max.z), // 7
    ];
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
}

/// 2D cross product `(b - a) x (c - a)` (the Z component).
fn cross2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn point_in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    // Inclusive of the boundary: a reflex vertex lying exactly on the
    // ear's diagonal (prev..next edge) must also disqualify the ear,
    // otherwise the clipped triangle overlaps the remaining polygon
    // (e.g. the L-shape notch corner lying on the (0,2)-(2,0) diagonal).
    cross2(a, b, p) >= -EPS && cross2(b, c, p) >= -EPS && cross2(c, a, p) >= -EPS
}

/// Signed shoelace area; positive for counter-clockwise rings.
fn signed_area(poly: &[[f64; 2]]) -> f64 {
    let mut area = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        area += a[0] * b[1] - b[0] * a[1];
    }
    area * 0.5
}

/// Ear-clipping triangulation of a CCW simple polygon. Returns index
/// triples into `poly`. Collinear vertices are dropped without
/// emitting a degenerate triangle; a fan is the last-resort fallback
/// if numerical noise ever leaves no ear.
fn ear_clip(poly: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let mut indices: Vec<usize> = (0..n).collect();
    let mut triangles: Vec<[usize; 3]> = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = 0usize;
    while indices.len() > 3 {
        guard += 1;
        if guard > n * n * 4 + 1024 {
            break;
        }
        let len = indices.len();
        let mut clipped = false;
        for pos in 0..len {
            let i_prev = indices[(pos + len - 1) % len];
            let i_curr = indices[pos];
            let i_next = indices[(pos + 1) % len];
            let (a, b, c) = (poly[i_prev], poly[i_curr], poly[i_next]);
            if cross2(a, b, c) <= EPS {
                continue;
            }
            let mut is_ear = true;
            for &vi in &indices {
                if vi == i_prev || vi == i_curr || vi == i_next {
                    continue;
                }
                if point_in_triangle(poly[vi], a, b, c) {
                    is_ear = false;
                    break;
                }
            }
            if is_ear {
                triangles.push([i_prev, i_curr, i_next]);
                indices.remove(pos);
                clipped = true;
                break;
            }
        }
        if clipped {
            continue;
        }
        // No ear found: drop a collinear vertex (emits no triangle).
        let mut dropped = false;
        for pos in 0..len {
            let i_prev = indices[(pos + len - 1) % len];
            let i_curr = indices[pos];
            let i_next = indices[(pos + 1) % len];
            if cross2(poly[i_prev], poly[i_curr], poly[i_next]).abs() <= EPS {
                indices.remove(pos);
                dropped = true;
                break;
            }
        }
        if !dropped {
            break;
        }
    }
    if indices.len() == 3 {
        let (a, b, c) = (poly[indices[0]], poly[indices[1]], poly[indices[2]]);
        if cross2(a, b, c) > EPS {
            triangles.push([indices[0], indices[1], indices[2]]);
        }
    } else if indices.len() > 3 {
        for k in 1..indices.len() - 1 {
            let tri = [indices[0], indices[k], indices[k + 1]];
            if cross2(poly[tri[0]], poly[tri[1]], poly[tri[2]]) > EPS {
                triangles.push(tri);
            }
        }
    }
    triangles
}

/// Extrudes a (world-XY) simple polygon from `z0` to `z0 + height`
/// with ear-clipped flat caps and vertical side quads. Either ring
/// orientation is accepted. Any non-finite point, fewer than three
/// distinct points, or a zero-area ring yields an empty mesh.
fn extrude_polygon(name: &str, profile: &[[f64; 2]], z0: f64, height: f64) -> TriMesh {
    let mut mesh = TriMesh::new(name);
    let height = positive_dim(height);
    if height <= EPS || !z0.is_finite() {
        return mesh;
    }
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(profile.len());
    for &p in profile {
        if !p[0].is_finite() || !p[1].is_finite() {
            return mesh;
        }
        let duplicate = points.last().is_some_and(|last: &[f64; 2]| {
            let dx = last[0] - p[0];
            let dy = last[1] - p[1];
            (dx * dx + dy * dy).sqrt() <= EPS
        });
        if !duplicate {
            points.push(p);
        }
    }
    while points.len() > 1 {
        let first = points[0];
        let last = points[points.len() - 1];
        let dx = first[0] - last[0];
        let dy = first[1] - last[1];
        if (dx * dx + dy * dy).sqrt() <= EPS {
            points.pop();
        } else {
            break;
        }
    }
    if points.len() < 3 {
        return mesh;
    }
    let area = signed_area(&points);
    if area.abs() <= EPS {
        return mesh;
    }
    if area < 0.0 {
        points.reverse();
    }
    let triangles = ear_clip(&points);
    if triangles.is_empty() {
        return mesh;
    }
    let z1 = z0 + height;
    let bottom: Vec<Vec3> = points.iter().map(|p| Vec3::new(p[0], p[1], z0)).collect();
    let top: Vec<Vec3> = points.iter().map(|p| Vec3::new(p[0], p[1], z1)).collect();
    let n = points.len();
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.add_quad(bottom[i], bottom[j], top[j], top[i]);
    }
    for tri in &triangles {
        mesh.add_triangle(top[tri[0]], top[tri[1]], top[tri[2]]);
        mesh.add_triangle(bottom[tri[0]], bottom[tri[2]], bottom[tri[1]]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.add_edge(bottom[i], bottom[j]);
        mesh.add_edge(top[i], top[j]);
        mesh.add_edge(bottom[i], top[i]);
    }
    mesh.compute_flat_normals();
    mesh
}

fn unique_sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<f64> = Vec::with_capacity(values.len());
    for value in values {
        let duplicate = out.last().is_some_and(|last: &f64| (value - last).abs() <= 1e-9);
        if !duplicate {
            out.push(value);
        }
    }
    out
}

/// Builds an architectural recessed structural bay / brise-soleil
/// loggia box centered in X/Y at `origin` with its base at
/// `origin.z` (total `width` x `depth` x `height`): a bottom slab, a
/// top slab, left and right cheek walls spanning the inner height,
/// and an optional recessed back wall at `+depth/2 - wall_t/2`.
/// Named `"Box Frame"`.
pub fn make_box_frame(
    width: f64,
    depth: f64,
    height: f64,
    wall_t: f64,
    slab_t: f64,
    back_wall: bool,
    origin: Vec3,
) -> TriMesh {
    let origin = clean_origin(origin);
    let width = positive_dim(width);
    let depth = positive_dim(depth);
    let height = positive_dim(height);
    let mut mesh = TriMesh::new("Box Frame");
    if width <= EPS || depth <= EPS || height <= EPS {
        return mesh;
    }
    let wall_x = finite_or_zero(wall_t).clamp(0.0, width * 0.5);
    let wall_back = finite_or_zero(wall_t).clamp(0.0, depth);
    let slab = finite_or_zero(slab_t).clamp(0.0, height * 0.5);

    let x0 = origin.x - width * 0.5;
    let x1 = origin.x + width * 0.5;
    let y0 = origin.y - depth * 0.5;
    let y1 = origin.y + depth * 0.5;
    let z0 = origin.z;
    let z1 = z0 + height;
    let inner_z0 = z0 + slab;
    let inner_z1 = z1 - slab;

    // Bottom and top slabs.
    add_box(
        &mut mesh,
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y1, z0 + slab),
    );
    add_box(
        &mut mesh,
        Vec3::new(x0, y0, z1 - slab),
        Vec3::new(x1, y1, z1),
    );
    // Left and right cheek walls.
    add_box(
        &mut mesh,
        Vec3::new(x0, y0, inner_z0),
        Vec3::new(x0 + wall_x, y1, inner_z1),
    );
    add_box(
        &mut mesh,
        Vec3::new(x1 - wall_x, y0, inner_z0),
        Vec3::new(x1, y1, inner_z1),
    );
    // Optional recessed back wall (flush with the +Y face).
    if back_wall {
        add_box(
            &mut mesh,
            Vec3::new(x0 + wall_x, y1 - wall_back, inner_z0),
            Vec3::new(x1 - wall_x, y1, inner_z1),
        );
    }
    mesh.compute_flat_normals();
    mesh
}

/// Builds a detailed curtain-wall / recessed commercial window bay
/// facing `-Y`, centered at `(origin.x, origin.y)` with its sill at
/// `origin.z`: an outer perimeter frame (head, sill, jambs) of depth
/// `recess_depth`, `cols - 1` interior vertical mullions and
/// `rows - 1` horizontal transoms at `recess_depth * 0.55` depth, and
/// a recessed glass pane at the rear of the recess. Returns
/// `(frame, glass)` named `"Window Frame"` and `"Window Glass"`.
#[allow(clippy::too_many_arguments)]
pub fn make_window_bay(
    width: f64,
    height: f64,
    recess_depth: f64,
    frame_w: f64,
    cols: usize,
    rows: usize,
    mullion_w: f64,
    origin: Vec3,
) -> (TriMesh, TriMesh) {
    let origin = clean_origin(origin);
    let width = positive_dim(width);
    let height = positive_dim(height);
    let recess = positive_dim(recess_depth);
    let mut frame = TriMesh::new("Window Frame");
    let mut glass = TriMesh::new("Window Glass");
    if width <= EPS || height <= EPS {
        return (frame, glass);
    }
    let frame_w = finite_or_zero(frame_w).clamp(0.0, width.min(height) * 0.5);
    let mullion_w = positive_dim(mullion_w);
    let cols = cols.max(1);
    let rows = rows.max(1);

    let x0 = origin.x - width * 0.5;
    let x1 = origin.x + width * 0.5;
    let y0 = origin.y - recess * 0.5;
    let y1 = origin.y + recess * 0.5;
    let z0 = origin.z;
    let z1 = z0 + height;
    let inner_x0 = x0 + frame_w;
    let inner_x1 = x1 - frame_w;
    let inner_z0 = z0 + frame_w;
    let inner_z1 = z1 - frame_w;

    // Sill, head, left jamb, right jamb.
    add_box(
        &mut frame,
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y1, z0 + frame_w),
    );
    add_box(
        &mut frame,
        Vec3::new(x0, y0, z1 - frame_w),
        Vec3::new(x1, y1, z1),
    );
    add_box(
        &mut frame,
        Vec3::new(x0, y0, inner_z0),
        Vec3::new(inner_x0, y1, inner_z1),
    );
    add_box(
        &mut frame,
        Vec3::new(inner_x1, y0, inner_z0),
        Vec3::new(x1, y1, inner_z1),
    );

    // Interior mullions / transoms, centered in the recess depth.
    let mullion_depth = recess * 0.55;
    let my0 = origin.y - mullion_depth * 0.5;
    let my1 = origin.y + mullion_depth * 0.5;
    for i in 1..cols {
        let cx = x0 + width * (i as f64 / cols as f64);
        add_box(
            &mut frame,
            Vec3::new(cx - mullion_w * 0.5, my0, inner_z0),
            Vec3::new(cx + mullion_w * 0.5, my1, inner_z1),
        );
    }
    for j in 1..rows {
        let cz = z0 + height * (j as f64 / rows as f64);
        add_box(
            &mut frame,
            Vec3::new(inner_x0, my0, cz - mullion_w * 0.5),
            Vec3::new(inner_x1, my1, cz + mullion_w * 0.5),
        );
    }
    frame.compute_flat_normals();

    // Recessed glass pane at the rear of the recess.
    let glass_t = (recess * 0.12).max(0.02);
    if inner_x1 > inner_x0 && inner_z1 > inner_z0 {
        add_box(
            &mut glass,
            Vec3::new(inner_x0, y1 - glass_t, inner_z0),
            Vec3::new(inner_x1, y1, inner_z1),
        );
        glass.compute_flat_normals();
    }
    (frame, glass)
}

/// Builds a deeply fluted curved facade pier: a closed XY
/// cross-section with a flat back (`y = +depth/2`), side returns
/// (`x = +/-width/2`) and a front face (`y = -depth/2`) carved
/// inward with a smooth concave parabolic flute of depth
/// `flute_depth` sampled across `flute_segments.max(6)` segments,
/// plus crisp outer shoulder fillets of `width * 0.12` on each side.
/// Extruded from `origin.z` to `origin.z + height` with flat caps;
/// watertight. Named `"Fluted Pier"`.
pub fn make_fluted_pier(
    width: f64,
    depth: f64,
    height: f64,
    flute_depth: f64,
    flute_segments: usize,
    origin: Vec3,
) -> TriMesh {
    let origin = clean_origin(origin);
    let width = positive_dim(width);
    let depth = positive_dim(depth);
    let height = positive_dim(height);
    if width <= EPS || depth <= EPS || height <= EPS {
        return TriMesh::new("Fluted Pier");
    }
    let hw = width * 0.5;
    let hd = depth * 0.5;
    let shoulder = width * 0.12;
    let flute_w = width - 2.0 * shoulder;
    // Keep the carved front strictly inside the back face.
    let flute_depth = finite_or_zero(flute_depth).clamp(0.0, depth * 0.95);
    let segments = flute_segments.max(6);

    let mut points: Vec<[f64; 2]> = Vec::with_capacity(segments + 5);
    // Front-left corner, then the left shoulder out to the flute.
    points.push([origin.x - hw, origin.y - hd]);
    for i in 0..=segments {
        let t = i as f64 / segments as f64;
        let x = -hw + shoulder + t * flute_w;
        let u = 2.0 * t - 1.0;
        let y = -hd + flute_depth * (1.0 - u * u);
        points.push([origin.x + x, origin.y + y]);
    }
    // Right shoulder, right return, flat back, close along the left.
    points.push([origin.x + hw, origin.y - hd]);
    points.push([origin.x + hw, origin.y + hd]);
    points.push([origin.x - hw, origin.y + hd]);
    extrude_polygon("Fluted Pier", &points, origin.z, height)
}

/// Builds a sculpted tapered piloti / modernist structural column:
/// a rectangular frustum centered in X/Y at `origin`, with a
/// `bottom_w` x `bottom_d` base at `origin.z` and a `top_w` x
/// `top_d` top at `origin.z + height`. Watertight; for proportional
/// top/bottom rectangles the volume is exactly
/// `height / 3 * (A1 + A2 + sqrt(A1 * A2))`. Named `"Tapered Piloti"`.
pub fn make_tapered_piloti(
    bottom_w: f64,
    bottom_d: f64,
    top_w: f64,
    top_d: f64,
    height: f64,
    origin: Vec3,
) -> TriMesh {
    let origin = clean_origin(origin);
    let bottom_w = positive_dim(bottom_w);
    let bottom_d = positive_dim(bottom_d);
    let top_w = positive_dim(top_w);
    let top_d = positive_dim(top_d);
    let height = positive_dim(height);
    let mut mesh = TriMesh::new("Tapered Piloti");
    if bottom_w <= EPS || bottom_d <= EPS || height <= EPS {
        return mesh;
    }
    let (hbw, hbd) = (bottom_w * 0.5, bottom_d * 0.5);
    let (htw, htd) = (top_w * 0.5, top_d * 0.5);
    let z0 = origin.z;
    let z1 = z0 + height;
    let b = [
        Vec3::new(origin.x - hbw, origin.y - hbd, z0),
        Vec3::new(origin.x + hbw, origin.y - hbd, z0),
        Vec3::new(origin.x + hbw, origin.y + hbd, z0),
        Vec3::new(origin.x - hbw, origin.y + hbd, z0),
    ];
    let t = [
        Vec3::new(origin.x - htw, origin.y - htd, z1),
        Vec3::new(origin.x + htw, origin.y - htd, z1),
        Vec3::new(origin.x + htw, origin.y + htd, z1),
        Vec3::new(origin.x - htw, origin.y + htd, z1),
    ];
    for i in 0..4 {
        let j = (i + 1) % 4;
        if t[i].distance(t[j]) <= EPS {
            // Collapsed top edge: the side face is a single triangle.
            mesh.add_triangle(b[i], b[j], t[i]);
        } else {
            mesh.add_quad(b[i], b[j], t[j], t[i]);
        }
    }
    if top_w > EPS && top_d > EPS {
        mesh.add_quad(t[0], t[1], t[2], t[3]); // top (+Z)
    }
    mesh.add_quad(b[0], b[3], b[2], b[1]); // bottom (-Z)
    for i in 0..4 {
        let j = (i + 1) % 4;
        mesh.add_edge(b[i], b[j]);
        if top_w > EPS && top_d > EPS {
            mesh.add_edge(t[i], t[j]);
        }
        mesh.add_edge(b[i], t[i]);
    }
    mesh.compute_flat_normals();
    mesh
}

/// Builds an architectural wall along `+X` (`x` in `[0, length]`,
/// centered in `Y` with `thickness`, `z` in `[0, height]`, all offset
/// by `origin`) with clean rectangular door/window cutouts. Each
/// opening is `(x_start, z_start, open_w, open_h)` clamped to the
/// wall rectangle. The wall is assembled on the grid formed by every
/// opening edge: each cell whose center lies outside all openings
/// becomes a solid box, which is robust for overlapping openings.
/// Named `"Wall"`.
pub fn make_wall_with_openings(
    length: f64,
    thickness: f64,
    height: f64,
    openings: &[(f64, f64, f64, f64)],
    origin: Vec3,
) -> TriMesh {
    let origin = clean_origin(origin);
    let length = positive_dim(length);
    let thickness = positive_dim(thickness);
    let height = positive_dim(height);
    let mut mesh = TriMesh::new("Wall");
    if length <= EPS || thickness <= EPS || height <= EPS {
        return mesh;
    }
    // Clamped, non-empty opening rectangles (local wall coordinates).
    let mut rects: Vec<(f64, f64, f64, f64)> = Vec::new();
    for &(xs, zs, ow, oh) in openings {
        if !xs.is_finite() || !zs.is_finite() || !ow.is_finite() || !oh.is_finite() {
            continue;
        }
        if ow <= 0.0 || oh <= 0.0 {
            continue;
        }
        let x0 = xs.clamp(0.0, length);
        let x1 = (xs + ow).clamp(0.0, length);
        let z0 = zs.clamp(0.0, height);
        let z1 = (zs + oh).clamp(0.0, height);
        if x1 > x0 && z1 > z0 {
            rects.push((x0, z0, x1, z1));
        }
    }
    let mut xs = vec![0.0, length];
    let mut zs = vec![0.0, height];
    for &(x0, z0, x1, z1) in &rects {
        xs.push(x0);
        xs.push(x1);
        zs.push(z0);
        zs.push(z1);
    }
    let xs = unique_sorted(xs);
    let zs = unique_sorted(zs);
    let y0 = origin.y - thickness * 0.5;
    let y1 = origin.y + thickness * 0.5;
    for i in 0..xs.len().saturating_sub(1) {
        for j in 0..zs.len().saturating_sub(1) {
            let cx = (xs[i] + xs[i + 1]) * 0.5;
            let cz = (zs[j] + zs[j + 1]) * 0.5;
            let inside = rects
                .iter()
                .any(|&(ox0, oz0, ox1, oz1)| cx >= ox0 && cx <= ox1 && cz >= oz0 && cz <= oz1);
            if inside {
                continue;
            }
            add_box(
                &mut mesh,
                Vec3::new(origin.x + xs[i], y0, origin.z + zs[j]),
                Vec3::new(origin.x + xs[i + 1], y1, origin.z + zs[j + 1]),
            );
        }
    }
    mesh.compute_flat_normals();
    mesh
}

/// Builds a solid stepped architectural stair flight rising along
/// `+Y` and `+Z` from `origin` (its bottom front corner): each step
/// `i` has `width` in X, tread `run` in Y, and a cumulative riser
/// height of `(i + 1) * rise`, with a solid stepped base. The result
/// is one clean watertight solid. Named `"Stair Flight"`.
pub fn make_stair_flight(
    width: f64,
    rise: f64,
    run: f64,
    steps: usize,
    origin: Vec3,
) -> TriMesh {
    let origin = clean_origin(origin);
    let width = positive_dim(width);
    let rise = positive_dim(rise);
    let run = positive_dim(run);
    let mut mesh = TriMesh::new("Stair Flight");
    if width <= EPS || rise <= EPS || run <= EPS || steps == 0 {
        return mesh;
    }
    let x0 = origin.x;
    let x1 = x0 + width;
    let y0 = origin.y;
    let z0 = origin.z;
    let total_y = steps as f64 * run;
    let total_z = steps as f64 * rise;

    // Bottom (-Z) and back (+Y) faces.
    mesh.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y0 + total_y, z0),
        Vec3::new(x1, y0 + total_y, z0),
        Vec3::new(x1, y0, z0),
    );
    mesh.add_quad(
        Vec3::new(x1, y0 + total_y, z0),
        Vec3::new(x0, y0 + total_y, z0),
        Vec3::new(x0, y0 + total_y, z0 + total_z),
        Vec3::new(x1, y0 + total_y, z0 + total_z),
    );
    for i in 0..steps {
        let y_low = y0 + i as f64 * run;
        let y_high = y_low + run;
        let z_top = z0 + (i + 1) as f64 * rise;
        let z_prev = z0 + i as f64 * rise;
        // Tread (+Z).
        mesh.add_quad(
            Vec3::new(x0, y_low, z_top),
            Vec3::new(x1, y_low, z_top),
            Vec3::new(x1, y_high, z_top),
            Vec3::new(x0, y_high, z_top),
        );
        // Riser (-Y); for step 0 this spans the full front face.
        mesh.add_quad(
            Vec3::new(x0, y_low, z_prev),
            Vec3::new(x1, y_low, z_prev),
            Vec3::new(x1, y_low, z_top),
            Vec3::new(x0, y_low, z_top),
        );
        // Stepped side caps (one rectangle per step band).
        mesh.add_quad(
            Vec3::new(x0, y_high, z0),
            Vec3::new(x0, y_low, z0),
            Vec3::new(x0, y_low, z_top),
            Vec3::new(x0, y_high, z_top),
        );
        mesh.add_quad(
            Vec3::new(x1, y_low, z0),
            Vec3::new(x1, y_high, z0),
            Vec3::new(x1, y_high, z_top),
            Vec3::new(x1, y_low, z_top),
        );
    }
    // Stepped side profile wireframe plus cross ties.
    let mut profile: Vec<(f64, f64)> = vec![(y0, z0), (y0 + total_y, z0), (y0 + total_y, z0 + total_z)];
    for i in (0..steps).rev() {
        let y_low = y0 + i as f64 * run;
        profile.push((y_low, z0 + (i + 1) as f64 * rise));
        if i > 0 {
            profile.push((y_low, z0 + i as f64 * rise));
        }
    }
    for &x in &[x0, x1] {
        for k in 0..profile.len() {
            let (ya, za) = profile[k];
            let (yb, zb) = profile[(k + 1) % profile.len()];
            mesh.add_edge(Vec3::new(x, ya, za), Vec3::new(x, yb, zb));
        }
    }
    for &(y, z) in &profile {
        mesh.add_edge(Vec3::new(x0, y, z), Vec3::new(x1, y, z));
    }
    mesh.compute_flat_normals();
    mesh
}

/// General-purpose 2D polygon extrusion along `+Z` (from
/// `origin.z` to `origin.z + height`) for arbitrary architectural
/// moldings, spandrels, curved mullions, parapets, or custom floor
/// plates. `profile_xy` points are offset by `(origin.x, origin.y)`.
/// Handles convex and non-convex simple polygons via ear-clipping
/// caps (with automatic CCW orientation correction) plus vertical
/// side quads. Named `"Extruded Profile"`.
pub fn make_extruded_profile(profile_xy: &[[f64; 2]], height: f64, origin: Vec3) -> TriMesh {
    let origin = clean_origin(origin);
    let world: Vec<[f64; 2]> = profile_xy
        .iter()
        .map(|p| [origin.x + p[0], origin.y + p[1]])
        .collect();
    extrude_polygon("Extruded Profile", &world, origin.z, height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_volume_and_area;

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() <= tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn vol(mesh: &TriMesh) -> f64 {
        mesh_volume_and_area(mesh).0
    }

    fn assert_valid(mesh: &TriMesh) {
        assert!(!mesh.positions.is_empty(), "empty mesh");
        assert!(mesh.triangle_count() > 0);
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        for p in &mesh.positions {
            assert!(p.iter().all(|v| v.is_finite()), "non-finite position {p:?}");
        }
        for n in &mesh.normals {
            assert!(n.iter().all(|v| v.is_finite()), "non-finite normal {n:?}");
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            assert!(
                (b - a).cross(c - a).length() > 1e-9,
                "degenerate triangle"
            );
        }
    }

    fn assert_bbox(mesh: &TriMesh, min: Vec3, max: Vec3) {
        let bbox = mesh.bounding_box();
        assert!(bbox.is_valid(), "invalid bbox");
        approx(bbox.min.x, min.x, 1e-4);
        approx(bbox.min.y, min.y, 1e-4);
        approx(bbox.min.z, min.z, 1e-4);
        approx(bbox.max.x, max.x, 1e-4);
        approx(bbox.max.y, max.y, 1e-4);
        approx(bbox.max.z, max.z, 1e-4);
    }

    #[test]
    fn box_frame_bbox_volume_and_back_wall() {
        let mesh = make_box_frame(4.0, 3.0, 3.0, 0.2, 0.25, true, Vec3::new(10.0, 20.0, 5.0));
        assert_eq!(mesh.name, "Box Frame");
        assert_valid(&mesh);
        assert_bbox(
            &mesh,
            Vec3::new(8.0, 18.5, 5.0),
            Vec3::new(12.0, 21.5, 8.0),
        );
        // Slabs 2*4*3*0.25 + cheeks 2*0.2*3*2.5 + back 3.6*0.2*2.5.
        approx(vol(&mesh), 6.0 + 3.0 + 1.8, 1e-3);
        assert_eq!(mesh.triangle_count(), 5 * 12);

        let open = make_box_frame(4.0, 3.0, 3.0, 0.2, 0.25, false, Vec3::new(10.0, 20.0, 5.0));
        assert_valid(&open);
        assert_eq!(open.triangle_count(), 4 * 12);
        approx(vol(&open), 9.0, 1e-3);
    }

    #[test]
    fn window_bay_frame_and_glass() {
        let (frame, glass) = make_window_bay(
            4.0,
            3.0,
            0.4,
            0.15,
            3,
            2,
            0.08,
            Vec3::new(1.0, 2.0, 3.0),
        );
        assert_eq!(frame.name, "Window Frame");
        assert_eq!(glass.name, "Window Glass");
        assert_valid(&frame);
        assert_valid(&glass);
        assert_bbox(
            &frame,
            Vec3::new(-1.0, 1.8, 3.0),
            Vec3::new(3.0, 2.2, 6.0),
        );
        // 4 perimeter boxes + 2 mullions + 1 transom.
        assert_eq!(frame.triangle_count(), (4 + 2 + 1) * 12);
        assert_eq!(glass.triangle_count(), 12);
        // Glass: inner opening, rear-aligned, t = max(0.02, 0.4*0.12).
        let glass_t = (0.4f64 * 0.12).max(0.02);
        assert_bbox(
            &glass,
            Vec3::new(-0.85, 2.2 - glass_t, 3.15),
            Vec3::new(2.85, 2.2, 5.85),
        );
        approx(vol(&glass), 3.7 * glass_t * 2.7, 1e-3);
    }

    #[test]
    fn fluted_pier_concave_front_and_volume() {
        let mesh = make_fluted_pier(2.0, 1.0, 3.0, 0.25, 12, Vec3::new(5.0, 5.0, 2.0));
        assert_eq!(mesh.name, "Fluted Pier");
        assert_valid(&mesh);
        assert_bbox(
            &mesh,
            Vec3::new(4.0, 4.5, 2.0),
            Vec3::new(6.0, 5.5, 5.0),
        );
        // Deepest carved point at the flute centre: y = 5 - 0.5 + 0.25.
        let has_centre = mesh
            .positions
            .iter()
            .any(|p| (f64::from(p[1]) - 4.75).abs() < 1e-4);
        assert!(has_centre, "flute centre vertex missing");
        // Shoulders remain on the front plane y = 4.5.
        let has_shoulder = mesh
            .positions
            .iter()
            .any(|p| (f64::from(p[1]) - 4.5).abs() < 1e-4);
        assert!(has_shoulder, "front shoulder vertex missing");
        // Less than the full 2*1*3 box, carved by the parabolic flute.
        let volume = vol(&mesh);
        assert!(volume > 5.0 && volume < 5.5, "fluted volume {volume}");
    }

    #[test]
    fn tapered_piloti_frustum_volume() {
        let mesh = make_tapered_piloti(2.0, 2.0, 1.0, 1.0, 3.0, Vec3::new(0.0, 0.0, 10.0));
        assert_eq!(mesh.name, "Tapered Piloti");
        assert_valid(&mesh);
        assert_eq!(mesh.triangle_count(), 12);
        assert_bbox(
            &mesh,
            Vec3::new(-1.0, -1.0, 10.0),
            Vec3::new(1.0, 1.0, 13.0),
        );
        // h/3 * (A1 + A2 + sqrt(A1*A2)) = 3/3 * (4 + 1 + 2).
        approx(vol(&mesh), 7.0, 1e-3);

        let rect = make_tapered_piloti(4.0, 2.0, 2.0, 1.0, 2.0, Vec3::zero());
        assert_valid(&rect);
        approx(vol(&rect), 2.0 / 3.0 * (8.0 + 2.0 + 4.0), 1e-3);
    }

    #[test]
    fn wall_with_openings_exact_volume() {
        let openings = [(1.0, 1.0, 2.0, 1.5), (4.0, 0.0, 1.0, 2.0)];
        let mesh = make_wall_with_openings(6.0, 0.2, 3.0, &openings, Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(mesh.name, "Wall");
        assert_valid(&mesh);
        assert_bbox(
            &mesh,
            Vec3::new(10.0, 19.9, 30.0),
            Vec3::new(16.0, 20.1, 33.0),
        );
        // L*T*H - sum(w*h*T) = 3.6 - (3 + 2)*0.2.
        approx(vol(&mesh), 6.0 * 0.2 * 3.0 - (2.0 * 1.5 + 1.0 * 2.0) * 0.2, 1e-3);

        let solid = make_wall_with_openings(6.0, 0.2, 3.0, &[], Vec3::new(10.0, 20.0, 30.0));
        assert_valid(&solid);
        approx(vol(&solid), 3.6, 1e-3);

        // An opening spilling past the wall is clamped, not fatal.
        let clamped =
            make_wall_with_openings(2.0, 0.5, 2.0, &[(1.0, 1.0, 5.0, 5.0)], Vec3::zero());
        assert_valid(&clamped);
        approx(vol(&clamped), 2.0 * 0.5 * 2.0 - 1.0 * 1.0 * 0.5, 1e-3);
    }

    #[test]
    fn stair_flight_height_depth_and_volume() {
        let mesh = make_stair_flight(1.2, 0.18, 0.3, 5, Vec3::new(2.0, 3.0, 4.0));
        assert_eq!(mesh.name, "Stair Flight");
        assert_valid(&mesh);
        assert_bbox(
            &mesh,
            Vec3::new(2.0, 3.0, 4.0),
            Vec3::new(3.2, 4.5, 4.9),
        );
        let bbox = mesh.bounding_box();
        approx(bbox.max.z - bbox.min.z, 5.0 * 0.18, 1e-4);
        approx(bbox.max.y - bbox.min.y, 5.0 * 0.3, 1e-4);
        // Solid stepped base: width * run * rise * (1 + 2 + 3 + 4 + 5).
        approx(vol(&mesh), 1.2 * 0.3 * 0.18 * 15.0, 1e-3);

        let single = make_stair_flight(1.0, 0.5, 0.4, 1, Vec3::zero());
        assert_valid(&single);
        approx(vol(&single), 1.0 * 0.4 * 0.5, 1e-4);
    }

    #[test]
    fn extruded_profile_l_shape_volume() {
        let l_shape: [[f64; 2]; 6] = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let mesh = make_extruded_profile(&l_shape, 3.0, Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(mesh.name, "Extruded Profile");
        assert_valid(&mesh);
        assert_bbox(
            &mesh,
            Vec3::new(10.0, 20.0, 30.0),
            Vec3::new(12.0, 22.0, 33.0),
        );
        // L area = 4 - 1 = 3, times height 3.
        approx(vol(&mesh), 9.0, 1e-3);

        // Clockwise input is re-oriented automatically.
        let mut reversed = l_shape;
        reversed.reverse();
        let cw = make_extruded_profile(&reversed, 3.0, Vec3::new(10.0, 20.0, 30.0));
        assert_valid(&cw);
        approx(vol(&cw), 9.0, 1e-3);
        assert_bbox(
            &cw,
            Vec3::new(10.0, 20.0, 30.0),
            Vec3::new(12.0, 22.0, 33.0),
        );
    }

    #[test]
    fn degenerate_inputs_produce_no_nans() {
        let meshes = vec![
            make_box_frame(0.0, 1.0, 1.0, 0.1, 0.1, true, Vec3::zero()),
            make_box_frame(f64::NAN, 1.0, 1.0, 0.1, 0.1, true, Vec3::zero()),
            make_fluted_pier(0.0, 1.0, 1.0, 0.1, 12, Vec3::zero()),
            make_tapered_piloti(0.0, 1.0, 1.0, 1.0, 1.0, Vec3::zero()),
            make_wall_with_openings(0.0, 0.2, 1.0, &[(0.0, 0.0, 1.0, 1.0)], Vec3::zero()),
            make_wall_with_openings(
                2.0,
                0.5,
                2.0,
                &[(f64::NAN, 0.0, 1.0, 1.0), (-1.0, -1.0, 10.0, 10.0)],
                Vec3::zero(),
            ),
            make_stair_flight(1.0, 0.2, 0.3, 0, Vec3::zero()),
            make_extruded_profile(
                &[[0.0, 0.0], [f64::NAN, 0.0], [1.0, 1.0]],
                1.0,
                Vec3::zero(),
            ),
            make_extruded_profile(&[[0.0, 0.0], [1.0, 0.0]], 1.0, Vec3::zero()),
        ];
        let (frame, glass) = make_window_bay(
            f64::NAN,
            1.0,
            0.3,
            0.1,
            0,
            0,
            0.05,
            Vec3::zero(),
        );
        let all: Vec<&TriMesh> = meshes.iter().chain([&frame, &glass]).collect();
        for mesh in all {
            for p in &mesh.positions {
                assert!(p.iter().all(|v| v.is_finite()), "non-finite position {p:?}");
            }
            for n in &mesh.normals {
                assert!(n.iter().all(|v| v.is_finite()), "non-finite normal {n:?}");
            }
        }
    }
}
