//! Atomic authored object/instance properties and path-qualified effective
//! metadata. No geometry, ownership, native affine or topology is rewritten.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentMaterialBindingV2 {
    ByLayer,
    Object { material: DocumentIdV2 },
    ByParent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentPropertyEditV2 {
    ChangeLayer {
        target: DocumentIdV2,
        layer: DocumentIdV2,
    },
    SetMaterial {
        target: DocumentIdV2,
        binding: DocumentMaterialBindingV2,
    },
    SetVisibility {
        target: DocumentIdV2,
        visible: bool,
    },
    SetLocked {
        target: DocumentIdV2,
        locked: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentEffectiveMaterialKindV2 {
    Layer,
    Object,
    UnresolvedParent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocumentEffectivePropertiesV2 {
    pub target: DocumentIdV2,
    /// Explicit model-root through nested instance IDs, excluding target.
    pub instance_path: Vec<DocumentIdV2>,
    pub authored_layer: DocumentIdV2,
    pub authored_mode: DocumentObjectModeV2,
    pub authored_material_source: DocumentMaterialSourceV2,
    pub material: Option<DocumentIdV2>,
    /// Layer ID or object/instance ID whose binding supplied the material.
    pub material_owner: Option<DocumentIdV2>,
    pub material_kind: DocumentEffectiveMaterialKindV2,
    pub visible: bool,
    pub locked: bool,
}

struct PropsMut<'a> {
    owner: &'a DocumentOwnerV2,
    mode: &'a mut DocumentObjectModeV2,
    layer: &'a mut DocumentIdV2,
    material: &'a mut Option<DocumentIdV2>,
    source: &'a mut DocumentMaterialSourceV2,
}

#[derive(Clone, Copy)]
enum PropertyRowIndex {
    Object(usize),
    Instance(usize),
}

fn props_mut(g: &mut DocumentGraphV2, index: PropertyRowIndex) -> PropsMut<'_> {
    match index {
        PropertyRowIndex::Object(i) => {
            let v = &mut g.objects[i];
            PropsMut { owner: &v.owner, mode: &mut v.mode, layer: &mut v.layer,
                material: &mut v.material, source: &mut v.material_source }
        }
        PropertyRowIndex::Instance(i) => {
            let v = &mut g.instances[i];
            PropsMut { owner: &v.owner, mode: &mut v.mode, layer: &mut v.layer,
                material: &mut v.material, source: &mut v.material_source }
        }
    }
}

fn set_visibility(mode: DocumentObjectModeV2, visible: bool) -> Result<DocumentObjectModeV2> {
    use DocumentObjectModeV2::*;
    match (mode, visible) {
        (DefinitionMember, _) => {
            Err(invalid("definition member has no independent visibility mode").into())
        }
        (Locked, false) => {
            Err(invalid("native object mode cannot encode hidden and locked simultaneously").into())
        }
        (Locked, true) => Ok(Locked),
        (_, true) => Ok(Normal),
        (_, false) => Ok(Hidden),
    }
}

fn set_locked(mode: DocumentObjectModeV2, locked: bool) -> Result<DocumentObjectModeV2> {
    use DocumentObjectModeV2::*;
    match (mode, locked) {
        (DefinitionMember, _) => {
            Err(invalid("definition member has no independent lock mode").into())
        }
        (Hidden, true) => {
            Err(invalid("native object mode cannot encode hidden and locked simultaneously").into())
        }
        (Hidden, false) => Ok(Hidden),
        (_, true) => Ok(Locked),
        (_, false) => Ok(Normal),
    }
}

fn material_pair(
    binding: &DocumentMaterialBindingV2,
    owner: &DocumentOwnerV2,
) -> Result<(DocumentMaterialSourceV2, Option<DocumentIdV2>)> {
    use DocumentMaterialBindingV2::*;
    match binding {
        ByLayer => Ok((DocumentMaterialSourceV2::Layer, None)),
        Object { material } => Ok((DocumentMaterialSourceV2::Object, Some(material.clone()))),
        ByParent if matches!(owner, DocumentOwnerV2::Definition { .. }) => {
            Ok((DocumentMaterialSourceV2::Parent, None))
        }
        ByParent => Err(invalid("explicit by-parent binding requires a definition owner").into()),
    }
}

/// Replay proof for a property-only journal delta. All source geometry,
/// IDs, transforms, links, and non-property metadata must be unchanged.
/// The final graph must separately pass ValidatedDocumentV2::build.
pub(in crate::brep::v2::session) fn validate_document_property_transition(
    before: &DocumentGraphV2,
    after: &DocumentGraphV2,
) -> Result<()> {
    let mut normalized = after.clone();
    if before.objects.len() != after.objects.len()
        || before.instances.len() != after.instances.len()
    {
        return Err(invalid("property transaction cannot add or remove document rows").into());
    }
    macro_rules! compare_rows {
        ($rows:ident) => {
            for (old, new) in before.$rows.iter().zip(normalized.$rows.iter_mut()) {
                if old.id != new.id {
                    return Err(invalid("property transaction cannot reorder document rows").into());
                }
                if (old.material_source, &old.material) != (new.material_source, &new.material) {
                    let valid = match new.material_source {
                        DocumentMaterialSourceV2::Layer => new.material.is_none(),
                        DocumentMaterialSourceV2::Object => new.material.is_some(),
                        DocumentMaterialSourceV2::Parent => {
                            new.material.is_none()
                                && matches!(new.owner, DocumentOwnerV2::Definition { .. })
                        }
                    };
                    if !valid {
                        return Err(invalid(
                            "property transaction has inconsistent material binding",
                        )
                        .into());
                    }
                }
                new.mode = old.mode;
                new.layer = old.layer.clone();
                new.material = old.material.clone();
                new.material_source = old.material_source;
            }
        };
    }
    compare_rows!(objects);
    compare_rows!(instances);
    if &normalized != before {
        return Err(invalid("property transaction changed non-property document data").into());
    }
    if before == after {
        return Err(invalid("empty or no-op document property transaction").into());
    }
    Ok(())
}

/// Apply one bounded batch to a clone, and publish only a fully validated graph.
pub fn apply_property_edits(
    graph: &mut DocumentGraphV2,
    edits: &[DocumentPropertyEditV2],
) -> Result<()> {
    // The real document row budget owns capacity, not a UI selection-chunk
    // limit. Each authored row can receive at most one edit per property.
    // Inspect the actual row indices once so a full-document action does not
    // repeatedly scan the vector of all model and definition rows.
    let row_count = graph.objects.len().checked_add(graph.instances.len())
        .filter(|n| *n <= MAX_ROWS)
        .ok_or_else(|| invalid("document property row budget exceeded"))?;
    if edits.is_empty() || edits.len() > row_count.saturating_mul(4) {
        return Err(invalid("document property edits exceed the authored rows and property fields").into());
    }
    let rows: BTreeMap<_, _> = graph.objects.iter().enumerate()
        .map(|(i, row)| (&row.id, PropertyRowIndex::Object(i)))
        .chain(graph.instances.iter().enumerate()
            .map(|(i, row)| (&row.id, PropertyRowIndex::Instance(i))))
        .collect();
    let layer_ids: BTreeSet<_> = graph.layers.iter().map(|row| &row.id).collect();
    let material_ids: BTreeSet<_> = graph.materials.iter().map(|row| &row.id).collect();
    let mut staged = graph.clone();
    let mut seen = BTreeSet::new();
    for edit in edits {
        let (target, key) = match edit {
            DocumentPropertyEditV2::ChangeLayer { target, .. } => (target, 0),
            DocumentPropertyEditV2::SetMaterial { target, .. } => (target, 1),
            DocumentPropertyEditV2::SetVisibility { target, .. } => (target, 2),
            DocumentPropertyEditV2::SetLocked { target, .. } => (target, 3),
        };
        if !seen.insert((target, key)) {
            return Err(invalid("duplicate document property edit").into());
        }
        if let DocumentPropertyEditV2::ChangeLayer { layer, .. } = edit {
            if !layer_ids.contains(layer) {
                return Err(invalid("property target layer does not exist").into());
            }
        }
        if let DocumentPropertyEditV2::SetMaterial {
            binding: DocumentMaterialBindingV2::Object { material },
            ..
        } = edit
        {
            if !material_ids.contains(material) {
                return Err(invalid("property target material does not exist").into());
            }
        }
        let index = rows.get(target).copied()
            .ok_or_else(|| invalid("property target is not a represented object or instance"))?;
        let p = props_mut(&mut staged, index);
        match edit {
            DocumentPropertyEditV2::ChangeLayer { layer, .. } => *p.layer = layer.clone(),
            DocumentPropertyEditV2::SetMaterial { binding, .. } => {
                let (source, material) = material_pair(binding, p.owner)?;
                *p.source = source;
                *p.material = material;
            }
            DocumentPropertyEditV2::SetVisibility { visible, .. } => {
                *p.mode = set_visibility(*p.mode, *visible)?
            }
            DocumentPropertyEditV2::SetLocked { locked, .. } => {
                *p.mode = set_locked(*p.mode, *locked)?
            }
        }
    }
    validate_document_property_transition(graph, &staged)?;
    let new = ValidatedDocumentV2::build(staged)?;
    *graph = new.graph;
    Ok(())
}

#[derive(Clone, Copy)]
struct Props<'a> {
    id: &'a DocumentIdV2,
    owner: &'a DocumentOwnerV2,
    mode: DocumentObjectModeV2,
    layer: &'a DocumentIdV2,
    material: &'a Option<DocumentIdV2>,
    source: DocumentMaterialSourceV2,
}

impl<'a> From<&'a DocumentInstanceV2> for Props<'a> {
    fn from(v: &'a DocumentInstanceV2) -> Self {
        Self {
            id: &v.id,
            owner: &v.owner,
            mode: v.mode,
            layer: &v.layer,
            material: &v.material,
            source: v.material_source,
        }
    }
}
impl<'a> From<&'a DocumentObjectV2> for Props<'a> {
    fn from(v: &'a DocumentObjectV2) -> Self {
        Self {
            id: &v.id,
            owner: &v.owner,
            mode: v.mode,
            layer: &v.layer,
            material: &v.material,
            source: v.material_source,
        }
    }
}

type Resolved = (
    Option<DocumentIdV2>,
    Option<DocumentIdV2>,
    DocumentEffectiveMaterialKindV2,
);

fn apply_effective(
    layers: &BTreeMap<&DocumentIdV2, &DocumentLayerV2>,
    p: Props<'_>,
    parent: Resolved,
    visible: &mut bool,
    locked: &mut bool,
) -> Result<Resolved> {
    let layer = layers
        .get(p.layer)
        .ok_or_else(|| invalid("missing property layer"))?;
    let mut current = Some(*layer);
    let mut depth = 0;
    while let Some(l) = current {
        depth += 1;
        if depth > MAX_TREE_DEPTH + 1 {
            return Err(invalid("layer ancestry budget exceeded").into());
        }
        *visible &= l.visible;
        *locked |= l.locked;
        current = l
            .parent
            .as_ref()
            .map(|id| {
                layers
                    .get(id)
                    .copied()
                    .ok_or_else(|| invalid("missing parent layer"))
            })
            .transpose()?;
    }
    *visible &= p.mode != DocumentObjectModeV2::Hidden;
    *locked |= p.mode == DocumentObjectModeV2::Locked;
    Ok(match p.source {
        DocumentMaterialSourceV2::Layer => (
            layer.material.clone(),
            Some(layer.id.clone()),
            DocumentEffectiveMaterialKindV2::Layer,
        ),
        DocumentMaterialSourceV2::Object => (
            p.material.clone(),
            Some(p.id.clone()),
            DocumentEffectiveMaterialKindV2::Object,
        ),
        DocumentMaterialSourceV2::Parent => parent,
    })
}

/// Reuse these immutable indexes across a complete read-only graph traversal.
/// The graph remains borrowed; no cached result can outlive its document.
pub(crate) struct DocumentPropertyIndex<'a> {
    layers: BTreeMap<&'a DocumentIdV2, &'a DocumentLayerV2>,
    instances: BTreeMap<&'a DocumentIdV2, &'a DocumentInstanceV2>,
    objects: BTreeMap<&'a DocumentIdV2, &'a DocumentObjectV2>,
    materials: BTreeMap<&'a DocumentIdV2, &'a DocumentMaterialV2>,
}

impl<'a> DocumentPropertyIndex<'a> {
    pub(crate) fn new(g: &'a DocumentGraphV2) -> Self {
        Self {
            layers: g.layers.iter().map(|l| (&l.id, l)).collect(),
            instances: g.instances.iter().map(|v| (&v.id, v)).collect(),
            objects: g.objects.iter().map(|v| (&v.id, v)).collect(),
            materials: g.materials.iter().map(|v| (&v.id, v)).collect(),
        }
    }

    pub(crate) fn layer(&self, id: &DocumentIdV2) -> Option<&'a DocumentLayerV2> {
        self.layers.get(id).copied()
    }
    pub(crate) fn instance(&self, id: &DocumentIdV2) -> Option<&'a DocumentInstanceV2> {
        self.instances.get(id).copied()
    }
    pub(crate) fn object(&self, id: &DocumentIdV2) -> Option<&'a DocumentObjectV2> {
        self.objects.get(id).copied()
    }
    pub(crate) fn material(&self, id: &DocumentIdV2) -> Option<&'a DocumentMaterialV2> {
        self.materials.get(id).copied()
    }
    pub(crate) fn resolve(
        &self,
        target: &DocumentIdV2,
        instance_path: &[DocumentIdV2],
    ) -> Result<DocumentEffectivePropertiesV2> {
        if instance_path.len() > MAX_TREE_DEPTH {
            return Err(invalid("occurrence path budget exceeded").into());
        }
        let mut owner = DocumentOwnerV2::Model;
        let mut visible = true;
        let mut locked = false;
        let mut resolved = (
            None,
            None,
            DocumentEffectiveMaterialKindV2::UnresolvedParent,
        );
        for id in instance_path {
            let i = self.instances
                .get(id)
                .ok_or_else(|| invalid("unknown occurrence path instance"))?;
            if i.owner != owner {
                return Err(invalid("occurrence path has foreign definition owner").into());
            }
            resolved = apply_effective(
                &self.layers,
                Props::from(*i),
                resolved,
                &mut visible,
                &mut locked,
            )?;
            owner = DocumentOwnerV2::Definition {
                id: i.definition.clone(),
            };
        }
        let p = if let Some(i) = self.instances.get(target) {
            Props::from(*i)
        } else if let Some(v) = self.objects.get(target) {
            Props::from(*v)
        } else {
            return Err(invalid("unknown property target").into());
        };
        if p.owner != &owner {
            return Err(invalid("property target not owned by occurrence path").into());
        }
        let (material, material_owner, material_kind) =
            apply_effective(&self.layers, p, resolved, &mut visible, &mut locked)?;
        Ok(DocumentEffectivePropertiesV2 {
            target: target.clone(),
            instance_path: instance_path.to_vec(),
            authored_layer: p.layer.clone(),
            authored_mode: p.mode,
            authored_material_source: p.source,
            material,
            material_owner,
            material_kind,
            visible,
            locked,
        })
    }
}

impl KernelSessionV2 {
    /// Query one represented object or instance and its exact authored path.
    /// ByLayer means the assigned layer, not an invented ancestor material;
    /// ByParent recursively follows the supplied occurrence chain. A root
    /// ByParent has no represented parent and is explicitly unresolved.
    pub fn document_effective_properties(
        &self,
        target: &DocumentIdV2,
        instance_path: &[DocumentIdV2],
    ) -> Result<DocumentEffectivePropertiesV2> {
        let graph = self.document_graph().ok_or_else(|| invalid("no native document graph"))?;
        DocumentPropertyIndex::new(graph).resolve(target, instance_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{primitives::create_box, BodyId, RigidPlacement};
    use tomo_geom::Plane;

    fn uid(i: u32) -> DocumentIdV2 {
        DocumentIdV2(format!("00000000-0000-0000-0000-{i:012x}"))
    }

    fn fixture() -> DocumentGraphV2 {
        let layer = DocumentLayerV2 {
            id: uid(10),
            name: "facades".into(),
            parent: None,
            material: Some(uid(20)),
            color: [1, 2, 3, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        };
        let mut sub = layer.clone();
        sub.id = uid(11);
        sub.name = "hidden child".into();
        sub.parent = Some(uid(10));
        sub.material = None;
        sub.visible = false;
        sub.locked = true;
        let material = DocumentMaterialV2 {
            face_bindings: Vec::new(),
            id: uid(20),
            name: "brick".into(),
            plugin_id: None,
            ambient: [0; 4],
            diffuse: [173, 77, 47, 0],
            emission: [0; 4],
            specular: [0; 4],
            reflection: [0; 4],
            transparent: [0; 4],
            ior: 1.5,
            reflectivity: 0.,
            shine: 0.,
            transparency: 0.,
            shareable: true,
            disable_lighting: false,
            fresnel: false,
            reflection_glossiness: 0.,
            refraction_glossiness: 0.,
            fresnel_ior: 1.5,
            render_material_id: None,
            use_texture_alpha: false,
        };
        let d = |id, member| DocumentDefinitionV2 {
            id: uid(id),
            name: format!("definition-{id}"),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 4,
            metres_per_unit: 1.,
            custom_unit_name: String::new(),
            members: vec![uid(member)],
        };
        let identity = [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ];
        let inst = |id, owner, definition, mode| DocumentInstanceV2 {
            id: uid(id),
            name: format!("instance-{id}"),
            owner,
            mode,
            definition: uid(definition),
            layer: uid(10),
            material: None,
            material_source: DocumentMaterialSourceV2::Parent,
            native_transform: identity,
            metre_transform: identity,
        };
        let body = create_box(
            BodyId("brick-panel".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.,
            3.,
            4.,
        )
        .unwrap();
        DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: 4,
            metres_per_unit: 1.,
            source_omissions: Vec::new(),
            layers: vec![layer, sub],
            materials: vec![material],
            groups: Vec::new(),
            definitions: vec![d(40, 61), d(41, 64)],
            objects: vec![DocumentObjectV2 {
                id: uid(61),
                name: "panel".into(),
                owner: DocumentOwnerV2::Definition { id: uid(40) },
                mode: DocumentObjectModeV2::DefinitionMember,
                layer: uid(11),
                material: None,
                material_source: DocumentMaterialSourceV2::Parent,
                geometry: DocumentGeometryV2::DefinitionEntity {
                    entity: KernelEntityV2::Body { body }.into(),
                },
            }],
            instances: vec![
                inst(62, DocumentOwnerV2::Model, 41, DocumentObjectModeV2::Normal),
                inst(63, DocumentOwnerV2::Model, 41, DocumentObjectModeV2::Normal),
                inst(
                    64,
                    DocumentOwnerV2::Definition { id: uid(41) },
                    40,
                    DocumentObjectModeV2::DefinitionMember,
                ),
            ],
        }
    }

    #[test]
    fn atomic_property_batch_changes_only_authored_fields() {
        let mut graph = fixture();
        let before = graph.clone();
        let edits = vec![
            DocumentPropertyEditV2::ChangeLayer {
                target: uid(61),
                layer: uid(10),
            },
            DocumentPropertyEditV2::SetMaterial {
                target: uid(62),
                binding: DocumentMaterialBindingV2::Object { material: uid(20) },
            },
            DocumentPropertyEditV2::SetVisibility {
                target: uid(62),
                visible: false,
            },
            DocumentPropertyEditV2::SetLocked {
                target: uid(63),
                locked: true,
            },
        ];
        let wire = serde_json::to_string(&edits).unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<DocumentPropertyEditV2>>(&wire).unwrap(),
            edits
        );
        apply_property_edits(&mut graph, &edits).unwrap();
        validate_document_property_transition(&before, &graph).unwrap();
        assert_eq!(graph.objects[0].geometry, before.objects[0].geometry);
        assert_eq!(
            graph.instances[0].metre_transform,
            before.instances[0].metre_transform
        );
        assert_eq!(graph.objects[0].layer, uid(10));
        assert_eq!(graph.instances[0].material, Some(uid(20)));
        assert_eq!(graph.instances[0].mode, DocumentObjectModeV2::Hidden);
        assert_eq!(graph.instances[1].mode, DocumentObjectModeV2::Locked);
        let frozen = graph.clone();
        let bad = vec![
            DocumentPropertyEditV2::ChangeLayer {
                target: uid(61),
                layer: uid(11),
            },
            DocumentPropertyEditV2::SetLocked {
                target: uid(62),
                locked: true,
            },
        ];
        assert!(apply_property_edits(&mut graph, &bad).is_err());
        assert_eq!(graph, frozen);
        assert!(apply_property_edits(
            &mut graph,
            &[DocumentPropertyEditV2::SetVisibility {
                target: uid(61),
                visible: false
            }]
        )
        .is_err());
        assert!(apply_property_edits(
            &mut graph,
            &[DocumentPropertyEditV2::SetMaterial {
                target: uid(63),
                binding: DocumentMaterialBindingV2::Object { material: uid(999) }
            }]
        )
        .is_err());
        assert!(apply_property_edits(
            &mut graph,
            &[DocumentPropertyEditV2::ChangeLayer {
                target: uid(61),
                layer: uid(10)
            }]
        )
        .is_err());
        assert_eq!(graph, frozen);
        let mut corrupt = graph.clone();
        corrupt.instances[0].name = "unrelated".into();
        assert!(validate_document_property_transition(&graph, &corrupt).is_err());
    }

    #[test]
    fn effective_properties_are_occurrence_path_qualified() {
        let mut graph = fixture();
        apply_property_edits(
            &mut graph,
            &[
                DocumentPropertyEditV2::SetMaterial {
                    target: uid(62),
                    binding: DocumentMaterialBindingV2::Object { material: uid(20) },
                },
                DocumentPropertyEditV2::SetLocked {
                    target: uid(63),
                    locked: true,
                },
            ],
        )
        .unwrap();
        let mut s = KernelSessionV2::new("properties").unwrap();
        s.import_document_atomic_at(0, graph.clone(), vec![])
            .unwrap();
        let before = s.export_checkpoint_json().unwrap();
        let one = s
            .document_effective_properties(&uid(61), &[uid(62), uid(64)])
            .unwrap();
        let two = s
            .document_effective_properties(&uid(61), &[uid(63), uid(64)])
            .unwrap();
        assert_eq!(one.material, Some(uid(20)));
        assert_eq!(one.material_owner, Some(uid(62)));
        assert_eq!(one.material_kind, DocumentEffectiveMaterialKindV2::Object);
        assert_eq!(two.material, None);
        assert_eq!(
            two.material_kind,
            DocumentEffectiveMaterialKindV2::UnresolvedParent
        );
        assert!(!one.visible && one.locked && !two.visible && two.locked);
        assert!(s
            .document_effective_properties(&uid(61), &[uid(64)])
            .is_err());
        assert!(s.document_effective_properties(&uid(61), &[]).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let cold = KernelSessionV2::import_checkpoint_json("cold", &before).unwrap();
        assert_eq!(
            cold.document_effective_properties(&uid(61), &[uid(62), uid(64)])
                .unwrap(),
            one
        );
        apply_property_edits(
            &mut graph,
            &[DocumentPropertyEditV2::SetMaterial {
                target: uid(61),
                binding: DocumentMaterialBindingV2::ByLayer,
            }],
        )
        .unwrap();
        let mut s = KernelSessionV2::new("by-layer").unwrap();
        s.import_document_atomic_at(0, graph, vec![]).unwrap();
        let leaf = s
            .document_effective_properties(&uid(61), &[uid(62), uid(64)])
            .unwrap();
        assert_eq!(leaf.material, None); // no inferred parent-layer material
        assert_eq!(leaf.material_owner, Some(uid(11)));
        assert_eq!(leaf.material_kind, DocumentEffectiveMaterialKindV2::Layer);
    }
}
