//! Read-only candidates for parallel window/curtain-wall strokes at wall openings.
//! The result is a geometric witness, not a building-component classification.
use crate::dxf_architectural_evidence::{
    ArchitecturalEvidenceError, ArchitecturalLabel, ArchitecturalLine,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

type Point = [f64; 3];

#[derive(Debug, Clone, Copy)]
pub struct ParallelWindowEvidenceOptions {
    pub tolerance_m: f64,
    pub minimum_span_m: f64,
    pub max_frame_thickness_m: f64,
    pub max_wall_thickness_m: f64,
    pub label_proximity_m: f64,
}
impl Default for ParallelWindowEvidenceOptions {
    fn default() -> Self {
        Self {
            tolerance_m: 0.005,
            minimum_span_m: 0.20,
            max_frame_thickness_m: 0.45,
            max_wall_thickness_m: 1.25,
            label_proximity_m: 0.65,
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ParallelWindowCandidate {
    /// Input line indices in transverse order, not drawing-order adjacency.
    pub parallel_lines: Vec<usize>,
    /// Input line indices at the two ends, in centerline endpoint order.
    pub wall_end_lines: [Vec<usize>; 2],
    /// Input label indices, closest first, with XY point-to-span distance.
    pub labels: Vec<(usize, f64)>,
    pub endpoints_m: [Point; 2],
    pub width_m: f64,
    /// Spread of observed frame/glazing strokes, not a wall/assembly thickness.
    pub thickness_m: f64,
    pub direction: Point,
    pub direction_angle_degrees: f64,
}

#[derive(Clone, Copy)]
struct Segment {
    source: usize,
    points: [Point; 2],
    direction: Point,
    length: f64,
}

fn minus(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn offset(p: Point, n: Point, t: f64) -> Point {
    std::array::from_fn(|i| p[i] + n[i] * t)
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn mid(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] * 0.5 + b[i] * 0.5)
}
fn distance_xy(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn normal(d: Point) -> Point {
    [-d[1], d[0], 0.]
}
fn geometry(source: usize, mut points: [Point; 2], tolerance: f64) -> Option<Segment> {
    if !points.iter().flatten().all(|x| x.is_finite())
        || (points[0][2] - points[1][2]).abs() > tolerance
    {
        return None;
    }
    let len = distance_xy(points[0], points[1]);
    if !len.is_finite() || len <= tolerance {
        return None;
    }
    let mut d = minus(points[1], points[0]).map(|v| v / len);
    d[2] = 0.;
    if (d[0].abs() > 0.01 && d[0] < 0.) || (d[0].abs() <= 0.01 && d[1] < 0.) {
        points.swap(0, 1);
        d = d.map(|v| -v);
    }
    Some(Segment {
        source,
        points,
        direction: d,
        length: len,
    })
}

/// Signed grid cells with saturating edge ranges for untrusted finite input.
/// Lookups access fixed neighboring cells, never iterate the hash map.
struct Grid {
    cells: HashMap<[i64; 3], Vec<usize>>,
    xy_m: f64,
    z_m: f64,
}
impl Grid {
    fn new(xy_m: f64, z_m: f64) -> Self {
        Self {
            cells: HashMap::new(),
            xy_m,
            z_m,
        }
    }
    fn key(&self, p: Point) -> [i64; 3] {
        [
            (p[0] / self.xy_m).floor() as i64,
            (p[1] / self.xy_m).floor() as i64,
            (p[2] / self.z_m).floor() as i64,
        ]
    }
    fn insert(&mut self, p: Point, id: usize) {
        self.cells.entry(self.key(p)).or_default().push(id);
    }
    fn near_buckets(&self, p: Point) -> impl Iterator<Item = &[usize]> + '_ {
        let [x, y, z] = self.key(p);
        let neighbors = |k: i64| k.saturating_sub(1)..=k.saturating_add(1);
        neighbors(x)
            .flat_map(move |i| neighbors(y).flat_map(move |j| neighbors(z).map(move |k| [i, j, k])))
            .filter_map(|key| self.cells.get(&key).map(Vec::as_slice))
    }
    fn near(&self, p: Point) -> impl Iterator<Item = usize> + '_ {
        self.near_buckets(p).flat_map(|ids| ids.iter().copied())
    }
    fn rail_buckets(
        &self,
        s: &Segment,
        t: f64,
        lines: &[Segment],
    ) -> impl Iterator<Item = usize> + '_ {
        // Endpoint agreement implies each component of the direction-vector
        // difference is <= 2t in the seed's local frame. Thus the lengths are
        // within 2sqrt(2)t. Search the sparser of the two resulting bands;
        // a shared start (fan or hub) alone cannot create an all-pairs scan.
        let ranges = s.points.map(|p| {
            let mut buckets = [&[][..]; 27];
            let mut count = 0;
            for (k, ids) in self.near_buckets(p).enumerate() {
                let lo = ids.partition_point(|&i| lines[i].length < s.length - 3. * t);
                let hi = ids.partition_point(|&i| lines[i].length <= s.length + 3. * t);
                buckets[k] = &ids[lo..hi];
                count += hi - lo;
            }
            (buckets, count)
        });
        let [(a, na), (b, nb)] = ranges;
        (if na <= nb { a } else { b })
            .into_iter()
            .flat_map(|ids| ids.iter().copied())
    }
}

struct WallIndex {
    caps: Grid,
    ends: Grid,
}
impl WallIndex {
    fn near_cap(
        &self,
        lines: &[Segment],
        p: Point,
        direction: Point,
        lo: f64,
        hi: f64,
        t: f64,
    ) -> Option<usize> {
        let n = normal(direction);
        self.caps
            .near(p)
            .filter_map(|i| {
                let s = &lines[i];
                let u = s.points.map(|x| minus(x, p));
                if u.iter()
                    .any(|d| d[2].abs() > t || dot(*d, direction).abs() > t)
                {
                    return None;
                }
                let [a, b] = u.map(|d| dot(d, n));
                let left = lo - a.min(b);
                let right = a.max(b) - hi;
                // A closing stroke coincident with only the frame width is
                // an ambiguous thin rectangle, not a wall witness by itself.
                (left >= -t && right >= -t && left.max(right) > t)
                    .then_some((left.max(0.) + right.max(0.), s.source))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, source)| source)
    }

    fn outward_edges(
        &self,
        lines: &[Segment],
        p: Point,
        direction: Point,
        side: f64,
        envelope: [f64; 2],
        options: ParallelWindowEvidenceOptions,
    ) -> Option<Vec<usize>> {
        let t = options.tolerance_m;
        let n = normal(direction);
        let limit = options.max_wall_thickness_m;
        let [lo, hi] = envelope;
        let mut low: Option<(f64, usize)> = None;
        let mut high: Option<(f64, usize)> = None;
        for i in self.ends.near(p) {
            let line = &lines[i];
            if line.length <= 5. * t || dot(line.direction, direction).abs() < 0.9999 {
                continue;
            }
            for [a, b] in [line.points, [line.points[1], line.points[0]]] {
                let u = minus(a, p);
                if u[2].abs() > t
                    || dot(u, direction).abs() > t
                    || dot(minus(b, a), direction) * side <= 5. * t
                {
                    continue;
                }
                let x = dot(u, n);
                let is_low = x <= (lo + hi) * 0.5;
                let (d, target) = if is_low {
                    (lo - x, &mut low)
                } else {
                    (x - hi, &mut high)
                };
                if d < -t
                    || d > limit
                    || target.is_some_and(|(old, id)| {
                        d.abs()
                            .total_cmp(&old.abs())
                            .then(line.source.cmp(&id))
                            .is_ge()
                    })
                {
                    continue;
                }
                *target = Some((d, line.source));
            }
        }
        let ((low_d, low), (high_d, high)) = low.zip(high)?;
        (low != high && hi - lo + low_d + high_d <= limit + t).then_some(vec![low, high])
    }

    fn end(
        &self,
        lines: &[Segment],
        p: Point,
        direction: Point,
        side: f64,
        envelope: [f64; 2],
        options: ParallelWindowEvidenceOptions,
    ) -> Option<Vec<usize>> {
        self.near_cap(
            lines,
            p,
            direction,
            envelope[0],
            envelope[1],
            options.tolerance_m,
        )
        .map(|cap| vec![cap])
        .or_else(|| self.outward_edges(lines, p, direction, side, envelope, options))
    }
}

fn annotation(text: &str) -> bool {
    let text = text.trim();
    let prefix_end = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let Some(prefix) = text.get(..prefix_end) else {
        return false;
    };
    if !["C", "LC", "TC", "MC", "MQ", "CW", "W"]
        .iter()
        .any(|p| prefix.eq_ignore_ascii_case(p))
    {
        return false;
    }
    let Some(suffix) = text.get(prefix_end..) else {
        return false;
    };
    let suffix = suffix.trim_start_matches([' ', '-', '_', '–', '－']);
    suffix.as_bytes().first().is_some_and(u8::is_ascii_digit)
        && suffix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

struct LabelIndex<'a> {
    labels: &'a [ArchitecturalLabel],
    sorted: [Vec<usize>; 2],
}
impl<'a> LabelIndex<'a> {
    fn new(labels: &'a [ArchitecturalLabel]) -> Self {
        let ids: Vec<_> = labels
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                l.semantic_text_certified() && l.anchor_m.iter().all(|x| x.is_finite()) && annotation(&l.display_text)
            })
            .map(|(i, _)| i)
            .collect();
        let sorted = [0, 1].map(|axis| {
            let mut ids = ids.clone();
            ids.sort_unstable_by(|&i, &j| {
                labels[i].anchor_m[axis]
                    .total_cmp(&labels[j].anchor_m[axis])
                    .then(i.cmp(&j))
            });
            ids
        });
        Self { labels, sorted }
    }
    fn along(
        &self,
        points: [Point; 2],
        direction: Point,
        span: f64,
        radius: f64,
    ) -> Vec<(usize, f64)> {
        let ranges = [0, 1].map(|axis| {
            let ids = &self.sorted[axis];
            let lo = points[0][axis].min(points[1][axis]) - radius;
            let hi = points[0][axis].max(points[1][axis]) + radius;
            let at = |i: usize| self.labels[i].anchor_m[axis];
            &ids[ids.partition_point(|&i| at(i) < lo)..ids.partition_point(|&i| at(i) <= hi)]
        });
        let mut hits: Vec<_> = ranges
            .iter()
            .min_by_key(|r| r.len())
            .into_iter()
            .flat_map(|r| r.iter())
            .filter_map(|&i| {
                let p = self.labels[i].anchor_m;
                let s = dot(minus(p, points[0]), direction).clamp(0., span);
                let nearest = offset(points[0], direction, s);
                let d = distance_xy(p, nearest).hypot(p[2] - nearest[2]);
                (d <= radius).then_some((i, d))
            })
            .collect();
        hits.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        hits
    }
}

fn parallel_offset(
    seed: &Segment,
    other: &Segment,
    options: ParallelWindowEvidenceOptions,
) -> Option<f64> {
    let d = seed.direction;
    let n = normal(d);
    let t = options.tolerance_m;
    let alignment = dot(d, other.direction);
    if alignment.abs() < 0.9999 {
        return None;
    }
    let mut q = other.points;
    if alignment < 0. {
        q.swap(0, 1);
    }
    let diffs = [0, 1].map(|i| minus(q[i], seed.points[i]));
    if diffs.iter().any(|u| u[2].abs() > t || dot(*u, d).abs() > t) {
        return None;
    }
    let cross = diffs.map(|v| dot(v, n));
    let avg = cross[0] * 0.5 + cross[1] * 0.5;
    ((cross[0] - cross[1]).abs() <= 2. * t && avg.abs() <= options.max_frame_thickness_m)
        .then_some(avg)
}

/// Finds two to four distinct strokes terminating at matching wall ends.
/// The search uses spatial endpoint/cap bins instead of global segment pairs.
/// Unassociated strokes and text never cause a candidate by themselves.
pub fn parallel_window_evidence(
    lines: &[ArchitecturalLine],
    labels: &[ArchitecturalLabel],
    options: ParallelWindowEvidenceOptions,
) -> Result<Vec<ParallelWindowCandidate>, ArchitecturalEvidenceError> {
    let t = options.tolerance_m;
    if ![
        t,
        options.minimum_span_m,
        options.max_frame_thickness_m,
        options.max_wall_thickness_m,
        options.label_proximity_m,
    ]
    .iter()
    .all(|x| x.is_finite() && *x > 0.)
    {
        return Err(ArchitecturalEvidenceError::Options);
    }
    let mut seen = HashSet::new();
    let bin_size = t * 0.25;
    let mut segs: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, s)| geometry(i, s.endpoints_m, t))
        // Same-cell endpoints cannot be distinct frame offsets (t/2).
        // Pick the first authored witness; keep its unsnapped coordinates.
        // This also bounds the cost of near-coincident duplicate drafting.
        .filter(|s| {
            let coordinate_key = |x: f64| {
                let q = x / bin_size;
                let v = if q.abs() <= (1_u64 << 50) as f64 {
                    q.floor() * bin_size
                } else {
                    x
                };
                if v == 0. {
                    0
                } else {
                    v.to_bits()
                }
            };
            let key: [u64; 6] = std::array::from_fn(|i| coordinate_key(s.points[i / 3][i % 3]));
            seen.insert(key)
        })
        .collect();
    drop(seen);
    let by_geometry = |a: &Segment, b: &Segment| {
        a.points
            .iter()
            .flatten()
            .zip(b.points.iter().flatten())
            .map(|(a, b)| a.total_cmp(b))
            .find(|c| !c.is_eq())
            .unwrap_or(std::cmp::Ordering::Equal)
    };
    segs.sort_unstable_by(|a, b| by_geometry(a, b).then(a.source.cmp(&b.source)));
    let mut walls = WallIndex {
        caps: Grid::new(options.max_wall_thickness_m + t, 2. * t),
        ends: Grid::new(options.max_wall_thickness_m + t, 2. * t),
    };
    let mut rails = Grid::new(options.max_frame_thickness_m + t, 2. * t);
    for (i, s) in segs.iter().enumerate() {
        if s.length <= options.max_wall_thickness_m + t {
            walls.caps.insert(mid(s.points[0], s.points[1]), i);
        }
        for p in s.points {
            walls.ends.insert(p, i);
            if s.length >= options.minimum_span_m {
                rails.insert(p, i);
            }
        }
    }
    for ids in rails.cells.values_mut() {
        ids.sort_unstable_by(|&i, &j| segs[i].length.total_cmp(&segs[j].length).then(i.cmp(&j)));
    }
    let labels = LabelIndex::new(labels);
    let mut result = Vec::new();
    let mut claimed = vec![false; segs.len()];
    for (i, seed) in segs.iter().enumerate() {
        if claimed[i] || seed.length < options.minimum_span_m {
            continue;
        }
        let mut found = [(0., i); 5];
        let mut count = 1;
        for j in rails.rail_buckets(seed, t, &segs) {
            if j == i || claimed[j] {
                continue;
            }
            let Some(x) = parallel_offset(seed, &segs[j], options) else {
                continue;
            };
            if found[..count]
                .iter()
                .all(|(old, _)| (x - old).abs() > t * 0.5)
            {
                found[count] = (x, j);
                count += 1;
                if count == found.len() {
                    break;
                }
            }
        }
        if !(2..=4).contains(&count) {
            continue;
        }
        let found = &mut found[..count];
        found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let lo = found[0].0;
        let hi = found[found.len() - 1].0;
        if hi - lo > options.max_frame_thickness_m {
            continue;
        }
        let d = seed.direction;
        let Some(start_walls) = walls.end(&segs, seed.points[0], d, -1., [lo, hi], options) else {
            continue;
        };
        let Some(end_walls) = walls.end(&segs, seed.points[1], d, 1., [lo, hi], options) else {
            continue;
        };
        let endpoints = seed.points.map(|p| offset(p, normal(d), (lo + hi) * 0.5));
        for (_, j) in found.iter() {
            claimed[*j] = true;
        }
        result.push(ParallelWindowCandidate {
            parallel_lines: found.iter().map(|(_, i)| segs[*i].source).collect(),
            wall_end_lines: [start_walls, end_walls],
            labels: labels.along(endpoints, d, seed.length, options.label_proximity_m),
            endpoints_m: endpoints,
            width_m: seed.length,
            thickness_m: hi - lo,
            direction: d,
            direction_angle_degrees: d[1].atan2(d[0]).to_degrees(),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exact_dxf_profile::label_locator::LabelSourceKey;

    fn line(id: usize, from: Point, to: Point) -> ArchitecturalLine {
        ArchitecturalLine {
            ordinal: id + 10,
            source_line: id * 5 + 40,
            handle: Some(format!("{id:X}")),
            source_kind: String::from("LINE"),
            occurrence_path: vec![3],
            array_cells: vec![],
            segment: 0,
            endpoints_m: [from, to],
        }
    }
    fn label(text: &str, p: Point) -> ArchitecturalLabel {
        ArchitecturalLabel {
            source: LabelSourceKey {
                line: 52,
                handle: Some(String::from("51")),
                array_cell: None,
            },
            occurrence_path: vec![],
            raw_text: text.to_owned(),
            display_text: text.to_owned(),
            text_encoding: None,
            anchor_m: p,
        }
    }
    fn scans(
        lines: &[ArchitecturalLine],
        labels: &[ArchitecturalLabel],
    ) -> Vec<ParallelWindowCandidate> {
        parallel_window_evidence(lines, labels, ParallelWindowEvidenceOptions::default())
            .expect("finite input")
    }

    #[test]
    fn window_between_jambs_has_measured_width_and_nearby_number() {
        let lines = [
            line(1, [0., -0.045, 0.], [2., -0.045, 0.]),
            line(2, [0., 0.045, 0.], [2., 0.045, 0.]),
            line(3, [0., -0.125, 0.], [0., 0.125, 0.]),
            line(4, [2., -0.125, 0.], [2., 0.125, 0.]),
        ];
        let labels = [
            label("C1821", [0.2, 0.22, 0.]),
            label("Center", [1., 0.18, 0.]),
            label("MQ-11", [1., 0.2, 2.]),
        ];
        let results = scans(&lines, &labels);
        let [c] = results.as_slice() else {
            panic!("expected one witness: {results:?}")
        };
        assert_eq!(c.parallel_lines, [0, 1]);
        assert_eq!(c.wall_end_lines, [vec![2], vec![3]]);
        assert_eq!(c.labels, [(0, 0.22)]);
        assert_eq!(c.endpoints_m, [[0., 0., 0.], [2., 0., 0.]]);
        assert_eq!((c.width_m, c.thickness_m), (2., 0.09));
        assert_eq!(lines[c.parallel_lines[0]].handle.as_deref(), Some("1"));
    }

    #[test]
    fn rotated_curtain_wall_accepts_decimal_origin_reversed_strokes_and_mm_noise() {
        let a = 33.7_f64.to_radians();
        let p = |x: f64, y: f64| {
            [
                900.123 + x * a.cos() - y * a.sin(),
                101.29 + x * a.sin() + y * a.cos(),
                1.37,
            ]
        };
        let lines = [
            line(1, p(0.001, -0.07), p(3.1, -0.07)),
            line(2, p(3.102, -0.03), p(0.002, -0.03)),
            line(3, p(0.003, 0.03), p(3.103, 0.03)),
            line(4, p(3.101, 0.07), p(0.001, 0.07)),
            line(5, p(0., -0.125), p(0., 0.125)),
            line(6, p(3.1, -0.125), p(3.1, 0.125)),
            line(7, p(3.1, -0.07), p(0.001, -0.07)), // duplicate authored draw
        ];
        let labels = [label("MQ-007A", p(2.9, 0.39)), label("TC 19", p(0.8, 0.51))];
        let results = scans(&lines, &labels);
        let [c] = results.as_slice() else {
            panic!("expected one witness: {results:?}")
        };
        assert_eq!(c.parallel_lines, [0, 1, 2, 3]);
        assert_eq!(c.wall_end_lines, [vec![4], vec![5]]);
        assert_eq!(c.labels.iter().map(|v| v.0).collect::<Vec<_>>(), [0, 1]);
        assert!((c.direction_angle_degrees - 33.7).abs() < 1e-10);
        assert!((c.width_m - 3.1).abs() <= 0.002);
        assert!((c.thickness_m - 0.14).abs() < 1e-10);
        assert!(distance_xy(c.endpoints_m[0], p(0., 0.)) <= 0.005);
    }

    #[test]
    fn ninety_degree_no_caps_uses_outward_wall_edges_and_label_is_optional() {
        let p = |u: f64, v: f64| [21.2 - v, -4.7 + u, 0.0];
        let lines = [
            line(1, p(0., -0.03), p(1.8, -0.03)),
            line(2, p(0., 0.03), p(1.8, 0.03)),
            line(3, p(-3., -0.12), p(0.001, -0.12)),
            line(4, p(-3., 0.12), p(0.001, 0.12)),
            line(5, p(1.799, -0.12), p(4.1, -0.12)),
            line(6, p(1.799, 0.12), p(4.1, 0.12)),
        ];
        let results = scans(&lines, &[]);
        let [c] = results.as_slice() else {
            panic!("expected one witness: {results:?}")
        };
        assert_eq!(c.wall_end_lines, [vec![2, 3], vec![4, 5]]);
        assert!(c.labels.is_empty());
        assert!((c.width_m - 1.8).abs() < 1e-10);
        assert!((c.direction_angle_degrees - 90.).abs() < 1e-10);
    }

    #[test]
    fn separate_windows_survive_a_large_shared_endpoint_fan() {
        let mut lines = Vec::new();
        for (i, x) in [0., 7.].into_iter().enumerate() {
            let y = 13. + i as f64 * 12.;
            let from = lines.len();
            lines.extend([
                line(from, [x, y - 0.04, 0.], [x + 2., y - 0.04, 0.]),
                line(from + 1, [x, y + 0.04, 0.], [x + 2., y + 0.04, 0.]),
                line(from + 2, [x, y - 0.12, 0.], [x, y + 0.12, 0.]),
                line(from + 3, [x + 2., y - 0.12, 0.], [x + 2., y + 0.12, 0.]),
            ]);
        }
        for i in 0..4_096 {
            lines.push(line(i + 8, [0., 0., 0.], [1. + i as f64 * 0.05, 0., 0.]));
        }
        for i in 0..4_096 {
            let jitter = (i + 1) as f64 * 1e-7;
            lines.push(line(
                i + 4_104,
                [jitter, 12.96, 0.],
                [2. + jitter, 12.96, 0.],
            ));
        }
        let out = scans(&lines, &[]);
        let [first, second] = out.as_slice() else {
            panic!("expected two witnesses: {out:?}")
        };
        assert_eq!(first.parallel_lines, [0, 1]);
        assert_eq!(second.parallel_lines, [4, 5]);
    }

    #[test]
    fn frame_without_walls_and_ordinary_thin_rectangle_are_not_openings() {
        let lines = [
            line(1, [0., 0., 0.], [2., 0., 0.]),
            line(2, [0., 0.08, 0.], [2., 0.08, 0.]),
            line(3, [0., 0., 0.], [0., 0.08, 0.]),
            line(4, [2., 0., 0.], [2., 0.08, 0.]),
        ];
        assert!(scans(&lines[..2], &[label("C01", [1., 0.2, 0.])]).is_empty());
        assert!(scans(&lines, &[]).is_empty());
    }
}
