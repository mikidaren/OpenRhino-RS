use serde_json::{json, Value};
use std::f64::consts::FRAC_PI_2;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{
        EntityIdV2, FaceTargetV2, KernelCommandV2 as Cmd, KernelPushPullModeV2 as PushMode,
        KernelTransformAxisV2 as Axis,
    },
    measure::{measure, volume_centroid},
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{PlanarProfile, ProfileSegment},
    BodyId, BrepBodyV2, FaceId, LoopId, RigidPlacement,
};
fn p(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn body(s: &str) -> BodyId {
    BodyId(s.into())
}
fn entity(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn target(s: &str, f: &str) -> FaceTargetV2 {
    FaceTargetV2 {
        body: body(s),
        face: FaceId(f.into()),
    }
}
fn bx(s: &str, origin: Vec3, w: f64, d: f64, h: f64) -> Cmd {
    Cmd::Box {
        id: body(s),
        placement: RigidPlacement::try_from(Plane {
            origin,
            ..Plane::xy()
        })
        .unwrap(),
        width: w,
        depth: d,
        height: h,
    }
}
fn stock() -> Cmd {
    bx("stock", Vec3::zero(), 2., 3., 4.)
}
fn partition() -> Cmd {
    Cmd::PartitionFaceRect {
        target: target("stock", "f1"),
        min_uv: [2., 2.],
        max_uv: [6., 4.],
        new_face: FaceId("patch".into()),
    }
}
fn push(d: f64) -> Cmd {
    Cmd::PushPull {
        target: target("stock", "patch"),
        signed_distance: d,
    }
}
fn explicit_push(body_id: &str, face: &str, d: f64, mode: PushMode) -> Cmd {
    Cmd::PushPullWithMode {
        target: target(body_id, face),
        signed_distance: d,
        mode,
    }
}
fn profile() -> PlanarProfile {
    let q = [[0., 0.], [4., 0.], [4., 2.], [0., 2.]];
    PlanarProfile {
        frame: Plane::xy(),
        outer: (0..4)
            .map(|i| ProfileSegment::Line {
                start: q[i],
                end: q[(i + 1) % 4],
            })
            .collect(),
        holes: vec![],
    }
}
fn extrude(both: bool) -> Cmd {
    Cmd::ExtrudeProfileOptions {
        id: body("prism"),
        profile: profile(),
        direction: p(3., 0., 4.),
        distance: 5.,
        both_sides: both,
    }
}
fn arr(names: &[&str], step: Vec3) -> Cmd {
    Cmd::ArrayLinear {
        body: body("stock"),
        new_bodies: names.iter().map(|n| body(n)).collect(),
        world_step: step,
    }
}
fn snapshot(s: &KernelSessionV2) -> Value {
    json!(s
        .entities()
        .map(|(id, e)| (id.0.clone(), serde_json::to_value(e).unwrap()))
        .collect::<serde_json::Map<_, _>>())
}
fn execute(s: &mut KernelSessionV2, cmd: &Cmd) -> Value {
    let wire = serde_json::to_value(cmd).unwrap();
    let decoded: Cmd = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(&decoded, cmd);
    assert!(decoded.is_mutating());
    let rev = s.revision();
    let r = s
        .execute_at(rev, decoded)
        .unwrap_or_else(|e| panic!("command {wire}: {e:?}"));
    assert_eq!(r.revision, rev + 1);
    serde_json::to_value(r).unwrap()
}
fn refusal(s: &mut KernelSessionV2, cmd: Cmd) -> Value {
    let before = s.export_checkpoint_json().unwrap();
    let wire = serde_json::to_value(&cmd).unwrap();
    let e = s
        .execute(serde_json::from_value(wire.clone()).unwrap())
        .unwrap_err();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    json!({"command":wire,"error":format!("{e:?}"),"checkpoint_unchanged":true})
}
fn metrics(b: &BrepBodyV2) -> Value {
    let m = volume_centroid(b, 1e-8).unwrap();
    let full = match measure(b) {
        Ok(x) => json!({"area":x.area,"volume":x.volume,"centroid":x.centroid,"bounds":x.bounds}),
        Err(e) => json!({"error":format!("{e:?}")}),
    };
    json!({"volume":m.volume,"centroid":m.centroid,"full":full,"topology":[b.vertices.len(),b.edges.len(),b.faces.len()]})
}
fn emit_step(b: &BrepBodyV2) -> Value {
    let mut rows = serde_json::Map::new();
    for (s, n) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
        let result = match write_step(b, s) {
            Ok(raw) => match read_step(&raw) {
                Ok(back) => {
                    let m = metrics(&back);
                    json!({"text":raw,"cold":m})
                }
                Err(e) => json!({"text":raw,"cold_error":format!("{e:?}")}),
            },
            Err(e) => json!({"error":format!("{e:?}")}),
        };
        rows.insert(n.into(), result);
    }
    json!(rows)
}
fn scenario(commands: Vec<Cmd>, negatives: Vec<Cmd>, exports: &[&str]) -> Value {
    let mut s = KernelSessionV2::new("j3-portable").unwrap();
    let mut saved = vec![snapshot(&s)];
    let mut receipts = vec![];
    for c in &commands {
        receipts.push(execute(&mut s, c));
        saved.push(snapshot(&s));
    }
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("j3-cold", &cp).unwrap();
    assert_eq!(cp, cold.export_checkpoint_json().unwrap());
    for n in (0..commands.len()).rev() {
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(snapshot(&cold), saved[n]);
    }
    let undo = cold.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("j3-cold-redo", &undo).unwrap();
    for n in 1..=commands.len() {
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(snapshot(&cold), saved[n]);
    }
    let redo = cold.export_checkpoint_json().unwrap();
    let mut out_metrics = serde_json::Map::new();
    let mut raw_steps = serde_json::Map::new();
    for (id, e) in s.entities() {
        if let Some(b) = e.body() {
            out_metrics.insert(id.0.clone(), metrics(b));
        }
    }
    for n in exports {
        raw_steps.insert((*n).into(), emit_step(s.body(&entity(n)).unwrap()));
    }
    let refusal_rows = negatives
        .into_iter()
        .map(|x| refusal(&mut s, x))
        .collect::<Vec<_>>();
    assert_eq!(s.export_checkpoint_json().unwrap(), cp);
    json!({"commands":commands,"receipts":receipts,"checkpoint":cp,"cold_undo_checkpoint":undo,"cold_redo_checkpoint":redo,"cold_steps":commands.len(),"entities":saved.last().unwrap(),"metrics":out_metrics,"step":raw_steps,"negative":refusal_rows})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw: &str) -> Vec<u8> {
    let _: Value = serde_json::from_str(raw).unwrap();
    let mut o = serde_json::Map::new();
    let stock_big = || bx("stock", Vec3::zero(), 8., 6., 4.);
    let bad_partition = Cmd::PartitionFaceRect {
        target: target("stock", "f1"),
        min_uv: [0., 2.],
        max_uv: [6., 4.],
        new_face: FaceId("invalid".into()),
    };
    o.insert(
        "partition".into(),
        scenario(vec![stock_big(), partition()], vec![push(-5.)], &["stock"]),
    );
    o.insert(
        "protrusion".into(),
        scenario(vec![stock_big(), partition(), push(1.)], vec![], &["stock"]),
    );
    o.insert(
        "recess".into(),
        scenario(
            vec![stock_big(), partition(), push(-1.)],
            vec![],
            &["stock"],
        ),
    );
    o.insert(
        "through".into(),
        scenario(
            vec![
                stock_big(),
                partition(),
                explicit_push("stock", "patch", -4., PushMode::Extrude),
            ],
            vec![],
            &["stock"],
        ),
    );
    o.insert(
        "inset".into(),
        scenario(
            vec![
                stock_big(),
                Cmd::InsetFace {
                    target: target("stock", "f1"),
                    distance: 1.,
                    new_face: FaceId("patch".into()),
                },
                explicit_push("stock", "patch", 1., PushMode::Extrude),
            ],
            vec![],
            &["stock"],
        ),
    );
    o.insert(
        "extend".into(),
        scenario(
            vec![
                stock_big(),
                explicit_push("stock", "f1", 1., PushMode::Extend),
            ],
            vec![explicit_push("stock", "f1", 1., PushMode::Extrude)],
            &["stock"],
        ),
    );
    o.insert(
        "partition-negative".into(),
        scenario(
            vec![stock_big()],
            vec![
                bad_partition,
                Cmd::InsetFace {
                    target: target("stock", "f1"),
                    distance: 3.,
                    new_face: FaceId("bad".into()),
                },
            ],
            &[],
        ),
    );
    let a = [p(1., 2., 3.), p(3., 2., 3.), p(2., 4., 3.)];
    let c = [p(10., 20., 30.), p(10., 24., 30.), p(10., 21., 36.)];
    o.insert(
        "orient3".into(),
        scenario(
            vec![
                stock(),
                Cmd::Orient3Pt {
                    body: body("stock"),
                    source: a,
                    target: c,
                },
            ],
            vec![Cmd::Orient3Pt {
                body: body("stock"),
                source: a,
                target: [c[0], c[1], c[1]],
            }],
            &["stock"],
        ),
    );
    o.insert(
        "orient2".into(),
        scenario(
            vec![
                stock(),
                Cmd::Orient2Pt {
                    body: body("stock"),
                    source: [Vec3::zero(), Vec3::unit_x()],
                    target: [p(8., 9., 0.), p(8., 13., 0.)],
                    normal: Vec3::unit_z(),
                },
            ],
            vec![],
            &["stock"],
        ),
    );
    o.insert(
        "scale1".into(),
        scenario(
            vec![
                stock(),
                Cmd::Scale1dReference {
                    body: body("stock"),
                    local_pivot: p(1., 0., 0.),
                    axis: Axis::X,
                    reference_length: 2.,
                    target_length: 4.,
                },
            ],
            vec![Cmd::Scale1dReference {
                body: body("stock"),
                local_pivot: Vec3::zero(),
                axis: Axis::X,
                reference_length: 3.,
                target_length: 1.,
            }],
            &["stock"],
        ),
    );
    o.insert(
        "scale2".into(),
        scenario(
            vec![
                stock(),
                Cmd::Scale2dReference {
                    body: body("stock"),
                    local_pivot: p(1., 0., 0.),
                    axes: [Axis::X, Axis::Y],
                    reference_length: 2.,
                    target_length: 4.,
                },
            ],
            vec![],
            &["stock"],
        ),
    );
    o.insert(
        "mirror".into(),
        scenario(
            vec![
                stock(),
                Cmd::Mirror3Pt {
                    body: body("stock"),
                    local_plane: [p(3., 0., 0.), p(3., 1., 0.), p(3., 0., 1.)],
                },
            ],
            vec![],
            &["stock"],
        ),
    );
    o.insert(
        "extrude".into(),
        scenario(
            vec![extrude(false)],
            vec![Cmd::ExtrudeProfileOptions {
                id: body("invalid"),
                profile: profile(),
                direction: p(1., 1., 1.),
                distance: 1.,
                both_sides: false,
            }],
            &["prism"],
        ),
    );
    o.insert(
        "extrude-both".into(),
        scenario(vec![extrude(true)], vec![], &["prism"]),
    );
    for (name, both) in [("extrude-cardinal", false), ("extrude-cardinal-both", true)] {
        o.insert(
            name.into(),
            scenario(
                vec![Cmd::ExtrudeProfileOptions {
                    id: body("prism"),
                    profile: profile(),
                    direction: Vec3::unit_z(),
                    distance: 4.,
                    both_sides: both,
                }],
                vec![],
                &["prism"],
            ),
        );
    }
    let to = |name: &str, direction: Vec3| {
        let mut pp = profile();
        for s in &mut pp.outer {
            let ProfileSegment::Line { start, end } = s else {
                unreachable!()
            };
            for k in 0..2 {
                start[k] += 1.;
                end[k] += 1.;
            }
        }
        Cmd::ExtrudeProfileToBoundary {
            id: body("prism"),
            profile: pp,
            direction,
            target: target(name, "f1"),
        }
    };

    o.insert(
        "extrude-to-boundary".into(),
        scenario(
            vec![
                bx("target", Vec3::zero(), 10., 6., 4.),
                to("target", p(3., 0., 4.)),
            ],
            vec![],
            &["prism"],
        ),
    );
    o.insert(
        "extrude-cardinal-boundary".into(),
        scenario(
            vec![
                bx("target", Vec3::zero(), 10., 6., 4.),
                to("target", Vec3::unit_z()),
            ],
            vec![],
            &["prism"],
        ),
    );
    o.insert(
        "target-negative".into(),
        scenario(
            vec![
                bx("small", Vec3::zero(), 7., 6., 4.),
                bx("moved", p(-1., -1., 0.), 10., 6., 4.),
            ],
            vec![to("small", p(3., 0., 4.)), to("moved", p(3., 0., 4.))],
            &[],
        ),
    );
    let seq = vec![
        stock(),
        arr(&["x1", "x2", "x3"], p(5., 0., 0.)),
        Cmd::ArrayPolar {
            body: body("x1"),
            new_bodies: vec![body("p1"), body("p2"), body("p3")],
            world_pivot: Vec3::zero(),
            world_axis: Vec3::unit_z(),
            quarter_turn_step: 1,
        },
        Cmd::Line {
            id: entity("rail"),
            start: Vec3::zero(),
            end: p(8., 12., 16.),
        },
        Cmd::ArrayCrv {
            body: body("stock"),
            rail: entity("rail"),
            new_bodies: vec![body("c1"), body("c2"), body("c3"), body("c4")],
        },
    ];
    o.insert(
        "arrays".into(),
        scenario(
            seq,
            vec![
                arr(&["late1", "late2", "late3"], p(0.1, 0., 0.)),
                arr(&["x1"], Vec3::unit_x()),
            ],
            &["x1", "p1", "c4"],
        ),
    );
    let mut hundred = vec![stock()];
    for i in 0..25 {
        let n = format!("copy{i}");
        hundred.extend([
            Cmd::Move {
                body: body("stock"),
                world_displacement: p(4., 0., 0.),
            },
            Cmd::Rotate {
                body: body("stock"),
                world_pivot: Vec3::zero(),
                world_axis: Vec3::unit_z(),
                radians: FRAC_PI_2,
            },
            arr(&[&n], p(0., 8., 0.)),
            Cmd::Remove { entity: entity(&n) },
        ]);
    }
    o.insert(
        "hundred".into(),
        scenario(hundred, vec![arr(&["copy0"], Vec3::unit_x())], &["stock"]),
    );
    // Independent transport replay of the genuinely heterogeneous 100-command
    // history: actual direct face operations, through cut, array and transforms.
    let mut mixed = vec![
        stock_big(),
        Cmd::InsetFace {
            target: target("stock", "f1"),
            distance: 1.,
            new_face: FaceId("patch".into()),
        },
        explicit_push("stock", "patch", 1., PushMode::Extrude),
        bx("door", Vec3::zero(), 8., 6., 4.),
        Cmd::CutPlanarWallOpening {
            body: body("door"),
            entry_face: FaceId("f1".into()),
            exit_face: FaceId("f0".into()),
            profile: vec![[2., 2.], [6., 2.], [6., 4.], [2., 4.]],
            new_outer_rim: LoopId("opening".into()),
        },
        bx("seed", Vec3::zero(), 8., 6., 4.),
        explicit_push("seed", "f1", 1., PushMode::Extend),
        Cmd::ArrayLinear {
            body: body("seed"),
            new_bodies: vec![body("a"), body("b")],
            world_step: p(16., 0., 0.),
        },
        Cmd::Scale1dReference {
            body: body("a"),
            local_pivot: Vec3::zero(),
            axis: Axis::X,
            reference_length: 1.,
            target_length: 2.,
        },
        Cmd::Mirror3Pt {
            body: body("a"),
            local_plane: [Vec3::zero(), Vec3::unit_y(), Vec3::unit_z()],
        },
        Cmd::Orient2Pt {
            body: body("b"),
            source: [Vec3::zero(), Vec3::unit_x()],
            target: [p(1., 1., 0.), p(1., 2., 0.)],
            normal: Vec3::unit_z(),
        },
    ];
    while mixed.len() < 100 {
        mixed.push(Cmd::Move {
            body: body("stock"),
            world_displacement: Vec3::unit_x(),
        });
    }
    o.insert("mixed-hundred".into(), scenario(mixed, vec![], &[]));
    serde_json::to_vec(&o).unwrap()
}
