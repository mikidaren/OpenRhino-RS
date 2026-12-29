//! Typed IFC4 export. Use the local source for spatial and decomposition
//! relationships only. Every solid is resolved against the pinned live session.
use super::KernelSessionV2;
use std::collections::BTreeMap;
use tomo_cad::ifc4::*;
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2, session::session_document::DocumentGeometryV2,
};

#[path = "session_v2_ifc_sources.rs"]
mod inventory;

#[path = "session_v2_ifc_federation.rs"]
mod federation;
#[path = "session_v2_ifc_shared.rs"]
mod shared;
pub(super) fn read(
    bytes: &[u8],
) -> Result<
    (
        tomo_nurbs::brep::v2::session_document::DocumentGraphV2,
        Vec<KernelEntityV2>,
    ),
    String,
> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    if text.contains("\n/* TOMO3D IFC scope */\n") {
        return federation::read(text);
    }
    read_one(bytes)
}
fn read_one(
    bytes: &[u8],
) -> Result<
    (
        tomo_nurbs::brep::v2::session_document::DocumentGraphV2,
        Vec<KernelEntityV2>,
    ),
    String,
> {
    match workbench::read_workbench_ifc(bytes) {
        Ok(pair) => Ok(pair),
        Err(first) => {
            let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            let mapped = shared::admission(text).map_err(|e| format!("{first}; {e}"))?;
            let session = KernelSessionV2::import_checkpoint_json("mapped", &mapped.checkpoint)
                .map_err(|e| e.to_string())?;
            Ok((
                session.document_graph().ok_or("No mapped graph")?.clone(),
                vec![],
            ))
        }
    }
}

pub(super) fn write(session: &KernelSessionV2, sources: &[String]) -> Result<Vec<u8>, String> {
    let err = |e: Ifc4Error| e.to_string();
    let scoped = tomo_nurbs::brep::v2::workbench_exchange::export_scope(session, None, None)
        .map_err(|e| e.to_string())?;
    if sources.iter().all(|s| s.is_empty()) && session.ifc_assignments().is_none() {
        return workbench::write_workbench_ifc(&scoped).map_err(err);
    }
    if scoped
        .document_graph()
        .is_some_and(|g| !g.instances.is_empty())
    {
        return federation::write(session, sources);
    }
    write_flat(session, &scoped, sources)
}
fn write_flat(
    session: &KernelSessionV2,
    scoped: &KernelSessionV2,
    sources: &[String],
) -> Result<Vec<u8>, String> {
    let err = |e: Ifc4Error| e.to_string();
    let imported = inventory::collect(scoped, sources)?;
    let mut model = imported.model;
    let graph = scoped.document_graph().ok_or("Missing BIM graph")?;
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
    if !graph.instances.is_empty() || live.len() != model.occurrences.len() {
        return Err("Unmapped native inventory".into());
    }
    let net = imported
        .bodies
        .iter()
        .map(|body| (&body.id, body))
        .collect::<BTreeMap<_, _>>();
    let gross = imported
        .openings
        .iter()
        .map(|o| (&o.host_body_id, &o.gross_body))
        .collect::<BTreeMap<_, _>>();
    let mut remap = BTreeMap::new();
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
        // The desktop holds the cut solid. Write its gross parent and cutter
        // exactly once, and refuse to discard a later host geometry change.
        let body = if let Some(original) = gross.get(&p.body_id) {
            if net.get(&p.body_id).copied() != Some(body) {
                return Err(format!("Host geometry changed: {}", p.name));
            }
            *original
        } else {
            body
        };
        remap.insert(p.body_id.clone(), body.id.clone());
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
    let mut openings = Vec::new();
    let mut fills = Vec::new();
    for o in &imported.openings {
        openings.push(Ifc4Opening {
            host_body_id: remap[&o.host_body_id].clone(),
            predefined_type: o.predefined_type,
            uuid: o.opening_uuid.clone(),
            name: o.name.clone(),
            relation_uuid: o.relation_uuid.clone(),
            body: &o.opening_body,
        });
        if let Some(mut fill) = o.filling.clone() {
            if let Some(id) = remap.get(&fill.filling_body_id) {
                fill.filling_body_id = id.clone();
                fills.push(fill);
            }
        }
    }
    let out =
        write_ifc4_mixed_with_fills(&model, &bodies, &profiles, &openings, &fills).map_err(err)?;
    let cold = read_ifc4_planar_exchange(&out.text).map_err(err)?;
    if cold.openings.len() != openings.len()
        || cold.openings.iter().filter(|o| o.filling.is_some()).count() != fills.len()
        || cold.model.occurrences.len() != bodies.len()
    {
        return Err("Incomplete IFC round trip".into());
    }
    Ok(out.text.into_bytes())
}
