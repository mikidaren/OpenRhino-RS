//! Atomic native SubD authoring inside session_prepare, not session.rs.
use super::*;
use crate::brep::v2::extra_subd_ops::{evaluate_extra_subd_op,ExtraSubdOpV2};
impl KernelSessionV2 {
    pub(in crate::brep::v2::session) fn prepare_extra_subd_op(&self,op:ExtraSubdOpV2,output_prefix:String,
        layer:Option<session_document::DocumentIdV2>,object_ids:Option<Vec<session_document::DocumentIdV2>>,
    )->Result<Option<EntityEdit>>{
        valid_id(&output_prefix,"SubD output prefix")?;
        self.check_exact_edit_access(&op.source_ids())?;
        let get_curve=|id:&EntityIdV2|match self.entities.get(id).map(|e|e.as_ref()){
            Some(KernelEntityV2::Curve{curve,..})=>Ok(curve.clone()),
            _=>Err(BrepV2Error::InvalidParameter{field:"curve",reason:format!("Select native curve '{}'.",id.0)})
        };
        let get_body=|id:&BodyId|match self.entities.get(&EntityIdV2::from(id)).map(|e|e.as_ref()){
            Some(KernelEntityV2::Body{body})=>Ok(body.clone()),
            _=>Err(BrepV2Error::InvalidParameter{field:"body",reason:format!("Select native SubD object '{}'.",id.0)})
        };
        let eval=evaluate_extra_subd_op(&op,&output_prefix,get_curve,get_body)?;
        // DeleteInput is a topology replacement, not a mixed copy/remove
        // batch. Reuse the existing atomic replacement history and preserve
        // each source object's own layer, material and group membership.
        if self.document_graph().is_some() && !eval.replacements.is_empty() {
            let ids=object_ids.unwrap_or_default();
            if ids.len()<eval.created.len() {
                return Err(BrepV2Error::InvalidParameter{field:"object_ids",reason:format!("The native operation produced {} objects; reserve an ID for each.",eval.created.len())}.into());
            }
            let mut parts=Vec::with_capacity(eval.replacements.len());
            let mut output=eval.created.into_iter();
            let mut start=0;
            for (source,count) in eval.replacements {
                let entities=output.by_ref().take(count).map(|body|KernelEntityV2::Body{body}).collect::<Vec<_>>();
                let object_ids=ids[start..start+count].to_vec();
                start+=count;
                parts.push((vec![EntityIdV2::from(&source)],entities,object_ids));
            }
            // Keep the existing native conversion capacity (4096). The
            // browser's explicit reservation remains its interactive bound.
            return self.finish_replacement_parts_with_limit(parts,MAX_IMPORT_BATCH_BODIES);
        }
        let removed=eval.removed.iter().map(EntityIdV2::from).collect::<BTreeSet<_>>();
        let mut records=Vec::new();let mut inserted=Vec::new();
        for id in &removed{
            let before=self.entities.get(id).cloned().ok_or_else(||KernelSessionErrorV2::MissingEntity(id.clone()))?;
            records.push(RecordDelta{id:id.clone(),before:Some(before),after:None});
        }
        for body in eval.updated{
            crate::brep::v2::validate::validate(&body,GEOMETRY_TOLERANCE)?;
            let id=EntityIdV2::from(&body.id);
            let before=self.entities.get(&id).cloned().ok_or_else(||KernelSessionErrorV2::MissingEntity(id.clone()))?;
            let after=KernelEntityV2::Body{body};
            if before.as_ref()!=&after{records.push(RecordDelta{id,before:Some(before),after:Some(Arc::new(after))});}
        }
        for body in eval.created{
            crate::brep::v2::validate::validate(&body,GEOMETRY_TOLERANCE)?;
            let id=EntityIdV2::from(&body.id);
            if self.entities.contains_key(&id){return Err(BrepV2Error::DuplicateId(TopologyId::Body(body.id.clone())).into());}
            inserted.push(id.clone());records.push(RecordDelta{id,before:None,after:Some(Arc::new(KernelEntityV2::Body{body}))});
        }
        let graph=if let Some(g)=self.document_graph(){
            let mut next=g.clone();
            let erased=next.objects.iter().filter_map(|row|match &row.geometry{
                session_document::DocumentGeometryV2::SessionEntity{id} if removed.contains(id)=>Some(row.id.clone()),_=>None,
            }).collect::<BTreeSet<_>>();
            next.objects.retain(|o|!erased.contains(&o.id));
            for group in &mut next.groups{group.members.retain(|id|!erased.contains(id));}
            if !inserted.is_empty(){
                let layer=layer.ok_or_else(||BrepV2Error::InvalidParameter{field:"layer",reason:"Choose a writable current layer.".into()})?;
                let ids=object_ids.unwrap_or_default();
                if ids.len()<inserted.len(){return Err(BrepV2Error::InvalidParameter{field:"object_ids",reason:format!("The native operation produced {} objects; reserve an ID for each.",inserted.len())}.into());}
                for (id,oid) in inserted.iter().zip(ids){
                    next.objects.push(session_document::DocumentObjectV2{id:oid,name:String::new(),
                        owner:session_document::DocumentOwnerV2::Model,mode:session_document::DocumentObjectModeV2::Normal,
                        layer:layer.clone(),material:None,material_source:session_document::DocumentMaterialSourceV2::Layer,
                        geometry:session_document::DocumentGeometryV2::SessionEntity{id:id.clone()}});
                }
            }
            Some(next)
        }else{None};
        self.finish_batch(records,graph)
    }
}


#[cfg(test)]
mod tests{
    use super::*;
    use crate::brep::v2::RigidPlacement;
    use serde_json::json;
    use tomo_geom::Plane;
    fn uuid(n:usize)->session_document::DocumentIdV2{
        session_document::DocumentIdV2(format!("c2f8be66-d15d-4645-99a1-{n:012x}"))
    }
    #[test]
    fn pack5_named_layer_subd_to_nurbs_delete_input_is_one_native_replacement(){
        let mut s=KernelSessionV2::new("subd-conversion-layer").unwrap();
        let layer=uuid(1);
        let init:KernelCommandV2=serde_json::from_value(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"Facade","parent":null,"material":null,"color":[120,100,80,0],"plot_color":[0,0,0,0],
            "plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true}}})).unwrap();
        s.execute(init).unwrap();
        s.execute(KernelCommandV2::ExtraSubdOp{
            op:ExtraSubdOpV2::Box{placement:RigidPlacement::try_from(Plane{origin:Vec3::new(0.,0.,2.),..Plane::xy()}).unwrap(),width:2.,depth:2.,height:2.,
                x_count:1,y_count:1,z_count:1,flat:false},output_prefix:"source-subd".into(),layer:Some(layer.clone()),object_ids:Some(vec![uuid(2)])
        }).unwrap();
        let before=s.document_graph().unwrap().clone();assert_eq!(before.objects.len(),1);
        let source=s.entities().next().unwrap().0.clone();let revision=s.revision();
        let outputs=(3..9).map(uuid).collect::<Vec<_>>();
        let replacement=KernelCommandV2::ExtraSubdOp{
            op:ExtraSubdOpV2::ToNurbs{sources:vec![BodyId(source.0.clone())],delete_input:true,tolerance:1e-6},
            output_prefix:"converted-sheets".into(),layer:Some(layer.clone()),object_ids:Some(outputs.clone())
        };
        let before_checkpoint=s.export_checkpoint_json().unwrap();
        let preview=s.execute(KernelCommandV2::Preview{owner:"native-subd-conversion".into(),base_revision:revision,edit:Box::new(replacement)}).unwrap();
        let KernelOutputV2::Preview{lease,change}=preview.output else{panic!("expected native conversion preview");};
        assert_eq!(preview.revision,revision);
        assert_eq!(s.revision(),revision);
        assert_eq!(s.export_checkpoint_json().unwrap(),before_checkpoint);
        assert_eq!(s.document_graph().unwrap(),&before);
        assert_eq!(change.upserted.len(),6);
        assert_eq!(change.removed,vec![source.clone()]);
        assert!(change.document_changed);
        assert_eq!(change.document_upserted.iter().collect::<BTreeSet<_>>(),outputs.iter().collect::<BTreeSet<_>>());
        assert_eq!(change.document_removed,vec![uuid(2)]);
        let candidate=s.preview_document_graph(&lease).unwrap().unwrap();
        assert_eq!(candidate.objects.len(),6);
        assert!(candidate.objects.iter().all(|row|row.layer==layer));
        s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
        assert_eq!(s.revision(),revision+1);
        assert_eq!(s.entities().count(),6);
        assert!(s.entities().all(|(_,entity)|matches!(entity,KernelEntityV2::Body{body} if body.faces.len()==1 && body.shells.len()==1 && body.shells[0].kind==crate::brep::v2::ShellKind::Open && matches!(&body.faces[0].surface,crate::brep::v2::Surface3D::NurbsSurface{..}))));
        assert!(s.entity(&source).is_none());
        let after=s.document_graph().unwrap().clone();
        assert_eq!(after.objects.len(),6);
        assert!(after.objects.iter().all(|row|row.layer==layer&&outputs.contains(&row.id)));
        let checkpoint=s.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("subd-conversion-cold",&checkpoint).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(),checkpoint);
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert_eq!(cold.document_graph().unwrap(),&before);assert!(cold.entity(&source).is_some());
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(cold.document_graph().unwrap(),&after);assert_eq!(cold.entities().count(),6);
    }

    // Both interactive world-plane Mirror and the exact cardinal packet use
    // the same native cage reflection, not planar B-Rep substitutes.
    #[test]
    fn mirror_native_subd_box_keeps_winding_and_cold_history() {
        use crate::brep::v2::{
            command::KernelTransformAxisV2, native_subd,
            session::session_batch_types::{BatchCopyV2, BatchDestinationV2, BatchTargetV2, BatchTransformV2},
        };
        use tomo_geom::Vec3;
        let v = Vec3::new;
        for oblique in [false, true] {
            let mut s = KernelSessionV2::new("mirror-native-subd").unwrap();
            let layer = uuid(1);
            s.execute(serde_json::from_value::<KernelCommandV2>(json!({
                "type":"document_edit","edit":{"kind":"initialize","edit":{
                    "id":layer,"name":"Facade","parent":null,"material":null,
                    "color":[120,100,80,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,
                    "visible":true,"locked":false,"expanded":true}}
            })).unwrap()).unwrap();
            s.execute(KernelCommandV2::ExtraSubdOp {
                op: ExtraSubdOpV2::Box {
                    placement: RigidPlacement::try_from(Plane { origin: v(2.,1.,3.), ..Plane::xy() }).unwrap(),
                    width: 2., depth: 1., height: 3., x_count: 1, y_count: 1, z_count: 1, flat: false,
                },
                output_prefix: "subd-mirror-source".into(), layer: Some(layer), object_ids: Some(vec![uuid(2)]),
            }).unwrap();
            let id = s.entities().next().unwrap().0.clone();
            let original = s.body(&id).unwrap().clone();
            let cage = native_subd::to_cage(&original).unwrap();
            assert_eq!((original.vertices.len(), original.edges.len(), original.faces.len()), (8,12,6));
            assert_eq!(cage.creases.len(), 12);
            let graph = s.document_graph().unwrap().clone();
            let before = s.export_checkpoint_json().unwrap();
            let revision = s.revision();
            let transform = if oblique {
                BatchTransformV2::MirrorPlane { world_origin: v(2.,0.,0.), world_normal: v(1.,1.,0.) }
            } else {
                BatchTransformV2::Mirror { world_axis: KernelTransformAxisV2::X, world_coordinate: 0. }
            };
            let target = BatchTargetV2::Entity { id: id.clone() };
            let edit = KernelCommandV2::TransformBatch {
                targets: vec![target.clone()], transform: transform.clone(),
            };
            let start = |session: &mut KernelSessionV2| {
                let reply = session.execute(KernelCommandV2::Preview {
                    owner: "mirror-native-subd".into(), base_revision: revision, edit: Box::new(edit.clone()),
                }).unwrap();
                let KernelOutputV2::Preview { lease, .. } = reply.output else { panic!("native Mirror preview") };
                lease
            };
            let first = start(&mut s);
            let mirrored = s.preview_entity(&first, &id).unwrap().unwrap().body().unwrap().clone();
            let output = native_subd::to_cage(&mirrored).unwrap();
            assert_eq!(mirrored.schema, original.schema);
            assert_eq!(output.creases, cage.creases);
            assert_eq!(mirrored.id, original.id);
            assert_eq!(mirrored.shells, original.shells);
            for (src, dst) in original.vertices.iter().zip(&mirrored.vertices) {
                assert_eq!(src.id,dst.id);
                let p = original.placement.world_point(src.position).unwrap();
                let q = mirrored.placement.world_point(dst.position).unwrap();
                let expected = if oblique { v(2.-p.y,2.-p.x,p.z) } else { v(-p.x,p.y,p.z) };
                assert!((q-expected).length() < 1e-12, "{q:?} vs {expected:?}");
            }
            for (src, dst) in original.edges.iter().zip(&mirrored.edges) {
                assert_eq!((&src.id,&src.start,&src.end),(&dst.id,&dst.start,&dst.end));
            }
            for (src, dst) in original.faces.iter().zip(&mirrored.faces) {
                assert_eq!((&src.id,&src.outer_loop),(&dst.id,&dst.outer_loop));
            }
            for (src, dst) in original.loops.iter().zip(&mirrored.loops) {
                assert_eq!(src.id,dst.id);
                assert!(src.coedges.iter().rev().eq(&dst.coedges));
            }
            for (src, dst) in original.coedges.iter().zip(&mirrored.coedges) {
                assert_eq!((&src.id,&src.edge,&src.twin),(&dst.id,&dst.edge,&dst.twin));
                assert_ne!(src.orientation,dst.orientation);
            }
            let mut signed = 0.;
            for q in &output.faces {
                let [a,b,c,d] = [q[0],q[1],q[2],q[3]].map(|i| output.vertices[i]);
                signed += a.dot(b.cross(c)) + a.dot(c.cross(d));
            }
            assert!((signed / 6. - 6.).abs() < 1e-12, "reflected shell must remain outward");
            let display = native_subd::display(&mirrored, 0.01).unwrap();
            assert!(!display.mesh.indices.is_empty());
            assert!(mirrored.faces.iter().all(|f| display.triangle_face_ids.contains(&f.id)));
            assert!(mirrored.edges.iter().all(|e| display.edge_segment_ids.contains(&e.id)));
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
            s.execute(KernelCommandV2::CancelPreview { lease: first }).unwrap();
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
            let lease = start(&mut s);
            s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
            assert_eq!(s.revision(), revision + 1);
            assert_eq!(s.body(&id).unwrap(), &mirrored);
            assert_eq!(s.document_graph().unwrap(), &graph);
            let checkpoint = s.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("cold-subd-mirror", &checkpoint).unwrap();
            assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &original);
            assert_eq!(cold.document_graph().unwrap(), &graph);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &mirrored);
            assert_eq!(cold.document_graph().unwrap(), &graph);

            // Apply the same reflection to a fresh authored copy of the
            // already mirrored body. A reflection is an involution; preserve
            // the mirrored source and return the original world geometry.
            let copy = EntityIdV2("mirrored-subd-copy".into());
            cold.execute(KernelCommandV2::CopyBatch {
                copies: vec![BatchCopyV2 { source: target.clone(), destination: BatchDestinationV2::Entity {
                    entity_id: copy.clone(), object_id: Some(uuid(3)),
                }}], transform: Some(transform),
            }).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &mirrored);
            let copied = cold.body(&copy).unwrap();
            assert_eq!(copied.schema, original.schema);
            let copied_cage = native_subd::to_cage(copied).unwrap();
            assert_eq!(copied_cage.faces, cage.faces);
            assert_eq!(copied_cage.creases, cage.creases);
            for (src, dst) in original.vertices.iter().zip(&copied.vertices) {
                assert_ne!(src.id,dst.id);
                let p = original.placement.world_point(src.position).unwrap();
                let q = copied.placement.world_point(dst.position).unwrap();
                assert!((p-q).length() < 1e-12);
            }
            assert_eq!(cold.document_graph().unwrap().objects.len(), 2);
            assert!(cold.document_graph().unwrap().objects.iter().all(|row| row.layer == graph.objects[0].layer));
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert!(cold.entity(&copy).is_none());
            assert_eq!(cold.body(&id).unwrap(), &mirrored);

            if !oblique {
                let mut controls = KernelSessionV2::import_checkpoint_json("subd-move-scale-controls", &before).unwrap();
                let delta = v(4.,-2.,1.);
                controls.execute(KernelCommandV2::TransformBatch {
                    targets: vec![target.clone()], transform: BatchTransformV2::Move { world_displacement: delta },
                }).unwrap();
                let moved = controls.body(&id).unwrap();
                assert_eq!(moved.placement.frame().origin, original.placement.frame().origin + delta);
                assert_eq!(moved.vertices, original.vertices);
                let moved_origin = moved.placement.frame().origin;
                controls.execute(KernelCommandV2::TransformBatch {
                    targets: vec![target], transform: BatchTransformV2::Scale { world_pivot: moved_origin, factors: v(2.,1.,0.5) },
                }).unwrap();
                let scaled = controls.body(&id).unwrap();
                let scaled_cage = native_subd::to_cage(scaled).unwrap();
                assert_eq!(scaled_cage.faces, cage.faces);
                assert_eq!(scaled_cage.creases, cage.creases);
                for (src, dst) in original.vertices.iter().zip(&scaled.vertices) {
                    assert_eq!(src.id,dst.id);
                    assert_eq!(dst.position,v(src.position.x*2.,src.position.y,src.position.z*0.5));
                }
                assert_eq!(controls.document_graph().unwrap(), &graph);
            }
        }
    }
}

#[cfg(test)]
#[path = "session_native_subd_crease_tests.rs"]
mod crease_tests;
