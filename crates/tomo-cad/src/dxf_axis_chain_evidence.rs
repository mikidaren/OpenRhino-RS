//! Read-only, source-indexed architectural axis-chain and dimension evidence.
//! Direction, spacing and residuals come from authored geometry; no model is
//! created and no nominal dimension is treated as a construction approval.

use crate::dxf_architectural_evidence::{
    ArchitecturalEvidenceError, ArchitecturalLabel, ArchitecturalLine,
};
use serde::Serialize;
use std::f64::consts::PI;

type Point = [f64; 3];

#[derive(Debug, Clone, Copy)]
pub struct AxisCircle {
    pub center_m: Point,
    pub radius_m: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct AxisDimension {
    /// Authored extension-line origins, in order, converted to world metres.
    pub extension_points_m: [Point; 2],
    /// Authored linear/aligned baseline direction; not assumed normalized.
    pub baseline_direction: Point,
    /// Numeric source override in metres, if unambiguously decoded.
    pub nominal_m: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct AxisChainOptions {
    pub tolerance_m: f64,
    /// Angular tolerance in radians.
    pub angular_tolerance: f64,
    pub min_axis_length_m: f64,
    pub min_bubble_radius_m: f64,
    pub max_bubble_radius_m: f64,
}

impl Default for AxisChainOptions {
    fn default() -> Self {
        Self {
            tolerance_m: 0.005,
            angular_tolerance: 0.0001,
            min_axis_length_m: 0.5,
            min_bubble_radius_m: 0.025,
            max_bubble_radius_m: 0.75,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AxisChainEvidence {
    pub families: Vec<AxisFamily>,
    pub registrations: Vec<AxisGridRegistration>,
    pub matched_dimension_count: usize,
    /// Relative, unnamed station chains from opposed actual circular terminals.
    /// Indices address the same immutable line/circle tables as named evidence.
    pub unlabeled_opposed_bubble_stations: Vec<UnlabeledOpposedBubbleFamily>,
    /// Individual actual unnamed terminal witnesses, including unpaired or
    /// ambiguous circles. These are lower-confidence evidence, not a family.
    pub unlabeled_terminal_witnesses: Vec<UnlabeledBubbleTerminal>,
}

/// These are finite source witnesses, not extended axes or a registration.
#[derive(Debug, Serialize)]
pub struct UnlabeledOpposedBubbleFamily {
    pub axis_direction: Point,
    pub station_direction: Point,
    pub elevation_m: f64,
    pub stations: Vec<UnlabeledOpposedBubbleStation>,
    pub adjacent_spans_m: Vec<f64>,
}

#[derive(Debug, Serialize)]
pub struct UnlabeledOpposedBubbleStation {
    /// Relative to the first observed paired station, not an authored origin.
    pub relative_station_m: f64,
    pub station_pair_residual_m: f64,
    pub terminals: [UnlabeledBubbleTerminal; 2],
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct UnlabeledBubbleTerminal {
    pub line: usize,
    pub circle: usize,
    pub endpoint: usize,
}

#[derive(Debug, Serialize)]
pub struct AxisFamily {
    pub elevation_m: f64,
    pub axis_direction: Point,
    pub station_direction: Point,
    pub station_origin_m: Point,
    pub axes: Vec<AxisStation>,
    pub adjacent_spans: Vec<AxisSpan>,
    pub dimension_matches: Vec<AxisDimensionMatch>,
}

#[derive(Debug, Serialize)]
pub struct AxisStation {
    pub label: String,
    /// Station relative to this family's station origin.
    pub station_m: f64,
    pub witnesses: Vec<AxisLineWitness>,
}

#[derive(Debug, Serialize)]
pub struct AxisLineWitness {
    pub line: usize,
    pub bubbles: Vec<AxisBubbleWitness>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct AxisBubbleWitness {
    pub endpoint: usize,
    pub circle: usize,
    pub label: usize,
}

#[derive(Debug, Serialize)]
pub struct AxisSpan {
    pub from_axis: usize,
    pub to_axis: usize,
    pub distance_m: f64,
}

#[derive(Debug, Serialize)]
pub struct AxisDimensionMatch {
    pub dimension: usize,
    /// The order is the actual source order of groups 13 and 14, not sorted.
    pub from_axis: usize,
    pub to_axis: usize,
    pub span_count: usize,
    pub geometry_distance_m: f64,
    pub dimension_distance_m: f64,
    pub nominal_m: Option<f64>,
    pub residual_m: f64,
    pub authored_residual_m: Option<f64>,
    /// False for a numeric override that disagrees with the matched geometry.
    pub authored_distance_matches: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct AxisGridRegistration {
    pub origin_m: Point,
    pub x_positive: Point,
    pub y_positive: Point,
    /// Numeric station labels define X; alphabetic station labels define Y.
    pub x_family: usize,
    pub y_family: usize,
    pub x_origin_axis: usize,
    pub y_origin_axis: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum AxisName {
    Numeric(u32),
    Alpha(u32),
}

fn axis_name(text: &str) -> Option<AxisName> {
    let name = text.trim();
    if name.is_empty() || name.len() > 6 {
        return None;
    }
    if name.bytes().all(|x| x.is_ascii_digit()) {
        name.parse().ok().map(AxisName::Numeric)
    } else if name.len() <= 3 && name.bytes().all(|x| x.is_ascii_alphabetic()) {
        Some(AxisName::Alpha(name.bytes().fold(0, |a, x| {
            a * 26 + u32::from(x.to_ascii_uppercase() - b'A' + 1)
        })))
    } else {
        None
    }
}

fn finite(p: Point) -> bool {
    p.iter().all(|x| x.is_finite())
}
fn diff(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn add(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + b[i] * t)
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn unit(v: Point) -> Option<Point> {
    let norm = v[0].hypot(v[1]);
    (norm.is_finite() && norm > 0.).then(|| [v[0] / norm, v[1] / norm, 0.])
}
fn norm2(a: Point) -> f64 {
    a.iter().map(|x| x * x).sum()
}
fn line_angle(v: Point) -> f64 {
    let a = v[1].atan2(v[0]).rem_euclid(PI);
    if a >= PI {
        0.
    } else {
        a
    }
}
fn angular_distance(a: f64, b: f64) -> f64 {
    let d = (a - b).abs();
    d.min(PI - d)
}

/// A balanced spatial index. Build is O(n log n); a query prunes both by its
/// local witness radius and by the nearest admissible witness already found.
/// No cross-product of all drawing lines with every label, circle or axis.
struct PointIndex(Vec<(Point, usize)>);

impl PointIndex {
    fn new(mut rows: Vec<(Point, usize)>) -> Self {
        fn partition(rows: &mut [(Point, usize)], depth: usize) {
            if rows.is_empty() {
                return;
            }
            let axis = depth % 3;
            let (left, _, right) = rows.select_nth_unstable_by(rows.len() / 2, |a, b| {
                a.0[axis].total_cmp(&b.0[axis]).then(a.1.cmp(&b.1))
            });
            partition(left, depth + 1);
            partition(right, depth + 1);
        }
        partition(&mut rows, 0);
        Self(rows)
    }

    fn nearest(
        &self,
        point: Point,
        radius: f64,
        admissible: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        fn visit(
            rows: &[(Point, usize)],
            depth: usize,
            p: Point,
            max_dist: f64,
            admissible: &impl Fn(usize) -> bool,
            best: &mut Option<(f64, usize)>,
        ) {
            let (left, rest) = rows.split_at(rows.len() / 2);
            let Some(((q, index), right)) = rest.split_first() else {
                return;
            };
            let axis = depth % 3;
            let delta = p[axis] - q[axis];
            let (near, far) = if delta < 0. {
                (left, right)
            } else {
                (right, left)
            };
            let d = norm2(diff(p, *q));
            if d <= max_dist && best.is_none_or(|old| (d, *index) < old) && admissible(*index) {
                *best = Some((d, *index));
            }
            visit(near, depth + 1, p, max_dist, admissible, best);
            if delta * delta <= best.map_or(max_dist, |x| x.0) {
                visit(far, depth + 1, p, max_dist, admissible, best);
            }
        }
        let mut best = None;
        visit(&self.0, 0, point, radius * radius, &admissible, &mut best);
        best.map(|x| x.1)
    }
}

struct LabeledLine {
    line: usize,
    bubbles: Vec<AxisBubbleWitness>,
    name: AxisName,
    angle: f64,
    elevation: f64,
}

fn labeled_lines(
    lines: &[ArchitecturalLine],
    labels: &[ArchitecturalLabel],
    circles: &[AxisCircle],
    options: AxisChainOptions,
) -> Vec<LabeledLine> {
    let t = options.tolerance_m;
    let names: Vec<_> = labels
        .iter()
        .map(|label| {
            (label.semantic_text_certified() && finite(label.anchor_m))
                .then(|| axis_name(&label.display_text))
                .flatten()
        })
        .collect();
    let label_index = PointIndex::new(
        labels
            .iter()
            .enumerate()
            .filter(|(i, _)| names[*i].is_some())
            .map(|(i, label)| (label.anchor_m, i))
            .collect(),
    );
    let mut circle_labels = vec![None; circles.len()];
    let mut centers = Vec::new();
    for (i, c) in circles.iter().enumerate() {
        if !finite(c.center_m)
            || !(options.min_bubble_radius_m..=options.max_bubble_radius_m).contains(&c.radius_m)
        {
            continue;
        }
        let coplanar = |j: usize| (labels[j].anchor_m[2] - c.center_m[2]).abs() <= t;
        let Some(j) = label_index.nearest(c.center_m, c.radius_m + t, coplanar) else {
            continue;
        };
        let d = norm2(diff(labels[j].anchor_m, c.center_m)).sqrt();
        if label_index
            .nearest(c.center_m, (d + t).min(c.radius_m + t), |k| {
                coplanar(k) && names[k] != names[j]
            })
            .is_some()
        {
            continue;
        }
        circle_labels[i] = Some(j);
        centers.push((c.center_m, i));
    }
    if centers.is_empty() {
        return Vec::new();
    }
    let circle_index = PointIndex::new(centers);
    let mut output = Vec::new();
    for (line_index, line) in lines.iter().enumerate() {
        let [a, b] = line.endpoints_m;
        let v = diff(b, a);
        if !finite(a)
            || !finite(b)
            || v[2].abs() > t
            || v[0].hypot(v[1]) < options.min_axis_length_m
        {
            continue;
        }
        let Some(u) = unit(v) else { continue };
        let mut bubbles = Vec::new();
        let mut name = None;
        let mut conflicting = false;
        for (endpoint, p) in [a, b].into_iter().enumerate() {
            let Some(circle) = circle_index.nearest(p, options.max_bubble_radius_m + t, |i| {
                let c = circles[i];
                let rel = diff(c.center_m, p);
                if cross(u, rel).abs() > t || rel[2].abs() > t {
                    return false;
                }
                let along = dot(u, rel) * if endpoint == 0 { -1. } else { 1. };
                // Accept a segment attached to the near circumference or
                // touching the center, not one incident to an unrelated
                // circle along the interior of an axis.
                along >= -t && norm2(rel) <= (c.radius_m + t).powi(2)
            }) else {
                continue;
            };
            let Some(label) = circle_labels[circle] else {
                continue;
            };
            let Some(label_name) = names[label] else {
                continue;
            };
            if name.is_some_and(|old| old != label_name) {
                conflicting = true;
                break;
            }
            name = Some(label_name);
            bubbles.push(AxisBubbleWitness {
                endpoint,
                circle,
                label,
            });
        }
        if let Some(name) = name.filter(|_| !conflicting) {
            output.push(LabeledLine {
                line: line_index,
                bubbles,
                name,
                angle: line_angle(u),
                elevation: a[2] + 0.5 * v[2],
            });
        }
    }
    output
}

fn build_families(
    group: &[LabeledLine],
    lines: &[ArchitecturalLine],
    circles: &[AxisCircle],
    labels: &[ArchitecturalLabel],
    options: AxisChainOptions,
) -> Vec<(AxisFamily, f64)> {
    let Some(first) = group.first() else {
        return Vec::new();
    };
    let angle = first.angle;
    let direction = [angle.cos(), angle.sin(), 0.];
    let station_direction = [-direction[1], direction[0], 0.];
    let Some(bubble) = first.bubbles.first() else {
        return Vec::new();
    };
    let mut origin = circles[bubble.circle].center_m;
    origin[2] = first.elevation;
    let mut stations: Vec<_> = group
        .iter()
        .filter_map(|candidate| {
            let points = lines[candidate.line].endpoints_m;
            let line_direction = unit(diff(points[1], points[0]))?;
            // Compare offsets at one common baseline, rather than absolute
            // world X/Y or endpoint coordinates from different axis lengths.
            let along = -dot(diff(points[0], origin), direction) / dot(line_direction, direction);
            let station = dot(
                diff(add(points[0], line_direction, along), origin),
                station_direction,
            );
            station.is_finite().then_some((station, candidate))
        })
        .collect();
    stations.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.line.cmp(&b.1.line)));

    let mut grouped: Vec<(AxisName, AxisStation)> = Vec::new();
    for (station, candidate) in stations {
        let witness = AxisLineWitness {
            line: candidate.line,
            bubbles: candidate.bubbles.clone(),
        };
        if let Some((name, axis)) = grouped.last_mut() {
            if *name == candidate.name && (axis.station_m - station).abs() <= options.tolerance_m {
                axis.witnesses.push(witness);
                continue;
            }
        }
        let Some(bubble) = candidate.bubbles.first() else {
            continue;
        };
        let label = labels[bubble.label].display_text.trim().to_string();
        grouped.push((
            candidate.name,
            AxisStation {
                label,
                station_m: station,
                witnesses: vec![witness],
            },
        ));
    }
    let mut output = Vec::new();
    let mut chunk: Vec<AxisStation> = Vec::new();
    let mut first_name = None;
    let mut largest_span = 0_f64;
    for (name, axis) in grouped {
        if let Some(last) = chunk.last() {
            let gap = axis.station_m - last.station_m;
            // Separate repeat-numbered plans only where the repeated start
            // label follows a gap larger than the earlier authored bays.
            if first_name == Some(name)
                && chunk.len() >= 2
                && gap > (largest_span * 1.5).max(options.tolerance_m)
            {
                output.push(family_from_stations(
                    std::mem::take(&mut chunk),
                    origin,
                    direction,
                    station_direction,
                    angle,
                    options.tolerance_m,
                ));
                largest_span = 0.;
            } else {
                largest_span = largest_span.max(gap);
            }
        }
        if chunk.is_empty() {
            first_name = Some(name);
        }
        chunk.push(axis);
    }
    if chunk.len() >= 2 {
        output.push(family_from_stations(
            chunk,
            origin,
            direction,
            station_direction,
            angle,
            options.tolerance_m,
        ));
    }
    output
}

fn family_from_stations(
    axes: Vec<AxisStation>,
    origin: Point,
    direction: Point,
    station_direction: Point,
    angle: f64,
    tolerance: f64,
) -> (AxisFamily, f64) {
    let adjacent_spans = axes
        .windows(2)
        .enumerate()
        .filter_map(|(i, pair)| {
            let distance = pair[1].station_m - pair[0].station_m;
            (distance > tolerance && distance.is_finite()).then_some(AxisSpan {
                from_axis: i,
                to_axis: i + 1,
                distance_m: distance,
            })
        })
        .collect();
    (
        AxisFamily {
            elevation_m: origin[2],
            axis_direction: direction,
            station_direction,
            station_origin_m: origin,
            axes,
            adjacent_spans,
            dimension_matches: Vec::new(),
        },
        angle,
    )
}

fn split_longitudinal(
    group: &mut [LabeledLine],
    angle: f64,
    lines: &[ArchitecturalLine],
    circles: &[AxisCircle],
    labels: &[ArchitecturalLabel],
    options: AxisChainOptions,
    families: &mut Vec<(AxisFamily, f64)>,
) {
    let direction = [angle.cos(), angle.sin(), 0.];
    let Some(first) = group.first() else { return };
    let origin = lines[first.line].endpoints_m[0];
    let interval = |candidate: &LabeledLine| {
        let [a, b] = lines[candidate.line]
            .endpoints_m
            .map(|p| dot(diff(p, origin), direction));
        (a.min(b), a.max(b))
    };
    group.sort_unstable_by(|a, b| {
        interval(a)
            .0
            .total_cmp(&interval(b).0)
            .then(a.line.cmp(&b.line))
    });
    let allowance = options.max_bubble_radius_m * 2. + options.tolerance_m;
    let mut start = 0;
    while let Some(first) = group.get(start) {
        let mut fringe = interval(first).1;
        let mut end = start + 1;
        while let Some(next) = group.get(end) {
            let (lo, hi) = interval(next);
            if lo > fringe + allowance {
                break;
            }
            fringe = fringe.max(hi);
            end += 1;
        }
        families.extend(build_families(
            &group[start..end],
            lines,
            circles,
            labels,
            options,
        ));
        start = end;
    }
}

fn group_families(
    mut candidates: Vec<LabeledLine>,
    lines: &[ArchitecturalLine],
    circles: &[AxisCircle],
    labels: &[ArchitecturalLabel],
    options: AxisChainOptions,
) -> Vec<(AxisFamily, f64)> {
    candidates.sort_unstable_by(|a, b| {
        a.elevation
            .total_cmp(&b.elevation)
            .then(a.line.cmp(&b.line))
    });
    let mut families = Vec::new();
    let mut cursor = 0;
    while cursor < candidates.len() {
        let elevation = candidates[cursor].elevation;
        let end = cursor
            + candidates[cursor..]
                .partition_point(|c| c.elevation - elevation <= options.tolerance_m);
        let level = &mut candidates[cursor..end];
        level.sort_unstable_by(|a, b| a.angle.total_cmp(&b.angle).then(a.line.cmp(&b.line)));
        // Cut the circular order at its largest gap. A family straddling
        // zero and pi then remains contiguous; projected angular offsets
        // still increase, even if the family's angles cross the seam.
        if level.len() > 1 {
            let mut largest_gap = PI - level[level.len() - 1].angle + level[0].angle;
            let mut cut = 0;
            for (index, pair) in level.windows(2).enumerate() {
                let gap = pair[1].angle - pair[0].angle;
                if gap > largest_gap {
                    largest_gap = gap;
                    cut = index + 1;
                }
            }
            level.rotate_left(cut);
        }
        let mut start = 0;
        while start < level.len() {
            let angle = level[start].angle;
            let n = level[start..]
                .partition_point(|c| (c.angle - angle).rem_euclid(PI) <= options.angular_tolerance);
            let Some(group) = level.get_mut(start..start + n) else {
                break;
            };
            split_longitudinal(group, angle, lines, circles, labels, options, &mut families);
            start += n;
        }
        cursor = end;
    }
    families.sort_by(|a, b| {
        a.0.elevation_m
            .total_cmp(&b.0.elevation_m)
            .then(a.1.total_cmp(&b.1))
    });
    families
}

fn unique_axis(family: &AxisFamily, p: Point, tolerance: f64) -> Option<usize> {
    let scalar = dot(diff(p, family.station_origin_m), family.station_direction);
    if !scalar.is_finite() {
        return None;
    }
    let axes = &family.axes;
    let i = axes.partition_point(|axis| axis.station_m < scalar - tolerance);
    let axis = axes.get(i)?;
    if (axis.station_m - scalar).abs() > tolerance
        || axes
            .get(i + 1)
            .is_some_and(|a| (a.station_m - scalar).abs() <= tolerance)
    {
        return None;
    }
    Some(i)
}

#[derive(Clone, Copy)]
struct Bounds([Point; 2]);

impl Bounds {
    fn segment(p: Point, q: Point) -> Self {
        Self([
            std::array::from_fn(|i| p[i].min(q[i])),
            std::array::from_fn(|i| p[i].max(q[i])),
        ])
    }
    fn union(self, other: Self) -> Self {
        Self([
            std::array::from_fn(|i| self.0[0][i].min(other.0[0][i])),
            std::array::from_fn(|i| self.0[1][i].max(other.0[1][i])),
        ])
    }
    fn overlaps(self, other: Self, margin: f64) -> bool {
        (0..3).all(|i| {
            self.0[0][i] <= other.0[1][i] + margin && self.0[1][i] >= other.0[0][i] - margin
        })
    }
}

struct FamilyIndex {
    bounds: Bounds,
    entries: FamilyEntries,
}

enum FamilyEntries {
    Leaf(usize),
    Branch(Box<(FamilyIndex, FamilyIndex)>),
}

impl FamilyIndex {
    fn build(rows: &mut [(Bounds, usize)]) -> Option<Self> {
        let bounds = rows
            .iter()
            .map(|(bounds, _)| *bounds)
            .reduce(Bounds::union)?;
        if rows.len() == 1 {
            return Some(Self {
                bounds,
                entries: FamilyEntries::Leaf(rows[0].1),
            });
        }
        let axis = (0..3).max_by(|&a, &b| {
            (bounds.0[1][a] - bounds.0[0][a]).total_cmp(&(bounds.0[1][b] - bounds.0[0][b]))
        })?;
        let middle = rows.len() / 2;
        rows.select_nth_unstable_by(middle, |(a, x), (b, y)| {
            (a.0[0][axis] * 0.5 + a.0[1][axis] * 0.5)
                .total_cmp(&(b.0[0][axis] * 0.5 + b.0[1][axis] * 0.5))
                .then(x.cmp(y))
        });
        let (left, right) = rows.split_at_mut(middle);
        Some(Self {
            bounds,
            entries: FamilyEntries::Branch(Box::new((Self::build(left)?, Self::build(right)?))),
        })
    }

    fn for_families(families: &[(AxisFamily, f64)], lines: &[ArchitecturalLine]) -> Option<Self> {
        let mut rows: Vec<_> = families
            .iter()
            .enumerate()
            .filter_map(|(index, (family, _))| {
                let bounds = family
                    .axes
                    .iter()
                    .flat_map(|a| &a.witnesses)
                    .map(|w| {
                        let [p, q] = lines[w.line].endpoints_m;
                        Bounds::segment(p, q)
                    })
                    .reduce(Bounds::union)?;
                Some((bounds, index))
            })
            .collect();
        Self::build(&mut rows)
    }

    fn search(&self, query: Bounds, margin: f64, output: &mut Vec<usize>) {
        if !self.bounds.overlaps(query, margin) {
            return;
        }
        match &self.entries {
            FamilyEntries::Leaf(i) => output.push(*i),
            FamilyEntries::Branch(pair) => {
                pair.0.search(query, margin, output);
                pair.1.search(query, margin, output);
            }
        }
    }
}

fn has_local_witness(
    family: &AxisFamily,
    axis: usize,
    point: Point,
    lines: &[ArchitecturalLine],
    options: AxisChainOptions,
) -> bool {
    let tolerance = options.tolerance_m;
    let margin = options.max_bubble_radius_m + tolerance;
    family.axes[axis].witnesses.iter().any(|witness| {
        let [a, b] = lines[witness.line].endpoints_m;
        let span = diff(b, a);
        let Some(u) = unit(span) else { return false };
        let delta = diff(point, a);
        let along = dot(delta, u);
        delta[2].abs() <= tolerance
            && cross(delta, u).abs() <= tolerance
            && (-margin..=span[0].hypot(span[1]) + margin).contains(&along)
    })
}

fn match_dimensions(
    families: &mut [(AxisFamily, f64)],
    lines: &[ArchitecturalLine],
    spatial: &FamilyIndex,
    dimensions: &[AxisDimension],
    options: AxisChainOptions,
) -> usize {
    let t = options.tolerance_m;
    let ang = options.angular_tolerance;
    let mut matched = 0;
    let mut gathered = Vec::with_capacity(20);
    for (dimension, authored) in dimensions.iter().enumerate() {
        let [p, q] = authored.extension_points_m;
        if !finite(p)
            || !finite(q)
            || !finite(authored.baseline_direction)
            || (q[2] - p[2]).abs() > t
        {
            continue;
        }
        let Some(direction) = unit(authored.baseline_direction) else {
            continue;
        };
        let distance = dot(diff(q, p), direction).abs();
        if !distance.is_finite() || distance <= t {
            continue;
        }
        let angle = line_angle([-direction[1], direction[0], 0.]);
        gathered.clear();
        spatial.search(
            Bounds::segment(p, p),
            options.max_bubble_radius_m + t,
            &mut gathered,
        );
        let mut evidence = None;
        for &i in &gathered {
            let (family, a) = &families[i];
            if (p[2] - family.elevation_m).abs() > t
                || (q[2] - family.elevation_m).abs() > t
                || angular_distance(angle, *a) > ang
            {
                continue;
            }
            let Some(from_axis) = unique_axis(family, p, t) else {
                continue;
            };
            let Some(to_axis) = unique_axis(family, q, t) else {
                continue;
            };
            // Groups 13 and 14 mark actual extension-line origins, not
            // the possibly distant drawn dimension baseline (group 10).
            // Equal scalar stations on a disconnected plan are not witnesses.
            if from_axis == to_axis
                || !has_local_witness(family, from_axis, p, lines, options)
                || !has_local_witness(family, to_axis, q, lines, options)
            {
                continue;
            }
            let geometry_distance_m =
                (family.axes[to_axis].station_m - family.axes[from_axis].station_m).abs();
            let residual_m = (distance - geometry_distance_m).abs();
            if residual_m > t {
                continue;
            }
            if evidence.is_some() {
                evidence = None;
                break;
            }
            let nominal_m = authored.nominal_m.filter(|n| n.is_finite() && *n > 0.);
            let authored_residual_m = nominal_m.map(|n| (n - geometry_distance_m).abs());
            evidence = Some((
                i,
                AxisDimensionMatch {
                    dimension,
                    from_axis,
                    to_axis,
                    span_count: from_axis.abs_diff(to_axis),
                    geometry_distance_m,
                    dimension_distance_m: distance,
                    nominal_m,
                    residual_m,
                    authored_residual_m,
                    authored_distance_matches: authored_residual_m.map(|d| d <= t),
                },
            ));
        }
        if let Some((i, candidate)) = evidence {
            families[i].0.dimension_matches.push(candidate);
            matched += 1;
        }
    }
    matched
}

fn directed_family(family: &AxisFamily, tolerance: f64) -> Option<(bool, usize, Point)> {
    let mut prior_station = None;
    let mut prior_name = None;
    let mut ascending = None;
    for axis in &family.axes {
        let name = axis_name(&axis.label)?;
        if let Some((previous, station)) = prior_name.zip(prior_station) {
            if std::mem::discriminant(&previous) != std::mem::discriminant(&name)
                || axis.station_m - station <= tolerance
                || name == previous
                || ascending.is_some_and(|older| older != (name > previous))
            {
                return None;
            }
            ascending = Some(name > previous);
        }
        prior_name = Some(name);
        prior_station = Some(axis.station_m);
    }
    let numeric = matches!(prior_name?, AxisName::Numeric(_));
    if ascending? {
        Some((numeric, 0, family.station_direction))
    } else {
        Some((
            numeric,
            family.axes.len() - 1,
            family.station_direction.map(|v| -v),
        ))
    }
}

fn axis_point(station: &AxisStation, lines: &[ArchitecturalLine]) -> Option<(Point, Point, f64)> {
    let [a, b] = lines.get(station.witnesses.first()?.line)?.endpoints_m;
    let delta = diff(b, a);
    Some((a, unit(delta)?, delta[0].hypot(delta[1])))
}

fn register(
    families: &[(AxisFamily, f64)],
    lines: &[ArchitecturalLine],
    spatial: &FamilyIndex,
    options: AxisChainOptions,
) -> Vec<AxisGridRegistration> {
    let t = options.tolerance_m;
    let directed: Vec<_> = families
        .iter()
        .map(|(f, _)| {
            let (numeric, axis, positive) = directed_family(f, t)?;
            let segment = axis_point(&f.axes[axis], lines)?;
            Some((numeric, axis, positive, segment))
        })
        .collect();
    let mut registrations = Vec::new();
    let mut y_pairs = vec![0_u32; families.len()];
    let mut local = Vec::new();
    for (x_family, direction) in directed.iter().copied().enumerate() {
        let Some((true, x_origin_axis, x_positive, (a, u, ul))) = direction else {
            continue;
        };
        local.clear();
        spatial.search(Bounds::segment(a, add(a, u, ul)), t, &mut local);
        let mut found = None;
        let mut hits = 0;
        for &y_family in &local {
            let Some((false, y_origin_axis, y_positive, (b, v, vl))) = directed[y_family] else {
                continue;
            };
            if dot(x_positive, y_positive).abs() > options.angular_tolerance.sin() {
                continue;
            }
            let delta = diff(b, a);
            let det = cross(u, v);
            let s = cross(delta, v) / det;
            let r = cross(delta, u) / det;
            if s < -t || s > ul + t || r < -t || r > vl + t || delta[2].abs() > t {
                continue;
            }
            let origin_m = add(a, u, s);
            if finite(origin_m) {
                y_pairs[y_family] = y_pairs[y_family].saturating_add(1);
                hits += 1;
                found = Some(AxisGridRegistration {
                    origin_m,
                    x_positive,
                    y_positive,
                    x_family,
                    y_family,
                    x_origin_axis,
                    y_origin_axis,
                });
            }
        }
        if hits == 1 {
            registrations.extend(found);
        }
    }
    registrations.retain(|r| y_pairs[r.y_family] == 1);
    registrations
}

#[derive(Clone, Copy)]
struct UnlabeledTerminalCandidate {
    witness: UnlabeledBubbleTerminal,
    center: Point,
    inward: Point,
    angle: f64,
}

/// The named path remains strict. A separate actual opposed-terminal path
/// recovers ordered distances when circle labels are absent. A single bubble,
/// one row, or a loose parallel segment never invents a station family.
fn unlabeled_opposed_bubble_stations(
    lines: &[ArchitecturalLine],
    labels: &[ArchitecturalLabel],
    circles: &[AxisCircle],
    options: AxisChainOptions,
) -> (
    Vec<UnlabeledOpposedBubbleFamily>,
    Vec<UnlabeledBubbleTerminal>,
) {
    let t = options.tolerance_m;
    let label_index = PointIndex::new(
        labels
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                l.semantic_text_certified()
                    && finite(l.anchor_m)
                    && axis_name(&l.display_text).is_some()
            })
            .map(|(i, l)| (l.anchor_m, i))
            .collect(),
    );
    let circle_index = PointIndex::new(
        circles
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                finite(c.center_m)
                    && (options.min_bubble_radius_m..=options.max_bubble_radius_m)
                        .contains(&c.radius_m)
                    && label_index
                        .nearest(c.center_m, c.radius_m + t, |j| {
                            (labels[j].anchor_m[2] - c.center_m[2]).abs() <= t
                        })
                        .is_none()
            })
            .map(|(i, c)| (c.center_m, i))
            .collect(),
    );
    let mut terminals = Vec::new();
    for (line, item) in lines.iter().enumerate() {
        let [a, b] = item.endpoints_m;
        let span = diff(b, a);
        if !finite(a)
            || !finite(b)
            || span[2].abs() > t
            || span[0].hypot(span[1]) < options.min_axis_length_m
        {
            continue;
        }
        let Some(u) = unit(span) else { continue };
        for (endpoint, p) in [a, b].into_iter().enumerate() {
            let inward = if endpoint == 0 { u } else { [-u[0], -u[1], 0.] };
            let Some(circle) = circle_index.nearest(p, options.max_bubble_radius_m + t, |i| {
                let c = &circles[i];
                let rel = diff(c.center_m, p);
                cross(inward, rel).abs() <= t
                    && rel[2].abs() <= t
                    && dot(inward, rel) <= t
                    && norm2(rel) <= (c.radius_m + t).powi(2)
            }) else {
                continue;
            };
            terminals.push(UnlabeledTerminalCandidate {
                witness: UnlabeledBubbleTerminal {
                    line,
                    circle,
                    endpoint,
                },
                center: circles[circle].center_m,
                inward,
                angle: line_angle(u),
            });
        }
    }
    // Each circle can witness at most one terminal in the unnamed path.
    // Duplicate/branched geometry must not inflate the station count.
    terminals.sort_unstable_by_key(|c| c.witness.circle);
    let witnesses = terminals.iter().map(|c| c.witness).collect();
    let mut unique = Vec::new();
    let mut start = 0;
    while start < terminals.len() {
        let end = start
            + terminals[start..]
                .partition_point(|x| x.witness.circle == terminals[start].witness.circle);
        if end == start + 1 {
            unique.push(terminals[start]);
        }
        start = end;
    }
    unique.sort_unstable_by(|a, b| a.center[2].total_cmp(&b.center[2]));
    let mut output = Vec::new();
    let mut at = 0;
    while at < unique.len() {
        let elevation = unique[at].center[2];
        let end = at + unique[at..].partition_point(|c| c.center[2] - elevation <= t);
        let level = &mut unique[at..end];
        level.sort_unstable_by(|a, b| a.angle.total_cmp(&b.angle));
        if level.len() > 1 {
            let mut gap = PI - level[level.len() - 1].angle + level[0].angle;
            let mut cut = 0;
            for (i, p) in level.windows(2).enumerate() {
                if p[1].angle - p[0].angle > gap {
                    gap = p[1].angle - p[0].angle;
                    cut = i + 1;
                }
            }
            level.rotate_left(cut);
        }
        let mut i = 0;
        while i < level.len() {
            let angle = level[i].angle;
            let n = level[i..]
                .partition_point(|c| (c.angle - angle).rem_euclid(PI) <= options.angular_tolerance);
            let group = &level[i..i + n];
            opposed_station_rows(group, lines, angle, t, &mut output);
            i += n;
        }
        at = end;
    }
    (output, witnesses)
}

fn opposed_station_rows(
    terminals: &[UnlabeledTerminalCandidate],
    lines: &[ArchitecturalLine],
    angle: f64,
    tolerance: f64,
    output: &mut Vec<UnlabeledOpposedBubbleFamily>,
) {
    let Some(first) = terminals.first() else {
        return;
    };
    let direction = [angle.cos(), angle.sin(), 0.];
    let across = [-direction[1], direction[0], 0.];
    let origin = first.center;
    // A station bin has at most the local actual terminals on that station.
    let mut projected: Vec<_> = terminals
        .iter()
        .map(|c| {
            let d = diff(c.center, origin);
            (dot(d, across), dot(d, direction), c)
        })
        .collect();
    projected.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut pairs = Vec::new();
    let mut i = 0;
    while i < projected.len() {
        let end = i + projected[i..].partition_point(|c| c.0 - projected[i].0 <= tolerance);
        let stations = &mut projected[i..end];
        stations.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
        // Only neighbouring, facing terminals can describe one physical
        // local frame. Never pair across another observed terminal row.
        for pair in stations.windows(2) {
            let (sa, a, ca) = pair[0];
            let (sb, b, cb) = pair[1];
            let wa = ca.witness;
            let wb = cb.witness;
            if b - a <= tolerance
                || dot(ca.inward, direction) <= 0.
                || dot(cb.inward, direction) >= 0.
                || wa.line == wb.line
                || wa.circle == wb.circle
            {
                continue;
            }
            let la = &lines[wa.line];
            let lb = &lines[wb.line];
            if la.ordinal == lb.ordinal
                && la.source_line == lb.source_line
                && la.occurrence_path == lb.occurrence_path
            {
                continue;
            }
            // Finite source stubs must actually head toward their paired
            // terminal, without crossing beyond the opposite terminal.
            let ea = la.endpoints_m[1 - wa.endpoint];
            let eb = lb.endpoints_m[1 - wb.endpoint];
            if dot(diff(ea, cb.center), direction) > tolerance
                || dot(diff(eb, ca.center), direction) < -tolerance
            {
                continue;
            }
            pairs.push((a, b, sa, sb, wa, wb));
        }
        i = end;
    }
    // Opposite rows are separate local frames, not one global line cloud.
    pairs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut i = 0;
    while i < pairs.len() {
        let lo = pairs[i].0;
        let end = i + pairs[i..].partition_point(|p| p.0 - lo <= tolerance);
        let group = &mut pairs[i..end];
        group.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
        let mut j = 0;
        while j < group.len() {
            let upper = group[j].1;
            let k = j + group[j..].partition_point(|p| p.1 - upper <= tolerance);
            let slice = &mut group[j..k];
            slice.sort_unstable_by(|a, b| a.2.total_cmp(&b.2));
            // At least three distinct paired stations give two independent
            // observed spacings. Repeated stations are not independent evidence.
            if slice.len() >= 3
                && slice
                    .windows(2)
                    .all(|p| p[1].2 - p[0].2 > tolerance && p[1].3 - p[0].3 > tolerance)
            {
                let base = slice[0].2;
                let stations: Vec<_> = slice
                    .iter()
                    .map(|(_, _, a, b, wa, wb)| UnlabeledOpposedBubbleStation {
                        relative_station_m: a - base,
                        station_pair_residual_m: b - a,
                        terminals: [*wa, *wb],
                    })
                    .collect();
                let adjacent_spans_m = stations
                    .windows(2)
                    .map(|p| p[1].relative_station_m - p[0].relative_station_m)
                    .collect();
                output.push(UnlabeledOpposedBubbleFamily {
                    axis_direction: direction,
                    station_direction: across,
                    elevation_m: origin[2],
                    stations,
                    adjacent_spans_m,
                });
            }
            j = k;
        }
        i = end;
    }
}

pub fn axis_chain_evidence(
    lines: &[ArchitecturalLine],
    labels: &[ArchitecturalLabel],
    circles: &[AxisCircle],
    dimensions: &[AxisDimension],
    options: AxisChainOptions,
) -> Result<AxisChainEvidence, ArchitecturalEvidenceError> {
    if !options.tolerance_m.is_finite()
        || options.tolerance_m <= 0.
        || !(f64::EPSILON..0.1).contains(&options.angular_tolerance)
        || !options.min_axis_length_m.is_finite()
        || options.min_axis_length_m <= 0.
        || !options.min_bubble_radius_m.is_finite()
        || options.min_bubble_radius_m <= 0.
        || !options.max_bubble_radius_m.is_finite()
        || options.max_bubble_radius_m < options.min_bubble_radius_m
    {
        return Err(ArchitecturalEvidenceError::Options);
    }
    let candidates = labeled_lines(lines, labels, circles, options);
    let mut families = group_families(candidates, lines, circles, labels, options);
    let (matched_dimension_count, registrations) =
        if let Some(spatial) = FamilyIndex::for_families(&families, lines) {
            let count = match_dimensions(&mut families, lines, &spatial, dimensions, options);
            (count, register(&families, lines, &spatial, options))
        } else {
            (0, Vec::new())
        };
    let (unlabeled_opposed_bubble_stations, unlabeled_terminal_witnesses) =
        unlabeled_opposed_bubble_stations(lines, labels, circles, options);
    Ok(AxisChainEvidence {
        families: families.into_iter().map(|f| f.0).collect(),
        registrations,
        matched_dimension_count,
        unlabeled_opposed_bubble_stations,
        unlabeled_terminal_witnesses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exact_dxf_profile::label_locator::LabelSourceKey;

    struct Drawing {
        lines: Vec<ArchitecturalLine>,
        circles: Vec<AxisCircle>,
        labels: Vec<ArchitecturalLabel>,
        dimensions: Vec<AxisDimension>,
        angle: f64,
        origin: Point,
    }

    impl Drawing {
        fn new(angle: f64, origin: Point) -> Self {
            Self {
                angle,
                origin,
                lines: Vec::new(),
                circles: Vec::new(),
                labels: Vec::new(),
                dimensions: Vec::new(),
            }
        }

        fn point(&self, x: f64, y: f64) -> Point {
            let (s, c) = self.angle.sin_cos();
            [
                self.origin[0] + c * x - s * y,
                self.origin[1] + s * x + c * y,
                self.origin[2],
            ]
        }

        fn bubble(&mut self, center_m: Point, name: &str) {
            self.circles.push(AxisCircle {
                center_m,
                radius_m: 0.15,
            });
            self.labels.push(ArchitecturalLabel {
                source: LabelSourceKey {
                    line: 10_000 + self.labels.len(),
                    handle: Some(format!("{:X}", 4096 + self.labels.len())),
                array_cell: None,
                },
                occurrence_path: vec![],
                raw_text: name.into(),
                display_text: name.into(),
                text_encoding: None,
                anchor_m: center_m,
            });
        }

        fn line(&mut self, endpoints_m: [Point; 2]) {
            self.lines.push(ArchitecturalLine {
                ordinal: self.lines.len(),
                source_line: 100 + self.lines.len(),
                handle: Some(format!("{:X}", self.lines.len() + 100)),
                source_kind: "LINE".into(),
                occurrence_path: vec![],
                array_cells: vec![],
                segment: 0,
                endpoints_m,
            });
        }

        fn grid(&mut self) {
            // Reversing individual source lines must not alter axis direction.
            for (i, x) in [0., 3.265, 5.59, 9.375].into_iter().enumerate() {
                let a = self.point(x, -1.);
                let b = self.point(x, 21.25);
                self.bubble(self.point(x, -1.15), &(i + 1).to_string());
                self.line(if i % 2 == 0 { [a, b] } else { [b, a] });
            }
            for (i, y) in [0., 2.1, 6.075, 8.5, 12.8, 15.7, 19.05]
                .into_iter()
                .enumerate()
            {
                self.bubble(
                    self.point(-1.15, y),
                    &(char::from(b'A' + i as u8)).to_string(),
                );
                self.line([self.point(-1., y), self.point(11.2, y)]);
            }
        }

        fn dimension(&mut self, a: [f64; 2], b: [f64; 2], dir: [f64; 2], nominal_m: f64) {
            self.dimensions.push(AxisDimension {
                extension_points_m: [self.point(a[0], a[1]), self.point(b[0], b[1])],
                baseline_direction: diff(self.point(dir[0], dir[1]), self.origin),
                nominal_m: Some(nominal_m),
            });
        }

        fn report(&self) -> AxisChainEvidence {
            axis_chain_evidence(
                &self.lines,
                &self.labels,
                &self.circles,
                &self.dimensions,
                AxisChainOptions::default(),
            )
            .expect("valid fixture")
        }
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    fn vector_near(a: Point, b: Point) {
        for i in 0..3 {
            near(a[i], b[i]);
        }
    }

    #[test]
    fn unlabeled_opposed_terminal_chains_preserve_actual_relative_stations() {
        let mut d = Drawing::new(0.37, [19., -5., 0.]);
        for x in [0., 2.4, 7.1, 9.9] {
            for (y, inward) in [(0., 1.), (13., -1.)] {
                d.circles.push(AxisCircle {
                    center_m: d.point(x, y),
                    radius_m: 0.15,
                });
                let p = d.point(x, y + inward * 0.15);
                let q = d.point(x, y + inward * 2.);
                d.line(if inward > 0. { [p, q] } else { [q, p] });
            }
        }
        // Uncertified textual projection does not erase true geometric evidence.
        d.labels.push(ArchitecturalLabel {
            source: LabelSourceKey {
                line: 42,
                handle: Some("2A".into()),
                array_cell: None,
            },
            occurrence_path: vec![],
            raw_text: "A".into(),
            display_text: "A".into(),
            text_encoding: Some(crate::exact_dxf_profile::DxfTextEncodingEvidence {
                source_encoding: "mixed",
                declared_codepage: None,
                status: "uncertain",
                uncertified: true,
                invalid_value_lines: vec![42],
            }),
            anchor_m: d.circles[0].center_m,
        });
        let report = d.report();
        assert!(report.families.is_empty());
        assert!(report.registrations.is_empty());
        let family = &report.unlabeled_opposed_bubble_stations;
        assert_eq!(family.len(), 1);
        assert_eq!(family[0].stations.len(), 4);
        let spans = &family[0].adjacent_spans_m;
        // Station ordering is canonical to the actual line direction.
        assert!((spans.iter().sum::<f64>() - 9.9).abs() < 1e-8);
        assert!(family[0]
            .stations
            .iter()
            .all(|x| x.station_pair_residual_m.abs() < 1e-8
                && x.terminals[0].line != x.terminals[1].line));
        // Removing one opposed row leaves only one terminal per station.
        d.lines.retain(|l| l.ordinal % 2 == 0);
        let partial = d.report();
        assert!(partial.unlabeled_opposed_bubble_stations.is_empty());
        assert_eq!(partial.unlabeled_terminal_witnesses.len(), 4);
    }

    #[test]
    fn rotated_ninety_grade_multispan_reverse_and_adjacent_keep_source_order() {
        let mut d = Drawing::new(PI / 2., [29.125, -8.345, 6.25]);
        d.grid();
        d.dimension([3.5, 15.7], [3.5, 0.], [0., -1.], 15.7);
        d.dimension([9.375, 0.5], [5.59, 0.5], [-1., 0.], 3.785);
        d.dimension([4.2, 0.], [4.2, 19.05], [0., 1.], 19.05);
        let output = d.report();
        assert_eq!(output.matched_dimension_count, 3);
        let pose = &output.registrations[0];
        vector_near(pose.origin_m, d.origin);
        vector_near(pose.x_positive, [0., 1., 0.]);
        vector_near(pose.y_positive, [-1., 0., 0.]);
        let x = &output.families[pose.x_family];
        let y = &output.families[pose.y_family];
        assert_eq!(x.axes.len(), 4);
        assert_eq!(y.axes.len(), 7);
        assert_eq!((x.adjacent_spans.len(), y.adjacent_spans.len()), (3, 6));
        for (family, m, names, span, length) in [
            (x, &x.dimension_matches[0], ["4", "3"], 1, 3.785),
            (y, &y.dimension_matches[0], ["F", "A"], 5, 15.7),
            (y, &y.dimension_matches[1], ["A", "G"], 6, 19.05),
        ] {
            assert_eq!(m.span_count, span);
            assert_eq!(
                [
                    family.axes[m.from_axis].label.as_str(),
                    family.axes[m.to_axis].label.as_str()
                ],
                names
            );
            near(m.geometry_distance_m, length);
            near(m.dimension_distance_m, length);
            assert_eq!(m.authored_distance_matches, Some(true));
            let witness = &family.axes[m.from_axis].witnesses[0];
            assert!(d.lines[witness.line].handle.is_some());
            assert!(d.labels[witness.bubbles[0].label].source.handle.is_some());
        }
    }

    #[test]
    fn oblique_decimal_grid_accepts_four_mm_mismatch_and_preserves_override_residual() {
        let angle = 31.0_f64.to_radians();
        let mut d = Drawing::new(angle, [-57.013, 86.033, -2.7]);
        d.grid();
        d.dimension([0.001, 1.2], [9.372, 1.2], [1., 0.], 9.375);
        d.dimension([2.4, 0.], [2.4, 19.05], [0., 1.], 19.033);
        let output = d.report();
        assert_eq!(output.matched_dimension_count, 2);
        let pose = &output.registrations[0];
        vector_near(pose.origin_m, d.origin);
        vector_near(pose.x_positive, [angle.cos(), angle.sin(), 0.]);
        vector_near(pose.y_positive, [-angle.sin(), angle.cos(), 0.]);
        let geometric = &output.families[pose.x_family].dimension_matches[0];
        near(geometric.residual_m, 0.004);
        assert_eq!(geometric.span_count, 3);
        assert_eq!(geometric.authored_distance_matches, Some(true));
        let overridden = &output.families[pose.y_family].dimension_matches[0];
        near(
            overridden
                .authored_residual_m
                .expect("authored numeric value"),
            0.017,
        );
        assert_eq!(overridden.authored_distance_matches, Some(false));
    }

    #[test]
    fn dimensions_on_two_elevations_do_not_cross_associate() {
        let mut d = Drawing::new(0.11, [244.25, 71.015, 5.25]);
        d.grid();
        d.dimension([0., 1.2], [9.375, 1.2], [1., 0.], 9.375);
        d.origin[2] += 3.9;
        d.grid();
        d.dimension([0., 1.2], [9.375, 1.2], [1., 0.], 9.375);
        let output = d.report();
        assert_eq!(output.registrations.len(), 2);
        assert_eq!(output.matched_dimension_count, 2);
        for pose in output.registrations {
            let family = &output.families[pose.x_family];
            assert_eq!(family.dimension_matches.len(), 1);
            let reference = family.dimension_matches[0].dimension;
            near(
                pose.origin_m[2],
                d.dimensions[reference].extension_points_m[0][2],
            );
        }
    }

    #[test]
    fn angular_seam_and_repeat_bubble_preserve_order_without_duplicate_station() {
        let mut d = Drawing::new(0., [0., 0., 0.]);
        for (i, deviation) in [0.0002, -0.0001, 0., 0.0001].into_iter().enumerate() {
            let station = f64::from(i as u32) * 3.;
            let name = char::from(b'A' + i as u8).to_string();
            d.bubble([-1., station, 0.], &name);
            d.bubble([9., station + deviation, 0.], &name);
            d.line([[-1., station, 0.], [9., station + deviation, 0.]]);
            if i == 2 {
                d.line([[9., station, 0.], [-1., station, 0.]]);
            }
        }
        d.dimension([1., 0.], [1., 9.], [0., 1.], 9.);
        let output = d.report();
        assert_eq!(output.families.len(), 1);
        let family = &output.families[0];
        assert_eq!(family.axes.len(), 4);
        assert_eq!(family.dimension_matches[0].span_count, 3);
        let c = family.axes.iter().find(|a| a.label == "C").expect("axis C");
        assert_eq!(c.witnesses.len(), 2);
        assert!(c.witnesses.iter().all(|w| w.bubbles.len() == 2));
    }

    #[test]
    fn side_by_side_plans_get_local_frames_and_reject_remote_extension_origins() {
        let left_origin = [0.125, -9.175, 2.5];
        let mut d = Drawing::new(37.0_f64.to_radians(), left_origin);
        d.grid();
        d.dimension([0., -1.3], [9.375, -1.3], [1., 0.], 9.375);
        d.dimension([2.4, 0.], [2.4, 19.05], [0., 1.], 19.05);
        let right_origin = d.point(90., 0.);
        d.origin = right_origin;
        d.grid();
        d.dimension([0., 1.2], [9.375, 1.2], [1., 0.], 9.375);
        d.dimension([2.4, 0.], [2.4, 19.05], [0., 1.], 19.05);
        // Same circle stations and nominal length but no finite source axis
        // under either extension origin, unlike the small bubble-sized gap.
        d.dimension([0., 50.], [9.375, 50.], [1., 0.], 9.375);
        let output = d.report();
        assert_eq!(output.families.len(), 4);
        assert_eq!(output.registrations.len(), 2);
        assert_eq!(output.matched_dimension_count, 4);
        for pose in &output.registrations {
            let is_left = norm2(diff(pose.origin_m, left_origin)) < 1.;
            vector_near(
                pose.origin_m,
                if is_left { left_origin } else { right_origin },
            );
            let x = &output.families[pose.x_family];
            let y = &output.families[pose.y_family];
            assert_eq!(
                x.dimension_matches[0].dimension,
                if is_left { 0 } else { 2 }
            );
            assert_eq!(
                y.dimension_matches[0].dimension,
                if is_left { 1 } else { 3 }
            );
        }
    }

    #[test]
    fn unresolved_geometry_never_guesses_a_dimension_or_origin() {
        let mut d = Drawing::new(0., [0., 0., 0.]);
        d.grid();
        d.dimension([0.006, 1.2], [9.375, 1.2], [1., 0.], 9.375);
        let report = d.report();
        assert_eq!(report.matched_dimension_count, 0);
        assert_eq!(report.registrations.len(), 1);
        // Same geometry, different duplicate axes names: no increasing numeric order.
        d.labels[2].display_text = "1".into();
        assert!(d.report().registrations.is_empty());
    }
}
