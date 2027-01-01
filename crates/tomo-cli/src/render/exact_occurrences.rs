//! Read-only display of bounded native block occurrences. No BRep edits.
use super::{DEFAULT_ASSEMBLY_BATCH_BODIES, MAX_RENDER_ASSEMBLY_BODIES};
use super::occurrence_transform::{OccurrenceTransform, translation_only};
use super::{Diffuse, DisplayBody, ExactRaster, ExactRasterOptions, bad, pixels, stream};
use crate::scene::CliResult;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::session::{
    KernelSessionV2,
    session_document::{
        DocumentDefinitionV2, DocumentGeometryV2, DocumentIdV2, DocumentInstanceV2,
        DocumentObjectV2, DocumentOwnerV2, DocumentSourceOmissionV2,
    },
};
#[derive(Debug, Default, Serialize)]
pub(crate) struct AssemblyInventory {
    pub model_body_count: usize,
    pub model_instance_count: usize,
    pub occurrence_body_count: usize,
    #[serde(skip_serializing_if = "zero_count")]
    pub affine_occurrence_body_count: usize,
    pub hidden_body_count: usize,
    pub authored_material_body_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compatibility_empty_history_bytes: Option<u64>,
}
fn zero_count(n: &usize) -> bool { *n == 0 }
// The renderer observes only effective visibility and diffuse material color.
// Cache the native resolver's receipt for identical authored appearance
// signatures; IDs differ, but layer, mode, material source and material IDs,
// including the complete ordered occurrence path, determine these two fields.
// Owner/identity remain certified by the actual native graph and leaf query.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct AppearanceKey {
    layer: DocumentIdV2,
    mode: u8,
    source: u8,
    material: Option<DocumentIdV2>,
}
impl AppearanceKey {
    fn object(o: &DocumentObjectV2) -> Self {
        Self {
            layer: o.layer.clone(),
            mode: o.mode as u8,
            source: o.material_source as u8,
            material: o.material.clone(),
        }
    }
    fn instance(i: &DocumentInstanceV2) -> Self {
        Self {
            layer: i.layer.clone(),
            mode: i.mode as u8,
            source: i.material_source as u8,
            material: i.material.clone(),
        }
    }
}
const MAX_NESTED_OCCURRENCE_WORK: usize = 131_072;
const MAX_ASSEMBLY_TABLE_ROWS: usize = 65_536;

fn compatibility_history(omissions: &[DocumentSourceOmissionV2]) -> CliResult<Option<u64>> {
    match omissions {
        [] => Ok(None),
        // The native reader has already checked table framing. A singleton
        // empty 12-byte History terminator has no omitted model geometry.
        [o] if (o.type_code, o.byte_length) == (0x10000026, 12) => Ok(Some(12)),
        _ => Err(bad("document assembly contains source omissions")),
    }
}
// Charge the full repeated expansion, including hidden/empty branches.
fn count_definition(
    id: &DocumentIdV2,
    defs: &BTreeMap<&DocumentIdV2, &DocumentDefinitionV2>,
    instances: &BTreeMap<&DocumentIdV2, &DocumentInstanceV2>,
    objects: &BTreeMap<&DocumentIdV2, &DocumentObjectV2>,
    memo: &mut BTreeMap<DocumentIdV2, (usize, usize)>,
    depth: usize,
) -> CliResult<(usize, usize)> {
    if depth >= 64 {
        return Err(bad("document assembly occurrence depth budget"));
    }
    if let Some(&counts) = memo.get(id) {
        return Ok(counts);
    }
    let def = defs
        .get(id)
        .ok_or_else(|| bad("missing document block definition"))?;
    let (mut leaves, mut work) = (0usize, 1usize);
    for member in &def.members {
        work = work.saturating_add(1);
        if let Some(i) = instances.get(member) {
            let (n, w) =
                count_definition(&i.definition, defs, instances, objects, memo, depth + 1)?;
            leaves = leaves.saturating_add(n);
            work = work.saturating_add(w);
        } else if objects.contains_key(member) {
            leaves = leaves.saturating_add(1);
        } else {
            return Err(bad("unresolved block definition member"));
        }
        if leaves > MAX_RENDER_ASSEMBLY_BODIES || work > MAX_NESTED_OCCURRENCE_WORK {
            return Err(bad("document assembly occurrence budget"));
        }
    }
    memo.insert(id.clone(), (leaves, work));
    Ok((leaves, work))
}
pub(crate) fn render_document_assembly(
    session: &KernelSessionV2,
    options: ExactRasterOptions,
) -> CliResult<(ExactRaster, AssemblyInventory)> {
    render_document_assembly_with_batch_limit(session, options, DEFAULT_ASSEMBLY_BATCH_BODIES)
}
pub(crate) fn render_document_assembly_with_batch_limit(
    session: &KernelSessionV2,
    options: ExactRasterOptions,
    max_batch_bodies: usize,
) -> CliResult<(ExactRaster, AssemblyInventory)> {
    let n = pixels(options)?;
    let g = session
        .document_graph()
        .ok_or_else(|| bad("native document graph missing"))?;
    let compatibility_empty_history_bytes = compatibility_history(&g.source_omissions)?;
    for (table, n) in [
        ("objects", g.objects.len()),
        ("instances", g.instances.len()),
        ("definitions", g.definitions.len()),
        ("layers", g.layers.len()),
        ("materials", g.materials.len()),
    ] {
        if n > MAX_ASSEMBLY_TABLE_ROWS {
            return Err(bad(&format!(
                "document assembly table budget exceeded: {table}={n} limit={MAX_ASSEMBLY_TABLE_ROWS}"
            )));
        }
    }
    let nested = g
        .instances
        .iter()
        .any(|i| i.owner != DocumentOwnerV2::Model);
    let objects: BTreeMap<_, _> = g.objects.iter().map(|o| (&o.id, o)).collect();
    let defs: BTreeMap<_, _> = g.definitions.iter().map(|d| (&d.id, d)).collect();
    let materials: BTreeMap<_, _> = g.materials.iter().map(|m| (&m.id, m)).collect();
    let color=|p:&tomo_nurbs::brep::v2::session::session_document::DocumentEffectivePropertiesV2|->CliResult<Option<Diffuse>>{
        let Some(id)=&p.material else{return Ok(None);};let m=materials.get(id).ok_or_else(||bad("missing effective document material"))?;
        if m.plugin_id.is_some()||m.render_material_id.is_some()||m.use_texture_alpha{return Err(bad("document assembly supports native diffuse materials without external render or texture alpha"));}
        // Match the native viewport: explicit material transparency is the
        // authored opacity source, not an opaque fallback.
        Ok(Some(Diffuse{rgb:[m.diffuse[0],m.diffuse[1],m.diffuse[2]],opacity:1.-m.transparency}))
    };
    let mut appearance_cache = BTreeMap::<Vec<AppearanceKey>, (bool, Option<Diffuse>)>::new();
    let mut appearance = |object: &DocumentIdV2,
                          path: &[DocumentIdV2],
                          signature: Vec<AppearanceKey>|
     -> CliResult<(bool, Option<Diffuse>)> {
        if let Some(&receipt) = appearance_cache.get(&signature) {
            return Ok(receipt);
        }
        let p = session
            .document_effective_properties(object, path)
            .map_err(|e| bad(&e.to_string()))?;
        let receipt = (p.visible, if p.visible { color(&p)? } else { None });
        appearance_cache.insert(signature, receipt);
        Ok(receipt)
    };
    let mut rows = Vec::new();
    let mut inventory = AssemblyInventory {
        compatibility_empty_history_bytes,
        ..AssemblyInventory::default()
    };
    let mut seen = BTreeSet::new();
    for o in objects
        .values()
        .filter(|o| o.owner == DocumentOwnerV2::Model)
    {
        inventory.model_body_count += 1;
        if inventory.model_body_count > MAX_RENDER_ASSEMBLY_BODIES {
            return Err(bad("document assembly body budget"));
        }
        let DocumentGeometryV2::SessionEntity { id } = &o.geometry else {
            return Err(bad("model object is not bound to native root geometry"));
        };
        if !seen.insert(id) {
            return Err(bad("duplicate model body binding"));
        }
        let body = session.body(id).map_err(|e| bad(&e.to_string()))?;
        let (visible, color) = appearance(&o.id, &[], vec![AppearanceKey::object(o)])?;
        if visible {
            inventory.authored_material_body_count += usize::from(color.is_some());
            rows.push(DisplayBody {
                body,
                translation: Vec3::zero(),
                transform: None,
                color,
            });
        } else {
            inventory.hidden_body_count += 1;
        }
    }
    if session.entities().any(|(id, _)| !seen.contains(id)) {
        return Err(bad("document assembly has unbound native root geometry"));
    }
    if nested || g.instances.iter().any(|i| !translation_only(&i.metre_transform)) {
        let im: BTreeMap<_, _> = g.instances.iter().map(|i| (&i.id, i)).collect();
        let mut roots: Vec<_> = g
            .instances
            .iter()
            .filter(|i| i.owner == DocumentOwnerV2::Model)
            .collect();
        roots.sort_by(|a, b| a.id.cmp(&b.id));
        inventory.model_instance_count = roots.len();
        if roots.len() > MAX_RENDER_ASSEMBLY_BODIES {
            return Err(bad("document assembly instance budget"));
        }
        let mut stats = BTreeMap::new();
        let (mut total, mut work) = (inventory.model_body_count, 0usize);
        for root in &roots {
            let (n, w) = count_definition(&root.definition, &defs, &im, &objects, &mut stats, 0)?;
            total = total.saturating_add(n);
            work = work.saturating_add(w);
            if total > MAX_RENDER_ASSEMBLY_BODIES || work > MAX_NESTED_OCCURRENCE_WORK {
                return Err(bad("document assembly occurrence budget"));
            }
        }
        let expected_total = total - inventory.model_body_count;
        let roots_ids = roots.iter().map(|root| root.id.clone()).collect::<Vec<_>>();
        let leaves = if expected_total == 0 {
            Vec::new()
        } else {
            session
                .resolve_document_occurrence_factors_batch(&roots_ids, expected_total)
                .map_err(|e| bad(&e.to_string()))?
        };
        if leaves.len() != expected_total {
            return Err(bad("document occurrence expansion mismatch"));
        }
        let mut leaves = leaves.into_iter();
        for root in roots {
            let expected = stats
                .get(&root.definition)
                .ok_or_else(|| bad("missing occurrence budget"))?
                .0;
            for _ in 0..expected {
                let leaf = leaves
                    .next()
                    .ok_or_else(|| bad("document occurrence expansion mismatch"))?;
                inventory.occurrence_body_count += 1;
                if leaf.root_instance_id != root.id
                    || leaf.instance_path.first() != Some(&root.id)
                    || leaf.definition_path.len() != leaf.instance_path.len()
                    || leaf.instance_metre_transforms.len() != leaf.instance_path.len()
                {
                    return Err(bad("invalid native document occurrence"));
                }
                let o = *objects
                    .get(&leaf.object_id)
                    .ok_or_else(|| bad("unresolved block leaf"))?;
                let did = leaf
                    .definition_path
                    .last()
                    .ok_or_else(|| bad("missing definition path"))?;
                if o.owner != (DocumentOwnerV2::Definition { id: did.clone() }) {
                    return Err(bad("mismatched definition member owner"));
                }
                let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
                    return Err(bad("block member lacks native definition geometry"));
                };
                if entity.id() != leaf.entity_id {
                    return Err(bad("mismatched leaf identity"));
                }
                let body = entity
                    .body()
                    .ok_or_else(|| bad("document assembly requires native bodies"))?;
                let mut signature = leaf
                    .instance_path
                    .iter()
                    .map(|id| {
                        im.get(id)
                            .map(|i| AppearanceKey::instance(i))
                            .ok_or_else(|| bad("missing native occurrence appearance"))
                    })
                    .collect::<CliResult<Vec<_>>>()?;
                signature.push(AppearanceKey::object(o));
                let (visible, color) = appearance(&o.id, &leaf.instance_path, signature)?;
                if visible {
                    inventory.authored_material_body_count += usize::from(color.is_some());
                    // The native factors are in definition coordinates;
                    // display_rows applies the actual body frame first.
                    let factors = &leaf.instance_metre_transforms;
                    let t = OccurrenceTransform::new(factors, leaf.orientation_reversed)?;
                    let (translation, transform) = if factors.iter().all(translation_only) {
                        (t.point(Vec3::zero(), options.chord_tolerance)?, None)
                    } else {
                        inventory.affine_occurrence_body_count += 1;
                        (Vec3::zero(), Some(t))
                    };
                    rows.push(DisplayBody {
                        body, translation, transform, color,
                    });
                } else {
                    inventory.hidden_body_count += 1;
                }
            }
        }
        return Ok((
            stream::render_rows(&rows, options, n, max_batch_bodies)?,
            inventory,
        ));
    }
    let mut instances: Vec<_> = g.instances.iter().collect();
    instances.sort_by(|a, b| a.id.cmp(&b.id));
    for i in instances {
        inventory.model_instance_count += 1;
        if inventory.model_instance_count > MAX_RENDER_ASSEMBLY_BODIES {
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
            if inventory.model_body_count + inventory.occurrence_body_count
                > MAX_RENDER_ASSEMBLY_BODIES
            {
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
            let (visible, color) = appearance(
                &o.id,
                std::slice::from_ref(&i.id),
                vec![AppearanceKey::instance(i), AppearanceKey::object(o)],
            )?;
            if visible {
                inventory.authored_material_body_count += usize::from(color.is_some());
                rows.push(DisplayBody {
                    body,
                    translation,
                    transform: None,
                    color,
                });
            } else {
                inventory.hidden_body_count += 1;
            }
        }
    }
    Ok((
        stream::render_rows(&rows, options, n, max_batch_bodies)?,
        inventory,
    ))
}

#[cfg(test)]
mod history_compatibility_tests {
    use super::*;
    fn row(type_code: u32, byte_length: u64) -> DocumentSourceOmissionV2 {
        DocumentSourceOmissionV2 {
            type_code,
            byte_length,
        }
    }
    #[test]
    fn only_single_empty_history_wrapper_is_read_only_display_compatible() {
        assert_eq!(compatibility_history(&[]).unwrap(), None);
        assert_eq!(
            compatibility_history(&[row(0x10000026, 12)]).unwrap(),
            Some(12)
        );
        for rows in [
            vec![row(0x10000026, 13)],
            vec![row(0x10000017, 12)],
            vec![row(0x10000026, 12), row(0x10000026, 12)],
            vec![row(0x10000026, 12), row(0x10000014, 12)],
        ] {
            assert!(compatibility_history(&rows).is_err());
        }
    }
}
