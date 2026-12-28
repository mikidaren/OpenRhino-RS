use super::*;
use crate::brep::v2::{
    measure::volume_centroid,
    migrate::decode_v2_json,
    primitives,
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId,
};

fn box_at(origin: Vec3, rotated: bool) -> BrepBodyV2 {
    let f = if rotated {
        Plane {
            origin,
            x_axis: Vec3::unit_y(),
            y_axis: -Vec3::unit_x(),
            normal: Vec3::unit_z(),
        }
    } else {
        Plane {
            origin,
            ..Plane::xy()
        }
    };
    primitives::create_box(
        BodyId("box".into()),
        RigidPlacement::try_from(f).unwrap(),
        2.,
        3.,
        4.,
    )
    .unwrap()
}
fn check(before: &BrepBodyV2, after: &BrepBodyV2, volume: f64) {
    assert_eq!(before.id, after.id);
    assert_eq!(
        before.vertices.iter().map(|v| &v.id).collect::<Vec<_>>(),
        after.vertices.iter().map(|v| &v.id).collect::<Vec<_>>()
    );
    assert_eq!(
        before.faces.iter().map(|f| &f.id).collect::<Vec<_>>(),
        after.faces.iter().map(|f| &f.id).collect::<Vec<_>>()
    );
    assert_eq!(
        before.edges.iter().map(|e| &e.id).collect::<Vec<_>>(),
        after.edges.iter().map(|e| &e.id).collect::<Vec<_>>()
    );
    assert!((volume_centroid(after, GEOMETRY_TOLERANCE).unwrap().volume - volume).abs() < 1e-8);
    assert_eq!(
        decode_v2_json(&serde_json::to_string(after).unwrap()).unwrap(),
        *after
    );
}
#[test]
fn world_scale_mirror_align_on_rotated_body() {
    let pivot = Vec3::new(10., 20., 30.);
    let b = box_at(pivot, true);
    assert_eq!(extrema(&b, 0).unwrap(), (7., 10.));
    let scaled = transform_batch_body(
        &b,
        &BatchTransformV2::Scale {
            world_pivot: pivot,
            factors: Vec3::new(2., 1., 1.),
        },
    )
    .unwrap();
    check(&b, &scaled, 48.);
    assert_eq!(extrema(&scaled, 0).unwrap(), (4., 10.));
    assert_eq!(extrema(&scaled, 1).unwrap(), (20., 22.));
    let mirrored = transform_batch_body(
        &b,
        &BatchTransformV2::Mirror {
            world_axis: KernelTransformAxisV2::X,
            world_coordinate: 5.,
        },
    )
    .unwrap();
    check(&b, &mirrored, 24.);
    assert_eq!(extrema(&mirrored, 0).unwrap(), (0., 3.));
    assert_eq!(extrema(&mirrored, 1).unwrap(), (20., 22.));
    let aligned = transform_batch_body(
        &b,
        &BatchTransformV2::Align {
            world_axis: KernelTransformAxisV2::X,
            anchor: BatchAlignAnchorV2::Max,
            world_coordinate: 100.,
        },
    )
    .unwrap();
    check(&b, &aligned, 24.);
    assert_eq!(extrema(&aligned, 0).unwrap(), (97., 100.));
    let center = transform_batch_body(
        &b,
        &BatchTransformV2::Align {
            world_axis: KernelTransformAxisV2::X,
            anchor: BatchAlignAnchorV2::Center,
            world_coordinate: 100.,
        },
    )
    .unwrap();
    assert_eq!(extrema(&center, 0).unwrap(), (98.5, 101.5));
}
#[test]
fn world_scale_eigenspace_and_survey_exactness() {
    let p = Vec3::new(1e8, 1e8, 1e8);
    let b = box_at(p, true);
    let r = transform_batch_body(
        &b,
        &BatchTransformV2::ScaleReference {
            world_pivot: p,
            axes: [true, false, false],
            reference_length: 2.,
            target_length: 4.,
        },
    )
    .unwrap();
    check(&b, &r, 48.);
    assert_eq!(extrema(&r, 0).unwrap(), (1e8 - 6., 1e8));
        let third = transform_batch_body(
            &b,
            &BatchTransformV2::ScaleReference {
                world_pivot: p,
                axes: [true, false, false],
                reference_length: 3.,
                target_length: 1.,
            },
        )
        .unwrap();
        assert!((volume_centroid(&third, GEOMETRY_TOLERANCE).unwrap().volume - 8.).abs() < 1e-6);
        assert!(transform_batch_body(
            &b,
            &BatchTransformV2::ScaleReference {
                world_pivot: p,
                axes: [true, false, false],
                reference_length: 3.,
                target_length: 0.,
            }
        )
        .is_err());
        assert!(transform_batch_body(
            &b,
            &BatchTransformV2::ScaleReference {
                world_pivot: p,
                axes: [true, false, false],
                reference_length: f64::NAN,
                target_length: 1.,
            }
        )
        .is_err());
    let mut c = box_at(Vec3::zero(), false);
    c.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: Vec3::new(0.6, 0.8, 0.),
        y_axis: Vec3::new(-0.8, 0.6, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let z = transform_batch_body(
        &c,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(2., 2., 1.),
        },
    )
    .unwrap();
    check(&c, &z, 96.);
    let sheared = transform_batch_body(
        &c,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(2., 1., 1.),
        },
    )
    .unwrap();
    check(&c, &sheared, 48.);
    let m = transform_batch_body(
        &c,
        &BatchTransformV2::Mirror {
            world_axis: KernelTransformAxisV2::X,
            world_coordinate: 0.,
        },
    )
    .unwrap();
    check(&c, &m, 24.);
}
#[test]
fn cardinal_reference_orientation_rotation_and_refusals() {
    let b = box_at(Vec3::zero(), false);
    let rot = transform_batch_body(
        &b,
        &BatchTransformV2::Rotate {
            world_pivot: Vec3::zero(),
            world_axis: Vec3::unit_z(),
            quarter_turns: 1,
        },
    )
    .unwrap();
    check(&b, &rot, 24.);
    assert_eq!(extrema(&rot, 0).unwrap(), (-3., 0.));
    assert!(transform_batch_body(
        &b,
        &BatchTransformV2::Rotate {
            world_pivot: Vec3::zero(),
            world_axis: Vec3::new(1., 1., 0.),
            quarter_turns: 1
        }
    )
    .is_err());
    let delta = Vec3::new(8., 9., 0.);
    let a = transform_batch_body(
        &b,
        &BatchTransformV2::Orient2Pt {
            source: [Vec3::zero(), Vec3::unit_x()],
            target: [delta, delta + Vec3::unit_y()],
            normal: Vec3::unit_z(),
        },
    )
    .unwrap();
    check(&b, &a, 24.);
    assert_eq!(a.placement.frame().origin, delta);
    assert_eq!(a.placement.frame().x_axis, Vec3::unit_y());
    let f = transform_batch_body(
        &b,
        &BatchTransformV2::Orient3Pt {
            source: [Vec3::zero(), Vec3::unit_x(), Vec3::unit_y()],
            target: [delta, delta + Vec3::unit_y(), delta + Vec3::unit_z()],
        },
    )
    .unwrap();
    check(&b, &f, 24.);
    assert_eq!(f.placement.frame().normal, Vec3::unit_x());
    assert!(transform_batch_body(
        &b,
        &BatchTransformV2::SetPt {
            axes: [false, false, true],
            world_point: Vec3::zero()
        }
    )
    .is_err());
    let cylinder = primitives::create_cylinder(
        BodyId("c".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        5.,
    )
    .unwrap();
    let op=BatchTransformV2::Align {world_axis:KernelTransformAxisV2::X,anchor:BatchAlignAnchorV2::Min,world_coordinate:0.};
    let moved=transform_batch_body(&cylinder,&op).unwrap();
    assert_eq!(moved.placement.frame().origin,Vec3::new(2.,0.,0.));
    let mut same=moved;same.placement=cylinder.placement;assert_eq!(same,cylinder);
    let mut trimmed=cylinder;
    let wall=trimmed.faces.iter_mut().find(|f|matches!(f.surface,Surface3D::Cylinder{..})).unwrap();
    wall.domain.u.max=std::f64::consts::PI;
    assert!(transform_batch_body(&trimmed,&op).is_err());
}
#[test]
fn setpt_exact_constant_open_sheet_only() {
    let q = [[0., 0.], [4., 0.], [4., 2.], [0., 2.]];
    let b = create_planar_srf(
        BodyId("sheet".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: q[i],
                    end: q[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        GEOMETRY_TOLERANCE,
    )
    .unwrap();
    let r = transform_batch_body(
        &b,
        &BatchTransformV2::SetPt {
            axes: [false, false, true],
            world_point: Vec3::new(0., 0., 7.),
        },
    )
    .unwrap();
    assert_eq!(extrema(&r, 2).unwrap(), (7., 7.));
    assert_eq!(b.vertices, r.vertices);
    assert!(transform_batch_body(
        &b,
        &BatchTransformV2::SetPt {
            axes: [true, false, false],
            world_point: Vec3::zero()
        }
    )
    .is_err());
}

#[test]
fn general_rotate_mirror_scale_axis_and_scale_plane_work_on_boxes_and_rotated_boxes() {
    let b = box_at(Vec3::zero(), false);
    // 1. Rotate 45 deg around Z
    let rot45 = transform_batch_body(
        &b,
        &BatchTransformV2::RotateAngle {
            world_pivot: Vec3::zero(),
            world_axis: Vec3::unit_z(),
            radians: std::f64::consts::FRAC_PI_4,
        },
    )
    .unwrap();
    validate::validate(&rot45, GEOMETRY_TOLERANCE).unwrap();

    // 2. Scale1D along diagonal (1,1,0) on the 45-deg rotated box
    let scaled_rot = transform_batch_body(
        &rot45,
        &BatchTransformV2::ScaleAxis {
            world_pivot: Vec3::zero(),
            world_axis: Vec3::new(1., 1., 0.),
            factor: 2.0,
        },
    )
    .unwrap();
    validate::validate(&scaled_rot, GEOMETRY_TOLERANCE).unwrap();

    // 3. Diagonal Mirror across x = y plane (normal (1,-1,0)) on rotated box
    let mirrored = transform_batch_body(
        &rot45,
        &BatchTransformV2::MirrorPlane {
            world_origin: Vec3::zero(),
            world_normal: Vec3::new(1., -1., 0.),
        },
    )
    .unwrap();
    validate::validate(&mirrored, GEOMETRY_TOLERANCE).unwrap();

    // 4. Scale2D perpendicular to tilted normal (1,1,1)
    let scaled2d = transform_batch_body(
        &b,
        &BatchTransformV2::ScalePlane {
            world_pivot: Vec3::zero(),
            world_normal: Vec3::new(1., 1., 1.),
            factor: 1.5,
        },
    )
    .unwrap();
    validate::validate(&scaled2d, GEOMETRY_TOLERANCE).unwrap();
}

#[test]
fn non_dyadic_scale_supports_analytic_cylinder_cone_sphere_hemisphere_and_torus() {
    let origin_p = RigidPlacement::try_from(Plane::xy()).unwrap();
    let cyl = primitives::create_cylinder(BodyId("cyl".into()), origin_p, 2., 5.).unwrap();
    let cyl_axial = transform_batch_body(
        &cyl,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1., 1., 1.79),
        },
    )
    .unwrap();
    validate::validate(&cyl_axial, GEOMETRY_TOLERANCE).unwrap();
    assert!(
        (volume_centroid(&cyl_axial, GEOMETRY_TOLERANCE).unwrap().volume
            - std::f64::consts::PI * 4. * 5. * 1.79)
            .abs()
            < 1e-5
    );
    let cyl_radial = transform_batch_body(
        &cyl,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1.35, 1.35, 1.),
        },
    )
    .unwrap();
    validate::validate(&cyl_radial, GEOMETRY_TOLERANCE).unwrap();
    assert!(
        (volume_centroid(&cyl_radial, GEOMETRY_TOLERANCE).unwrap().volume
            - std::f64::consts::PI * (2.0_f64 * 1.35).powi(2) * 5.)
            .abs()
            < 1e-5
    );
    let cyl_uniform = transform_batch_body(
        &cyl,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(0.73, 0.73, 0.73),
        },
    )
    .unwrap();
    validate::validate(&cyl_uniform, GEOMETRY_TOLERANCE).unwrap();
    assert!(transform_batch_body(
        &cyl,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1.5, 1., 1.),
        }
    )
    .is_err());

    let cone = primitives::create_cone(BodyId("cone".into()), origin_p, 2., 4.).unwrap();
    let cone_axial = transform_batch_body(
        &cone,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1., 1., 1.79),
        },
    )
    .unwrap();
    validate::validate(&cone_axial, GEOMETRY_TOLERANCE).unwrap();
    let cone_radial = transform_batch_body(
        &cone,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1.35, 1.35, 1.),
        },
    )
    .unwrap();
    validate::validate(&cone_radial, GEOMETRY_TOLERANCE).unwrap();
    let cone_uniform = transform_batch_body(
        &cone,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(0.73, 0.73, 0.73),
        },
    )
    .unwrap();
    validate::validate(&cone_uniform, GEOMETRY_TOLERANCE).unwrap();

    let sphere = primitives::create_sphere(BodyId("sph".into()), origin_p, 2.).unwrap();
    let sphere_uniform = transform_batch_body(
        &sphere,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(0.73, 0.73, 0.73),
        },
    )
    .unwrap();
    validate::validate(&sphere_uniform, GEOMETRY_TOLERANCE).unwrap();
    assert!(transform_batch_body(
        &sphere,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(1.5, 1., 1.),
        }
    )
    .is_err());

    let hemi = primitives::create_hemisphere(BodyId("hemi".into()), origin_p, 2.).unwrap();
    let hemi_uniform = transform_batch_body(
        &hemi,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(0.75, 0.75, 0.75),
        },
    )
    .unwrap();
    validate::validate(&hemi_uniform, GEOMETRY_TOLERANCE).unwrap();

    let torus = primitives::create_torus(BodyId("torus".into()), origin_p, 5., 1.).unwrap();
    let torus_uniform = transform_batch_body(
        &torus,
        &BatchTransformV2::Scale {
            world_pivot: Vec3::zero(),
            factors: Vec3::new(0.73, 0.73, 0.73),
        },
    )
    .unwrap();
    validate::validate(&torus_uniform, GEOMETRY_TOLERANCE).unwrap();
}

#[test]
fn batch_move_allows_normal_binary64_rounding_but_rejects_absorption_and_vanishing_shifts() {
    let mut b = box_at(Vec3::new(0.15, 3.421873, 0.0), false);
    let delta = Vec3::new(0.6, 5.194281, -1.3);
    let moved = transform_batch_body(
        &b,
        &BatchTransformV2::Move {
            world_displacement: delta,
        },
    )
    .unwrap();
    let origin = moved.placement.frame().origin;
    assert_eq!(origin.x, 0.15_f64 + 0.6_f64);
    assert_eq!(origin.y, 3.421873_f64 + 5.194281_f64);
    assert_eq!(origin.z, 0.0_f64 + -1.3_f64);

    // Catastrophic absorption (residual 1.0 >> 1e-9) must stay rejected.
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(1.0, 0.0, 0.0),
        ..Plane::xy()
    })
    .unwrap();
    assert!(transform_batch_body(
        &b,
        &BatchTransformV2::Move {
            world_displacement: Vec3::new(2_f64.powi(55), 0.0, 0.0),
        },
    )
    .is_err());

    // Vanishing shift (1.0 + 2^-54 == 1.0) must stay rejected.
    assert!(transform_batch_body(
        &b,
        &BatchTransformV2::Move {
            world_displacement: Vec3::new(2_f64.powi(-54), 0.0, 0.0),
        },
    )
    .is_err());
}

#[test]
fn batch_move_preserves_real_station_displacement_with_sub_ulp_orthogonal_mouse_residual() {
    let b = box_at(Vec3::new(17.6, 11., 0.), false);
    let delta = Vec3::new(1.7763568394002505e-15, 4.499999696343544, 0.);
    let moved = transform_batch_body(&b, &BatchTransformV2::Move { world_displacement: delta }).unwrap();
    let origin = moved.placement.frame().origin;
    assert_eq!(origin, Vec3::new(17.6, 11. + delta.y, 0.));
    assert_eq!(moved.vertices, b.vertices);
    assert_eq!(moved.edges, b.edges);
    validate::validate(&moved, GEOMETRY_TOLERANCE).unwrap();
    let mut too_far = b.clone();
    too_far.placement = RigidPlacement::try_from(Plane { origin: Vec3::new(2_f64.powi(55), 11., 0.), ..Plane::xy() }).unwrap();
    assert!(transform_batch_body(&too_far, &BatchTransformV2::Move { world_displacement: Vec3::new(1., 4., 0.) }).is_err());
}
