use super::*;
use crate::brep::v2::{
    FaceId, ShellKind, Surface3D,
    sweep_extrude::{create_extrude_profile_open, PlanarProfile, ProfileSegment},
    session_document::{DocumentGeometryV2,DocumentGraphSchemaV2,DocumentIdV2,
        DocumentLayerV2,DocumentMaterialSourceV2,DocumentObjectModeV2,DocumentObjectV2,
        DocumentOwnerV2},
};
use serde_json::{json,Value};
use tomo_geom::Plane;

fn placement(degrees:f64)->RigidPlacement {
    let (s,c)=degrees.to_radians().sin_cos();
    RigidPlacement::try_from(Plane{origin:Vec3::new(0.15,0.23,0.),x_axis:Vec3::new(c,s,0.),y_axis:Vec3::new(-s,c,0.),normal:Vec3::unit_z()}).unwrap()
}
fn cuboid(id:&str,degrees:f64)->BrepBodyV2 {
    primitives::create_box(BodyId(id.into()),placement(degrees),4.,3.,2.).unwrap()
}
fn face(body:&BrepBodyV2,axis:Vec3,coordinate:f64)->FaceId{
    body.faces.iter().find_map(|f|match &f.surface{
        Surface3D::Plane{frame} if (frame.normal.dot(axis)).abs()>0.999&&
            (frame.origin.dot(axis)-coordinate).abs()<1e-9=>Some(f.id.clone()),
        _=>None,
    }).unwrap()
}
fn open_prism(id:&str,skew:bool)->BrepBodyV2{
    let points=[[0.,0.],[4.,0.],[4.,3.],[0.,3.]];
    let frame=Plane{origin:Vec3::new(0.15,0.23,0.),..Plane::xy()};
    let profile=PlanarProfile{frame,outer:(0..4).map(|i|ProfileSegment::Line{start:points[i],end:points[(i+1)%4]}).collect(),holes:vec![]};
    create_extrude_profile_open(BodyId(id.into()),&profile,if skew{Vec3::new(0.4,0.3,2.)}else{Vec3::new(0.,0.,2.)},GEOMETRY_TOLERANCE).unwrap()
}
fn open_at(mut body:BrepBodyV2,omit:&FaceId)->BrepBodyV2{
    let removed_loops=body.faces.iter().filter(|f|&f.id==omit).flat_map(|f|f.outer_loop.iter().chain(&f.inner_loops)).cloned().collect::<BTreeSet<_>>();
    let removed=body.loops.iter().filter(|l|removed_loops.contains(&l.id)).flat_map(|l|l.coedges.iter()).cloned().collect::<BTreeSet<_>>();
    body.faces.retain(|f|&f.id!=omit);body.loops.retain(|l|!removed_loops.contains(&l.id));body.coedges.retain(|c|!removed.contains(&c.id));
    for c in &mut body.coedges{if c.twin.as_ref().is_some_and(|id|removed.contains(id)){c.twin=None;}}
    body.shells[0].kind=ShellKind::Open;body.shells[0].faces.retain(|id|id!=omit);
    validate::validate(&body,GEOMETRY_TOLERANCE).unwrap();body
}
fn uuid(n:u64)->DocumentIdV2{DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"))}
fn authored(bodies:Vec<BrepBodyV2>,locked:bool)->KernelSessionV2{
    let objects=bodies.iter().enumerate().map(|(i,b)|DocumentObjectV2{
        id:uuid(10+i as u64),name:b.id.0.clone(),owner:DocumentOwnerV2::Model,
        mode:if i==1&&locked{DocumentObjectModeV2::Locked}else{DocumentObjectModeV2::Normal},
        layer:uuid(1),material:None,material_source:DocumentMaterialSourceV2::Layer,
        geometry:DocumentGeometryV2::SessionEntity{id:EntityIdV2::from(&b.id)},
    }).collect::<Vec<_>>();
    let graph=DocumentGraphV2{schema:DocumentGraphSchemaV2::V1,unit_system:4,metres_per_unit:1.,
        source_omissions:vec![],layers:vec![DocumentLayerV2{id:uuid(1),name:"Envelope".into(),parent:None,material:None,
            color:[30,110,140,0],plot_color:[0;4],plot_weight_mm:0.25,visible:true,locked:false,expanded:true}],
        materials:vec![],groups:vec![],definitions:vec![],instances:vec![],objects};
    let mut session=KernelSessionV2::new("m4-native").unwrap();
    session.import_document_atomic_at(0,graph,bodies.into_iter().map(|body|KernelEntityV2::Body{body}).collect()).unwrap();session
}
fn cmd(wire:Value)->KernelCommandV2 {
    let command:KernelCommandV2=serde_json::from_value(wire.clone()).unwrap();
    assert!(command.is_mutating());assert_eq!(serde_json::to_value(&command).unwrap(),wire);command
}
fn verify(mut s:KernelSessionV2,wire:Value,expected:&[(&BrepBodyV2,f64)]){
    let command=cmd(wire.clone());
    let revision=s.revision();let before=s.export_checkpoint_json().unwrap();
    let geometry=s.entities().map(|(id,e)|(id.clone(),e.clone())).collect::<BTreeMap<_,_>>();
    let graph=s.document_graph().cloned();
    let expected_ids=expected.iter().map(|(b,_)|EntityIdV2::from(&b.id)).collect::<BTreeSet<_>>();
    let stage=|s:&mut KernelSessionV2|{
        let receipt=s.execute(KernelCommandV2::Preview{owner:"solid-feature".into(),base_revision:s.revision(),edit:Box::new(command.clone())})
            .unwrap_or_else(|e|panic!("{wire}: {e}"));
        assert_eq!(receipt.base_revision,receipt.revision);
        let KernelOutputV2::Preview{lease,change}=receipt.output else{panic!("native preview expected")};
        assert_eq!(change.upserted.iter().cloned().collect::<BTreeSet<_>>(),expected_ids);
        assert!(change.removed.is_empty());assert!(!change.topology.preserved.is_empty());
        (lease,change)
    };
    let (cancel,_)=stage(&mut s);s.execute(KernelCommandV2::CancelPreview{lease:cancel}).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
    let (lease,change)=stage(&mut s);
    let mut edited=Vec::new();
    for (original,volume) in expected{
        let id=EntityIdV2::from(&original.id);assert_eq!(s.body(&id).unwrap(),*original);
        let b=s.preview_entity(&lease,&id).unwrap().unwrap().body().unwrap().clone();
        assert_eq!(b.id,original.id);assert_eq!(b.placement,original.placement);
        validate::validate(&b,GEOMETRY_TOLERANCE).unwrap();
        assert!(b.shells.iter().all(|shell|shell.kind!=ShellKind::Open));
        let native=measure::measure(&b).unwrap().volume;
        assert!((native-volume).abs()<1e-7,"{wire}: {native} != {volume}");
        edited.push(b);
    }
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
    let commit=s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
    assert_eq!(commit.revision,revision+1);assert_eq!(commit.output,KernelOutputV2::Edited{change});
    assert_eq!(s.document_graph(),graph.as_ref());
    for body in &edited {assert_eq!(s.body(&EntityIdV2::from(&body.id)).unwrap(),body);}
    for (id,entity) in &geometry{if !expected_ids.contains(id){assert_eq!(s.entity(id),Some(entity));}}
    let checkpoint=s.export_checkpoint_json().unwrap();let mut cold=KernelSessionV2::import_checkpoint_json("cold-solid",&checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(),checkpoint);
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    for (id,entity) in &geometry{assert_eq!(cold.entity(id),Some(entity));}
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    for body in &edited{assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(),body);}
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    let (rebranch,_)=stage(&mut cold);cold.execute(KernelCommandV2::CommitPreview{lease:rebranch}).unwrap();
    for body in &edited{
        let original=expected.iter().find(|(b,_)|b.id==body.id).unwrap().0;
        let old_minted=topology_refs(body).difference(&topology_refs(original)).cloned().collect::<BTreeSet<_>>();
        assert!(topology_refs(cold.body(&EntityIdV2::from(&body.id)).unwrap()).is_disjoint(&old_minted));
    }
    let archive=cold.export_checkpoint_json().unwrap();
    assert!(KernelSessionV2::import_checkpoint_json("cold-rebranch",&archive).is_ok());
}
#[test]
fn sealed_shell_and_adjacent_openings_on_two_authored_bodies_are_one_transaction(){
    let a=cuboid("a",0.);let b=cuboid("b",30.);
    let apertures=vec![face(&b,Vec3::unit_z(),2.),face(&b,Vec3::unit_y(),0.)];
    let wire=json!({"type":"shell_solids","members":[{"body":"a","inward_thickness":0.2,"boundary":{"kind":"sealed","void_shell":"cavity"}},
      {"body":"b","inward_thickness":0.2,"boundary":{"kind":"open","opening_faces":apertures}}]});
    verify(authored(vec![a.clone(),b.clone(),cuboid("sentinel",0.)],false),wire,&[(&a,9.024),(&b,5.856)]);
}
#[test]
fn multi_target_signed_offsets_grow_and_shrink_with_decimal_engineering_distance(){
    let a=cuboid("a",30.);let b=cuboid("b",0.);
    let wire=json!({"type":"offset_solids","members":[{"body":"a","signed_distance":0.2},{"body":"b","signed_distance":-0.2}]});
    verify(authored(vec![a.clone(),b.clone()],false),wire,&[(&a,35.904),(&b,14.976)]);
}
#[test]
fn cap_all_planar_holes_keeps_bodies_and_can_reopen_multiple_shells(){
    let a=open_prism("a",false);let b=open_prism("b",true);
    let wire=json!({"type":"cap_solids","members":[{"body":"a","face_prefix":"cap-a"},{"body":"b","face_prefix":"cap-b"}]});
    verify(authored(vec![a.clone(),b.clone()],false),wire,&[(&a,24.),(&b,24.)]);
}
#[test]
fn cap_result_is_editable_by_following_native_offset(){
    let a=open_prism("a",false);
    let mut s=authored(vec![a],false);
    s.execute(cmd(json!({"type":"cap_solids","members":[{"body":"a","face_prefix":"cap"}]}))).unwrap();
    s.execute(cmd(json!({"type":"offset_solids","members":[{"body":"a","signed_distance":0.2}]}))).unwrap();
    assert!((measure::measure(s.body(&EntityIdV2("a".into())).unwrap()).unwrap().volume-35.904).abs()<1e-7);
}
#[test]
fn cap_body_remains_a_real_boolean_pushpull_and_chamfer_target(){
    let original=open_prism("a",false);
    for feature in ["difference","push_pull","chamfer_edges"]{
        let mut s=authored(vec![original.clone()],false);
        s.execute(cmd(json!({"type":"cap_solids","members":[{"body":"a","face_prefix":"cap"}]}))).unwrap();
        let id=EntityIdV2("a".into());
        let after=s.body(&id).unwrap().clone();
        match feature{
            "difference"=>{
                let cutter=primitives::create_box(BodyId("cut".into()),RigidPlacement::try_from(Plane{
                    origin:Vec3::new(1.15,1.23,0.),..Plane::xy()
                }).unwrap(),1.,1.,2.).unwrap();
                s.import_bodies_atomic_at(s.revision(),vec![cutter]).unwrap();
                s.execute(cmd(json!({"type":"boolean","operation":"difference","left":"a","right":"cut"}))).unwrap();
                assert!((measure::measure(s.body(&id).unwrap()).unwrap().volume-22.).abs()<1e-7);
            }
            "push_pull"=>{
                let face=face(&after,Vec3::unit_z(),2.);
                s.execute(cmd(json!({"type":"push_pull","target":{"body":"a","face":face},"signed_distance":1.}))).unwrap();
                assert!((measure::measure(s.body(&id).unwrap()).unwrap().volume-36.).abs()<1e-7);
            }
            _=>{
                let target=after.edges.iter().find(|edge|matches!(&edge.curve,Curve3D::Line {start,end} if
                    (start.x-end.x).abs()<GEOMETRY_TOLERANCE&&(start.y-end.y).abs()<GEOMETRY_TOLERANCE&&(start.z-end.z).abs()>1.))
                    .unwrap().id.clone();
                s.execute(cmd(json!({"type":"chamfer_edges","members":[{"target":{"body":"a","edge":target},"distance":0.25,"new_face":"bevel"}]}))).unwrap();
                assert!((measure::measure(s.body(&id).unwrap()).unwrap().volume-23.9375).abs()<1e-7);
            }
        }
        let archive=s.export_checkpoint_json().unwrap();
        assert!(KernelSessionV2::import_checkpoint_json("cold-continued-edit",&archive).is_ok());
    }
}
#[test]
fn old_single_offset_and_shell_routes_agree_on_native_supported_solids(){
    let b=cuboid("a",0.);let volumes=vec![
        (json!({"type":"offset_solid","body":"a","signed_distance":0.25}),
         json!({"type":"offset_solids","members":[{"body":"a","signed_distance":0.25}]})),
        (json!({"type":"shell_solid","body":"a","inward_thickness":0.25,"boundary":{"kind":"sealed","void_shell":"void"}}),
         json!({"type":"shell_solids","members":[{"body":"a","inward_thickness":0.25,"boundary":{"kind":"sealed","void_shell":"void"}}]})),
        (json!({"type":"shell_solid","body":"a","inward_thickness":0.25,"boundary":{"kind":"open","opening_faces":[face(&b,Vec3::unit_z(),2.)]}}),
         json!({"type":"shell_solids","members":[{"body":"a","inward_thickness":0.25,"boundary":{"kind":"open","opening_faces":[face(&b,Vec3::unit_z(),2.)]}}]})),
    ];
    for (old,new) in volumes {
        let mut a=authored(vec![b.clone()],false);let mut x=authored(vec![b.clone()],false);
        a.execute(cmd(old)).unwrap();x.execute(cmd(new)).unwrap();
        let id=EntityIdV2("a".into());
        assert!((measure::measure(a.body(&id).unwrap()).unwrap().volume-measure::measure(x.body(&id).unwrap()).unwrap().volume).abs()<1e-7);
        assert_eq!(a.document_graph(),x.document_graph());
    }
}
#[test]
fn scalar_adjacent_shell_uses_actual_face_ids_and_matches_other_native_routes() {
    let original = cuboid("wall", 17.);
    let openings = [face(&original, Vec3::unit_z(), 2.), face(&original, Vec3::unit_x(), 4.)];
    let scalar = json!({"type":"shell_solid","body":"wall","inward_thickness":0.2,
        "boundary":{"kind":"open","opening_faces":openings}});
    let batch = json!({"type":"shell_solids","members":[{"body":"wall","inward_thickness":0.2,
        "boundary":{"kind":"open","opening_faces":openings}}]});
    let workbench = json!({"type":"shell_with_openings","body":"wall",
        "opening_faces":openings,"inward_thickness":0.2});
    let products = [batch, workbench, scalar.clone()].map(|wire| {
        let mut s = authored(vec![original.clone()], false);
        let before = s.revision();
        let reply = s.execute(cmd(wire.clone())).unwrap_or_else(|e| panic!("{wire}: {e}"));
        assert_eq!(reply.revision, before + 1);
        let KernelOutputV2::Edited { change } = reply.output else { panic!("{wire}: not an edit") };
        let id = EntityIdV2::from(&original.id);
        assert_eq!(change.upserted, [id.clone()]);
        assert!(change.removed.is_empty());
        let body = s.body(&id).unwrap();
        validate::validate(body, GEOMETRY_TOLERANCE).unwrap();
        let mass = measure::measure(body).unwrap();
        // 4 x 3 x 2 stock minus 3.8 x 2.6 x 1.8 cavity; the upper Z
        // and upper X supports are stationary, so their shared rim joins.
        assert!((mass.volume - 6.216).abs() < 1e-9);
        assert!((mass.area - 65.68).abs() < 1e-9);
        body.clone()
    });
    assert_eq!(products[0], products[1]);
    assert_eq!(products[0], products[2]);
    verify(authored(vec![original.clone()], false), scalar, &[(&original, 6.216)]);
}

#[test]
fn old_single_cap_still_accepts_original_free_edge(){
    let b=cuboid("a",0.);let top=face(&b,Vec3::unit_z(),2.);let b=open_at(b,&top);
    let edge=b.coedges.iter().find(|c|c.twin.is_none()).unwrap().edge.clone();
    let mut a=authored(vec![b.clone()],false);let mut x=authored(vec![b],false);
    a.execute(cmd(json!({"type":"cap","target":{"body":"a","edge":edge},"new_face":"cap"}))).unwrap();
    x.execute(cmd(json!({"type":"cap_solids","members":[{"body":"a","face_prefix":"cap"}]}))).unwrap();
    let id=EntityIdV2("a".into());
    assert!((measure::measure(a.body(&id).unwrap()).unwrap().volume-measure::measure(x.body(&id).unwrap()).unwrap().volume).abs()<1e-7);
}
#[test]
fn late_invalid_or_locked_target_never_partially_commits(){
    let a=cuboid("a",0.);let b=cuboid("b",0.);
    for locked in [true,false]{
        let mut s=authored(vec![a.clone(),b.clone()],locked);let before=s.export_checkpoint_json().unwrap();
        let wire=json!({"type":"shell_solids","members":[{"body":"a","inward_thickness":0.2,"boundary":{"kind":"sealed","void_shell":"cavity"}},
          {"body":"b","inward_thickness":0.2,"boundary":{"kind":"open","opening_faces":[if locked{face(&b,Vec3::unit_z(),2.)}else{FaceId("not-a-native-face".into())}]}}]});
        assert!(s.execute(cmd(wire)).is_err());assert_eq!(s.export_checkpoint_json().unwrap(),before);
    }
}

#[test]
fn shell_split_rim_remaps_explicit_face_paint_and_cold_witness() {
    painted_split_rim(false, false);
}

#[test]
fn scalar_shell_split_rim_remaps_explicit_face_paint_and_cold_witness() {
    painted_split_rim(true, false);
}

#[test]
fn annular_shell_preview_routes_paint_to_both_rims_and_preserves_cold_history() {
    painted_split_rim(false, true);
}

fn painted_split_rim(scalar: bool, annular: bool) {
    use crate::brep::v2::{session_document::DocumentMaterialV2,sweep_extrude::create_extrude_profile};
    let pose=placement(0.);
    let a=if annular {
        let rectangle=|p:[[f64;2];4]| (0..4).map(|i|ProfileSegment::Line{start:p[i],end:p[(i+1)%4]}).collect();
        let profile=PlanarProfile{frame:pose.frame(),
            outer:rectangle([[0.,0.],[6.,0.],[6.,4.],[0.,4.]]),
            holes:vec![rectangle([[2.,1.],[4.,1.],[4.,3.],[2.,3.]])]};
        create_extrude_profile(BodyId("wall".into()),&profile,Vec3::new(0.,0.,3.),GEOMETRY_TOLERANCE).unwrap()
    }else{
        primitives::create_box(BodyId("wall".into()),pose,6.,4.,3.).unwrap()
    };
    let sentinel=cuboid("sentinel",0.);
    let top=face(&a,Vec3::unit_z(),3.);
    let sentinel_top=face(&sentinel,Vec3::unit_z(),2.);
    let openings=if annular {vec![top.clone()]}else{vec![top.clone(),face(&a,Vec3::unit_x(),0.),face(&a,Vec3::unit_x(),6.)]};
    let mut graph=authored(vec![a.clone(),sentinel.clone()],false).document_graph().unwrap().clone();
    graph.materials.push(DocumentMaterialV2{
        id:uuid(3),name:"Face finish".into(),ambient:[0;4],diffuse:[149,73,41,0],emission:[0;4],specular:[0;4],
        reflection:[0;4],transparent:[0;4],ior:1.5,reflectivity:0.,shine:0.,transparency:0.,shareable:true,
        disable_lighting:false,fresnel:false,reflection_glossiness:0.,refraction_glossiness:0.,fresnel_ior:1.5,
        plugin_id:None,render_material_id:None,use_texture_alpha:false,
        face_bindings:vec![(uuid(10),top.0.clone()),(uuid(11),sentinel_top.0.clone())],
    });
    let mut s=KernelSessionV2::new("painted-shell").unwrap();
    s.import_document_atomic_at(0,graph,vec![KernelEntityV2::Body{body:a.clone()},KernelEntityV2::Body{body:sentinel.clone()}]).unwrap();
    let original_graph=s.document_graph().unwrap().clone();
    let original_archive=s.export_checkpoint_json().unwrap();
    let boundary=json!({"kind":"open","opening_faces":openings});
    let command=cmd(if scalar {
        json!({"type":"shell_solid","body":"wall","inward_thickness":0.25,"boundary":boundary})
    } else {
        json!({"type":"shell_solids","members":[{"body":"wall","inward_thickness":0.25,"boundary":boundary}]})
    });
    let bad=cmd(json!({"type":"shell_solids","members":[{"body":"wall","inward_thickness":0.25,
        "boundary":{"kind":"open","opening_faces":openings}},{"body":"sentinel","inward_thickness":0.25,
        "boundary":{"kind":"open","opening_faces":["not-an-opening-face"]}}]}));
    assert!(s.execute(bad).is_err());assert_eq!(s.export_checkpoint_json().unwrap(),original_archive);
    let reply=s.execute(KernelCommandV2::Preview{owner:"painted-rim".into(),base_revision:1,edit:Box::new(command)}).unwrap();
    let KernelOutputV2::Preview{lease,change}=reply.output else{panic!("expected native shell preview")};
    let branches=change.topology.split.iter().find(|r|r.from.entity==TopologyId::Face(top.clone())).unwrap();
    assert_eq!(branches.into.len(),2);
    let mut bindings=branches.into.iter().map(|r|match &r.entity{
        TopologyId::Face(id)=>(uuid(10),id.0.clone()),_=>panic!("feature lineage must preserve topology kind"),
    }).collect::<BTreeSet<_>>();
    bindings.insert((uuid(11),sentinel_top.0.clone()));
    let candidate=s.preview_document_graph(&lease).unwrap().unwrap().clone();
    assert_eq!(candidate.objects,original_graph.objects);assert_eq!(candidate.layers,original_graph.layers);
    assert_eq!(candidate.materials[0].face_bindings.iter().cloned().collect::<BTreeSet<_>>(),bindings);
    assert!(!bindings.contains(&(uuid(10),top.0.clone())));
    assert_eq!(s.document_graph(),Some(&original_graph));
    assert_eq!(s.export_checkpoint_json().unwrap(),original_archive);
    assert!(change.document_changed);assert!(change.document_upserted.is_empty()&&change.document_removed.is_empty());
    assert_eq!(s.execute(KernelCommandV2::CommitPreview{lease}).unwrap().output,KernelOutputV2::Edited{change});
    assert_eq!(s.document_graph(),Some(&candidate));
    assert_eq!(s.body(&EntityIdV2("sentinel".into())).unwrap(),&sentinel);
    let archive=s.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold-paint",&archive).unwrap();
    assert_eq!(cold.document_graph(),Some(&candidate));
    cold.execute(KernelCommandV2::Undo{}).unwrap();assert_eq!(cold.document_graph(),Some(&original_graph));
    cold.execute(KernelCommandV2::Redo{}).unwrap();assert_eq!(cold.document_graph(),Some(&candidate));
    let mut tampered:Value=serde_json::from_str(&archive).unwrap();
    tampered["edits"][1]["document"]["materials"][0]["face_bindings"][0][1]=json!("unrelated-face");
    assert!(KernelSessionV2::import_checkpoint_json("tampered-paint",&tampered.to_string()).is_err());
}
