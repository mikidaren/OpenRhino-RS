//! Native fitted curve command across the production JSON session boundary.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};

fn rpc(r: &mut KernelDocumentRegistryV2, id: &str, op: &str, args: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":id,"op":op});
    request.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    let raw = request.to_string();
    let reply = run_session_command_v2(r, &raw);
    println!("REBUILD_CURVE_WIRE {}", json!([raw, reply]));
    serde_json::from_str(&reply).unwrap()
}
fn execute(r: &mut KernelDocumentRegistryV2,id:&str,rev:u64,command:Value)->Value{
    rpc(r,id,"execute",json!({"expectedRevision":rev,"command":command}))
}
fn archive(r:&mut KernelDocumentRegistryV2,id:&str,rev:u64)->String{
    rpc(r,id,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].as_str().unwrap().into()
}
fn read(r:&mut KernelDocumentRegistryV2,id:&str,rev:u64)->Value{
    let res=rpc(r,id,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}));
    assert_eq!(res["ok"],true,"{res}");
    res["result"].clone()
}
fn point(x:f64,y:f64,z:f64)->Value{json!({"x":x,"y":y,"z":z})}
fn command(count:usize, degree:usize)->Value{
    json!({"type":"curve_edit","edits":[{"operation":"rebuild_curves","sources":["source"],"count":count,"degree":degree}]})
}
#[test]
fn rebuild_wire_preserves_id_layer_and_actual_pole_count_with_cold_undo(){
    let layer="00000000-0000-0000-0000-00000000000a";
    let object="00000000-0000-0000-0000-00000000000b";
    for (doc,closed) in [("open-rebuild",false),("closed-rebuild",true)] {
        let mut r=KernelDocumentRegistryV2::default();
        assert_eq!(rpc(&mut r,doc,"open",json!({}))["revision"],0);
        let attrs=json!({"id":layer,"name":"Curves","parent":null,"material":null,
            "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true});
        assert_eq!(execute(&mut r,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":attrs}}))["revision"],1);
        let points=[point(0.,0.,5.),point(3.,0.,6.),point(4.,3.,8.),point(0.,2.,5.)];
        let geometry=json!({"type":"polyline","id":"source","points":points,"closed":closed});
        assert_eq!(execute(&mut r,doc,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":object,"geometry":geometry}}}))["revision"],2);
        let before=read(&mut r,doc,2);
        let frozen=archive(&mut r,doc,2);
        assert_eq!(execute(&mut r,doc,2,command(3,3))["ok"],false);
        let edit=command(8,3);
        let p=execute(&mut r,doc,2,json!({"type":"preview","owner":"rebuild","base_revision":2,"edit":edit}));
        assert_eq!(p["ok"],true,"{p}");
        let lease=&p["result"]["reply"]["output"]["lease"];
        let shown=rpc(&mut r,doc,"read",json!({"expectedRevision":2,"previewLease":lease,"entityId":"source","chordTolerance":0.001}));
        let ready=shown["result"]["views"].as_array().unwrap();
        assert_eq!(ready[0]["entityId"],"source");
        assert_eq!(ready[0]["display"]["kind"],"curve");
        assert_eq!(ready[0]["display"]["status"],"ready","{shown}");
        assert_eq!(archive(&mut r,doc,2),frozen);
        let applied=execute(&mut r,doc,2,json!({"type":"commit_preview","lease":lease}));
        assert_eq!(applied["revision"],3,"{applied}");
        let after=read(&mut r,doc,3);
        assert_eq!(after["documentGraph"],before["documentGraph"]);
        assert_eq!(after["views"].as_array().unwrap().len(),1);
        let saved=archive(&mut r,doc,3);
        let fresh=KernelSessionV2::import_checkpoint_json("cold",&saved).unwrap();
        let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=fresh.entity(&EntityIdV2("source".into()))
        else {panic!("expected the same ID to own the rebuilt spline")};
        assert_eq!((curve.degree,curve.control_points.len(),curve.closed),(3,8,closed));
        assert_eq!(serde_json::to_value(curve.start_point()).unwrap(),points[0]);
        assert_eq!(serde_json::to_value(curve.end_point()).unwrap(),points[if closed{0}else{3}]);
        let cold=format!("{doc}-cold");
        assert_eq!(rpc(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],3);
        assert_eq!(execute(&mut r,&cold,3,json!({"type":"undo"}))["revision"],4);
        let undone=read(&mut r,&cold,4);
        assert_eq!(undone["views"],before["views"]);
        assert_eq!(undone["documentGraph"],before["documentGraph"]);
        assert_eq!(execute(&mut r,&cold,4,json!({"type":"redo"}))["revision"],5);
        assert_eq!(read(&mut r,&cold,5)["views"],after["views"]);
    }
}

#[test]
fn rebuild_wire_keeps_large_geometry_in_short_knot_spans() {
    // A 10 m excursion is packed between 0.5001 and 0.5002. A uniform
    // parameter table with 2048 divisions misses those spans completely.
    let fixtures = [
        (1, vec![0.,0.,0.5001,0.50015,0.5002,1.,1.],
            vec![[0.,0.,0.,1.],[5.,0.,0.,1.],[5.,10.,0.,1.],[5.,0.,0.,1.],[10.,0.,0.,1.]]),
        (2, vec![0.,0.,0.,0.5001,0.5001,0.5002,0.5002,1.,1.,1.],
            vec![[0.,0.,0.,1.],[2.5,0.,0.,1.],[5.,0.,0.,1.],[5.,20.,0.,1.],
                 [5.,0.,0.,1.],[7.5,0.,0.,1.],[10.,0.,0.,1.]]),
    ];
    for (degree, knots, controls) in fixtures {
        let mut r = KernelDocumentRegistryV2::default();
        let doc = "rebuild-narrow-spans";
        assert_eq!(rpc(&mut r, doc, "open", json!({}))["revision"], 0);
        let source = json!({"type":"nurbs_curve", "id":"source", "degree":degree,
            "closed":false, "knots":knots, "controls":controls
        });
        let created = execute(&mut r, doc, 0, source);
        assert_eq!(created["revision"], 1, "{created}");
        let outcome = execute(&mut r, doc, 1, command(10, 3));
        assert_eq!(outcome["revision"], 2, "{outcome}");
        let saved = archive(&mut r, doc, 2);
        let fresh = KernelSessionV2::import_checkpoint_json("cold-narrow-spans", &saved).unwrap();
        let Some(KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve }, ..
        }) = fresh.entity(&EntityIdV2("source".into())) else {
            panic!("expected rebuilt spline at the original ID")
        };
        assert_eq!((curve.degree, curve.control_points.len()), (3, 10));
        let max_y = (0..=128)
            .map(|i| curve.point_at(f64::from(i) / 128.).y)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(max_y > 8., "degree {degree} short spans were lost: {max_y}");
        assert_eq!(serde_json::to_value(curve.start_point()).unwrap(), point(0., 0., 0.));
        assert_eq!(serde_json::to_value(curve.end_point()).unwrap(), point(10., 0., 0.));
    }
}
