//! Legacy trimmed-face display mesh, not a solid certificate.
use crate::surface::NurbsSurface;
use crate::planar_display_trim::{bridge_hole,clean_uv_polygon,ear_clip,max_u,merge_hole,uv_cross,uv_signed_area};
use tomo_geom::TriMesh;

// ---------------------------------------------------------------------------
// Parameter-space trim helpers
// ---------------------------------------------------------------------------

/// Mirrors parameter-space trim polygons for a face whose surface is
/// flipped: [`NurbsSurface::flip_normal`] maps `v` to `v0 + v1 - v`.
pub(super) fn mirrored_uv_loops(loops: &[Vec<[f64; 2]>], domain_v: (f64, f64)) -> Vec<Vec<[f64; 2]>> {
    let sum = domain_v.0 + domain_v.1;
    loops
        .iter()
        .map(|loop_uv| loop_uv.iter().map(|&[u, v]| [u, sum - v]).collect())
        .collect()
}

/// Sutherland-Hodgman clip of a convex polygon against
/// `[u_min, u_max, v_min, v_max]`.
fn clip_to_rect(polygon: &[[f64; 2]], rect: [f64; 4]) -> Vec<[f64; 2]> {
    let [u_min, u_max, v_min, v_max] = rect;
    let planes = [(0usize, u_min, true), (0usize, u_max, false), (1usize, v_min, true), (1usize, v_max, false)];
    let mut current: Vec<[f64; 2]> = polygon.to_vec();
    for (axis, limit, keep_greater) in planes {
        if current.is_empty() {
            break;
        }
        let count = current.len();
        let mut next: Vec<[f64; 2]> = Vec::with_capacity(count + 2);
        for i in 0..count {
            let a = current[i];
            let b = current[(i + 1) % count];
            let a_in = if keep_greater { a[axis] >= limit } else { a[axis] <= limit };
            let b_in = if keep_greater { b[axis] >= limit } else { b[axis] <= limit };
            if a_in && b_in {
                next.push(b);
            } else if a_in != b_in {
                let delta = b[axis] - a[axis];
                let t = if delta.abs() < 1e-300 {
                    0.0
                } else {
                    ((limit - a[axis]) / delta).clamp(0.0, 1.0)
                };
                let crossing = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                next.push(crossing);
                if b_in {
                    next.push(b);
                }
            }
        }
        current = next;
    }
    current
}

/// The `u_steps x v_steps` parameter grid spanning the UV bounding box
/// of the outer trim loop, together with the frame used by the 2D
/// trim arithmetic: UV points are mapped onto the unit square, so the
/// tolerances of the clipping code are relative to the size of the
/// trimmed region instead of the surface's parameter range.
struct TrimGrid {
    /// UV of the unit square's origin and its extent in UV.
    origin: [f64; 2],
    span: [f64; 2],
    u_steps: usize,
    v_steps: usize,
}

impl TrimGrid {
    fn new(outer: &[[f64; 2]], u_steps: usize, v_steps: usize) -> Self {
        let mut origin = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for point in outer {
            for axis in 0..2 {
                if !point[axis].is_finite() {
                    continue;
                }
                origin[axis] = origin[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        for axis in 0..2 {
            if !origin[axis].is_finite() {
                origin[axis] = 0.0;
            }
            if !max[axis].is_finite() {
                max[axis] = origin[axis];
            }
        }
        Self {
            origin,
            span: [
                (max[0] - origin[0]).max(1e-300),
                (max[1] - origin[1]).max(1e-300),
            ],
            u_steps: u_steps.max(1),
            v_steps: v_steps.max(1),
        }
    }

    /// Maps a UV point into the unit square.
    fn to_unit(&self, uv: [f64; 2]) -> [f64; 2] {
        [
            (uv[0] - self.origin[0]) / self.span[0],
            (uv[1] - self.origin[1]) / self.span[1],
        ]
    }

    /// Maps a unit-square point back to UV.
    fn to_uv(&self, point: [f64; 2]) -> [f64; 2] {
        [
            self.origin[0] + point[0] * self.span[0],
            self.origin[1] + point[1] * self.span[1],
        ]
    }

    /// Grid cell `(iu, iv)` as a unit-square rectangle
    /// `[x_min, x_max, y_min, y_max]`.
    fn cell_rect(&self, iu: usize, iv: usize) -> [f64; 4] {
        [
            iu as f64 / self.u_steps as f64,
            (iu + 1) as f64 / self.u_steps as f64,
            iv as f64 / self.v_steps as f64,
            (iv + 1) as f64 / self.v_steps as f64,
        ]
    }

    /// Last grid index whose cell starts at or before unit
    /// coordinate `value`.
    fn cell_of(value: f64, steps: usize) -> usize {
        (value * steps as f64)
            .floor()
            .clamp(0.0, steps as f64 - 1.0) as usize
    }
}

/// Welding distance between corners that are the same point up to
/// rounding, in unit-square coordinates.
const WELD_EPS: f64 = 1e-9;

/// Mesh vertices of a trimmed tessellation, welded by position on the
/// trim grid: pieces clipped in neighbouring cells compute a shared
/// corner up to rounding and all get the same mesh vertex, so the
/// result is a connected mesh.  Every vertex carries the analytic
/// surface normal.
struct TrimVertices {
    /// Per grid cell: the vertices lying on that cell's closure.
    buckets: Vec<Vec<([f64; 2], u32)>>,
    u_steps: usize,
    v_steps: usize,
}

impl TrimVertices {
    fn new(u_steps: usize, v_steps: usize) -> Self {
        Self {
            buckets: vec![Vec::new(); u_steps * v_steps],
            u_steps,
            v_steps,
        }
    }

    /// Grid indices whose cell's closure contains unit coordinate
    /// `value`.
    fn touching(value: f64, steps: usize) -> (usize, usize) {
        let first = ((value - WELD_EPS).floor().max(0.0) as i64 - 1).max(0) as usize;
        let last = (value + WELD_EPS)
            .floor()
            .clamp(0.0, steps as f64 - 1.0) as usize;
        (first.min(last), last)
    }

    fn bucket(&mut self, iu: usize, iv: usize) -> &mut Vec<([f64; 2], u32)> {
        &mut self.buckets[iu * self.v_steps + iv]
    }

    /// Index of the mesh vertex at unit-square `point`, added with its
    /// analytic surface normal on first use.
    fn index(
        &mut self,
        mesh: &mut TriMesh,
        surface: &NurbsSurface,
        grid: &TrimGrid,
        point: [f64; 2],
    ) -> u32 {
        let (first_u, last_u) = Self::touching(point[0], self.u_steps);
        let (first_v, last_v) = Self::touching(point[1], self.v_steps);
        for iu in first_u..=last_u {
            for iv in first_v..=last_v {
                let found = self
                    .bucket(iu, iv)
                    .iter()
                    .find(|(other, _)| {
                        (other[0] - point[0]).abs() <= WELD_EPS
                            && (other[1] - point[1]).abs() <= WELD_EPS
                    })
                    .map(|&(_, index)| index);
                if let Some(index) = found {
                    return index;
                }
            }
        }
        let uv = grid.to_uv(point);
        let index = mesh.add_vertex(surface.evaluate(uv[0], uv[1]));
        mesh.normals.push(surface.normal(uv[0], uv[1]).to_f32());
        for iu in first_u..=last_u {
            for iv in first_v..=last_v {
                self.bucket(iu, iv).push((point, index));
            }
        }
        index
    }
}

/// Tessellation of a trimmed face: the outer UV loop (made
/// counter-clockwise) and every hole (made clockwise and bridged into
/// the outer ring) are ear-clipped in parameter space, and every
/// triangle is clipped against the `u_steps x v_steps` parameter grid
/// so curved faces keep their resolution while the trim boundary stays
/// exact.  Positions and normals come from `surface.evaluate` /
/// `surface.normal`.
pub(super) fn tessellate_trimmed(
    surface: &NurbsSurface,
    loops: &[Vec<[f64; 2]>],
    u_steps: usize,
    v_steps: usize,
    name: &str,
) -> TriMesh {
    let u_steps = u_steps.max(1);
    let v_steps = v_steps.max(1);
    let raw_outer = loops.first().map(Vec::as_slice).unwrap_or(&[]);
    let grid = TrimGrid::new(raw_outer, u_steps, v_steps);
    // All trim arithmetic runs on the unit square, so the fixed
    // tolerances of the clipping and ear-clipping code are relative
    // to the size of the trimmed region rather than the surface's
    // parameter range.
    let to_unit = |points: &[[f64; 2]]| {
        let unit: Vec<[f64; 2]> = points.iter().map(|&point| grid.to_unit(point)).collect();
        clean_uv_polygon(&unit, WELD_EPS)
    };
    let mut outer = to_unit(raw_outer);
    if outer.len() < 3 {
        return surface.tessellate(u_steps, v_steps, name);
    }
    if uv_signed_area(&outer) < 0.0 {
        outer.reverse();
    }
    let mut holes: Vec<Vec<[f64; 2]>> = loops
        .iter()
        .skip(1)
        .map(|hole| to_unit(hole))
        .filter(|hole| hole.len() >= 3)
        .collect();
    for hole in &mut holes {
        if uv_signed_area(hole) > 0.0 {
            hole.reverse();
        }
    }
    holes.sort_by(|a, b| max_u(b).total_cmp(&max_u(a)));
    for hole in &holes {
        if let Some((outer_index, hole_index)) = bridge_hole(&outer, hole) {
            merge_hole(&mut outer, hole, outer_index, hole_index);
        }
    }

    let triangles = ear_clip(&outer);

    let mut mesh = TriMesh::new(name);
    let mut vertices = TrimVertices::new(u_steps, v_steps);
    for [ia, ib, ic] in triangles {
        let tri = [outer[ia], outer[ib], outer[ic]];
        let min_u = tri.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let max_u = tri.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let min_v = tri.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let max_v = tri.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let first_u = TrimGrid::cell_of(min_u, u_steps);
        let last_u = TrimGrid::cell_of(max_u, u_steps);
        let first_v = TrimGrid::cell_of(min_v, v_steps);
        let last_v = TrimGrid::cell_of(max_v, v_steps);
        for iu in first_u..=last_u {
            for iv in first_v..=last_v {
                let rect = grid.cell_rect(iu, iv);
                let clipped = clip_to_rect(&tri, rect);
                if clipped.len() < 3 {
                    continue;
                }
                let base = vertices.index(&mut mesh, surface, &grid, clipped[0]);
                for k in 1..clipped.len() - 1 {
                    let p1 = clipped[k];
                    let p2 = clipped[k + 1];
                    let area = uv_cross(clipped[0], p1, p2);
                    if area.abs() < 1e-18 {
                        continue;
                    }
                    let i1 = vertices.index(&mut mesh, surface, &grid, p1);
                    let i2 = vertices.index(&mut mesh, surface, &grid, p2);
                    if area > 0.0 {
                        mesh.add_triangle_indices(base, i1, i2);
                    } else {
                        mesh.add_triangle_indices(base, i2, i1);
                    }
                }
            }
        }
    }
    mesh
}

