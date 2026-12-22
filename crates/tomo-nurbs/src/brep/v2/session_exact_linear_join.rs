//! Unordered straight-edge selection is a graph of exact Cartesian endpoints;
//! no projection, global tolerance weld, curve fitting or plane is required.
use super::*;
type Key = [u64; 3];
fn key(p: Vec3) -> Key {
    [p.x, p.y, p.z].map(|x| if x == 0. { 0 } else { x.to_bits() })
}
pub(super) fn joined(
    s: &KernelSessionV2,
    ids: &[EntityIdV2],
    closed: bool,
) -> Result<Option<Curve3D>> {
    let mut adjacency: BTreeMap<Key, Vec<(usize, Key)>> = BTreeMap::new();
    let mut xyz = BTreeMap::new();
    let mut first = None;
    let mut edges = BTreeSet::new();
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
        adjacency.entry(a).or_default().push((i, b));
        adjacency.entry(b).or_default().push((i, a));
    }
    if adjacency.values().any(|v| v.len() > 2) {
        return Err(invalid(
            "selected lines form a branched, ambiguous junction",
        ));
    }
    let ends = adjacency
        .iter()
        .filter_map(|(k, v)| (v.len() == 1).then_some(*k))
        .collect::<Vec<_>>();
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
    let mut path = vec![xyz[&start]];
    while let Some(&(edge, next)) = adjacency[&current].iter().find(|(i, _)| !used.contains(i)) {
        used.insert(edge);
        current = next;
        path.push(xyz[&current]);
    }
    if used.len() != ids.len() || ((current == start) != is_closed) {
        return Err(invalid("Join selection is disconnected"));
    }
    Ok(Some(
        crate::brep::v2::session_curve_create::create_polyline(path, is_closed)?,
    ))
}
