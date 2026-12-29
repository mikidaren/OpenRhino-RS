//! Typed IFC4 export. Use the local source for spatial and decomposition
//! relationships only. Every solid is resolved against the pinned live session.
use super::KernelSessionV2;
use std::collections::BTreeMap;
use tomo_cad::ifc4::*;
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2, session::session_document::DocumentGeometryV2,
};

pub(super) fn write(session: &KernelSessionV2, source: &str) -> Result<Vec<u8>, String> {
    let err = |e: Ifc4Error| e.to_string();
    let generated;
    let text = if source.is_empty() {
        generated = workbench::write_workbench_ifc(session).map_err(err)?;
        if session.ifc_assignments().is_none() {
            return Ok(generated);
        }
        std::str::from_utf8(&generated).map_err(|e| e.to_string())?
    } else {
        source
    };
    let imported = read_ifc4_planar_exchange(text).map_err(err)?;
    let mut model = imported.model;
    let graph = session.document_graph().ok_or("Missing BIM graph")?;
    let objects = graph
        .objects
        .iter()
        .filter_map(|o| match &o.geometry {
            DocumentGeometryV2::SessionEntity { id } => Some((o.id.0.as_str(), (o, id))),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let live = session
        .entities()
        .map(|(id, e)| (&id.0, e))
        .collect::<BTreeMap<_, _>>();
    if !graph.instances.is_empty()
        || !imported.openings.is_empty()
        || live.len() != model.occurrences.len()
    {
        return Err(
            "IFC inventory differs from source or contains unsupported openings or instances"
                .into(),
        );
    }
    let floors = model
        .spatial
        .iter()
        .filter(|s| s.kind == Ifc4SpatialKind::Storey)
        .map(|s| Ok((ifc_guid(&s.uuid)?, s.id.clone())))
        .collect::<Result<BTreeMap<_, _>, Ifc4Error>>()
        .map_err(err)?;
    let kinds = imported
        .geometry_kinds
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    let mut bodies = vec![];
    let mut profiles = vec![];
    let mut membership = BTreeMap::new();
    for p in &mut model.occurrences {
        let (o, id) = objects
            .get(p.uuid.as_str())
            .ok_or("Source product no longer present")?;
        let Some(KernelEntityV2::Body { body }) = live.get(&id.0) else {
            return Err("Expected an exact solid".into());
        };
        if !o.name.trim().is_empty() {
            p.name = o.name.clone();
        }
        if let Some(row) = session.ifc_assignments().and_then(|m| m.get(&o.id)) {
            if let Some(class) = &row.class {
                p.class = serde_json::from_value(serde_json::Value::String(class.clone()))
                    .map_err(|e| e.to_string())?;
                p.predefined_type = row.predefined.clone();
                p.object_type = None;
            }
            if let Some(key) = &row.storey {
                p.storey_id = floors.get(key).ok_or("Unknown IFC storey")?.clone();
            }
        }
        membership.insert(p.uuid.clone(), p.storey_id.clone());
        let profile = match kinds.get(&p.body_id) {
            Some(Ifc4GeometryKind::FacetedBrep) => Ifc4OccurrenceProfile::PlanarFacets,
            Some(Ifc4GeometryKind::AdvancedBrep) => Ifc4OccurrenceProfile::AdvancedBrep,
            Some(Ifc4GeometryKind::ExtrudedProfile) => Ifc4OccurrenceProfile::AnalyticSweep,
            _ => Ifc4OccurrenceProfile::StrictDefault,
        };
        p.body_id = body.id.clone();
        profiles.push(Ifc4ProfileBinding {
            body_id: p.body_id.clone(),
            profile,
        });
        bodies.push(body);
    }
    for parent in &mut model.assemblies {
        let mut levels = parent
            .member_uuids
            .iter()
            .filter_map(|uuid| membership.get(uuid));
        let level = levels.next().ok_or("Missing IFC assembly members")?;
        if levels.any(|l| l != level) {
            return Err("Move all members of an IFC assembly together".into());
        }
        parent.storey_id = level.clone();
    }
    let out = write_ifc4_mixed(&model, &bodies, &profiles, &[]).map_err(err)?;
    read_ifc4_planar_exchange(&out.text).map_err(err)?;
    Ok(out.text.into_bytes())
}
