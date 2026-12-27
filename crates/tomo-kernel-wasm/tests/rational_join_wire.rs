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
fn loose_join_preview_reads_the_exact_curve_before_one_atomic_edit() {
    let mut r = KernelDocumentRegistryV2::default();
    let mut call = |q| rpc(&mut r, "loose-join-preview", q);
    assert_eq!(call(json!({"op":"open"}))["ok"], true);
    for (i, (id, a, b)) in [
        ("a", Vec3::new(2.,1.,4.), Vec3::new(3.,2.,4.)),
        ("b", Vec3::new(3.,2.,4.), Vec3::new(4.,3.,5.)),
    ].into_iter().enumerate() {
        assert_eq!(call(execute(json!({"type":"line","id":id,"start":a,"end":b}),i as u64))["ok"], true);
    }
    let before = call(checkpoint(2));
    let preview = call(execute(json!({"type":"preview","owner":"joined","base_revision":2,"edit":join(false)}),2));
    assert_eq!(preview["ok"], true, "{preview}");
    let output = &preview["result"]["reply"]["output"];
    assert_eq!(output["change"]["removed"], json!(["a","b"]));
    assert_eq!(output["change"]["upserted"], json!(["joined"]));
    let display = call(json!({"op":"read","expectedRevision":2,"chordTolerance":0.01,
        "entityId":"joined","previewLease":output["lease"]}));
    assert_eq!(display["result"]["views"][0]["display"]["status"],"ready");
    assert_eq!(call(checkpoint(2)), before);
    assert_eq!(call(execute(json!({"type":"cancel_preview","lease":output["lease"]}),2))["ok"], true);
    assert_eq!(call(execute(join(false),2))["revision"], 3);
    assert_eq!(call(read(3))["result"]["views"], display["result"]["views"]);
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

fn add_authored(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, geometry: Value) {
    let create = json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":LAYER,"object_id":format!("00000000-0000-0000-0000-{:012x}",20+rev-1),"geometry":geometry
    }}});
    let reply = rpc(r, doc, execute(create, rev));
    assert_eq!(reply["revision"], rev + 1, "{reply}");
}

fn join_selection(sources: &[&str], closed: bool) -> Value {
    let mut command = join(closed);
    command["edit"]["sources"] = json!(sources);
    command
}

#[test]
fn shuffled_authored_mixed_join_preserves_weighted_loci_and_cold_undo() {
    for (doc, x, radius, gap, valid) in [
        ("join-shuffled-exact", 0., 4., 0., true),
        ("join-shuffled-weld", 0., 4., 5e-10, true),
        ("join-shuffled-disconnected", 0., 4., 1e-5, false),
        ("join-shuffled-far", 2_f64.powi(53), 4., 0., true),
        ("join-shuffled-far-unrepresentable", 2_f64.powi(53), 3., 0., false),
    ] {
        let mut r = KernelDocumentRegistryV2::default();
        let origin = Vec3::new(x, 0., 0.);
        let frame = Plane { origin, ..Plane::xy() };
        let start = frame.point_at(radius, 0.);
        let free = start - Vec3::unit_y() * 2.;
        let tail_end = Vec3::new(x-6., 9., 2.);
        setup(&mut r, doc,
            json!({"type":"line","id":"lead","start":free,"end":start-Vec3::unit_y()*gap}),
            json!({"type":"arc","id":"arc","placement":frame,"radius":radius,
                "angles":{"min":0.,"max":std::f64::consts::FRAC_PI_2}}));
        add_authored(&mut r, doc, 3, json!({"type":"nurbs_curve","id":"tail","degree":2,
            "knots":[0.,0.,0.,0.4,1.,1.,1.],
            "controls":[[x,radius,0.,1.25],[x-2.,5.,0.,0.75],[x-4.,8.,1.,1.5],[x-6.,9.,2.,1.75]],"closed":false}));
        let before = rpc(&mut r,doc,checkpoint(4));
        let change = rpc(&mut r,doc,execute(join_selection(&["lead","tail","arc"],false),4));
        if !valid {
            assert_eq!(change["ok"],false,"{change}");
            assert_eq!(rpc(&mut r,doc,checkpoint(4)),before);
            continue;
        }
        assert_eq!(change["revision"],5,"{change}");
        let view = rpc(&mut r,doc,read(5));
        let rows = view["result"]["documentGraph"]["objects"].as_array().unwrap();
        assert_eq!(rows.len(),1);
        assert_eq!(rows[0]["entityId"],"joined");
        assert_eq!(rows[0]["layer"],LAYER);
        assert_eq!(view["result"]["views"][0]["display"]["status"],"ready");
        let before_session = KernelSessionV2::import_checkpoint_json("before",archive(&before)).unwrap();
        let saved = rpc(&mut r,doc,checkpoint(5));
        let joined = KernelSessionV2::import_checkpoint_json("shuffled",archive(&saved)).unwrap();
        let curve = spline(&joined,"joined").translate(-origin);
        let tail = spline(&before_session,"tail").translate(-origin);
        assert_eq!(curve.domain(),(0.,3.));assert!(!curve.closed);
        assert!(curve.evaluate(0.).distance(free-origin)<1e-12);
        assert!(curve.evaluate(3.).distance(tail_end-origin)<1e-12);
        assert!(curve.control_points.iter().any(|pole| pole.weight != 1.));
        for i in 0..=32 {
            let f = f64::from(i)/32.;
            assert!(curve.evaluate(f).distance((free-origin).lerp(start-origin,f))<1e-12);
            assert!((curve.evaluate(1.+f).length()-radius).abs()<1e-12);
            assert!(curve.evaluate(2.+f).distance(tail.evaluate(f))<1e-12);
        }
        let ordered_doc = format!("{doc}-ordered");
        assert_eq!(rpc(&mut r,&ordered_doc,json!({"op":"stage_open","archive":archive(&before)}))["revision"],4);
        assert_eq!(rpc(&mut r,&ordered_doc,execute(join_selection(&["lead","arc","tail"],false),4))["revision"],5);
        let ordered = rpc(&mut r,&ordered_doc,checkpoint(5));
        let ordered = KernelSessionV2::import_checkpoint_json("ordered",archive(&ordered)).unwrap();
        assert_eq!(spline(&joined,"joined"),spline(&ordered,"joined"));
        let cold = format!("{doc}-cold");
        assert_eq!(rpc(&mut r,&cold,json!({"op":"stage_open","archive":archive(&saved)}))["revision"],5);
        assert_eq!(archive(&rpc(&mut r,&cold,checkpoint(5))),archive(&saved));
        assert_eq!(rpc(&mut r,&cold,execute(json!({"type":"undo"}),5))["revision"],6);
        let undo = rpc(&mut r,&cold,checkpoint(6));
        let undo = KernelSessionV2::import_checkpoint_json("undo",archive(&undo)).unwrap();
        assert_eq!(undo.document_graph(),before_session.document_graph());
        for id in ["lead","arc","tail"] {
            let id = EntityIdV2(id.into());
            assert_eq!(undo.entity(&id),before_session.entity(&id));
        }
        assert!(undo.entity(&EntityIdV2("joined".into())).is_none());
        assert_eq!(rpc(&mut r,&cold,execute(json!({"type":"redo"}),6))["revision"],7);
        let redo = rpc(&mut r,&cold,read(7));
        assert_eq!(redo["result"]["views"],view["result"]["views"]);
        assert_eq!(redo["result"]["documentGraph"],view["result"]["documentGraph"]);
    }
}

#[test]
fn shuffled_ring_uses_the_first_pick_without_guessing_a_branched_chain() {
    let p = |x,y| Vec3::new(x,y,0.);
    for (doc, branch) in [("join-shuffled-ring",None),("join-shuffled-branch",Some(0.)),
        ("join-shuffled-near-choice",Some(2e-10))] {
        let mut r = KernelDocumentRegistryV2::default();
        let gap = if branch.is_some_and(|gap| gap != 0.) {-5e-10} else {0.};
        setup(&mut r,doc,
            json!({"type":"line","id":"lead","start":p(4.,-2.),"end":p(4.,gap)}),
            json!({"type":"arc","id":"arc","placement":Plane::xy(),"radius":4.,
                "angles":{"min":0.,"max":std::f64::consts::FRAC_PI_2}}));
        add_authored(&mut r,doc,3,json!({"type":"line","id":"tail","start":p(0.,4.),"end":p(-4.,0.)}));
        add_authored(&mut r,doc,4,json!({"type":"line","id":"last","start":p(-4.,0.),"end":p(4.,-2.)}));
        if let Some(gap) = branch {
            add_authored(&mut r,doc,5,json!({"type":"line","id":"branch","start":p(4.,gap),"end":p(8.,3.)}));
            let before = rpc(&mut r,doc,checkpoint(6));
            let rejected = rpc(&mut r,doc,execute(join_selection(&["tail","lead","last","arc","branch"],false),6));
            assert_eq!(rejected["ok"],false,"{rejected}");
            assert!(rejected["error"]["message"].as_str().unwrap().contains("more than one possible continuation"));
            assert_eq!(rpc(&mut r,doc,checkpoint(6)),before);
            continue;
        }
        let reply = rpc(&mut r,doc,execute(join_selection(&["tail","lead","last","arc"],true),5));
        assert_eq!(reply["revision"],6,"{reply}");
        let checkpoint = rpc(&mut r,doc,checkpoint(6));
        let scene = KernelSessionV2::import_checkpoint_json("ring",archive(&checkpoint)).unwrap();
        let curve = spline(&scene,"joined");
        assert!(curve.closed);
        assert_eq!(curve.domain(),(0.,4.));
        for (t, point) in [(0.,p(0.,4.)),(1.,p(-4.,0.)),(2.,p(4.,-2.)),(3.,p(4.,0.)),(4.,p(0.,4.))] {
            assert!(curve.evaluate(t).distance(point)<1e-12);
        }
    }
}

#[test]
fn closed_d_ring_can_follow_its_first_pick_without_confusing_reversal_with_branching() {
    let p = |x,y| Vec3::new(x,y,0.);
    for (doc, sources, line_first) in [
        ("join-diameter-first",["a","b"],true),
        ("join-semicircle-first",["b","a"],false),
    ] {
        let mut r = KernelDocumentRegistryV2::default();
        setup(&mut r,doc,
            json!({"type":"line","id":"a","start":p(1.,0.),"end":p(-1.,0.)}),
            json!({"type":"arc","id":"b","placement":Plane::xy(),"radius":1.,
                "angles":{"min":0.,"max":std::f64::consts::PI}}));
        let before = rpc(&mut r,doc,checkpoint(3));
        let reply = rpc(&mut r,doc,execute(join_selection(&sources,true),3));
        assert_eq!(reply["revision"],4,"{reply}");
        let saved = rpc(&mut r,doc,checkpoint(4));
        let cold = format!("{doc}-cold");
        assert_eq!(rpc(&mut r,&cold,json!({"op":"stage_open","archive":archive(&saved)}))["revision"],4);
        let session = KernelSessionV2::import_checkpoint_json("d-ring",archive(&saved)).unwrap();
        let ring = spline(&session,"joined");
        assert!(ring.closed);
        assert!(ring.start_point().distance(p(1.,0.)) < 1e-12);
        assert_eq!(ring.start_point(),ring.end_point());
        assert!(ring.evaluate(1.).distance(p(-1.,0.)) < 1e-12);
        let [line_t,arc_t] = if line_first {[0.5,1.5]} else {[1.5,0.5]};
        assert!(ring.evaluate(line_t).distance(p(0.,0.)) < 1e-12);
        assert!(ring.evaluate(arc_t).distance(p(0.,1.)) < 1e-12);
        let view = rpc(&mut r,&cold,read(4));
        assert_eq!(view["result"]["documentGraph"]["objects"][0]["layer"],LAYER);
        assert_eq!(view["result"]["views"][0]["display"]["status"],"ready","{view}");
        assert_eq!(rpc(&mut r,&cold,execute(json!({"type":"undo"}),4))["revision"],5);
        let undone = rpc(&mut r,&cold,checkpoint(5));
        let old = KernelSessionV2::import_checkpoint_json("d-ring-source",archive(&before)).unwrap();
        let un = KernelSessionV2::import_checkpoint_json("d-ring-undo",archive(&undone)).unwrap();
        assert_eq!(un.document_graph(),old.document_graph());
        for id in ["a","b"] {
            let id = EntityIdV2(id.into());
            assert_eq!(un.entity(&id),old.entity(&id));
        }
        assert_eq!(rpc(&mut r,&cold,execute(json!({"type":"redo"}),5))["revision"],6);
        assert_eq!(rpc(&mut r,&cold,read(6))["result"]["views"],view["result"]["views"]);
    }
}
