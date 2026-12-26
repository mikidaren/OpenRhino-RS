use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{ControlPoint, NurbsCurve};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2, session::KernelSessionV2, RigidPlacement, Surface3D,
};

fn call(reg: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"documentId":doc,"protocolVersion":2,"op":op});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw = request.to_string();
    let response = run_session_command_v2(reg, &raw);
    if std::env::var_os("TOMO_PROJECT_PULL_WITNESS").is_some() {
        println!("PROJECT_PULL_WIRE {}", json!([raw, response]));
    }
    serde_json::from_str(&response).unwrap()
}

fn exec(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, edit: Value) -> Value {
    call(reg, doc, "execute", json!({"expectedRevision":rev,"command":edit}))
}

fn checkpoint(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let data = call(reg, doc, "checkpoint", json!({"expectedRevision":rev}));
    data["result"]["archive"].as_str().unwrap().into()
}

fn line(id: &str, start: Vec3, end: Vec3) -> Value {
    json!({"type":"line","id":id,"start":start,"end":end})
}

fn prepare(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, feature: Value) -> Value {
    call(reg, doc, "prepare_surface_feature", json!({"expectedRevision":rev,"feature":feature}))
}

fn positions(command: &Value) -> [Vec3; 2] {
    assert_eq!(command["type"], "line", "{command}");
    ["start", "end"].map(|name| serde_json::from_value(command[name].clone()).unwrap())
}

fn assert_positions(actual: [Vec3; 2], expected: [Vec3; 2]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!(a.distance(b) < 1e-9, "{a:?} != {b:?}");
    }
}

fn rational(command: &Value) -> NurbsCurve {
    assert_eq!(command["type"], "nurbs_curve", "{command}");
    let controls: Vec<[f64; 4]> = serde_json::from_value(command["controls"].clone()).unwrap();
    NurbsCurve::new(
        command["degree"].as_u64().unwrap() as usize,
        serde_json::from_value(command["knots"].clone()).unwrap(),
        controls.into_iter().map(|[x,y,z,w]| ControlPoint::new(Vec3::new(x,y,z), w)).collect(),
        command["closed"].as_bool().unwrap(),
    ).unwrap()
}

#[test]
fn tangent_project_on_a_tilted_face_does_not_amplify_chart_roundoff() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "tangent-project";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let frame = Plane::from_origin_normal(Vec3::new(8., -5., 3.), Vec3::new(0.3, -0.4, 0.8));
    let placement = RigidPlacement::try_from(frame).unwrap();
    let world = |x, y, z| placement.world_point(Vec3::new(x, y, z)).unwrap();
    let ends = [world(1., 1., 4.), world(2., 1., 4.)];
    for (i, edit) in [
        json!({"type":"box","id":"tilted","placement":placement,"width":8.,"depth":6.,"height":4.}),
        json!({"type":"box","id":"flat","placement":Plane::xy(),"width":8.,"depth":6.,"height":4.}),
        line("on", ends[0], ends[1]),
        line("off", world(1.,1.,5.), world(2.,1.,5.)),
        line("shallow", Vec3::new(1.,1.,1e-10), Vec3::new(2.,1.,1e-10)),
    ].into_iter().enumerate() {
        let result = exec(&mut reg, doc, i as u64, edit);
        assert_eq!(result["revision"], i + 1, "{result}");
    }
    let rev = 5;
    let before = checkpoint(&mut reg, doc, rev);
    let state = KernelSessionV2::import_checkpoint_json("tangent-source", &before).unwrap();
    let face = |body: &str, height: f64| {
        state.body(&EntityIdV2(body.into())).unwrap().faces.iter().find(|f|
            matches!(f.surface, Surface3D::Plane { frame }
                if frame.origin.z == height && frame.normal.z.abs() == 1.)
        ).unwrap().id.0.clone()
    };
    let request = |body: &str, height, profile: &str, direction| json!({
        "type":"project_curve","bodyId":"out","profile":profile,
        "target":{"body":body,"face":face(body,height)},"direction":direction
    });
    let tangent = placement.world_vector(Vec3::new(1.,1.,0.)).unwrap();
    let on = prepare(&mut reg, doc, rev, request("tilted", 4., "on", tangent));
    assert_eq!(on["ok"], true, "{on}");
    assert_positions(positions(&on["result"]["command"]), ends);
    let off = prepare(&mut reg, doc, rev, request("tilted", 4., "off", tangent));
    assert_eq!(off["error"]["code"], "surfaceFeatureRejected", "{off}");
    assert!(off["error"]["message"].as_str().unwrap().contains("parallel"), "{off}");

    let shallow = prepare(&mut reg, doc, rev, request("flat", 0., "shallow", Vec3::new(1.,0.,-1e-10)));
    assert_eq!(shallow["ok"], true, "{shallow}");
    assert_positions(positions(&shallow["result"]["command"]), [Vec3::new(2.,1.,0.), Vec3::new(3.,1.,0.)]);
    assert_eq!(checkpoint(&mut reg, doc, rev), before);
}

#[test]
fn project_and_pull_follow_the_oblique_native_face_selection_and_preview_one_layer_edit() {
    const LAYER: &str = "00000000-0000-0000-0000-000000000010";
    const OBJECT: &str = "00000000-0000-0000-0000-000000000011";
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-pull";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["revision"], 0);
    let frame = Plane::from_origin_normal(Vec3::new(8., -5., 3.), Vec3::new(0.3, -0.4, 0.8));
    let placement = RigidPlacement::try_from(frame).unwrap();
    let world = |x, y, z| placement.world_point(Vec3::new(x, y, z)).unwrap();
    for (i, edit) in [
        json!({"type":"document_edit","edit":{"kind":"initialize","edit":{"id":LAYER,"name":"layout",
            "parent":null,"material":null,"color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,
            "visible":true,"locked":false,"expanded":true}}}),
        json!({"type":"box","id":"target","placement":placement,"width":8.,"depth":6.,"height":4.}),
        line("source", world(-3., 2., 7.), world(5., 2., 7.)),
        line("normal-source", world(1., 2., 7.), world(5., 3., 9.)),
    ].into_iter().enumerate() {
        let reply = exec(&mut reg, doc, i as u64, edit);
        assert_eq!(reply["revision"], i + 1, "{reply}");
    }
    let rev = 4;
    let before = checkpoint(&mut reg, doc, rev);
    let original = KernelSessionV2::import_checkpoint_json("original", &before).unwrap();
    let target = original.body(&EntityIdV2("target".into())).unwrap();
    let pick = |height| {
        target.faces.iter().find(|f| matches!(f.surface, Surface3D::Plane { frame }
            if frame.origin.z == height && frame.normal.z.abs() == 1.)).unwrap().id.0.clone()
    };
    let top = pick(4.);
    let bottom = pick(0.);
    let direction = placement.world_vector(Vec3::new(0.5, 0.25, -1.)).unwrap();
    let project = |face: &str, id: &str| json!({"type":"project_curve","bodyId":id,
        "profile":"source","target":{"body":"target","face":face},"direction":direction});
    let prepared = prepare(&mut reg, doc, rev, project(&top, "projected"));
    assert_eq!(prepared["ok"], true, "{prepared}");
    let line = &prepared["result"]["command"];
    let expected = [world(0., 2.75, 4.), world(6.5, 2.75, 4.)];
    assert_positions(positions(line), expected);
    let other = prepare(&mut reg, doc, rev, project(&bottom, "bottom"));
    assert_eq!(other["ok"], true, "{other}");
    assert_positions(positions(&other["result"]["command"]), [world(0.5, 3.75, 0.), world(8., 3.75, 0.)]);
    let pull = prepare(&mut reg, doc, rev, json!({"type":"pull_curve","bodyId":"pulled",
        "profile":"normal-source","target":{"body":"target","face":top}}));
    assert_eq!(pull["ok"], true, "{pull}");
    assert_positions(positions(&pull["result"]["command"]), [world(1., 2., 4.), world(5., 3., 4.)]);

    let edit = json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "object_id":OBJECT,"layer":LAYER,"geometry":line}}});
    let preview = json!({"type":"preview","owner":"project-pull","base_revision":rev,"edit":edit});
    for cancel in [true, false] {
        let p = exec(&mut reg, doc, rev, preview.clone());
        assert_eq!(p["ok"], true, "{p}");
        let lease = p["result"]["reply"]["output"]["lease"].clone();
        let rendered = call(&mut reg, doc, "read", json!({"expectedRevision":rev,
            "previewLease":lease,"entityIds":["projected"],"chordTolerance":0.001}));
        let display = &rendered["result"]["views"][0]["display"];
        assert_eq!(display["status"], "ready", "{rendered}");
        assert_eq!(display["representation"], "line");
        let a: Vec3 = serde_json::from_value(display["placement"]["origin"].clone()).unwrap();
        let [x, y, z]: [f64; 3] = serde_json::from_value(display["positions"][1].clone()).unwrap();
        assert_positions([a, a + Vec3::new(x, y, z)], expected);
        assert_eq!(checkpoint(&mut reg, doc, rev), before);
        if cancel {
            assert_eq!(exec(&mut reg, doc, rev, json!({"type":"cancel_preview","lease":lease}))["ok"], true);
            assert_eq!(checkpoint(&mut reg, doc, rev), before);
        } else {
            let commit = exec(&mut reg, doc, rev, json!({"type":"commit_preview","lease":lease}));
            assert_eq!(commit["revision"], rev + 1, "{commit}");
        }
    }
    let after = checkpoint(&mut reg, doc, rev + 1);
    let published = KernelSessionV2::import_checkpoint_json("published", &after).unwrap();
    let id = EntityIdV2("projected".into());
    let object = published.document_graph().unwrap().objects.iter().find(|o| o.id.0 == OBJECT).unwrap();
    assert_eq!(object.layer.0, LAYER);
    assert_eq!(call(&mut reg, "cold", "stage_open", json!({"archive":after}))["revision"], rev + 1);
    assert_eq!(exec(&mut reg, "cold", rev + 1, json!({"type":"undo"}))["revision"], rev + 2);
    let undone = KernelSessionV2::import_checkpoint_json("undo", &checkpoint(&mut reg, "cold", rev + 2)).unwrap();
    assert!(undone.entity(&id).is_none());
    assert_eq!(undone.document_graph(), original.document_graph());
    assert_eq!(undone.entities().count(), original.entities().count());
    assert_eq!(exec(&mut reg, "cold", rev + 2, json!({"type":"redo"}))["revision"], rev + 3);
    let redone = KernelSessionV2::import_checkpoint_json("redo", &checkpoint(&mut reg, "cold", rev + 3)).unwrap();
    assert_eq!(redone.entity(&id), published.entity(&id));
    assert_eq!(redone.document_graph(), published.document_graph());
}

#[test]
fn selected_planar_trim_controls_projection_not_a_mesh_or_unbounded_carrier() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-trim";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let ring = [[0.,0.],[4.,0.],[4.,4.],[0.,4.]];
    let outer: Vec<_> = (0..4).map(|i| json!({"kind":"line","start":ring[i],"end":ring[(i+1)%4]})).collect();
    let profile = json!({"frame":Plane::xy(),"outer":outer,"holes":[[{
        "kind":"arc","center":[2.,2.],"radius":0.5,"start_angle":0.,"sweep_angle":std::f64::consts::TAU
    }]]});
    for (i, cmd) in [
        json!({"type":"planar_srf","id":"panel","profile":profile}),
        line("cross-hole", Vec3::new(0.5, 2., 2.), Vec3::new(3.5, 2., 2.)),
        line("tangent", Vec3::new(0.5, 2.5, 2.), Vec3::new(3.5, 2.5, 2.)),
        line("miss", Vec3::new(0.5, 5., 2.), Vec3::new(3.5, 5., 2.)),
        json!({"type":"circle","id":"cross-arc-trim","radius":0.4,
            "placement":Plane { origin:Vec3::new(1.4,2.,2.),..Plane::xy() }}),
        json!({"type":"circle","id":"on-arc-trim","radius":0.5,
            "placement":Plane { origin:Vec3::new(2.,2.,2.),..Plane::xy() }}),
    ].into_iter().enumerate() {
        let reply = exec(&mut reg, doc, i as u64, cmd);
        assert_eq!(reply["revision"], i + 1, "{reply}");
    }
    let rev = 6;
    let before = checkpoint(&mut reg, doc, rev);
    let s = KernelSessionV2::import_checkpoint_json("trim", &before).unwrap();
    let face = &s.body(&EntityIdV2("panel".into())).unwrap().faces[0].id.0;
    let req = |source: &str| json!({"type":"project_curve","bodyId":"answer","profile":source,
        "target":{"body":"panel","face":face},"direction":Vec3::unit_z()});
    let along = prepare(&mut reg, doc, rev, req("tangent"));
    assert_eq!(along["ok"], true, "{along}");
    assert_positions(positions(&along["result"]["command"]), [Vec3::new(0.5,2.5,0.),Vec3::new(3.5,2.5,0.)]);
    let boundary = prepare(&mut reg, doc, rev, req("on-arc-trim"));
    assert_eq!(boundary["ok"], true, "{boundary}");
    let boundary = rational(&boundary["result"]["command"]);
    for i in 0..=64 {
        let p = boundary.evaluate(i as f64 / 64.);
        assert!((p.distance(Vec3::new(2., 2., 0.)) - 0.5).abs() < 1e-9);
    }
    let mut wrong_face = req("tangent");
    wrong_face["target"]["face"] = json!("not-a-face");
    let mut parallel = req("tangent");
    parallel["direction"] = json!(Vec3::unit_x());
    for bad in [req("cross-hole"), req("miss"), req("cross-arc-trim"), wrong_face, parallel,
        json!({"type":"pull_curve","bodyId":"answer","profile":"cross-hole","target":{"body":"panel","face":face}})] {
        let result = prepare(&mut reg, doc, rev, bad);
        assert_eq!(result["error"]["code"], "surfaceFeatureRejected", "{result}");
        assert_eq!(checkpoint(&mut reg, doc, rev), before);
    }
}

#[test]
fn line_projection_batch_keeps_disjoint_trim_spans_in_source_order_and_one_undo() {
    let uuid = |n: u32| format!("00000000-0000-0000-0000-{n:012x}");
    let layer = |n| json!({"id":uuid(n),"name":format!("Layer {n}"),"parent":null,"material":null,
        "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,
        "visible":true,"locked":false,"expanded":true});
    let document = |kind: &str, edit| json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}});
    let outer = [[0., 0.], [4., 0.], [4., 4.], [0., 4.]];
    let boundary: Vec<_> = (0..4).map(|i| json!({"kind":"line","start":outer[i],"end":outer[(i+1)%4]})).collect();
    let profile = json!({"frame":Plane::xy(),"outer":boundary,"holes":[[{
        "kind":"arc","center":[2.,2.],"radius":0.5,"start_angle":0.,"sweep_angle":std::f64::consts::TAU
    }]]});
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "multi-projected";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    for (i, edit) in [
        document("initialize", layer(10)),
        document("layer", json!([{"kind":"create","layer":layer(20)}])),
        document("create_on_layer_batch", json!({"layer":uuid(10),"objects":[
            {"object_id":uuid(11),"geometry":{"type":"planar_srf","id":"panel","profile":profile}},
            {"object_id":uuid(12),"geometry":line("source", Vec3::new(3.5,2.,2.), Vec3::new(0.5,2.,2.))}
        ]})),
    ].into_iter().enumerate() {
        let result = exec(&mut reg, doc, i as u64, edit);
        assert_eq!(result["revision"], i + 1, "{result}");
    }
    let rev = 3;
    let before = checkpoint(&mut reg, doc, rev);
    let original = KernelSessionV2::import_checkpoint_json("source-multi-projection", &before).unwrap();
    let face = &original.body(&EntityIdV2("panel".into())).unwrap().faces[0].id.0;
    let project = json!({"type":"project_curve","bodyId":"projected","profile":"source",
        "target":{"body":"panel","face":face},"direction":Vec3::unit_z()});
    let legacy = prepare(&mut reg, doc, rev, project.clone());
    assert_eq!(legacy["error"]["code"], "surfaceFeatureRejected", "{legacy}");
    let mut insufficient = project.clone();
    insufficient["batch"] = json!({"layer":uuid(20),"objectIds":[uuid(21)]});
    let no = prepare(&mut reg, doc, rev, insufficient);
    assert_eq!(no["error"]["code"], "surfaceFeatureRejected", "{no}");
    assert!(no["error"]["message"].as_str().unwrap().contains("at least 2"), "{no}");
    let batch = json!({"layer":uuid(20),"objectIds":[uuid(21),uuid(22),uuid(23)]});
    let mut project = project;
    project["batch"] = batch.clone();
    let prepared = prepare(&mut reg, doc, rev, project);
    assert_eq!(prepared["ok"], true, "{prepared}");
    let cmd = &prepared["result"]["command"];
    let pull = prepare(&mut reg, doc, rev, json!({"type":"pull_curve","bodyId":"projected","profile":"source",
        "target":{"body":"panel","face":face},"batch":batch}));
    assert_eq!(pull["ok"], true, "{pull}");
    assert_eq!(pull["result"]["command"], *cmd);
    assert_eq!(cmd["edit"]["kind"], "create_on_layer_batch");
    assert_eq!(cmd["edit"]["edit"]["layer"], uuid(20));
    let objects = cmd["edit"]["edit"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 2, "the unused third ID must not create a row");
    let output_ids = ["projected:1", "projected:2"];
    let endpoints = [
        [Vec3::new(3.5,2.,0.), Vec3::new(2.5,2.,0.)],
        [Vec3::new(1.5,2.,0.), Vec3::new(0.5,2.,0.)],
    ];
    for (i, object) in objects.iter().enumerate() {
        assert_eq!(object["object_id"], uuid(21 + i as u32));
        assert_eq!(object["geometry"]["id"], output_ids[i]);
        assert_positions(positions(&object["geometry"]), endpoints[i]);
    }
    let mut repeated_id = cmd.clone();
    repeated_id["edit"]["edit"]["objects"][1]["object_id"] = json!(uuid(21));
    assert_eq!(exec(&mut reg, doc, rev, repeated_id)["ok"], false);
    assert_eq!(checkpoint(&mut reg, doc, rev), before);

    let draft = exec(&mut reg, doc, rev, json!({"type":"preview","owner":"multi-projection",
        "base_revision":rev,"edit":cmd}));
    assert_eq!(draft["ok"], true, "{draft}");
    let lease = &draft["result"]["reply"]["output"]["lease"];
    let shown = call(&mut reg, doc, "read", json!({"expectedRevision":rev,"previewLease":lease,
        "entityIds":output_ids,"chordTolerance":0.001}));
    let views = shown["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(), 2, "{shown}");
    for (i, row) in views.iter().enumerate() {
        assert_eq!(row["display"]["status"], "ready", "{row}");
        assert_eq!(row["entityId"], output_ids[i]);
    }
    assert_eq!(checkpoint(&mut reg, doc, rev), before);
    let commit = exec(&mut reg, doc, rev, json!({"type":"commit_preview","lease":lease}));
    assert_eq!(commit["revision"], rev + 1, "{commit}");
    let after = checkpoint(&mut reg, doc, rev + 1);
    let committed = KernelSessionV2::import_checkpoint_json("committed-projection", &after).unwrap();
    for i in 0..2 {
        let binding = committed.document_graph().unwrap().objects.iter()
            .find(|row| row.id.0 == uuid(21 + i)).unwrap();
        assert_eq!(binding.layer.0, uuid(20));
    }

    let cold = "multi-projected-cold";
    assert_eq!(call(&mut reg, cold, "stage_open", json!({"archive":after}))["revision"], rev + 1);
    assert_eq!(exec(&mut reg, cold, rev + 1, json!({"type":"undo"}))["revision"], rev + 2);
    let undone = KernelSessionV2::import_checkpoint_json("undo-projected", &checkpoint(&mut reg, cold, rev + 2)).unwrap();
    assert_eq!(undone.document_graph(), original.document_graph());
    for name in output_ids {
        assert!(undone.entity(&EntityIdV2(name.into())).is_none());
    }
    assert_eq!(exec(&mut reg, cold, rev + 2, json!({"type":"redo"}))["revision"], rev + 3);
    let redone = KernelSessionV2::import_checkpoint_json("redo-projected", &checkpoint(&mut reg, cold, rev + 3)).unwrap();
    assert_eq!(redone.document_graph(), committed.document_graph());
    for name in output_ids {
        let id = EntityIdV2(name.into());
        assert_eq!(redone.entity(&id), committed.entity(&id));
    }
}

#[test]
fn oblique_projection_preserves_the_rational_conic_and_the_arc_phase() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-conic";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let source = Plane {
        origin: Vec3::new(4., 3., 7.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::new(0., 0.6, 0.8),
        normal: Vec3::new(0., -0.8, 0.6),
    };
    let (low, high) = (-0.45_f64, 1.7_f64);
    for (i, cmd) in [
        json!({"type":"box","id":"panel","placement":Plane::xy(),"width":8.,"depth":6.,"height":4.}),
        json!({"type":"circle","id":"circle","radius":1.25,"placement":source}),
        json!({"type":"arc","id":"arc","radius":1.25,"placement":source,"angles":{"min":low,"max":high}}),
    ].into_iter().enumerate() {
        let result = exec(&mut reg, doc, i as u64, cmd);
        assert_eq!(result["revision"], i + 1, "{result}");
    }
    let rev = 3;
    let before = checkpoint(&mut reg, doc, rev);
    let state = KernelSessionV2::import_checkpoint_json("project-conic", &before).unwrap();
    let face = &state.body(&EntityIdV2("panel".into())).unwrap().faces.iter().find(|f|
        matches!(f.surface, Surface3D::Plane { frame } if frame.origin.z == 4. && frame.normal.z == 1.)
    ).unwrap().id.0;
    for (profile, pull) in [("circle", false), ("arc", false), ("arc", true)] {
        let feature = if pull {
            json!({"type":"pull_curve","bodyId":"out","profile":profile,"target":{"body":"panel","face":face}})
        } else {
            json!({"type":"project_curve","bodyId":"out","profile":profile,
                "target":{"body":"panel","face":face},"direction":Vec3::new(0.2,0.1,-1.)})
        };
        let prepared = prepare(&mut reg, doc, rev, feature);
        assert_eq!(prepared["ok"], true, "{prepared}");
        let cmd = &prepared["result"]["command"];
        let projected = rational(cmd);
        assert_eq!(projected.degree, 2);
        assert_eq!(projected.closed, profile == "circle");
        let (c, y) = if pull {
            (Vec3::new(4.,3.,4.), Vec3::new(0.,0.75,0.))
        } else {
            (Vec3::new(4.6,3.3,4.), Vec3::new(0.2,0.85,0.))
        };
        let (lo, hi) = projected.domain();
        for j in 0..=128 {
            let p = projected.evaluate(lo + (hi-lo) * j as f64 / 128.);
            let s = (p.y - c.y) / y.y;
            let x = (p.x - c.x - s*y.x) / 1.25;
            assert!((x*x + s*s - 1.).abs() < 1e-10, "{p:?}");
            assert!((p.z - c.z).abs() < 1e-10);
        }
        if profile == "arc" {
            let at = |t:f64| c + Vec3::unit_x() * (1.25 * t.cos()) + y*t.sin();
            assert_positions([projected.evaluate(lo), projected.evaluate(hi)], [at(low), at(high)]);
        } else {
            assert_eq!(projected.evaluate(lo), projected.evaluate(hi));
        }
        assert_eq!(checkpoint(&mut reg, doc, rev), before);
    }
}

#[test]
fn projected_noncardinal_arc_keeps_canonical_poles_in_raw_history_and_prepare_replay() {
    let frame = Plane::xy();
    let boundary = [[-3.,-3.],[3.,-3.],[3.,3.],[-3.,3.]];
    let outer: Vec<_> = (0..4).map(|i| json!({"kind":"line","start":boundary[i],"end":boundary[(i+1)%4]})).collect();
    let start = f64::from_bits(0x3fea23574d659f8a);
    let end = start + 2.;
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-arc-bits";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"],true);
    for (i,command) in [
        json!({"type":"planar_srf","id":"panel","profile":{"frame":frame,"outer":outer,"holes":[]}}),
        json!({"type":"arc","id":"arc","placement":Plane { origin:Vec3::unit_z(),..frame },
            "radius":1.,"angles":{"min":start,"max":end}}),
        json!({"type":"box","id":"tiny-panel","placement":Plane { origin:Vec3::new(999999.,-1.,0.),..frame },
            "width":2.,"depth":2.,"height":1.}),
        json!({"type":"arc","id":"tiny","placement":Plane { origin:Vec3::new(0.,0.,2.),..frame },
            "radius":1000000.,"angles":{"min":0.,"max":1e-14}}),
    ].into_iter().enumerate() {
        let result = exec(&mut reg, doc, i as u64, command);
        assert_eq!(result["revision"],i+1,"{result}");
    }
    let rev = 4;
    let before = checkpoint(&mut reg, doc, rev);
    let state = KernelSessionV2::import_checkpoint_json("arc-bit-source", &before).unwrap();
    let face = &state.body(&EntityIdV2("panel".into())).unwrap().faces[0].id.0;
    let feature = |out, kind| {
        let mut request = json!({"type":kind,"bodyId":out,"profile":"arc","target":{"body":"panel","face":face}});
        if kind == "project_curve" { request["direction"] = json!(Vec3::unit_z()); }
        request
    };
    let projected = prepare(&mut reg, doc, rev, feature("projected","project_curve"));
    assert_eq!(projected["ok"],true,"{projected}");
    let command = &projected["result"]["command"];
    let pulled = prepare(&mut reg, doc, rev, feature("pulled","pull_curve"));
    assert_eq!(pulled["ok"],true,"{pulled}");
    let mut expected_pull = command.clone();
    expected_pull["id"] = json!("pulled");
    assert_eq!(pulled["result"]["command"],expected_pull);
    let spline = rational(command);
    let p = spline.start_point();
    assert_eq!(p.x.to_bits(),0x3fe5e7cf55112013);
    assert_eq!(p.y.to_bits(),0x3fe753b603d2b816);
    assert_eq!(spline.knots,vec![0.,0.,0.,0.5,0.5,1.,1.,1.]);
    assert_eq!(spline.control_points.len(),5);
    let expected_weight = ((end-start)*0.25).cos();
    for i in [1,3] { assert!((spline.control_points[i].weight-expected_weight).abs() < 1e-15); }
    for k in 0..=64 {
        let p = spline.evaluate(f64::from(k)/64.);
        assert!((p.dot(p)-1.).abs() < 1e-12 && p.z == 0.);
    }
    assert_positions([spline.start_point(),spline.end_point()],
        [Vec3::new(start.cos(),start.sin(),0.),Vec3::new(end.cos(),end.sin(),0.)]);
    let tiny_face = &state.body(&EntityIdV2("tiny-panel".into())).unwrap().faces.iter().find(|f|
        matches!(f.surface,Surface3D::Plane { frame } if frame.origin.z == 1. && frame.normal.z == 1.)
    ).unwrap().id.0;
    let tiny = prepare(&mut reg, doc, rev, json!({"type":"pull_curve","bodyId":"tiny-result",
        "profile":"tiny","target":{"body":"tiny-panel","face":tiny_face}}));
    assert_eq!(tiny["ok"],true,"{tiny}");
    let tiny = rational(&tiny["result"]["command"]);
    assert_eq!(tiny.control_points.len(),3);
    assert_positions([tiny.start_point(),tiny.end_point()],
        [Vec3::new(1e6,0.,1.),Vec3::new(1e6,1e-8,1.)]);
    assert!(tiny.end_point().y - tiny.start_point().y > 9e-9);
    assert_eq!(checkpoint(&mut reg, doc, rev),before);

    // A previously authored raw projected curve with the old WASM bit is
    // accepted and stored verbatim, not regenerated by the new prepare.
    let mut prior = command.clone();
    prior["id"] = json!("prior");
    prior["controls"][0][0] = json!(f64::from_bits(0x3fe5e7cf55112014));
    assert_eq!(exec(&mut reg, doc, rev, prior)["revision"],rev+1);
    assert_eq!(exec(&mut reg, doc, rev+1, command.clone())["revision"],rev+2);
    let archive = checkpoint(&mut reg, doc, rev+2);
    let cold = "project-arc-bits-cold";
    assert_eq!(call(&mut reg, cold, "stage_open", json!({"archive":archive}))["revision"],rev+2);
    assert_eq!(checkpoint(&mut reg, cold, rev+2),archive);
    let snapshots: Value = serde_json::from_str(&archive).unwrap();
    for (id,bits) in [("prior",0x3fe5e7cf55112014),("projected",0x3fe5e7cf55112013)] {
        let row = snapshots["snapshots"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap();
        assert_eq!(row["controls"][0][0].as_f64().unwrap().to_bits(),bits);
    }
    let replayed = prepare(&mut reg, cold, rev+2, feature("replayed","project_curve"));
    let mut expected = command.clone();
    expected["id"] = json!("replayed");
    assert_eq!(replayed["result"]["command"],expected);
}

#[test]
fn authored_ellipse_projects_and_pulls_without_fitting_or_a_control_hull_gate() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "authored-project-ellipse";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    for (i, (id, width)) in [("panel", 3.5), ("narrow", 3.2)].into_iter().enumerate() {
        let result = exec(&mut reg, doc, i as u64, json!({"type":"box","id":id,
            "placement":Plane::xy(),"width":width,"depth":3.5,"height":1.}));
        assert_eq!(result["revision"], i + 1, "{result}");
    }
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let ellipse_frame = Plane {
        origin: Vec3::new(1.75, 1.75, 2.),
        x_axis: Vec3::new(q, q, 0.),
        y_axis: Vec3::new(-q, q, 0.),
        normal: Vec3::unit_z(),
    };
    let ellipse = prepare(&mut reg, doc, 2, json!({"type":"ellipse","bodyId":"ellipse",
        "frame":ellipse_frame,"radiusX":2.,"radiusY":1.}));
    assert_eq!(ellipse["ok"], true, "{ellipse}");
    let source_cmd = &ellipse["result"]["command"];
    let source = rational(source_cmd);
    assert_eq!(exec(&mut reg, doc, 2, source_cmd.clone())["revision"], 3);
    // A spline can have the exact same rational basis and still not have an
    // affine conic control net. This variant is genuinely edited geometry.
    let mut edited = source_cmd.clone();
    edited["id"] = json!("edited-spline");
    edited["controls"][1][0] = json!(edited["controls"][1][0].as_f64().unwrap() + 0.05);
    let edited_source = rational(&edited);
    assert_eq!(exec(&mut reg, doc, 3, edited)["revision"], 4);

    let before = checkpoint(&mut reg, doc, 4);
    let state = KernelSessionV2::import_checkpoint_json("ellipse-source", &before).unwrap();
    let face = |body: &str| {
        state.body(&EntityIdV2(body.into())).unwrap().faces.iter().find(|f|
            matches!(f.surface, Surface3D::Plane { frame } if frame.origin.z == 0. && frame.normal.z == -1.)
        ).unwrap().id.0.clone()
    };
    let request = |kind: &str, out: &str, profile: &str, body: &str| {
        let mut feature = json!({"type":kind,"bodyId":out,"profile":profile,
            "target":{"body":body,"face":face(body)}});
        if kind == "project_curve" {
            feature["direction"] = json!(Vec3::new(0.025,-0.025,-1.));
        }
        feature
    };
    let yes = prepare(&mut reg, doc, 4, request("pull_curve","projected-edited-spline","edited-spline","panel"));
    assert_eq!(yes["ok"], true, "{yes}");
    let preserved = rational(&yes["result"]["command"]);
    for i in 0..=64 {
        let t = i as f64 / 64.;
        let p = edited_source.evaluate(t);
        assert!(preserved.evaluate(t).distance(Vec3::new(p.x,p.y,0.)) < 1e-9);
    }
    let no = prepare(&mut reg, doc, 4, request("pull_curve","does-not-fit","ellipse","narrow"));
    assert_eq!(no["error"]["code"], "surfaceFeatureRejected", "{no}");
    assert_eq!(checkpoint(&mut reg, doc, 4), before);
    for (rev, kind, out, ray) in [
        (4, "project_curve", "projected-ellipse", Vec3::new(0.025,-0.025,-1.)),
        (5, "pull_curve", "pulled-ellipse", Vec3::new(0.,0.,-1.)),
    ] {
        let frozen = checkpoint(&mut reg, doc, rev);
        let ready = prepare(&mut reg, doc, rev, request(kind, out, "ellipse", "panel"));
        assert_eq!(ready["ok"], true, "{ready}");
        assert_eq!(checkpoint(&mut reg, doc, rev), frozen);
        let command = &ready["result"]["command"];
        let actual = rational(command);
        assert_eq!((actual.degree, actual.closed), (source.degree, source.closed));
        assert_eq!(actual.knots, source.knots);
        assert!(actual.control_points.iter().zip(&source.control_points).all(|(a,b)| a.weight==b.weight));
        assert!(actual.control_points.iter().any(|p| p.pos.x > 3.5 || p.pos.y > 3.5));
        for i in 0..=256 {
            let t = i as f64 / 256.;
            let p = source.evaluate(t);
            let answer = actual.evaluate(t);
            assert!(answer.distance(p + ray * p.z) < 1e-9, "{answer:?} at {t}");
            assert!((0.0..=3.5).contains(&answer.x) && (0.0..=3.5).contains(&answer.y));
        }
        assert_eq!(exec(&mut reg, doc, rev, command.clone())["revision"], rev + 1);
        let read = call(&mut reg, doc, "read", json!({"expectedRevision":rev+1,"chordTolerance":0.001}));
        let view = read["result"]["views"].as_array().unwrap().iter()
            .find(|row| row["entityId"] == out).unwrap();
        assert_eq!(view["display"]["status"], "ready", "{view}");
    }
    let cold = KernelSessionV2::import_checkpoint_json("ellipse-result", &checkpoint(&mut reg, doc, 6)).unwrap();
    let id = |s: &str| EntityIdV2(s.into());
    assert_eq!(cold.entity(&id("ellipse")), state.entity(&id("ellipse")));
    assert!(cold.entity(&id("projected-ellipse")).is_some());
    assert!(cold.entity(&id("pulled-ellipse")).is_some());
}

#[test]
fn finite_line_trim_certifies_the_whole_rational_curve_not_its_control_polygon() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-weighted-control-hull";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let panel = json!({"type":"box","id":"panel","placement":Plane::xy(),"width":4.2,"depth":1.8,"height":1.});
    assert_eq!(exec(&mut reg, doc, 0, panel)["revision"], 1);
    let mut src = json!({"type":"nurbs_curve","id":"weighted","degree":3,"closed":false,
        "knots":[2.,2.,2.,2.,5.,5.,5.,5.],
        "controls":[[0.2,0.,2.,1.],[1.2,4.,2.,0.25],[2.2,4.,2.,0.25],[3.8,0.,2.,1.]]});
    // Introduce a nonuniform interior knot without changing the analytic
    // max height 12/7 of the independently authored weighted cubic.
    let refined = rational(&src).insert_knot(3.7).unwrap();
    src["knots"] = json!(refined.knots);
    src["controls"] = json!(refined.control_points.iter()
        .map(|p| [p.pos.x,p.pos.y,p.pos.z,p.weight]).collect::<Vec<_>>());
    assert_eq!(exec(&mut reg, doc, 1, src.clone())["revision"], 2);
    let state = KernelSessionV2::import_checkpoint_json("weighted-source", &checkpoint(&mut reg, doc, 2)).unwrap();
    let face = &state.body(&EntityIdV2("panel".into())).unwrap().faces.iter().find(|f|
        matches!(f.surface, Surface3D::Plane { frame } if frame.normal.z == -1.)
    ).unwrap().id.0;
    let ray = Vec3::new(0.025,0.025,-1.);
    let reply = prepare(&mut reg, doc, 2, json!({"type":"project_curve","bodyId":"projected",
        "profile":"weighted","target":{"body":"panel","face":face},"direction":ray}));
    assert_eq!(reply["ok"], true, "{reply}");
    let command = &reply["result"]["command"];
    let projected = rational(command);
    let original = rational(&src);
    assert_eq!((projected.degree, projected.closed), (original.degree, original.closed));
    assert_eq!(projected.knots, original.knots);
    assert!(projected.control_points.iter().zip(&original.control_points).all(|(a,b)| a.weight == b.weight));
    assert!(projected.control_points.iter().any(|p| p.pos.y > 1.8));
    for i in 0..=256 {
        let t = 2. + 3. * i as f64 / 256.;
        let p = original.evaluate(t);
        let q = projected.evaluate(t);
        assert!(q.distance(p + ray * p.z) < 1e-9);
        assert!((0.0..=1.8).contains(&q.y));
    }
    assert_eq!(exec(&mut reg, doc, 2, command.clone())["revision"], 3);
    let views = call(&mut reg, doc, "read", json!({"expectedRevision":3,"chordTolerance":0.001}));
    let row = views["result"]["views"].as_array().unwrap().iter()
        .find(|r| r["entityId"] == "projected").unwrap();
    assert_eq!(row["display"]["status"], "ready", "{row}");
}

#[test]
fn rational_trim_crossings_keep_non_dyadic_parameters_and_do_not_split_a_touch() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-rational-crossings";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let ring = |a: f64, b: f64| {
        let xy = [[a,a],[b,a],[b,b],[a,b]];
        (0..4).map(|i| json!({"kind":"line","start":xy[i],"end":xy[(i+1)%4]})).collect::<Vec<_>>()
    };
    let spline = |id: &str, controls| json!({"type":"nurbs_curve","id":id,"degree":2,
        "closed":false,"knots":[0.,0.,0.,1.,1.,1.],"controls":controls});
    let crossing = spline("crossing", [[0.,2.,2.,1.],[2.,2.25,2.,2.],[4.,2.,2.,1.]]);
    let tangent = spline("tangent", [[1.,2.75,2.,1.],[2.,2.25,2.,1.],[3.,2.75,2.,1.]]);
    let dip = spline("dip", [[1.,2.74999,2.,1.],[2.,2.24999,2.,1.],[3.,2.74999,2.,1.]]);
    let layer = "00000000-0000-0000-0000-000000000099";
    for (i, command) in [
        json!({"type":"planar_srf","id":"panel","profile":{"frame":Plane::xy(),"outer":ring(0.,4.),
            "holes":[ring(1.5,2.5)]}}),
        crossing.clone(), tangent.clone(), dip.clone(),
        json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"projection","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true
        }}}),
    ].into_iter().enumerate() {
        let reply = exec(&mut reg, doc, i as u64, command);
        assert_eq!(reply["revision"], i + 1, "{reply}");
    }
    let rev = 5;
    let before = checkpoint(&mut reg, doc, rev);
    let state = KernelSessionV2::import_checkpoint_json("rational-clip", &before).unwrap();
    let face = &state.body(&EntityIdV2("panel".into())).unwrap().faces[0].id.0;
    let project = |source: &str, id: &str| json!({"type":"project_curve","bodyId":id,
        "profile":source,"target":{"body":"panel","face":face},"direction":Vec3::unit_z()});
    let touch = prepare(&mut reg, doc, rev, project("tangent","touch"));
    assert_eq!(touch["ok"], true, "{touch}");
    assert_eq!(rational(&touch["result"]["command"]).domain(), (0., 1.));
    let mut crossing_edit = None;
    for (profile, raw, expect) in [
        ("crossing", crossing, [(5.-19_f64.sqrt())/2., (19_f64.sqrt()-3.)/2.]),
        ("dip", dip, [0.5-1e-5_f64.sqrt(), 0.5+1e-5_f64.sqrt()]),
    ] {
        let mut feature = project(profile, profile);
        feature["bodyId"] = json!(format!("out-{profile}"));
        feature["batch"] = json!({"layer":layer,"objectIds":[
            "00000000-0000-0000-0000-000000000091","00000000-0000-0000-0000-000000000092"
        ]});
        let reply = prepare(&mut reg, doc, rev, feature);
        assert_eq!(reply["ok"], true, "{reply}");
        if profile == "crossing" {
            crossing_edit = Some(reply["result"]["command"].clone());
        }
        let records = reply["result"]["command"]["edit"]["edit"]["objects"].as_array().unwrap();
        assert_eq!(records.len(), 2, "{reply}");
        let left = rational(&records[0]["geometry"]);
        let right = rational(&records[1]["geometry"]);
        assert_eq!((left.domain().0,right.domain().1),(0.,1.));
        let original = rational(&raw);
        let plane_point = |t| {
            let p = original.evaluate(t);
            Vec3::new(p.x,p.y,0.)
        };
        for (actual, root) in [(left.end_point(), expect[0]), (right.start_point(), expect[1])] {
            assert!(actual.distance(plane_point(root)) < 1e-9, "{actual:?} at root {root}");
        }
        for curve in [left, right] {
            let (a,b) = curve.domain();
            assert_eq!(curve.degree, 2);
            for i in 0..=64 {
                let t = a + (b-a) * i as f64 / 64.;
                assert!(curve.evaluate(t).distance(plane_point(t)) < 1e-9);
            }
        }
    }
    assert_eq!(checkpoint(&mut reg, doc, rev), before);
    let draft = exec(&mut reg, doc, rev, json!({"type":"preview","owner":"rational-clip",
        "base_revision":rev,"edit":crossing_edit.unwrap()}));
    assert_eq!(draft["ok"], true, "{draft}");
    let lease = &draft["result"]["reply"]["output"]["lease"];
    let shown = call(&mut reg, doc, "read", json!({"expectedRevision":rev,"previewLease":lease,
        "entityIds":["out-crossing:1","out-crossing:2"],"chordTolerance":0.001}));
    let views = shown["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(), 2, "{shown}");
    assert!(views.iter().all(|v| v["display"]["status"] == "ready"));
    assert_eq!(checkpoint(&mut reg, doc, rev), before);
    assert_eq!(exec(&mut reg, doc, rev, json!({"type":"commit_preview","lease":lease}))["revision"], rev + 1);
    assert_eq!(exec(&mut reg, doc, rev + 1, json!({"type":"undo"}))["revision"], rev + 2);
    let undone = KernelSessionV2::import_checkpoint_json("undo-rational-clip",
        &checkpoint(&mut reg, doc, rev + 2)).unwrap();
    assert_eq!(undone.document_graph(), state.document_graph());
    assert!(undone.entity(&EntityIdV2("out-crossing:1".into())).is_none());
    assert!(undone.entity(&EntityIdV2("out-crossing:2".into())).is_none());
}

#[test]
fn rational_projection_respects_circular_hole_crossings_tangency_and_finite_arcs() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-rational-arc-trim";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let vertices = [[0.,0.],[4.,0.],[4.,4.],[0.,4.]];
    let outer = (0..4).map(|i| json!({"kind":"line","start":vertices[i],"end":vertices[(i+1)%4]}))
        .collect::<Vec<_>>();
    let arc = |sweep| json!({"kind":"arc","center":[2.,2.],"radius":0.5,"start_angle":0.,"sweep_angle":sweep});
    let panel = |id: &str, trim| json!({"type":"planar_srf","id":id,
        "profile":{"frame":Plane::xy(),"outer":outer,"holes":[trim]}});
    let spline = |id: &str, controls| json!({"type":"nurbs_curve","id":id,"degree":2,
        "knots":[0.,0.,0.,1.,1.,1.],"closed":false,"controls":controls});
    let curved = spline("crossing", [[0.,2.,2.,1.],[2.,2.25,2.,2.],[4.,2.,2.,1.]]);
    let touch = spline("tangent", [[1.,2.75,2.,1.],[2.,2.25,2.,1.],[3.,2.75,2.,1.]]);
    let eps = 1e-5_f64;
    let dip = spline("dip", [[1.,2.75-eps,2.,1.],[2.,2.25-eps,2.,1.],[3.,2.75-eps,2.,1.]]);
    let finite = spline("under-arc", [[0.5,1.7,2.,1.],[2.,1.75,2.,1.],[3.5,1.7,2.,1.]]);
    let overlap = spline("shares-arc", [[2.5,2.,2.,1.],[2.5,2.5,2.,std::f64::consts::FRAC_1_SQRT_2],[2.,2.5,2.,1.]]);
    let layer = "00000000-0000-0000-0000-000000000068";
    for (i, command) in [
        panel("round", json!([arc(std::f64::consts::TAU)])),
        panel("half", json!([arc(std::f64::consts::PI),{"kind":"line","start":[1.5,2.],"end":[2.5,2.]}])),
        curved.clone(), touch.clone(), dip.clone(), finite.clone(), overlap.clone(),
        json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":layer,"name":"projected arcs","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true
        }}}),
    ].into_iter().enumerate() {
        let result = exec(&mut reg, doc, i as u64, command);
        assert_eq!(result["revision"], i + 1, "{result}");
    }
    let rev = 8;
    let frozen = checkpoint(&mut reg, doc, rev);
    let state = KernelSessionV2::import_checkpoint_json("arc-trims", &frozen).unwrap();
    let request = |source: &str, body: &str| {
        let b = state.body(&EntityIdV2(body.into())).unwrap();
        json!({"type":"project_curve","bodyId":format!("out-{source}"),"profile":source,
            "target":{"body":body,"face":b.faces[0].id.0},"direction":Vec3::unit_z()})
    };
    for (id, body, raw) in [("tangent","round",touch), ("under-arc","half",finite), ("shares-arc","round",overlap)] {
        let ready = prepare(&mut reg, doc, rev, request(id,body));
        assert_eq!(ready["ok"], true, "{ready}");
        let spline = rational(&ready["result"]["command"]);
        let source = rational(&raw);
        assert_eq!(spline.knots, source.knots);
        assert_eq!(spline.control_points.len(), source.control_points.len());
        for (p,q) in spline.control_points.iter().zip(&source.control_points) {
            assert_eq!(p.weight, q.weight);
            assert!(p.pos.distance(Vec3::new(q.pos.x,q.pos.y,0.)) < 1e-9);
        }
    }

    // For the weighted source, W=1+2t(1-t), X-2W=4t-2 and
    // Y-2W=t(1-t), giving the exact implicit circle numerator 17(t-.5)^2-.5.
    let crossing = 1. / 34_f64.sqrt();
    let k = 5. - 2. * eps;
    let c = eps*eps-eps;
    let shallow = ((-2. * c)/(k+(k*k-4.*c).sqrt())).sqrt();
    let mut arc_clip = None;
    for (id, raw, offset) in [("crossing",curved,crossing), ("dip",dip,shallow)] {
        let mut feature = request(id,"round");
        feature["batch"] = json!({"layer":layer,"objectIds":[
            "00000000-0000-0000-0000-000000000069","00000000-0000-0000-0000-000000000070"
        ]});
        let ready = prepare(&mut reg, doc, rev, feature);
        assert_eq!(ready["ok"], true, "{ready}");
        if id == "crossing" {
            arc_clip = Some(ready["result"]["command"].clone());
        }
        let rows = ready["result"]["command"]["edit"]["edit"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{ready}");
        let original = rational(&raw);
        for (i, row) in rows.iter().enumerate() {
            let piece = rational(&row["geometry"]);
            let (a,b) = piece.domain();
            let event = if i == 0 { b } else { a };
            let reference = original.evaluate(if i==0 {0.5-offset} else {0.5+offset});
            assert!(piece.evaluate(event).distance(Vec3::new(reference.x,reference.y,0.)) < 1e-9);
            for j in 0..=64 {
                let t = a+(b-a)*j as f64/64.;
                let q = original.evaluate(t);
                assert!(piece.evaluate(t).distance(Vec3::new(q.x,q.y,0.)) < 1e-9);
            }
        }
    }
    assert_eq!(checkpoint(&mut reg, doc, rev), frozen);
    let draft = exec(&mut reg, doc, rev, json!({"type":"preview","owner":"circular-trim",
        "base_revision":rev,"edit":arc_clip.unwrap()}));
    assert_eq!(draft["ok"], true, "{draft}");
    let lease = &draft["result"]["reply"]["output"]["lease"];
    let shown = call(&mut reg, doc, "read", json!({"expectedRevision":rev,"previewLease":lease,
        "entityIds":["out-crossing:1","out-crossing:2"],"chordTolerance":0.001}));
    let views = shown["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(), 2, "{shown}");
    assert!(views.iter().all(|v| v["display"]["status"] == "ready"));
    assert_eq!(checkpoint(&mut reg, doc, rev), frozen);
    assert_eq!(exec(&mut reg, doc, rev, json!({"type":"commit_preview","lease":lease}))["revision"], rev+1);
    assert_eq!(exec(&mut reg, doc, rev+1, json!({"type":"undo"}))["revision"], rev+2);
    let after_undo = KernelSessionV2::import_checkpoint_json("undo-circular-clip",
        &checkpoint(&mut reg, doc, rev+2)).unwrap();
    assert_eq!(after_undo.document_graph(), state.document_graph());
    assert!(after_undo.entity(&EntityIdV2("out-crossing:1".into())).is_none());
    assert!(after_undo.entity(&EntityIdV2("out-crossing:2".into())).is_none());
}

#[test]
fn whole_rational_projection_inside_a_disk_keeps_poles_outside_its_trim() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-rational-disk";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let disk = json!({"type":"planar_srf","id":"disk","profile":{"frame":Plane::xy(),"outer":[
        {"kind":"arc","center":[0.,0.],"radius":2.,"start_angle":0.,"sweep_angle":std::f64::consts::TAU}
    ],"holes":[]}});
    assert_eq!(exec(&mut reg, doc, 0, disk)["revision"], 1);
    let source = json!({"type":"nurbs_curve","id":"weighted","degree":3,"closed":false,
        "knots":[2.,2.,2.,2.,5.,5.,5.,5.],
        "controls":[[-0.4,0.,2.,1.],[-0.1,4.,2.,0.25],[0.1,4.,2.,0.25],[0.4,0.,2.,1.]]});
    assert_eq!(exec(&mut reg, doc, 1, source.clone())["revision"], 2);
    let state = KernelSessionV2::import_checkpoint_json("disk-projection", &checkpoint(&mut reg, doc, 2)).unwrap();
    let face = &state.body(&EntityIdV2("disk".into())).unwrap().faces[0].id.0;
    let ray = Vec3::new(0.0125,0.0125,-1.);
    let prepared = prepare(&mut reg, doc, 2, json!({"type":"project_curve","bodyId":"inside-disk",
        "profile":"weighted","target":{"body":"disk","face":face},"direction":ray}));
    assert_eq!(prepared["ok"], true, "{prepared}");
    let command = &prepared["result"]["command"];
    let actual = rational(command);
    let original = rational(&source);
    assert_eq!(actual.knots, original.knots);
    assert!(actual.control_points.iter().zip(&original.control_points).all(|(a,b)| a.weight==b.weight));
    assert!(actual.control_points.iter().any(|p| p.pos.length() > 2.));
    for i in 0..=128 {
        let t = 2. + 3. * i as f64 / 128.;
        let p = original.evaluate(t);
        let q = actual.evaluate(t);
        assert!(q.length() < 2.);
        assert!(q.distance(p + ray*p.z) < 1e-9);
    }
    assert_eq!(exec(&mut reg, doc, 2, command.clone())["revision"], 3);
    let shown = call(&mut reg, doc, "read", json!({"expectedRevision":3,"chordTolerance":0.001}));
    let row = shown["result"]["views"].as_array().unwrap().iter().find(|r| r["entityId"]=="inside-disk").unwrap();
    assert_eq!(row["display"]["status"], "ready", "{row}");
}

#[test]
fn rational_projection_classifies_root_free_material_and_circular_hole_winding() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-root-free-hole";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let points = [[0.,0.],[4.,0.],[4.,4.],[0.,4.]];
    let outer: Vec<_> = (0..4).map(|i| json!({"kind":"line","start":points[i],"end":points[(i+1)%4]})).collect();
    let panel = json!({"type":"planar_srf","id":"panel","profile":{"frame":Plane::xy(),
        "outer":outer,"holes":[[{"kind":"arc","center":[2.,2.],"radius":0.5,"start_angle":0.,
        "sweep_angle":std::f64::consts::TAU}]]}});
    assert_eq!(exec(&mut reg, doc, 0, panel)["revision"], 1);
    let source = |id: &str, x| json!({"type":"nurbs_curve","id":id,"degree":2,"closed":false,
        "knots":[0.,0.,0.,1.,1.,1.],"controls":[[x,2.1,2.,1.],[x+0.01,2.12,2.,1.],[x+0.025,2.14,2.,1.]]});
    for (i, (id,x)) in [("in-hole",2.), ("on-material",3.)].into_iter().enumerate() {
        assert_eq!(exec(&mut reg, doc, i as u64+1, source(id,x))["revision"], i+2);
    }
    let frozen = checkpoint(&mut reg, doc, 3);
    let model = KernelSessionV2::import_checkpoint_json("root-free-winding", &frozen).unwrap();
    let face = &model.body(&EntityIdV2("panel".into())).unwrap().faces[0].id.0;
    let request = |profile: &str| json!({"type":"project_curve","bodyId":"out","profile":profile,
        "target":{"body":"panel","face":face},"direction":Vec3::unit_z()});
    let hole = prepare(&mut reg, doc, 3, request("in-hole"));
    assert_eq!(hole["error"]["code"], "surfaceFeatureRejected", "{hole}");
    assert!(hole["error"]["message"].as_str().unwrap().contains("misses"), "{hole}");
    let material = prepare(&mut reg, doc, 3, request("on-material"));
    assert_eq!(material["ok"], true, "{material}");
    let actual = rational(&material["result"]["command"]);
    let expected = rational(&source("on-material",3.));
    assert_eq!(actual.domain(), expected.domain());
    for t in [0.,0.25,0.5,0.75,1.] {
        let p = expected.evaluate(t);
        assert!(actual.evaluate(t).distance(Vec3::new(p.x,p.y,0.)) < 1e-9);
    }
    assert_eq!(checkpoint(&mut reg, doc, 3), frozen);
}

#[test]
fn rational_trim_keeps_the_proof_at_the_representable_large_domain_parameter() {
    let mut reg = KernelDocumentRegistryV2::default();
    let doc = "project-translated-parameter";
    assert_eq!(call(&mut reg, doc, "open", json!({}))["ok"], true);
    let cut = 3.18260370346477_f64;
    let vertices = [[cut,0.],[5.,0.],[5.,2.],[cut,2.]];
    let outer: Vec<_> = (0..4).map(|i| json!({
        "kind":"line","start":vertices[i],"end":vertices[(i+1)%4]
    })).collect();
    let panel = json!({"type":"planar_srf","id":"panel","profile":{
        "frame":Plane::xy(),"outer":outer,"holes":[]
    }});
    assert_eq!(exec(&mut reg, doc, 0, panel)["revision"], 1);
    let a = (1_u64<<40) as f64;
    let b = a + (a.next_up()-a) * 11_741_994_267_f64;
    let source = json!({"type":"nurbs_curve","id":"curve","degree":1,"closed":false,
        "knots":[a,a,b,b],"controls":[[0.,1.,2.,1.],[4.,1.,2.,1.]]});
    assert_eq!(exec(&mut reg, doc, 1, source)["revision"], 2);
    let state = KernelSessionV2::import_checkpoint_json("translated-parameter", &checkpoint(&mut reg, doc, 2)).unwrap();
    let face = &state.body(&EntityIdV2("panel".into())).unwrap().faces[0].id.0;
    let ready = prepare(&mut reg, doc, 2, json!({"type":"project_curve","bodyId":"cut",
        "profile":"curve","target":{"body":"panel","face":face},"direction":Vec3::unit_z()}));
    assert_eq!(ready["ok"], true, "{ready}");
    let projected = rational(&ready["result"]["command"]);
    let (s,t) = projected.domain();
    assert_eq!(t, b);
    let analytic = 4.*((s-a)/(b-a));
    assert!(analytic >= cut && analytic-cut < 1e-9, "emitted x={analytic}, edge x={cut}");
    assert!(projected.start_point().distance(Vec3::new(analytic,1.,0.)) < 1e-12);
    assert_eq!(projected.end_point(), Vec3::new(4.,1.,0.));
}
