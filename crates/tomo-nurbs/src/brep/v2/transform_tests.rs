use super::*;
use crate::brep::v2::{measure::measure, migrate::decode_v2_json, primitives::create_box};

const T: f64 = 1e-9;

fn fixture() -> BrepBodyV2 {
    create_box(
        BodyId("block".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
        4.,
    )
    .unwrap()
}

fn same_ids(original: &BrepBodyV2, result: &TransformResult) {
    assert_eq!(topology(original), topology(&result.body));
    assert_eq!(result.evolution.preserved.len(), topology(original).len());
    assert!(result.evolution.preserved.iter().all(|p| p.from == p.to));
    assert!(result.evolution.split.is_empty());
    assert!(result.evolution.merged.is_empty());
    assert!(result.evolution.created.is_empty());
    assert!(result.evolution.deleted.is_empty());
    crate::brep::v2::validate::validate(&result.body, T).unwrap();
    let archive = serde_json::to_string(&result.body).unwrap();
    assert_eq!(decode_v2_json(&archive).unwrap(), result.body);
}

#[test]
fn rigid_edits_preserve_all_body_local_geometry_and_ids() {
    let b = fixture();
    let delta = Vec3::new(8., -2., 4.);
    let moved = move_body(&b, delta, T).unwrap();
    same_ids(&b, &moved);
    assert_eq!(moved.body.placement.frame().origin, delta);
    let mut local = moved.body.clone();
    local.placement = b.placement;
    assert_eq!(
        serde_json::to_vec(&local).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );

    let pivot = Vec3::new(1., 1., 0.);
    let rotated = rotate_body(&b, pivot, Vec3::unit_z(), FRAC_PI_2, T).unwrap();
    same_ids(&b, &rotated);
    let frame = rotated.body.placement.frame();
    assert_eq!(frame.origin, Vec3::new(2., 0., 0.));
    assert_eq!(frame.x_axis, Vec3::unit_y());
    assert_eq!(frame.y_axis, -Vec3::unit_x());
    assert_eq!(frame.normal, Vec3::unit_z());
    let inverse = rotate_body(&rotated.body, pivot, Vec3::unit_z(), -FRAC_PI_2, T).unwrap();
    assert_eq!(inverse.body, b);
    let elevated = move_body(&b, Vec3::unit_z(), T).unwrap();
    let far_along_axis = Vec3::new(pivot.x, pivot.y, 2_f64.powi(55));
    let stable = rotate_body(&elevated.body, far_along_axis, Vec3::unit_z(), FRAC_PI_2, T).unwrap();
    assert_eq!(stable.body.placement.frame().origin, Vec3::new(2., 0., 1.));

    let mut local = rotated.body;
    local.placement = b.placement;
    assert_eq!(
        serde_json::to_vec(&local).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );

    let circle = crate::brep::v2::primitives::create_sphere(
        BodyId("analytic-sphere".into()),
        b.placement,
        2.,
    )
    .unwrap();
    let moved = move_body(&circle, delta, T).unwrap();
    same_ids(&circle, &moved);
    assert_eq!(circle.faces, moved.body.faces);
    assert_eq!(measure(&moved.body).unwrap().centroid, delta);
}

#[test]
fn scales_change_exact_geometry_and_uv_without_reminting_ids() {
    use TransformAxis::*;
    let b = fixture();
    let s1 = scale_1d(&b, Vec3::new(1., 0., 0.), X, 2., T).unwrap();
    let s2 = scale_2d(&b, Vec3::zero(), [X, Z], [1.5, 0.5], T).unwrap();
    let s3 = scale_3d(&b, Vec3::zero(), Vec3::new(1.5, 2., 0.5), T).unwrap();
    for (s, extent, volume) in [
        (s1, Vec3::new(4., 3., 4.), 48.),
        (s2, Vec3::new(3., 3., 2.), 18.),
        (s3, Vec3::new(3., 6., 2.), 36.),
    ] {
        same_ids(&b, &s);
        assert_eq!(s.body.placement, b.placement);
        let m = measure(&s.body).unwrap();
        assert_eq!(m.bounds.max - m.bounds.min, extent);
        assert!((m.volume - volume).abs() < 1e-10);
    }
    assert_eq!(b, fixture());
}

#[test]
fn mirror_keeps_ids_and_reorients_winding_and_exact_uv() {
    let b = fixture();
    let mirrored = mirror_body(&b, TransformAxis::X, 2., T).unwrap();
    same_ids(&b, &mirrored);
    for (a, z) in b.vertices.iter().zip(&mirrored.body.vertices) {
        assert_eq!(
            z.position,
            Vec3::new(4. - a.position.x, a.position.y, a.position.z)
        );
    }
    for (a, z) in b.loops.iter().zip(&mirrored.body.loops) {
        assert!(a.coedges.iter().rev().eq(&z.coedges));
    }
    for (a, z) in b.coedges.iter().zip(&mirrored.body.coedges) {
        assert_eq!(z.edge, a.edge);
        assert_eq!(z.twin, a.twin);
        assert_ne!(z.orientation, a.orientation);
    }
    let m = measure(&mirrored.body).unwrap();
    assert_eq!(m.bounds.min, Vec3::new(2., 0., 0.));
    assert_eq!(m.bounds.max, Vec3::new(4., 3., 4.));
    assert!((m.volume - 24.).abs() < 1e-10);
    let roundtrip = mirror_body(&mirrored.body, TransformAxis::X, 2., T).unwrap();
    assert_eq!(b, roundtrip.body);
}

#[test]
fn copy_creates_separate_deterministic_handles_with_lineage() {
    let b = fixture();
    let new_id = BodyId("detached-copy".into());
    let copied = copy_body(&b, new_id.clone(), T).unwrap();
    assert_eq!(copied, copy_body(&b, new_id.clone(), T).unwrap());
    assert_eq!(copied.body.id, new_id);
    assert_eq!(b.placement, copied.body.placement);
    let expected = topology(&b);
    let actual = topology(&copied.body);
    assert_eq!(expected.len(), actual.len());
    for ((from, to), link) in expected
        .iter()
        .zip(&actual)
        .zip(&copied.evolution.preserved)
    {
        assert_ne!(from.entity, to.entity);
        assert_eq!(&link.from, from);
        assert_eq!(&link.to, to);
    }
    assert_eq!(copied.evolution.preserved.len(), expected.len());
    assert!(copied.evolution.created.is_empty());
    assert!(copied.evolution.deleted.is_empty());
    assert_eq!(measure(&b).unwrap(), measure(&copied.body).unwrap());
    assert_eq!(b, fixture());
}

#[test]
fn unsupported_or_inexact_edits_fail_without_mutating_source() {
    let b = fixture();
    let same = b.clone();
    assert!(matches!(
        rotate_body(&b, Vec3::zero(), Vec3::unit_z(), TAU.next_up(), T),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "rotate",
            ..
        })
    ));
    assert!(matches!(
        rotate_body(&b, Vec3::zero(), Vec3::zero(), 0.3, T),
        Err(BrepV2Error::InvalidParameter { field: "axis", .. })
    ));
    assert!(matches!(
        scale_2d(&b, Vec3::zero(), [TransformAxis::X; 2], [1., 2.], T),
        Err(BrepV2Error::InvalidParameter { field: "axes", .. })
    ));
    assert!(matches!(
        scale_1d(&b, Vec3::zero(), TransformAxis::Y, 1_f64.next_up(), T),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "scale1d",
            ..
        })
    ));
    assert!(matches!(
        copy_body(&b, b.id.clone(), T),
        Err(BrepV2Error::InvalidParameter {
            field: "body_id",
            ..
        })
    ));
    assert_eq!(b, same);

    let mut far = b.clone();
    far.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(2_f64.powi(55), 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    assert!(matches!(
        move_body(&far, Vec3::unit_x(), T),
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "move",
            ..
        })
    ));

    let sphere =
        crate::brep::v2::primitives::create_sphere(BodyId("sphere".into()), b.placement, 2.)
            .unwrap();
    assert!(matches!(
        scale_3d(&sphere, Vec3::zero(), Vec3::new(2., 2., 2.), T),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "scale3d",
            ..
        })
    ));
    assert!(matches!(
        mirror_body(&sphere, TransformAxis::X, 0., T),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "mirror",
            ..
        })
    ));
}

fn close_point(actual: Vec3, expected: Vec3, epsilon: f64) {
    for (actual, expected) in xyz(actual).into_iter().zip(xyz(expected)) {
        assert!(
            (actual - expected).abs() <= epsilon,
            "{actual} vs {expected}"
        );
    }
}

#[test]
fn arbitrary_rotation_about_remote_cardinal_line_encloses_analytic_pose() {
    let b = fixture();
    let phi = FRAC_PI_2 * 0.5;
    let r = 2_f64.sqrt() * 0.5;
    let pivot = Vec3::new(1., 2., 2_f64.powi(55));
    let rz = rotate_body(&b, pivot, Vec3::unit_z(), phi, T).unwrap();
    same_ids(&b, &rz);
    assert_eq!(rz, rotate_body(&b, pivot, Vec3::unit_z(), phi, T).unwrap());
    let f = rz.body.placement.frame();
    close_point(f.origin, Vec3::new(1. + r, 2. - 3. * r, 0.), 3e-14);
    close_point(f.x_axis, Vec3::new(r, r, 0.), 3e-14);
    close_point(f.y_axis, Vec3::new(-r, r, 0.), 3e-14);
    assert_eq!(f.normal, Vec3::unit_z());
    let inv = rotate_body(&rz.body, pivot, Vec3::unit_z(), -phi, T).unwrap();
    let f = inv.body.placement.frame();
    close_point(f.origin, Vec3::zero(), 5e-14);
    close_point(f.x_axis, Vec3::unit_x(), 5e-14);
    close_point(f.y_axis, Vec3::unit_y(), 5e-14);
    let mut local = rz.body;
    local.placement = b.placement;
    assert_eq!(
        serde_json::to_vec(&local).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
}

#[test]
fn arbitrary_tilted_axis_scales_without_squaring_extreme_input() {
    let b = fixture();
    let phi = TAU / 3.;
    let pivot = Vec3::new(1., 2., 3.);
    let mut oracle = None;
    // 120 degrees about (1,1,1) maps (x,y,z) -> (z,x,y).
    for k in [f64::from_bits(1), 1., f64::MAX] {
        let rz = rotate_body(&b, pivot, Vec3::new(k, k, k), phi, T).unwrap();
        same_ids(&b, &rz);
        let f = rz.body.placement.frame();
        close_point(f.origin, Vec3::new(-2., 1., 1.), 5e-14);
        close_point(f.x_axis, Vec3::unit_y(), 5e-14);
        close_point(f.y_axis, Vec3::unit_z(), 5e-14);
        close_point(f.normal, Vec3::unit_x(), 5e-14);
        assert_eq!(*oracle.get_or_insert(rz.body.placement), rz.body.placement);
    }
}

#[test]
fn arbitrary_rotation_keeps_analytic_geometry_unbaked_and_refuses_uncertified_origin() {
    let b = fixture();
    let sphere =
        crate::brep::v2::primitives::create_sphere(BodyId("rotate-sphere".into()), b.placement, 2.)
            .unwrap();
    let axis = Vec3::new(2., -3., 7.);
    let rz = rotate_body(&sphere, Vec3::zero(), axis, -0.3, T).unwrap();
    same_ids(&sphere, &rz);
    let mut local = rz.body;
    local.placement = sphere.placement;
    assert_eq!(
        serde_json::to_vec(&local).unwrap(),
        serde_json::to_vec(&sphere).unwrap()
    );

    let snapshot = b.clone();
    assert!(matches!(
        rotate_body(&b, Vec3::new(2_f64.powi(55), 0., 0.), Vec3::unit_z(), FRAC_PI_2 * 0.5, T),
        Err(BrepV2Error::UnsupportedDegeneracy { operation: "rotate", ref reason })
            if reason.contains("origin")
    ));
    assert_eq!(b, snapshot);
}
