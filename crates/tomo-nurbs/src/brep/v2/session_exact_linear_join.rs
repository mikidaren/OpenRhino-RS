//! Unordered straight-edge selection is a 3D endpoint graph. Keep exact joins
//! intact and repair only unique gaps between free endpoints at model tolerance.
use super::*;
type Key = [u64; 3];
type Adjacency = BTreeMap<Key, Vec<(usize, Key)>>;

fn key(p: Vec3) -> Key {
    [p.x, p.y, p.z].map(|x| if x == 0. { 0 } else { x.to_bits() })
}

fn link(adjacency: &mut Adjacency, edge: usize, a: Key, b: Key) {
    adjacency.entry(a).or_default().push((edge, b));
    adjacency.entry(b).or_default().push((edge, a));
}

pub(super) fn joined(
    s: &KernelSessionV2,
    ids: &[EntityIdV2],
    closed: bool,
) -> Result<Option<Curve3D>> {
    let mut adjacency = Adjacency::new();
    let mut xyz = BTreeMap::new();
    let mut first = None;
    let mut edges = BTreeSet::new();
    let mut segments = Vec::with_capacity(ids.len());
    for (i, id) in ids.iter().enumerate() {
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        }) = s.entity(id)
        else {
            return Ok(None);
        };
        let (a, b) = (key(*start), key(*end));
        if a == b || !edges.insert((a.min(b), a.max(b))) {
            return Err(invalid("collapsed or duplicated Join segment"));
        }
        first.get_or_insert(a);
        xyz.insert(a, *start);
        xyz.insert(b, *end);
        segments.push((a, b));
        link(&mut adjacency, i, a, b);
    }
    if adjacency.values().any(|v| v.len() > 2) {
        return Err(invalid(
            "selected lines form a branched, ambiguous junction",
        ));
    }
    let (path, is_closed) = match walk(&adjacency, first, ids.len(), closed) {
        Ok(path) => path,
        Err(exact_error) => {
            let free = ends(&adjacency);
            let mut seam_keys = BTreeMap::new();
            let mut centers = Vec::new();
            let tolerance_sq = GEOMETRY_TOLERANCE * GEOMETRY_TOLERANCE;
            for (i, &a) in free.iter().enumerate() {
                for &b in &free[i + 1..] {
                    let gap = xyz[&b] - xyz[&a];
                    if gap.dot(gap) <= tolerance_sq {
                        if seam_keys.contains_key(&a) || seam_keys.contains_key(&b) {
                            return Err(invalid("ambiguous Join endpoints within model tolerance"));
                        }
                        // Match only isolated pairs. A shared midpoint repairs
                        // the seam without adding a bridge span.
                        seam_keys.insert(a, a);
                        seam_keys.insert(b, a);
                        centers.push((a, xyz[&a] + gap * 0.5));
                    }
                }
            }
            if centers.is_empty() {
                return Err(exact_error);
            }
            xyz.extend(centers);
            let seam = |k: Key| seam_keys.get(&k).copied().unwrap_or(k);
            adjacency.clear();
            for (i, (a, b)) in segments.into_iter().enumerate() {
                link(&mut adjacency, i, seam(a), seam(b));
            }
            walk(&adjacency, first.map(seam), ids.len(), closed)?
        }
    };
    Ok(Some(
        crate::brep::v2::session_curve_create::create_polyline(
            path.into_iter().map(|k| xyz[&k]).collect(),
            is_closed,
        )?,
    ))
}

fn ends(adjacency: &Adjacency) -> Vec<Key> {
    adjacency
        .iter()
        .filter_map(|(k, v)| (v.len() == 1).then_some(*k))
        .collect()
}

fn walk(
    adjacency: &Adjacency,
    first: Option<Key>,
    count: usize,
    closed: bool,
) -> Result<(Vec<Key>, bool)> {
    let ends = ends(adjacency);
    let is_closed = ends.is_empty();
    let start = match ends.as_slice() {
        [] => first.ok_or_else(|| invalid("empty Join"))?,
        [a, b] if !closed => {
            if Some(*b) == first {
                *b
            } else {
                *a
            }
        }
        _ => {
            return Err(invalid(
                "disconnected selection or requested closed Join has free endpoints",
            ))
        }
    };
    let mut used = BTreeSet::new();
    let mut current = start;
    let mut path = vec![start];
    while let Some(&(edge, next)) = adjacency[&current].iter().find(|(i, _)| !used.contains(i)) {
        used.insert(edge);
        current = next;
        path.push(current);
    }
    if used.len() != count || ((current == start) != is_closed) {
        return Err(invalid("Join selection is disconnected"));
    }
    Ok((path, is_closed))
}
