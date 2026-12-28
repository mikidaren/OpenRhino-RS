use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D},
    NurbsCurve,
};

fn call(r: &mut KernelDocumentRegistryV2, d: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(d);
    let input = req.to_string();
    let reply = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([input, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}
fn exec(rev: u64, command: Value) -> Value {
    json!({"op":"execute","expectedRevision":rev,"command":command})
}
fn checkpoint(rev: u64) -> Value {
    json!({"op":"checkpoint","expectedRevision":rev})
}
fn read(rev: u64) -> Value {
    json!({"op":"read","expectedRevision":rev,"chordTolerance":0.01})
}
fn archive(v: &Value) -> &str {
    v["result"]["archive"].as_str().unwrap()
}
fn spline(s: &KernelSessionV2) -> &NurbsCurve {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        s.entity(&EntityIdV2("path".into())) else { panic!("missing authored spline") };
    curve
}
fn move_pole(index: usize, point: Vec3) -> Value {
    json!({"type":"curve_edit","edits":[{"operation":"move_curve_control","curve":"path","index":index,"point":point}]})
}

#[test]
fn native_authored_pole_preview_commit_and_cold_undo_keep_binding_and_basis() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "move-native-weighted-pole";
    let l = "00000000-0000-4000-8000-000000000021";
    let o = "00000000-0000-4000-8000-000000000022";
    let q = |r: &mut KernelDocumentRegistryV2, v| call(r, doc, v);
    assert_eq!(q(&mut r,json!({"op":"open"}))["ok"], true);
    assert_eq!(q(&mut r,exec(0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":l,"name":"Curves","parent":null,"material":null,"color":[0,0,0,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
    }}})))["ok"], true);
    let author = q(&mut r,exec(1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":l,"object_id":o,"geometry":{"type":"nurbs_curve","id":"path","degree":2,
        "knots":[0.,0.,0.,0.375,1.,1.,1.],"controls":[[0.,0.,0.,1.5],[1.,2.,3.,0.75],[3.,2.,1.,2.],[4.,0.,1.,1.]],
        "closed":false}
    }}})));
    assert_eq!(author["ok"], true, "{author}");
    let before = q(&mut r,checkpoint(2));
    let old_view = q(&mut r,read(2));
    let original = KernelSessionV2::import_checkpoint_json("original",archive(&before)).unwrap();
    let destination = Vec3::new(1.125,-2.,4.25);
    let cmd = move_pole(1,destination);
    assert_eq!(q(&mut r,exec(2,move_pole(99,destination)))["ok"],false);
    assert_eq!(q(&mut r,checkpoint(2)),before);
    let staged = q(&mut r,exec(2,json!({"type":"preview","owner":"points","base_revision":2,"edit":cmd})));
    assert_eq!(staged["ok"],true,"{staged}");
    let state = &staged["result"]["reply"]["output"];
    assert_eq!(state["change"]["upserted"],json!(["path"]));
    assert_eq!(state["change"]["removed"],json!([]));
    let lease = &state["lease"];
    let ghost = q(&mut r,json!({"op":"read","expectedRevision":2,"chordTolerance":0.01,
        "entityIds":["path"],"previewLease":lease}));
    assert_eq!(ghost["result"]["views"][0]["display"]["status"],"ready","{ghost}");
    assert_ne!(ghost["result"]["views"],old_view["result"]["views"]);
    assert_eq!(q(&mut r,checkpoint(2)),before);
    let done = q(&mut r,exec(2,json!({"type":"commit_preview","lease":lease})));
    assert_eq!(done["revision"],3,"{done}");
    let new_view = q(&mut r,read(3));
    assert_eq!(new_view["result"]["views"],ghost["result"]["views"]);
    assert_eq!(new_view["result"]["documentGraph"],old_view["result"]["documentGraph"]);
    assert_eq!(new_view["result"]["documentGraph"]["objects"][0]["id"],o);
    assert_eq!(q(&mut r,exec(3,cmd))["revision"],3); // same world target is not a second edit
    let saved = q(&mut r,checkpoint(3));
    let restored = KernelSessionV2::import_checkpoint_json("restored",archive(&saved)).unwrap();
    let mut expected = spline(&original).clone();
    expected.control_points[1].pos = destination;
    assert_eq!(spline(&restored),&expected);
    assert!(expected.evaluate(0.5).distance(spline(&original).evaluate(0.5)) > 0.1);
    let cold = "cold-pole-history";
    assert_eq!(call(&mut r,cold,json!({"op":"stage_open","archive":archive(&saved)}))["ok"],true);
    assert_eq!(call(&mut r,cold,exec(3,json!({"type":"undo"})))["ok"],true);
    let undo = call(&mut r,cold,read(4));
    assert_eq!(undo["result"]["views"],old_view["result"]["views"]);
    assert_eq!(undo["result"]["documentGraph"],old_view["result"]["documentGraph"]);
    assert_eq!(call(&mut r,cold,exec(4,json!({"type":"redo"})))["ok"],true);
    let redo = call(&mut r,cold,read(5));
    assert_eq!(redo["result"]["views"],new_view["result"]["views"]);
}

#[test]
fn moving_the_clamped_closure_control_preserves_both_seam_aliases() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "move-closed-control-seam";
    assert_eq!(call(&mut r,doc,json!({"op":"open"}))["ok"],true);
    let authored = call(&mut r,doc,exec(0,json!({"type":"nurbs_curve","id":"path","degree":2,"closed":true,
        "knots":[0.,0.,0.,1.,1.,2.,2.,2.],
        "controls":[[0.,0.,0.,1.],[1.,0.,0.,2.],[3.,3.,0.,3.],[0.,2.,1.,2.],[0.,0.,0.,0.75]]
    })));
    assert_eq!(authored["ok"],true,"{authored}");
    let to = Vec3::new(-1.,-0.5,0.125);
    let done = call(&mut r,doc,exec(1,move_pole(4,to)));
    assert_eq!(done["ok"],true,"{done}");
    let saved = call(&mut r,doc,checkpoint(2));
    let cold = KernelSessionV2::import_checkpoint_json("closed-restored",archive(&saved)).unwrap();
    let c = spline(&cold);
    assert!(c.closed);
    assert_eq!(c.control_points[0].pos,to);
    assert_eq!(c.control_points[4].pos,to);
    assert_eq!(c.control_points[0].weight,1.);
    assert_eq!(c.control_points[4].weight,0.75);
    assert!(c.evaluate(0.).distance(c.evaluate(2.))<1e-12);
}

fn selected_poles(id: &str, indices: &[usize], axes: [bool; 3], target: Vec3, frame: Option<tomo_geom::Plane>) -> Value {
    let mut op = json!({"operation":"set_curve_control_coordinates","curve":id,"indices":indices,
        "axes":axes,"world_point":target});
    if let Some(frame) = frame { op["frame"] = json!(frame); }
    op
}
fn named_spline<'a>(s: &'a KernelSessionV2, id: &str) -> &'a NurbsCurve {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        s.entity(&EntityIdV2(id.into())) else { panic!("missing authored spline {id}") };
    curve
}
fn curve_command(id: &str, c: &NurbsCurve) -> Value {
    let controls: Vec<_> = c.control_points.iter().map(|p| [p.pos.x,p.pos.y,p.pos.z,p.weight]).collect();
    json!({"type":"nurbs_curve","id":id,"degree":c.degree,"knots":c.knots,"controls":controls,"closed":c.closed})
}
fn set_pt_preview(rev: u64, edits: Vec<Value>) -> Value {
    exec(rev,json!({"type":"preview","owner":"set-pt-poles","base_revision":rev,
        "edit":{"type":"curve_edit","edits":edits}}))
}

#[test]
fn selected_set_pt_is_one_exact_tilted_preview_for_weighted_curves_and_seam_aliases() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "set-pt-grouped-authored-grips";
    let send = |r: &mut KernelDocumentRegistryV2, rq| call(r,doc,rq);
    assert_eq!(send(&mut r,json!({"op":"open"}))["ok"],true);
    let layer = "00000000-0000-4000-8000-000000000021";
    let l = json!({"id":layer,"name":"Walls","parent":null,"material":null,"color":[0,0,0,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true});
    assert_eq!(send(&mut r,exec(0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":l}})))["ok"],true);
    let p = |x,y,z,w| tomo_nurbs::ControlPoint::new(Vec3::new(x,y,z),w);
    let closed = NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,2.,2.,2.],
        vec![p(0.,0.,0.,1.),p(1.,0.,1.,2.),p(3.,3.,2.,3.),p(0.,2.,1.,2.),p(0.,0.,0.,0.75)],true).unwrap();
    let open = NurbsCurve::from_weighted_control_points(&[
        p(9.,9.,1.,1.),p(11.,8.,2.,0.5),p(13.,10.,3.,1.5),p(10.,13.,5.,2.)],2,false).unwrap();
    for (i,id,c) in [(1,"closed",&closed),(2,"open",&open)] {
        let object = format!("00000000-0000-4000-8000-00000000003{i}");
        let reply = send(&mut r,exec(i,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":object,"geometry":curve_command(id,c)}}})));
        assert_eq!(reply["ok"],true,"{reply}");
    }
    let before=send(&mut r,checkpoint(3));
    let original=send(&mut r,read(3));
    let basis=tomo_geom::Plane{origin:Vec3::new(100.,-200.,40.),x_axis:Vec3::new(0.6,0.8,0.),
        y_axis:Vec3::new(-0.48,0.36,0.8),normal:Vec3::new(0.64,-0.48,0.6)};
    let target=Vec3::new(4.,6.,5.);
    let axes=[true,false,true];
    let first=selected_poles("closed",&[0,2,4,2],axes,target,Some(basis));
    let bad=selected_poles("open",&[1,700],axes,target,Some(basis));
    let rejected=send(&mut r,set_pt_preview(3,vec![first.clone(),bad]));
    assert_eq!(rejected["ok"],false,"{rejected}");
    assert_eq!(send(&mut r,checkpoint(3)),before);
    let second=selected_poles("open",&[1,3],axes,target,Some(basis));
    let draft=send(&mut r,set_pt_preview(3,vec![first,second]));
    assert_eq!(draft["ok"],true,"{draft}");
    assert_eq!(draft["revision"],3);
    let output=&draft["result"]["reply"]["output"];
    assert_eq!(output["change"]["upserted"],json!(["closed","open"]));
    assert_eq!(output["change"]["removed"],json!([]));
    let lease=&output["lease"];
    let ghost=send(&mut r,json!({"op":"read","expectedRevision":3,"chordTolerance":0.01,
        "entityIds":["closed","open"],"previewLease":lease}));
    let views=ghost["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    assert!(views.iter().all(|v|v["display"]["status"]=="ready"));
    assert_eq!(send(&mut r,checkpoint(3)),before);
    assert_eq!(send(&mut r,read(3)),original);
    let done=send(&mut r,exec(3,json!({"type":"commit_preview","lease":lease})));
    assert_eq!(done["revision"],4,"{done}");
    let committed=send(&mut r,read(4));
    assert_eq!(committed["result"]["views"],ghost["result"]["views"]);
    assert_eq!(committed["result"]["documentGraph"],original["result"]["documentGraph"]);
    assert_eq!(committed["result"]["undoDepth"],4);
    let saved=send(&mut r,checkpoint(4));
    let result=KernelSessionV2::import_checkpoint_json("set-pt-poles-restored",archive(&saved)).unwrap();
    for (id,old,changed) in [("closed",&closed,vec![0,2,4]),("open",&open,vec![1,3])] {
        let after=named_spline(&result,id);
        assert_eq!((&after.knots,after.degree,after.closed),(&old.knots,old.degree,old.closed));
        for (i,(a,b)) in after.control_points.iter().zip(&old.control_points).enumerate() {
            assert_eq!(a.weight,b.weight);
            if changed.contains(&i) {
                assert!((a.pos-target).dot(basis.x_axis).abs()<1e-12);
                assert!((a.pos-target).dot(basis.normal).abs()<1e-12);
                assert!((a.pos-b.pos).dot(basis.y_axis).abs()<1e-12);
                assert_ne!(a.pos,b.pos);
            } else { assert_eq!(a,b); }
        }
        let (lo,hi)=after.domain();
        if old.closed { assert!(after.evaluate(lo).distance(after.evaluate(hi))<1e-12); }
    }
    let cold="set-pt-grouped-cold";
    assert_eq!(call(&mut r,cold,json!({"op":"stage_open","archive":archive(&saved)}))["ok"],true);
    assert_eq!(call(&mut r,cold,exec(4,json!({"type":"undo"})))["revision"],5);
    assert_eq!(call(&mut r,cold,read(5))["result"]["views"],original["result"]["views"]);
    assert_eq!(call(&mut r,cold,exec(5,json!({"type":"redo"})))["revision"],6);
    assert_eq!(call(&mut r,cold,read(6))["result"]["views"],committed["result"]["views"]);
}

#[test]
fn selected_world_axis_set_pt_is_not_limited_by_curve_edit_row_count() {
    let mut r=KernelDocumentRegistryV2::default();
    let doc="set-pt-many-authored-poles";
    let s=NurbsCurve::from_control_points(&(0..270).map(|i|Vec3::new(i as f64,(i%3) as f64,2.)).collect::<Vec<_>>(),1,false).unwrap();
    assert_eq!(call(&mut r,doc,json!({"op":"open"}))["ok"],true);
    assert_eq!(call(&mut r,doc,exec(0,curve_command("path",&s)))["ok"],true);
    let indices=(0..269).collect::<Vec<_>>();
    let edit=selected_poles("path",&indices,[false,false,true],Vec3::new(-20.,-30.,7.),None);
    let done=call(&mut r,doc,exec(1,json!({"type":"curve_edit","edits":[edit]})));
    assert_eq!(done["revision"],2,"{done}");
    let saved=call(&mut r,doc,checkpoint(2));
    let cold=KernelSessionV2::import_checkpoint_json("set-pt-many-restored",archive(&saved)).unwrap();
    let mut expected=s.clone();
    for &i in &indices { expected.control_points[i].pos.z=7.; }
    assert_eq!(spline(&cold),&expected);
}

#[test]
fn periodic_selected_poles_preserve_both_authored_aliases_and_native_display() {
    let mut r=KernelDocumentRegistryV2::default();
    let doc="set-pt-periodic-pole-alias";
    let p=|x,y,z,w|tomo_nurbs::ControlPoint::new(Vec3::new(x,y,z),w);
    let source=NurbsCurve::from_weighted_control_points(&[
        p(9.,9.,1.,1.),p(11.,8.,2.,0.5),p(13.,10.,3.,1.5),p(10.,13.,5.,2.)],2,true).unwrap();
    assert_eq!(call(&mut r,doc,json!({"op":"open"}))["ok"],true);
    assert_eq!(call(&mut r,doc,exec(0,curve_command("path",&source)))["ok"],true);
    let original=call(&mut r,doc,read(1));
    let before=call(&mut r,doc,checkpoint(1));
    let assert_display=|reply:&Value,expected_start:Vec3|{
        assert_eq!(reply["ok"],true,"{reply}");
        let views=reply["result"]["views"].as_array().unwrap();
        assert_eq!(views.len(),1);
        assert_eq!(views[0]["entityId"],"path");
        let display=&views[0]["display"];
        assert_eq!(display["status"],"ready","{display}");
        assert_eq!(display["representation"],"nurbs_polyline");
        let origin:Vec3=serde_json::from_value(display["placement"]["origin"].clone()).unwrap();
        assert!(origin.distance(expected_start)<1e-12,"{origin:?} != {expected_start:?}");
        let positions=display["positions"].as_array().unwrap();
        assert!(positions.len()>2);
        assert_eq!(positions[0],json!([0.,0.,0.]));
        let end:[f64;3]=serde_json::from_value(positions.last().unwrap().clone()).unwrap();
        assert!(Vec3::new(end[0],end[1],end[2]).length()<1e-12);
    };
    assert_display(&original,source.start_point());
    let shift=source.control_points.len()-source.degree;
    let mut expected=source.clone();
    expected.control_points[1].pos.y=4.;
    expected.control_points[1+shift].pos.y=4.;
    let row=selected_poles("path",&[shift+1], [false,true,false],Vec3::new(0.,4.,0.),None);
    let draft=call(&mut r,doc,set_pt_preview(1,vec![row.clone()]));
    assert_eq!(draft["ok"],true,"{draft}");
    let lease=&draft["result"]["reply"]["output"]["lease"];
    let preview=call(&mut r,doc,json!({"op":"read","expectedRevision":1,"entityId":"path",
        "chordTolerance":0.01,"previewLease":lease}));
    assert_eq!(preview["revision"],1);
    assert_display(&preview,expected.start_point());
    assert_ne!(preview["result"]["views"],original["result"]["views"]);
    assert_eq!(call(&mut r,doc,checkpoint(1)),before);
    assert_eq!(call(&mut r,doc,read(1)),original);
    assert_eq!(call(&mut r,doc,exec(1,json!({"type":"cancel_preview","lease":lease})))["ok"],true);
    assert_eq!(call(&mut r,doc,checkpoint(1)),before);
    let recorded=call(&mut r,doc,exec(1,json!({"type":"curve_edit","edits":[row]})));
    assert_eq!(recorded["revision"],2,"{recorded}");
    let committed=call(&mut r,doc,read(2));
    assert_eq!(committed["result"]["views"],preview["result"]["views"]);
    let saved=call(&mut r,doc,checkpoint(2));
    let restored=KernelSessionV2::import_checkpoint_json("set-pt-periodic-cold",archive(&saved)).unwrap();
    let actual=spline(&restored);
    assert_eq!(actual,&expected);
    let (lo,hi)=actual.domain();
    assert!(actual.evaluate(lo).distance(actual.evaluate(hi))<1e-12);
    let cold="set-pt-periodic-wire-cold";
    assert_eq!(call(&mut r,cold,json!({"op":"stage_open","archive":archive(&saved)}))["ok"],true);
    assert_eq!(call(&mut r,cold,read(2))["result"]["views"],committed["result"]["views"]);
    assert_eq!(call(&mut r,cold,exec(2,json!({"type":"undo"})))["revision"],3);
    assert_eq!(call(&mut r,cold,read(3))["result"]["views"],original["result"]["views"]);
    assert_eq!(call(&mut r,cold,exec(3,json!({"type":"redo"})))["revision"],4);
    assert_eq!(call(&mut r,cold,read(4))["result"]["views"],committed["result"]["views"]);
}
