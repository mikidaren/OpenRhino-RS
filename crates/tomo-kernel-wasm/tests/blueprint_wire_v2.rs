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

fn matched_spheres(z: Value) -> Value {
    json!({
        "graph":{"version":"1","name":"Stock longest","description":"One branch of actual stock list matching data",
            "nodes":[
                {"id":"x","kind":"input.float_list","position":[0,0],"params":{"values":{"kind":"FloatList","value":[1,2]}}},
                {"id":"y","kind":"input.float_list","position":[0,50],"params":{"values":{"kind":"FloatList","value":[10,20,30]}}},
                {"id":"z","kind":"input.float_list","position":[0,100],"params":{"values":{"kind":"FloatList","value":z}}},
                {"id":"points","kind":"math.make_vec3","position":[200,0],"params":{}},
                {"id":"radii","kind":"list.domain_range","position":[200,50],"params":{
                    "domain":{"kind":"Interval","value":{"start":0.25,"end":0.5}},"steps":{"kind":"Int","value":1}
                }},
                {"id":"sphere","kind":"solid.sphere","position":[400,0],"params":{}}
            ],"wires":[
                {"id":"xs","from_node":"x","from_pin":"values","to_node":"points","to_pin":"x"},
                {"id":"ys","from_node":"y","from_pin":"values","to_node":"points","to_pin":"y"},
                {"id":"zs","from_node":"z","from_pin":"values","to_node":"points","to_pin":"z"},
                {"id":"center","from_node":"points","from_pin":"vec","to_node":"sphere","to_pin":"center"},
                {"id":"radius","from_node":"radii","from_pin":"values","to_node":"sphere","to_pin":"radius"}
            ]
        },
        "outputs":[{"node":"sphere","port":"geometry","body":"matching-pin"}],
        "chordTolerance":0.001
    })
}

#[test]
fn matched_stock_points_and_radii_preview_and_bake_five_distinct_breps_once() {
    let q = matched_spheres(json!([0.2,0.4,0.6,0.8,1.0]));
    let p: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
    assert_eq!(p["ok"], true, "{p}");
    let ids: Vec<_> = (0..5).map(|i| format!("matching-pin:item:{i}")).collect();
    assert_eq!(p["groups"], json!([{"body":"matching-pin","members":ids}]));
    let expected = [(1.,10.,0.2),(2.,20.,0.4),(2.,30.,0.6),(2.,30.,0.8),(2.,30.,1.)];
    let rows = p["views"].as_array().unwrap();
    assert_eq!(rows.len(), expected.len());
    for (i, (row, (x,y,z))) in rows.iter().zip(expected).enumerate() {
        assert_eq!(row["entityId"], ids[i]);
        assert_eq!(row["display"]["status"], "ready");
        assert_eq!(row["display"]["placement"]["origin"], json!({"x":x,"y":y,"z":z}));
    }

    let mut host = KernelDocumentRegistryV2::default();
    let doc = "matched-spheres";
    assert_eq!(dispatch(&mut host, doc, "open", json!({}))["ok"], true);
    let archive = |h: &mut KernelDocumentRegistryV2, name, r| {
        dispatch(h, name, "checkpoint", json!({"expectedRevision":r}))["result"]["archive"].clone()
    };
    let before = archive(&mut host, doc, 0);
    let outputs: Vec<_> = (0..5).map(|i| json!({
        "node":"sphere","port":"geometry","item":i,"body":format!("authored-sphere-{i}")
    })).collect();
    for invalid in [
        outputs[0..4].to_vec(),
        (0..5).map(|i| { let mut o = outputs[i].clone(); o["item"] = json!(i.min(3)); o }).collect(),
    ] {
        let refused = dispatch(&mut host, doc, "bake_blueprint_exact", json!({
            "expectedRevision":0,"blueprint":{"graph":q["graph"],"outputs":invalid}
        }));
        assert_eq!(refused["error"]["code"], "blueprintRejected", "{refused}");
        assert_eq!(archive(&mut host, doc, 0), before);
    }
    let baked = dispatch(&mut host, doc, "bake_blueprint_exact", json!({
        "expectedRevision":0,"blueprint":{"graph":q["graph"],"outputs":outputs}
    }));
    assert_eq!(baked["ok"], true, "{baked}");
    assert_eq!(baked["revision"], 1);
    let published = dispatch(&mut host, doc, "read", json!({"expectedRevision":1,"chordTolerance":0.001}));
    assert_eq!(published["result"]["undoDepth"], 1);
    assert_eq!(published["result"]["views"].as_array().unwrap().len(), 5);
    for (i, radius) in [0.25_f64,0.5,0.5,0.5,0.5].into_iter().enumerate() {
        let m = dispatch(&mut host, doc, "execute", json!({
            "expectedRevision":1,"command":{"type":"mass_properties","entity":format!("authored-sphere-{i}")}
        }));
        let measured = m["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap();
        let expected_volume = 4. / 3. * std::f64::consts::PI * radius.powi(3);
        assert!((measured - expected_volume).abs() < 1e-9, "{m}");
    }
    assert_eq!(dispatch(&mut host, doc, "execute", json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"], 2);
    let undone = archive(&mut host, doc, 2);
    let cold = "matched-independent";
    assert_eq!(dispatch(&mut host, cold, "stage_open", json!({"archive":undone}))["revision"], 2);
    assert_eq!(dispatch(&mut host, cold, "execute", json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"], 3);
    let after = dispatch(&mut host, cold, "read", json!({"expectedRevision":3,"chordTolerance":0.001}));
    assert_eq!(after["result"]["undoDepth"], 1);
    assert_eq!(after["result"]["views"], published["result"]["views"]);
}

#[test]
fn matched_empty_required_point_branch_is_an_accounted_for_empty_output() {
    let q = matched_spheres(json!([]));
    let p: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
    assert_eq!(p, json!({"ok":true,"views":[],"groups":[{"body":"matching-pin","members":[]}]}));
}

#[test]
fn matched_group_assigns_each_ordered_member_to_the_authored_layer() {
    let graph = matched_spheres(json!([0.2,0.4,0.6,0.8,1.0]))["graph"].clone();
    let mut host = KernelDocumentRegistryV2::default();
    authored_layers(&mut host, "group-walls");
    let ids: Vec<_> = (0..5).map(|i| format!("00000000-0000-0000-0000-{:012}", 200+i)).collect();
    let outputs: Vec<_> = (0..5).rev().map(|i| json!({
        "node":"sphere","port":"geometry","item":i,"body":format!("layer-member-{i}")
    })).collect();
    let r = dispatch(&mut host,"group-walls","bake_blueprint_exact",json!({
        "expectedRevision":2,"blueprint":{"graph":graph,"outputs":outputs,"layer":{"id":WALLS_LAYER,"objects":ids}}
    }));
    assert_eq!(r["ok"],true,"{r}");
    assert_eq!(r["revision"],3);
    let state = read(&mut host,"group-walls",3);
    let rows = state["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(),5);
    for (index,id) in ids.iter().enumerate() {
        let row=rows.iter().find(|row| row["id"]==*id).unwrap();
        assert_eq!(row["entityId"],format!("layer-member-{}",4-index));
        assert_eq!(row["layer"],WALLS_LAYER);
    }
    write(&mut host,"group-walls",3,json!({"type":"undo"}));
    assert_eq!(read(&mut host,"group-walls",4)["documentGraph"]["objects"],json!([]));
}

#[test]
fn formula_previews_bakes_and_cold_redoes_the_same_native_height(){
    let mut q=input(4.);
    q["graph"]["nodes"][1]["params"]["depth"]=json!({"kind":"Float","value":2.});
    q["graph"]["nodes"].as_array_mut().unwrap().push(json!({"id":"t","kind":"input.float_literal","position":[0,0],"params":{"value":{"kind":"Float","value":200.}}}));
    q["graph"]["parameterSurface"]=json!({"schema":"tomo.blueprint.parameter-surface/1","parameters":[
        {"id":"th","key":"thickness","label":"Thickness","scope":"global","target":{"nodeId":"t","paramKey":"value","pinDirection":"Output"},"pinType":"Float","control":"number","storageUnit":"mm"},
        {"id":"h","key":"height","label":"Height","scope":"global","target":{"nodeId":"box","paramKey":"height","pinDirection":"Input"},"pinType":"Float","control":"number","storageUnit":"m","formula":"2.8m + thickness"}
    ]});
    q["outputs"]=json!([{"node":"box","port":"geometry","body":"body-A"}]);
    let mut host=KernelDocumentRegistryV2::default();
    assert_eq!(dispatch(&mut host,"formula","open",json!({}))["ok"],true);
    let blank=archive(&mut host,"formula",0);
    for (value,height) in [(200.,3.),(400.,3.2)]{
        q["graph"]["nodes"][2]["params"]["value"]["value"]=json!(value);
        let descr:Value=serde_json::from_str(&tomo_kernel_wasm::describe_blueprint_parameters_v1(&q["graph"].to_string())).unwrap();
        assert_eq!(descr["ok"],true,"{descr}");
        assert!((descr["description"]["parameters"][1]["current"]["value"].as_f64().unwrap()-height).abs()<1e-9);
        let mut preview=q.clone();preview["chordTolerance"]=json!(0.001);
        let displayed:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&preview.to_string())).unwrap();
        assert_eq!(displayed["ok"],true,"{displayed}");
        let positions=displayed["views"][0]["display"]["positions"].as_array().unwrap();
        let z=positions.iter().map(|p|p[2].as_f64().unwrap()).collect::<Vec<_>>();
        let extent=z.iter().copied().fold(f64::NEG_INFINITY,f64::max)-z.iter().copied().fold(f64::INFINITY,f64::min);
        assert!((extent-height).abs()<1e-6,"{displayed}");
    }
    assert_eq!(archive(&mut host,"formula",0),blank);
    let mut bad=q.clone();bad["graph"]["parameterSurface"]["parameters"][1]["formula"]=json!("1m/0");
    let mut preview=bad.clone();preview["chordTolerance"]=json!(0.001);
    let invalid:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&preview.to_string())).unwrap();
    assert_eq!(invalid["ok"],false,"{invalid}");
    assert_eq!(dispatch(&mut host,"formula","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":bad}))["error"]["code"],"blueprintRejected");
    assert_eq!(archive(&mut host,"formula",0),blank);
    let remapped:Value=serde_json::from_str(&tomo_kernel_wasm::remap_blueprint_parameter_formulas_v1(&json!({"graph":q["graph"],"copies":{"th":"th-clone","h":"h-clone"}}).to_string())).unwrap();
    assert_eq!(remapped["ok"],true,"{remapped}");
    assert_eq!(remapped["formulas"]["h-clone"],"2.8m + ${th-clone}");
    assert_eq!(dispatch(&mut host,"formula","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":q}))["revision"],1);
    let volume=dispatch(&mut host,"formula","execute",json!({"expectedRevision":1,"command":{"type":"mass_properties","entity":"body-A"}}));
    assert!((volume["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap()-25.6).abs()<1e-8);
    assert_eq!(dispatch(&mut host,"formula","execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    let undone=archive(&mut host,"formula",2);
    assert_eq!(dispatch(&mut host,"formula-cold","stage_open",json!({"archive":undone}))["revision"],2);
    assert_eq!(dispatch(&mut host,"formula-cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    let volume=dispatch(&mut host,"formula-cold","execute",json!({"expectedRevision":3,"command":{"type":"mass_properties","entity":"body-A"}}));
    assert!((volume["result"]["reply"]["output"]["value"]["volume"].as_f64().unwrap()-25.6).abs()<1e-8);
}
