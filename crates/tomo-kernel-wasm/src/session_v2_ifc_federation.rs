//! Keep mapped and plain inventories independently admissible. All sections
//! share the native writer's SI context, units and single project. A STEP
//! comment marks a scope boundary, with no duplicate geometry or sidecar.
use super::*;
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2,
    session_document::{DocumentGraphV2, DocumentOwnerV2},
    workbench_exchange::export_scope,
};

const MARK: &str = "\n/* TOMO3D IFC scope */\n";
fn prefix(s: &str) -> Result<(&str, &str), String> {
    let (_, body) = s
        .split_once("#11=IFCPROJECT(")
        .ok_or("Unexpected IFC project prelude")?;
    let (_, data) = body.split_once(");\n").ok_or("Incomplete project")?;
    Ok((
        &s[..s.len() - data.len()],
        data.rsplit_once("ENDSEC;").ok_or("Incomplete IFC scope")?.0,
    ))
}
fn fragments(text: &str) -> Result<Vec<String>, String> {
    if !text.contains(MARK) {
        return Ok(vec![text.to_owned()]);
    }
    let (head, body) = prefix(text)?;
    if head.len() > 8192 {
        return Err("Oversized shared IFC prelude".into());
    }
    let mut parts = vec![];
    for section in body.split(MARK) {
        if parts.len() >= 128 {
            return Err("Too many IFC scopes".into());
        }
        parts.push(format!("{head}{section}\nENDSEC;\nEND-ISO-10303-21;\n"));
    }
    Ok(parts)
}

pub(super) fn read(text: &str) -> Result<(DocumentGraphV2, Vec<KernelEntityV2>), String> {
    let mut session = KernelSessionV2::new("federated").map_err(|e| e.to_string())?;
    for part in fragments(text)? {
        let (graph, entities) = super::read_one(part.as_bytes())?;
        session
            .execute(KernelCommandV2::ImportExchangeDocument { graph, entities })
            .map_err(|e| e.to_string())?;
    }
    let graph = session.document_graph().ok_or("No IFC scopes")?.clone();
    Ok((graph, session.entities().map(|(_, e)| e.clone()).collect()))
}

fn join(files: Vec<String>) -> Result<Vec<u8>, String> {
    if files.len() == 1 {
        return Ok(files.into_iter().next().unwrap().into_bytes());
    }
    let mut out = String::new();
    let mut max = 11usize;
    for (i, text) in files.iter().enumerate() {
        let (head, data) = prefix(text)?;
        if i == 0 {
            out.push_str(head);
        } else {
            out.push_str(MARK);
        }
        let offset = max - 11;
        let mut quoted = false;
        let mut chars = data.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                quoted = !quoted;
            }
            out.push(c);
            if c == '#' && !quoted {
                let mut n = 0;
                while let Some(d) = chars.peek().and_then(|v| v.to_digit(10)) {
                    chars.next();
                    n = n * 10 + d as usize;
                }
                if n > 11 {
                    n += offset;
                }
                max = max.max(n);
                out.push_str(&n.to_string());
            }
        }
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    read(&out)?;
    Ok(out.into_bytes())
}

pub(super) fn write(session: &KernelSessionV2, sources: &[String]) -> Result<Vec<u8>, String> {
    let graph = session.document_graph().ok_or("Missing graph")?;
    let mut roots = graph
        .instances
        .iter()
        .filter(|i| i.owner == DocumentOwnerV2::Model)
        .map(|i| i.id.0.clone())
        .collect::<std::collections::BTreeSet<_>>();
    let mut plain = vec![];
    let mut files = vec![];
    for source in sources {
        for part in fragments(source)? {
            if read_ifc4_planar_exchange(&part).is_ok() {
                plain.push(part);
                continue;
            }
            let mut mapped = shared::admission(&part)?;
            if let Some(edits) = session.ifc_assignments() {
                let m = &mut mapped.semantic_source_model;
                let mut products = m
                    .occurrences
                    .iter_mut()
                    .map(|p| (p.uuid.clone(), p))
                    .collect::<BTreeMap<_, _>>();
                for product in &mut mapped.products {
                    let Some(row) = edits.get(&product.native_root_id) else {
                        continue;
                    };
                    let p = products
                        .get_mut(&product.native_root_id.0)
                        .ok_or("Unknown mapped root")?;
                    if let Some(class) = &row.class {
                        product.class =
                            serde_json::from_value(serde_json::Value::String(class.clone()))
                                .map_err(|e| e.to_string())?;
                        p.class = product.class;
                        p.predefined_type = row.predefined.clone();
                        p.object_type = None;
                    }
                    if let Some(level) = &row.storey {
                        let storey = m
                            .spatial
                            .iter()
                            .find(|s| {
                                s.kind == Ifc4SpatialKind::Storey
                                    && ifc_guid(&s.uuid).ok().as_ref() == Some(level)
                            })
                            .ok_or("Unknown mapped storey")?;
                        p.storey_id = storey.id.clone();
                        product.storey_uuid = storey.uuid.clone();
                        product.storey_elevation_m = storey.world_frame.origin.z;
                    }
                }
            }
            let ids = mapped
                .products
                .iter()
                .filter_map(|p| roots.take(&p.native_root_id.0))
                .collect::<Vec<_>>();
            if ids.is_empty() {
                continue;
            }
            let scoped = export_scope(session, Some(&ids), Some(4)).map_err(|e| e.to_string())?;
            files.push(shared::restore(
                reexport_factorized_ifc_document(&mapped, &scoped).map_err(|e| e.to_string())?,
                &mapped,
            )?);
        }
    }
    if !roots.is_empty() {
        return Err("No factor manifest for native block".into());
    }
    if session.entities().next().is_some() {
        let ids = session
            .entities()
            .map(|(id, _)| id.0.clone())
            .collect::<Vec<_>>();
        let scoped = export_scope(session, Some(&ids), None).map_err(|e| e.to_string())?;
        files.push(
            String::from_utf8(super::write_flat(session, &scoped, &plain)?)
                .map_err(|e| e.to_string())?,
        );
    }
    join(files)
}
