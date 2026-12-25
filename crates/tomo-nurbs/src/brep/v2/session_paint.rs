//! One material creation/reuse and all affected bindings share a history entry.
use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaintV2 {
    pub initialize: Option<DocumentLayerV2>,
    #[serde(default)]
    pub attach: Vec<DocumentObjectV2>,
    pub material: Option<DocumentMaterialV2>,
    pub targets: Vec<PaintTargetV2>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaintTargetV2 {
    Object { id: DocumentIdV2 },
    Layer { id: DocumentIdV2 },
    Face { id: DocumentIdV2, face: String },
    ClearFaces { id: DocumentIdV2 },
}

impl PaintV2 {
    pub(super) fn apply(self, session: &KernelSessionV2, g: &mut DocumentGraphV2) -> Result<()> {
        if self.targets.is_empty() {
            return Err(invalid("select a paint target").into());
        }
        // First paint may be the first authored attribute on a plain body.
        // Stage the metadata on the same graph so Undo restores the bare body.
        for row in self.attach {
            if !matches!(row.owner, DocumentOwnerV2::Model)
                || !matches!(&row.geometry, DocumentGeometryV2::SessionEntity {id} if session.entity(id).is_some())
            {
                return Err(invalid("paint requires live model geometry").into());
            }
            g.objects.push(row);
        }
        let material = if let Some(mut m) = self.material {
            m.face_bindings.clear();
            if let Some(existing) = g.materials.iter().find(|other| {
                let mut candidate = (*other).clone();
                candidate.id = m.id.clone();
                candidate.face_bindings.clear();
                candidate == m
            }) {
                Some(existing.id.clone())
            } else {
                let id = m.id.clone();
                g.materials.push(m);
                Some(id)
            }
        } else {
            None
        };
        let mut faces = BTreeSet::new();
        let mut clear = BTreeSet::new();
        for target in self.targets {
            use PaintTargetV2::*;
            let id = match &target {
                Layer { id } => {
                    let layer = g
                        .layers
                        .iter_mut()
                        .find(|l| &l.id == id)
                        .ok_or_else(|| invalid("missing material layer"))?;
                    layer.material = material.clone();
                    continue;
                }
                Object { id } | Face { id, .. } | ClearFaces { id } => id,
            };
            let obj = g
                .objects
                .iter()
                .find(|o| &o.id == id)
                .ok_or_else(|| invalid("missing paint target"))?;
            let DocumentGeometryV2::SessionEntity { id: entity } = &obj.geometry else {
                return Err(invalid("select a model object").into());
            };
            if obj.mode == DocumentObjectModeV2::Locked
                || layers::effective_layer_state(g, &obj.layer)?.locked
            {
                return Err(invalid("unlock the object before painting").into());
            }
            match target {
                Face { id, face } => {
                    if !session.body(entity)?.faces.iter().any(|f| f.id.0 == face) {
                        return Err(invalid("face no longer exists").into());
                    }
                    faces.insert((id, face));
                }
                ClearFaces { id } => {
                    clear.insert(id);
                }
                Object { id } => {
                    let binding = match &material {
                        Some(m) => DocumentMaterialBindingV2::Object {
                            material: m.clone(),
                        },
                        None => DocumentMaterialBindingV2::ByLayer,
                    };
                    properties::apply_property_edits(
                        g,
                        &[DocumentPropertyEditV2::SetMaterial {
                            target: id,
                            binding,
                        }],
                    )?;
                }
                Layer { .. } => unreachable!(),
            }
        }
        for m in &mut g.materials {
            m.face_bindings
                .retain(|key| !clear.contains(&key.0) && !faces.contains(key));
            if Some(&m.id) == material.as_ref() {
                m.face_bindings.extend(faces.iter().cloned());
                m.face_bindings.sort();
            }
        }
        Ok(())
    }
}
