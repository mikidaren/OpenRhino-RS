//! Deterministic native building fixtures, no source files or meshes.
//! Usage:
//! cargo run --release -p tomo-cli --example perf_large_native_fixture -- generate DIR
//! cargo run --release -p tomo-cli --example perf_large_native_fixture -- append DIR 5000
//! cargo run --release -p tomo-cli --example perf_large_native_fixture -- generate-dense-target DIR 5000
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs::{self, File}, io::{BufReader, BufWriter, Read, Write}, path::{Path, PathBuf}, time::Instant};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2},
    primitives::create_box,
    session::KernelSessionV2,
    session_document::{
        DocumentDefinitionV2, DocumentGeometryV2, DocumentGraphSchemaV2, DocumentGraphV2,
        DocumentGroupV2, DocumentIdV2, DocumentInstanceV2, DocumentLayerV2,
        DocumentMaterialSourceV2, DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
    },
    BodyId, Curve3D, RigidPlacement,
};

fn uid(n: usize) -> String { format!("00000000-0000-4000-8000-{n:012x}") }
fn id(n: usize) -> DocumentIdV2 { DocumentIdV2(uid(n)) }
fn frame(origin: Vec3) -> Plane { Plane{origin,..Plane::xy()} }
fn origin(n: usize) -> Vec3 {
    // 20x25 column bays per floor, 6-metre spacing, 4-metre floor height.
    Vec3::new((n%25) as f64*6., ((n/25)%20) as f64*6., (n/500) as f64*4.)
}
fn solid(name: String, pos: Vec3) -> KernelEntityV2 {
    KernelEntityV2::Body { body: create_box(BodyId(name),
        RigidPlacement::try_from(frame(pos)).unwrap(),0.5,0.5,3.).unwrap() }
}
fn line(name: String, p: Vec3) -> KernelEntityV2 {
    KernelEntityV2::Curve { id:EntityIdV2(name), curve:Curve3D::Line{start:p,end:p+Vec3::new(2.,0.5,0.)} }
}
fn layer(n: usize, name: &str) -> DocumentLayerV2 {
    DocumentLayerV2 {id:id(n),name:name.into(),parent:None,material:None,color:[90,130,170,0],
        plot_color:[0;4],plot_weight_mm:0.25,visible:true,locked:false,expanded:true}
}
fn object(n: usize, entity:&KernelEntityV2, def:Option<usize>) -> DocumentObjectV2 {
    let (owner,mode,geometry)=if let Some(d)=def {
        (DocumentOwnerV2::Definition{id:id(d)},DocumentObjectModeV2::DefinitionMember,
            DocumentGeometryV2::DefinitionEntity{entity:entity.clone().into()})
    }else{
        (DocumentOwnerV2::Model,DocumentObjectModeV2::Normal,
            DocumentGeometryV2::SessionEntity{id:entity.id()})
    };
    DocumentObjectV2 {id:id(n),name:format!("Building component {n}"),owner,mode,layer:id(10),
        material:None,material_source:DocumentMaterialSourceV2::Layer,geometry}
}
fn graph() -> DocumentGraphV2 {
    DocumentGraphV2 {schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,
        source_omissions:vec![],layers:vec![layer(10,"Structure")],materials:vec![],
        groups:vec![],definitions:vec![],objects:vec![],instances:vec![]}
}
fn hash(path:&Path)->Value {
    let file=File::open(path).unwrap();
    let bytes=file.metadata().unwrap().len();
    let mut reader=BufReader::new(file);
    let mut sha=Sha256::new();
    let mut block=[0u8;64*1024];
    loop {
        let n=reader.read(&mut block).unwrap();
        if n==0 {break}
        sha.update(&block[..n]);
    }
    let digest=sha.finalize().iter().map(|b|format!("{b:02x}")).collect::<String>();
    json!({"path":path.file_name().unwrap().to_str().unwrap(),"bytes":bytes,"sha256":digest})
}
fn write_value(path:&Path,value:&Value)->Value {
    let mut file=BufWriter::new(File::create_new(path).unwrap());
    serde_json::to_writer(&mut file,value).unwrap();
    file.flush().unwrap();
    drop(file);
    hash(path)
}
fn write_checkpoint(path:&Path,session:&KernelSessionV2)->Value {
    let mut file=BufWriter::new(File::create_new(path).unwrap());
    session.write_checkpoint_json(&mut file).unwrap();
    file.flush().unwrap();
    drop(file);
    let result=hash(path);
    assert!(result["bytes"].as_u64().unwrap()<=192*1024*1024,"native CLI checkpoint goes beyond byte limit");
    result
}
fn flat_building(n:usize)->KernelSessionV2 {
    let bodies=(0..n).map(|i|solid(format!("column-{i:05}"),origin(i)).body().unwrap().clone()).collect();
    let mut s=KernelSessionV2::new("flat-building").unwrap();
    s.import_bodies_atomic_at(0,bodies).unwrap();
    assert_eq!(s.entities().count(),n);
    s
}
fn shared_building(n:usize)->KernelSessionV2 {
    // Both prototype members are independently editable native geometry.
    // A small number of loose bodies/curves adds a genuinely mixed selection.
    let loose=n/25;
    let mut g=graph();
    let member=solid("shared-column".into(),Vec3::zero());
    let curve=line("shared-axis".into(),Vec3::zero());
    g.objects.push(object(51,&member,Some(50)));
    g.objects.push(object(52,&curve,Some(50)));
    g.definitions.push(DocumentDefinitionV2{id:id(50),name:"Typical column and axis".into(),
        description:"Synthetic shared building detail".into(),url:String::new(),url_tag:String::new(),
        units:4,metres_per_unit:1.,custom_unit_name:String::new(),members:vec![id(51),id(52)]});
    let mut entities=Vec::new();
    let mut group_members=Vec::new();
    for i in 0..n {
        if i<loose {
            let e=if i%2==0 {solid(format!("loose-column-{i:05}"),origin(i))}
                else{line(format!("loose-axis-{i:05}"),origin(i))};
            g.objects.push(object(1000+i,&e,None));
            group_members.push(id(1000+i));
            entities.push(e);
        }else{
            let p=origin(i);
            let t=[[1.,0.,0.,p.x],[0.,1.,0.,p.y],[0.,0.,1.,p.z],[0.,0.,0.,1.]];
            g.instances.push(DocumentInstanceV2{id:id(10_000+i),name:format!("Column bay {i}"),
                owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
                definition:id(50),layer:id(10),material:None,material_source:DocumentMaterialSourceV2::Layer,
                native_transform:t,metre_transform:t});
            group_members.push(id(10_000+i));
        }
        if group_members.len()==500||i+1==n {
            g.groups.push(DocumentGroupV2{id:id(30_000+i/500),name:format!("Floor {}",i/500+1),members:std::mem::take(&mut group_members)});
        }
    }
    let mut s=KernelSessionV2::new("shared-building").unwrap();
    s.import_document_atomic_at(0,g,entities).unwrap();
    s
}
fn target()->KernelSessionV2 {
    let mut g=graph();
    let sentinel=solid("protected-owner-column".into(),Vec3::new(-6.,0.,0.));
    g.objects.push(object(99,&sentinel,None));
    let mut target=KernelSessionV2::new("append-target").unwrap();
    target.import_document_atomic_at(0,g,vec![sentinel]).unwrap();
    target
}
fn generate_dense_target(dir:&Path,n:usize) {
    // Disjoint UUID ranges: definitions 40k..45k, members 50k..55k,
    // instances 60k..65k, groups 70k..70k+levels. Source uses <30,020.
    // Keep the identical resource layer 10 and protected owner root 99.
    assert!((1..=5_000).contains(&n));
    let start=Instant::now();
    let mut g=graph();
    let sentinel=solid("protected-owner-column".into(),Vec3::new(-6.,0.,0.));
    g.objects.push(object(99,&sentinel,None));
    let mut members=Vec::new();
    for i in 0..n {
        let d=40_000+i;
        let o=50_000+i;
        let r=60_000+i;
        // Each independently authored definition has a unique native entity
        // ID and therefore unique topology IDs. No geometry alias or fake
        // repetition of a UUID. All boxes are certified planar closed bodies.
        let e=solid(format!("dense-definition-column-{i:05}"),Vec3::zero());
        g.objects.push(object(o,&e,Some(d)));
        g.definitions.push(DocumentDefinitionV2{id:id(d),name:format!("Existing certified column {i:05}"),
            description:"Synthetic existing native definition".into(),url:String::new(),url_tag:String::new(),
            units:4,metres_per_unit:1.,custom_unit_name:String::new(),members:vec![id(o)]});
        let p=origin(i)+Vec3::new(-500.,0.,0.);
        let t=[[1.,0.,0.,p.x],[0.,1.,0.,p.y],[0.,0.,1.,p.z],[0.,0.,0.,1.]];
        g.instances.push(DocumentInstanceV2{id:id(r),name:format!("Existing placed column {i:05}"),
            owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
            definition:id(d),layer:id(10),material:None,material_source:DocumentMaterialSourceV2::Layer,
            native_transform:t,metre_transform:t});
        members.push(id(r));
        if members.len()==500||i+1==n {
            g.groups.push(DocumentGroupV2{id:id(70_000+i/500),name:format!("Existing floor {}",i/500+1),members:std::mem::take(&mut members)});
        }
    }
    let mut s=KernelSessionV2::new("dense-append-target").unwrap();
    s.import_document_atomic_at(0,g,vec![sentinel]).unwrap();
    let g=s.document_graph().unwrap();
    assert_eq!(s.entities().count(),1);
    assert_eq!(g.definitions.len(),n);
    assert_eq!(g.instances.len(),n);
    assert_eq!(g.objects.len(),n+1);
    assert_eq!(s.history_depths(),(1,0));
    fs::create_dir_all(dir).unwrap();
    let checkpoint=write_checkpoint(&dir.join(format!("dense-target-{n}.checkpoint.json")),&s);
    let result=json!({"schema":"tomo.synthetic-dense-append-target/1","target":checkpoint,
        "revision":s.revision(),"definition_count":g.definitions.len(),"instance_count":g.instances.len(),
        "object_count":g.objects.len(),"protected_loose_root_count":s.entities().count(),
        "group_count":g.groups.len(),"generation_ms":start.elapsed().as_millis()});
    write_value(&dir.join(format!("dense-target-{n}-manifest.json")),&result);
    println!("{}",serde_json::to_string_pretty(&result).unwrap());
}
fn mapping(n:usize,revision:u64)->Value {
    let mut spatial=vec![
        json!({"id":"site","uuid":uid(2),"name":"Synthetic site","parent_id":"project",
            "aggregation_uuid":uid(3),"kind":"site","world_frame":frame(Vec3::zero())}),
        json!({"id":"building","uuid":uid(4),"name":"Synthetic building","parent_id":"site",
            "aggregation_uuid":uid(5),"kind":"building","world_frame":frame(Vec3::zero())}),
    ];
    for f in 0..n.div_ceil(500) {
        spatial.push(json!({"id":format!("floor-{f:02}"),"uuid":uid(100+2*f),"name":format!("Floor {}",f+1),
            "parent_id":"building","aggregation_uuid":uid(101+2*f),"kind":"storey",
            "world_frame":frame(Vec3::new(0.,0.,f as f64*4.))}));
    }
    let occurrences=(0..n).map(|i|json!({"body_id":format!("column-{i:05}"),"uuid":uid(100_000+i),
        "name":format!("Column {i:05}"),"storey_id":format!("floor-{:02}",i/500),
        "containment_uuid":uid(200_000+i),"class":"column","material":null,"quantity":null})).collect::<Vec<_>>();
    let profiles=(0..n).map(|i|json!({"body_id":format!("column-{i:05}"),"profile":"strict_default"})).collect::<Vec<_>>();
    json!({"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":revision,
        "mapping":{"project":{"id":"project","uuid":uid(1),"name":"Deterministic synthetic office"},
            "spatial":spatial,"materials":[],"occurrences":occurrences},
        "profiles":profiles,"openings":[]})
}
fn generate(dir:&Path, sizes:&[usize]) {
    fs::create_dir_all(dir).unwrap();
    let t=target();
    let target_file=write_checkpoint(&dir.join("append-target.checkpoint.json"),&t);
    let mut manifests=Vec::new();
    for &n in sizes {
        let start=Instant::now();
        let flat=flat_building(n);
        let flat_cp=write_checkpoint(&dir.join(format!("flat-{n}.checkpoint.json")),&flat);
        let m=write_value(&dir.join(format!("flat-{n}.ifc-mapping.json")),&mapping(n,flat.revision()));
        drop(flat);
        let shared=shared_building(n);
        let g=shared.document_graph().unwrap();
        let loose=shared.entities().count();
        assert_eq!(loose+g.instances.len(),n);
        let shared_cp=write_checkpoint(&dir.join(format!("shared-{n}.checkpoint.json")),&shared);
        manifests.push(json!({"root_count":n,"loose_count":loose,"instance_count":g.instances.len(),
            "definition_count":g.definitions.len(),"definition_member_count":2,"flat":flat_cp,
            "ifc_mapping":m,"shared":shared_cp,"generation_ms":start.elapsed().as_millis()}));
    }
    let data=json!({"schema":"tomo.synthetic-building-performance-fixtures/1","target":target_file,"fixtures":manifests});
    let p=dir.join("native-manifest.json");
    write_value(&p,&data);
    println!("{}",serde_json::to_string_pretty(&data).unwrap());
}
fn append(dir:&Path,n:usize) {
    let start=Instant::now();
    let source_raw=fs::read_to_string(dir.join(format!("shared-{n}.checkpoint.json"))).unwrap();
    let target_raw=fs::read_to_string(dir.join("append-target.checkpoint.json")).unwrap();
    let source=KernelSessionV2::import_checkpoint_json("append-cold-source",&source_raw).unwrap();
    let mut target=KernelSessionV2::import_checkpoint_json("append-cold-target",&target_raw).unwrap();
    let open_ms=start.elapsed().as_millis();
    let stages=Instant::now();
    let reply=target.preview_append_document_at("benchmark-actual-preview".into(),1,&source).unwrap();
    let KernelOutputV2::Preview{lease,..}=reply.output else{panic!("no native preview lease")};
    let preview_ms=stages.elapsed().as_millis();
    assert_eq!(target.revision(),1);
    assert_eq!(target.entities().count(),1);
    let g=target.preview_document_graph(&lease).unwrap().unwrap();
    assert_eq!(g.instances.len(),source.document_graph().unwrap().instances.len());
    assert_eq!(g.objects.len(),source.document_graph().unwrap().objects.len()+1);
    let commit=Instant::now();
    target.execute_at(1,KernelCommandV2::CommitPreview{lease}).unwrap();
    let commit_ms=commit.elapsed().as_millis();
    assert_eq!(target.revision(),2);
    assert_eq!(target.history_depths(),(2,0));
    let save=Instant::now();
    let raw=target.export_checkpoint_json().unwrap();
    let save_ms=save.elapsed().as_millis();
    let reopen=Instant::now();
    let mut cold=KernelSessionV2::import_checkpoint_json("append-result-cold",&raw).unwrap();
    let reopen_ms=reopen.elapsed().as_millis();
    assert_eq!(cold.export_checkpoint_json().unwrap(),raw);
    let committed=cold.document_graph().unwrap().clone();
    let history=Instant::now();
    cold.execute_at(2,KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.entities().count(),1);
    assert_eq!(cold.history_depths(),(1,1));
    cold.execute_at(3,KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.document_graph(),Some(&committed));
    for (id,entity) in source.entities(){assert_eq!(cold.entity(id),Some(entity));}
    assert_eq!(cold.history_depths(),(2,0));
    println!("{}",json!({"source_roots":n,"source_checkpoint_bytes":source_raw.len(),
        "result_checkpoint_bytes":raw.len(),"open_ms":open_ms,"preview_ms":preview_ms,
        "commit_ms":commit_ms,"save_ms":save_ms,"cold_reopen_ms":reopen_ms,
        "undo_redo_ms":history.elapsed().as_millis(),"native_ids_verified":true,
        "total_ms":start.elapsed().as_millis()}));
}
fn main(){
    let mut args=std::env::args().skip(1);
    let mode=args.next().expect("generate or append");
    let dir=PathBuf::from(args.next().expect("output/input directory"));
    let sizes=args.map(|a|a.parse::<usize>().unwrap()).collect::<Vec<_>>();
    match mode.as_str(){
        "generate"=>generate(&dir,if sizes.is_empty(){&[5000,10000]}else{&sizes}),
        "append"=>append(&dir,*sizes.first().expect("root count")),
        "generate-dense-target"=>generate_dense_target(&dir,sizes.first().copied().unwrap_or(5_000)),
        _=>panic!("use generate DIR [sizes...], generate-dense-target DIR [count], or append DIR SIZE"),
    }
}
