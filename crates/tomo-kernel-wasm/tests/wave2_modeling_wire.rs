//! Exercise the production JSON boundary, not a second modeling implementation.
//! Each source is authored with public Rust constructors and opened as a real history
//! checkpoint. A consumer can replay the emitted raw requests against the WASM worker.
use serde_json::{json, Value};
use tomo_geom::{Plane, Vec3};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::EntityIdV2,
    measure::{measure, volume_centroid},
    primitives::create_box,
    session::KernelSessionV2,
    sweep_extrude::{
        create_extrude_profile, create_heightfield_solid, create_planar_srf, PlanarProfile,
        ProfileSegment,
    },
    BodyId, BrepBodyV2, Curve3D, Orientation, RigidPlacement, ShellKind, Surface3D,
};
use tomo_nurbs::{ControlPoint, NurbsSurface};

const TOL: f64 = 1e-8;
fn id(s: &str) -> BodyId {
    BodyId(s.into())
}
fn rpc(reg: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"documentId":doc,"protocolVersion":2,"op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let input = request.to_string();
    let output = run_session_command_v2(reg, &input);
    // These are the original serialized request/reply strings, not normalized receipt JSON.
    println!("WAVE2_MODEL_WIRE {}", json!([input, output]));
    serde_json::from_str(&output).unwrap()
}
fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let row = rpc(r, doc, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(row["ok"], true, "{row}");
    row["result"]["archive"].as_str().unwrap().to_owned()
}
fn transact(
    r: &mut KernelDocumentRegistryV2,
    doc: &str,
    bodies: Vec<BrepBodyV2>,
    bad: Value,
    good: Value,
) -> KernelSessionV2 {
    let mut seed = KernelSessionV2::new(format!("{doc}-seed")).unwrap();
    seed.import_bodies_atomic_at(0, bodies).unwrap();
    let source = seed.export_checkpoint_json().unwrap();
    let opened = rpc(r, doc, "stage_open", json!({"archive":source}));
    assert_eq!(opened["revision"], 1, "{opened}");
    let reject = rpc(
        r,
        doc,
        "execute",
        json!({"expectedRevision":0,"command":good}),
    );
    assert_eq!(reject["error"]["code"], "staleRevision", "{reject}");
    let refuse = rpc(
        r,
        doc,
        "execute",
        json!({"expectedRevision":1,"command":bad}),
    );
    assert_eq!(refuse["ok"], false, "{refuse}");
    assert_eq!(refuse["revision"], 1, "{refuse}");
    assert_eq!(
        checkpoint(r, doc, 1),
        source,
        "rejected edit must preserve complete history"
    );
    let ok = rpc(
        r,
        doc,
        "execute",
        json!({"expectedRevision":1,"command":good}),
    );
    assert_eq!(ok["ok"], true, "{ok}");
    assert_eq!(ok["revision"], 2, "{ok}");
    assert_eq!(ok["result"]["reply"]["base_revision"], 1);
    assert_eq!(ok["result"]["reply"]["output"]["kind"], "edited");
    let edited = checkpoint(r, doc, 2);
    let result = KernelSessionV2::import_checkpoint_json(format!("{doc}-check"), &edited).unwrap();
    assert_eq!(result.history_depths(), (2, 0));
    result
}
fn block(name: &str, w: f64, d: f64, h: f64) -> BrepBodyV2 {
    create_box(
        id(name),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        w,
        d,
        h,
    )
    .unwrap()
}
fn rect(frame: Plane, x0: f64, y0: f64, x1: f64, y1: f64) -> PlanarProfile {
    let pts = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    PlanarProfile {
        frame,
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: pts[i],
                end: pts[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    }
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "actual {a}, expected {b}");
}
fn body<'a>(s: &'a KernelSessionV2, name: &str) -> &'a BrepBodyV2 {
    s.body(&EntityIdV2(name.into())).unwrap()
}
fn variable(r: &mut KernelDocumentRegistryV2) {
    let stock = block("beam", 4., 3., 2.);
    let e = &stock
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve,
        Curve3D::Line{start,end} if (start.x,start.y,end.x,end.y)==(0.,0.,0.,0.))
        })
        .unwrap()
        .id;
    let good = json!({"type":"variable_fillet_edge","target":{"body":stock.id,"edge":e},
        "start_radius":0.5,"end_radius":1.0,"new_face":"variable-round"});
    let mut bad = good.clone();
    bad["end_radius"] = json!(300.);
    let result = transact(r, "beam-round", vec![stock], bad, good);
    let rounded = body(&result, "beam");
    assert_eq!(rounded.shells[0].kind, ShellKind::Outer);
    assert!(
        rounded
            .faces
            .iter()
            .any(|f| f.id.0 == "variable-round"
                && matches!(f.surface, Surface3D::NurbsSurface { .. }))
    );
}
fn shell(r: &mut KernelDocumentRegistryV2) {
    let stock = block("room", 6., 4., 3.);
    let side = |direction| {
        &stock
            .faces
            .iter()
            .find(|f| {
                matches!(f.surface,Surface3D::Plane{frame}
        if frame.normal * if f.orientation==Orientation::Forward{1.}else{-1.}==direction)
            })
            .unwrap()
            .id
    };
    let top = side(Vec3::unit_z());
    let right = side(Vec3::unit_x());
    let good = json!({"type":"shell_with_openings","body":stock.id,
        "opening_faces":[top,right],"inward_thickness":0.25});
    let mut bad = good.clone();
    bad["opening_faces"] = json!([top, top]);
    let result = transact(r, "room-shell", vec![stock], bad, good);
    let b = body(&result, "room");
    assert_eq!(
        (b.faces.len(), b.edges.len(), b.vertices.len()),
        (10, 24, 16)
    );
    let m = measure(b).unwrap();
    near(m.volume, 533. / 32.);
    near(m.area, 1117. / 8.);
}
fn chain(r: &mut KernelDocumentRegistryV2) {
    let q = std::f64::consts::FRAC_PI_2;
    let line = |start, end| ProfileSegment::Line { start, end };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            line([0., 0.], [4., 0.]),
            ProfileSegment::Arc {
                center: [4., 1.],
                radius: 1.,
                start_angle: -q,
                sweep_angle: q,
            },
            line([5., 1.], [0., 1.]),
            line([0., 1.], [0., 0.]),
        ],
        holes: vec![],
    };
    let b = create_extrude_profile(id("chain"), &profile, Vec3::new(0., 0., 3.), TOL).unwrap();
    let a = &b
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve,Curve3D::Line{start,end}
        if start==Vec3::new(0.,0.,3.)&&end==Vec3::new(4.,0.,3.))
        })
        .unwrap()
        .id;
    let z = &b
        .edges
        .iter()
        .find(|e| matches!(e.curve,Curve3D::Arc{frame,..}if frame.origin.z==3.))
        .unwrap()
        .id;
    let cmd = json!({"type":"fillet_edge_chain","body":b.id,"edges":[a,z],"radius":1.,"new_face":"chain-round"});
    let mut bad = cmd.clone();
    bad["edges"] = json!([a, a]);
    let s = transact(r, "tangent-chain", vec![b], bad, cmd);
    let out = body(&s, "chain");
    assert_eq!(
        (out.faces.len(), out.edges.len(), out.vertices.len()),
        (7, 14, 9)
    );
    assert!(out
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::Sphere { .. })));
}
fn split(r: &mut KernelDocumentRegistryV2) {
    // Tensor polynomial z=4+12u(1-u)v(1-v)(v-1/2), giving two unequal material volumes.
    let net = (0..3)
        .flat_map(|i| {
            (0..4).map(move |j| {
                ControlPoint::new(
                    Vec3::new(
                        4. * i as f64,
                        4. * j as f64,
                        4. + if i == 1 { [0., -1., 1., 0.][j] } else { 0. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let surface = NurbsSurface::new(
        2,
        3,
        vec![0., 0., 0., 1., 1., 1.],
        vec![0., 0., 0., 0., 1., 1., 1., 1.],
        3,
        4,
        net,
    )
    .unwrap();
    let roof = create_heightfield_solid(id("roof"), Plane::xy(), 8., 12., &surface, TOL).unwrap();
    let cutter = create_planar_srf(
        id("plane"),
        &rect(
            Plane {
                origin: Vec3::new(0., 6., 0.),
                ..Plane::xz()
            },
            0.,
            0.,
            8.,
            8.,
        ),
        TOL,
    )
    .unwrap();
    let face = &roof
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .unwrap()
        .id;
    let cmd = json!({"type":"split_heightfield_by_plane","roof":{"body":roof.id,"face":face},
        "cutter":{"body":cutter.id,"face":cutter.faces[0].id},"outputs":["low","high"]});
    let mut bad = cmd.clone();
    bad["outputs"] = json!(["low", "low"]);
    let original_cutter = cutter.clone();
    let s = transact(r, "cut-cap", vec![roof, cutter], bad, cmd);
    assert!(s.entity(&EntityIdV2("roof".into())).is_none());
    assert_eq!(body(&s, "plane"), &original_cutter);
    let mut vs = ["low", "high"].map(|name| {
        let b = body(&s, name);
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        assert_eq!(b.faces.len(), 6);
        volume_centroid(b, TOL).unwrap().volume
    });
    vs.sort_by(f64::total_cmp);
    near(vs[0], 189.);
    near(vs[1], 195.);
}
fn doorway(r: &mut KernelDocumentRegistryV2) {
    let prism = |name, x0, y0, x1, y1, h| {
        create_extrude_profile(
            id(name),
            &rect(Plane::xy(), x0, y0, x1, y1),
            Vec3::new(0., 0., h),
            TOL,
        )
        .unwrap()
    };
    let cmd = json!({"type":"boolean","operation":"difference","left":"wall","right":"tool"});
    let mut bad = cmd.clone();
    bad["right"] = json!("wall");
    let s = transact(
        r,
        "floor-doorway",
        vec![
            prism("wall", 0., 0., 8., 1., 4.),
            prism("tool", 2., -1., 5., 3., 3.),
        ],
        bad,
        cmd,
    );
    assert!(s.entity(&EntityIdV2("tool".into())).is_none());
    let out = body(&s, "wall");
    assert!(out.faces.iter().all(|f| f.inner_loops.is_empty()));
    let m = measure(out).unwrap();
    near(m.volume, 23.);
    near(m.area, 76.);
}

#[test]
fn wave2_modeling_bridge_transactions() {
    let mut r = KernelDocumentRegistryV2::default();
    chain(&mut r);
    variable(&mut r);
    shell(&mut r);
    split(&mut r);
    doorway(&mut r);
}
