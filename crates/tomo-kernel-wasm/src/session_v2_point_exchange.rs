//! Pinned model-space POINT/LINE export; not a Make2D projection. Never silently
//! drop an unsupported visible or explicitly selected object.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use tomo_nurbs::brep::v2::session_document::{DocumentGeometryV2, DocumentObjectModeV2};
pub(super) fn model_points(
    s: &KernelSessionV2,
    ids: Option<Vec<String>>,
) -> Result<Vec<u8>, String> {
    let mut requested = match ids {
        None => None,
        Some(rows) => {
            let n = rows.len();
            let unique: BTreeSet<_> = rows.into_iter().collect();
            if n == 0 || n > 4096 || n != unique.len() {
                return Err("Invalid exact selection".into());
            }
            Some(unique)
        }
    };
    let mut links = BTreeMap::new();
    let mut layers = BTreeMap::new();
    if let Some(g) = s.document_graph() {
        if requested.is_none() && !g.instances.is_empty() {
            return Err("DXF point export does not flatten block occurrences".into());
        }
        let mut styles = BTreeMap::new();
        for l in &g.layers {
            styles.insert(&l.id, l);
        }
        let mut state_cache = BTreeMap::new();
        for o in &g.objects {
            if let DocumentGeometryV2::SessionEntity { id } = &o.geometry {
                if requested.as_ref().is_some_and(|sel| !sel.contains(&id.0)) {
                    continue;
                }
                let l = styles.get(&o.layer).ok_or("Missing point layer")?;
                let (visible, locked) = *state_cache.entry(&o.layer).or_insert_with(|| {
                    let (mut visible, mut locked) = (l.visible, l.locked);
                    // Session graph admission has already verified parent indices, depth and cycles.
                    let mut ancestor = l.parent.as_ref();
                    while let Some(p) = ancestor {
                        let Some(parent) = styles.get(p) else {
                            return (false, true);
                        };
                        visible &= parent.visible;
                        locked |= parent.locked;
                        ancestor = parent.parent.as_ref();
                    }
                    (visible, locked)
                });
                let show = visible && o.mode != DocumentObjectModeV2::Hidden;
                if !show {
                    if requested.is_some() {
                        return Err("A selected entity is hidden".into());
                    }
                    links.insert(id, (l.name.as_str(), false));
                    continue;
                }
                if l.parent.is_some() {
                    return Err(
                        "Nested layer names cannot be losslessly represented in flat DXF".into(),
                    );
                }
                links.insert(id, (l.name.as_str(), show));
                if layers.get(&l.name).is_some_and(|(id, _)| *id != &l.id) {
                    return Err("Ambiguous DXF layer name".into());
                }
                layers.insert(
                    l.name.clone(),
                    (
                        &l.id,
                        tomo_cad::CadSceneLayer {
                            name: l.name.clone(),
                            color: [l.color[0], l.color[1], l.color[2]],
                            visible,
                            locked,
                            frozen: false,
                        },
                    ),
                );
            }
        }
    }
    let mut points = Vec::new();
    let mut lines = Vec::new();
    for (id, e) in s.entities() {
        if requested.as_mut().is_some_and(|set| !set.remove(&id.0)) {
            continue;
        }
        let (layer, visible) = match links.get(id).copied() {
            Some(row) => row,
            None if s.document_graph().is_none() => ("0", true),
            None => return Err("Cannot infer a layer for unbound document geometry".into()),
        };
        if !visible {
            if requested.is_some() {
                return Err("A selected point is hidden".into());
            }
            continue;
        }
        match e {
            KernelEntityV2::Point{point,..}=>points.push((layer.to_owned(),[point.x,point.y,point.z])),
            KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..}=>lines.push((layer.to_owned(),[[start.x,start.y,start.z],[end.x,end.y,end.z]])),
            _=>return Err("Model-space DXF supports exact points and lines; export refused without dropping other geometry".into())
        }
    }
    if requested.is_some_and(|rows| !rows.is_empty()) {
        return Err("Unknown or stale exact selection".into());
    }
    let styles = layers.into_values().map(|(_, l)| l).collect::<Vec<_>>();
    tomo_cad::export_exact_points_and_lines_to_dxf(&points, &lines, &styles)
        .map(String::into_bytes)
        .map_err(|e| e.to_string())
}

/// A loose point-only model has no native attributes to preserve. Allocate
/// file-local UUIDs on a deterministic new model layer, retain every original
/// handle as the native object name, and leave the owning document untouched.
pub(super) fn loose_rhino(
    s: &KernelSessionV2,
    v: Native3dmWriteVersion,
) -> Result<Vec<u8>, String> {
    use tomo_nurbs::brep::v2::{
        command::EntityIdV2,
        session_document::{
            DocumentGraphSchemaV2, DocumentGraphV2, DocumentIdV2, DocumentLayerV2,
            DocumentMaterialSourceV2, DocumentObjectV2, DocumentOwnerV2,
        },
    };
    if s.document_graph().is_some() || !(1..=4096).contains(&s.entities().count()) {
        return Err("Expected 1..4096 unbound model points".into());
    }
    let layer = DocumentIdV2("00000000-0000-4000-8000-000000000000".into());
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: layer.clone(),
            name: "Default".into(),
            parent: None,
            material: None,
            color: [0, 0, 0, 0],
            plot_color: [0, 0, 0, 0],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    let mut entities = Vec::new();
    for (i, (source, e)) in s.entities().enumerate() {
        let KernelEntityV2::Point { point, .. } = e else {
            return Err("Cannot omit non-point geometry from a point archive".into());
        };
        let suffix = format!("{:012x}", i + 1);
        let id = EntityIdV2(format!("00000000000000408000{suffix}"));
        graph.objects.push(DocumentObjectV2 {
            id: DocumentIdV2(format!("00000000-0000-4000-8000-{suffix}")),
            name: source.0.clone(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id.clone() },
        });
        entities.push(KernelEntityV2::Point { id, point: *point });
    }
    let mut file = KernelSessionV2::new("point-file").map_err(|e| e.to_string())?;
    file.import_document_atomic_at(0, graph, entities)
        .map_err(|e| e.to_string())?;
    write_native_3dm_document(&file, v).map_err(|e| e.to_string())
}
