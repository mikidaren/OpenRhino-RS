//! Staged native edge feature batch. Every member refers to the original body;
//! no intermediate geometry or topology is published by this transaction.
use super::*;
use crate::brep::v2::command::EdgeTargetV2;
use crate::brep::v2::{EdgeId, FaceId};

type EdgeFeatureInput = (EdgeId, f64, FaceId);
fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter { field: "body features", reason: reason.into() }.into()
}

fn compose_disjoint(target: &mut TopologyEvolution, part: TopologyEvolution) {
    // The keys of different body-qualified evolutions are disjoint. Within
    // one body the geometric operator must already compose its true lineage.
    target.preserved.extend(part.preserved);
    target.split.extend(part.split);
    target.merged.extend(part.merged);
    target.created.extend(part.created);
    target.deleted.extend(part.deleted);
}

impl KernelSessionV2 {
    pub(super) fn prepare_edge_features(
        &self,
        members: impl Iterator<Item=(EdgeTargetV2,f64,FaceId)>,
        edit: impl Fn(&BrepBodyV2,&[EdgeFeatureInput],f64)
            -> std::result::Result<edit::EditedBody,BrepV2Error>,
    )->Result<Option<EntityEdit>> {
        let mut groups: BTreeMap<EntityIdV2, Vec<EdgeFeatureInput>>=BTreeMap::new();
        let mut edges=BTreeSet::new();
        let mut faces=BTreeSet::new();
        for (target,size,face) in members {
            let id=EntityIdV2::from(&target.body);
            valid_id(&id.0,"body")?;
            valid_id(&target.edge.0,"edge")?;
            valid_id(&face.0,"feature face")?;
            if !size.is_finite()||size<=0. {
                return Err(invalid("Enter a positive finite edge radius or setback."));
            }
            if !edges.insert((id.clone(),target.edge.clone())) {
                return Err(invalid("Select each original edge once."));
            }
            if !faces.insert((id.clone(),face.clone())) {
                return Err(invalid("Each feature on a body needs a distinct output face ID."));
            }
            groups.entry(id).or_default().push((target.edge,size,face));
        }
        if groups.is_empty() {
            return Err(invalid("Select one or more native solid edges."));
        }
        self.prepare_preserving_body_features(groups, |original,members| {
            for (edge,_,face) in &members {
                if !original.edges.iter().any(|row| &row.id==edge) {
                    return Err(invalid("An edge no longer exists on its selected body; select it again."));
                }
                if original.faces.iter().any(|row| &row.id==face) {
                    return Err(invalid("A feature face ID is already in use on its selected body."));
                }
            }
            Ok(edit(original,&members,GEOMETRY_TOLERANCE)?)
        })
    }

    /// Shared staged edit for original-body features (edge treatments, shell,
    /// whole-solid offsets and caps). Nothing is published until every source
    /// and complete native output/lineage has passed all authoring checks.
    pub(super) fn prepare_preserving_body_features<T>(
        &self,
        groups:BTreeMap<EntityIdV2,T>,
        edit:impl Fn(&BrepBodyV2,T)->Result<edit::EditedBody>,
    )->Result<Option<EntityEdit>>{
        if groups.is_empty(){return Err(invalid("Select one or more native bodies."));}
        // Lock/visibility/definition checks apply to all roots before invoking
        // any geometric operation. Candidate records remain private throughout.
        self.check_editable_roots(groups.keys())?;
        let mut bodies=Vec::new();
        let mut evolution=TopologyEvolution::default();
        for (id,members) in groups{
            let original=self.body(&id)?;
            let edited=edit(original,members)?;
            if edited.body.id!=original.id {
                return Err(invalid("The feature changed its source body identity."));
            }
            if &edited.body==original {
                return Err(invalid("The selected body feature did not change geometry."));
            }
            compose_disjoint(&mut evolution,edited.evolution);
            bodies.push(edited.body);
        }
        // A new branch after Undo can regenerate a previously retired native
        // topology spelling. Freshen all body-qualified creations and their
        // lineage together, not only the caller's face IDs.
        self.freshen_generated_topology(&mut bodies,&mut evolution);
        let mut records=Vec::with_capacity(bodies.len());
        for body in bodies {
            let id=EntityIdV2::from(&body.id);
            validate::validate(&body,GEOMETRY_TOLERANCE)?;
            self.check_new_topology(self.body(&id)?,&body)?;
            records.push(RecordDelta {
                before:self.entities.get(&id).cloned(),
                after:Some(Arc::new(KernelEntityV2::Body {body})),
                id,
            });
        }
        self.finish_preserving_feature_graph(EntityEdit {
            records,
            authored_evolution:Some(evolution),
            document:None,document_before:None,document_mutation:false,
            document_batch:false,mixed_witness:None,
        })
    }
}

#[cfg(test)]
#[path = "session_edge_feature_tests.rs"]
mod tests;
