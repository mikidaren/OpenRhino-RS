use super::*;
use crate::brep::v2::{
    measure::{measure, volume_centroid},
    primitives::create_box,
    tessellate::tessellate,
};

fn box_cavity(cavity_x: f64) -> BrepBodyV2 {
    let placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    let mut b = create_box(BodyId("host".into()), placement, 8., 6., 4.).unwrap();
    let cavity = create_box(BodyId("cavity".into()), placement, 2., 3., 2.).unwrap();
    second_shell(&mut b, cavity, 1., Vec3::new(cavity_x, 2., 1.), true);
    b
}

#[test]
fn sealed_cardinal_box_void_native_measure_and_inward_owned_display() {
    let mut b = box_cavity(1.);
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -2., 3.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    b.shells.reverse();
    validate(&b, T).unwrap();
    let proof = sealed_cardinal_box_void(&b, T).unwrap().unwrap();
    assert_eq!(proof.roles(), (1, 0));

    // 8*6*4 - 2*3*2; both actual boundaries count toward the area.
    let m = measure(&b).unwrap();
    let world_center = Vec3::new(12., 32. / 15., 179. / 30.);
    assert!((m.volume - 180.).abs() < 1e-11, "{m:?}");
    assert!((m.area - 240.).abs() < 1e-11, "{m:?}");
    assert!(m.centroid.distance(world_center) < 1e-11, "{m:?}");
    assert_eq!(
        (m.bounds.min, m.bounds.max),
        (Vec3::new(10., -2., 3.), Vec3::new(14., 6., 9.))
    );
    let moments = volume_centroid(&b, T).unwrap();
    assert_eq!((moments.volume, moments.centroid), (m.volume, m.centroid));

    let shown = tessellate(&b, 0.01).unwrap();
    assert_eq!(shown.placement, b.placement);
    assert_eq!(
        (shown.triangle_face_ids.len(), shown.edge_segment_ids.len()),
        (24, 24)
    );
    let center = Vec3::new(2., 3.5, 2.);
    let mut seen = BTreeSet::new();
    for (face, triangle) in shown
        .triangle_face_ids
        .iter()
        .zip(shown.mesh.indices.chunks_exact(3))
    {
        if b.shells[0].faces.contains(face) {
            let [a, b, c] =
                std::array::from_fn(|i| Vec3::from_f32(shown.mesh.positions[triangle[i] as usize]));
            let n = (b - a).cross(c - a);
            assert!(
                n.dot(center - a) > 0.,
                "cavity triangle normal points away for {face:?}"
            );
            seen.insert(face);
        }
    }
    assert_eq!(seen.len(), 6);
}

#[test]
fn sealed_cardinal_box_void_native_rejects_touch_and_loose_uv_for_measurement() {
    let touch = box_cavity(0.);
    assert!(sealed_cardinal_box_void(&touch, T).unwrap().is_err());
    assert!(measure(&touch).is_err());

    let mut loose = box_cavity(1.);
    let f = &mut loose.faces[6];
    f.domain.u.max = f.domain.u.max.next_up();
    validate(&loose, T).expect("existing native tolerance accepts a harmless loose UV domain");
    assert!(matches!(
        sealed_cardinal_box_void(&loose, T).unwrap(),
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "sealed_cardinal_box_void",
            ..
        })
    ));
    assert!(
        measure(&loose).is_err(),
        "do not route broader native convex shells into this exact area path"
    );
}
