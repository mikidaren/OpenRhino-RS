//! Public native positive Extrude must add a real collar, not re-slant stock.
use serde::Deserialize;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2 as C, KernelOutputV2},
    measure,
    session::KernelSessionV2,
    tessellate, validate, Curve3D, FaceId, ShellKind, Surface3D,
};

#[derive(Deserialize)]
struct Fixture {
    commands: [C; 2],
    expected: Expected,
}
#[derive(Deserialize)]
struct Expected {
    volume: f64,
    area: f64,
    centroid: Vec3,
    euler: isize,
}

const TOL: f64 = 1e-9;
const FIX: &str =
    include_str!("../../../corpus/failures/kernel/push-pull-oblique-curved-cap-normal-collar.json");

#[test]
fn exact_curved_cap_extrude_keeps_stock_and_shoulder_and_adds_true_closed_collar() {
    let Fixture {
        commands: [make, edit],
        expected,
    } = serde_json::from_str(FIX).unwrap();
    let mut session = KernelSessionV2::new("curved-cap-collar").unwrap();
    session.execute(make).unwrap();
    let id = EntityIdV2("stock".into());
    let base = session.body(&id).unwrap().clone();
    let checkpoint = session.export_checkpoint_json().unwrap();
    let stage = |s: &mut KernelSessionV2| {
        let r = s.revision();
        let out = s
            .execute(C::Preview {
                owner: "curved-cap-collar".into(),
                base_revision: r,
                edit: Box::new(edit.clone()),
            })
            .unwrap();
        assert_eq!(out.revision, r);
        let KernelOutputV2::Preview { lease, change } = out.output else {
            panic!("true native preview")
        };
        (lease, change)
    };
    let (lease, _) = stage(&mut session);
    session.execute(C::CancelPreview { lease }).unwrap();
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    let (lease, change) = stage(&mut session);
    let result = session
        .preview_entity(&lease, &id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap()
        .clone();
    assert_eq!(session.body(&id).unwrap(), &base);
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(change.upserted, [id.clone()]);
    assert!(
        change.topology.deleted.is_empty()
            && change.topology.split.is_empty()
            && change.topology.merged.is_empty()
    );
    assert!(change.topology.preserved.iter().all(|x| x.from == x.to));
    assert_eq!(change.topology.created.len(), 27); // 3 vertices + 6 edges + 12 uses + 3 rings + 3 faces
    assert_eq!(change.topology.preserved.len(), 45); // old body + shell + full topology

    validate::validate(&result, TOL).unwrap();
    assert_eq!(result.placement, base.placement);
    assert!(matches!(result.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
    assert_eq!(
        (
            result.vertices.len(),
            result.edges.len(),
            result.faces.len()
        ),
        (9, 15, 8)
    );
    assert_eq!(
        result.vertices.len() as isize - result.edges.len() as isize + result.faces.len() as isize,
        expected.euler
    );
    assert_eq!(&result.vertices[..base.vertices.len()], &base.vertices);
    assert_eq!(&result.edges[..base.edges.len()], &base.edges);
    let cap = FaceId("top".into());
    let n = base.faces.iter().position(|f| f.id == cap).unwrap();
    for (i, f) in base.faces.iter().enumerate() {
        let c = result.faces.iter().find(|g| g.id == f.id).unwrap();
        if i != n {
            assert_eq!(c, f, "old side supports and stationary cap must stay exact");
        } else {
            let Surface3D::Plane { frame: before } = f.surface else {
                panic!("planar cap")
            };
            let Surface3D::Plane { frame: after } = c.surface else {
                panic!("planar cap")
            };
            assert_eq!(after.origin, before.origin + Vec3::new(0., 0., 0.75));
            assert_eq!(after.x_axis, before.x_axis);
            assert_eq!(after.y_axis, before.y_axis);
            assert_eq!(after.normal, before.normal);
            assert_eq!(c.domain, f.domain);
            assert_eq!(c.outer_loop, f.outer_loop);
        }
    }
    let cap_loop = base
        .loops
        .iter()
        .find(|l| Some(&l.id) == base.faces[n].outer_loop.as_ref())
        .unwrap();
    for cid in &cap_loop.coedges {
        let before = base.coedges.iter().find(|c| &c.id == cid).unwrap();
        let moved = result.coedges.iter().find(|c| &c.id == cid).unwrap();
        assert_eq!(moved.pcurve, before.pcurve);
        assert_ne!(moved.edge, before.edge);
        let shoulder = result
            .coedges
            .iter()
            .filter(|c| c.edge == before.edge)
            .collect::<Vec<_>>();
        assert_eq!(shoulder.len(), 2);
        assert_eq!(shoulder[0].twin.as_ref(), Some(&shoulder[1].id));
        assert_eq!(shoulder[1].twin.as_ref(), Some(&shoulder[0].id));
    }
    assert_eq!(
        result
            .faces
            .iter()
            .filter(|f| matches!(f.surface,
        Surface3D::ExtrudedSurface { displacement, .. } if displacement == Vec3::new(0., 0., 0.75)))
            .count(),
        1
    );
    let actual = measure::measure(&result).unwrap();
    assert!((actual.volume - expected.volume).abs() < 2e-9);
    assert!((actual.area - expected.area).abs() < 2e-9);
    assert!(actual.centroid.distance(expected.centroid) < 2e-9);
    // Genuine editable curve/face pick IDs, including the surviving shoulder.
    let display = tessellate::tessellate(&result, 0.001).unwrap();
    assert!(result
        .faces
        .iter()
        .all(|f| display.triangle_face_ids.contains(&f.id)));
    assert!(result
        .edges
        .iter()
        .all(|e| display.edge_segment_ids.contains(&e.id)));

    let mut wrong = result.clone();
    let arc = wrong
        .edges
        .iter_mut()
        .find(|e| matches!(e.curve, Curve3D::Arc { .. }) && e.id.0.ends_with(":top"))
        .unwrap();
    let Curve3D::Arc { ref mut frame, .. } = arc.curve else {
        unreachable!()
    };
    frame.origin.z += 0.01;
    assert!(
        validate::validate(&wrong, TOL).is_err(),
        "a moved shoulder master cannot certify"
    );

    let r = session.revision();
    let committed = session.execute(C::CommitPreview { lease }).unwrap();
    assert_eq!(committed.revision, r + 1);
    assert_eq!(committed.output, KernelOutputV2::Edited { change });
    let archive = session.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("curved-cap-collar-cold", &archive).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &result);
    cold.execute(C::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &base);
    cold.execute(C::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &result);

    // A new forward edit after Undo must not recycle retired generated IDs.
    // The certificate is against real incidences, not the generated names.
    session.execute(C::Undo {}).unwrap();
    let (lease, _) = stage(&mut session);
    let again = session
        .preview_entity(&lease, &id)
        .unwrap()
        .unwrap()
        .body()
        .unwrap();
    for (a, b) in result.faces[base.faces.len()..]
        .iter()
        .zip(&again.faces[base.faces.len()..])
    {
        assert_ne!(a.id, b.id);
        assert_eq!(a.surface, b.surface);
    }
    validate::validate(again, TOL).unwrap();
    assert_eq!(measure::measure(again).unwrap(), actual);
    session.execute(C::CommitPreview { lease }).unwrap();
}

#[test]
fn inward_normal_extrude_must_not_publish_the_positive_collar_or_re_slanted_stock() {
    use tomo_nurbs::brep::v2::session::KernelSessionErrorV2;
    let Fixture {
        commands: [make, edit],
        expected,
    } = serde_json::from_str(include_str!(
        "../../../corpus/failures/kernel/push-pull-oblique-curved-cap-inward-normal.json"
    ))
    .unwrap();
    let mut session = KernelSessionV2::new("curved-cap-inward").unwrap();
    session.execute(make).unwrap();
    let checkpoint = session.export_checkpoint_json().unwrap();
    let out = session.execute(C::Preview {
        owner: "curved-cap-inward".into(),
        base_revision: session.revision(),
        edit: Box::new(edit),
    });
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    match out {
        // This separate intersecting subtraction is still open. Do not
        // freeze the old refusal as success if a future true cut lands.
        Err(KernelSessionErrorV2::Geometry(_)) => {}
        Ok(reply) => {
            let KernelOutputV2::Preview { lease, .. } = reply.output else {
                panic!("expected exact inward construction preview");
            };
            let id = EntityIdV2("stock".into());
            let body = session
                .preview_entity(&lease, &id)
                .unwrap()
                .unwrap()
                .body()
                .unwrap();
            validate::validate(body, TOL).unwrap();
            let m = measure::measure(body).unwrap();
            assert!((m.volume - expected.volume).abs() < 2e-8);
            assert!((m.area - expected.area).abs() < 2e-8);
            assert!(m.centroid.distance(expected.centroid) < 2e-8);
        }
        Err(other) => panic!("unexpected inward interaction error: {other}"),
    }
}

#[test]
fn exact_normal_inward_extrude_shortens_the_whole_end_layer_in_either_direction() {
    use tomo_nurbs::brep::v2::{
        command::KernelPushPullModeV2, session::KernelSessionErrorV2, BrepV2Error,
    };
    let Fixture {
        commands: [make, edit],
        expected,
    } = serde_json::from_str(include_str!(
        "../../../corpus/failures/kernel/push-pull-cardinal-curved-cap-inward-exact.json"
    ))
    .unwrap();
    let C::PushPullWithMode {
        target,
        signed_distance,
        mode,
    } = edit
    else {
        panic!("actual explicit inward command")
    };
    assert_eq!(mode, KernelPushPullModeV2::Extrude);
    assert_eq!(signed_distance, -0.75);
    let id = EntityIdV2("stock".into());
    for cap in ["base", "top"] {
        let mut session = KernelSessionV2::new("quarter-axial-inward").unwrap();
        session.execute(make.clone()).unwrap();
        let original = session.body(&id).unwrap().clone();
        let before = session.export_checkpoint_json().unwrap();
        let rev = session.revision();
        let mut target = target.clone();
        target.face = FaceId(cap.into());
        assert!(matches!(
            session.execute(C::Preview {
                owner: "collapse-not-published".into(),
                base_revision: rev,
                edit: Box::new(C::PushPullWithMode {
                    target: target.clone(),
                    signed_distance: -2.,
                    mode
                }),
            }),
            Err(KernelSessionErrorV2::Geometry(
                BrepV2Error::UnsupportedDegeneracy { .. }
            ))
        ));
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        let result = session
            .execute(C::Preview {
                owner: "actual-normal-inward".into(),
                base_revision: rev,
                edit: Box::new(C::PushPullWithMode {
                    target,
                    signed_distance,
                    mode,
                }),
            })
            .unwrap();
        assert_eq!(result.revision, rev);
        let KernelOutputV2::Preview { lease, change } = result.output else {
            panic!("exact axial cut must preview")
        };
        let finished = session
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        validate::validate(&finished, TOL).unwrap();
        assert_eq!(
            (
                finished.vertices.len(),
                finished.edges.len(),
                finished.faces.len()
            ),
            (6, 9, 5)
        );
        assert_eq!(finished.shells, original.shells);
        assert_eq!(finished.loops, original.loops);
        assert_eq!(finished.placement, original.placement);
        assert!(
            change.topology.created.is_empty()
                && change.topology.deleted.is_empty()
                && change.topology.split.is_empty()
        );
        assert_eq!(change.topology.preserved.len(), 45);
        assert!(change.topology.preserved.iter().all(|p| p.from == p.to));
        for (a, b) in original.faces.iter().zip(&finished.faces) {
            assert_eq!(a.id, b.id);
            if a.id.0 == cap {
                assert_eq!(a.domain, b.domain);
                let (Surface3D::Plane { frame: p }, Surface3D::Plane { frame: q }) =
                    (&a.surface, &b.surface)
                else {
                    panic!("native axial cap")
                };
                let dz = if cap == "base" { 0.75 } else { -0.75 };
                assert_eq!(q.origin, p.origin + Vec3::new(0., 0., dz));
                let ring = original
                    .loops
                    .iter()
                    .find(|l| Some(&l.id) == a.outer_loop.as_ref())
                    .unwrap();
                for c in &ring.coedges {
                    assert_eq!(
                        original.coedges.iter().find(|x| &x.id == c),
                        finished.coedges.iter().find(|x| &x.id == c)
                    );
                }
            } else {
                assert_eq!(a.surface, b.surface, "all authored supports stay exact");
            }
        }
        let m = measure::measure(&finished).unwrap();
        assert!((m.volume - expected.volume).abs() < 2e-9);
        assert!((m.area - expected.area).abs() < 2e-9);
        let z = if cap == "base" {
            2. - expected.centroid.z
        } else {
            expected.centroid.z
        };
        assert!(
            m.centroid
                .distance(Vec3::new(expected.centroid.x, expected.centroid.y, z))
                < 2e-9
        );
        let display = tessellate::tessellate(&finished, 0.001).unwrap();
        assert!(finished
            .faces
            .iter()
            .all(|f| display.triangle_face_ids.contains(&f.id)));
        assert!(finished
            .edges
            .iter()
            .all(|e| display.edge_segment_ids.contains(&e.id)));
        let receipt = session.execute(C::CommitPreview { lease }).unwrap();
        assert_eq!(receipt.revision, rev + 1);
        assert_eq!(receipt.output, KernelOutputV2::Edited { change });
        let archive = session.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("quarter-axial-inward-cold", &archive).unwrap();
        cold.execute(C::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &original);
        cold.execute(C::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &finished);
    }
}
