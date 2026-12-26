//! In-place native shell/offset/cap commands, grouped into one edit by body.
//! Native face IDs, never renderer indices or precomputed mesh geometry, are
//! the source of opening selection.
use super::*;
use crate::brep::v2::command::{CapSolidMemberV2, OffsetSolidMemberV2, ShellBoundaryV2, ShellSolidMemberV2};
use crate::brep::v2::fillet::{shell_offset, shell_openings};
use session_document::{effective_layer_state,DocumentGeometryV2,DocumentObjectV2,DocumentObjectModeV2,DocumentOwnerV2};

fn invalid(reason:&str)->KernelSessionErrorV2{
    BrepV2Error::InvalidParameter{field:"solid features",reason:reason.into()}.into()
}
fn members_by_body<T>(members:Vec<T>,id_of:impl Fn(&T)->&BodyId)->Result<BTreeMap<EntityIdV2,T>>{
    let mut groups=BTreeMap::new();
    for member in members{
        let id=EntityIdV2::from(id_of(&member));
        valid_id(&id.0,"body")?;
        if groups.insert(id,member).is_some(){
            return Err(invalid("Select each body once; put all of its opening faces in the same member."));
        }
    }
    if groups.is_empty(){return Err(invalid("Select one or more native bodies."));}
    Ok(groups)
}

pub(super) fn read_feature_sources<'de,D:serde::Deserializer<'de>>(d:D)
    ->std::result::Result<Vec<EntityIdV2>,D::Error>{
    struct Sources;
    impl<'de> serde::de::Visitor<'de> for Sources{
        type Value=Vec<EntityIdV2>;
        fn expecting(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
            f.write_str("bounded native body feature source IDs")
        }
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->std::result::Result<Self::Value,A::Error>{
            let mut ids=Vec::new();
            while let Some(id)=seq.next_element()?{
                if ids.len()==MAX_IMPORT_BATCH_BODIES{return Err(serde::de::Error::custom("native feature source budget"));}
                ids.push(id);
            }
            Ok(ids)
        }
    }
    d.deserialize_seq(Sources)
}

fn linked_rows(graph:&DocumentGraphV2)->BTreeMap<&EntityIdV2,&DocumentObjectV2>{
    graph.objects.iter().filter_map(|row|match &row.geometry{
        DocumentGeometryV2::SessionEntity{id}=>Some((id,row)),_=>None
    }).collect()
}

/// Graph-bearing in-place feature edits cannot add/delete/retarget a root,
/// change a layer, group or object metadata. Only explicit face paint follows
/// certified lineage; removed faces leave no dangling paint. On restore this
/// exact derivation checks the archived candidate graph without rerunning math
/// or reusing a retired generated topology spelling.
pub(super) fn derive_feature_graph(
    old:&ValidatedDocumentV2,sources:&[EntityIdV2],records:&[RecordDelta],evolution:&TopologyEvolution,
)->Result<DocumentGraphV2>{
    let ids=sources.iter().collect::<BTreeSet<_>>();
    let keys=records.iter().map(|r|&r.id).collect::<BTreeSet<_>>();
    if sources.is_empty()||sources.len()>MAX_IMPORT_BATCH_BODIES||ids.len()!=sources.len()||
        records.len()!=keys.len()||ids!=keys{
        return Err(invalid("Native feature records must match distinct original body IDs."));
    }
    let rows=linked_rows(old.graph());
    let mut affected=BTreeSet::new();let mut faces=BTreeMap::new();
    for r in records{
        let before=r.before.as_ref().and_then(|e|e.body()).ok_or_else(||invalid("Missing original feature body."))?;
        let after=r.after.as_ref().and_then(|e|e.body()).ok_or_else(||invalid("Missing edited feature body."))?;
        if before.id!=after.id||EntityIdV2::from(&after.id)!=r.id{
            return Err(invalid("In-place feature changed its body identity."));
        }
        if let Some(row)=rows.get(&r.id){
            let state=effective_layer_state(old.graph(),&row.layer)?;
            if row.owner!=DocumentOwnerV2::Model||row.mode!=DocumentObjectModeV2::Normal||state.locked||!state.visible{
                return Err(invalid("Show and unlock the solid or its layer before editing it."));
            }
            affected.insert(row.id.clone());
        }
        faces.insert(after.id.clone(),after.faces.iter().map(|f|f.id.clone()).collect());
    }
    let mut candidate=old.graph().clone();
    boolean_document::derive_face_bindings(&mut candidate,&rows,&faces,&affected,evolution);
    Ok(candidate)
}

impl KernelSessionV2 {
    pub(super) fn finish_preserving_feature_graph(&self,mut edit:EntityEdit)->Result<Option<EntityEdit>>{
        let Some(old)=self.document.as_ref()else{return Ok(Some(edit));};
        if !old.graph().materials.iter().any(|m|!m.face_bindings.is_empty()){
            return Ok(Some(edit));
        }
        let ids=edit.records.iter().map(|r|r.id.clone()).collect::<Vec<_>>();
        let evolution=edit.authored_evolution.as_ref().ok_or_else(||invalid("Missing native solid feature lineage."))?;
        let candidate=derive_feature_graph(old,&ids,&edit.records,evolution)?;
        if &candidate==old.graph(){return Ok(Some(edit));}
        let graph=ValidatedDocumentV2::build(candidate)?;
        self.check_document_id_reservation(graph.graph())?;
        // Every source root survives, so the graph binding set does too.
        session_document::verify_live_bindings(&graph,&self.entities.keys().cloned().collect())?;
        edit.document=Some(Arc::new(graph));
        edit.document_before=Some(Arc::clone(old));
        edit.document_mutation=true;
        edit.mixed_witness=Some(mixed_witness::MixedWitness::solid_features(self.revision,ids));
        Ok(Some(edit))
    }

    pub(super) fn prepare_shell_solids(&self,members:Vec<ShellSolidMemberV2>)->Result<Option<EntityEdit>>{
        let groups=members_by_body(members,|m|&m.body)?;
        for m in groups.values(){
            if !m.inward_thickness.is_finite()||m.inward_thickness<=0.{
                return Err(invalid("Enter a finite positive wall thickness."));
            }
            match &m.boundary{
                ShellBoundaryV2::Sealed{void_shell}=>valid_id(&void_shell.0,"void shell")?,
                ShellBoundaryV2::Open{opening_faces}=>{
                    if opening_faces.is_empty(){return Err(invalid("Select at least one opening face, or use a sealed cavity."));}
                    let mut unique=BTreeSet::new();
                    for id in opening_faces{
                        valid_id(&id.0,"opening face")?;
                        if !unique.insert(id){return Err(invalid("Select each opening face once."));}
                    }
                }
            }
        }
        self.prepare_preserving_body_features(groups,|b,m|{
            Ok(match m.boundary{
                ShellBoundaryV2::Sealed{void_shell}=>shell_offset::shell_solid(b,void_shell,m.inward_thickness,GEOMETRY_TOLERANCE)?,
                ShellBoundaryV2::Open{opening_faces}=>shell_openings::shell_openings(b,&opening_faces,m.inward_thickness,GEOMETRY_TOLERANCE)?,
            })
        })
    }

    pub(super) fn prepare_offset_solids(&self,members:Vec<OffsetSolidMemberV2>)->Result<Option<EntityEdit>>{
        let groups=members_by_body(members,|m|&m.body)?;
        if groups.values().any(|m|!m.signed_distance.is_finite()||m.signed_distance==0.){
            return Err(invalid("Enter a nonzero finite offset (positive grows, negative shrinks)."));
        }
        self.prepare_preserving_body_features(groups,|b,m|{
            Ok(shell_offset::offset_solid(b,m.signed_distance,GEOMETRY_TOLERANCE)?)
        })
    }

    pub(super) fn prepare_cap_solids(&self,members:Vec<CapSolidMemberV2>)->Result<Option<EntityEdit>>{
        let groups=members_by_body(members,|m|&m.body)?;
        for m in groups.values(){valid_id(&m.face_prefix,"cap face prefix")?;}
        self.prepare_preserving_body_features(groups,|b,m|{
            Ok(edit::cap_all_planar_openings(b,&m.face_prefix,GEOMETRY_TOLERANCE)?)
        })
    }
}

#[cfg(test)]
#[path = "session_solid_feature_tests.rs"]
mod tests;
