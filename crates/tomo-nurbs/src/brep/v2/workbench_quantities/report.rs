//! Shared native rollup used by CLI and the WASM/desktop read bridge. Sum
//! physical rows by stable IDs, retaining coverage and interval evidence.
use super::{geometry::{metrics, Part}, sources::{resolve, MeasureScope}};
use crate::brep::v2::session::KernelSessionV2;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const METRIC_KEYS: [&str; 4] = ["areaM2","volumeM3","lengthM","perimeterM"];

#[derive(Default)]
struct Sum {
    lower: f64,
    upper: f64,
    available: usize,
    unavailable: usize,
    not_applicable: usize,
    interval: bool,
    numeric_integral: bool,
    scalar: bool,
}
impl Sum {
    fn add(&mut self, q: &Value) {
        match q["method"].as_str() {
            Some("not_applicable") => self.not_applicable += 1,
            Some("certified_interval" | "numeric_interval") => {
                if let (Some(lo),Some(hi))=(q["lower"].as_f64(),q["upper"].as_f64()) {
                    self.available+=1;
                    self.lower=(self.lower+lo).next_down().max(0.);
                    self.upper=(self.upper+hi).next_up();
                    self.interval=true;
                    self.scalar |= q["method"] == "numeric_interval";
                } else { self.unavailable+=1; }
            }
            _ => {
                if let Some(v)=q["value"].as_f64() {
                    self.available+=1;
                    self.lower+=v; self.upper+=v;
                    self.scalar=true;
                    self.numeric_integral |= q["method"] == "numeric_integral";
                } else { self.unavailable+=1; }
            }
        }
    }
    fn metric(&self) -> Value {
        if self.available==0 {
            return json!({"method":if self.unavailable>0 {"unavailable"} else {"not_applicable"}});
        }
        if self.interval {
            json!({"method":if self.scalar {"numeric_interval"} else {"certified_interval"},
                "lower":self.lower,"upper":self.upper})
        } else {
            json!({"method":if self.numeric_integral {"numeric_integral"} else {"analytic_numeric"},"value":self.lower})
        }
    }
    fn coverage(&self) -> Value {
        json!({"available":self.available,"unavailable":self.unavailable,"notApplicable":self.not_applicable})
    }
}
#[derive(Default)]
struct Total {
    roots: BTreeSet<String>,
    leaves: BTreeSet<String>,
    sums: [Sum;4],
    volume_moment: [f64;3],
    centroid_volume: f64,
    missing_centroid: bool,
}
impl Total {
    fn add(&mut self, row:&Value, leaf:&str) {
        if let Some(id)=row["rootId"].as_str() { self.roots.insert(id.into()); }
        self.leaves.insert(leaf.into());
        for (k,s) in METRIC_KEYS.into_iter().zip(&mut self.sums) { s.add(&row["metrics"][k]); }
        let q=&row["metrics"]["volumeM3"];
        if let Some(volume)=q["value"].as_f64() {
            if volume>0. {
                let centroid=&row["metrics"]["centroidM"];
                if let (Some(x),Some(y),Some(z))=(centroid[0].as_f64(),centroid[1].as_f64(),centroid[2].as_f64()) {
                    for (moment,p) in self.volume_moment.iter_mut().zip([x,y,z]) {*moment+=volume*p;}
                    self.centroid_volume+=volume;
                } else { self.missing_centroid=true; }
            }
        } else if q["method"]!="not_applicable" {self.missing_centroid=true;}
    }
    fn metrics(&self)->Value {
        let mut v:serde_json::Map<String,Value>=METRIC_KEYS.into_iter().zip(self.sums.iter().map(Sum::metric))
            .map(|(k,v)|(k.into(),v)).collect();
        let centroid=(!self.missing_centroid&&self.centroid_volume>0.).then(||self.volume_moment.map(|m|m/self.centroid_volume));
        v.insert("centroidM".into(),json!(centroid));
        v.into()
    }
    fn coverage(&self)->Value {
        METRIC_KEYS.into_iter().zip(self.sums.iter().map(Sum::coverage))
            .map(|(k,v)|(k.into(),v)).collect::<serde_json::Map<String,Value>>().into()
    }
}
struct Group {
    label: String,
    total: Total,
}

/// The report is read-only and in SI metres, square metres and cubic metres.
/// A missing scope measures the visible model; an empty scope measures none.
pub fn report(session:&KernelSessionV2, scope:Option<&MeasureScope>)->Value {
    let sources=resolve(session,scope);
    let mut rows=Vec::with_capacity(sources.rows.len());
    let mut groups:BTreeMap<(&str,String),Group>=BTreeMap::new();
    let mut total=Total::default();
    for source in sources.rows {
        let part=source.part_id.as_deref().and_then(|id|match source.kind.as_str(){
            "face"=>Some(Part::Face(id)),"edge"=>Some(Part::Edge(id)),_=>None,
        });
        let q=serde_json::to_value(metrics(source.entity,source.geometry_to_world,source.definition_to_world,part)).expect("quantity metrics serialize");
        let leaf=source.part_id.as_ref().and_then(|id|source.id.strip_suffix(&format!("/{}/{}",source.kind,id))).unwrap_or(&source.id);
        let row=json!({"id":source.id,"rootId":source.root_id,"rootName":source.root_name,"kind":source.kind,"name":source.name,
            "objectId":source.object_id,"entityId":source.entity.id().0,"partId":source.part_id,
            "instancePath":source.instance_path,"layer":source.layer,"material":source.material,
            "definition":source.definition,"groups":source.groups,"locked":source.locked,"metrics":q});
        total.add(&row,leaf);
        let mut add_group=|kind, metadata:&Value, fallback:&str|{
            let id=metadata["id"].as_str().unwrap_or("");
            let label=metadata["name"].as_str().unwrap_or(fallback);
            groups.entry((kind,id.into())).or_insert_with(||Group{label:label.into(),total:Total::default()}).total.add(&row,leaf);
        };
        add_group("layer",&source.layer,"Unassigned layer");
        add_group("material",&source.material,"Unassigned material");
        if !source.definition.is_null(){add_group("definition",&source.definition,"");}
        for group in &source.groups {add_group("group",group,"");}
        rows.push(row);
    }
    let groups:Vec<_>=groups.into_iter().map(|((kind,id),g)|json!({"kind":kind,"id":id,"name":g.label,
        "rootCount":g.total.roots.len(),"leafCount":g.total.leaves.len(),"metrics":g.total.metrics(),
        "coverage":g.total.coverage()})).collect();
    json!({"schema":"tomo.quantities/1","rows":rows,"groups":groups,"skipped":sources.skipped,
        "revision":session.revision(),"rootCount":total.roots.len(),"leafCount":total.leaves.len(),
        "totals":total.metrics(),"coverage":total.coverage(),
        "perimeterMeaning":"face_boundary_or_unique_body_topological_edges"})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        BodyId, Curve3D, RigidPlacement,
        command::{EntityIdV2,KernelEntityV2},
        primitives::create_box,
        session_document::*,
    };
    use tomo_geom::{Plane,Vec3};

    fn uid(n:u32)->DocumentIdV2 {DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))}
    fn material(n:u32,name:&str)->DocumentMaterialV2 {
        DocumentMaterialV2{
            face_bindings:Vec::new(),id:uid(n),name:name.into(),plugin_id:None,
            ambient:[0;4],diffuse:[173,77,47,0],emission:[0;4],specular:[0;4],
            reflection:[0;4],transparent:[0;4],ior:1.5,reflectivity:0.,shine:0.,
            transparency:0.,shareable:true,disable_lighting:false,fresnel:false,
            reflection_glossiness:0.,refraction_glossiness:0.,fresnel_ior:1.5,
            render_material_id:None,use_texture_alpha:false,
        }
    }
    fn fixture()->(KernelSessionV2,String,String) {
        let b=create_box(BodyId("model-box".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),2.,3.,4.).unwrap();
        let face=b.faces[0].id.0.clone(); let edge=b.edges[0].id.0.clone();
        let source=KernelEntityV2::Body{body:b};
        let block_body=create_box(BodyId("panel-body".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),1.,2.,3.).unwrap();
        let block=KernelEntityV2::Body{body:block_body};
        let guide=KernelEntityV2::Curve{id:EntityIdV2("guide".into()),curve:Curve3D::Line{start:Vec3::zero(),end:Vec3::new(3.,4.,0.)}};
        let hidden=KernelEntityV2::Curve{id:EntityIdV2("hidden".into()),curve:Curve3D::Line{start:Vec3::zero(),end:Vec3::new(2.,0.,0.)}};
        let layer=DocumentLayerV2{id:uid(1),name:"Site".into(),parent:None,material:Some(uid(10)),color:[0;4],plot_color:[0;4],
            plot_weight_mm:0.,visible:true,locked:false,expanded:true};
        let floor=DocumentLayerV2{id:uid(2),name:"Floor 1".into(),parent:Some(uid(1)),material:Some(uid(10)),locked:true,..layer.clone()};
        let dark=DocumentLayerV2{id:uid(3),name:"Hidden".into(),parent:Some(uid(1)),visible:false,..layer.clone()};
        let mut paint=material(12,"Face paint");paint.face_bindings.push((uid(20),face.clone()));
        let object=|id,n:&str,layer,entity:&KernelEntityV2|DocumentObjectV2{
            id:uid(id),name:n.into(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,layer:uid(layer),
            material:None,material_source:DocumentMaterialSourceV2::Layer,geometry:DocumentGeometryV2::SessionEntity{id:entity.id()}
        };
        let member=DocumentObjectV2{id:uid(24),name:"Panel".into(),owner:DocumentOwnerV2::Definition{id:uid(33)},
            mode:DocumentObjectModeV2::DefinitionMember,layer:uid(2),material:None,material_source:DocumentMaterialSourceV2::Parent,
            geometry:DocumentGeometryV2::DefinitionEntity{entity:block.into()}};
        let block_guide=DocumentObjectV2{id:uid(25),name:"Panel guide".into(),owner:DocumentOwnerV2::Definition{id:uid(30)},
            mode:DocumentObjectModeV2::DefinitionMember,layer:uid(2),material:None,material_source:DocumentMaterialSourceV2::Parent,
            geometry:DocumentGeometryV2::DefinitionEntity{entity:KernelEntityV2::Curve{id:EntityIdV2("panel-guide".into()),curve:Curve3D::Line{start:Vec3::zero(),end:Vec3::new(1.,0.,0.)}}.into()}};
        let inst=|id,tx|{let m=[[1.,0.,0.,tx],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];
            DocumentInstanceV2{id:uid(id),name:format!("Room {id}"),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
                definition:uid(30),layer:uid(1),material:Some(uid(11)),material_source:DocumentMaterialSourceV2::Object,
                native_transform:m,metre_transform:m}};
        let graph=DocumentGraphV2{
            schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,source_omissions:vec![],
            layers:vec![layer,floor,dark],materials:vec![material(10,"Brick"),material(11,"Wood"),paint],
            groups:vec![DocumentGroupV2{id:uid(40),name:"Building".into(),members:vec![uid(20),uid(21),uid(31),uid(32)]}],
            definitions:vec![
                DocumentDefinitionV2{id:uid(30),name:"Room type".into(),description:String::new(),url:String::new(),
                    url_tag:String::new(),units:4,metres_per_unit:1.,custom_unit_name:String::new(),members:vec![uid(34),uid(25)]},
                DocumentDefinitionV2{id:uid(33),name:"Panel type".into(),description:String::new(),url:String::new(),
                    url_tag:String::new(),units:4,metres_per_unit:1.,custom_unit_name:String::new(),members:vec![uid(24)]}],
            objects:vec![object(20,"Core",1,&source),object(21,"Reference",2,&guide),object(22,"Hidden guide",3,&hidden),member,block_guide],
            instances:vec![inst(31,5.),inst(32,10.),DocumentInstanceV2{
                owner:DocumentOwnerV2::Definition{id:uid(30)},mode:DocumentObjectModeV2::DefinitionMember,
                definition:uid(33),material:None,material_source:DocumentMaterialSourceV2::Parent,..inst(34,1.)}],
        };
        let mut s=KernelSessionV2::new("quantity-fixture").unwrap();
        s.import_document_atomic_at(0,graph,vec![source,guide,hidden]).unwrap();
        (s,face,edge)
    }
    fn scope(v:Value)->MeasureScope {serde_json::from_value(v).unwrap()}
    fn group<'a>(r:&'a Value,kind:&str,name:&str)->&'a Value {
        r["groups"].as_array().unwrap().iter().find(|g|g["kind"]==kind&&g["name"]==name).unwrap()
    }

    #[test]
    fn selected_group_and_duplicate_roots_count_physical_blocks_once() {
        let (s,face,_)=fixture();
        let selected=scope(json!({"targets":[{"kind":"group","id":uid(40)},{"kind":"body","id":"model-box"},
            {"kind":"body","id":uid(20)},{"kind":"instance","id":uid(31)},{"kind":"face","bodyId":"model-box","id":face}]}));
        let before=s.export_checkpoint_json().unwrap();
        let r=report(&s,Some(&selected));
        assert_eq!(r["skipped"],json!([]),"{r}");
        assert_eq!(r["rootCount"],4);assert_eq!(r["leafCount"],6);
        assert_eq!(r["totals"]["volumeM3"]["value"],36.);
        assert_eq!(r["totals"]["lengthM"]["value"],7.);
        let block=group(&r,"definition","Room type");
        assert_eq!(block["rootCount"],2);assert_eq!(block["leafCount"],4);
        assert_eq!(block["metrics"]["volumeM3"]["value"],12.);
        for (observed,expected) in block["metrics"]["centroidM"].as_array().unwrap().iter().zip([9.,1.,1.5]) {
            assert!((observed.as_f64().unwrap()-expected).abs()<1e-9);
        }
        let wood=group(&r,"material","Wood");
        assert_eq!(wood["rootCount"],2);assert_eq!(wood["metrics"]["volumeM3"]["value"],12.);
        assert_eq!(r["rows"].as_array().unwrap().iter().filter(|v|v["locked"]==true).count(),5);
        assert_eq!(group(&r,"group","Building")["rootCount"],4);
        let nested=r["rows"].as_array().unwrap().iter().find(|v|v["rootId"]==uid(31).0&&v["kind"]=="body").unwrap();
        assert_eq!(nested["instancePath"],json!([uid(31),uid(34)]));
        for (observed,expected) in nested["metrics"]["centroidM"].as_array().unwrap().iter().zip([6.5,1.,1.5]) {
            assert!((observed.as_f64().unwrap()-expected).abs()<1e-9);
        }
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let all=report(&s,None);
        assert_eq!(all["rootCount"],4); assert_eq!(all["totals"],r["totals"]);
    }

    #[test]
    fn large_native_quantity_sources_keep_physical_order_and_inherited_properties() {
        let (seed,_,_)=fixture();
        for count in [1_000u32,10_000] {
            let mut g=seed.document_graph().unwrap().clone();
            let prototype=g.instances[0].clone();
            // Two native definition leaves per physical root (one nested
            // B-Rep panel and one line); retain genuinely independent roots.
            g.instances.retain(|v|v.owner!=DocumentOwnerV2::Model);
            let id_of=|n|uid(1_000+n);
            for n in 0..count {
                let mut i=prototype.clone();
                i.id=id_of(n);i.name=format!("Room {n}");
                i.native_transform[0][3]=n as f64*8.;
                i.metre_transform=i.native_transform;
                g.instances.push(i);
            }
            let mut hidden=prototype;hidden.id=uid(40_000);
            hidden.layer=uid(3);g.instances.push(hidden);
            g.groups[0].members=vec![uid(20),uid(21)];
            g.groups[0].members.extend((0..count).map(id_of));
            g.groups[0].members.push(uid(40_000));
            let mut s=KernelSessionV2::new("large-quantities").unwrap();
            s.import_document_atomic_at(0,g,seed.entities().map(|(_,e)|e.clone()).collect()).unwrap();
            let selected=scope(json!({"targets":[{"kind":"group","id":uid(40)}]}));
            let before=s.export_checkpoint_json().unwrap();
            let start=std::time::Instant::now();
            let sources=resolve(&s,Some(&selected));
            let resolve_ms=start.elapsed().as_secs_f64()*1000.;
            assert_eq!(sources.rows.len(),count as usize*2+2);
            assert_eq!(sources.skipped,vec![json!({"kind":"instance","id":uid(40_000),"reason":"hidden"})]);
            assert_eq!(sources.rows[0].root_id,"model-box");
            assert_eq!(sources.rows[1].root_id,"guide");
            for (n,pair) in sources.rows[2..].chunks_exact(2).enumerate() {
                let root=id_of(n as u32);
                let panel=&pair[0];let guide=&pair[1];
                assert_eq!(panel.kind,"body");assert_eq!(guide.kind,"curve");
                assert_eq!(panel.root_id,root.0);assert_eq!(guide.root_id,root.0);
                assert_eq!(panel.root_name,format!("Room {n}"));
                assert_eq!(panel.instance_path,vec![root.clone(),uid(34)]);
                assert_eq!(guide.instance_path,vec![root.clone()]);
                assert_eq!(panel.definition_to_world[0][3],n as f64*8.+1.);
                assert_eq!(panel.layer["path"],json!(["Site","Floor 1"]));
                assert_eq!(panel.material["name"],"Wood");
                assert_eq!(panel.material["owner"],json!(root));
                assert!(panel.locked&&guide.locked);
                assert_eq!(panel.groups,vec![json!({"id":uid(40),"name":"Building"})]);
            }
            assert_eq!(s.export_checkpoint_json().unwrap(),before);
            println!("quantity_root_instances={count} physical_leaves={} resolve_ms={resolve_ms:.3}",sources.rows.len());
            if count==1_000 {
                // Exercise actual measure/rollup too, not only source traversal.
                let r=report(&s,Some(&selected));
                assert_eq!(r["rootCount"],count+2);
                assert_eq!(r["leafCount"],count*2+2);
                assert_eq!(r["totals"]["volumeM3"]["value"],24.+6.*count as f64);
                assert_eq!(r["totals"]["lengthM"]["value"],5.+count as f64);
            }
        }
    }

    #[test]
    fn one_native_nested_root_resolves_past_old_four_thousand_leaf_limit() {
        let (seed,_,_)=fixture();
        let mut g=seed.document_graph().unwrap().clone();
        let nested=g.instances.iter().find(|i|i.id==uid(34)).unwrap().clone();
        g.instances.retain(|v|v.id==uid(31));
        g.groups.clear();
        g.definitions[0].members.clear();
        for n in 0..5_000 {
            let mut i=nested.clone();i.id=uid(1_000+n);
            i.native_transform[0][3]=n as f64;
            i.metre_transform=i.native_transform;
            g.definitions[0].members.push(i.id.clone());
            g.instances.push(i);
        }
        g.definitions[0].members.push(uid(25));
        let mut s=KernelSessionV2::new("large-nested-quantity").unwrap();
        s.import_document_atomic_at(0,g,seed.entities().map(|(_,e)|e.clone()).collect()).unwrap();
        let selected=scope(json!({"targets":[{"kind":"instance","id":uid(31)}]}));
        let sources=resolve(&s,Some(&selected));
        assert!(sources.skipped.is_empty(),"{:?}",sources.skipped);
        assert_eq!(sources.rows.len(),5_001);
        for (n,row) in sources.rows[..5000].iter().enumerate(){
            assert_eq!(row.instance_path,vec![uid(31),uid(1000+n as u32)]);
            assert_eq!(row.definition_to_world[0][3],5.+n as f64);
        }
        assert_eq!(sources.rows[5000].kind,"curve");
    }

    #[test]
    fn expanded_document_quantity_budget_reports_omitted_roots() {
        let (seed,_,_)=fixture();
        let mut g=seed.document_graph().unwrap().clone();
        let prototype=g.instances[0].clone();
        g.instances.retain(|v|v.owner!=DocumentOwnerV2::Model);
        g.groups.clear();
        for n in 0..16_400 {
            let mut i=prototype.clone();i.id=uid(1000+n);
            g.instances.push(i);
        }
        let mut s=KernelSessionV2::new("quantity-coverage-budget").unwrap();
        s.import_document_atomic_at(0,g,seed.entities().map(|(_,e)|e.clone()).collect()).unwrap();
        let sources=resolve(&s,None);
        // Two loose visible leaves plus all 32,768 admitted physical leaves.
        assert_eq!(sources.rows.len(),32_770);
        assert_eq!(sources.skipped.len(),16);
        for (n,skip) in sources.skipped.iter().enumerate(){
            assert_eq!(*skip,json!({"kind":"instance","id":uid(1000+16_384+n as u32),"reason":"occurrenceBudget"}));
        }
    }

    #[test]
    fn face_binding_edge_and_curve_selection_keeps_partial_coverage_and_ids() {
        let(s,face,edge)=fixture();
        let selected=scope(json!({"targets":[{"kind":"face","bodyId":"model-box","id":face},
            {"kind":"face","bodyId":uid(20),"id":face},{"kind":"edge","bodyId":"model-box","id":edge},
            {"kind":"curve","id":"guide"},{"kind":"curve","id":"hidden"},{"kind":"curve","id":"unknown"}]}));
        let r=report(&s,Some(&selected));
        // Both body aliases refer to the same face. Face plus edge are two
        // measured parts of the same physical leaf, not two physical objects.
        assert_eq!(r["rows"].as_array().unwrap().len(),3,"{r}");
        assert_eq!(r["rootCount"],2);assert_eq!(r["leafCount"],2);
        assert_eq!(r["skipped"].as_array().unwrap().len(),2);
        let painted=group(&r,"material","Face paint");
        assert_eq!(painted["metrics"]["volumeM3"]["method"],"not_applicable");
        assert_eq!(painted["metrics"]["areaM2"]["method"],"analytic_numeric");
        assert_eq!(painted["coverage"]["areaM2"]["available"],1);
        assert_eq!(r["coverage"]["lengthM"]["available"],2);
        let empty=scope(json!({"targets":[]}));
        assert_eq!(report(&s,Some(&empty))["rootCount"],0);
    }
}
