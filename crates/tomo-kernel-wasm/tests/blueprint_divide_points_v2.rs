use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};
use tomo_nurbs::{brep::v2::Curve3D, NurbsCurve};

const START: Vec3 = Vec3 { x: 14.3, y: 2.1, z: 0. };
const END: Vec3 = Vec3 { x: 78.2, y: 2.09999999999999, z: 0. };

fn node(id: &str, kind: &str, params: Value) -> Value {
    json!({"id":id,"kind":kind,"position":[0,0],"params":params})
}
fn edge(from: &str, out: &str, to: &str, pin: &str) -> Value {
    json!({"id":format!("{from}-{out}-{to}-{pin}"),"from_node":from,"from_pin":out,"to_node":to,"to_pin":pin})
}
fn float(value: f64) -> Value {
    json!({"kind":"Float","value":value})
}
fn vec(value: Vec3) -> Value {
    json!({"kind":"Vec3","value":value})
}
fn integer(value: i64) -> Value {
    json!({"kind":"Int","value":value})
}

fn truss(runs: f64, stock: bool) -> Value {
    // Numeric/curve dependency slice of real McNeel Simple Truss.
    // Native Box/Move are separate witnesses, not substitutions upstream.
    let mut divide = json!({"count":integer(10)});
    if stock {
        divide["count_is_segments"] = json!({"kind":"Bool","value":true});
    }
    json!({"version":"1","name":"Stock Divide ordered points","description":"","nodes":[
        node("line","curve.line",json!({"start":vec(START),"end":vec(END)})),
        node("runs","input.float_literal",json!({"value":float(runs)})),
        node("two","input.float_literal",json!({"value":float(2.)})),
        node("multiply","math.mul",json!({})),
        node("divide","list.curve_divide",divide),
        node("box","solid.box",json!({"width":float(0.5),"depth":float(0.5),"height":float(0.5)})),
        node("move","transform.move",json!({}))
    ],"wires":[
        edge("line","curve","divide","curve"), edge("runs","value","multiply","a"),
        edge("two","value","multiply","b"), edge("multiply","result","divide","count"),
        edge("divide","points","move","offset"), edge("box","geometry","move","geometry")
    ]})
}

fn evaluate(graph: &Value) -> Value {
    let req=json!({"graph":graph,"outputs":[{"node":"move","port":"geometry","body":"preview"}],
        "chordTolerance":0.001});
    serde_json::from_str(&evaluate_exact_blueprint_v2(&req.to_string())).unwrap()
}

fn positions(reply: &Value, count: usize) -> Vec<Vec3> {
    assert_eq!(reply["ok"],true,"{reply}");
    assert!(reply.get("diagnostics").is_none(),"{reply}");
    let ids:Vec<_>=(0..count).map(|i|format!("preview:item:{i}")).collect();
    assert_eq!(reply["groups"],json!([{"body":"preview","members":ids}]));
    let rows=reply["views"].as_array().unwrap();
    assert_eq!(rows.len(),count);
    rows.iter().zip(ids).map(|(row,id)| {
        assert_eq!(row["entityId"],id);
        assert_eq!(row["display"]["status"],"ready");
        let anchor: Vec3 = serde_json::from_value(row["display"]["placement"]["origin"].clone()).unwrap();
        // The authored half-unit exact Box stores its lower corner; its
        // centered geometry independently exposes the native station.
        anchor + Vec3::new(0.25,0.25,0.25)
    }).collect()
}

fn call(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut req=json!({"protocolVersion":2,"documentId":doc,"op":op});
    req.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&req.to_string())).unwrap()
}

#[test]
fn truss_live_multiply_produces_native_stations_and_one_replayable_bake() {
    let support=Curve3D::Line {start:START,end:END};
    for (runs,segments) in [(10.,20),(5.,10),(0.5,1)] {
        let native=positions(&evaluate(&truss(runs,true)),segments as usize+1);
        assert_eq!(native,support.divide_points_by_count(segments,true,100).unwrap());
        assert_eq!(native[0],START);
        assert_eq!(*native.last().unwrap(),END);
    }

    let mut native=KernelDocumentRegistryV2::default();
    let doc="real-truss-divide";
    assert_eq!(call(&mut native,doc,"open",json!({}))["ok"],true);
    let checkpoint=|host:&mut KernelDocumentRegistryV2,revision| {
        call(host,doc,"checkpoint",json!({"expectedRevision":revision}))["result"]["archive"].clone()
    };
    let before=checkpoint(&mut native,0);
    let output:Vec<_>=(0..21).map(|i|json!({"node":"move","port":"geometry","item":i,"body":format!("station-{i}")})).collect();
    let bake=|host:&mut KernelDocumentRegistryV2,g| {
        call(host,doc,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":output}}))
    };
    assert_eq!(bake(&mut native,truss(0.,true))["error"]["code"],"blueprintRejected");
    assert_eq!(checkpoint(&mut native,0),before);
    let reply=bake(&mut native,truss(10.,true));
    assert_eq!(reply["revision"],1,"{reply}");
    let read=|host:&mut KernelDocumentRegistryV2,doc,rev| {
        call(host,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
    };
    let committed=read(&mut native,doc,1);
    assert_eq!(committed["undoDepth"],1);
    assert_eq!(committed["views"].as_array().unwrap().len(),21);
    assert_eq!(call(&mut native,doc,"execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    assert_eq!(read(&mut native,doc,2)["views"],json!([]));
    let archive=checkpoint(&mut native,2);
    let mut cold=KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut cold,"cold","stage_open",json!({"archive":archive}))["revision"],2);
    assert_eq!(call(&mut cold,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    assert_eq!(read(&mut cold,"cold",3)["views"],committed["views"]);
}

#[test]
fn authored_tomo_keeps_count_as_points_and_existing_normalized_output() {
    let tomo=truss(5.,false);
    let support=Curve3D::Line {start:START,end:END};
    assert_eq!(positions(&evaluate(&tomo),10),support.divide_points_by_count(9,true,10).unwrap());

    let mut g=tomo;
    let wires=g["wires"].as_array_mut().unwrap();
    let i=wires.iter().position(|w| w["from_node"]=="divide").unwrap();
    wires.remove(i);
    wires.push(edge("divide","params","make","z"));
    wires.push(edge("make","vec","move","offset"));
    g["nodes"].as_array_mut().unwrap().push(node("make","math.make_vec3",json!({})));
    for (i, p) in positions(&evaluate(&g),10).into_iter().enumerate() {
        assert!(p.distance(Vec3::new(0.,0.,i as f64/9.)) < 1e-15);
    }

    g["nodes"].as_array_mut().unwrap().iter_mut().find(|n|n["id"]=="divide").unwrap()["params"]["count_is_segments"]=json!({"kind":"Bool","value":true});
    let unavailable=evaluate(&g);
    assert_eq!(unavailable["views"],json!([]));
    assert_eq!(unavailable["partial"],true);
    assert!(unavailable["diagnostics"][0]["message"].as_str().unwrap().contains("no output params"));
}

#[test]
fn exact_curve_data_does_not_inherit_authoring_caps_or_closed_seam_duplicates() {
    let line=Curve3D::Line {start:START,end:END};
    assert_eq!(line.divide_points_by_count(300,true,301).unwrap().len(),301);
    let periodic=NurbsCurve::from_control_points(&[
        Vec3::new(0.,0.,0.),Vec3::new(4.,0.,0.),Vec3::new(4.,2.,0.),Vec3::new(0.,2.,0.),
    ],2,true).unwrap();
    let exact=Curve3D::NurbsCurve {curve:periodic};
    let stations=exact.divide_points_by_count(4,true,4).unwrap();
    assert_eq!(stations.len(),4);
    assert_eq!(stations[0],Vec3::new(0.,1.,0.));
    assert_ne!(stations[0],stations[3]);
}
