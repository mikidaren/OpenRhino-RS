use super::*;
use crate::brep::v2::boolean::curved_opening::cut_radial_opening;
use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
use std::f64::consts::FRAC_PI_2;
fn wall() -> BrepBodyV2 {
    let seg = |r: f64, a: f64, s: f64| ProfileSegment::Arc {
        center: [0., 0.],
        radius: r,
        start_angle: a,
        sweep_angle: s,
    };
    let l = |start, end| ProfileSegment::Line { start, end };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        holes: vec![],
        outer: vec![
            seg(5., 0., FRAC_PI_2),
            l([0., 5.], [0., 4.]),
            seg(4., FRAC_PI_2, -FRAC_PI_2),
            l([4., 0.], [5., 0.]),
        ],
    };
    create_extrude_profile(BodyId("wall".into()), &profile, Vec3::new(0., 0., 8.), 1e-9).unwrap()
}

fn aperture() -> BrepBodyV2 {
    cut_radial_opening(
        &wall(),
        &FaceId("side:0:0".into()),
        &FaceId("side:0:2".into()),
        ParameterRange { min: 0.3, max: 0.8 },
        ParameterRange {
            min: 0.25,
            max: 0.75,
        },
        1e-9,
    )
    .unwrap()
    .bodies
    .remove(0)
}
#[test]
fn charted_solid_strict_exchange_of_directed_trim_loops() {
    let b = aperture();
    let schemas = [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")];
    let files = schemas.map(|(schema, name)| (schema, name, super::write(&b, schema).unwrap()));
    if let Some(dir) = std::env::var_os("TOMO_TEST_STEP_ARTIFACTS") {
        for (_, name, s) in &files {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("tomo-p2b-charted-{name}.step")),
                s.as_bytes(),
            )
            .unwrap();
        }
    }
    for (schema, _, s) in files {
        assert_eq!(s.matches("ADVANCED_FACE(").count(), 10);
        assert_eq!(s.matches("SURFACE_CURVE(").count(), 24);
        assert_eq!(s.matches("PCURVE(").count(), 48);
        assert!(!s.contains("FACETED_BREP"));
        let rebuilt = read_step(&s).unwrap();
        assert_eq!(rebuilt, b);
        assert_eq!(write_step(&b, schema).unwrap(), s);
    }
}

#[test]
fn charted_solid_rejects_missing_second_chart_foreign_bounds_or_unproved_degree() {
    let s = super::write(&aperture(), StepSchema::Ap242).unwrap();
    for (old, new) in [
        (".CURVE_3D.", ".PCURVE_S1."),
        (
            "B_SPLINE_CURVE_WITH_KNOTS('',1,",
            "B_SPLINE_CURVE_WITH_KNOTS('',2,",
        ),
        (
            "ENDSEC;\nEND-ISO-10303-21;",
            "#99999=FACE_BOUND('',#1,.T.);\nENDSEC;\nEND-ISO-10303-21;",
        ),
    ] {
        let bad = s.replacen(old, new, 1);
        assert_ne!(bad, s);
        assert!(read_step(&bad).is_err(), "{new}");
    }
}

#[test]
fn charted_solid_owns_charts_by_edge_and_actual_incident_face() {
    let s = super::write(&aperture(), StepSchema::Ap214).unwrap();
    let data = parse(&s).unwrap();
    let mut wraps = data
        .0
        .iter()
        .filter(|(_, e)| e.is("SURFACE_CURVE"))
        .map(|(&id, e)| {
            let a = e.args("SURFACE_CURVE", 4).unwrap();
            let p = a[2].refs().unwrap();
            (id, a[1].id().unwrap(), p[0], p[1])
        });
    let (a, m, p, q) = wraps.next().unwrap();
    let (b, n, r, t) = wraps.next().unwrap();
    let row = |id: u64, m: u64, charts: &[u64]| {
        format!(
            "#{id}=SURFACE_CURVE('',#{m},({}),.CURVE_3D.);",
            refs(charts)
        )
    };
    let left = row(a, m, &[p, q]);
    let right = row(b, n, &[r, t]);
    // No dangling STEP references in any negative: only the incidence graph
    // distinguishes false cross-links and missing/duplicated charts.
    for bad in [
        s.replace(&left, &row(a, m, &[p])),
        s.replace(&left, &row(a, m, &[p, p])),
        s.replace(&left, &row(a, m, &[p, t]))
            .replace(&right, &row(b, n, &[r, q])),
    ] {
        assert_ne!(bad, s);
        assert!(read_step(&bad).is_err());
    }
}
#[test]
fn charted_solid_nondefault_extents_and_placed_unicode_occurrence() {
    let mut body = cut_radial_opening(
        &wall(),
        &FaceId("side:0:0".into()),
        &FaceId("side:0:2".into()),
        ParameterRange {
            min: 0.25,
            max: 1.1,
        },
        ParameterRange {
            min: 0.125,
            max: 0.5,
        },
        1e-9,
    )
    .unwrap()
    .bodies
    .remove(0);
    body.id = BodyId("Architect's 墙面 🏛".into());
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -1., 4.),
        ..Plane::xy()
    })
    .unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let s = write_step(&body, schema).unwrap();
        assert_eq!(read_step(&s).unwrap(), body);
    }
}

#[test]
fn charted_section_sweep_exchange_preserves_all_native_ids_and_charts() {
    use crate::brep::v2::section_sweep::create_section_sweep;
    let p = |x, y| Vec3::new(x, y, 0.);
    let rectangle = [p(-2., -1.), p(2., -1.), p(2., 1.), p(-2., 1.)];
    let triangle = [p(-2., -1.), p(3., -1.), p(0., 2.)];
    let benchmark = [p(-2., -2.), p(2., -2.), p(2., 2.), p(-2., 2.)];
    for (name, profile, a, height) in [
        ("rectangle", rectangle.as_slice(), 1., 8.),
        ("triangle", triangle.as_slice(), -1., 8.),
        ("benchmark", benchmark.as_slice(), 1., 16.),
    ] {
        let body = create_section_sweep(
            BodyId(name.into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            profile,
            height,
            a,
            1e-9,
        )
        .unwrap();
        for (schema, suffix) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
            let output = write_step(&body, schema).unwrap();
            assert_eq!(read_step(&output).unwrap(), body);
            assert_eq!(output.matches("ADVANCED_FACE(").count(), profile.len() + 2);
            assert_eq!(output.matches("SURFACE_CURVE(").count(), 3 * profile.len());
            assert_eq!(output.matches("PCURVE(").count(), 6 * profile.len());
            assert_eq!(
                output.matches("RATIONAL_B_SPLINE_SURFACE(").count(),
                profile.len()
            );
            assert!(!output.contains("FACETED_BREP"));
            if let Some(dir) = std::env::var_os("TOMO_F1_TWIST_STEP_WITNESSES") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("section-{name}-{suffix}.step")),
                    output.as_bytes(),
                )
                .unwrap();
            }

            // Corruption targets explicit curve ownership and support degree,
            // not a label or an unrelated syntax failure.
            let data = parse(&output).unwrap();
            let (i, sc) = data.0.iter().find(|(_, v)| v.is("SURFACE_CURVE")).unwrap();
            let a = sc.args("SURFACE_CURVE", 4).unwrap();
            let pcs = a[2].refs().unwrap();
            let row = format!(
                "#{i}=SURFACE_CURVE('',#{},({}),.CURVE_3D.);",
                a[1].id().unwrap(),
                refs(&pcs)
            );
            let bad_row = format!(
                "#{i}=SURFACE_CURVE('',#{},(#{},#{}),.CURVE_3D.);",
                a[1].id().unwrap(),
                pcs[0],
                pcs[0]
            );
            let bad = output.replace(&row, &bad_row);
            assert_ne!(bad, output);
            assert!(read_step(&bad).is_err(), "reused chart");
            let rational_support = output
                .lines()
                .find(|l| l.contains("RATIONAL_B_SPLINE_SURFACE("))
                .unwrap();
            let (before_weight, weight_tail) = rational_support
                .split_once("RATIONAL_B_SPLINE_SURFACE(")
                .unwrap();
            // The references remain intact, but changing the first surface
            // weight breaks the analytic section invariant.
            let altered_weights = weight_tail.replacen("1.", "1.125", 1);
            assert_ne!(altered_weights, weight_tail);
            let altered = format!("{before_weight}RATIONAL_B_SPLINE_SURFACE({altered_weights}");
            assert!(read_step(&output.replace(rational_support, &altered)).is_err());
            let orphan_graph = rational_support.split_once('=').unwrap().1;
            let orphan = output.replace(
                "ENDSEC;\nEND-ISO-10303-21;",
                &format!("#999999={orphan_graph}\nENDSEC;\nEND-ISO-10303-21;"),
            );
            assert!(read_step(&orphan).is_err(), "orphan support declaration");
        }
    }
}
