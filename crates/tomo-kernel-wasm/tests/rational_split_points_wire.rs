use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelEntityV2},
        session::{session_document::{DocumentGeometryV2, DocumentGraphV2}, KernelSessionV2},
        Curve3D,
    },
    ControlPoint, NurbsCurve,
};

const WALLS: &str = "00000000-0000-0000-0000-000000000010";

fn rpc(r: &mut KernelDocumentRegistryV2, doc: &str, mut request: Value) -> Value {
    request["protocolVersion"] = json!(2);
    request["documentId"] = json!(doc);
    let input = request.to_string();
    let output = run_session_command_v2(r,&input);
    if std::env::var_os("TOMO_RATIONAL_SPLIT_POINTS_WITNESS").is_some() {
        println!("RATIONAL_SPLIT_POINTS_WIRE {}",json!([input,output]));
    }
    serde_json::from_str(&output).unwrap()
}

fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    rpc(r,doc,json!({"op":"execute","expectedRevision":rev,"command":command}))
}

fn archive(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let result = rpc(r,doc,json!({"op":"checkpoint","expectedRevision":rev}));
    assert_eq!(result["ok"],true,"{result}");
    result["result"]["archive"].as_str().unwrap().to_owned()
}

fn committed_views(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, ids: &[&str]) -> Value {
    Value::Array(ids.iter().map(|id| {
        // Batch entityIds is scoped to an active preview lease. After commit
        // read each real resident separately at the re-opened revision.
        let reply = rpc(r,doc,json!({"op":"read","expectedRevision":revision,
            "entityId":id,"chordTolerance":0.001}));
        assert_eq!(reply["ok"],true,"{reply}");
        let [view] = reply["result"]["views"].as_array().unwrap().as_slice() else {
            panic!("expected one committed view for {id}: {reply}");
        };
        assert_eq!(view["entityId"],*id);
        view.clone()
    }).collect())
}

fn walls_layer() -> Value {
    json!({"id":WALLS,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}

fn initialize(r: &mut KernelDocumentRegistryV2, doc: &str, source: &NurbsCurve) {
    assert_eq!(rpc(r,doc,json!({"op":"open"}))["ok"],true);
    assert_eq!(execute(r,doc,0,json!({"type":"document_edit","edit":{"kind":"initialize","edit":walls_layer()}}))["ok"],true);
    let controls = source.control_points.iter().map(|p| [p.pos.x,p.pos.y,p.pos.z,p.weight]).collect::<Vec<_>>();
    let reply = execute(r,doc,1,json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":WALLS,"object_id":"00000000-0000-0000-0000-000000000011","geometry":{
            "type":"nurbs_curve","id":"rail","degree":source.degree,"knots":source.knots,
            "controls":controls,"closed":source.closed
        }
    }}}));
    assert_eq!(reply["revision"],2,"{reply}");
    assert_eq!(reply["ok"],true,"{reply}");
}

fn tilted() -> Plane {
    Plane { origin:Vec3::new(13.,-4.,7.),x_axis:Vec3::unit_x(),
        y_axis:Vec3::new(0.,0.6,0.8),normal:Vec3::new(0.,-0.8,0.6) }
}

fn command(points: &[Vec3], cutters: &[&str]) -> Value {
    let p = tilted();
    // A perpendicular active construction plane must not project a true
    // explicit world point off the authored spline.
    let chart = Plane { y_axis:p.normal,normal:-p.y_axis,..p };
    json!({"type":"replace_exact","edit":{"operation":"split_batch","targets":["rail"],
        "cutters":cutters,"points":points,"chart":chart,"output_prefix":"split"}})
}

fn curve<'a>(s: &'a KernelSessionV2, id: &str) -> &'a NurbsCurve {
    let Some(KernelEntityV2::Curve { curve:Curve3D::NurbsCurve { curve },.. }) = s.entity(&EntityIdV2(id.into()))
        else { panic!("expected a native rational curve {id}") };
    curve
}

fn layer_of<'a>(s: &'a KernelSessionV2, name: &str) -> &'a str {
    let row = s.document_graph().unwrap().objects.iter().find(|row|
        matches!(&row.geometry,DocumentGeometryV2::SessionEntity { id } if id.0 == name)
    ).expect("missing authored output row");
    &row.layer.0
}

#[test]
fn weighted_tilted_cubic_point_split_stages_real_native_pieces_and_cold_replays_once() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "weighted-point-split";
    let p = tilted();
    let c = NurbsCurve::new(3,vec![-3.,-3.,-3.,-3.,0.25,7.,7.,7.,7.],
        [(0.,0.,0.8),(1.,2.,0.5),(3.,1.,1.),(4.,-1.,0.75),(6.,1.,2.)].into_iter()
            .map(|(x,y,w)| ControlPoint::new(p.point_at(x,y),w)).collect(),false).unwrap();
    initialize(&mut r,doc,&c);
    let (u,v) = (-1.125,3.625);
    let (a,b) = (c.evaluate(u),c.evaluate(v));
    let before = archive(&mut r,doc,2);
    let rejected = execute(&mut r,doc,2,command(&[a,b+p.normal*0.005],&[]));
    assert_eq!(rejected["ok"],false,"{rejected}");
    assert!(rejected["error"]["message"].as_str().unwrap().contains("outside the authored spline"),"{rejected}");
    assert_eq!(archive(&mut r,doc,2),before);

    let ids = ["split:0:0","split:0:1","split:0:2"];
    let preview = execute(&mut r,doc,2,json!({"type":"preview","owner":"rational-split-points","base_revision":2,
        "edit":command(&[b,a],&[])})); // geometric order, not click order
    assert_eq!(preview["ok"],true,"{preview}");
    let staged = &preview["result"]["reply"]["output"];
    assert_eq!(staged["change"]["upserted"],json!(ids));
    assert_eq!(staged["change"]["removed"],json!(["rail"]));
    let lease = &staged["lease"];
    let ghosts = rpc(&mut r,doc,json!({"op":"read","expectedRevision":2,"chordTolerance":0.001,
        "entityIds":ids,"previewLease":lease}));
    assert_eq!(ghosts["ok"],true,"{ghosts}");
    let views = ghosts["result"]["views"].as_array().unwrap();
    for (id,view) in ids.iter().zip(views) {
        assert_eq!(view["entityId"],*id);
        assert_eq!(view["display"]["representation"],"nurbs_polyline");
        assert_eq!(view["display"]["status"],"ready");
    }
    assert_eq!(views.len(),ids.len());
    assert_eq!(archive(&mut r,doc,2),before);
    let committed = execute(&mut r,doc,2,json!({"type":"commit_preview","lease":lease}));
    assert_eq!(committed["revision"],3,"{committed}");
    let saved = archive(&mut r,doc,3);

    let cold_doc = "weighted-point-cold";
    let opened = rpc(&mut r,cold_doc,json!({"op":"stage_open","archive":saved}));
    assert_eq!(opened["ok"],true,"{opened}");
    assert_eq!(committed_views(&mut r,cold_doc,3,&ids),ghosts["result"]["views"]);
    let state = KernelSessionV2::import_checkpoint_json("weighted-point-inspect",&saved).unwrap();
    assert!(state.entity(&EntityIdV2("rail".into())).is_none());
    for (name,[lo,hi]) in ids.into_iter().zip([[-3.,u],[u,v],[v,7.]]) {
        let part = curve(&state,name);
        assert_eq!(part.degree,3);
        let (from,to) = part.domain();
        assert!((from-lo).abs() < 1e-10 && (to-hi).abs() < 1e-10);
        assert!(!part.closed);
        assert_eq!(layer_of(&state,name),WALLS);
        for t in [from,from.midpoint(to),to] { assert!(part.evaluate(t).distance(c.evaluate(t)) <= 1e-9); }
    }
    assert_eq!(curve(&state,ids[0]).control_points.first(),c.control_points.first());
    assert!(curve(&state,ids[1]).knots.contains(&0.25));
    assert_eq!(curve(&state,ids[2]).control_points.last(),c.control_points.last());

    let undid = execute(&mut r,cold_doc,3,json!({"type":"undo"}));
    assert_eq!(undid["revision"],4,"{undid}");
    let undone = KernelSessionV2::import_checkpoint_json("weighted-point-undone",&archive(&mut r,cold_doc,4)).unwrap();
    assert_eq!(curve(&undone,"rail"),&c);
    assert_eq!(layer_of(&undone,"rail"),WALLS);
    assert!(ids.iter().all(|id| undone.entity(&EntityIdV2(id.to_string())).is_none()));
    let redid = execute(&mut r,cold_doc,4,json!({"type":"redo"}));
    assert_eq!(redid["revision"],5,"{redid}");
    let redone = KernelSessionV2::import_checkpoint_json("weighted-point-redone",&archive(&mut r,cold_doc,5)).unwrap();
    assert_eq!(state.document_graph(),redone.document_graph());
    for name in ids { assert_eq!(curve(&state,name),curve(&redone,name)); }
}

#[test]
fn native_point_entity_is_a_valid_cutter_but_two_true_parameters_are_not_guessed() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "weighted-point-self-cross";
    let s = |x,y| Vec3::new(x+3.,y-2.,x+2.*y+5.);
    let c = NurbsCurve::new(3,vec![0.,0.,0.,0.,1.,1.,1.,1.],
        [(9.,0.,1.),(-14.,6.,0.5),(-3.5,-5.,2.),(9.,9.,1.)].into_iter()
            .map(|(x,y,w)| ControlPoint::new(s(x,y),w)).collect(),false).unwrap();
    initialize(&mut r,doc,&c);
    let crossing = s(0.,0.);
    assert!(c.evaluate(0.25).distance(crossing) <= 1e-12 && c.evaluate(0.75).distance(crossing) <= 1e-12);
    let unique = s(-48./19.,-24./19.);
    assert_eq!(execute(&mut r,doc,2,json!({"type":"point","id":"station","point":unique}))["ok"],true);
    let before = archive(&mut r,doc,3);
    let rejected = execute(&mut r,doc,3,command(&[crossing],&["station"]));
    assert_eq!(rejected["ok"],false,"{rejected}");
    assert!(rejected["error"]["message"].as_str().unwrap().contains("multiple spline parameters"),"{rejected}");
    assert_eq!(archive(&mut r,doc,3),before);
    let split = execute(&mut r,doc,3,command(&[],&["station"]));
    assert_eq!(split["revision"],4,"{split}");
    assert_eq!(split["result"]["reply"]["output"]["change"]["removed"],json!(["rail"]));
    let cold = KernelSessionV2::import_checkpoint_json("cross-with-cutter-cold",&archive(&mut r,doc,4)).unwrap();
    assert!(cold.entity(&EntityIdV2("station".into())).is_some());
    let left = curve(&cold,"split:0:0");
    let right = curve(&cold,"split:0:1");
    let (_,end) = left.domain();
    assert!((end-0.5).abs() < 1e-10);
    assert_eq!(right.domain().0,end);
    assert!(left.evaluate(end).distance(unique) <= 1e-9);
    assert_eq!(layer_of(&cold,"split:0:0"),WALLS);
    assert_eq!(layer_of(&cold,"split:0:1"),WALLS);
}

#[test]
fn true_periodic_spline_stays_one_native_interval_across_its_original_seam() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "periodic-point-split";
    let p = tilted();
    let a = ControlPoint::new(p.point_at(0.,0.),1.);
    let b = ControlPoint::new(p.point_at(4.,0.),0.5);
    let c = ControlPoint::new(p.point_at(4.,4.),1.);
    let d = ControlPoint::new(p.point_at(0.,4.),2.);
    let rail = NurbsCurve::new(2,vec![-0.5,-0.25,0.,0.25,0.5,0.75,1.,1.25,1.5],vec![d,a,b,c,d,a],true).unwrap();
    initialize(&mut r,doc,&rail);
    let result = execute(&mut r,doc,2,command(&[rail.evaluate(0.75),rail.evaluate(0.25)],&[]));
    let change = &result["result"]["reply"]["output"]["change"];
    assert_eq!(change["upserted"],json!(["split:0:0","split:0:1"]),"{result}");
    assert_eq!(change["removed"],json!(["rail"]),"{result}");
    let saved = archive(&mut r,doc,3);
    let loaded = rpc(&mut r,"periodic-point-cold",json!({"op":"stage_open","archive":saved}));
    assert_eq!(loaded["ok"],true,"{loaded}");
    let cold = KernelSessionV2::import_checkpoint_json("periodic-point-inspect",&saved).unwrap();
    let first = curve(&cold,"split:0:0");
    let wrap = curve(&cold,"split:0:1");
    assert_eq!(first.domain(),(0.25,0.75));
    assert_eq!(wrap.domain(),(0.75,1.25));
    assert!(!wrap.closed && wrap.evaluate(1.125).distance(rail.evaluate(0.125)) <= 1e-9);
    assert_eq!(layer_of(&cold,"split:0:0"),WALLS);
    assert_eq!(layer_of(&cold,"split:0:1"),WALLS);
}

#[test]
fn point_split_keeps_a_weighted_plane_at_a_large_world_offset() {
    let doc = "weighted-point-far-plane";
    let mut r = KernelDocumentRegistryV2::default();
    let y = 100_000_000.;
    let w = 1.3;
    let rail = NurbsCurve::new(2, vec![0.,0.,0.,1.,1.,1.], vec![
        ControlPoint::new(Vec3::new(0.,y,0.),1.),
        ControlPoint::new(Vec3::new(2.,y,1.),w),
        ControlPoint::new(Vec3::new(4.,y,0.),1.),
    ],false).unwrap();
    initialize(&mut r,doc,&rail);
    let point = Vec3::new(2.,y,w/(1.+w));
    let ids = ["split:0:0","split:0:1"];
    let result = execute(&mut r,doc,2,command(&[point],&[]));
    assert_eq!(result["revision"],3,"{result}");
    assert_eq!(result["result"]["reply"]["output"]["change"]["upserted"],json!(ids));
    let saved = archive(&mut r,doc,3);
    let cold_doc = "weighted-point-far-plane-cold";
    assert_eq!(rpc(&mut r,cold_doc,json!({"op":"stage_open","archive":saved}))["ok"],true);
    let read = committed_views(&mut r,cold_doc,3,&ids);
    assert!(read.as_array().unwrap().iter().all(|p|p["display"]["status"]=="ready"),"{read}");
    let state = KernelSessionV2::import_checkpoint_json("weighted-point-far-plane-inspect",&saved).unwrap();
    let origin = Vec3::new(0.,y,0.);
    let local = rail.translate(-origin);
    for (id,interval) in ids.into_iter().zip([(0.,0.5),(0.5,1.)]) {
        let part = curve(&state,id);
        assert_eq!(part.domain(),interval);
        assert!(part.control_points.iter().all(|p|p.pos.y==y));
        assert_eq!(layer_of(&state,id),WALLS);
        let part = part.translate(-origin);
        for i in 0..=32 {
            let u = interval.0+(interval.1-interval.0)*f64::from(i)/32.;
            assert!(part.evaluate(u).distance(local.evaluate(u)) <= 1e-9);
        }
    }
    assert_eq!(curve(&state,ids[0]).control_points.first(),rail.control_points.first());
    assert_eq!(curve(&state,ids[1]).control_points.last(),rail.control_points.last());
    assert_eq!(execute(&mut r,cold_doc,3,json!({"type":"undo"}))["revision"],4);
    let undone = KernelSessionV2::import_checkpoint_json("weighted-point-far-plane-undo",&archive(&mut r,cold_doc,4)).unwrap();
    assert_eq!(curve(&undone,"rail"),&rail);
}

#[test]
fn ordinary_fifths_periodic_spline_splits_on_both_sides_or_on_its_native_seam() {
    let p = tilted();
    let poles = [(0.,0.,1.),(3.,0.,0.7),(5.,2.,1.),(3.,5.,0.7),(0.,4.,1.)]
        .map(|(x,y,w)| ControlPoint::new(p.point_at(x,y),w));
    let rail = NurbsCurve::from_weighted_control_points(&poles,2,true).unwrap();
    assert_eq!(rail.knots,&[-0.4,-0.2,0.,0.2,0.4,0.6,0.8,1.,1.2,1.4]);
    assert!(rail.evaluate(0.).distance(rail.evaluate(1.)) <= 1e-9);
    // The typed creation command currently requires exact binary knot
    // translations, which the two ends of an ordinary 1/5 period lack.
    // Use the actual native import transaction for this existing spline:
    // the source graph and knot vector are checked before export/cold-open.
    let mut imported = KernelSessionV2::new("weighted-fifths-import").unwrap();
    let graph: DocumentGraphV2 = serde_json::from_value(json!({
        "schema":"tomo.document-graph/1","unit_system":4,"metres_per_unit":1.,"source_omissions":[],
        "layers":[walls_layer()],"materials":[],"groups":[],"definitions":[],"instances":[],
        "objects":[{"id":"00000000-0000-0000-0000-000000000011","name":"Weighted fifths",
            "owner":{"kind":"model"},"mode":"normal","layer":WALLS,"material":null,"material_source":"layer",
            "geometry":{"kind":"session_entity","id":"rail"}}]
    })).unwrap();
    let rev = imported.import_document_atomic_at(0,graph,vec![KernelEntityV2::Curve {
        id:EntityIdV2("rail".into()),curve:Curve3D::NurbsCurve { curve:rail.clone() },
    }]).unwrap().revision;
    assert_eq!(rev,1);
    let imported_archive = imported.export_checkpoint_json().unwrap();
    for (doc,lo,hi) in [("weighted-fifths-wrap",0.27,0.71),("weighted-fifths-seam",0.,0.71)] {
        let mut r = KernelDocumentRegistryV2::default();
        let open = rpc(&mut r,doc,json!({"op":"stage_open","archive":imported_archive}));
        assert_eq!(open["ok"],true,"{open}");
        assert_eq!(open["revision"],rev);
        let source = KernelSessionV2::import_checkpoint_json("weighted-fifths-source",&archive(&mut r,doc,rev)).unwrap();
        assert_eq!(curve(&source,"rail"),&rail);
        assert_eq!(layer_of(&source,"rail"),WALLS);
        let ids = ["split:0:0","split:0:1"];
        let staged = execute(&mut r,doc,rev,json!({"type":"preview","owner":"weighted-fifths","base_revision":rev,
            "edit":command(&[rail.evaluate(hi),rail.evaluate(lo)],&[])}));
        assert_eq!(staged["ok"],true,"{staged}");
        let output = &staged["result"]["reply"]["output"];
        assert_eq!(output["change"]["upserted"],json!(ids));
        let lease = &output["lease"];
        let ghosts = rpc(&mut r,doc,json!({"op":"read","expectedRevision":rev,"entityIds":ids,
            "previewLease":lease,"chordTolerance":0.001}));
        assert!(ghosts["result"]["views"].as_array().is_some_and(|v|
            v.len()==2 && v.iter().all(|p|p["display"]["status"]=="ready")),"{ghosts}");
        assert_eq!(execute(&mut r,doc,rev,json!({"type":"commit_preview","lease":lease}))["revision"],rev+1);
        let saved = archive(&mut r,doc,rev+1);
        let cold_doc = format!("{doc}-cold");
        assert_eq!(rpc(&mut r,&cold_doc,json!({"op":"stage_open","archive":saved}))["ok"],true);
        assert_eq!(committed_views(&mut r,&cold_doc,rev+1,&ids),ghosts["result"]["views"]);
        let state = KernelSessionV2::import_checkpoint_json("weighted-fifths-inspect",&saved).unwrap();
        assert!(state.entity(&EntityIdV2("rail".into())).is_none());
        for (id,(want_lo,want_hi)) in ids.into_iter().zip([(lo,hi),(hi,lo+1.)]) {
            let piece = curve(&state,id);
            let (a,b) = piece.domain();
            assert!((a-want_lo).abs()<1e-10 && (b-want_hi).abs()<1e-10);
            assert!(!piece.closed);
            assert_eq!(layer_of(&state,id),WALLS);
            for i in 0..=64 {
                let u = a+(b-a)*f64::from(i)/64.;
                assert!(piece.evaluate(u).distance(rail.evaluate(if u>1. {u-1.} else {u})) <= 1e-9);
            }
        }
    }
}

#[test]
fn large_exact_rational_halves_preserve_the_authored_control_net_through_cold_history() {
    let doc="weighted-exact-large-span";
    let mut r=KernelDocumentRegistryV2::default();
    let x=393_216.;
    let p=|x,y,w|ControlPoint::new(Vec3::new(x,y,0.),w);
    let rail=NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,1.],
        vec![p(-x,0.,1.),p(0.,3.,2.),p(x,0.,1.)],false).unwrap();
    initialize(&mut r,doc,&rail);
    let before=archive(&mut r,doc,2);
    let ids=["split:0:0","split:0:1"];
    let q=Vec3::new(0.,2.,0.);
    let staged=execute(&mut r,doc,2,json!({"type":"preview","owner":"weighted-exact-half",
        "base_revision":2,"edit":command(&[q],&[])}));
    assert_eq!(staged["ok"],true,"{staged}");
    let out=&staged["result"]["reply"]["output"];
    let lease=&out["lease"];
    assert_eq!(out["change"]["upserted"],json!(ids));
    assert_eq!(out["change"]["removed"],json!(["rail"]));
    let ghosts=rpc(&mut r,doc,json!({"op":"read","expectedRevision":2,
        "entityIds":ids,"previewLease":lease,"chordTolerance":0.001}));
    let views=ghosts["result"]["views"].as_array().unwrap();
    assert_eq!(views.len(),2);
    assert!(views.iter().all(|view|view["display"]["status"]=="ready"),"{ghosts}");
    assert_eq!(archive(&mut r,doc,2),before);
    assert_eq!(execute(&mut r,doc,2,json!({"type":"commit_preview","lease":lease}))["revision"],3);
    let saved=archive(&mut r,doc,3);
    let scene=KernelSessionV2::import_checkpoint_json("exact-half-inspect",&saved).unwrap();
    let left=curve(&scene,ids[0]);
    let right=curve(&scene,ids[1]);
    assert_eq!(left.knots,&[0.,0.,0.,0.5,0.5,0.5]);
    assert_eq!(right.knots,&[0.5,0.5,0.5,1.,1.,1.]);
    assert_eq!(left.control_points,&[p(-x,0.,1.),p(-x/3.,2.,1.5),p(0.,2.,1.5)]);
    assert_eq!(right.control_points,&[p(0.,2.,1.5),p(x/3.,2.,1.5),p(x,0.,1.)]);
    assert!(ids.iter().all(|id|layer_of(&scene,id)==WALLS));
    let cold="weighted-exact-large-span-cold";
    assert_eq!(rpc(&mut r,cold,json!({"op":"stage_open","archive":saved}))["revision"],3);
    assert_eq!(committed_views(&mut r,cold,3,&ids),ghosts["result"]["views"]);
    assert_eq!(execute(&mut r,cold,3,json!({"type":"undo"}))["revision"],4);
    let undone=KernelSessionV2::import_checkpoint_json("exact-half-undo",&archive(&mut r,cold,4)).unwrap();
    assert_eq!(curve(&undone,"rail"),&rail);
    assert_eq!(execute(&mut r,cold,4,json!({"type":"redo"}))["revision"],5);
    assert_eq!(committed_views(&mut r,cold,5,&ids),ghosts["result"]["views"]);
}
