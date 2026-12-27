//! Native Trim selects the original rational interval closest to a rendered pick.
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

fn initialize(r: &mut KernelDocumentRegistryV2, d: &str) {
    assert_eq!(rpc(r,d,"open",json!({}))["revision"],0);
    let layer=json!({"id":WALLS,"name":"Walls","parent":null,"material":null,
        "color":[64,105,150,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true});
    assert_eq!(exec(r,d,0,edit("initialize",layer))["revision"],1);
}

fn trim(click: Vec3) -> Value {
    json!({"type":"curve_edit","edits":[{"operation":"trim_picked","curve":"target",
        "cutters":["knife"],"chart":Plane::xy(),"pick":[click.x,click.y],
        "world_picks":[click],"output_prefix":"remaining"}]})
}

fn display_click(read: &Value, near_x: f64) -> Vec3 {
    let view = read["views"].as_array().unwrap().iter()
        .find(|row|row["entityId"]=="target").unwrap();
    let display = &view["display"];
    assert_eq!(display["status"],"ready");
    assert_eq!(display["representation"],"nurbs_polyline");
    let placement = &display["placement"];
    let vector = |axis:&str| -> Vec3 { serde_json::from_value(placement[axis].clone()).unwrap() };
    let world = |point:&Value| vector("origin")
        + vector("x_axis")*point[0].as_f64().unwrap()
        + vector("y_axis")*point[1].as_f64().unwrap()
        + vector("normal")*point[2].as_f64().unwrap();
    display["positions"].as_array().unwrap().windows(2)
        .map(|pair|(world(&pair[0])+world(&pair[1]))*0.5)
        .min_by(|a,b|(a.x-near_x).abs().total_cmp(&(b.x-near_x).abs())).unwrap()
}

fn source_and_knife(r: &mut KernelDocumentRegistryV2, d: &str, closed: bool, retrace: bool) {
    let (knots,poles,a,b) = if closed {
        (vec![0.,0.,0.,0.5,0.5,1.,1.,1.],
            vec![[4.,0.,0.,1.],[0.,4.,0.,2.],[-4.,0.,0.,1.],[0.,-4.,0.,2.],[4.,0.,0.,1.]],
            Vec3::new(0.,-4.,0.),Vec3::new(0.,4.,0.))
    } else {
        (vec![0.,0.,0.,1.,1.,1.],
            if retrace {vec![[0.,1.,0.,1.],[4.,-1.,0.,2.],[0.,1.,0.,1.]]}
            else {vec![[0.,1.,0.,1.],[2.,-1.,0.,2.],[4.,1.,0.,1.]]},
            Vec3::zero(),Vec3::new(4.,0.,0.))
    };
    add(r,d,1,json!({"type":"nurbs_curve","id":"target","degree":2,"closed":closed,
        "knots":knots,"controls":poles}));
    add(r,d,2,json!({"type":"line","id":"knife","start":a,"end":b}));
}

#[test]
fn native_weighted_trim_preview_commit_cold_and_undo_keep_exact_authored_parts() {
    let t=3_f64.sqrt()/6.;
    let cases=[
        ("trim-middle",false,2.,vec![[0.,0.5-t],[0.5+t,1.]]),
        ("trim-open-end",false,0.05,vec![[0.5-t,0.5+t],[0.5+t,1.]]),
        ("trim-keep-seam",true,-3.8,vec![[0.75,1.25]]),
        ("trim-drop-seam",true,3.8,vec![[0.25,0.75]]),
    ];
    for (d,closed,near_x,expected) in cases {
        let mut r=KernelDocumentRegistryV2::default();
        initialize(&mut r,d);
        source_and_knife(&mut r,d,closed,false);
        let before=archive(&mut r,d,3);
        let before_display=graph(&mut r,d,3);
        let original=KernelSessionV2::import_checkpoint_json("trim-source",&before).unwrap();
        let source=target(&original,"target");
        let click=display_click(&before_display,near_x);
        if d=="trim-middle" {
            // Derive exact rational y from x's parameter inverse by bisection,
            // only to confirm the actual rendered chord is not an on-curve pick.
            let mut a=0_f64;
            let mut b=1_f64;
            for _ in 0..52 {
                let m=a.midpoint(b);
                if source.evaluate(m).x<click.x {a=m;} else {b=m;}
            }
            assert!((source.evaluate(a.midpoint(b)).y-click.y).abs()>1e-8);
        }
        let cmd=trim(click);
        let ids=(1..=expected.len()).map(|i|format!("remaining:{i}")).collect::<Vec<_>>();
        let preview=|r:&mut KernelDocumentRegistryV2| {
            let ans=exec(r,d,3,json!({"type":"preview","owner":"trim-cursor","base_revision":3,"edit":cmd}));
            assert_eq!(ans["ok"],true,"{ans}");
            assert_eq!(ans["revision"],3);
            let out=&ans["result"]["reply"]["output"];
            assert_eq!(out["change"]["removed"],json!(["target"]));
            assert_eq!(out["change"]["upserted"],json!(ids));
            out["lease"].clone()
        };
        let lease=preview(&mut r);
        let draw=rpc(&mut r,d,"read",json!({"expectedRevision":3,"previewLease":lease,
            "entityIds":ids,"chordTolerance":0.001}));
        let views=draw["result"]["views"].as_array().unwrap();
        assert_eq!(views.len(),expected.len());
        assert!(views.iter().all(|v|v["display"]["status"]=="ready"&&v["display"]["representation"]=="nurbs_polyline"));
        assert_eq!(exec(&mut r,d,3,json!({"type":"cancel_preview","lease":lease}))["revision"],3);
        assert_eq!(archive(&mut r,d,3),before);
        let lease=preview(&mut r);
        assert_eq!(exec(&mut r,d,3,json!({"type":"commit_preview","lease":lease}))["revision"],4);
        let after=graph(&mut r,d,4);
        assert!(views.iter().all(|view|after["views"].as_array().unwrap().contains(view)));
        let saved=archive(&mut r,d,4);
        let restored=KernelSessionV2::import_checkpoint_json("trim-cold-check",&saved).unwrap();
        let knife=EntityIdV2("knife".into());
        assert_eq!(restored.entity(&knife),original.entity(&knife));
        assert!(restored.entity(&EntityIdV2("target".into())).is_none());
        for (id,[lo,hi]) in ids.iter().zip(expected) {
            let part=target(&restored,id);
            let (a,b)=part.domain();
            assert!((a-lo).abs()<1e-9&&(b-hi).abs()<1e-9,"{d}: {a}..{b}");
            assert_eq!(part.degree,2);
            assert!(!part.closed);
            assert!(part.control_points.iter().any(|p|p.weight!=1.));
            for j in 0..=32 {
                let u=(b-a).mul_add(f64::from(j)/32.,a);
                let old=if u>1. {u-1.}else{u};
                assert!(part.evaluate(u).distance(source.evaluate(old))<1e-9);
            }
            let row=after["documentGraph"]["objects"].as_array().unwrap().iter()
                .find(|row|row["entityId"]==*id).unwrap();
            assert_eq!(row["layer"],WALLS);
        }
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],4);
        assert_eq!(archive(&mut r,&cold,4),saved);
        assert_eq!(exec(&mut r,&cold,4,json!({"type":"undo"}))["revision"],5);
        let undone=graph(&mut r,&cold,5);
        assert_eq!(undone["views"],before_display["views"]);
        assert_eq!(undone["documentGraph"],before_display["documentGraph"]);
        assert_eq!(exec(&mut r,&cold,5,json!({"type":"redo"}))["revision"],6);
        let redone=graph(&mut r,&cold,6);
        assert_eq!(redone["views"],after["views"]);
        assert_eq!(redone["documentGraph"],after["documentGraph"]);
    }
}

#[test]
fn equally_near_distinct_retraced_parts_never_preview_or_commit_a_trim() {
    let d="trim-ambiguous-retrace";
    let mut r=KernelDocumentRegistryV2::default();
    initialize(&mut r,d);
    source_and_knife(&mut r,d,false,true);
    let click=display_click(&graph(&mut r,d,3),0.7);
    let checkpoint=archive(&mut r,d,3);
    let cmd=trim(click);
    for command in [
        json!({"type":"preview","owner":"trim-cursor","base_revision":3,"edit":cmd}),
        cmd,
    ] {
        let ans=exec(&mut r,d,3,command);
        assert_eq!(ans["ok"],false,"{ans}");
        assert!(ans["error"]["message"].as_str().unwrap().contains("does not uniquely identify"));
        assert_eq!(archive(&mut r,d,3),checkpoint);
    }
}

#[test]
fn trim_large_weighted_span_publishes_the_exact_survivor() {
    let doc="trim-weighted-large-span";
    let mut r=KernelDocumentRegistryV2::default();
    initialize(&mut r,doc);
    let x=393_216.;
    let p=|x,y|Vec3::new(x,y,0.);
    add(&mut r,doc,1,json!({"type":"nurbs_curve","id":"target","degree":2,"closed":false,
        "knots":[0.,0.,0.,1.,1.,1.],"controls":[[-x,0.,0.,1.],[0.,3.,0.,2.],[x,0.,0.,1.]]}));
    add(&mut r,doc,2,json!({"type":"line","id":"knife","start":p(0.,-3.),"end":p(0.,3.)}));
    let before=archive(&mut r,doc,3);
    let frame=graph(&mut r,doc,3);
    let view=frame["views"].as_array().unwrap().iter().find(|r|r["entityId"]=="target").unwrap();
    let display=&view["display"];
    assert_eq!(display["status"],"ready");
    let origin:Vec3=serde_json::from_value(display["placement"]["origin"].clone()).unwrap();
    let world=|p:&Value|origin+Vec3::new(p[0].as_f64().unwrap(),p[1].as_f64().unwrap(),p[2].as_f64().unwrap());
    let click=display["positions"].as_array().unwrap().windows(2).find_map(|pair| {
        let (a,b)=(world(&pair[0]),world(&pair[1]));
        (a.x<=0.1 && 0.1<b.x).then(||a.lerp(b,(0.1-a.x)/(b.x-a.x)))
    }).unwrap();
    let preview=exec(&mut r,doc,3,json!({"type":"preview","owner":"trim-large","base_revision":3,"edit":trim(click)}));
    assert_eq!(preview["ok"],true,"{preview}");
    let out=&preview["result"]["reply"]["output"];
    let lease=&out["lease"];
    assert_eq!(out["change"]["removed"],json!(["target"]));
    assert_eq!(out["change"]["upserted"],json!(["remaining:1"]));
    let ghosts=rpc(&mut r,doc,"read",json!({"expectedRevision":3,"previewLease":lease,
        "entityId":"remaining:1","chordTolerance":0.001}));
    assert_eq!(ghosts["result"]["views"][0]["display"]["status"],"ready","{ghosts}");
    assert_eq!(archive(&mut r,doc,3),before);
    assert_eq!(exec(&mut r,doc,3,json!({"type":"commit_preview","lease":lease}))["revision"],4);
    let saved=archive(&mut r,doc,4);
    let restored=KernelSessionV2::import_checkpoint_json("trim-weighted-large-inspect",&saved).unwrap();
    let part=target(&restored,"remaining:1");
    assert_eq!(part.knots,&[0.,0.,0.,0.5,0.5,0.5]);
    let poles=part.control_points.iter().map(|p| (p.pos,p.weight)).collect::<Vec<_>>();
    assert_eq!(poles,&[(p(-x,0.),1.),(p(-x/3.,2.),1.5),(p(0.,2.),1.5)]);
    let cold="trim-weighted-large-cold";
    assert_eq!(rpc(&mut r,cold,"stage_open",json!({"archive":saved}))["revision"],4);
    let after=graph(&mut r,cold,4);
    assert!(after["documentGraph"]["objects"].as_array().unwrap().iter()
        .any(|r|r["entityId"]=="remaining:1"&&r["layer"]==WALLS));
    assert!(after["views"].as_array().unwrap().contains(&ghosts["result"]["views"][0]));
    assert_eq!(exec(&mut r,cold,4,json!({"type":"undo"}))["revision"],5);
    assert_eq!(graph(&mut r,cold,5)["views"],frame["views"]);
}

#[test]
fn irrational_trim_boundary_never_publishes_the_rounded_knot_side() {
    let (d,mut r)=("trim-irrational-boundary",KernelDocumentRegistryV2::default());
    initialize(&mut r,d);
    // The weighted cubic has homogeneous X=6u²−3 and Y=uX.
    // The finite vertical knife meets it at (0,0) at exactly sqrt(1/2).
    add(&mut r,d,1,json!({"type":"nurbs_curve","id":"target","degree":3,"closed":false,
        "knots":[0.,0.,0.,0.,1.,1.,1.,1.],
        "controls":[[-3.,0.,0.,1.],[-1.5,-0.5,0.,2.],[-0.5,-1.,0.,2.],[3.,3.,0.,1.]]}));
    add(&mut r,d,2,json!({"type":"line","id":"knife","start":Vec3::new(0.,-4.,0.),"end":Vec3::new(0.,4.,0.)}));
    let before=archive(&mut r,d,3);
    let preview=|cmd:Value|json!({"type":"preview","owner":"trim-cursor","base_revision":3,"edit":cmd});
    let at=trim(Vec3::zero());
    for cmd in [at.clone(),preview(at)] {
        let refused=exec(&mut r,d,3,cmd);
        assert_eq!(refused["ok"],false,"{refused}");
        assert_eq!(archive(&mut r,d,3),before);
    }
    let original=KernelSessionV2::import_checkpoint_json("trim-irrational-original",&before).unwrap();
    let spline=target(&original,"target");
    let u=0.5_f64.sqrt();
    for delta in [-1e-7,1e-7] {
        let draft=exec(&mut r,d,3,preview(trim(spline.evaluate(u+delta))));
        assert_eq!(draft["ok"],true,"{draft}");
        let out=&draft["result"]["reply"]["output"];
        assert_eq!(out["change"]["removed"],json!(["target"]));
        assert_eq!(out["change"]["upserted"],json!(["remaining:1"]));
        let read=rpc(&mut r,d,"read",json!({"expectedRevision":3,"previewLease":out["lease"],
            "entityId":"remaining:1","chordTolerance":0.001}));
        let view=&read["result"]["views"][0];
        assert_eq!(view["display"]["status"],"ready");
        assert_eq!(archive(&mut r,d,3),before);
        let applied=exec(&mut r,d,3,json!({"type":"commit_preview","lease":out["lease"]}));
        assert_eq!(applied["revision"],4,"{applied}");
        let committed=graph(&mut r,d,4);
        assert!(committed["views"].as_array().unwrap().contains(view));
        let state=KernelSessionV2::import_checkpoint_json("trim-irrational-result",&archive(&mut r,d,4)).unwrap();
        let (a,b)=target(&state,"remaining:1").domain();
        if delta<0. { assert!((a-u).abs()<1e-9 && b==1.); }
        else { assert!(a==0. && (b-u).abs()<1e-9); }
        let undo=exec(&mut r,d,4,json!({"type":"undo"}));
        assert_eq!(undo["revision"],5,"{undo}");
        // Each preview is committed from its own revision-3 archive.
        r=KernelDocumentRegistryV2::default();
        let reopened=rpc(&mut r,d,"stage_open",json!({"archive":before}));
        assert_eq!(reopened["revision"],3);
    }
}
