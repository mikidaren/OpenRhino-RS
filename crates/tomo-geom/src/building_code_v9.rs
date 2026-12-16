//! Pure-Rust architectural code & floorplan engine.
//!
//! Four tools built on the shared grid helpers of this crate:
//! * [`compute_egress_dijkstra`] — multi-source 8-connected Dijkstra
//!   fire-egress travel distances over a floorplate grid rasterised
//!   from obstacle AABBs (thin slabs and whole-plate slabs ignored),
//!   checked against the IBC 60 m sprinklered / 30 m unsprinklered
//!   travel limits.
//! * [`compute_daylight_depth`] — EN 17037 / LEED perimeter daylight
//!   depth (`2.5 x floor_height` daylit threshold) with an
//!   obstacle-shadow penalty behind cores.
//! * [`generate_core_floorplan`] — high-rise central core, dual
//!   diagonal egress stairs, elevator bank, perimeter columns and
//!   glazing, lease-bay demising walls and a loop corridor, certified
//!   with the egress and daylight analyses above.
//! * [`generate_parking_layout`] — double-loaded 90-degree parking
//!   modules with ADA bays, an 8.1 m column grid snapped to stall
//!   dividers, drive-aisle curves and an entry ramp pad.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use crate::curve::CurveKind;
use crate::mesh::{colormap_space_syntax, colormap_viridis, HeatmapMetadata, TriMesh};
use crate::{Curve, Vec3};

const EPS: f64 = 1e-9;

// ---------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

/// Sanitised `(width, depth, cols, rows)` for the grid analyses:
/// plate at least 8 m square, grid clamped to `4..=48` per axis.
fn sanitize_grid(width: f64, depth: f64, cols: usize, rows: usize) -> (f64, f64, usize, usize) {
    let width = finite_or(width, 48.0).max(8.0);
    let depth = finite_or(depth, 36.0).max(8.0);
    (width, depth, cols.clamp(4, 48), rows.clamp(4, 48))
}

/// Blocking AABBs of the obstacle meshes: thin slabs
/// (`max_z - min_z < 0.8`) and footprints covering more than 90% of
/// the whole floorplate (or more) are ignored, so floor slabs never
/// block walkability.
fn blocking_aabbs(obstacles: &[TriMesh], width: f64, depth: f64) -> Vec<(Vec3, Vec3)> {
    let plate_area = width * depth;
    let mut out = Vec::new();
    for mesh in obstacles {
        if mesh.positions.is_empty() {
            continue;
        }
        let bbox = mesh.bounding_box();
        if !bbox.is_valid() {
            continue;
        }
        if bbox.max.z - bbox.min.z < 0.8 {
            continue;
        }
        let footprint = (bbox.max.x - bbox.min.x).max(0.0) * (bbox.max.y - bbox.min.y).max(0.0);
        if footprint > 0.90 * plate_area {
            continue;
        }
        out.push((bbox.min, bbox.max));
    }
    out
}

fn walkable_grid(
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    aabbs: &[(Vec3, Vec3)],
) -> Vec<bool> {
    let step_x = width / cols as f64;
    let step_y = depth / rows as f64;
    let mut walkable = vec![true; cols * rows];
    for row in 0..rows {
        let cy = (row as f64 + 0.5) * step_y;
        for col in 0..cols {
            let cx = (col as f64 + 0.5) * step_x;
            for &(min, max) in aabbs {
                if cx >= min.x && cx <= max.x && cy >= min.y && cy <= max.y {
                    walkable[row * cols + col] = false;
                    break;
                }
            }
        }
    }
    walkable
}

/// Adds an axis-aligned box (`min`..`max`) as six outward quads.
fn add_box(mesh: &mut TriMesh, min: Vec3, max: Vec3) {
    if max.x <= min.x || max.y <= min.y || max.z <= min.z {
        return;
    }
    let (x0, y0, z0) = (min.x, min.y, min.z);
    let (x1, y1, z1) = (max.x, max.y, max.z);
    // Bottom (-Z).
    mesh.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y0, z0),
    );
    // Top (+Z).
    mesh.add_quad(
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
    );
    // South (-Y).
    mesh.add_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y0, z1),
        Vec3::new(x0, y0, z1),
    );
    // North (+Y).
    mesh.add_quad(
        Vec3::new(x1, y1, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y1, z1),
        Vec3::new(x1, y1, z1),
    );
    // West (-X).
    mesh.add_quad(
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y0, z1),
        Vec3::new(x0, y1, z1),
    );
    // East (+X).
    mesh.add_quad(
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y1, z1),
        Vec3::new(x1, y0, z1),
    );
}

fn box_mesh(name: &str, min: Vec3, max: Vec3) -> TriMesh {
    let mut mesh = TriMesh::new(name);
    add_box(&mut mesh, min, max);
    mesh.compute_flat_normals();
    mesh
}

fn polyline(points: Vec<Vec3>, closed: bool) -> Curve {
    Curve {
        points,
        closed,
        kind: CurveKind::Polyline,
    }
}

// ---------------------------------------------------------------------
// 1. Fire egress Dijkstra
// ---------------------------------------------------------------------

/// Result of [`compute_egress_dijkstra`]: per-cell travel distances
/// to the nearest exit (0.0 on blocked and on unreachable cells),
/// aggregate statistics, the IBC verdict and a colored heatmap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EgressReport {
    pub cols: usize,
    pub rows: usize,
    pub travel_distances_m: Vec<f64>,
    pub max_travel_m: f64,
    pub mean_travel_m: f64,
    pub max_allowed_m: f64,
    pub ibc_compliant: bool,
    pub reachable_ratio: f64,
    pub heatmap_mesh: TriMesh,
}

#[derive(Debug, Clone, Copy)]
struct DijkstraState {
    cost: f64,
    index: usize,
}

impl PartialEq for DijkstraState {
    fn eq(&self, other: &Self) -> bool {
        self.cost == other.cost && self.index == other.index
    }
}
impl Eq for DijkstraState {}
impl PartialOrd for DijkstraState {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for DijkstraState {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse order so `BinaryHeap` behaves as a min-heap.
        other
            .cost
            .partial_cmp(&self.cost)
            .unwrap_or(Ordering::Equal)
            .then_with(|| other.index.cmp(&self.index))
    }
}

/// Multi-source fire-egress travel distance over a `width` x `depth`
/// plate rasterised to `cols` x `rows` cells. All `exits` seed the
/// Dijkstra search simultaneously (8-connected, true metric step
/// lengths); with no exits, two core exits at 35% / 65% of the width
/// on the mid-depth line are used. Blocked cells are the rasterised
/// obstacle AABBs (thin slabs and >90%-footprint slabs ignored).
/// `max_allowed_m` is 60 m sprinklered / 30 m unsprinklered (IBC).
pub fn compute_egress_dijkstra(
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    exits: &[Vec3],
    obstacles: &[TriMesh],
    sprinklered: bool,
) -> EgressReport {
    let (width, depth, cols, rows) = sanitize_grid(width, depth, cols, rows);
    let step_x = width / cols as f64;
    let step_y = depth / rows as f64;
    let aabbs = blocking_aabbs(obstacles, width, depth);
    let walkable = walkable_grid(width, depth, cols, rows, &aabbs);
    let walkable_count = walkable.iter().filter(|w| **w).count();

    let default_exits = [
        Vec3::new(width * 0.35, depth * 0.5, 0.0),
        Vec3::new(width * 0.65, depth * 0.5, 0.0),
    ];
    let exit_points: &[Vec3] = if exits.is_empty() {
        &default_exits
    } else {
        exits
    };

    // 8-connected Dijkstra from every snapped exit cell at once.
    let mut dist = vec![f64::INFINITY; cols * rows];
    let mut heap = BinaryHeap::new();
    for exit in exit_points {
        let ex = finite_or(exit.x, width * 0.5);
        let ey = finite_or(exit.y, depth * 0.5);
        // Snap to the nearest walkable cell centre.
        let mut best: Option<(f64, usize)> = None;
        for row in 0..rows {
            let cy = (row as f64 + 0.5) * step_y;
            for col in 0..cols {
                let idx = row * cols + col;
                if !walkable[idx] {
                    continue;
                }
                let cx = (col as f64 + 0.5) * step_x;
                let d = (cx - ex) * (cx - ex) + (cy - ey) * (cy - ey);
                if best.map_or(true, |(bd, _)| d < bd) {
                    best = Some((d, idx));
                }
            }
        }
        if let Some((_, idx)) = best {
            if dist[idx] > 0.0 {
                dist[idx] = 0.0;
                heap.push(DijkstraState { cost: 0.0, index: idx });
            }
        }
    }
    while let Some(state) = heap.pop() {
        let idx = state.index;
        if state.cost > dist[idx] + EPS {
            continue;
        }
        let col = (idx % cols) as i64;
        let row = (idx / cols) as i64;
        for drow in -1i64..=1 {
            for dcol in -1i64..=1 {
                if dcol == 0 && drow == 0 {
                    continue;
                }
                let ncol = col + dcol;
                let nrow = row + drow;
                if ncol < 0 || nrow < 0 || ncol >= cols as i64 || nrow >= rows as i64 {
                    continue;
                }
                let nidx = nrow as usize * cols + ncol as usize;
                if !walkable[nidx] {
                    continue;
                }
                let step = ((dcol as f64 * step_x) * (dcol as f64 * step_x)
                    + (drow as f64 * step_y) * (drow as f64 * step_y))
                    .sqrt();
                let next = state.cost + step;
                if next < dist[nidx] - EPS {
                    dist[nidx] = next;
                    heap.push(DijkstraState {
                        cost: next,
                        index: nidx,
                    });
                }
            }
        }
    }

    let max_allowed_m = if sprinklered { 60.0 } else { 30.0 };
    let mut travel_distances_m = Vec::with_capacity(cols * rows);
    let mut max_travel_m = 0.0f64;
    let mut sum = 0.0f64;
    let mut reachable = 0usize;
    for idx in 0..cols * rows {
        if walkable[idx] && dist[idx].is_finite() {
            travel_distances_m.push(dist[idx]);
            max_travel_m = max_travel_m.max(dist[idx]);
            sum += dist[idx];
            reachable += 1;
        } else {
            travel_distances_m.push(0.0);
        }
    }
    let mean_travel_m = if reachable > 0 {
        sum / reachable as f64
    } else {
        0.0
    };
    let reachable_ratio = if walkable_count > 0 {
        reachable as f64 / walkable_count as f64
    } else {
        0.0
    };
    let ibc_compliant = reachable_ratio > 0.5 && max_travel_m <= max_allowed_m;

    // Heatmap: blue near exits -> green mid -> red at the IBC limit.
    let denom = max_allowed_m.max(max_travel_m).max(1.0);
    let mut heatmap_mesh =
        TriMesh::new("Egress_Travel_Heatmap").with_layer("BuildingCode::Egress");
    for row in 0..rows {
        let y0 = row as f64 * step_y;
        let y1 = y0 + step_y;
        for col in 0..cols {
            let idx = row * cols + col;
            if !walkable[idx] {
                continue;
            }
            let x0 = col as f64 * step_x;
            let x1 = x0 + step_x;
            let value = if dist[idx].is_finite() {
                dist[idx]
            } else {
                denom
            };
            let color = colormap_space_syntax(value / denom);
            heatmap_mesh.add_colored_quad(
                Vec3::new(x0, y0, 0.08),
                Vec3::new(x1, y0, 0.08),
                Vec3::new(x1, y1, 0.08),
                Vec3::new(x0, y1, 0.08),
                color,
            );
        }
    }
    if !heatmap_mesh.positions.is_empty() {
        heatmap_mesh.compute_flat_normals();
    }
    let heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "IBC Fire Egress Distance".into(),
        unit: "m".into(),
        min_value: 0.0,
        max_value: max_travel_m,
        palette: "depthmapx".into(),
    });

    EgressReport {
        cols,
        rows,
        travel_distances_m,
        max_travel_m,
        mean_travel_m,
        max_allowed_m,
        ibc_compliant,
        reachable_ratio,
        heatmap_mesh,
    }
}

// ---------------------------------------------------------------------
// 2. Perimeter daylight depth
// ---------------------------------------------------------------------

/// Result of [`compute_daylight_depth`]: per-cell distance to the
/// nearest glazed facade (plus obstacle-shadow penalty), the daylit
/// threshold and ratio, and a viridis heatmap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaylightDepthReport {
    pub cols: usize,
    pub rows: usize,
    pub depths_m: Vec<f64>,
    pub mean_depth_m: f64,
    pub daylit_threshold_m: f64,
    pub daylit_ratio: f64,
    pub heatmap_mesh: TriMesh,
}

/// Perimeter daylight depth over a `width` x `depth` plate. Each cell
/// takes the Euclidean distance to its nearest facade,
/// `min(cx, width-cx, cy, depth-cy)`, plus a shadow penalty when a
/// blocking obstacle (same rasterisation rules as egress) sits on
/// the straight segment to that facade. The daylit threshold is
/// `2.5 * floor_height` (floor height clamped to 2.4..=8.0 m,
/// EN 17037 / LEED v4.1); `daylit_ratio` is the fraction of walkable
/// cells within the threshold.
pub fn compute_daylight_depth(
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    floor_height: f64,
    obstacles: &[TriMesh],
) -> DaylightDepthReport {
    let (width, depth, cols, rows) = sanitize_grid(width, depth, cols, rows);
    let step_x = width / cols as f64;
    let step_y = depth / rows as f64;
    let daylit_threshold_m = 2.5 * finite_or(floor_height, 4.0).clamp(2.4, 8.0);
    let aabbs = blocking_aabbs(obstacles, width, depth);
    let walkable = walkable_grid(width, depth, cols, rows, &aabbs);

    let mut depths_m = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        let cy = (row as f64 + 0.5) * step_y;
        for col in 0..cols {
            let cx = (col as f64 + 0.5) * step_x;
            let d_edge = cx.min(width - cx).min(cy).min(depth - cy).max(0.0);
            let idx = row * cols + col;
            let inside = aabbs
                .iter()
                .any(|&(min, max)| cx >= min.x && cx <= max.x && cy >= min.y && cy <= max.y);
            let mut penalty = 0.0f64;
            if walkable[idx] && !inside {
                // Nearest facade target and the axis-aligned segment to it.
                let candidates = [
                    (cy, 0usize),        // south target (cx, 0)
                    (depth - cy, 1usize), // north target (cx, depth)
                    (cx, 2usize),        // west target (0, cy)
                    (width - cx, 3usize), // east target (width, cy)
                ];
                let nearest = candidates
                    .iter()
                    .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal))
                    .map(|c| c.1)
                    .unwrap_or(0);
                for &(min, max) in &aabbs {
                    let overlap = match nearest {
                        0 => {
                            if cx < min.x || cx > max.x {
                                0.0
                            } else {
                                seg_overlap(0.0, cy, min.y, max.y)
                            }
                        }
                        1 => {
                            if cx < min.x || cx > max.x {
                                0.0
                            } else {
                                seg_overlap(cy, depth, min.y, max.y)
                            }
                        }
                        2 => {
                            if cy < min.y || cy > max.y {
                                0.0
                            } else {
                                seg_overlap(0.0, cx, min.x, max.x)
                            }
                        }
                        _ => {
                            if cy < min.y || cy > max.y {
                                0.0
                            } else {
                                seg_overlap(cx, width, min.x, max.x)
                            }
                        }
                    };
                    if overlap > EPS {
                        penalty = penalty.max(overlap * 0.5 + 1.0);
                    }
                }
            }
            depths_m.push(d_edge + penalty);
        }
    }

    let mut walkable_count = 0usize;
    let mut daylit = 0usize;
    let mut sum = 0.0f64;
    let mut max_depth = 0.0f64;
    for idx in 0..cols * rows {
        if walkable[idx] {
            walkable_count += 1;
            sum += depths_m[idx];
            max_depth = max_depth.max(depths_m[idx]);
            if depths_m[idx] <= daylit_threshold_m {
                daylit += 1;
            }
        }
    }
    if walkable_count == 0 {
        max_depth = depths_m.iter().copied().fold(0.0f64, f64::max);
    }
    let mean_depth_m = if walkable_count > 0 {
        sum / walkable_count as f64
    } else {
        0.0
    };
    let daylit_ratio = if walkable_count > 0 {
        daylit as f64 / walkable_count as f64
    } else {
        0.0
    };

    let mut heatmap_mesh =
        TriMesh::new("Daylight_Zone_Heatmap").with_layer("BuildingCode::Daylight");
    for row in 0..rows {
        let y0 = row as f64 * step_y;
        let y1 = y0 + step_y;
        for col in 0..cols {
            let idx = row * cols + col;
            if !walkable[idx] {
                continue;
            }
            let x0 = col as f64 * step_x;
            let x1 = x0 + step_x;
            let t = 1.0 - (depths_m[idx] / (daylit_threshold_m * 1.5)).clamp(0.0, 1.0);
            let color = colormap_viridis(t);
            heatmap_mesh.add_colored_quad(
                Vec3::new(x0, y0, 0.08),
                Vec3::new(x1, y0, 0.08),
                Vec3::new(x1, y1, 0.08),
                Vec3::new(x0, y1, 0.08),
                color,
            );
        }
    }
    if !heatmap_mesh.positions.is_empty() {
        heatmap_mesh.compute_flat_normals();
    }
    let heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Perimeter Daylight Depth".into(),
        unit: "m".into(),
        min_value: 0.0,
        max_value: max_depth,
        palette: "viridis".into(),
    });

    DaylightDepthReport {
        cols,
        rows,
        depths_m,
        mean_depth_m,
        daylit_threshold_m,
        daylit_ratio,
        heatmap_mesh,
    }
}

fn seg_overlap(a0: f64, a1: f64, b0: f64, b1: f64) -> f64 {
    let lo = a0.max(b0);
    let hi = a1.min(b1);
    (hi - lo).max(0.0)
}

// ---------------------------------------------------------------------
// 3. High-rise core & leasing floorplan
// ---------------------------------------------------------------------

/// Result of [`generate_core_floorplan`]: one typical floorplate
/// (slab, core shear walls, elevator shafts, dual stair blocks,
/// perimeter columns + glazing, lease demising walls), the loop
/// corridor curves, and the egress / daylight certification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoreFloorplanResult {
    pub width: f64,
    pub depth: f64,
    pub floors: usize,
    pub gross_area_m2: f64,
    pub core_area_m2: f64,
    pub leasable_area_m2: f64,
    pub core_efficiency: f64,
    pub elevator_count: usize,
    pub stair_separation_m: f64,
    pub max_egress_m: f64,
    pub ibc_compliant: bool,
    pub daylit_ratio: f64,
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub corridor_curves: Vec<Curve>,
}

/// Distributes `total` bays over sides proportionally to `weights`
/// (largest-remainder method; the counts always sum to `total`).
fn distribute_bays(total: usize, weights: &[f64]) -> Vec<usize> {
    let sum: f64 = weights.iter().sum();
    if total == 0 || sum <= 0.0 || weights.is_empty() {
        return vec![0; weights.len()];
    }
    let desired: Vec<f64> = weights.iter().map(|w| total as f64 * w / sum).collect();
    let mut counts: Vec<usize> = desired.iter().map(|d| d.floor() as usize).collect();
    let mut placed: usize = counts.iter().sum();
    while placed < total {
        let mut best: Option<usize> = None;
        let mut best_deficit = f64::NEG_INFINITY;
        for (i, d) in desired.iter().enumerate() {
            let deficit = d - counts[i] as f64;
            if deficit > best_deficit + 1e-12 {
                best_deficit = deficit;
                best = Some(i);
            }
        }
        match best {
            Some(i) => {
                counts[i] += 1;
                placed += 1;
            }
            None => break,
        }
    }
    counts
}

/// Automated high-rise core & leasing floorplan on a `width` x
/// `depth` plate (south-west corner at the origin). The structural
/// core ratio grows with height
/// (`0.14 + 0.0022 * floors`, clamped to 0.28) and the elevator bank
/// is one shaft per five floors (2..=16). Dual egress stairs sit at
/// diagonally opposite ends of the core, separated by at least a
/// third of the plate diagonal (IBC 1007.1.1) whenever the plate
/// allows it. The result is certified by running the egress
/// Dijkstra (dual stair exits, core-wall obstacles) and the daylight
/// depth check on the same grid.
pub fn generate_core_floorplan(
    width: f64,
    depth: f64,
    floors: usize,
    floor_height: f64,
    lease_bays: usize,
) -> CoreFloorplanResult {
    let width = finite_or(width, 48.0).clamp(24.0, 90.0);
    let depth = finite_or(depth, 36.0).clamp(20.0, 70.0);
    let floors = floors.clamp(4, 80);
    let floor_height = finite_or(floor_height, 4.0).clamp(3.0, 6.0);
    let lease_bays = lease_bays.clamp(4, 16);

    let gross_area_m2 = width * depth;
    let core_ratio = (0.14 + 0.0022 * floors as f64).clamp(0.14, 0.28);
    let core_area_m2 = gross_area_m2 * core_ratio;
    let leasable_area_m2 = gross_area_m2 - core_area_m2;
    let core_efficiency = if gross_area_m2 > EPS {
        leasable_area_m2 / gross_area_m2
    } else {
        0.0
    };
    let elevator_count = ((floors as f64 / 5.0).ceil() as usize).clamp(2, 16);

    // Central core rectangle (area = core_ratio * gross).
    let core_w = width * core_ratio.sqrt();
    let core_d = depth * core_ratio.sqrt();
    let core_x0 = (width - core_w) * 0.5;
    let core_y0 = (depth - core_d) * 0.5;
    let core_x1 = core_x0 + core_w;
    let core_y1 = core_y0 + core_d;
    let core_cy = depth * 0.5;

    // Dual egress stair blocks at diagonally opposite core ends.
    let stair_w = 4.2f64;
    let stair_d = 3.0f64;
    let clamp_cx = |x: f64| x.clamp(stair_w * 0.5 + 0.6, width - stair_w * 0.5 - 0.6);
    let clamp_cy = |y: f64| y.clamp(stair_d * 0.5 + 0.6, depth - stair_d * 0.5 - 0.6);
    let mut stair_a = (
        clamp_cx(core_x0 - stair_w * 0.5 - 0.8),
        clamp_cy(core_y0 - stair_d * 0.5 - 0.8),
    );
    let mut stair_b = (
        clamp_cx(core_x1 + stair_w * 0.5 + 0.8),
        clamp_cy(core_y1 + stair_d * 0.5 + 0.8),
    );
    let diagonal = width.hypot(depth);
    let sep_of = |a: (f64, f64), b: (f64, f64)| ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
    if sep_of(stair_a, stair_b) < 0.34 * diagonal {
        // Fall back to the extreme opposite corners of the plate.
        stair_a = (clamp_cx(stair_w * 0.5 + 0.6), clamp_cy(stair_d * 0.5 + 0.6));
        stair_b = (
            clamp_cx(width - stair_w * 0.5 - 0.6),
            clamp_cy(depth - stair_d * 0.5 - 0.6),
        );
    }
    let stair_separation_m = sep_of(stair_a, stair_b);

    // ---- 3D floorplate geometry -------------------------------------
    let mut mesh = TriMesh::new("Core_Floorplate").with_layer("BuildingCode::Core");
    mesh.color = [210, 208, 200];
    let h = floor_height;
    // Floor slab.
    add_box(&mut mesh, Vec3::new(0.0, 0.0, -0.35), Vec3::new(width, depth, 0.0));

    // Core concrete shear walls (0.35 m thick, full floor height).
    let wall_t = 0.35;
    let core_walls = [
        (Vec3::new(core_x0, core_y0, 0.0), Vec3::new(core_x1, core_y0 + wall_t, h)),
        (Vec3::new(core_x0, core_y1 - wall_t, 0.0), Vec3::new(core_x1, core_y1, h)),
        (Vec3::new(core_x0, core_y0, 0.0), Vec3::new(core_x0 + wall_t, core_y1, h)),
        (Vec3::new(core_x1 - wall_t, core_y0, 0.0), Vec3::new(core_x1, core_y1, h)),
    ];
    for &(min, max) in &core_walls {
        add_box(&mut mesh, min, max);
    }

    // Elevator bank shafts inside the core.
    let shaft = 2.4f64;
    let mut shaft_boxes: Vec<(Vec3, Vec3)> = Vec::new();
    for i in 0..elevator_count {
        let t = if elevator_count == 1 {
            0.5
        } else {
            i as f64 / (elevator_count - 1) as f64
        };
        let sx = core_x0 + wall_t + 0.5 + t * (core_w - 2.0 * wall_t - 1.0 - shaft).max(0.0);
        let sy = core_cy - shaft * 0.5;
        let min = Vec3::new(sx, sy, 0.0);
        let max = Vec3::new(sx + shaft, sy + shaft, h);
        shaft_boxes.push((min, max));
        add_box(&mut mesh, min, max);
    }

    // Dual egress stair blocks.
    let stair_boxes = [
        (
            Vec3::new(stair_a.0 - stair_w * 0.5, stair_a.1 - stair_d * 0.5, 0.0),
            Vec3::new(stair_a.0 + stair_w * 0.5, stair_a.1 + stair_d * 0.5, h),
        ),
        (
            Vec3::new(stair_b.0 - stair_w * 0.5, stair_b.1 - stair_d * 0.5, 0.0),
            Vec3::new(stair_b.0 + stair_w * 0.5, stair_b.1 + stair_d * 0.5, h),
        ),
    ];
    for &(min, max) in &stair_boxes {
        add_box(&mut mesh, min, max);
    }

    // Perimeter structural columns on an ~8.1 m rhythm.
    let col = 0.55f64;
    let mut xs = Vec::new();
    let mut x = col * 0.5 + 0.3;
    while x < width - col * 0.5 {
        xs.push(x);
        x += 8.1;
    }
    if xs.is_empty() {
        xs.push(width * 0.5);
    }
    let mut ys = Vec::new();
    let mut y = col * 0.5 + 0.3;
    while y < depth - col * 0.5 {
        ys.push(y);
        y += 8.1;
    }
    if ys.is_empty() {
        ys.push(depth * 0.5);
    }
    for &cx in &xs {
        add_box(&mut mesh, Vec3::new(cx - col * 0.5, 0.05, 0.0), Vec3::new(cx + col * 0.5, 0.05 + col, h));
        add_box(
            &mut mesh,
            Vec3::new(cx - col * 0.5, depth - 0.05 - col, 0.0),
            Vec3::new(cx + col * 0.5, depth - 0.05, h),
        );
    }
    for &cy in &ys {
        add_box(&mut mesh, Vec3::new(0.05, cy - col * 0.5, 0.0), Vec3::new(0.05 + col, cy + col * 0.5, h));
        add_box(
            &mut mesh,
            Vec3::new(width - 0.05 - col, cy - col * 0.5, 0.0),
            Vec3::new(width - 0.05, cy + col * 0.5, h),
        );
    }

    // Low-sill glazing frame: sill wall (0..0.9 m) plus header band.
    let sill_h = 0.9f64;
    let header_z = (h - 0.55).max(sill_h);
    let frame_t = 0.18f64;
    for &(min, max) in &[
        (Vec3::new(0.0, 0.0, 0.0), Vec3::new(width, frame_t, sill_h)),
        (Vec3::new(0.0, depth - frame_t, 0.0), Vec3::new(width, depth, sill_h)),
        (Vec3::new(0.0, 0.0, 0.0), Vec3::new(frame_t, depth, sill_h)),
        (Vec3::new(width - frame_t, 0.0, 0.0), Vec3::new(width, depth, sill_h)),
        (Vec3::new(0.0, 0.0, header_z), Vec3::new(width, frame_t, h)),
        (Vec3::new(0.0, depth - frame_t, header_z), Vec3::new(width, depth, h)),
        (Vec3::new(0.0, 0.0, header_z), Vec3::new(frame_t, depth, h)),
        (Vec3::new(width - frame_t, 0.0, header_z), Vec3::new(width, depth, h)),
    ] {
        add_box(&mut mesh, min, max);
    }

    // Loop corridor around the core (2.6 m offset) + shopfront walls.
    let corr = 2.6f64;
    let co_x0 = (core_x0 - corr).max(0.4);
    let co_y0 = (core_y0 - corr).max(0.4);
    let co_x1 = (core_x1 + corr).min(width - 0.4);
    let co_y1 = (core_y1 + corr).min(depth - 0.4);
    let front_t = 0.12f64;
    let front_h = h * 0.92;
    for &(min, max) in &[
        (Vec3::new(co_x0, co_y0 - front_t * 0.5, 0.0), Vec3::new(co_x1, co_y0 + front_t * 0.5, front_h)),
        (Vec3::new(co_x0, co_y1 - front_t * 0.5, 0.0), Vec3::new(co_x1, co_y1 + front_t * 0.5, front_h)),
        (Vec3::new(co_x0 - front_t * 0.5, co_y0, 0.0), Vec3::new(co_x0 + front_t * 0.5, co_y1, front_h)),
        (Vec3::new(co_x1 - front_t * 0.5, co_y0, 0.0), Vec3::new(co_x1 + front_t * 0.5, co_y1, front_h)),
    ] {
        add_box(&mut mesh, min, max);
    }

    // Radial tenant demising walls from the facade to the corridor
    // frontage, distributing `lease_bays` around the perimeter.
    let counts = distribute_bays(lease_bays, &[width, width, depth, depth]);
    let dem_t = 0.18f64;
    let dem_h = h * 0.92;
    // South (0) & north (1) sides: walls run in Y.
    for (side, count) in counts.iter().enumerate().take(2) {
        for i in 1..*count {
            let wx = width * i as f64 / *count as f64;
            let (min, max) = if side == 0 {
                (Vec3::new(wx - dem_t * 0.5, 0.0, 0.0), Vec3::new(wx + dem_t * 0.5, co_y0, dem_h))
            } else {
                (Vec3::new(wx - dem_t * 0.5, co_y1, 0.0), Vec3::new(wx + dem_t * 0.5, depth, dem_h))
            };
            add_box(&mut mesh, min, max);
        }
    }
    // West (2) & east (3) sides: walls run in X.
    for (side, count) in counts.iter().enumerate().skip(2) {
        for i in 1..*count {
            let wy = depth * i as f64 / *count as f64;
            let (min, max) = if side == 2 {
                (Vec3::new(0.0, wy - dem_t * 0.5, 0.0), Vec3::new(co_x0, wy + dem_t * 0.5, dem_h))
            } else {
                (Vec3::new(co_x1, wy - dem_t * 0.5, 0.0), Vec3::new(width, wy + dem_t * 0.5, dem_h))
            };
            add_box(&mut mesh, min, max);
        }
    }
    mesh.compute_flat_normals();

    // Continuous loop corridor curve around the core.
    let corridor_curves = vec![polyline(
        vec![
            Vec3::new(co_x0, co_y0, 1.0),
            Vec3::new(co_x1, co_y0, 1.0),
            Vec3::new(co_x1, co_y1, 1.0),
            Vec3::new(co_x0, co_y1, 1.0),
        ],
        true,
    )];

    // Certification: egress from the dual stairs against the core
    // wall / stair / shaft obstacles, and the daylight depth check.
    let mut obstacles: Vec<TriMesh> = Vec::new();
    for (i, &(min, max)) in core_walls.iter().enumerate() {
        obstacles.push(box_mesh(&format!("CoreWall_{i}"), min, max));
    }
    for (i, &(min, max)) in stair_boxes.iter().enumerate() {
        obstacles.push(box_mesh(&format!("StairCore_{i}"), min, max));
    }
    for (i, &(min, max)) in shaft_boxes.iter().enumerate() {
        obstacles.push(box_mesh(&format!("ElevatorShaft_{i}"), min, max));
    }
    let exits = [
        Vec3::new(stair_a.0, stair_a.1, 0.0),
        Vec3::new(stair_b.0, stair_b.1, 0.0),
    ];
    let egress = compute_egress_dijkstra(width, depth, 32, 24, &exits, &obstacles, true);
    let daylight = compute_daylight_depth(width, depth, 32, 24, floor_height, &obstacles);

    CoreFloorplanResult {
        width,
        depth,
        floors,
        gross_area_m2,
        core_area_m2,
        leasable_area_m2,
        core_efficiency,
        elevator_count,
        stair_separation_m,
        max_egress_m: egress.max_travel_m,
        ibc_compliant: egress.ibc_compliant,
        daylit_ratio: daylight.daylit_ratio,
        mesh,
        heatmap_mesh: egress.heatmap_mesh,
        corridor_curves,
    }
}

// ---------------------------------------------------------------------
// 4. Underground parking layout
// ---------------------------------------------------------------------

/// Result of [`generate_parking_layout`]: double-loaded 90-degree
/// stalls (ADA bays included in `stall_count`), the 8.1 m column
/// grid count, geometry and drive-aisle curves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParkingLayoutResult {
    pub width: f64,
    pub depth: f64,
    pub stall_count: usize,
    pub ada_stall_count: usize,
    pub column_count: usize,
    pub area_per_stall_m2: f64,
    pub mesh: TriMesh,
    pub aisle_curves: Vec<Curve>,
}

#[derive(Debug, Clone, Copy)]
struct StallPos {
    x0: f64,
    y0: f64,
    w: f64,
    d: f64,
    ada: bool,
}

/// Automated underground parking layout: double-loaded 90-degree
/// modules (`2 * stall_d + aisle_w` deep) between left/right
/// cross-circulation aisles, ADA bays (3.6 m wide, at least
/// `max(2, ceil(4% of stalls))`) at the entry (west) end of the
/// first module, an 8.1 m column grid snapped to stall dividers,
/// stall stripes / tire stops and an entry ramp pad.
pub fn generate_parking_layout(
    width: f64,
    depth: f64,
    stall_w: f64,
    stall_d: f64,
    aisle_w: f64,
) -> ParkingLayoutResult {
    let width = finite_or(width, 72.0).clamp(24.0, 160.0);
    let depth = finite_or(depth, 54.0).clamp(20.0, 140.0);
    let stall_w = finite_or(stall_w, 2.5).clamp(2.3, 3.2);
    let stall_d = finite_or(stall_d, 5.2).clamp(4.8, 6.0);
    let aisle_w = finite_or(aisle_w, 6.0).clamp(5.5, 7.5);
    let ada_w = 3.6f64;

    let module_depth = 2.0 * stall_d + aisle_w;
    let modules = ((depth / module_depth).floor() as usize).max(1);
    let used_depth = modules as f64 * module_depth;
    let y_start = ((depth - used_depth) * 0.5).max(0.0);
    let x_start = aisle_w;
    let x_end = (width - aisle_w).max(x_start + stall_w);

    let build_stalls = |ada_target: usize| -> Vec<StallPos> {
        let mut stalls: Vec<StallPos> = Vec::new();
        let mut ada_placed = 0usize;
        for m in 0..modules {
            let base_y = y_start + m as f64 * module_depth;
            // South row heads north; north row heads south. Both rows
            // store their near (aisle-side) y0.
            let row_ys = [base_y, base_y + stall_d + aisle_w];
            for (r, &ry) in row_ys.iter().enumerate() {
                let mut cursor = x_start;
                loop {
                    let want_ada = m == 0 && r == 0 && ada_placed < ada_target;
                    let w = if want_ada { ada_w } else { stall_w };
                    if cursor + w > x_end + 1e-9 {
                        if want_ada && cursor + stall_w <= x_end + 1e-9 {
                            // No room for a wide ADA bay: place a
                            // standard stall instead and keep looking.
                            stalls.push(StallPos {
                                x0: cursor,
                                y0: ry,
                                w: stall_w,
                                d: stall_d,
                                ada: false,
                            });
                            cursor += stall_w;
                            continue;
                        }
                        break;
                    }
                    stalls.push(StallPos {
                        x0: cursor,
                        y0: ry,
                        w,
                        d: stall_d,
                        ada: want_ada,
                    });
                    if want_ada {
                        ada_placed += 1;
                    }
                    cursor += w;
                }
            }
        }
        stalls
    };

    // ADA count: at least max(2, ceil(4% of stalls)); iterate the
    // layout a few times so the wider ADA bays are reflected in the
    // total stall count the quota is derived from.
    let mut ada_guess = 2usize;
    let mut stalls = build_stalls(ada_guess);
    for _ in 0..4 {
        let desired = ((stalls.len() as f64 * 0.04).ceil() as usize).max(2);
        let desired = desired.min(stalls.len().max(1));
        if desired == ada_guess {
            break;
        }
        ada_guess = desired;
        stalls = build_stalls(ada_guess);
    }
    let stall_count = stalls.len();
    let ada_stall_count = stalls.iter().filter(|s| s.ada).count();

    // 8.1 m column grid snapped to the nearest stall divider in X,
    // running along the stall-head lines of every module in Y.
    let mut col_xs: Vec<f64> = Vec::new();
    let mut tx = x_start + 4.05;
    while tx < x_end {
        let snapped = x_start + ((tx - x_start) / stall_w).round() * stall_w;
        let snapped = snapped.clamp(x_start, x_end);
        if col_xs.last().map_or(true, |&last| (snapped - last).abs() > 1e-6) {
            col_xs.push(snapped);
        }
        tx += 8.1;
    }
    if col_xs.is_empty() {
        col_xs.push(width * 0.5);
    }
    let mut col_ys: Vec<f64> = Vec::new();
    for m in 0..modules {
        let base_y = y_start + m as f64 * module_depth;
        for ly in [base_y + stall_d, base_y + stall_d + aisle_w, base_y + module_depth] {
            let ly = ly.clamp(0.3, depth - 0.3);
            if col_ys.iter().all(|&v| (v - ly).abs() > 1e-6) {
                col_ys.push(ly);
            }
        }
    }
    col_ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let column_count = col_xs.len() * col_ys.len();

    // ---- Geometry ----------------------------------------------------
    let mut mesh = TriMesh::new("Parking_Level").with_layer("BuildingCode::Parking");
    mesh.color = [196, 196, 196];
    add_box(&mut mesh, Vec3::new(0.0, 0.0, -0.3), Vec3::new(width, depth, 0.0));

    for stall in &stalls {
        let head_y = stall.y0 + stall_d;
        let wstop = (stall.w * 0.7).min(1.8);
        let scx = stall.x0 + stall.w * 0.5;
        // Tire stop at the head of the stall.
        add_box(
            &mut mesh,
            Vec3::new(scx - wstop * 0.5, head_y - 0.18, 0.0),
            Vec3::new(scx + wstop * 0.5, head_y, 0.16),
        );
        // Painted divider stripe along the west edge of the stall.
        add_box(
            &mut mesh,
            Vec3::new(stall.x0, stall.y0, 0.0),
            Vec3::new(stall.x0 + 0.08, stall.y0 + stall.d, 0.04),
        );
        if stall.ada {
            // ADA sign post at the stall corner.
            add_box(
                &mut mesh,
                Vec3::new(stall.x0 + 0.12, stall.y0 + 0.12, 0.0),
                Vec3::new(stall.x0 + 0.2, stall.y0 + 0.2, 1.2),
            );
        }
    }

    // Structural columns: 0.55 x 0.55 x 3.2 m.
    for &cx in &col_xs {
        for &cy in &col_ys {
            add_box(
                &mut mesh,
                Vec3::new(cx - 0.275, cy - 0.275, 0.0),
                Vec3::new(cx + 0.275, cy + 0.275, 3.2),
            );
        }
    }

    // Entry ramp pad in the south-west cross-circulation corner.
    add_box(
        &mut mesh,
        Vec3::new(0.7, 0.7, 0.0),
        Vec3::new((aisle_w - 0.7).max(0.9), (stall_d - 0.2).max(1.0), 0.2),
    );
    mesh.compute_flat_normals();

    // ---- Drive aisles -------------------------------------------------
    let mut aisle_curves: Vec<Curve> = Vec::new();
    for m in 0..modules {
        let base_y = y_start + m as f64 * module_depth;
        let ay = base_y + stall_d + aisle_w * 0.5;
        aisle_curves.push(Curve::line(
            Vec3::new(aisle_w * 0.5, ay, 0.6),
            Vec3::new(width - aisle_w * 0.5, ay, 0.6),
        ));
    }
    aisle_curves.push(Curve::line(
        Vec3::new(aisle_w * 0.5, aisle_w * 0.5, 0.6),
        Vec3::new(aisle_w * 0.5, depth - aisle_w * 0.5, 0.6),
    ));
    aisle_curves.push(Curve::line(
        Vec3::new(width - aisle_w * 0.5, aisle_w * 0.5, 0.6),
        Vec3::new(width - aisle_w * 0.5, depth - aisle_w * 0.5, 0.6),
    ));
    let inset = aisle_w * 0.5;
    aisle_curves.push(polyline(
        vec![
            Vec3::new(inset, inset, 0.6),
            Vec3::new(width - inset, inset, 0.6),
            Vec3::new(width - inset, depth - inset, 0.6),
            Vec3::new(inset, depth - inset, 0.6),
        ],
        true,
    ));

    let area_per_stall_m2 = (width * depth) / stall_count.max(1) as f64;

    ParkingLayoutResult {
        width,
        depth,
        stall_count,
        ada_stall_count,
        column_count,
        area_per_stall_m2,
        mesh,
        aisle_curves,
    }
}

// ---------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn wall_box(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> TriMesh {
        box_mesh("test", Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1))
    }

    #[test]
    fn egress_defaults_exit_and_reachable() {
        let report = compute_egress_dijkstra(48.0, 36.0, 16, 12, &[], &[], true);
        assert_eq!(report.cols, 16);
        assert_eq!(report.rows, 12);
        assert_eq!(report.travel_distances_m.len(), 192);
        assert!((report.reachable_ratio - 1.0).abs() < 1e-9);
        assert!(report.max_travel_m > 0.0);
        assert!(report.mean_travel_m > 0.0 && report.mean_travel_m < report.max_travel_m);
        assert_eq!(report.heatmap_mesh.triangle_count(), 16 * 12 * 2);
        let meta = report.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "IBC Fire Egress Distance");
        assert_eq!(meta.unit, "m");
        assert_eq!(meta.palette, "depthmapx");
        assert_eq!(report.heatmap_mesh.layer, "BuildingCode::Egress");
    }

    #[test]
    fn egress_corner_exit_distance_grows_across_plate() {
        let exits = [Vec3::new(0.0, 0.0, 0.0)];
        let report = compute_egress_dijkstra(48.0, 36.0, 16, 12, &exits, &[], true);
        let near = report.travel_distances_m[0];
        let far = report.travel_distances_m[16 * 12 - 1];
        assert_eq!(near, 0.0);
        assert!(far > near, "far {far} near {near}");
        assert!(far > 40.0, "far corner distance {far}");
        // Every cell reachable from a corner exit on an open plate.
        assert!((report.reachable_ratio - 1.0).abs() < 1e-9);
    }

    #[test]
    fn egress_sprinklered_vs_unsprinklered_limit() {
        let exits = [Vec3::new(0.0, 0.0, 0.0)];
        let sprinklered = compute_egress_dijkstra(44.0, 32.0, 16, 12, &exits, &[], true);
        let plain = compute_egress_dijkstra(44.0, 32.0, 16, 12, &exits, &[], false);
        assert_eq!(sprinklered.max_allowed_m, 60.0);
        assert_eq!(plain.max_allowed_m, 30.0);
        assert!(sprinklered.max_travel_m > 30.0 && sprinklered.max_travel_m <= 60.0);
        assert!(sprinklered.ibc_compliant);
        assert!(!plain.ibc_compliant);
    }

    #[test]
    fn egress_wall_blocks_and_strands_cells() {
        // Full-depth wall at x=18..20 of a 48 m plate, exit on the left.
        let wall = wall_box(18.0, 0.0, 0.0, 20.0, 36.0, 3.0);
        let exits = [Vec3::new(4.0, 18.0, 0.0)];
        let report = compute_egress_dijkstra(48.0, 36.0, 16, 12, &exits, &[wall], true);
        assert!(report.reachable_ratio < 0.5, "ratio {}", report.reachable_ratio);
        assert!(!report.ibc_compliant);
        // Blocked cell (col 6, centre x=19.5) reports 0.0.
        assert_eq!(report.travel_distances_m[6], 0.0);
        // Strand beyond the wall is unreachable -> distance 0.0 too,
        // and no heatmap quad is drawn for blocked cells.
        assert_eq!(report.travel_distances_m[15], 0.0);
        assert!(report.heatmap_mesh.triangle_count() < 16 * 12 * 2);
    }

    #[test]
    fn egress_thin_and_full_slab_obstacles_ignored() {
        // Thin slab (height 0.3) must not block, even as a patch.
        let thin = wall_box(10.0, 10.0, 0.0, 30.0, 26.0, 0.3);
        let report = compute_egress_dijkstra(48.0, 36.0, 16, 12, &[], &[thin], true);
        assert!((report.reachable_ratio - 1.0).abs() < 1e-9);
        // Full-plate slab 1.2 m tall covers >90% footprint: ignored.
        let slab = wall_box(0.0, 0.0, 0.0, 48.0, 36.0, 1.2);
        let report = compute_egress_dijkstra(48.0, 36.0, 16, 12, &[], &[slab], true);
        assert!((report.reachable_ratio - 1.0).abs() < 1e-9);
        assert_eq!(report.heatmap_mesh.triangle_count(), 16 * 12 * 2);
    }

    #[test]
    fn egress_exit_inside_obstacle_snaps_to_walkable() {
        let block = wall_box(20.0, 14.0, 0.0, 28.0, 22.0, 3.0);
        let exits = [Vec3::new(24.0, 18.0, 0.0)];
        let report = compute_egress_dijkstra(48.0, 36.0, 16, 12, &exits, &[block], true);
        // The snapped exit cell has distance 0 and travel goes around.
        assert!(report.travel_distances_m.iter().any(|d| *d == 0.0));
        assert!(report.max_travel_m > 0.0);
        assert!(report.reachable_ratio > 0.5);
    }

    #[test]
    fn daylight_threshold_and_ratio() {
        let report = compute_daylight_depth(48.0, 36.0, 16, 12, 4.0, &[]);
        assert_eq!(report.cols, 16);
        assert_eq!(report.rows, 12);
        assert_eq!(report.depths_m.len(), 192);
        assert!((report.daylit_threshold_m - 10.0).abs() < 1e-9);
        assert!(report.daylit_ratio > 0.3 && report.daylit_ratio <= 1.0);
        assert!(report.mean_depth_m > 0.0);
        // Corner cell is ~half a cell from the facade; centre is deep.
        let corner = report.depths_m[0];
        let centre = report.depths_m[6 * 16 + 8];
        assert!(corner < centre, "corner {corner} centre {centre}");
        let meta = report.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "Perimeter Daylight Depth");
        assert_eq!(meta.palette, "viridis");
        assert!(report.heatmap_mesh.triangle_count() > 0);
    }

    #[test]
    fn daylight_shallow_plate_more_daylit_than_deep_plate() {
        let shallow = compute_daylight_depth(48.0, 36.0, 24, 18, 4.0, &[]);
        let deep = compute_daylight_depth(90.0, 70.0, 24, 18, 3.0, &[]);
        assert!(shallow.daylit_ratio > deep.daylit_ratio);
        assert_eq!(deep.daylit_threshold_m, 7.5);
    }

    #[test]
    fn daylight_floor_height_clamped() {
        let tall = compute_daylight_depth(48.0, 36.0, 16, 12, 100.0, &[]);
        assert!((tall.daylit_threshold_m - 20.0).abs() < 1e-9);
        let low = compute_daylight_depth(48.0, 36.0, 16, 12, 0.0, &[]);
        assert!((low.daylit_threshold_m - 6.0).abs() < 1e-9);
    }

    #[test]
    fn daylight_core_obstacle_shadow_penalty_finite() {
        // Core offset toward the south facade (still central in plan
        // width): cells just north of it have the south facade as their
        // nearest facade, so the core sits on their facade segment and
        // casts a shadow penalty. A perfectly central core would never
        // do so for any walkable cell (cells beyond it are nearest to
        // the opposite facade), making a strictly-greater check vacuous.
        let core = wall_box(20.0, 6.0, 0.0, 28.0, 14.0, 4.0);
        let plain = compute_daylight_depth(48.0, 36.0, 16, 12, 4.0, &[]);
        let with_core = compute_daylight_depth(48.0, 36.0, 16, 12, 4.0, &[core.clone()]);
        assert!(with_core.depths_m.iter().all(|d| d.is_finite() && *d >= 0.0));
        assert!(with_core.daylit_ratio >= 0.0 && with_core.daylit_ratio <= 1.0);
        // Compare on the SAME walkable cells: placing the core removes
        // the blocked cells from `with_core`'s walkable average, so the
        // overall means are not comparable (a deep central core lowers
        // `mean_depth_m` even though shadowed cells get deeper).
        let plain_walkable = walkable_grid(48.0, 36.0, 16, 12, &[]);
        let core_walkable = walkable_grid(
            48.0,
            36.0,
            16,
            12,
            &blocking_aabbs(&[core], 48.0, 36.0),
        );
        let mut shared = 0usize;
        let mut any_shadowed = false;
        for idx in 0..plain.depths_m.len() {
            if plain_walkable[idx] && core_walkable[idx] {
                shared += 1;
                assert!(
                    with_core.depths_m[idx] >= plain.depths_m[idx] - 1e-9,
                    "idx {idx} with_core {} vs plain {}",
                    with_core.depths_m[idx],
                    plain.depths_m[idx]
                );
                any_shadowed |= with_core.depths_m[idx] > plain.depths_m[idx] + 1e-9;
            }
        }
        assert!(shared > 0, "no shared walkable cells");
        assert!(any_shadowed, "expected at least one shadowed cell behind the core");
    }

    #[test]
    fn core_floorplan_defaults_certified() {
        let plan = generate_core_floorplan(48.0, 36.0, 24, 4.0, 8);
        assert!((plan.gross_area_m2 - 1728.0).abs() < 1e-6);
        let expected_core = 1728.0 * (0.14 + 0.0022 * 24.0);
        assert!((plan.core_area_m2 - expected_core).abs() < 1e-6, "{}", plan.core_area_m2);
        assert!((plan.core_efficiency - plan.leasable_area_m2 / plan.gross_area_m2).abs() < 1e-9);
        assert!(plan.core_efficiency >= 0.72 && plan.core_efficiency <= 0.88);
        assert_eq!(plan.elevator_count, 5);
        let diagonal = 48.0f64.hypot(36.0);
        assert!(plan.stair_separation_m >= 0.33 * diagonal, "sep {}", plan.stair_separation_m);
        assert!(plan.mesh.triangle_count() > 100);
        assert!(!plan.corridor_curves.is_empty());
        assert!(plan.corridor_curves[0].closed);
        assert!(plan.heatmap_mesh.triangle_count() > 0);
        assert!(plan.max_egress_m > 0.0);
        assert!(plan.ibc_compliant, "egress {} m", plan.max_egress_m);
        assert!(plan.daylit_ratio > 0.0 && plan.daylit_ratio <= 1.0);
        assert!(plan.mesh.positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn core_floorplan_clamps_extreme_inputs() {
        let plan = generate_core_floorplan(0.0, -5.0, 0, 0.0, 0);
        assert_eq!(plan.width, 24.0);
        assert_eq!(plan.depth, 20.0);
        assert_eq!(plan.floors, 4);
        assert_eq!(plan.elevator_count, 2);
        assert!(plan.mesh.triangle_count() > 0);
        assert!(plan.stair_separation_m >= 0.33 * 24.0f64.hypot(20.0));
        assert!(plan.core_efficiency >= 0.72 && plan.core_efficiency <= 0.88);
    }

    #[test]
    fn core_floorplan_taller_building_bigger_core_and_lifts() {
        let low = generate_core_floorplan(60.0, 40.0, 4, 4.0, 8);
        let tall = generate_core_floorplan(60.0, 40.0, 80, 4.0, 8);
        assert!(tall.elevator_count > low.elevator_count);
        assert_eq!(tall.elevator_count, 16);
        assert!(tall.core_area_m2 > low.core_area_m2);
        assert!(tall.core_efficiency < low.core_efficiency);
        assert!(tall.stair_separation_m >= 0.33 * 60.0f64.hypot(40.0));
        assert!(low.stair_separation_m >= 0.33 * 60.0f64.hypot(40.0));
    }

    #[test]
    fn parking_layout_defaults() {
        let lot = generate_parking_layout(72.0, 54.0, 2.5, 5.2, 6.0);
        assert!(lot.stall_count > 100, "stalls {}", lot.stall_count);
        assert!(lot.ada_stall_count >= 2);
        assert!(lot.ada_stall_count <= lot.stall_count / 5);
        assert!(lot.column_count > 0);
        let expected_area = 72.0 * 54.0 / lot.stall_count.max(1) as f64;
        assert!((lot.area_per_stall_m2 - expected_area).abs() < 1e-9);
        assert!(lot.area_per_stall_m2 > 15.0 && lot.area_per_stall_m2 < 45.0);
        assert!(lot.mesh.triangle_count() > 1000);
        // 3 modules -> 3 aisle lines + 2 cross aisles + perimeter ring.
        assert_eq!(lot.aisle_curves.len(), 6);
        assert!(lot
            .aisle_curves
            .iter()
            .all(|c| c.points.iter().all(|p| p.x.is_finite() && p.y.is_finite())));
    }

    #[test]
    fn parking_layout_clamps_and_scales() {
        let tiny = generate_parking_layout(1.0, 1.0, 1.0, 1.0, 1.0);
        assert_eq!(tiny.width, 24.0);
        assert_eq!(tiny.depth, 20.0);
        assert!(tiny.stall_count > 0);
        assert!(tiny.ada_stall_count >= 2);
        assert!((tiny.area_per_stall_m2 - 24.0 * 20.0 / tiny.stall_count as f64).abs() < 1e-9);

        let small = generate_parking_layout(48.0, 36.0, 2.5, 5.2, 6.0);
        let big = generate_parking_layout(144.0, 108.0, 2.5, 5.2, 6.0);
        assert!(big.stall_count > small.stall_count);
        assert!(big.column_count > small.column_count);
    }
}
