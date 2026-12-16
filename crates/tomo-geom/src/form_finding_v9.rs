//! Pure-Rust form-finding and spatial-analysis kernels (Wave Q-21A):
//! TPMS minimal surfaces by marching tetrahedra, Kangaroo-style
//! tensile-membrane relaxation, double-layer space-frame trusses,
//! sun-tracking kinetic louvres, 2D vector-field streamlines, the
//! distance-field medial axis, radial viewshed isovists and
//! Fibonacci-hemisphere daylight sky-view factors.
//!
//! Every kernel is total: non-finite or non-positive scalar inputs
//! fall back to documented defaults and counts are clamped to the
//! ranges stated per kernel, so no call panics on bad input. Mesh
//! results are triangle soup (or shared-vertex grids for the
//! membrane) with unit normals computed from the generated faces.

use std::collections::BTreeSet;

use crate::curve::{Curve, CurveKind};
use crate::math::Vec3;
use crate::mesh::TriMesh;

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn positive_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        fallback
    }
}

fn unit_or(v: Vec3, fallback: Vec3) -> Vec3 {
    let u = v.normalize();
    if u.length() > 1e-12 {
        u
    } else {
        fallback.normalize()
    }
}

/// Adds one triangle, flipping `b`/`c` when needed so the face normal
/// points away from `inside_ref` (the known-interior side).
fn add_tri_oriented(mesh: &mut TriMesh, a: Vec3, b: Vec3, c: Vec3, inside_ref: Vec3) {
    let normal = (b - a).cross(c - a);
    if normal.length() < 1e-15 {
        return;
    }
    let centroid = (a + b + c).scale(1.0 / 3.0);
    if normal.dot(centroid - inside_ref) < 0.0 {
        mesh.add_triangle(a, c, b);
    } else {
        mesh.add_triangle(a, b, c);
    }
}

fn finish_flat(mut mesh: TriMesh) -> TriMesh {
    mesh.compute_flat_normals();
    mesh
}

// ---------------------------------------------------------------------------
// 1. TPMS minimal surfaces (marching tetrahedra)
// ---------------------------------------------------------------------------

/// Triply periodic minimal surface family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TpmsKind {
    Gyroid,
    SchwarzP,
    SchwarzD,
}

impl TpmsKind {
    fn name(self) -> &'static str {
        match self {
            TpmsKind::Gyroid => "TPMS Gyroid",
            TpmsKind::SchwarzP => "TPMS SchwarzP",
            TpmsKind::SchwarzD => "TPMS SchwarzD",
        }
    }
}

fn tpms_field(kind: TpmsKind, u: f64, v: f64, w: f64) -> f64 {
    match kind {
        TpmsKind::Gyroid => {
            u.sin() * v.cos() + v.sin() * w.cos() + w.sin() * u.cos()
        }
        TpmsKind::SchwarzP => u.cos() + v.cos() + w.cos(),
        TpmsKind::SchwarzD => {
            u.sin() * v.sin() * w.sin()
                + u.sin() * v.cos() * w.cos()
                + u.cos() * v.sin() * w.cos()
                + u.cos() * v.cos() * w.sin()
        }
    }
}

/// Evaluates the TPMS implicit field at `point`; `u = 2*pi*periods*x/size`
/// (likewise `v`, `w`), so `size` is the domain edge and `periods` the
/// number of periods spanning it.
pub fn tpms_scalar_field(kind: TpmsKind, point: Vec3, size: f64, periods: f64) -> f64 {
    let size = positive_or(size, 8.0);
    let periods = positive_or(periods, 1.0);
    let phase = 2.0 * std::f64::consts::PI * periods / size;
    tpms_field(
        kind,
        finite_or(point.x, 0.0) * phase,
        finite_or(point.y, 0.0) * phase,
        finite_or(point.z, 0.0) * phase,
    )
}

fn tet_interp(a: Vec3, b: Vec3, sa: f64, sb: f64) -> Vec3 {
    let denom = sa - sb;
    if denom.abs() < 1e-15 {
        return a;
    }
    let t = (sa / denom).clamp(0.0, 1.0);
    a.lerp(b, t)
}

/// Marching-tetrahedra isosurface of one tetrahedron. `s` holds the
/// signed field (field - iso) at the four vertices; the surface side
/// `s >= 0` is treated as the solid interior for outward orientation.
fn marching_tet(mesh: &mut TriMesh, pts: [Vec3; 4], s: [f64; 4]) {
    let inside: Vec<usize> = (0..4).filter(|&i| s[i] >= 0.0).collect();
    let outside: Vec<usize> = (0..4).filter(|&i| s[i] < 0.0).collect();
    if inside.is_empty() || outside.is_empty() {
        return;
    }
    let inside_ref = inside
        .iter()
        .fold(Vec3::zero(), |acc, &i| acc + pts[i])
        .scale(1.0 / inside.len() as f64);
    let edge = |i: usize, j: usize| tet_interp(pts[i], pts[j], s[i], s[j]);
    match (inside.len(), outside.len()) {
        (1, 3) => {
            let a = inside[0];
            let p = [outside[0], outside[1], outside[2]];
            add_tri_oriented(
                mesh,
                edge(a, p[0]),
                edge(a, p[1]),
                edge(a, p[2]),
                inside_ref,
            );
        }
        (3, 1) => {
            let a = outside[0];
            let p = [inside[0], inside[1], inside[2]];
            add_tri_oriented(
                mesh,
                edge(a, p[0]),
                edge(a, p[1]),
                edge(a, p[2]),
                inside_ref,
            );
        }
        (2, 2) => {
            let (a, b) = (inside[0], inside[1]);
            let (c, d) = (outside[0], outside[1]);
            let pac = edge(a, c);
            let pad = edge(a, d);
            let pbd = edge(b, d);
            let pbc = edge(b, c);
            add_tri_oriented(mesh, pac, pad, pbd, inside_ref);
            add_tri_oriented(mesh, pac, pbd, pbc, inside_ref);
        }
        _ => {}
    }
}

/// Extracts the `iso_level` isosurface of a TPMS field over the cube
/// `[-size/2, size/2]^3` by marching tetrahedra (6 tetrahedra per
/// voxel). `resolution` (grid intervals per axis) is clamped to
/// `6..=24`; normals point out of the `field >= iso_level` region.
pub fn tpms_minimal_surface_mesh(
    kind: TpmsKind,
    size: f64,
    periods: f64,
    resolution: usize,
    iso_level: f64,
) -> TriMesh {
    let size = positive_or(size, 8.0);
    let periods = positive_or(periods, 1.0);
    let iso = finite_or(iso_level, 0.0);
    let res = resolution.clamp(6, 24);
    let n = res + 1;
    let coord = |i: usize| -size * 0.5 + size * (i as f64) / (res as f64);
    let mut values = vec![0.0; n * n * n];
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let p = Vec3::new(coord(i), coord(j), coord(k));
                values[(k * n + j) * n + i] = tpms_scalar_field(kind, p, size, periods) - iso;
            }
        }
    }
    let corners: [[usize; 3]; 8] = [
        [0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0],
        [0, 0, 1], [1, 0, 1], [0, 1, 1], [1, 1, 1],
    ];
    // Six tetrahedra around the 0-7 main diagonal.
    let tets: [[usize; 4]; 6] = [
        [0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7],
        [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7],
    ];
    let mut mesh = TriMesh::new(kind.name());
    for kz in 0..res {
        for jy in 0..res {
            for ix in 0..res {
                let mut pts = [Vec3::zero(); 8];
                let mut s = [0.0; 8];
                for (c, off) in corners.iter().enumerate() {
                    let (gx, gy, gz) = (ix + off[0], jy + off[1], kz + off[2]);
                    pts[c] = Vec3::new(coord(gx), coord(gy), coord(gz));
                    s[c] = values[(gz * n + gy) * n + gx];
                }
                for tet in tets {
                    marching_tet(
                        &mut mesh,
                        [pts[tet[0]], pts[tet[1]], pts[tet[2]], pts[tet[3]]],
                        [s[tet[0]], s[tet[1]], s[tet[2]], s[tet[3]]],
                    );
                }
            }
        }
    }
    finish_flat(mesh)
}

// ---------------------------------------------------------------------------
// 2. Tensile membrane (spring-network / Laplacian relaxation)
// ---------------------------------------------------------------------------

/// Builds a triangulated `nx x ny` membrane over `width x depth`
/// (counts clamped to `4..=32`, iterations to `1..=200`) by
/// Kangaroo-style relaxation: every free node moves halfway toward
/// the average of its grid neighbours each iteration, plus
/// `load_z * 0.1 * sin(pi*u) * sin(pi*v)` in Z (a downward load sags
/// the centre, upward lifts it). The four corners stay pinned at
/// `corner_z = [SW(-,-), SE(+,-), NE(+,+), NW(-,+)]`; the initial
/// surface is the bilinear interpolation of the corner heights.
pub fn tensile_membrane_relax(
    width: f64,
    depth: f64,
    nx: usize,
    ny: usize,
    corner_z: [f64; 4],
    load_z: f64,
    iterations: usize,
) -> TriMesh {
    let width = positive_or(width, 12.0);
    let depth = positive_or(depth, 10.0);
    let nx = nx.clamp(4, 32);
    let ny = ny.clamp(4, 32);
    let iterations = iterations.clamp(1, 200);
    let load = finite_or(load_z, 0.0).clamp(-5.0, 5.0);
    let cz: [f64; 4] = std::array::from_fn(|i| finite_or(corner_z[i], 0.0));
    let idx = |i: usize, j: usize| j * nx + i;
    let mut grid: Vec<Vec3> = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        let v = j as f64 / (ny - 1) as f64;
        for i in 0..nx {
            let u = i as f64 / (nx - 1) as f64;
            let z = (1.0 - u) * (1.0 - v) * cz[0]
                + u * (1.0 - v) * cz[1]
                + u * v * cz[2]
                + (1.0 - u) * v * cz[3];
            grid.push(Vec3::new(
                -width * 0.5 + width * u,
                -depth * 0.5 + depth * v,
                z,
            ));
        }
    }
    let pinned = |i: usize, j: usize| {
        (i == 0 || i == nx - 1) && (j == 0 || j == ny - 1)
    };
    for _ in 0..iterations {
        let old = grid.clone();
        for j in 0..ny {
            for i in 0..nx {
                if pinned(i, j) {
                    continue;
                }
                let mut sum = Vec3::zero();
                let mut count = 0.0;
                for (di, dj) in [(1isize, 0isize), (-1, 0), (0, 1), (0, -1)] {
                    let ni = i as isize + di;
                    let nj = j as isize + dj;
                    if ni >= 0 && nj >= 0 && ni < nx as isize && nj < ny as isize {
                        sum = sum + old[idx(ni as usize, nj as usize)];
                        count += 1.0;
                    }
                }
                let avg = sum.scale(1.0 / count);
                let p = old[idx(i, j)];
                let u = i as f64 / (nx - 1) as f64;
                let v = j as f64 / (ny - 1) as f64;
                let bump = (std::f64::consts::PI * u).sin() * (std::f64::consts::PI * v).sin();
                grid[idx(i, j)] = Vec3::new(
                    p.x + (avg.x - p.x) * 0.5,
                    p.y + (avg.y - p.y) * 0.5,
                    p.z + (avg.z - p.z) * 0.5 + load * 0.1 * bump,
                );
            }
        }
    }
    let mut mesh = TriMesh::new("Tensile Membrane");
    for p in &grid {
        mesh.add_vertex(*p);
    }
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = idx(i, j) as u32;
            let b = idx(i + 1, j) as u32;
            let c = idx(i + 1, j + 1) as u32;
            let d = idx(i, j + 1) as u32;
            mesh.add_triangle_indices(a, b, c);
            mesh.add_triangle_indices(a, c, d);
        }
    }
    mesh.compute_smooth_normals();
    mesh
}

// ---------------------------------------------------------------------------
// 3. Double-layer space-frame truss
// ---------------------------------------------------------------------------

/// Adds one capped prismatic strut of `radius` (hexagonal section)
/// between `a` and `b`, oriented outward from its axis.
fn add_strut(mesh: &mut TriMesh, a: Vec3, b: Vec3, radius: f64) {
    let axis = b - a;
    let len = axis.length();
    if len < 1e-12 || !len.is_finite() {
        return;
    }
    let dir = axis.scale(1.0 / len);
    let helper = if dir.dot(Vec3::unit_z()).abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let u = unit_or(helper - dir.scale(dir.dot(helper)), Vec3::unit_x());
    let v = dir.cross(u);
    const SIDES: usize = 6;
    let mut ring_a = [Vec3::zero(); SIDES];
    let mut ring_b = [Vec3::zero(); SIDES];
    for (k, (ra, rb)) in ring_a.iter_mut().zip(ring_b.iter_mut()).enumerate() {
        let theta = 2.0 * std::f64::consts::PI * k as f64 / SIDES as f64;
        let radial = u.scale(theta.cos()) + v.scale(theta.sin());
        *ra = a + radial.scale(radius);
        *rb = b + radial.scale(radius);
    }
    let axis_point = |p: Vec3| {
        let t = (p - a).dot(dir).clamp(0.0, len);
        a + dir.scale(t)
    };
    for k in 0..SIDES {
        let k2 = (k + 1) % SIDES;
        let (a0, a1, b0, b1) = (ring_a[k], ring_a[k2], ring_b[k], ring_b[k2]);
        add_tri_oriented(mesh, a0, b0, b1, axis_point(a0));
        add_tri_oriented(mesh, a0, b1, a1, axis_point(a0));
        // End caps, wound away from the strut interior.
        add_tri_oriented(mesh, a, a1, a0, a + dir);
        add_tri_oriented(mesh, b, b0, b1, b - dir);
    }
}

/// Builds a double-layer octahedral space frame: a top chord grid of
/// `(nx+1) x (ny+1)` nodes at `z = depth_z` (module counts clamped to
/// `1..=32`), a bottom chord grid at cell centres on `z = 0`, and
/// diagonal struts from every bottom node to its four surrounding
/// top nodes. All members are capped prisms of `member_radius`
/// merged into one mesh with unit (flat) normals.
pub fn space_frame_truss_mesh(
    width: f64,
    depth: f64,
    depth_z: f64,
    nx: usize,
    ny: usize,
    member_radius: f64,
) -> TriMesh {
    let width = positive_or(width, 16.0);
    let depth = positive_or(depth, 12.0);
    let depth_z = positive_or(depth_z, 1.8);
    let nx = nx.clamp(1, 32);
    let ny = ny.clamp(1, 32);
    let radius = if member_radius.is_finite() {
        member_radius.clamp(0.01, 1.0)
    } else {
        0.1
    };
    let top_x = |i: usize| -width * 0.5 + width * i as f64 / nx as f64;
    let top_y = |j: usize| -depth * 0.5 + depth * j as f64 / ny as f64;
    let top = |i: usize, j: usize| Vec3::new(top_x(i), top_y(j), depth_z);
    let bot = |i: usize, j: usize| {
        Vec3::new(
            -width * 0.5 + width * (i as f64 + 0.5) / nx as f64,
            -depth * 0.5 + depth * (j as f64 + 0.5) / ny as f64,
            0.0,
        )
    };
    let mut mesh = TriMesh::new("Space Frame");
    for j in 0..=ny {
        for i in 0..nx {
            add_strut(&mut mesh, top(i, j), top(i + 1, j), radius);
        }
    }
    for j in 0..ny {
        for i in 0..=nx {
            add_strut(&mut mesh, top(i, j), top(i, j + 1), radius);
        }
    }
    for j in 0..ny {
        for i in 0..nx.saturating_sub(1) {
            add_strut(&mut mesh, bot(i, j), bot(i + 1, j), radius);
        }
    }
    for j in 0..ny.saturating_sub(1) {
        for i in 0..nx {
            add_strut(&mut mesh, bot(i, j), bot(i, j + 1), radius);
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let b = bot(i, j);
            for corner in [top(i, j), top(i + 1, j), top(i + 1, j + 1), top(i, j + 1)] {
                add_strut(&mut mesh, b, corner, radius);
            }
        }
    }
    finish_flat(mesh)
}

// ---------------------------------------------------------------------------
// 4. Kinetic louvre facade
// ---------------------------------------------------------------------------

/// Adds an oriented thin box centred at `center` with half-extent
/// vectors `hu`, `hv`, `hw` along its three axes.
fn add_box(mesh: &mut TriMesh, center: Vec3, hu: Vec3, hv: Vec3, hw: Vec3) {
    let p = |su: f64, sv: f64, sw: f64| center + hu.scale(su) + hv.scale(sv) + hw.scale(sw);
    let faces: [[Vec3; 4]; 6] = [
        [p(1.0, -1.0, -1.0), p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0), p(1.0, -1.0, 1.0)],
        [p(-1.0, -1.0, -1.0), p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0), p(-1.0, 1.0, -1.0)],
        [p(-1.0, 1.0, -1.0), p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0), p(-1.0, 1.0, 1.0)],
        [p(-1.0, -1.0, -1.0), p(-1.0, -1.0, 1.0), p(1.0, -1.0, 1.0), p(1.0, -1.0, -1.0)],
        [p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0), p(1.0, 1.0, 1.0), p(1.0, -1.0, 1.0)],
        [p(-1.0, -1.0, -1.0), p(1.0, -1.0, -1.0), p(1.0, 1.0, -1.0), p(-1.0, 1.0, -1.0)],
    ];
    for f in faces {
        add_tri_oriented(mesh, f[0], f[1], f[2], center);
        add_tri_oriented(mesh, f[0], f[2], f[3], center);
    }
}

/// Generates `count` louver blades (clamped to `1..=64`) over a
/// `width x height` facade. Horizontal blades span X and stack in Z;
/// vertical blades span Z and array in X. Each blade's face normal
/// tracks the sun: the normal is the projection of `sun_dir` onto the
/// blade's tilt plane (YZ for horizontal, XY for vertical), so the
/// blade chord (`blade_depth`) sits perpendicular to the sun in that
/// plane. Blades are thin outward-oriented boxes.
pub fn kinetic_louvre_facade_mesh(
    width: f64,
    height: f64,
    count: usize,
    blade_depth: f64,
    sun_dir: Vec3,
    horizontal: bool,
) -> TriMesh {
    let width = positive_or(width, 14.0);
    let height = positive_or(height, 6.0);
    let count = count.clamp(1, 64);
    let blade_depth = positive_or(blade_depth, 0.45);
    let thickness = (blade_depth * 0.1).clamp(0.01, 0.06);
    let sun = unit_or(sun_dir, Vec3::new(0.5, -0.5, 1.0));
    let mut mesh = TriMesh::new("Kinetic Louvre Facade");
    if horizontal {
        let normal = unit_or(Vec3::new(0.0, sun.y, sun.z), Vec3::new(0.0, -1.0, 0.0));
        let chord = Vec3::new(0.0, -normal.z, normal.y);
        for k in 0..count {
            let z = -height * 0.5 + height * (k as f64 + 0.5) / count as f64;
            add_box(
                &mut mesh,
                Vec3::new(0.0, 0.0, z),
                Vec3::unit_x().scale(width * 0.5),
                chord.scale(blade_depth * 0.5),
                normal.scale(thickness * 0.5),
            );
        }
    } else {
        let normal = unit_or(Vec3::new(sun.x, sun.y, 0.0), Vec3::new(0.0, -1.0, 0.0));
        let chord = Vec3::new(-normal.y, normal.x, 0.0);
        for k in 0..count {
            let x = -width * 0.5 + width * (k as f64 + 0.5) / count as f64;
            add_box(
                &mut mesh,
                Vec3::new(x, 0.0, 0.0),
                Vec3::unit_z().scale(height * 0.5),
                chord.scale(blade_depth * 0.5),
                normal.scale(thickness * 0.5),
            );
        }
    }
    finish_flat(mesh)
}

// ---------------------------------------------------------------------------
// 5. 2D vector-field streamlines (RK2 midpoint)
// ---------------------------------------------------------------------------

fn field_2d(p: Vec3, attractors: &[Vec3], vortex: f64) -> Vec3 {
    if attractors.is_empty() {
        return Vec3::unit_x();
    }
    let vortex = finite_or(vortex, 0.0);
    let mut field = Vec3::zero();
    for a in attractors {
        if !(a.x.is_finite() && a.y.is_finite()) {
            continue;
        }
        let d = Vec3::new(p.x - a.x, p.y - a.y, 0.0);
        let dist = d.length();
        if dist < 1e-9 {
            continue;
        }
        let decay = 1.0 / (1.0 + dist);
        let to_attractor = d.scale(-decay / dist);
        let tangential = Vec3::new(-d.y, d.x, 0.0).scale(vortex * decay / dist);
        field = field + to_attractor + tangential;
    }
    field
}

/// Integrates one streamline per seed through the 2D field of radial
/// attraction plus tangential vortex flow around `attractors`
/// (field strength decays as `1/(1+dist)`), using RK2 midpoint steps
/// of `step_size` (the step direction is the normalized field). Each
/// emitted open `Curve` starts at its seed (Z preserved) and holds
/// up to `steps + 1` points (at most 512 steps), stopping early where
/// the field vanishes. With no attractors the field is +X.
pub fn vector_field_streamlines_2d(
    attractors: &[Vec3],
    seeds: &[Vec3],
    step_size: f64,
    steps: usize,
    vortex: f64,
) -> Vec<Curve> {
    let step = positive_or(step_size, 0.4);
    let steps = steps.min(512);
    let mut curves = Vec::new();
    for seed in seeds {
        let start = Vec3::new(
            finite_or(seed.x, 0.0),
            finite_or(seed.y, 0.0),
            finite_or(seed.z, 0.0),
        );
        let mut points = vec![start];
        let mut p = start;
        for _ in 0..steps {
            let k1 = field_2d(p, attractors, vortex);
            if k1.length() < 1e-12 {
                break;
            }
            let mid = p + k1.normalize().scale(step * 0.5);
            let k2 = field_2d(mid, attractors, vortex);
            if k2.length() < 1e-12 {
                break;
            }
            p = p + k2.normalize().scale(step);
            p.z = start.z;
            points.push(p);
        }
        curves.push(Curve {
            points,
            closed: false,
            kind: CurveKind::Polyline,
        });
    }
    curves
}

// ---------------------------------------------------------------------------
// 6. Medial-axis skeleton (distance-to-boundary ridge grid)
// ---------------------------------------------------------------------------

fn closest_on_segment_xy(p: Vec3, a: Vec3, b: Vec3) -> (Vec3, f64) {
    let ab = Vec3::new(b.x - a.x, b.y - a.y, 0.0);
    let ap = Vec3::new(p.x - a.x, p.y - a.y, 0.0);
    let denom = ab.dot(ab);
    let t = if denom > 1e-18 {
        (ap.dot(ab) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = a + ab.scale(t);
    (closest, p.distance(closest))
}

fn same_line_xy(p1: Vec3, p2: Vec3, d1: Vec3, d2: Vec3) -> bool {
    if d1.dot(d2).abs() < 0.999999 {
        return false;
    }
    let u = d1.normalize();
    let rel = Vec3::new(p2.x - p1.x, p2.y - p1.y, 0.0);
    rel.cross(u).length() < 1e-7
}

fn point_in_polygon_xy(x: f64, y: f64, poly: &[Vec3]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > y) != (b.y > y) {
            let x_cross = a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y);
            if x < x_cross {
                inside = !inside;
            }
        }
    }
    inside
}

/// Extracts the medial-axis skeleton of a closed 2D polygon on a
/// distance-to-boundary grid (`resolution` clamped to `8..=32` along
/// the longer bounding-box side). A grid node is a ridge cell when
/// two geometrically distinct boundary points (not on the same
/// supporting line) tie for nearest boundary distance within one
/// cell. Ridge cells are chained (8-neighbour greedy walks) into
/// open spine `Curve`s at the polygon's mean Z. Degenerate inputs
/// (fewer than 3 points, empty extent) yield no curves.
pub fn medial_axis_skeleton_2d(polygon: &Curve, resolution: usize) -> Vec<Curve> {
    let mut pts: Vec<Vec3> = polygon
        .points
        .iter()
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .map(|p| Vec3::new(p.x, p.y, finite_or(p.z, 0.0)))
        .collect();
    if polygon.closed && pts.len() > 1 {
        let first = pts[0];
        let last = pts[pts.len() - 1];
        if (first.x - last.x).abs() < 1e-9 && (first.y - last.y).abs() < 1e-9 {
            pts.pop();
        }
    }
    if pts.len() < 3 {
        return Vec::new();
    }
    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut z_sum = 0.0;
    for p in &pts {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
        z_sum += p.z;
    }
    let width = x1 - x0;
    let height = y1 - y0;
    if width < 1e-12 || height < 1e-12 {
        return Vec::new();
    }
    let z_mean = z_sum / pts.len() as f64;
    let res = resolution.clamp(8, 32) as f64;
    let cells_x = if width >= height {
        res as usize
    } else {
        ((res * width / height).round() as usize).clamp(4, res as usize)
    };
    let cells_y = if height > width {
        res as usize
    } else {
        ((res * height / width).round() as usize).clamp(4, res as usize)
    };
    let nx = cells_x + 1;
    let ny = cells_y + 1;
    let dx = width / cells_x as f64;
    let dy = height / cells_y as f64;
    let cell = dx.max(dy);
    let edges: Vec<(Vec3, Vec3, Vec3)> = (0..pts.len())
        .map(|i| {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            (a, b, Vec3::new(b.x - a.x, b.y - a.y, 0.0))
        })
        .collect();

    let mut candidates: BTreeSet<(usize, usize)> = BTreeSet::new();
    for j in 0..ny {
        for i in 0..nx {
            let p = Vec3::new(x0 + dx * i as f64, y0 + dy * j as f64, 0.0);
            if !point_in_polygon_xy(p.x, p.y, &pts) {
                continue;
            }
            let mut best = (f64::INFINITY, Vec3::zero(), Vec3::zero());
            for &(a, b, dir) in &edges {
                let (closest, dist) = closest_on_segment_xy(p, a, b);
                if dist < best.0 {
                    best = (dist, closest, dir);
                }
            }
            let d1 = best.0;
            if !(d1 > 0.6 * cell) {
                continue;
            }
            let separation = (1.2 * d1).max(1.5 * cell);
            let mut d2 = f64::INFINITY;
            for &(a, b, dir) in &edges {
                let (closest, dist) = closest_on_segment_xy(p, a, b);
                if best.1.distance(closest) <= separation {
                    continue;
                }
                if same_line_xy(best.1, closest, best.2, dir) {
                    continue;
                }
                if dist < d2 {
                    d2 = dist;
                }
            }
            if d2 <= d1 + cell + 0.02 * d1 {
                candidates.insert((i, j));
            }
        }
    }

    let neighbours = |node: (usize, usize)| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for dj in -1isize..=1 {
            for di in -1isize..=1 {
                if di == 0 && dj == 0 {
                    continue;
                }
                let ni = node.0 as isize + di;
                let nj = node.1 as isize + dj;
                if ni >= 0 && nj >= 0 {
                    let n = (ni as usize, nj as usize);
                    if candidates.contains(&n) {
                        out.push(n);
                    }
                }
            }
        }
        out
    };

    let mut visited: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut curves = Vec::new();
    while let Some(&start) = candidates.iter().find(|n| !visited.contains(n)) {
        // Start each walk at the lowest-degree remaining cell of this
        // component run for deterministic, spine-like traces.
        let mut path: Vec<(usize, usize)> = Vec::new();
        let mut current = start;
        let mut prev_dir: Option<(isize, isize)> = None;
        loop {
            visited.insert(current);
            path.push(current);
            let options: Vec<(usize, usize)> = neighbours(current)
                .into_iter()
                .filter(|n| !visited.contains(n))
                .collect();
            if options.is_empty() {
                // `current` is the end of this walk; restart handling
                // is left to the outer loop for leftover cells.
                let _ = prev_dir;
                break;
            }
            let next = match prev_dir {
                Some((pdi, pdj)) => options
                    .iter()
                    .copied()
                    .max_by_key(|n| {
                        let di = n.0 as isize - current.0 as isize;
                        let dj = n.1 as isize - current.1 as isize;
                        di * pdi + dj * pdj
                    })
                    .unwrap_or(options[0]),
                None => options[0],
            };
            prev_dir = Some((
                next.0 as isize - current.0 as isize,
                next.1 as isize - current.1 as isize,
            ));
            current = next;
        }
        let points: Vec<Vec3> = path
            .iter()
            .map(|&(i, j)| Vec3::new(x0 + dx * i as f64, y0 + dy * j as f64, z_mean))
            .collect();
        if points.len() >= 2 {
            curves.push(Curve {
                points,
                closed: false,
                kind: CurveKind::Polyline,
            });
        }
    }
    curves
}

// ---------------------------------------------------------------------------
// 7. Viewshed isovist
// ---------------------------------------------------------------------------

/// Result of a 2D radial viewshed cast: the closed visibility
/// polygon plus its planar metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct IsovistResult {
    pub polygon: Curve,
    pub area: f64,
    pub perimeter: f64,
    pub compactness: f64,
}

fn cross2(a: Vec3, b: Vec3) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Casts `rays` (clamped to `16..=360`) radial rays through 360
/// degrees around `observer` in XY against the obstacle polyline
/// edges (closed curves also test their closing edge) and builds
/// the closed visibility polygon: each vertex sits at the nearest
/// hit or at `max_radius`. `compactness = 4*pi*area/perimeter^2`,
/// clamped to `[0, 1]`.
pub fn viewshed_isovist_2d(
    observer: Vec3,
    obstacles: &[Curve],
    max_radius: f64,
    rays: usize,
) -> IsovistResult {
    let max_radius = positive_or(max_radius, 15.0);
    let rays = rays.clamp(16, 360);
    let origin = Vec3::new(
        finite_or(observer.x, 0.0),
        finite_or(observer.y, 0.0),
        finite_or(observer.z, 0.0),
    );
    let mut segments: Vec<(Vec3, Vec3)> = Vec::new();
    for curve in obstacles {
        let pts: Vec<Vec3> = curve
            .points
            .iter()
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .copied()
            .collect();
        if pts.len() < 2 {
            continue;
        }
        for w in pts.windows(2) {
            segments.push((w[0], w[1]));
        }
        if curve.closed {
            segments.push((pts[pts.len() - 1], pts[0]));
        }
    }
    let mut points: Vec<Vec3> = Vec::with_capacity(rays);
    for k in 0..rays {
        let theta = 2.0 * std::f64::consts::PI * k as f64 / rays as f64;
        let dir = Vec3::new(theta.cos(), theta.sin(), 0.0);
        let mut nearest = max_radius;
        for &(a, b) in &segments {
            let e = Vec3::new(b.x - a.x, b.y - a.y, 0.0);
            let denom = cross2(dir, e);
            if denom.abs() < 1e-15 {
                continue;
            }
            let ao = Vec3::new(a.x - origin.x, a.y - origin.y, 0.0);
            let t = cross2(ao, e) / denom;
            let u = cross2(ao, dir) / denom;
            if t > 1e-7 && (-1e-9..=1.0 + 1e-9).contains(&u) && t < nearest {
                nearest = t;
            }
        }
        points.push(origin + dir.scale(nearest));
    }
    let mut area2 = 0.0;
    let mut perimeter = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        area2 += a.x * b.y - b.x * a.y;
        perimeter += a.distance(b);
    }
    let area = 0.5 * area2.abs();
    let compactness = if perimeter > 1e-15 {
        (4.0 * std::f64::consts::PI * area / (perimeter * perimeter)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    IsovistResult {
        polygon: Curve {
            points,
            closed: true,
            kind: CurveKind::Polygon,
        },
        area,
        perimeter,
        compactness,
    }
}

// ---------------------------------------------------------------------------
// 8. Daylight sky view factor (Fibonacci hemisphere ray casting)
// ---------------------------------------------------------------------------

struct PreparedMesh {
    tris: Vec<(Vec3, Vec3, Vec3)>,
    min: Vec3,
    max: Vec3,
}

fn prepare_mesh(mesh: &TriMesh) -> PreparedMesh {
    let pos = |i: u32| -> Option<Vec3> {
        mesh.positions.get(i as usize).map(|p| Vec3::from_f32(*p))
    };
    let mut tris = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        if let (Some(a), Some(b), Some(c)) = (pos(tri[0]), pos(tri[1]), pos(tri[2])) {
            tris.push((a, b, c));
        }
    }
    let (mut min, mut max) = (
        Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for &(a, b, c) in &tris {
        for p in [a, b, c] {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
    }
    PreparedMesh { tris, min, max }
}

fn ray_hits_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> bool {
    let (o, d, lo, hi) = (
        [origin.x, origin.y, origin.z],
        [dir.x, dir.y, dir.z],
        [min.x, min.y, min.z],
        [max.x, max.y, max.z],
    );
    let (mut t_lo, mut t_hi) = (0.0f64, f64::INFINITY);
    for axis in 0..3 {
        if d[axis].abs() < 1e-15 {
            if o[axis] < lo[axis] || o[axis] > hi[axis] {
                return false;
            }
        } else {
            let inv = 1.0 / d[axis];
            let mut t0 = (lo[axis] - o[axis]) * inv;
            let mut t1 = (hi[axis] - o[axis]) * inv;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            t_lo = t_lo.max(t0);
            t_hi = t_hi.min(t1);
            if t_lo > t_hi {
                return false;
            }
        }
    }
    t_hi > 1e-7
}

/// Möller–Trumbore ray/triangle test (both faces), `t > 1e-7`.
fn ray_hits_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> bool {
    let e1 = b - a;
    let e2 = c - a;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-12 {
        return false;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - a;
    let u = tvec.dot(pvec) * inv_det;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return false;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv_det;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return false;
    }
    let t = e2.dot(qvec) * inv_det;
    t > 1e-7
}

/// Returns the sky view factor of each point in `[0, 1]`: the
/// fraction of `sky_rays` (clamped to `8..=128`) Fibonacci
/// upper-hemisphere directions that escape all `context_meshes`
/// (per-mesh AABB pre-filter, then Möller–Trumbore). With no
/// context every factor is 1.
pub fn daylight_sky_view_factor(
    points: &[Vec3],
    context_meshes: &[TriMesh],
    sky_rays: usize,
) -> Vec<f64> {
    let sky_rays = sky_rays.clamp(8, 128);
    let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
    let dirs: Vec<Vec3> = (0..sky_rays)
        .map(|i| {
            let z = (i as f64 + 0.5) / sky_rays as f64;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let phi = golden * i as f64;
            Vec3::new(r * phi.cos(), r * phi.sin(), z)
        })
        .collect();
    let prepared: Vec<PreparedMesh> = context_meshes.iter().map(prepare_mesh).collect();
    let mut out = Vec::with_capacity(points.len());
    for point in points {
        if !(point.x.is_finite() && point.y.is_finite() && point.z.is_finite()) {
            out.push(1.0);
            continue;
        }
        let mut blocked = 0usize;
        for dir in &dirs {
            let hit = prepared.iter().any(|m| {
                ray_hits_aabb(*point, *dir, m.min, m.max)
                    && m.tris
                        .iter()
                        .any(|&(a, b, c)| ray_hits_triangle(*point, *dir, a, b, c))
            });
            if hit {
                blocked += 1;
            }
        }
        out.push(1.0 - blocked as f64 / sky_rays as f64);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_tol(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "expected {a} ~= {b} within {tol}");
    }

    fn assert_mesh_valid(mesh: &TriMesh) {
        assert!(mesh.triangle_count() > 0, "mesh has no triangles");
        assert_eq!(mesh.indices.len() % 3, 0);
        assert_eq!(mesh.normals.len(), mesh.positions.len(), "unit normals per vertex");
        assert!(
            mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()),
            "index out of range"
        );
        assert!(
            mesh.positions.iter().all(|p| p.iter().all(|x| x.is_finite())),
            "non-finite position"
        );
        for n in &mesh.normals {
            let len = ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as f64).sqrt();
            approx_tol(len, 1.0, 1e-4);
        }
    }

    fn mesh_points(mesh: &TriMesh) -> Vec<Vec3> {
        mesh.positions.iter().map(|p| Vec3::from_f32(*p)).collect()
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Curve {
        Curve {
            points: vec![
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x1, y0, 0.0),
                Vec3::new(x1, y1, 0.0),
                Vec3::new(x0, y1, 0.0),
            ],
            closed: true,
            kind: CurveKind::Polygon,
        }
    }

    fn quad_mesh(x0: f64, x1: f64, y0: f64, y1: f64, z: f64) -> TriMesh {
        let mut mesh = TriMesh::new("context");
        mesh.add_quad(
            Vec3::new(x0, y0, z),
            Vec3::new(x1, y0, z),
            Vec3::new(x1, y1, z),
            Vec3::new(x0, y1, z),
        );
        mesh
    }

    #[test]
    fn tpms_gyroid_nonempty_bounded_unit_normals() {
        let mesh = tpms_minimal_surface_mesh(TpmsKind::Gyroid, 8.0, 1.5, 10, 0.0);
        assert_mesh_valid(&mesh);
        for p in mesh_points(&mesh) {
            assert!(p.x.abs() <= 4.0 + 1e-6 && p.y.abs() <= 4.0 + 1e-6 && p.z.abs() <= 4.0 + 1e-6, "{p:?}");
        }
    }

    #[test]
    fn tpms_all_kinds_nonempty_and_named() {
        for (kind, name) in [
            (TpmsKind::Gyroid, "TPMS Gyroid"),
            (TpmsKind::SchwarzP, "TPMS SchwarzP"),
            (TpmsKind::SchwarzD, "TPMS SchwarzD"),
        ] {
            let mesh = tpms_minimal_surface_mesh(kind, 6.0, 1.0, 8, 0.0);
            assert_eq!(mesh.name, name);
            assert_mesh_valid(&mesh);
        }
    }

    #[test]
    fn tpms_resolution_and_field_clamps() {
        let low = tpms_minimal_surface_mesh(TpmsKind::Gyroid, 8.0, 1.5, 1, 0.0);
        let six = tpms_minimal_surface_mesh(TpmsKind::Gyroid, 8.0, 1.5, 6, 0.0);
        assert_eq!(low.triangle_count(), six.triangle_count(), "resolution clamps to 6");
        let high = tpms_minimal_surface_mesh(TpmsKind::SchwarzP, 8.0, 1.5, 999, 0.0);
        let capped = tpms_minimal_surface_mesh(TpmsKind::SchwarzP, 8.0, 1.5, 24, 0.0);
        assert_eq!(high.triangle_count(), capped.triangle_count(), "resolution clamps to 24");
        // A field sample is finite everywhere, and an impossible iso level is empty.
        assert!(tpms_scalar_field(TpmsKind::Gyroid, Vec3::new(1.0, 2.0, 3.0), 8.0, 1.5).is_finite());
        let empty = tpms_minimal_surface_mesh(TpmsKind::Gyroid, 8.0, 1.5, 8, 99.0);
        assert_eq!(empty.triangle_count(), 0);
    }

    #[test]
    fn tensile_corners_pinned_and_center_sags_under_load() {
        let mesh = tensile_membrane_relax(12.0, 10.0, 9, 9, [5.0, 5.0, 1.0, 1.0], -0.5, 80);
        assert_mesh_valid(&mesh);
        let pts = mesh_points(&mesh);
        let at = |i: usize, j: usize| pts[j * 9 + i];
        approx_tol(at(0, 0).z, 5.0, 1e-9);
        approx_tol(at(8, 0).z, 5.0, 1e-9);
        approx_tol(at(8, 8).z, 1.0, 1e-9);
        approx_tol(at(0, 8).z, 1.0, 1e-9);
        // Bilinear centre is (5+5+1+1)/4 = 3; a downward load sags below it.
        assert!(at(4, 4).z < 3.0, "centre z {} must sag below 3", at(4, 4).z);
    }

    #[test]
    fn tensile_load_sign_and_iteration_count_monotonic() {
        let corners = [2.0, 2.0, 2.0, 2.0];
        let centre = |load: f64, iters: usize| {
            let mesh = tensile_membrane_relax(10.0, 10.0, 9, 9, corners, load, iters);
            mesh_points(&mesh)[4 * 9 + 4].z
        };
        assert!(centre(-0.5, 60) < 2.0, "downward load sags");
        assert!(centre(0.5, 60) > 2.0, "upward load lifts");
        assert!(centre(-0.5, 200) < centre(-0.5, 1), "more iterations sag further");
        approx_tol(centre(0.0, 50), 2.0, 1e-9);
    }

    #[test]
    fn tensile_grid_clamped_triangle_counts() {
        let tiny = tensile_membrane_relax(10.0, 10.0, 1, 1, [0.0; 4], 0.0, 1);
        assert_eq!(tiny.triangle_count(), 3 * 3 * 2, "nx/ny clamp to 4 nodes");
        let huge = tensile_membrane_relax(10.0, 10.0, 999, 999, [0.0; 4], 0.0, 1);
        assert_eq!(huge.triangle_count(), 31 * 31 * 2, "nx/ny clamp to 32 nodes");
        assert_mesh_valid(&tiny);
    }

    #[test]
    fn space_frame_bounds_and_unit_normals() {
        let mesh = space_frame_truss_mesh(16.0, 12.0, 1.8, 6, 4, 0.1);
        assert_mesh_valid(&mesh);
        let pts = mesh_points(&mesh);
        let (mut lo, mut hi) = (Vec3::new(1e9, 1e9, 1e9), Vec3::new(-1e9, -1e9, -1e9));
        for p in &pts {
            lo.x = lo.x.min(p.x); lo.y = lo.y.min(p.y); lo.z = lo.z.min(p.z);
            hi.x = hi.x.max(p.x); hi.y = hi.y.max(p.y); hi.z = hi.z.max(p.z);
        }
        assert!(lo.x >= -8.0 - 0.15 && hi.x <= 8.0 + 0.15, "x within width + radius: {lo:?} {hi:?}");
        assert!(lo.z >= -0.15 && hi.z <= 1.8 + 0.15, "z within depth + radius: {lo:?} {hi:?}");
        approx_tol(hi.z, 1.9, 0.02);
    }

    #[test]
    fn space_frame_radius_grows_top_extent() {
        let small = space_frame_truss_mesh(8.0, 8.0, 1.0, 2, 2, 0.05);
        let big = space_frame_truss_mesh(8.0, 8.0, 1.0, 2, 2, 0.3);
        let top_z = |m: &TriMesh| mesh_points(m).iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        approx_tol(top_z(&small), 1.05, 0.02);
        approx_tol(top_z(&big), 1.3, 0.02);
        assert!(big.triangle_count() == small.triangle_count(), "radius does not change member count");
    }

    #[test]
    fn space_frame_minimal_modules_still_valid() {
        let mesh = space_frame_truss_mesh(4.0, 4.0, 1.0, 0, 0, 0.1);
        assert_mesh_valid(&mesh);
        // One module: top chords 4 members + diagonals 4 members = 8 struts.
        assert_eq!(mesh.triangle_count(), 8 * 24);
    }

    #[test]
    fn louvre_horizontal_blade_count_and_span() {
        let mesh = kinetic_louvre_facade_mesh(14.0, 6.0, 14, 0.45, Vec3::new(0.5, -0.5, 1.0), true);
        assert_mesh_valid(&mesh);
        assert_eq!(mesh.triangle_count(), 14 * 12, "one thin box per blade");
        let pts = mesh_points(&mesh);
        approx_tol(pts.iter().map(|p| p.x).fold(f64::INFINITY, f64::min), -7.0, 1e-5);
        approx_tol(pts.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max), 7.0, 1e-5);
        approx_tol(pts.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max), 3.0, 0.25);
    }

    #[test]
    fn louvre_vertical_and_overhead_sun_geometry() {
        let vertical = kinetic_louvre_facade_mesh(14.0, 6.0, 10, 0.45, Vec3::new(0.5, -0.5, 1.0), false);
        assert_mesh_valid(&vertical);
        assert_eq!(vertical.triangle_count(), 10 * 12);
        let vpts = mesh_points(&vertical);
        approx_tol(vpts.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max), 3.0, 1e-5);
        approx_tol(vpts.iter().map(|p| p.z).fold(f64::INFINITY, f64::min), -3.0, 1e-5);

        // Overhead sun: horizontal blades lie flat, so their depth is
        // fully in Y; a zero sun direction falls back without panic.
        let overhead = kinetic_louvre_facade_mesh(10.0, 4.0, 4, 0.5, Vec3::unit_z(), true);
        let opts = mesh_points(&overhead);
        let span = opts.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max)
            - opts.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        approx_tol(span, 0.5, 0.08);
        let fallback = kinetic_louvre_facade_mesh(10.0, 4.0, 3, 0.5, Vec3::zero(), true);
        assert_mesh_valid(&fallback);
    }

    #[test]
    fn streamlines_without_attractors_go_straight() {
        let curves = vector_field_streamlines_2d(&[], &[Vec3::new(0.0, 1.0, 2.0)], 0.5, 4, 0.5);
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].points.len(), 5);
        approx_tol(curves[0].points[4].x, 2.0, 1e-9);
        approx_tol(curves[0].points[4].y, 1.0, 1e-9);
        approx_tol(curves[0].points[4].z, 2.0, 1e-9);
        assert!(!curves[0].closed);
    }

    #[test]
    fn streamlines_vortex_spirals_around_attractor() {
        let curves = vector_field_streamlines_2d(
            &[Vec3::zero()],
            &[Vec3::new(2.0, 0.0, 0.0)],
            0.2,
            24,
            1.0,
        );
        let curve = &curves[0];
        assert_eq!(curve.points.len(), 25);
        let end = curve.points[24];
        let angle = end.y.atan2(end.x);
        assert!(angle.abs() > 0.3, "vortex must rotate the streamline, end={end:?}");
        assert!(
            curve.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()),
            "streamline stays finite"
        );
    }

    #[test]
    fn streamlines_edge_cases() {
        assert!(vector_field_streamlines_2d(&[Vec3::zero()], &[], 0.4, 10, 0.5).is_empty());
        let frozen = vector_field_streamlines_2d(&[Vec3::zero()], &[Vec3::zero()], 0.4, 10, 0.5);
        assert_eq!(frozen[0].points.len(), 1, "seed at the attractor centre cannot move");
        let zero_steps = vector_field_streamlines_2d(&[], &[Vec3::new(1.0, 2.0, 3.0)], 0.4, 0, 0.0);
        assert_eq!(zero_steps[0].points.len(), 1);
    }

    #[test]
    fn medial_axis_rectangle_tracks_centreline() {
        let curves = medial_axis_skeleton_2d(&rect(0.0, 0.0, 8.0, 4.0), 14);
        assert!(!curves.is_empty(), "rectangle has a medial spine");
        let mut n = 0usize;
        let mut dev = 0.0;
        for curve in &curves {
            for p in &curve.points {
                assert!(p.x >= 0.0 && p.x <= 8.0 && p.y >= 0.0 && p.y <= 4.0, "spine inside rect: {p:?}");
                dev += (p.y - 2.0).abs();
                n += 1;
            }
        }
        assert!(n >= 2);
        assert!((dev / n as f64) < 0.65, "spine stays near y=2, mean dev {}", dev / n as f64);
    }

    #[test]
    fn medial_axis_disc_cluster_near_centre() {
        let mut pts = Vec::new();
        for k in 0..24 {
            let t = 2.0 * std::f64::consts::PI * k as f64 / 24.0;
            pts.push(Vec3::new(3.0 * t.cos(), 4.0 + 3.0 * t.sin(), 1.5));
        }
        let disc = Curve { points: pts, closed: true, kind: CurveKind::Polygon };
        let curves = medial_axis_skeleton_2d(&disc, 14);
        assert!(!curves.is_empty(), "disc has a medial cluster");
        for curve in &curves {
            for p in &curve.points {
                let r = ((p.x) * (p.x) + (p.y - 4.0) * (p.y - 4.0)).sqrt();
                assert!(r <= 3.0 + 1e-9, "spine inside disc: {p:?} r={r}");
                approx_tol(p.z, 1.5, 1e-9);
            }
        }
    }

    #[test]
    fn medial_axis_square_and_degenerate_inputs() {
        let square = medial_axis_skeleton_2d(&rect(0.0, 0.0, 4.0, 4.0), 14);
        assert!(!square.is_empty(), "square medial axis is its diagonals");
        for curve in &square {
            for p in &curve.points {
                assert!(p.x >= 0.0 && p.x <= 4.0 && p.y >= 0.0 && p.y <= 4.0, "{p:?}");
            }
        }
        let line = Curve {
            points: vec![Vec3::zero(), Vec3::unit_x()],
            closed: false,
            kind: CurveKind::Polyline,
        };
        assert!(medial_axis_skeleton_2d(&line, 14).is_empty());
        assert!(medial_axis_skeleton_2d(&rect(1.0, 1.0, 1.0, 5.0), 14).is_empty());
    }

    #[test]
    fn isovist_without_obstacles_is_regular_polygon() {
        let iso = viewshed_isovist_2d(Vec3::zero(), &[], 15.0, 72);
        assert!(iso.polygon.closed);
        assert_eq!(iso.polygon.points.len(), 72);
        let expected = 0.5 * 72.0 * 225.0 * (2.0 * std::f64::consts::PI / 72.0).sin();
        approx_tol(iso.area, expected, 1e-6);
        let side = 2.0 * 15.0 * (std::f64::consts::PI / 72.0).sin();
        approx_tol(iso.perimeter, 72.0 * side, 1e-6);
        approx_tol(iso.compactness, 4.0 * std::f64::consts::PI * iso.area / iso.perimeter.powi(2), 1e-9);
        assert!(iso.compactness > 0.9, "disc-like polygon is compact: {}", iso.compactness);
    }

    #[test]
    fn isovist_wall_blocks_east_rays_and_shrinks_area() {
        let wall = Curve {
            points: vec![Vec3::new(5.0, -2.0, 0.0), Vec3::new(5.0, 2.0, 0.0)],
            closed: false,
            kind: CurveKind::Polyline,
        };
        let blocked = viewshed_isovist_2d(Vec3::zero(), &[wall], 15.0, 72);
        approx_tol(blocked.polygon.points[0].x, 5.0, 1e-9);
        let open = viewshed_isovist_2d(Vec3::zero(), &[], 15.0, 72);
        assert!(blocked.area < open.area, "wall cuts the viewshed");
        assert!(blocked.perimeter > 0.0);
    }

    #[test]
    fn isovist_clamps_rays_and_respects_observer_z() {
        let iso = viewshed_isovist_2d(Vec3::new(1.0, 2.0, 7.0), &[], 10.0, 4);
        assert_eq!(iso.polygon.points.len(), 16, "rays clamp to 16");
        for p in &iso.polygon.points {
            approx_tol(p.z, 7.0, 1e-9);
            approx_tol(p.distance(Vec3::new(1.0, 2.0, 7.0)), 10.0, 1e-9);
        }
        let capped = viewshed_isovist_2d(Vec3::zero(), &[], 10.0, 999);
        assert_eq!(capped.polygon.points.len(), 360, "rays clamp to 360");
    }

    #[test]
    fn daylight_without_context_is_fully_open() {
        let values = daylight_sky_view_factor(&[Vec3::zero(), Vec3::new(3.0, 4.0, 1.0)], &[], 32);
        assert_eq!(values, vec![1.0, 1.0]);
        assert!(daylight_sky_view_factor(&[], &[], 32).is_empty());
    }

    #[test]
    fn daylight_full_canopy_blocks_all_sky() {
        let canopy = quad_mesh(-1000.0, 1000.0, -1000.0, 1000.0, 5.0);
        let values = daylight_sky_view_factor(&[Vec3::zero()], &[canopy], 32);
        approx_tol(values[0], 0.0, 1e-9);
    }

    #[test]
    fn daylight_half_canopy_and_context_below() {
        // Canopy over x >= 0 only: roughly half the hemisphere is blocked.
        let half = quad_mesh(0.0, 1000.0, -1000.0, 1000.0, 5.0);
        let values = daylight_sky_view_factor(&[Vec3::zero()], &[half], 128);
        assert!(values[0] > 0.35 && values[0] < 0.65, "half canopy SVF ~0.5, got {}", values[0]);
        // Context below the point never blocks upward rays.
        let floor = quad_mesh(-1000.0, 1000.0, -1000.0, 1000.0, -5.0);
        let below = daylight_sky_view_factor(&[Vec3::zero()], &[floor], 32);
        approx_tol(below[0], 1.0, 1e-9);
    }

    #[test]
    fn daylight_ray_count_clamped_and_values_in_range() {
        let canopy = quad_mesh(0.0, 1000.0, -1000.0, 1000.0, 5.0);
        let points = [Vec3::zero(), Vec3::new(50.0, 0.0, 0.0)];
        let clamped = daylight_sky_view_factor(&points, std::slice::from_ref(&canopy), 9999);
        let capped = daylight_sky_view_factor(&points, std::slice::from_ref(&canopy), 128);
        assert_eq!(clamped, capped, "sky rays clamp to 128");
        assert_eq!(clamped.len(), 2);
        assert!(clamped.iter().all(|v| (0.0..=1.0).contains(v)), "SVF in [0,1]: {clamped:?}");
    }
}
