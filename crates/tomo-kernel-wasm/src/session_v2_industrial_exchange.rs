//! Passive engineering file exchange over the existing pinned session route.
use super::{ExportRequest, MAX_FILE};
#[path = "session_v2_ifc.rs"]
mod bim;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2,
    BrepV2Error,
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentGraphV2, DocumentLayerV2, DocumentObjectModeV2, DocumentOwnerV2},
    step_io::{self, StepSchema},
    workbench_exchange::export_scope,
};
use tomo_nurbs::io_3dm_v2::{prepare_native_3dm_document, write_native_3dm_document, Native3dmWriteVersion};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum ExchangeUnit {
    Mm,
    Cm,
    M,
    Ft,
    In,
}
impl ExchangeUnit {
    fn value(self) -> u32 {
        match self {
            Self::Mm => 2,
            Self::Cm => 3,
            Self::M => 4,
            Self::Ft => 9,
            Self::In => 8,
        }
    }
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum ExchangeSchema {
    Ap214,
    Ap242,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum StepAssemblyMode { Geometry }
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::session_v2) enum ImportFormat {
    #[serde(rename = "3dm")]
    Rhino,
    Step,
    Ifc,
    Skp,
}

fn file(format: &str, bytes: Vec<u8>, omitted: Vec<Value>) -> Result<Value, String> {
    if bytes.is_empty() || bytes.len() > MAX_FILE {
        return Err("Export file is empty or exceeds 32 MiB.".into());
    }
    let mut r = json!({"op":"export_exact","format":format,"byteLength":bytes.len(),"bytesBase64":STANDARD.encode(bytes)});
    if !omitted.is_empty() {
        r["omitted"] = json!(omitted)
    }
    Ok(r)
}
fn version(v: Option<u8>) -> Result<Native3dmWriteVersion, String> {
    match v.unwrap_or(8) {
        7 => Ok(Native3dmWriteVersion::V7),
        8 => Ok(Native3dmWriteVersion::V8),
        _ => Err("Choose Rhino archive version 7 or 8.".into()),
    }
}
// Rhino layer names are case-insensitively unique among siblings and may not
// contain the hierarchy delimiter. The native model, however, binds layers by
// stable IDs; several independent sources may legitimately have the same name.
// Project only display names in the detached export scope, never edit the
// source or merge layer identities. Reserve valid original names so a suffix
// cannot steal a distinct layer's existing name.
fn rhino_layer_names(graph: &mut DocumentGraphV2) -> Vec<Value> {
    let key = |layer: &DocumentLayerV2| (layer.parent.clone(), layer.name.to_lowercase());
    let mut reserved = graph.layers.iter().filter(|l| !l.name.contains("::")).map(key)
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    let mut mapping = Vec::new();
    for layer in &mut graph.layers {
        if !layer.name.contains("::") && seen.insert(key(layer)) {
            continue;
        }
        let original = layer.name.clone();
        let sanitized = original.replace("::", " - ");
        let stem = if sanitized.trim().is_empty() || sanitized.encode_utf16().count() > 65_400 {
            "Layer"
        } else {
            sanitized.trim()
        };
        let base = format!("{stem} - {}", layer.id.0);
        let mut candidate = base.clone();
        let mut n = 2;
        while !reserved.insert((layer.parent.clone(), candidate.to_lowercase())) {
            candidate = format!("{base} - {n}");
            n += 1;
        }
        seen.insert((layer.parent.clone(), candidate.to_lowercase()));
        layer.name = candidate;
        mapping.push(json!({"layerId":layer.id.0,"originalName":original,"exportedName":layer.name}));
    }
    mapping
}
// Group and definition names are separately unique in native 3DM, independent
// of layer identifiers and of each other. Preserve the first original name
// and reserve every original name before choosing a new display name.
fn rhino_component_names<'a>(
    components: impl IntoIterator<Item = (&'a str, &'a mut String)>,
    id_field: &str,
    fallback: &str,
) -> Vec<Value> {
    let components = components.into_iter().collect::<Vec<_>>();
    let mut reserved = components.iter().map(|(_, name)| name.to_lowercase()).collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    let mut mapping = Vec::new();
    for (id, name) in components {
        if seen.insert(name.to_lowercase()) {
            continue;
        }
        let original = name.to_owned();
        let stem = if original.encode_utf16().count() > 65_400 { fallback } else { &original };
        let base = format!("{stem} - {id}");
        let mut candidate = base.clone();
        let mut n = 2;
        while !reserved.insert(candidate.to_lowercase()) {
            candidate = format!("{base} - {n}");
            n += 1;
        }
        seen.insert(candidate.to_lowercase());
        *name = candidate;
        let mut row = json!({"originalName":original,"exportedName":name});
        row[id_field] = json!(id);
        mapping.push(row);
    }
    mapping
}
// An ON_Group stores membership on object records; contradictory member
// orders cannot coexist in one 3DM table. Use one deterministic table order
// only after the ordinary strict writer diagnoses that exact limitation.
fn rhino_group_order(graph: &mut DocumentGraphV2) -> Result<Vec<Value>, String> {
    let order = graph.objects.iter().map(|o| &o.id).chain(graph.instances.iter().map(|i| &i.id))
        .enumerate().map(|(index, id)| (id.clone(), index)).collect::<BTreeMap<_, _>>();
    let mut mapping = Vec::new();
    for group in &mut graph.groups {
        if group.members.iter().any(|id| !order.contains_key(id)) {
            // A nested group has no corresponding native object table row.
            // Never flatten or remove such a member, including during retry.
            return Err("group has no native object record".into());
        }
        let original = group.members.clone();
        group.members.sort_by_key(|id| order[id]);
        if original != group.members {
            mapping.push(json!({"groupId":group.id.0,
                "originalMemberIds":original,"exportedMemberIds":group.members}));
        }
    }
    Ok(mapping)
}
fn detached_rhino_scope(
    scoped: &KernelSessionV2, graph: DocumentGraphV2,
) -> Result<KernelSessionV2, String> {
    let mut projected = KernelSessionV2::new("rhino-export-components").map_err(|e| e.to_string())?;
    projected.import_document_atomic_at(0, graph, scoped.entities().map(|(_, e)| e.clone()).collect())
        .map_err(|e| e.to_string())?;
    Ok(projected)
}
// The strict 3DM writer already admits authored root bodies through its
// native world-baked equivalence certificate (including stable topology,
// boundary and measure checks). Embedded definition bodies instead use the
// exact graph comparison. On that specific final refusal, obtain the actual
// certified native root readback and use it as the definition's exchange chart.
// No coordinate arithmetic or alternative geometry algorithm occurs here.
fn rhino_definition_charts(
    graph: &mut DocumentGraphV2, version: Native3dmWriteVersion,
) -> Result<Vec<Value>, String> {
    // Bounded retry only, matching the existing native exchange-copy body
    // budget. The normal strict writer is not subject to this retry bound.
    const MAX_CERTIFIED_CHARTS: usize = 2048;
    let candidates = graph.objects.iter().filter(|o| {
        matches!(&o.geometry, DocumentGeometryV2::DefinitionEntity { entity } if entity.body().is_some())
    }).count();
    if candidates > MAX_CERTIFIED_CHARTS {
        return Err("native 3DM definition chart retry exceeds its body budget".into());
    }
    let mut single = graph.clone();
    single.groups.clear();
    single.definitions.clear();
    single.instances.clear();
    single.objects.clear();
    let mut mapping = Vec::new();
    for object in &mut graph.objects {
        let DocumentGeometryV2::DefinitionEntity { entity } = &object.geometry else { continue };
        let Some(body) = entity.body() else { continue };
        let mut local = single.clone();
        for material in &mut local.materials {
            material.face_bindings.retain(|(id, _)| id == &object.id);
        }
        let mut root = object.clone();
        root.owner = DocumentOwnerV2::Model;
        root.mode = DocumentObjectModeV2::Normal;
        root.geometry = DocumentGeometryV2::SessionEntity { id: entity.id() };
        local.objects.push(root);
        let mut probe = KernelSessionV2::new("rhino-definition-chart-proof").map_err(|e| e.to_string())?;
        probe.import_document_atomic_at(0, local, vec![entity.as_ref().clone()]).map_err(|e| e.to_string())?;
        let bytes = write_native_3dm_document(&probe, version).map_err(|e| e.to_string())?;
        let (_, mut entities) = prepare_native_3dm_document(&bytes).map_err(|e| e.to_string())?;
        if entities.len() != 1 || entities[0].id() != entity.id() {
            return Err("native 3DM chart proof did not preserve the authored body identity".into());
        }
        let readback = entities.pop().unwrap();
        if &readback == entity.as_ref() { continue; }
        let after = readback.body().ok_or("native 3DM chart proof did not return a B-Rep")?;
        // The root writer itself checked the actual native boundary and IDs.
        // The chart receipt identifies both native records by the authored
        // object/entity identity; no new cryptographic dependency is needed.
        mapping.push(json!({
            "objectId":object.id.0, "entityId":entity.id().0,
            "originalPlacement":body.placement,"exportedPlacement":after.placement,
            "exactNativeRootRoundtripVerified":true,
        }));
        object.geometry = DocumentGeometryV2::DefinitionEntity { entity: readback.into() };
    }
    Ok(mapping)
}
fn export_rhino(
    source: &KernelSessionV2, ids: Option<&[String]>, unit: Option<u32>, v: Option<u8>,
) -> Result<Value, String> {
    let scoped;
    // Full native graph export preserves all authored rows, including unused layers.
    let source = if ids.is_none() && unit.is_none() && source.document_graph().is_some() {
        source
    } else {
        scoped = export_scope(source, ids, unit).map_err(|e| e.to_string())?;
        &scoped
    };
    let mut graph = source.document_graph().ok_or("Native export scope missing graph")?.clone();
    let layer_names = rhino_layer_names(&mut graph);
    let group_names = rhino_component_names(
        graph.groups.iter_mut().map(|g| (g.id.0.as_str(), &mut g.name)), "groupId", "Group",
    );
    let definition_names = rhino_component_names(
        graph.definitions.iter_mut().map(|d| (d.id.0.as_str(), &mut d.name)), "definitionId", "Block",
    );
    // For the common conflict-free case, use the pre-existing scoped session.
    let mut detached = if layer_names.is_empty() && group_names.is_empty() && definition_names.is_empty() {
        None
    } else {
        Some(detached_rhino_scope(source, graph)?)
    };
    let version = version(v)?;
    let mut group_order = Vec::new();
    let mut charts = Vec::new();
    // At most two specific retries. Never suppress a different native error.
    let bytes = loop {
        let export = detached.as_ref().unwrap_or(source);
        match write_native_3dm_document(export, version) {
            Ok(bytes) => break bytes,
            Err(BrepV2Error::UnsupportedInterchange(reason))
                if group_order.is_empty() && reason == "native 3DM: group member orders cannot coexist in one native object table" => {
                let mut graph = export.document_graph().ok_or("Native export scope missing graph")?.clone();
                group_order = rhino_group_order(&mut graph)?;
                if group_order.is_empty() { return Err(reason); }
                detached = Some(detached_rhino_scope(export, graph)?);
            }
            Err(BrepV2Error::UnsupportedInterchange(reason))
                if charts.is_empty() && reason == "native 3DM: native round-trip would change document information or persistent geometry" => {
                let mut graph = export.document_graph().ok_or("Native export scope missing graph")?.clone();
                charts = rhino_definition_charts(&mut graph, version)?;
                if charts.is_empty() { return Err(reason); }
                detached = Some(detached_rhino_scope(export, graph)?);
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut result = file("3dm", bytes, vec![])?;
    for (key, rows) in [
        ("layerNameMapping", layer_names),
        ("groupNameMapping", group_names),
        ("definitionNameMapping", definition_names),
        ("groupMemberOrderMapping", group_order),
        ("definitionGeometryChartMapping", charts),
    ] {
        if !rows.is_empty() {
            result[key] = json!(rows);
        }
    }
    Ok(result)
}

pub(super) fn exchange(session: &KernelSessionV2, request: ExportRequest) -> Result<Value, String> {
    match request {
        ExportRequest::Rhino {
            version: v,
            ids,
            unit,
        } => {
            export_rhino(session, ids.as_deref(), unit.map(ExchangeUnit::value), v)
        }
        ExportRequest::Step { schema, ids, unit, assembly } => {
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            let schema = match schema.unwrap_or(ExchangeSchema::Ap242) {
                ExchangeSchema::Ap214 => StepSchema::Ap214,
                ExchangeSchema::Ap242 => StepSchema::Ap242,
            };
            if matches!(assembly,Some(StepAssemblyMode::Geometry)) {
                let (bytes,projection)=step_io::write_workbench_step_geometry(&scoped,schema).map_err(|e|e.to_string())?;
                let omitted=projection.omitted.iter().map(|o|json!({"entityId":o.entity_id,"reason":o.reason})).collect();
                let mut result=file("step",bytes,omitted)?;
                result["assemblyProjection"]=serde_json::to_value(projection).map_err(|e|e.to_string())?;
                Ok(result)
            }else{file(
                "step",
                step_io::write_workbench_step(&scoped, schema).map_err(|e| e.to_string())?,
                vec![],
            )}
        }
        ExportRequest::Ifc { ids, unit, bim_source, bim_sources } => {
            if let Some(source) = bim_sources.or_else(||bim_source.map(|s|vec![s])) {
                if ids.is_some() || unit.is_some() || source.iter().map(String::len).sum::<usize>()>MAX_FILE {
                    return Err("BIM requires a bounded full-document export".into());
                }
                return file("ifc", bim::write(session, &source)?, vec![]);
            }
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            file(
                "ifc",
                tomo_cad::ifc4::workbench::write_workbench_ifc(&scoped)
                    .map_err(|e| e.to_string())?,
                vec![],
            )
        }
        ExportRequest::Skp { ids, unit } => {
            let scoped = export_scope(session, ids.as_deref(), unit.map(ExchangeUnit::value))
                .map_err(|e| e.to_string())?;
            let r = tomo_skp::write_workbench_skp(&scoped).map_err(|e| e.to_string())?;
            file(
                "skp",
                r.bytes,
                r.omitted
                    .into_iter()
                    .map(|o| json!({"entityId":o.entity_id,"reason":o.reason}))
                    .collect(),
            )
        }
        ExportRequest::PrepareImport {
            source_format,
            bytes_base64,
        } => {
            if bytes_base64.len() > 4 * ((MAX_FILE + 2) / 3) {
                return Err("Choose a file up to 32 MiB.".into());
            }
            let bytes = STANDARD.decode(bytes_base64).map_err(|e| e.to_string())?;
            if bytes.is_empty() || bytes.len() > MAX_FILE {
                return Err("Choose a nonempty file up to 32 MiB.".into());
            }
            let lint = if matches!(source_format,ImportFormat::Ifc) {
                let report=tomo_cad::ifc4::lint_ifc(std::str::from_utf8(&bytes).map_err(|e|e.to_string())?);
                Some(json!({"status":report.status,"issues":report.issues.iter().take(256).collect::<Vec<_>>(),"count":report.issues.len()}))
            } else {None};
            let (graph, entities) = match source_format {
                ImportFormat::Rhino => tomo_nurbs::io_3dm_v2::prepare_native_3dm_document(&bytes)
                    .map_err(|e| e.to_string())?,
                ImportFormat::Step => {
                    step_io::read_workbench_step(&bytes).map_err(|e| e.to_string())?
                }
                ImportFormat::Ifc => bim::read(&bytes)?,
                ImportFormat::Skp => {
                    tomo_skp::read_workbench_skp(&bytes).map_err(|e| e.to_string())?
                }
            };
            // Validate the complete prepared graph before returning it; the live
            // transaction revalidates at the original document revision.
            let mut probe = KernelSessionV2::new("prepared-exchange").map_err(|e| e.to_string())?;
            let command = KernelCommandV2::ImportExchangeDocument { graph, entities };
            probe
                .execute_at(0, command.clone())
                .map_err(|e| e.to_string())?;
            let mut prepared=json!({"op":"export_exact","format":"prepare_import","command":command});
            if let Some(lint)=lint {prepared["lint"]=lint;}
            Ok(prepared)
        }
        _ => unreachable!("industrial route only"),
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::{
        brep::v2::session_document::DocumentIdV2,
        io_3dm_v2::prepare_native_3dm_document,
    };

    #[test]
    fn native_3dm_export_disambiguates_sibling_layers_without_changing_source() {
        // A real native graph containing exact geometry, grouped components,
        // definition geometry and an occurrence. Author new synthetic layers
        // deliberately rather than changing the fixture's source evidence.
        let (mut graph, entities) = prepare_native_3dm_document(include_bytes!(
            "../../tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm"
        )).unwrap();
        graph.source_omissions.clear();
        let first_index = graph.layers.iter().position(|l| l.parent.is_none()).unwrap();
        graph.layers[first_index].name = "Reference concept".into();
        let first = graph.layers[first_index].clone();
        let extra = |id: &str, name: &str, parent| DocumentLayerV2 {
            id: DocumentIdV2(id.into()), name: name.into(), parent, ..first.clone()
        };
        let duplicate = extra("7b2547d8-8d61-8291-a739-374fccb079e5", "reference concept", None);
        let qualified = extra("0ba742cb-34d3-8984-aca9-6358d5f1003e", "Architecture::walls", None);
        let reserved = extra("c91a4d75-bf41-8224-af40-8e0c9f0b9f77",
            "reference concept - 7b2547d8-8d61-8291-a739-374fccb079e5", None);
        let child = extra("fe3d26ea-a73f-864e-bafc-6ef79f32b10a", "Reference concept", Some(first.id.clone()));
        graph.layers.extend([duplicate.clone(), qualified.clone(), reserved.clone(), child.clone()]);
        graph.objects[0].layer = duplicate.id.clone();
        graph.instances[0].layer = qualified.id.clone();
        let mut source = KernelSessionV2::new("duplicate-layer-source").unwrap();
        source.import_document_atomic_at(0, graph.clone(), entities.clone()).unwrap();
        let checkpoint = source.export_checkpoint_json().unwrap();

        for version in [7, 8] {
            let result = exchange(&source, ExportRequest::Rhino { version: Some(version), ids: None, unit: None }).unwrap();
            let rows = result["layerNameMapping"].as_array().unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0], json!({"layerId":duplicate.id.0,"originalName":duplicate.name,
                "exportedName":"reference concept - 7b2547d8-8d61-8291-a739-374fccb079e5 - 2"}));
            assert_eq!(rows[1], json!({"layerId":qualified.id.0,"originalName":qualified.name,
                "exportedName":"Architecture - walls - 0ba742cb-34d3-8984-aca9-6358d5f1003e"}));
            let bytes = STANDARD.decode(result["bytesBase64"].as_str().unwrap()).unwrap();
            let (mut cold, cold_entities) = prepare_native_3dm_document(&bytes).unwrap();
            // The writer admits only its generated empty history table.
            assert!(cold.source_omissions.iter().all(|o| o.type_code == 0x10000026 && o.byte_length == 12));
            cold.source_omissions.clear();
            let mut expected = graph.clone();
            for row in rows {
                let layer = expected.layers.iter_mut().find(|l| l.id.0 == row["layerId"].as_str().unwrap()).unwrap();
                layer.name = row["exportedName"].as_str().unwrap().into();
            }
            assert_eq!(cold, expected);
            assert_eq!(cold_entities, entities);
            assert_eq!(source.export_checkpoint_json().unwrap(), checkpoint);
        }

        // Only selected objects' dependency layers survive export_scope.
        // The same sibling spelling is harmless if the conflicting sibling
        // is not in the scope; no speculative name mapping is emitted.
        let ids = vec![graph.objects[0].id.0.clone()];
        let result = exchange(&source, ExportRequest::Rhino { version: Some(8), ids: Some(ids), unit: None }).unwrap();
        assert!(result.get("layerNameMapping").is_none());
        assert_eq!(source.export_checkpoint_json().unwrap(), checkpoint);
    }

    #[test]
    fn native_3dm_export_disambiguates_groups_and_definitions_without_flattening() {
        let (mut graph, entities) = prepare_native_3dm_document(include_bytes!(
            "../../tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm"
        )).unwrap();
        graph.source_omissions.clear();
        graph.groups[0].name = "level-1".into();
        let mut second_group = graph.groups[0].clone();
        second_group.id = DocumentIdV2("a0000000-0000-4000-8000-000000000001".into());
        second_group.name = "LEVEL-1".into();

        graph.definitions[0].name = "Residential module".into();
        let mut nested = graph.instances[0].clone();
        let mut second_definition = graph.definitions[0].clone();
        second_definition.id = DocumentIdV2("a0000000-0000-4000-8000-000000000002".into());
        second_definition.name = "residential module".into();
        nested.id = DocumentIdV2("a0000000-0000-4000-8000-000000000003".into());
        nested.name = "Nested original module".into();
        nested.owner = DocumentOwnerV2::Definition { id: second_definition.id.clone() };
        nested.mode = DocumentObjectModeV2::DefinitionMember;
        second_definition.members = vec![nested.id.clone()];
        let mut second_root = graph.instances[0].clone();
        second_root.id = DocumentIdV2("a0000000-0000-4000-8000-000000000004".into());
        second_root.definition = second_definition.id.clone();
        second_root.name = "Second linked root".into();
        // Use a real second Group on the second Block, not a hierarchy alias.
        second_group.members = vec![second_root.id.clone()];
        graph.groups.push(second_group.clone());
        graph.definitions.push(second_definition.clone());
        graph.instances.extend([nested, second_root.clone()]);

        let mut source = KernelSessionV2::new("duplicate-component-source").unwrap();
        source.import_document_atomic_at(0, graph.clone(), entities.clone()).unwrap();
        let checkpoint = source.export_checkpoint_json().unwrap();
        for version in [7, 8] {
            let result = exchange(&source, ExportRequest::Rhino { version: Some(version), ids: None, unit: None }).unwrap();
            assert!(result.get("layerNameMapping").is_none());
            assert_eq!(result["groupNameMapping"], json!([{"groupId":second_group.id.0,"originalName":second_group.name,
                "exportedName":"LEVEL-1 - a0000000-0000-4000-8000-000000000001"}]));
            assert_eq!(result["definitionNameMapping"], json!([{"definitionId":second_definition.id.0,"originalName":second_definition.name,
                "exportedName":"residential module - a0000000-0000-4000-8000-000000000002"}]));
            let bytes = STANDARD.decode(result["bytesBase64"].as_str().unwrap()).unwrap();
            let (mut cold, cold_entities) = prepare_native_3dm_document(&bytes).unwrap();
            assert!(cold.source_omissions.iter().all(|o| o.type_code == 0x10000026 && o.byte_length == 12));
            cold.source_omissions.clear();
            let mut expected = graph.clone();
            expected.groups.last_mut().unwrap().name = result["groupNameMapping"][0]["exportedName"].as_str().unwrap().into();
            expected.definitions.last_mut().unwrap().name = result["definitionNameMapping"][0]["exportedName"].as_str().unwrap().into();
            assert_eq!(cold, expected);
            assert_eq!(cold_entities, entities);
            assert_eq!(source.export_checkpoint_json().unwrap(), checkpoint);
        }

        // The selected second instance still needs its two nested definitions,
        // but its unique Group can keep the original name in this scope.
        let ids = vec![second_root.id.0.clone()];
        let result = exchange(&source, ExportRequest::Rhino { version: Some(8), ids: Some(ids), unit: None }).unwrap();
        assert!(result.get("groupNameMapping").is_none());
        assert_eq!(result["definitionNameMapping"].as_array().unwrap().len(), 1);
        assert_eq!(source.export_checkpoint_json().unwrap(), checkpoint);
    }


    #[test]
    fn native_3dm_export_resolves_conflicting_group_member_orders_only_after_strict_refusal() {
        let (mut graph, entities) = prepare_native_3dm_document(include_bytes!(
            "../../tomo-nurbs/src/brep/v2/testdata/p2b_native_metadata.3dm"
        )).unwrap();
        graph.source_omissions.clear();
        let mut source = KernelSessionV2::new("compatible-group-order").unwrap();
        source.import_document_atomic_at(0, graph.clone(), entities.clone()).unwrap();
        let ordinary = exchange(&source, ExportRequest::Rhino { version: Some(8), ids: None, unit: None }).unwrap();
        assert!(ordinary.get("groupMemberOrderMapping").is_none());

        // Both objects retain their exact group membership but one group's
        // requested order conflicts with the global native object table.
        let mut reversed = graph.groups[0].clone();
        reversed.id = DocumentIdV2("a0000000-0000-4000-8000-000000000005".into());
        reversed.name = "Contradictory order".into();
        let a = graph.objects[0].id.clone();
        let b = graph.objects[1].id.clone();
        graph.groups[0].members = vec![a.clone(), b.clone()];
        reversed.members = vec![b.clone(), a.clone()];
        graph.groups.push(reversed.clone());
        let mut source = KernelSessionV2::new("conflicting-group-order").unwrap();
        source.import_document_atomic_at(0, graph.clone(), entities.clone()).unwrap();
        let checkpoint = source.export_checkpoint_json().unwrap();
        assert!(matches!(write_native_3dm_document(&source, Native3dmWriteVersion::V8),
            Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason == "native 3DM: group member orders cannot coexist in one native object table"));
        for version in [7, 8] {
            let result = exchange(&source, ExportRequest::Rhino { version: Some(version), ids: None, unit: None }).unwrap();
            assert_eq!(result["groupMemberOrderMapping"], json!([{
                "groupId":reversed.id.0, "originalMemberIds":[b,a], "exportedMemberIds":[a,b],
            }]));
            let bytes = STANDARD.decode(result["bytesBase64"].as_str().unwrap()).unwrap();
            let (mut cold, cold_entities) = prepare_native_3dm_document(&bytes).unwrap();
            assert!(cold.source_omissions.iter().all(|o| o.type_code == 0x10000026 && o.byte_length == 12));
            cold.source_omissions.clear();
            let mut expected = graph.clone();
            expected.groups.last_mut().unwrap().members = vec![a.clone(),b.clone()];
            assert_eq!(cold, expected);
            assert_eq!(cold_entities, entities);
            assert_eq!(source.export_checkpoint_json().unwrap(), checkpoint);
        }
    }


    #[test]
    fn native_3dm_export_uses_certified_definition_geometry_chart_readback() {
        use tomo_geom::{Plane, Vec3};
        use tomo_nurbs::brep::v2::{BodyId, RigidPlacement, session_document::{
            DocumentDefinitionV2, DocumentInstanceV2, DocumentMaterialSourceV2,
        }};
        let mut authored = KernelSessionV2::new("authored-local-box").unwrap();
        let mut plane = Plane::xy();
        plane.origin = Vec3::new(0.15, 0., 0.);
        authored.execute_at(0, KernelCommandV2::Box {
            id: BodyId("layered-authored-box".into()),
            placement: RigidPlacement::try_from(plane).unwrap(),
            width:0.14, depth:0.25, height:0.2,
        }).unwrap();
        let scoped = export_scope(&authored,None,None).unwrap();
        let mut graph = scoped.document_graph().unwrap().clone();
        let entity = scoped.entities().next().unwrap().1.clone();
        let def_id = DocumentIdV2("a0000000-0000-4000-8000-000000000010".into());
        let member = &mut graph.objects[0];
        member.owner = DocumentOwnerV2::Definition { id:def_id.clone() };
        member.mode = DocumentObjectModeV2::DefinitionMember;
        member.geometry = DocumentGeometryV2::DefinitionEntity { entity:entity.clone().into() };
        graph.definitions.push(DocumentDefinitionV2 {
            id:def_id.clone(), name:"Authored Block".into(), description:String::new(), url:String::new(),
            url_tag:String::new(), units:4, metres_per_unit:1., custom_unit_name:String::new(),
            members:vec![member.id.clone()],
        });
        let transform = [[1.,0.,0.,2.],[0.,1.,0.,3.],[0.,0.,1.,4.],[0.,0.,0.,1.]];
        graph.instances.push(DocumentInstanceV2 {
            id:DocumentIdV2("a0000000-0000-4000-8000-000000000011".into()),
            name:"Placed original".into(), owner:DocumentOwnerV2::Model, mode:DocumentObjectModeV2::Normal,
            definition:def_id, layer:member.layer.clone(), material:None, material_source:DocumentMaterialSourceV2::Layer,
            native_transform:transform, metre_transform:transform,
        });
        let mut source = KernelSessionV2::new("embedded-authored-box").unwrap();
        source.import_document_atomic_at(0, graph.clone(), vec![]).unwrap();
        let checkpoint = source.export_checkpoint_json().unwrap();
        for version in [7,8] {
            let result = exchange(&source,ExportRequest::Rhino{version:Some(version),ids:None,unit:None}).unwrap();
            let rows=result["definitionGeometryChartMapping"].as_array().unwrap();
            assert_eq!(rows.len(),1);
            let bytes=STANDARD.decode(result["bytesBase64"].as_str().unwrap()).unwrap();
            let (mut cold, loose)=prepare_native_3dm_document(&bytes).unwrap();
            assert!(loose.is_empty());
            cold.source_omissions.clear();
            let DocumentGeometryV2::DefinitionEntity {entity:actual}=&cold.objects[0].geometry else {panic!("definition member lost")};
            let row=&rows[0];
            assert_eq!(row["objectId"],graph.objects[0].id.0);
            assert_eq!(row["entityId"],entity.id().0);
            assert_eq!(row["exactNativeRootRoundtripVerified"],true);
            assert_ne!(&entity,actual.as_ref());
            let original=entity.body().unwrap();
            let readback=actual.body().unwrap();
            assert_eq!(original.id,readback.id);
            assert_eq!(original.vertices.iter().map(|p|&p.id).collect::<Vec<_>>(),readback.vertices.iter().map(|p|&p.id).collect::<Vec<_>>());
            assert_eq!(original.edges.iter().map(|p|&p.id).collect::<Vec<_>>(),readback.edges.iter().map(|p|&p.id).collect::<Vec<_>>());
            assert_eq!(original.faces.iter().map(|p|&p.id).collect::<Vec<_>>(),readback.faces.iter().map(|p|&p.id).collect::<Vec<_>>());
            let mut expected=graph.clone();
            expected.objects[0].geometry=cold.objects[0].geometry.clone();
            assert_eq!(cold,expected);
            assert_eq!(source.export_checkpoint_json().unwrap(),checkpoint);
        }
    }

}
