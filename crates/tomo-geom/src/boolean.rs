//! Plane splitting and BSP-tree CSG solid booleans.
//!
//! [`split_mesh_by_plane`] clips every triangle against a half-space and,
//! optionally, caps the cut with clean planar triangles on both halves.
//! The CSG operations adapt the classic BSP-tree algorithm (Laidlaw /
//! Evan Wallace's CSG.js) to `f64` [`Vec3`]s: meshes become convex
//! polygons (n-gons while splitting, so triangles do not explode into
//! slivers), BSP trees are built, clipped and inverted, and the result
//! is fan-triangulated back into a [`TriMesh`] with flat normals.
//! Recursion is depth-guarded so pathological inputs cannot overflow
//! the stack.

use crate::math::{BoundingBox, Plane, Vec3};
use crate::mesh::TriMesh;

/// Classification tolerance for BSP plane splitting, matching CSG.js.
const EPS: f64 = 1e-5;
/// Maximum BSP recursion depth (build / clip / invert / collect).
const MAX_DEPTH: usize = 64;
const COPLANAR: i32 = 0;
const FRONT: i32 = 1;
const BACK: i32 = 2;

fn points_close(a: Vec3, b: Vec3, tolerance: f64) -> bool {
    a.distance(b) <= tolerance
}

/// Removes consecutive duplicate points (and a closing duplicate).
fn clean_polygon(points: Vec<Vec3>) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(points.len());
    for point in points {
        let duplicate = out
            .last()
            .is_some_and(|last: &Vec3| points_close(*last, point, 1e-9));
        if !duplicate {
            out.push(point);
        }
    }
    if out.len() > 1 {
        let first = out[0];
        let last = *out.last().unwrap();
        if points_close(first, last, 1e-9) {
            out.pop();
        }
    }
    out
}

/// Exact point where segment `a -> b` crosses the plane at distance
/// zero, given the signed distances `da` / `db` of its endpoints.
fn plane_intersection(a: Vec3, b: Vec3, da: f64, db: f64) -> Vec3 {
    let denominator = da - db;
    if denominator.abs() <= 1e-18 {
        a
    } else {
        a.lerp(b, da / denominator)
    }
}

/// Sutherland–Hodgman clip of a polygon against one half-space of the
/// plane `normal . p = w`. `keep_front` keeps `d >= 0`, otherwise
/// `d <= 0` is kept. Winding is preserved and the result is cleaned of
/// consecutive duplicates.
fn clip_polygon_halfspace(
    polygon: &[Vec3],
    normal: Vec3,
    w: f64,
    keep_front: bool,
) -> Vec<Vec3> {
    if polygon.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Vec3> = Vec::with_capacity(polygon.len() + 1);
    for i in 0..polygon.len() {
        let curr = polygon[i];
        let prev = polygon[(i + polygon.len() - 1) % polygon.len()];
        let d_curr = curr.dot(normal) - w;
        let d_prev = prev.dot(normal) - w;
        let curr_in = if keep_front { d_curr >= 0.0 } else { d_curr <= 0.0 };
        let prev_in = if keep_front { d_prev >= 0.0 } else { d_prev <= 0.0 };
        if curr_in {
            if !prev_in {
                out.push(plane_intersection(prev, curr, d_prev, d_curr));
            }
            out.push(curr);
        } else if prev_in {
            out.push(plane_intersection(prev, curr, d_prev, d_curr));
        }
    }
    clean_polygon(out)
}

fn add_unique_point(points: &mut Vec<Vec3>, point: Vec3) {
    if points
        .iter()
        .all(|existing| !points_close(*existing, point, 1e-9))
    {
        points.push(point);
    }
}

/// Fan-triangulates a (convex, as produced by half-space clipping)
/// polygon, skipping degenerate fan triangles.
fn add_fan_triangles(mesh: &mut TriMesh, polygon: &[Vec3]) {
    if polygon.len() < 3 {
        return;
    }
    for i in 1..polygon.len() - 1 {
        let (a, b, c) = (polygon[0], polygon[i], polygon[i + 1]);
        if (b - a).cross(c - a).length() > 1e-12 {
            mesh.add_triangle(a, b, c);
        }
    }
}

/// A mesh with the source's metadata but no geometry.
fn empty_like(mesh: &TriMesh) -> TriMesh {
    let mut result = mesh.clone();
    result.positions.clear();
    result.normals.clear();
    result.indices.clear();
    result.edges.clear();
    result
}

fn triangle_points(mesh: &TriMesh, tri: &[u32]) -> Option<[Vec3; 3]> {
    if tri.len() < 3 {
        return None;
    }
    let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
    if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() {
        return None;
    }
    Some([
        Vec3::from_f32(mesh.positions[ia]),
        Vec3::from_f32(mesh.positions[ib]),
        Vec3::from_f32(mesh.positions[ic]),
    ])
}

/// Splits `mesh` by the plane through `origin` with the given
/// `normal`, returning `(front, back)` where `front` is the positive
/// half-space `(p - origin) . n >= 0` and `back` the negative one.
/// Straddling triangles are split along exact intersection points.
///
/// With `cap == true`, the intersection segments on the plane are
/// chained into closed loops (projected onto the plane's `(u, v)`
/// basis and ear-clipped) and clean planar cap triangles are added to
/// both halves: facing `-n` on `front` and `+n` on `back`. Both halves
/// keep the source metadata (`name`, `layer`, `color`, PBR fields)
/// and get crisp flat normals. A zero normal falls back to `+Z`.
pub fn split_mesh_by_plane(
    mesh: &TriMesh,
    origin: Vec3,
    normal: Vec3,
    cap: bool,
) -> (TriMesh, TriMesh) {
    let frame = Plane::from_origin_normal(origin, normal);
    let n = frame.normal;
    let w = n.dot(origin);

    let mut front = empty_like(mesh);
    let mut back = empty_like(mesh);
    let mut segments: Vec<(Vec3, Vec3)> = Vec::new();

    for tri in mesh.indices.chunks_exact(3) {
        let Some(pts) = triangle_points(mesh, tri) else {
            continue;
        };
        let distances = [
            pts[0].dot(n) - w,
            pts[1].dot(n) - w,
            pts[2].dot(n) - w,
        ];

        let front_poly = clip_polygon_halfspace(&pts, n, w, true);
        add_fan_triangles(&mut front, &front_poly);
        let back_poly = clip_polygon_halfspace(&pts, n, w, false);
        add_fan_triangles(&mut back, &back_poly);

        if cap {
            let all_on_plane = distances.iter().all(|d| d.abs() <= 1e-9);
            if !all_on_plane {
                let mut hits: Vec<Vec3> = Vec::new();
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    let (p, q) = (pts[i], pts[j]);
                    let (dp, dq) = (distances[i], distances[j]);
                    if dp.abs() <= 1e-9 && dq.abs() <= 1e-9 {
                        // Edge lying on the cut plane.
                        add_unique_point(&mut hits, p);
                        add_unique_point(&mut hits, q);
                    } else if (dp >= 0.0) != (dq >= 0.0) {
                        add_unique_point(&mut hits, plane_intersection(p, q, dp, dq));
                    }
                }
                if hits.len() == 2 && hits[0].distance(hits[1]) > 1e-7 {
                    segments.push((hits[0], hits[1]));
                }
            }
        }
    }

    if cap {
        for ring in chain_segments(segments) {
            for tri in triangulate_cap_loop(&ring, &frame) {
                if (tri[1] - tri[0]).cross(tri[2] - tri[0]).length() <= 1e-12 {
                    continue;
                }
                // Ear clipping yields counter-clockwise triangles in the
                // plane frame, i.e. with normal +n: correct for `back`.
                // `front` needs the opposite (-n) cap.
                back.add_triangle(tri[0], tri[1], tri[2]);
                front.add_triangle(tri[0], tri[2], tri[1]);
            }
        }
    }

    front.compute_flat_normals();
    back.compute_flat_normals();
    (front, back)
}

/// Finds the segment with an endpoint closest to `point` (within
/// `1e-4`), returning its index and the endpoint *opposite* the
/// matching one — i.e. the next point of the chain.
fn closest_segment_endpoint(segments: &[(Vec3, Vec3)], point: Vec3) -> Option<(usize, Vec3)> {
    let mut best: Option<(usize, Vec3, f64)> = None;
    for (index, (a, b)) in segments.iter().enumerate() {
        for (candidate, other) in [(*a, *b), (*b, *a)] {
            let distance = point.distance(candidate);
            if distance <= 1e-4 && best.as_ref().map_or(true, |(_, _, d)| distance < *d) {
                best = Some((index, other, distance));
            }
        }
    }
    best.map(|(index, point, _)| (index, point))
}

/// Chains undirected intersection segments into loops by matching
/// endpoints within `1e-4`. Chains may be extended from both ends
/// before closing; open chains (from non-watertight inputs) are kept
/// as-is and closed implicitly by the triangulator.
fn chain_segments(segments: Vec<(Vec3, Vec3)>) -> Vec<Vec<Vec3>> {
    let mut remaining: Vec<(Vec3, Vec3)> = segments
        .into_iter()
        .filter(|(a, b)| a.distance(*b) > 1e-7)
        .collect();
    let mut loops: Vec<Vec<Vec3>> = Vec::new();

    while !remaining.is_empty() {
        let (a, b) = remaining.remove(0);
        let mut chain: Vec<Vec3> = vec![a, b];

        // Each successful extension consumes one segment, so this
        // always terminates.
        loop {
            if chain.len() >= 3 {
                let first = chain[0];
                let last = *chain.last().unwrap();
                if points_close(first, last, 1e-4) {
                    chain.pop();
                    break;
                }
            }
            let tail = *chain.last().unwrap();
            if let Some((index, next)) = closest_segment_endpoint(&remaining, tail) {
                remaining.remove(index);
                chain.push(next);
                continue;
            }
            let head = chain[0];
            if let Some((index, next)) = closest_segment_endpoint(&remaining, head) {
                remaining.remove(index);
                chain.insert(0, next);
                continue;
            }
            break;
        }

        let chain = clean_polygon(chain);
        if chain.len() >= 3 {
            loops.push(chain);
        }
    }
    loops
}

/// Ear-clipping triangulation of a planar cap loop in the frame's
/// `(u, v)` coordinates. Returned triangles are counter-clockwise in
/// `(u, v)`, so their 3D normal is `+frame.normal`. Concave loops are
/// handled; if no ear can be clipped the remainder falls back to a fan.
fn triangulate_cap_loop(loop_points: &[Vec3], frame: &Plane) -> Vec<[Vec3; 3]> {
    let count = loop_points.len();
    if count < 3 {
        return Vec::new();
    }
    let projected: Vec<[f64; 2]> = loop_points
        .iter()
        .map(|p| {
            let rel = *p - frame.origin;
            [rel.dot(frame.x_axis), rel.dot(frame.y_axis)]
        })
        .collect();

    let mut twice_signed_area = 0.0;
    for i in 0..count {
        let a = projected[i];
        let b = projected[(i + 1) % count];
        twice_signed_area += a[0] * b[1] - b[0] * a[1];
    }
    if !twice_signed_area.is_finite() || twice_signed_area.abs() <= 1e-12 {
        return Vec::new();
    }

    let point_in_triangle =
        |point: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> bool {
            let d1 = (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]);
            let d2 = (c[0] - b[0]) * (point[1] - b[1]) - (c[1] - b[1]) * (point[0] - b[0]);
            let d3 = (a[0] - c[0]) * (point[1] - c[1]) - (a[1] - c[1]) * (point[0] - c[0]);
            d1 > 1e-12 && d2 > 1e-12 && d3 > 1e-12
        };

    // Work counter-clockwise in (u, v) so ears are convex turns.
    let mut remaining: Vec<usize> = (0..count).collect();
    if twice_signed_area < 0.0 {
        remaining.reverse();
    }

    let mut triangles: Vec<[Vec3; 3]> = Vec::with_capacity(count - 2);
    while remaining.len() > 3 {
        let mut clipped = false;
        for position in 0..remaining.len() {
            let len = remaining.len();
            let previous = remaining[(position + len - 1) % len];
            let current = remaining[position];
            let next = remaining[(position + 1) % len];
            let (a, b, c) = (projected[previous], projected[current], projected[next]);
            let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
            if turn <= 1e-12 {
                continue;
            }
            let mut is_ear = true;
            for &other in &remaining {
                if other == previous || other == current || other == next {
                    continue;
                }
                if point_in_triangle(projected[other], a, b, c) {
                    is_ear = false;
                    break;
                }
            }
            if is_ear {
                triangles.push([
                    loop_points[previous],
                    loop_points[current],
                    loop_points[next],
                ]);
                remaining.remove(position);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }

    if remaining.len() == 3 {
        triangles.push([
            loop_points[remaining[0]],
            loop_points[remaining[1]],
            loop_points[remaining[2]],
        ]);
    } else if remaining.len() > 3 {
        for i in 1..remaining.len() - 1 {
            triangles.push([
                loop_points[remaining[0]],
                loop_points[remaining[i]],
                loop_points[remaining[i + 1]],
            ]);
        }
    }
    triangles
}

/// A convex polygon with its plane kept current (`normal . p = w`,
/// unit normal following the winding).
#[derive(Clone)]
struct Polygon {
    vertices: Vec<Vec3>,
    normal: Vec3,
    w: f64,
}

impl Polygon {
    fn new(vertices: Vec<Vec3>) -> Option<Self> {
        let vertices = clean_polygon(vertices);
        if vertices.len() < 3 {
            return None;
        }
        // Newell normal: area-weighted sum of edge crosses.
        let mut normal = Vec3::zero();
        for i in 0..vertices.len() {
            normal = normal + vertices[i].cross(vertices[(i + 1) % vertices.len()]);
        }
        let length = normal.length();
        if !length.is_finite() || length <= 1e-12 {
            return None;
        }
        let normal = normal.scale(1.0 / length);
        let w = normal.dot(vertices[0]);
        Some(Self {
            vertices,
            normal,
            w,
        })
    }

    fn plane(&self) -> (Vec3, f64) {
        (self.normal, self.w)
    }

    fn flip(&mut self) {
        self.vertices.reverse();
        self.normal = -self.normal;
        self.w = -self.w;
    }

    /// Splits this polygon by the given plane (CSG.js semantics),
    /// distributing copies into the four output lists.
    fn split_by_plane(
        &self,
        plane: (Vec3, f64),
        front: &mut Vec<Polygon>,
        back: &mut Vec<Polygon>,
        coplanar_front: &mut Vec<Polygon>,
        coplanar_back: &mut Vec<Polygon>,
    ) {
        let (plane_normal, plane_w) = plane;
        let mut polygon_type = COPLANAR;
        for vertex in &self.vertices {
            let t = vertex.dot(plane_normal) - plane_w;
            if t < -EPS {
                polygon_type |= BACK;
            } else if t > EPS {
                polygon_type |= FRONT;
            }
        }

        if polygon_type == COPLANAR {
            if plane_normal.dot(self.normal) > 0.0 {
                coplanar_front.push(self.clone());
            } else {
                coplanar_back.push(self.clone());
            }
        } else if polygon_type == FRONT {
            front.push(self.clone());
        } else if polygon_type == BACK {
            back.push(self.clone());
        } else {
            // Spanning: clip against both half-spaces; the shared cut
            // edge keeps the two halves watertight.
            let front_vertices =
                clip_polygon_halfspace(&self.vertices, plane_normal, plane_w, true);
            if let Some(polygon) = Polygon::new(front_vertices) {
                front.push(polygon);
            }
            let back_vertices =
                clip_polygon_halfspace(&self.vertices, plane_normal, plane_w, false);
            if let Some(polygon) = Polygon::new(back_vertices) {
                back.push(polygon);
            }
        }
    }
}

/// BSP tree node. `front` / `back` hold the subtrees for polygons on
/// the positive / negative side of this node's plane.
struct Node {
    plane: Option<(Vec3, f64)>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polygons: Vec<Polygon>,
}

impl Node {
    fn empty() -> Self {
        Self {
            plane: None,
            front: None,
            back: None,
            polygons: Vec::new(),
        }
    }

    fn from_polygons(polygons: Vec<Polygon>) -> Self {
        let mut node = Self::empty();
        node.build(polygons, 0);
        node
    }

    fn build(&mut self, polygons: Vec<Polygon>, depth: usize) {
        if polygons.is_empty() {
            return;
        }
        if depth >= MAX_DEPTH {
            self.polygons.extend(polygons);
            return;
        }
        if self.plane.is_none() {
            self.plane = polygons.first().map(|p| p.plane());
        }
        let Some(plane) = self.plane else {
            self.polygons.extend(polygons);
            return;
        };

        let mut front: Vec<Polygon> = Vec::new();
        let mut back: Vec<Polygon> = Vec::new();
        let mut coplanar_front: Vec<Polygon> = Vec::new();
        let mut coplanar_back: Vec<Polygon> = Vec::new();
        for polygon in &polygons {
            polygon.split_by_plane(
                plane,
                &mut front,
                &mut back,
                &mut coplanar_front,
                &mut coplanar_back,
            );
        }
        self.polygons.extend(coplanar_front);
        self.polygons.extend(coplanar_back);

        if !front.is_empty() {
            if self.front.is_none() {
                self.front = Some(Box::new(Self::empty()));
            }
            if let Some(front_node) = self.front.as_deref_mut() {
                front_node.build(front, depth + 1);
            }
        }
        if !back.is_empty() {
            if self.back.is_none() {
                self.back = Some(Box::new(Self::empty()));
            }
            if let Some(back_node) = self.back.as_deref_mut() {
                back_node.build(back, depth + 1);
            }
        }
    }

    /// Keeps only the parts of `polygons` outside this tree's solid.
    /// Coplanar polygons aligned with a node plane go to its front
    /// subtree; opposing ones go to the back subtree (and are dropped
    /// when there is none, i.e. they lie inside the solid).
    fn clip_polygons(&self, polygons: Vec<Polygon>, depth: usize) -> Vec<Polygon> {
        if depth > MAX_DEPTH {
            return polygons;
        }
        let Some(plane) = self.plane else {
            return polygons;
        };

        let mut front: Vec<Polygon> = Vec::new();
        let mut back: Vec<Polygon> = Vec::new();
        let mut coplanar_front: Vec<Polygon> = Vec::new();
        let mut coplanar_back: Vec<Polygon> = Vec::new();
        for polygon in &polygons {
            polygon.split_by_plane(
                plane,
                &mut front,
                &mut back,
                &mut coplanar_front,
                &mut coplanar_back,
            );
        }
        front.extend(coplanar_front);
        back.extend(coplanar_back);

        if let Some(front_node) = &self.front {
            front = front_node.clip_polygons(front, depth + 1);
        }
        if let Some(back_node) = &self.back {
            back = back_node.clip_polygons(back, depth + 1);
        } else {
            back.clear();
        }
        front.extend(back);
        front
    }

    /// Removes from this tree everything inside `other`'s solid.
    fn clip_to(&mut self, other: &Node, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        self.polygons = other.clip_polygons(std::mem::take(&mut self.polygons), depth + 1);
        if let Some(front) = self.front.as_deref_mut() {
            front.clip_to(other, depth + 1);
        }
        if let Some(back) = self.back.as_deref_mut() {
            back.clip_to(other, depth + 1);
        }
    }

    /// Flips every polygon and plane, turning the solid inside out
    /// (the tree then represents the complement solid).
    fn invert(&mut self, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for polygon in &mut self.polygons {
            polygon.flip();
        }
        if let Some((normal, w)) = self.plane {
            self.plane = Some((-normal, -w));
        }
        if let Some(front) = self.front.as_deref_mut() {
            front.invert(depth + 1);
        }
        if let Some(back) = self.back.as_deref_mut() {
            back.invert(depth + 1);
        }
        // Flipping the plane mirrors the half-spaces: the subtree that
        // held polygons on the old front side now lies on the back
        // side of the flipped plane (and vice versa). Swapping the
        // children restores the BSP invariant ("front = positive side
        // of this node's plane") for the inverted tree, which the
        // clip operations in difference/intersection rely on when an
        // inverted tree acts as the clipper.
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn all_polygons(&self, depth: usize, out: &mut Vec<Polygon>) {
        out.extend(self.polygons.iter().cloned());
        if depth > MAX_DEPTH {
            return;
        }
        if let Some(front) = &self.front {
            front.all_polygons(depth + 1, out);
        }
        if let Some(back) = &self.back {
            back.all_polygons(depth + 1, out);
        }
    }
}

fn mesh_to_polygons(mesh: &TriMesh) -> Vec<Polygon> {
    let mut out: Vec<Polygon> = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let Some(pts) = triangle_points(mesh, tri) else {
            continue;
        };
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).length() <= 1e-12 {
            continue;
        }
        if let Some(polygon) = Polygon::new(pts.to_vec()) {
            out.push(polygon);
        }
    }
    out
}

fn polygons_to_mesh(template: &TriMesh, polygons: &[Polygon]) -> TriMesh {
    let mut mesh = empty_like(template);
    for polygon in polygons {
        add_fan_triangles(&mut mesh, &polygon.vertices);
    }
    mesh.compute_flat_normals();
    mesh
}

/// Tolerance for AABB overlap tests: boxes closer than this are
/// treated as overlapping so touching solids stay on the exact path.
const AABB_EPS: f64 = EPS;

/// True when the two boxes overlap or touch within `tolerance`.
fn boxes_overlap_within(a: &BoundingBox, b: &BoundingBox, tolerance: f64) -> bool {
    if !a.is_valid() || !b.is_valid() {
        return false;
    }
    a.min.x - b.max.x <= tolerance
        && b.min.x - a.max.x <= tolerance
        && a.min.y - b.max.y <= tolerance
        && b.min.y - a.max.y <= tolerance
        && a.min.z - b.max.z <= tolerance
        && b.min.z - a.max.z <= tolerance
}

/// Exact AABB intersection (component-wise max of the minimums, min of
/// the maximums). Only meaningful when the boxes overlap.
fn intersection_box(a: &BoundingBox, b: &BoundingBox) -> BoundingBox {
    BoundingBox::new(
        Vec3::new(
            a.min.x.max(b.min.x),
            a.min.y.max(b.min.y),
            a.min.z.max(b.min.z),
        ),
        Vec3::new(
            a.max.x.min(b.max.x),
            a.max.y.min(b.max.y),
            a.max.z.min(b.max.z),
        ),
    )
}

/// Grows `bounds` by `padding` on every side.
fn padded_box(bounds: &BoundingBox, padding: f64) -> BoundingBox {
    let pad = Vec3::new(padding, padding, padding);
    BoundingBox::new(bounds.min - pad, bounds.max + pad)
}

/// Splits `mesh` into triangles touching `region` and untouched
/// exterior triangles. Both halves keep the source metadata.
fn partition_mesh(mesh: &TriMesh, region: &BoundingBox) -> (TriMesh, TriMesh) {
    let mut near = empty_like(mesh);
    let mut exterior = empty_like(mesh);
    for tri in mesh.indices.chunks_exact(3) {
        let Some(points) = triangle_points(mesh, tri) else {
            continue;
        };
        let mut bounds = BoundingBox::empty();
        for point in points {
            bounds.expand(point);
        }
        let target = if boxes_overlap_within(&bounds, region, 0.0) {
            &mut near
        } else {
            &mut exterior
        };
        let base = target.positions.len() as u32;
        for point in points {
            target.positions.push(point.to_f32());
        }
        target
            .indices
            .extend_from_slice(&[base, base + 1, base + 2]);
    }
    (near, exterior)
}

/// Appends `source` geometry to `target` without touching the target's
/// metadata (unlike [`TriMesh::merge`], which adopts the source's
/// material when the target is empty).
fn append_mesh(target: &mut TriMesh, source: &TriMesh) {
    let offset = target.positions.len() as u32;
    target.positions.extend_from_slice(&source.positions);
    target.normals.extend_from_slice(&source.normals);
    target
        .indices
        .extend(source.indices.iter().map(|index| index + offset));
    target.edges.extend_from_slice(&source.edges);
}

/// Disjoint union fast path: concatenate both meshes in one pass,
/// keeping `a`'s metadata.
fn merged_solids(a: &TriMesh, b: &TriMesh) -> TriMesh {
    let mut merged = a.clone();
    merged.merge(b);
    if merged.normals.len() != merged.positions.len() {
        merged.compute_flat_normals();
    }
    merged
}

/// BSP union of two solids (`a + b`), preserving `a`'s metadata.
fn bsp_union(a: &TriMesh, b: &TriMesh) -> TriMesh {
    if a.triangle_count() == 0 {
        return b.clone();
    }
    if b.triangle_count() == 0 {
        return a.clone();
    }

    let mut a_node = Node::from_polygons(mesh_to_polygons(a));
    let mut b_node = Node::from_polygons(mesh_to_polygons(b));
    a_node.clip_to(&b_node, 0);
    b_node.clip_to(&a_node, 0);
    b_node.invert(0);
    b_node.clip_to(&a_node, 0);
    b_node.invert(0);
    let mut b_polygons: Vec<Polygon> = Vec::new();
    b_node.all_polygons(0, &mut b_polygons);
    a_node.build(b_polygons, 0);

    let mut polygons: Vec<Polygon> = Vec::new();
    a_node.all_polygons(0, &mut polygons);
    polygons_to_mesh(a, &polygons)
}

/// BSP union of two solids (`a + b`), preserving `a`'s metadata.
/// Disjoint AABBs merge directly in `O(N)` without building any BSP
/// tree; overlapping AABBs only send the triangles inside the shared
/// AABB band through the BSP, passing exterior triangles straight
/// through. An empty operand returns the other mesh unchanged.
pub fn csg_union(a: &TriMesh, b: &TriMesh) -> TriMesh {
    if a.triangle_count() == 0 {
        return b.clone();
    }
    if b.triangle_count() == 0 {
        return a.clone();
    }
    let box_a = a.bounding_box();
    let box_b = b.bounding_box();
    if !boxes_overlap_within(&box_a, &box_b, AABB_EPS) {
        return merged_solids(a, b);
    }

    let overlap = padded_box(&intersection_box(&box_a, &box_b), 2.0 * AABB_EPS);
    let (a_near, a_exterior) = partition_mesh(a, &overlap);
    let (b_near, b_exterior) = partition_mesh(b, &overlap);
    if a_near.triangle_count() == 0 || b_near.triangle_count() == 0 {
        // Containment (or a sliver): one shell has no faces in the
        // overlap band, so the filtered BSP would miss the enclosed
        // solid. Fall back to the exact full-mesh path.
        return bsp_union(a, b);
    }

    let mut result = empty_like(a);
    append_mesh(&mut result, &a_exterior);
    append_mesh(&mut result, &b_exterior);
    append_mesh(&mut result, &bsp_union(&a_near, &b_near));
    result.compute_flat_normals();
    result
}

/// BSP difference (`a - b`), preserving `a`'s metadata.
fn bsp_difference(a: &TriMesh, b: &TriMesh) -> TriMesh {
    if a.triangle_count() == 0 {
        return empty_like(a);
    }
    if b.triangle_count() == 0 {
        return a.clone();
    }

    let mut a_node = Node::from_polygons(mesh_to_polygons(a));
    let mut b_node = Node::from_polygons(mesh_to_polygons(b));
    a_node.invert(0);
    a_node.clip_to(&b_node, 0);
    b_node.clip_to(&a_node, 0);
    b_node.invert(0);
    b_node.clip_to(&a_node, 0);
    b_node.invert(0);
    let mut b_polygons: Vec<Polygon> = Vec::new();
    b_node.all_polygons(0, &mut b_polygons);
    a_node.build(b_polygons, 0);
    a_node.invert(0);

    let mut polygons: Vec<Polygon> = Vec::new();
    a_node.all_polygons(0, &mut polygons);
    polygons_to_mesh(a, &polygons)
}

/// BSP difference (`a - b`, e.g. carving openings out of a solid),
/// preserving `a`'s metadata. Disjoint AABBs return `a` directly;
/// overlapping AABBs keep exterior `a` faces, discard exterior `b`
/// faces and run the BSP only on the shared AABB band.
pub fn csg_difference(a: &TriMesh, b: &TriMesh) -> TriMesh {
    if a.triangle_count() == 0 {
        return empty_like(a);
    }
    if b.triangle_count() == 0 {
        return a.clone();
    }
    let box_a = a.bounding_box();
    let box_b = b.bounding_box();
    if !boxes_overlap_within(&box_a, &box_b, AABB_EPS) {
        return a.clone();
    }

    let overlap = padded_box(&intersection_box(&box_a, &box_b), 2.0 * AABB_EPS);
    let (a_near, a_exterior) = partition_mesh(a, &overlap);
    let (b_near, _b_exterior) = partition_mesh(b, &overlap);
    if a_near.triangle_count() == 0 || b_near.triangle_count() == 0 {
        // Containment or a sliver: keep the exact full-mesh path.
        return bsp_difference(a, b);
    }

    let mut result = empty_like(a);
    append_mesh(&mut result, &a_exterior);
    append_mesh(&mut result, &bsp_difference(&a_near, &b_near));
    result.compute_flat_normals();
    result
}

/// BSP intersection of two solids, preserving `a`'s metadata.
fn bsp_intersection(a: &TriMesh, b: &TriMesh) -> TriMesh {
    if a.triangle_count() == 0 || b.triangle_count() == 0 {
        return empty_like(a);
    }

    let mut a_node = Node::from_polygons(mesh_to_polygons(a));
    let mut b_node = Node::from_polygons(mesh_to_polygons(b));
    a_node.invert(0);
    b_node.clip_to(&a_node, 0);
    b_node.invert(0);
    a_node.clip_to(&b_node, 0);
    b_node.clip_to(&a_node, 0);
    let mut b_polygons: Vec<Polygon> = Vec::new();
    b_node.all_polygons(0, &mut b_polygons);
    a_node.build(b_polygons, 0);
    a_node.invert(0);

    let mut polygons: Vec<Polygon> = Vec::new();
    a_node.all_polygons(0, &mut polygons);
    polygons_to_mesh(a, &polygons)
}

/// BSP intersection of two solids, preserving `a`'s metadata.
/// Disjoint AABBs return an empty mesh; overlapping AABBs discard all
/// exterior faces and run the BSP only on the shared AABB band.
pub fn csg_intersection(a: &TriMesh, b: &TriMesh) -> TriMesh {
    if a.triangle_count() == 0 || b.triangle_count() == 0 {
        return empty_like(a);
    }
    let box_a = a.bounding_box();
    let box_b = b.bounding_box();
    if !boxes_overlap_within(&box_a, &box_b, AABB_EPS) {
        return empty_like(a);
    }

    let overlap = padded_box(&intersection_box(&box_a, &box_b), 2.0 * AABB_EPS);
    let (a_near, _a_exterior) = partition_mesh(a, &overlap);
    let (b_near, _b_exterior) = partition_mesh(b, &overlap);
    if a_near.triangle_count() == 0 || b_near.triangle_count() == 0 {
        // Containment or a sliver: keep the exact full-mesh path.
        return bsp_intersection(a, b);
    }

    let mut result = empty_like(a);
    append_mesh(&mut result, &bsp_intersection(&a_near, &b_near));
    result.compute_flat_normals();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, make_cylinder};

    fn signed_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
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
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    fn approx(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {actual} ~= {expected} (tol {tolerance})"
        );
    }

    #[test]
    fn split_box_by_plane_produces_two_exact_halves() {
        let mut source = make_box(4.0, 4.0, 4.0, Vec3::zero());
        source.name = "CutBox".to_string();
        source.layer = "Walls".to_string();
        source.color = [10, 20, 30];

        let (front, back) =
            split_mesh_by_plane(&source, Vec3::zero(), Vec3::unit_x(), true);

        // Metadata is preserved on both halves.
        for half in [&front, &back] {
            assert_eq!(half.name, "CutBox");
            assert_eq!(half.layer, "Walls");
            assert_eq!(half.color, [10, 20, 30]);
            assert_eq!(half.normals.len(), half.positions.len());
        }

        // 4x4x4 = 64 split in two exact halves of 32.
        approx(signed_volume(&front), 32.0, 1e-2);
        approx(signed_volume(&back), 32.0, 1e-2);
        approx(
            signed_volume(&front) + signed_volume(&back),
            64.0,
            1e-2,
        );

        // Cap triangles lie in the x = 0 plane and face outward:
        // -X on the front half, +X on the back half.
        for (half, expected_sign) in [(&front, -1.0), (&back, 1.0)] {
            let mut cap_triangles = 0;
            for tri in half.indices.chunks_exact(3) {
                let pts: Vec<Vec3> = tri
                    .iter()
                    .map(|&i| Vec3::from_f32(half.positions[i as usize]))
                    .collect();
                if pts.iter().all(|p| p.x.abs() <= 1e-6) {
                    cap_triangles += 1;
                    let normal = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize();
                    approx(normal.x, expected_sign, 1e-6);
                    approx(normal.y, 0.0, 1e-6);
                    approx(normal.z, 0.0, 1e-6);
                }
            }
            assert!(cap_triangles > 0, "missing cap triangles");
        }
    }

    #[test]
    fn csg_difference_box_minus_inner_box_exact_volume() {
        // 4x4x4 minus a 2x2x6 central shaft: 64 - 16 = 48.
        let outer = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let shaft = make_box(2.0, 2.0, 6.0, Vec3::zero());
        let result = csg_difference(&outer, &shaft);
        approx(signed_volume(&result), 48.0, 0.1);
    }

    #[test]
    fn csg_union_overlapping_boxes_exact_volume() {
        // Two 2x2x2 boxes overlapping by 1x2x2: 8 + 8 - 4 = 12.
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-0.5, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(0.5, 0.0, 0.0));
        let result = csg_union(&a, &b);
        approx(signed_volume(&result), 12.0, 0.1);
        assert_eq!(result.name, a.name);
        assert_eq!(result.layer, a.layer);
        assert_eq!(result.color, a.color);
    }

    #[test]
    fn csg_intersection_overlapping_boxes_exact_volume() {
        // Overlap region is 1x2x2 = 4.
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-0.5, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(0.5, 0.0, 0.0));
        let result = csg_intersection(&a, &b);
        approx(signed_volume(&result), 4.0, 0.1);
    }

    #[test]
    fn csg_disjoint_boxes_fast_path() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-5.0, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 0.0, 0.0));

        let union = csg_union(&a, &b);
        approx(signed_volume(&union), 16.0, 0.1);
        assert_eq!(union.triangle_count(), a.triangle_count() + b.triangle_count());

        let difference = csg_difference(&a, &b);
        approx(signed_volume(&difference), 8.0, 0.1);
        assert_eq!(difference.triangle_count(), a.triangle_count());

        let intersection = csg_intersection(&a, &b);
        assert_eq!(intersection.triangle_count(), 0);
        approx(signed_volume(&intersection), 0.0, 0.1);
    }

    #[test]
    fn csg_difference_box_minus_cylinder_carves_hole() {
        // 4x4x2 slab (volume 32) pierced by a vertical r=1 cylinder
        // through its full height: removes ~PI * 1^2 * 2 = 6.283.
        let slab = make_box(4.0, 4.0, 2.0, Vec3::zero());
        let cylinder = make_cylinder(1.0, 6.0, 32, Vec3::new(0.0, 0.0, -3.0));
        let result = csg_difference(&slab, &cylinder);
        let expected = 32.0 - std::f64::consts::PI * 2.0;
        approx(signed_volume(&result), expected, 0.3);
    }

    #[test]
    fn csg_union_disjoint_fast_path_merges_geometry_and_metadata() {
        let mut a = make_box(2.0, 2.0, 2.0, Vec3::new(-5.0, 0.0, 0.0));
        a.name = "Left".to_string();
        a.layer = "Solids".to_string();
        a.color = [1, 2, 3];
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 0.0, 0.0));

        let result = csg_union(&a, &b);
        // No BSP: the merged result is exactly both triangle sets.
        assert_eq!(
            result.triangle_count(),
            a.triangle_count() + b.triangle_count()
        );
        assert_eq!(result.vertex_count(), a.vertex_count() + b.vertex_count());
        approx(signed_volume(&result), 16.0, 0.1);
        // Metadata comes from `a`, geometry spans both boxes.
        assert_eq!(result.name, "Left");
        assert_eq!(result.layer, "Solids");
        assert_eq!(result.color, [1, 2, 3]);
        let bbox = result.bounding_box();
        approx(bbox.min.x, -6.0, 1e-6);
        approx(bbox.max.x, 6.0, 1e-6);
    }

    #[test]
    fn csg_difference_disjoint_fast_path_returns_a() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-5.0, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 0.0, 0.0));

        let result = csg_difference(&a, &b);
        assert_eq!(result.positions, a.positions);
        assert_eq!(result.indices, a.indices);
        assert_eq!(result.triangle_count(), a.triangle_count());
        assert_eq!(result.name, a.name);
        approx(signed_volume(&result), 8.0, 0.1);
    }

    #[test]
    fn csg_intersection_disjoint_fast_path_is_empty() {
        let mut a = make_box(2.0, 2.0, 2.0, Vec3::new(-5.0, 0.0, 0.0));
        a.name = "KeptMeta".to_string();
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 0.0, 0.0));

        let result = csg_intersection(&a, &b);
        assert_eq!(result.triangle_count(), 0);
        assert!(result.positions.is_empty());
        assert_eq!(result.name, "KeptMeta");
    }

    #[test]
    fn csg_union_partially_overlapping_boxes_volume_and_bounds() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-0.5, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(0.5, 0.0, 0.0));

        let result = csg_union(&a, &b);
        approx(signed_volume(&result), 12.0, 0.1);
        let bbox = result.bounding_box();
        approx(bbox.min.x, -1.5, 1e-5);
        approx(bbox.max.x, 1.5, 1e-5);
        approx(bbox.min.y, -1.0, 1e-5);
        approx(bbox.max.y, 1.0, 1e-5);
    }

    #[test]
    fn csg_difference_partially_overlapping_boxes_volume() {
        // a is 2x2x2 at x = -0.5, b the same at x = +0.5: the carved
        // overlap is 1x2x2 = 4, leaving 8 - 4 = 4.
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-0.5, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(0.5, 0.0, 0.0));

        let result = csg_difference(&a, &b);
        approx(signed_volume(&result), 4.0, 0.1);
        // Only the shared slab is removed: the result stays on a's
        // negative-x side of the overlap.
        let bbox = result.bounding_box();
        approx(bbox.min.x, -1.5, 1e-5);
        approx(bbox.max.x, -0.5, 1e-5);
    }

    #[test]
    fn csg_intersection_partially_overlapping_boxes_volume_and_bounds() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-0.5, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(0.5, 0.0, 0.0));

        let result = csg_intersection(&a, &b);
        approx(signed_volume(&result), 4.0, 0.1);
        let bbox = result.bounding_box();
        approx(bbox.min.x, -0.5, 1e-5);
        approx(bbox.max.x, 0.5, 1e-5);
        approx(bbox.min.z, -1.0, 1e-5);
        approx(bbox.max.z, 1.0, 1e-5);
    }

    #[test]
    fn csg_union_nested_box_keeps_outer_volume() {
        // A small box fully inside a large one: the union is the large
        // box (the exact full-mesh fallback handles the containment).
        let outer = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let inner = make_box(2.0, 2.0, 2.0, Vec3::zero());

        let result = csg_union(&outer, &inner);
        approx(signed_volume(&result), 64.0, 0.2);
    }

    #[test]
    fn csg_difference_box_minus_nested_box_creates_cavity() {
        let outer = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let inner = make_box(2.0, 2.0, 2.0, Vec3::zero());

        let result = csg_difference(&outer, &inner);
        approx(signed_volume(&result), 56.0, 0.2);
    }

    #[test]
    fn csg_touching_boxes_are_treated_as_overlapping() {
        // Face-to-face boxes (gap exactly zero) must not take the
        // disjoint fast path: union keeps 16, intersection is empty.
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-1.0, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0));

        let union = csg_union(&a, &b);
        approx(signed_volume(&union), 16.0, 0.2);

        let intersection = csg_intersection(&a, &b);
        approx(signed_volume(&intersection), 0.0, 0.2);
    }

    #[test]
    fn csg_operations_with_empty_operands() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let empty = TriMesh::new("Empty");

        let union = csg_union(&a, &empty);
        approx(signed_volume(&union), 8.0, 0.1);
        let difference = csg_difference(&a, &empty);
        approx(signed_volume(&difference), 8.0, 0.1);
        let intersection = csg_intersection(&a, &empty);
        assert_eq!(intersection.triangle_count(), 0);
    }
}
