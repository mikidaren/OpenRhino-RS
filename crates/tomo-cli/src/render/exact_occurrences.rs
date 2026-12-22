//! Read-only display of one-level native block occurrences. No BRep edits.
use super::{
    bad, display_rows, pixels, render_display, DisplayBody, ExactRaster, ExactRasterOptions,
};
use crate::{exact_io::MAX_ASSEMBLY_BODIES, scene::CliResult};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::session::{
    session_document::{DocumentGeometryV2, DocumentOwnerV2},
    KernelSessionV2,
};
#[derive(Debug, Default, Serialize)]
pub(crate) struct AssemblyInventory {
    pub model_body_count: usize,
    pub model_instance_count: usize,
    pub occurrence_body_count: usize,
    pub hidden_body_count: usize,
    pub authored_material_body_count: usize,
}
pub(crate) fn render_document_assembly(
    session: &KernelSessionV2,
    options: ExactRasterOptions,
) -> CliResult<(ExactRaster, AssemblyInventory)> {
    let n = pixels(options)?;
    let g = session
        .document_graph()
        .ok_or_else(|| bad("native document graph missing"))?;
    if !g.source_omissions.is_empty() {
        return Err(bad("document assembly contains source omissions"));
    }
    if [
        g.objects.len(),
        g.instances.len(),
        g.definitions.len(),
        g.layers.len(),
        g.materials.len(),
    ]
    .into_iter()
    .any(|n| n > 4096)
    {
        return Err(bad("document assembly table budget exceeded"));
    }
    if g.instances
        .iter()
        .any(|i| i.owner != DocumentOwnerV2::Model)
    {
        return Err(bad(
            "document assembly requires one-level block occurrences",
        ));
    }
    let objects: BTreeMap<_, _> = g.objects.iter().map(|o| (&o.id, o)).collect();
    let defs: BTreeMap<_, _> = g.definitions.iter().map(|d| (&d.id, d)).collect();
    let materials: BTreeMap<_, _> = g.materials.iter().map(|m| (&m.id, m)).collect();
    let color=|p:&tomo_nurbs::brep::v2::session::session_document::DocumentEffectivePropertiesV2|->CliResult<Option<[u8;3]>>{
        let Some(id)=&p.material else{return Ok(None);};let m=materials.get(id).ok_or_else(||bad("missing effective document material"))?;
        if m.diffuse[3]!=0||m.transparency!=0.||m.plugin_id.is_some()||m.render_material_id.is_some()||m.use_texture_alpha{return Err(bad("document assembly supports opaque native diffuse RGB materials only"));}
        Ok(Some([m.diffuse[0],m.diffuse[1],m.diffuse[2]]))
    };
    let mut rows = Vec::new();
    let mut inventory = AssemblyInventory::default();
    let mut seen = BTreeSet::new();
    for o in objects
        .values()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
    {
        inventory.model_body_count += 1;
        if inventory.model_body_count > MAX_ASSEMBLY_BODIES {
            return Err(bad("document assembly body budget"));
        }
        let DocumentGeometryV2::SessionEntity { id } = &o.geometry else {
            return Err(bad("model object is not bound to native root geometry"));
        };
        if !seen.insert(id) {
            return Err(bad("duplicate model body binding"));
        }
        let body = session.body(id).map_err(|e| bad(&e.to_string()))?;
        let p = session
            .document_effective_properties(&o.id, &[])
            .map_err(|e| bad(&e.to_string()))?;
        if p.visible {
            let color = color(&p)?;
            inventory.authored_material_body_count += usize::from(color.is_some());
            rows.push(DisplayBody {
                body,
                translation: Vec3::zero(),
                color,
            });
        } else {
            inventory.hidden_body_count += 1;
        }
    }
    if session.entities().any(|(id, _)| !seen.contains(id)) {
        return Err(bad("document assembly has unbound native root geometry"));
    }
    let mut instances: Vec<_> = g.instances.iter().collect();
    instances.sort_by(|a, b| a.id.cmp(&b.id));
    for i in instances {
        inventory.model_instance_count += 1;
        if inventory.model_instance_count > MAX_ASSEMBLY_BODIES {
            return Err(bad("document assembly instance budget"));
        }
        let m = &i.metre_transform;
        if m[3] != [0., 0., 0., 1.]
            || (0..3).any(|a| (0..3).any(|b| m[a][b] != if a == b { 1. } else { 0. }))
            || (0..3).any(|a| !m[a][3].is_finite())
        {
            return Err(bad(
                "document assembly supports translation-only block occurrences",
            ));
        }
        let translation = Vec3::new(m[0][3], m[1][3], m[2][3]);
        let def = defs
            .get(&i.definition)
            .ok_or_else(|| bad("missing document block definition"))?;
        for id in &def.members {
            inventory.occurrence_body_count += 1;
            if inventory.model_body_count + inventory.occurrence_body_count > MAX_ASSEMBLY_BODIES {
                return Err(bad("document assembly body budget"));
            }
            let o = objects
                .get(id)
                .ok_or_else(|| bad("unresolved block definition member"))?;
            if o.owner != (DocumentOwnerV2::Definition { id: def.id.clone() }) {
                return Err(bad("mismatched definition member owner"));
            }
            let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
                return Err(bad("block member lacks native definition geometry"));
            };
            let body = entity
                .body()
                .ok_or_else(|| bad("document assembly requires native bodies"))?;
            let p = session
                .document_effective_properties(&o.id, std::slice::from_ref(&i.id))
                .map_err(|e| bad(&e.to_string()))?;
            if p.visible {
                let color = color(&p)?;
                inventory.authored_material_body_count += usize::from(color.is_some());
                rows.push(DisplayBody {
                    body,
                    translation,
                    color,
                });
            } else {
                inventory.hidden_body_count += 1;
            }
        }
    }
    let display = display_rows(&rows, options.chord_tolerance, MAX_ASSEMBLY_BODIES)?;
    Ok((render_display(display, options, n)?, inventory))
}
