//! Read-only engineering export scope. Geometry stays in native SI units;
//! only the archive's document display unit is changed.
use super::{
    command::{KernelCommandV2, KernelEntityV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    session_document::*,
    BrepV2Error,
};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

type Result<T> = std::result::Result<T, KernelSessionErrorV2>;
fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "exchange scope",
        reason: reason.into(),
    }
    .into()
}

fn new_uuid(key: &str, used: &mut BTreeSet<DocumentIdV2>) -> DocumentIdV2 {
    for salt in 0u64.. {
        let digest = Sha256::digest(format!("tomo.exchange/{key}/{salt}").as_bytes());
        let mut b: [u8; 16] = digest[..16].try_into().unwrap();
        b[6] = (b[6] & 15) | 0x50;
        b[8] = (b[8] & 63) | 0x80;
        let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let id = DocumentIdV2(format!(
            "{}-{}-{}-{}-{}",
            &h[..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..]
        ));
        if used.insert(id.clone()) {
            return id;
        }
    }
    unreachable!()
}
fn blank() -> DocumentGraphV2 {
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    }
}
fn default_layer(graph: &mut DocumentGraphV2, used: &mut BTreeSet<DocumentIdV2>) -> DocumentIdV2 {
    if let Some(layer) = graph.layers.first() {
        return layer.id.clone();
    }
    let id = new_uuid("default-layer", used);
    graph.layers.push(DocumentLayerV2 {
        id: id.clone(),
        name: "Default".into(),
        parent: None,
        material: None,
        color: [255, 255, 255, 0],
        plot_color: [0, 0, 0, 0],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    });
    id
}

/// Return a temporary native session with exactly the exported root geometry,
/// its referenced definitions and metadata. No IDs or history on `source` change.
pub fn export_scope(
    source: &KernelSessionV2,
    ids: Option<&[String]>,
    unit: Option<u32>,
) -> Result<KernelSessionV2> {
    if ids.is_some_and(|ids| ids.is_empty()) {
        return Err(invalid("Select objects to export."));
    }
    let mut graph = source.document_graph().cloned().unwrap_or_else(blank);
    let mut used: BTreeSet<_> = graph
        .layers
        .iter()
        .map(|r| r.id.clone())
        .chain(graph.materials.iter().map(|r| r.id.clone()))
        .chain(graph.groups.iter().map(|r| r.id.clone()))
        .chain(graph.definitions.iter().map(|r| r.id.clone()))
        .chain(graph.objects.iter().map(|r| r.id.clone()))
        .chain(graph.instances.iter().map(|r| r.id.clone()))
        .collect();
    let bound: BTreeSet<_> = graph
        .objects
        .iter()
        .filter_map(|o| match &o.geometry {
            DocumentGeometryV2::SessionEntity { id } => Some(id.clone()),
            _ => None,
        })
        .collect();
    for (id, _) in source.entities().filter(|(id, _)| !bound.contains(*id)) {
        let layer = default_layer(&mut graph, &mut used);
        graph.objects.push(DocumentObjectV2 {
            id: new_uuid(&format!("entity/{}", id.0), &mut used),
            name: id.0.clone(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer,
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id.clone() },
        });
    }
    if let Some(ids) = ids {
        let mut roots: BTreeSet<_> = ids.iter().cloned().map(DocumentIdV2).collect();
        // Groups are selection aliases, never extra physical geometry.
        loop {
            let n = roots.len();
            for group in &graph.groups {
                if roots.contains(&group.id) {
                    roots.extend(group.members.iter().cloned());
                }
            }
            if n == roots.len() {
                break;
            }
        }
        let mut retained = BTreeSet::new();
        for object in &graph.objects {
            if object.owner == DocumentOwnerV2::Model
                && (roots.contains(&object.id)
                    || matches!(&object.geometry,DocumentGeometryV2::SessionEntity{id} if roots.contains(&DocumentIdV2(id.0.clone()))))
            {
                retained.insert(object.id.clone());
            }
        }
        let mut defs = BTreeSet::new();
        for instance in &graph.instances {
            if instance.owner == DocumentOwnerV2::Model && roots.contains(&instance.id) {
                retained.insert(instance.id.clone());
                defs.insert(instance.definition.clone());
            }
        }
        // Keep the full definition closure, not a flattened duplicate.
        loop {
            let n = defs.len();
            for instance in &graph.instances {
                if matches!(&instance.owner,DocumentOwnerV2::Definition{id} if defs.contains(id)) {
                    defs.insert(instance.definition.clone());
                }
            }
            if n == defs.len() {
                break;
            }
        }
        graph.objects.retain(|o| match &o.owner {
            DocumentOwnerV2::Model => retained.contains(&o.id),
            DocumentOwnerV2::Definition { id } => defs.contains(id),
        });
        graph.instances.retain(|i| match &i.owner {
            DocumentOwnerV2::Model => retained.contains(&i.id),
            DocumentOwnerV2::Definition { id } => defs.contains(id),
        });
        graph.definitions.retain(|d| defs.contains(&d.id));
        let mut group_ids = retained.clone();
        loop {
            let n = group_ids.len();
            for group in &graph.groups {
                if group.members.iter().any(|m| group_ids.contains(m)) {
                    group_ids.insert(group.id.clone());
                }
            }
            if n == group_ids.len() {
                break;
            }
        }
        graph.groups.retain_mut(|g| {
            g.members.retain(|m| group_ids.contains(m));
            !g.members.is_empty()
        });
        let mut layers: BTreeSet<_> = graph
            .objects
            .iter()
            .map(|o| o.layer.clone())
            .chain(graph.instances.iter().map(|i| i.layer.clone()))
            .collect();
        loop {
            let n = layers.len();
            for l in &graph.layers {
                if layers.contains(&l.id) {
                    layers.extend(l.parent.iter().cloned());
                }
            }
            if n == layers.len() {
                break;
            }
        }
        graph.layers.retain(|l| layers.contains(&l.id));
        let materials: BTreeSet<_> = graph
            .layers
            .iter()
            .filter_map(|l| l.material.clone())
            .chain(graph.objects.iter().filter_map(|o| o.material.clone()))
            .chain(graph.instances.iter().filter_map(|i| i.material.clone()))
            .collect();
        let objects: BTreeSet<_> = graph.objects.iter().map(|o| o.id.clone()).collect();
        graph.materials.retain_mut(|m| {
            m.face_bindings.retain(|(id, _)| objects.contains(id));
            materials.contains(&m.id) || !m.face_bindings.is_empty()
        });
    }
    if graph.objects.is_empty() && graph.instances.is_empty() {
        return Err(invalid("No native geometry found in this export scope."));
    }
    if let Some(unit) = unit {
        set_display_unit(&mut graph, unit)?;
    }
    let entities: Vec<KernelEntityV2> = graph
        .objects
        .iter()
        .filter_map(|o| match &o.geometry {
            DocumentGeometryV2::SessionEntity { id } => Some(
                source
                    .entity(id)
                    .cloned()
                    .ok_or_else(|| invalid("Export object no longer exists.")),
            ),
            _ => None,
        })
        .collect::<Result<_>>()?;
    if entities.iter().any(|e|matches!(e,KernelEntityV2::Body{body} if super::native_subd::candidate(body))){
        return Err(invalid("Convert native SubD limit faces with ToNURBS before this B-Rep exchange; the control cage is not a smooth solid."));
    }
    let mut scoped = KernelSessionV2::new("exchange-scope")?;
    scoped.execute_at(
        0,
        KernelCommandV2::ImportExchangeDocument { graph, entities },
    )?;
    Ok(scoped)
}

pub(crate) fn set_display_unit(graph: &mut DocumentGraphV2, unit: u32) -> Result<()> {
    let factor = native_document_unit_factor(unit)
        .ok_or_else(|| invalid("Choose a supported document unit."))?;
    if graph.unit_system != unit {
        graph.unit_system = unit;
        graph.metres_per_unit = factor;
        for instance in &mut graph.instances {
            for row in 0..3 {
                instance.native_transform[row][3] = instance.metre_transform[row][3] / factor;
                instance.metre_transform[row][3] = instance.native_transform[row][3] * factor;
            }
        }
    }
    Ok(())
}
