//! Trim=No uses real picked corner geometry without replacing either input.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};

const WALLS: &str = "00000000-0000-4000-8000-000000000010";
const FINISH: &str = "00000000-0000-4000-8000-000000000013";

fn call(r: &mut KernelDocumentRegistryV2, d: &str, op: &str, fields: Value) -> Value {
    let mut body = json!({"protocolVersion":2,"documentId":d,"op":op});
    body.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw = body.to_string();
    let reply = run_session_command_v2(r, &raw);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([raw, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn exec(r: &mut KernelDocumentRegistryV2, d: &str, revision: u64, command: Value) -> Value {
    call(r,d,"execute",json!({"expectedRevision":revision,"command":command}))
}

fn archive(r: &mut KernelDocumentRegistryV2, d: &str, revision: u64) -> String {
    call(r,d,"checkpoint",json!({"expectedRevision":revision}))["result"]["archive"].as_str().unwrap().into()
}

fn create(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}

fn setup(r: &mut KernelDocumentRegistryV2, doc: &str, input: [Value; 2]) {
    assert_eq!(call(r,doc,"open",json!({}))["revision"],0);
    assert_eq!(exec(r,doc,0,create("initialize",json!({"id":WALLS,"name":"Walls","parent":null,"material":null,
        "color":[0,0,0,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true})))["revision"],1);
    for (i,geometry) in input.into_iter().enumerate() {
        let row = format!("00000000-0000-4000-8000-{:012x}",11+i);
        assert_eq!(exec(r,doc,1+i as u64,create("create_on_layer",
            json!({"layer":WALLS,"object_id":row,"geometry":geometry})))["revision"],2+i as u64);
    }
    let zero=[0u8;4];
    let painted=exec(r,doc,3,create("paint",json!({"initialize":null,"attach":[],
        "material":{"id":FINISH,"name":"Brick","plugin_id":null,"ambient":zero,"diffuse":[152,81,44,0],
            "emission":zero,"specular":zero,"reflection":zero,"transparent":zero,"ior":1.5,"reflectivity":0.,
            "shine":0.,"transparency":0.,"shareable":true,"disable_lighting":false,"fresnel":false,
            "reflection_glossiness":0.,"refraction_glossiness":0.,"fresnel_ior":1.5,
            "render_material_id":null,"use_texture_alpha":false},
        "targets":[{"kind":"layer","id":WALLS}]})));
    assert_eq!(painted["revision"],4,"{painted}");
}

fn pending(r: &mut KernelDocumentRegistryV2, doc: &str, c: &Value) -> Value {
    let p=exec(r,doc,4,json!({"type":"preview","owner":"corner","base_revision":4,"edit":c}));
    assert_eq!(p["ok"],true,"{p}");
    assert_eq!(p["revision"],4);
    let out=p["result"]["reply"]["output"].clone();
    assert_eq!(out["change"]["upserted"],json!(["round"]));
    assert_eq!(out["change"]["removed"],json!([]));
    out
}

#[test]
fn connector_only_preserves_authored_inputs_and_cold_history() {
    let xy=Plane::xy();
    let p=Vec3::new;
    for (doc, mode) in [("fillet-above",0),("fillet-below",1),("chamfer",2),("fillet-conic",3)] {
        let mut r=KernelDocumentRegistryV2::default();
        let (a,b,mut edit,endpoints,center)=if mode==3 {
            let plane=Plane { origin:p(12.,-7.,5.), x_axis:p(0.6,0.8,0.), y_axis:p(-0.48,0.36,0.8), normal:p(0.64,-0.48,0.6) };
            let circle=Plane { origin:plane.point_at(4.,0.), ..plane };
            let center=plane.point_at(4.-24_f64.sqrt(),1.);
            (
                json!({"type":"line","id":"a","start":plane.point_at(-8.,0.),"end":plane.origin}),
                json!({"type":"arc","id":"b","placement":circle,"radius":4.,"angles":{"min":std::f64::consts::FRAC_PI_2,"max":std::f64::consts::PI}}),
                json!({"operation":"fillet_2d_directed","radius":1.,"extend":false,
                    "retained_picks":[plane.point_at(-4.,0.),circle.point_at(0.,4.)],"chart":plane}),
                [plane.point_at(4.-24_f64.sqrt(),0.),plane.point_at(4.-4.*24_f64.sqrt()/5.,0.8)],Some(center),
            )
        }else{
            let sign=if mode==1{-1.}else{1.};
            let mut edit=if mode==2 {
                json!({"operation":"chamfer_2d_directed","first_setback":1.,"second_setback":2.,
                    "retained_picks":[p(-3.,0.,0.),p(0.,3.,0.)]})
            }else{
                let mut line=json!({"operation":"fillet_2d_directed","engineering":true,"radius":1.});
                if mode==1 {line["reverse_outgoing"]=json!(true);}
                line
            };
            edit["chart"]=json!(xy);
            edit["extend"]=json!(true);
            (
                json!({"type":"line","id":"a","start":p(-5.,0.,0.),"end":p(4.,0.,0.)}),
                json!({"type":"line","id":"b","start":p(0.,-4.,0.),"end":p(0.,5.,0.)}),
                edit,[p(-1.,0.,0.),p(0.,if mode==2{2.}else{sign},0.)],
                (mode!=2).then_some(p(-1.,sign,0.)),
            )
        };
        edit["incoming"]=json!("a");edit["outgoing"]=json!("b");edit["connector"]=json!("round");
        edit["connector_only"]=json!(true);
        let command=json!({"type":"curve_edit","edits":[edit]});
        setup(&mut r,doc,[a,b]);
        let before=archive(&mut r,doc,4);
        let original=KernelSessionV2::import_checkpoint_json("source",&before).unwrap();
        let preview=pending(&mut r,doc,&command);
        let view=call(&mut r,doc,"read",json!({"expectedRevision":4,"previewLease":preview["lease"],
            "entityId":"round","chordTolerance":0.001}));
        let rows=view["result"]["views"].as_array().unwrap();
        assert_eq!(rows.len(),1);
        assert_eq!(rows[0]["display"]["status"],"ready");
        assert_eq!(rows[0]["display"]["kind"],"curve");
        assert_eq!(archive(&mut r,doc,4),before);
        assert_eq!(exec(&mut r,doc,4,json!({"type":"cancel_preview","lease":preview["lease"]}))["revision"],4);
        assert_eq!(archive(&mut r,doc,4),before);
        let preview=pending(&mut r,doc,&command);
        let committed=exec(&mut r,doc,4,json!({"type":"commit_preview","lease":preview["lease"]}));
        assert_eq!(committed["revision"],5,"{committed}");
        assert_eq!(committed["result"]["reply"]["output"]["change"],preview["change"]);
        let saved=archive(&mut r,doc,5);
        let after=KernelSessionV2::import_checkpoint_json("result",&saved).unwrap();
        let graph=after.document_graph().unwrap();
        let old=original.document_graph().unwrap();
        assert_eq!(graph.layers,old.layers);
        assert_eq!(graph.materials,old.materials);
        assert_eq!(graph.layers[0].material.as_ref().unwrap().0,FINISH);
        assert_eq!(graph.objects.len(),3);
        assert!(old.objects.iter().all(|row|graph.objects.contains(row)));
        assert!(graph.objects.iter().all(|row|row.layer.0==WALLS));
        for id in ["a","b"] {
            let id=EntityIdV2(id.into());
            assert_eq!(after.entity(&id),original.entity(&id));
        }
        let Some(KernelEntityV2::Curve{curve,..})=after.entity(&EntityIdV2("round".into())) else {panic!("missing connector")};
        match (curve,center) {
            (Curve3D::Arc{frame,radius,angles},Some(center)) => {
                assert_eq!(*radius,1.);
                assert!(center.distance(frame.origin)<1e-9);
                for (t,endpoint) in [angles.min,angles.max].into_iter().zip(endpoints) {
                    assert!(frame.point_at(radius*t.cos(),radius*t.sin()).distance(endpoint)<1e-9);
                }
            }
            (Curve3D::Line{start,end},None) => {
                assert!(start.distance(endpoints[0])<1e-9 && end.distance(endpoints[1])<1e-9);
            }
            _=>panic!("expected native analytic connector"),
        }

        let cold=format!("{doc}-cold");
        assert_eq!(call(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],5);
        assert_eq!(archive(&mut r,&cold,5),saved);
        assert_eq!(exec(&mut r,&cold,5,json!({"type":"undo"}))["revision"],6);
        let undone=KernelSessionV2::import_checkpoint_json("undo",&archive(&mut r,&cold,6)).unwrap();
        assert_eq!(undone.document_graph(),Some(old));
        assert_eq!(undone.entities().collect::<Vec<_>>(),original.entities().collect::<Vec<_>>());
        assert_eq!(exec(&mut r,&cold,6,json!({"type":"redo"}))["revision"],7);
        let redone=KernelSessionV2::import_checkpoint_json("redo",&archive(&mut r,&cold,7)).unwrap();
        assert_eq!(redone.document_graph(),Some(graph));
        assert_eq!(redone.entities().collect::<Vec<_>>(),after.entities().collect::<Vec<_>>());
    }
}

#[test]
fn connector_only_never_silently_trims_and_false_keeps_the_old_wire() {
    let mut r=KernelDocumentRegistryV2::default();
    let d="corner-legacy";
    let p=Vec3::new;
    setup(&mut r,d,[
        json!({"type":"line","id":"a","start":p(-5.,0.,0.),"end":p(4.,0.,0.)}),
        json!({"type":"line","id":"b","start":p(0.,-4.,0.),"end":p(0.,5.,0.)}),
    ]);
    let seed=archive(&mut r,d,4);
    let plain=json!({"type":"curve_edit","edits":[{"operation":"fillet_2d_directed",
        "incoming":"a","outgoing":"b","connector":"round","chart":Plane::xy(),"radius":1.,
        "extend":true,"engineering":true}]});
    for mut unsupported in [
        plain.clone(),
        json!({"type":"curve_edit","edits":[{"operation":"chamfer_2d_directed",
            "incoming":"a","outgoing":"b","connector":"round","chart":Plane::xy(),
            "first_setback":1.,"second_setback":2.,"extend":true}]}),
    ] {
        let edit=unsupported["edits"][0].as_object_mut().unwrap();
        edit.remove("engineering");
        edit.insert("connector_only".into(),json!(true));
        assert_eq!(exec(&mut r,d,4,unsupported)["ok"],false);
        assert_eq!(archive(&mut r,d,4),seed);
    }
    let alternate="corner-legacy-explicit-false";
    assert_eq!(call(&mut r,alternate,"stage_open",json!({"archive":seed}))["revision"],4);
    let mut explicit=plain.clone();
    explicit["edits"][0]["connector_only"]=json!(false);
    assert_eq!(exec(&mut r,d,4,plain)["revision"],5);
    assert_eq!(exec(&mut r,alternate,4,explicit)["revision"],5);
    let written=archive(&mut r,d,5);
    assert_eq!(archive(&mut r,alternate,5),written);
    let before=KernelSessionV2::import_checkpoint_json("before",&seed).unwrap();
    let after=KernelSessionV2::import_checkpoint_json("after",&written).unwrap();
    for source in ["a","b"] {
        let id=EntityIdV2(source.into());
        assert_ne!(before.entity(&id),after.entity(&id));
    }
}

#[test]
fn trim_join_publishes_one_exact_corner_and_replays_atomic_history() {
    let plane=Plane { origin:Vec3::new(12.,-7.,5.), x_axis:Vec3::new(0.6,0.8,0.),
        y_axis:Vec3::new(-0.48,0.36,0.8), normal:Vec3::new(0.64,-0.48,0.6) };
    let arc_frame=Plane {origin:plane.point_at(4.,0.),..plane};
    for chamfer in [false,true] {
        let doc=if chamfer {"joined-chamfer"} else {"joined-conic-fillet"};
        let q=std::f64::consts::FRAC_PI_2;
        let a=json!({"type":"line","id":"a","start":plane.point_at(-8.,0.),"end":plane.origin});
        let (b,mut edit,far)=if chamfer {
            let far=plane.point_at(0.,5.);
            (json!({"type":"line","id":"b","start":plane.origin,"end":far}),
             json!({"operation":"chamfer_2d_directed","first_setback":1.,"second_setback":2.,
                  "retained_picks":[plane.point_at(-4.,0.),plane.point_at(0.,3.)]}),far)
        } else {
            let far=arc_frame.point_at(0.,4.);
            (json!({"type":"arc","id":"b","placement":arc_frame,"radius":4.,"angles":{"min":q,"max":2.*q}}),
             json!({"operation":"fillet_2d_directed","radius":1.,
                  "retained_picks":[plane.point_at(-4.,0.),far]}),far)
        };
        edit["incoming"]=json!("a");
        edit["outgoing"]=json!("b");
        edit["connector"]=json!("joined");
        edit["chart"]=json!(Plane::xy());
        edit["extend"]=json!(false);
        edit["join"]=json!(true);
        let mut r=KernelDocumentRegistryV2::default();
        setup(&mut r,doc,[a,b]);
        let before=archive(&mut r,doc,4);
        let mut impossible=edit.clone();
        impossible[if chamfer {"first_setback"} else {"radius"}]=json!(if chamfer {100.} else {-1.});
        let command=|edit:Value|json!({"type":"curve_edit","edits":[edit]});
        let bad=exec(&mut r,doc,4,command(impossible));
        assert_eq!(bad["ok"],false,"{bad}");
        assert_eq!(archive(&mut r,doc,4),before);
        let preview=exec(&mut r,doc,4,json!({"type":"preview","owner":"join","base_revision":4,"edit":command(edit)}));
        assert_eq!(preview["ok"],true,"{preview}");
        let output=&preview["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"],json!(["joined"]));
        assert_eq!(output["change"]["removed"].as_array().unwrap().len(),2);
        let shown=call(&mut r,doc,"read",json!({"expectedRevision":4,"previewLease":output["lease"],
            "entityId":"joined","chordTolerance":0.001}));
        assert_eq!(shown["result"]["views"][0]["display"]["status"],"ready","{shown}");
        assert_eq!(archive(&mut r,doc,4),before);
        let done=exec(&mut r,doc,4,json!({"type":"commit_preview","lease":output["lease"]}));
        assert_eq!(done["revision"],5,"{done}");
        let saved=archive(&mut r,doc,5);
        let scene=KernelSessionV2::import_checkpoint_json("joined-result",&saved).unwrap();
        assert!(scene.entity(&EntityIdV2("a".into())).is_none() && scene.entity(&EntityIdV2("b".into())).is_none());
        let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
            scene.entity(&EntityIdV2("joined".into())) else {panic!("expected one exact joined curve");};
        assert_eq!(curve.degree,if chamfer {1}else{2});
        assert_eq!(curve.domain(),(0.,3.));
        assert!(curve.point_at(0.).distance(plane.point_at(-8.,0.))<=1e-9);
        assert!(curve.point_at(3.).distance(far)<=1e-9);
        for i in 0..=20 {
            let t=f64::from(i)/20.;
            if chamfer {
                assert!(curve.point_at(1.+t).distance(plane.point_at(-1.,0.).lerp(plane.point_at(0.,2.),t))<=1e-9);
            } else {
                let center=plane.point_at(4.-24_f64.sqrt(),1.);
                assert!((curve.point_at(1.+t).distance(center)-1.).abs()<=1e-9);
                assert!((curve.point_at(2.+t).distance(arc_frame.origin)-4.).abs()<=1e-9);
            }
        }
        let cold=format!("{doc}-cold");
        assert_eq!(call(&mut r,&cold,"stage_open",json!({"archive":saved}))["revision"],5);
        let rows=call(&mut r,&cold,"read",json!({"expectedRevision":5,"chordTolerance":0.001}));
        let rows=rows["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),1);
        assert_eq!(rows[0]["entityId"],"joined");
        assert_eq!(rows[0]["layer"],WALLS);
        for (rev,op,snapshot) in [(5,"undo",&before),(6,"redo",&saved)] {
            assert_eq!(exec(&mut r,&cold,rev,json!({"type":op}))["revision"],rev+1);
            let actual=KernelSessionV2::import_checkpoint_json("after-history",&archive(&mut r,&cold,rev+1)).unwrap();
            let expected=KernelSessionV2::import_checkpoint_json("snapshot",snapshot).unwrap();
            assert_eq!(actual.document_graph(),expected.document_graph());
            assert!(actual.entities().eq(expected.entities()));
        }
    }
}

#[test]
fn trimmed_corner_preview_reads_the_two_retained_curves_and_connector_before_writing() {
    let p = Vec3::new;
    for (doc, mut edit, a_end, b_end, ids) in [
        ("preview-fillet", json!({"operation":"fillet_2d_directed","engineering":true,"radius":1.}),
         p(4.,0.,0.),p(0.,-4.,0.),vec!["a","b","round"]),
        ("preview-chamfer", json!({"operation":"chamfer_2d_directed","first_setback":1.,"second_setback":2.,
            "retained_picks":[p(-3.,0.,0.),p(0.,3.,0.)]}),
         p(4.,0.,0.),p(0.,-4.,0.),vec!["a","b","round"]),
        ("preview-already-trimmed", json!({"operation":"chamfer_2d_directed","first_setback":1.,"second_setback":2.,
            "retained_picks":[p(-3.,0.,0.),p(0.,3.,0.)]}),
         p(-1.,0.,0.),p(0.,-4.,0.),vec!["b","round"]),
    ] {
        let mut r = KernelDocumentRegistryV2::default();
        setup(&mut r, doc, [
            json!({"type":"line","id":"a","start":p(-5.,0.,0.),"end":a_end}),
            json!({"type":"line","id":"b","start":b_end,"end":p(0.,5.,0.)}),
        ]);
        edit.as_object_mut().unwrap().extend(json!({"incoming":"a","outgoing":"b",
            "connector":"round","chart":Plane::xy(),"extend":true}).as_object().unwrap().clone());
        let cmd = json!({"type":"curve_edit","edits":[edit]});
        let before = archive(&mut r, doc, 4);
        let started = exec(&mut r, doc, 4, json!({"type":"preview","owner":"round","base_revision":4,"edit":cmd}));
        assert_eq!(started["ok"], true, "{started}");
        let output = &started["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"], json!(ids));
        assert_eq!(output["change"]["removed"], json!([]));
        let lease = &output["lease"];
        let staged = call(&mut r, doc, "read", json!({"expectedRevision":4,"entityIds":ids,
            "previewLease":lease,"chordTolerance":0.001}));
        let views = staged["result"]["views"].as_array().expect("native preview views");
        assert_eq!(views.len(), ids.len());
        for id in &ids {
            let row = views.iter().find(|r|r["entityId"] == *id).expect("preview output row");
            assert_eq!(row["display"]["kind"], "curve");
            assert_eq!(row["display"]["status"], "ready");
        }
        assert_eq!(archive(&mut r, doc, 4), before);
        assert_eq!(exec(&mut r, doc, 4, json!({"type":"cancel_preview","lease":lease}))["revision"], 4);
        assert_eq!(exec(&mut r, doc, 4, cmd)["revision"], 5);
        let written = call(&mut r, doc, "read", json!({"expectedRevision":5,"chordTolerance":0.001}));
        let committed = written["result"]["views"].as_array().expect("native committed views");
        for row in views {
            assert_eq!(committed.iter().find(|r|r["entityId"] == row["entityId"]), Some(row));
        }
        assert_eq!(exec(&mut r, doc, 5, json!({"type":"undo"}))["revision"], 6);
        let undone = KernelSessionV2::import_checkpoint_json("undo", &archive(&mut r, doc, 6)).unwrap();
        let original = KernelSessionV2::import_checkpoint_json("before", &before).unwrap();
        assert_eq!(undone.entities().collect::<Vec<_>>(), original.entities().collect::<Vec<_>>());
        assert_eq!(undone.document_graph(), original.document_graph());
    }
}
