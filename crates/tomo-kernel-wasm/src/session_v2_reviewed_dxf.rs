//! Ordinary chooser review. No scene meshes and no renderer-provided checkpoint.
//! One opaque receipt owns the selected source-derived geometry, not a file path.
use super::*;
use tomo_cad::{exact_curves::ExactDxfUnitPolicy,exact_dxf_candidate::prepare_reviewed_dxf_with_source_evidence,CadUnits};
use tomo_nurbs::brep::v2::{session::KernelSessionV2, session_document::*, spatial_bounds::curve_bounds};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(super) struct Options { pub(super) units:Option<i32>, pub(super) layers:Vec<String>, pub(super) center_to_origin:bool }
pub(super) struct Pending { pub(super) token:String, pub(super) cost:usize, graph:DocumentGraphV2, entities:Vec<KernelEntityV2> }
const LIMIT:usize=2*1024*1024;
fn blank(s:&KernelSessionV2)->bool{
    s.revision()==0 && s.history_depths()==(0,0) && s.entities().next().is_none()
        && s.document_graph().is_none() && s.active_preview().is_none()
}
fn shift(p:&mut Vec3,d:Vec3)->Result<(),String>{
    let n=*p-d;
    if ![n.x,n.y,n.z].into_iter().all(f64::is_finite){return Err("DXF coordinate shift is not finite.".into())}
    *p=n;Ok(())
}
fn translate(c:&mut Curve3D,origin:Vec3)->Result<(),String>{
    match c{
        Curve3D::Line{start,end}=>{shift(start,origin)?;shift(end,origin)?;}
        Curve3D::Arc{frame,..}|Curve3D::Circle{frame,..}|Curve3D::Ellipse{frame,..}=>shift(&mut frame.origin,origin)?,
        Curve3D::NurbsCurve{curve}=>for p in &mut curve.control_points{shift(&mut p.pos,origin)?;},
    }Ok(())
}

pub(super) fn prepare(_doc:&str,s:&KernelSessionV2,source:&str,options:Options)->Result<(Pending,Value),String>{
    if !blank(s){return Err("Choose New for an empty exact project. The current project was not replaced.".into())}
    if source.is_empty()||source.len()>LIMIT{return Err("The native reviewed DXF input limit is 2 MiB.".into())}
    if options.layers.is_empty()||options.layers.len()>4096||options.layers.iter().any(|l|l.is_empty()||l.len()>255||l.chars().any(char::is_control)){
        return Err("Choose at least one supported source layer.".into())
    }
    let policy=match options.units{
        None=>ExactDxfUnitPolicy::RequireInsunits,
        Some(n)=>{let u=CadUnits::from_insunits(n);if u==CadUnits::Unitless{return Err("Choose a supported physical unit.".into())} ExactDxfUnitPolicy::Explicit(u)}
    };
    let evidence=prepare_reviewed_dxf_with_source_evidence(source.as_bytes(),policy).map_err(|e|e.to_string())?;
    let inventory=tomo_cad::exact_dxf_candidate::reviewed_dxf_layer_inventory(&evidence).map_err(|e|e.to_string())?;
    let candidate=evidence.candidate;
    let cold=KernelSessionV2::import_checkpoint_json("reviewed-dxf-read",&candidate.checkpoint).map_err(|e|e.to_string())?;
    let wanted:BTreeSet<_>=options.layers.iter().map(|s|s.to_lowercase()).collect();
    let mut graph=DocumentGraphV2{schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,source_omissions:vec![],
        layers:vec![],materials:vec![],groups:vec![],definitions:vec![],objects:vec![],instances:vec![]};
    let mut layer_ids=BTreeMap::new();
    for l in inventory.iter().filter(|l|wanted.contains(&l.name.to_lowercase())){
        let id=DocumentIdV2(Uuid::new_v4().to_string());
        if layer_ids.insert(l.name.to_lowercase(),id.clone()).is_some(){return Err("DXF source layer names are ambiguous.".into())}
        graph.layers.push(DocumentLayerV2{id,name:l.name.clone(),parent:None,material:None,color:[l.rgb[0],l.rgb[1],l.rgb[2],0],
            plot_color:[0;4],plot_weight_mm:0.,visible:true,locked:false,expanded:true});
    }
    if layer_ids.len()!=wanted.len(){return Err("A selected layer no longer matches the DXF source.".into())}
    let mut bounds=None::<tomo_nurbs::brep::v2::spatial_bounds::WorldAabb>;
    if options.center_to_origin{
        for (_,e) in cold.entities(){if let KernelEntityV2::Curve{curve,..}=e{
            let b=curve_bounds(curve).ok_or("Cannot bound an exact source curve for this shift.")?;
            bounds=Some(bounds.map_or(b,|old|old.union(b)));
        }}
    }
    let origin=bounds.map_or(Vec3::zero(),|b|Vec3::new(b.min[0]*0.5+b.max[0]*0.5,b.min[1]*0.5+b.max[1]*0.5,b.min[2]));
    let mut entities=Vec::new();let mut filtered=0;
    for binding in evidence.source_bindings{
        let Some(layer)=layer_ids.get(&binding.effective_layer.to_lowercase()) else{filtered+=1;continue};
        let Some(KernelEntityV2::Curve{curve,..})=cold.entity(&binding.entity) else{return Err("The exact curve has no matching source binding.".into())};
        let object=Uuid::new_v4();
        // Use the archive-GUID byte-order handle from document_mapping; the
        // destination UUID is new, not the AutoCAD handle.
        let id=EntityIdV2(object.to_bytes_le().iter().map(|x|format!("{x:02x}")).collect());
        let mut curve=curve.clone();if options.center_to_origin{translate(&mut curve,origin)?;}
        entities.push(KernelEntityV2::Curve{id:id.clone(),curve});
        graph.objects.push(DocumentObjectV2{id:DocumentIdV2(object.to_string()),name:format!("DXF {}:{}:{}",binding.source_kind,binding.source_record,binding.segment),
            owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,layer:layer.clone(),material:None,
            material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::SessionEntity{id}});
    }
    if entities.is_empty(){return Err("No supported exact curves on the selected layers.".into())}
    // Validate through the real document importer before offering the receipt.
    let mut trial=KernelSessionV2::new("dxf-review-validation").map_err(|e|e.to_string())?;
    trial.import_document_atomic_at(0,graph.clone(),entities.clone()).map_err(|e|e.to_string())?;
    let cost=trial.export_checkpoint_json().map_err(|e|e.to_string())?.len();
    let token=Uuid::new_v4().to_string();
    let summary=json!({"token":token,"curves":entities.len(),"layers":graph.layers.len(),"sourceUnits":candidate.source_insunits,
        "resolvedUnits":candidate.resolved_units.to_insunits(),"metresPerUnit":candidate.metres_per_source_unit,
        "excludedByLayers":filtered,"omittedRecords":candidate.source_records.iter().filter(|r|r.reason.is_some()).count(),
        "omittedSegments":candidate.session_omissions.len(),"excludedBlockRecords":candidate.excluded_blocks.iter().map(|b|b.records.len()).sum::<usize>(),
        "shiftMetres":[origin.x,origin.y,origin.z],"geometryOnly":true,"completeDrawing":false});
    Ok((Pending{token,cost,graph,entities},summary))
}
pub(super) fn accept(session:&mut JournaledSessionV2,p:Pending)->Result<tomo_nurbs::brep::v2::command::KernelReplyV2,String>{
    if !blank(session.session()){return Err("The reviewed destination is no longer empty.".into())}
    session.install_dxf_graph(p.graph,p.entities).map_err(|e|e.to_string())
}

#[cfg(test)]
mod tests{
    use super::*;
    fn src(unit:i32)->String{
        let mut s=format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{unit}\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n2\n");
        for (layer,color) in [("A",1),("B",3)]{
            s+=&format!("0\nLAYER\n2\n{layer}\n70\n0\n62\n{color}\n6\nCONTINUOUS\n");
        }
        s+="0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n";
        for (name,handle,end) in [("A","10",3937),("B","20",2)]{
            s+=&format!("0\nLINE\n5\n{handle}\n8\n{name}\n10\n0\n20\n0\n30\n0\n11\n{end}\n21\n0\n31\n0\n");
        }s+="0\nENDSEC\n0\nEOF\n";s
    }
    fn run(r:&mut KernelDocumentRegistryV2,q:Value)->Value{
        serde_json::from_str(&run_session_command_v2(r,&q.to_string())).unwrap()
    }
    fn review(r:&mut KernelDocumentRegistryV2,id:&str,u:i32,override_unit:Option<i32>)->Value{
        run(r,json!({"protocolVersion":2,"documentId":id,"expectedRevision":0,"op":"review_dxf",
            "source":src(u),"options":{"units":override_unit,"layers":["A"],"centerToOrigin":false}}))
    }
    fn open(r:&mut KernelDocumentRegistryV2,id:&str){assert_eq!(run(r,json!({"op":"open","protocolVersion":2,"documentId":id}))["ok"],true)}
    fn accept(r:&mut KernelDocumentRegistryV2,id:&str,rev:u64,token:&str)->Value{
        run(r,json!({"op":"accept_dxf","protocolVersion":2,"documentId":id,"expectedRevision":rev,"review":{"token":token}}))
    }
    #[test]
    fn chooser_review_dxf_single_adoption_filters_real_layer_and_survives_cold_open(){
        let mut r=KernelDocumentRegistryV2::default();open(&mut r,"doc");
        let a=review(&mut r,"doc",21,None);
        assert_eq!(a["ok"],true,"{a}");let h=&a["result"]["summary"];assert_eq!(h["curves"],1);assert_eq!(h["excludedByLayers"],1);assert_eq!(h["sourceUnits"],21);
        assert_eq!(r.open["doc"].session().revision(),0);let token=h["token"].as_str().unwrap();
        assert_eq!(accept(&mut r,"doc",0,token)["ok"],true);
        let cp=r.open["doc"].checkpoint().unwrap();let cold=KernelSessionV2::import_checkpoint_json("cold",&cp).unwrap();
        let g=cold.document_graph().unwrap();assert_eq!(g.layers.len(),1);assert_eq!(g.layers[0].name,"A");assert_eq!(g.objects.len(),1);
        let DocumentGeometryV2::SessionEntity{id}=&g.objects[0].geometry else{panic!("missing native binding")};
        let Some(KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..})=cold.entity(id) else{panic!("not a native line")};
        assert_eq!((start.x,end.x),(0.,1200.));
        assert_eq!(accept(&mut r,"doc",1,token)["ok"],false);
        assert_eq!(r.open["doc"].checkpoint().unwrap(),cp);
        assert_eq!(run(&mut r,json!({"protocolVersion":2,"documentId":"doc","expectedRevision":1,"op":"execute","command":{"type":"undo"}}))["ok"],true);
        assert_eq!(r.open["doc"].session().entities().count(),0);
        assert_eq!(run(&mut r,json!({"protocolVersion":2,"documentId":"doc","expectedRevision":2,"op":"execute","command":{"type":"redo"}}))["ok"],true);
        assert_eq!(r.open["doc"].session().document_graph(),cold.document_graph());
    }
    #[test]
    fn chooser_review_public_attributed_dxf_uses_admitted_geometry_and_layer_metadata(){
        let source=include_str!("../../tomo-cad/tests/fixtures/hst4/house-plan.dxf");
        // Full strict legacy importer must still reject unsupported attributed INSERTs.
        assert!(tomo_cad::parse_dxf_str(source).is_err());
        let mut r=KernelDocumentRegistryV2::default();open(&mut r,"house");
        let a=run(&mut r,json!({"protocolVersion":2,"op":"review_dxf","documentId":"house","expectedRevision":0,
           "source":source,"options":{"units":null,"layers":["A-WALL","A-WALL-PAT","A-DOOR","A-WIND","A-FURN",
           "A-FIXT","A-GRID","A-ANNO","A-AREA","A-SLAB","A-STAIR"],"centerToOrigin":false}}));
        assert_eq!(a["ok"],true,"{a}");
        let h=&a["result"]["summary"];
        assert_eq!(h["sourceUnits"],4);
        assert_eq!(h["metresPerUnit"],0.001);
        assert_eq!(h["completeDrawing"],false);
        assert_eq!(h["geometryOnly"],true);
        assert_eq!(h["omittedRecords"],67);
        assert_eq!(h["omittedSegments"],1);
        let count=h["curves"].as_u64().unwrap() as usize;
        assert!(count>0,"{h}");
        assert_eq!(count+h["excludedByLayers"].as_u64().unwrap() as usize,441,"{h}");
        assert_eq!(r.open["house"].session().revision(),0);
        assert_eq!(accept(&mut r,"house",0,h["token"].as_str().unwrap())["ok"],true);
        let cp=r.open["house"].checkpoint().unwrap();
        let cold=KernelSessionV2::import_checkpoint_json("cold-house",&cp).unwrap();
        assert_eq!(cold.entities().count(),count);
        assert!(cold.entities().all(|(_,e)|matches!(e,KernelEntityV2::Curve{..})));
        assert_eq!(cold.document_graph().unwrap().objects.len(),count);
        assert!(cold.document_graph().unwrap().layers.iter().any(|l|l.name=="A-WALL"));
    }
    #[test]
    fn chooser_review_dxf_wrong_owner_nonempty_stale_and_unit_options_do_not_write(){
        let mut r=KernelDocumentRegistryV2::default();open(&mut r,"a");open(&mut r,"b");
        let saved=r.open["a"].checkpoint().unwrap();
        for (u,v) in [(21,Some(2)),(0,None),(25,None)]{assert_eq!(review(&mut r,"a",u,v)["ok"],false)}
        let first=review(&mut r,"a",0,Some(4));assert_eq!(first["ok"],true,"{first}");
        let token=first["result"]["summary"]["token"].as_str().unwrap();
        assert_eq!(accept(&mut r,"b",0,token)["ok"],false);
        assert_eq!(r.open["a"].checkpoint().unwrap(),saved);
        let second=review(&mut r,"a",6,None);assert_eq!(second["ok"],true);
        assert_eq!(accept(&mut r,"a",0,token)["ok"],false);
        let token=second["result"]["summary"]["token"].as_str().unwrap();
        assert_eq!(accept(&mut r,"a",0,token)["ok"],true);
        let c=r.open["a"].checkpoint().unwrap();
        assert_eq!(run(&mut r,json!({"protocolVersion":2,"documentId":"a","expectedRevision":1,"op":"review_dxf","source":src(6),
            "options":{"units":null,"layers":["A"],"centerToOrigin":false}}))["ok"],false);
        assert_eq!(r.open["a"].checkpoint().unwrap(),c);
    }
}

#[cfg(test)]
mod isolated_owners {
    use super::*;
    #[test]
    fn chooser_review_dxf_other_document_does_not_invalidate_another_review(){
        let src="0\nSECTION\n2\nENTITIES\n0\nLINE\n5\nA0\n10\n0\n20\n0\n11\n10\n21\n0\n0\nENDSEC\n0\nEOF\n";
        let mut r=KernelDocumentRegistryV2::default();
        let mut wire=|q:Value|->Value{serde_json::from_str(&run_session_command_v2(&mut r,&q.to_string())).unwrap()};
        for doc in ["a","b"]{assert_eq!(wire(json!({"protocolVersion":2,"op":"open","documentId":doc}))["ok"],true);}
        let rev=|doc:&str|json!({"protocolVersion":2,"op":"review_dxf","documentId":doc,"expectedRevision":0,"source":src,"options":{"units":6,"layers":["0"],"centerToOrigin":false}});
        let a=wire(rev("a"));let b=wire(rev("b"));assert_eq!(a["ok"],true);assert_eq!(b["ok"],true);
        for (doc,summary) in [("a",a),("b",b)] {assert_eq!(wire(json!({"op":"accept_dxf","protocolVersion":2,"documentId":doc,"expectedRevision":0,"review":{"token":summary["result"]["summary"]["token"]}}))["ok"],true);}
    }
}
