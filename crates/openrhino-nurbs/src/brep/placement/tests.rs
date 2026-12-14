use super::*;
use crate::brep::{prism_command_json, BrepSolid, ShellCheck};
use serde_json::{from_str, json, to_string, Value};

// One fixed right-handed orientation (37 degrees around (1,2,3)).
// Persist the basis once; neither host must recompute trigonometry on read.
fn oblique() -> Plane {
    Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(0.8130186879010576, 0.5112918471750422, -0.2785341274170473),
        y_axis: Vec3::new(-0.45375913575998295, 0.856168221462352, 0.24714089761175967),
        normal: Vec3::new(0.36483319453963614, -0.07454276336658207, 0.928084110731176),
    }
}

#[test]
fn oblique_edit_moves_the_named_support_along_its_world_normal() {
    let baked = BrepSolid::box_solid(Vec3::new(0., 0., 3.), 10., 8., 6.).rotate_axis(
        Vec3::zero(),
        Vec3::new(1., 2., 3.),
        37.,
    );
    assert!(matches!(
        baked.check_shell(1e-9),
        ShellCheck::Unknown { .. }
    ));
    let f = oblique();
    let placement = RigidPlacement::try_from(f).unwrap();
    let body = Prism::create_box("p", [10., 8., 6.]).unwrap();
    let before = body.topology().unwrap();
    let edited = body.resize_face("p/face/z+", -2.).unwrap();
    let after = edited.topology().unwrap();
    assert_eq!((before.volume, after.volume), (480., 320.));
    let to_world = |[x, y, z]: [f64; 3]| placement.world_point(Vec3::new(x, y, z)).unwrap();
    for (a, b) in before.faces.iter().zip(after.faces.iter()) {
        assert_eq!(
            (&a.face_id, &a.loop_id, &a.edge_ids),
            (&b.face_id, &b.loop_id, &b.edge_ids)
        );
        for (u, v) in a.corners.iter().zip(b.corners.iter()) {
            let delta = to_world(*v) - to_world(*u);
            let expected = if u[2] == 6. {
                f.normal * -2.
            } else {
                Vec3::zero()
            };
            assert!(delta.distance(expected) < 1e-13);
        }
    }
    let view = placement.display(&edited).unwrap();
    let legacy: Value = from_str(&prism_command_json(
        &json!({"version":1,"unit":"m","op":"read","body":edited}).to_string(),
    ))
    .unwrap();
    assert_eq!(
        legacy["mesh"],
        from_str::<Value>(&to_string(&view.local_mesh).unwrap()).unwrap()
    );
    assert_eq!(legacy["triangleFaceIds"], json!(view.triangle_face_ids));
    let top = placement.world_vector(Vec3::unit_z()).unwrap();
    assert_eq!(top, f.normal);
    assert_eq!(view.placement, placement);
}

#[test]
fn survey_placement_preserves_a_small_solid_and_reopens_in_its_own_frame() {
    let origin = Vec3::new(100_000_000.125, -40_000_000.375, 1_000_000.25);
    assert_eq!(origin.x as f32, (origin.x + 0.125) as f32);
    let pose = RigidPlacement::try_from(Plane {
        origin,
        ..oblique()
    })
    .unwrap();
    let saved = to_string(&pose).unwrap();
    let reopened: RigidPlacement = from_str(&saved).unwrap();
    assert_eq!(reopened, pose);
    let body = Prism::create_box("site", [0.125; 3]).unwrap();
    let next = body.resize_face("site/face/z+", -0.025).unwrap();
    let view = reopened.display(&next).unwrap();
    let top = next.topology().unwrap();
    assert!((top.volume - 0.0015625).abs() < 1e-15);
    assert_eq!(view.triangle_face_ids.len(), 12);
    for (i, tri) in view.local_mesh.indices.chunks_exact(3).enumerate() {
        let face = &top.faces[i / 2];
        assert_eq!(view.triangle_face_ids[i], face.face_id);
        let world = |j: u32| {
            let p = Vec3::from_f32(view.local_mesh.positions[j as usize]);
            assert!(p.length() < 0.2);
            let w = reopened.world_point(p).unwrap();
            assert!(reopened.local_point(w).unwrap().distance(p) < 3e-8);
            w
        };
        let a = world(tri[0]);
        let n = reopened
            .world_vector(Vec3::from_f32(view.local_mesh.normals[tri[0] as usize]))
            .unwrap();
        assert!((world(tri[1]) - a).cross(world(tri[2]) - a).dot(n) > 0.);
    }
}

#[test]
fn no_hidden_normalization_mirror_or_lossy_world_transform() {
    let f = Plane::xy();
    for invalid in [
        Plane {
            normal: -f.normal,
            ..f
        },
        Plane {
            x_axis: f.x_axis * 1.00001,
            ..f
        },
        Plane {
            y_axis: f.y_axis + f.x_axis * 0.001,
            ..f
        },
        Plane {
            normal: Vec3::zero(),
            ..f
        },
        Plane {
            origin: Vec3::new(f64::INFINITY, 0., 0.),
            ..f
        },
        Plane {
            x_axis: Vec3::new(1., f64::NAN, 0.),
            ..f
        },
    ] {
        assert_eq!(
            RigidPlacement::try_from(invalid).unwrap_err(),
            PlacementError::InvalidFrame
        )
    }
    let mirror = to_string(&Plane {
        normal: -f.normal,
        ..f
    })
    .unwrap();
    assert!(from_str::<RigidPlacement>(&mirror).is_err());
    let far = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1e18, 0., 0.),
        ..f
    })
    .unwrap();
    let body = Prism::create_box("p", [0.125; 3]).unwrap();
    assert_eq!(
        far.display(&body).unwrap_err(),
        PlacementError::PrecisionLoss
    );
    assert_eq!(body.topology().unwrap().volume, 0.125_f64.powi(3));
}

#[test]
fn moving_an_oblique_box_preserves_world_orientation_and_rejects_nonfinite_input() {
    let pose = RigidPlacement::try_from(Plane {
        origin: Vec3::new(100_000_000.125, -40_000_000.375, 1_000_000.25),
        ..oblique()
    })
    .unwrap();
    let body = Prism::create_box("site", [0.125; 3]).unwrap();
    let delta = Vec3::new(0.001, -0.125, 1.5);
    let next = pose.translated(&body, delta).unwrap();
    for face in body.topology().unwrap().faces {
        for [x, y, z] in face.corners {
            let p = Vec3::new(x, y, z);
            let shift = next.world_point(p).unwrap() - pose.world_point(p).unwrap();
            assert!(shift.distance(delta) < 3e-8);
        }
    }
    for d in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(pose.translated(&body, Vec3::new(1., d, 0.)).is_err());
    }
}
