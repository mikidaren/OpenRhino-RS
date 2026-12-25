//! Independent authored primitive creation must use the actual production
//! session, one writable layer binding and one native history transaction.
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D, RigidPlacement, ShellKind,
};
fn uuid(n: u64) -> String {
    format!("00000000-0000-0000-0000-{n:012x}")
}
fn call(r: &mut KernelDocumentRegistryV2, d: &str, op: &str, fields: Value) -> Value {
    let mut v = json!({"protocolVersion":2,"documentId":d,"op":op});
    v.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let raw = v.to_string();
    let response = run_session_command_v2(r, &raw);
    if std::env::var_os("TOMO_M1_LAYER_WITNESS").is_some() {
        println!("M1_LAYER_WIRE {}", json!([raw, response]));
    }
    serde_json::from_str(&response).unwrap()
}
fn exec(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64, c: Value) -> Value {
    call(r, d, "execute", json!({"expectedRevision":rev,"command":c}))
}
fn read(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64) -> Value {
    let reply = call(
        r,
        d,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.01}),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
fn archive(r: &mut KernelDocumentRegistryV2, d: &str, rev: u64) -> String {
    let reply = call(r, d, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}
fn doc(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}
fn layer(n: u64, parent: Option<u64>) -> Value {
    json!({"id":uuid(n),"name":format!("Layer {n}"),"parent":parent.map(uuid),"material":null,
      "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}
fn create(object: u64, target: u64, geometry: Value) -> Value {
    doc(
        "create_on_layer",
        json!({"object_id":uuid(object),"layer":uuid(target),"geometry":geometry}),
    )
}
fn item(object: u64, geometry: Value) -> Value {
    json!({"object_id":uuid(object),"geometry":geometry})
}
fn batch(target: u64, objects: Vec<Value>) -> Value {
    doc(
        "create_on_layer_batch",
        json!({"layer":uuid(target),"objects":objects}),
    )
}
fn pt(x: f64, y: f64, z: f64) -> Value {
    json!({"x":x,"y":y,"z":z})
}
fn placement() -> Value {
    serde_json::to_value(RigidPlacement::try_from(Plane::xy()).unwrap()).unwrap()
}
fn profile() -> Value {
    let points = [[0., 0.], [4., 0.], [4., 3.], [0., 3.]];
    let outer = points
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"kind":"line","start":p,"end":points[(i+1)%4]}))
        .collect::<Vec<_>>();
    // XY normal is explicit; same named world frame accepted by every primitive.
    json!({"frame":placement(),"outer":outer,"holes":[]})
}
fn geometry() -> Vec<Value> {
    vec![
        json!({"type":"rectangle","id":"rect","placement":placement(),"width":4.,"height":3.}),
        json!({"type":"circle","id":"circle","placement":placement(),"radius":2.}),
        json!({"type":"arc","id":"arc","placement":placement(),"radius":2.,"angles":{"min":0.,"max":1.5}}),
        json!({"type":"nurbs_curve","id":"degree-2","degree":2,"knots":[0.,0.,0.,1.,1.,1.],
              "controls":[[0.,0.,0.,1.],[1.,3.,0.,1.],[3.,0.,0.,1.]],"closed":false}),
        json!({"type":"cylinder","id":"cyl","placement":placement(),"radius":2.,"height":3.}),
        json!({"type":"sphere","id":"sph","placement":placement(),"radius":2.}),
        json!({"type":"cone","id":"cone","placement":placement(),"radius":2.,"height":3.}),
        json!({"type":"planar_srf","id":"surface","profile":profile()}),
        json!({"type":"extrude_profile","id":"extrude","profile":profile(),"displacement":pt(0.,0.,3.)}),
        json!({"type":"loft_sections","id":"nonplanar-quad","sections":[
            {"degree":1,"knots":[0.,0.,1.,1.],"controls":[[0.,0.,0.,1.],[4.,0.,0.,1.]]},
            {"degree":1,"knots":[0.,0.,1.,1.],"controls":[[0.,3.,0.,1.],[4.,3.,1.,1.]]}
        ]}),
    ]
}
fn setup(r: &mut KernelDocumentRegistryV2, d: &str) -> u64 {
    assert_eq!(call(r, d, "open", json!({}))["revision"], 0);
    assert_eq!(
        exec(r, d, 0, doc("initialize", layer(10, None)))["revision"],
        1
    );
    assert_eq!(
        exec(
            r,
            d,
            1,
            doc(
                "layer",
                json!([{"kind":"create","layer":layer(11,Some(10))}])
            )
        )["revision"],
        2
    );
    assert_eq!(
        exec(
            r,
            d,
            2,
            create(
                100,
                10,
                json!({"type":"point","id":"sentinel","point":pt(20.,20.,20.)})
            )
        )["revision"],
        3
    );
    3
}
fn graph_row<'a>(v: &'a Value, entity: &str) -> &'a Value {
    v["documentGraph"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["entityId"] == entity)
        .unwrap()
}
#[test]
fn m1_supported_shapes_commit_on_current_layer_and_cold_history() {
    for (i, geo) in geometry().into_iter().enumerate() {
        let mut r = KernelDocumentRegistryV2::default();
        let d = format!("m1-shape-{i}");
        let d = &d;
        let rev = setup(&mut r, d);
        let before = read(&mut r, d, rev);
        let frozen = archive(&mut r, d, rev);
        let id = geo["id"].as_str().unwrap().to_owned();
        let command = create(201, 11, geo);
        let p = exec(
            &mut r,
            d,
            rev,
            json!({"type":"preview","owner":"m1-pick","base_revision":rev,"edit":command}),
        );
        assert_eq!(p["ok"], true, "{id}: {p}");
        let output = &p["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"], json!([id]));
        assert_eq!(output["change"]["document_upserted"], json!([uuid(201)]));
        let lease = output["lease"].clone();
        let preview = call(
            &mut r,
            d,
            "read",
            json!({"expectedRevision":rev,"chordTolerance":0.01,"entityIds":[id],"previewLease":lease}),
        );
        assert_eq!(preview["ok"], true, "{id}: {preview}");
        assert_eq!(preview["result"]["views"][0]["display"]["status"], "ready");
        assert_eq!(archive(&mut r, d, rev), frozen);
        assert_eq!(
            exec(
                &mut r,
                d,
                rev,
                json!({"type":"cancel_preview","lease":lease})
            )["ok"],
            true
        );
        assert_eq!(archive(&mut r, d, rev), frozen);
        let p = exec(
            &mut r,
            d,
            rev,
            json!({"type":"preview","owner":"m1-pick","base_revision":rev,"edit":command}),
        );
        let lease = p["result"]["reply"]["output"]["lease"].clone();
        let committed = exec(
            &mut r,
            d,
            rev,
            json!({"type":"commit_preview","lease":lease}),
        );
        assert_eq!(committed["revision"], rev + 1, "{id}: {committed}");
        let after = read(&mut r, d, rev + 1);
        let row = graph_row(&after, &id);
        assert_eq!(row["id"], uuid(201));
        assert_eq!(row["layer"], uuid(11));
        assert_eq!(row["material_source"], "layer");
        assert_eq!(
            graph_row(&after, "sentinel"),
            graph_row(&before, "sentinel")
        );
        let row = after["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["entityId"] == id)
            .unwrap();
        assert_eq!(row, &preview["result"]["views"][0]);
        let checkpoint = archive(&mut r, d, rev + 1);
        let native = KernelSessionV2::import_checkpoint_json("native-cold", &checkpoint).unwrap();
        assert_eq!(native.export_checkpoint_json().unwrap(), checkpoint);
        match (id.as_str(), native.entity(&EntityIdV2(id.clone())).unwrap()) {
            (
                "circle",
                KernelEntityV2::Curve {
                    curve: Curve3D::Circle { radius, .. },
                    ..
                },
            ) => assert_eq!(*radius, 2.),
            (
                "arc",
                KernelEntityV2::Curve {
                    curve: Curve3D::Arc { angles, .. },
                    ..
                },
            ) => assert_eq!(angles.max, 1.5),
            (
                "rect" | "degree-2",
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { .. },
                    ..
                },
            ) => {}
            ("surface" | "nonplanar-quad", KernelEntityV2::Body { body }) => {
                assert_eq!(body.shells[0].kind, ShellKind::Open)
            }
            ("cyl" | "sph" | "cone" | "extrude", KernelEntityV2::Body { body }) => {
                assert_eq!(body.shells[0].kind, ShellKind::Outer)
            }
            _ => panic!("wrong native geometry family: {id}"),
        }
        let cold = format!("{d}-cold");
        assert_eq!(
            call(&mut r, &cold, "stage_open", json!({"archive":checkpoint}))["revision"],
            rev + 1
        );
        assert_eq!(
            exec(&mut r, &cold, rev + 1, json!({"type":"undo"}))["revision"],
            rev + 2
        );
        let undone = read(&mut r, &cold, rev + 2);
        assert_eq!(undone["views"], before["views"]);
        assert_eq!(undone["documentGraph"], before["documentGraph"]);
        assert_eq!(
            exec(&mut r, &cold, rev + 2, json!({"type":"redo"}))["revision"],
            rev + 3
        );
        let redone = read(&mut r, &cold, rev + 3);
        assert_eq!(redone["views"], after["views"]);
        assert_eq!(redone["documentGraph"], after["documentGraph"]);
    }
}
#[test]
fn m1_batch_points_and_mixed_creations_are_one_atomic_history() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "m1-authored-batch";
    let rev = setup(&mut r, d);
    let before = read(&mut r, d, rev);
    let frozen = archive(&mut r, d, rev);
    let points = (0..3)
        .map(|i| {
            item(
                201 + i,
                json!({"type":"point","id":format!("p{i}"),"point":pt(i as f64,4.,5.)}),
            )
        })
        .collect::<Vec<_>>();
    let mut pieces = points.clone();
    pieces.push(item(204, geometry()[1].clone()));
    for bad in [
        batch(11, vec![]),
        batch(11, vec![points[0].clone(), points[0].clone()]),
        batch(
            11,
            vec![
                points[0].clone(),
                item(
                    201,
                    json!({"type":"point","id":"fresh-duplicate","point":pt(1.,2.,3.)}),
                ),
            ],
        ),
        batch(
            11,
            vec![
                points[0].clone(),
                item(
                    205,
                    json!({"type":"sphere","id":"late-invalid","placement":placement(),"radius":0.}),
                ),
            ],
        ),
        batch(
            11,
            vec![item(
                205,
                json!({"type":"point","id":"sentinel","point":pt(1.,2.,3.)}),
            )],
        ),
    ] {
        assert_eq!(exec(&mut r, d, rev, bad)["ok"], false);
        assert_eq!(archive(&mut r, d, rev), frozen);
    }
    let cmd = batch(11, pieces);
    let p = exec(
        &mut r,
        d,
        rev,
        json!({"type":"preview","owner":"m1-pick","base_revision":rev,"edit":cmd}),
    );
    assert_eq!(p["ok"], true, "{p}");
    let lease = p["result"]["reply"]["output"]["lease"].clone();
    let preview = call(
        &mut r,
        d,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.01,"entityIds":["p0","p1","p2","circle"],"previewLease":lease}),
    );
    assert_eq!(preview["result"]["views"].as_array().unwrap().len(), 4);
    assert_eq!(archive(&mut r, d, rev), frozen);
    let done = exec(
        &mut r,
        d,
        rev,
        json!({"type":"commit_preview","lease":lease}),
    );
    assert_eq!(done["revision"], rev + 1);
    let after = read(&mut r, d, rev + 1);
    for (name, id) in [("p0", 201), ("p1", 202), ("p2", 203), ("circle", 204)] {
        let row = graph_row(&after, name);
        assert_eq!(row["id"], uuid(id));
        assert_eq!(row["layer"], uuid(11));
    }
    let frozen = archive(&mut r, d, rev + 1);
    assert_eq!(
        call(
            &mut r,
            "m1-batch-cold",
            "stage_open",
            json!({"archive":frozen})
        )["revision"],
        rev + 1
    );
    assert_eq!(
        exec(&mut r, "m1-batch-cold", rev + 1, json!({"type":"undo"}))["revision"],
        rev + 2
    );
    let undo = read(&mut r, "m1-batch-cold", rev + 2);
    assert_eq!(undo["views"], before["views"]);
    assert_eq!(undo["documentGraph"], before["documentGraph"]);
    assert_eq!(
        exec(&mut r, "m1-batch-cold", rev + 2, json!({"type":"redo"}))["revision"],
        rev + 3
    );
    let redo = read(&mut r, "m1-batch-cold", rev + 3);
    assert_eq!(redo["views"], after["views"]);
    assert_eq!(redo["documentGraph"], after["documentGraph"]);
}
#[test]
fn m1_new_shapes_refuse_only_invalid_geometry_or_unwritable_layer() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "m1-protected";
    let rev = setup(&mut r, d);
    let frozen = archive(&mut r, d, rev);
    let mut circle = geometry()[1].clone();
    circle["radius"] = json!(-2.);
    let mut profile = geometry()[7].clone();
    profile["profile"]["frame"] = json!([[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]]);
    for c in [
        create(201, 99, geometry()[1].clone()),
        create(201, 11, circle),
        create(201, 11, profile),
        create(201, 11, json!({"type":"import_brep","archive":"fake"})),
    ] {
        assert_eq!(exec(&mut r, d, rev, c)["ok"], false);
        assert_eq!(archive(&mut r, d, rev), frozen);
    }
    assert_eq!(
        exec(
            &mut r,
            d,
            rev,
            doc(
                "layer",
                json!([{"kind":"set_locked","id":uuid(10),"locked":true}])
            )
        )["revision"],
        rev + 1
    );
    let locked = archive(&mut r, d, rev + 1);
    let valid = create(201, 11, geometry()[1].clone());
    for c in [
        valid.clone(),
        json!({"type":"preview","owner":"m1-pick","base_revision":rev+1,"edit":valid}),
    ] {
        assert_eq!(exec(&mut r, d, rev + 1, c)["ok"], false);
        assert_eq!(archive(&mut r, d, rev + 1), locked);
    }
}

#[test]
fn standalone_profile_and_loft_use_identical_native_geometry_and_preview() {
    for geo in geometry().into_iter().skip(7) {
        let id = geo["id"].as_str().unwrap().to_owned();
        let mut r = KernelDocumentRegistryV2::default();
        let d = "plain";
        assert_eq!(call(&mut r, d, "open", json!({}))["revision"], 0);
        let before = archive(&mut r, d, 0);
        let p = exec(
            &mut r,
            d,
            0,
            json!({"type":"preview","owner":"plain-shape","base_revision":0,"edit":geo}),
        );
        assert_eq!(p["ok"], true, "{id}: {p}");
        let lease = p["result"]["reply"]["output"]["lease"].clone();
        let preview = call(
            &mut r,
            d,
            "read",
            json!({"expectedRevision":0,"entityIds":[id],"previewLease":lease,"chordTolerance":0.01}),
        );
        assert_eq!(preview["result"]["views"][0]["display"]["status"], "ready");
        assert_eq!(archive(&mut r, d, 0), before);
        assert_eq!(
            exec(&mut r, d, 0, json!({"type":"commit_preview","lease":lease}))["revision"],
            1
        );
        let plain =
            KernelSessionV2::import_checkpoint_json("plain-check", &archive(&mut r, d, 1)).unwrap();
        let rev = setup(&mut r, "authored");
        assert_eq!(
            exec(&mut r, "authored", rev, create(201, 11, geo.clone()))["revision"],
            rev + 1
        );
        let authored = KernelSessionV2::import_checkpoint_json(
            "authored-check",
            &archive(&mut r, "authored", rev + 1),
        )
        .unwrap();
        assert_eq!(
            plain.entity(&EntityIdV2(id.clone())),
            authored.entity(&EntityIdV2(id.clone())),
            "{id} geometry differs across layer/no-layer"
        );
        assert_eq!(exec(&mut r, d, 1, json!({"type":"undo"}))["revision"], 2);
        assert_eq!(read(&mut r, d, 2)["views"], json!([]));
    }
}

#[test]
fn selected_native_curves_prepare_authored_recipes_without_mutating_sources() {
    let mut r = KernelDocumentRegistryV2::default();
    let d = "selected-source";
    let rev = setup(&mut r, d);
    let source_rows = vec![
        item(
            301,
            json!({"type":"circle","id":"ring","placement":placement(),"radius":2.}),
        ),
        item(
            302,
            json!({"type":"polyline","id":"closed","closed":true,"points":[pt(0.,0.,0.),pt(4.,0.,0.),pt(4.,3.,0.),pt(0.,3.,0.)]}),
        ),
        item(
            303,
            json!({"type":"line","id":"a","start":pt(0.,0.,0.),"end":pt(0.,4.,0.)}),
        ),
        item(
            304,
            json!({"type":"line","id":"b","start":pt(2.,0.,0.),"end":pt(2.,4.,0.)}),
        ),
    ];
    assert_eq!(
        exec(&mut r, d, rev, batch(10, source_rows))["revision"],
        rev + 1
    );
    for (i,(mut feature,kind)) in [
        (json!({"type":"planar_srf_curves","bodyId":"sheet","curves":["ring"],"frame":placement()}),"planar_srf"),
        (json!({"type":"loft_curves","bodyId":"loft","sections":["a","b"]}),"loft_sections"),
        (json!({"type":"extrude_curve","bodyId":"solid","profile":"ring","frame":placement(),"distance":3.,"solid":true}),"extrude_profile"),
        (json!({"type":"extrude_curve","bodyId":"both","profile":"closed","frame":placement(),"distance":4.,"bothSides":true,"solid":true}),"extrude_profile_options"),
        (json!({"type":"extrude_curve","bodyId":"open","profile":"a","frame":placement(),"distance":3.,"solid":false}),"sweep1"),
    ].into_iter().enumerate() {
        let rev=rev+1+3*i as u64;let before=archive(&mut r,d,rev);let initial=read(&mut r,d,rev);
        let legacy=call(&mut r,d,"prepare_surface_feature",json!({"expectedRevision":rev,"feature":feature}));
        assert_eq!(legacy["ok"],true,"legacy {kind}: {legacy}");
        feature["authored"]=json!(true);
        let p=call(&mut r,d,"prepare_surface_feature",json!({"expectedRevision":rev,"feature":feature}));
        assert_eq!(p["ok"],true,"authored {kind}: {p}");
        let command=p["result"]["command"].clone(); assert_eq!(command["type"],kind);
        let output=feature["bodyId"].as_str().unwrap();assert_eq!(command["id"],output);
        assert_eq!(archive(&mut r,d,rev),before);
        let wrapper=create(401+i as u64,11,command);
        let p=exec(&mut r,d,rev,json!({"type":"preview","owner":"source-recipe","base_revision":rev,"edit":wrapper}));
        assert_eq!(p["ok"],true,"{kind}: {p}");
        let lease=p["result"]["reply"]["output"]["lease"].clone();
        let candidate=call(&mut r,d,"read",json!({"expectedRevision":rev,"entityIds":[output],"previewLease":lease,"chordTolerance":0.01}));
        assert_eq!(candidate["result"]["views"][0]["display"]["status"],"ready");
        assert_eq!(archive(&mut r,d,rev),before);
        assert_eq!(exec(&mut r,d,rev,json!({"type":"commit_preview","lease":lease}))["revision"],rev+1);
        let after=read(&mut r,d,rev+1);assert_eq!(graph_row(&after,output)["layer"],uuid(11));
        for src in ["ring","closed","a","b"] {assert_eq!(graph_row(&after,src),graph_row(&initial,src));}
        let native=KernelSessionV2::import_checkpoint_json("after-recipe",&archive(&mut r,d,rev+1)).unwrap();
        let mut equivalent=KernelSessionV2::import_checkpoint_json("legacy-recipe",&before).unwrap();
        for src in ["ring","closed","a","b"] {let source=EntityIdV2(src.into());assert_eq!(native.entity(&source),equivalent.entity(&source));}
        let old: tomo_nurbs::brep::v2::command::KernelCommandV2=serde_json::from_value(legacy["result"]["command"].clone()).unwrap();
        equivalent.execute(old).unwrap();
        assert_eq!(native.entity(&EntityIdV2(output.into())),equivalent.entity(&EntityIdV2(output.into())));
        let cold=format!("selected-cold-{i}");let saved=archive(&mut r,d,rev+1);assert_eq!(call(&mut r,&cold,"stage_open",json!({"archive":saved}))["ok"],true);
        assert_eq!(exec(&mut r,&cold,rev+1,json!({"type":"undo"}))["revision"],rev+2);
        let cold_undo=read(&mut r,&cold,rev+2);assert_eq!(cold_undo["documentGraph"],initial["documentGraph"]);assert_eq!(cold_undo["views"],initial["views"]);
        assert_eq!(exec(&mut r,&cold,rev+2,json!({"type":"redo"}))["revision"],rev+3);
        let cold_redo=read(&mut r,&cold,rev+3);assert_eq!(cold_redo["documentGraph"],after["documentGraph"]);assert_eq!(cold_redo["views"],after["views"]);
        assert_eq!(exec(&mut r,d,rev+1,json!({"type":"undo"}))["revision"],rev+2);
        let undo=read(&mut r,d,rev+2);assert_eq!(undo["documentGraph"],initial["documentGraph"]);assert_eq!(undo["views"],initial["views"]);
        assert_eq!(exec(&mut r,d,rev+2,json!({"type":"redo"}))["revision"],rev+3);
        let redo=read(&mut r,d,rev+3);assert_eq!(redo["documentGraph"],after["documentGraph"]);assert_eq!(redo["views"],after["views"]);
    }
}

/// Exercise the exact commands the named-layer Circle/Sweep UI previews,
/// cancels, then executes once on explicit confirmation. Curve operands on
/// the other layer, target UUID, inherited material and history survive reopen.
#[test]
fn named_layer_circle_and_sweeps_preserve_preview_object_material_and_cold_history() {
    let clear=[0u8;4];
    let material=json!({"id":uuid(55),"name":"Fired clay","plugin_id":null,"ambient":clear,
        "diffuse":[173,77,47,0],"emission":clear,"specular":clear,"reflection":clear,"transparent":clear,
        "ior":1.5,"reflectivity":0.25,"shine":12.0,"transparency":0.0,"shareable":true,"disable_lighting":false,
        "fresnel":true,"reflection_glossiness":0.25,"refraction_glossiness":0.5,"fresnel_ior":1.5,
        "render_material_id":null,"use_texture_alpha":false});
    let mut circle_pose=placement();circle_pose["origin"]=pt(0.1,0.2,0.);
    let source=[
        json!({"type":"line","id":"rail-a","start":pt(0.,0.,0.),"end":pt(0.,9.,0.)}),
        json!({"type":"line","id":"rail-b","start":pt(4.,0.,0.),"end":pt(4.,9.,0.)}),
        json!({"type":"line","id":"section","start":pt(0.,0.,0.),"end":pt(4.,0.,0.)}),
        json!({"type":"circle","id":"circle","placement":circle_pose,"radius":4.}),
    ];
    let features=[
        json!({"type":"sweep1","bodyId":"out","profile":"section","rail":"rail-a"}),
        json!({"type":"sweep2","bodyId":"out","profile":"section","railA":"rail-a","railB":"rail-b"}),
        json!({"type":"extrude_curve","bodyId":"out","profile":"circle","frame":placement(),"distance":-2.,"solid":true,"bothSides":true,"authored":true})
    ];
    for f in features {
        let mut reg=KernelDocumentRegistryV2::default();let d="source";let mut rev=setup(&mut reg,d);
        assert_eq!(exec(&mut reg,d,rev,doc("paint",json!({"initialize":null,"attach":[],"material":material,
            "targets":[{"kind":"layer","id":uuid(11)}]})))["revision"],rev+1);rev+=1;
        for (i,g) in source.iter().enumerate(){assert_eq!(exec(&mut reg,d,rev,create(140+i as u64,10,g.clone()))["revision"],rev+1);rev+=1;}
        let before=archive(&mut reg,d,rev);let base=read(&mut reg,d,rev);
        let prep=call(&mut reg,d,"prepare_surface_feature",json!({"expectedRevision":rev,"feature":f}));
        assert_eq!(prep["ok"],true,"{prep}");let command=create(200,11,prep["result"]["command"].clone());
        assert_eq!(archive(&mut reg,d,rev),before);
        let preview=exec(&mut reg,d,rev,json!({"type":"preview","owner":"surface-on-clay","base_revision":rev,"edit":command}));
        assert_eq!(preview["ok"],true,"{preview}");let out=&preview["result"]["reply"]["output"];
        assert_eq!(out["change"]["document_upserted"],json!([uuid(200)]));assert_eq!(out["change"]["upserted"],json!(["out"]));
        let seen=call(&mut reg,d,"read",json!({"expectedRevision":rev,"entityIds":["out"],"previewLease":out["lease"],"chordTolerance":0.01}));
        assert_eq!(seen["ok"],true);assert_eq!(seen["result"]["views"][0]["display"]["kind"],"body");
        assert_eq!(exec(&mut reg,d,rev,json!({"type":"cancel_preview","lease":out["lease"]}))["revision"],rev);
        assert_eq!(archive(&mut reg,d,rev),before);
        assert_eq!(exec(&mut reg,d,rev,command)["revision"],rev+1);
        let saved=archive(&mut reg,d,rev+1);let after=read(&mut reg,d,rev+1);
        let native=KernelSessionV2::import_checkpoint_json("inspect",&saved).unwrap();
        let Some(KernelEntityV2::Body{body})=native.entity(&EntityIdV2("out".into())) else {panic!("missing native body")};
        if f["type"]=="extrude_curve" {
            assert_eq!(body.shells[0].kind,ShellKind::Outer);assert_eq!(body.edges.iter().filter(|e|matches!(e.curve,Curve3D::Arc{..})).count(),4);
            assert!((tomo_nurbs::brep::v2::measure::volume_centroid(body,1e-9).unwrap().volume-64.*std::f64::consts::PI).abs()<1e-9);
        }else{assert_eq!(body.shells[0].kind,ShellKind::Open);assert_eq!(body.faces.len(),1);}
        let row=graph_row(&after,"out");assert_eq!(row["id"],uuid(200));assert_eq!(row["layer"],uuid(11));assert_eq!(row["material_source"],"layer");
        assert!(after["documentGraph"]["layers"].as_array().unwrap().iter().any(|l|l["id"]==uuid(11)&&l["material"]==uuid(55)));
        assert!(after["documentGraph"]["materials"].as_array().unwrap().iter().any(|m|m["id"]==uuid(55)));
        for g in &source {let id=g["id"].as_str().unwrap();assert_eq!(graph_row(&after,id),graph_row(&base,id));}
        assert_eq!(after["views"].as_array().unwrap().iter().find(|v|v["entityId"]=="out").unwrap(),&seen["result"]["views"][0]);
        assert_eq!(call(&mut reg,"cold","stage_open",json!({"archive":saved}))["revision"],rev+1);
        assert_eq!(read(&mut reg,"cold",rev+1),after);
        assert_eq!(exec(&mut reg,"cold",rev+1,json!({"type":"undo"}))["revision"],rev+2);
        let undone=read(&mut reg,"cold",rev+2);assert_eq!(undone["documentGraph"],base["documentGraph"]);assert_eq!(undone["views"],base["views"]);
        assert_eq!(exec(&mut reg,"cold",rev+2,json!({"type":"redo"}))["revision"],rev+3);
        let redone=read(&mut reg,"cold",rev+3);assert_eq!(redone["documentGraph"],after["documentGraph"]);assert_eq!(redone["views"],after["views"]);
    }
}
