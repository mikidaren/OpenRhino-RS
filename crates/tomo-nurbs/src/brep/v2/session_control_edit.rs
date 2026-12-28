//! Prepare all selected native control-net changes as one history record.
//! The helpers operate on cloned geometry; a failed member publishes nothing.
use super::*;
use crate::brep::v2::{
    control_edit_types::{ControlEditActionV2, ControlEditV2, ControlPointEditV2},
    native_cage_edit::{cage_curve, cage_surface},
    native_curve_controls::edit_curve,
    native_surface_controls::{edit_surface, set_surface_control_coordinates},
};
use super::session_batch_curve::{transform_batch_point, SetPtProjection};
use super::session_batch_types::BatchTransformV2;
use tomo_geom::Plane;

fn invalid_control(reason: impl Into<String>) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter { field: "control edit", reason: reason.into() }.into()
}

impl KernelSessionV2 {
    pub(super) fn prepare_control_edit(&self, edits: Vec<ControlEditV2>) -> Result<Option<EntityEdit>> {
        if edits.is_empty() {
            return Err(invalid_control("Select the control points to edit."));
        }
        let targets = edits.iter().map(|edit| edit.target.entity.clone()).collect::<Vec<_>>();
        self.check_exact_edit_access(&targets)?;
        let mut staged = BTreeMap::<EntityIdV2, KernelEntityV2>::new();
        for edit in edits {
            let id = edit.target.entity;
            let original = self.entities.get(&id)
                .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
            let current = staged.get(&id).unwrap_or(original.as_ref());
            let next = match (current, edit.target.face.as_ref(), &edit.action) {
                (KernelEntityV2::Point { point, .. }, None, ControlEditActionV2::SetCoordinates {
                    indices, axes, world_point, frame,
                }) if indices.is_empty() => {
                    let op = BatchTransformV2::SetPtInFrame {
                        axes: *axes, world_point: *world_point, frame: frame.unwrap_or_else(Plane::xy),
                    };
                    KernelEntityV2::Point { id: id.clone(), point: transform_batch_point(*point, &op)? }
                }
                (KernelEntityV2::Curve { curve: curve @ Curve3D::NurbsCurve { curve: authored }, .. },
                    None, ControlEditActionV2::SetCoordinates { indices, axes, world_point, frame },
                ) if !indices.is_empty() => {
                    let plane = frame.unwrap_or_else(Plane::xy);
                    let project = SetPtProjection::new(*axes, *world_point, plane)?;
                    let points = indices.iter().map(|&index| {
                        let old = authored.control_points.get(index)
                            .ok_or_else(|| invalid_control("Select a current authored curve pole."))?;
                        Ok(ControlPointEditV2 { index, point: project.point(old.pos) })
                    }).collect::<Result<Vec<_>>>()?;
                    // The native pole edit shares canonical seam aliases and
                    // keeps the stored degree, knots, and weights.
                    let action = ControlEditActionV2::Move { points, edit_points: false };
                    KernelEntityV2::Curve { id: id.clone(), curve: edit_curve(curve, &action)? }
                }
                (entity, _, ControlEditActionV2::SetCoordinates { .. })
                    if !matches!(entity, KernelEntityV2::Body { .. }) =>
                {
                    return Err(invalid_control("SetPt needs a standalone point or selected authored NURBS poles."));
                }
                (KernelEntityV2::Curve { curve, .. }, None, ControlEditActionV2::Cage {
                    bounds_min, bounds_max, counts, offsets,
                }) => KernelEntityV2::Curve {
                    id: id.clone(),
                    curve: cage_curve(curve, *bounds_min, *bounds_max, *counts, offsets)?,
                },
                (KernelEntityV2::Curve { curve, .. }, None, action) => KernelEntityV2::Curve {
                    id: id.clone(), curve: edit_curve(curve, action)?,
                },
                (KernelEntityV2::Body { body }, face, action) => {
                    // Single-face sheets can be directly preselected. Multi-face
                    // bodies require the actual selected native face identity.
                    let face = face.or_else(|| (body.faces.len()==1).then(|| &body.faces[0].id))
                        .ok_or_else(|| invalid_control("Select the editable native surface face."))?;
                    let edited = match action {
                        ControlEditActionV2::SetCoordinates { indices, axes, world_point, frame } => {
                            let project = SetPtProjection::new(*axes, *world_point, frame.unwrap_or_else(Plane::xy))?;
                            set_surface_control_coordinates(body, face, indices, |p| project.point(p))?
                        }
                        ControlEditActionV2::Cage { bounds_min, bounds_max, counts, offsets } =>
                            cage_surface(body, face, *bounds_min, *bounds_max, *counts, offsets)?,
                        _ => edit_surface(body, face, action)?,
                    };
                    crate::brep::v2::validate::validate(&edited, GEOMETRY_TOLERANCE)?;
                    KernelEntityV2::Body { body: edited }
                }
                _ => return Err(invalid_control("Select a native NURBS curve or surface control net.")),
            };
            staged.insert(id, next);
        }
        let records = staged.into_iter().filter_map(|(id, entity)| {
            let old = self.entities.get(&id)?;
            (&entity != old.as_ref()).then(|| RecordDelta {
                id, before: Some(old.clone()), after: Some(Arc::new(entity)),
            })
        }).collect();
        self.finish_batch(records, None)
    }
}
