use super::*;
use crate::brep::v2::{
    measure::{measure, volume_centroid},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};

const TOL: f64 = 1e-9;
const RAW214: &str = include_str!("fixtures/capsule-slab-214.stp");
const RAW242: &str = include_str!("fixtures/capsule-slab-242.stp");

fn native_capsule(xnorth: f64, ylow: f64) -> BrepBodyV2 {
    let line = |start, end| ProfileSegment::Line { start, end };
    let arc = |center, start_angle| ProfileSegment::Arc {
        center,
        radius: 1.,
        start_angle,
        sweep_angle: PI,
    };
    create_extrude_profile(
        BodyId("native capsule".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: vec![
                line([4., ylow], [xnorth + 1., 8.]),
                arc([xnorth, 8.], 0.),
                line([xnorth - 1., 8.], [2., ylow]),
                arc([3., ylow], PI),
            ],
            holes: vec![],
        },
        Vec3::new(0., 0., 0.25),
        TOL,
    )
    .unwrap()
}

fn oracle(b: &BrepBodyV2) {
    crate::brep::v2::validate::validate(b, TOL).unwrap();
    assert_eq!(
        (
            b.vertices.len(),
            b.edges.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len()
        ),
        (8, 12, 6, 6, 24)
    );
    assert!(b.faces.iter().all(|f| f.inner_loops.is_empty()));
    let m = measure(b).unwrap();
    let v = volume_centroid(b, TOL).unwrap();
    assert!((m.volume - (2. + PI / 4.)).abs() < 1e-10);
    assert!((m.area - (18. + 2.5 * PI)).abs() < 1e-10);
    assert!(v.centroid.distance(Vec3::new(3., 6., 0.125)) < 1e-10);
}

#[test]
fn capsule_step_roundtrips_independent_raw_and_native() {
    for b in [
        read_step(RAW214).unwrap(),
        read_step(RAW242).unwrap(),
        native_capsule(3., 4.),
    ] {
        assert!(certify(&b).is_some());
        oracle(&b);
        for opt in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, opt).unwrap();
            assert_eq!(s.matches("SURFACE_OF_LINEAR_EXTRUSION(").count(), 2);
            assert_eq!(s.matches("PCURVE(").count(), 12);
            assert_eq!(s.matches("SURFACE_CURVE(").count(), 8);
            assert!(!s.contains("TESSELLATED"));
            let rt = read_step(&s).unwrap();
            assert_eq!(rt, b);
            oracle(&rt);
            assert_eq!(write_step(&rt, opt).unwrap(), s);
        }
    }
}

#[test]
fn capsule_step_refuses_a_valid_non_tangent_or_almost_shifted_wall() {
    let base = native_capsule(3., 4.);
    let mut drift = base.clone();
    let mut edits = 0;
    for f in &mut drift.faces {
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, angles, .. },
            ..
        } = &mut f.surface
        {
            if angles.min == 0. {
                frame.origin.x = frame.origin.x.next_up();
                edits += 1;
            }
        }
    }
    assert_eq!(edits, 1);
    assert!(certify(&base).is_some());
    assert_eq!(base.edges, drift.edges);
    assert_eq!(base.coedges, drift.coedges);
    for b in [drift, native_capsule(3.125, 4.)] {
        crate::brep::v2::validate::validate(&b, TOL).unwrap();
        assert!(certify(&b).is_none());
        for opt in [StepSchema::Ap214, StepSchema::Ap242] {
            assert!(
                matches!(write_step(&b,opt),Err(BrepV2Error::UnsupportedInterchange(msg)) if msg.contains("certified capsule profile"))
            );
        }
    }
}

#[test]
fn capsule_step_preserves_an_exact_semicircle_line_join_at_zero_datum() {
    let b = native_capsule(3., 0.);
    assert!(certify(&b).is_some());
    for edge in &b.edges {
        if let Curve3D::Line { start, end } = edge.curve {
            assert_eq!(
                b.vertices
                    .iter()
                    .find(|v| v.id == edge.start)
                    .unwrap()
                    .position,
                start
            );
            assert_eq!(
                b.vertices
                    .iter()
                    .find(|v| v.id == edge.end)
                    .unwrap()
                    .position,
                end
            );
        }
    }
    let m = measure(&b).unwrap();
    assert!((m.volume - (4. + PI / 4.)).abs() < 1e-10);
    assert!(m.centroid.distance(Vec3::new(3., 4., 0.125)) < 1e-10);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert_eq!(read_step(&write_step(&b, schema).unwrap()).unwrap(), b);
    }
}

#[test]
fn capsule_step_rejects_raw_phase_owner_complement_and_rail_basis() {
    for src in [RAW214, RAW242] {
        assert!(read_step(src).is_ok());
        let fixed = |text: &str, a: &str, z: &str| {
            assert_eq!(text.matches(a).count(), 1);
            text.replacen(a, z, 1)
        };
        let phase = fixed(
            src,
            "#63=CARTESIAN_POINT('',(6.283185307179586,0.));",
            "#63=CARTESIAN_POINT('',(0.,0.));",
        );
        let phase = fixed(
            &phase,
            "#64=CARTESIAN_POINT('',(6.283185307179586,1.));",
            "#64=CARTESIAN_POINT('',(0.,1.));",
        );
        let owner = fixed(
            src,
            "#134=PCURVE('',#46,#133);",
            "#134=PCURVE('',#62,#133);",
        );
        let owner = fixed(
            &owner,
            "#156=PCURVE('',#62,#155);",
            "#156=PCURVE('',#46,#155);",
        );
        let complement=fixed(src,
            "#99=TRIMMED_CURVE('',#44,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(3.141592653589793)),.T.,.PARAMETER.);",
            "#99=TRIMMED_CURVE('',#44,(PARAMETER_VALUE(6.283185307179586)),(PARAMETER_VALUE(3.141592653589793)),.F.,.PARAMETER.);");
        let tall = src.replace("250.", "4096000.");
        assert_ne!(tall, src);
        assert!(read_step(&tall).is_ok());
        let rail = fixed(
            &tall,
            "#71=DIRECTION('',(0.,0.,1.));",
            "#71=DIRECTION('',(5.E-13,0.,1.));",
        );
        for (mutant, reason) in [
            (phase, "closed parameter rectangle"),
            (owner, "explicit surface association"),
            (complement, "reversed planar arc"),
            (rail, "exact authored +Z LINE direction"),
        ] {
            assert!(parse(&mutant).is_ok(), "corrupted fixture grammar");
            assert!(
                matches!(read_step(&mutant),Err(BrepV2Error::UnsupportedInterchange(msg)) if msg.contains(reason)),
                "{reason}: {:?}",
                read_step(&mutant).err()
            );
        }
    }
}

#[test]
fn capsule_step_rejects_sub_ulp_tangent_gap_hidden_by_rounding() {
    let mut b = native_capsule(3., 4.);
    let shorter = 1.0_f64.next_down();
    assert_eq!(3.0 - shorter, 2.);
    assert_eq!(3.0 + shorter, 4.);
    for e in &mut b.edges {
        if let Curve3D::Arc { radius, .. } = &mut e.curve {
            *radius = shorter;
        }
    }
    for c in &mut b.coedges {
        if let PCurve2D::Arc { radius, .. } = &mut c.pcurve {
            *radius = shorter;
        }
    }
    for f in &mut b.faces {
        if let Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { radius, .. },
            ..
        } = &mut f.surface
        {
            *radius = shorter;
        }
    }
    crate::brep::v2::validate::validate(&b, TOL).unwrap();
    assert!(certify(&b).is_none());
    assert!(
        matches!(write_step(&b,StepSchema::Ap242),Err(BrepV2Error::UnsupportedInterchange(msg)) if msg.contains("certified capsule profile"))
    );
}
