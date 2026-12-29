use super::*;
use tomo_nurbs::brep::v2::workbench_exchange::export_scope;

// Row numbers are local to each SPF. GlobalIds remain the durable identities.
fn append(base: &mut Ifc4Import, mut next: Ifc4Import, index: usize) {
    let key = |s: &str| format!("s{index}-{s}");
    let m = &mut next.model;
    for s in &mut m.spatial {
        s.id = key(&s.id);
        s.parent_id = if s.kind == Ifc4SpatialKind::Site {
            base.model.project.id.clone()
        } else {
            key(&s.parent_id)
        };
    }
    for material in &mut m.materials {
        material.id = key(&material.id);
    }
    for p in &mut m.occurrences {
        p.storey_id = key(&p.storey_id);
        if let Some(b) = &mut p.material {
            b.material_id = key(&b.material_id);
        }
        if let Some(l) = &mut p.layer {
            l.id = key(&l.id);
        }
    }
    for a in &mut m.assemblies {
        a.storey_id = key(&a.storey_id);
    }
    base.model.spatial.append(&mut m.spatial);
    base.model.materials.append(&mut m.materials);
    base.model.occurrences.append(&mut m.occurrences);
    base.model.assemblies.append(&mut m.assemblies);
    base.bodies.append(&mut next.bodies);
    base.geometry_kinds.append(&mut next.geometry_kinds);
    base.openings.append(&mut next.openings);
}

pub(super) fn collect(session: &KernelSessionV2, sources: &[String]) -> Result<Ifc4Import, String> {
    let mut parts = vec![];
    let mut remaining = session
        .document_graph()
        .ok_or("Missing graph")?
        .objects
        .iter()
        .filter_map(|o| {
            matches!(&o.geometry, DocumentGeometryV2::SessionEntity { .. })
                .then_some(o.id.0.clone())
        })
        .collect::<std::collections::BTreeSet<_>>();
    for source in sources.iter().filter(|s| !s.is_empty()) {
        let mut part = read_ifc4_planar_exchange(source).map_err(|e| e.to_string())?;
        part.model.occurrences.retain(|p| remaining.remove(&p.uuid));
        if part.model.occurrences.is_empty() {
            continue;
        }
        let active = part
            .model
            .occurrences
            .iter()
            .map(|p| &p.uuid)
            .collect::<std::collections::BTreeSet<_>>();
        part.openings.retain(|o| active.contains(&o.host_uuid));
        part.model.assemblies.retain_mut(|a| {
            a.member_uuids.retain(|u| active.contains(u));
            !a.member_uuids.is_empty()
        });
        parts.push(part);
    }
    if !remaining.is_empty() {
        let ids = remaining.into_iter().collect::<Vec<_>>();
        let native = export_scope(session, Some(&ids), None).map_err(|e| e.to_string())?;
        let bytes = workbench::write_workbench_ifc(&native).map_err(|e| e.to_string())?;
        parts.push(
            read_ifc4_planar_exchange(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?,
        );
    }
    let mut iter = parts.into_iter();
    let mut base = iter.next().ok_or("No active BIM solids")?;
    for (index, next) in iter.enumerate() {
        append(&mut base, next, index);
    }
    // Identical presentation layers from independent files are one layer.
    let mut layers = BTreeMap::new();
    for p in &mut base.model.occurrences {
        if let Some(l) = &mut p.layer {
            *l = layers
                .entry(l.name.clone())
                .or_insert_with(|| l.clone())
                .clone();
        }
    }
    // An unlayered product otherwise creates an implicit Default with the
    // same UUID as the explicit native layer, under a different STEP key.
    if let Some(default) = layers.get("Default") {
        for p in &mut base.model.occurrences {
            p.layer.get_or_insert_with(|| default.clone());
        }
    }
    Ok(base)
}
