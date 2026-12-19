use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

#[test]
fn stage0_curved_wall_cylinder_and_loft_checkpoint_step() {
    let mut registry = KernelDocumentRegistryV2::default();
    let mut call = |doc: &str, op: &str, extra: Value| {
        let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
        request.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let input = request.to_string();
        let output = run_session_command_v2(&mut registry, &input);
        println!("STAGE0_WIRE {}",json!([input,output]));
        serde_json::from_str::<Value>(&output).unwrap()
    };
    let args = |rev| json!({"expectedRevision":rev});
    let edit = |rev, cmd| json!({"expectedRevision":rev,"command":cmd});
    let read = |rev| json!({"expectedRevision":rev,"chordTolerance":0.01});
    let ok = |r: Value, rev| { assert_eq!(r["ok"],true,"{r}"); assert_eq!(r["revision"],rev); r };
    let q = std::f64::consts::FRAC_PI_2;
    let p = json!({"bodyId":"arc-wall","frame":{"origin":[0,0,0],"xAxis":[1,0,0],"yAxis":[0,1,0],"normal":[0,0,1]},
        "outer":[{"type":"arc","center":[0,0],"radius":5,"startAngle":0,"sweepAngle":q},
                 {"type":"line","start":[0,5],"end":[0,4]},
                 {"type":"arc","center":[0,0],"radius":4,"startAngle":q,"sweepAngle":-q},
                 {"type":"line","start":[4,0],"end":[5,0]}],
        "holes":[],"displacement":[0,0,8]});
    let sec = |y| json!({"degree":2,"knots":[0,0,0,1,1,1],"controlPoints":[
      {"position":[0,y,10],"weight":1},{"position":[3,y,12],"weight":1},{"position":[6,y,10],"weight":1}]});
    ok(call("a","open",json!({})),0);
    ok(call("a","extrude_profile",json!({"expectedRevision":0,"profile":p})),1);
    let cut = json!({"type":"cut_opening","body":"arc-wall","outer_face":"side:0:0","inner_face":"side:0:2",
        "angle_range":{"min":0.3,"max":0.8},"sweep_range":{"min":0.25,"max":0.75}});
    ok(call("a","execute",edit(1,cut)),2);
    let mass = ok(call("a","execute",edit(2,json!({"type":"mass_properties","entity":"arc-wall"}))),2);
    assert!((mass["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap() - (18.*std::f64::consts::PI-9.)).abs() < 1e-8);
    ok(call("a","execute",edit(2,json!({"type":"cylinder","id":"pier","radius":1,"height":2,
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap()}))),3);
    ok(call("a","loft_sections",json!({"expectedRevision":3,"loft":{"bodyId":"roof","sections":[sec(0),sec(4)]}})),4);
    let full = ok(call("a","read",read(4)),4);
    assert_eq!(full["result"]["views"].as_array().unwrap().len(),3);
    ok(call("a","execute",edit(4,json!({"type":"undo"}))),5);
    let before = ok(call("a","read",read(5)),5);
    assert_eq!(before["result"]["undoDepth"],3);
    assert_eq!(before["result"]["redoDepth"],1);
    let checkpoint = ok(call("a","checkpoint",args(5)),5);
    ok(call("a","close",args(5)),5);
    ok(call("cold","stage_open",json!({"archive":checkpoint["result"]["archive"]})),5);
    assert_eq!(ok(call("cold","read",read(5)),5)["result"],before["result"]);
    ok(call("cold","execute",edit(5,json!({"type":"redo"}))),6);
    assert_eq!(ok(call("cold","read",read(6)),6)["result"]["views"],full["result"]["views"]);
    ok(call("cold","execute",edit(6,json!({"type":"move","body":"pier","world_displacement":{"x":1,"y":0,"z":0}}))),7);
    let moved = ok(call("cold","read",read(7)),7);
    assert_eq!(moved["result"]["views"].as_array().unwrap().iter().find(|v| v["entityId"] == "pier").unwrap()["display"]["placement"]["origin"]["x"],1.0);
    ok(call("cold","execute",edit(7,json!({"type":"undo"}))),8);
    assert_eq!(ok(call("cold","read",read(8)),8)["result"]["views"],full["result"]["views"]);
    for entity in ["arc-wall","pier","roof"] {
        for schema in ["ap214","ap242"] {
            let r = ok(call("cold","execute",edit(8,json!({"type":"export_step","entity":entity,"schema":schema}))),8);
            let out = &r["result"]["reply"]["output"];
            assert_eq!(out["kind"],"step");
            let step = out["text"].as_str().unwrap();
            assert!(step.starts_with("ISO-10303-21;"));
            if let Some(dir) = std::env::var_os("TOMO_STAGE0_STEP_ARTIFACTS") {
                std::fs::write(std::path::PathBuf::from(dir).join(format!("{entity}-{schema}.step")),step).unwrap();
            }
        }
    }
}
