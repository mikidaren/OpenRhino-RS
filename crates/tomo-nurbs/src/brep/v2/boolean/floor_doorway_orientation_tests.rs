//! Physically author the fixture in a different local support plane.
//! Reusing the oracle through an inverse *test view* does not change the
//! operation's input/output placement or manufacture topology.
use super::*;
use crate::brep::v2::RigidPlacement;

fn permuted_prism(id: &str, [x0, y0, z0]: Point, [x1, y1, z1]: Point) -> BrepBodyV2 {
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    // P(x,y,z)=(-z,x,-y). The basis (Y,-Z,-X) is proper (det=+1).
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(-z0, 0., 0.),
                x_axis: Vec3::unit_y(),
                y_axis: -Vec3::unit_z(),
                normal: -Vec3::unit_x(),
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(z0 - z1, 0., 0.),
        TOL,
    )
    .unwrap()
}

fn inverse_oracle_view(b: &BrepBodyV2) -> BrepBodyV2 {
    assert_eq!(b.placement.frame(), Plane::xy());
    let mut view = b.clone();
    view.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::zero(),
        x_axis: -Vec3::unit_z(),
        y_axis: Vec3::unit_x(),
        normal: -Vec3::unit_y(),
    })
    .unwrap();
    view
}

#[test]
fn wave_d_floor_doorway_physical_signed_permutation_preserves_lineage_and_refusal() {
    let left = permuted_prism(WALL, [0., 0., 0.], [8., 1., 4.]);
    let right = permuted_prism(TOOL, [2., -1., 0.], [5., 3., 3.]);
    // Both stock and cutter own the genuine local +X support, not Z
    // with an instance-placement rotation outside the Boolean.
    let original_support = support_key(0, 1, 0.);
    face_by_support(&left, original_support);
    face_by_support(&right, original_support);
    let mut live = start(&left, &right);
    let replied = live.execute_at(1, difference()).unwrap();
    let KernelOutputV2::Edited { change } = &replied.output else {
        panic!("expected one exact material transaction");
    };
    let id = entity(WALL);
    let body = live.body(&id).unwrap().clone();
    let bounds = measure(&body).unwrap().bounds;
    assert_eq!(bounds.min, Vec3::new(-4., 0., -1.));
    assert_eq!(bounds.max, Vec3::new(0., 8., 0.));
    let inverse = inverse_oracle_view(&body);
    check_geometry(&inverse);
    check_lineage(
        &inverse_oracle_view(&left),
        &inverse_oracle_view(&right),
        &inverse,
        &change.topology,
    );
    let mut replay = start(&left, &right);
    assert_eq!(replay.execute_at(1, difference()).unwrap(), replied);
    assert_eq!(replay.body(&id).unwrap(), &body);

    // One adjacent floating value separates the real local +X supports.
    let left = permuted_prism(WALL, [0., 0., 1.], [8., 1., 5.]);
    let delta = 1_f64.next_up();
    let right = permuted_prism(TOOL, [2., -1., delta], [5., 3., 4.]);
    face_by_support(&left, support_key(0, 1, -1.));
    face_by_support(&right, support_key(0, 1, -delta));
    let mut refusal = start(&left, &right);
    let before = refusal.export_checkpoint_json().unwrap();
    assert!(matches!(
        refusal.execute_at(1, difference()),
        Err(KernelSessionErrorV2::Geometry(
            BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. }
        ))
    ));
    assert_eq!(refusal.revision(), 1);
    assert_eq!(refusal.history_depths(), (1, 0));
    assert_eq!(refusal.body(&id).unwrap(), &left);
    assert_eq!(refusal.body(&entity(TOOL)).unwrap(), &right);
    assert_eq!(refusal.export_checkpoint_json().unwrap(), before);
}
