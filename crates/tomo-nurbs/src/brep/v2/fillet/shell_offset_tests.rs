use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::{create_box, create_cylinder},
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
use tomo_geom::Plane;
const T: f64 = 1e-9;
fn p() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn rect() -> BrepBodyV2 {
    create_box(BodyId("host".into()), p(), 6., 4., 2.).unwrap()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} vs {b}")
}
fn prism(xy: &[[f64; 2]]) -> BrepBodyV2 {
    let outer = xy
        .iter()
        .zip(xy.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    create_extrude_profile(
        BodyId("oblique".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer,
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        T,
    )
    .unwrap()
}
#[test]
fn miter_is_normal_distance_not_scaling() {
    let a = rect();
    let d = 0.25;
    for h in [d, -d] {
        let r = offset_solid(&a, h, T).unwrap();
        let m = measure(&r.body).unwrap();
        close(m.volume, (6. + 2. * h) * (4. + 2. * h) * (2. + 2. * h));
        close(m.centroid.x, 3.);
        close(m.centroid.y, 2.);
        close(m.centroid.z, 1.);
        assert_eq!(r.evolution, same_ids(&a));
        assert_eq!(r.body.placement, a.placement);
    }
    let a = prism(&[[0., 0.], [3., 0.], [0., 4.]]);
    // Right triangle with inradius one: reducing every support by a quarter
    // scales the two-dimensional section by 3/4; extrusion depth loses 1/2.
    let q = offset_solid(&a, -d, T).unwrap();
    close(measure(&q.body).unwrap().volume, 6. * 0.75 * 0.75 * 3.5);
}
#[test]
fn void_owns_new_ids_and_roundtrips_real_step() {
    let a = rect();
    let id = ShellId("wall-cavity-1".into());
    let old = serde_json::to_vec(&a).unwrap();
    let s = shell_solid(&a, id.clone(), 0.25, T).unwrap();
    assert_eq!(s.body.shells[0], a.shells[0]);
    assert_eq!(s.body.shells[1].id, id);
    assert_eq!(s.body.shells[1].kind, ShellKind::Void);
    assert_eq!(s.evolution.preserved, same_ids(&a).preserved);
    assert_eq!(s.evolution.created.len() + 1, s.evolution.preserved.len());
    assert_eq!(old, serde_json::to_vec(&a).unwrap());
    close(measure(&s.body).unwrap().volume, 48. - 5.5 * 3.5 * 1.5);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&s.body, schema).unwrap();
        assert!(step.contains("BREP_WITH_VOIDS"));
        assert_eq!(s.body, read_step(&step).unwrap());
    }
    let s2 = shell_solid(&a, ShellId("wall-cavity-2".into()), 0.125, T).unwrap();
    let ids: BTreeSet<_> = s
        .evolution
        .created
        .iter()
        .map(|r| r.entity.clone())
        .collect();
    assert!(s2
        .evolution
        .created
        .iter()
        .all(|r| !ids.contains(&r.entity)));
}
#[test]
fn collapse_concavity_and_curvature_do_not_return_an_edit() {
    let a = rect();
    for h in [-1., -1.5, -3., 0., f64::NAN] {
        assert!(offset_solid(&a, h, T).is_err(), "{h}");
    }
    for id in [
        a.shells[0].id.clone(),
        ShellId(a.id.0.clone()),
        ShellId(" ".into()),
    ] {
        assert!(shell_solid(&a, id, 0.2, T).is_err())
    }
    let x = prism(&[[0., 0.], [3., 0.], [3., 1.], [1., 1.], [1., 3.], [0., 3.]]);
    assert!(matches!(
        offset_solid(&x, 0.1, T),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let c = create_cylinder(BodyId("round".into()), p(), 2., 3.).unwrap();
    assert!(matches!(
        offset_solid(&c, 0.1, T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn placed_shell_retains_placement_boundary_and_local_mass() {
    let mut a = rect();
    let fr = Plane {
        origin: Vec3::new(100_000_000., -8192., 625.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    };
    a.placement = RigidPlacement::try_from(fr).unwrap();
    let outer = a.clone();
    let h = shell_solid(&a, ShellId("reserve".into()), 0.125, T).unwrap();
    assert_eq!(a, outer);
    assert_eq!(h.body.placement, a.placement);
    assert_eq!(h.body.shells[0], a.shells[0]);
    for f in &a.faces {
        assert!(h.body.faces.contains(f));
    }
    let m = measure(&h.body).unwrap();
    close(m.volume, 48. - 5.75 * 3.75 * 1.75);
    assert!((m.centroid - Vec3::new(100_000_001., -8189., 627.)).length() < 1e-7);
}

#[test]
fn insufficient_clearance_and_collapsed_void_leave_source_unchanged() {
    let a = rect();
    let snapshot = serde_json::to_vec(&a).unwrap();
    for thickness in [T, T.next_down(), 1. - T * 0.125, 1., 2., f64::INFINITY] {
        assert!(
            shell_solid(&a, ShellId("refused".into()), thickness, T).is_err(),
            "{thickness}"
        );
    }
    assert_eq!(serde_json::to_vec(&a).unwrap(), snapshot);
}

#[test]
fn sloping_shell_mass_refuses_one_ulp_of_chart_slack() {
    let a = prism(&[[0., 0.], [3., 0.], [0., 4.]]);
    let b = shell_solid(&a, ShellId("oblique-inner".into()), 0.25, T)
        .unwrap()
        .body;
    close(measure(&b).unwrap().volume, 24. - 11.8125);
    for i in 0..b.faces.len() {
        let mut loose = b.clone();
        loose.faces[i].domain.u.max = loose.faces[i].domain.u.max.next_up();
        crate::brep::v2::validate::validate(&loose, T).unwrap();
        assert!(
            matches!(
                measure(&loose),
                Err(BrepV2Error::UnsupportedGeometry {
                    operation: "measure",
                    ..
                })
            ),
            "face {i}"
        );
    }
}
