//! Shared parameter-space polygon triangulation and trim-display utilities.
//! The original numerical policies are retained; this is not a solid
//! certification or a replacement for canonical analytic topology.

/// Signed area of a UV polygon (positive when counter-clockwise).
pub(crate) fn uv_signed_area(polygon: &[[f64; 2]]) -> f64 {
    let count = polygon.len();
    if count < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for i in 0..count {
        let a = polygon[i];
        let b = polygon[(i + 1) % count];
        area += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * area
}

/// Drops repeated consecutive points and a repeated closing point.
/// Points closer than `eps` count as the same point; non-finite
/// points are dropped.
pub(crate) fn clean_uv_polygon(points: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &point in points {
        if !point[0].is_finite() || !point[1].is_finite() {
            continue;
        }
        if let Some(&last) = out.last() {
            if (point[0] - last[0]).abs() <= eps && (point[1] - last[1]).abs() <= eps {
                continue;
            }
        }
        out.push(point);
    }
    while out.len() > 1 {
        let first = out[0];
        let last = out[out.len() - 1];
        if (first[0] - last[0]).abs() <= eps && (first[1] - last[1]).abs() <= eps {
            out.pop();
        } else {
            break;
        }
    }
    out
}

pub(crate) fn uv_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Strictly-inside test (points on an edge do not count).
fn point_strictly_in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    const EPS: f64 = 1e-14;
    let d1 = (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1]);
    let d2 = (p[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (p[1] - c[1]);
    let d3 = (p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1]);
    (d1 > EPS && d2 > EPS && d3 > EPS) || (d1 < -EPS && d2 < -EPS && d3 < -EPS)
}

pub(crate) fn max_u(polygon: &[[f64; 2]]) -> f64 {
    polygon
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Finds the bridge that splices `hole` into `outer`: a ray from the
/// hole's right-most vertex hits the nearest outer edge, and any outer
/// vertex inside the resulting triangle wins when it is closer to the
/// ray.  Returns `(outer_index, hole_index)`.
pub(crate) fn bridge_hole(outer: &[[f64; 2]], hole: &[[f64; 2]]) -> Option<(usize, usize)> {
    let (hole_index, hole_vertex) = hole
        .iter()
        .enumerate()
        .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))?;
    let mut best_distance = f64::INFINITY;
    let mut best: Option<(usize, [f64; 2])> = None;
    let count = outer.len();
    for i in 0..count {
        let a = outer[i];
        let b = outer[(i + 1) % count];
        let dv = b[1] - a[1];
        if dv.abs() <= 1e-15 {
            continue;
        }
        let s = (hole_vertex[1] - a[1]) / dv;
        if !(0.0..=1.0).contains(&s) {
            continue;
        }
        let x = a[0] + (b[0] - a[0]) * s;
        if x < hole_vertex[0] {
            continue;
        }
        let distance = x - hole_vertex[0];
        if distance >= best_distance {
            continue;
        }
        // Through the interior of an edge the ray leaves next to the
        // endpoint with the larger x; through a vertex, next to that
        // vertex itself.
        let (candidate, hit) = if s <= 1e-12 {
            (i, a)
        } else if s >= 1.0 - 1e-12 {
            ((i + 1) % count, b)
        } else if a[0] >= b[0] {
            (i, [x, hole_vertex[1]])
        } else {
            ((i + 1) % count, [x, hole_vertex[1]])
        };
        best_distance = distance;
        best = Some((candidate, hit));
    }
    let Some((candidate, hit)) = best else {
        // No ray hit: fall back to the nearest outer vertex.
        let (index, _) = outer.iter().enumerate().min_by(|a, b| {
            let da = (a.1[0] - hole_vertex[0]).powi(2) + (a.1[1] - hole_vertex[1]).powi(2);
            let db = (b.1[0] - hole_vertex[0]).powi(2) + (b.1[1] - hole_vertex[1]).powi(2);
            da.total_cmp(&db)
        })?;
        return Some((index, hole_index));
    };
    let corner = outer[candidate];
    let mut best = candidate;
    let mut best_tan = f64::INFINITY;
    for (index, point) in outer.iter().enumerate() {
        if point[0] < hole_vertex[0]
            || !point_strictly_in_triangle(*point, *hole_vertex, hit, corner)
        {
            continue;
        }
        let dx = point[0] - hole_vertex[0];
        let tan = if dx.abs() < 1e-15 {
            f64::INFINITY
        } else {
            (point[1] - hole_vertex[1]).abs() / dx
        };
        if tan < best_tan {
            best_tan = tan;
            best = index;
        }
    }
    Some((best, hole_index))
}

/// Keep the existing geometric bridge choice, but identify its occurrence in
/// the weakly-simple display polygon. A previous zero-width bridge visits its
/// endpoints twice. Those visits have different incident edges and interior
/// wedges; a later hole cannot splice into the exterior wedge just because
/// its coordinates match the right endpoint.
///
/// Only redirect an exterior occurrence to a unique, strictly interior visit
/// of the exact same vertex. Leave single vertices, ambiguous/boundary cases
/// and all already admissible choices unchanged. The caller still runs the
/// complete triangulation, directed trim and packed-coordinate certificates.
/// The shared construction/Boolean bridge path above is deliberately untouched.
pub(crate) fn bridge_hole_for_display(
    outer: &[[f64; 2]],
    hole: &[[f64; 2]],
) -> Option<(usize, usize)> {
    let (original, h) = bridge_hole(outer, hole)?;
    let vertex = outer[original];
    let target = hole[h];
    if !outer.iter().enumerate().any(|(i, p)| i != original && *p == vertex) {
        return Some((original, h));
    }
    // The polygon is CCW with clockwise holes spliced in. At a convex visit
    // both incident left half-planes must contain the ray; at a reflex visit
    // either is sufficient. Closed tests preserve a historical choice on
    // the boundary; the replacement must instead be strictly interior.
    let wedge = |i: usize, strict: bool| {
        let prev = outer[(i + outer.len() - 1) % outer.len()];
        let next = outer[(i + 1) % outer.len()];
        let incoming = uv_cross(prev, vertex, target);
        let outgoing = uv_cross(vertex, next, target);
        let turn = uv_cross(prev, vertex, next);
        let inside = |side: f64| if strict { side > 0.0 } else { side >= 0.0 };
        if turn < 0.0 { inside(incoming) || inside(outgoing) }
        else { inside(incoming) && inside(outgoing) }
    };
    if wedge(original, false) {
        return Some((original, h));
    }
    let mut alternatives = outer.iter().enumerate().filter_map(|(i, p)| {
        (i != original && *p == vertex && wedge(i, true)).then_some(i)
    });
    let selected = match (alternatives.next(), alternatives.next()) {
        (Some(i), None) => i,
        _ => original,
    };
    Some((selected, h))
}
/// Splices `hole` into `outer` through a zero-width bridge.
pub(crate) fn merge_hole(
    outer: &mut Vec<[f64; 2]>,
    hole: &[[f64; 2]],
    outer_index: usize,
    hole_index: usize,
) {
    let mut merged: Vec<[f64; 2]> = Vec::with_capacity(outer.len() + hole.len() + 2);
    merged.extend_from_slice(&outer[..=outer_index]);
    for k in 0..hole.len() {
        merged.push(hole[(hole_index + k) % hole.len()]);
    }
    merged.push(hole[hole_index]);
    merged.extend_from_slice(&outer[outer_index..]);
    *outer = merged;
}

/// Ear-clipping triangulation of a simple (or hole-bridged) polygon.
/// Every triangle is returned counter-clockwise.
pub(crate) fn ear_clip(polygon: &[[f64; 2]]) -> Vec<[usize; 3]> {
    ear_clip_impl(polygon, false)
}

// For certified simple trims a vertex on an ear diagonal blocks the cut.
// Never silently drop it or force a fallback cut across a concavity.
// Keep the weakly simple hole-bridge path unchanged.
pub(crate) fn ear_clip_impl(polygon: &[[f64; 2]], strict: bool) -> Vec<[usize; 3]> {
    ear_clip_with_rank(polygon, strict, None)
}

/// Display-only alternative internal diagonals. The authoritative f64 trim
/// predicates stay unchanged; the rank rejects ears which would invert or
/// collapse in the actual f32 draw buffer. Other callers retain first-ear order.
pub(crate) fn ear_clip_ranked(
    polygon: &[[f64; 2]],
    rank: &dyn Fn([usize; 3]) -> Option<f64>,
) -> Vec<[usize; 3]> {
    ear_clip_with_rank(polygon, true, Some(rank))
}
fn ear_clip_with_rank(
    polygon: &[[f64; 2]],
    strict: bool,
    rank: Option<&dyn Fn([usize; 3]) -> Option<f64>>,
) -> Vec<[usize; 3]> {
    let mut indices: Vec<usize> = (0..polygon.len()).collect();
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    let mut guard = 0usize;
    let max_guard = polygon.len() * polygon.len() + 32;
    while indices.len() > 3 && guard < max_guard {
        guard += 1;
        let count = indices.len();
        let mut best: Option<(usize, f64)> = None;
        let mut clipped = false;
        let mut ranked: Option<(usize, [usize; 3], f64)> = None;
        for k in 0..count {
            let ia = indices[(k + count - 1) % count];
            let ib = indices[k];
            let ic = indices[(k + 1) % count];
            let a = polygon[ia];
            let b = polygon[ib];
            let c = polygon[ic];
            let cross = uv_cross(a, b, c);
            if cross <= 1e-18 {
                continue;
            }
            let score = if let Some(rank) = rank {
                let Some(s) = rank([ia, ib, ic]) else {
                    continue;
                };
                if ranked.as_ref().is_some_and(|(_, _, best)| s <= *best) {
                    continue;
                }
                Some(s)
            } else {
                None
            };
            let mut blocked = false;
            for &index in &indices {
                if index == ia || index == ib || index == ic {
                    continue;
                }
                let p = polygon[index];
                // A zero-width hole bridge visits each endpoint twice.
                // Do not let the duplicate vertex block its own ear.
                if strict && (p == a || p == b || p == c) {
                    continue;
                }
                let inside = if strict {
                    uv_cross(a, b, p) >= -1e-14
                        && uv_cross(b, c, p) >= -1e-14
                        && uv_cross(c, a, p) >= -1e-14
                } else {
                    point_strictly_in_triangle(p, a, b, c)
                };
                if inside {
                    blocked = true;
                    break;
                }
            }
            if blocked {
                continue;
            }
            if let Some(score) = score {
                ranked = Some((k, [ia, ib, ic], score));
                continue;
            }
            triangles.push([ia, ib, ic]);
            indices.remove(k);
            clipped = true;
            break;
        }
        if let Some((k, tri, _)) = ranked {
            triangles.push(tri);
            indices.remove(k);
            continue;
        }
        if clipped {
            continue;
        }
        if strict {
            return Vec::new();
        }
        // Degenerate configuration: clip the most convex vertex anyway
        // so the loop always terminates.
        for k in 0..count {
            let ia = indices[(k + count - 1) % count];
            let ib = indices[k];
            let ic = indices[(k + 1) % count];
            let cross = uv_cross(polygon[ia], polygon[ib], polygon[ic]);
            if best.is_none() || cross > best.unwrap().1 {
                best = Some((k, cross));
            }
        }
        let Some((k, cross)) = best else { break };
        let ia = indices[(k + count - 1) % count];
        let ib = indices[k];
        let ic = indices[(k + 1) % count];
        if cross.abs() > 1e-18 {
            if cross > 0.0 {
                triangles.push([ia, ib, ic]);
            } else {
                triangles.push([ia, ic, ib]);
            }
        }
        indices.remove(k);
    }
    if indices.len() == 3 {
        let cross = uv_cross(
            polygon[indices[0]],
            polygon[indices[1]],
            polygon[indices[2]],
        );
        if strict
            && (cross <= 1e-18
                || rank.is_some_and(|r| r([indices[0], indices[1], indices[2]]).is_none()))
        {
            return Vec::new();
        }
        if cross.abs() > 1e-18 {
            if cross > 0.0 {
                triangles.push([indices[0], indices[1], indices[2]]);
            } else {
                triangles.push([indices[0], indices[2], indices[1]]);
            }
        }
    }
    triangles
}
