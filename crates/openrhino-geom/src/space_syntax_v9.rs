//! UCL Bartlett depthmapX-style Space Syntax engine.
//!
//! Two complementary models are implemented:
//! * **Visibility Graph Analysis (VGA)** on a regular grid
//!   ([`compute_vga_analysis`]). Every free cell is a graph node and
//!   two cells are linked when the straight sight line between their
//!   centres is not blocked by a wall curve. Per cell we report
//!   visual connectivity, visual mean depth (breadth-first steps on
//!   the visibility graph), Hillier–Hanson relative asymmetry and
//!   integration, the visual clustering coefficient and through
//!   vision (pairs of locations visible from a cell that cannot see
//!   each other). Spatial intelligibility is the `R^2` of the
//!   Pearson correlation between connectivity and integration.
//! * **Axial analysis** ([`compute_axial_analysis`]) on a set of
//!   axial lines, linked when they intersect, with the same depth /
//!   asymmetry / integration machinery.
//!
//! [`simulate_space_syntax_agents`] walks agents from cell to cell
//! over the VGA visibility graph, and [`generate_commercial_floorplan`]
//! builds a perimeter-shop mall around a central atrium, then
//! certifies the layout with a VGA run.

use std::collections::VecDeque;

use crate::mesh::{colormap_space_syntax, HeatmapMetadata};
use crate::{Curve, CurveKind, TriMesh, Vec3};

/// Integration values are capped at this level (a cell that sees
/// every reachable location directly has zero relative asymmetry,
/// whose reciprocal integration would otherwise be unbounded).
pub const VGA_INTEGRATION_CAP: f64 = 100.0;

const EPS: f64 = 1e-9;

// ---------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

fn positive_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

/// Diamond-graph asymmetry `D_k` used to normalise relative
/// asymmetry into Hillier–Hanson integration.
fn diamond_asymmetry(k: usize) -> f64 {
    if k <= 2 {
        return 1.0;
    }
    let kf = k as f64;
    let dk = 2.0 * (kf * ((kf + 1.0).log2() - 1.0)) / ((kf - 1.0) * (kf - 2.0));
    if dk.is_finite() && dk > 0.0 {
        dk
    } else {
        1.0
    }
}

/// `(relative_asymmetry, integration)` for a mean depth measured
/// over `reachable` other locations.
fn ra_and_integration(mean_depth: f64, reachable: usize) -> (f64, f64) {
    if reachable == 0 {
        return (1.0, 0.0);
    }
    let k = (reachable + 1) as f64;
    let ra = if reachable >= 2 {
        (2.0 * (mean_depth - 1.0) / (reachable - 1) as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dk = diamond_asymmetry(reachable + 1);
    let integration = if ra <= 1e-12 {
        (dk * k).min(VGA_INTEGRATION_CAP)
    } else {
        (dk / ra).min(VGA_INTEGRATION_CAP)
    };
    (ra, integration)
}

/// Pearson correlation and its square; `(0, 0)` when either series
/// has no variance (intelligibility is then undefined, reported 0).
fn pearson_r2(xs: &[f64], ys: &[f64]) -> (f64, f64) {
    let n = xs.len().min(ys.len());
    if n < 3 {
        return (0.0, 0.0);
    }
    let mx = xs[..n].iter().sum::<f64>() / n as f64;
    let my = ys[..n].iter().sum::<f64>() / n as f64;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    if sxx <= EPS || syy <= EPS {
        return (0.0, 0.0);
    }
    let r = (sxy / (sxx * syy).sqrt()).clamp(-1.0, 1.0);
    (r, r * r)
}

// ---------------------------------------------------------------------
// 2D segment geometry (VGA sight lines / walls / axial lines)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Seg {
    a: [f64; 2],
    b: [f64; 2],
}

impl Seg {
    fn new(a: Vec3, b: Vec3) -> Self {
        Self {
            a: [a.x, a.y],
            b: [b.x, b.y],
        }
    }

    fn length(self) -> f64 {
        let dx = self.b[0] - self.a[0];
        let dy = self.b[1] - self.a[1];
        (dx * dx + dy * dy).sqrt()
    }

    fn bbox(self) -> (f64, f64, f64, f64) {
        (
            self.a[0].min(self.b[0]),
            self.a[1].min(self.b[1]),
            self.a[0].max(self.b[0]),
            self.a[1].max(self.b[1]),
        )
    }
}

fn cross2(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> bool {
    p[0] >= a[0].min(b[0]) - 1e-9
        && p[0] <= a[0].max(b[0]) + 1e-9
        && p[1] >= a[1].min(b[1]) - 1e-9
        && p[1] <= a[1].max(b[1]) + 1e-9
}

/// Inclusive segment intersection (touching counts, as do collinear
/// overlaps).
fn segments_intersect(p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], p4: [f64; 2]) -> bool {
    let d1 = cross2(p3, p4, p1);
    let d2 = cross2(p3, p4, p2);
    let d3 = cross2(p1, p2, p3);
    let d4 = cross2(p1, p2, p4);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    if d1.abs() <= EPS && on_segment(p1, p3, p4) {
        return true;
    }
    if d2.abs() <= EPS && on_segment(p2, p3, p4) {
        return true;
    }
    if d3.abs() <= EPS && on_segment(p3, p1, p2) {
        return true;
    }
    if d4.abs() <= EPS && on_segment(p4, p1, p2) {
        return true;
    }
    false
}

fn segment_intersects_rect(seg: Seg, xmin: f64, xmax: f64, ymin: f64, ymax: f64) -> bool {
    let inside = |p: [f64; 2]| {
        p[0] >= xmin - EPS && p[0] <= xmax + EPS && p[1] >= ymin - EPS && p[1] <= ymax + EPS
    };
    if inside(seg.a) || inside(seg.b) {
        return true;
    }
    let corners = [
        [xmin, ymin],
        [xmax, ymin],
        [xmax, ymax],
        [xmin, ymax],
    ];
    for i in 0..4 {
        let c1 = corners[i];
        let c2 = corners[(i + 1) % 4];
        if segments_intersect(seg.a, seg.b, c1, c2) {
            return true;
        }
    }
    false
}

fn curves_to_segments(curves: &[Curve]) -> Vec<Seg> {
    let mut segs = Vec::new();
    for curve in curves {
        let pts: Vec<Vec3> = curve
            .points
            .iter()
            .copied()
            .filter(|p| p.x.is_finite() && p.y.is_finite())
            .collect();
        if pts.len() < 2 {
            continue;
        }
        for w in pts.windows(2) {
            let s = Seg::new(w[0], w[1]);
            if s.length() > EPS {
                segs.push(s);
            }
        }
        if curve.closed && pts.len() >= 3 {
            let s = Seg::new(pts[pts.len() - 1], pts[0]);
            if s.length() > EPS {
                segs.push(s);
            }
        }
    }
    segs
}

// ---------------------------------------------------------------------
// Visibility Graph Analysis
// ---------------------------------------------------------------------

/// One VGA grid cell. Obstacle cells (intersected by a wall) carry
/// zero metrics and no visible neighbours.
#[derive(Debug, Clone, PartialEq)]
pub struct VgaCell {
    pub id: usize,
    pub col: usize,
    pub row: usize,
    pub position: Vec3,
    /// Number of other free cells visible from this cell.
    pub connectivity: usize,
    /// Alias of [`VgaCell::connectivity`].
    pub visual_connectivity: usize,
    pub mean_depth: f64,
    /// Alias of [`VgaCell::mean_depth`].
    pub visual_mean_depth: f64,
    pub relative_asymmetry: f64,
    pub integration: f64,
    /// Alias of [`VgaCell::integration`] (Hillier–Hanson).
    pub visual_integration: f64,
    pub clustering_coefficient: f64,
    /// Pairs of locations visible from this cell that cannot see
    /// each other (visual bridging / through movement potential).
    pub through_vision: f64,
    /// Cell ids visible from this cell.
    pub visible_neighbors: Vec<usize>,
    pub is_obstacle: bool,
    /// Alias of [`VgaCell::is_obstacle`].
    pub obstacle: bool,
}

impl VgaCell {
    fn empty(id: usize, col: usize, row: usize, position: Vec3, is_obstacle: bool) -> Self {
        Self {
            id,
            col,
            row,
            position,
            connectivity: 0,
            visual_connectivity: 0,
            mean_depth: 0.0,
            visual_mean_depth: 0.0,
            relative_asymmetry: 0.0,
            integration: 0.0,
            visual_integration: 0.0,
            clustering_coefficient: 0.0,
            through_vision: 0.0,
            visible_neighbors: Vec::new(),
            is_obstacle,
            obstacle: is_obstacle,
        }
    }
}

/// Aggregate VGA results over the free (non-obstacle) cells.
#[derive(Debug, Clone, PartialEq)]
pub struct VgaReport {
    pub cells: Vec<VgaCell>,
    /// Visible neighbour cell ids per cell (same order as `cells`).
    pub adjacency: Vec<Vec<usize>>,
    pub cols: usize,
    pub rows: usize,
    pub cell_count: usize,
    pub free_cell_count: usize,
    /// Alias of `free_cell_count`.
    pub visible_cell_count: usize,
    pub obstacle_count: usize,
    pub wall_count: usize,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub mean_connectivity: f64,
    /// Alias of `mean_connectivity`.
    pub mean_visual_connectivity: f64,
    pub max_connectivity: usize,
    pub mean_depth: f64,
    /// Alias of `mean_depth`.
    pub mean_visual_mean_depth: f64,
    pub mean_relative_asymmetry: f64,
    pub mean_integration: f64,
    /// Alias of `mean_integration`.
    pub mean_visual_integration: f64,
    pub min_integration: f64,
    pub max_integration: f64,
    pub mean_clustering_coefficient: f64,
    pub mean_through_vision: f64,
    /// Spatial intelligibility: `R^2` of connectivity vs integration.
    pub intelligibility_r2: f64,
    /// Alias of `intelligibility_r2`.
    pub spatial_intelligibility_r2: f64,
    /// Signed Pearson correlation behind `intelligibility_r2`.
    pub intelligibility_r: f64,
}

impl VgaReport {
    pub fn free_cells(&self) -> impl Iterator<Item = &VgaCell> {
        self.cells.iter().filter(|c| !c.is_obstacle)
    }

    pub fn cell_at(&self, col: usize, row: usize) -> Option<&VgaCell> {
        if col >= self.cols {
            return None;
        }
        self.cells.get(row * self.cols + col)
    }
}

fn compute_vga_core(
    bounds_min: Vec3,
    bounds_max: Vec3,
    cols: usize,
    rows: usize,
    segments: &[Seg],
) -> VgaReport {
    let mut cols = cols.clamp(1, 256);
    let mut rows = rows.clamp(1, 256);
    while cols.saturating_mul(rows) > 16_384 {
        if cols >= rows && cols > 1 {
            cols -= 1;
        } else if rows > 1 {
            rows -= 1;
        } else {
            break;
        }
    }
    let mut xmin = finite_or(bounds_min.x, 0.0);
    let mut xmax = finite_or(bounds_max.x, xmin + 1.0);
    let mut ymin = finite_or(bounds_min.y, 0.0);
    let mut ymax = finite_or(bounds_max.y, ymin + 1.0);
    if xmax < xmin {
        std::mem::swap(&mut xmin, &mut xmax);
    }
    if ymax < ymin {
        std::mem::swap(&mut ymin, &mut ymax);
    }
    if xmax - xmin <= EPS {
        xmax = xmin + 1.0;
    }
    if ymax - ymin <= EPS {
        ymax = ymin + 1.0;
    }
    let z = finite_or(bounds_min.z, 0.0);
    let cw = (xmax - xmin) / cols as f64;
    let ch = (ymax - ymin) / rows as f64;

    let total = cols * rows;
    let mut cells: Vec<VgaCell> = Vec::with_capacity(total);
    let mut is_free = vec![false; total];
    for row in 0..rows {
        for col in 0..cols {
            let id = row * cols + col;
            let cx0 = xmin + col as f64 * cw;
            let cy0 = ymin + row as f64 * ch;
            let position = Vec3::new(cx0 + cw * 0.5, cy0 + ch * 0.5, z);
            let blocked = segments.iter().any(|s| {
                let (sx0, sy0, sx1, sy1) = s.bbox();
                sx1 >= cx0 - EPS
                    && sx0 <= cx0 + cw + EPS
                    && sy1 >= cy0 - EPS
                    && sy0 <= cy0 + ch + EPS
                    && segment_intersects_rect(*s, cx0, cx0 + cw, cy0, cy0 + ch)
            });
            is_free[id] = !blocked;
            cells.push(VgaCell::empty(id, col, row, position, blocked));
        }
    }

    let free_ids: Vec<usize> = (0..total).filter(|&i| is_free[i]).collect();
    let m = free_ids.len();
    let mut compact_of = vec![usize::MAX; total];
    for (compact, &id) in free_ids.iter().enumerate() {
        compact_of[id] = compact;
    }

    // Visibility adjacency as bitsets over the compact free index.
    let words = m.div_ceil(64).max(1);
    let mut adj_bits = vec![vec![0u64; words]; m];
    let seg_bboxes: Vec<(f64, f64, f64, f64)> = segments.iter().map(|s| s.bbox()).collect();
    for ai in 0..m {
        let a = cells[free_ids[ai]].position;
        for bi in (ai + 1)..m {
            let b = cells[free_ids[bi]].position;
            let (lx, hx) = (a.x.min(b.x), a.x.max(b.x));
            let (ly, hy) = (a.y.min(b.y), a.y.max(b.y));
            let mut blocked = false;
            for (si, seg) in segments.iter().enumerate() {
                let (sx0, sy0, sx1, sy1) = seg_bboxes[si];
                if sx1 < lx - EPS || sx0 > hx + EPS || sy1 < ly - EPS || sy0 > hy + EPS {
                    continue;
                }
                if segments_intersect([a.x, a.y], [b.x, b.y], seg.a, seg.b) {
                    // Any contact between the sight line and a wall,
                    // including grazing a wall endpoint, blocks the
                    // view. (Centres lying on a wall are obstacle
                    // cells already, so endpoints never rest on walls.)
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                adj_bits[ai][bi / 64] |= 1u64 << (bi % 64);
                adj_bits[bi][ai / 64] |= 1u64 << (ai % 64);
            }
        }
    }

    let neighbours_of = |compact: usize, adj_bits: &[Vec<u64>]| -> Vec<usize> {
        let mut out = Vec::new();
        for (w, &word) in adj_bits[compact].iter().enumerate() {
            let mut x = word;
            while x != 0 {
                let bit = x.trailing_zeros() as usize;
                out.push(w * 64 + bit);
                x &= x - 1;
            }
        }
        out
    };

    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); total];
    for &id in &free_ids {
        let compact = compact_of[id];
        let list: Vec<usize> = neighbours_of(compact, &adj_bits)
            .into_iter()
            .map(|c| free_ids[c])
            .collect();
        cells[id].visible_neighbors.clone_from(&list);
        adjacency[id] = list;
    }

    // Per-cell metrics over the visibility graph.
    let mut visited = vec![0u64; words];
    let mut frontier = vec![0u64; words];
    let mut next = vec![0u64; words];
    for &id in &free_ids {
        let compact = compact_of[id];
        let degree = cells[id].visible_neighbors.len();

        // BFS levels with bitsets -> reachable count + distance sum.
        for w in visited.iter_mut() {
            *w = 0;
        }
        for w in frontier.iter_mut() {
            *w = 0;
        }
        visited[compact / 64] |= 1u64 << (compact % 64);
        frontier[compact / 64] |= 1u64 << (compact % 64);
        let mut dist_sum = 0.0f64;
        let mut reachable = 0usize;
        let mut depth = 0usize;
        loop {
            for w in next.iter_mut() {
                *w = 0;
            }
            for (wi, &word) in frontier.iter().enumerate() {
                let mut x = word;
                while x != 0 {
                    let bit = x.trailing_zeros() as usize;
                    let node = wi * 64 + bit;
                    if node < m {
                        for w in 0..words {
                            next[w] |= adj_bits[node][w];
                        }
                    }
                    x &= x - 1;
                }
            }
            let mut level_count = 0usize;
            for w in 0..words {
                next[w] &= !visited[w];
                level_count += next[w].count_ones() as usize;
            }
            if level_count == 0 {
                break;
            }
            depth += 1;
            reachable += level_count;
            dist_sum += depth as f64 * level_count as f64;
            for w in 0..words {
                visited[w] |= next[w];
                frontier[w] = next[w];
            }
            if depth > m {
                break;
            }
        }

        // Edges among neighbours -> clustering + through vision.
        let neighbour_compacts: Vec<usize> = cells[id]
            .visible_neighbors
            .iter()
            .map(|&n| compact_of[n])
            .filter(|&c| c != usize::MAX)
            .collect();
        let mut among = 0usize;
        for &nb in &neighbour_compacts {
            let mut cnt = 0usize;
            for w in 0..words {
                cnt += (adj_bits[nb][w] & adj_bits[compact][w]).count_ones() as usize;
            }
            among += cnt;
        }
        let among = among / 2;
        let d = degree as f64;
        let pairs = if degree >= 2 { d * (d - 1.0) / 2.0 } else { 0.0 };
        let clustering = if pairs > 0.0 {
            (among as f64 / pairs).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let through = (pairs - among as f64).max(0.0);

        let (mean_depth, ra, integration) = if reachable == 0 {
            let md = if m > 1 { (m - 1) as f64 } else { 0.0 };
            (md, 1.0, 0.0)
        } else {
            let md = dist_sum / reachable as f64;
            let (ra, int) = ra_and_integration(md, reachable);
            (md, ra, int)
        };

        let cell = &mut cells[id];
        cell.connectivity = degree;
        cell.visual_connectivity = degree;
        cell.mean_depth = mean_depth;
        cell.visual_mean_depth = mean_depth;
        cell.relative_asymmetry = ra;
        cell.integration = integration;
        cell.visual_integration = integration;
        cell.clustering_coefficient = clustering;
        cell.through_vision = through;
    }

    let obstacle_count = total - m;
    let mut sum_conn = 0.0;
    let mut sum_depth = 0.0;
    let mut sum_ra = 0.0;
    let mut sum_int = 0.0;
    let mut sum_clust = 0.0;
    let mut sum_through = 0.0;
    let mut max_conn = 0usize;
    let mut min_int = f64::INFINITY;
    let mut max_int = 0.0f64;
    let mut xs = Vec::with_capacity(m);
    let mut ys = Vec::with_capacity(m);
    for &id in &free_ids {
        let c = &cells[id];
        sum_conn += c.connectivity as f64;
        sum_depth += c.mean_depth;
        sum_ra += c.relative_asymmetry;
        sum_int += c.integration;
        sum_clust += c.clustering_coefficient;
        sum_through += c.through_vision;
        max_conn = max_conn.max(c.connectivity);
        min_int = min_int.min(c.integration);
        max_int = max_int.max(c.integration);
        xs.push(c.connectivity as f64);
        ys.push(c.integration);
    }
    let mf = m as f64;
    let mean = |s: f64| if m > 0 { s / mf } else { 0.0 };
    let mean_integration = mean(sum_int);
    let (r, r2) = pearson_r2(&xs, &ys);

    VgaReport {
        cells,
        adjacency,
        cols,
        rows,
        cell_count: total,
        free_cell_count: m,
        visible_cell_count: m,
        obstacle_count,
        wall_count: segments.len(),
        bounds_min: Vec3::new(xmin, ymin, z),
        bounds_max: Vec3::new(xmax, ymax, z),
        mean_connectivity: mean(sum_conn),
        mean_visual_connectivity: mean(sum_conn),
        max_connectivity: max_conn,
        mean_depth: mean(sum_depth),
        mean_visual_mean_depth: mean(sum_depth),
        mean_relative_asymmetry: mean(sum_ra),
        mean_integration,
        mean_visual_integration: mean(sum_int),
        min_integration: if m > 0 { min_int } else { 0.0 },
        max_integration: max_int,
        mean_clustering_coefficient: mean(sum_clust),
        mean_through_vision: mean(sum_through),
        intelligibility_r2: r2,
        spatial_intelligibility_r2: r2,
        intelligibility_r: r,
    }
}

/// Visibility Graph Analysis over `bounds_min..bounds_max` (XY plane)
/// with `cols` by `rows` cells. `obstacle_walls` are wall curves;
/// cells intersected by a wall are obstacles and excluded from the
/// visibility graph. Sight lines between cell centres that touch a
/// wall segment are blocked.
pub fn compute_vga_analysis(
    bounds_min: Vec3,
    bounds_max: Vec3,
    cols: usize,
    rows: usize,
    obstacle_walls: &[Curve],
) -> VgaReport {
    let segments = curves_to_segments(obstacle_walls);
    compute_vga_core(bounds_min, bounds_max, cols, rows, &segments)
}

/// [`compute_vga_analysis`] with `[x, y]` bounds.
pub fn compute_vga_analysis_xy(
    bounds_min: [f64; 2],
    bounds_max: [f64; 2],
    cols: usize,
    rows: usize,
    obstacle_walls: &[Curve],
) -> VgaReport {
    compute_vga_analysis(
        Vec3::new(bounds_min[0], bounds_min[1], 0.0),
        Vec3::new(bounds_max[0], bounds_max[1], 0.0),
        cols,
        rows,
        obstacle_walls,
    )
}

/// [`compute_vga_analysis`] over explicit wall segments.
pub fn compute_vga_analysis_with_segments(
    bounds_min: Vec3,
    bounds_max: Vec3,
    cols: usize,
    rows: usize,
    segments: &[(Vec3, Vec3)],
) -> VgaReport {
    let segs: Vec<Seg> = segments
        .iter()
        .map(|&(a, b)| Seg::new(a, b))
        .filter(|s| s.length() > EPS)
        .collect();
    compute_vga_core(bounds_min, bounds_max, cols, rows, &segs)
}

// ---------------------------------------------------------------------
// Agent simulation over a VGA report
// ---------------------------------------------------------------------

struct AgentRng(u64);

impl AgentRng {
    fn next_u64(&mut self) -> u64 {
        // SplitMix64: deterministic across platforms and seeds.
        let mut z = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0 = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }
}

/// Simulates `agent_count` agents wandering for `steps` steps over
/// the visibility graph of `vga`. Each step an agent moves to a
/// uniformly chosen visible cell (staying put when it has no visible
/// neighbours). Returns one polyline per agent with `steps + 1`
/// points (start plus one per step); the same `seed` reproduces the
/// same walks exactly. Returns no curves when there are no free
/// cells or no agents.
pub fn simulate_space_syntax_agents(
    vga: &VgaReport,
    steps: usize,
    agent_count: usize,
    seed: u64,
) -> Vec<Curve> {
    if agent_count == 0 {
        return Vec::new();
    }
    let free_ids: Vec<usize> = vga
        .cells
        .iter()
        .filter(|c| !c.is_obstacle)
        .map(|c| c.id)
        .collect();
    if free_ids.is_empty() {
        return Vec::new();
    }
    let mut curves = Vec::with_capacity(agent_count);
    for agent in 0..agent_count {
        let mut rng = AgentRng(seed.wrapping_add((agent as u64).wrapping_mul(0xD1B5_4A32_D192_ED03)));
        let mut current = free_ids[rng.below(free_ids.len())];
        let mut points = Vec::with_capacity(steps + 1);
        points.push(vga.cells[current].position);
        for _ in 0..steps {
            let neighbours = &vga.cells[current].visible_neighbors;
            if !neighbours.is_empty() {
                current = neighbours[rng.below(neighbours.len())];
            }
            points.push(vga.cells[current].position);
        }
        curves.push(Curve {
            points,
            closed: false,
            kind: CurveKind::Polyline,
        });
    }
    curves
}

// ---------------------------------------------------------------------
// Axial analysis
// ---------------------------------------------------------------------

/// One axial line (a straight segment of longest visibility).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxialLine {
    pub id: usize,
    pub start: Vec3,
    pub end: Vec3,
}

impl AxialLine {
    pub fn new(start: Vec3, end: Vec3) -> Self {
        Self {
            id: 0,
            start,
            end,
        }
    }

    pub fn with_id(mut self, id: usize) -> Self {
        self.id = id;
        self
    }

    pub fn length(&self) -> f64 {
        self.start.distance(self.end)
    }
}

/// Per-line axial metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct AxialLineMetrics {
    pub id: usize,
    pub index: usize,
    pub start: Vec3,
    pub end: Vec3,
    pub length: f64,
    pub connectivity: usize,
    pub mean_depth: f64,
    pub relative_asymmetry: f64,
    pub integration: f64,
}

/// Alias matching the report-type naming style.
pub type AxialLineReport = AxialLineMetrics;

/// Aggregate axial analysis results.
#[derive(Debug, Clone, PartialEq)]
pub struct AxialAnalysisReport {
    pub lines: Vec<AxialLineMetrics>,
    pub line_count: usize,
    pub mean_connectivity: f64,
    pub max_connectivity: usize,
    pub mean_depth: f64,
    pub mean_relative_asymmetry: f64,
    pub mean_integration: f64,
    /// Alias of `mean_integration`.
    pub global_integration: f64,
    pub total_length: f64,
    pub mean_length: f64,
    pub intelligibility_r2: f64,
    /// Alias of `intelligibility_r2`.
    pub spatial_intelligibility_r2: f64,
    pub intelligibility_r: f64,
    pub most_connected_line: Option<usize>,
    /// Alias of `most_connected_line`.
    pub most_integrated_line: Option<usize>,
    pub least_integrated_line: Option<usize>,
}

fn axial_core(per_line: Vec<(Vec3, Vec3, Vec<Seg>, f64)>) -> AxialAnalysisReport {
    let n = per_line.len();
    // Intersection graph adjacency.
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in (i + 1)..n {
            let hit = per_line[i].2.iter().any(|a| {
                per_line[j]
                    .2
                    .iter()
                    .any(|b| segments_intersect(a.a, a.b, b.a, b.b))
            });
            if hit {
                adj[i].push(j);
                adj[j].push(i);
            }
        }
    }

    let mut metrics: Vec<AxialLineMetrics> = Vec::with_capacity(n);
    for i in 0..n {
        // BFS mean depth on the intersection graph.
        let mut dist = vec![usize::MAX; n];
        let mut queue = VecDeque::new();
        dist[i] = 0;
        queue.push_back(i);
        while let Some(u) = queue.pop_front() {
            for &v in &adj[u] {
                if dist[v] == usize::MAX {
                    dist[v] = dist[u] + 1;
                    queue.push_back(v);
                }
            }
        }
        let reachable = dist.iter().filter(|&&d| d != usize::MAX && d > 0).count();
        let (mean_depth, ra, integration) = if reachable == 0 {
            let md = if n > 1 { (n - 1) as f64 } else { 0.0 };
            (md, if n > 1 { 1.0 } else { 0.0 }, 0.0)
        } else {
            let sum: usize = dist
                .iter()
                .filter(|&&d| d != usize::MAX)
                .sum();
            let md = sum as f64 / reachable as f64;
            let (ra, int) = ra_and_integration(md, reachable);
            (md, ra, int)
        };
        metrics.push(AxialLineMetrics {
            id: i,
            index: i,
            start: per_line[i].0,
            end: per_line[i].1,
            length: per_line[i].3,
            connectivity: adj[i].len(),
            mean_depth,
            relative_asymmetry: ra,
            integration,
        });
    }

    let mf = n as f64;
    let mean_of = |f: &dyn Fn(&AxialLineMetrics) -> f64| -> f64 {
        if n == 0 {
            0.0
        } else {
            metrics.iter().map(f).sum::<f64>() / mf
        }
    };
    let xs: Vec<f64> = metrics.iter().map(|m| m.connectivity as f64).collect();
    let ys: Vec<f64> = metrics.iter().map(|m| m.integration).collect();
    let (r, r2) = pearson_r2(&xs, &ys);
    let total_length: f64 = metrics.iter().map(|m| m.length).sum();
    let most_connected = metrics
        .iter()
        .max_by_key(|m| m.connectivity)
        .map(|m| m.index);
    let most_integrated = metrics
        .iter()
        .max_by(|a, b| a.integration.total_cmp(&b.integration))
        .map(|m| m.index);
    let least_integrated = metrics
        .iter()
        .min_by(|a, b| a.integration.total_cmp(&b.integration))
        .map(|m| m.index);

    let mean_connectivity = mean_of(&|m| m.connectivity as f64);
    let agg_mean_depth = mean_of(&|m| m.mean_depth);
    let agg_mean_relative_asymmetry = mean_of(&|m| m.relative_asymmetry);
    let agg_mean_integration = mean_of(&|m| m.integration);
    let agg_global_integration = mean_of(&|m| m.integration);

    AxialAnalysisReport {
        mean_connectivity,
        lines: metrics,
        line_count: n,
        max_connectivity: xs.iter().copied().fold(0.0, f64::max) as usize,
        mean_depth: agg_mean_depth,
        mean_relative_asymmetry: agg_mean_relative_asymmetry,
        mean_integration: agg_mean_integration,
        global_integration: agg_global_integration,
        total_length,
        mean_length: if n > 0 { total_length / mf } else { 0.0 },
        intelligibility_r2: r2,
        spatial_intelligibility_r2: r2,
        intelligibility_r: r,
        most_connected_line: most_connected,
        most_integrated_line: most_integrated,
        least_integrated_line: least_integrated,
    }
}

/// Axial analysis of axial lines given as curves (each curve is one
/// line; vertices along it are chained). Lines that intersect are
/// graph neighbours.
pub fn compute_axial_analysis(axial_lines: &[Curve]) -> AxialAnalysisReport {
    let per_line: Vec<(Vec3, Vec3, Vec<Seg>, f64)> = axial_lines
        .iter()
        .map(|curve| {
            let segs = curves_to_segments(std::slice::from_ref(curve));
            let length: f64 = segs.iter().map(|s| s.length()).sum();
            let start = curve.points.first().copied().unwrap_or(Vec3::zero());
            let end = curve.points.last().copied().unwrap_or(start);
            (start, end, segs, length)
        })
        .collect();
    axial_core(per_line)
}

/// Axial analysis of explicit [`AxialLine`] segments.
pub fn compute_axial_analysis_lines(axial_lines: &[AxialLine]) -> AxialAnalysisReport {
    let per_line: Vec<(Vec3, Vec3, Vec<Seg>, f64)> = axial_lines
        .iter()
        .map(|line| {
            let seg = Seg::new(line.start, line.end);
            let segs = if seg.length() > EPS { vec![seg] } else { Vec::new() };
            (line.start, line.end, segs, line.length())
        })
        .collect();
    axial_core(per_line)
}

// ---------------------------------------------------------------------
// Commercial floorplan synthesis
// ---------------------------------------------------------------------

/// Role of a generated retail space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommercialShopKind {
    Anchor,
    Inline,
}

/// Alias for [`CommercialShopKind`].
pub type CommercialShopType = CommercialShopKind;

/// One shop bay in a generated floorplan.
#[derive(Debug, Clone, PartialEq)]
pub struct CommercialShop {
    pub id: usize,
    pub kind: CommercialShopKind,
    pub is_anchor: bool,
    pub center: Vec3,
    /// Shopfront centre on the corridor frontage line.
    pub front_center: Vec3,
    /// Unit normal pointing from the shopfront into the corridor.
    pub front_normal: Vec3,
    /// Frontage width along the corridor.
    pub width: f64,
    /// Alias of `width`.
    pub frontage: f64,
    /// Shop depth from frontage to outer wall.
    pub depth: f64,
    pub area: f64,
}

/// Central atrium of a generated floorplan.
#[derive(Debug, Clone, PartialEq)]
pub struct CommercialAtrium {
    pub center: Vec3,
    pub width: f64,
    pub depth: f64,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub area: f64,
    pub ratio: f64,
}

/// Result of [`generate_commercial_floorplan`].
#[derive(Debug, Clone, PartialEq)]
pub struct CommercialFloorplanResult {
    pub width: f64,
    pub depth: f64,
    pub gross_area: f64,
    /// Alias of `gross_area`.
    pub site_area: f64,
    /// Sanitised total shop count actually generated.
    pub shop_count: usize,
    /// Sanitised total shop count targeted.
    pub target_shop_count: usize,
    /// Number of anchor stores actually placed.
    pub anchor_count: usize,
    /// Alias of `anchor_count`.
    pub actual_anchor_count: usize,
    pub shops: Vec<CommercialShop>,
    /// Inline (non-anchor) shops only.
    pub inline_shops: Vec<CommercialShop>,
    /// Anchor stores only.
    pub anchors: Vec<CommercialShop>,
    pub total_shop_area: f64,
    pub atrium: CommercialAtrium,
    pub atrium_area: f64,
    /// Requested (sanitised) atrium ratio of the gross area.
    pub target_atrium_ratio: f64,
    /// Atrium area actually achieved over the gross area.
    pub actual_atrium_ratio: f64,
    /// Alias of `actual_atrium_ratio`.
    pub atrium_ratio: f64,
    /// Narrowest achieved corridor width around the atrium.
    pub corridor_width: f64,
    pub wall_curves: Vec<Curve>,
    pub corridor_curves: Vec<Curve>,
    /// 3D partition walls (height `WALL_HEIGHT`).
    pub walls_mesh: TriMesh,
    pub floor_mesh: TriMesh,
    /// Walls and floors merged into one mesh.
    pub mesh: TriMesh,
    /// Per-free-cell VGA integration heatmap, slightly elevated
    /// above the floor plane and colored with the depthmapX ramp.
    pub heatmap_mesh: TriMesh,
    pub vga_report: VgaReport,
    pub vga_mean_integration: f64,
    /// Alias of `vga_mean_integration`.
    pub mean_integration: f64,
    pub vga_intelligibility_r2: f64,
    /// Alias of `vga_intelligibility_r2`.
    pub intelligibility_r2: f64,
    /// Alias of `vga_intelligibility_r2`.
    pub spatial_intelligibility_r2: f64,
}

const FLOORPLAN_WALL_HEIGHT: f64 = 4.0;
const FLOORPLAN_WALL_THICKNESS: f64 = 0.18;

#[derive(Debug, Clone)]
struct BaySpec {
    side: usize,
    seq: usize,
    along_start: f64,
    along_end: f64,
    width: f64,
    depth: f64,
    center: Vec3,
    front_center: Vec3,
    front_normal: Vec3,
    is_anchor: bool,
}

fn side_length(side: usize, width: f64, depth: f64, shop_depth: f64) -> f64 {
    match side {
        0 | 2 => width.max(0.0),
        _ => (depth - 2.0 * shop_depth).max(0.0),
    }
}

fn bay_geometry(
    side: usize,
    along_mid: f64,
    width: f64,
    depth: f64,
    shop_depth: f64,
) -> (Vec3, Vec3, Vec3) {
    match side {
        // South: along = x, front normal +Y.
        0 => (
            Vec3::new(along_mid, shop_depth * 0.5, 0.0),
            Vec3::new(along_mid, shop_depth, 0.0),
            Vec3::unit_y(),
        ),
        // East: along = y - shop_depth, front normal -X.
        1 => (
            Vec3::new(width - shop_depth * 0.5, shop_depth + along_mid, 0.0),
            Vec3::new(width - shop_depth, shop_depth + along_mid, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        // North: along = width - x, front normal -Y.
        2 => (
            Vec3::new(width - along_mid, depth - shop_depth * 0.5, 0.0),
            Vec3::new(width - along_mid, depth - shop_depth, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
        ),
        // West: along = (depth - shop_depth) - y, front normal +X.
        _ => (
            Vec3::new(
                shop_depth * 0.5,
                (depth - shop_depth) - along_mid,
                0.0,
            ),
            Vec3::new(shop_depth, (depth - shop_depth) - along_mid, 0.0),
            Vec3::unit_x(),
        ),
    }
}

fn front_point(side: usize, along: f64, width: f64, depth: f64, shop_depth: f64) -> Vec3 {
    match side {
        0 => Vec3::new(along, shop_depth, 0.0),
        1 => Vec3::new(width - shop_depth, shop_depth + along, 0.0),
        2 => Vec3::new(width - along, depth - shop_depth, 0.0),
        _ => Vec3::new(shop_depth, (depth - shop_depth) - along, 0.0),
    }
}

fn outer_point(side: usize, along: f64, width: f64, depth: f64, shop_depth: f64) -> Vec3 {
    match side {
        0 => Vec3::new(along, 0.0, 0.0),
        1 => Vec3::new(width, shop_depth + along, 0.0),
        2 => Vec3::new(width - along, depth, 0.0),
        _ => Vec3::new(0.0, (depth - shop_depth) - along, 0.0),
    }
}

fn distribute_counts(total: usize, lengths: &[f64; 4]) -> [usize; 4] {
    let sum: f64 = lengths.iter().sum();
    let mut counts = [0usize; 4];
    if total == 0 || sum <= 0.0 {
        return counts;
    }
    let desired: Vec<f64> = lengths.iter().map(|l| total as f64 * l / sum).collect();
    let mut placed = 0usize;
    while placed < total {
        let mut best: Option<usize> = None;
        let mut best_deficit = f64::NEG_INFINITY;
        for side in 0..4 {
            if lengths[side] <= 0.0 {
                continue;
            }
            let deficit = desired[side] - counts[side] as f64;
            if deficit > best_deficit + 1e-12 {
                best_deficit = deficit;
                best = Some(side);
            }
        }
        let Some(side) = best else {
            break;
        };
        counts[side] += 1;
        placed += 1;
    }
    counts
}

fn add_wall_segment(mesh: &mut TriMesh, a: Vec3, b: Vec3, height: f64, thickness: f64) {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= EPS || height <= 0.0 || thickness <= 0.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy * thickness * 0.5;
    let py = ux * thickness * 0.5;
    let p1 = Vec3::new(a.x - px, a.y - py, 0.0);
    let p2 = Vec3::new(a.x + px, a.y + py, 0.0);
    let p3 = Vec3::new(b.x + px, b.y + py, 0.0);
    let p4 = Vec3::new(b.x - px, b.y - py, 0.0);
    let t1 = Vec3::new(p1.x, p1.y, height);
    let t2 = Vec3::new(p2.x, p2.y, height);
    let t3 = Vec3::new(p3.x, p3.y, height);
    let t4 = Vec3::new(p4.x, p4.y, height);
    mesh.add_quad(p1, p2, p3, p4);
    mesh.add_quad(t1, t4, t3, t2);
    mesh.add_quad(p3, p2, t2, t3);
    mesh.add_quad(p1, p4, t4, t1);
    mesh.add_quad(p4, p3, t3, t4);
    mesh.add_quad(p2, p1, t1, t2);
}

/// Generates a commercial mall floorplan on a `width` by `depth`
/// plate with its south-west corner at the origin: perimeter shop
/// bays (anchors widened at the expense of inline bays) front onto a
/// retail loop corridor around a central atrium. Storefronts have
/// centred openings so every shop is visible from, and reachable
/// from, the corridor. `atrium_ratio` is the target atrium area as a
/// fraction of the gross plate (clamped to `0..=0.6`). The shop total
/// is clamped to `4..=128` and raised to at least the anchor count
/// (itself clamped to 32). The layout is certified with
/// [`compute_vga_analysis`] over its own wall curves.
pub fn generate_commercial_floorplan(
    width: f64,
    depth: f64,
    anchor_count: usize,
    atrium_ratio: f64,
    target_shop_count: usize,
) -> CommercialFloorplanResult {
    let width = positive_or(width, 100.0).max(12.0);
    let depth = positive_or(depth, 100.0).max(12.0);
    let gross_area = width * depth;
    let target_atrium_ratio = if atrium_ratio.is_finite() {
        atrium_ratio.clamp(0.0, 0.6)
    } else {
        0.18
    };
    let anchors_wanted = anchor_count.min(32);
    let target_shops = target_shop_count.clamp(4, 128).max(anchors_wanted).max(4);
    let anchor_total = anchors_wanted.min(target_shops);

    let shop_depth = (0.18 * width.min(depth)).clamp(4.0, 14.0);
    let sx0 = shop_depth;
    let sx1 = width - shop_depth;
    let sy0 = shop_depth;
    let sy1 = depth - shop_depth;

    // Atrium sizing from the target ratio, clamped to fit strictly
    // inside the shopfront rectangle with a corridor around it.
    let aspect = width / depth;
    let area_target = target_atrium_ratio * gross_area;
    let mut atrium_w = (area_target * aspect).sqrt();
    let mut atrium_d = (area_target / aspect).sqrt();
    let max_aw = (sx1 - sx0 - 5.0).max(0.0);
    let max_ad = (sy1 - sy0 - 5.0).max(0.0);
    atrium_w = atrium_w.min(max_aw);
    atrium_d = atrium_d.min(max_ad);
    if target_atrium_ratio > 0.0 {
        atrium_w = atrium_w.max(max_aw.min(4.0)).min(max_aw);
        atrium_d = atrium_d.max(max_ad.min(4.0)).min(max_ad);
    }
    if !atrium_w.is_finite() {
        atrium_w = 0.0;
    }
    if !atrium_d.is_finite() {
        atrium_d = 0.0;
    }
    let atrium_min = Vec3::new((width - atrium_w) * 0.5, (depth - atrium_d) * 0.5, 0.0);
    let atrium_max = Vec3::new(atrium_min.x + atrium_w, atrium_min.y + atrium_d, 0.0);
    let atrium_area = atrium_w * atrium_d;
    let actual_atrium_ratio = atrium_area / gross_area;
    let corridor_x = (atrium_min.x - sx0).max(0.0);
    let corridor_y = (atrium_min.y - sy0).max(0.0);
    let corridor_width = if atrium_area > 0.0 {
        corridor_x.min(corridor_y)
    } else {
        corridor_x.min(corridor_y)
    };

    // Bay layout around the perimeter.
    let lengths = [
        side_length(0, width, depth, shop_depth),
        side_length(1, width, depth, shop_depth),
        side_length(2, width, depth, shop_depth),
        side_length(3, width, depth, shop_depth),
    ];
    let counts = distribute_counts(target_shops, &lengths);
    let mut bays: Vec<BaySpec> = Vec::new();
    for side in 0..4 {
        let len = lengths[side];
        if len <= 0.0 || counts[side] == 0 {
            continue;
        }
        for seq in 0..counts[side] {
            let start = len * seq as f64 / counts[side] as f64;
            let end = len * (seq + 1) as f64 / counts[side] as f64;
            let (center, front_center, normal) =
                bay_geometry(side, (start + end) * 0.5, width, depth, shop_depth);
            bays.push(BaySpec {
                side,
                seq,
                along_start: start,
                along_end: end,
                width: end - start,
                depth: shop_depth,
                center,
                front_center,
                front_normal: normal,
                is_anchor: false,
            });
        }
    }

    // Anchor selection: farthest-point sampling seeded by the bay
    // closest to the south-west corner, so anchors spread around the
    // mall instead of clustering.
    if anchor_total > 0 && !bays.is_empty() {
        let corner_dist = |b: &BaySpec| b.center.x.hypot(b.center.y);
        let mut chosen: Vec<usize> = Vec::new();
        let mut first = 0usize;
        let mut best_corner = f64::INFINITY;
        for (i, b) in bays.iter().enumerate() {
            let d = corner_dist(b);
            if d < best_corner {
                best_corner = d;
                first = i;
            }
        }
        chosen.push(first);
        while chosen.len() < anchor_total && chosen.len() < bays.len() {
            let mut best: Option<usize> = None;
            let mut best_sep = f64::NEG_INFINITY;
            let mut best_corner_d = f64::INFINITY;
            for i in 0..bays.len() {
                if chosen.contains(&i) {
                    continue;
                }
                let sep = chosen
                    .iter()
                    .map(|&c| bays[i].center.distance(bays[c].center))
                    .fold(f64::INFINITY, f64::min);
                let cd = corner_dist(&bays[i]);
                let better = match best {
                    None => true,
                    Some(_) => {
                        sep > best_sep + 1e-9
                            || ((sep - best_sep).abs() <= 1e-9 && cd < best_corner_d - 1e-9)
                    }
                };
                if better {
                    best = Some(i);
                    best_sep = sep;
                    best_corner_d = cd;
                }
            }
            match best {
                Some(i) => chosen.push(i),
                None => break,
            }
        }
        for &i in &chosen {
            bays[i].is_anchor = true;
        }
        // Widen anchor bays: re-split each side's frontage by weight
        // (anchors count 1.8x an inline bay).
        for side in 0..4 {
            let len = lengths[side];
            if len <= 0.0 {
                continue;
            }
            let side_bays: Vec<usize> = bays
                .iter()
                .enumerate()
                .filter(|(_, b)| b.side == side)
                .map(|(i, _)| i)
                .collect();
            if side_bays.is_empty() {
                continue;
            }
            let weight_sum: f64 = side_bays
                .iter()
                .map(|&i| if bays[i].is_anchor { 1.8 } else { 1.0 })
                .sum();
            let mut cursor = 0.0;
            for &i in &side_bays {
                let w = if bays[i].is_anchor { 1.8 } else { 1.0 };
                let start = cursor;
                let end = cursor + len * w / weight_sum;
                cursor = end;
                let (center, front_center, normal) =
                    bay_geometry(side, (start + end) * 0.5, width, depth, shop_depth);
                bays[i].along_start = start;
                bays[i].along_end = end;
                bays[i].width = end - start;
                bays[i].center = center;
                bays[i].front_center = front_center;
                bays[i].front_normal = normal;
            }
        }
    }

    // Wall curves: outer rectangle, shopfronts with openings,
    // inter-shop partitions, and the glazed atrium edge with
    // entrances on each side.
    let mut wall_curves: Vec<Curve> = Vec::new();
    wall_curves.push(Curve {
        points: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(width, 0.0, 0.0),
            Vec3::new(width, depth, 0.0),
            Vec3::new(0.0, depth, 0.0),
        ],
        closed: true,
        kind: CurveKind::Rectangle,
    });
    for bay in &bays {
        let gap = if bay.width > 2.4 {
            (bay.width * 0.45).clamp(1.2, bay.width - 1.2)
        } else {
            bay.width * 0.4
        };
        let gap_start = bay.along_start + (bay.width - gap) * 0.5;
        let gap_end = gap_start + gap;
        let seg_front = |s0: f64, s1: f64, curves: &mut Vec<Curve>| {
            if s1 - s0 > 0.05 {
                curves.push(Curve::line(
                    front_point(bay.side, s0, width, depth, shop_depth),
                    front_point(bay.side, s1, width, depth, shop_depth),
                ));
            }
        };
        seg_front(bay.along_start, gap_start, &mut wall_curves);
        seg_front(gap_end, bay.along_end, &mut wall_curves);
        if bay.seq > 0 {
            wall_curves.push(Curve::line(
                outer_point(bay.side, bay.along_start, width, depth, shop_depth),
                front_point(bay.side, bay.along_start, width, depth, shop_depth),
            ));
        }
    }
    if atrium_w > 0.4 && atrium_d > 0.4 {
        let sides: [(Vec3, Vec3); 4] = [
            (Vec3::new(atrium_min.x, atrium_min.y, 0.0), Vec3::new(atrium_max.x, atrium_min.y, 0.0)),
            (Vec3::new(atrium_max.x, atrium_min.y, 0.0), Vec3::new(atrium_max.x, atrium_max.y, 0.0)),
            (Vec3::new(atrium_max.x, atrium_max.y, 0.0), Vec3::new(atrium_min.x, atrium_max.y, 0.0)),
            (Vec3::new(atrium_min.x, atrium_max.y, 0.0), Vec3::new(atrium_min.x, atrium_min.y, 0.0)),
        ];
        for (a, b) in sides {
            let llen = a.distance(b);
            if llen <= 0.8 {
                continue;
            }
            let gap = (llen * 0.35).clamp(1.0, (llen - 0.4).max(0.2));
            let g0 = a.lerp(b, (llen - gap) * 0.5 / llen);
            let g1 = a.lerp(b, (llen + gap) * 0.5 / llen);
            if g0.distance(a) > 0.05 {
                wall_curves.push(Curve::line(a, g0));
            }
            if b.distance(g1) > 0.05 {
                wall_curves.push(Curve::line(g1, b));
            }
        }
    }

    // Corridor centreline loop (midway between atrium and shopfronts,
    // or the shopfront rectangle inset when there is no atrium).
    let (lx0, ly0, lx1, ly1) = if atrium_area > 0.0 {
        (
            (atrium_min.x + sx0) * 0.5,
            (atrium_min.y + sy0) * 0.5,
            (atrium_max.x + sx1) * 0.5,
            (atrium_max.y + sy1) * 0.5,
        )
    } else {
        (sx0, sy0, sx1, sy1)
    };
    let corridor_curves = vec![Curve {
        points: vec![
            Vec3::new(lx0, ly0, 0.0),
            Vec3::new(lx1, ly0, 0.0),
            Vec3::new(lx1, ly1, 0.0),
            Vec3::new(lx0, ly1, 0.0),
        ],
        closed: true,
        kind: CurveKind::Rectangle,
    }];

    // Meshes.
    let mut walls_mesh = TriMesh::new("CommercialFloorplanWalls");
    for curve in &wall_curves {
        let mut pairs: Vec<(Vec3, Vec3)> =
            curve.points.windows(2).map(|w| (w[0], w[1])).collect();
        if curve.closed && curve.points.len() >= 3 {
            pairs.push((
                curve.points[curve.points.len() - 1],
                curve.points[0],
            ));
        }
        for (a, b) in pairs {
            add_wall_segment(
                &mut walls_mesh,
                a,
                b,
                FLOORPLAN_WALL_HEIGHT,
                FLOORPLAN_WALL_THICKNESS,
            );
        }
    }
    walls_mesh.compute_flat_normals();

    let mut floor_mesh = TriMesh::new("CommercialFloorplanFloor");
    floor_mesh.merge(&crate::make_box(
        width,
        depth,
        0.3,
        Vec3::new(width * 0.5, depth * 0.5, -0.15),
    ));
    if atrium_area > 0.0 {
        floor_mesh.merge(&crate::make_box(
            atrium_w,
            atrium_d,
            0.12,
            Vec3::new(
                atrium_min.x + atrium_w * 0.5,
                atrium_min.y + atrium_d * 0.5,
                0.06,
            ),
        ));
    }
    floor_mesh.compute_flat_normals();

    let mut mesh = TriMesh::new("CommercialFloorplan");
    mesh.merge(&floor_mesh);
    mesh.merge(&walls_mesh);
    mesh.compute_flat_normals();

    // Shops.
    let shops: Vec<CommercialShop> = bays
        .iter()
        .enumerate()
        .map(|(i, bay)| CommercialShop {
            id: i,
            kind: if bay.is_anchor {
                CommercialShopKind::Anchor
            } else {
                CommercialShopKind::Inline
            },
            is_anchor: bay.is_anchor,
            center: bay.center,
            front_center: bay.front_center,
            front_normal: bay.front_normal,
            width: bay.width,
            frontage: bay.width,
            depth: bay.depth,
            area: bay.width * bay.depth,
        })
        .collect();
    let total_shop_area: f64 = shops.iter().map(|s| s.area).sum();
    let anchors: Vec<CommercialShop> = shops
        .iter()
        .filter(|s| s.is_anchor)
        .cloned()
        .collect();
    let inline_shops: Vec<CommercialShop> = shops
        .iter()
        .filter(|s| !s.is_anchor)
        .cloned()
        .collect();
    let actual_anchors = anchors.len();

    // VGA certification over the generated walls.
    let mut vga_cols = (width / 2.5).round().clamp(12.0, 44.0) as usize;
    let mut vga_rows = (depth / 2.5).round().clamp(10.0, 32.0) as usize;
    while vga_cols * vga_rows > 1408 {
        if vga_cols >= vga_rows && vga_cols > 1 {
            vga_cols -= 1;
        } else if vga_rows > 1 {
            vga_rows -= 1;
        } else {
            break;
        }
    }
    let vga_report = compute_vga_analysis(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(width, depth, 0.0),
        vga_cols,
        vga_rows,
        &wall_curves,
    );

    // VGA integration heatmap: one slightly elevated quad per free
    // cell, colored by min-max normalised integration.
    let free_integrations: Vec<f64> = vga_report
        .free_cells()
        .map(|cell| finite_or(cell.integration, 0.0))
        .collect();
    let min_value = free_integrations.iter().copied().fold(f64::INFINITY, f64::min);
    let max_value = free_integrations.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (min_value, max_value) = if free_integrations.is_empty() {
        (0.0, 0.0)
    } else {
        (min_value, max_value)
    };
    let int_range = max_value - min_value;
    let cell_w = if vga_cols > 0 {
        width / vga_cols as f64
    } else {
        1.0
    };
    let cell_h = if vga_rows > 0 {
        depth / vga_rows as f64
    } else {
        1.0
    };
    let half_w = (cell_w * 0.42).max(0.01);
    let half_h = (cell_h * 0.42).max(0.01);
    let mut heatmap_mesh = TriMesh::new("VGA_Integration_Heatmap").with_layer("SpaceSyntax::Heatmap");
    for cell in vga_report.free_cells() {
        let value = finite_or(cell.integration, 0.0);
        let norm_int = if int_range > EPS {
            ((value - min_value) / int_range).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let color = colormap_space_syntax(norm_int);
        let (cx, cy) = (cell.position.x, cell.position.y);
        heatmap_mesh.add_colored_quad(
            Vec3::new(cx - half_w, cy - half_h, 0.06),
            Vec3::new(cx + half_w, cy - half_h, 0.06),
            Vec3::new(cx + half_w, cy + half_h, 0.06),
            Vec3::new(cx - half_w, cy + half_h, 0.06),
            color,
        );
    }
    heatmap_mesh.compute_flat_normals();
    let heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "VGA Integration [HH]".into(),
        unit: "HH".into(),
        min_value,
        max_value,
        palette: "depthmapx".into(),
    });

    CommercialFloorplanResult {
        width,
        depth,
        gross_area,
        site_area: gross_area,
        shop_count: shops.len(),
        target_shop_count: target_shops,
        anchor_count: actual_anchors,
        actual_anchor_count: actual_anchors,
        shops,
        inline_shops,
        anchors,
        total_shop_area,
        atrium: CommercialAtrium {
            center: Vec3::new(
                atrium_min.x + atrium_w * 0.5,
                atrium_min.y + atrium_d * 0.5,
                0.0,
            ),
            width: atrium_w,
            depth: atrium_d,
            bounds_min: atrium_min,
            bounds_max: atrium_max,
            area: atrium_area,
            ratio: actual_atrium_ratio,
        },
        atrium_area,
        target_atrium_ratio,
        actual_atrium_ratio,
        atrium_ratio: actual_atrium_ratio,
        corridor_width,
        wall_curves,
        corridor_curves,
        walls_mesh,
        floor_mesh,
        mesh,
        heatmap_mesh,
        vga_mean_integration: vga_report.mean_integration,
        mean_integration: vga_report.mean_integration,
        vga_intelligibility_r2: vga_report.intelligibility_r2,
        intelligibility_r2: vga_report.intelligibility_r2,
        spatial_intelligibility_r2: vga_report.intelligibility_r2,
        vga_report,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "expected {a} ~= {b}");
    }

    fn rect_wall(x0: f64, y0: f64, x1: f64, y1: f64) -> Curve {
        Curve {
            points: vec![
                Vec3::new(x0, y0, 0.0),
                Vec3::new(x1, y0, 0.0),
                Vec3::new(x1, y1, 0.0),
                Vec3::new(x0, y1, 0.0),
            ],
            closed: true,
            kind: CurveKind::Rectangle,
        }
    }

    #[test]
    fn vga_empty_grid_is_a_clique() {
        let report = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(6.0, 6.0, 0.0),
            3,
            3,
            &[],
        );
        assert_eq!(report.cell_count, 9);
        assert_eq!(report.free_cell_count, 9);
        assert_eq!(report.obstacle_count, 0);
        for cell in report.free_cells() {
            assert_eq!(cell.connectivity, 8);
            assert_eq!(cell.visual_connectivity, 8);
            approx(cell.mean_depth, 1.0);
            approx(cell.clustering_coefficient, 1.0);
            approx(cell.through_vision, 0.0);
            assert!(cell.integration > 0.0 && cell.integration.is_finite());
        }
        approx(report.mean_connectivity, 8.0);
        assert_eq!(report.max_connectivity, 8);
    }

    #[test]
    fn vga_empty_grid_intelligibility_is_zero_variance() {
        let report = compute_vga_analysis_xy([0.0, 0.0], [6.0, 6.0], 3, 3, &[]);
        // Every cell is identical in an empty clique: no variance,
        // so intelligibility is defined as 0.
        approx(report.intelligibility_r2, 0.0);
        approx(report.spatial_intelligibility_r2, 0.0);
        approx(report.mean_integration, report.mean_visual_integration);
        approx(report.mean_depth, report.mean_visual_mean_depth);
    }

    #[test]
    fn vga_wall_through_centres_obstructs_cells_and_views() {
        // Vertical wall along x=5 passes through the middle column
        // centres (bounds 0..10, 5 cols -> centres 1,3,5,7,9).
        let walls = vec![Curve::line(
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(5.0, 6.0, 0.0),
        )];
        let report = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 6.0, 0.0),
            5,
            3,
            &walls,
        );
        assert_eq!(report.cell_count, 15);
        assert_eq!(report.obstacle_count, 3);
        assert_eq!(report.free_cell_count, 12);
        for row in 0..3 {
            let cell = report.cell_at(2, row).unwrap();
            assert!(cell.is_obstacle && cell.obstacle);
            assert_eq!(cell.connectivity, 0);
        }
        // No sight line crosses from the west rooms to the east rooms.
        let west = report.cell_at(0, 1).unwrap();
        for &n in &west.visible_neighbors {
            let c = &report.cells[n];
            assert!(c.col < 2, "west cell sees east cell {c:?}");
        }
        let east = report.cell_at(4, 1).unwrap();
        for &n in &east.visible_neighbors {
            assert!(report.cells[n].col > 2);
        }
        assert_eq!(report.wall_count, 1);
    }

    #[test]
    fn vga_bent_corridor_differentiates_cells() {
        // Horizontal wall with a gap at the east end: the south-west
        // corner is deep, the gap cell bridges the two halves.
        let walls = vec![Curve::line(
            Vec3::new(0.0, 6.0, 0.0),
            Vec3::new(9.0, 6.0, 0.0),
        )];
        let report = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(12.0, 12.0, 0.0),
            6,
            6,
            &walls,
        );
        assert!(report.free_cell_count > 0);
        assert!(report.free_cell_count < report.cell_count);
        let sw = report.cell_at(0, 0).unwrap();
        let gap = report.cell_at(5, 2).unwrap();
        assert!(!sw.is_obstacle && !gap.is_obstacle);
        assert!(
            gap.integration >= sw.integration,
            "gap {} should be at least as integrated as SW {}",
            gap.integration,
            sw.integration
        );
        assert!(
            report.mean_depth > 1.0,
            "partitioned plan must have depth > 1, got {}",
            report.mean_depth
        );
        let min_clustering = report
            .free_cells()
            .map(|c| c.clustering_coefficient)
            .fold(1.0f64, f64::min);
        assert!(min_clustering < 1.0, "clustering {min_clustering}");
        assert!(report.mean_through_vision > 0.0);
        assert!(report.intelligibility_r2 >= 0.0 && report.intelligibility_r2 <= 1.0);
        assert!(report.mean_integration > 0.0);
        assert!(report.max_integration >= report.mean_integration);
    }

    #[test]
    fn vga_metrics_are_bounded_and_finite() {
        let walls = vec![rect_wall(4.0, 4.0, 8.0, 8.0)];
        let report = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(12.0, 12.0, 0.0),
            6,
            6,
            &walls,
        );
        for cell in report.free_cells() {
            assert!(cell.mean_depth.is_finite() && cell.mean_depth >= 0.0);
            assert!((0.0..=1.0).contains(&cell.relative_asymmetry));
            assert!(cell.integration.is_finite() && cell.integration >= 0.0);
            assert!((0.0..=1.0).contains(&cell.clustering_coefficient));
            assert!(cell.through_vision.is_finite() && cell.through_vision >= 0.0);
            approx(cell.visual_integration, cell.integration);
        }
        assert!(report.intelligibility_r >= -1.0 && report.intelligibility_r <= 1.0);
    }

    #[test]
    fn vga_sanitizes_invalid_bounds_and_grid() {
        let report = compute_vga_analysis(
            Vec3::new(10.0, 10.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            0,
            0,
            &[],
        );
        assert_eq!(report.cell_count, 1);
        assert!(report.bounds_max.x > report.bounds_min.x);
        assert!(report.mean_integration.is_finite());
        let tiny = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            4,
            4,
            &[],
        );
        assert_eq!(tiny.cell_count, 16);
        assert_eq!(tiny.free_cell_count, 16);
    }

    #[test]
    fn vga_segment_and_xy_entry_points_agree() {
        let by_curve = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 6.0, 0.0),
            5,
            3,
            &[Curve::line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 6.0, 0.0))],
        );
        let by_segment = compute_vga_analysis_with_segments(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 6.0, 0.0),
            5,
            3,
            &[(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 6.0, 0.0))],
        );
        assert_eq!(by_curve.free_cell_count, by_segment.free_cell_count);
        approx(by_curve.mean_integration, by_segment.mean_integration);
        approx(by_curve.mean_connectivity, by_segment.mean_connectivity);
    }

    #[test]
    fn cell_at_bounds() {
        let report = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4.0, 4.0, 0.0),
            2,
            2,
            &[],
        );
        assert!(report.cell_at(1, 1).is_some());
        assert!(report.cell_at(2, 0).is_none());
        assert!(report.cell_at(0, 2).is_none());
        approx(report.cell_at(0, 0).unwrap().position.x, 1.0);
        approx(report.cell_at(1, 1).unwrap().position.y, 3.0);
    }

    #[test]
    fn axial_cross_lines() {
        let lines = vec![
            Curve::line(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            Curve::line(Vec3::new(-5.0, -10.0, 0.0), Vec3::new(-5.0, 10.0, 0.0)),
            Curve::line(Vec3::new(5.0, -10.0, 0.0), Vec3::new(5.0, 10.0, 0.0)),
        ];
        let report = compute_axial_analysis(&lines);
        assert_eq!(report.line_count, 3);
        assert_eq!(report.lines[0].connectivity, 2);
        assert_eq!(report.lines[1].connectivity, 1);
        assert_eq!(report.lines[2].connectivity, 1);
        assert!(
            report.lines[0].integration > report.lines[1].integration,
            "{:?}",
            report.lines
        );
        assert_eq!(report.most_connected_line, Some(0));
        assert_eq!(report.most_integrated_line, Some(0));
        approx(report.lines[0].length, 20.0);
        approx(report.total_length, 60.0);
        assert!(report.intelligibility_r2 >= 0.0 && report.intelligibility_r2 <= 1.0);
    }

    #[test]
    fn axial_parallel_lines_are_isolated() {
        let lines = vec![
            Curve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            Curve::line(Vec3::new(0.0, 5.0, 0.0), Vec3::new(10.0, 5.0, 0.0)),
            Curve::line(Vec3::new(0.0, 9.0, 0.0), Vec3::new(10.0, 9.0, 0.0)),
        ];
        let report = compute_axial_analysis(&lines);
        assert_eq!(report.line_count, 3);
        assert!(report.lines.iter().all(|l| l.connectivity == 0));
        assert!(report.lines.iter().all(|l| l.integration == 0.0));
        approx(report.mean_connectivity, 0.0);
        approx(report.mean_integration, 0.0);
        approx(report.intelligibility_r2, 0.0);
    }

    #[test]
    fn axial_empty_and_struct_input() {
        let empty = compute_axial_analysis(&[]);
        assert_eq!(empty.line_count, 0);
        assert_eq!(empty.most_integrated_line, None);
        approx(empty.mean_integration, 0.0);
        assert!(empty.intelligibility_r2.is_finite());

        let curves = vec![
            Curve::line(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            Curve::line(Vec3::new(0.0, -10.0, 0.0), Vec3::new(0.0, 10.0, 0.0)),
        ];
        let structs = vec![
            AxialLine::new(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)),
            AxialLine::new(Vec3::new(0.0, -10.0, 0.0), Vec3::new(0.0, 10.0, 0.0)).with_id(7),
        ];
        let a = compute_axial_analysis(&curves);
        let b = compute_axial_analysis_lines(&structs);
        assert_eq!(a.line_count, b.line_count);
        approx(a.mean_connectivity, b.mean_connectivity);
        approx(a.mean_integration, b.mean_integration);
        // Two intersecting lines: each reaches the other in one step.
        assert_eq!(a.lines[0].connectivity, 1);
        approx(a.lines[0].mean_depth, 1.0);
        assert_eq!(b.lines[1].id, 1);
    }

    #[test]
    fn axial_grid_intelligibility_is_bounded() {
        // A small street-grid of axial lines with varied connectivity.
        let mut lines = Vec::new();
        for i in 0..4 {
            let y = i as f64 * 10.0;
            lines.push(Curve::line(
                Vec3::new(0.0, y, 0.0),
                Vec3::new(30.0, y, 0.0),
            ));
            let x = i as f64 * 10.0;
            lines.push(Curve::line(
                Vec3::new(x, 0.0, 0.0),
                Vec3::new(x, 30.0, 0.0),
            ));
        }
        // One dangling line touching only the first horizontal.
        lines.push(Curve::line(
            Vec3::new(5.0, -8.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
        ));
        let report = compute_axial_analysis(&lines);
        assert_eq!(report.line_count, 9);
        // Grid lines each meet 4 cross lines; the first horizontal
        // additionally meets the dangling line at (5, 0).
        assert_eq!(report.max_connectivity, 5);
        assert!(report.mean_integration > 0.0);
        assert!((0.0..=1.0).contains(&report.intelligibility_r2));
        assert!(report.most_integrated_line.is_some());
        assert!(report.least_integrated_line.is_some());
    }

    #[test]
    fn agents_are_deterministic_and_sized() {
        let walls = vec![Curve::line(
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(5.0, 6.0, 0.0),
        )];
        let vga = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 6.0, 0.0),
            5,
            3,
            &walls,
        );
        let a = simulate_space_syntax_agents(&vga, 12, 5, 42);
        let b = simulate_space_syntax_agents(&vga, 12, 5, 42);
        assert_eq!(a.len(), 5);
        assert_eq!(a, b);
        for curve in &a {
            assert_eq!(curve.points.len(), 13);
            assert!(!curve.closed);
        }
        let other = simulate_space_syntax_agents(&vga, 12, 5, 7);
        assert_ne!(a, other);
    }

    #[test]
    fn agents_stay_on_free_cells() {
        let walls = vec![rect_wall(4.0, 4.0, 8.0, 8.0)];
        let vga = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(12.0, 12.0, 0.0),
            6,
            6,
            &walls,
        );
        let free_positions: Vec<Vec3> = vga
            .free_cells()
            .map(|c| c.position)
            .collect();
        let walks = simulate_space_syntax_agents(&vga, 30, 8, 99);
        assert_eq!(walks.len(), 8);
        for walk in &walks {
            assert_eq!(walk.points.len(), 31);
            for p in &walk.points {
                assert!(
                    free_positions.iter().any(|f| f.distance(*p) < 1e-9),
                    "agent point {p:?} is not a free cell centre"
                );
            }
        }
    }

    #[test]
    fn agents_edge_cases() {
        let vga = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4.0, 4.0, 0.0),
            2,
            2,
            &[],
        );
        assert!(simulate_space_syntax_agents(&vga, 5, 0, 1).is_empty());
        let still = simulate_space_syntax_agents(&vga, 0, 3, 1);
        assert_eq!(still.len(), 3);
        assert!(still.iter().all(|c| c.points.len() == 1));
        // Every cell obstructed: a wall through all centres.
        let blocked = compute_vga_analysis(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(6.0, 2.0, 0.0),
            3,
            1,
            &[Curve::line(Vec3::new(0.0, 1.0, 0.0), Vec3::new(6.0, 1.0, 0.0))],
        );
        assert_eq!(blocked.free_cell_count, 0);
        assert!(simulate_space_syntax_agents(&blocked, 5, 4, 1).is_empty());
    }

    #[test]
    fn floorplan_basic_counts_and_certification() {
        let plan = generate_commercial_floorplan(100.0, 70.0, 3, 0.18, 24);
        assert_eq!(plan.shop_count, 24);
        assert_eq!(plan.target_shop_count, 24);
        assert_eq!(plan.anchor_count, 3);
        assert_eq!(plan.actual_anchor_count, 3);
        assert_eq!(plan.anchors.len(), 3);
        assert_eq!(plan.inline_shops.len(), 21);
        assert!(plan.anchors.iter().all(|s| s.is_anchor));
        assert!(plan.atrium.area > 0.0);
        assert!(plan.actual_atrium_ratio > 0.05 && plan.actual_atrium_ratio <= 0.6);
        approx(plan.atrium.ratio, plan.actual_atrium_ratio);
        assert!(!plan.wall_curves.is_empty());
        assert!(plan.walls_mesh.triangle_count() > 0);
        assert!(plan.floor_mesh.triangle_count() >= 12);
        assert!(plan.mesh.triangle_count() > 0);
        assert!(plan.vga_report.cell_count > 0);
        assert!(plan.vga_mean_integration > 0.0);
        approx(plan.mean_integration, plan.vga_mean_integration);
        assert!((0.0..=1.0).contains(&plan.vga_intelligibility_r2));
        approx(plan.intelligibility_r2, plan.vga_intelligibility_r2);
        assert!(!plan.corridor_curves.is_empty());
        assert!(plan.corridor_width > 0.0);
    }

    #[test]
    fn floorplan_shops_and_walls_within_plate() {
        let plan = generate_commercial_floorplan(90.0, 60.0, 4, 0.2, 28);
        for shop in &plan.shops {
            assert!(shop.center.x > 0.0 && shop.center.x < 90.0, "{shop:?}");
            assert!(shop.center.y > 0.0 && shop.center.y < 60.0, "{shop:?}");
            assert!(shop.width > 0.0 && shop.depth > 0.0 && shop.area > 0.0);
            approx(shop.frontage, shop.width);
            approx(shop.area, shop.width * shop.depth);
            let n = shop.front_normal.length();
            approx(n, 1.0);
        }
        assert!(plan.total_shop_area > 0.0);
        assert!(plan.total_shop_area < plan.gross_area);
        for curve in &plan.wall_curves {
            for p in &curve.points {
                assert!(p.x >= -1e-6 && p.x <= 90.0 + 1e-6, "{p:?}");
                assert!(p.y >= -1e-6 && p.y <= 60.0 + 1e-6, "{p:?}");
            }
        }
        let walls_box = plan.walls_mesh.bounding_box();
        assert!(walls_box.max.z > 3.0 && walls_box.max.z <= 5.0, "{walls_box:?}");
        let floor_box = plan.floor_mesh.bounding_box();
        approx(floor_box.max.x, 90.0);
        approx(floor_box.max.y, 60.0);
        assert!(floor_box.max.z <= 0.2);
    }

    #[test]
    fn floorplan_atrium_ratio_scales_area() {
        let small = generate_commercial_floorplan(100.0, 80.0, 2, 0.05, 20);
        let big = generate_commercial_floorplan(100.0, 80.0, 2, 0.35, 20);
        assert!(big.atrium.area > small.atrium.area * 1.5, "{} vs {}", big.atrium.area, small.atrium.area);
        assert!(big.actual_atrium_ratio > small.actual_atrium_ratio);
        approx(small.atrium_area, small.atrium.width * small.atrium.depth);
        assert!(small.atrium.center.x > small.atrium.bounds_min.x);
        assert!(small.atrium.bounds_max.x <= 100.0);
        assert!(small.atrium.bounds_max.y <= 80.0);
    }

    #[test]
    fn floorplan_zero_atrium_ratio_has_no_atrium_plate() {
        let plan = generate_commercial_floorplan(80.0, 60.0, 2, 0.0, 16);
        approx(plan.actual_atrium_ratio, 0.0);
        approx(plan.atrium.area, 0.0);
        assert_eq!(plan.shop_count, 16);
        assert!(plan.vga_mean_integration > 0.0);
    }

    #[test]
    fn floorplan_is_deterministic() {
        let a = generate_commercial_floorplan(84.0, 56.0, 3, 0.16, 22);
        let b = generate_commercial_floorplan(84.0, 56.0, 3, 0.16, 22);
        assert_eq!(a.shops.len(), b.shops.len());
        assert_eq!(a.vga_mean_integration, b.vga_mean_integration);
        assert_eq!(a.vga_intelligibility_r2, b.vga_intelligibility_r2);
        for (x, y) in a.shops.iter().zip(&b.shops) {
            assert_eq!(x.center, y.center);
            assert_eq!(x.area, y.area);
        }
        assert_eq!(a.walls_mesh.triangle_count(), b.walls_mesh.triangle_count());
    }

    #[test]
    fn floorplan_sanitizes_invalid_inputs() {
        let plan = generate_commercial_floorplan(0.0, -5.0, 500, 2.0, 0);
        assert!(plan.width >= 12.0 && plan.depth >= 12.0);
        assert!(plan.shop_count >= plan.anchor_count);
        assert!(plan.anchor_count <= 32);
        assert!(plan.target_atrium_ratio <= 0.6);
        assert!(plan.vga_mean_integration.is_finite());
        assert!(plan.vga_intelligibility_r2.is_finite());
        assert!(plan.walls_mesh.triangle_count() > 0);
        // More anchors requested than shops: the shop total rises.
        let raised = generate_commercial_floorplan(100.0, 70.0, 10, 0.15, 4);
        assert_eq!(raised.anchor_count, 10);
        assert_eq!(raised.shop_count, 10);
    }

    #[test]
    fn floorplan_agents_walk_the_generated_plan() {
        let plan = generate_commercial_floorplan(80.0, 60.0, 2, 0.2, 18);
        let walks = simulate_space_syntax_agents(&plan.vga_report, 20, 4, 5);
        assert_eq!(walks.len(), 4);
        for walk in &walks {
            assert_eq!(walk.points.len(), 21);
            for p in &walk.points {
                assert!(p.x >= 0.0 && p.x <= 80.0 && p.y >= 0.0 && p.y <= 60.0);
            }
        }
    }

    #[test]
    fn floorplan_heatmap_mesh_has_colors_and_metadata() {
        let plan = generate_commercial_floorplan(100.0, 70.0, 3, 0.18, 24);
        let heatmap = &plan.heatmap_mesh;
        assert_eq!(heatmap.name, "VGA_Integration_Heatmap");
        assert_eq!(heatmap.layer, "SpaceSyntax::Heatmap");
        assert!(!heatmap.positions.is_empty());
        assert_eq!(heatmap.vertex_colors.len(), heatmap.positions.len());
        assert!(heatmap.positions.iter().all(|p| ((p[2] as f64) - 0.06).abs() < 1e-6));
        let meta = heatmap.heatmap_meta.as_ref().expect("heatmap metadata");
        assert_eq!(meta.title, "VGA Integration [HH]");
        assert_eq!(meta.unit, "HH");
        assert_eq!(meta.palette, "depthmapx");
        assert!(meta.min_value.is_finite() && meta.max_value.is_finite());
        assert!(meta.min_value <= meta.max_value);
    }

    #[test]
    fn floorplan_heatmap_quad_per_free_cell_with_varied_colors() {
        let plan = generate_commercial_floorplan(100.0, 70.0, 3, 0.18, 24);
        let free_cells = plan.vga_report.free_cells().count();
        assert!(free_cells > 0);
        assert_eq!(plan.heatmap_mesh.positions.len(), free_cells * 4);
        assert!(plan.heatmap_mesh.vertex_colors.len() > 1);
        let distinct: std::collections::HashSet<[u8; 3]> =
            plan.heatmap_mesh.vertex_colors.iter().copied().collect();
        assert!(distinct.len() > 1, "integration heatmap should vary: {distinct:?}");
    }

    #[test]
    fn floorplan_heatmap_meta_range_matches_free_cell_integration() {
        let plan = generate_commercial_floorplan(90.0, 64.0, 2, 0.15, 20);
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for cell in plan.vga_report.free_cells() {
            min = min.min(cell.integration);
            max = max.max(cell.integration);
        }
        let meta = plan.heatmap_mesh.heatmap_meta.as_ref().expect("heatmap metadata");
        assert_eq!(meta.palette, "depthmapx");
        approx(meta.min_value, min);
        approx(meta.max_value, max);
    }
}
