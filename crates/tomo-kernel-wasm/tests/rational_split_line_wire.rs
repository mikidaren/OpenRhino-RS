//! Finite line cutters split the native weighted target at its own parameters.
use serde_json::{json,Value};
use tomo_geom::{Plane,Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::{brep::v2::{command::{EntityIdV2,KernelEntityV2},session::KernelSessionV2,Curve3D},NurbsCurve};

const WALLS:&str="00000000-0000-4000-8000-000000000010";
fn rpc(r:&mut KernelDocumentRegistryV2,doc:&str,op:&str,fields:Value)->Value{
    let mut req=json!({"protocolVersion":2,"documentId":doc,"op":op});
    req.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw=req.to_string();
    let out=run_session_command_v2(r,&raw);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}",json!([raw,out]));
    }
    serde_json::from_str(&out).unwrap()
}
fn exec(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64,command:Value)->Value{
    rpc(r,d,"execute",json!({"expectedRevision":rev,"command":command}))
}
fn archive(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->String{
    rpc(r,d,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().into()
}
fn graph(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->Value{
    rpc(r,d,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
}
fn edit(kind:&str,body:Value)->Value{json!({"type":"document_edit","edit":{"kind":kind,"edit":body}})}
fn target<'a>(s:&'a KernelSessionV2,id:&str)->&'a NurbsCurve{
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=s.entity(&EntityIdV2(id.into())) else {
        panic!("missing exact NURBS {id}");
    };
    curve
}
fn add(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64,entity:Value){
    let actual=exec(r,d,rev,edit("create_on_layer",json!({"layer":WALLS,
        "object_id":format!("00000000-0000-4000-8000-{:012x}",20+rev),"geometry":entity})));
    assert_eq!(actual["ok"],true,"{actual}");
    assert_eq!(actual["revision"],rev+1);
}
fn split(knife:&str)->Value{
    json!({"type":"replace_exact","edit":{"operation":"split_batch","targets":["target"],
        "cutters":[knife],"points":[],"chart":Plane::xy(),"output_prefix":"part"}})
}

#[test]
fn native_weighted_split_by_finite_line_keeps_layer_cold_history_and_all_visits(){
    for revisit in [false,true] {
        let d=if revisit{"weighted-spline-revisit"}else{"weighted-spline-two-cuts"};
        let mut r=KernelDocumentRegistryV2::default();
        let p=|x,y|Vec3::new(16.+x,-8.+y,4.+x+y);
        let xyz=|p:Vec3,w|[p.x,p.y,p.z,w];
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        let layer=json!({"id":WALLS,"name":"Walls","parent":null,"material":null,
            "color":[64,105,150,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,
            "visible":true,"locked":false,"expanded":true});
        assert_eq!(exec(&mut r,d,0,edit("initialize",layer))["revision"],1);
        let end=if revisit{p(0.,1.)}else{p(4.,1.)};
        let controls=[xyz(p(0.,1.),1.),xyz(p(if revisit{4.}else{2.},-1.),2.),xyz(end,1.)];
        add(&mut r,d,1,json!({"type":"nurbs_curve","id":"target","degree":2,"closed":false,
            "knots":[0.,0.,0.,1.,1.,1.],"controls":controls}));
        let (a,b)=(p(0.,0.),p(4.,0.));
        add(&mut r,d,2,json!({"type":"line","id":"knife","start":a,"end":b}));
        let lift=Vec3::new(0.,0.,0.25);
        add(&mut r,d,3,json!({"type":"line","id":"miss","start":a+lift,"end":b+lift}));
        let before=archive(&mut r,d,4);
        let before_display=graph(&mut r,d,4);
        let missed=exec(&mut r,d,4,split("miss"));
        assert_eq!(missed["ok"],false,"{missed}");
        assert_eq!(archive(&mut r,d,4),before);
        let preview=|r:&mut KernelDocumentRegistryV2| {
            let response=exec(r,d,4,json!({"type":"preview","owner":"finite-knife","base_revision":4,"edit":split("knife")}));
            assert_eq!(response["ok"],true,"{response}");
            assert_eq!(response["revision"],4);
            let out=&response["result"]["reply"]["output"];
            assert_eq!(out["change"]["removed"],json!(["target"]));
            assert_eq!(out["change"]["upserted"],json!(["part:0:0","part:0:1","part:0:2"]));
            out["lease"].clone()
        };
        let stage=preview(&mut r);
        let drawn=rpc(&mut r,d,"read",json!({"expectedRevision":4,"entityIds":["part:0:0","part:0:1","part:0:2"],
            "previewLease":stage,"chordTolerance":0.001}));
        let drawn=drawn["result"]["views"].as_array().unwrap();
        assert_eq!(drawn.len(),3);
        assert!(drawn.iter().all(|row|row["display"]["status"]=="ready"&&row["display"]["kind"]=="curve"));
        assert_eq!(exec(&mut r,d,4,json!({"type":"cancel_preview","lease":stage}))["revision"],4);
        assert_eq!(archive(&mut r,d,4),before);
        let stage=preview(&mut r);
        assert_eq!(exec(&mut r,d,4,json!({"type":"commit_preview","lease":stage}))["revision"],5);
        let after_display=graph(&mut r,d,5);
        let saved=archive(&mut r,d,5);
        let original=KernelSessionV2::import_checkpoint_json("weighted-original",&before).unwrap();
        let restored=KernelSessionV2::import_checkpoint_json("weighted-result",&saved).unwrap();
        let source=target(&original,"target");
        let [t0,t1]=[0.5-3_f64.sqrt()/6.,0.5+3_f64.sqrt()/6.];
        let mut cut_points=Vec::new();
        for (i,[lo,hi]) in [[0.,t0],[t0,t1],[t1,1.]].into_iter().enumerate(){
            let id=format!("part:0:{i}");
            let part=target(&restored,&id);
            let (u,v)=part.domain();
            assert!((u-lo).abs()<1e-9&&(v-hi).abs()<1e-9);
            assert_eq!(part.degree,2);
            assert!(part.control_points.iter().any(|p|p.weight!=1.));
            for j in 0..=32{
                let t=(v-u).mul_add(f64::from(j)/32.,u);
                assert!(source.evaluate(t).distance(part.evaluate(t))<1e-9);
            }
            if i<2{
                let at=part.control_points.last().unwrap().pos;
                assert!((at-a).cross((b-a).normalize()).length()<1e-9);
                cut_points.push(at);
            }
            let row=after_display["documentGraph"]["objects"].as_array().unwrap().iter()
                .find(|row|row["entityId"]==id).unwrap();
            assert_eq!(row["layer"],WALLS);
        }
        assert!(drawn.iter().all(|row|after_display["views"].as_array().unwrap().contains(row)));
        if revisit{assert!(cut_points[0].distance(cut_points[1])<1e-9);}
        else{assert!(cut_points[0].distance(cut_points[1])>1.);}
        for id in ["knife","miss"] {
            let id=EntityIdV2(id.into());
            assert_eq!(original.entity(&id),restored.entity(&id));
        }
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],5);
        assert_eq!(archive(&mut r,&cold,5),saved);
        assert_eq!(exec(&mut r,&cold,5,json!({"type":"undo"}))["revision"],6);
        let undone=graph(&mut r,&cold,6);
        assert_eq!(undone["views"],before_display["views"]);
        assert_eq!(undone["documentGraph"],before_display["documentGraph"]);
        assert_eq!(exec(&mut r,&cold,6,json!({"type":"redo"}))["revision"],7);
        let redone=graph(&mut r,&cold,7);
        assert_eq!(redone["views"],after_display["views"]);
        assert_eq!(redone["documentGraph"],after_display["documentGraph"]);
    }
}

#[test]
fn finite_knife_endpoint_splits_at_a_proven_nonbinary_weighted_touch() {
    let d = "weighted-nonbinary-tangency";
    let mut r = KernelDocumentRegistryV2::default();
    let p = |x,y| Vec3::new(16.+3.*x,-8.+x+y,4.+x-y);
    let xyz = |p:Vec3,w| [p.x,p.y,p.z,w];
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    let layer=json!({"id":WALLS,"name":"Walls","parent":null,"material":null,
        "color":[64,105,150,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true});
    assert_eq!(exec(&mut r,d,0,edit("initialize",layer))["revision"],1);
    let poles=[xyz(p(0.,3.),1.),xyz(p(1.,-2.),3.),xyz(p(5.,12.),1.)];
    add(&mut r,d,1,json!({"type":"nurbs_curve","id":"target","degree":2,"closed":false,
        "knots":[0.,0.,0.,1.,1.,1.],"controls":poles}));
    // 3(1-3*t)^2 in the homogeneous transverse component. Its
    // exact double root touches the first endpoint of a reversed knife.
    add(&mut r,d,2,json!({"type":"line","id":"knife","start":p(1.,0.),"end":p(0.,0.)}));
    add(&mut r,d,3,json!({"type":"line","id":"miss","start":p(4.,0.),"end":p(2.,0.)}));
    let before=archive(&mut r,d,4);
    let missed=exec(&mut r,d,4,split("miss"));
    assert_eq!(missed["ok"],false,"{missed}");
    assert_eq!(archive(&mut r,d,4),before);
    let staged=exec(&mut r,d,4,json!({"type":"preview","owner":"tangent-knife","base_revision":4,"edit":split("knife")}));
    assert_eq!(staged["ok"],true,"{staged}");
    assert_eq!(staged["revision"],4);
    let out=&staged["result"]["reply"]["output"];
    assert_eq!(out["change"]["removed"],json!(["target"]));
    let ids=["part:0:0","part:0:1"];
    assert_eq!(out["change"]["upserted"],json!(ids));
    let lease=&out["lease"];
    let preview=rpc(&mut r,d,"read",json!({"expectedRevision":4,"previewLease":lease,
        "entityIds":ids,"chordTolerance":0.001}));
    assert_eq!(preview["ok"],true,"{preview}");
    let views=preview["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    assert!(views.iter().all(|v|v["display"]["status"]=="ready"));
    assert_eq!(archive(&mut r,d,4),before);
    assert_eq!(exec(&mut r,d,4,json!({"type":"commit_preview","lease":lease}))["revision"],5);
    let saved=archive(&mut r,d,5);
    let loaded=KernelSessionV2::import_checkpoint_json("tangent-cold",&saved).unwrap();
    let original=KernelSessionV2::import_checkpoint_json("tangent-source",&before).unwrap();
    assert_eq!(loaded.entity(&EntityIdV2("knife".into())),original.entity(&EntityIdV2("knife".into())));
    let source=target(&original,"target");
    let [lhs,rhs]=ids.map(|id|target(&loaded,id));
    let u=lhs.domain().1;
    assert_eq!(u,rhs.domain().0);
    assert!((u-1./3.).abs()<=f64::EPSILON);
    assert!(lhs.evaluate(u).distance(p(1.,0.))<1e-9);
    assert!(rhs.evaluate(u).distance(p(1.,0.))<1e-9);
    for part in [lhs,rhs] {
        let (a,b)=part.domain();
        assert_eq!(part.degree,2);
        for j in 0..=32 {
            let t=(b-a).mul_add(f64::from(j)/32.,a);
            assert!(part.evaluate(t).distance(source.evaluate(t))<1e-9);
        }
    }
    let after=graph(&mut r,d,5);
    for id in ids {
        let row=after["documentGraph"]["objects"].as_array().unwrap().iter()
            .find(|row|row["entityId"]==id).unwrap();
        assert_eq!(row["layer"],WALLS);
    }
    assert_eq!(rpc(&mut r,"tangent-cold","stage_open",json!({"archive":saved}))["revision"],5);
    assert_eq!(archive(&mut r,"tangent-cold",5),saved);
    assert_eq!(exec(&mut r,"tangent-cold",5,json!({"type":"undo"}))["revision"],6);
    let undone=KernelSessionV2::import_checkpoint_json("tangent-undone",&archive(&mut r,"tangent-cold",6)).unwrap();
    assert_eq!(undone.entity(&EntityIdV2("target".into())),original.entity(&EntityIdV2("target".into())));
    assert_eq!(exec(&mut r,"tangent-cold",6,json!({"type":"redo"}))["revision"],7);
    assert_eq!(graph(&mut r,"tangent-cold",7)["views"],after["views"]);
}

#[test]
fn finite_knife_endpoints_and_concurrent_knives_share_one_proven_crossing() {
    let doc="weighted-finite-crossing";
    let mut r=KernelDocumentRegistryV2::default();
    let p=|x,y|Vec3::new(x,y,0.);
    assert_eq!(rpc(&mut r,doc,"open",json!({}))["revision"],0);
    let layer=json!({"id":WALLS,"name":"Walls","parent":null,"material":null,
        "color":[64,105,150,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true});
    assert_eq!(exec(&mut r,doc,0,edit("initialize",layer))["revision"],1);
    add(&mut r,doc,1,json!({"type":"nurbs_curve","id":"target","degree":2,"closed":false,
        "knots":[0.,0.,0.,1.,1.,1.],"controls":[[1.,-1.,0.,1.],[2.375,0.25,0.,2.],[3.,2.,0.,1.]]}));
    let q=p(2.,0.);
    let near_x=2.+2_f64.powi(-27);
    let knives=[
        ("right",q,p(4.,0.)),
        ("left",p(0.,0.),q),
        ("reversed",p(4.,0.),q),
        ("horizontal",p(0.,0.),p(4.,0.)),
        ("vertical",p(2.,4.),p(2.,-4.)),
        ("near",p(near_x,-4.),p(near_x,4.)),
        ("outside",p(near_x,0.),p(4.,0.)),
    ];
    for (i,(id,start,end)) in knives.into_iter().enumerate() {
        add(&mut r,doc,2+i as u64,json!({"type":"line","id":id,"start":start,"end":end}));
    }
    let rev=2+knives.len() as u64;
    let before=archive(&mut r,doc,rev);
    let command=|ids:&[&str]| {
        let mut c=split(ids[0]);
        c["edit"]["cutters"]=json!(ids);
        c
    };
    let miss=exec(&mut r,doc,rev,command(&["outside"]));
    assert_eq!(miss["ok"],false,"{miss}");
    assert_eq!(archive(&mut r,doc,rev),before);
    let preview=|r:&mut KernelDocumentRegistryV2,ids:&[&str]| {
        let reply=exec(r,doc,rev,json!({"type":"preview","owner":"finite-crossing","base_revision":rev,
            "edit":command(ids)}));
        assert_eq!(reply["ok"],true,"{reply}");
        reply["result"]["reply"]["output"].clone()
    };
    let both=["part:0:0","part:0:1"];
    for ids in [&["right"][..],&["left"][..],&["reversed"][..],
        &["horizontal","vertical"][..],&["vertical","right","left","reversed"][..]] {
        let output=preview(&mut r,ids);
        assert_eq!(output["change"]["upserted"],json!(both),"{output}");
        assert_eq!(exec(&mut r,doc,rev,json!({"type":"cancel_preview","lease":output["lease"]}))["revision"],rev);
    }
    assert_eq!(archive(&mut r,doc,rev),before);
    let expected=["part:0:0","part:0:1","part:0:2"];
    let output=preview(&mut r,&["near","horizontal","vertical"]);
    assert_eq!(output["change"]["upserted"],json!(expected),"{output}");
    assert_eq!(exec(&mut r,doc,rev,json!({"type":"commit_preview","lease":output["lease"]}))["revision"],rev+1);
    let saved=archive(&mut r,doc,rev+1);
    let state=KernelSessionV2::import_checkpoint_json("finite-crossing-inspect",&saved).unwrap();
    let [left,middle,right]=expected.map(|id|target(&state,id));
    let (a,b)=middle.domain();
    assert_eq!((left.domain().1,right.domain().0),(a,b));
    assert!((a-1./3.).abs()<=f64::EPSILON && a<b);
    let (x,y)=(middle.evaluate(a),middle.evaluate(b));
    assert!(x.distance(q)<1e-9 && (y.x-near_x).abs()<1e-9);
    assert!(x.distance(y)>1e-9);
    let loaded=rpc(&mut r,"finite-crossing-cold","stage_open",json!({"archive":saved}));
    assert_eq!(loaded["revision"],rev+1,"{loaded}");
    assert_eq!(archive(&mut r,"finite-crossing-cold",rev+1),saved);
    assert_eq!(exec(&mut r,"finite-crossing-cold",rev+1,json!({"type":"undo"}))["revision"],rev+2);
    let cold_graph=graph(&mut r,"finite-crossing-cold",rev+2);
    assert!(cold_graph["documentGraph"]["objects"].as_array().unwrap().iter().any(|o|o["entityId"]=="target"));
    assert_eq!(exec(&mut r,"finite-crossing-cold",rev+2,json!({"type":"redo"}))["revision"],rev+3);
    assert_eq!(graph(&mut r,"finite-crossing-cold",rev+3)["documentGraph"],graph(&mut r,doc,rev+1)["documentGraph"]);
}

#[test]
fn cubic_finite_endpoints_and_two_supports_certify_one_shared_station() {
    cubic_shared_station(false);
}

#[test]
fn cubic_finite_tangency_previews_and_splits_one_shared_station() {
    cubic_shared_station(true);
}

fn cubic_shared_station(tangent: bool) {
    let doc=if tangent {"weighted-cubic-tangent"} else {"weighted-cubic-endpoint"};
    let mut r=KernelDocumentRegistryV2::default();
    let p=|x,y|Vec3::new(x,y,0.);
    assert_eq!(rpc(&mut r,doc,"open",json!({}))["revision"],0);
    let layer=json!({"id":WALLS,"name":"Walls","parent":null,"material":null,
        "color":[64,105,150,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true});
    assert_eq!(exec(&mut r,doc,0,edit("initialize",layer))["revision"],1);
    // Both sources meet the finite knife at t=1/3. The first numerator
    // is 9(1-3t)^2(1+t), the second 8t^3-(1-t)^3.
    let controls=if tangent {
        [[0.,9.,0.,1.],[1.5,-3.,0.,2.],[5.,-4.,0.,3.],[9.,18.,0.,4.]]
    } else { [[0.,-1.,0.,1.],[2.,0.,0.,2.],[3.,0.,0.,2.],[6.,8.,0.,1.]] };
    add(&mut r,doc,1,json!({"type":"nurbs_curve","id":"target","degree":3,"closed":false,
        "knots":[0.,0.,0.,0.,1.,1.,1.,1.],"controls":controls}));
    let x=if tangent {3.} else {2.};
    let q=p(x,0.);
    let cutters=[
        ("first",q,p(4.,0.)),("last",p(0.,0.),q),("reverse",p(4.,0.),q),
        ("wide",p(0.,0.),p(4.,0.)),("upright",p(x,-1.),p(x,1.)),
        ("miss",p(x+2_f64.powi(-27),0.),p(4.,0.)),
    ];
    for (i,(id,start,end)) in cutters.into_iter().enumerate() {
        add(&mut r,doc,2+i as u64,json!({"type":"line","id":id,"start":start,"end":end}));
    }
    let rev=2+cutters.len() as u64;
    let before=archive(&mut r,doc,rev);
    assert_eq!(exec(&mut r,doc,rev,split("miss"))["ok"],false);
    assert_eq!(archive(&mut r,doc,rev),before);
    let ids=["part:0:0","part:0:1"];
    for knives in [&["first"][..],&["last"][..],&["reverse"][..],
        &["wide","upright"][..],&["upright","first","last","wide"][..]] {
        let mut cut=split(knives[0]);
        cut["edit"]["cutters"]=json!(knives);
        let staged=exec(&mut r,doc,rev,json!({"type":"preview","owner":"cubic-endpoint","base_revision":rev,"edit":cut}));
        assert_eq!(staged["ok"],true,"{staged}");
        let out=&staged["result"]["reply"]["output"];
        assert_eq!(out["change"]["upserted"],json!(ids),"{out}");
        assert_eq!(out["change"]["removed"],json!(["target"]));
        let lease=&out["lease"];
        let views=rpc(&mut r,doc,"read",json!({"expectedRevision":rev,"previewLease":lease,
            "entityIds":ids,"chordTolerance":0.001}));
        assert!(views["result"]["views"].as_array().is_some_and(|v|
            v.len()==2&&v.iter().all(|r|r["display"]["status"]=="ready")),"{views}");
        assert_eq!(archive(&mut r,doc,rev),before);
        if knives.len()<=2 {
            assert_eq!(exec(&mut r,doc,rev,json!({"type":"cancel_preview","lease":lease}))["revision"],rev);
        } else {
            assert_eq!(exec(&mut r,doc,rev,json!({"type":"commit_preview","lease":lease}))["revision"],rev+1);
        }
    }
    let saved=archive(&mut r,doc,rev+1);
    let original=KernelSessionV2::import_checkpoint_json("cubic-endpoint-source",&before).unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("cubic-endpoint-result",&saved).unwrap();
    let source=target(&original,"target");
    for (id,..) in cutters {
        let id=EntityIdV2(id.into());
        assert_eq!(cold.entity(&id),original.entity(&id));
    }
    let [left,right]=ids.map(|id|target(&cold,id));
    let u=left.domain().1;
    assert_eq!(u,right.domain().0);
    assert!((u-1./3.).abs()<1e-10);
    assert!(left.evaluate(u).distance(q)<1e-9 && right.evaluate(u).distance(q)<1e-9);
    for piece in [left,right] {
        assert_eq!(piece.degree,3);
        let (a,b)=piece.domain();
        for i in 0..=20 {
            let u=(b-a).mul_add(f64::from(i)/20.,a);
            assert!(piece.evaluate(u).distance(source.evaluate(u))<1e-9);
        }
    }
    let read=graph(&mut r,doc,rev+1);
    let rows=read["documentGraph"]["objects"].as_array().unwrap();
    assert!(ids.iter().all(|id|rows.iter().any(|row|row["entityId"]==*id&&row["layer"]==WALLS)));
    let cold_doc=format!("{doc}-cold");
    assert_eq!(rpc(&mut r,&cold_doc,"stage_open",json!({"archive":saved}))["revision"],rev+1);
    assert_eq!(archive(&mut r,&cold_doc,rev+1),saved);
    assert_eq!(exec(&mut r,&cold_doc,rev+1,json!({"type":"undo"}))["revision"],rev+2);
    let undone=KernelSessionV2::import_checkpoint_json("cubic-endpoint-undo",&archive(&mut r,&cold_doc,rev+2)).unwrap();
    assert_eq!(target(&undone,"target"),source);
    assert_eq!(exec(&mut r,&cold_doc,rev+2,json!({"type":"redo"}))["revision"],rev+3);
    assert_eq!(graph(&mut r,&cold_doc,rev+3)["views"],read["views"]);
}
