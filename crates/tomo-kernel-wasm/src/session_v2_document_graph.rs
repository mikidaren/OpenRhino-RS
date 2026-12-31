//! Derived static native-document display. Definition members never become
//! session entities or ordinary body/edge picks; each definition is reused.
use super::{display, json, preview_display_views, Value};
use tomo_nurbs::brep::v2::session_document::{
    DocumentGeometryV2, DocumentGraphV2, DocumentObjectV2, DocumentOwnerV2,
};

// Match native DocumentGraphV2 row and membership budgets independently.
// Grouping an occurrence must not charge it twice against the row budget.
const MAX_METADATA_ROWS: usize = 32_768;
const MAX_MEMBERSHIP_LINKS: usize = 131_072;
const MAX_SOURCE_OMISSIONS: usize = 4_096;
// Count unique definition members, not repeated occurrences. Real authored
// models may have hundreds of distinct native B-Rep components.
const MAX_DEFINITION_VIEWS: usize = 4_096;
const MIN_DISPLAY_ITEMS: usize = 500_000;
// Keep every ordinary display at its requested tolerance, even when the
// authored model uses many different definition members. This is an aggregate
// bound on derived display entries, not an edge/face decimation budget.
const DISPLAY_ITEMS_PER_MEMBER: usize = 384;

fn budget() -> Value {
    json!({"status":"unavailable","code":"documentGraphDisplayBudget"})
}

pub(super) fn document_graph_display(graph: &DocumentGraphV2, tolerance: f64) -> Value {
    document_graph_display_impl(graph, tolerance, false)
}

/// Agent stages and append reviews use a complete, count-scaled native
/// definition projection; ordinary document reads retain full pick detail.
pub(super) fn agent_document_graph_display(graph: &DocumentGraphV2, tolerance: f64) -> Value {
    document_graph_display_impl(graph, tolerance, true)
}

fn document_graph_display_impl(graph: &DocumentGraphV2, tolerance: f64, agent_review: bool) -> Value {
    let rows = graph.layers.len() + graph.materials.len() + graph.groups.len()
        + graph.definitions.len() + graph.objects.len() + graph.instances.len();
    let links = graph.groups.iter().map(|x| x.members.len())
        .chain(graph.definitions.iter().map(|x| x.members.len()))
        .fold(0usize, usize::saturating_add);
    let members=graph.objects.iter()
        .filter(|x| matches!(x.geometry, DocumentGeometryV2::DefinitionEntity { .. }))
        .count();
    if rows > MAX_METADATA_ROWS || links > MAX_MEMBERSHIP_LINKS
        || graph.source_omissions.len() > MAX_SOURCE_OMISSIONS
        || members > MAX_DEFINITION_VIEWS { return budget(); }

    // Definition geometry is projected once per member, never expanded once
    // per occurrence. Native entity IDs remain the authoritative projection.
    let agent_views = if agent_review {
        let entities = graph.objects.iter().filter_map(|object| match &object.geometry {
            DocumentGeometryV2::DefinitionEntity { entity } => Some((entity.id(), entity.as_ref())),
            DocumentGeometryV2::SessionEntity { .. } => None,
        }).collect::<Vec<_>>();
        match preview_display_views(entities.iter().map(|(id, entity)| (id, *entity)), members, tolerance) {
            Ok(views) => Some(views.into_iter()),
            Err(_) => return budget(),
        }
    } else { None };
    let mut agent_views = agent_views;
    let ordinary_display_budget = MIN_DISPLAY_ITEMS.max(members * DISPLAY_ITEMS_PER_MEMBER);
    let mut objects=Vec::with_capacity(graph.objects.len());
    let mut definitions=Vec::with_capacity(members);
    let mut items=0usize;
    for object in &graph.objects {
        let entity_id=match &object.geometry {
            DocumentGeometryV2::SessionEntity { id } => id.clone(),
            DocumentGeometryV2::DefinitionEntity { entity } => {
                let DocumentOwnerV2::Definition { id: definition_id } = &object.owner else {
                    return json!({"status":"unavailable","code":"invalidDocumentGraphProjection"});
                };
                let entity_id=entity.id();
                let view=if let Some(views)=agent_views.as_mut() {
                    let Some(view)=views.next() else { return budget(); };
                    view
                } else { display(&entity_id,entity,tolerance) };
                for key in ["positions","normals","indices","edges","triangleFaceIds","edgeSegmentIds","topologyVertices"] {
                    items=items.saturating_add(view["display"][key].as_array().map_or(0, Vec::len));
                }
                if !agent_review && items > ordinary_display_budget { return budget(); }
                let mut row=json!({"objectId":object.id,"definitionId":definition_id});
                row["view"]=view;
                definitions.push(row);
                entity_id
            }
        };
        objects.push(object_row(object,&entity_id));
    }
    let mut result=metadata_from_rows(graph,objects);
    result["definitionViews"]=json!(definitions);
    result
}

fn object_row(object:&DocumentObjectV2,entity_id:&tomo_nurbs::brep::v2::command::EntityIdV2)->Value {
    json!({"id":object.id,"name":object.name,"owner":object.owner,"mode":object.mode,
        "layer":object.layer,"material":object.material,"material_source":object.material_source,"entityId":entity_id})
}

fn metadata_from_rows(graph:&DocumentGraphV2,objects:Vec<Value>)->Value {
    json!({"status":"ready","unitSystem":graph.unit_system,
        "metresPerUnit":graph.metres_per_unit,"sourceOmissions":graph.source_omissions,
        "layers":graph.layers,"materials":graph.materials,"groups":graph.groups,
        "definitions":graph.definitions,"objects":objects,"instances":graph.instances})
}

/// Graph metadata deliberately does not project or tessellate definition members.
/// The caller uses the distinct display-index protocol, not a partial full read.
pub(super) fn document_graph_metadata(graph:&DocumentGraphV2)->Value {
    let objects=graph.objects.iter().map(|object|{
        let id=match &object.geometry {
            DocumentGeometryV2::SessionEntity{id}=>id.clone(),
            DocumentGeometryV2::DefinitionEntity{entity}=>entity.id(),
        };
        object_row(object,&id)
    }).collect();
    metadata_from_rows(graph,objects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

    #[test]
    fn large_regular_native_definition_views_keep_unique_body_identity() {
        use tomo_geom::{Plane, Vec3};
        use tomo_nurbs::brep::v2::{
            command::KernelEntityV2, primitives::create_box,
            session::KernelSessionV2, session_document::*,
            BodyId, RigidPlacement,
        };
        // Real generic distinct box members, not repeated views of one entity;
        // a substantial display read must preserve unique source object identity.
        const COUNT:usize=4_096;
        let id=|n| DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"));
        let layer=id(1);let def=id(2);let instance=id(3);
        let mut g=DocumentGraphV2{
            schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,
            source_omissions:vec![],layers:vec![DocumentLayerV2{id:layer.clone(),name:"Regular".into(),
                parent:None,material:None,color:[0;4],plot_color:[0;4],plot_weight_mm:0.,visible:true,locked:false,expanded:true}],
            materials:vec![],groups:vec![],definitions:vec![],objects:vec![],instances:vec![],
        };
        let mut members=Vec::new();
        for i in 0..COUNT{
            let object=id(i+10);members.push(object.clone());
            let plane=Plane{origin:Vec3::new((i%48) as f64*2.,(i/48) as f64*2.,0.),..Plane::xy()};
            let body=create_box(BodyId(format!("regular-member-{i}")),RigidPlacement::try_from(plane).unwrap(),1.,1.,1.).unwrap();
            g.objects.push(DocumentObjectV2{id:object,name:format!("Member {i}"),owner:DocumentOwnerV2::Definition{id:def.clone()},
                mode:DocumentObjectModeV2::DefinitionMember,layer:layer.clone(),material:None,
                material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::DefinitionEntity{entity:KernelEntityV2::Body{body}.into()}});
        }
        g.definitions.push(DocumentDefinitionV2{id:def.clone(),name:"Regular members".into(),description:String::new(),
            url:String::new(),url_tag:String::new(),units:0,metres_per_unit:1.,custom_unit_name:String::new(),members});
        let identity=[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
        g.instances.push(DocumentInstanceV2{id:instance,name:"Regular assembly".into(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
            definition:def,layer,material:None,material_source:DocumentMaterialSourceV2::Layer,native_transform:identity,metre_transform:identity});
        let mut s=KernelSessionV2::new("large-regular-display").unwrap();
        s.import_document_atomic_at(0,g,vec![]).unwrap();
        let before=s.revision();
        let display=document_graph_display(s.document_graph().unwrap(),0.001);
        assert_eq!(display["status"],"ready","{}",display["code"]);
        let views=display["definitionViews"].as_array().unwrap();
        assert_eq!(views.len(),COUNT);
        assert_eq!(display["instances"].as_array().unwrap().len(),1);
        let mut actual=std::collections::BTreeSet::new();
        let mut items=0usize;
        for view in views {
            assert_eq!(view["view"]["display"]["status"],"ready");
            assert!(actual.insert(view["view"]["entityId"].as_str().unwrap()));
            for key in ["positions","normals","indices","edges","triangleFaceIds","edgeSegmentIds","topologyVertices"] {
                items+=view["view"]["display"][key].as_array().map_or(0,Vec::len);
            }
        }
        assert!(items>MIN_DISPLAY_ITEMS, "fixture must exercise the scaled aggregate budget");
        assert_eq!(s.revision(),before);
        println!("regular native definition views={COUNT} display_items={items}");
    }
    #[test]
    fn grouped_buildings_project_every_native_occurrence_with_shared_views() {
        use tomo_geom::Plane;
        use tomo_nurbs::brep::v2::{
            command::KernelEntityV2, primitives::create_box,
            session::KernelSessionV2, session_document::*,
            BodyId, RigidPlacement,
        };
        let id=|n:usize| DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"));
        for count in [5_000usize, 10_000, 16_384] {
            let layer=id(1);
            let mut g=DocumentGraphV2 {
                schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,
                source_omissions:vec![], layers:vec![DocumentLayerV2{
                    id:layer.clone(),name:"Structure".into(),parent:None,material:None,
                    color:[0;4],plot_color:[0;4],plot_weight_mm:0.,visible:true,locked:false,expanded:true,
                }],
                materials:vec![],groups:vec![],definitions:vec![],objects:vec![],instances:vec![],
            };
            for (i,(name,dims)) in [("Column",[0.4,0.4,3.2]),("Beam",[6.,0.3,0.6]),
                ("Window",[1.5,0.15,1.2]),("Door",[1.,0.15,2.1])].into_iter().enumerate() {
                let def=id(10+i);
                let obj=id(20+i);
                let body=create_box(BodyId(format!("prototype-{i}")),
                    RigidPlacement::try_from(Plane::xy()).unwrap(),dims[0],dims[1],dims[2]).unwrap();
                g.objects.push(DocumentObjectV2{
                    id:obj.clone(),name:name.into(),owner:DocumentOwnerV2::Definition{id:def.clone()},
                    mode:DocumentObjectModeV2::DefinitionMember,layer:layer.clone(),material:None,
                    material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::DefinitionEntity{
                        entity:KernelEntityV2::Body{body}.into()},
                });
                g.definitions.push(DocumentDefinitionV2{
                    id:def,name:name.into(),description:String::new(),url:String::new(),url_tag:String::new(),
                    units:4,metres_per_unit:1.,custom_unit_name:String::new(),members:vec![obj],
                });
            }
            for n in 0..count {
                let transform=[[1.,0.,0.,(n/20) as f64*6.],[0.,1.,0.,(n/5%4) as f64*6.],
                    [0.,0.,1.,(n%5) as f64*3.2],[0.,0.,0.,1.]];
                g.instances.push(DocumentInstanceV2{
                    id:id(100+n),name:format!("Component {n}"),owner:DocumentOwnerV2::Model,
                    mode:DocumentObjectModeV2::Normal,definition:id(10+n%4),layer:layer.clone(),
                    material:None,material_source:DocumentMaterialSourceV2::Layer,
                    native_transform:transform,metre_transform:transform,
                });
            }
            for floor in 0..5 {
                g.groups.push(DocumentGroupV2{id:id(20_000+floor),name:format!("Floor {floor}"),
                    members:(floor..count).step_by(5).map(|n|id(100+n)).collect()});
            }
            let mut s=KernelSessionV2::new("building-source").unwrap();
            s.import_document_atomic_at(0,g.clone(),vec![]).unwrap();
            let archive=s.export_checkpoint_json().unwrap();
            #[cfg(not(target_arch = "wasm32"))]
            if count==16_384 {
                let stage=crate::session_v2::native_review_pin::read_native_agent_progress_viewport(
                    &archive,s.revision(),Some("Floor 0")).unwrap();
                let result=&stage["read"]["result"];
                assert_eq!(result["views"].as_array().unwrap().len(),0);
                assert_eq!(result["documentGraph"]["instances"],json!(g.instances));
                assert_eq!(result["documentGraph"]["groups"],json!(g.groups));
                assert_eq!(result["documentGraph"]["definitionViews"].as_array().unwrap().len(),4);
                assert_eq!(stage["pendingGroupId"],json!(g.groups[0].id));
                assert_eq!(s.export_checkpoint_json().unwrap(),archive);
            }
            let mut registry=KernelDocumentRegistryV2::default();
            let mut call=|request:Value| -> Value {
                serde_json::from_str(&run_session_command_v2(&mut registry,&request.to_string())).unwrap()
            };
            let doc="grouped-building";
            let open=call(json!({"protocolVersion":2,"documentId":doc,"op":"stage_open","archive":archive}));
            assert_eq!(open["ok"],true,"{open}");
            let revision=open["revision"].as_u64().unwrap();
            let read=call(json!({"protocolVersion":2,"documentId":doc,"op":"read",
                "expectedRevision":revision,"chordTolerance":0.001}));
            assert_eq!(read["ok"],true);
            assert_eq!(read["revision"],revision);
            let projection=&read["result"]["documentGraph"];
            assert_eq!(projection["status"],"ready","{}",projection["code"]);
            assert_eq!(projection["instances"],json!(g.instances));
            assert_eq!(projection["groups"],json!(g.groups));
            assert_eq!(projection["definitions"],json!(g.definitions));
            let views=projection["definitionViews"].as_array().unwrap();
            assert_eq!(views.len(),4);
            assert!(views.iter().all(|v|v["view"]["display"]["status"]=="ready"));
            assert_eq!(read["result"]["views"].as_array().unwrap().len(),0);
        }
    }

    #[test]
    fn full_reads_share_definition_views_without_publishing_interactive_members() {
        let mut registry = KernelDocumentRegistryV2::default();
        let mut call = |request:Value| -> Value {
            serde_json::from_str(&run_session_command_v2(&mut registry,&request.to_string())).unwrap()
        };
        let doc="display-graph";
        let full = |rev| json!({"protocolVersion":2,"documentId":doc,"op":"read",
            "expectedRevision":rev,"chordTolerance":0.001});
        assert_eq!(call(json!({"protocolVersion":2,"documentId":doc,"op":"open"}))["ok"],true);
        assert!(call(full(0))["result"].get("documentGraph").is_none());
        let source=include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm").as_slice();
        let import=call(json!({"protocolVersion":2,"documentId":doc,"op":"execute","expectedRevision":0,
            "command":{"type":"import_3dm_document","bytes":source}}));
        assert_eq!(import["revision"],1,"{import}");
        let read = call(full(1));
        let graph = &read["result"]["documentGraph"];
        assert_eq!(graph["status"],"ready");
        assert_eq!(graph["metresPerUnit"],0.001);
        assert_eq!(graph["layers"].as_array().unwrap().len(),2);
        assert_eq!(graph["materials"].as_array().unwrap().len(),1);
        assert_eq!(graph["groups"].as_array().unwrap().len(),1);
        assert_eq!(graph["definitions"].as_array().unwrap().len(),1);
        let definitions=graph["definitionViews"].as_array().unwrap();
        assert_eq!(definitions.len(),1);
        let instances=graph["instances"].as_array().unwrap();
        assert_eq!(instances.len(),2);
        assert_eq!(instances[0]["definition"],definitions[0]["definitionId"]);
        assert_eq!(instances[1]["definition"],definitions[0]["definitionId"]);
        assert_ne!(instances[0]["metre_transform"],instances[1]["metre_transform"]);
        assert_eq!(definitions[0]["view"]["display"]["status"],"ready");
        let views=read["result"]["views"].as_array().unwrap();
        assert_eq!(views.len(),4);
        assert!(views.iter().all(|v| v["entityId"]!=definitions[0]["view"]["entityId"]));
        let mut targeted=full(1);
        targeted["entityId"]=views[0]["entityId"].clone();
        assert!(call(targeted)["result"].get("documentGraph").is_none());
        assert_eq!(call(full(1)),read); // derived read does not write or mint IDs
    }
}

// Operator-supplied native checkpoints stay outside the repository. Exercise
// the actual registry and display projection, never reconstruct the source.
#[cfg(test)]
#[test]
#[ignore = "requires a local native checkpoint with more than 256 embedded views"]
fn actual_large_native_document_display() {
    use crate::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
    use std::time::Instant;
    let path = std::env::var_os("TOMO_LARGE_NATIVE_DISPLAY_CP").expect("checkpoint path");
    let started = Instant::now();
    let archive = std::fs::read_to_string(&path).unwrap();
    let bytes = archive.len();
    let doc = "large-native-display-proof";
    let mut registry = KernelDocumentRegistryV2::default();
    let request = json!({"protocolVersion":2,"documentId":doc,"op":"stage_open","archive":archive}).to_string();
    let request_bytes = request.len();
    let open:Value=serde_json::from_str(&run_session_command_v2(&mut registry,&request)).unwrap();
    drop(request);
    println!("native stage_open bytes={bytes} request_bytes={request_bytes} elapsed={:.3}s reply={open}",started.elapsed().as_secs_f64());
    assert_eq!(open["ok"],true,"{open}");
    let revision=open["revision"].as_u64().unwrap();
    let read_timer=Instant::now();
    let text=run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":doc,"op":"read","expectedRevision":revision,"chordTolerance":0.001}).to_string());
    let reply:Value=serde_json::from_str(&text).unwrap();
    let graph=&reply["result"]["documentGraph"];
    assert_eq!(reply["ok"],true);
    assert_eq!(graph["status"],"ready","{}",graph["code"]);
    let views=graph["definitionViews"].as_array().unwrap();
    assert!(views.len()>256);
    let mut items=0usize;
    for row in views {
        let view=&row["view"]["display"];
        assert_eq!(view["status"],"ready");
        for key in ["positions","normals","indices","edges","triangleFaceIds","edgeSegmentIds","topologyVertices"] {
            items+=view[key].as_array().map_or(0,Vec::len);
        }
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(),archive);
    println!("actual full read revision={revision} views={} instances={} objects={} display_items={items} response_bytes={} read_elapsed={:.3}s total_elapsed={:.3}s source_unchanged=true",views.len(),graph["instances"].as_array().unwrap().len(),graph["objects"].as_array().unwrap().len(),text.len(),read_timer.elapsed().as_secs_f64(),started.elapsed().as_secs_f64());
}
