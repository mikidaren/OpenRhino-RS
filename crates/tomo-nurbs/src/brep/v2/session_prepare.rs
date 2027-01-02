//! Checked transactional command preparation.
use super::*;

#[path = "session_section_curves.rs"]
mod section_curves;
#[path = "session_extra_curve_ops.rs"]
mod extra_curve_ops;
#[path = "session_extra_surface_ops.rs"]
mod extra_surface_ops;
#[path = "session_control_edit.rs"]
mod control_edit;
#[path = "session_extra_subd_ops.rs"]
mod extra_subd_ops;

#[cfg(test)]
#[path = "session_subobject_copy_tests.rs"]
mod subobject_copy_tests;

impl KernelSessionV2 {
    fn prepare_subobject_copy(
        &self,
        source: super::super::command::SubobjectTargetV2,
        output_id: EntityIdV2,
        world_displacement: Vec3,
        layer: Option<session_document::DocumentIdV2>,
        object_id: Option<session_document::DocumentIdV2>,
        op: Option<session_batch_types::BatchTransformV2>,
    ) -> Result<Option<EntityEdit>> {
        valid_id(&output_id.0, "extracted sub-object")?;
        if op.is_some() && self.allocated.contains(&output_id) {
            return Err(KernelSessionErrorV2::DuplicateEntity(output_id));
        }
        if self.entities.contains_key(&output_id) {
            return Err(BrepV2Error::DuplicateId(TopologyId::Body(BodyId(output_id.0))).into());
        }
        let src_id = super::super::edit_subobject::target_body(&source).clone();
        self.check_editable_roots([&src_id])?;
        // A transformed copy of a bound root inherits its authoritative layer,
        // rather than trusting a caller-supplied metadata override.
        let layer = if op.is_some() {
            let source_layer = self.document_graph()
                .and_then(|g| g.objects.iter().find_map(|row| match &row.geometry {
                    session_document::DocumentGeometryV2::SessionEntity { id } if id == &src_id =>
                        Some(row.layer.clone()),
                    _ => None,
                }));
            if source_layer.is_some() && object_id.is_none() {
                return Err(BrepV2Error::InvalidParameter {
                    field: "subobject copy",
                    reason: "linked copy requires a fresh authored object UUID".into(),
                }.into());
            }
            source_layer.or(layer)
        } else {
            layer
        };
        let src_body = self.body(&src_id)?;
        let entity = match source {
            super::super::command::SubobjectTargetV2::Vertex { vertex, .. } => {
                let point = super::super::edit_subobject::extract_vertex(src_body,&vertex,world_displacement)?;
                KernelEntityV2::Point { id: output_id.clone(), point }
            }
            super::super::command::SubobjectTargetV2::Face { face, .. } => {
                let sheet = super::super::edit_subobject::extract_face(
                    src_body,
                    &face,
                    BodyId(output_id.0.clone()),
                    world_displacement,
                    GEOMETRY_TOLERANCE,
                )?;
                KernelEntityV2::Body { body: sheet }
            }
            super::super::command::SubobjectTargetV2::Edge { edge, .. } => {
                let curve = super::super::edit_subobject::extract_edge(
                    src_body,
                    &edge,
                    world_displacement,
                )?;
                KernelEntityV2::Curve {
                    id: output_id.clone(),
                    curve,
                }
            }
        };
        let entity = if let Some(op) = op {
            session_batch::transform_extracted_entity(&entity, op)?
        } else {
            entity
        };
        if let (Some(graph), Some(layer_id), Some(obj_id)) = (self.document_graph(), layer, object_id) {
            let mut next = graph.clone();
            next.objects.push(session_document::DocumentObjectV2 {
                id: obj_id,
                name: String::new(),
                owner: session_document::DocumentOwnerV2::Model,
                mode: session_document::DocumentObjectModeV2::Normal,
                layer: layer_id,
                material: None,
                material_source: session_document::DocumentMaterialSourceV2::Layer,
                geometry: session_document::DocumentGeometryV2::SessionEntity {
                    id: output_id.clone(),
                },
            });
            return self.finish_batch(
                vec![RecordDelta {
                    id: output_id,
                    before: None,
                    after: Some(std::sync::Arc::new(entity)),
                }],
                Some(next),
            );
        }
        self.insert(entity)
    }
    fn prepare_unbound_profile(&self, geometry: session_document::AuthoredPrimitiveV2) -> Result<Option<EntityEdit>> {
        // An existing authored document must supply the destination layer and
        // fresh object identity rather than leave a new root unattached.
        if self.document.is_some() {
            return Err(BrepV2Error::InvalidParameter { field:"layer", reason:"Choose a writable layer for the new surface or extrusion.".into() }.into());
        }
        geometry.prepare(self)
    }
    pub(super) fn prepare_centered_curve_body(
        &self, id: BodyId, source: EntityIdV2, direction: Vec3, distance: f64,
    ) -> Result<Option<EntityEdit>> {
        let entity = self.entity(&source).ok_or_else(|| KernelSessionErrorV2::MissingEntity(source))?;
        let profile = match entity {
            KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }
                if curve.closed && curve.degree == 2 => curve.clone(),
            KernelEntityV2::Curve { curve: Curve3D::Ellipse { frame, radius_x, radius_y }, .. } =>
                crate::nurbs_ellipse(*frame, *radius_x, *radius_y).map_err(BrepV2Error::from)?,
            _ => return Err(BrepV2Error::InvalidParameter {
                field: "profile",
                reason: "paired curved extrusion requires an exact closed quadratic profile".into(),
            }.into()),
        };
        self.body_insert(super::super::edit::create_centered_curve_prism(
            id, profile, direction, distance, GEOMETRY_TOLERANCE,
        )?)
    }

    pub(super) fn prepare(&self, command: KernelCommandV2) -> Result<Option<EntityEdit>> {
        use KernelCommandV2::*;
        if let PushPull {target,signed_distance} | PushPullWithMode {target,signed_distance,mode:super::super::command::KernelPushPullModeV2::Extrude} = &command {
            if let Some(edit) = self.prepare_sheet_pull(target,*signed_distance)? {
                return Ok(Some(edit));
            }
        }
        match command {
            ReplaceExact { edit } => self.prepare_mixed_candidate(mixed_witness::MixedOperation::Replacement { edit }),
            EdgeSrf { id, boundaries } => self.prepare_edge_srf(id, boundaries),
            EraseInsert { target } => self.prepare_erase_insert(target),
            RemoveFaces { targets } => self.prepare_remove_faces(targets),
            HealEdge { target } => self.prepare_heal_edge(target),
            MergeAllCoplanarFaces { targets } => self.prepare_merge_all_coplanar_faces(targets),
            SectionBodies { sources, world_plane, output_prefix, layer } =>
                self.prepare_section_bodies(sources, world_plane.into(), output_prefix, layer),
            DivideCurve { sources, output_prefix, division, mark_ends } =>
                self.prepare_architect_divide(sources, output_prefix, division, mark_ends),
            ExtraCurveOp { op, output_prefix, layer, object_ids } =>
                self.prepare_extra_curve_op(op, output_prefix, layer, object_ids),
            ExtraSurfaceOp { op, output_prefix, layer, object_ids } =>
                self.prepare_extra_surface_op(op, output_prefix, layer, object_ids),
            ExtraSubdOp { op, output_prefix, layer, object_ids } => {
                use crate::brep::v2::extra_subd_ops::ExtraSubdOpV2;
                if matches!(&op,ExtraSubdOpV2::ToNurbs{delete_input:true,..}|ExtraSubdOpV2::Offset{delete_input:true,..}) {
                    // Real source→new native geometry replacement; retain the
                    // typed command for graph-aware preview and cold replay.
                    self.prepare_mixed_candidate(mixed_witness::MixedOperation::SubdReplacement{
                        op,output_prefix,layer,object_ids
                    })
                } else {
                    self.prepare_extra_subd_op(op,output_prefix,layer,object_ids)
                }
            },
            ControlEdit { edits } => self.prepare_control_edit(edits),
            Point { id, point } => {
                checked_point(point)?;
                self.insert(KernelEntityV2::Point { id, point })
            }
            PointBatch { points } => self.prepare_entity_batch(points.into_iter().map(|row|
                KernelEntityV2::Point { id: row.id, point: row.point })).map(Some),
            ExtrudeCenteredCurve { id, source, direction, distance } =>
                self.prepare_unbound_profile(session_document::AuthoredPrimitiveV2::ExtrudeCenteredCurve {
                    id, source, direction, distance,
                }),
            ExtrudeProfileOptions{id,profile,direction,distance,both_sides}=>{
                let body=super::super::extrude_options::extrude_direction(id,&profile,direction,distance,both_sides,GEOMETRY_TOLERANCE)?;
                self.insert(KernelEntityV2::Body{body})
            }
            ExtrudeProfileToPlane{id,profile,direction,target_points}=>{
                let body=super::super::sweep_extrude::create_extrude_profile_to_plane(id,&profile,direction,target_points,GEOMETRY_TOLERANCE)?;
                self.insert(KernelEntityV2::Body{body})
            }
            ExtrudeProfileToBoundary{id,profile,direction,target}=>{
                let body=super::super::extrude_options::extrude_to_boundary(id,&profile,direction,self.body(&EntityIdV2::from(&target.body))?,&target.face,GEOMETRY_TOLERANCE)?;
                self.insert(KernelEntityV2::Body{body})
            }
            Orient2Pt{body,source,target,normal}=>self.transform_body(body,|b|transform::orient_exact::orient_2pt_cardinal(b,source,target,normal,GEOMETRY_TOLERANCE)),
            Orient3Pt{body,source,target}=>self.transform_body(body,|b|transform::orient_exact::orient_3pt_cardinal(b,source,target,GEOMETRY_TOLERANCE)),
            Scale1dReference{body,local_pivot,axis,reference_length,target_length}=>self.transform_body(body,|b|transform::orient_exact::scale_1d_reference(b,local_pivot,axis.into(),reference_length,target_length,GEOMETRY_TOLERANCE)),
            Scale2dReference{body,local_pivot,axes,reference_length,target_length}=>self.transform_body(body,|b|transform::orient_exact::scale_2d_reference(b,local_pivot,axes.map(Into::into),reference_length,target_length,GEOMETRY_TOLERANCE)),
            Mirror3Pt{body,local_plane}=>self.transform_body(body,|b|transform::orient_exact::mirror_3pt_cardinal(b,local_plane,GEOMETRY_TOLERANCE)),
            CurveEdit { edits } => self.prepare_mixed_candidate(mixed_witness::MixedOperation::CurveEdits { edits }),
            RoundedCornerBandLoft { id,placement,center,outer_radius,inner_radius,height,top_scale,quadrant } =>
                self.body_insert(super::super::rounded_corner_band::create_rounded_corner_band_loft(
                    id,placement,center,outer_radius,inner_radius,height,top_scale,quadrant,GEOMETRY_TOLERANCE)?),
            RoundedRectangleLoft { id,placement,half_width,half_depth,radius,height,top_scale } =>
                self.body_insert(super::super::rounded_rectangle_loft::create_rounded_rectangle_loft(
                    id,placement,half_width,half_depth,radius,height,top_scale,GEOMETRY_TOLERANCE)?),
            cmd @ (Revolve { .. } | Sweep1 { .. } | Sweep2 { .. } | SectionSweep { .. }) => {
                self.prepare_shape_command(cmd)
            }
            CutPlanarWallOpening { body, entry_face, exit_face, profile, new_outer_rim } => {
                valid_id(&entry_face.0, "entry face")?;
                valid_id(&exit_face.0, "exit face")?;
                valid_id(&new_outer_rim.0, "opening rim")?;
                self.edit_body(body, |b| {
                    super::super::fillet::planar_wall_opening::cut_planar_wall_opening(
                        b, &entry_face, &exit_face, &profile, new_outer_rim, GEOMETRY_TOLERANCE,
                    )
                })
            }
            MovePlanarWallOpening { body, entry_face, exit_face, outer_rim, displacement } => {
                valid_id(&entry_face.0, "entry face")?;
                valid_id(&exit_face.0, "exit face")?;
                valid_id(&outer_rim.0, "opening rim")?;
                self.edit_body(body, |b| {
                    super::super::fillet::planar_wall_opening::move_planar_wall_opening(
                        b, &entry_face, &exit_face, &outer_rim, displacement, GEOMETRY_TOLERANCE,
                    )
                })
            }
            CutPlanarWallOpeningMm { body, entry_face, exit_face, profile_mm, new_outer_rim } => {
                valid_id(&entry_face.0, "entry face")?;
                valid_id(&exit_face.0, "exit face")?;
                valid_id(&new_outer_rim.0, "opening rim")?;
                self.edit_body(body, |b| {
                    super::super::fillet::planar_wall_opening::cut_planar_wall_opening_mm(
                        b, &entry_face, &exit_face, &profile_mm, new_outer_rim, GEOMETRY_TOLERANCE,
                    )
                })
            }
            CutPlanarWallOpeningsMm { body, entry_face, exit_face, openings } => {
                valid_id(&entry_face.0, "entry face")?;
                valid_id(&exit_face.0, "exit face")?;
                for opening in &openings {
                    valid_id(&opening.new_outer_rim.0, "opening rim")?;
                }
                self.edit_protected_body(body, |b| {
                    super::super::fillet::planar_wall_opening::cut_planar_wall_openings_mm(
                        b, &entry_face, &exit_face, &openings, GEOMETRY_TOLERANCE,
                    )
                })
            }
            MovePlanarWallOpeningMm { body, entry_face, exit_face, outer_rim, displacement_mm } => {
                valid_id(&entry_face.0, "entry face")?;
                valid_id(&exit_face.0, "exit face")?;
                valid_id(&outer_rim.0, "opening rim")?;
                self.edit_body(body, |b| {
                    super::super::fillet::planar_wall_opening::move_planar_wall_opening_mm(
                        b, &entry_face, &exit_face, &outer_rim, displacement_mm, GEOMETRY_TOLERANCE,
                    )
                })
            }
            SplitHeightfieldByPlane { roof, cutter, outputs } => {
                self.prepare_closed_heightfield_cut(roof, cutter, outputs)
            }
            SplitMixedSurfaces { patch, plane, outputs } => {
                self.prepare_mixed_cut(patch, plane, outputs)
            }
            cmd @ (Boolean { .. } | BooleanMany { .. } | BooleanSets { .. } | SplitSolid { .. } | CutOpening { .. }) => {
                self.prepare_boolean_command(cmd)
            }
            PlanarSrf {id,profile} => self.prepare_unbound_profile(session_document::AuthoredPrimitiveV2::PlanarSrf {id,profile}),
            ExtrudeProfile {id,profile,displacement} => self.prepare_unbound_profile(session_document::AuthoredPrimitiveV2::ExtrudeProfile {id,profile,displacement}),
            LoftSections {id,sections} => self.prepare_unbound_profile(session_document::AuthoredPrimitiveV2::LoftSections {id,sections}),
            ImportBrepBatch { archives } => self.prepare_body_batch(super::super::command::decode_brep_batch(archives, MAX_IMPORT_BATCH_BODIES)?).map(Some),
            RemoveBatch { targets } => self.prepare_remove_batch(targets),
            TransformBatch { targets, transform } => self.prepare_transform_batch(targets, transform),
            CopyBatch { copies, transform } => self.prepare_copy_batch(copies, transform),
            ArrayBatch { targets, pattern, outputs } => self.prepare_array_batch(targets, pattern, outputs),
            ExtrudeSourcesBatch { sources, world_displacement, layer } => self.prepare_extrude_sources(sources, world_displacement, layer),
            ExtractSubobject { source, output_id, world_displacement, layer, object_id } =>
                self.prepare_subobject_copy(source, output_id, world_displacement, layer, object_id, None),
            CopyTransformSubobject { source, output_id, transform, layer, object_id } =>
                self.prepare_subobject_copy(source, output_id, Vec3::zero(), layer, object_id, Some(transform)),
            MovePencilJoint { target, world_displacement } => self.prepare_pencil_move(target, world_displacement),
            TransformSubobject { target, transform } => {
                let body_id = super::super::edit_subobject::target_body(&target).clone();
                self.check_editable_roots([&body_id])?;
                let b = self.body(&body_id)?;
                let mut edited = match &target {
                    super::super::command::SubobjectTargetV2::Vertex { vertex, .. } => {
                        super::super::edit_subobject::transform_vertex(b, vertex, &transform, GEOMETRY_TOLERANCE)
                    }
                    super::super::command::SubobjectTargetV2::Face { face, .. } => {
                        super::super::edit_subobject::transform_face(b, face, &transform, GEOMETRY_TOLERANCE)
                    }
                    super::super::command::SubobjectTargetV2::Edge { edge, .. } => {
                        super::super::edit_subobject::transform_edge(b, edge, &transform, GEOMETRY_TOLERANCE)
                    }
                }?;
                if !edited.evolution.split.is_empty() || !edited.evolution.created.is_empty() {
                    self.freshen_generated_topology(std::slice::from_mut(&mut edited.body), &mut edited.evolution);
                }
                self.update_body(&body_id, edited.body, edited.evolution)
            }
            TransformSubobjects { targets, transform } => {
                if targets.is_empty() || targets.len() > super::session_batch_types::MAX_BATCH_TARGETS {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "transform_subobjects",
                        reason: "select between 1 and 256 sub-object targets".into(),
                    }
                    .into());
                }
                let mut grouped: BTreeMap<EntityIdV2, Vec<super::super::command::SubobjectTargetV2>> =
                    BTreeMap::new();
                for target in targets {
                    let body_id = super::super::edit_subobject::target_body(&target).clone();
                    grouped.entry(body_id).or_default().push(target);
                }
                self.check_editable_roots(grouped.keys())?;
                if grouped.len() == 1 {
                    let (body_id, group) = grouped.into_iter().next().unwrap();
                    let b = self.body(&body_id)?;
                    let mut edited = if group.len() == 1 {
                        match &group[0] {
                            super::super::command::SubobjectTargetV2::Vertex { vertex, .. } => {
                                super::super::edit_subobject::transform_vertex(b, vertex, &transform, GEOMETRY_TOLERANCE)
                            }
                            super::super::command::SubobjectTargetV2::Face { face, .. } => {
                                super::super::edit_subobject::transform_face(b, face, &transform, GEOMETRY_TOLERANCE)
                            }
                            super::super::command::SubobjectTargetV2::Edge { edge, .. } => {
                                super::super::edit_subobject::transform_edge(b, edge, &transform, GEOMETRY_TOLERANCE)
                            }
                        }?
                    } else {
                        super::super::edit_subobject::transform_subobjects(b, &group, &transform, GEOMETRY_TOLERANCE)?
                    };
                    if !edited.evolution.split.is_empty() || !edited.evolution.created.is_empty() {
                        self.freshen_generated_topology(std::slice::from_mut(&mut edited.body), &mut edited.evolution);
                    }
                    return self.update_body(&body_id, edited.body, edited.evolution);
                }
                let mut records = Vec::with_capacity(grouped.len());
                for (body_id, group) in grouped {
                    let original = self.body(&body_id)?;
                    let mut edited = super::super::edit_subobject::transform_subobjects(
                        original,
                        &group,
                        &transform,
                        GEOMETRY_TOLERANCE,
                    )?;
                    if !edited.evolution.split.is_empty() || !edited.evolution.created.is_empty() {
                        self.freshen_generated_topology(std::slice::from_mut(&mut edited.body), &mut edited.evolution);
                    }
                    if &edited.body != original {
                        self.check_new_topology(original, &edited.body)?;
                        records.push(RecordDelta {
                            id: body_id.clone(),
                            before: self.entities.get(&body_id).cloned(),
                            after: Some(std::sync::Arc::new(KernelEntityV2::Body { body: edited.body })),
                        });
                    }
                }
                self.finish_batch(records, None)
            }
            DocumentEdit { edit } => {
                if matches!(&edit, session_document::DocumentEditV2::BindAndBlock { .. }) {
                    self.prepare_mixed_candidate(mixed_witness::MixedOperation::BindAndBlock { edit })
                } else {
                    self.prepare_graph_mutation(edit)
                }
            },
            Import3dmDocument { bytes } => {
                if bytes.len() > super::super::command::MAX_NATIVE_DOCUMENT_BYTES {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "native document bytes",
                        reason: "native document exceeds 64 MiB".into(),
                    }
                    .into());
                }
                let (graph, entities) = crate::io_3dm_v2::prepare_native_3dm_document(&bytes)?;
                self.prepare_document_edit(graph, entities).map(Some)
            }
            ImportExchangeDocument { graph, entities } =>
                self.prepare_exchange_import(graph,entities).map(Some),
            Box {
                id,
                placement,
                width,
                depth,
                height,
            } => self.body_insert(primitives::create_box(
                id,
                checked_placement(placement)?,
                width,
                depth,
                height,
            )?),
            BoxMm { id, origin_mm, size_mm } =>
                self.body_insert(super::super::architectural_mm::box_mm(id, origin_mm, size_mm)?),
            BoxBoundsMm { id, min_mm, max_mm } =>
                self.body_insert(super::super::architectural_mm::box_bounds_mm(id, min_mm, max_mm, GEOMETRY_TOLERANCE)?),
            ExtrudeOrthogonalPrismMm { id, origin_mm, outline_mm, height_mm } =>
                self.body_insert(super::super::architectural_mm::extrude_orthogonal_prism_mm(
                    id, origin_mm, &outline_mm, height_mm, GEOMETRY_TOLERANCE,
                )?),
            Cylinder {
                id,
                placement,
                radius,
                height,
            } => self.body_insert(primitives::create_cylinder(
                id,
                checked_placement(placement)?,
                radius,
                height,
            )?),
            Sphere {
                id,
                placement,
                radius,
            } => self.body_insert(primitives::create_sphere(
                id,
                checked_placement(placement)?,
                radius,
            )?),
            Cone {
                id,
                placement,
                radius,
                height,
            } => self.body_insert(primitives::create_cone(
                id,
                checked_placement(placement)?,
                radius,
                height,
            )?),
            SuperLineSplit {id,start,end,layer,object_id}=>self.prepare_mixed_candidate(mixed_witness::MixedOperation::SurfaceSplit{id,start,end,layer,object_id}),
            SuperLineProject {id,start,end,direction,split,layer,object_id}=>self.prepare_mixed_candidate(mixed_witness::MixedOperation::Directional{id,start,end,direction,split,layer,object_id}),
            SuperLineTrace {id,start,end,project,layer,object_id}=>self.prepare_mixed_candidate(mixed_witness::MixedOperation::Trace{id,start,end,project,layer,object_id}),
            SuperLineRing {id,point,layer,object_id}=>self.prepare_mixed_candidate(mixed_witness::MixedOperation::Ring{id,point,layer,object_id}),
            SuperLine { id, start, end, layer, object_id } => self.prepare_mixed_candidate(mixed_witness::MixedOperation::Pencil { id, start, end, layer, object_id, previous: None }),
            ResizeSuperLine { previous, id, start, end, layer, object_id } => self.prepare_mixed_candidate(mixed_witness::MixedOperation::Pencil { id, start, end, layer, object_id, previous: Some(previous) }),
            Torus {
                id,
                placement,
                major_radius,
                minor_radius,
            } => self.body_insert(primitives::create_torus(
                id,
                checked_placement(placement)?,
                major_radius,
                minor_radius,
            )?),
            Tube {
                id,
                placement,
                outer_radius,
                inner_radius,
                height,
            } => self.body_insert(super::super::extra_primitives::create_tube(
                id,
                checked_placement(placement)?,
                outer_radius,
                inner_radius,
                height,
                GEOMETRY_TOLERANCE,
            )?),
            TruncatedCone {
                id,
                placement,
                bottom_radius,
                top_radius,
                height,
            } => self.body_insert(super::super::extra_primitives::create_truncated_cone(
                id,
                checked_placement(placement)?,
                bottom_radius,
                top_radius,
                height,
            )?),
            Pyramid {
                id,
                placement,
                sides,
                radius,
                height,
                top_radius,
            } => self.body_insert(super::super::extra_primitives::create_pyramid(
                id,
                checked_placement(placement)?,
                sides,
                radius,
                height,
                top_radius,
            )?),
            Ellipsoid {
                id,
                placement,
                radius_x,
                radius_y,
                radius_z,
            } => self.body_insert(super::super::extra_primitives::create_ellipsoid(
                id,
                checked_placement(placement)?,
                radius_x,
                radius_y,
                radius_z,
            )?),
            Paraboloid {
                id,
                placement,
                radius,
                height,
            } => self.body_insert(super::super::extra_primitives::create_paraboloid(
                id,
                checked_placement(placement)?,
                radius,
                height,
            )?),
            PipeEntity {
                id,
                rail,
                radius_start,
                radius_end,
                cap,
            } => {
                let entity = self
                    .entities
                    .get(&rail)
                    .ok_or_else(|| KernelSessionErrorV2::MissingEntity(rail.clone()))?;
                let KernelEntityV2::Curve { curve, .. } = entity.as_ref() else {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "rail",
                        reason: "Pipe rail entity must be a curve".into(),
                    }
                    .into());
                };
                self.body_insert(super::super::extra_primitives::create_pipe_along_curve(
                    id,
                    curve,
                    radius_start,
                    radius_end,
                    cap,
                )?)
            }
            Line { id, start, end } => {
                if distance(start, end)? <= GEOMETRY_TOLERANCE {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "line",
                        reason: "collapsed or sub-tolerance line".into(),
                    }
                    .into());
                }
                self.insert(KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Line { start, end },
                })
            }
            Polyline { id, points, closed } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::super::session_curve_create::create_polyline(points, closed)?,
            }),
            Rectangle { id, placement, width, height } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::super::session_curve_create::create_rectangle(placement, width, height)?,
            }),
            Circle { id, placement, radius } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::super::session_curve_create::create_circle(placement, radius)?,
            }),
            Arc { id, placement, radius, angles } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::super::session_curve_create::create_arc(placement, radius, angles)?,
            }),
            NurbsCurve { id, degree, knots, controls, closed } => self.insert(KernelEntityV2::Curve {
                id,
                curve: super::super::session_curve_create::create_nurbs(degree, knots, controls, closed)?,
            }),
            ImportBrep { archive } => self.body_insert(migrate::decode_v2_json(&archive)?),
            ImportStep { text } => self.body_insert(step_io::read_step(&text)?),
            Remove { entity } => {
                let before = self
                    .entities
                    .get(&entity)
                    .cloned()
                    .ok_or_else(|| KernelSessionErrorV2::MissingEntity(entity.clone()))?;
                Ok(Some(EntityEdit::single(entity, Some(before), None, None)))
            }
            SetPlacement { entity, placement } => {
                let body = self.body(&entity)?;
                let placement = checked_placement(placement)?;
                if body.placement == placement {
                    return Ok(None);
                }
                let mut body = body.clone();
                body.placement = placement;
                let after = Some(std::sync::Arc::new(KernelEntityV2::Body { body }));
                Ok(Some(EntityEdit::single(
                    entity.clone(),
                    self.entities.get(&entity).cloned(),
                    after,
                    None,
                )))
            }
            Move {
                body,
                world_displacement,
            } => self.transform_body(body, |b| {
                transform::move_body(b, world_displacement, GEOMETRY_TOLERANCE)
            }),
            MoveMm { body, world_displacement_mm } => self.transform_body(body, |b| {
                transform::move_body_mm(b, world_displacement_mm, GEOMETRY_TOLERANCE)
            }),
            Rotate {
                body,
                world_pivot,
                world_axis,
                radians,
            } => self.transform_body(body, |b| {
                transform::rotate_body(b, world_pivot, world_axis, radians, GEOMETRY_TOLERANCE)
            }),
            Scale1d {
                body,
                local_pivot,
                axis,
                factor,
            } => self.transform_body(body, |b| {
                transform::scale_1d(b, local_pivot, axis.into(), factor, GEOMETRY_TOLERANCE)
            }),
            Scale2d {
                body,
                local_pivot,
                axes,
                factors,
            } => self.transform_body(body, |b| {
                transform::scale_2d(
                    b,
                    local_pivot,
                    axes.map(Into::into),
                    factors,
                    GEOMETRY_TOLERANCE,
                )
            }),
            Scale3d {
                body,
                local_pivot,
                factors,
            } => self.transform_body(body, |b| {
                transform::scale_3d(b, local_pivot, factors, GEOMETRY_TOLERANCE)
            }),
            Mirror {
                body,
                local_axis,
                local_plane_coordinate,
            } => self.transform_body(body, |b| {
                transform::mirror_body(
                    b,
                    local_axis.into(),
                    local_plane_coordinate,
                    GEOMETRY_TOLERANCE,
                )
            }),
            Copy { body, new_body } => {
                let id = EntityIdV2::from(&new_body);
                valid_id(&id.0, "entity")?;
                if self.allocated.contains(&id) {
                    return Err(KernelSessionErrorV2::DuplicateEntity(id));
                }
                let result = transform::copy_body(
                    self.body(&EntityIdV2::from(&body))?,
                    new_body,
                    GEOMETRY_TOLERANCE,
                )?;
                if EntityIdV2::from(&result.body.id) != id {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "new_body",
                        reason: "copy returned a different stable body ID".into(),
                    }
                    .into());
                }
                Ok(Some(EntityEdit::single(
                    id,
                    None,
                    Some(std::sync::Arc::new(KernelEntityV2::Body { body: result.body })),
                    Some(result.evolution),
                )))
            }
            ArrayLinear{body,new_bodies,world_step}=>self.prepare_array_linear(body,new_bodies,world_step),
            ArrayPolar{body,new_bodies,world_pivot,world_axis,quarter_turn_step}=>self.prepare_array_polar(body,new_bodies,world_pivot,world_axis,quarter_turn_step),
            ArrayCrv{body,new_bodies,rail}=>self.prepare_array_crv(body,new_bodies,rail),
            OffsetFace {
                target,
                signed_distance,
            } => self.edit_protected_body_with_fallback(target.body, |b| {
                match edit::offset_face(b, &target.face, signed_distance, GEOMETRY_TOLERANCE) {
                    Ok(done) => Ok((done, false)),
                    Err(BrepV2Error::UnsupportedGeometry { .. }) => {
                        super::super::edit_subobject::translate_face_rigid(
                            b,
                            &target.face,
                            signed_distance,
                            GEOMETRY_TOLERANCE,
                            "offset_face",
                        )
                        .map(|done| (done, true))
                    }
                    Err(err) => Err(err),
                }
            }),
            PartitionFaceRect{target,min_uv,max_uv,new_face}=>{
                valid_id(&new_face.0,"partition face")?;
                self.edit_protected_body(target.body,|b| super::super::fillet::planar_wall_opening::partition_rectangle(b,&target.face,min_uv,max_uv,new_face,GEOMETRY_TOLERANCE))
            }
            InsetFace{target,distance,new_face}=>{
                valid_id(&new_face.0,"inset face")?;
                self.edit_protected_body(target.body,|b| super::super::fillet::planar_wall_opening::inset_rectangle(b,&target.face,distance,new_face,GEOMETRY_TOLERANCE))
            }
            PushPull {
                target,
                signed_distance,
            } => self.edit_protected_body_with_fallback(target.body, |b| {
                match edit::push_pull_face(b, &target.face, signed_distance, GEOMETRY_TOLERANCE) {
                    Ok(done) => Ok((done, false)),
                    Err(BrepV2Error::UnsupportedGeometry { .. }) => {
                        super::super::edit_subobject::translate_face_rigid(
                            b,
                            &target.face,
                            signed_distance,
                            GEOMETRY_TOLERANCE,
                            "push_pull_face",
                        )
                        .map(|done| (done, true))
                    }
                    Err(err) => Err(err),
                }
            }),
            PushPullWithMode{target,signed_distance,mode}=>self.edit_protected_body_with_fallback(target.body,|b|match mode{
                super::super::command::KernelPushPullModeV2::Extrude=>{
                    match edit::push_pull_partition_extrude(b,&target.face,signed_distance,GEOMETRY_TOLERANCE){
                        Ok(done)=>Ok((done,false)),
                        Err(BrepV2Error::UnsupportedGeometry{..})=>{
                            if signed_distance < 0. {
                                if let Some(done) = edit::shorten_normal_end_layer(
                                    b, &target.face, signed_distance, GEOMETRY_TOLERANCE,
                                )? {
                                    return Ok((done, false));
                                }
                                if let Some(done) = super::super::oblique_collar::try_inward(
                                    b, &target.face, signed_distance, GEOMETRY_TOLERANCE,
                                )? {
                                    return Ok((done, true));
                                }
                            }
                            if let Some(done) = edit::try_extrude_translated_collar(
                                b, &target.face, signed_distance, GEOMETRY_TOLERANCE,
                            )? {
                                return Ok((done, true));
                            }
                            match edit::push_pull_planar(b,&target.face,signed_distance,GEOMETRY_TOLERANCE) {
                                Ok(done)=>Ok((done,false)),
                                Err(BrepV2Error::UnsupportedGeometry{..})=>super::super::edit_subobject::translate_face_rigid(b,&target.face,signed_distance,GEOMETRY_TOLERANCE,"push_pull_face").map(|done|(done,true)),
                                Err(err)=>Err(err),
                            }
                        },
                        Err(err)=>Err(err),
                    }
                }
                super::super::command::KernelPushPullModeV2::Extend=>{
                    match edit::push_pull_extend(b,&target.face,signed_distance,GEOMETRY_TOLERANCE){
                        Ok(done)=>Ok((done,false)),
                        Err(BrepV2Error::UnsupportedGeometry{..})=>super::super::edit_subobject::translate_face_rigid(b,&target.face,signed_distance,GEOMETRY_TOLERANCE,"push_pull_extend").map(|done|(done,true)),
                        Err(err)=>Err(err),
                    }
                }
            }),
            MoveEdge {
                target,
                local_displacement,
            } => self.edit_protected_body_with_fallback(target.body, |b| {
                match edit::move_edge(b, &target.edge, local_displacement, GEOMETRY_TOLERANCE) {
                    Ok(done) => Ok((done, false)),
                    Err(BrepV2Error::UnsupportedGeometry { .. }) => {
                        super::super::edit_subobject::translate_edge_rigid(
                            b,
                            &target.edge,
                            local_displacement,
                            GEOMETRY_TOLERANCE,
                            "move_edge",
                        )
                        .map(|done| (done, true))
                    }
                    Err(err) => Err(err),
                }
            }),
            CapSolids { members } => self.prepare_cap_solids(members),
            ShellSolids { members } => self.prepare_shell_solids(members),
            OffsetSolids { members } => self.prepare_offset_solids(members),
            Cap { target, new_face } => self.edit_body(target.body, |b| {
                edit::cap(b, &target.edge, new_face, GEOMETRY_TOLERANCE)
            }),
            FilletEdges { members } => self.prepare_edge_features(members.into_iter().map(|m|
                (m.target,m.radius,m.new_face)), super::super::fillet::edge_fillet::fillet_edges),
            ChamferEdges { members } => self.prepare_edge_features(members.into_iter().map(|m|
                (m.target,m.distance,m.new_face)), super::super::fillet::edge_chamfer::chamfer_edges),
            FilletEdge { target, radius, new_face } => {
                valid_id(&new_face.0, "fillet face")?;
                self.edit_body(target.body, |b| {
                    super::super::fillet::edge_fillet::fillet_edge(
                        b, &target.edge, radius, new_face, GEOMETRY_TOLERANCE,
                    )
                })
            }
            FilletEdgeChain { body, edges, radius, new_face } => {
                valid_id(&new_face.0, "fillet chain face")?;
                if !(2..=super::super::fillet::edge_chain::MAX_CHAIN_EDGES).contains(&edges.len()) {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "edge chain",
                        reason: format!("expected 2 to {} connected edges", super::super::fillet::edge_chain::MAX_CHAIN_EDGES),
                    }.into());
                }
                let mut unique = BTreeSet::new();
                for member in &edges {
                    valid_id(&member.0, "edge chain")?;
                    if !unique.insert(member) {
                        return Err(BrepV2Error::InvalidParameter {
                            field: "edge chain",
                            reason: "duplicate selected topology ID".into(),
                        }.into());
                    }
                }
                self.edit_body(body, |b| super::super::fillet::edge_chain::fillet_edge_chain(
                    b, &edges, radius, new_face, GEOMETRY_TOLERANCE,
                ))
            }
            VariableFilletEdge { target, start_radius, end_radius, new_face } => {
                valid_id(&new_face.0, "variable fillet face")?;
                let law = super::super::fillet::variable_fillet::SectionRadiusLawV2 { start_radius, end_radius };
                self.edit_body(target.body, |b| {
                    super::super::fillet::variable_fillet::variable_section_fillet_edge(
                        b, &target.edge, law, new_face, GEOMETRY_TOLERANCE,
                    )
                })
            }
            ChamferEdge { target, distance, new_face } => {
                valid_id(&new_face.0, "chamfer face")?;
                self.edit_body(target.body, |b| {
                    super::super::fillet::edge_chamfer::chamfer_edge(
                        b, &target.edge, distance, new_face, GEOMETRY_TOLERANCE,
                    )
                })
            }
            ChamferEdgeStar {body,members,corner_face} => {
                for m in &members {valid_id(&m.edge.0,"chamfer star rail")?;valid_id(&m.new_face.0,"chamfer star face")?;}
                if let Some(face)=corner_face {valid_id(&face.0,"chamfer miter face")?;self.edit_body(body,|b|super::super::fillet::edge_chamfer::chamfer_edge_star_miter(b,&members,face,GEOMETRY_TOLERANCE))}else{self.edit_body(body,|b|super::super::fillet::edge_chamfer::chamfer_edge_star(b,&members,GEOMETRY_TOLERANCE))}
            }
            ShellSolid { body, inward_thickness, boundary } => self.prepare_shell_solids(vec![
                super::super::command::ShellSolidMemberV2 { body, inward_thickness, boundary },
            ]),
            ShellWithOpenings { body, opening_faces, inward_thickness } => {
                if !(1..=64).contains(&opening_faces.len()) {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "opening faces",
                        reason: "expected 1 to 64 opening faces".into(),
                    }.into());
                }
                let mut unique = BTreeSet::new();
                for member in &opening_faces {
                    valid_id(&member.0, "opening faces")?;
                    if !unique.insert(member) {
                        return Err(BrepV2Error::InvalidParameter {
                            field: "opening faces",
                            reason: "duplicate selected topology ID".into(),
                        }.into());
                    }
                }
                self.edit_body(body, |b| super::super::fillet::shell_openings::shell_openings(
                    b, &opening_faces, inward_thickness, GEOMETRY_TOLERANCE,
                ))
            }
            ShellBetween { body, void_shell, inward, outward } => {
                valid_id(&void_shell.0, "void shell")?;
                self.edit_body(body, |b| super::super::fillet::shell_offset::shell_solid_between(
                    b, void_shell, inward, outward, GEOMETRY_TOLERANCE,
                ))
            }
            ShellSupportOffsets { body, void_shell, supports } => {
                valid_id(&void_shell.0, "void shell")?;
                self.edit_body(body, |b| super::super::fillet::shell_offset::shell_solid_with_supports(
                    b, void_shell, &supports, GEOMETRY_TOLERANCE,
                ))
            }
            ShellSupportOffsetsWithOpenings { body, opening_faces, supports } => {
                if !(1..=64).contains(&opening_faces.len()) {
                    return Err(BrepV2Error::InvalidParameter {
                        field: "opening faces",
                        reason: "expected 1 to 64 opening faces".into(),
                    }.into());
                }
                for id in &opening_faces {
                    valid_id(&id.0, "opening face")?;
                }
                self.edit_body(body, |b| {
                    super::super::fillet::shell_offset::shell_solid_with_supports_and_openings(
                        b, &opening_faces, &supports, GEOMETRY_TOLERANCE,
                    )
                })
            }
            OffsetSolid { body, signed_distance } => self.prepare_offset_solids(vec![
                super::super::command::OffsetSolidMemberV2 {body,signed_distance}
            ]),
            SplitPlane {
                body,
                local_plane,
                negative_body,
                positive_body,
                section_face,
            } => self.prepare_split(
                body,
                local_plane.into(),
                negative_body,
                positive_body,
                section_face,
            ),
            Undo {}
            | Redo {}
            | Preview { .. }
            | CommitPreview { .. }
            | CancelPreview { .. }
            | ExportStep { .. }
            | MassProperties { .. }
            | PlanarQuery { .. }
            | Distance { .. } => Err(KernelSessionErrorV2::NotPreviewable),
        }
    }

}
