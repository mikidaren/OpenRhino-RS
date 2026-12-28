//! An explicit native wall-thickness control for direct shared definition members.
//! The saved binding is immutable; thickness is always read from live geometry.
use super::*;
use crate::brep::v2::edit::{inspect_wall_thickness, resize_wall, WallThicknessAxisV1};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionWallThicknessBindingV1 {
    pub definition: DocumentIdV2,
    pub object: DocumentIdV2,
    pub body: BodyId,
    pub negative_face: crate::brep::v2::FaceId,
    pub positive_face: crate::brep::v2::FaceId,
    pub axis: WallThicknessAxisV1,
    pub center_local_mm: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionWallThicknessStateV1 {
    pub binding: DefinitionWallThicknessBindingV1,
    pub thickness_mm: i64,
    pub affected_instances: Vec<DocumentIdV2>,
}

fn inspect_graph(
    g: &DocumentGraphV2,
    definition: &DocumentIdV2,
    object: &DocumentIdV2,
    axis: WallThicknessAxisV1,
) -> Result<DefinitionWallThicknessStateV1> {
    let d = g
        .definitions
        .iter()
        .find(|d| &d.id == definition)
        .ok_or_else(|| refuse("wall control definition missing"))?;
    if !d.members.contains(object) {
        return Err(refuse("wall control is not a member of this definition"));
    }
    let o = g
        .objects
        .iter()
        .find(|o| &o.id == object)
        .ok_or_else(|| refuse("wall control member missing"))?;
    if o.owner
        != (DocumentOwnerV2::Definition {
            id: definition.clone(),
        })
        || o.mode != DocumentObjectModeV2::DefinitionMember
    {
        return Err(refuse("wall control requires direct definition member"));
    }
    check_layer(g, &o.layer)?;
    let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
        return Err(refuse("wall control requires embedded geometry"));
    };
    let body = entity
        .body()
        .ok_or_else(|| refuse("wall control requires a native wall body"))?;
    let q = inspect_wall_thickness(body, axis, GEOMETRY_TOLERANCE)?;
    let mut affected_instances = Vec::new();
    for i in g.instances.iter().filter(|i| &i.definition == definition) {
        if i.owner != DocumentOwnerV2::Model || i.mode != DocumentObjectModeV2::Normal {
            return Err(refuse(
                "wall control currently requires direct normal model instances",
            ));
        }
        check_layer(g, &i.layer)?;
        affected_instances.push(i.id.clone());
    }
    if affected_instances.is_empty() {
        return Err(refuse("wall control has no direct occurrences"));
    }
    Ok(DefinitionWallThicknessStateV1 {
        binding: DefinitionWallThicknessBindingV1 {
            definition: definition.clone(),
            object: object.clone(),
            body: q.body,
            negative_face: q.negative_face,
            positive_face: q.positive_face,
            axis: q.axis,
            center_local_mm: q.center_local_mm,
        },
        thickness_mm: q.from_mm,
        affected_instances,
    })
}

impl KernelSessionV2 {
    /// The explicit chosen axis is never inferred from a box's proportions.
    pub fn inspect_definition_wall_thickness(
        &self,
        definition: &DocumentIdV2,
        object: &DocumentIdV2,
        axis: WallThicknessAxisV1,
    ) -> Result<DefinitionWallThicknessStateV1> {
        let g = self
            .document_graph()
            .ok_or_else(|| refuse("wall control needs authored graph"))?;
        inspect_graph(g, definition, object, axis)
    }

    /// Prepare the same validated native edit without publishing it or holding
    /// a preview lease. The panel uses this numerical candidate, not a mesh.
    pub fn preview_definition_wall_thickness(
        &self,
        binding: &DefinitionWallThicknessBindingV1,
        expected_instances: Vec<DocumentIdV2>,
        new_thickness_mm: i64,
    ) -> Result<DefinitionWallThicknessStateV1> {
        let edit = self
            .prepare(crate::brep::v2::command::KernelCommandV2::DocumentEdit {
                edit: DocumentEditV2::Block(BlockEditV2::SetWallThickness {
                    binding: binding.clone(),
                    expected_instances,
                    new_thickness_mm,
                }),
            })?
            .ok_or_else(|| refuse("wall parameter unchanged"))?;
        self.check_document_geometry_edit(&edit)?;
        let candidate = edit
            .document
            .as_deref()
            .ok_or_else(|| refuse("wall candidate graph unavailable"))?;
        let state = inspect_graph(
            candidate.graph(),
            &binding.definition,
            &binding.object,
            binding.axis,
        )?;
        if &state.binding != binding || state.thickness_mm != new_thickness_mm {
            return Err(refuse("wall candidate did not preserve the binding"));
        }
        Ok(state)
    }

    /// Re-read a saved binding; manual geometry changes cannot silently replace
    /// the fixed supports, centerline or original entity.
    pub fn read_definition_wall_thickness(
        &self,
        binding: &DefinitionWallThicknessBindingV1,
    ) -> Result<DefinitionWallThicknessStateV1> {
        let live = self.inspect_definition_wall_thickness(
            &binding.definition,
            &binding.object,
            binding.axis,
        )?;
        if &live.binding != binding {
            return Err(refuse(
                "wall control no longer matches native geometry; rebind explicitly",
            ));
        }
        Ok(live)
    }
}

pub(super) fn stage(
    session: &KernelSessionV2,
    candidate: &mut DocumentGraphV2,
    binding: DefinitionWallThicknessBindingV1,
    expected_instances: Vec<DocumentIdV2>,
    new_thickness_mm: i64,
) -> Result<()> {
    let state = session.read_definition_wall_thickness(&binding)?;
    let d = candidate
        .definitions
        .iter()
        .find(|d| d.id == binding.definition)
        .ok_or_else(|| refuse("wall definition missing"))?;
    let members = d
        .members
        .iter()
        .map(|id| {
            let row = candidate
                .objects
                .iter()
                .find(|o| &o.id == id)
                .ok_or_else(|| refuse("wall definition has non-geometry member"))?;
            let DocumentGeometryV2::DefinitionEntity { entity } = &row.geometry else {
                return Err(refuse("wall definition member is not embedded geometry"));
            };
            let replacement = if *id == binding.object {
                let body = entity.body().ok_or_else(|| refuse("wall body missing"))?;
                let q = crate::brep::v2::edit::WallThicknessEditV1 {
                    body: binding.body.clone(),
                    negative_face: binding.negative_face.clone(),
                    positive_face: binding.positive_face.clone(),
                    axis: binding.axis,
                    center_local_mm: binding.center_local_mm,
                    from_mm: state.thickness_mm,
                    to_mm: new_thickness_mm,
                };
                KernelEntityV2::Body {
                    body: resize_wall(body, &q, GEOMETRY_TOLERANCE)?.body,
                }
            } else {
                entity.as_ref().clone()
            };
            Ok(BlockGeometryReplacementV2 {
                object: id.clone(),
                expected_entity: entity.id(),
                replacement,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    edit_geometries::stage(
        session,
        candidate,
        &binding.definition,
        expected_instances,
        members,
    )
}
