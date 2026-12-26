use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D},
    NurbsCurve,
};

const LAYER: &str = "00000000-0000-0000-0000-000000000010";

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let request = req.to_string();
    let reply = run_session_command_v2(r, &request);
    if std::env::var_os("TOMO_POINT_CURVES_WITNESS").is_some() {
        println!("POINT_CURVES_WIRE {}", json!([request, reply]));
    }
    if doc.starts_with("join-deterministic-arc")
        && std::env::var_os("TOMO_RATIONAL_JOIN_WITNESS").is_some()
    {
        println!("RATIONAL_JOIN_WIRE {}", json!([request, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn execute(cmd: Value, rev: u64) -> Value {
    json!({"op":"execute","expectedRevision":rev,"command":cmd})
}

fn checkpoint(rev: u64) -> Value {
    json!({"op":"checkpoint","expectedRevision":rev})
}

fn archive(reply: &Value) -> &str {
    reply["result"]["archive"].as_str().unwrap()
}

fn read(rev: u64) -> Value {
    json!({"op":"read","expectedRevision":rev,"chordTolerance":0.01})
}

fn join(closed: bool) -> Value {
    json!({"type":"replace_exact","edit":{"operation":"join","sources":["a","b"],
        "result":"joined","chart":Plane::xy(),"closed":closed}})
}

fn setup(r: &mut KernelDocumentRegistryV2, doc: &str, a: Value, b: Value) {
    let mut call = |q| rpc(r,doc,q);
    assert_eq!(call(json!({"op":"open"}))["ok"], true);
    assert_eq!(call(execute(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":LAYER,"name":"Walls","parent":null,"material":null,"color":[0,0,0,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.1,"visible":true,"locked":false,"expanded":true
    }}}),0))["ok"],true);
    for (i, geometry) in [a,b].into_iter().enumerate() {
        let created = call(execute(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":LAYER,"object_id":format!("00000000-0000-0000-0000-{:012x}",20+i),"geometry":geometry
        }}}),1+i as u64));
        assert_eq!(created["ok"],true,"{created}");
    }
}

fn spline<'a>(s: &'a KernelSessionV2, id: &str) -> &'a NurbsCurve {
    let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
        s.entity(&EntityIdV2(id.into())) else { panic!("missing native spline {id}") };
    curve
}

#[test]
fn join_line_and_tilted_arc_reverses_only_the_arc_and_welds_the_line_at_model_tolerance() {
    for gap in [0., 5e-10, 1e-5] {
        let frame = Plane::from_origin_normal(Vec3::new(2.,-5.,8.),Vec3::new(1.,2.,3.));
        let (a,b,radius) = (0.31_f64,1.88_f64,3.5);
        let on_arc = |t: f64| frame.point_at(radius*t.cos(),radius*t.sin());
        let first = on_arc(a);
        let last = on_arc(b);
        let line_start = last + frame.normal*4.;
        let mut r = KernelDocumentRegistryV2::default();
        let d = format!("join-line-arc-{gap}");
        setup(&mut r,&d,
            json!({"type":"line","id":"a","start":line_start,"end":last+frame.normal*gap}),
            json!({"type":"arc","id":"b","placement":frame,"radius":radius,"angles":{"min":a,"max":b}}));
        let mut call = |q| rpc(&mut r,&d,q);
        let before = call(checkpoint(3));
        assert_eq!(call(execute(join(true),3))["ok"],false); // do not close free ends
        assert_eq!(call(checkpoint(3)),before);
        let changed = call(execute(join(false),3));
        if gap > 1e-9 {
            assert_eq!(changed["ok"],false);
            assert_eq!(call(checkpoint(3)),before);
            continue;
        }
        assert_eq!(changed["revision"],4,"{changed}");
        let view=call(read(4));
        let rows=view["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),1);assert_eq!(rows[0]["layer"],LAYER);assert_eq!(rows[0]["entityId"],"joined");
        assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
        let saved=call(checkpoint(4));
        let cold=KernelSessionV2::import_checkpoint_json("joined-arc",archive(&saved)).unwrap();
        let c=spline(&cold,"joined");
        assert!(!c.closed);
        assert_eq!(c.degree,2);
        assert!(c.evaluate(0.).distance(line_start)<1e-12);
        assert!(c.evaluate(1.).distance(last)<1e-12);
        assert!(c.evaluate(2.).distance(first)<1e-12);
        let mut phase=b;
        for i in 1..64 {
            let t=i as f64/64.;
            assert!(c.evaluate(t).distance(line_start.lerp(last,t))<1e-12);
            let v=c.evaluate(1.+t)-frame.origin;
            let next=v.dot(frame.y_axis).atan2(v.dot(frame.x_axis));
            assert!(next < phase && next > a);
            assert!(v.dot(frame.normal).abs()<1e-12 && (v.length()-radius).abs()<1e-12);
            phase=next;
        }
        let cold_doc=format!("{d}-cold");
        assert_eq!(rpc(&mut r,&cold_doc,json!({"op":"stage_open","archive":archive(&saved)}))["ok"],true);
        assert_eq!(rpc(&mut r,&cold_doc,execute(json!({"type":"undo"}),4))["ok"],true);
        let undo=rpc(&mut r,&cold_doc,checkpoint(5));
        let old=KernelSessionV2::import_checkpoint_json("old",archive(&before)).unwrap();
        let undo=KernelSessionV2::import_checkpoint_json("undo",archive(&undo)).unwrap();
        assert_eq!(undo.document_graph(),old.document_graph());
        for id in ["a","b"] {assert_eq!(undo.entity(&EntityIdV2(id.into())),old.entity(&EntityIdV2(id.into())));}
        assert!(undo.entity(&EntityIdV2("joined".into())).is_none());
        assert_eq!(rpc(&mut r,&cold_doc,execute(json!({"type":"redo"}),5))["ok"],true);
        let redo=rpc(&mut r,&cold_doc,read(6));
        assert_eq!(redo["result"]["views"],view["result"]["views"]);
        assert_eq!(redo["result"]["documentGraph"],view["result"]["documentGraph"]);
    }
}

#[test]
fn join_different_degree_weighted_splines_keeps_both_nonuniform_loci() {
    let mut r=KernelDocumentRegistryV2::default(); let d="join-rational-weighted";
    setup(&mut r,d,
        json!({"type":"nurbs_curve","id":"a","degree":2,"knots":[0.,0.,0.,0.3,1.,1.,1.],
            "controls":[[0.,0.,1.,1.25],[1.,3.,2.,0.75],[3.,2.,4.,1.5],[4.,1.,5.,1.75]],"closed":false}),
        json!({"type":"nurbs_curve","id":"b","degree":3,"knots":[0.,0.,0.,0.,0.7,1.,1.,1.,1.],
            "controls":[[8.,-3.,6.,0.625],[8.,0.,3.,1.25],[7.,0.,3.,1.75],[6.,2.,5.,0.5],[4.,1.,5.,1.125]],
            "closed":false}));
    let before=rpc(&mut r,d,checkpoint(3));
    let original=KernelSessionV2::import_checkpoint_json("original",archive(&before)).unwrap();
    let done=rpc(&mut r,d,execute(join(false),3));
    assert_eq!(done["revision"],4,"{done}");
    let view=rpc(&mut r,d,read(4));assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
    let saved=rpc(&mut r,d,checkpoint(4));
    let cold=KernelSessionV2::import_checkpoint_json("full",archive(&saved)).unwrap();
    let c=spline(&cold,"joined");
    assert_eq!(c.degree,3);assert!(!c.closed);assert_eq!(c.domain(),(0.,2.));
    let a=spline(&original,"a");
    let b=spline(&original,"b");
    for i in 0..=128 {
        let q=i as f64/128.;
        assert!(c.evaluate(q).distance(a.evaluate(q))<1e-12);
        assert!(c.evaluate(1.+q).distance(b.evaluate(1.-q))<1e-12);
    }
}

#[test]
fn join_at_distant_origin_preserves_representable_radii_without_baking_radius_error() {
    let origin = Vec3::new(2_f64.powi(53),0.,0.);
    let frame = Plane { origin, ..Plane::xy() };
    for radius in [3.,4.] {
        let mut reg = KernelDocumentRegistryV2::default();
        let d = format!("join-distant-radius-{radius}");
        let end = frame.point_at(radius,0.);
        setup(&mut reg,&d,
            json!({"type":"line","id":"a","start":end-Vec3::unit_y()*2.,"end":end}),
            json!({"type":"arc","id":"b","placement":frame,"radius":radius,
                "angles":{"min":0.,"max":std::f64::consts::FRAC_PI_2}}));
        let before = rpc(&mut reg,&d,checkpoint(3));
        let joined = rpc(&mut reg,&d,execute(join(false),3));
        if radius == 3. {
            assert_eq!(joined["ok"],false,"{joined}");
            assert_eq!(rpc(&mut reg,&d,checkpoint(3)),before);
        } else {
            assert_eq!(joined["revision"],4,"{joined}");
            let saved = rpc(&mut reg,&d,checkpoint(4));
            let session = KernelSessionV2::import_checkpoint_json("recentered-join",archive(&saved)).unwrap();
            let local = spline(&session,"joined").translate(-origin);
            for i in 0..=32 {
                let point = local.evaluate(1. + f64::from(i)/32.);
                assert!((point.length()-radius).abs() < 1e-12);
            }
        }
    }
}

#[test]
fn authored_mixed_join_replays_fixed_arc_poles_and_different_weights() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "join-deterministic-arc";
    let start = 0.8168140899333463;
    let end = start + 2.4375;
    let frame = Plane::xy();
    let tail = Plane { origin: Vec3::new(11., 0., 1.), ..frame };
    // Fixed world coordinates keep the wire identical across targets.
    let a_end = Vec3::new(-0.9936536629434455, -0.11248287922645624, 0.);
    let tail_start = Vec3::new(12., 0., 1.);
    setup(&mut r, doc,
        json!({"type":"arc","id":"a","placement":frame,"radius":1.,"angles":{"min":start,"max":end}}),
        json!({"type":"line","id":"b","start":a_end,"end":tail_start}));
    let add_tail = json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":LAYER,"object_id":"00000000-0000-0000-0000-000000000016",
        "geometry":{"type":"arc","id":"c","placement":tail,"radius":1.,"angles":{"min":0.,"max":0.5}}
    }}});
    assert_eq!(rpc(&mut r,doc,execute(add_tail,3))["revision"],4);
    let joined = rpc(&mut r, doc, execute(json!({"type":"replace_exact","edit":{
        "operation":"join","sources":["a","b","c"],"result":"joined","chart":frame,"closed":false
    }}),4));
    assert_eq!(joined["revision"],5,"{joined}");

    let saved = rpc(&mut r,doc,checkpoint(5));
    let cold = KernelSessionV2::import_checkpoint_json("join-deterministic-local",archive(&saved)).unwrap();
    let c = spline(&cold,"joined");
    assert_eq!(c.knots,vec![0.,0.,0.,0.5,0.5,1.,1.,2.,2.,3.,3.,3.]);
    // Old host trig differed by one bit on this first pole's x coordinate.
    assert_eq!(c.control_points[0].pos.x.to_bits(), 0x3fe5_e7cf_5511_2013);
    assert_eq!(c.control_points[1].weight.to_bits(), 0x3fea_3d7d_0352_bdcd);
    assert_eq!(c.control_points[3].weight.to_bits(), 0x3fea_3d7d_0352_bdcd);
    assert_eq!(c.control_points[7].weight.to_bits(), 0x3fef_0154_9f7d_eea1);
    for i in 0..=32 {
        let u = f64::from(i) / 32.;
        assert!((c.evaluate(u).length() - 1.).abs() < 1e-12);
        assert!((c.evaluate(2. + u).distance(tail.origin) - 1.).abs() < 1e-12);
    }

    // The raw witness includes this request with the native checkpoint in
    // its archive field. Replaying it in Wasm must cold-open that exact file.
    let cold_doc = "join-deterministic-arc-cold";
    let reopened = rpc(&mut r,cold_doc,json!({"op":"stage_open","archive":archive(&saved)}));
    assert_eq!(reopened["revision"],5,"{reopened}");
    assert_eq!(archive(&rpc(&mut r,cold_doc,checkpoint(5))),archive(&saved));
    assert_eq!(rpc(&mut r,cold_doc,execute(json!({"type":"undo"}),5))["revision"],6);
    let undone = rpc(&mut r,cold_doc,read(6));
    let bindings = undone["result"]["documentGraph"]["objects"].as_array().unwrap();
    for id in ["a","b","c"] {
        assert!(bindings.iter().any(|row| row["entityId"]==id && row["layer"]==LAYER));
    }
    assert_eq!(rpc(&mut r,cold_doc,execute(json!({"type":"redo"}),6))["revision"],7);
    let redone = rpc(&mut r,cold_doc,read(7));
    let bindings = redone["result"]["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(bindings.len(),1);
    assert_eq!(bindings[0]["entityId"],"joined");
    assert_eq!(bindings[0]["layer"],LAYER);
}
