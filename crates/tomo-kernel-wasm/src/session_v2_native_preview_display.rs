//! Detached native review display. Scope, geometry, and history remain in the
//! exact native lease. Only the read-only tessellation tolerance is adaptive.
//! A flat view array retains the existing host protocol and object identities.
use super::{display, json, EntityIdV2, KernelEntityV2, Value};
use std::collections::BTreeMap;

// The document graph admits this many metadata rows. The native review should
// not be constrained by the much smaller interactive gesture batch limit.
const MAX_NATIVE_REVIEW_ROOTS: usize = 32_768;
const SHARD_ROOTS: usize = 256;
// Array entries include mesh positions, indices, normals and topology IDs.
// A constant allowance per root accommodates ordinary architectural bodies
// while ensuring the maximum display allocation does not grow quadratically.
const ITEMS_PER_ROOT: usize = 384;
// Native stage/definition reads previously allowed this floor.
const MIN_REVIEW_ITEMS: usize = 500_000;
const LOD_RETRIES: usize = 5;

// Detached review geometry never authorizes a committed point pick.
fn preview_display(id: &EntityIdV2, entity: &KernelEntityV2, tolerance: f64) -> Value {
    let mut view = display(id, entity, tolerance);
    if let Some(data) = view["display"].as_object_mut() {
        data.remove("topologyEdgeSnaps");
    }
    view
}

fn display_items(view: &Value) -> usize {
    [
        "positions",
        "normals",
        "indices",
        "edges",
        "triangleFaceIds",
        "edgeSegmentIds",
        "topologyVertices",
    ]
    .into_iter()
    .map(|key| view["display"][key].as_array().map_or(0, Vec::len))
    .fold(0, usize::saturating_add)
}

/// Build a complete bounded native preview, without publishing a partial
/// shard. Keep small previews at their original tolerance when they fit;
/// larger dense shards adapt only their display sampling. Exact entities,
/// vertex/face/edge identities, placements, and occurrences are never edited.
pub fn preview_display_views<'a>(
    entities: impl IntoIterator<Item = (&'a EntityIdV2, &'a KernelEntityV2)>,
    count: usize,
    tolerance: f64,
) -> Result<Vec<Value>, String> {
    if count > MAX_NATIVE_REVIEW_ROOTS {
        return Err("Native staged root count exceeds the document row budget.".into());
    }
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err("Invalid native review chord tolerance.".into());
    }
    // Retain the small-preview allowance. Unused display entries from an
    // earlier shard remain available to later shards; no arbitrary entity
    // cutoff or silent sampling of the root list.
    let allowance = MIN_REVIEW_ITEMS.max(count * ITEMS_PER_ROOT);
    let mut remaining = allowance;
    let mut views = Vec::with_capacity(count);
    let mut entities = entities.into_iter();
    while views.len() < count {
        let shard = entities
            .by_ref()
            .take(SHARD_ROOTS.min(count - views.len()))
            .collect::<Vec<_>>();
        if shard.is_empty() {
            return Err("Native staged root display is missing an entity.".into());
        }
        let later_count = count - views.len() - shard.len();
        // Reserve an allowance for every remaining root. Dense curved
        // geometry can adapt without a bulky early shard starving later ones.
        let shard_allowance = remaining.saturating_sub(later_count * ITEMS_PER_ROOT);
        let mut accepted = None;
        for retry in 0..=LOD_RETRIES {
            let chord = tolerance * (1u32 << retry) as f64;
            let mut items = 0usize;
            let mut projected = Vec::with_capacity(shard.len());
            let mut complete = true;
            for (id, entity) in &shard {
                let mut view = preview_display(id, entity, chord);
                if view["display"]["status"] != "ready" {
                    // A genuine unsupported display remains unavailable; a
                    // tessellation rejection may be resolved at coarser LOD.
                    if matches!(view["display"]["code"].as_str(), Some(
                        "tessellationRejected" | "nurbsDisplayUnrepresentable" | "conicDisplayUnrepresentable"
                    )) {
                        complete = false;
                        break;
                    }
                    return Err("Native staged root display unavailable.".into());
                }
                items = items.saturating_add(display_items(&view));
                if items > shard_allowance {
                    complete = false;
                    break;
                }
                if retry > 0 {
                    view["previewSampling"] = json!({"mode":"coarser_tessellation","chordTolerance":chord});
                }
                projected.push(view);
            }
            if complete {
                accepted = Some((projected, items));
                break;
            }
        }
        let (projected, items) = match accepted {
            Some(result) => result,
            None => sample_dense_shard(&shard, shard_allowance, tolerance)?,
        };
        remaining -= items;
        views.extend(projected);
    }
    if entities.next().is_some() {
        return Err("Native staged root display count differs from the supplied geometry.".into());
    }
    Ok(views)
}


/// Retain existing sampled mesh primitives, never manufacture replacement
/// boxes, topology or geometry. This is a detached, non-pickable review
/// display only. Sibling metadata is intentional: curve display decoders
/// enforce exact field names on the display object itself.
fn sample_dense_shard(
    shard: &[(&EntityIdV2, &KernelEntityV2)],
    allowance: usize,
    tolerance: f64,
) -> Result<(Vec<Value>, usize), String> {
    let mut remaining = allowance;
    let mut views = Vec::with_capacity(shard.len());
    for (index, (id, entity)) in shard.iter().enumerate() {
        let (mut view, chord) = (0..=LOD_RETRIES)
            .rev()
            .find_map(|retry| {
                let chord = tolerance * (1u32 << retry) as f64;
                let view = preview_display(id, entity, chord);
                (view["display"]["status"] == "ready").then_some((view, chord))
            })
            .ok_or_else(|| "Native staged root display unavailable.".to_owned())?;
        let share = remaining / (shard.len() - index);
        let before = display_items(&view);
        if before > share {
            sample_ready_view(&mut view, share)?;
        }
        let after = display_items(&view);
        if after > share {
            return Err("Native staged render primitives exceed the bounded review budget.".into());
        }
        view["previewSampling"] = json!({
            "mode":if before>after {"sampled_render_primitives"} else {"coarser_tessellation"},
            "chordTolerance":chord,"originalItems":before,"retainedItems":after,
            "exactGeometryChanged":false
        });
        remaining -= after;
        views.push(view);
    }
    Ok((views, allowance - remaining))
}

fn evenly_spaced(count: usize, keep: usize) -> Vec<usize> {
    let keep = keep.min(count);
    match keep {
        0 => Vec::new(),
        1 => vec![0],
        _ => (0..keep).map(|i| i * (count-1) / (keep-1)).collect(),
    }
}

fn packed(point: &Value) -> Option<[f32; 3]> {
    Some([point[0].as_f64()? as f32, point[1].as_f64()? as f32, point[2].as_f64()? as f32])
}

fn sample_ready_view(view: &mut Value, budget: usize) -> Result<(), String> {
    let invalid = || "Native display primitive sampling unavailable.".to_owned();
    let data = &mut view["display"];
    match data["kind"].as_str() {
        Some("point") => Ok(()),
        Some("curve") => {
            let positions = data["positions"].as_array().ok_or_else(invalid)?;
            if positions.len() <= budget { return Ok(()); }
            if budget < 3 || positions.len() < 2 { return Err(invalid()); }
            let mut result: Vec<Value> = Vec::new();
            for i in evenly_spaced(positions.len(), budget) {
                let p = &positions[i];
                if result.last().is_some_and(|q| packed(q)==packed(p)) {
                    // Keep the true endpoint even if it rounds to the
                    // preceding retained point. Other duplicates are skipped.
                    if i == positions.len()-1 && result.len()>1 {
                        *result.last_mut().unwrap() = p.clone();
                    }
                } else {
                    result.push(p.clone());
                }
            }
            if result.len()<2 {
                let start=positions.first().ok_or_else(invalid)?;
                let end=positions.last().ok_or_else(invalid)?;
                let distinct=positions.iter().find(|p|packed(p)!=packed(start)).ok_or_else(invalid)?;
                result=vec![start.clone(),distinct.clone()];
                if packed(distinct)!=packed(end){ result.push(end.clone()); }
                else { *result.last_mut().unwrap()=end.clone(); }
            }
            data["positions"]=json!(result);
            Ok(())
        }
        Some("body") => {
            let pos=data["positions"].as_array().ok_or_else(invalid)?;
            let norms=data["normals"].as_array().ok_or_else(invalid)?;
            let indices=data["indices"].as_array().ok_or_else(invalid)?;
            let faces=data["triangleFaceIds"].as_array().ok_or_else(invalid)?;
            let edges=data["edges"].as_array().ok_or_else(invalid)?;
            let edge_ids=data["edgeSegmentIds"].as_array().ok_or_else(invalid)?;
            let topo=data["topologyVertices"].as_array().ok_or_else(invalid)?;
            if pos.len()!=norms.len()||indices.len()!=faces.len()*3||edges.len()!=edge_ids.len()*2||faces.is_empty() {
                return Err(invalid());
            }
            // SubD's explicit control cage is part of the existing wire
            // contract: never reduce its count or rewrite cage topology.
            let topo_keep=if data["bodyClass"]=="subd" {topo.len()} else {topo.len().min(budget/10)};
            let edge_keep=edge_ids.len().min((budget/5)/3);
            let tri_keep=faces.len().min(budget.saturating_sub(topo_keep+3*edge_keep)/10);
            if tri_keep==0 { return Err(invalid()); }
            let mut remap=BTreeMap::<usize,usize>::new();
            let (mut p,mut n,mut ix,mut f)=(Vec::new(),Vec::new(),Vec::new(),Vec::new());
            for tri in evenly_spaced(faces.len(),tri_keep) {
                for old in &indices[tri*3..tri*3+3] {
                    let old=old.as_u64().and_then(|i|usize::try_from(i).ok()).filter(|&i|i<pos.len()).ok_or_else(invalid)?;
                    let new=*remap.entry(old).or_insert_with(||{
                        let next=p.len();
                        p.push(pos[old].clone());n.push(norms[old].clone());next
                    });
                    ix.push(new);
                }
                f.push(faces[tri].clone());
            }
            let mut edge_rows=Vec::new();let mut edge_owners=Vec::new();
            for i in evenly_spaced(edge_ids.len(),edge_keep) {
                edge_rows.extend_from_slice(&edges[2*i..2*i+2]);
                edge_owners.push(edge_ids[i].clone());
            }
            let topology=evenly_spaced(topo.len(),topo_keep).into_iter().map(|i|topo[i].clone()).collect::<Vec<_>>();
            data["positions"]=json!(p);data["normals"]=json!(n);data["indices"]=json!(ix);
            data["triangleFaceIds"]=json!(f);data["edges"]=json!(edge_rows);
            data["edgeSegmentIds"]=json!(edge_owners);data["topologyVertices"]=json!(topology);
            Ok(())
        }
        _ => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::{primitives::create_box, BodyId, Curve3D, RigidPlacement};
    use tomo_geom::Plane;

    #[test]
    fn dense_preview_samples_actual_triangles_edges_and_conic_points() {
        let body=create_box(BodyId("sample-box".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),10.,5.,3.).unwrap();
        let entity=KernelEntityV2::Body{body};
        let original=display(&entity.id(), &entity, 0.001);
        let mut sample=original.clone();
        sample_ready_view(&mut sample,64).unwrap();
        assert!(display_items(&sample)<=64);
        let data=&sample["display"];let full=&original["display"];
        assert_eq!(data["placement"],full["placement"]);
        let pos=data["positions"].as_array().unwrap();
        let indices=data["indices"].as_array().unwrap();
        for (tri,face) in indices.chunks_exact(3).zip(data["triangleFaceIds"].as_array().unwrap()) {
            let points=tri.iter().map(|i| &pos[i.as_u64().unwrap() as usize]).collect::<Vec<_>>();
            assert!(full["indices"].as_array().unwrap().chunks_exact(3).zip(full["triangleFaceIds"].as_array().unwrap()).any(|(old,id)|
                id==face&&old.iter().enumerate().all(|(i,index)|&full["positions"][index.as_u64().unwrap() as usize]==points[i])));
        }
        assert!(!indices.is_empty());
        assert_eq!(data["edges"].as_array().unwrap().len(),2*data["edgeSegmentIds"].as_array().unwrap().len());
        let source=KernelEntityV2::Curve{id:EntityIdV2("circle-preview".into()),curve:Curve3D::Circle{frame:Plane::xy(),radius:10.}};
        let original=display(&source.id(),&source,0.001);
        let mut reduced=original.clone();
        sample_ready_view(&mut reduced,8).unwrap();
        let points=reduced["display"]["positions"].as_array().unwrap();
        let original_points=original["display"]["positions"].as_array().unwrap();
        assert!(original_points.len()>8);
        assert_eq!(points.len(),8);
        assert_eq!(points.first(),original_points.first());
        assert_eq!(points.last(),original_points.last());
        assert!(points.iter().all(|p| original_points.contains(p)));
        assert_eq!(reduced["entityId"],original["entityId"]);
    }
}
