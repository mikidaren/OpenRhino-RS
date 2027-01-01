//! Revision-preparation helpers for the authored document layer graph.
//! Layer order is explicit, identity is never inferred from a display name,
//! and a failed batch leaves its caller's graph unchanged.
use crate::brep::v2::{
    session_document::{DocumentGraphV2, DocumentIdV2, DocumentLayerV2},
    BrepV2Error,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const MAX_LAYER_ROWS: usize = 32_768;
const MAX_LAYER_EDITS: usize = 256;
const MAX_LAYER_DEPTH: usize = 64;
const MAX_LAYER_TEXT: usize = 4 * 1024 * 1024;

type R<T> = Result<T, BrepV2Error>;

fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "document layer edit",
        reason: reason.into(),
    }
}

fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

/// Id-based authored changes, independent of display visibility or a UI
/// selection. Reorder uses the absolute index in the final layer array.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayerEditV2 {
    Create {
        layer: DocumentLayerV2,
    },
    Rename {
        id: DocumentIdV2,
        name: String,
    },
    Reparent {
        id: DocumentIdV2,
        #[serde(deserialize_with = "nullable")]
        parent: Option<DocumentIdV2>,
    },
    Reorder {
        id: DocumentIdV2,
        index: usize,
    },
    Delete {
        id: DocumentIdV2,
    },
    SetMaterial {
        id: DocumentIdV2,
        #[serde(deserialize_with = "nullable")]
        material: Option<DocumentIdV2>,
    },
    SetVisibility {
        id: DocumentIdV2,
        visible: bool,
    },
    SetLocked {
        id: DocumentIdV2,
        locked: bool,
    },
    SetAppearance {
        id: DocumentIdV2,
        color: [u8; 4],
        plot_color: [u8; 4],
        plot_weight_mm: f64,
        expanded: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerStateV2 {
    pub visible: bool,
    pub locked: bool,
}

fn valid_id(id: &DocumentIdV2) -> bool {
    id.0.len() == 36
        && id.0 != "00000000-0000-0000-0000-000000000000"
        && id.0.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

fn valid_name(name: &str) -> R<()> {
    if name.trim().is_empty() || name.contains('\0') || name.len() > MAX_LAYER_TEXT {
        return Err(invalid("invalid layer name"));
    }
    Ok(())
}

fn layer_index(layers: &[DocumentLayerV2], id: &DocumentIdV2) -> R<usize> {
    layers
        .iter()
        .position(|layer| &layer.id == id)
        .ok_or_else(|| invalid("unknown layer ID"))
}

fn check_parent(layers: &[DocumentLayerV2], parent: Option<&DocumentIdV2>) -> R<()> {
    if let Some(parent) = parent {
        layer_index(layers, parent)?;
    }
    Ok(())
}

fn check_material(graph: &DocumentGraphV2, material: Option<&DocumentIdV2>) -> R<()> {
    if material.is_some_and(|id| !graph.materials.iter().any(|m| &m.id == id)) {
        return Err(invalid("unknown layer material ID"));
    }
    Ok(())
}

fn index(layers: &[DocumentLayerV2]) -> R<BTreeMap<&DocumentIdV2, &DocumentLayerV2>> {
    if layers.len() > MAX_LAYER_ROWS {
        return Err(invalid("layer row budget exceeded"));
    }
    let indexed = layers
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    if indexed.len() != layers.len() || layers.iter().any(|l| !valid_id(&l.id)) {
        return Err(invalid("invalid or duplicated layer ID"));
    }
    Ok(indexed)
}

fn check_hierarchy(layers: &[DocumentLayerV2]) -> R<()> {
    let indexed = index(layers)?;
    // Each path is followed at most MAX_LAYER_DEPTH steps, irrespective of
    // breadth or whether several children share the same ancestor.
    for l in layers {
        let mut next = Some(&l.id);
        let mut seen = BTreeSet::new();
        while let Some(id) = next {
            if seen.len() >= MAX_LAYER_DEPTH || !seen.insert(id) {
                return Err(invalid("cyclic or over-depth layer hierarchy"));
            }
            next = indexed
                .get(id)
                .ok_or_else(|| invalid("missing parent layer"))?
                .parent
                .as_ref();
        }
    }
    Ok(())
}

/// Effective visibility/lock follows actual authored ancestors. A hidden
/// parent hides descendants; a locked parent locks descendants. This
/// function does not invent a material inheritance or active-layer policy.
pub fn effective_layer_state(graph: &DocumentGraphV2, id: &DocumentIdV2) -> R<LayerStateV2> {
    let indexed = index(&graph.layers)?;
    let mut visible = true;
    let mut locked = false;
    let mut next = Some(id);
    let mut seen = BTreeSet::new();
    while let Some(id) = next {
        if seen.len() >= MAX_LAYER_DEPTH || !seen.insert(id) {
            return Err(invalid("cyclic or over-depth layer hierarchy"));
        }
        let layer = indexed.get(id).ok_or_else(|| invalid("unknown layer ID"))?;
        visible &= layer.visible;
        locked |= layer.locked;
        next = layer.parent.as_ref();
    }
    Ok(LayerStateV2 { visible, locked })
}

/// Apply layer edits atomically. Mode-only batches can cover every authored
/// layer; structurally changing batches retain the existing operation budget.
/// The caller may pass a freshly authored
/// empty graph when creating its first layer. Full cross-table validation
/// and historical ID reservation belong to the enclosing session commit.
/// Existing object and definition geometry, omission inventory, and every
/// non-layer row are untouched.
pub fn apply_layer_edits(graph: &mut DocumentGraphV2, edits: &[LayerEditV2]) -> R<()> {
    let mode_only = edits.iter().all(|edit| matches!(edit,
        LayerEditV2::SetVisibility { .. } | LayerEditV2::SetLocked { .. }));
    let limit = if mode_only { MAX_LAYER_ROWS * 2 } else { MAX_LAYER_EDITS };
    if edits.is_empty() || edits.len() > limit {
        return Err(invalid("layer edit batch exceeds its authored state or structural operation budget"));
    }
    let text_bytes = edits
        .iter()
        .map(|edit| match edit {
            LayerEditV2::Create { layer } => layer.name.len(),
            LayerEditV2::Rename { name, .. } => name.len(),
            _ => 0,
        })
        .fold(0usize, usize::saturating_add);
    if text_bytes > MAX_LAYER_TEXT {
        return Err(invalid("layer edit text budget exceeded"));
    }
    check_hierarchy(&graph.layers)?;
    let mut layers = graph.layers.clone();
    // A mode-only transaction cannot add, remove or reorder rows, so index
    // once for full-layer visibility/lock operations without O(N²) scans.
    let mode_index = mode_only.then(|| layers.iter().enumerate()
        .map(|(i, layer)| (layer.id.clone(), i)).collect::<BTreeMap<_, _>>());
    let mode_row = |layers: &[DocumentLayerV2], id: &DocumentIdV2| -> R<usize> {
        match &mode_index {
            Some(index) => index.get(id).copied().ok_or_else(|| invalid("unknown layer ID")),
            None => layer_index(layers, id),
        }
    };
    let mut known: BTreeSet<_> = graph
        .layers
        .iter()
        .map(|l| l.id.clone())
        .chain(graph.materials.iter().map(|x| x.id.clone()))
        .chain(graph.groups.iter().map(|x| x.id.clone()))
        .chain(graph.definitions.iter().map(|x| x.id.clone()))
        .chain(graph.objects.iter().map(|x| x.id.clone()))
        .chain(graph.instances.iter().map(|x| x.id.clone()))
        .collect();
    let occupied: BTreeSet<_> = graph
        .objects
        .iter()
        .map(|o| &o.layer)
        .chain(graph.instances.iter().map(|i| &i.layer))
        .collect();
    for edit in edits {
        match edit {
            LayerEditV2::Create { layer } => {
                if layers.len() >= MAX_LAYER_ROWS
                    || !valid_id(&layer.id)
                    || !known.insert(layer.id.clone())
                {
                    return Err(invalid(
                        "invalid, duplicate or previously used layer ID in batch",
                    ));
                }
                valid_name(&layer.name)?;
                check_parent(&layers, layer.parent.as_ref())?;
                check_material(graph, layer.material.as_ref())?;
                if !layer.plot_weight_mm.is_finite() {
                    return Err(invalid("nonfinite layer plot weight"));
                }
                layers.push(layer.clone());
            }
            LayerEditV2::Rename { id, name } => {
                valid_name(name)?;
                let i = layer_index(&layers, id)?;
                layers[i].name = name.clone();
            }
            LayerEditV2::Reparent { id, parent } => {
                check_parent(&layers, parent.as_ref())?;
                let i = layer_index(&layers, id)?;
                layers[i].parent = parent.clone();
            }
            LayerEditV2::Reorder { id, index } => {
                let i = layer_index(&layers, id)?;
                if *index >= layers.len() {
                    return Err(invalid("layer order index outside final array"));
                }
                let row = layers.remove(i);
                layers.insert(*index, row);
            }
            LayerEditV2::Delete { id } => {
                let i = layer_index(&layers, id)?;
                if occupied.contains(id) || layers.iter().any(|l| l.parent.as_ref() == Some(id)) {
                    return Err(invalid(
                        "layer has child layers or referenced objects/instances",
                    ));
                }
                layers.remove(i);
            }
            LayerEditV2::SetMaterial { id, material } => {
                check_material(graph, material.as_ref())?;
                let i = layer_index(&layers, id)?;
                layers[i].material = material.clone();
            }
            LayerEditV2::SetVisibility { id, visible } => {
                let i = mode_row(&layers, id)?;
                layers[i].visible = *visible;
            }
            LayerEditV2::SetLocked { id, locked } => {
                let i = mode_row(&layers, id)?;
                layers[i].locked = *locked;
            }
            LayerEditV2::SetAppearance {
                id,
                color,
                plot_color,
                plot_weight_mm,
                expanded,
            } => {
                if !plot_weight_mm.is_finite() {
                    return Err(invalid("nonfinite layer plot weight"));
                }
                let i = layer_index(&layers, id)?;
                layers[i].color = *color;
                layers[i].plot_color = *plot_color;
                layers[i].plot_weight_mm = *plot_weight_mm;
                layers[i].expanded = *expanded;
            }
        }
    }
    check_hierarchy(&layers)?;
    let indexed = index(&layers)?;
    for id in occupied {
        if !indexed.contains_key(id) {
            return Err(invalid(
                "missing layer referenced by document object/instance",
            ));
        }
    }
    if layers
        .iter()
        .map(|l| l.name.len())
        .fold(0usize, usize::saturating_add)
        > MAX_LAYER_TEXT
    {
        return Err(invalid("layer text budget exceeded"));
    }
    if layers == graph.layers {
        return Err(invalid("layer batch makes no change"));
    }
    graph.layers = layers;
    Ok(())
}

pub fn apply_layer_edit(graph: &mut DocumentGraphV2, edit: &LayerEditV2) -> R<()> {
    apply_layer_edits(graph, std::slice::from_ref(edit))
}

#[cfg(test)]
#[path = "session_document_layers_tests.rs"]
mod tests;
