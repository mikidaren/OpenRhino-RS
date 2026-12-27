use serde_json::{json, Value};
use std::f64::consts::PI;
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D, Orientation, RigidPlacement,
};

fn uuid(i: u64) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}

fn rpc(reg: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let request = req.to_string();
    let reply = run_session_command_v2(reg, &request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([request, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn execute(cmd: Value, rev: u64) -> Value {
    json!({"op":"execute","expectedRevision":rev,"command":cmd})
}

fn doc(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}

fn layer(id: u64) -> Value {
    json!({"id":uuid(id),"name":format!("Layer {id}"),"parent":null,"material":null,
        "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true})
}

fn prepared(source: &str, face: Option<&str>, prefix: &str, rev: u64, rows: &[u64]) -> Value {
    json!({"op":"prepare_surface_feature","expectedRevision":rev,"feature":{
        "type":"dup_border","bodyId":prefix,"source":source,"faceId":face,
        "layer":uuid(20),"objectIds":rows.iter().copied().map(uuid).collect::<Vec<_>>()
    }})
}

fn archive(reply: &Value) -> &str {
    reply["result"]["archive"].as_str().unwrap()
}

fn read(rev: u64) -> Value {
    json!({"op":"read","chordTolerance":0.01,"expectedRevision":rev})
}

#[test]
fn picked_face_and_body_boundaries_are_closed_exact_loops_with_one_atomic_layer_edit() {
    let d = "duplicate-border-sheet";
    let mut reg = KernelDocumentRegistryV2::default();
    let mut call = |req| rpc(&mut reg, d, req);
    assert_eq!(call(json!({"op":"open"}))["ok"], true);
    assert_eq!(call(execute(doc("initialize",layer(10)), 0))["ok"], true);
    assert_eq!(call(execute(doc("layer",json!([{"kind":"create","layer":layer(20)}])), 1))["ok"], true);
    let frame = Plane::from_origin_normal(
        Vec3::new(14., -2., 8.), Vec3::new(2., -1., 3.).normalize(),
    );
    let placement = RigidPlacement::try_from(frame).unwrap();
    let line = |a, b| json!({"kind":"line","start":a,"end":b});
    let arc = |center, radius, start_angle, sweep_angle| {
        json!({"kind":"arc","center":center,"radius":radius,"start_angle":start_angle,"sweep_angle":sweep_angle})
    };
    let outer = vec![
        line([-3.,0.],[3.,0.]), line([3.,0.],[3.,2.]),
        arc([0.,2.],3.,0.,PI), line([-3.,2.],[-3.,0.]),
    ];
    let hole = vec![arc([0.,1.],0.5,0.,PI),arc([0.,1.],0.5,PI,PI)];
    let created = call(execute(doc("create_on_layer",json!({
        "object_id":uuid(30),"layer":uuid(10),"geometry":{"type":"planar_srf","id":"sheet",
            "profile":{"frame":placement,"outer":outer,"holes":[hole]}}
    })), 2));
    assert_eq!(created["ok"], true, "{created}");
    let frozen = call(json!({"op":"checkpoint","expectedRevision":3}));
    let before = call(read(3));
    let original = KernelSessionV2::import_checkpoint_json("source", archive(&frozen)).unwrap();
    let Some(KernelEntityV2::Body { body }) = original.entity(&EntityIdV2("sheet".into())) else {
        panic!("missing source sheet");
    };
    let face = &body.faces[0];
    assert_eq!(face.inner_loops.len(), 1);
    assert_eq!(call(prepared("sheet", Some("stale-face"), "out", 3, &[31,32]))["ok"], false);
    assert_eq!(call(prepared("sheet", None, "out", 3, &[31]))["ok"], false);
    let body_reply = call(prepared("sheet", None, "out", 3, &[31,32]));
    assert_eq!(body_reply["ok"], true, "{body_reply}");
    assert_eq!(body_reply["result"]["command"]["edit"]["edit"]["objects"].as_array().unwrap().len(), 2);
    let dup = call(prepared("sheet", Some(&face.id.0), "out", 3, &[31,32]));
    assert_eq!(dup["ok"], true, "{dup}");
    let candidate = call(execute(json!({"type":"preview","owner":"dup-border","base_revision":3,
        "edit":dup["result"]["command"]}),3));
    assert_eq!(candidate["ok"], true, "{candidate}");
    let lease = &candidate["result"]["reply"]["output"]["lease"];
    let preview = call(json!({"op":"read","expectedRevision":3,"chordTolerance":0.01,
        "entityIds":["out:1","out:2"],"previewLease":lease}));
    let views = preview["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(), 2, "{preview}");
    for view in views {
        assert_eq!(view["display"]["status"],"ready","{view}");
        assert_eq!(view["display"]["representation"],"nurbs_polyline","{view}");
    }
    assert_eq!(call(json!({"op":"checkpoint","expectedRevision":3})), frozen);
    let done = call(execute(json!({"type":"commit_preview","lease":lease}),3));
    assert_eq!(done["ok"],true,"{done}");
    let after = call(read(4));
    let rows = after["result"]["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for (i, name) in ["out:1","out:2"].iter().enumerate() {
        let row = rows.iter().find(|r| r["entityId"] == *name).unwrap();
        assert_eq!(row["layer"],uuid(20));assert_eq!(row["id"],uuid(31 + i as u64));
    }
    let saved = call(json!({"op":"checkpoint","expectedRevision":4}));
    let restored = KernelSessionV2::import_checkpoint_json("restored", archive(&saved)).unwrap();
    let Some(KernelEntityV2::Body { body: untouched }) = restored.entity(&EntityIdV2("sheet".into())) else {
        panic!("lost source sheet");
    };
    assert_eq!(untouched, body);
    for (i, rid) in face.outer_loop.iter().chain(&face.inner_loops).enumerate() {
        let ring = body.loops.iter().find(|r| &r.id == rid).unwrap();
        let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
            restored.entity(&EntityIdV2(format!("out:{}", i+1))) else {
                panic!("lost one exact native closed boundary");
            };
        assert!(curve.closed);
        assert_eq!(curve.degree,2);
        assert_eq!(curve.domain(),(0.,ring.coedges.len() as f64));
        assert_eq!(curve.evaluate(0.),curve.evaluate(ring.coedges.len() as f64));
        for (j, cid) in ring.coedges.iter().enumerate() {
            let c = body.coedges.iter().find(|c| &c.id == cid).unwrap();
            let edge = body.edges.iter().find(|e| e.id == c.edge).unwrap();
            let (a,b) = if c.orientation == Orientation::Forward {(edge.domain.min,edge.domain.max)}
                else {(edge.domain.max,edge.domain.min)};
            let point = |t| match &edge.curve {
                Curve3D::Line { start,end } => start.lerp(*end,t),
                Curve3D::Arc { frame,radius,.. } | Curve3D::Circle { frame,radius } => {
                    let (s,c) = f64::sin_cos(t);
                    frame.point_at(radius*c,radius*s)
                }
                _ => panic!("unexpected test edge"),
            };
            let world = |t| body.placement.world_point(point(t)).unwrap();
            assert!(curve.evaluate(j as f64).distance(world(a)) < 1e-10);
            assert!(curve.evaluate(j as f64 + 1.).distance(world(b)) < 1e-10);
            for k in 1..10 {
                let t = k as f64 / 10.;
                let p = curve.evaluate(j as f64 + t);
                match &edge.curve {
                    Curve3D::Line { .. } => assert!(p.distance(world(a + (b-a)*t)) < 1e-10),
                    Curve3D::Arc { frame,radius,.. } | Curve3D::Circle { frame,radius } => {
                        let center = body.placement.world_point(frame.origin).unwrap();
                        let normal = body.placement.world_vector(frame.normal).unwrap();
                        assert!((p.distance(center)-radius).abs() < 1e-10);
                        assert!((p-center).dot(normal).abs() < 1e-10);
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    let cold = "duplicate-border-sheet-reopened";
    assert_eq!(rpc(&mut reg,cold,json!({"op":"stage_open","archive":archive(&saved)}))["ok"], true);
    assert_eq!(rpc(&mut reg,cold,execute(json!({"type":"undo"}),4))["ok"],true);
    let undo = rpc(&mut reg,cold,read(5));
    assert_eq!(undo["result"]["views"],before["result"]["views"]);
    assert_eq!(undo["result"]["documentGraph"],before["result"]["documentGraph"]);
    assert_eq!(rpc(&mut reg,cold,execute(json!({"type":"redo"}),5))["ok"],true);
    let redo = rpc(&mut reg,cold,read(6));
    assert_eq!(redo["result"]["views"],after["result"]["views"]);
    assert_eq!(redo["result"]["documentGraph"],after["result"]["documentGraph"]);
}

#[test]
fn watertight_body_has_no_free_border_but_its_picked_planar_face_does() {
    let mut reg = KernelDocumentRegistryV2::default();
    let mut call = |req| rpc(&mut reg, "duplicate-border-closed-solid", req);
    assert_eq!(call(json!({"op":"open"}))["ok"],true);
    assert_eq!(call(execute(doc("initialize",layer(20)),0))["ok"],true);
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let body = call(execute(json!({"type":"cylinder","id":"solid","placement":placement,"radius":2.,"height":3.}),1));
    assert_eq!(body["ok"],true,"{body}");
    let saved = call(json!({"op":"checkpoint","expectedRevision":2}));
    let session = KernelSessionV2::import_checkpoint_json("solid",archive(&saved)).unwrap();
    let Some(KernelEntityV2::Body { body }) = session.entity(&EntityIdV2("solid".into())) else {
        panic!("missing cylinder");
    };
    let cap = body.faces.iter().find(|f| matches!(f.surface, tomo_nurbs::brep::v2::Surface3D::Plane { .. })).unwrap();
    assert_eq!(call(prepared("solid",None,"out",2,&[]))["error"]["code"],"surfaceFeatureRejected");
    let cap = call(prepared("solid",Some(&cap.id.0),"out",2,&[31]));
    assert_eq!(cap["ok"],true,"{cap}");
    let cmd = &cap["result"]["command"];
    let border = &cmd["edit"]["edit"]["objects"][0]["geometry"];
    assert_eq!(border["type"],"circle");assert_eq!(border["radius"],2.);
    let copied = call(execute(cmd.clone(),2));
    assert_eq!(copied["ok"],true,"{copied}");
    let read = call(read(3));
    let rim = read["result"]["views"].as_array().unwrap().iter().find(|v| v["entityId"] == "out:1").unwrap();
    assert_eq!(rim["display"]["status"],"ready");
}

#[test]
fn open_periodic_body_and_face_skip_the_paired_seam_but_keep_both_rims() {
    let mut reg = KernelDocumentRegistryV2::default();
    let mut call = |req| rpc(&mut reg, "duplicate-border-periodic-skin", req);
    assert_eq!(call(json!({"op":"open"}))["ok"],true);
    assert_eq!(call(execute(doc("initialize",layer(20)),0))["ok"],true);
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let body = call(execute(json!({"type":"revolve","id":"skin","placement":placement,
        "profile":{"kind":"line","start":{"x":2.,"y":0.,"z":0.},"end":{"x":2.,"y":0.,"z":3.}},
        "local_axis_origin":{"x":0.,"y":0.,"z":0.},"local_axis_direction":{"x":0.,"y":0.,"z":1.},
        "radians":2.*PI}),1));
    assert_eq!(body["ok"],true,"{body}");
    let saved = call(json!({"op":"checkpoint","expectedRevision":2}));
    let session = KernelSessionV2::import_checkpoint_json("skin",archive(&saved)).unwrap();
    let Some(KernelEntityV2::Body { body }) = session.entity(&EntityIdV2("skin".into())) else {
        panic!("missing revolved skin");
    };
    assert_eq!(body.coedges.iter().filter(|c| c.twin.is_some()).count(),2);
    for face in [None,Some(body.faces[0].id.0.as_str())] {
        let both = call(prepared("skin",face,"rim",2,&[31,32]));
        assert_eq!(both["ok"],true,"{both}");
        let objects = both["result"]["command"]["edit"]["edit"]["objects"].as_array().unwrap();
        assert_eq!(objects.len(),2);
        let mut planes = objects.iter().map(|ob| {
            let g = &ob["geometry"];
            assert_eq!(g["type"],"circle");assert_eq!(g["radius"],2.);
            let p: RigidPlacement = serde_json::from_value(g["placement"].clone()).unwrap();
            p.frame()
        }).collect::<Vec<_>>();
        planes.sort_by(|a,b| a.origin.z.total_cmp(&b.origin.z));
        assert_eq!(planes[0].origin.z,0.);assert_eq!(planes[1].origin.z,3.);
        assert_eq!(planes[0].normal.z,-1.);assert_eq!(planes[1].normal.z,1.);
    }
}
