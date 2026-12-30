//! Transfer persistent stock handles and explicit split ownership.
use super::*;
use std::collections::BTreeSet;

fn remap<T: Ord + Clone>(ids: &BTreeMap<T, T>, a: &T) -> R<T> {
    ids.get(a)
        .cloned()
        .ok_or_else(|| err("missing clip incidence during ID transfer"))
}
fn transfer(
    b: &mut BrepBodyV2,
    p: &BrepBodyV2,
    vertex: &[VertexId],
    edge: &[EdgeId],
    face: &[FaceId],
    lp: &[LoopId],
    co: &[CoedgeId],
) -> R<()> {
    let v: BTreeMap<_, _> = b
        .vertices
        .iter()
        .map(|x| x.id.clone())
        .zip(vertex.iter().cloned())
        .collect();
    let e: BTreeMap<_, _> = b
        .edges
        .iter()
        .map(|x| x.id.clone())
        .zip(edge.iter().cloned())
        .collect();
    let c: BTreeMap<_, _> = b
        .coedges
        .iter()
        .map(|x| x.id.clone())
        .zip(co.iter().cloned())
        .collect();
    let l: BTreeMap<_, _> = b
        .loops
        .iter()
        .map(|x| x.id.clone())
        .zip(lp.iter().cloned())
        .collect();
    let f: BTreeMap<_, _> = b
        .faces
        .iter()
        .map(|x| x.id.clone())
        .zip(face.iter().cloned())
        .collect();
    for a in &mut b.vertices {
        a.id = remap(&v, &a.id)?;
    }
    for a in &mut b.edges {
        a.id = remap(&e, &a.id)?;
        a.start = remap(&v, &a.start)?;
        a.end = remap(&v, &a.end)?;
    }
    for a in &mut b.coedges {
        a.id = remap(&c, &a.id)?;
        a.edge = remap(&e, &a.edge)?;
        a.twin = a.twin.as_ref().map(|id| remap(&c, id)).transpose()?;
    }
    for a in &mut b.loops {
        a.id = remap(&l, &a.id)?;
        for k in &mut a.coedges {
            *k = remap(&c, k)?;
        }
    }
    for a in &mut b.faces {
        a.id = remap(&f, &a.id)?;
        a.outer_loop = a.outer_loop.as_ref().map(|id| remap(&l, id)).transpose()?;
    }
    let ([s], [old]) = (b.shells.as_mut_slice(), p.shells.as_slice()) else {
        return Err(err("missing clip shell"));
    };
    s.id = old.id.clone();
    for id in &mut s.faces {
        *id = remap(&f, id)?;
    }
    Ok(())
}

// Keep faces of the two stationary walls and the lower cap. The picked
// cap owns the floor, not either tool side. The cylinder's three regular
// charts and the two split generators carry explicit source ancestry.
pub(super) fn publish(
    p: &BrepBodyV2,
    mut b: BrepBodyV2,
    shape: Shape,
    base: &FaceId,
    cap: &FaceId,
    wall: &FaceId,
    t: f64,
) -> R<edit::EditedBody> {
    let ids = p
        .faces
        .iter()
        .map(|x| x.id.0.as_str())
        .chain(p.loops.iter().map(|x| x.id.0.as_str()))
        .chain(p.edges.iter().map(|x| x.id.0.as_str()))
        .chain(p.coedges.iter().map(|x| x.id.0.as_str()))
        .chain(p.vertices.iter().map(|x| x.id.0.as_str()));
    let mut prefix = format!("{}/inward-clip/", cap.0);
    while ids.clone().any(|x| x.starts_with(&prefix)) {
        prefix.push(':');
    }
    let mut vertex: Vec<_> = b
        .vertices
        .iter()
        .map(|v| VertexId(format!("{prefix}{}", v.id.0)))
        .collect();
    let mut edge: Vec<_> = b
        .edges
        .iter()
        .map(|v| EdgeId(format!("{prefix}{}", v.id.0)))
        .collect();
    let mut face: Vec<_> = b
        .faces
        .iter()
        .map(|v| FaceId(format!("{prefix}{}", v.id.0)))
        .collect();
    let mut lp: Vec<_> = b
        .loops
        .iter()
        .map(|v| LoopId(format!("{prefix}{}", v.id.0)))
        .collect();
    let mut co: Vec<_> = b
        .coedges
        .iter()
        .map(|v| CoedgeId(format!("{prefix}{}", v.id.0)))
        .collect();
    for (i, q) in shape.vertices()[..6].iter().enumerate() {
        vertex[i] = sole(p.vertices.iter().filter(|v| v.position.distance(*q) <= t))
            .ok_or_else(|| err("source prism vertex lacks unique ownership"))?
            .id
            .clone();
    }
    let source_edge = |a, z| {
        sole(p.edges.iter().filter(|e| {
            let [a, z] = [&vertex[a], &vertex[z]];
            (&e.start == a && &e.end == z) || (&e.start == z && &e.end == a)
        }))
    };
    for i in [0, 1, 2, 3, 8, 9] {
        let [a, z] = ENDS[i];
        edge[i] = source_edge(a, z)
            .ok_or_else(|| err("source prism edge lacks unique ownership"))?
            .id
            .clone();
    }
    let wall_lid = p
        .faces
        .iter()
        .find(|f| &f.id == wall)
        .and_then(|f| f.outer_loop.clone())
        .ok_or_else(|| err("lost stock wall loop"))?;
    let old_ra = source_edge(1, 4)
        .ok_or_else(|| err("lost stock right generator"))?
        .id
        .clone();
    let old_rb = source_edge(2, 5)
        .ok_or_else(|| err("lost stock left generator"))?
        .id
        .clone();
    for (i, old) in [
        (0, base.clone()),
        (6, cap.clone()),
        (1, side_owner(p, &edge[0], base)?),
        (2, side_owner(p, &edge[2], base)?),
    ] {
        let old_f = p
            .faces
            .iter()
            .find(|f| f.id == old)
            .ok_or_else(|| err("lost source face"))?;
        let prev = uses(p, old_f).ok_or_else(|| err("lost source ring"))?;
        let next = uses(&b, &b.faces[i]).ok_or_else(|| err("lost clipped ring"))?;
        for (j, c) in next.iter().enumerate() {
            let e = LOOPS[i][j].0;
            if let Some(already) = sole(prev.iter().filter(|c| c.edge == edge[e])) {
                let k = b
                    .coedges
                    .iter()
                    .position(|q| q.id == c.id)
                    .ok_or_else(|| err("missing clip coedge"))?;
                co[k] = already.id.clone();
            }
        }
        lp[i] = old_f
            .outer_loop
            .clone()
            .ok_or_else(|| err("lost source outer loop"))?;
        face[i] = old;
    }
    transfer(&mut b, p, &vertex, &edge, &face, &lp, &co)?;
    super::validate::validate(&b, t)?;
    let anchor = |entity| TopologyRef {
        body: p.id.clone(),
        entity,
    };
    let split = vec![
        SplitTopology {
            from: anchor(TopologyId::Face(wall.clone())),
            into: face[3..6]
                .iter()
                .cloned()
                .map(TopologyId::Face)
                .map(anchor)
                .collect(),
        },
        SplitTopology {
            from: anchor(TopologyId::Loop(wall_lid)),
            into: lp[3..6]
                .iter()
                .cloned()
                .map(TopologyId::Loop)
                .map(anchor)
                .collect(),
        },
        SplitTopology {
            from: anchor(TopologyId::Edge(old_ra)),
            into: edge[4..6]
                .iter()
                .cloned()
                .map(TopologyId::Edge)
                .map(anchor)
                .collect(),
        },
        SplitTopology {
            from: anchor(TopologyId::Edge(old_rb)),
            into: edge[6..8]
                .iter()
                .cloned()
                .map(TopologyId::Edge)
                .map(anchor)
                .collect(),
        },
    ];
    let before: BTreeSet<_> = edit::same_ids(p)
        .preserved
        .into_iter()
        .map(|x| x.from.entity)
        .collect();
    let after: BTreeSet<_> = edit::same_ids(&b)
        .preserved
        .into_iter()
        .map(|x| x.from.entity)
        .collect();
    let consumed: BTreeSet<_> = split.iter().map(|x| x.from.entity.clone()).collect();
    let carried: BTreeSet<_> = split
        .iter()
        .flat_map(|x| x.into.iter().map(|x| x.entity.clone()))
        .collect();
    let evolution = TopologyEvolution {
        preserved: before
            .intersection(&after)
            .cloned()
            .map(|entity| {
                let from = anchor(entity);
                PreservedTopology {
                    to: from.clone(),
                    from,
                }
            })
            .collect(),
        deleted: before
            .difference(&after)
            .filter(|x| !consumed.contains(*x))
            .cloned()
            .map(anchor)
            .collect(),
        created: after
            .difference(&before)
            .filter(|x| !carried.contains(*x))
            .cloned()
            .map(anchor)
            .collect(),
        split,
        ..TopologyEvolution::default()
    };
    Ok(edit::EditedBody { body: b, evolution })
}
fn side_owner(b: &BrepBodyV2, e: &EdgeId, base: &FaceId) -> R<FaceId> {
    sole(
        b.faces
            .iter()
            .filter(|f| &f.id != base && owned(b, f).is_some_and(|x| x.iter().any(|q| &q.id == e))),
    )
    .map(|f| f.id.clone())
    .ok_or_else(|| err("source radial side lacks unique face owner"))
}
