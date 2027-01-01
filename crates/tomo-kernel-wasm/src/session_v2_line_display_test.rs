use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::Curve3D;

fn rpc(registry: &mut KernelDocumentRegistryV2, request: Value) -> Value {
    serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap()
}
fn open(registry: &mut KernelDocumentRegistryV2, id: &str) {
    assert_eq!(
        rpc(registry, json!({"protocolVersion":2,"documentId":id,"op":"open"}))["ok"],
        true
    );
}
fn execute(registry: &mut KernelDocumentRegistryV2, id: &str, revision: u64, command: Value) -> Value {
    rpc(registry, json!({"protocolVersion":2,"documentId":id,"op":"execute",
        "expectedRevision":revision,"command":command}))
}
fn read(registry: &mut KernelDocumentRegistryV2, id: &str, revision: u64) -> Value {
    let data=rpc(registry, json!({"protocolVersion":2,"documentId":id,"op":"read",
        "expectedRevision":revision,"chordTolerance":0.001}));
    assert_eq!(data["ok"],true,"{data}");
    data["result"]["views"].clone()
}

#[test]
fn exact_line_display_keeps_rust_owner_and_anchored_offset_across_replay() {
    let mut registry=KernelDocumentRegistryV2::default();
    open(&mut registry,"line-author");
    let start=json!({"x":40_000_000.0,"y":-5_000_000.0,"z":3.0});
    let end=json!({"x":40_000_000.125,"y":-5_000_000.25,"z":3.5});
    let command=json!({"type":"line","id":"survey-line","start":start,"end":end});
    assert_eq!(execute(&mut registry,"line-author",0,command.clone())["revision"],1);
    let row=read(&mut registry,"line-author",1);
    assert_eq!(row,json!([{"entityId":"survey-line","nativeSelection":{"kind":"line","closed":false},"display":{
        "kind":"curve","status":"ready","representation":"line",
        "placement":{"origin":start,"x_axis":{"x":1.0,"y":0.0,"z":0.0},
            "y_axis":{"x":0.0,"y":1.0,"z":0.0},"normal":{"x":0.0,"y":0.0,"z":1.0}},
        "positions":[[0.0,0.0,0.0],[0.125,-0.25,0.5]],
    }}]));
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"line-author","op":"checkpoint","expectedRevision":1}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    let journal:Value=serde_json::from_str(archive).unwrap();
    assert_eq!(journal["edits"].as_array().unwrap().len(),1);
    let line=&journal["snapshots"][0];
    assert_eq!(line["kind"],"line");
    assert_eq!(line["id"],command["id"]);
    for point in ["start","end"] {
        assert_eq!(line[point],json!([command[point]["x"],command[point]["y"],command[point]["z"]]));
    }
    let mut cold=KernelDocumentRegistryV2::default();
    let opened=rpc(&mut cold,json!({"protocolVersion":2,"documentId":"line-cold","op":"stage_open","archive":archive}));
    assert_eq!(opened["revision"],1);
    assert_eq!(read(&mut cold,"line-cold",1),row);
    assert_eq!(execute(&mut cold,"line-cold",1,json!({"type":"undo"}))["revision"],2);
    assert_eq!(read(&mut cold,"line-cold",2),json!([]));
    assert_eq!(execute(&mut cold,"line-cold",2,json!({"type":"redo"}))["revision"],3);
    assert_eq!(read(&mut cold,"line-cold",3),row);
}

#[test]
fn exact_line_display_failure_does_not_drop_authority_or_activate_other_curves() {
    let mut registry=KernelDocumentRegistryV2::default();
    open(&mut registry,"huge");
    let command=json!({"type":"line","id":"too-wide-for-display",
        "start":{"x":0.0,"y":0.0,"z":0.0},"end":{"x":1.0e50,"y":0.0,"z":0.0}});
    assert_eq!(execute(&mut registry,"huge",0,command)["revision"],1);
    assert_eq!(read(&mut registry,"huge",1),json!([{"entityId":"too-wide-for-display","display":{
        "kind":"curve","status":"unavailable","code":"lineDisplayUnrepresentable"}}]));
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"huge","op":"checkpoint","expectedRevision":1}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    let snapshot:Value=serde_json::from_str(archive).unwrap();
    let persisted=&snapshot["snapshots"][0];
    assert_eq!(persisted["kind"],"line");
    assert_eq!(persisted["id"],"too-wide-for-display");
    assert_eq!(persisted["end"][0].as_f64(),Some(1.0e50));

    let id=EntityIdV2("unsupported-ellipse".into());
    let entity=KernelEntityV2::Curve {id:id.clone(),curve:Curve3D::Ellipse{frame:Plane::xy(),radius_x:1.0,radius_y:0.5}};
    assert_eq!(display(&id,&entity,0.001),json!({"entityId":"unsupported-ellipse","display":{
        "kind":"curve","status":"unavailable","code":"curveDisplayUnsupported"}}));
}

#[test]
fn rational_curve_display_is_adaptive_local_and_read_only() {
    use tomo_nurbs::{ControlPoint,NurbsCurve};
    let x=40_000_000.;
    let id=EntityIdV2("survey-arc".into());
    let curve=NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,1.],vec![
        ControlPoint::new(Vec3::new(x+1.,0.,0.),1.),
        ControlPoint::new(Vec3::new(x+1.,1.,0.),0.5_f64.sqrt()),
        ControlPoint::new(Vec3::new(x,1.,0.),1.),
    ],false).unwrap();
    let entity=KernelEntityV2::Curve{id:id.clone(),curve:Curve3D::NurbsCurve{curve}};
    let original=entity.clone();
    let shown=display(&id,&entity,0.001);
    assert_eq!(shown["entityId"],"survey-arc");
    let d=&shown["display"];
    assert_eq!(d["status"],"ready","{d}");
    assert_eq!(d["representation"],"nurbs_polyline");
    assert_eq!(d["placement"]["origin"],json!({"x":x+1.,"y":0.,"z":0.}));
    let points=d["positions"].as_array().unwrap();
    assert!(points.len()>4);
    assert_eq!(points[0],json!([0.,0.,0.]));
    assert_eq!(points[points.len()-1],json!([-1.,1.,0.]));
    for p in points {
        let q=[p[0].as_f64().unwrap()+1.,p[1].as_f64().unwrap()];
        assert!((q[0].hypot(q[1])-1.).abs() < 1e-10);
    }
    assert_eq!(entity,original);
}

#[test]
fn native_rational_cold_open_is_validated_before_wire_document_is_published() {
    use tomo_nurbs::brep::v2::session::KernelSessionV2;
    use tomo_nurbs::io_3dm_v2::import_native_3dm_geometry_at;
    let data=include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_editable_mm.3dm");
    let mut source=KernelSessionV2::new("archived-source").unwrap();
    import_native_3dm_geometry_at(data,&mut source,0).unwrap();
    source.execute_at(1,KernelCommandV2::Undo{}).unwrap();
    let archive=source.export_checkpoint_json().unwrap();
    let mut registry=KernelDocumentRegistryV2::default();
    let cold_request=|archive:String| json!({"protocolVersion":2,"documentId":"fresh-file",
        "op":"stage_open","archive":archive});
    let poisoned=archive.replace("tomo.session-history/2","tomo.session-history/1");
    assert_ne!(archive,poisoned);
    assert_eq!(rpc(&mut registry,cold_request(poisoned))["ok"],false);
    assert_eq!(rpc(&mut registry,cold_request(archive))["revision"],2);
    assert!(read(&mut registry,"fresh-file",2).as_array().unwrap().is_empty());
    assert_eq!(execute(&mut registry,"fresh-file",2,json!({"type":"redo"}))["revision"],3);
    let views=read(&mut registry,"fresh-file",3);
    assert_eq!(views.as_array().unwrap().len(),3);
    assert_eq!(views.as_array().unwrap().iter().filter(
        |v|v["display"]["representation"]=="nurbs_polyline"&&v["display"]["status"]=="ready"
    ).count(),1);
}

#[test]
fn analytic_conic_display_anchors_finite_local_geometry_and_roundtrips_history() {
    use tomo_nurbs::brep::v2::{ParameterRange,RigidPlacement};
    let mut registry=KernelDocumentRegistryV2::default();
    open(&mut registry,"conic-author");
    let mut frame=Plane::xy();
    frame.origin=Vec3::new(40_000_000.,-5_000_000.,3.);
    let placement=RigidPlacement::try_from(frame).unwrap();
    let circle=KernelCommandV2::Circle{id:EntityIdV2("circle".into()),placement,radius:0.125};
    let arc=KernelCommandV2::Arc{id:EntityIdV2("arc".into()),placement,radius:0.25,
        angles:ParameterRange{min:0.,max:std::f64::consts::FRAC_PI_2}};
    for (index,cmd) in [circle,arc].iter().enumerate() {
        let reply=execute(&mut registry,"conic-author",index as u64,serde_json::to_value(cmd).unwrap());
        assert_eq!(reply["ok"],true,"{reply}");
    }
    let initial=read(&mut registry,"conic-author",2);
    for row in initial.as_array().unwrap() {
        let d=&row["display"];
        assert_eq!(d["representation"],"conic_polyline","{row}");
        let coords=d["positions"].as_array().unwrap();
        assert!(coords.len()>3);
        assert_eq!(coords[0],json!([0.,0.,0.]));
        assert!(coords.iter().all(|p| p.as_array().unwrap().iter()
            .all(|x| x.as_f64().is_some_and(|x| x.abs()<=0.51))));
        let expected_x=if row["entityId"]=="circle" {40_000_000.125}else{40_000_000.25};
        assert_eq!(d["placement"]["origin"]["x"],expected_x);
    }
    assert_eq!(execute(&mut registry,"conic-author",2,json!({"type":"undo"}))["revision"],3);
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"conic-author",
        "op":"checkpoint","expectedRevision":3}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    assert!(archive.contains("tomo.session-history/3"));
    let bad=archive.replace("tomo.session-history/3","tomo.session-history/99");
    let stage=|archive:&str| json!({"protocolVersion":2,"documentId":"conic-cold","op":"stage_open","archive":archive});
    assert_eq!(rpc(&mut registry,stage(&bad))["error"]["code"],"unsupportedCheckpoint");
    assert_eq!(rpc(&mut registry,stage(archive))["revision"],3);
    assert_eq!(read(&mut registry,"conic-cold",3).as_array().unwrap().len(),1);
    assert_eq!(execute(&mut registry,"conic-cold",3,json!({"type":"redo"}))["revision"],4);
    assert_eq!(read(&mut registry,"conic-cold",4),initial);
}

#[test]
fn native_graph_history_four_restores_the_atomic_redo() {
    let mut registry=KernelDocumentRegistryV2::default();
    open(&mut registry,"graph-author");
    let bytes=include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm").as_slice();
    let imported=execute(&mut registry,"graph-author",0,json!({"type":"import_3dm_document","bytes":bytes}));
    assert_eq!(imported["revision"],1,"{imported}");
    let expected=read(&mut registry,"graph-author",1);
    assert_eq!(execute(&mut registry,"graph-author",1,json!({"type":"undo"}))["revision"],2);
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"graph-author",
        "op":"checkpoint","expectedRevision":2}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    assert!(archive.contains("tomo.session-history/4"));
    let opened=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"graph-cold","op":"stage_open","archive":archive}));
    assert_eq!(opened["revision"],2,"{opened}");
    assert_eq!(read(&mut registry,"graph-cold",2),json!([]));
    assert_eq!(execute(&mut registry,"graph-cold",2,json!({"type":"redo"}))["revision"],3);
    assert_eq!(read(&mut registry,"graph-cold",3),expected);
}

#[test]
fn native_point_batch_wire_returns_world_points_and_reopens_exact_undo() {
    let mut reg=KernelDocumentRegistryV2::default();
    open(&mut reg,"points");
    let p=json!({"x":40_000_000.125,"y":-1.25,"z":3.5});
    let q=json!({"x":2.,"y":3.5,"z":-4.});
    assert_eq!(execute(&mut reg,"points",0,json!({"type":"point_batch","points":[{"id":"p","point":p},{"id":"q","point":q}]}))["revision"],1);
    let expected=json!([{"entityId":"p","display":{"kind":"point","status":"ready","point":p}},
        {"entityId":"q","display":{"kind":"point","status":"ready","point":q}}]);
    assert_eq!(read(&mut reg,"points",1),expected);
    let file=rpc(&mut reg,json!({"protocolVersion":2,"documentId":"points","op":"export_exact","expectedRevision":1,"export":{"format":"dxf","geometry":"model","ids":["q"]}}));
    use base64::Engine;
    let bytes=base64::engine::general_purpose::STANDARD.decode(file["result"]["bytesBase64"].as_str().unwrap()).unwrap();
    let drawing=tomo_cad::parse_dxf_str(std::str::from_utf8(&bytes).unwrap()).unwrap();
    assert!(matches!(drawing.entities.as_slice(),[tomo_cad::CadEntity::Point{position,..}] if *position==[2.,3.5,-4.]));
    for version in [7,8] {
        let rhino=rpc(&mut reg,json!({"protocolVersion":2,"documentId":"points","op":"export_exact","expectedRevision":1,"export":{"format":"3dm","version":version}}));
        assert_eq!(rhino["ok"],true,"{rhino}");
        let bytes=base64::engine::general_purpose::STANDARD.decode(rhino["result"]["bytesBase64"].as_str().unwrap()).unwrap();
        let f=tomo_nurbs::io_3dm_v2::read_native_3dm(&bytes).unwrap();
        assert_eq!(f.objects.len(),2);
        assert!(f.objects.iter().any(|o|o.attributes.name=="q" && matches!(o.geometry,tomo_nurbs::io_3dm_v2::Native3dmGeometry::Point(v) if [v.x,v.y,v.z]==[2.,3.5,-4.])));
    }
    for ids in [json!([]),json!(["q","q"]),json!(["missing"])] {
        let reject=rpc(&mut reg,json!({"protocolVersion":2,"documentId":"points","op":"export_exact","expectedRevision":1,"export":{"format":"dxf","geometry":"model","ids":ids}}));
        assert_eq!(reject["ok"],false);
    }
    let saved=rpc(&mut reg,json!({"protocolVersion":2,"documentId":"points","op":"checkpoint","expectedRevision":1}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    let cold=rpc(&mut reg,json!({"protocolVersion":2,"documentId":"cold","op":"stage_open","archive":archive}));
    assert_eq!(cold["ok"],true,"{cold}");
    assert_eq!(read(&mut reg,"cold",1),expected);
    assert_eq!(execute(&mut reg,"cold",1,json!({"type":"undo"}))["ok"],true);
    assert_eq!(read(&mut reg,"cold",2),json!([]));
}

#[test]
fn super_line_closure_partition_and_checkpoint_replay() {
    let mut registry = KernelDocumentRegistryV2::default();
    let doc = "pencil-rpc";
    open(&mut registry, doc);
    let point = |x: i32, y: i32| json!({"x":x,"y":y,"z":0});
    let corners = [point(0,0),point(4,0),point(4,3),point(0,3)];
    for i in 0..4 {
        let cmd = json!({"type":"super_line","id":format!("p{i}"),
            "start":corners[i],"end":corners[(i+1)%4]});
        let result=execute(&mut registry,doc,i as u64,cmd);
        assert_eq!(result["ok"],true,"{result}");
    }
    let single=read(&mut registry,doc,4);
    assert_eq!(single.as_array().unwrap().len(),1);
    assert_eq!(single[0]["display"]["status"],"ready","{single}");
    let split=json!({"type":"super_line","id":"divider","start":point(2,0),"end":point(2,3)});
    let peek=rpc(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"read",
        "expectedRevision":4,"chordTolerance":0.001,"pencil":split}));
    assert_eq!(peek["result"]["undoDepth"],4,"{peek}");
    assert_eq!(read(&mut registry,doc,4),single);
    let mut request=json!({"protocolVersion":2,"documentId":doc,"op":"execute",
        "expectedRevision":4,"command":split,"deltaChordTolerance":0.});
    let invalid=rpc(&mut registry,request.clone());
    assert_eq!(invalid["error"]["code"],"invalidTolerance");
    assert_eq!(invalid["revision"],4);
    request["deltaChordTolerance"]=json!(0.001);
    let result=rpc(&mut registry,request);
    let explicit=rpc(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"read",
        "expectedRevision":5,"chordTolerance":0.001,"baseRevision":4,"baseChordTolerance":0.001}));
    assert_eq!(result["result"]["delta"]["baseRevision"],4);
    assert_eq!(result["result"]["delta"],explicit["result"]);
    assert_eq!(result["ok"],true,"{result}");
    let divided=read(&mut registry,doc,5);
    assert_eq!(divided.as_array().unwrap().len(),1);
    assert_ne!(divided,single);
    assert_eq!(peek["result"]["views"],divided);
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"checkpoint","expectedRevision":5}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    let mut cold=KernelDocumentRegistryV2::default();
    let opened=rpc(&mut cold,json!({"protocolVersion":2,"documentId":"cold","op":"stage_open","archive":archive}));
    assert_eq!(opened["revision"],5,"{opened}");
    assert_eq!(read(&mut cold,"cold",5),divided);
    execute(&mut cold,"cold",5,json!({"type":"undo"}));
    assert_eq!(read(&mut cold,"cold",6),single);
}

#[test]
fn pencil_sees_all_linear_spans_even_when_subdivision_samples_align() {
    let mut registry = KernelDocumentRegistryV2::default();
    let doc = "pencil-linear-spans";
    open(&mut registry, doc);
    let points: Vec<_> = (0..=1000).map(|i| json!({
        "x":i as f64 / 20., "y":(i % 2) as f64 * 0.005, "z":0.
    })).collect();
    let stroke = json!({"type":"polyline","id":"zigzag","points":points,"closed":false});
    assert_eq!(execute(&mut registry,doc,0,stroke)["ok"], true);
    let view = read(&mut registry,doc,1);
    let positions = view[0]["display"]["positions"].as_array().unwrap();
    assert_eq!(positions.len(), 1001);
    for (p, source) in positions.iter().zip(points) {
        assert_eq!(p, &json!([source["x"],source["y"],source["z"]]));
    }
}

#[test]
fn rim_quadrants_survive_a_cylinder_partition_and_checkpoint() {
    use tomo_nurbs::brep::v2::{BodyId, RigidPlacement};
    let mut registry = KernelDocumentRegistryV2::default();
    let doc = "cylinder-rpc";
    open(&mut registry,doc);
    let cylinder=KernelCommandV2::Cylinder {
        id:BodyId("drum".into()), placement:RigidPlacement::try_from(Plane::xy()).unwrap(),radius:10.,height:20.,
    };
    let created=execute(&mut registry,doc,0,serde_json::to_value(cylinder).unwrap());
    assert_eq!(created["revision"],1,"{created}");
    let before=read(&mut registry,doc,1);
    let marks=&before[0]["display"]["rimQuadrants"];
    assert_eq!(marks[3],json!([0.,-10.,0.]));
    assert_eq!(marks[7],json!([0.,-10.,20.]));
    let point=|i:usize|json!({"x":marks[i][0],"y":marks[i][1],"z":marks[i][2]});
    let split=execute(&mut registry,doc,1,json!({"type":"super_line","id":"rail","start":point(3),"end":point(7)}));
    assert_eq!(split["revision"],2,"{split}");
    let after=read(&mut registry,doc,2);
    assert_eq!(after.as_array().unwrap().len(),1);
    assert_eq!(after[0]["display"]["rimQuadrants"],*marks);
    let checkpoint=rpc(&mut registry,json!({"protocolVersion":2,"documentId":doc,"op":"checkpoint","expectedRevision":2}));
    let mut cold=KernelDocumentRegistryV2::default();
    let reopened=rpc(&mut cold,json!({"protocolVersion":2,"documentId":"drum-cold","op":"stage_open","archive":checkpoint["result"]["archive"]}));
    assert_eq!(reopened["revision"],2,"{reopened}");
    assert_eq!(read(&mut cold,"drum-cold",2),after);
}
