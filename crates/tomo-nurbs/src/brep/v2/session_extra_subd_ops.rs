//! Atomic native SubD authoring inside session_prepare, not session.rs.
use super::*;
use crate::brep::v2::extra_subd_ops::{evaluate_extra_subd_op,ExtraSubdOpV2};
impl KernelSessionV2 {
    pub(super) fn prepare_extra_subd_op(&self,op:ExtraSubdOpV2,output_prefix:String,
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
