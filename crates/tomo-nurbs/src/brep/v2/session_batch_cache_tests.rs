//! Mixed arrays exercise the actual session and owned J4 cache receipt path.
use super::*;
use super::session_batch_types::{BatchArrayPatternV2,BatchDestinationV2,BatchTargetV2};
use crate::brep::v2::{ParameterRange,projection::{ProjectionFrame,ProjectionView}};
use tomo_geom::Plane;

fn eid(name:impl Into<String>)->EntityIdV2 { EntityIdV2(name.into()) }
fn pose(p:Vec3)->RigidPlacement {
    RigidPlacement::try_from(Plane{origin:p,..Plane::xy()}).unwrap()
}
#[test]
fn batch_array_200_mixed_indexed_preview_cancel_commit_cold() {
    let mut s=KernelSessionV2::new("mixed-array-cache").unwrap();
    let mut sources=Vec::new();
    for i in 0..50 {
        let p=Vec3::new(0.,8.*i as f64,0.);
        let b=eid(format!("body-{i}")); let l=eid(format!("line-{i}"));
        let a=eid(format!("arc-{i}")); let n=eid(format!("nurbs-{i}"));
        for (id,c) in [
            (b.clone(),KernelCommandV2::Box{id:BodyId(b.0.clone()),placement:pose(p),width:2.,depth:3.,height:4.}),
            (l.clone(),KernelCommandV2::Line{id:l.clone(),start:p+Vec3::new(3.,0.,0.),end:p+Vec3::new(4.,1.,0.)}),
            (a.clone(),KernelCommandV2::Arc{id:a.clone(),placement:pose(p+Vec3::new(6.,0.,0.)),radius:1.,
                angles:ParameterRange{min:0.,max:std::f64::consts::FRAC_PI_2}}),
            (n.clone(),KernelCommandV2::NurbsCurve{id:n.clone(),degree:2,knots:vec![0.,0.,0.,1.,1.,1.],
                controls:vec![[8.,p.y,0.,1.],[9.,p.y+1.,0.,0.5],[10.,p.y,0.,1.]],closed:false}),
        ] {s.execute(c).unwrap();sources.push(id);}
    }
    assert_eq!(sources.len(),200);
    let original=s.entities.clone();
    let checkpoint=s.export_checkpoint_json().unwrap();
    let rev=s.revision();
    let (mut owned,initial)=IndexedKernelSessionV2::new(s,ProjectionFrame::new(ProjectionView::Top).unwrap(),0.01).unwrap();
    assert_eq!((initial.dirty_bodies,initial.dirty_curves),(50,150));
    let b=eid("body-0"); let l=eid("line-0");
    let (old_display,old_edges,old_topo)=match owned.cache().unwrap().entry(&b).unwrap() {
        CachedProjection::Body {display,exact_edges,topology} =>
            (display.as_ref().unwrap().clone(),exact_edges.as_ref().unwrap().clone(),topology.clone()),
        _=>panic!("expected body projection")
    };
    let old_line=match owned.cache().unwrap().entry(&l).unwrap() {
        CachedProjection::Curve {projection}=>projection.as_ref().unwrap().clone(),
        _=>panic!("expected exact curve projection")
    };
    let output_ids:Vec<_>=sources.iter().map(|id|eid(format!("copy-{}",id.0))).collect();
    let cmd=KernelCommandV2::ArrayBatch {
        targets:sources.iter().map(|id|BatchTargetV2::Entity{id:id.clone()}).collect(),
        pattern:BatchArrayPatternV2::Linear{world_step:Vec3::new(100.,0.,0.),copies:1},
        outputs:output_ids.iter().map(|id|BatchDestinationV2::Entity{entity_id:id.clone(),object_id:None}).collect()
    };
    let preview=|edit:KernelCommandV2|KernelCommandV2::Preview{owner:"array-drag".into(),base_revision:rev,edit:Box::new(edit)};
    let draft=owned.execute(rev,preview(cmd.clone())).unwrap();
    let draft_stats=draft.cache_update.unwrap();
    assert_eq!((draft_stats.dirty_bodies,draft_stats.dirty_curves,draft_stats.index_rebuilds),(0,0,0));
    let KernelOutputV2::Preview{lease,change}=draft.reply.output else {panic!("preview expected")};
    assert_eq!(change.upserted,output_ids);
    assert_eq!(owned.session().export_checkpoint_json().unwrap(),checkpoint);
    assert_eq!(owned.session().entities().count(),200);
    let p=owned.session().preview_entity(&lease,&output_ids[0]).unwrap().unwrap().body().unwrap();
    assert_eq!(p.placement.frame().origin,Vec3::new(100.,0.,0.));
    owned.execute(rev,KernelCommandV2::CancelPreview{lease:lease.clone()}).unwrap();
    assert!(owned.session().preview_entity(&lease,&output_ids[0]).is_err());
    assert_eq!(owned.session().export_checkpoint_json().unwrap(),checkpoint);
    let draft=owned.execute(rev,preview(cmd)).unwrap();
    let KernelOutputV2::Preview{lease:new_lease,..}=draft.reply.output else {panic!("preview expected")};
    assert_ne!(new_lease,lease);
    assert!(owned.execute(rev,KernelCommandV2::CommitPreview{lease}).is_err());
    let done=owned.execute(rev,KernelCommandV2::CommitPreview{lease:new_lease}).unwrap();
    assert_eq!(done.reply.revision,rev+1);
    let KernelOutputV2::Edited{change}=done.reply.output else {panic!("commit expected")};
    assert_eq!(change.upserted,output_ids);
    let stats=done.cache_update.unwrap();
    assert_eq!((stats.dirty_bodies,stats.dirty_curves,stats.clean_reused,stats.identity_checks,stats.index_rebuilds),
        (50,150,200,200,1));
    assert_eq!(owned.session().entities().count(),400);
    for (id,source) in &original {
        assert!(Arc::ptr_eq(source,&owned.session().entities[id]));
    }
    match owned.cache().unwrap().entry(&b).unwrap() {
        CachedProjection::Body{display,exact_edges,topology}=>{
            assert!(Arc::ptr_eq(&old_display,display.as_ref().unwrap()));
            assert!(Arc::ptr_eq(&old_edges,exact_edges.as_ref().unwrap()));
            assert!(Arc::ptr_eq(&old_topo,topology));
        },_=>panic!("body cache")
    }
    match owned.cache().unwrap().entry(&l).unwrap() {
        CachedProjection::Curve{projection}=>assert!(Arc::ptr_eq(&old_line,projection.as_ref().unwrap())),
        _=>panic!("curve cache")
    }
    let committed=owned.session().export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("cold",&committed).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(),committed);
    cold.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(cold.entities().count(),200);
    cold.execute(KernelCommandV2::Redo{}).unwrap();
    assert_eq!(cold.entities().count(),400);
    for id in &output_ids {assert_eq!(cold.entity(id),owned.session().entity(id));}
    let undo=owned.execute(rev+1,KernelCommandV2::Undo{}).unwrap().cache_update.unwrap();
    assert_eq!((undo.removed,undo.dirty_bodies,undo.dirty_curves,undo.clean_reused),(200,0,0,200));
    let redo=owned.execute(rev+2,KernelCommandV2::Redo{}).unwrap().cache_update.unwrap();
    assert_eq!((redo.dirty_bodies,redo.dirty_curves,redo.clean_reused),(50,150,200));
    for (id,source) in &original {assert!(Arc::ptr_eq(source,&owned.session().entities[id]));}
}
