//! Revision-bound, committed display index/page reads, separate from preview leases.
use super::{display,document_graph::document_graph_metadata,json,Value};
use std::collections::{BTreeMap,BTreeSet};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2,KernelEntityV2},
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2,DocumentIdV2,DocumentOwnerV2},
    spatial_bounds::entity_bounds,
};

fn kind(entity:&KernelEntityV2)->&'static str {
    match entity {KernelEntityV2::Body{..}=>"body",KernelEntityV2::Curve{..}=>"curve",KernelEntityV2::Point{..}=>"point"}
}

/// This metadata is derived from committed geometry support, never its display
/// mesh. Null bounds mean unknown: the client must request and retain them.
/// Definition-member bounds are in their own definition-local metre frame;
/// graph instance transforms identify the actual placement and hierarchy.
pub(super) fn index(session:&KernelSessionV2)->Result<Value,&'static str> {
    let roots:Vec<_>=session.entities().map(|(id,entity)|json!({"entityId":id,"kind":kind(entity),"bounds":entity_bounds(entity)})).collect();
    let (undo_depth,redo_depth)=session.history_depths();
    let mut result=json!({"op":"read_display_index","roots":roots,"definitionMembers":[],
        "rootBoundsFrame":"session_world_metres","definitionBoundsFrame":"definition_local_metres",
        "undoDepth":undo_depth,"redoDepth":redo_depth});
    if let Some(graph)=session.document_graph(){
        let mut members=Vec::new();
        for object in &graph.objects {
            if let DocumentGeometryV2::DefinitionEntity{entity}= &object.geometry {
                let DocumentOwnerV2::Definition{id:definition_id}=&object.owner else{return Err("Definition entity has no definition owner");};
                members.push(json!({"objectId":object.id,"definitionId":definition_id,"entityId":entity.id(),
                    "kind":kind(entity),"bounds":entity_bounds(entity)}));
            }
        }
        result["definitionMembers"]=json!(members);
        result["documentGraph"]=document_graph_metadata(graph);
        if let Some(rows)=session.ifc_assignments(){result["documentGraph"]["ifc"]=json!(rows.values().collect::<Vec<_>>());}
    }
    Ok(result)
}

/// Only the requested committed root and definition object IDs are projected.
/// Root IDs cannot resolve a definition member and a definition object cannot
/// silently become an interactive root. Exact display() is shared with full read.
pub(super) fn page(session:&KernelSessionV2,tolerance:f64,roots:&[EntityIdV2],definitions:&[DocumentIdV2])->Result<Value,String>{
    let mut root_seen=BTreeSet::new();let mut views=Vec::new();
    for id in roots {
        if !root_seen.insert(id){continue;}
        let entity=session.entity(id).ok_or_else(||format!("Unknown committed root entity: {}",id.0))?;
        views.push(display(id,entity,tolerance));
    }
    let mut definition_views=Vec::new();let mut definition_seen=BTreeSet::new();
    if !definitions.is_empty(){
        let graph=session.document_graph().ok_or("Document has no definition graph")?;
        let objects:BTreeMap<_,_>=graph.objects.iter().map(|o|(&o.id,o)).collect();
        for id in definitions {
            if !definition_seen.insert(id){continue;}
            let object=objects.get(id).ok_or_else(||format!("Unknown definition object: {}",id.0))?;
            let (DocumentGeometryV2::DefinitionEntity{entity},DocumentOwnerV2::Definition{id:definition_id})=(&object.geometry,&object.owner)
                else{return Err(format!("Object {} is not a definition member",id.0));};
            let entity_id=entity.id();
            definition_views.push(json!({"objectId":object.id,"definitionId":definition_id,"view":display(&entity_id,entity,tolerance)}));
        }
    }
    let (undo_depth,redo_depth)=session.history_depths();
    Ok(json!({"op":"read_display_page","undoDepth":undo_depth,"redoDepth":redo_depth,"views":views,"definitionViews":definition_views}))
}

#[cfg(test)]
mod tests {
    use super::super::{json, run_session_command_v2, KernelDocumentRegistryV2, Value};

    fn call(registry: &mut KernelDocumentRegistryV2, request: Value) -> Value {
        serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap()
    }

    #[test]
    fn committed_index_and_page_match_full_native_read_without_history_changes() {
        let mut registry=KernelDocumentRegistryV2::default();
        let doc="native-display-pages";
        assert_eq!(call(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"open"}))["ok"],true);
        let source=include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm").as_slice();
        let imported=call(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"execute","expectedRevision":0,
            "command":{"type":"import_3dm_document","bytes":source}}));
        assert_eq!(imported["revision"],1,"{imported}");
        let checkpoint=json!({"protocolVersion":2,"documentId":doc,"op":"checkpoint","expectedRevision":1});
        let before=call(&mut registry,checkpoint.clone());
        let index_request=json!({"protocolVersion":2,"documentId":doc,"op":"read_display_index","expectedRevision":1});
        let index=call(&mut registry,index_request.clone());
        assert_eq!(index["ok"],true,"{index}");
        let roots=index["result"]["roots"].as_array().unwrap();
        let definitions=index["result"]["definitionMembers"].as_array().unwrap();
        let graph=&index["result"]["documentGraph"];
        assert_eq!(roots.len(),4);assert_eq!(definitions.len(),1);assert_eq!(graph["instances"].as_array().unwrap().len(),2);
        assert!(graph.get("definitionViews").is_none());
        assert!(index["result"].get("views").is_none());
        assert!(roots.iter().chain(definitions).all(|row|row.get("bounds").is_some()&&row.get("display").is_none()));
        assert!(roots.iter().chain(definitions).any(|row|row["bounds"].is_object()));
        let root_id=roots[0]["entityId"].clone();let definition_object_id=definitions[0]["objectId"].clone();
        let page_request=json!({"protocolVersion":2,"documentId":doc,"op":"read_display_page","expectedRevision":1,
            "chordTolerance":0.001,"entityIds":[root_id],"definitionObjectIds":[definition_object_id]});
        let page=call(&mut registry,page_request.clone());assert_eq!(page["ok"],true,"{page}");
        assert_eq!(page["result"]["views"].as_array().unwrap().len(),1);
        assert_eq!(page["result"]["definitionViews"].as_array().unwrap().len(),1);
        // Each emitted row is byte-semantically identical to the committed full read,
        // including the exact topology and face/edge identities.
        let full=call(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"read","expectedRevision":1,"chordTolerance":0.001}));
        let full_result=&full["result"];
        let expected=full_result["views"].as_array().unwrap().iter().find(|v|v["entityId"]==root_id).unwrap();
        assert_eq!(&page["result"]["views"][0],expected);
        assert_eq!(page["result"]["definitionViews"],full_result["documentGraph"]["definitionViews"]);
        let mut full_graph=full_result["documentGraph"].clone();full_graph.as_object_mut().unwrap().remove("definitionViews");
        assert_eq!(graph,&full_graph);
        let mut stale=page_request.clone();stale["expectedRevision"]=json!(0);
        assert_eq!(call(&mut registry,stale)["error"]["code"],"staleRevision");
        let mut wrong_member=page_request.clone();wrong_member["definitionObjectIds"]=json!(["00000000-0000-4000-8000-000000000001"]);
        assert_eq!(call(&mut registry,wrong_member)["ok"],false);
        assert_eq!(call(&mut registry,index_request),index);
        assert_eq!(call(&mut registry,checkpoint),before);
    }
}


#[cfg(test)]
#[test]
#[ignore = "requires an operator-owned generic native checkpoint"]
fn actual_committed_display_page_archive() {
    use super::{run_session_command_v2,KernelDocumentRegistryV2};
    use std::time::Instant;
    use tomo_nurbs::brep::v2::spatial_bounds::WorldAabb;
    let path=std::env::var_os("TOMO_DISPLAY_PAGE_CP").expect("generic native checkpoint path");
    let doc="actual-native-display-paging";
    let mut registry=KernelDocumentRegistryV2::default();
    let load=Instant::now();
    let archive=std::fs::read_to_string(&path).unwrap();let archive_bytes=archive.len();
    let request=json!({"protocolVersion":2,"documentId":doc,"op":"stage_open","archive":archive}).to_string();
    let opened:Value=serde_json::from_str(&run_session_command_v2(&mut registry,&request)).unwrap();drop(request);
    assert_eq!(opened["ok"],true,"{opened}");let rev=opened["revision"].as_u64().unwrap();let load_s=load.elapsed().as_secs_f64();
    let index_timer=Instant::now();
    let index_text=run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":doc,"op":"read_display_index","expectedRevision":rev}).to_string());
    let index_s=index_timer.elapsed().as_secs_f64();
    let index:Value=serde_json::from_str(&index_text).unwrap();assert_eq!(index["ok"],true);
    let roots=index["result"]["roots"].as_array().unwrap();assert!(roots.len()>256);
    let bounds=|row:&Value|serde_json::from_value::<WorldAabb>(row["bounds"].clone()).ok();
    let seed=roots.iter().find_map(bounds).expect("at least one certified bound");
    let center=std::array::from_fn::<_,3,_>(|i|(seed.min[i]+seed.max[i])*0.5);
    let region=WorldAabb{min:center.map(|v|v-8.),max:center.map(|v|v+8.)};
    // Unknown bounds are always requested, never dropped by spatial selection.
    let entity_ids:Vec<_>=roots.iter().filter(|row|bounds(row).is_none_or(|b|b.intersects(&region))).map(|row|row["entityId"].clone()).collect();
    let unknown=roots.iter().filter(|row|bounds(row).is_none()).count();
    assert!(!entity_ids.is_empty());
    let page_timer=Instant::now();
    let page_text=run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":doc,"op":"read_display_page","expectedRevision":rev,
        "chordTolerance":0.001,"entityIds":entity_ids,"definitionObjectIds":[]}).to_string());
    let page_s=page_timer.elapsed().as_secs_f64();let page:Value=serde_json::from_str(&page_text).unwrap();assert_eq!(page["ok"],true);
    let visible=page["result"]["views"].as_array().unwrap();assert_eq!(visible.len(),entity_ids.len());
    // Only after metadata + visible page, request the ordinary full committed
    // view for equality and native wire-size/time comparison.
    let full_timer=Instant::now();
    let full_text=run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":doc,"op":"read","expectedRevision":rev,"chordTolerance":0.001}).to_string());
    let full_s=full_timer.elapsed().as_secs_f64();let full:Value=serde_json::from_str(&full_text).unwrap();assert_eq!(full["ok"],true);
    let full_views=full["result"]["views"].as_array().unwrap();assert_eq!(full_views.len(),roots.len());
    let full_by_id:BTreeMap<_,_>=full_views.iter().map(|v|(v["entityId"].as_str().unwrap(),v)).collect();
    assert!(visible.iter().all(|v|full_by_id.get(v["entityId"].as_str().unwrap()).is_some_and(|other|*other==v)));
    assert_eq!(index["revision"],full["revision"]);assert_eq!(page["revision"],full["revision"]);
    assert_eq!(index["result"]["undoDepth"],full["result"]["undoDepth"]);assert_eq!(page["result"]["redoDepth"],full["result"]["redoDepth"]);
    println!("native display archive={} roots={} unknown={} page={} revision={} stage_open_s={:.3} index_bytes={} index_s={:.3} page_bytes={} page_s={:.3} full_bytes={} full_s={:.3} exact_page_equal=true",archive_bytes,roots.len(),unknown,visible.len(),rev,load_s,index_text.len(),index_s,page_text.len(),page_s,full_text.len(),full_s);
}
