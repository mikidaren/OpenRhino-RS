//! Picked Round Offset preserves the authored source and adds one exact curve.
use serde_json::{json,Value};
use tomo_geom::{Plane,Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{command::{EntityIdV2,KernelEntityV2},session::KernelSessionV2,Curve3D};

const LAYER:&str="00000000-0000-4000-8000-000000000010";
fn point(x:f64,y:f64)->Vec3 {Vec3::new(x,y,7.)}
fn rpc(r:&mut KernelDocumentRegistryV2,d:&str,op:&str,args:Value)->Value {
    let mut q=json!({"protocolVersion":2,"documentId":d,"op":op});
    q.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    let raw=q.to_string();
    let response=run_session_command_v2(r,&raw);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}",json!([raw,response]));
    }
    serde_json::from_str(&response).unwrap()
}
fn exec(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64,cmd:Value)->Value {
    rpc(r,d,"execute",json!({"expectedRevision":rev,"command":cmd}))
}
fn save(r:&mut KernelDocumentRegistryV2,d:&str,rev:u64)->String {
    rpc(r,d,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().into()
}

#[test]
fn picked_round_polyline_is_one_native_rational_offset_without_changing_the_sharp_default() {
    let mut r=KernelDocumentRegistryV2::default();
    let doc="round-picked";
    assert_eq!(rpc(&mut r,doc,"open",json!({}))["revision"],0);
    assert_eq!(exec(&mut r,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true}}}))["revision"],1);
    let geometry=json!({"type":"nurbs_curve","id":"rail","degree":1,"closed":false,"knots":[0.,0.,1.,2.,2.],
        "controls":[[-4.,0.,7.,1.],[0.,0.,7.,1.],[0.,4.,7.,1.]]});
    assert_eq!(exec(&mut r,doc,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "geometry":geometry,"layer":LAYER,"object_id":"00000000-0000-4000-8000-000000000011"}}}))["revision"],2);
    let before=save(&mut r,doc,2);
    let chart=Plane{origin:point(0.,0.),..Plane::xy()};
    let mut edit=json!({"operation":"offset_picked","curve":"rail","chart":chart,
        "pick":[-2.,-1.],"distance":1.,"output_prefix":"off"});
    let cmd=|e:Value|json!({"type":"curve_edit","edits":[e]});
    let default_doc="sharp-default";
    assert_eq!(rpc(&mut r,default_doc,"stage_open",json!({"archive":before}))["revision"],2);
    assert_eq!(exec(&mut r,default_doc,2,cmd(edit.clone()))["revision"],3);
    let sharp=KernelSessionV2::import_checkpoint_json("sharp",&save(&mut r,default_doc,3)).unwrap();
    let output=EntityIdV2("off:1".into());
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=sharp.entity(&output)
        else {panic!("expected sharp polyline");};
    assert_eq!(curve.degree,1);
    assert!(curve.control_points.iter().any(|p|p.pos==point(1.,-1.)));

    edit["corner"]=json!("round");
    let preview=exec(&mut r,doc,2,json!({"type":"preview","owner":"round","base_revision":2,"edit":cmd(edit)}));
    assert_eq!(preview["ok"],true,"{preview}");
    let out=&preview["result"]["reply"]["output"];
    assert_eq!(out["change"]["upserted"],json!(["off:1"]));
    assert_eq!(out["change"]["removed"],json!([]));
    let lease=&out["lease"];
    let preview_read=rpc(&mut r,doc,"read",json!({"expectedRevision":2,"previewLease":lease,
        "entityId":"off:1","chordTolerance":0.001}));
    assert_eq!(preview_read["result"]["views"][0]["display"]["status"],"ready","{preview_read}");
    assert_eq!(save(&mut r,doc,2),before);
    assert_eq!(exec(&mut r,doc,2,json!({"type":"commit_preview","lease":lease}))["revision"],3);
    let saved=save(&mut r,doc,3);
    let cold="round-picked-cold";
    assert_eq!(rpc(&mut r,cold,"stage_open",json!({"archive":saved}))["revision"],3);
    let graph=rpc(&mut r,cold,"read",json!({"expectedRevision":3,"chordTolerance":0.001}));
    let rows=graph["result"]["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(),2);
    assert!(rows.iter().any(|row|row["entityId"]=="off:1"&&row["layer"]==LAYER));
    let scene=KernelSessionV2::import_checkpoint_json("round",&saved).unwrap();
    let original=KernelSessionV2::import_checkpoint_json("source",&before).unwrap();
    let rail=EntityIdV2("rail".into());
    assert_eq!(scene.entity(&rail),original.entity(&rail));
    let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=scene.entity(&output)
        else {panic!("expected joined rational offset");};
    assert!(!curve.closed);
    assert_eq!(curve.degree,2);
    assert_eq!(curve.domain(),(0.,3.));
    assert!(curve.point_at(0.).distance(point(-4.,-1.))<=1e-9);
    assert!(curve.point_at(3.).distance(point(1.,4.))<=1e-9);
    for i in 0..=24 {
        let p=curve.point_at(1.+f64::from(i)/24.);
        assert!((p.distance(point(0.,0.))-1.).abs()<=1e-9 && (p.z-7.).abs()<=1e-9);
        assert!(p.x>=-1e-9 && p.y<=1e-9);
    }
    for seam in [1.,2.] {
        let a=curve.derivative(seam-1e-7).normalize();
        let b=curve.derivative(seam+1e-7).normalize();
        assert!(a.distance(b)<=1e-6);
    }
    for (rev,op,expected) in [(3,"undo",&before),(4,"redo",&saved)] {
        assert_eq!(exec(&mut r,cold,rev,json!({"type":op}))["revision"],rev+1);
        let actual=KernelSessionV2::import_checkpoint_json("actual",&save(&mut r,cold,rev+1)).unwrap();
        let expected=KernelSessionV2::import_checkpoint_json("expected",expected).unwrap();
        assert_eq!(actual.document_graph(),expected.document_graph());
        assert!(actual.entities().eq(expected.entities()));
    }
}

#[test]
fn picked_round_sixty_degree_corner_has_true_tangencies_in_a_tilted_plane() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="round-oblique";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    let frame=Plane {origin:Vec3::new(12.,-5.,7.),x_axis:Vec3::new(0.8,0.,0.6),
        y_axis:Vec3::unit_y(),normal:Vec3::new(-0.6,0.,0.8)};
    let h=3_f64.sqrt();
    let controls=[frame.point_at(-4.,0.),frame.origin,frame.point_at(2.,2.*h)]
        .map(|p|[p.x,p.y,p.z,1.]);
    let source=json!({"type":"nurbs_curve","id":"rail","degree":1,"closed":false,
        "knots":[0.,0.,1.,2.,2.],"controls":controls});
    assert_eq!(exec(&mut r,d,0,source)["revision"],1);
    let before=save(&mut r,d,1);
    let cmd=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"rail",
        "chart":frame,"pick":[-2.,-1.],"distance":1.,"corner":"round","output_prefix":"off"}]});
    let preview=exec(&mut r,d,1,json!({"type":"preview","owner":"oblique-round","base_revision":1,"edit":cmd}));
    assert_eq!(preview["ok"],true,"{preview}");
    let lease=&preview["result"]["reply"]["output"]["lease"];
    let read=rpc(&mut r,d,"read",json!({"expectedRevision":1,"previewLease":lease,"entityId":"off:1","chordTolerance":0.001}));
    assert_eq!(read["result"]["views"][0]["display"]["status"],"ready","{read}");
    assert_eq!(save(&mut r,d,1),before);
    assert_eq!(exec(&mut r,d,1,json!({"type":"commit_preview","lease":lease}))["revision"],2);
    let saved=save(&mut r,d,2);
    let cold="round-oblique-cold";
    assert_eq!(rpc(&mut r,cold,"stage_open",json!({"archive":saved}))["revision"],2);
    assert_eq!(save(&mut r,cold,2),saved);
    let scene=KernelSessionV2::import_checkpoint_json("oblique-offset",&saved).unwrap();
    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
        scene.entity(&EntityIdV2("off:1".into())) else {panic!("expected one analytic offset");};
    assert_eq!(curve.domain(),(0.,3.));
    let at=|u,v| frame.point_at(u,v);
    for (i,p) in [at(-4.,-1.),at(0.,-1.),at(h/2.,-0.5),at(2.+h/2.,2.*h-0.5)].into_iter().enumerate() {
        assert!(curve.point_at(i as f64).distance(p)<=1e-9);
    }
    for i in 0..=20 {
        let p=curve.point_at(1.+f64::from(i)/20.)-frame.origin;
        assert!((p.length()-1.).abs()<=1e-9 && p.dot(frame.normal).abs()<=1e-9);
    }
    let outgoing=frame.x_axis*0.5+frame.y_axis*(h*0.5);
    assert!(curve.derivative(1.+1e-8).normalize().distance(frame.x_axis)<=1e-7);
    assert!(curve.derivative(2.-1e-8).normalize().distance(outgoing)<=1e-7);
}

#[test]
fn picked_round_three_rails_uses_each_true_outside_arc_and_inside_miter() {
    let mut r=KernelDocumentRegistryV2::default();
    let chart=Plane {origin:Vec3::new(12.,-5.,7.),x_axis:Vec3::new(0.8,0.,0.6),
        y_axis:Vec3::unit_y(),normal:Vec3::new(-0.6,0.,0.8)};
    let at=|x,y|chart.point_at(x,y);
    let h=3_f64.sqrt();
    for (doc,both_outside,last) in [
        ("round-three-rails-two-arcs",true,at(0.,4.*h)),
        ("round-three-rails-arc-and-miter",false,at(6.,2.*h)),
    ] {
        assert_eq!(rpc(&mut r,doc,"open",json!({}))["revision"],0);
        let controls=[at(-4.,0.),chart.origin,at(2.,2.*h),last].map(|p|[p.x,p.y,p.z,1.]);
        let source=json!({"type":"nurbs_curve","id":"rail","degree":1,"closed":false,
            "knots":[0.,0.,1.,2.,3.,3.],"controls":controls});
        assert_eq!(exec(&mut r,doc,0,source)["revision"],1);
        let before=save(&mut r,doc,1);
        let cmd=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"rail",
            "chart":chart,"pick":[-2.,-1.],"distance":1.,"corner":"round","output_prefix":"off"}]});
        let preview=exec(&mut r,doc,1,json!({"type":"preview","owner":"round-chain","base_revision":1,"edit":cmd}));
        assert_eq!(preview["ok"],true,"{preview}");
        let lease=&preview["result"]["reply"]["output"]["lease"];
        let shown=rpc(&mut r,doc,"read",json!({"expectedRevision":1,"previewLease":lease,"entityId":"off:1","chordTolerance":0.001}));
        assert_eq!(shown["result"]["views"][0]["display"]["status"],"ready","{shown}");
        assert_eq!(save(&mut r,doc,1),before);
        assert_eq!(exec(&mut r,doc,1,json!({"type":"commit_preview","lease":lease}))["revision"],2);
        let saved=save(&mut r,doc,2);
        let cold=format!("{doc}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],2);
        assert_eq!(save(&mut r,&cold,2),saved);
        let scene=KernelSessionV2::import_checkpoint_json("round-chain",&saved).unwrap();
        let original=KernelSessionV2::import_checkpoint_json("source",&before).unwrap();
        let rail=EntityIdV2("rail".into());
        assert_eq!(scene.entity(&rail),original.entity(&rail));
        let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
            scene.entity(&EntityIdV2("off:1".into())) else {panic!("expected one joined exact offset");};
        assert_eq!(curve.degree,2);
        assert_eq!(curve.domain(),(0.,if both_outside {5.} else {4.}));
        assert!(curve.point_at(0.).distance(at(-4.,-1.))<=1e-9);
        assert!(curve.point_at(2.).distance(at(h/2.,-0.5))<=1e-9);
        let mid_direction=chart.x_axis*0.5+chart.y_axis*(h*0.5);
        let check_arc=|span:f64,center:Vec3,from:Vec3,to:Vec3| {
            for i in 0..=20 {
                let p=curve.point_at(span+f64::from(i)/20.)-center;
                assert!((p.length()-1.).abs()<=1e-9 && p.dot(chart.normal).abs()<=1e-9);
            }
            assert!(curve.derivative(span+1e-8).normalize().distance(from)<=1e-7);
            assert!(curve.derivative(span+1.-1e-8).normalize().distance(to)<=1e-7);
        };
        check_arc(1.,chart.origin,chart.x_axis,mid_direction);
        if both_outside {
            check_arc(3.,at(2.,2.*h),mid_direction,chart.x_axis*(-0.5)+chart.y_axis*(h*0.5));
            assert!(curve.point_at(5.).distance(at(h/2.,4.*h+0.5))<=1e-9);
        } else {
            assert!(curve.point_at(3.).distance(at(2.+1./h,2.*h-1.))<=1e-9);
            assert!(curve.point_at(4.).distance(at(6.,2.*h-1.))<=1e-9);
        }
        for (rev,op,expected) in [(2,"undo",&before),(3,"redo",&saved)] {
            assert_eq!(exec(&mut r,&cold,rev,json!({"type":op}))["revision"],rev+1);
            let actual=KernelSessionV2::import_checkpoint_json("actual",&save(&mut r,&cold,rev+1)).unwrap();
            let expected=KernelSessionV2::import_checkpoint_json("expected",expected).unwrap();
            assert!(actual.entities().eq(expected.entities()));
        }
    }
}

#[test]
fn round_offset_uses_active_rails_and_is_invariant_to_in_plane_origin_shift() {
    let mut r=KernelDocumentRegistryV2::default();
    let h=3_f64.sqrt();
    for (kind,knots,weights) in [
        ("two-rails",[0.,0.,1.,2.,2.],[1.,1.,1.]),
        ("one-active-rail",[-1.,0.,0.,1.,1.],[1.,2.,0.5]),
    ] {
        let mut world_curves=Vec::new();
        for (i,origin) in [point(0.,0.),point(1e9,1e9)].into_iter().enumerate() {
            let d=format!("offset-active-{kind}-{i}");
            assert_eq!(rpc(&mut r,&d,"open",json!({}))["revision"],0);
            assert_eq!(exec(&mut r,&d,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
                "id":LAYER,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
                "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true}}}))["revision"],1);
            let controls=[[-4.,0.,7.,weights[0]],[0.,0.,7.,weights[1]],[2.,2.*h,7.,weights[2]]];
            let geometry=json!({"type":"nurbs_curve","id":"rail","degree":1,"closed":false,"knots":knots,"controls":controls});
            assert_eq!(exec(&mut r,&d,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
                "geometry":geometry,"layer":LAYER,"object_id":"00000000-0000-4000-8000-000000000011"}}}))["revision"],2);
            let before=save(&mut r,&d,2);
            let chart=Plane{origin,..Plane::xy()};
            // Same model point (-2,-1,7) in each supplied construction plane.
            let cmd=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"rail",
                "chart":chart,"pick":[-2.-origin.x,-1.-origin.y],"distance":1.,
                "corner":"round","output_prefix":"off"}]});
            let preview=exec(&mut r,&d,2,json!({"type":"preview","owner":"round-active","base_revision":2,"edit":cmd}));
            assert_eq!(preview["ok"],true,"{preview}");
            let lease=&preview["result"]["reply"]["output"]["lease"];
            let view=rpc(&mut r,&d,"read",json!({"expectedRevision":2,"previewLease":lease,
                "entityId":"off:1","chordTolerance":0.001}));
            assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
            assert_eq!(save(&mut r,&d,2),before);
            assert_eq!(exec(&mut r,&d,2,json!({"type":"commit_preview","lease":lease}))["revision"],3);
            let saved=save(&mut r,&d,3);
            let scene=KernelSessionV2::import_checkpoint_json("active-offset",&saved).unwrap();
            let original=KernelSessionV2::import_checkpoint_json("active-source",&before).unwrap();
            let rail=EntityIdV2("rail".into());
            assert_eq!(scene.entity(&rail),original.entity(&rail));
            let cold=format!("{d}-cold");
            assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],3);
            let view=rpc(&mut r,&cold,"read",json!({"expectedRevision":3,"chordTolerance":0.001}));
            let rows=view["result"]["documentGraph"]["objects"].as_array().unwrap();
            assert_eq!(rows.len(),2);
            assert!(rows.iter().any(|row|row["entityId"]=="off:1"&&row["layer"]==LAYER));
            let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
                scene.entity(&EntityIdV2("off:1".into())) else {panic!("expected one native linear or rational offset");};
            let (a,b)=curve.domain();
            if kind=="one-active-rail" {
                assert_eq!(curve.degree,1);
                let source_direction=Vec3::new(0.5,h*0.5,0.);
                let offset=Vec3::new(-h*0.5,0.5,0.);
                // The chosen cursor is left of the actual oblique rail,
                // not right of the discarded P0--P1 control edge.
                for (r,t) in [(0.,a),(0.37,(b-a).mul_add(0.37,a)),(1.,b)] {
                    let q=point(0.,0.)+source_direction*(4.*r)+offset;
                    assert!(curve.point_at(t).distance(q)<=1e-9);
                }
            } else {
                assert_eq!(curve.degree,2);
                assert!(curve.point_at(a).distance(point(-4.,-1.))<=1e-9);
                assert!(curve.point_at(b).distance(point(2.+h*0.5,2.*h-0.5))<=1e-9);
            }
            world_curves.push(curve.clone());
        }
        assert_eq!(world_curves[0].knots,world_curves[1].knots);
        assert_eq!(world_curves[0].control_points,world_curves[1].control_points);
    }
}

#[test]
fn tilted_round_offset_uses_stored_plane_depth_even_with_a_far_origin() {
    let mut r=KernelDocumentRegistryV2::default();
    let near=Plane{origin:point(0.,0.),x_axis:Vec3::new(0.8,0.,0.6),
        y_axis:Vec3::unit_y(),normal:Vec3::new(-0.6,0.,0.8)};
    let shift=1_073_741_824.;
    let far=Plane{origin:near.point_at(shift,shift),..near};
    let mut offsets=Vec::new();
    for (d,chart,hop,miss) in [
        ("tilt-near-depth",near,0.,false),
        ("tilt-far-depth",far,shift,false),
        ("tilt-far-real-miss",far,shift,true),
    ] {
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        assert_eq!(exec(&mut r,d,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":LAYER,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true}}}))["revision"],1);
        let lift=if miss {near.normal*2e-8} else {Vec3::zero()};
        let controls=[near.point_at(-4.,0.),near.origin,near.point_at(2.,2.*3_f64.sqrt())]
            .map(|p|{let p=p+lift;[p.x,p.y,p.z,1.]});
        let source=json!({"type":"nurbs_curve","id":"rail","degree":1,"closed":false,
            "controls":controls,"knots":[0.,0.,1.,2.,2.]});
        assert_eq!(exec(&mut r,d,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "geometry":source,"layer":LAYER,"object_id":"00000000-0000-4000-8000-000000000011"}}}))["revision"],2);
        let before=save(&mut r,d,2);
        let operation=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"rail",
            "chart":chart,"pick":[-2.-hop,-1.-hop],"distance":1.,"corner":"round","output_prefix":"off"}]});
        let preview=exec(&mut r,d,2,json!({"type":"preview","owner":"depth","base_revision":2,"edit":operation}));
        if miss {
            assert_eq!(preview["ok"],false,"{preview}");
            assert!(preview["error"]["message"].as_str().unwrap().contains("share the construction plane"),"{preview}");
            assert_eq!(save(&mut r,d,2),before);
            continue;
        }
        assert_eq!(preview["ok"],true,"{preview}");
        let lease=&preview["result"]["reply"]["output"]["lease"];
        let seen=rpc(&mut r,d,"read",json!({"expectedRevision":2,"previewLease":lease,
            "entityId":"off:1","chordTolerance":0.001}));
        assert_eq!(seen["result"]["views"][0]["display"]["status"],"ready","{seen}");
        assert_eq!(save(&mut r,d,2),before);
        assert_eq!(exec(&mut r,d,2,json!({"type":"commit_preview","lease":lease}))["revision"],3);
        let saved=save(&mut r,d,3);
        let cold=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],3);
        assert_eq!(save(&mut r,&cold,3),saved);
        let view=rpc(&mut r,&cold,"read",json!({"expectedRevision":3,"chordTolerance":0.001}));
        let rows=view["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),2);
        assert!(rows.iter().any(|row|row["entityId"]=="off:1"&&row["layer"]==LAYER));
        let scene=KernelSessionV2::import_checkpoint_json("tilted-depth",&saved).unwrap();
        let original=KernelSessionV2::import_checkpoint_json("tilted-source",&before).unwrap();
        assert_eq!(scene.entity(&EntityIdV2("rail".into())),original.entity(&EntityIdV2("rail".into())));
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
            scene.entity(&EntityIdV2("off:1".into())) else {panic!("expected native round offset");};
        assert_eq!(curve.degree,2);
        let q=curve.point_at(0.);
        assert!(q.distance(near.point_at(-4.,-1.))<=1e-9);
        offsets.push(curve.clone());
    }
    assert_eq!(offsets[0].knots,offsets[1].knots);
    assert_eq!(offsets[0].control_points,offsets[1].control_points);
}

#[test]
fn picked_tilted_closed_triangle_rounds_exterior_and_miters_interior_in_one_curve() {
    let mut r=KernelDocumentRegistryV2::default();
    let frame=Plane{origin:Vec3::new(12.,-7.,5.),x_axis:Vec3::new(0.6,0.8,0.),
        y_axis:Vec3::new(-0.48,0.36,0.8),normal:Vec3::new(0.64,-0.48,0.6)};
    let h=3_f64.sqrt();
    let at=|x,y|frame.point_at(x,y);
    for (doc,pick,d,outside) in [
        ("closed-round-outer",[2.,-1.],1.,true),
        ("closed-round-inner",[1.,0.25],0.5,false),
    ] {
        assert_eq!(rpc(&mut r,doc,"open",json!({}))["revision"],0);
        assert_eq!(exec(&mut r,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":LAYER,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true}}}))["revision"],1);
        let vertices=[at(0.,0.),at(4.,0.),at(2.,2.*h),at(0.,0.)];
        let controls=vertices.map(|p|[p.x,p.y,p.z,1.]);
        let source=json!({"type":"nurbs_curve","id":"triangle","degree":1,"closed":true,
            "controls":controls,"knots":[0.,0.,1.,2.,3.,3.]});
        assert_eq!(exec(&mut r,doc,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "geometry":source,"layer":LAYER,"object_id":"00000000-0000-4000-8000-000000000011"}}}))["revision"],2);
        let before=save(&mut r,doc,2);
        let edit=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"triangle",
            "chart":frame,"pick":pick,"distance":d,"corner":"round","output_prefix":"off"}]});
        let preview=exec(&mut r,doc,2,json!({"type":"preview","owner":"closed","base_revision":2,"edit":edit}));
        assert_eq!(preview["ok"],true,"{preview}");
        let out=&preview["result"]["reply"]["output"];
        assert_eq!(out["change"]["upserted"],json!(["off:1"]));
        assert_eq!(out["change"]["removed"],json!([]));
        let lease=&out["lease"];
        let view=rpc(&mut r,doc,"read",json!({"expectedRevision":2,"previewLease":lease,
            "entityId":"off:1","chordTolerance":0.001}));
        assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
        assert_eq!(save(&mut r,doc,2),before);
        assert_eq!(exec(&mut r,doc,2,json!({"type":"commit_preview","lease":lease}))["revision"],3);
        let saved=save(&mut r,doc,3);
        let cold=format!("{doc}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],3);
        assert_eq!(save(&mut r,&cold,3),saved);
        let view=rpc(&mut r,&cold,"read",json!({"expectedRevision":3,"chordTolerance":0.001}));
        let rows=view["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),2);
        assert!(rows.iter().any(|row|row["entityId"]=="off:1"&&row["layer"]==LAYER));
        let scene=KernelSessionV2::import_checkpoint_json("closed-offset",&saved).unwrap();
        let original=KernelSessionV2::import_checkpoint_json("original-triangle",&before).unwrap();
        assert_eq!(scene.entity(&EntityIdV2("triangle".into())),original.entity(&EntityIdV2("triangle".into())));
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
            scene.entity(&EntityIdV2("off:1".into())) else {panic!("closed analytic offset");};
        assert!(curve.closed);
        assert_eq!(curve.control_points.first(),curve.control_points.last());
        let (a,b)=curve.domain();
        if outside {
            assert_eq!(curve.degree,2);
            assert_eq!((a,b),(0.,9.));
            assert!(curve.point_at(a).distance(at(0.,-1.))<=1e-9);
            for (j,arc) in [1.,4.,7.].into_iter().enumerate() {
                let center=vertices[j+1];
                for i in 0..=24 {
                    let q=curve.point_at(arc+2.*f64::from(i)/24.)-center;
                    assert!((q.length()-1.).abs()<=1e-9 && q.dot(frame.normal).abs()<=1e-9);
                }
            }
            assert!(curve.derivative(a+1e-8).normalize().distance(curve.derivative(b-1e-8).normalize())<=1e-7);
        } else {
            assert_eq!(curve.degree,1);
            assert_eq!((a,b),(0.,3.));
            for (i,q) in [at(h*d,d),at(4.-h*d,d),at(2.,2.*h-2.*d)].into_iter().enumerate() {
                assert!(curve.point_at(i as f64).distance(q)<=1e-9);
            }
        }
        for (rev,op,expected) in [(3,"undo",&before),(4,"redo",&saved)] {
            assert_eq!(exec(&mut r,&cold,rev,json!({"type":op}))["revision"],rev+1);
            let actual=KernelSessionV2::import_checkpoint_json("actual",&save(&mut r,&cold,rev+1)).unwrap();
            let expected=KernelSessionV2::import_checkpoint_json("expected",expected).unwrap();
            assert_eq!(actual.document_graph(),expected.document_graph());
            assert!(actual.entities().eq(expected.entities()));
        }
    }
}

#[test]
fn concave_round_offset_ignores_only_disjoint_finite_spans_in_a_rotated_chart() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="closed-round-rotated-concave";
    assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
    let controls=[[0.,0.],[4.,0.],[4.,4.],[2.,4.],[1.,3.],[0.,4.],[0.,0.]]
        .map(|[x,y]|[x,y,7.,1.]);
    let source=json!({"type":"nurbs_curve","id":"concave","degree":1,"closed":true,
        "knots":[0.,0.,1.,2.,3.,4.,5.,6.,6.],"controls":controls});
    assert_eq!(exec(&mut r,d,0,source)["revision"],1);
    let before=save(&mut r,d,1);
    let (s,c)=3_f64.to_radians().sin_cos();
    let chart=Plane{origin:point(0.,0.),x_axis:Vec3::new(c,s,0.),
        y_axis:Vec3::new(-s,c,0.),normal:Vec3::unit_z()};
    let edit=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"concave",
        "chart":chart,"pick":[2.*c-s,-2.*s-c],"distance":0.2,"corner":"round","output_prefix":"off"}]});
    let preview=exec(&mut r,d,1,json!({"type":"preview","owner":"concave-offset","base_revision":1,"edit":edit}));
    assert_eq!(preview["ok"],true,"{preview}");
    let out=&preview["result"]["reply"]["output"];
    assert_eq!(out["change"]["upserted"],json!(["off:1"]));
    assert_eq!(out["change"]["removed"],json!([]));
    let read=rpc(&mut r,d,"read",json!({"expectedRevision":1,"previewLease":out["lease"],
        "entityId":"off:1","chordTolerance":0.001}));
    assert_eq!(read["result"]["views"][0]["display"]["status"],"ready","{read}");
    assert_eq!(save(&mut r,d,1),before);
    assert_eq!(exec(&mut r,d,1,json!({"type":"commit_preview","lease":out["lease"]}))["revision"],2);
    let saved=save(&mut r,d,2);
    let scene=KernelSessionV2::import_checkpoint_json("concave-offset",&saved).unwrap();
    let original=KernelSessionV2::import_checkpoint_json("concave-source",&before).unwrap();
    let id=EntityIdV2("concave".into());
    assert_eq!(scene.entity(&id),original.entity(&id));
    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
        scene.entity(&EntityIdV2("off:1".into())) else {panic!("expected one native closed offset");};
    assert!(curve.closed && curve.degree==2);
    assert_eq!(curve.control_points.first(),curve.control_points.last());
    assert!(curve.point_at(0.).distance(point(0.,-0.2))<=1e-9);
    assert!(curve.point_at(1.).distance(point(4.,-0.2))<=1e-9);
}

#[test]
fn rotated_closed_round_coalesces_a_true_straight_station_but_keeps_the_near_turn() {
    let mut r=KernelDocumentRegistryV2::default();
    let (s,c)=3_f64.to_radians().sin_cos();
    let chart=Plane{origin:point(0.,0.),x_axis:Vec3::new(c,s,0.),
        y_axis:Vec3::new(-s,c,0.),normal:Vec3::unit_z()};
    for (d,p,near_turn) in [
        ("rotated-collinear-seam",[[1.3,0.],[4.,0.],[4.,4.],[0.,4.],[0.,0.],[1.3,0.]],false),
        ("rotated-near-real-turn",[[0.,0.],[1.3,-1e-5],[4.,0.],[4.,4.],[0.,4.],[0.,0.]],true),
    ] {
        assert_eq!(rpc(&mut r,d,"open",json!({}))["revision"],0);
        let controls=p.map(|[x,y]|[x,y,7.,1.]);
        let source=json!({"type":"nurbs_curve","id":"poly","degree":1,"closed":true,
            "knots":[0.,0.,1.,2.,3.,4.,5.,5.],"controls":controls});
        assert_eq!(exec(&mut r,d,0,source)["revision"],1);
        let before=save(&mut r,d,1);
        let edit=json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"poly",
            "chart":chart,"pick":[2.*c-s,-2.*s-c],"distance":0.2,"corner":"round","output_prefix":"off"}]});
        let preview=exec(&mut r,d,1,json!({"type":"preview","owner":"rotated-round","base_revision":1,"edit":edit}));
        assert_eq!(preview["ok"],true,"{preview}");
        let out=&preview["result"]["reply"]["output"];
        assert_eq!(out["change"]["upserted"],json!(["off:1"]));
        assert_eq!(out["change"]["removed"],json!([]));
        let view=rpc(&mut r,d,"read",json!({"expectedRevision":1,"previewLease":out["lease"],
            "entityId":"off:1","chordTolerance":0.001}));
        assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
        assert_eq!(save(&mut r,d,1),before);
        assert_eq!(exec(&mut r,d,1,json!({"type":"commit_preview","lease":out["lease"]}))["revision"],2);
        let saved=save(&mut r,d,2);
        let scene=KernelSessionV2::import_checkpoint_json("rotated-round",&saved).unwrap();
        let original=KernelSessionV2::import_checkpoint_json("rotated-source",&before).unwrap();
        let src=EntityIdV2("poly".into());
        assert_eq!(scene.entity(&src),original.entity(&src));
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
            scene.entity(&EntityIdV2("off:1".into())) else{panic!("expected one analytic closed curve");};
        assert!(curve.closed && curve.degree==2);
        assert_eq!(curve.control_points.first(),curve.control_points.last());
        if near_turn {
            let arc_a=curve.point_at(1.);
            let arc_b=curve.point_at(2.);
            assert!(arc_a.distance(arc_b)>1e-7);
            let turn=point(1.3,-1e-5);
            for t in [1.,1.5,2.] {
                assert!((curve.point_at(t).distance(turn)-0.2).abs()<=1e-9);
            }
            assert!(curve.control_points[3].weight<1.);
        } else {
            // The first real corner is (4,0); no seam arc at (1.3,0).
            assert!(curve.point_at(0.).distance(point(4.2,0.))<=1e-9);
            assert!(curve.point_at(1.).distance(point(4.2,4.))<=1e-9);
        }
    }
}
