use serde_json::{json, Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2, session_v2::{run_session_command_v2, KernelDocumentRegistryV2}};

fn pin(kind: &str, value: Value) -> Value { json!({"kind":kind,"value":value}) }
fn node(id: &str, kind: &str, params: Value) -> Value {
    json!({"id":id,"kind":kind,"position":[0,0],"params":params})
}
fn wire(from: (&str, &str), to: (&str, &str)) -> Value {
    json!({"id":format!("{}:{}>{}:{}",from.0,from.1,to.0,to.1),
        "from_node":from.0,"from_pin":from.1,"to_node":to.0,"to_pin":to.1})
}
fn graph(source: &str, factors: Option<&[f64]>, radii: Option<&[f64]>) -> Value {
    let mut nodes = vec![
        node("solid", source, json!({"center":pin("Vec3",json!({"x":0.,"y":0.,"z":0.2})),"radius":pin("Float",json!(0.25))})),
        // This is the live native route of stock Grasshopper Unit Z.
        node("axis", "math.make_vec3", json!({"z":pin("Float",json!(7.0))})),
        node("move", "transform.move", json!({})),
    ];
    let mut wires = vec![wire(("solid","geometry"),("move","geometry")),wire(("axis","vec"),("move","offset"))];
    if let Some(values) = factors {
        nodes.push(node("factors", "input.float_list", json!({"values":pin("FloatList",json!(values))})));
        wires.push(wire(("factors","values"),("axis","z")));
    }
    if let Some(values) = radii {
        nodes.push(node("radii", "input.float_list", json!({"values":pin("FloatList",json!(values))})));
        wires.push(wire(("radii","values"),("solid","radius")));
    }
    json!({"version":"1","name":"Native Move matching","description":"","nodes":nodes,"wires":wires})
}
fn preview(graph: &Value) -> Value {
    let q = json!({"graph":graph,"outputs":[{"node":"move","port":"geometry","body":"move-preview"}],"chordTolerance":0.001});
    serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap()
}
fn check_result(r: &Value, expected: &[f64], grouped: bool) {
    check_placed_result(r,(0.0,0.0),expected,grouped);
}

fn check_placed_result(r: &Value, xy: (f64,f64), expected: &[f64], grouped: bool) {
    assert_eq!(r["ok"], true, "{r}");
    assert!(r.get("diagnostics").is_none(), "{}", r["diagnostics"]);
    let members: Vec<_> = (0..expected.len()).map(|i| format!("move-preview:item:{i}")).collect();
    if grouped {
        assert_eq!(r["groups"], json!([{"body":"move-preview","members":members}]));
    } else {
        assert!(r.get("groups").is_none(), "{r}");
    }
    let rows = r["views"].as_array().unwrap();
    assert_eq!(rows.len(), expected.len());
    for (i, (v, &z)) in rows.iter().zip(expected).enumerate() {
        assert_eq!(v["display"]["status"], "ready");
        assert_eq!(v["display"]["kind"], "body");
        assert_eq!(v["entityId"], if grouped { &members[i] } else { "move-preview" });
        let p = &v["display"]["placement"]["origin"];
        assert_eq!(p["x"], xy.0);
        assert_eq!(p["y"], xy.1);
        assert_eq!(p["z"], z);
    }
}

#[test]
fn move_repeats_shorter_geometry_or_vector_branch_and_keeps_ordinary_decimal_world_positions() {
    check_result(&preview(&graph("solid.sphere",None,None)), &[0.2+7.0], false);
    let offsets = [2.1, 7.0, 13.25];
    let displaced: Vec<_> = offsets.iter().map(|d| 0.2+d).collect();
    let box_displaced: Vec<_> = offsets.iter().map(|d| (0.2-1.0)+d).collect();
    check_placed_result(&preview(&graph("solid.box",Some(&offsets),None)),(-1.0,-1.0),&box_displaced,true);
    check_result(&preview(&graph("solid.sphere",None,Some(&[0.25,0.5]))), &[0.2+7.0;2], true);
    check_result(&preview(&graph("solid.sphere",Some(&offsets),Some(&[0.25,0.5]))), &displaced, true);
    check_result(&preview(&graph("solid.sphere",Some(&offsets[..2]),Some(&[0.25,0.5,0.75]))), &[0.2+2.1,0.2+7.0,0.2+7.0], true);
}

#[test]
fn move_accepts_a_declared_native_vec3list_and_keeps_a_scalar_box_local_shape() {
    let mut q = graph("solid.box", None, None);
    q["nodes"].as_array_mut().unwrap().push(node("vectors", "list.make_vec3", json!({
        "zs":pin("FloatList",json!([2.1,-3.0,13.25]))
    })));
    q["wires"].as_array_mut().unwrap().retain(|w| w["to_pin"]!="offset");
    q["wires"].as_array_mut().unwrap().push(wire(("vectors","points"),("move","offset")));
    let moved = preview(&q);
    check_placed_result(&moved,(-1.0,-1.0),&[(0.2-1.0)+2.1,(0.2-1.0)-3.0,(0.2-1.0)+13.25],true);
    let base_query = json!({"graph":q,"outputs":[{"node":"solid","port":"geometry","body":"base"}],"chordTolerance":0.001});
    let base: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&base_query.to_string())).unwrap();
    let local = &base["views"][0]["display"]["positions"];
    assert!(!local.as_array().unwrap().is_empty());
    for body in moved["views"].as_array().unwrap() {
        assert_eq!(&body["display"]["positions"],local);
    }
}

#[test]
fn each_empty_required_move_branch_is_a_ready_empty_group() {
    for graph in [graph("solid.box",Some(&[]),None),graph("solid.sphere",Some(&[2.,7.]),Some(&[]))] {
        check_result(&preview(&graph), &[], true);
    }
}

fn call(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap()
}

#[test]
fn moved_sphere_branch_bakes_one_unclipped_exact_edit_and_cold_redoes_same_entities() {
    let doc = "native-move";
    let mut host = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut host,doc,"open",json!({}))["ok"],true);
    let checkpoint = |host: &mut KernelDocumentRegistryV2, revision| {
        call(host,doc,"checkpoint",json!({"expectedRevision":revision}))["result"]["archive"].clone()
    };
    let before = checkpoint(&mut host,0);
    let g = graph("solid.sphere",Some(&[2.1,7.0,13.25]),Some(&[0.25,0.5]));
    let outputs: Vec<_> = [2,0,1].into_iter().map(|i| json!({
        "node":"move","port":"geometry","item":i,"body":format!("placed-{i}")
    })).collect();
    let bake = |host: &mut KernelDocumentRegistryV2, outputs: &[Value]| {
        call(host,doc,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":outputs}}))
    };
    assert_eq!(bake(&mut host,&outputs[..2])["error"]["code"],"blueprintRejected");
    assert_eq!(checkpoint(&mut host,0),before);
    let r = bake(&mut host,&outputs);
    assert_eq!(r["ok"],true,"{r}");
    assert_eq!(r["revision"],1);
    let read = |host: &mut KernelDocumentRegistryV2, doc, revision| {
        call(host,doc,"read",json!({"expectedRevision":revision,"chordTolerance":0.001}))["result"].clone()
    };
    let baked = read(&mut host,doc,1);
    assert_eq!(baked["undoDepth"],1);
    assert_eq!(baked["views"].as_array().unwrap().len(),3);
    for (i, (z,radius)) in [(2.1,0.25_f64),(7.0,0.5),(13.25,0.5)].into_iter().enumerate() {
        let id = format!("placed-{i}");
        let view = baked["views"].as_array().unwrap().iter().find(|v| v["entityId"]==id).unwrap();
        assert_eq!(view["display"]["placement"]["origin"]["z"],0.2+z);
        let measured = call(&mut host,doc,"execute",json!({"expectedRevision":1,"command":{"type":"mass_properties","entity":id}}));
        let v = measured["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap();
        assert!((v - 4./3.*std::f64::consts::PI*radius.powi(3)).abs() < 1e-9);
    }
    assert_eq!(call(&mut host,doc,"execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    assert_eq!(read(&mut host,doc,2)["views"],json!([]));
    let undone = checkpoint(&mut host,2);
    let mut cold = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut cold,"cold","stage_open",json!({"archive":undone}))["revision"],2);
    assert_eq!(call(&mut cold,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    assert_eq!(read(&mut cold,"cold",3)["views"],baked["views"]);
}

#[test]
fn compact_large_blueprint_previews_and_bakes_without_artificial_byte_limit() {
    let graph = {
        let mut nodes = (0..30_000).map(|i| {
            let id=format!("authored-parameter-{i:05}");
            let mut n=node(&id,"input.float_slider",json!({"value":pin("Float",json!(i as f64))}));
            n["label"]=json!(format!("Authored architectural parameter {i} with editable value"));
            n
        }).collect::<Vec<_>>();
        nodes.push(node("box","solid.box",json!({})));
        let wires=vec![wire(("authored-parameter-00003","value"),("box","width"))];
        json!({"version":"1","name":"Large editable native parameter graph","description":"","nodes":nodes,"wires":wires})
    };
    let outputs=json!([{"node":"box","port":"geometry","body":"large-graph-body"}]);
    let request=json!({"graph":graph,"outputs":outputs,"chordTolerance":0.001}).to_string();
    assert!(request.len()>4*1024*1024);
    let result:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&request)).unwrap();
    assert_eq!(result["ok"],true,"{result}");
    assert_eq!(result["views"].as_array().unwrap().len(),1);
    assert_eq!(result["views"][0]["display"]["status"],"ready");
    let mut host=KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut host,"large-graph","open",json!({}))["ok"],true);
    let baked=call(&mut host,"large-graph","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":outputs}}));
    assert_eq!(baked["ok"],true,"{baked}"); assert_eq!(baked["revision"],1);
    let read=call(&mut host,"large-graph","read",json!({"expectedRevision":1,"chordTolerance":0.001}));
    assert_eq!(read["result"]["views"].as_array().unwrap().len(),1);
    assert_eq!(read["result"]["undoDepth"],1);
}

#[test]
fn native_array_above_256_host_bake_is_one_edit_and_invalid_schedule_is_atomic() {
    let graph = |step: f64| json!({
        "version":"1","name":"Native array stations","description":"",
        "nodes":[node("box","solid.box",json!({})),node("array","transform.linear_array",json!({
            "count":pin("Int",json!(257)),
            "step":pin("Vec3",json!({"x":step,"y":0.,"z":0.}))
        }))],
        "wires":[wire(("box","geometry"),("array","geometry"))]
    });
    let outputs: Vec<_> = (0..257).map(|i| json!({
        "node":"array","port":"geometry","item":i,"body":format!("array-member-{i}")
    })).collect();
    let doc = "native-array";
    let mut host = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut host,doc,"open",json!({}))["ok"],true);
    let checkpoint = |host: &mut KernelDocumentRegistryV2, revision| {
        call(host,doc,"checkpoint",json!({"expectedRevision":revision}))["result"]["archive"].clone()
    };
    let before = checkpoint(&mut host,0);
    let bake = |host: &mut KernelDocumentRegistryV2, step| {
        call(host,doc,"bake_blueprint_exact",json!({
            "expectedRevision":0,"blueprint":{"graph":graph(step),"outputs":outputs}
        }))
    };
    assert_eq!(bake(&mut host,0.)["error"]["code"],"blueprintRejected");
    assert_eq!(checkpoint(&mut host,0),before);
    let r = bake(&mut host,4.2);
    assert_eq!(r["ok"],true,"{r}");
    assert_eq!(r["revision"],1);
    let read = |host: &mut KernelDocumentRegistryV2, revision| {
        call(host,doc,"read",json!({"expectedRevision":revision,"chordTolerance":0.01}))["result"].clone()
    };
    let after = read(&mut host,1);
    assert_eq!(after["undoDepth"],1);
    assert_eq!(after["views"].as_array().unwrap().len(),257);
    assert_eq!(call(&mut host,doc,"execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    assert_eq!(read(&mut host,2)["views"],json!([]));
    assert_eq!(call(&mut host,doc,"execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    assert_eq!(read(&mut host,3)["views"],after["views"]);
}
