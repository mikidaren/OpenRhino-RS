//! Bounded faces of the actual finite input lines, not an operand Boolean.
use super::{deg, finite, rounded_add, trim_line_point, Point2, R, LINE_EDIT_TOLERANCE};
use super::split_extend::line_cross;
use std::collections::{BTreeMap, BTreeSet};

const OP: &str = "line_arrangement";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceSpan {
    /// Index in the input segment slice. Reversed boundary uses have from > to.
    pub source: usize,
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone)]
pub struct BoundaryEdge {
    pub start: Point2,
    pub end: Point2,
    pub sources: Vec<SourceSpan>,
}

#[derive(Debug, Clone)]
pub struct LineRegion {
    pub outer: Vec<BoundaryEdge>,
    pub holes: Vec<Vec<BoundaryEdge>>,
}

#[derive(Debug)]
pub struct LineArrangement {
    pub regions: Vec<LineRegion>,
    vertices: Vec<Point2>,
    edges: Vec<HalfEdge>,
    outgoing: Vec<Vec<usize>>,
    left_faces: Vec<Option<usize>>,
}

#[derive(Debug)]
pub struct LineRegionSelection {
    pub regions: Vec<LineRegion>,
    /// Ascending, merged source intervals that contribute to output boundaries.
    /// No interval is reported solely because its surrounding face was selected.
    pub used_spans: Vec<SourceSpan>,
}

impl LineArrangement {
    /// A pick on a boundary has no unique face; a pick on a dangling wire
    /// can still identify its surrounding face.
    pub fn region_at(&self, p: Point2) -> Option<usize> {
        if !finite(p) { return None; }
        self.regions.iter().position(|r| {
            location(&r.outer, p, LINE_EDIT_TOLERANCE) == Location::Inside
                && r.holes.iter().all(|h| location(h, p, LINE_EDIT_TOLERANCE) == Location::Outside)
        })
    }

    /// Original source spans on all undirected split edges, including open
    /// lines. Used when a mixed circular arrangement needs coincident linear
    /// intervals consolidated before adding analytic arcs.
    pub fn split_edges(&self) -> Vec<BoundaryEdge> {
        self.edges.iter().step_by(2).map(|e|BoundaryEdge {
            start:self.vertices[e.from],end:self.vertices[e.to],sources:e.sources.clone(),
        }).collect()
    }

    /// Select regions by parity of authored closed-boundary groups. Every
    /// crossing toggles the groups carried by its original spans, including
    /// coincident edges. No arbitrary interior sample or triangulation is
    /// needed, even when a ring lies wholly inside another ring.
    pub fn parity_regions(&self, source_masks: &[u8], required: u8) -> R<Vec<LineRegion>> {
        let outside = self.regions.len();
        let mut neighbors = vec![Vec::new(); outside + 1];
        for e in (0..self.edges.len()).step_by(2) {
            let a = self.left_faces[e].unwrap_or(outside);
            let b = self.left_faces[e ^ 1].unwrap_or(outside);
            let mask = self.edges[e].sources.iter().try_fold(0_u8, |mask, span|
                source_masks.get(span.source).map(|&v| mask ^ v)
                    .ok_or_else(|| deg(OP, "missing parity boundary group")))?;
            if a == b {
                if mask != 0 { return Err(deg(OP, "open parity boundary")); }
                continue;
            }
            neighbors[a].push((b, mask));
            neighbors[b].push((a, mask));
        }
        let mut labels = vec![None; outside + 1];
        labels[outside] = Some(0_u8);
        let mut queue = std::collections::VecDeque::from([outside]);
        while let Some(a) = queue.pop_front() {
            let here = labels[a].unwrap_or(0);
            for &(b, mask) in &neighbors[a] {
                let target = here ^ mask;
                match labels[b] {
                    None => {labels[b] = Some(target); queue.push_back(b);}
                    Some(got) if got != target => return Err(deg(OP,"inconsistent closed-boundary parity")),
                    _=>{}
                }
            }
        }
        if labels.iter().any(Option::is_none) {return Err(deg(OP,"unreachable closed-boundary region"));}
        let selected = (0..outside).filter(|&i| labels[i].is_some_and(|v| v & required == required)).collect();
        Ok(self.selected_regions(&selected, true).regions)
    }

    pub fn toggle(&self, selected: &mut BTreeSet<usize>, p: Point2) -> Option<usize> {
        let face = self.region_at(p)?;
        if !selected.remove(&face) {
            selected.insert(face);
        }
        Some(face)
    }

    pub fn selected_regions(&self, selected: &BTreeSet<usize>, combine: bool) -> LineRegionSelection {
        let regions = if combine {
            let includes = |edge: usize| self.left_faces[edge].is_some_and(|id| selected.contains(&id));
            let keep = (0..self.edges.len())
                .map(|e| includes(e) && !includes(e ^ 1))
                .collect::<Vec<_>>();
            build_regions(&self.vertices, &self.edges, cycles(&self.edges, &self.outgoing, &keep)).0
        } else {
            selected.iter().filter_map(|&id| self.regions.get(id).cloned()).collect()
        };
        let mut spans = regions.iter().flat_map(|r| {
            r.outer.iter().chain(r.holes.iter().flatten())
                .flat_map(|edge| &edge.sources)
                .map(|s| SourceSpan {
                    source: s.source, from: s.from.min(s.to), to: s.from.max(s.to),
                })
        }).collect::<Vec<_>>();
        spans.sort_by(|a, b| a.source.cmp(&b.source).then_with(|| a.from.total_cmp(&b.from)));
        let mut used_spans: Vec<SourceSpan> = Vec::new();
        for span in spans {
            if let Some(last) = used_spans.last_mut() {
                if last.source == span.source && span.from <= last.to {
                    last.to = last.to.max(span.to);
                    continue;
                }
            }
            used_spans.push(span);
        }
        LineRegionSelection { regions, used_spans }
    }

}

fn diff(a: Point2, b: Point2) -> [Point2; 2] {
    std::array::from_fn(|i| {
        let (hi, lo) = rounded_add(a[i], -b[i]);
        [lo, hi]
    })
}

fn length(a: Point2, b: Point2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn axis(a: Point2, b: Point2) -> usize {
    usize::from((a[1] - b[1]).abs() > (a[0] - b[0]).abs())
}

fn parameter(a: Point2, b: Point2, p: Point2) -> f64 {
    let i = axis(a, b);
    (p[i] - a[i]) / (b[i] - a[i])
}

/// Shared point and its parameters on both finite segments. Collinear overlap
/// is split at the actual authored endpoints, retaining both source owners.
fn intersections([a, b]: [Point2; 2], [c, d]: [Point2; 2]) -> R<Vec<(f64, f64, Point2)>> {
    let (u, v, delta) = (diff(b, a), diff(d, c), diff(c, a));
    let den = line_cross(u, v);
    let (tn, sn) = (line_cross(delta, v), line_cross(delta, u));
    if ![den, tn, sn].iter().all(|x| x.is_finite()) {
        return Err(deg(OP, "intersection cannot be resolved at model precision"));
    }
    if den == 0. {
        if sn != 0. { return Ok(vec![]); }
        return Ok([a, b, c, d].into_iter().filter_map(|p| {
            let (t, s) = (parameter(a, b, p), parameter(c, d, p));
            ((0. ..=1.).contains(&t) && (0. ..=1.).contains(&s)).then_some((t, s, p))
        }).collect());
    }
    let (t, s) = (tn / den, sn / den);
    if !(0. ..=1.).contains(&t) || !(0. ..=1.).contains(&s) { return Ok(vec![]); }
    let p = trim_line_point(a, b, t, OP)?;
    let q = trim_line_point(c, d, s, OP)?;
    if length(p, q) > LINE_EDIT_TOLERANCE {
        return Err(deg(OP, "intersection endpoints disagree at model precision"));
    }
    let shared = if s == 0. || s == 1. { q } else { p };
    Ok(vec![(t, s, shared)])
}

#[derive(Clone, Copy, PartialEq)]
enum Location { Outside, Inside, Boundary }

fn location(ring: &[BoundaryEdge], p: Point2, tolerance: f64) -> Location {
    let mut inside = false;
    for &BoundaryEdge { start: a, end: b, .. } in ring {
        let side = line_cross(diff(b, a), diff(p, a));
        if side.abs() <= tolerance * length(a, b)
            && (0. ..=1.).contains(&parameter(a, b, p))
        {
            return Location::Boundary;
        }
        // Half-open crossing counts shared vertices once.
        if (a[1] > p[1]) != (b[1] > p[1]) && (side > 0.) == (b[1] > a[1]) {
            inside = !inside;
        }
    }
    if inside { Location::Inside } else { Location::Outside }
}

fn signed_area(ring: &[BoundaryEdge]) -> f64 {
    let origin = ring[0].start;
    ring.iter().map(|e| line_cross(diff(e.start, origin), diff(e.end, origin))).sum()
}

#[derive(Debug)]
struct HalfEdge {
    from: usize,
    to: usize,
    sources: Vec<SourceSpan>,
}

fn cycles(edges: &[HalfEdge], outgoing: &[Vec<usize>], keep: &[bool]) -> Vec<Vec<usize>> {
    let mut next = vec![0; edges.len()];
    for ring in outgoing {
        let Some(mut preceding) = ring.iter().copied().rfind(|&i| keep[i]) else {
            continue;
        };
        for &edge in ring {
            if keep[edge ^ 1] {
                next[edge ^ 1] = preceding;
            }
            if keep[edge] {
                preceding = edge;
            }
        }
    }
    let mut seen = vec![false; edges.len()];
    let mut rings = Vec::new();
    for start in 0..edges.len() {
        if !keep[start] || seen[start] { continue; }
        let mut ring = Vec::new();
        let mut e = start;
        while !seen[e] {
            seen[e] = true;
            ring.push(e);
            e = next[e];
        }
        rings.push(ring);
    }
    rings
}

/// Build the line region graph in an already established model-space plane.
/// Open inputs, crossing lines, shared boundaries, and nested loops all use
/// the same topology; no input is implicitly closed.
pub fn arrange_lines(lines: &[[Point2; 2]]) -> R<LineArrangement> {
    let mut vertices = Vec::new();
    let mut keys = BTreeMap::new();
    let mut vertex = |p: Point2| {
        let key = p.map(|x| if x == 0. { 0 } else { x.to_bits() });
        *keys.entry(key).or_insert_with(|| {
            vertices.push(p);
            vertices.len() - 1
        })
    };
    let mut cuts = Vec::with_capacity(lines.len());
    for &[a, b] in lines {
        if !finite(a) || !finite(b) || a == b || !length(a, b).is_finite() {
            return Err(deg(OP, "expected a finite noncollapsed input span"));
        }
        cuts.push(vec![(0., vertex(a)), (1., vertex(b))]);
    }
    for (i, &a) in lines.iter().enumerate() {
        for (j, &b) in lines.iter().enumerate().skip(i + 1) {
            if (0..2).any(|k| a[0][k].max(a[1][k]) < b[0][k].min(b[1][k])
                || b[0][k].max(b[1][k]) < a[0][k].min(a[1][k]))
            { continue; }
            for (t, s, p) in intersections(a, b)? {
                let v = vertex(p);
                cuts[i].push((t, v));
                cuts[j].push((s, v));
            }
        }
    }
    // Different pair events at an identical parameter on a common rail
    // denote one node. Unite those witnesses, not merely nearby world points.
    fn root(roots: &mut [usize], mut i: usize) -> usize {
        while roots[i] != i {
            roots[i] = roots[roots[i]];
            i = roots[i];
        }
        i
    }
    let mut roots = (0..vertices.len()).collect::<Vec<_>>();
    for cut in &mut cuts {
        cut.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in cut.windows(2) {
            let ((t, u), (s, v)) = (pair[0], pair[1]);
            if t == s {
                let (a, b) = (root(&mut roots, u), root(&mut roots, v));
                if length(vertices[a], vertices[b]) > LINE_EDIT_TOLERANCE {
                    return Err(deg(OP, "distinct intersections share one source parameter"));
                }
                roots[a.max(b)] = a.min(b);
            }
        }
    }
    let mut edges = Vec::<HalfEdge>::new();
    let mut by_pair = BTreeMap::<(usize, usize), usize>::new();
    for (source, mut cut) in cuts.into_iter().enumerate() {
        for (_, v) in &mut cut {
            let canonical = root(&mut roots, *v);
            if length(vertices[*v], vertices[canonical]) > LINE_EDIT_TOLERANCE {
                return Err(deg(OP, "intersection cannot share a vertex at model precision"));
            }
            *v = canonical;
        }
        cut.dedup();
        for pair in cut.windows(2) {
            let ((from, u), (to, v)) = (pair[0], pair[1]);
            if u == v { continue; }
            if from == to {
                return Err(deg(OP, "distinct intersections collapse to one source parameter"));
            }
            let e = *by_pair.entry((u, v)).or_insert_with(|| {
                let e = edges.len();
                edges.push(HalfEdge { from: u, to: v, sources: vec![] });
                edges.push(HalfEdge { from: v, to: u, sources: vec![] });
                e
            });
            by_pair.insert((v, u), e ^ 1);
            edges[e].sources.push(SourceSpan { source, from, to });
            edges[e ^ 1].sources.push(SourceSpan { source, from: to, to: from });
        }
    }

    let mut outgoing = vec![Vec::<usize>::new(); vertices.len()];
    for (i, e) in edges.iter().enumerate() { outgoing[e.from].push(i); }
    for (i, ring) in outgoing.iter_mut().enumerate() {
        let origin = vertices[i];
        let upper = |p: Point2| p[1] > origin[1] || (p[1] == origin[1] && p[0] >= origin[0]);
        ring.sort_by(|&a, &b| {
            let (p, q) = (vertices[edges[a].to], vertices[edges[b].to]);
            upper(q).cmp(&upper(p)).then_with(|| {
                let turn = line_cross(diff(p, origin), diff(q, origin));
                if turn > 0. { std::cmp::Ordering::Less }
                else if turn < 0. { std::cmp::Ordering::Greater }
                else { length(origin, p).total_cmp(&length(origin, q)) }
            })
        });
    }
    let mut keep = vec![true; edges.len()];
    for ring in cycles(&edges, &outgoing, &keep) {
        let set: BTreeSet<_> = ring.iter().copied().collect();
        for e in ring {
            if set.contains(&(e ^ 1)) { keep[e] = false; }
        }
    }

    let (regions, left_faces) = build_regions(&vertices, &edges, cycles(&edges, &outgoing, &keep));
    Ok(LineArrangement { regions, vertices, edges, outgoing, left_faces })
}

fn build_regions(
    vertices: &[Point2],
    edges: &[HalfEdge],
    cycles: Vec<Vec<usize>>,
) -> (Vec<LineRegion>, Vec<Option<usize>>) {
    let (mut regions, mut holes) = (Vec::new(), Vec::new());
    let mut left_faces = vec![None; edges.len()];
    for cycle in cycles {
        let ring: Vec<_> = cycle.iter().map(|&i| {
            let e = &edges[i];
            BoundaryEdge { start: vertices[e.from], end: vertices[e.to], sources: e.sources.clone() }
        }).collect();
        let area = signed_area(&ring);
        if area > 0. {
            for e in cycle { left_faces[e] = Some(regions.len()); }
            regions.push(LineRegion { outer: ring, holes: vec![] });
        } else if area < 0. {
            holes.push((ring, cycle));
        }
    }

    // A disconnected clockwise ring belongs to the smallest enclosing
    // positive face, not to its own counterclockwise twin.
    for (hole, cycle) in holes {
        let owner = regions.iter().enumerate().filter(|(_, r)| {
            hole.iter().any(|edge| location(&r.outer, edge.start, 0.) == Location::Inside)
                && hole.iter().all(|edge| location(&r.outer, edge.start, 0.) != Location::Outside)
        }).min_by(|(_, a), (_, b)| signed_area(&a.outer).total_cmp(&signed_area(&b.outer)))
            .map(|(i, _)| i);
        if let Some(i) = owner {
            for e in cycle { left_faces[e] = Some(i); }
            regions[i].holes.push(hole);
        }
    }
    (regions, left_faces)
}

#[cfg(test)]
#[path = "line_arrangement_tests.rs"]
mod tests;
