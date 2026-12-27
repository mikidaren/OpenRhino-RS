//! Pick overlapping native discs with explicit authored output layer and cold replay.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};
fn rpc(r:&mut KernelDocumentRegistryV2,d:&str,op:&str,args:Value)->Value {
    let mut req=json!({"protocolVersion":2,"documentId":d,"op":op});
    req.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    let raw=req.to_string();
    let response=run_session_command_v2(r,&raw);
    println!("CURVE_BOOLEAN_REGIONS_WIRE {}",json!([raw,response]));
    serde_json::from_str(&response).unwrap()
}
fn exec(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64,c:Value)->Value {
    rpc(r,d,"execute",json!({"expectedRevision":rev,"command":c}))
}
fn save(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->String {
    rpc(r,d,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().into()
}
// Replay through the registry, not a local session execute; the raw
// transcript therefore tests the same cold history on Native and WASM.
fn check_history(r: &mut KernelDocumentRegistryV2, cold: &str, revision: u64, before: &str, after: &str) {
    for (i, (op, expected)) in [("undo", before), ("redo", after)].into_iter().enumerate() {
        let rev = revision + i as u64;
        let reply = exec(r, cold, rev, json!({"type":op}));
        assert_eq!(reply["revision"], rev + 1, "{reply}");
        let actual = KernelSessionV2::import_checkpoint_json("actual", &save(r, cold, rev + 1)).unwrap();
        let expected = KernelSessionV2::import_checkpoint_json("expected", expected).unwrap();
        assert_eq!(actual.document_graph(), expected.document_graph());
        assert!(actual.entities().eq(expected.entities()));
    }
}
fn doc(kind:&str,edit:Value)->Value {json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})}
fn uid(n:u64)->String {format!("00000000-0000-0000-0000-{n:012x}")}
fn layer(n:u64)->Value {json!({"id":uid(n),"name":format!("Layer {n}"),"parent":null,"material":null,
    "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})}
fn p(x:f64,y:f64)->Vec3 {Vec3::new(x,y,7.)}

#[test]
fn analytic_region_picks_preview_keep_sources_and_cold_undo_one_layer_write() {
    for (d,combine,expected) in [("separate",false,2),("combine",true,1)] {
        let mut r=KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
        assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
        for (rev,id,x) in [(2,"left",0.),(3,"right",6.)] {
            let frame=Plane{origin:p(x,0.),..Plane::xy()};
            let geometry=json!({"type":"circle","id":id,"placement":frame,"radius":5.});
            assert_eq!(exec(&mut r,d,rev,doc("create_on_layer",json!({"object_id":uid(rev),"layer":uid(10),"geometry":geometry})))["revision"],rev+1);
        }
        let before=save(&mut r,d,4);
        let chart=Plane{origin:p(0.,0.),..Plane::xy()};
        let edit=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
            "sources":["left","right"],"picks":[p(0.,0.),p(3.,0.),p(6.,0.),p(6.,0.)],
            "chart":chart,"combine":combine,"output_prefix":"region","layer":uid(11)}]});
        let preview=exec(&mut r,d,4,json!({"type":"preview","owner":"regions","base_revision":4,"edit":edit}));
        assert_eq!(preview["ok"],true,"{preview}");
        let lease=&preview["result"]["reply"]["output"]["lease"];
        let ids=(1..=expected).map(|i|format!("region:{i}")).collect::<Vec<_>>();
        let read=rpc(&mut r,d,"read",json!({"expectedRevision":4,"previewLease":lease,"entityIds":ids,"chordTolerance":0.001}));
        assert_eq!(read["ok"],true,"{read}");
        assert_eq!(read["result"]["views"].as_array().unwrap().len(),expected);
        assert_eq!(save(&mut r,d,4),before);
        let result=exec(&mut r,d,4,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(result["revision"],5,"{result}");
        let saved=save(&mut r,d,5);
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],5);
        assert_eq!(save(&mut r,&cold,5),saved);
        let shown=rpc(&mut r,&cold,"read",json!({"expectedRevision":5,"chordTolerance":0.001}));
        let rows=shown["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),expected+2);
        for id in &ids {
            let row=rows.iter().find(|r|r["entityId"]==*id).unwrap();
            assert_eq!(row["layer"],uid(11));
        }
        let scene=KernelSessionV2::import_checkpoint_json("regions",&saved).unwrap();
        for id in &ids {
            let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=scene.entity(&EntityIdV2(id.clone())) else {
                panic!("expected one native rational closed boundary for {id}");
            };
            assert!(curve.closed);
            assert_eq!(curve.degree,2);
            assert!(curve.control_points.iter().any(|p| p.weight<1.));
            for i in 0..=64 {
                let (a,b)=curve.domain();
                let q=curve.point_at(a+(b-a)*f64::from(i)/64.);
                assert!((q.z-7.).abs()<=1e-9);
                assert!(((q.distance(p(0.,0.))-5.).abs()).min((q.distance(p(6.,0.))-5.).abs())<=1e-9);
            }
        }
        let old=KernelSessionV2::import_checkpoint_json("sources",&before).unwrap();
        for name in ["left","right"] {
            let id=EntityIdV2(name.into());
            assert_eq!(scene.entity(&id),old.entity(&id));
        }
        check_history(&mut r,&cold,5,&before,&saved);
    }
}

#[test]
fn delete_used_keeps_exact_remainders_and_original_group_in_one_edit() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="used-span";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
    let frame=Plane{origin:p(0.,0.),..Plane::xy()};
    let add=|id,geometry|doc("create_on_layer",json!({"object_id":uid(id),"layer":uid(10),"geometry":geometry}));
    assert_eq!(exec(&mut r,d,2,add(2,json!({"type":"line","id":"rail","start":p(-6.,0.),"end":p(6.,0.)})))["revision"],3);
    assert_eq!(exec(&mut r,d,3,add(3,json!({"type":"arc","id":"cap","placement":frame,"radius":3.,
        "angles":{"min":0.,"max":std::f64::consts::PI}})))["revision"],4);
    assert_eq!(exec(&mut r,d,4,add(4,json!({"type":"line","id":"other","start":p(-6.,5.),"end":p(6.,5.)})))["revision"],5);
    let group=doc("group",json!({"op":"group","id":uid(20),"name":"rails","members":[uid(2),uid(4)]}));
    assert_eq!(exec(&mut r,d,5,group)["revision"],6);
    let before=save(&mut r,d,6);
    let edit=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["rail","cap","other"],"picks":[p(0.,1.)],"chart":frame,
        "combine":true,"delete_input":"used","output_prefix":"region","layer":uid(11)}]});
    let preview=exec(&mut r,d,6,json!({"type":"preview","owner":"used","base_revision":6,"edit":edit}));
    assert_eq!(preview["ok"],true,"{preview}");
    let lease=&preview["result"]["reply"]["output"]["lease"];
    let shown=rpc(&mut r,d,"read",json!({"expectedRevision":6,"previewLease":lease,
        "entityIds":["region:1","rail","region:remain:1:2"],"chordTolerance":0.001}));
    assert_eq!(shown["result"]["views"].as_array().unwrap().len(),3,"{shown}");
    assert_eq!(save(&mut r,d,6),before);
    let done=exec(&mut r,d,6,json!({"type":"commit_preview","lease":lease}));
    assert_eq!(done["revision"],7,"{done}");
    let saved=save(&mut r,d,7);
    let opened=rpc(&mut r,"used-cold","stage_open",json!({"archive":saved}));
    assert_eq!(opened["revision"],7,"{opened}");
    let cold=KernelSessionV2::import_checkpoint_json("used-check",&saved).unwrap();
    for (name,a,b) in [("rail",p(-6.,0.),p(-3.,0.)),("region:remain:1:2",p(3.,0.),p(6.,0.))] {
        assert!(matches!(cold.entity(&EntityIdV2(name.into())),Some(KernelEntityV2::Curve{
            curve:Curve3D::Line{start,end},..}) if start.distance(a)<=1e-9 && end.distance(b)<=1e-9));
    }
    assert!(cold.entity(&EntityIdV2("cap".into())).is_none());
    let graph=cold.document_graph().unwrap();
    assert_eq!(graph.groups[0].members.len(),3);
    let read=rpc(&mut r,d,"read",json!({"expectedRevision":7,"chordTolerance":0.001}));
    let rows=read["result"]["documentGraph"]["objects"].as_array().unwrap();
    for (id,layer) in [("rail",10),("region:remain:1:2",10),("region:1",11)] {
        let row=rows.iter().find(|v|v["entityId"]==id).unwrap();
        assert_eq!(row["layer"],uid(layer));
    }
    check_history(&mut r,"used-cold",7,&before,&saved);
}

#[test]
fn delete_all_retires_only_selected_inputs_after_a_nonempty_result() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="delete-all";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
    let frame=Plane{origin:p(0.,0.),..Plane::xy()};
    let geometry = [
        json!({"type":"circle","id":"left","placement":frame,"radius":5.}),
        json!({"type":"circle","id":"right","placement":Plane{origin:p(6.,0.),..frame},"radius":5.}),
        json!({"type":"line","id":"dangling","start":p(0.,9.),"end":p(2.,9.)}),
        json!({"type":"line","id":"keep","start":p(0.,12.),"end":p(2.,12.)}),
    ];
    for (i,g) in (2u64..).zip(geometry) {
        let add=doc("create_on_layer",json!({"object_id":uid(i),"layer":uid(10),"geometry":g}));
        assert_eq!(exec(&mut r,d,i,add)["revision"],i+1);
    }
    assert_eq!(exec(&mut r,d,6,doc("group",json!({"op":"group","id":uid(20),
        "name":"mixed selection","members":[uid(2),uid(4),uid(5)]})))["revision"],7);
    let before=save(&mut r,d,7);
    let cmd=|picks:Vec<Vec3>|json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["left","right","dangling"],"picks":picks,"chart":frame,"combine":true,
        "delete_input":"all","output_prefix":"lens","layer":uid(11)}]});
    let done=exec(&mut r,d,7,cmd(vec![p(3.,0.),p(3.,0.)]));
    assert_eq!(done["revision"],7,"{done}");
    assert_eq!(save(&mut r,d,7),before);
    let preview=exec(&mut r,d,7,json!({"type":"preview","owner":"all","base_revision":7,"edit":cmd(vec![p(3.,0.)])}));
    assert_eq!(preview["ok"],true,"{preview}");
    let lease=&preview["result"]["reply"]["output"]["lease"];
    let paint=rpc(&mut r,d,"read",json!({"expectedRevision":7,"previewLease":lease,"entityId":"lens:1","chordTolerance":0.001}));
    assert_eq!(paint["result"]["views"][0]["display"]["status"],"ready","{paint}");
    assert_eq!(save(&mut r,d,7),before);
    let commit=exec(&mut r,d,7,json!({"type":"commit_preview","lease":lease}));
    assert_eq!(commit["revision"],8,"{commit}");
    let after=save(&mut r,d,8);
    let cold_doc=rpc(&mut r,"all-cold","stage_open",json!({"archive":after}));
    assert_eq!(cold_doc["revision"],8,"{cold_doc}");
    let cold=KernelSessionV2::import_checkpoint_json("assert-all",&after).unwrap();
    let old=KernelSessionV2::import_checkpoint_json("assert-before",&before).unwrap();
    let keep=EntityIdV2("keep".into());
    assert_eq!(cold.entity(&keep),old.entity(&keep));
    for id in ["left","right","dangling"] {assert!(cold.entity(&EntityIdV2(id.into())).is_none());}
    let out=EntityIdV2("lens:1".into());
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=cold.entity(&out) else {
        panic!("expected a native rational closed lens");
    };
    assert!(curve.closed);
    assert_eq!(curve.degree,2);
    let (a,b)=curve.domain();
    for i in 0..=64 {
        let q=curve.point_at(a+(b-a)*f64::from(i)/64.);
        assert!((q.z-7.).abs()<=1e-9);
        assert!((q.distance(p(0.,0.))-5.).abs().min((q.distance(p(6.,0.))-5.).abs())<=1e-9);
    }
    let graph=cold.document_graph().unwrap();
    assert_eq!(graph.groups[0].members.len(),1);
    assert_eq!(graph.groups[0].members[0].0,uid(5));
    let scene=rpc(&mut r,"all-cold","read",json!({"expectedRevision":8,"chordTolerance":0.001}));
    let rows=scene["result"]["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(),2);
    assert_eq!(rows.iter().find(|v|v["entityId"]=="lens:1").unwrap()["layer"],uid(11));
    check_history(&mut r,"all-cold",8,&before,&after);
}

#[test]
fn authored_arc_pairs_close_on_both_sides_of_zero_without_false_overlap() {
    use std::f64::consts::TAU;
    for (d,lo,join) in [("rounded-overlap",-0.1_f64,0.1),("rounded-gap",-1.,0.3)] {
        let mut r=KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        let mut walls=layer(10);
        walls["name"]=json!("Walls");
        assert_eq!(exec(&mut r,d,0,doc("initialize",walls))["revision"],1);
        assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
        let frame=Plane {origin:p(0.,0.),..Plane::xy()};
        for (i,id,min,max) in [(2,"first",lo,join),(3,"rest",join,TAU+lo),
            (4,"overlap",join-0.01,TAU+lo)] {
            let geometry=json!({"type":"arc","id":id,"placement":frame,"radius":3.,
                "angles":{"min":min,"max":max}});
            let result=exec(&mut r,d,i,doc("create_on_layer",
                json!({"object_id":uid(i),"layer":uid(10),"geometry":geometry})));
            assert_eq!(result["revision"],i+1,"{result}");
        }
        let before=save(&mut r,d,5);
        let edit=|other|json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
            "sources":["first",other],"picks":[p(0.,0.)],"chart":frame,"combine":false,
            "output_prefix":"circle","layer":uid(11)}]});
        let disallowed=exec(&mut r,d,5,edit("overlap"));
        assert_eq!(disallowed["ok"],false,"{disallowed}");
        assert!(disallowed["error"]["message"].as_str().unwrap().contains("overlapping circular support"));
        assert_eq!(save(&mut r,d,5),before);
        let preview=|r:&mut KernelDocumentRegistryV2|exec(r,d,5,json!({"type":"preview","owner":"circle-loop",
            "base_revision":5,"edit":edit("rest")}));
        let first=preview(&mut r);
        assert_eq!(first["ok"],true,"{first}");
        let lease=&first["result"]["reply"]["output"]["lease"];
        let view=rpc(&mut r,d,"read",json!({"expectedRevision":5,"previewLease":lease,
            "entityId":"circle:1","chordTolerance":0.001}));
        let curves=view["result"]["views"].as_array().unwrap();
        assert_eq!(curves.len(),1);
        assert_eq!(curves[0]["entityId"],"circle:1");
        assert_eq!(curves[0]["display"]["status"],"ready");
        assert_eq!(exec(&mut r,d,5,json!({"type":"cancel_preview","lease":lease}))["revision"],5);
        assert_eq!(save(&mut r,d,5),before);

        let next=preview(&mut r);
        let lease=&next["result"]["reply"]["output"]["lease"];
        let done=exec(&mut r,d,5,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(done["revision"],6,"{done}");
        let archive=save(&mut r,d,6);
        let cold=format!("{d}-cold");
        let opened=rpc(&mut r,&cold,"stage_open",json!({"archive":archive}));
        assert_eq!(opened["revision"],6,"{opened}");
        let read=rpc(&mut r,&cold,"read",json!({"expectedRevision":6,"chordTolerance":0.001}));
        let rows=read["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),4);
        assert_eq!(rows.iter().find(|e|e["entityId"]=="circle:1").unwrap()["layer"],uid(11));
        let scene=KernelSessionV2::import_checkpoint_json("loop-replay",&archive).unwrap();
        let out=EntityIdV2("circle:1".into());
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=scene.entity(&out) else {
            panic!("expected one native rational closed curve");
        };
        assert_eq!(curve.degree,2);
        assert!(curve.closed);
        let (a,b)=curve.domain();
        for i in 0..=64 {
            let q=curve.point_at(a+(b-a)*f64::from(i)/64.);
            assert!((q.z-7.).abs()<1e-9 && (q.distance(p(0.,0.))-3.).abs()<1e-9);
        }
        check_history(&mut r,&cold,6,&before,&archive);
    }
}

#[test]
fn same_circle_arcs_with_rotated_and_reversed_frames_close_only_where_authored() {
    use std::f64::consts::TAU;
    let alpha=0.8_f64.atan2(0.6);
    for (d,lo,hi,delta,reverse,expect) in [
        ("rotated-chart-overlap-roundoff",-0.1,0.1,0.,false,"closed"),
        ("rotated-chart-gap-roundoff",-0.2,0.7,0.,false,"closed"),
        ("reversed-chart",-0.1,0.1,0.,true,"closed"),
        ("actual-small-overlap",-0.1,0.1,-1e-8,false,"overlap"),
        ("actual-small-gap",-0.1,0.1,1e-8,false,"gap"),
    ] {
        let mut r=KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        let frame=Plane{origin:p(0.,0.),..Plane::xy()};
        let rotated=Plane{origin:frame.origin,x_axis:Vec3::new(0.6,0.8,0.),
            y_axis:Vec3::new(-0.8,0.6,0.)*(if reverse{-1.}else{1.}),
            normal:Vec3::unit_z()*(if reverse{-1.}else{1.})};
        let (b_min,b_max)=if reverse {
            (alpha-(TAU+lo),alpha-(hi+delta))
        } else {
            (hi+delta-alpha,TAU+lo-alpha)
        };
        for (rev,id,f,min,max) in [(0,"a",frame,lo,hi),(1,"b",rotated,b_min,b_max)] {
            let reply=exec(&mut r,d,rev,json!({"type":"arc","id":id,"placement":f,"radius":3.,
                "angles":{"min":min,"max":max}}));
            assert_eq!(reply["revision"],rev+1,"{reply}");
        }
        let before=save(&mut r,d,2);
        let edit=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
            "sources":["a","b"],"picks":[p(0.,0.)],"chart":frame,"combine":false,
            "output_prefix":"joined"}]});
        let done=exec(&mut r,d,2,edit);
        if expect=="overlap" {
            assert!(done["error"]["message"].as_str().unwrap().contains("overlapping circular support"));
            assert_eq!(save(&mut r,d,2),before);
            continue;
        }
        if expect=="gap" {
            assert_eq!(done["result"]["reply"]["output"]["kind"],"unchanged","{done}");
            assert_eq!(save(&mut r,d,2),before);
            continue;
        }
        assert_eq!(done["revision"],3,"{done}");
        let archive=save(&mut r,d,3);
        let scene=KernelSessionV2::import_checkpoint_json("reoriented",&archive).unwrap();
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
            scene.entity(&EntityIdV2("joined:1".into())) else {panic!("expected one native rational curve")};
        assert!(curve.closed);
        let (a,b)=curve.domain();
        for i in 0..=64 {
            let q=curve.point_at(a+(b-a)*f64::from(i)/64.);
            assert!((q.distance(frame.origin)-3.).abs()<1e-9);
        }
    }
}

#[test]
fn authored_rotated_arc_used_replays_literal_source_intervals_and_layer_bindings() {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let d = "rotated-used";
    let mut r = KernelDocumentRegistryV2::default();
    let frame = Plane { origin:p(0.,0.), ..Plane::xy() };
    let rotated = Plane {
        x_axis:Vec3::new(0.6,0.8,0.),
        y_axis:Vec3::new(-0.8,0.6,0.),
        ..frame
    };
    let alpha = 0.8_f64.atan2(0.6);
    let lo = 0.1-alpha;
    let hi = TAU-0.1-alpha;
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    let create_layer=doc("layer",json!([{"kind":"create","layer":layer(11)}]));
    assert_eq!(exec(&mut r,d,1,create_layer)["revision"],2);
    for (rev,geometry) in [
        (2,json!({"type":"arc","id":"short","placement":frame,"radius":3.,"angles":{"min":-0.1,"max":0.1}})),
        (3,json!({"type":"arc","id":"rotated","placement":rotated,"radius":3.,"angles":{"min":lo,"max":hi}})),
        (4,json!({"type":"line","id":"knife","start":p(0.,-5.),"end":p(0.,5.)})),
    ] {
        let add=doc("create_on_layer",json!({"object_id":uid(rev),"layer":uid(10),"geometry":geometry}));
        let reply=exec(&mut r,d,rev,add);
        assert_eq!(reply["revision"],rev+1,"{reply}");
    }
    let before=save(&mut r,d,5);
    let edit=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["short","rotated","knife"],"picks":[p(-1.,0.)],"chart":frame,
        "combine":true,"delete_input":"used","output_prefix":"picked","layer":uid(11)}]});
    let result=exec(&mut r,d,5,json!({"type":"preview","owner":"rotated-used","base_revision":5,"edit":edit}));
    assert_eq!(result["ok"],true,"{result}");
    let lease=&result["result"]["reply"]["output"]["lease"];
    let shown=rpc(&mut r,d,"read",json!({"expectedRevision":5,"previewLease":lease,
        "entityId":"picked:1","chordTolerance":0.001}));
    assert_eq!(shown["result"]["views"][0]["display"]["status"],"ready","{shown}");
    let result=exec(&mut r,d,5,json!({"type":"commit_preview","lease":lease}));
    assert_eq!(result["revision"],6,"{result}");
    let after=save(&mut r,d,6);
    let cold="rotated-used-cold";
    let opened=rpc(&mut r,cold,"stage_open",json!({"archive":after}));
    assert_eq!(opened["revision"],6,"{opened}");

    let original=KernelSessionV2::import_checkpoint_json("original-rotated",&before).unwrap();
    let committed=KernelSessionV2::import_checkpoint_json("committed-rotated",&after).unwrap();
    let short=EntityIdV2("short".into());
    assert_eq!(committed.entity(&short),original.entity(&short));
    let halves = [
        ("rotated",lo,FRAC_PI_2-alpha,true),
        ("picked:remain:2:2",3.*FRAC_PI_2-alpha,hi,false),
    ];
    for (id,min,max,first) in halves {
        let Some(KernelEntityV2::Curve{curve:Curve3D::Arc{frame,radius,angles},..})=
            committed.entity(&EntityIdV2(id.into())) else {panic!("missing native residual {id}")};
        assert_eq!((*frame,*radius),(rotated,3.));
        if first {
            assert_eq!(angles.min,min);
            assert!((angles.max-max).abs()<=1e-12);
        } else {
            assert!((angles.min-min).abs()<=1e-12);
            assert_eq!(angles.max,max);
        }
    }
    assert!(matches!(committed.entity(&EntityIdV2("picked:1".into())),
        Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve{curve},..}) if curve.closed && curve.degree==2));
    let read=rpc(&mut r,cold,"read",json!({"expectedRevision":6,"chordTolerance":0.001}));
    let rows=read["result"]["documentGraph"]["objects"].as_array().unwrap();
    for (id,layer) in [("short",10),("rotated",10),("picked:remain:2:2",10),
        ("knife",10),("picked:remain:3:2",10),("picked:1",11)] {
        let row=rows.iter().find(|e|e["entityId"]==id).unwrap_or_else(||panic!("missing authored row {id}"));
        assert_eq!(row["layer"],uid(layer));
        if id=="rotated" {assert_eq!(row["id"],uid(3));}
    }
    check_history(&mut r,cold,6,&before,&after);
}

#[test]
fn linear_regions_derive_the_world_plane_without_a_matching_chart() {
    let reversed = Plane { y_axis: -Vec3::unit_y(), normal: -Vec3::unit_z(), ..Plane::xy() };
    for (d, origin, u, chart, skew) in [
        ("raised-line-region", p(0., 0.), Vec3::new(10., 0., 0.), Plane::xy(), false),
        ("tilted-line-region", p(2., 3.), Vec3::new(8., 0., 6.), Plane::xy(), false),
        ("distant-tilted-line-region", Vec3::new(67_108_864., -33_554_432., 16_777_216.),
            Vec3::new(8., 0., 6.), reversed, false),
        ("nonplanar-line-region", p(2., 3.), Vec3::new(8., 0., 6.), Plane::xy(), true),
    ] {
        let mut r = KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r, d, "open", json!({}))["revision"], 0);
        assert_eq!(exec(&mut r, d, 0, doc("initialize", layer(10)))["revision"], 1);
        assert_eq!(exec(&mut r, d, 1, doc("layer", json!([{"kind":"create","layer":layer(11)}])))["revision"], 2);
        let v = Vec3::new(0., 10., 0.);
        let normal = u.cross(v).normalize();
        let offset = if skew { normal * 0.01 } else { Vec3::zero() };
        let corners = [origin, origin + u, origin + u + v + offset, origin + v];
        let ids = ["south", "east", "north", "west"];
        for (i, id) in ids.into_iter().enumerate() {
            let rev = 2 + i as u64;
            let geometry = json!({"type":"line","id":id,"start":corners[i],"end":corners[(i+1)%4]});
            let result = exec(&mut r, d, rev, doc("create_on_layer",
                json!({"object_id":uid(rev),"layer":uid(10),"geometry":geometry})));
            assert_eq!(result["revision"], rev + 1, "{result}");
        }
        let before = save(&mut r, d, 6);
        // Region picks keep their orthogonal projection onto the actual source plane.
        let pick = origin + (u + v) * 0.5 + normal * 2.;
        let edit = json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
            "sources":ids,"picks":[pick],"chart":chart,"combine":true,"output_prefix":"region","layer":uid(11)}]});
        let preview = exec(&mut r, d, 6, json!({"type":"preview","owner":"regions","base_revision":6,"edit":edit}));
        if skew {
            assert_eq!(preview["ok"], false, "{preview}");
            assert!(preview["error"]["message"].as_str().unwrap().contains("must share one plane"));
            assert_eq!(save(&mut r, d, 6), before);
            continue;
        }

        assert_eq!(preview["ok"], true, "{preview}");
        let lease = &preview["result"]["reply"]["output"]["lease"];
        let read = rpc(&mut r, d, "read", json!({"expectedRevision":6,"previewLease":lease,
            "entityIds":["region:1"],"chordTolerance":0.001}));
        assert_eq!(read["ok"], true, "{read}");
        assert_eq!(read["result"]["views"].as_array().unwrap().len(), 1);
        assert_eq!(save(&mut r, d, 6), before);
        let result = exec(&mut r, d, 6, json!({"type":"commit_preview","lease":lease}));
        assert_eq!(result["revision"], 7, "{result}");
        let saved = save(&mut r, d, 7);
        let cold = format!("{d}-cold");
        let opened = rpc(&mut r, &cold, "stage_open", json!({"archive":saved}));
        assert_eq!(opened["revision"], 7, "{opened}");
        assert_eq!(save(&mut r, &cold, 7), saved);
        let shown = rpc(&mut r, &cold, "read", json!({"expectedRevision":7,"chordTolerance":0.001}));
        let rows = shown["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().any(|row| row["entityId"] == "region:1" && row["layer"] == uid(11)));
        for id in ids {
            assert!(rows.iter().any(|row| row["entityId"] == id && row["layer"] == uid(10)));
        }
        let scene = KernelSessionV2::import_checkpoint_json("linear-region", &saved).unwrap();
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
            scene.entity(&EntityIdV2("region:1".into())) else { panic!("expected a native closed linear boundary"); };
        assert!(curve.closed);
        assert_eq!(curve.degree, 1);
        assert_eq!(curve.control_points.len(), 5);
        let poles = &curve.control_points;
        assert_eq!(poles[0].pos, poles[4].pos);
        for corner in corners {
            assert!(poles[..4].iter().any(|p| p.weight == 1. && p.pos.distance(corner) <= 1e-9));
        }
        check_history(&mut r, &cold, 7, &before, &saved);
    }
}

#[test]
fn native_lens_can_be_selected_again_with_a_line_and_keep_original_rational_parameters() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="make-native-lens";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
    let add=|n,geometry| doc("create_on_layer",json!({"object_id":uid(n),"layer":uid(10),"geometry":geometry}));
    let chart=Plane{origin:p(0.,0.),..Plane::xy()};
    for (rev,id,x) in [(2,"left",0.),(3,"right",6.)] {
        let geometry=json!({"type":"circle","id":id,"placement":Plane{origin:p(x,0.),..chart},"radius":5.});
        assert_eq!(exec(&mut r,d,rev,add(rev,geometry))["revision"],rev+1);
    }
    let lens=exec(&mut r,d,4,json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["left","right"],"picks":[p(3.,0.)],"chart":chart,"combine":true,
        "delete_input":"all","output_prefix":"lens","layer":uid(11)}]}));
    assert_eq!(lens["revision"],5,"{lens}");
    assert_eq!(exec(&mut r,d,5,add(5,json!({"type":"line","id":"knife","start":p(0.,1.),"end":p(6.,1.)})))["revision"],6);
    let before=save(&mut r,d,6);
    let lens_id=EntityIdV2("lens:1".into());
    let original=KernelSessionV2::import_checkpoint_json("original-lens",&before).unwrap();
    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve:lens},..})=original.entity(&lens_id)
        else {panic!("expected original analytic rational lens");};
    assert!(lens.closed);

    for mode in ["no","used","all"] {
        let d=format!("reselect-lens-{mode}");
        assert_eq!(rpc(&mut r,&d,"stage_open",json!({"archive":before}))["revision"],6);
        let edit=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
            "sources":["lens:1","knife"],"picks":[p(3.,2.5)],"chart":chart,"combine":true,
            "delete_input":mode,"output_prefix":"upper","layer":uid(10)}]});
        let preview=exec(&mut r,&d,6,json!({"type":"preview","owner":"lens-region","base_revision":6,"edit":edit}));
        assert_eq!(preview["ok"],true,"{preview}");
        let lease=&preview["result"]["reply"]["output"]["lease"];
        let read=rpc(&mut r,&d,"read",json!({"expectedRevision":6,"previewLease":lease,
            "entityIds":["upper:1"],"chordTolerance":0.001}));
        assert_eq!(read["result"]["views"][0]["display"]["status"],"ready","{read}");
        assert_eq!(save(&mut r,&d,6),before);
        let done=exec(&mut r,&d,6,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(done["revision"],7,"{done}");
        let saved=save(&mut r,&d,7);
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],7);
        assert_eq!(save(&mut r,&cold,7),saved);
        let shown=rpc(&mut r,&cold,"read",json!({"expectedRevision":7,"chordTolerance":0.001}));
        let rows=shown["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert!(rows.iter().any(|row| row["entityId"]=="upper:1" && row["layer"]==uid(10)));
        let scene=KernelSessionV2::import_checkpoint_json("upper-lens",&saved).unwrap();
        let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve:upper},..})=
            scene.entity(&EntityIdV2("upper:1".into())) else {panic!("expected exact rational/linear boundary");};
        assert!(upper.closed && upper.degree==2);
        let (a,b)=upper.domain();
        for i in 0..=40 {
            let q=upper.point_at(a+(b-a)*f64::from(i)/40.);
            assert!((q.z-7.).abs()<=1e-9 && q.y>=1.-1e-9);
            assert!((q.y-1.).abs().min((q.distance(p(0.,0.))-5.).abs())
                .min((q.distance(p(6.,0.))-5.).abs())<=1e-9);
        }
        match mode {
            "no" => assert_eq!(scene.entity(&lens_id),original.entity(&lens_id)),
            "all" => assert!(scene.entity(&lens_id).is_none() && scene.entity(&EntityIdV2("knife".into())).is_none()),
            _ => {
                let mut ranges=Vec::new();
                for id in ["lens:1","upper:remain:1:2"] {
                    assert!(rows.iter().any(|row| row["entityId"]==id && row["layer"]==uid(11)));
                    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
                        scene.entity(&EntityIdV2(id.into())) else {panic!("expected untouched rational component");};
                    let (a,b)=curve.domain();
                    ranges.push([a,b]);
                    for f in [0.,0.15,0.57,1.] {
                        let t=(b-a).mul_add(f,a);
                        assert!(curve.point_at(t).distance(lens.point_at(t))<=1e-9);
                    }
                }
                assert!(ranges[0][1]<ranges[1][0]);
                for t in [ranges[0][1],ranges[1][0]] {
                    assert!((lens.point_at(t).y-1.).abs()<=1e-9);
                }
            }
        }
        check_history(&mut r,&cold,7,&before,&saved);
    }

    let noncircular=add(6,json!({"type":"nurbs_curve","id":"not-circle","degree":2,"closed":false,
        "knots":[0.,0.,0.,1.,1.,1.],"controls":[[0.,0.,7.,1.],[1.,2.,7.,0.75],[2.,0.,7.,1.]]}));
    assert_eq!(exec(&mut r,d,6,noncircular)["revision"],7);
    let before=save(&mut r,d,7);
    let rejected=exec(&mut r,d,7,json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["not-circle","knife"],"picks":[p(1.,0.5)],"chart":chart,"combine":true,
        "output_prefix":"bad","layer":uid(10)}]}));
    assert_eq!(rejected["ok"],false,"{rejected}");
    assert!(rejected["error"]["message"].as_str().unwrap().contains("certified circular or straight"));
    assert_eq!(save(&mut r,d,7),before);
}

#[test]
fn rational_circle_contacts_follow_the_literal_authored_hulls() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="rational-literal-contact";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
    for (rev,id,x) in [(2,"a",0.),(3,"b",2.)] {
        let frame=Plane { origin: Vec3::new(x,0.,0.), ..Plane::xy() };
        let curve=tomo_nurbs::NurbsCurve::circle_on_plane(frame,1.).unwrap();
        let controls=curve.control_points.iter().map(|p|[p.pos.x,p.pos.y,p.pos.z,p.weight]).collect::<Vec<_>>();
        let geometry=json!({"type":"nurbs_curve","id":id,"degree":2,"controls":controls,
            "knots":curve.knots,"closed":true});
        let add=doc("create_on_layer",json!({"object_id":uid(rev),"layer":uid(10),"geometry":geometry}));
        assert_eq!(exec(&mut r,d,rev,add)["revision"],rev+1);
    }
    let before=save(&mut r,d,4);
    let cmd=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["a","b"],"picks":[Vec3::zero(),Vec3::new(2.,0.,0.)],"chart":Plane::xy(),
        "combine":true,"output_prefix":"contact","layer":uid(11)}]});
    let preview=exec(&mut r,d,4,json!({"type":"preview","owner":"contact","base_revision":4,"edit":cmd}));
    assert_eq!(preview["ok"],true,"{preview}");
    let lease=&preview["result"]["reply"]["output"]["lease"];
    let shown=rpc(&mut r,d,"read",json!({"expectedRevision":4,"previewLease":lease,
        "entityIds":["contact:1","contact:2"],"chordTolerance":0.001}));
    let views=shown["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    assert!(views.iter().all(|v|v["display"]["status"]=="ready"),"{shown}");
    assert_eq!(save(&mut r,d,4),before);
    let committed=exec(&mut r,d,4,json!({"type":"commit_preview","lease":lease}));
    assert_eq!(committed["revision"],5,"{committed}");
    let saved=save(&mut r,d,5);
    let scene=KernelSessionV2::import_checkpoint_json("contact-shapes",&saved).unwrap();
    let mut circles=Vec::new();
    for id in ["contact:1","contact:2"] {
        let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
            scene.entity(&EntityIdV2(id.into())) else {panic!("expected two closed native boundaries");};
        assert!(curve.closed && curve.degree==2);
        let (a,b)=curve.domain();
        let samples=(0..=32).map(|i|curve.point_at(a+(b-a)*f64::from(i)/32.)).collect::<Vec<_>>();
        let center=[0.,2.].into_iter().find(|&x|samples.iter().all(|q|
            q.z.abs()<=1e-9 && (q.distance(Vec3::new(x,0.,0.))-1.).abs()<=1e-9)).unwrap();
        circles.push(center);
    }
    assert_ne!(circles[0],circles[1]);
    let cold="rational-contact-cold";
    assert_eq!(rpc(&mut r,cold,"stage_open",json!({"archive":saved}))["revision"],5);
    assert_eq!(save(&mut r,cold,5),saved);
    check_history(&mut r,cold,5,&before,&saved);
}

#[test]
fn a_long_quadratic_is_not_straightened_past_model_tolerance() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="large-radius-not-straight";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    let quadratic=json!({"type":"nurbs_curve","id":"bow","degree":2,"closed":false,
        "controls":[[0.,0.,0.,1.],[5e6,6e-9,0.,1.],[1e7,0.,0.,1.]],"knots":[0.,0.,0.,1.,1.,1.]});
    for (rev,g) in [
        (1,quadratic),
        (2,json!({"type":"line","id":"up","start":Vec3::new(1e7,0.,0.),"end":Vec3::new(1e7,1.,0.)})),
        (3,json!({"type":"line","id":"return","start":Vec3::new(1e7,1.,0.),"end":Vec3::zero()})),
    ] {
        assert_eq!(exec(&mut r,d,rev,doc("create_on_layer",
            json!({"object_id":uid(rev),"layer":uid(10),"geometry":g})))["revision"],rev+1);
    }
    let before=save(&mut r,d,4);
    let scene=KernelSessionV2::import_checkpoint_json("bow-source",&before).unwrap();
    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
        scene.entity(&EntityIdV2("bow".into())) else {panic!("expected native quadratic");};
    assert!((curve.point_at(0.5).y-3e-9).abs()<=1e-16);
    let rejected=exec(&mut r,d,4,json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["bow","up","return"],"picks":[Vec3::new(5e6,0.25,0.)],"chart":Plane::xy(),
        "combine":true,"output_prefix":"not-triangle","layer":uid(10)}]}));
    assert_eq!(rejected["ok"],false,"{rejected}");
    assert!(rejected["error"]["message"].as_str().unwrap().contains("certified circular or straight"));
    assert_eq!(save(&mut r,d,4),before);
}

#[test]
fn authored_tilted_ellipse_and_finite_line_select_exact_regions_and_keep_rational_remainders() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="authored-ellipse-and-knife";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    assert_eq!(exec(&mut r,d,1,doc("layer",json!([{"kind":"create","layer":layer(11)}])))["revision"],2);
    let frame=Plane {origin:Vec3::new(12.,-4.,7.),x_axis:Vec3::new(0.8,0.,0.6),
        y_axis:Vec3::unit_y(),normal:Vec3::new(-0.6,0.,0.8)};
    let prep=rpc(&mut r,d,"prepare_surface_feature",json!({"expectedRevision":2,
        "feature":{"type":"ellipse","bodyId":"oval","frame":frame,"radiusX":5.,"radiusY":3.}}));
    let authored=&prep["result"]["command"];
    assert_eq!(authored["type"],"nurbs_curve","{prep}");
    let add=|n,geometry| doc("create_on_layer",json!({"object_id":uid(n),"layer":uid(10),"geometry":geometry}));
    assert_eq!(exec(&mut r,d,2,add(2,authored.clone()))["revision"],3);
    let [start,end]=[frame.point_at(-8.,1.5),frame.point_at(8.,1.5)];
    assert_eq!(exec(&mut r,d,3,add(3,json!({"type":"line","id":"knife","start":start,"end":end})))["revision"],4);
    let before=save(&mut r,d,4);
    let source=KernelSessionV2::import_checkpoint_json("original-ellipse",&before).unwrap();
    let oval=EntityIdV2("oval".into());
    let knife=EntityIdV2("knife".into());
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve:original},..})=source.entity(&oval)
        else {panic!("expected authored rational ellipse");};
    for (d,mode,combine,both,count) in [
        ("ellipse-top","no",true,false,1),
        ("ellipse-used","used",true,false,1),
        ("ellipse-all","all",true,false,1),
        ("ellipse-two-cells","used",false,true,2),
        ("ellipse-combined","used",true,true,1),
    ] {
        assert_eq!(rpc(&mut r,d,"stage_open",json!({"archive":before}))["revision"],4);
        let mut picks=vec![frame.point_at(0.,2.)];
        if both {picks.push(frame.origin);}
        let edit=json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
            "sources":["oval","knife"],"picks":picks,"chart":Plane::xy(),"combine":combine,
            "delete_input":mode,"output_prefix":"picked","layer":uid(11)}]});
        let preview=exec(&mut r,d,4,json!({"type":"preview","owner":"ellipse-regions","base_revision":4,"edit":edit}));
        assert_eq!(preview["ok"],true,"{preview}");
        let lease=&preview["result"]["reply"]["output"]["lease"];
        let ids=(1..=count).map(|i|format!("picked:{i}")).collect::<Vec<_>>();
        let shown=rpc(&mut r,d,"read",json!({"expectedRevision":4,"previewLease":lease,
            "entityIds":ids,"chordTolerance":0.001}));
        assert_eq!(shown["ok"],true,"{shown}");
        assert_eq!(shown["revision"],4);
        let preview_views=shown["result"]["views"].as_array().unwrap();
        assert_eq!(preview_views.len(),count);
        for (id,view) in ids.iter().zip(preview_views) {
            assert_eq!(view["entityId"].as_str(),Some(id.as_str()));
            let display=&view["display"];
            assert_eq!(display["status"],"ready","{view}");
            assert_eq!(display["kind"],"curve","{view}");
            assert_eq!(display["representation"],"nurbs_polyline","{view}");
            assert!(display["positions"].as_array().is_some_and(|p|p.len()>2),"{view}");
        }
        assert_eq!(save(&mut r,d,4),before);
        let commit=exec(&mut r,d,4,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(commit["revision"],5,"{commit}");
        let saved=save(&mut r,d,5);
        let scene=KernelSessionV2::import_checkpoint_json("ellipse-region",&saved).unwrap();
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],5);
        assert_eq!(save(&mut r,&cold,5),saved);
        let rows=rpc(&mut r,&cold,"read",json!({"expectedRevision":5,"chordTolerance":0.001}));
        let rows=rows["result"]["documentGraph"]["objects"].as_array().unwrap();
        for (id,view) in ids.into_iter().zip(preview_views) {
            for namespace in [d,cold.as_str()] {
                let committed=rpc(&mut r,namespace,"read",json!({"expectedRevision":5,
                    "entityId":id,"chordTolerance":0.001}));
                assert_eq!(committed["ok"],true,"{committed}");
                assert_eq!(committed["revision"],5);
                assert_eq!(committed["result"]["views"].as_array().unwrap().as_slice(),
                    std::slice::from_ref(view),"{namespace}: {id}");
            }
            assert!(rows.iter().any(|r|r["entityId"]==id && r["layer"]==uid(11)));
            let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
                scene.entity(&EntityIdV2(id)) else {panic!("expected exact rational result");};
            assert!(curve.closed && curve.degree==2);
            let (a,b)=curve.domain();
            for i in 0..=40 {
                let q=curve.point_at(a+(b-a)*f64::from(i)/40.)-frame.origin;
                let (x,y)=(q.dot(frame.x_axis),q.dot(frame.y_axis));
                assert!(q.dot(frame.normal).abs()<=1e-9);
                assert!((x*x/25.+y*y/9.-1.).abs().min((y-1.5).abs())<=1e-9);
                if !both {assert!(y>=1.5-1e-9);}
            }
        }
        match (mode,both,combine) {
            ("no",_,_) => {
                assert_eq!(scene.entity(&oval),source.entity(&oval));
                assert_eq!(scene.entity(&knife),source.entity(&knife));
            }
            ("all",_,_) => assert!(scene.entity(&oval).is_none()&&scene.entity(&knife).is_none()),
            ("used",true,true) => {
                assert!(scene.entity(&oval).is_none());
                assert_eq!(scene.entity(&knife),source.entity(&knife));
            }
            ("used",false,_) => {
                let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=scene.entity(&oval)
                    else {panic!("expected one original unwrapped rational remainder");};
                assert!(!curve.closed);
                let (a,b)=curve.domain();
                assert!(a<1.&&b>1.);
                for f in [0.,0.2,0.72,1.] {
                    let t=(b-a).mul_add(f,a);
                    assert!(curve.point_at(t).distance(original.point_at(if t>1. {t-1.} else {t}))<=1e-9);
                }
                for (i,t) in [a,b].into_iter().enumerate() {
                    let q=curve.point_at(t)-frame.origin;
                    let x=5.*3_f64.sqrt()*0.5*if i==0 {-1.} else {1.};
                    assert!((q.dot(frame.x_axis)-x).abs()<=1e-9 && (q.dot(frame.y_axis)-1.5).abs()<=1e-9);
                }
                for id in ["oval","knife","picked:remain:2:2"] {
                    assert!(rows.iter().any(|r|r["entityId"]==id&&r["layer"]==uid(10)));
                }
            }
            _ => {
                assert!(scene.entity(&oval).is_none());
                assert!(scene.entity(&knife).is_some()); // the untouched knife tail remains
            }
        }
        check_history(&mut r,&cold,5,&before,&saved);
    }
}

#[test]
fn perturbed_affine_ellipse_cannot_remove_a_knife_above_its_authored_hull() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="ellipse-real-hull";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,d,0,doc("initialize",layer(10)))["revision"],1);
    let prepared=rpc(&mut r,d,"prepare_surface_feature",json!({"expectedRevision":1,
        "feature":{"type":"ellipse","bodyId":"oval","frame":Plane::xy(),"radiusX":5.,"radiusY":3.}}));
    let mut geometry=prepared["result"]["command"].clone();
    assert_eq!(geometry["type"],"nurbs_curve","{prepared}");
    geometry["controls"][6][1]=json!(-3.-1e-9);
    let add=|n,geometry|doc("create_on_layer",json!({"object_id":uid(n),"layer":uid(10),"geometry":geometry}));
    assert_eq!(exec(&mut r,d,1,add(1,geometry))["revision"],2);
    let y=3.+2.5e-10;
    assert_eq!(exec(&mut r,d,2,add(2,json!({"type":"line","id":"knife",
        "start":Vec3::new(-1.,y,0.),"end":Vec3::new(1.,y,0.)})))["revision"],3);
    let before=save(&mut r,d,3);
    let original=KernelSessionV2::import_checkpoint_json("original-tilted-ellipse",&before).unwrap();
    let oval=EntityIdV2("oval".into());
    let knife=EntityIdV2("knife".into());
    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=original.entity(&oval)
        else {panic!("expected authored quadratic ellipse");};
    assert!(curve.control_points.iter().all(|p|p.pos.y<=3.&&p.weight>0.));
    let done=exec(&mut r,d,3,json!({"type":"curve_edit","edits":[{"operation":"curve_boolean_regions",
        "sources":["oval","knife"],"picks":[Vec3::zero()],"chart":Plane::xy(),"combine":true,
        "delete_input":"used","output_prefix":"whole","layer":uid(10)}]}));
    assert_eq!(done["revision"],4,"{done}");
    let saved=save(&mut r,d,4);
    let after=KernelSessionV2::import_checkpoint_json("whole-ellipse",&saved).unwrap();
    assert!(after.entity(&oval).is_none());
    assert_eq!(after.entity(&knife),original.entity(&knife));
    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve:whole},..})=
        after.entity(&EntityIdV2("whole:1".into())) else {panic!("expected unchanged full boundary");};
    assert_eq!(whole.knots,curve.knots);
    assert_eq!(whole.control_points,curve.control_points);
}
