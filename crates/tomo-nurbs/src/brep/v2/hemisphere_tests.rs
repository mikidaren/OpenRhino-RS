use super::*;
use crate::brep::v2::{
    measure::{measure, volume_centroid},
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
};
use std::collections::BTreeSet;

const RAW214: &str = include_str!("fixtures/hemisphere-214-mm.stp");
const RAW242: &str = include_str!("fixtures/hemisphere-242-mapped-mm.stp");

#[test]
fn hemisphere_v2_native_and_independent_steps_preserve_the_single_equator() {
    let native = create_hemisphere(
        BodyId("native dome".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
    )
    .unwrap();
    for b in [
        native,
        read_step(RAW214).unwrap(),
        read_step(RAW242).unwrap(),
    ] {
        crate::brep::v2::validate::validate(&b, 1e-9).unwrap();
        assert_eq!(
            (
                b.vertices.len(),
                b.edges.len(),
                b.faces.len(),
                b.loops.len(),
                b.coedges.len()
            ),
            (1, 1, 2, 2, 2)
        );
        assert_eq!(b.edges[0].start, b.edges[0].end);
        assert!(b
            .coedges
            .iter()
            .all(|x| x.edge == b.edges[0].id && x.twin.is_some()));
        assert_eq!(b.vertices[0].position, Vec3::new(2., 0., 0.));
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, schema).unwrap();
            assert_eq!(s.matches("SPHERICAL_SURFACE(").count(), 1);
            assert_eq!(s.matches("PLANE(").count(), 1);
            assert_eq!(s.matches("EDGE_CURVE(").count(), 1);
            assert!(!s.contains("TESSELLATED"));
            assert_eq!(read_step(&s).unwrap(), b);
        }
    }
}

#[test]
fn hemisphere_v2_world_properties_and_display_are_not_a_rotated_cube() {
    let b = read_step(RAW242).unwrap();
    let mass = measure(&b).unwrap();
    assert!((mass.area - 12. * PI).abs() < 1e-12);
    assert!((mass.volume - 16. * PI / 3.).abs() < 1e-12);
    assert!(mass.centroid.distance(Vec3::new(10.45, -2., 3.6)) < 1e-12);
    assert!(mass.bounds.min.distance(Vec3::new(8.4, -4., 1.8)) < 1e-12);
    assert!(mass.bounds.max.distance(Vec3::new(12., 0., 5.)) < 1e-12);
    assert_eq!(volume_centroid(&b, 1e-9).unwrap().centroid, mass.centroid);
    let lo = tessellate(&b, 0.08).unwrap();
    let hi = tessellate(&b, 0.02).unwrap();
    assert_eq!(hi.placement, b.placement);
    assert!(hi.mesh.triangle_count() > lo.mesh.triangle_count());
    assert_eq!(
        hi.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
        b.faces.iter().map(|f| &f.id).collect()
    );
    assert!(hi.edge_segment_ids.iter().all(|id| id == &b.edges[0].id));
    let segments = hi.edge_segment_ids.len();
    assert!(segments > 4);
    assert_eq!(hi.mesh.edges.len(), 2 * segments);
    for (i, pair) in hi.mesh.edges.chunks_exact(2).enumerate() {
        assert_eq!(
            pair,
            &[hi.mesh.positions[i], hi.mesh.positions[(i + 1) % segments]]
        );
    }
    let plane = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Plane { .. }))
        .unwrap();
    for (tri, face) in hi.mesh.indices.chunks_exact(3).zip(&hi.triangle_face_ids) {
        let [a, c, d] =
            [tri[0], tri[1], tri[2]].map(|i| Vec3::from_f32(hi.mesh.positions[i as usize]));
        let cross = (c - a).cross(d - a);
        if face == &plane.id {
            assert_eq!([a.z, c.z, d.z], [0.; 3]);
            assert!(cross.z < 0.);
        } else {
            assert!(a.z >= 0. && c.z >= 0. && d.z >= 0.);
            assert!(cross.dot(a + c + d) > 0.);
        }
    }
}

#[test]
fn hemisphere_v2_rejects_inexact_caps_partial_latitudes_and_nonrigid_mapping() {
    let b = read_step(RAW214).unwrap();
    let mut off = b.clone();
    let Surface3D::Plane { frame } = &mut off.faces[1].surface else {
        panic!("expected disk")
    };
    frame.origin.z = 2_f64.powi(-32);
    assert!(matches!(
        crate::brep::v2::validate::validate(&off, 1e-9),
        Err(BrepV2Error::InvalidGeometry { .. })
    ));
    let mut partial = b.clone();
    partial.faces[0].domain.v.max = FRAC_PI_2.next_down();
    assert!(matches!(
        crate::brep::v2::validate::validate(&partial, 1e-9),
        Err(BrepV2Error::InvalidGeometry { .. })
    ));
    let flipped = RAW214.replace(
        "ADVANCED_FACE('under-disk',(#26),#19,.F.)",
        "ADVANCED_FACE('under-disk',(#26),#19,.T.)",
    );
    assert_ne!(flipped, RAW214);
    assert!(read_step(&flipped).is_err());
    let scaled = RAW242.replace("#33,#31,1.,#34", "#33,#31,2.,#34");
    assert_ne!(scaled, RAW242);
    assert!(matches!(
        read_step(&scaled),
        Err(BrepV2Error::UnsupportedInterchange(_))
    ));
}

#[test]
fn hemisphere_v2_equator_join_vertex_must_be_exact_and_representable() {
    let b = read_step(RAW214).unwrap();
    let mut near = b.clone();
    near.vertices[0].position.z = 2_f64.powi(-32);
    let msg = |b: &BrepBodyV2| {
        assert!(matches!(crate::brep::v2::validate::validate(b,1e-9),
           Err(BrepV2Error::InvalidGeometry{reason,..}) if reason.contains("same exact directed equator")));
    };
    msg(&near);
    let mut shifted_radius = b.clone();
    let PCurve2D::Arc { radius, .. } = &mut shifted_radius.coedges[1].pcurve else {
        panic!("missing cap circle");
    };
    *radius = radius.next_up();
    msg(&shifted_radius);
    let raw = RAW214.replace(
        "#14=CARTESIAN_POINT('',(2000.,0.,0.));",
        "#14=CARTESIAN_POINT('',(0.,2000.,0.));",
    );
    assert_ne!(raw, RAW214);
    assert!(read_step(&raw).is_err());
    let mut collapsed = b;
    let far = (1_u64 << 55) as f64;
    let base = Vec3::new(far, far, 0.);
    for f in &mut collapsed.faces {
        match &mut f.surface {
            Surface3D::Plane { frame } | Surface3D::Sphere { frame, .. } => frame.origin = base,
            _ => panic!("expected plane or sphere"),
        }
    }
    let Curve3D::Circle { frame, .. } = &mut collapsed.edges[0].curve else {
        panic!("expected circle");
    };
    frame.origin = base;
    collapsed.vertices[0].position = base;
    msg(&collapsed);
}

#[test]
fn hemisphere_v2_bounds_use_actual_stored_rigid_axes() {
    let mut frame = Plane::xy();
    frame.x_axis.x = 1. + 2_f64.powi(-46);
    let b = create_hemisphere(
        BodyId("rounded rigid basis".into()),
        RigidPlacement::try_from(frame).unwrap(),
        1e6,
    )
    .unwrap();
    let bbox = measure(&b).unwrap().bounds;
    let p = b.placement.world_vector(b.vertices[0].position).unwrap();
    assert!(p.x > 1e6);
    assert_eq!(bbox.max.x, p.x);
}
