use super::*;
fn build(a: f64, b: f64) -> Result<BrepBodyV2> {
    open_panel(
        BodyId("panel".into()),
        RigidPlacement::try_from(Plane::xy())?,
        &Surface3D::Cylinder {
            frame: Plane::xy(),
            radius: 2.,
        },
        SurfaceDomain {
            u: ParameterRange { min: a, max: b },
            v: ParameterRange { min: 0., max: 8. },
        },
        1e-9,
    )
}
#[test]
fn finite_panel_retains_true_two_arcs_two_generators_and_distinct_face_owned_chart() {
    let a = build(0., FRAC_PI_2).unwrap();
    let b = build(FRAC_PI_2, PI).unwrap();
    for panel in [&a, &b] {
        assert_eq!(panel.shells[0].kind, ShellKind::Open);
        assert_eq!(panel.vertices.len(), 4);
        assert_eq!(
            panel
                .edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
                .count(),
            2
        );
        assert_eq!(
            panel
                .edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
                .count(),
            2
        );
        assert!(panel.coedges.iter().all(|c| c.twin.is_none()));
    }
    assert_eq!(a.edges[1].curve, b.edges[3].curve);
    assert_eq!(a.vertices[1].position, Vec3::new(0., 2., 0.));
    assert_eq!(a.vertices[2].position, Vec3::new(0., 2., 8.));
}
#[test]
fn finite_panel_refuses_periodic_disguised_closed_shifted_pcurve_or_wrong_reported_master() {
    use crate::brep::v2::validate::validate;
    assert!(build(0., TAU).is_err());
    assert!(build(0., 1.).is_err());
    let p = build(FRAC_PI_2, PI).unwrap();
    let mut q = p.clone();
    if let PCurve2D::Line { domain, .. } = &mut q.coedges[0].pcurve {
        domain.min = -1.;
    }
    assert!(validate(&q, 1e-9).is_err());
    let mut q = p.clone();
    q.shells[0].kind = ShellKind::Outer;
    assert!(validate(&q, 1e-9).is_err());
    let mut q = p.clone();
    if let PCurve2D::Line { start, end, .. } = &mut q.coedges[3].pcurve {
        start[0] += TAU;
        end[0] += TAU;
    }
    assert!(validate(&q, 1e-9).is_err());
    let mut q = p.clone();
    if let Curve3D::Arc { radius, .. } = &mut q.edges[2].curve {
        *radius += 1.;
    }
    assert!(validate(&q, 1e-9).is_err());
}
#[test]
fn finite_panel_step_dual_schema_native_roundtrip_rejects_wrong_owner_or_period_shift() {
    use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
    for (i, (a, b)) in [(0., FRAC_PI_2), (FRAC_PI_2, PI)].into_iter().enumerate() {
        let panel = build(a, b).unwrap();
        for format in [StepSchema::Ap214, StepSchema::Ap242] {
            let doc = write_step(&panel, format).unwrap();
            assert_eq!(doc.matches("=PCURVE(").count(), 4);
            assert_eq!(doc.matches("=CYLINDRICAL_SURFACE(").count(), 1);
            assert_eq!(doc.matches("=TRIMMED_CURVE(").count(), 2);
            assert_eq!(doc.matches("=OPEN_SHELL(").count(), 1);
            assert!(!doc.contains("CLOSED_SHELL") && !doc.contains("FACETED"));
            assert_eq!(read_step(&doc).unwrap(), panel);
            let swapped = doc.replacen("DIRECTION('',(0.,1.))", "DIRECTION('',(1.,0.))", 1);
            assert_ne!(swapped, doc);
            assert!(read_step(&swapped).is_err());
            let p = format!(
                "CARTESIAN_POINT('',({},0.))",
                if i == 0 { "0." } else { "1.5707963267948966" }
            );
            let shifted = doc.replacen(&p, "CARTESIAN_POINT('',(6.283185307179586,0.))", 1);
            assert_ne!(shifted, doc);
            assert!(read_step(&shifted).is_err());
        }
    }
}
