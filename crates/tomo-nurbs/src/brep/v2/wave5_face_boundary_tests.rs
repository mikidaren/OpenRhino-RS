use super::*;
use crate::brep::v2::{measure::measure, primitives::create_box, tessellate::tessellate};

fn fixture(placement: Plane) -> BrepBodyV2 {
    create_box(
        BodyId("wave5-boundary-box".into()),
        RigidPlacement::try_from(placement).unwrap(),
        2.7,
        3.1,
        2.25,
    )
    .unwrap()
}

fn top(body: &BrepBodyV2) -> FaceId {
    body.faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.normal == Vec3::unit_z()))
        .unwrap()
        .id
        .clone()
}

fn assert_preserved(original: &BrepBodyV2, result: &BrepBodyV2, face: &FaceId) {
    assert_eq!(result.placement, original.placement);
    let lineage = same_ids(original);
    assert_eq!(same_ids(result), lineage);
    for (a, b) in original.faces.iter().zip(&result.faces) {
        if &a.id != face {
            assert_eq!(b.surface, a.surface, "neighboring support moved");
        }
        assert_eq!(b.orientation, a.orientation);
    }
    assert_eq!(result.loops, original.loops);
    assert!(result
        .coedges
        .iter()
        .zip(&original.coedges)
        .all(|(a, b)| a.twin == b.twin && a.edge == b.edge));
}

#[test]
fn wave5_move_face_decimal_point_retrims_without_sliding_side_supports() {
    let fixture = fixture(Plane {
        origin: Vec3::new(23.31, -15.27, 8.61),
        ..Plane::xy()
    });
    let face = top(&fixture);
    let target = fixture
        .placement
        .world_point(Vec3::new(13.6, -9.2, 3.07))
        .unwrap();
    let body = move_face_to_boundary(&fixture, &face, Some(target), None).unwrap();
    assert_preserved(&fixture, &body, &face);
    for (before, after) in fixture.vertices.iter().zip(&body.vertices) {
        assert_eq!(after.position.x, before.position.x);
        assert_eq!(after.position.y, before.position.y);
        let expected = if before.position.z == 0. { 0. } else { 3.07 };
        assert!((after.position.z - expected).abs() < 1e-10);
    }
    assert!((measure(&body).unwrap().volume - 2.7 * 3.1 * 3.07).abs() < 1e-9);
}

#[test]
fn wave5_move_face_point_uses_rotated_body_normal_in_world() {
    let fixture = fixture(Plane::from_origin_normal(
        Vec3::new(4.28, 14.15, -2.76),
        Vec3::new(1.0, -2.0, 3.0),
    ));
    let face = top(&fixture);
    let target = fixture
        .placement
        .world_point(Vec3::new(9.41, -2.53, 1.63))
        .unwrap();
    let body = move_face_to_boundary(&fixture, &face, Some(target), None).unwrap();
    assert_preserved(&fixture, &body, &face);
    let face = body.faces.iter().find(|f| f.id == face).unwrap();
    let local = frame(face, "test").unwrap();
    assert_eq!(local.normal, Vec3::unit_z());
    assert!((local.origin.z - 1.63).abs() < 1e-10);
    assert!((measure(&body).unwrap().volume - 2.7 * 3.1 * 1.63).abs() < 1e-9);
}

#[test]
fn wave5_move_face_to_oblique_plane_matches_each_boundary_and_native_volume() {
    let fixture = fixture(Plane::from_origin_normal(
        Vec3::new(-38.16, 7.94, 26.71),
        Vec3::new(2.0, 3.0, 5.0),
    ));
    let face = top(&fixture);
    let height = |x: f64, y: f64| 3.48 + 0.2 * x - 0.15 * y;
    let origin = fixture
        .placement
        .world_point(Vec3::new(0., 0., height(0., 0.)))
        .unwrap();
    let normal = fixture
        .placement
        .world_vector(Vec3::new(0.2, -0.15, -1.))
        .unwrap();
    let plane = Plane::from_origin_normal(origin, normal);
    let body = move_face_to_boundary(&fixture, &face, None, Some(plane)).unwrap();
    assert_preserved(&fixture, &body, &face);
    for (before, after) in fixture.vertices.iter().zip(&body.vertices) {
        assert!((after.position.x - before.position.x).abs() < 1e-10);
        assert!((after.position.y - before.position.y).abs() < 1e-10);
        if before.position.z != 0. {
            let world = body.placement.world_point(after.position).unwrap();
            assert!((world - plane.origin).dot(plane.normal).abs() < 1e-10);
            assert!(
                (after.position.z - height(before.position.x, before.position.y)).abs() < 1e-10
            );
        } else {
            assert_eq!(after.position, before.position);
        }
    }
    let expected = 2.7 * 3.1 * height(2.7 / 2., 3.1 / 2.);
    assert!((measure(&body).unwrap().volume - expected).abs() < 1e-9);
    let display = tessellate(&body, 0.001).unwrap();
    assert!(!display.mesh.edges.is_empty());
    assert!(!display.edge_segment_ids.is_empty());
}

#[test]
fn wave5_move_face_rejects_boundary_crossing_opposite_support() {
    let fixture = fixture(Plane::xy());
    let face = top(&fixture);
    let plane = Plane::from_origin_normal(Vec3::new(0., 0., 1.), Vec3::new(1., 0., 1.));
    assert!(move_face_to_boundary(&fixture, &face, None, Some(plane)).is_err());
}

#[test]
fn wave5_move_face_wire_preview_commit_undo_and_redo_use_the_same_native_body() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2, KernelOutputV2},
        session::KernelSessionV2,
    };
    use serde_json::json;

    let original = fixture(Plane::xy());
    let reference = create_box(
        BodyId("wave5-boundary-reference".into()),
        RigidPlacement::try_from(Plane::from_origin_normal(
            Vec3::new(0., 0., 3.4),
            Vec3::new(-0.15, 0.2, 1.),
        ))
        .unwrap(),
        5.,
        5.,
        1.,
    )
    .unwrap();
    let reference_face = reference.faces.iter().find(|face| {
        matches!(face.surface, Surface3D::Plane { frame } if frame.normal == -Vec3::unit_z())
    }).unwrap();
    let face = top(&original);
    let command: KernelCommandV2 = serde_json::from_value(json!({
        "type": "extra_surface_op",
        "output_prefix": "face-boundary",
        "op": {
            "op": "move_face_to_boundary",
            "target": {"body": original.id, "face": face},
            "boundary": {"body": reference.id, "face": reference_face.id}
        }
    }))
    .unwrap();
    let mut session = KernelSessionV2::new("wave5-face-boundary-wire").unwrap();
    session
        .import_bodies_atomic_at(0, vec![original.clone(), reference.clone()])
        .unwrap();
    let id = EntityIdV2::from(&original.id);
    let before = KernelEntityV2::Body {
        body: original.clone(),
    };
    let draft = session
        .execute(KernelCommandV2::Preview {
            owner: "move-face".into(),
            base_revision: 1,
            edit: Box::new(command),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = draft.output else {
        panic!("expected native preview");
    };
    assert_eq!(draft.revision, 1);
    assert_eq!(change.upserted, vec![id.clone()]);
    assert!(change.removed.is_empty());
    assert_eq!(session.entity(&id), Some(&before));
    let [KernelEntityV2::Body { body }] =
        session.preview_entities(&lease, &[id.clone()]).unwrap()[..]
    else {
        panic!("expected a staged native body");
    };
    assert_preserved(&original, body, &face);
    let expected_volume = 2.7 * 3.1 * (3.4 + 0.15 * 2.7 / 2. - 0.2 * 3.1 / 2.);
    assert!((measure(body).unwrap().volume - expected_volume).abs() < 1e-9);
    let staged = KernelEntityV2::Body { body: body.clone() };
    assert_eq!(
        session
            .execute(KernelCommandV2::CommitPreview { lease })
            .unwrap()
            .revision,
        2
    );
    assert_eq!(session.entity(&id), Some(&staged));
    assert_eq!(
        session.execute(KernelCommandV2::Undo {}).unwrap().revision,
        3
    );
    assert_eq!(session.entity(&id), Some(&before));
    assert_eq!(
        session.execute(KernelCommandV2::Redo {}).unwrap().revision,
        4
    );
    assert_eq!(session.entity(&id), Some(&staged));
    assert_eq!(
        session.entity(&EntityIdV2::from(&reference.id)),
        Some(&KernelEntityV2::Body { body: reference })
    );
}
