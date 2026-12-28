use serde_json::{json, Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2, session_v2::{run_session_command_v2, KernelDocumentRegistryV2}};

fn input(width: f64) -> Value {
    json!({
        "graph":{"version":"1","name":"Exact slider","description":"wire test","nodes":[
          {"id":"slider","kind":"input.float_slider","position":[0,0],"params":{"value":{"kind":"Float","value":width}}},
          {"id":"box","kind":"solid.box","position":[300,0],"params":{"width":{"kind":"Float","value":99},"depth":{"kind":"Float","value":3},"height":{"kind":"Float","value":2},"center":{"kind":"Vec3","value":{"x":0,"y":5,"z":0}}}}
        ],"wires":[{"id":"slider/box","from_node":"slider","from_pin":"value","to_node":"box","to_pin":"width"}]},
        "outputs":[{"node":"box","port":"geometry","body":"body-A"},{"node":"box","port":"geometry","body":"body-B"}]
    })
}

fn dispatch(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let out: Value=serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap();
    out
}

#[test]
fn slider_preview_no_write_then_bake_is_one_undoable_brep_batch() {
    let mut host=KernelDocumentRegistryV2::default();
    assert_eq!(dispatch(&mut host,"one","open",json!({}))["ok"],true);
    let archive=|host:&mut KernelDocumentRegistryV2,doc,rev|{
        let r=dispatch(host,doc,"checkpoint",json!({"expectedRevision":rev}));
        assert_eq!(r["ok"],true,"{r}"); r["result"]["archive"].clone()
    };
    let blank=archive(&mut host,"one",0);
    for width in [2.,4.,7.] {
        let mut q=input(width);
        q["chordTolerance"]=json!(0.01);
        let r:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
        assert_eq!(r["ok"],true,"{r}");
        assert_eq!(r["views"].as_array().unwrap().len(),2);
        assert!(r["views"].as_array().unwrap().iter().all(|v| v["display"]["kind"]=="body"&&v["display"]["status"]=="ready"));
    }
    assert_eq!(archive(&mut host,"one",0),blank);
    let mut bad=input(4.);bad["outputs"][1]["port"]=json!("no-such-port");
    assert_eq!(dispatch(&mut host,"one","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":bad}))["error"]["code"],"blueprintRejected");
    assert_eq!(archive(&mut host,"one",0),blank);
    let baked=dispatch(&mut host,"one","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":input(4.)}));
    assert_eq!(baked["revision"],1,"{baked}");
    let after=archive(&mut host,"one",1);
    let r=dispatch(&mut host,"one","execute",json!({"expectedRevision":1,"command":{"type":"mass_properties","entity":"body-B"}}));
    assert_eq!(r["result"]["reply"]["output"]["value"]["volume"],24.);
    assert_eq!(dispatch(&mut host,"one","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":input(7.)}))["error"]["code"],"staleRevision");
    assert_eq!(archive(&mut host,"one",1),after);
    assert_eq!(dispatch(&mut host,"one","execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    let undone=archive(&mut host,"one",2);
    assert_eq!(dispatch(&mut host,"cold","stage_open",json!({"archive":undone}))["revision"],2);
    assert_eq!(dispatch(&mut host,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    let state=dispatch(&mut host,"cold","read",json!({"expectedRevision":3,"chordTolerance":0.01}));
    assert_eq!(state["result"]["undoDepth"],1);
    assert_eq!(state["result"]["views"].as_array().unwrap().len(),2);
    let step=dispatch(&mut host,"cold","execute",json!({"expectedRevision":3,"command":{"type":"export_step","entity":"body-A","schema":"ap242"}}));
    assert!(step["result"]["reply"]["output"]["text"].as_str().is_some_and(|s|s.contains("ADVANCED_FACE")&&!s.contains("FACETED_BREP")),"{step}");
}

#[test]
fn preview_isolates_one_cyclic_box_from_a_healthy_box() {
    let q = json!({
        "graph": {
            "version": "1", "name": "Isolated cycle", "description": "",
            "nodes": [
                {"id": "healthy", "kind": "solid.box", "position": [0,0], "params": {}},
                {"id": "add", "kind": "math.add", "position": [0,0], "params": {}},
                {"id": "cyclic", "kind": "solid.box", "position": [300,0], "params": {}}
            ],
            "wires": [
                {"id": "w1", "from_node": "add", "from_pin": "result", "to_node": "add", "to_pin": "a"},
                {"id": "w2", "from_node": "add", "from_pin": "result", "to_node": "cyclic", "to_pin": "width"}
            ]
        },
        "outputs": [
            {"node": "healthy", "port": "geometry", "body": "healthy-body"},
            {"node": "cyclic", "port": "geometry", "body": "cyclic-body"}
        ],
        "chordTolerance": 0.01
    });
    let r: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["partial"], true, "{r}");
    let views = r["views"].as_array().unwrap();
    assert_eq!(views.len(), 1, "{r}");
    assert_eq!(views[0]["entityId"], "healthy-body");
    assert_eq!(views[0]["display"]["status"], "ready");
    let diagnostics = r["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{r}");
    assert_eq!(diagnostics[0]["node"], "cyclic");
    assert_eq!(diagnostics[0]["port"], "geometry");
    assert_eq!(diagnostics[0]["body"], "cyclic-body");
    assert!(diagnostics[0]["message"].as_str().is_some_and(|m| m.contains("add")), "{r}");
}

const DEFAULT_LAYER: &str = "00000000-0000-0000-0000-000000000051";
const WALLS_LAYER: &str = "00000000-0000-0000-0000-000000000052";
const ROOF_LAYER: &str = "00000000-0000-0000-0000-000000000053";
const A: &str = "00000000-0000-0000-0000-000000000061";
const B: &str = "00000000-0000-0000-0000-000000000062";

fn layer(id: &str, name: &str, parent: Option<&str>) -> Value {
    json!({"id":id,"name":name,"parent":parent,"material":null,"color":[24,64,110,255],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}

fn write(host: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    let r = dispatch(host, doc, "execute", json!({"expectedRevision":revision,"command":command}));
    assert_eq!(r["ok"], true, "{r}");
    r
}

fn authored_layers(host: &mut KernelDocumentRegistryV2, doc: &str) {
    assert_eq!(dispatch(host,doc,"open",json!({}))["ok"], true);
    write(host,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":layer(DEFAULT_LAYER,"Default",None)}}));
    write(host,doc,1,json!({"type":"document_edit","edit":{"kind":"layer","edit":[
        {"kind":"create","layer":layer(WALLS_LAYER,"Walls",None)},
        {"kind":"create","layer":layer(ROOF_LAYER,"Roof",Some(WALLS_LAYER))}
    ]}}));
}

fn bake(host: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, layer: &str, objects: &[&str]) -> Value {
    let mut q = input(4.);
    q["outputs"].as_array_mut().unwrap().truncate(objects.len());
    q["layer"] = json!({"id":layer,"objects":objects});
    dispatch(host,doc,"bake_blueprint_exact",json!({"expectedRevision":revision,"blueprint":q}))
}

fn read(host: &mut KernelDocumentRegistryV2, doc: &str, revision: u64) -> Value {
    let r = dispatch(host,doc,"read",json!({"expectedRevision":revision,"chordTolerance":0.01}));
    assert_eq!(r["ok"], true, "{r}");
    r["result"].clone()
}

fn archive(host: &mut KernelDocumentRegistryV2, doc: &str, revision: u64) -> Value {
    let r = dispatch(host,doc,"checkpoint",json!({"expectedRevision":revision}));
    assert_eq!(r["ok"], true, "{r}");
    r["result"]["archive"].clone()
}

#[test]
fn blueprint_bakes_two_exact_bodies_to_walls_and_cold_redoes_as_one_edit() {
    let mut host = KernelDocumentRegistryV2::default();
    authored_layers(&mut host,"walls");
    let before = archive(&mut host,"walls",2);
    let mut q = input(4.);
    q["chordTolerance"] = json!(0.01);
    let preview: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
    assert_eq!(preview["ok"],true,"{preview}");
    assert_eq!(preview["views"].as_array().unwrap().len(),2);
    assert_eq!(archive(&mut host,"walls",2),before);
    let r = bake(&mut host,"walls",2,WALLS_LAYER,&[A,B]);
    assert_eq!(r["ok"],true,"{r}");
    assert_eq!(r["revision"],3);
    let change = &r["result"]["reply"]["output"]["change"];
    assert_eq!(change["document_upserted"],json!([A,B]));
    let baked = read(&mut host,"walls",3);
    let rows = baked["documentGraph"]["objects"].as_array().unwrap();
    for (row,id,entity) in [(&rows[0],A,"body-A"),(&rows[1],B,"body-B")] {
        assert_eq!(row["id"],id);
        assert_eq!(row["entityId"],entity);
        assert_eq!(row["layer"],WALLS_LAYER);
        assert_eq!(row["material_source"],"layer");
        let display = baked["views"].as_array().unwrap().iter()
            .find(|v|v["entityId"]==entity).unwrap()["display"].clone();
        assert_eq!(display,preview["views"].as_array().unwrap().iter()
            .find(|v|v["entityId"]==entity).unwrap()["display"]);
    }
    write(&mut host,"walls",3,json!({"type":"undo"}));
    let undone = read(&mut host,"walls",4);
    assert_eq!(undone["documentGraph"]["objects"],json!([]));
    assert_eq!(undone["views"],json!([]));
    let saved = archive(&mut host,"walls",4);
    let cold = dispatch(&mut host,"cold-walls","stage_open",json!({"archive":saved}));
    assert_eq!(cold["ok"],true,"{cold}");
    write(&mut host,"cold-walls",4,json!({"type":"redo"}));
    let restored = read(&mut host,"cold-walls",5);
    assert_eq!(restored["documentGraph"],baked["documentGraph"]);
    assert_eq!(restored["views"],baked["views"]);
}

#[test]
fn blueprint_bakes_to_a_writable_child_layer_without_rebinding_other_geometry() {
    let mut host = KernelDocumentRegistryV2::default();
    authored_layers(&mut host,"roof");
    write(&mut host,"roof",2,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":WALLS_LAYER,"object_id":B,"geometry":{"type":"box_mm","id":"existing","origin_mm":[0,0,0],"size_mm":[1000,2000,3000]}
    }}}));
    let before = read(&mut host,"roof",3);
    let r = bake(&mut host,"roof",3,ROOF_LAYER,&[A]);
    assert_eq!(r["ok"],true,"{r}");
    let after = read(&mut host,"roof",4);
    let rows = after["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(),2);
    assert!(rows.contains(&before["documentGraph"]["objects"][0]));
    assert_eq!(rows.iter().find(|row| row["id"]==A).unwrap()["layer"],ROOF_LAYER);
    assert!(after["views"].as_array().unwrap().contains(&before["views"][0]));
}

#[test]
fn blueprint_can_bake_to_the_authored_default_layer() {
    let mut host = KernelDocumentRegistryV2::default();
    authored_layers(&mut host,"default");
    let r = bake(&mut host,"default",2,DEFAULT_LAYER,&[A]);
    assert_eq!(r["ok"],true,"{r}");
    let state = read(&mut host,"default",3);
    assert_eq!(state["documentGraph"]["objects"][0]["layer"],DEFAULT_LAYER);
    assert_eq!(state["documentGraph"]["objects"][0]["entityId"],"body-A");
}

#[test]
fn blueprint_bake_on_a_locked_ancestor_neither_writes_nor_reserves_output_ids() {
    let mut host = KernelDocumentRegistryV2::default();
    authored_layers(&mut host,"locked");
    write(&mut host,"locked",2,json!({"type":"document_edit","edit":{"kind":"layer","edit":[
        {"kind":"set_locked","id":WALLS_LAYER,"locked":true}
    ]}}));
    let before = archive(&mut host,"locked",3);
    let r = bake(&mut host,"locked",3,ROOF_LAYER,&[A]);
    assert_eq!(r["error"]["code"],"blueprintRejected","{r}");
    assert_eq!(archive(&mut host,"locked",3),before);
    write(&mut host,"locked",3,json!({"type":"document_edit","edit":{"kind":"layer","edit":[
        {"kind":"set_locked","id":WALLS_LAYER,"locked":false}
    ]}}));
    let r = bake(&mut host,"locked",4,ROOF_LAYER,&[A]);
    assert_eq!(r["ok"],true,"{r}");
    assert_eq!(read(&mut host,"locked",5)["documentGraph"]["objects"][0]["layer"],ROOF_LAYER);
}

#[test]
fn preview_accounts_for_an_all_failed_batch_without_hiding_a_healthy_sibling() {
    let mut nodes = vec![json!({"id":"series","kind":"list.series","position":[0,0],"params":{}})];
    let mut wires = Vec::new();
    let mut failed = Vec::new();
    for i in 0..32 {
        let id = format!("invalid-{i}");
        nodes.push(json!({"id":id,"kind":"solid.box","position":[100,i],"params":{}}));
        wires.push(json!({"id":format!("width-{i}"),"from_node":"series","from_pin":"values",
            "to_node":id,"to_pin":"width"}));
        failed.push(json!({"node":id,"port":"geometry","body":format!("failed-body-{i}")}));
    }
    nodes.push(json!({"id":"healthy","kind":"solid.box","position":[300,0],"params":{
        "width":{"kind":"Float","value":4},"depth":{"kind":"Float","value":2},
        "height":{"kind":"Float","value":3}
    }}));
    let graph = json!({"version":"1","name":"Independent typed boxes","description":"","nodes":nodes,"wires":wires});
    let healthy = json!({"node":"healthy","port":"geometry","body":"healthy-body"});
    let preview = |outputs: &[Value]| -> Value {
        let request = json!({"graph":graph,"outputs":outputs,"chordTolerance":0.01});
        serde_json::from_str(&evaluate_exact_blueprint_v2(&request.to_string())).unwrap()
    };
    let ready = preview(std::slice::from_ref(&healthy));
    assert_eq!(ready["ok"], true, "{ready}");
    assert_eq!(ready["views"][0]["entityId"], "healthy-body");
    assert_eq!(ready["views"][0]["display"]["status"], "ready");

    let failed_batch = preview(&failed);
    assert_eq!(failed_batch["ok"], true, "{failed_batch}");
    assert_eq!(failed_batch["partial"], true);
    assert_eq!(failed_batch["views"], json!([]));
    let diagnostics = failed_batch["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), failed.len());
    for (pin, diagnostic) in failed.iter().zip(diagnostics) {
        for key in ["node", "port", "body"] {
            assert_eq!(diagnostic[key], pin[key]);
        }
        assert!(diagnostic["message"].as_str().unwrap().contains("invalid Float input: width"));
    }

    let mut host = KernelDocumentRegistryV2::default();
    assert_eq!(dispatch(&mut host, "mixed", "open", json!({}))["ok"], true);
    let before = archive(&mut host, "mixed", 0);
    let mut all = failed;
    // Put the valid body first, so the failed Bake cannot simply skip it.
    all.insert(0, healthy.clone());
    let rejected = dispatch(&mut host, "mixed", "bake_blueprint_exact", json!({"expectedRevision":0,
        "blueprint":{"graph":graph,"outputs":all}}));
    assert_eq!(rejected["error"]["code"], "blueprintRejected", "{rejected}");
    assert_eq!(archive(&mut host, "mixed", 0), before);
    let baked = dispatch(&mut host, "mixed", "bake_blueprint_exact", json!({"expectedRevision":0,
        "blueprint":{"graph":graph,"outputs":[healthy]}}));
    assert_eq!(baked["revision"], 1, "{baked}");
    assert_eq!(read(&mut host, "mixed", 1)["views"], ready["views"]);
    let measure = dispatch(&mut host, "mixed", "execute", json!({"expectedRevision":1,
        "command":{"type":"mass_properties","entity":"healthy-body"}}));
    assert_eq!(measure["result"]["reply"]["output"]["value"]["volume"], 24.);
    assert_eq!(write(&mut host, "mixed", 1, json!({"type":"undo"}))["revision"], 2);
    assert_eq!(read(&mut host, "mixed", 2)["views"], json!([]));
    let reopened = archive(&mut host, "mixed", 2);
    let mut cold = KernelDocumentRegistryV2::default();
    assert_eq!(dispatch(&mut cold, "cold-mixed", "stage_open", json!({"archive":reopened}))["revision"], 2);
    assert_eq!(write(&mut cold, "cold-mixed", 2, json!({"type":"redo"}))["revision"], 3);
    assert_eq!(read(&mut cold, "cold-mixed", 3)["views"], ready["views"]);
}
