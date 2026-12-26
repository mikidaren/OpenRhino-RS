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
    for (feature, why) in [
        (request("project_curve","not-a-conic","edited-spline","panel"),"certified affine conic"),
        (request("pull_curve","does-not-fit","ellipse","narrow"),"picked face trim"),
    ] {
        let no = prepare(&mut reg, doc, 4, feature);
        assert_eq!(no["error"]["code"], "surfaceFeatureRejected", "{no}");
        assert!(no["error"]["message"].as_str().unwrap().contains(why), "{no}");
        assert_eq!(checkpoint(&mut reg, doc, 4), before);
    }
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
