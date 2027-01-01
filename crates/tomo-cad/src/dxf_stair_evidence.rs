//! Read-only hypotheses about authored stair-flight geometry.
use crate::dxf_architectural_evidence::{ArchitecturalLabel, ArchitecturalLine};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

type Point = [f64; 3];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StairFlightEvidence {
    pub tread_lines: Vec<usize>,
    /// Number of distinct source tread strokes, not a 3D riser count.
    pub tread_count: usize,
    pub tread_spacing_m: f64,
    pub width_m: f64,
    /// Ordered XY envelope of all observed tread endpoints in the flight frame.
    pub footprint_m: [Point; 4],
    pub run_direction: Option<Point>,
    pub break_lines: Vec<usize>,
    pub start_end_lines: [usize; 2],
    pub landing_boundaries: Vec<StairLandingEvidence>,
    pub arrow: Option<StairArrowEvidence>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StairArrowEvidence {
    pub shaft_line: usize,
    pub head_lines: [usize; 2],
    pub direction_label: Option<usize>,
    pub level_direction: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StairLandingEvidence {
    pub beside_tread_line: usize,
    pub transverse_boundary_line: usize,
    pub joining_boundary_lines: Vec<usize>,
}

const MIN_TREAD: f64 = 0.22;
const MAX_TREAD: f64 = 0.38;
const ANGLE_BUCKETS: i64 = 160;
const ANGLE_STEP: f64 = std::f64::consts::PI / ANGLE_BUCKETS as f64;

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn xy_dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn perp(p: Point) -> Point {
    [-p[1], p[0], 0.0]
}

fn midpoint([a, b]: [Point; 2]) -> Point {
    std::array::from_fn(|i| 0.5 * a[i] + 0.5 * b[i])
}

#[derive(Clone, Copy)]
struct Segment {
    points: [Point; 2],
    center: Point,
    unit: Point,
    width: f64,
}

impl Segment {
    fn from_points(points: [Point; 2], tol: f64) -> Option<Self> {
        if !points.iter().flatten().all(|v| v.is_finite()) {
            return None;
        }
        let [dx, dy, dz] = sub(points[1], points[0]);
        let width = dx.hypot(dy);
        (width.is_finite() && width > tol && dz.abs() <= tol).then(|| Self {
            points,
            center: midpoint(points),
            unit: [dx / width, dy / width, 0.0],
            width,
        })
    }

    fn oriented_ends(self, reference: Point) -> [Point; 2] {
        let [a, b] = self.points;
        if xy_dot(self.unit, reference) >= 0.0 {
            [a, b]
        } else {
            [b, a]
        }
    }
}

fn quantize(value: f64, step: f64) -> i64 {
    (value / step).floor() as i64
}

fn angle_bucket(unit: Point) -> i64 {
    ((unit[1].atan2(unit[0]).rem_euclid(std::f64::consts::PI) / ANGLE_STEP).floor() as i64)
        .rem_euclid(ANGLE_BUCKETS)
}

fn bucket_frame(bucket: i64) -> (Point, Point) {
    let (s, c) = ((bucket as f64 + 0.5) * ANGLE_STEP).sin_cos();
    ([c, s, 0.0], [-s, c, 0.0])
}

type WidthAndElevation = [i64; 2];
type AcrossRows = HashMap<i64, Vec<Station>>;

struct AngleBand {
    across: Point,
    run: Point,
    rows: HashMap<WidthAndElevation, AcrossRows>,
}

#[derive(Clone, Copy)]
struct Station {
    along: f64,
    row: usize,
}

/// Work in narrow local bands of direction, length, elevation and transverse
/// coordinate. A sorted run-coordinate range query never compares unrelated
/// lines; sub-tolerance station duplicates in one band use the first row.
/// In particular, coincident exported strokes cannot generate all-pairs work.
struct Stations {
    angles: Vec<AngleBand>,
    side_step: f64,
    dimension_step: f64,
    station_step: f64,
}

impl Stations {
    fn new(segments: &[Option<Segment>], tol: f64) -> Self {
        let quantization_floor = 1e-9;
        let mut index = Self {
            angles: (0..ANGLE_BUCKETS)
                .map(|i| {
                    let (across, run) = bucket_frame(i);
                    AngleBand {
                        across,
                        run,
                        rows: HashMap::new(),
                    }
                })
                .collect(),
            side_step: 2.0 * tol + 0.005,
            dimension_step: 2.0 * tol.max(quantization_floor),
            station_step: 0.5 * tol.max(quantization_floor),
        };
        for (row, segment) in segments.iter().enumerate() {
            let Some(segment) = segment else { continue };
            // Individual strokes shorter than a tread depth cannot establish
            // a stair-width witness (but remain available as arrowhead cues).
            if segment.width < MIN_TREAD {
                continue;
            }
            let angle = &mut index.angles[angle_bucket(segment.unit) as usize];
            let key = [
                quantize(segment.width, index.dimension_step),
                quantize(segment.center[2], index.dimension_step),
            ];
            let across = quantize(xy_dot(segment.center, angle.across), index.side_step);
            angle
                .rows
                .entry(key)
                .or_default()
                .entry(across)
                .or_default()
                .push(Station {
                    along: xy_dot(segment.center, angle.run),
                    row,
                });
        }
        for band in index
            .angles
            .iter_mut()
            .flat_map(|a| a.rows.values_mut())
            .flat_map(|r| r.values_mut())
        {
            band.sort_unstable_by(|a, b| {
                let k = |s: &Station| quantize(s.along, index.station_step);
                (k(a), a.row).cmp(&(k(b), b.row))
            });
            band.dedup_by_key(|s| quantize(s.along, index.station_step));
        }
        index
    }

    fn neighbors(
        &self,
        row: usize,
        segment: Segment,
        segments: &[Option<Segment>],
        tol: f64,
    ) -> [Option<usize>; 2] {
        let angle = angle_bucket(segment.unit);
        let normal = perp(segment.unit);
        let dim = |v| quantize(v, self.dimension_step);
        let same_parallel = |other: Segment| {
            let [a, b] = segment.points;
            let [c, d] = other.oriented_ends(segment.unit);
            let matching = [sub(c, a), sub(d, b)];
            matching
                .iter()
                .all(|v| xy_dot(*v, segment.unit).abs() <= 2.0 * tol && v[2].abs() <= 2.0 * tol)
                && (xy_dot(matching[0], normal) - xy_dot(matching[1], normal)).abs() <= 2.0 * tol
        };
        let mut best: [Option<(f64, usize)>; 2] = [None, None];
        // Narrow angular buckets are only an index. The final tests use
        // original unquantized relative geometry. Search enough buckets for
        // what two independently drafted short tread endpoints can differ.
        let angle_search = (2.0 * tol / segment.width / ANGLE_STEP).ceil() as i64 + 1;
        for n in -angle_search..=angle_search {
            let axis = &self.angles[(angle + n).rem_euclid(ANGLE_BUCKETS) as usize];
            if axis.rows.is_empty() {
                continue;
            }
            let mid = xy_dot(segment.center, axis.run);
            let across_mid = xy_dot(segment.center, axis.across);
            let pad = 2.0 * tol + MAX_TREAD * xy_dot(normal, axis.across).abs();
            let z = segment.center[2];
            for l in dim(segment.width - 3.0 * tol)..=dim(segment.width + 3.0 * tol) {
                for z_bin in dim(z - 2.0 * tol)..=dim(z + 2.0 * tol) {
                    let Some(lanes) = axis.rows.get(&[l, z_bin]) else {
                        continue;
                    };
                    for x in quantize(across_mid - pad, self.side_step)
                        ..=quantize(across_mid + pad, self.side_step)
                    {
                        let Some(band) = lanes.get(&x) else { continue };
                        let near = MIN_TREAD - 2.0 * tol;
                        let far = MAX_TREAD + 2.0 * tol;
                        for (a, b) in [(mid - far, mid - near), (mid + near, mid + far)] {
                            let low = band.partition_point(|s| s.along < a);
                            let high = band.partition_point(|s| s.along <= b);
                            for s in &band[low..high] {
                                if s.row == row {
                                    continue;
                                }
                                let Some(other) = segments[s.row] else {
                                    continue;
                                };
                                let step = xy_dot(sub(other.center, segment.center), normal);
                                let distance = step.abs();
                                if !(MIN_TREAD - tol..=MAX_TREAD + tol).contains(&distance) {
                                    continue;
                                }
                                let side = usize::from(step > 0.0);
                                let expected = (distance, s.row);
                                if best[side].is_none_or(|b| expected < b) && same_parallel(other) {
                                    best[side] = Some(expected);
                                }
                            }
                        }
                    }
                }
            }
        }
        best.map(|p| p.map(|(_, i)| i))
    }

    fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.angles
            .iter()
            .flat_map(|a| a.rows.values())
            .flat_map(|r| r.values())
            .flatten()
            .map(|s| s.row)
    }
}

fn regular_runs(segments: &[Option<Segment>], tol: f64) -> Vec<Vec<usize>> {
    let index = Stations::new(segments, tol);
    let mut neighbors = vec![[None; 2]; segments.len()];
    // Only retained station rows may participate. Equal geometry exported
    // repeatedly should not count as distinct treads.
    for row in index.rows() {
        if let Some(segment) = segments[row] {
            neighbors[row] = index.neighbors(row, segment, segments, tol);
        }
    }
    for i in 0..neighbors.len() {
        for k in 0..2 {
            if let Some(j) = neighbors[i][k] {
                if !neighbors[j].contains(&Some(i)) {
                    neighbors[i][k] = None;
                }
            }
        }
    }
    let mut visited = vec![false; segments.len()];
    let mut runs = Vec::new();
    for i in 0..neighbors.len() {
        if visited[i] || neighbors[i].iter().flatten().count() != 1 {
            continue;
        }
        let mut path = vec![i];
        visited[i] = true;
        while let Some(j) = path.last().and_then(|&last| {
            neighbors[last]
                .iter()
                .flatten()
                .copied()
                .find(|&j| !visited[j])
        }) {
            path.push(j);
            visited[j] = true;
        }
        let step = |a: usize, b: usize| -> Option<f64> {
            let (u, v) = (segments[a]?, segments[b]?);
            Some(xy_dot(sub(v.center, u.center), perp(u.unit)).abs())
        };
        let mut start = 0;
        while start + 3 < path.len() {
            let Some(pitch) = step(path[start], path[start + 1]) else {
                break;
            };
            let mut end = start + 1;
            while end + 1 < path.len()
                && step(path[end], path[end + 1]).is_some_and(|d| (d - pitch).abs() <= 2.0 * tol)
            {
                end += 1;
            }
            if end - start >= 3 {
                runs.push(path[start..=end].to_vec());
                start = end;
            } else {
                start += 1;
            }
        }
    }
    runs
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: Point,
    hi: Point,
}

impl Bounds {
    fn from_points([a, b]: [Point; 2]) -> Self {
        Self {
            lo: std::array::from_fn(|i| a[i].min(b[i])),
            hi: std::array::from_fn(|i| a[i].max(b[i])),
        }
    }

    fn union(self, b: Self) -> Self {
        Self {
            lo: std::array::from_fn(|i| self.lo[i].min(b.lo[i])),
            hi: std::array::from_fn(|i| self.hi[i].max(b.hi[i])),
        }
    }

    fn intersects(self, b: Self) -> bool {
        (0..3).all(|i| self.lo[i] <= b.hi[i] && self.hi[i] >= b.lo[i])
    }

    fn expanded(self, xy: f64, z: f64) -> Self {
        let pad = [xy, xy, z];
        Self {
            lo: std::array::from_fn(|i| self.lo[i] - pad[i]),
            hi: std::array::from_fn(|i| self.hi[i] + pad[i]),
        }
    }
}

struct SpatialIndex {
    entries: Vec<(usize, Bounds)>,
    nodes: Vec<SpatialNode>,
}

struct SpatialNode {
    bounds: Bounds,
    start: usize,
    end: usize,
    children: Option<[usize; 2]>,
}

impl SpatialIndex {
    fn new(entries: impl Iterator<Item = (usize, Bounds)>) -> Self {
        let mut index = Self {
            entries: entries.collect(),
            nodes: Vec::new(),
        };
        index.build(0, index.entries.len());
        index
    }

    fn build(&mut self, start: usize, end: usize) -> Option<usize> {
        let entries = self.entries.get_mut(start..end)?;
        let bounds = entries.iter().map(|(_, r)| *r).reduce(Bounds::union)?;
        let node = self.nodes.len();
        self.nodes.push(SpatialNode {
            bounds,
            start,
            end,
            children: None,
        });
        if entries.len() > 16 {
            let [x, y, z] = sub(bounds.hi, bounds.lo);
            let axis = if z > x.max(y) { 2 } else { usize::from(y > x) };
            let mid = entries.len() / 2;
            entries.select_nth_unstable_by(mid, |a, b| {
                let center = |r: &Bounds| 0.5 * r.lo[axis] + 0.5 * r.hi[axis];
                center(&a.1)
                    .total_cmp(&center(&b.1))
                    .then_with(|| a.0.cmp(&b.0))
            });
            let split = start + mid;
            if let (Some(a), Some(b)) = (self.build(start, split), self.build(split, end)) {
                self.nodes[node].children = Some([a, b]);
            }
        }
        Some(node)
    }

    fn query(&self, bounds: Bounds) -> Vec<usize> {
        fn visit(index: &SpatialIndex, id: usize, bounds: Bounds, out: &mut Vec<usize>) {
            let Some(node) = index.nodes.get(id) else {
                return;
            };
            if !node.bounds.intersects(bounds) {
                return;
            }
            if let Some([a, b]) = node.children {
                visit(index, a, bounds, out);
                visit(index, b, bounds, out);
            } else {
                out.extend(
                    index.entries[node.start..node.end]
                        .iter()
                        .filter_map(|(i, b)| b.intersects(bounds).then_some(*i)),
                );
            }
        }
        let mut hits = Vec::new();
        visit(self, 0, bounds, &mut hits);
        hits.sort_unstable();
        hits
    }
}

#[derive(Clone, Copy)]
struct FlightFrame {
    origin: Point,
    across: Point,
    run: Point,
    length: f64,
    width: f64,
}

impl FlightFrame {
    fn project(self, p: Point) -> Point {
        let q = sub(p, self.origin);
        [xy_dot(q, self.across), xy_dot(q, self.run), q[2]]
    }

    fn world(self, x: f64, y: f64) -> Point {
        std::array::from_fn(|i| self.origin[i] + x * self.across[i] + y * self.run[i])
    }
}

#[derive(Clone, Copy)]
struct Cue {
    row: usize,
    local: [Point; 2],
    world: [Point; 2],
}

fn planar_near(a: Point, b: Point, tol: f64) -> bool {
    let d = sub(a, b);
    d[0].hypot(d[1]) <= tol && d[2].abs() <= tol
}

fn near_ends<'a>(
    cues: &'a [Cue],
    at: Point,
    anchor: (i64, i64),
    cells: &'a HashMap<(i64, i64), Vec<(usize, usize)>>,
    tol: f64,
) -> impl Iterator<Item = (&'a Cue, usize)> {
    let (x, y) = anchor;
    (-1..=1)
        .flat_map(move |i| (-1..=1).map(move |j| (x.saturating_add(i), y.saturating_add(j))))
        .flat_map(|key| cells.get(&key).into_iter().flatten())
        .filter_map(move |&(i, tip)| {
            let cue = &cues[i];
            planar_near(cue.local[tip], at, tol).then_some((cue, tip))
        })
}

fn label_direction(text: &str) -> Option<&'static str> {
    let abbreviation = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '↑' | '↓'));
    if abbreviation.eq_ignore_ascii_case("UP") || matches!(abbreviation, "上" | "向上" | "上行")
    {
        Some("up")
    } else if abbreviation.eq_ignore_ascii_case("DN")
        || abbreviation.eq_ignore_ascii_case("DOWN")
        || matches!(abbreviation, "下" | "向下" | "下行")
    {
        Some("down")
    } else {
        None
    }
}

fn arrow(
    cues: &[Cue],
    ends: &HashMap<(i64, i64), Vec<(usize, usize)>>,
    labels: &[ArchitecturalLabel],
    label_index: &SpatialIndex,
    frame: FlightFrame,
    tol: f64,
) -> Option<(StairArrowEvidence, Point, bool)> {
    let near = 2.0 * tol;
    let cell = near.max(1e-9);
    let mut best: Option<(f64, usize, [usize; 2], Point, Point, bool)> = None;
    let mut directions = [false; 2];
    for cue in cues {
        let [a, b] = cue.local;
        let [dx, dy, _] = sub(b, a);
        let span = dy.abs();
        if span < 0.2
            || dx.abs() > near.max(0.04 * span)
            || ![a, b].iter().all(|p| {
                p[0].abs() <= frame.width * 0.4 && (-0.15..=frame.length + 0.15).contains(&p[1])
            })
        {
            continue;
        }
        for i in 0..2 {
            let tip = cue.local[i];
            let source = cue.local[1 - i];
            let sign = (tip[1] - source[1]).signum();
            let anchor = (quantize(tip[0], cell), quantize(tip[1], cell));
            // The two independent wings must share the tip, lie behind the
            // shaft, and be on opposite sides. Pick the nearest fitted wing
            // on either side; no all-pairs combinatoric search.
            let mut wings: [Option<(f64, usize)>; 2] = [None, None];
            for (head, end) in near_ends(cues, tip, anchor, ends, near) {
                if head.row == cue.row {
                    continue;
                }
                let v = sub(head.local[1 - end], tip);
                let backward = -v[1] * sign;
                let lateral = v[0].abs();
                let leg = backward.hypot(lateral);
                if !(0.025..=0.45).contains(&leg)
                    || backward < 0.012
                    || lateral < 0.012
                    || lateral > 4.0 * backward
                    || backward > 4.0 * lateral
                {
                    continue;
                }
                let side = usize::from(v[0] > 0.0);
                let score = (leg, head.row);
                if wings[side].is_none_or(|w| score < w) {
                    wings[side] = Some(score);
                }
            }
            let [Some((a, j)), Some((b, k))] = wings else {
                continue;
            };
            if a.max(b) > 2.0 * a.min(b) {
                continue;
            }
            let mut head = [j, k];
            head.sort_unstable();
            let d = sub(cue.world[i], cue.world[1 - i]);
            let m = d[0].hypot(d[1]);
            let v = [d[0] / m, d[1] / m, 0.0];
            let forward = sign > 0.0;
            directions[usize::from(forward)] = true;
            if best.as_ref().is_none_or(|(length, row, ..)| {
                span > *length || (span == *length && cue.row < *row)
            }) {
                best = Some((span, cue.row, head, v, cue.world[i], forward));
            }
        }
    }
    if directions == [true, true] {
        return None;
    }
    let (_, shaft_line, head_lines, vector, tip, forward) = best?;
    let radius = 0.35;
    let nearest = label_index
        .query(Bounds::from_points([tip, tip]).expanded(radius, near))
        .into_iter()
        .filter_map(|row| {
            let label = &labels[row];
            let direction = label_direction(&label.display_text)?;
            let d = sub(label.anchor_m, tip);
            let distance = d[0].hypot(d[1]);
            (distance <= radius && d[2].abs() <= near).then_some((distance, row, direction))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Some((
        StairArrowEvidence {
            shaft_line,
            head_lines,
            direction_label: nearest.map(|(_, i, _)| i),
            level_direction: nearest.map(|(_, _, direction)| direction),
        },
        vector,
        forward,
    ))
}

fn breaks(cues: &[Cue], frame: FlightFrame, tol: f64) -> Vec<usize> {
    let pad = 2.0 * tol;
    let cell = pad.max(1e-9);
    let half = 0.5 * frame.width;
    let mut edges = Vec::new();
    let mut vertices: HashMap<_, Vec<(usize, usize)>> = HashMap::new();
    for cue in cues {
        let [a, b] = cue.local;
        let [dx, dy, _] = sub(b, a);
        if dx.abs() < 0.025
            || dy.abs() < 0.015
            || dy.abs() > dx.abs() * 3.0
            || ![a, b]
                .iter()
                .all(|p| p[0].abs() <= half + 0.2 && p[1] >= -pad && p[1] <= frame.length + pad)
        {
            continue;
        }
        let id = edges.len();
        edges.push(*cue);
        for (k, p) in [a, b].into_iter().enumerate() {
            let key = (quantize(p[0], cell), quantize(p[1], cell));
            vertices.entry(key).or_default().push((id, k));
        }
    }
    let mut seen = vec![false; edges.len()];
    let mut found = Vec::new();
    for i in 0..edges.len() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let mut pending = vec![i];
        let mut component = Vec::new();
        let (mut x_min, mut x_max) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut y_min, mut y_max) = (x_min, x_max);
        while let Some(j) = pending.pop() {
            let edge = edges[j];
            component.push(edge.row);
            for p in edge.local {
                x_min = x_min.min(p[0]);
                x_max = x_max.max(p[0]);
                y_min = y_min.min(p[1]);
                y_max = y_max.max(p[1]);
                let key = (quantize(p[0], cell), quantize(p[1], cell));
                for (x, y) in (-1i64..=1).flat_map(|x| (-1i64..=1).map(move |y| (x, y))) {
                    let near = (key.0.saturating_add(x), key.1.saturating_add(y));
                    if let Some(nodes) = vertices.get(&near) {
                        for &(neighbor, end) in nodes {
                            if !seen[neighbor] && planar_near(edges[neighbor].local[end], p, pad) {
                                seen[neighbor] = true;
                                pending.push(neighbor);
                            }
                        }
                    }
                }
            }
        }
        // One diagonal or a connected zigzag spanning the middle of the
        // width is evidence. Do not promote a short arrowhead to a break.
        if x_min < -0.35 * frame.width
            && x_max > 0.35 * frame.width
            && y_max - y_min <= 2.0 * MAX_TREAD
        {
            found.extend(component);
        }
    }
    found.sort_unstable();
    found
}

fn landings(
    cues: &[Cue],
    frame: FlightFrame,
    end_rows: [usize; 2],
    ends: [[Point; 2]; 2],
    tread_spacing: f64,
    tol: f64,
) -> Vec<StairLandingEvidence> {
    let pad = 2.0 * tol;
    let min_depth = 0.4f64.max(tread_spacing + 0.03);
    let mut found = Vec::new();
    for (end, tips) in ends.into_iter().enumerate() {
        let [a, b] = tips.map(|p| frame.project(p));
        let station = 0.5 * (a[1] + b[1]);
        let side = if end == 0 { -1.0 } else { 1.0 };
        // A side witness must actually meet a corner of this tread. Sort
        // its far endpoint by station to avoid comparing every transverse
        // boundary with every unrelated side.
        let mut joining: Vec<(f64, f64, usize)> = Vec::new();
        for cue in cues {
            for p in [a, b] {
                for k in 0..2 {
                    let q = cue.local[1 - k];
                    if planar_near(p, cue.local[k], pad)
                        && (q[0] - p[0]).abs() <= pad
                        && (q[1] - station) * side >= min_depth - pad
                    {
                        joining.push((q[1], q[0], cue.row));
                    }
                }
            }
        }
        if joining.is_empty() {
            continue;
        }
        joining.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        for cue in cues {
            let [mut lo, mut hi] = cue.local;
            if lo[0] > hi[0] {
                std::mem::swap(&mut lo, &mut hi);
            }
            let y = 0.5 * (lo[1] + hi[1]);
            if (hi[1] - lo[1]).abs() > pad
                || (y - station) * side < min_depth
                || lo[0] > a[0].min(b[0]) + pad
                || hi[0] < a[0].max(b[0]) - pad
            {
                continue;
            }
            let from = joining.partition_point(|e| e.0 < y - pad);
            let to = joining.partition_point(|e| e.0 <= y + pad);
            let mut matches: Vec<_> = joining[from..to]
                .iter()
                .filter_map(|&(p_y, p_x, id)| {
                    let t = ((p_x - lo[0]) / (hi[0] - lo[0])).clamp(0.0, 1.0);
                    ((p_y - lo[1] - t * (hi[1] - lo[1])).abs() <= pad).then_some(id)
                })
                .collect();
            if !matches.is_empty() {
                matches.sort_unstable();
                matches.dedup();
                found.push(StairLandingEvidence {
                    beside_tread_line: end_rows[end],
                    transverse_boundary_line: cue.row,
                    joining_boundary_lines: matches,
                });
            }
        }
    }
    found
}

fn annotate(
    mut rows: Vec<usize>,
    segments: &[Option<Segment>],
    labels: &[ArchitecturalLabel],
    geometry_index: &SpatialIndex,
    label_index: &SpatialIndex,
    tol: f64,
) -> Option<StairFlightEvidence> {
    let n = rows.len();
    let first = segments[*rows.first()?]?;
    let last = segments[*rows.last()?]?;
    let across = first.unit;
    let mut run = perp(across);
    let delta = sub(last.center, first.center);
    if xy_dot(run, delta) < 0.0 {
        run = run.map(|a| -a);
    }
    let width = rows
        .iter()
        .filter_map(|&i| segments[i].map(|s| s.width))
        .sum::<f64>()
        / n as f64;
    let length = xy_dot(run, delta);
    let pitch = length / (n - 1) as f64;
    let frame = FlightFrame {
        origin: first.center,
        across,
        run,
        length,
        width,
    };
    // All the rows must share one interval and two lateral boundaries in the
    // measured frame, not merely drift into a nearby line at every step.
    if rows.iter().enumerate().any(|(i, &row)| {
        let Some(s) = segments[row] else { return true };
        let [x, y, z] = frame.project(s.center);
        x.abs() > 3.0 * tol || (y - i as f64 * pitch).abs() > 2.0 * tol || z.abs() > 2.0 * tol
    }) {
        return None;
    }
    let mut end_rows = [rows[0], rows[n - 1]];
    let end_points = [first.oriented_ends(across), last.oriented_ends(across)];
    let envelope = rows
        .iter()
        .filter_map(|&id| segments[id])
        .map(|s| Bounds::from_points(s.points.map(|p| frame.project(p))))
        .reduce(Bounds::union)?;
    let [x0, y0, _] = envelope.lo;
    let [x1, y1, _] = envelope.hi;
    let corners = [
        frame.world(x0 - 0.2, y0 - 2.6),
        frame.world(x1 + 0.2, y0 - 2.6),
        frame.world(x0 - 0.2, y1 + 2.6),
        frame.world(x1 + 0.2, y1 + 2.6),
    ];
    let bounds = Bounds::from_points([corners[0], corners[1]])
        .union(Bounds::from_points([corners[2], corners[3]]))
        .expanded(0.0, 2.0 * tol);
    let mut geometry_seen = HashSet::new();
    let cues: Vec<_> = geometry_index
        .query(bounds)
        .into_iter()
        .filter_map(|row| {
            let world = segments[row]?.points;
            let mut key = world.map(|p| p.map(f64::to_bits));
            key.sort_unstable();
            if !geometry_seen.insert(key) {
                return None;
            }
            let local = world.map(|p| frame.project(p));
            (local.iter().all(|p| p[2].abs() <= 2.0 * tol)).then_some(Cue { row, local, world })
        })
        .collect();
    let cell = (2.0 * tol).max(1e-9);
    let mut ends: HashMap<_, Vec<(usize, usize)>> = HashMap::new();
    for (i, cue) in cues.iter().enumerate() {
        for (tip, p) in cue.local.iter().enumerate() {
            ends.entry((quantize(p[0], cell), quantize(p[1], cell)))
                .or_default()
                .push((i, tip));
        }
    }
    let detected_arrow = arrow(&cues, &ends, labels, label_index, frame, tol);
    let (arrow, direction) = if let Some((arrow, vector, forward)) = detected_arrow {
        if !forward {
            rows.reverse();
        }
        (Some(arrow), Some(vector))
    } else {
        (None, None)
    };
    let mut landing_boundaries = landings(&cues, frame, end_rows, end_points, pitch, tol);
    let mut footprint = [
        frame.world(x0, y0),
        frame.world(x1, y0),
        frame.world(x1, y1),
        frame.world(x0, y1),
    ];
    if rows[0] != end_rows[0] {
        end_rows.reverse();
        footprint.rotate_left(2);
    }
    landing_boundaries.sort_unstable_by_key(|b| {
        (
            b.beside_tread_line != end_rows[0],
            b.transverse_boundary_line,
        )
    });
    Some(StairFlightEvidence {
        tread_lines: rows,
        tread_count: n,
        tread_spacing_m: pitch,
        width_m: width,
        footprint_m: footprint,
        run_direction: direction,
        break_lines: breaks(&cues, frame, tol),
        start_end_lines: end_rows,
        landing_boundaries,
        arrow,
    })
}

/// Geometric figure candidates in native drawing metres, not semantic stair
/// recognition or construction approval. References index the caller's original
/// line/label arrays, preserving their source handles, occurrence and page keys.
/// A drawn arrow can orient the flight; text by itself cannot establish a vector.
pub fn stair_evidence(
    lines: &[ArchitecturalLine],
    labels: &[ArchitecturalLabel],
    tolerance_m: f64,
) -> Vec<StairFlightEvidence> {
    // If two independent endpoint tolerances can cover even the largest
    // nominal tread spacing, the input cannot distinguish adjacent rows.
    if !tolerance_m.is_finite() || tolerance_m <= 0.0 || 2.0 * tolerance_m >= MAX_TREAD {
        return Vec::new();
    }
    let tol = tolerance_m;
    let segments: Vec<_> = lines
        .iter()
        .map(|l| Segment::from_points(l.endpoints_m, tol))
        .collect();
    let runs = regular_runs(&segments, tol);
    if runs.is_empty() {
        return Vec::new();
    }
    let geometry = SpatialIndex::new(
        segments
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, Bounds::from_points(s.as_ref()?.points)))),
    );
    let label_index = SpatialIndex::new(labels.iter().enumerate().filter_map(|(i, l)| {
        (l.semantic_text_certified() && label_direction(&l.display_text).is_some() && l.anchor_m.iter().all(|v| v.is_finite()))
            .then_some((i, Bounds::from_points([l.anchor_m, l.anchor_m])))
    }));
    let mut data: Vec<_> = runs
        .into_iter()
        .filter_map(|rows| annotate(rows, &segments, labels, &geometry, &label_index, tol))
        .collect();
    data.sort_unstable_by_key(|flight| flight.tread_lines.iter().copied().min());
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rotated(p: [f64; 2], angle: f64) -> Point {
        let (s, c) = angle.sin_cos();
        [
            199.231 + p[0] * c - p[1] * s,
            -341.778 + p[0] * s + p[1] * c,
            2.15,
        ]
    }

    fn line(rows: &mut Vec<ArchitecturalLine>, a: [f64; 2], b: [f64; 2], angle: f64) -> usize {
        let i = rows.len();
        rows.push(ArchitecturalLine {
            ordinal: i + 4,
            source_line: 11 * i + 7,
            handle: Some(format!("{i:X}")),
            source_kind: "LINE".to_owned(),
            occurrence_path: vec![],
            array_cells: vec![],
            segment: 0,
            endpoints_m: [rotated(a, angle), rotated(b, angle)],
        });
        i
    }

    fn tread_rows(rows: &mut Vec<ArchitecturalLine>, x: f64, angle: f64) {
        for i in 0..6 {
            let y = i as f64 * 0.28 + [0.0, 0.001, 0.0][i % 3];
            let a = [x, y];
            let b = [x + 1.1 + if i % 3 == 2 { 0.002 } else { 0.0 }, y + 0.001];
            if i % 2 == 0 {
                line(rows, a, b, angle);
            } else {
                line(rows, b, a, angle);
            }
        }
    }

    fn dot(a: Point, b: Point) -> f64 {
        a.iter().zip(b).map(|(a, b)| a * b).sum()
    }

    #[test]
    fn rotated_switchback_preserves_tread_break_arrow_and_common_landing_sources() {
        let angle = 0.61;
        let mut lines = vec![];
        tread_rows(&mut lines, 0.0, angle);
        tread_rows(&mut lines, 1.2, angle);
        let break_id = line(&mut lines, [0.0, 0.6], [1.1, 0.72], angle);
        let shaft_up = line(&mut lines, [0.55, 0.1], [0.55, 1.25], angle);
        let arm0 = line(&mut lines, [0.55, 1.25], [0.47, 1.15], angle);
        let arm1 = line(&mut lines, [0.63, 1.15], [0.55, 1.25], angle);
        let shaft_dn = line(&mut lines, [1.75, 1.25], [1.75, 0.15], angle);
        line(&mut lines, [1.75, 0.15], [1.67, 0.25], angle);
        line(&mut lines, [1.83, 0.25], [1.75, 0.15], angle);
        let far = line(&mut lines, [0.0, 2.5], [2.3, 2.5], angle);
        let side_left = line(&mut lines, [0.0, 1.4], [0.0, 2.5], angle);
        let side_right = line(&mut lines, [2.3, 2.5], [2.3, 1.4], angle);

        let labels = [ArchitecturalLabel {
            source: crate::exact_dxf_profile::label_locator::LabelSourceKey {
                line: 999,
                handle: Some("FF".into()),
                array_cell: None,
            },
            occurrence_path: vec![],
            raw_text: "UP".into(),
            display_text: "UP".into(),
            text_encoding: None,
            anchor_m: rotated([0.55, 1.28], angle),
        }];
        let evidence = stair_evidence(&lines, &labels, 0.004);
        assert_eq!(evidence.len(), 2, "{evidence:?}");
        let a = &evidence[0];
        assert_eq!(a.tread_count, 6);
        assert!((a.tread_spacing_m - 0.28).abs() < 0.002);
        assert!((a.width_m - 1.1).abs() < 0.004);
        assert_eq!(a.tread_lines, (0..6).collect::<Vec<_>>());
        assert_eq!(a.start_end_lines, [0, 5]);
        assert_eq!(a.break_lines, [break_id]);
        assert_eq!(
            a.arrow.as_ref().map(|arrow| arrow.shaft_line),
            Some(shaft_up)
        );
        assert_eq!(
            a.arrow.as_ref().map(|arrow| arrow.head_lines),
            Some([arm0, arm1])
        );
        assert_eq!(
            a.arrow.as_ref().and_then(|arrow| arrow.direction_label),
            Some(0)
        );
        assert_eq!(
            a.arrow.as_ref().and_then(|arrow| arrow.level_direction),
            Some("up")
        );
        assert!(
            dot(
                a.run_direction.expect("arrow direction"),
                [-angle.sin(), angle.cos(), 0.0]
            ) > 0.999
        );
        assert_eq!(
            a.landing_boundaries,
            [StairLandingEvidence {
                beside_tread_line: 5,
                transverse_boundary_line: far,
                joining_boundary_lines: vec![side_left]
            }]
        );
        let b = &evidence[1];
        assert_eq!(
            b.arrow.as_ref().map(|arrow| arrow.shaft_line),
            Some(shaft_dn)
        );
        assert!(
            dot(
                b.run_direction.expect("arrow direction"),
                [angle.sin(), -angle.cos(), 0.0]
            ) > 0.999
        );
        assert_eq!(
            b.landing_boundaries,
            [StairLandingEvidence {
                beside_tread_line: 11,
                transverse_boundary_line: far,
                joining_boundary_lines: vec![side_right]
            }]
        );
    }

    #[test]
    fn near_cardinal_unannotated_flight_is_not_given_a_direction() {
        for angle in [-0.001, std::f64::consts::FRAC_PI_2, 2.24] {
            let mut lines = vec![];
            tread_rows(&mut lines, 0.0, angle);
            let data = stair_evidence(&lines, &[], 0.004);
            assert_eq!(data.len(), 1, "{data:?}");
            assert_eq!(data[0].tread_count, 6);
            assert_eq!(data[0].arrow, None);
            assert_eq!(data[0].run_direction, None);
            assert_eq!(data[0].footprint_m.len(), 4);
            assert_eq!(data, stair_evidence(&lines, &[], 0.004));
        }
    }

    #[test]
    fn disjoint_treads_with_different_dataset_rows_remain_independent() {
        let mut lines = vec![];
        tread_rows(&mut lines, -3.2, 0.64);
        tread_rows(&mut lines, 3.2, 0.64);
        line(&mut lines, [0.0, 0.2], [0.0, 1.2], 0.64);
        assert_eq!(stair_evidence(&lines, &[], 0.004).len(), 2);
    }

    #[test]
    fn four_exact_treads_at_both_pitch_limits_and_a_second_elevation() {
        let mut lines = vec![];
        for (x, pitch) in [(0.0, 0.22), (4.0, 0.38)] {
            for i in 0..4 {
                let y = i as f64 * pitch;
                let row = line(&mut lines, [x, y], [x + 1.2, y], 0.55);
                let mut over = lines[row].clone();
                for endpoint in &mut over.endpoints_m {
                    endpoint[2] += 3.0;
                }
                lines.push(over);
                let duplicate = lines[row].clone();
                lines.push(duplicate);
            }
        }
        let evidence = stair_evidence(&lines, &[], 0.001);
        assert_eq!(evidence.len(), 4, "{evidence:?}");
        assert!(evidence.iter().all(|r| r.tread_count == 4));
        for (i, data) in evidence.iter().enumerate() {
            assert!((data.tread_spacing_m - if i < 2 { 0.22 } else { 0.38 }).abs() < 1e-11);
        }
    }

    #[test]
    fn break_zigzag_joins_with_two_millimetres_of_drafting_slop() {
        let mut lines = vec![];
        let angle = -2.4;
        tread_rows(&mut lines, 0.0, angle);
        let a = line(&mut lines, [0.0, 0.6], [0.58, 0.72], angle);
        let b = line(&mut lines, [0.579, 0.722], [0.51, 0.65], angle);
        let c = line(&mut lines, [0.512, 0.65], [1.1, 0.77], angle);
        let evidence = stair_evidence(&lines, &[], 0.004);
        assert_eq!(evidence[0].break_lines, [a, b, c]);
    }

    #[test]
    fn projected_footprint_encloses_widest_intermediate_tread() {
        let mut lines = vec![];
        let angle = 1.7;
        tread_rows(&mut lines, 0.0, angle);
        let data = stair_evidence(&lines, &[], 0.005);
        let [a, b, c, _] = data[0].footprint_m;
        let (u, v) = (sub(b, a), sub(c, b));
        for line in &lines {
            for p in line.endpoints_m {
                let a = sub(p, a);
                let (x, y) = (dot(a, u), dot(a, v));
                assert!(x >= -1e-10 && x <= dot(u, u) + 1e-10);
                assert!(y >= -1e-10 && y <= dot(v, v) + 1e-10);
            }
        }
    }

    #[test]
    fn caller_tolerance_changes_whether_a_shifted_row_is_evidence() {
        let mut lines = vec![];
        for i in 0..4 {
            let y = i as f64 * 0.28;
            let x = if i == 2 { 0.004 } else { 0.0 };
            line(&mut lines, [x, y], [x + 1.1, y], 0.42);
        }
        assert!(stair_evidence(&lines, &[], 0.001).is_empty());
        assert_eq!(stair_evidence(&lines, &[], 0.005).len(), 1);
        assert!(stair_evidence(&lines, &[], f64::MAX).is_empty());
    }

    #[test]
    fn uneven_lines_and_off_plane_lines_are_not_stair_stacks() {
        let mut lines = vec![];
        for (i, y) in [0.0, 0.22, 0.59, 0.88, 1.31].into_iter().enumerate() {
            line(&mut lines, [0.0, y], [1.0, y], 0.4);
            let j = line(&mut lines, [3.0, y], [4.0, y], 0.4);
            lines[j].endpoints_m[1][2] += i as f64 * 0.03;
        }
        assert!(stair_evidence(&lines, &[], 0.004).is_empty());
    }
}
