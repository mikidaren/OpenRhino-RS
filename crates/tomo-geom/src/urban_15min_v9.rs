//! 15-minute city & TOD urban morphology: isochrone walksheds, land-use
//! entropy, TOD district masterplans and transit-corridor blocks.
//!
//! All generators are deterministic (no randomness): identical inputs
//! always produce identical geometry and metrics. Walk times use a
//! street-network Dijkstra over a regular grid with 8-neighbour moves
//! (diagonal weight `sqrt(2)` step length) and a slight speed bonus
//! along the central boulevard (`y = 0`).

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::curve::Curve;
use crate::math::Vec3;
use crate::mesh::{colormap_turbo, colormap_viridis, HeatmapMetadata, TriMesh};

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn clamp(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    finite_or(v, fallback).clamp(lo, hi)
}

/// Adds an axis-aligned box (top + 4 sides, no bottom) to `mesh`.
fn add_box(mesh: &mut TriMesh, cx: f64, cy: f64, hw: f64, hh: f64, z0: f64, z1: f64, rgb: [u8; 3]) {
    let (x0, x1, y0, y1) = (cx - hw, cx + hw, cy - hh, cy + hh);
    // Top.
    mesh.add_colored_quad(
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
        rgb,
    );
    // South (-Y), north (+Y), west (-X), east (+X) faces.
    mesh.add_colored_quad(
        Vec3::new(x1, y0, z0),
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        rgb,
    );
    mesh.add_colored_quad(
        Vec3::new(x0, y1, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
        rgb,
    );
    mesh.add_colored_quad(
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y1, z1),
        Vec3::new(x0, y0, z1),
        rgb,
    );
    mesh.add_colored_quad(
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        rgb,
    );
}

#[derive(Debug, Clone, PartialEq)]
struct HeapItem {
    cost: f64,
    idx: usize,
}

impl Eq for HeapItem {}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse order so BinaryHeap pops the smallest cost first.
        other
            .cost
            .partial_cmp(&self.cost)
            .unwrap_or(Ordering::Equal)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

// ---------------------------------------------------------------------
// 1. Isochrone walkshed
// ---------------------------------------------------------------------

/// Report of a grid-based pedestrian isochrone walkshed analysis.
#[derive(Debug, Clone)]
pub struct IsochroneWalkshedReport {
    /// Walk time (minutes) to the nearest transit stop, row-major
    /// over the `cols x rows` grid (`index = row * cols + col`).
    pub walk_time_min: Vec<f64>,
    pub pct_within_5min: f64,
    pub pct_within_10min: f64,
    pub pct_within_15min: f64,
    pub mean_walk_min: f64,
    pub heatmap_mesh: TriMesh,
    /// Closed octagonal contours per stop at 5 / 10 / 15 minutes.
    pub contours: Vec<Curve>,
}

/// Computes a street-network walkshed around evenly spaced transit
/// stops on the central axis `y = 0` using Dijkstra over a
/// `cols x rows` grid (8-neighbourhood, diagonal weight `sqrt(2)`,
/// boulevard speed bonus along `y = 0`).
pub fn compute_isochrone_walkshed(
    width: f64,
    depth: f64,
    cols: usize,
    rows: usize,
    walk_speed_mps: f64,
    transit_stops: usize,
) -> IsochroneWalkshedReport {
    let width = finite_or(width, 600.0).max(60.0);
    let depth = finite_or(depth, 480.0).max(60.0);
    let cols = cols.clamp(4, 32);
    let rows = rows.clamp(4, 24);
    let walk_speed_mps = clamp(walk_speed_mps, 0.5, 2.5, 1.35);
    let transit_stops = transit_stops.clamp(1, 6);

    let dx = width / (cols - 1) as f64;
    let dy = depth / (rows - 1) as f64;
    let node_x = |c: usize| -width / 2.0 + c as f64 * dx;
    let node_y = |r: usize| -depth / 2.0 + r as f64 * dy;

    // Stops evenly spaced (interior) along the central transit axis.
    let stop_xs: Vec<f64> = (0..transit_stops)
        .map(|i| -width / 2.0 + width * (i + 1) as f64 / (transit_stops + 1) as f64)
        .collect();

    // Row closest to y = 0 carries the boulevard bonus.
    let central_row = (0..rows)
        .min_by(|&a, &b| {
            node_y(a)
                .abs()
                .partial_cmp(&node_y(b).abs())
                .unwrap_or(Ordering::Equal)
        })
        .unwrap_or(0);

    let n = cols * rows;
    let mut dist = vec![f64::INFINITY; n];
    let mut heap = BinaryHeap::new();
    for &sx in &stop_xs {
        let mut best = (usize::MAX, f64::INFINITY);
        for r in 0..rows {
            for c in 0..cols {
                let d = (node_x(c) - sx).abs() + node_y(r).abs();
                if d < best.1 {
                    best = (r * cols + c, d);
                }
            }
        }
        if best.0 != usize::MAX && dist[best.0] > 0.0 {
            dist[best.0] = 0.0;
            heap.push(HeapItem {
                cost: 0.0,
                idx: best.0,
            });
        }
    }

    while let Some(HeapItem { cost, idx }) = heap.pop() {
        if cost > dist[idx] {
            continue;
        }
        let c = idx % cols;
        let r = idx / cols;
        for dr in -1i32..=1 {
            for dc in -1i32..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nc = c as i32 + dc;
                let nr = r as i32 + dr;
                if nc < 0 || nr < 0 || nc >= cols as i32 || nr >= rows as i32 {
                    continue;
                }
                let (nc, nr) = (nc as usize, nr as usize);
                let step = if dr != 0 && dc != 0 {
                    (dx * dx + dy * dy).sqrt()
                } else if dc != 0 {
                    dx
                } else {
                    dy
                };
                // Boulevard bonus: faster travel on / onto y = 0 row.
                let factor = if r == central_row && nr == central_row {
                    0.8
                } else if r == central_row || nr == central_row {
                    0.9
                } else {
                    1.0
                };
                let nd = cost + step * factor;
                let nidx = nr * cols + nc;
                if nd < dist[nidx] {
                    dist[nidx] = nd;
                    heap.push(HeapItem { cost: nd, idx: nidx });
                }
            }
        }
    }

    let walk_time_min: Vec<f64> = dist
        .iter()
        .map(|d| {
            if d.is_finite() {
                d / walk_speed_mps / 60.0
            } else {
                0.0
            }
        })
        .collect();

    let count_within = |limit: f64| {
        walk_time_min.iter().filter(|&&t| t <= limit).count() as f64
    };
    let pct = |limit: f64| {
        if n == 0 {
            0.0
        } else {
            (count_within(limit) / n as f64 * 100.0).clamp(0.0, 100.0)
        }
    };
    let pct_within_5min = pct(5.0);
    let pct_within_10min = pct(10.0);
    let pct_within_15min = pct(15.0);
    let mean_walk_min = if n == 0 {
        0.0
    } else {
        walk_time_min.iter().sum::<f64>() / n as f64
    };
    let max_walk = walk_time_min.iter().copied().fold(0.0_f64, f64::max);

    // Viridis heatmap: one quad per grid cell at z = 0.25.
    let mut heatmap_mesh = TriMesh::new("15-Min City Walkshed Heatmap");
    for r in 0..rows - 1 {
        for c in 0..cols - 1 {
            let avg = (walk_time_min[r * cols + c]
                + walk_time_min[r * cols + c + 1]
                + walk_time_min[(r + 1) * cols + c]
                + walk_time_min[(r + 1) * cols + c + 1])
                / 4.0;
            let t = if max_walk > 0.0 {
                (avg / max_walk).clamp(0.0, 1.0)
            } else {
                0.0
            };
            heatmap_mesh.add_colored_quad(
                Vec3::new(node_x(c), node_y(r), 0.25),
                Vec3::new(node_x(c + 1), node_y(r), 0.25),
                Vec3::new(node_x(c + 1), node_y(r + 1), 0.25),
                Vec3::new(node_x(c), node_y(r + 1), 0.25),
                colormap_viridis(t),
            );
        }
    }
    heatmap_mesh.compute_flat_normals();
    let heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "15-Min City Walkshed".into(),
        unit: "min".into(),
        min_value: 0.0,
        max_value: max_walk.max(15.0),
        palette: "viridis".into(),
    });

    // Octagonal contours per stop at 5 / 10 / 15 min radii.
    let mut contours = Vec::with_capacity(stop_xs.len() * 3);
    for &sx in &stop_xs {
        for mins in [5.0_f64, 10.0, 15.0] {
            let radius = mins * 60.0 * walk_speed_mps;
            let pts: Vec<Vec3> = (0..8)
                .map(|k| {
                    let a = (k as f64) * std::f64::consts::FRAC_PI_4;
                    Vec3::new(sx + radius * a.cos(), radius * a.sin(), 0.3)
                })
                .collect();
            contours.push(Curve::from_polyline(pts, true));
        }
    }

    IsochroneWalkshedReport {
        walk_time_min,
        pct_within_5min,
        pct_within_10min,
        pct_within_15min,
        mean_walk_min,
        heatmap_mesh,
        contours,
    }
}

// ---------------------------------------------------------------------
// 2. Land-use entropy / city15 score
// ---------------------------------------------------------------------

/// Land-use mix and 15-minute-city scoring report.
#[derive(Debug, Clone, PartialEq)]
pub struct LandUseEntropyReport {
    /// Normalised Shannon entropy over 5 land uses, in `[0, 1]`.
    pub shannon_entropy: f64,
    pub jobs_housing_ratio: f64,
    pub net_far: f64,
    pub green_per_capita_m2: f64,
    /// Weighted city15 score in `[0, 100]`.
    pub city15_score: f64,
}

/// Computes normalised Shannon land-use entropy, jobs-housing balance,
/// net FAR, green space per capita and a weighted `city15_score`:
/// entropy 40%, jobs-housing proximity to 1.0 25%, WHO green target
/// (>= 9 m2/capita) 20%, compact FAR 1.5-4.5 15%.
pub fn compute_land_use_entropy(
    residential_gfa: f64,
    commercial_gfa: f64,
    office_gfa: f64,
    civic_gfa: f64,
    park_area_m2: f64,
    site_area_m2: f64,
) -> LandUseEntropyReport {
    let clean = |v: f64| finite_or(v, 0.0).max(0.0);
    let cats = [
        clean(residential_gfa),
        clean(commercial_gfa),
        clean(office_gfa),
        clean(civic_gfa),
        clean(park_area_m2),
    ];
    let total: f64 = cats.iter().sum();
    let shannon_entropy = if total > 0.0 {
        let h: f64 = cats
            .iter()
            .filter(|&&v| v > 0.0)
            .map(|&v| {
                let p = v / total;
                -p * p.ln()
            })
            .sum();
        (h / 5_f64.ln()).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let residents = (cats[0] / 35.0).max(1.0);
    let jobs = cats[1] / 25.0 + cats[2] / 18.0 + cats[3] / 30.0;
    let jobs_housing_ratio = jobs / residents;
    let net_far = (cats[0] + cats[1] + cats[2] + cats[3]) / finite_or(site_area_m2, 100.0).max(100.0);
    let green_per_capita_m2 = cats[4] / residents;

    let jh_score = (1.0 - (jobs_housing_ratio - 1.0).abs()).clamp(0.0, 1.0);
    let green_score = (green_per_capita_m2 / 9.0).clamp(0.0, 1.0);
    let far_score = if (1.5..=4.5).contains(&net_far) {
        1.0
    } else if net_far < 1.5 {
        (net_far / 1.5).clamp(0.0, 1.0)
    } else {
        (1.0 - (net_far - 4.5) / 9.0).clamp(0.0, 1.0)
    };
    let city15_score = (40.0 * shannon_entropy
        + 25.0 * jh_score
        + 20.0 * green_score
        + 15.0 * far_score)
        .clamp(0.0, 100.0);

    LandUseEntropyReport {
        shannon_entropy,
        jobs_housing_ratio,
        net_far,
        green_per_capita_m2,
        city15_score,
    }
}

// ---------------------------------------------------------------------
// 3. TOD district masterplan
// ---------------------------------------------------------------------

/// Result of generating a TOD district masterplan.
#[derive(Debug, Clone)]
pub struct TodDistrictResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub greenways: Vec<Curve>,
    pub achieved_far: f64,
    pub city15_score: f64,
    pub pct_within_10min: f64,
    pub total_gfa_m2: f64,
}

/// Generates a central station canopy plus a `grid_cols x grid_rows`
/// field of mixed-use blocks with a TOD concentric density gradient
/// (tallest near the station, stepping down to the perimeter), carving
/// `park_ratio` pocket-park parcels, and scores the district with the
/// walkshed and land-use entropy engines above.
pub fn generate_tod_district_masterplan(
    site_w: f64,
    site_d: f64,
    target_far: f64,
    grid_cols: usize,
    grid_rows: usize,
    park_ratio: f64,
) -> TodDistrictResult {
    let site_w = finite_or(site_w, 600.0).max(60.0);
    let site_d = finite_or(site_d, 480.0).max(60.0);
    let target_far = clamp(target_far, 0.1, 12.0, 3.0);
    let grid_cols = grid_cols.clamp(4, 32);
    let grid_rows = grid_rows.clamp(4, 24);
    let park_ratio = clamp(park_ratio, 0.0, 0.6, 0.2);

    let site_area = site_w * site_d;
    let cell_w = site_w / grid_cols as f64;
    let cell_d = site_d / grid_rows as f64;
    let cell_area = cell_w * cell_d;

    // First pass: gradient floors, park carving, GFA before scaling.
    struct Block {
        cx: f64,
        cy: f64,
        hw: f64,
        hh: f64,
        floors: f64,
        footprint: f64,
        is_park: bool,
        kind: usize,
    }
    let mut blocks: Vec<Block> = Vec::with_capacity(grid_cols * grid_rows);
    let mut park_area = 0.0;
    for r in 0..grid_rows {
        for c in 0..grid_cols {
            let cx = -site_w / 2.0 + (c as f64 + 0.5) * cell_w;
            let cy = -site_d / 2.0 + (r as f64 + 0.5) * cell_d;
            // Deterministic spread of pocket parks (no RNG).
            let slot = (c * 31 + r * 17 + 3) % 100;
            let is_park = (slot as f64 / 100.0) < park_ratio;
            if is_park {
                park_area += cell_area;
            }
            let d_norm = ((cx / (site_w / 2.0)).powi(2) + (cy / (site_d / 2.0)).powi(2))
                .sqrt()
                .min(std::f64::consts::SQRT_2);
            let t = 1.0 - d_norm / std::f64::consts::SQRT_2;
            let floors = 2.0 + (t * t * 16.0).round();
            let hw = cell_w * 0.4;
            let hh = cell_d * 0.4;
            blocks.push(Block {
                cx,
                cy,
                hw,
                hh,
                floors,
                footprint: 2.0 * hw * (2.0 * hh),
                is_park,
                kind: (c + r * grid_cols) % 10,
            });
        }
    }

    let base_gfa: f64 = blocks
        .iter()
        .filter(|b| !b.is_park)
        .map(|b| b.footprint * b.floors)
        .sum();
    let base_far = if site_area > 0.0 {
        base_gfa / site_area
    } else {
        0.0
    };
    let scale = if base_far > 0.0 {
        (target_far / base_far).clamp(0.25, 4.0)
    } else {
        1.0
    };

    // Second pass: scaled buildings, station canopy, park slabs.
    let mut mesh = TriMesh::new("TOD District").with_color([120, 130, 145]);
    let mut total_gfa_m2 = 0.0;
    let mut by_kind = [0.0_f64; 5]; // res, com, off, civ, park(slot)
    for b in &blocks {
        if b.is_park {
            mesh.add_colored_quad(
                Vec3::new(b.cx - b.hw, b.cy - b.hh, 0.15),
                Vec3::new(b.cx + b.hw, b.cy - b.hh, 0.15),
                Vec3::new(b.cx + b.hw, b.cy + b.hh, 0.15),
                Vec3::new(b.cx - b.hw, b.cy + b.hh, 0.15),
                colormap_viridis(0.75),
            );
            continue;
        }
        let floors = (b.floors * scale).round().max(1.0);
        let gfa = b.footprint * floors;
        total_gfa_m2 += gfa;
        let cat = match b.kind {
            0..=4 => 0,
            5 | 6 => 1,
            7 | 8 => 2,
            _ => 3,
        };
        by_kind[cat] += gfa;
        let height = floors * 3.5;
        let tnorm = (floors / 72.0).clamp(0.0, 1.0);
        add_box(
            &mut mesh,
            b.cx,
            b.cy,
            b.hw,
            b.hh,
            0.0,
            height,
            colormap_viridis(tnorm),
        );
    }
    // Central transit station canopy at (0, 0).
    add_box(&mut mesh, 0.0, 0.0, 22.0, 9.0, 0.0, 8.0, [235, 180, 60]);
    mesh.compute_flat_normals();

    let achieved_far = if site_area > 0.0 {
        total_gfa_m2 / site_area
    } else {
        0.0
    };

    let walkshed = compute_isochrone_walkshed(site_w, site_d, grid_cols, grid_rows, 1.35, 2);
    let entropy = compute_land_use_entropy(
        by_kind[0],
        by_kind[1],
        by_kind[2],
        by_kind[3],
        park_area,
        site_area,
    );

    // Pedestrian greenways: E-W boulevard, N-S boulevard, park ring.
    let z = 0.5;
    let greenways = vec![
        Curve::from_polyline(
            vec![
                Vec3::new(-site_w / 2.0, 0.0, z),
                Vec3::new(site_w / 2.0, 0.0, z),
            ],
            false,
        ),
        Curve::from_polyline(
            vec![
                Vec3::new(0.0, -site_d / 2.0, z),
                Vec3::new(0.0, site_d / 2.0, z),
            ],
            false,
        ),
        Curve::from_polyline(
            vec![
                Vec3::new(-site_w * 0.3, -site_d * 0.3, z),
                Vec3::new(site_w * 0.3, -site_d * 0.3, z),
                Vec3::new(site_w * 0.3, site_d * 0.3, z),
                Vec3::new(-site_w * 0.3, site_d * 0.3, z),
            ],
            true,
        ),
    ];

    TodDistrictResult {
        mesh,
        heatmap_mesh: walkshed.heatmap_mesh,
        greenways,
        achieved_far,
        city15_score: entropy.city15_score,
        pct_within_10min: walkshed.pct_within_10min,
        total_gfa_m2,
    }
}

// ---------------------------------------------------------------------
// 4. Transit corridor blocks
// ---------------------------------------------------------------------

/// Result of generating linear transit-corridor blocks.
#[derive(Debug, Clone)]
pub struct TransitCorridorResult {
    pub mesh: TriMesh,
    pub heatmap_mesh: TriMesh,
    pub corridor_axis: Vec<Curve>,
    pub mean_walk_min: f64,
    pub total_gfa_m2: f64,
    pub station_count: i64,
}

/// Builds a linear BRT/Metro corridor along X: station pavilions
/// spaced by `station_spacing`, stepped mixed-use streetwall blocks
/// on the north/south flanks peaking near stations, a Turbo catchment
/// walk-time heatmap, and transit/crosswalk axis curves.
pub fn generate_transit_corridor_blocks(
    corridor_length: f64,
    corridor_width: f64,
    station_spacing: f64,
    max_floors: usize,
    street_width: f64,
) -> TransitCorridorResult {
    let length = finite_or(corridor_length, 600.0).max(60.0);
    let width = finite_or(corridor_width, 160.0).max(40.0);
    let spacing = clamp(station_spacing, 50.0, 2000.0, 200.0);
    let max_floors = max_floors.clamp(1, 40);
    let street_width = clamp(street_width, 4.0, 30.0, 12.0);

    // Station count from spacing; stations then spread evenly end to end.
    let station_count = ((length / spacing).floor() as i64 + 1).max(1);
    let station_xs: Vec<f64> = if station_count == 1 {
        vec![0.0]
    } else {
        (0..station_count)
            .map(|i| -length / 2.0 + length * i as f64 / (station_count - 1) as f64)
            .collect()
    };
    let actual_spacing = if station_count > 1 {
        length / (station_count - 1) as f64
    } else {
        spacing
    };

    let mut mesh = TriMesh::new("Transit Corridor").with_color([110, 120, 135]);
    // Central transitway slab.
    mesh.add_colored_quad(
        Vec3::new(-length / 2.0, -6.0, 0.12),
        Vec3::new(length / 2.0, -6.0, 0.12),
        Vec3::new(length / 2.0, 6.0, 0.12),
        Vec3::new(-length / 2.0, 6.0, 0.12),
        [90, 90, 90],
    );

    // Streetwall block segments on both flanks.
    let seg_len = 30.0_f64;
    let n_seg = ((length / seg_len).floor() as usize).clamp(4, 80);
    let seg_w = length / n_seg as f64;
    let block_depth = (width / 2.0 - street_width - 8.0).max(10.0);
    let flank_y = 8.0 + street_width + block_depth / 2.0;
    let mut total_gfa_m2 = 0.0;
    for side in [1.0_f64, -1.0] {
        for i in 0..n_seg {
            let cx = -length / 2.0 + (i as f64 + 0.5) * seg_w;
            let cy = side * flank_y;
            let nearest = station_xs
                .iter()
                .map(|&sx| (cx - sx).abs())
                .fold(f64::INFINITY, f64::min);
            let peak = (-((nearest / (actual_spacing * 0.6)).powi(2))).exp();
            let floors = 1.0 + ((max_floors as f64 - 1.0) * (0.25 + 0.75 * peak)).round();
            let hw = seg_w * 0.4;
            let hh = block_depth / 2.0;
            let footprint = (2.0 * hw) * (2.0 * hh);
            total_gfa_m2 += footprint * floors;
            let tnorm = (floors / max_floors.max(1) as f64).clamp(0.0, 1.0);
            add_box(
                &mut mesh,
                cx,
                cy,
                hw,
                hh,
                0.0,
                floors * 3.5,
                colormap_turbo(0.25 + 0.6 * tnorm),
            );
        }
    }
    // Station pavilions.
    for &sx in &station_xs {
        add_box(&mut mesh, sx, 0.0, 11.0, 5.0, 0.0, 6.0, [235, 160, 50]);
    }
    mesh.compute_flat_normals();

    // Turbo catchment heatmap over a coarse grid across the corridor.
    let nx = ((length / 40.0).floor() as usize).clamp(4, 40);
    let ny = ((width / 40.0).floor() as usize).clamp(2, 12);
    let mut heatmap_mesh = TriMesh::new("Station Catchment Heatmap");
    let mut walk_sum = 0.0;
    let mut walk_max = 0.0_f64;
    let mut cells: Vec<(f64, f64, f64, f64, f64)> = Vec::new(); // x0,y0,x1,y1,walk
    for r in 0..ny {
        for c in 0..nx {
            let x0 = -length / 2.0 + length * c as f64 / nx as f64;
            let x1 = -length / 2.0 + length * (c + 1) as f64 / nx as f64;
            let y0 = -width / 2.0 + width * r as f64 / ny as f64;
            let y1 = -width / 2.0 + width * (r + 1) as f64 / ny as f64;
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let nearest = station_xs
                .iter()
                .map(|&sx| (cx - sx).powi(2) + cy.powi(2))
                .fold(f64::INFINITY, f64::min)
                .sqrt();
            let walk = nearest / 1.35 / 60.0;
            walk_sum += walk;
            walk_max = walk_max.max(walk);
            cells.push((x0, y0, x1, y1, walk));
        }
    }
    let n_cells = cells.len().max(1) as f64;
    for (x0, y0, x1, y1, walk) in &cells {
        let t = (*walk / 15.0).clamp(0.0, 1.0);
        heatmap_mesh.add_colored_quad(
            Vec3::new(*x0, *y0, 0.25),
            Vec3::new(*x1, *y0, 0.25),
            Vec3::new(*x1, *y1, 0.25),
            Vec3::new(*x0, *y1, 0.25),
            colormap_turbo(t),
        );
    }
    heatmap_mesh.compute_flat_normals();
    let heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Station Catchment Walk Time".into(),
        unit: "min".into(),
        min_value: 0.0,
        max_value: walk_max.max(15.0),
        palette: "turbo".into(),
    });
    let mean_walk_min = walk_sum / n_cells;

    // Axis: main transit line + a crosswalk curve per station.
    let mut corridor_axis = vec![Curve::from_polyline(
        vec![
            Vec3::new(-length / 2.0, 0.0, 0.5),
            Vec3::new(length / 2.0, 0.0, 0.5),
        ],
        false,
    )];
    for &sx in &station_xs {
        corridor_axis.push(Curve::from_polyline(
            vec![
                Vec3::new(sx, -width / 2.0, 0.5),
                Vec3::new(sx, width / 2.0, 0.5),
            ],
            false,
        ));
    }

    TransitCorridorResult {
        mesh,
        heatmap_mesh,
        corridor_axis,
        mean_walk_min,
        total_gfa_m2,
        station_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkshed_default_shape_and_pct_order() {
        let r = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 1.35, 2);
        assert_eq!(r.walk_time_min.len(), 16 * 12);
        assert!(r.pct_within_5min <= r.pct_within_10min);
        assert!(r.pct_within_10min <= r.pct_within_15min);
        assert!(r.pct_within_15min <= 100.0);
        assert!(r.mean_walk_min > 0.0 && r.mean_walk_min.is_finite());
        assert!(r.walk_time_min.iter().all(|t| t.is_finite() && *t >= 0.0));
    }

    #[test]
    fn walkshed_contours_per_stop_and_threshold() {
        let r = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 1.35, 3);
        assert_eq!(r.contours.len(), 9);
        for contour in &r.contours {
            assert!(contour.closed);
            assert_eq!(contour.points.len(), 8);
            assert!(contour.points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
        }
    }

    #[test]
    fn walkshed_heatmap_meta_and_z() {
        let r = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 1.35, 2);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "15-Min City Walkshed");
        assert_eq!(meta.unit, "min");
        assert_eq!(meta.palette, "viridis");
        assert!(meta.max_value >= 15.0);
        assert!(!r.heatmap_mesh.positions.is_empty());
        assert!(r.heatmap_mesh.positions.iter().all(|p| (p[2] - 0.25).abs() < 1e-6));
        assert_eq!(r.heatmap_mesh.vertex_colors.len(), r.heatmap_mesh.positions.len());
    }

    #[test]
    fn walkshed_clamps_extreme_inputs() {
        let r = compute_isochrone_walkshed(1.0, 1.0, 1, 1, 0.0, 0);
        assert_eq!(r.walk_time_min.len(), 16);
        assert_eq!(r.contours.len(), 3);
        assert!((0.0..=100.0).contains(&r.pct_within_15min));
        assert!(r.mean_walk_min.is_finite());
    }

    #[test]
    fn walkshed_faster_speed_reduces_walk_time() {
        let slow = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 0.5, 2);
        let fast = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 2.5, 2);
        assert!(fast.mean_walk_min < slow.mean_walk_min);
        assert!(fast.pct_within_10min >= slow.pct_within_10min);
    }

    #[test]
    fn walkshed_more_stops_not_worse() {
        let one = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 1.35, 1);
        let many = compute_isochrone_walkshed(600.0, 480.0, 16, 12, 1.35, 6);
        assert!(many.mean_walk_min <= one.mean_walk_min);
        assert!(many.pct_within_15min >= one.pct_within_15min);
    }

    #[test]
    fn walkshed_larger_site_increases_walk_time() {
        let small = compute_isochrone_walkshed(300.0, 240.0, 16, 12, 1.35, 2);
        let large = compute_isochrone_walkshed(1200.0, 960.0, 16, 12, 1.35, 2);
        assert!(large.mean_walk_min > small.mean_walk_min);
    }

    #[test]
    fn entropy_balanced_five_uses_is_max() {
        let r = compute_land_use_entropy(1000.0, 1000.0, 1000.0, 1000.0, 1000.0, 1000.0);
        assert!((r.shannon_entropy - 1.0).abs() < 1e-9);
    }

    #[test]
    fn entropy_single_use_is_zero() {
        let r = compute_land_use_entropy(5000.0, 0.0, 0.0, 0.0, 0.0, 1000.0);
        assert_eq!(r.shannon_entropy, 0.0);
        assert_eq!(r.jobs_housing_ratio, 0.0);
        assert_eq!(r.green_per_capita_m2, 0.0);
    }

    #[test]
    fn entropy_known_jobs_housing_and_far() {
        // residents = 3500/35 = 100; jobs = 2500/25 = 100 -> ratio 1.
        let r = compute_land_use_entropy(3500.0, 2500.0, 0.0, 0.0, 900.0, 1000.0);
        assert!((r.jobs_housing_ratio - 1.0).abs() < 1e-9);
        assert!((r.net_far - 6.0).abs() < 1e-9);
        assert!((r.green_per_capita_m2 - 9.0).abs() < 1e-9);
    }

    #[test]
    fn entropy_city15_balanced_beats_single_use() {
        let balanced = compute_land_use_entropy(3500.0, 1500.0, 1000.0, 500.0, 900.0, 2000.0);
        let single = compute_land_use_entropy(6500.0, 0.0, 0.0, 0.0, 0.0, 2000.0);
        assert!(balanced.city15_score > single.city15_score);
        assert!((0.0..=100.0).contains(&balanced.city15_score));
        assert!((0.0..=100.0).contains(&single.city15_score));
    }

    #[test]
    fn entropy_clamps_negatives_and_empty() {
        let r = compute_land_use_entropy(-100.0, -5.0, 0.0, 0.0, -1.0, 10.0);
        assert_eq!(r.shannon_entropy, 0.0);
        assert_eq!(r.net_far, 0.0);
        assert_eq!(r.green_per_capita_m2, 0.0);
        assert!((0.0..=100.0).contains(&r.city15_score));
    }

    #[test]
    fn entropy_green_per_capita_scales_with_park() {
        let low = compute_land_use_entropy(3500.0, 0.0, 0.0, 0.0, 450.0, 1000.0);
        let high = compute_land_use_entropy(3500.0, 0.0, 0.0, 0.0, 1800.0, 1000.0);
        assert!(high.green_per_capita_m2 > low.green_per_capita_m2);
        assert!(high.city15_score >= low.city15_score);
    }

    #[test]
    fn tod_default_metrics_and_mesh() {
        let r = generate_tod_district_masterplan(600.0, 480.0, 3.0, 16, 12, 0.2);
        assert!(r.total_gfa_m2 > 0.0);
        assert!(r.achieved_far > 0.0 && r.achieved_far.is_finite());
        assert!((r.achieved_far - 3.0).abs() < 0.8);
        assert!((0.0..=100.0).contains(&r.city15_score));
        assert!((0.0..=100.0).contains(&r.pct_within_10min));
        assert!(!r.mesh.positions.is_empty());
        assert!(!r.greenways.is_empty());
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.palette, "viridis");
    }

    #[test]
    fn tod_taller_near_station_max_height() {
        let r = generate_tod_district_masterplan(600.0, 480.0, 3.0, 16, 12, 0.0);
        let max_z = r.mesh.positions.iter().map(|p| p[2]).fold(0.0_f32, f32::max);
        // Concentric gradient produces tall towers near the station.
        assert!(max_z > 40.0);
    }

    #[test]
    fn tod_higher_target_far_more_gfa() {
        let low = generate_tod_district_masterplan(600.0, 480.0, 1.5, 16, 12, 0.2);
        let high = generate_tod_district_masterplan(600.0, 480.0, 6.0, 16, 12, 0.2);
        assert!(high.total_gfa_m2 > low.total_gfa_m2);
        assert!(high.achieved_far > low.achieved_far);
    }

    #[test]
    fn tod_clamps_extreme_inputs() {
        let r = generate_tod_district_masterplan(1.0, 1.0, -2.0, 1, 1, 5.0);
        assert!(r.total_gfa_m2.is_finite() && r.achieved_far.is_finite());
        assert!((0.0..=100.0).contains(&r.city15_score));
        assert!(!r.mesh.positions.is_empty());
    }

    #[test]
    fn corridor_default_stations_and_gfa() {
        let r = generate_transit_corridor_blocks(600.0, 160.0, 200.0, 12, 12.0);
        assert_eq!(r.station_count, 4);
        assert!(r.total_gfa_m2 > 0.0);
        assert!(r.mean_walk_min > 0.0 && r.mean_walk_min.is_finite());
        assert_eq!(r.corridor_axis.len(), 5);
        assert!(!r.mesh.positions.is_empty());
    }

    #[test]
    fn corridor_heatmap_turbo_meta() {
        let r = generate_transit_corridor_blocks(600.0, 160.0, 200.0, 12, 12.0);
        let meta = r.heatmap_mesh.heatmap_meta.as_ref().expect("meta");
        assert_eq!(meta.title, "Station Catchment Walk Time");
        assert_eq!(meta.unit, "min");
        assert_eq!(meta.palette, "turbo");
        assert!(r.heatmap_mesh.positions.iter().all(|p| (p[2] - 0.25).abs() < 1e-6));
    }

    #[test]
    fn corridor_tighter_spacing_more_stations() {
        let wide = generate_transit_corridor_blocks(600.0, 160.0, 300.0, 12, 12.0);
        let tight = generate_transit_corridor_blocks(600.0, 160.0, 100.0, 12, 12.0);
        assert!(tight.station_count > wide.station_count);
        assert!(tight.mean_walk_min < wide.mean_walk_min);
    }

    #[test]
    fn corridor_more_floors_more_gfa() {
        let low = generate_transit_corridor_blocks(600.0, 160.0, 200.0, 4, 12.0);
        let high = generate_transit_corridor_blocks(600.0, 160.0, 200.0, 20, 12.0);
        assert!(high.total_gfa_m2 > low.total_gfa_m2);
    }

    #[test]
    fn corridor_clamps_extreme_inputs() {
        let r = generate_transit_corridor_blocks(1.0, 1.0, 1.0, 0, 0.0);
        assert!(r.station_count >= 1);
        assert!(r.total_gfa_m2.is_finite());
        assert!(r.mean_walk_min.is_finite());
        assert!(!r.corridor_axis.is_empty());
    }
}
