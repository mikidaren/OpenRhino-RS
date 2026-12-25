//! Detect closed components incident to a newly drawn face. Pair whole
//! edges, propagate traversal parity, then use signed volume to choose outside.
use super::*;
use crate::brep::v2::{Face, FaceId, Orientation, ShellKind};

struct Panel {
    face: Face,
    sheet: Sheet,
    fresh: bool,
}
type Edge = (usize, usize);
type Uses = BTreeMap<Edge, Vec<(usize, bool)>>;

fn connected(
    seed: usize,
    edges: &[Vec<Edge>],
    uses: &Uses,
    seen: &mut BTreeSet<usize>,
) -> Option<BTreeMap<usize, bool>> {
    let mut order = BTreeMap::from([(seed, false)]);
    let mut stack = vec![seed];
    let mut closed = true;
    while let Some(i) = stack.pop() {
        seen.insert(i);
        for e in &edges[i] {
            let [(a, x), (b, y)] = uses[e].as_slice() else {
                closed = false;
                continue;
            };
            let j = if *a == i { *b } else { *a };
            let flip = order[&i] ^ (x == y);
            if let Some(old) = order.insert(j, flip) {
                if old != flip {
                    return None;
                }
            } else {
                stack.push(j)
            }
        }
    }
    closed.then_some(order)
}

fn assemble(
    mut source: BrepBodyV2,
    panels: &[Panel],
    order: &BTreeMap<usize, bool>,
) -> Result<BrepBodyV2> {
    let origin = panels[*order.keys().next().unwrap()].sheet.rings[0][0];
    let mut volume = 0.;
    for (&i, &flip) in order {
        for r in &panels[i].sheet.rings {
            for w in r[1..].windows(2) {
                let v = (r[0] - origin).dot((w[0] - origin).cross(w[1] - origin));
                volume += if flip { -v } else { v };
            }
        }
    }
    source.vertices.clear();
    source.edges.clear();
    source.faces.clear();
    source.shells[0].faces.clear();
    source.shells[0].kind = ShellKind::Outer;
    source.placement = RigidPlacement::try_from(Plane::xy()).map_err(BrepV2Error::from)?;
    let mut charts = vec![];
    for (&i, &flip) in order {
        let panel = &panels[i];
        let mut face = panel.face.clone();
        let mut rings = panel.sheet.rings.clone();
        if flip ^ (volume < 0.) {
            for ring in &mut rings {
                ring.reverse()
            }
            face.orientation = match face.orientation {
                Orientation::Forward => Orientation::Reversed,
                Orientation::Reversed => Orientation::Forward,
            };
        }
        let index = charts.len();
        face.id = FaceId(format!("sealed:{index}"));
        source.shells[0].faces.push(face.id.clone());
        source.faces.push(face);
        charts.push(Sheet {
            face: index,
            id: EntityIdV2(source.id.0.clone()),
            rings,
            normal: panel.sheet.normal,
        });
    }
    sew::partition(
        &source,
        &charts,
        &sew::Partition::new(),
        &source.id.0,
        vec![],
    )
}

pub(super) fn close(
    session: &KernelSessionV2,
    sheets: &[Sheet],
    binding: Option<&layer::Binding>,
    created: &mut Vec<KernelEntityV2>,
    records: &mut Vec<RecordDelta>,
    removed: &mut BTreeSet<EntityIdV2>,
) -> Result<()> {
    let mut panels = vec![];
    let mut add = |body: &BrepBodyV2, fresh: bool| -> Result<()> {
        if !body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        {
            return Ok(());
        }
        if !matches!(body.shells.as_slice(),[sh] if sh.kind==ShellKind::Open) {
            return Ok(());
        }
        let id = EntityIdV2(body.id.0.clone());
        for (i, original) in body.faces.iter().enumerate() {
            let sheet =
                Sheet::read(&id, body, i).ok_or_else(|| bad("Missing planar shell boundary."))?;
            let mut face = original.clone();
            let Surface3D::Plane { frame } = &mut face.surface else {
                unreachable!()
            };
            let p = body.placement;
            frame.origin = p.world_point(frame.origin).map_err(BrepV2Error::from)?;
            frame.x_axis = p.world_vector(frame.x_axis).map_err(BrepV2Error::from)?;
            frame.y_axis = p.world_vector(frame.y_axis).map_err(BrepV2Error::from)?;
            frame.normal = sheet.normal;
            panels.push(Panel { face, sheet, fresh });
        }
        Ok(())
    };
    for body in created.iter().filter_map(|e| e.body()) {
        add(body, true)?
    }
    // Do not erase object, layer or material boundaries while consolidating.
    for s in sheets.iter().filter(|s| s.face == 0) {
        if binding.is_some_and(|b| !b.mergeable.contains(&s.id)) {
            continue;
        }
        let body = match records.iter().find(|r| r.id == s.id) {
            Some(r) => r.after.as_ref().unwrap().body().unwrap(),
            None => session.body(&s.id)?,
        };
        add(body, false)?;
    }
    let mut index = graph::VertexIndex::default();
    let mut uses = Uses::new();
    let mut edges = vec![vec![]; panels.len()];
    for (i, panel) in panels.iter().enumerate() {
        for r in &panel.sheet.rings {
            let nodes: Vec<_> = r.iter().map(|&p| index.insert(xyz(p), T)).collect();
            for (&a, &b) in nodes.iter().zip(nodes.iter().cycle().skip(1)) {
                let key = (a.min(b), a.max(b));
                edges[i].push(key);
                uses.entry(key).or_default().push((i, a < b));
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut consumed = BTreeSet::new();
    for (i, panel) in panels.iter().enumerate().take_while(|(_, p)| p.fresh) {
        if seen.contains(&i) {
            continue;
        }
        let Some(order) = connected(i, &edges, &uses, &mut seen) else {
            continue;
        };
        let ids: BTreeSet<_> = order.keys().map(|&j| panels[j].sheet.id.clone()).collect();
        if panels
            .iter()
            .enumerate()
            .any(|(j, p)| ids.contains(&p.sheet.id) && !order.contains_key(&j))
        {
            continue;
        }
        let target = created
            .iter_mut()
            .find(|e| e.body().is_some_and(|b| b.id.0 == panel.sheet.id.0))
            .unwrap();
        let solid = assemble(target.body().unwrap().clone(), &panels, &order)?;
        *target = KernelEntityV2::Body { body: solid };
        for id in ids {
            if session.entities.contains_key(&id) {
                removed.insert(id);
            } else if id != panel.sheet.id {
                consumed.insert(id);
            }
        }
    }
    records.retain(|r| !removed.contains(&r.id));
    created.retain(|e| {
        e.body()
            .is_none_or(|b| !consumed.contains(&EntityIdV2(b.id.0.clone())))
    });
    Ok(())
}
