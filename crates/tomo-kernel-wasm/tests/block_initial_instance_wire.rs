use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

fn uid(i: u32) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}
fn call(r: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let input = request.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_BLOCK_ATOMIC_WITNESS").is_some() {
        println!("BLOCK_ATOMIC_WITNESS {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    call(
        r,
        doc,
        "execute",
        json!({"expectedRevision":revision,"command":command}),
    )
}
fn edit(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    let reply = execute(r, doc, revision, command);
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn layer(i: u32, parent: Option<u32>) -> Value {
    json!({"id":uid(i),"name":format!("Layer {i}"),"parent":parent.map(uid),"material":null,
        "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true})
}
fn doc_edit(kind: &str, payload: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":payload}})
}
fn create(object: u32, target: u32, geometry: Value) -> Value {
    doc_edit(
        "create_on_layer",
        json!({"object_id":uid(object),"layer":uid(target),"geometry":geometry}),
    )
}
fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = call(r, doc, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    let reply = call(
        r,
        doc,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.001}),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
fn assert_same_scene(a: &Value, b: &Value) {
    assert_eq!(a["views"], b["views"]);
    assert_eq!(a["documentGraph"], b["documentGraph"]);
}
fn block_edit(operation: &str, fields: Value) -> Value {
    let mut payload = json!({"operation":operation});
    payload
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    doc_edit("block", payload)
}
fn first_identity(layer: u32) -> Value {
    let m = [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    json!({"id":uid(5),"name":"First occurrence","owner":{"kind":"model"},"mode":"normal",
        "definition":uid(4),"layer":uid(layer),"material":null,"material_source":"layer",
        "native_transform":m,"metre_transform":m})
}
fn block_definition() -> Value {
    json!({"id":uid(4),"name":"Repeat module","description":"","url":"","url_tag":"",
        "units":0,"metres_per_unit":1.,"custom_unit_name":"","members":[uid(20),uid(21)]})
}
fn atomic(layer: u32) -> Value {
    block_edit(
        "define_with_initial_instance",
        json!({
            "definition":block_definition(),"model_objects":[uid(20),uid(21)],"instance":first_identity(layer)
        }),
    )
}

#[test]
fn block_define_and_initial_instance_is_one_native_wire_history_item() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "block-atomic-live";
    let legacy = "block-legacy-two-edits";
    let cold = "block-atomic-cold";
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
    assert_eq!(
        edit(&mut r, doc, 0, doc_edit("initialize", layer(1, None)))["revision"],
        1
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            1,
            doc_edit(
                "layer",
                json!([{"kind":"create","layer":layer(10,Some(1))}])
            )
        )["revision"],
        2
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            2,
            create(
                20,
                10,
                json!({"type":"box","id":"block-body",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":1.,"depth":2.,"height":3.})
            )
        )["revision"],
        3
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            3,
            create(
                21,
                10,
                json!({"type":"line","id":"block-line",
        "start":{"x":4.,"y":2.,"z":0.},"end":{"x":6.,"y":2.,"z":0.}})
            )
        )["revision"],
        4
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            4,
            create(
                22,
                1,
                json!({"type":"point","id":"sentinel","point":{"x":9.,"y":9.,"z":9.}})
            )
        )["revision"],
        5
    );
    let source = read(&mut r, doc, 5);
    let before = checkpoint(&mut r, doc, 5);
    assert_eq!(source["undoDepth"], 5);
    // Independently reproduce the historical non-atomic two-command path.
    assert_eq!(
        call(&mut r, legacy, "stage_open", json!({"archive":before}))["revision"],
        5
    );
    assert_eq!(
        edit(
            &mut r,
            legacy,
            5,
            block_edit(
                "define",
                json!({"definition":block_definition(),
        "model_objects":[uid(20),uid(21)]})
            )
        )["revision"],
        6
    );
    let partial = read(&mut r, legacy, 6);
    assert_eq!(
        partial["documentGraph"]["definitions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(partial["documentGraph"]["instances"], json!([]));
    assert_eq!(partial["views"].as_array().unwrap().len(), 1);
    let partial_checkpoint = checkpoint(&mut r, legacy, 6);
    assert_eq!(
        execute(
            &mut r,
            legacy,
            6,
            block_edit("insert", json!({"instance":first_identity(99)}))
        )["ok"],
        false
    );
    assert_eq!(checkpoint(&mut r, legacy, 6), partial_checkpoint);
    assert_eq!(
        edit(
            &mut r,
            legacy,
            6,
            block_edit("insert", json!({"instance":first_identity(10)}))
        )["revision"],
        7
    );
    assert_eq!(
        edit(&mut r, legacy, 7, json!({"type":"undo"}))["revision"],
        8
    );
    assert_same_scene(&read(&mut r, legacy, 8), &partial);
    assert_eq!(
        edit(&mut r, legacy, 8, json!({"type":"undo"}))["revision"],
        9
    );
    assert_same_scene(&read(&mut r, legacy, 9), &source);

    // New command: same failed destination, but neither Define nor Insert
    // becomes observable and the exact same UUIDs remain available.
    assert_eq!(execute(&mut r, doc, 5, atomic(99))["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 5), before);
    let mut wrong = atomic(10);
    wrong["edit"]["edit"]["instance"]["metre_transform"][0][3] = json!(1.);
    wrong["edit"]["edit"]["instance"]["native_transform"][0][3] = json!(1.);
    assert_eq!(execute(&mut r, doc, 5, wrong)["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 5), before);
    assert_eq!(
        execute(&mut r, doc, 4, atomic(10))["error"]["code"],
        "staleRevision"
    );
    assert_eq!(checkpoint(&mut r, doc, 5), before);
    let mut unknown = atomic(10);
    unknown["edit"]["edit"]["instance"]["not_a_field"] = json!(true);
    assert_eq!(
        execute(&mut r, doc, 5, unknown)["error"]["code"],
        "invalidRequest"
    );
    assert_eq!(checkpoint(&mut r, doc, 5), before);
    assert_eq!(
        execute(
            &mut r,
            doc,
            5,
            json!({"type":"preview","owner":"client","base_revision":5,"edit":atomic(10)})
        )["ok"],
        false
    );
    assert_eq!(checkpoint(&mut r, doc, 5), before);
    let result = edit(&mut r, doc, 5, atomic(10));
    assert_eq!(result["revision"], 6);
    let change = &result["result"]["reply"]["output"]["change"];
    assert_eq!(change["removed"], json!(["block-body", "block-line"]));
    assert_eq!(change["upserted"], json!([]));
    assert_eq!(change["document_changed"], true);
    let after = read(&mut r, doc, 6);
    assert_eq!(after["undoDepth"], 6);
    let graph = &after["documentGraph"];
    assert_eq!(graph["definitions"], json!([block_definition()]));
    assert_eq!(graph["instances"], json!([first_identity(10)]));
    assert_eq!(
        graph["objects"][0]["owner"],
        json!({"kind":"definition","id":uid(4)})
    );
    assert_eq!(graph["objects"][0]["mode"], "definition_member");
    assert_eq!(graph["objects"][1]["entityId"], "block-line");
    assert_eq!(graph["objects"][2], source["documentGraph"]["objects"][2]);
    assert_eq!(
        after["views"],
        json!([source["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["entityId"] == "sentinel")
            .unwrap()])
    );
    assert_eq!(graph["definitionViews"].as_array().unwrap().len(), 2);
    for row in graph["definitionViews"].as_array().unwrap() {
        let original = source["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["entityId"] == row["view"]["entityId"])
            .unwrap();
        assert_eq!(&row["view"], original);
    }
    let archive = checkpoint(&mut r, doc, 6);
    assert_eq!(
        call(&mut r, cold, "stage_open", json!({"archive":archive}))["revision"],
        6
    );
    assert_eq!(read(&mut r, cold, 6), after);
    assert_eq!(checkpoint(&mut r, cold, 6), archive);
    assert_eq!(edit(&mut r, cold, 6, json!({"type":"undo"}))["revision"], 7);
    let undone = read(&mut r, cold, 7);
    assert_same_scene(&undone, &source);
    assert_eq!(undone["undoDepth"], 5);
    let undo_checkpoint = checkpoint(&mut r, cold, 7);
    assert_eq!(execute(&mut r, cold, 7, atomic(10))["ok"], false);
    assert_eq!(checkpoint(&mut r, cold, 7), undo_checkpoint);
    assert_eq!(edit(&mut r, cold, 7, json!({"type":"redo"}))["revision"], 8);
    assert_same_scene(&read(&mut r, cold, 8), &after);
    assert_eq!(checkpoint(&mut r, doc, 6), archive);
}

#[test]
fn batch_assembly_wire_keeps_shared_geometry_and_cold_history() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "block-assembly-live";
    let cold = "block-assembly-cold";
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
    edit(&mut r, doc, 0, doc_edit("initialize", layer(1, None)));
    edit(
        &mut r,
        doc,
        1,
        create(
            20,
            1,
            json!({"type":"box","id":"block-body",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
        "width":0.4,"depth":0.4,"height":3.2}),
        ),
    );
    edit(
        &mut r,
        doc,
        2,
        create(
            21,
            1,
            json!({"type":"line","id":"block-line",
        "start":{"x":0.,"y":0.,"z":0.},"end":{"x":6.,"y":0.,"z":0.}}),
        ),
    );
    edit(
        &mut r,
        doc,
        3,
        create(
            22,
            1,
            json!({"type":"point","id":"sentinel",
        "point":{"x":9.,"y":9.,"z":9.}}),
        ),
    );
    let source = read(&mut r, doc, 4);
    let before = checkpoint(&mut r, doc, 4);
    let count = std::env::var("TOMO_BLOCK_ASSEMBLY_COUNT").ok().map(|n|n.parse::<u32>().unwrap()).unwrap_or(1000);
    let instances: Vec<_> = (0..count)
        .map(|i| {
            let mut instance = first_identity(1);
            instance["id"] = json!(uid(1000 + i));
            instance["name"] = json!(format!("Column module {i}"));
            for key in ["native_transform", "metre_transform"] {
                instance[key][0][3] = json!((i / 10) as f64 * 6.);
                instance[key][1][3] = json!((i % 10) as f64 * 6.);
            }
            instance
        })
        .collect();
    let groups: Vec<_> = (0..10)
        .map(|i| {
            json!({
                "id":uid(50000+i),"name":format!("Bay {i}"),
                "members":(i..count).step_by(10).map(|n|uid(1000+n)).collect::<Vec<_>>()
            })
        })
        .collect();
    let assembly = block_edit(
        "assemble_blocks",
        json!({
            "blocks":[{"definition":block_definition(),"model_objects":[uid(20),uid(21)],
                "instances":instances}], "groups":groups
        }),
    );
    let mut bad = assembly.clone();
    bad["edit"]["edit"]["groups"][9]["members"][0] = json!(uid(99999));
    assert_eq!(execute(&mut r, doc, 4, bad)["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 4), before);
    edit(&mut r, doc, 4, assembly);
    let after = read(&mut r, doc, 5);
    assert_eq!(after["undoDepth"], 5);
    assert_eq!(after["documentGraph"]["instances"], json!(instances));
    assert_eq!(after["documentGraph"]["groups"], json!(groups));
    assert_eq!(
        after["documentGraph"]["definitionViews"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(after["views"].as_array().unwrap().len(), 1);
    let archive = checkpoint(&mut r, doc, 5);
    assert_eq!(
        call(&mut r, cold, "stage_open", json!({"archive":archive}))["revision"],
        5
    );
    assert_eq!(read(&mut r, cold, 5), after);
    assert_eq!(checkpoint(&mut r, cold, 5), archive);
    edit(&mut r, cold, 5, json!({"type":"undo"}));
    assert_same_scene(&read(&mut r, cold, 6), &source);
    edit(&mut r, cold, 6, json!({"type":"redo"}));
    assert_same_scene(&read(&mut r, cold, 7), &after);
}

#[test]
fn compact_v7_exact_wire_retains_shared_block_and_redo_after_cold_open() {
    let mut r = KernelDocumentRegistryV2::default();
    let live = "compact-wire-live";
    let cold = "compact-wire-cold";
    assert_eq!(call(&mut r, live, "open", json!({}))["revision"], 0);
    edit(&mut r, live, 0, doc_edit("initialize", layer(1, None)));
    edit(&mut r, live, 1, create(20, 1, json!({"type":"box","id":"block-body",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":1.,"depth":2.,"height":3.})));
    edit(&mut r, live, 2, create(21, 1, json!({"type":"line","id":"block-line",
        "start":{"x":4.,"y":2.,"z":0.},"end":{"x":6.,"y":2.,"z":0.}})));
    edit(&mut r, live, 3, atomic(1));
    let initial = checkpoint(&mut r, live, 4);
    assert_eq!(serde_json::from_str::<Value>(&initial).unwrap()["schema"], "tomo.session-history/4");
    for i in 0..20 {
        edit(&mut r, live, 4+i, doc_edit("layer", json!([{"kind":"set_visibility","id":uid(1),"visible":i%2==1}])));
    }
    let final_view = read(&mut r, live, 24);
    edit(&mut r, live, 24, json!({"type":"undo"}));
    let undone = read(&mut r, live, 25);
    let archive = checkpoint(&mut r, live, 25);
    let wire: Value = serde_json::from_str(&archive).unwrap();
    assert_eq!(wire["schema"], "tomo.session-history/7");
    assert!(wire["snapshots"].as_array().unwrap().iter().any(|v|v["body"].is_object()));
    assert!(wire["edits"].as_array().unwrap().iter().skip(4).all(|v|v["document"]["instances"].is_null()));
    assert_eq!(call(&mut r, cold, "stage_open", json!({"archive":archive}))["revision"], 25);
    assert_eq!(checkpoint(&mut r, cold, 25), archive);
    assert_eq!(read(&mut r, cold, 25), undone);
    edit(&mut r, cold, 25, json!({"type":"redo"}));
    assert_same_scene(&read(&mut r, cold, 26), &final_view);
    assert_eq!(read(&mut r, cold, 26)["undoDepth"], 24);
}

#[test]
fn first_loose_root_block_atomic_wire_keeps_native_geometry_and_cold_redo() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "first-loose-block-live";
    let cold = "first-loose-block-cold";
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
    edit(&mut r, doc, 0, json!({"type":"box","id":"loose-stock",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":3.,"depth":2.,"height":4.}));
    edit(&mut r, doc, 1, json!({"type":"line","id":"loose-line",
        "start":{"x":4.,"y":2.,"z":0.},"end":{"x":6.,"y":2.,"z":0.}}));
    edit(&mut r, doc, 2, json!({"type":"point","id":"unselected-sentinel","point":{"x":9.,"y":9.,"z":9.}}));
    let before = read(&mut r, doc, 3);
    assert!(before["documentGraph"].is_null());
    let saved_before = checkpoint(&mut r, doc, 3);
    let attachments:Vec<_> = [(20,"loose-stock"),(21,"loose-line")].iter().map(|(id,entity)|json!({
        "id":uid(*id),"name":"","owner":{"kind":"model"},"mode":"normal","layer":uid(1),
        "material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":entity}
    })).collect();
    let mut definition=block_definition();
    definition["units"]=json!(4);
    let mut instance=first_identity(1);
    for key in ["native_transform","metre_transform"] {instance[key][0][3]=json!(1.);}
    let command=doc_edit("bind_and_block",json!({
        "initialize":layer(1,None),"attachments":attachments,
        "block":{"operation":"define_at_base_with_initial_instance","definition":definition,
            "model_objects":[uid(20),uid(21)],"instance":instance}
    }));
    let mut bad=command.clone();
    bad["edit"]["edit"]["attachments"][0]["geometry"]["id"]=json!("missing-root");
    assert_eq!(execute(&mut r,doc,3,bad)["ok"],false);
    assert_eq!(checkpoint(&mut r,doc,3),saved_before);
    let result=edit(&mut r,doc,3,command);
    assert_eq!(result["revision"],4);
    let after=read(&mut r,doc,4);
    assert_eq!(after["undoDepth"],4);
    assert_eq!(after["views"].as_array().unwrap().len(),1);
    assert_eq!(after["views"][0]["entityId"],"unselected-sentinel");
    assert_eq!(after["documentGraph"]["instances"],json!([instance]));
    assert_eq!(after["documentGraph"]["definitionViews"].as_array().unwrap().len(),2);
    let archive=checkpoint(&mut r,doc,4);
    let wire:Value=serde_json::from_str(&archive).unwrap();
    assert_eq!(wire["schema"],"tomo.session-history/6");
    assert_eq!(wire["witnessed"],json!([3]));
    assert_eq!(call(&mut r,cold,"stage_open",json!({"archive":archive}))["revision"],4);
    assert_eq!(read(&mut r,cold,4),after);
    edit(&mut r,cold,4,json!({"type":"undo"}));
    assert_same_scene(&read(&mut r,cold,5),&before);
    edit(&mut r,cold,5,json!({"type":"redo"}));
    assert_same_scene(&read(&mut r,cold,6),&after);
}

#[test]
fn compact_copy_keeps_all_native_mixed_roots_and_exact_lazy_lineage() {
    let mut r = KernelDocumentRegistryV2::default();
    let live = "bulk-mixed-copy";
    let full = "bulk-mixed-copy-legacy-full";
    let cold = "bulk-mixed-copy-cold";
    call(&mut r, live, "open", json!({}));
    edit(&mut r, live, 0, doc_edit("initialize", layer(1, None)));
    let frame = RigidPlacement::try_from(Plane::xy()).unwrap();
    let corner = [[0.,0.],[2.,0.],[2.,3.],[0.,3.]];
    let outer:Vec<_>=corner.iter().enumerate().map(|(i,p)|json!({
        "kind":"line","start":p,"end":corner[(i+1)%4]
    })).collect();
    let box_at = |id| json!({"type":"box","id":id,"placement":frame,"width":3.,"depth":2.,"height":4.});
    let line_at = |id| json!({"type":"line","id":id,
        "start":{"x":0.,"y":5.,"z":0.},"end":{"x":2.,"y":5.,"z":1.}});
    let mut revision = 1;
    for (object, geometry) in [
        (20,box_at("definition-solid")), (21,line_at("definition-curve")),
        (60,box_at("solid")), (61,line_at("curve")),
        (62,json!({"type":"point","id":"construction-point","point":{"x":-3.,"y":7.,"z":2.}})),
        (63,json!({"type":"planar_srf","id":"sheet","profile":{"frame":frame,"outer":outer,"holes":[]}})),
    ] {
        edit(&mut r, live, revision, create(object, 1, geometry));
        revision += 1;
    }
    edit(&mut r,live,revision,atomic(1));revision+=1;
    let members = json!([uid(60),uid(61),uid(62),uid(63),uid(5)]);
    edit(&mut r,live,revision,doc_edit("group",json!({"op":"group","id":uid(64),"name":"Mixed roots","members":members})));
    revision+=1;
    let original = read(&mut r,live,revision);
    let archive = checkpoint(&mut r,live,revision);
    assert_eq!(call(&mut r,full,"stage_open",json!({"archive":archive}))["revision"],revision);

    let mut copies:Vec<_> = ["sheet","construction-point","solid","curve"].into_iter()
        .enumerate().map(|(i,id)|json!({"source":{"kind":"entity","id":id},
            "destination":{"kind":"entity","entity_id":format!("copy-{id}"),"object_id":uid(80+i as u32)}})).collect();
    copies.push(json!({"source":{"kind":"instance","id":uid(5)},
        "destination":{"kind":"instance","instance_id":uid(84)}}));
    let command=json!({"type":"copy_batch","copies":copies,
        "transform":{"kind":"move","world_displacement":{"x":23.15,"y":7.23,"z":1.5}}});
    let legacy = edit(&mut r,full,revision,command.clone());
    let rapid = call(&mut r,live,"execute",json!({
        "expectedRevision":revision,"command":command,"copyReceiptId":"mixed-operation-1"
    }));
    assert_eq!(rapid["ok"],true,"{rapid}");
    assert_eq!(rapid["revision"],revision+1);
    assert_eq!(rapid["result"]["copyReceipt"]["topology"],"on_demand");
    let topology=&legacy["result"]["reply"]["output"]["change"]["topology"];
    assert_eq!(rapid["result"]["reply"]["output"]["change"]["upserted"],
        json!(["copy-sheet","copy-construction-point","copy-solid","copy-curve"]));
    assert!(rapid["result"]["reply"]["output"]["change"].get("topology").is_none());
    assert!(topology["created"].as_array().unwrap().len()>58);
    assert_eq!(rapid["result"]["reply"]["output"]["change"]["document_upserted"].as_array().unwrap().len(),5,
        "the four objects and occurrence are native receipt roots");
    let recover = |id: &str, revision, details| json!({
        "expectedRevision":revision,"copyReceiptId":id,"includeTopology":details
    });
    assert_eq!(call(&mut r,live,"read_copy_receipt",recover("wrong-copy",revision+1,false))["ok"],false);
    let replay=call(&mut r,live,"read_copy_receipt",recover("mixed-operation-1",revision+1,false));
    assert_eq!(replay["result"]["reply"],rapid["result"]["reply"]);
    let lazy=call(&mut r,live,"read_copy_receipt",recover("mixed-operation-1",revision+1,true));
    assert_eq!(lazy["result"]["reply"],legacy["result"]["reply"]);

    let copied=read(&mut r,live,revision+1);
    assert_eq!(copied["documentGraph"]["groups"].as_array().unwrap().len(),2, "the all-member group must clone");
    assert_same_scene(&copied,&read(&mut r,full,revision+1));
    let saved=checkpoint(&mut r,live,revision+1);
    assert_eq!(call(&mut r,cold,"stage_open",json!({"archive":saved}))["revision"],revision+1);
    assert_same_scene(&copied,&read(&mut r,cold,revision+1));
    edit(&mut r,cold,revision+1,json!({"type":"undo"}));
    assert_same_scene(&original,&read(&mut r,cold,revision+2));
    edit(&mut r,cold,revision+2,json!({"type":"redo"}));
    assert_same_scene(&copied,&read(&mut r,cold,revision+3));
    edit(&mut r,live,revision+1,json!({"type":"undo"}));
    assert_eq!(call(&mut r,live,"read_copy_receipt",recover("mixed-operation-1",revision+2,true))["ok"],false);
}
