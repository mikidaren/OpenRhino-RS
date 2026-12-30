//! Narrow projection permission for one material-/layer-owned two-sided native analytic curve.
//! Never authorize unrelated graph edits or publish a shadow graph during preview.
use super::*;
use session_document::{DocumentGeometryV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2};

fn entity(row: &DocumentObjectV2) -> Option<&EntityIdV2> {
    match &row.geometry { DocumentGeometryV2::SessionEntity{id} => Some(id), _ => None }
}
// The staged edit already has the native single-command OffsetPicked
// witness. Its line-chain branch emits degree-1 trims or degree-2 rational
// line/arc joins; these are real editable results, not shadow graph rows.
fn offset_geometry(entity: Option<&KernelEntityV2>) -> bool {
    let Some(KernelEntityV2::Curve { curve, .. }) = entity else {
        return false;
    };
    match curve {
        Curve3D::Line { .. } | Curve3D::Circle { .. } | Curve3D::Arc { .. } => true,
        Curve3D::NurbsCurve { curve } => matches!(curve.degree, 1 | 2),
        _ => false,
    }
}

impl EntityEdit {
    pub(super) fn bound_offset_rows(&self) -> Option<[&DocumentObjectV2;3]> {
        let (source, prefix)=self.mixed_witness.as_ref()?.bound_offset_source()?;
        let (a,b)=(self.document_before.as_ref()?.graph(),self.document.as_ref()?.graph());
        if !self.document_mutation || self.document_batch || a.schema!=b.schema || a.unit_system!=b.unit_system
            || a.metres_per_unit.to_bits()!=b.metres_per_unit.to_bits() || a.source_omissions!=b.source_omissions
            || a.layers!=b.layers || a.materials!=b.materials || a.groups!=b.groups || a.definitions!=b.definitions
            || a.instances!=b.instances || self.records.len()!=2 || b.objects.len()!=a.objects.len().checked_add(2)?
            || b.objects[..a.objects.len()]!=a.objects[..] { return None; }
        let mut sources=a.objects.iter().filter(|r|entity(r)==Some(source));
        let src=sources.next()?;
        if sources.next().is_some() || src.owner!=DocumentOwnerV2::Model || src.mode!=DocumentObjectModeV2::Normal {return None;}
        let left=&b.objects[a.objects.len()];
        let right=&b.objects[a.objects.len()+1];
        if left.id==right.id || [left,right].iter().any(|new| a.objects.iter().any(|r|r.id==new.id)){return None;}
        for (i,(r,d)) in [left,right].into_iter().zip(&self.records).enumerate(){
            if entity(r)!=Some(&d.id) || d.id.0!=format!("{}:{}",prefix.0,i+1) || d.before.is_some()
                || !offset_geometry(d.after.as_deref())
                || r.owner!=src.owner || r.mode!=src.mode || r.name!=src.name || r.layer!=src.layer
                || r.material!=src.material || r.material_source!=src.material_source {return None;}
        }
        Some([src,left,right])
    }
}
impl KernelSessionV2 {
    /// Only for BOTH correlated staged output IDs in their native directed order.
    pub fn bound_offset_preview_rows(&self, lease:&PreviewLeaseV2, ids:&[EntityIdV2]) -> Result<Option<[&DocumentObjectV2;3]>> {
        let p=self.match_preview(lease)?;
        let Some(rows)=p.edit.bound_offset_rows() else{return Ok(None)};
        Ok((ids.len()==2 && entity(rows[1])==ids.first() && entity(rows[2])==ids.get(1)).then_some(rows))
    }
}
