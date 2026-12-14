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

mod profiles {
    use super::*;
    use crate::brep::profile::{pierced::PiercedPrism, ProfilePrism};
    use std::collections::BTreeSet;

    const SLAB: [[f64; 2]; 4] = [[0., 0.], [6., 0.], [6., 4.], [0., 4.]];
    fn pose(pitch: f64) -> RigidPlacement {
        let (s, c) = 37_f64.to_radians().sin_cos();
        let (u, v) = pitch.to_radians().sin_cos();
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(100_000_000.125, -40_000_000.375, 1_000_000.25),
            x_axis: Vec3::new(c, s, 0.),
            y_axis: Vec3::new(-s * v, c * v, u),
            normal: Vec3::new(s * u, -c * u, v),
        })
        .unwrap()
    }

    #[test]
    fn distant_slab_and_wall_keep_two_trims_owners_and_local_thickness() {
        let opening = [[2., 1.], [4., 1.], [4., 2.], [2., 2.]];
        let slab = PiercedPrism::create("slab", &SLAB, &opening, 0.2).unwrap();
        let thin = slab.resize_top("slab/face/z+", -0.05).unwrap();
        let topology = slab.topology();
        assert_eq!(thin.topology(), topology);
        let mut ids = BTreeSet::from([&topology.shell_id]);
        for f in &topology.faces {
            ids.insert(&f.face_id);
            for rim in &f.loops {
                ids.insert(&rim.loop_id);
                ids.extend(&rim.edge_ids);
            }
        }
        assert_eq!(ids.len(), 47);
        for pitch in [0., 89.999, 90.] {
            let frame = pose(pitch);
            let old = frame.world_point(Vec3::new(2., 1., 0.2)).unwrap();
            let new = frame.world_point(Vec3::new(2., 1., 0.15)).unwrap();
            assert!((new - old).distance(frame.frame().normal * (-0.05)) < 3e-8);
            for (shape, volume) in [(&slab, 4.4), (&thin, 3.3)] {
                let wire: Value = from_str(&prism_command_json(
                    &json!({"version":4,"unit":"m","op":"read","body":shape}).to_string(),
                ))
                .unwrap();
                let moved = frame
                    .translated(shape, Vec3::new(0.25, -0.125, 1.5))
                    .unwrap();
                for p in [frame, moved] {
                    let view = p.display(shape).unwrap();
                    assert!((view.volume - volume).abs() < 1e-12);
                    assert_eq!(view.placement, p);
                    assert_eq!(
                        from_str::<Value>(&to_string(&view.local_mesh).unwrap()).unwrap(),
                        wire["mesh"]
                    );
                    assert_eq!(json!(view.triangle_face_ids), wire["triangleFaceIds"]);
                    let mesh = view.local_mesh;
                    let mut area = 0.;
                    for (tri, id) in mesh.indices.chunks_exact(3).zip(view.triangle_face_ids) {
                        if id != "slab/face/z+" {
                            continue;
                        }
                        let [a, b, c] = std::array::from_fn(|i| {
                            p.world_point(Vec3::from_f32(mesh.positions[tri[i] as usize]))
                                .unwrap()
                        });
                        let centroid = p.local_point(a + ((b - a) + (c - a)) * (1. / 3.)).unwrap();
                        assert!(
                            centroid.x <= 2.
                                || centroid.x >= 4.
                                || centroid.y <= 1.
                                || centroid.y >= 2.
                        );
                        area += (b - a).cross(c - a).dot(p.frame().normal) / 2.;
                    }
                    assert!((area - 22.).abs() < 1e-6);
                }
            }
        }
        let mirror = pose(90.).frame();
        assert_eq!(
            RigidPlacement::try_from(Plane {
                normal: -mirror.normal,
                ..mirror
            }),
            Err(PlacementError::InvalidFrame)
        );
    }

    #[test]
    fn plain_concave_profile_uses_the_same_rigid_gate_and_local_display() {
        let l = [[0., 0.], [10., 0.], [10., 3.], [4., 3.], [4., 8.], [0., 8.]];
        let profile = ProfilePrism::create("l", &l, 0.2).unwrap();
        let frame = pose(90.);
        let view = frame.display(&profile).unwrap();
        assert_eq!(view.volume, 10.);
        assert_eq!(view.triangle_face_ids.len(), 20);
        assert_eq!(
            frame
                .translated(&profile, Vec3::new(1e18, 0., 0.))
                .unwrap_err(),
            PlacementError::PrecisionLoss
        );
    }

    #[test]
    fn budget_counts_inner_edges_but_never_jumps_between_loops() {
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let narrow = [[2., 1.], [2.001, 1.], [2.001, 2.], [2., 2.]];
        let slab = PiercedPrism::create("s", &SLAB, &narrow, 0.2).unwrap();
        let budget = pose
            .check_corners(&LocalSolid::from(&slab).certify().unwrap())
            .unwrap();
        assert!((budget - 1e-9).abs() < 1e-20);
        let delta = Vec3::new(1e8, 0., 0.);
        let error = ((1e8 + 2.001_f64) - 1e8 - 2.001).abs();
        assert!(error > budget && error < 0.2e-6);
        assert_eq!(
            pose.translated(&slab, delta).unwrap_err(),
            PlacementError::PrecisionLoss
        );
        let near = [[0.001, 3.999], [2., 2.], [2., 3.]];
        let other = PiercedPrism::create("s", &SLAB, &near, 0.2).unwrap();
        let budget = pose
            .check_corners(&LocalSolid::from(&other).certify().unwrap())
            .unwrap();
        assert_eq!(budget, 0.2e-6);
    }

    #[test]
    fn long_edges_cannot_hide_a_hole_lost_to_world_or_local_rounding() {
        // Each diamond edge exceeds 1 m, but the opening is only 10 nm wide.
        let outer = [[-3., 0.], [3., 0.], [3., 4.], [-3., 4.]];
        let hole = |x: f64| [[x - 5e-9, 2.], [x, 1.], [x + 5e-9, 2.], [x, 3.]];
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let valid = PiercedPrism::create("s", &outer, &hole(0.), 0.2).unwrap();
        assert!(pose.display(&valid).is_ok());
        assert_eq!(
            pose.translated(&valid, Vec3::new(1e8, 0., 0.)).unwrap_err(),
            PlacementError::PrecisionLoss
        );
        let lost = PiercedPrism::create("s", &outer, &hole(2.), 0.2).unwrap();
        assert_eq!(
            pose.display(&lost).unwrap_err(),
            PlacementError::PrecisionLoss
        );
    }
}
