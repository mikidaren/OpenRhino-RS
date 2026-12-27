use serde_json::{json, Value};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::{session_document::DocumentGeometryV2, KernelSessionV2},
    Curve3D,
};

const WALLS: &str = "00000000-0000-0000-0000-000000000010";

fn plane() -> Plane {
    Plane {
        origin: Vec3::new(13., -4., 7.),
        x_axis: Vec3::new(1., 0., 0.),
        y_axis: Vec3::new(0., 0.6, 0.8),
        normal: Vec3::new(0., -0.8, 0.6),
    }
}

fn knife_plane() -> Plane {
    Plane { y_axis: Vec3::new(0., -0.28, 0.96), normal: Vec3::new(0., -0.96, -0.28), ..plane() }
}

fn edge_on() -> Plane {
    let p = plane();
    Plane { y_axis: p.normal, normal: -p.y_axis, ..p }
}

fn circle(id: &str, p: Plane) -> Value {
    json!({"type":"circle","id":id,"placement":p,"radius":4.})
}

fn arc(id: &str, p: Plane, lo: f64, hi: f64) -> Value {
    json!({"type":"arc","id":id,"placement":p,"radius":4.,"angles":{"min":lo,"max":hi}})
}

fn split(chart: Plane, cutters: &[&str]) -> Value {
    json!({"type":"replace_exact","edit":{"operation":"split_batch","targets":["rail"],
        "cutters":cutters,"points":[],"chart":chart,"output_prefix":"split"}})
}

struct Fixture {
    registry: KernelDocumentRegistryV2,
    doc: &'static str,
    rev: u64,
}

impl Fixture {
    fn new(doc: &'static str, rail: Value) -> Self {
        let mut f = Self { registry: KernelDocumentRegistryV2::default(), doc, rev: 0 };
        assert_eq!(f.rpc(json!({"op":"open"}))["ok"], true);
        f.commit(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
            "id":WALLS,"name":"Walls","parent":null,"material":null,"color":[1,2,3,0],
            "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true
        }}}));
        f.commit(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":WALLS,"object_id":"00000000-0000-0000-0000-000000000011","geometry":rail
        }}}));
        f
    }

    fn rpc(&mut self, request: Value) -> Value {
        self.rpc_in(self.doc, request)
    }

    fn rpc_in(&mut self, doc: &str, mut request: Value) -> Value {
        request["protocolVersion"] = json!(2);
        request["documentId"] = json!(doc);
        let input = request.to_string();
        let output = run_session_command_v2(&mut self.registry, &input);
        if std::env::var_os("TOMO_NONCOPLANAR_CIRCULAR_CUTTERS_WITNESS").is_some() {
            println!("NONCOPLANAR_CIRCULAR_CUTTERS_WIRE {}", json!([input, output]));
        }
        serde_json::from_str(&output).unwrap()
    }

    fn execute(&mut self, command: Value) -> Value {
        self.rpc(json!({"op":"execute","expectedRevision":self.rev,"command":command}))
    }

    fn commit(&mut self, command: Value) {
        let reply = self.execute(command);
        assert_eq!(reply["ok"], true, "{reply}");
        self.rev += 1;
        assert_eq!(reply["revision"], self.rev, "{reply}");
    }

    fn archive(&mut self) -> String {
        let reply = self.rpc(json!({"op":"checkpoint","expectedRevision":self.rev}));
        assert_eq!(reply["ok"], true, "{reply}");
        reply["result"]["archive"].as_str().unwrap().into()
    }

    fn reject(&mut self, edit: Value, archive: &str) -> Value {
        let reply = self.execute(edit);
        assert_eq!(reply["ok"], false, "{reply}");
        assert_eq!(self.archive(), archive);
        reply
    }

    fn preview_commit(&mut self, edit: Value, upserted: &[&str], removed: &[&str], before: &str) -> KernelSessionV2 {
        let reply = self.execute(json!({"type":"preview","owner":"spatial-circular-cutters",
            "base_revision":self.rev,"edit":edit}));
        assert_eq!(reply["ok"], true, "{reply}");
        let staged = &reply["result"]["reply"]["output"];
        assert_eq!(staged["change"]["upserted"], json!(upserted));
        assert_eq!(staged["change"]["removed"], json!(removed));
        let lease = &staged["lease"];
        let query = json!({"op":"read","expectedRevision":self.rev,"chordTolerance":0.001,"entityIds":upserted});
        let mut pending = query;
        pending["previewLease"] = lease.clone();
        let preview = self.rpc(pending);
        assert_eq!(preview["ok"], true, "{preview}");
        let views = preview["result"]["views"].as_array().unwrap();
        assert_eq!(views.len(), upserted.len());
        for id in upserted {
            let view = views.iter().find(|view| view["entityId"] == *id).unwrap();
            assert_eq!(view["display"]["representation"], "conic_polyline");
            assert_eq!(view["display"]["status"], "ready");
        }
        if upserted == ["rail"] {
            // Same-ID Extend must show the edited solid curve, not live pre-state.
            let live = self.rpc(json!({"op":"read","expectedRevision":self.rev,"chordTolerance":0.001,"entityId":"rail"}));
            assert_eq!(live["ok"], true, "{live}");
            assert_ne!(live["result"]["views"], preview["result"]["views"]);
        }
        assert_eq!(self.archive(), before);
        self.commit(json!({"type":"commit_preview","lease":lease}));
        let archive = self.archive();
        let cold = format!("{}-cold", self.doc);
        let opened = self.rpc_in(&cold, json!({"op":"stage_open","archive":archive}));
        assert_eq!(opened["ok"], true, "{opened}");
        for ghost in views {
            let after = json!({"op":"read","expectedRevision":self.rev,"chordTolerance":0.001,"entityId":ghost["entityId"]});
            let live = self.rpc(after.clone());
            assert_eq!(live["ok"], true, "{live}");
            assert_eq!(live["result"]["views"].as_array().unwrap().as_slice(), std::slice::from_ref(ghost));
            let reopened = self.rpc_in(&cold, after);
            assert_eq!(reopened["ok"], true, "{reopened}");
            assert_eq!(reopened["result"]["views"].as_array().unwrap().as_slice(), std::slice::from_ref(ghost));
        }
        KernelSessionV2::import_checkpoint_json(cold, &archive).unwrap()
    }
}

fn id(name: &str) -> EntityIdV2 { EntityIdV2(name.into()) }

fn curve<'a>(s: &'a KernelSessionV2, name: &str) -> &'a Curve3D {
    let Some(KernelEntityV2::Curve { curve, .. }) = s.entity(&id(name)) else { panic!("missing curve {name}") };
    curve
}

fn expect_arc(s: &KernelSessionV2, name: &str, p: Plane, expected: [f64; 2]) {
    let Curve3D::Arc { frame, radius, angles } = curve(s, name) else { panic!("expected authored analytic arc") };
    assert_eq!((*frame, *radius), (p, 4.));
    for (a, b) in [angles.min, angles.max].into_iter().zip(expected) {
        assert!((a - b).abs() * radius <= 1e-9, "{name}: actual phase {a} != {b}");
    }
    let row = s.document_graph().unwrap().objects.iter().find(|row|
        matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if id.0 == name)
    ).expect("retained arc must be bound to its authored layer");
    assert_eq!(row.layer.0, WALLS);
}

fn undo_redo(s: &mut KernelSessionV2, before: &str, knives: &[&str], outputs: &[&str]) {
    let old = KernelSessionV2::import_checkpoint_json("before-spatial-circular-edit", before).unwrap();
    let after_graph = s.document_graph().cloned();
    let after = outputs.iter().map(|name| curve(s, name).clone()).collect::<Vec<_>>();
    for name in knives { assert_eq!(curve(s, name), curve(&old, name)); }
    if !outputs.contains(&"rail") { assert!(s.entity(&id("rail")).is_none()); }
    s.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    assert_eq!(s.document_graph(), old.document_graph());
    assert_eq!(curve(s, "rail"), curve(&old, "rail"));
    s.execute(serde_json::from_value(json!({"type":"redo"})).unwrap()).unwrap();
    assert_eq!(s.document_graph(), after_graph.as_ref());
    for (name, expected) in outputs.iter().zip(after) { assert_eq!(curve(s, name), &expected); }
}

#[test]
fn spatial_equal_radius_circles_have_two_isolated_cuts_not_a_projected_overlap() {
    let p = plane();
    let mut f = Fixture::new("spatial-circle-split", circle("rail", p));
    f.commit(circle("dual", knife_plane()));
    f.commit(circle("separated", Plane { origin: p.origin + p.normal * 0.25, ..p }));
    f.commit(circle("overlap", p));
    let before = f.archive();
    f.reject(split(p, &["separated"]), &before);
    let overlap = f.reject(split(p, &["overlap"]), &before);
    assert!(overlap.to_string().contains("shares the circular support"), "{overlap}");
    let pieces = ["split:0:0", "split:0:1"];
    let mut cold = f.preview_commit(split(p, &["separated", "dual"]), &pieces, &["rail"], &before);
    expect_arc(&cold, pieces[0], p, [0., PI]);
    expect_arc(&cold, pieces[1], p, [PI, TAU]);
    undo_redo(&mut cold, &before, &["dual", "separated", "overlap"], &pieces);
}

#[test]
fn a_finite_spatial_arc_knife_includes_its_endpoint_but_not_the_other_root() {
    let p = plane();
    let k = knife_plane();
    let lo = -PI / 6.;
    let hi = PI + PI / 6.;
    let mut f = Fixture::new("spatial-finite-arc", arc("rail", p, lo, hi));
    f.commit(arc("short", k, 0., 0.3));
    f.commit(arc("outside", k, 0.3, 0.8));
    f.commit(circle("radial-miss", Plane { origin: k.point_at(0., 1.), ..k }));
    let before = f.archive();
    f.reject(split(p, &["outside", "radial-miss"]), &before);
    let pieces = ["split:0:0", "split:0:1"];
    let cold = f.preview_commit(split(p, &["outside", "radial-miss", "short"]), &pieces, &["rail"], &before);
    expect_arc(&cold, pieces[0], p, [lo, 0.]);
    expect_arc(&cold, pieces[1], p, [0., hi]);
}

#[test]
fn scale_the_nonzero_plane_normal_before_solving_a_shallow_off_center_section() {
    let p = Plane { origin: Vec3::new(0.,0.,0.), x_axis: Vec3::new(1.,0.,0.),
        y_axis: Vec3::new(0.,1.,0.), normal: Vec3::new(0.,0.,1.) };
    let tilt = 1e-18;
    // Rotation about the tilted knife's X direction through local transverse
    // coordinate 3. Both world circle points are at that station, not at zero.
    let k = Plane { origin: Vec3::new(0.,0.,-3.*tilt), x_axis: Vec3::new(0.6,0.8,0.),
        y_axis: Vec3::new(-0.8,0.6,tilt), normal: Vec3::new(0.8*tilt,-0.6*tilt,1.) };
    let mut f = Fixture::new("shallow-spatial-circle", circle("rail", p));
    f.commit(circle("shallow", k));
    // Their projections intersect, but the exact parallel planes don't, even
    // when the separation is smaller than the ordinary point residual budget.
    f.commit(circle("parallel", Plane { origin: Vec3::new(2.,0.,1e-12), ..p }));
    let before = f.archive();
    f.reject(split(p, &["parallel"]), &before);
    let pieces = ["split:0:0", "split:0:1"];
    let cold = f.preview_commit(split(p, &["parallel", "shallow"]), &pieces, &["rail"], &before);
    let [a, b] = [-7_f64.sqrt(), 7_f64.sqrt()].map(|t| (1.8 + 0.8*t).atan2(-2.4 + 0.6*t).rem_euclid(TAU));
    let (a, b) = (a.min(b), a.max(b));
    expect_arc(&cold, pieces[0], p, [a, b]);
    expect_arc(&cold, pieces[1], p, [b, TAU + a]);
}

#[test]
fn spatial_circle_trim_uses_xyz_to_discard_the_right_side_at_identical_uv() {
    for (doc, y) in [("spatial-trim-upper", 4.), ("spatial-trim-lower", -4.)] {
        let p = plane();
        let mut f = Fixture::new(doc, circle("rail", p));
        f.commit(circle("knife", knife_plane()));
        let before = f.archive();
        let edit = json!({"type":"curve_edit","edits":[{"operation":"trim_picked","curve":"rail",
            "cutters":["knife"],"chart":edge_on(),"pick":[0.,0.],"world_picks":[p.point_at(0.,y)],"output_prefix":"keep"}]});
        let mut cold = f.preview_commit(edit, &["keep:1"], &["rail"], &before);
        let want = if y > 0. { [PI,TAU] } else { [0.,PI] };
        expect_arc(&cold, "keep:1", p, want);
        undo_redo(&mut cold, &before, &["knife"], &["keep:1"]);
    }
}

#[test]
fn spatial_arc_extend_stops_at_the_first_actual_forward_contact_and_keeps_its_id() {
    let p = plane();
    let k = knife_plane();
    let lo = -FRAC_PI_2;
    let hi = -PI / 6.;
    let mut f = Fixture::new("spatial-arc-extend", arc("rail", p, lo, hi));
    f.commit(arc("far", k, PI - 0.25, PI + 0.25));
    f.commit(circle("dual", k));
    let before = f.archive();
    // UV alone is at the other end; the true hit selects the authored end,
    // and boundary order must not choose the farther crossing at π.
    let edit = json!({"type":"curve_edit","edits":[{"operation":"extend_picked","curve":"rail",
        "cutters":["far","dual"],"chart":edge_on(),"pick":[0.,0.],"world_pick":p.point_at(4.*hi.cos(),4.*hi.sin())}]});
    let mut cold = f.preview_commit(edit, &["rail"], &[], &before);
    expect_arc(&cold, "rail", p, [lo, 0.]);
    undo_redo(&mut cold, &before, &["far", "dual"], &["rail"]);
}
