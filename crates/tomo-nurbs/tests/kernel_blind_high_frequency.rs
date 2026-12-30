//! Native interaction regressions with known engineering geometry.
use serde::Deserialize;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{
        EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelLocalPlaneV2, KernelOutputV2,
        PreviewLeaseV2, SubobjectTargetV2,
    },
    measure,
    session::{session_batch_types::BatchTransformV2, KernelCurveEditV2, KernelSessionV2},
    tessellate, validate, BodyId, BrepBodyV2, Curve3D, FaceId, RigidPlacement, ShellKind,
};

const TOL: f64 = 1e-9;

fn id(name: &str) -> EntityIdV2 {
    EntityIdV2(name.into())
}

fn preview(s: &mut KernelSessionV2, edit: Cmd) -> PreviewLeaseV2 {
    let revision = s.revision();
    let reply = s
        .execute(Cmd::Preview {
            owner: "native-high-frequency".into(),
            base_revision: revision,
            edit: Box::new(edit),
        })
        .expect("native preview for valid edit");
    assert_eq!(reply.revision, revision, "preview is not publication");
    let KernelOutputV2::Preview { lease, .. } = reply.output else {
        panic!("preview receipt")
    };
    lease
}

fn commit(s: &mut KernelSessionV2, lease: PreviewLeaseV2) {
    let revision = s.revision();
    assert_eq!(
        s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
        revision + 1
    );
}

fn body<'a>(s: &'a KernelSessionV2, lease: &PreviewLeaseV2, name: &str) -> &'a BrepBodyV2 {
    let Some(KernelEntityV2::Body { body }) = s.preview_entity(lease, &id(name)).unwrap() else {
        panic!("preview should contain real B-Rep")
    };
    body
}

fn curve<'a>(s: &'a KernelSessionV2, name: &str) -> &'a Curve3D {
    let Some(KernelEntityV2::Curve { curve, .. }) = s.entity(&id(name)) else {
        panic!("curve {name} not found")
    };
    curve
}

fn original_box(s: &mut KernelSessionV2, placement: RigidPlacement) -> BrepBodyV2 {
    s.execute(Cmd::Box {
        id: BodyId("stock".into()),
        placement,
        width: 4.,
        depth: 4.,
        height: 4.,
    })
    .unwrap();
    s.body(&id("stock")).unwrap().clone()
}

fn verify_sheared_box(original: &BrepBodyV2, moved: &BrepBodyV2, by: Vec3) {
    assert_eq!(moved.placement, original.placement);
    validate::validate(moved, TOL).unwrap();
    assert!(matches!(moved.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert_eq!(
        (moved.vertices.len(), moved.edges.len(), moved.faces.len()),
        (8, 12, 6)
    );
    for p in &original.vertices {
        let got = moved
            .vertices
            .iter()
            .find(|v| v.id == p.id)
            .unwrap()
            .position;
        let want = if p.position.z == 4. {
            p.position + by
        } else {
            p.position
        };
        assert!(
            got.distance(want) <= 2e-11,
            "vertex {}: {got:?} != {want:?}",
            p.id.0
        );
    }
    for c in &moved.coedges {
        let twin = moved
            .coedges
            .iter()
            .find(|b| Some(&b.id) == c.twin.as_ref())
            .unwrap();
        assert_eq!(twin.twin.as_ref(), Some(&c.id));
        assert_eq!(twin.edge, c.edge);
        assert_ne!(twin.orientation, c.orientation);
    }
    let h = 4. + by.z;
    let a = 2. * (16. + 4. * h.hypot(by.x) + 4. * h.hypot(by.y));
    let c = moved
        .placement
        .world_point(Vec3::new(2. + by.x * 0.5, 2. + by.y * 0.5, h * 0.5))
        .unwrap();
    let actual = measure::measure(moved).unwrap();
    assert!((actual.volume - 16. * h).abs() < 1e-9, "{actual:?}");
    assert!((actual.area - a).abs() < 1e-9, "{actual:?}");
    assert!(actual.centroid.distance(c) < TOL, "{actual:?} != {c:?}");
}

#[test]
fn near_normal_native_face_move_preserves_its_true_lateral_component() {
    let tilted = Plane::from_origin_normal(
        Vec3::new(1231.375, -1720.61, 17.1),
        Vec3::new(0.37, -0.21, 1.),
    );
    for (frame, delta) in [
        (Plane::xy(), Vec3::new(0.001, 0., 1.)),
        (tilted, Vec3::new(-0.00075, 0.001, 1.)),
        (tilted, Vec3::new(0., 0., -0.75)), // Control: real normal move is unchanged.
    ] {
        let placement = RigidPlacement::try_from(frame).unwrap();
        let mut s = KernelSessionV2::new("face-near-normal").unwrap();
        let source = original_box(&mut s, placement);
        let edit = Cmd::TransformSubobject {
            target: SubobjectTargetV2::Face {
                body: id("stock"),
                face: FaceId("f1".into()),
            },
            transform: BatchTransformV2::Move {
                world_displacement: placement.world_vector(delta).unwrap(),
            },
        };
        let before = s.export_checkpoint_json().unwrap();
        let lease = preview(&mut s, edit.clone());
        let draft = body(&s, &lease, "stock").clone();
        assert_eq!(s.body(&id("stock")).unwrap(), &source);
        verify_sheared_box(&source, &draft, delta);
        let display = tessellate::tessellate(&draft, 1e-4).unwrap();
        assert!(display.triangle_face_ids.contains(&FaceId("f1".into())));
        s.execute(Cmd::CancelPreview { lease }).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let lease = preview(&mut s, edit);
        assert_eq!(body(&s, &lease, "stock"), &draft);
        commit(&mut s, lease);
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-face-near-normal",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id("stock")).unwrap(), &source);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id("stock")).unwrap(), &draft);
    }
}

#[derive(Deserialize)]
struct TerminalFixture {
    commands: Vec<Cmd>,
    expected_curves: Vec<ExpectedLine>,
}
#[derive(Deserialize)]
struct ExpectedLine {
    start: Vec3,
    end: Vec3,
    length: f64,
}

fn assert_extend(mut s: KernelSessionV2, edit: Cmd, want: &ExpectedLine) {
    let old = curve(&s, "rail").clone();
    let cutter = curve(&s, "stop").clone();
    let exact = Curve3D::Line {
        start: want.start,
        end: want.end,
    };
    let lease = preview(&mut s, edit);
    let Some(KernelEntityV2::Curve { curve: draft, .. }) =
        s.preview_entity(&lease, &id("rail")).unwrap()
    else {
        panic!()
    };
    assert_eq!(draft, &exact);
    assert_eq!(want.start.distance(want.end), want.length);
    assert_eq!(curve(&s, "rail"), &old);
    assert_eq!(
        s.preview_entity(&lease, &id("stop")).unwrap(),
        s.entity(&id("stop"))
    );
    commit(&mut s, lease);
    assert_eq!(curve(&s, "rail"), &exact);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "cold-terminal",
        &s.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    cold.execute(Cmd::Undo {}).unwrap();
    assert_eq!(curve(&cold, "rail"), &old);
    assert_eq!(curve(&cold, "stop"), &cutter);
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(curve(&cold, "rail"), &exact);
    assert_eq!(curve(&cold, "stop"), &cutter);
}

fn extend_command(pick: Vec3) -> Cmd {
    Cmd::CurveEdit {
        edits: vec![KernelCurveEditV2::ExtendPicked {
            curve: id("rail"),
            cutters: vec![id("stop")],
            chart: KernelLocalPlaneV2 {
                origin: Vec3::zero(),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_y(),
                normal: Vec3::unit_z(),
            },
            pick: [pick.x, pick.y],
            world_pick: Some(pick),
        }],
    }
}
fn line(s: &mut KernelSessionV2, name: &str, start: Vec3, end: Vec3) {
    s.execute(Cmd::Line {
        id: id(name),
        start,
        end,
    })
    .unwrap();
}

#[test]
fn spatial_native_extend_reaches_the_actual_finite_cutter_endpoint() {
    let mut row: TerminalFixture = serde_json::from_str(include_str!(
        "../../../corpus/failures/kernel/extend-authored-terminal.json"
    ))
    .unwrap();
    let final_edit = row.commands.pop().unwrap();
    let mut s = KernelSessionV2::new("actual-finite-terminal").unwrap();
    for c in row.commands {
        s.execute(c).unwrap();
    }
    assert_extend(s, final_edit, &row.expected_curves[0]);

    // The same residual occurs on a non-axial source. The physical
    // endpoint is exactly representable and must not be reprojected.
    let a = Vec3::new(0., -2., -1.);
    let b = Vec3::new(0., 2., 1.);
    let mut s = KernelSessionV2::new("oblique-terminal").unwrap();
    line(&mut s, "rail", a, Vec3::zero());
    line(&mut s, "stop", Vec3::new(-1., 1., 1.), b);
    assert_extend(
        s,
        extend_command(Vec3::zero()),
        &ExpectedLine {
            start: a,
            end: b,
            length: 20_f64.sqrt(),
        },
    );
}

#[test]
fn spatial_extend_does_not_invent_an_endpoint_beyond_the_finite_cutter() {
    for end in [
        Vec3::new(-2_f64.powi(-20), -3. * 2_f64.powi(-21), 1.),
        Vec3::new(-2_f64.powi(-40), -3. * 2_f64.powi(-41), 1.),
    ] {
        let mut s = KernelSessionV2::new("no-authored-terminal").unwrap();
        line(&mut s, "rail", -Vec3::unit_z(), Vec3::zero());
        line(&mut s, "stop", Vec3::new(-2., -3., 1.), end);
        let before = s.export_checkpoint_json().unwrap();
        let cmd = Cmd::Preview {
            owner: "native-high-frequency".into(),
            base_revision: s.revision(),
            edit: Box::new(extend_command(Vec3::zero())),
        };
        let err = s.execute(cmd).unwrap_err();
        assert!(err.to_string().contains("no forward intersection"));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn native_face_scale1d_retains_resolved_micron_geometry_and_true_coincidence() {
    for w in [5e-6_f64, 2e-6, 24e-6] {
        let mut s = KernelSessionV2::new("resolved-micron-scale").unwrap();
        let original = original_box(&mut s, RigidPlacement::try_from(Plane::xy()).unwrap());
        let lease = preview(
            &mut s,
            Cmd::TransformSubobject {
                target: SubobjectTargetV2::Face {
                    body: id("stock"),
                    face: FaceId("f1".into()),
                },
                transform: BatchTransformV2::ScaleAxis {
                    world_pivot: Vec3::new(2., 2., 4.),
                    world_axis: Vec3::unit_x(),
                    factor: w / 4.,
                },
            },
        );
        let b = body(&s, &lease, "stock");
        validate::validate(b, TOL).unwrap();
        assert!(matches!(b.shells.as_slice(), [sh] if sh.kind == ShellKind::Outer));
        assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (8, 12, 6));
        for p in &original.vertices {
            let got = b.vertices.iter().find(|v| v.id == p.id).unwrap().position;
            let x = if p.position.z == 4. {
                if p.position.x == 0. {
                    2. - w / 2.
                } else {
                    2. + w / 2.
                }
            } else {
                p.position.x
            };
            assert!(got.distance(Vec3::new(x, p.position.y, p.position.z)) < 1e-12);
        }
        let m = measure::measure(b).unwrap();
        let expected_v = 8. * (4. + w);
        let expected_a = 16. + 4. * w + 4. * (4. + w) + 8. * 4_f64.hypot((4. - w) / 2.);
        let expected_c = Vec3::new(2., 2., 4. * (4. + 2. * w) / (3. * (4. + w)));
        assert!((m.volume - expected_v).abs() < 1e-10, "{m:?}");
        assert!((m.area - expected_a).abs() < 1e-10, "{m:?}");
        assert!(m.centroid.distance(expected_c) < TOL, "{m:?}");
        let expected = b.clone();
        commit(&mut s, lease);
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "cold-micron-scale",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id("stock")).unwrap(), &original);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id("stock")).unwrap(), &expected);
    }

    // Control: two genuinely coincident rails still merge in the same edit.
    let mut s = KernelSessionV2::new("true-edge-coincidence").unwrap();
    let original = original_box(&mut s, RigidPlacement::try_from(Plane::xy()).unwrap());
    let edge = original
        .edges
        .iter()
        .find(|e| match e.curve {
            Curve3D::Line { start, end } => {
                start.x == 4. && end.x == 4. && start.z == 4. && end.z == 4.
            }
            _ => false,
        })
        .unwrap();
    let lease = preview(
        &mut s,
        Cmd::TransformSubobject {
            target: SubobjectTargetV2::Edge {
                body: id("stock"),
                edge: edge.id.clone(),
            },
            transform: BatchTransformV2::Move {
                world_displacement: Vec3::new(-4., 0., 0.),
            },
        },
    );
    let wedge = body(&s, &lease, "stock");
    validate::validate(wedge, TOL).unwrap();
    assert_eq!(
        (wedge.vertices.len(), wedge.edges.len(), wedge.faces.len()),
        (6, 9, 5)
    );
    assert!((measure::measure(wedge).unwrap().volume - 32.).abs() < TOL);
}
