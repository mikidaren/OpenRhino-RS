use super::*;
use crate::brep::v2::measure::measure;
use std::f64::consts::PI;

const RAW: [(StepSchema, &str); 2] = [
    (
        StepSchema::Ap214,
        include_str!("fixtures/capsule-mixed-214.stp"),
    ),
    (
        StepSchema::Ap242,
        include_str!("fixtures/capsule-mixed-242.stp"),
    ),
];

fn replace_once(raw: &str, from: &str, to: &str) -> String {
    assert_eq!(raw.matches(from).count(), 1, "{from}");
    raw.replacen(from, to, 1)
}

#[test]
fn capsule_mixed_reader_preserves_independent_mm_sections_in_both_schemas() {
    let mut first = None;
    for (schema, raw) in RAW {
        let body = read_step(raw).unwrap();
        assert_eq!(
            (
                body.shells.len(),
                body.faces.len(),
                body.loops.len(),
                body.coedges.len(),
                body.edges.len(),
                body.vertices.len(),
            ),
            (1, 12, 16, 60, 30, 20),
            "{schema:?}"
        );
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert_eq!(
            body.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
                .count(),
            4
        );
        for label in ["bottom", "top"] {
            let face = body.faces.iter().find(|f| f.id.0 == label).unwrap();
            let mut sizes = face
                .inner_loops
                .iter()
                .map(|id| {
                    body.loops
                        .iter()
                        .find(|l| &l.id == id)
                        .unwrap()
                        .coedges
                        .len()
                })
                .collect::<Vec<_>>();
            sizes.sort_unstable();
            assert_eq!(sizes, [2, 4], "{schema:?} {label}");
        }
        assert_eq!(
            body.vertices.iter().filter(|v| v.position.z == 0.).count(),
            10
        );
        assert_eq!(
            body.vertices.iter().filter(|v| v.position.z == 0.5).count(),
            10
        );

        // Raw mm fixture: 4x10 m rectangular center with radius-2 m ends,
        // minus a radius-0.5 m bore and a 1x2 m slot, through 0.5 m.
        let section = 38. + 15. * PI / 4.;
        let m = measure(&body).unwrap();
        assert!((m.volume - section / 2.).abs() < 1e-9, "{schema:?}");
        assert!((m.area - (89. + 10. * PI)).abs() < 1e-9, "{schema:?}");
        let centroid = Vec3::new(
            (1. - PI / 8.) / section,
            (186. + 77. * PI / 4.) / section,
            0.25,
        );
        assert!(m.centroid.distance(centroid) < 1e-9, "{schema:?}");
        if let Some(reference) = &first {
            assert_eq!(&body, reference, "schema header changed model data");
        } else {
            first = Some(body);
        }
    }
}

#[test]
fn capsule_mixed_reader_rejects_identical_uv_traces_on_wrong_rail_owners() {
    for (schema, raw) in RAW {
        assert!(read_step(raw).is_ok(), "{schema:?} original fixture");
        // #92 is on outer rail #98's north capsule wall #46.
        // #278 is on bore rail #284's first half-wall #250.
        // Both are the literal U=0, V=0..1 trace. Swap only the owner
        // fields: every 3D edge, loop, pcurve and UV rectangle is intact.
        let wrong = replace_once(raw, "#92=PCURVE('',#46,#91);", "#92=PCURVE('',#250,#91);");
        let wrong = replace_once(
            &wrong,
            "#278=PCURVE('',#250,#277);",
            "#278=PCURVE('',#46,#277);",
        );
        assert!(parse(&wrong).is_ok(), "{schema:?} mutated fixture grammar");
        let result = read_step(&wrong);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason.contains("explicit surface association")
                    || reason.contains("explicit pcurve doesn't belong to this edge and face")),
            "{schema:?} wrong rail owners: {result:?}"
        );
    }
}

#[path = "step_capsule_mixed_complement_tests.rs"]
mod complement;

#[test]
fn capsule_mixed_writes_the_four_real_sweeps_and_reopens_independent_input() {
    for (schema, raw) in RAW {
        let body = read_step(raw).unwrap();
        let exact = write_step(&body, schema).unwrap();
        assert_eq!(exact.matches("=SURFACE_OF_LINEAR_EXTRUSION(").count(), 4);
        assert!(!exact.contains("TRIANGULATED") && !exact.contains("FACETED_BREP"));
        assert_eq!(read_step(&exact).unwrap(), body);
    }
}

// Append to step_capsule_mixed_reader_tests.rs; uses RAW, parse and replace_once.
#[test]
fn capsule_mixed_rejects_outer_south_rail_at_zero_instead_of_two_pi() {
    const RAIL: &str = "#76=EDGE_CURVE('capsule:vertical:0',#23,#27,#75,.T.);";
    const TRACE: &str = "#70=PCURVE('',#62,#69);";
    for (schema, raw) in RAW {
        read_step(raw).unwrap();
        // #63/#64 are private to the +X vertical rail's south-wall UV chart.
        // u=0 and u=2π lift to the same geometric rail but only 2π belongs
        // to the finite south chart u∈[π,2π]. Do not change rail/owner/sense.
        let changed = replace_once(
            raw,
            "#63=CARTESIAN_POINT('',(6.283185307179586,0.));",
            "#63=CARTESIAN_POINT('',(0.,0.));",
        );
        let changed = replace_once(
            &changed,
            "#64=CARTESIAN_POINT('',(6.283185307179586,1.));",
            "#64=CARTESIAN_POINT('',(0.,1.));",
        );
        parse(&changed).unwrap();
        assert_eq!(changed.matches(RAIL).count(), 1);
        assert_eq!(changed.matches(TRACE).count(), 1);
        let result = read_step(&changed);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason == "explicit swept chart is not a closed parameter rectangle"),
            "{schema:?} south rail used the wrong periodic representative: {result:?}",
        );
    }
}

#[test]
fn capsule_mixed_rejects_outer_north_same_endpoints_on_opposite_normal() {
    const TAIL: &str = "#517=SHAPE_DEFINITION_REPRESENTATION(#516,#509);";
    const ORIGINAL: &str =
        "#99=TRIMMED_CURVE('',#37,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(3.141592653589793)),.T.,.PARAMETER.);";
    for (schema, raw) in RAW {
        read_step(raw).unwrap();
        assert!(!raw.contains("#518=") && !raw.contains("#519=") && !raw.contains("#520="));
        // Retain center #35, +X #8, radius 2000 mm and the increasing trim.
        // The endpoints at 0 and π stay ±X; the midpoint moves from y=12 m
        // to y=8 m. #46 still has the real north basis #37 and the original UV.
        let changed = replace_once(raw, ORIGINAL, &ORIGINAL.replace("#37", "#520"));
        let changed = replace_once(
            &changed,
            TAIL,
            &format!(
                "{TAIL}
#518=DIRECTION('',(0.,0.,-1.));
#519=AXIS2_PLACEMENT_3D('',#35,#518,#8);
#520=CIRCLE('',#519,2000.);"
            ),
        );
        parse(&changed).unwrap();
        for row in [
            "#46=SURFACE_OF_LINEAR_EXTRUSION('',#37,#45);",
            "#111=SURFACE_CURVE('',#99,(#102,#110),.CURVE_3D.);",
            "#112=EDGE_CURVE('capsule:cap:0:1',#24,#25,#111,.T.);",
        ] {
            assert_eq!(changed.matches(row).count(), 1, "{schema:?} {row}");
        }
        let result = read_step(&changed);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
                if reason == "finite arc chart does not agree with the directed model edge"),
            "{schema:?} north arc has the same endpoints but the wrong physical half: {result:?}",
        );
    }
}

#[test]
fn capsule_mixed_preserves_native_reflected_and_raw_principal_bore_charts() {
    use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};

    let line = |start, end| ProfileSegment::Line { start, end };
    let half = |center, radius, start_angle| ProfileSegment::Arc {
        center,
        radius,
        start_angle,
        sweep_angle: PI,
    };
    let slot = [[-1., 6.], [0., 6.], [0., 8.], [-1., 8.]];
    let native = create_extrude_profile(
        BodyId("native reflected capsule bore and rectangular shaft".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: vec![
                line([2., 0.], [2., 10.]),
                half([0., 10.], 2., 0.),
                line([-2., 10.], [-2., 0.]),
                half([0., 0.], 2., PI),
            ],
            holes: vec![
                vec![half([0.5, 3.], 0.5, 0.), half([0.5, 3.], 0.5, PI)],
                (0..4).map(|i| line(slot[i], slot[(i + 1) % 4])).collect(),
            ],
        },
        Vec3::new(0., 0., 0.5),
        1e-9,
    )
    .unwrap();
    let check_sweeps = |body: &BrepBodyV2, reflected: bool| {
        let mut outer = [false; 2];
        let mut bore = [false; 2];
        for f in &body.faces {
            let Surface3D::ExtrudedSurface {
                profile:
                    Curve3D::Arc {
                        frame,
                        radius,
                        angles,
                    },
                displacement,
            } = f.surface
            else {
                assert!(matches!(f.surface, Surface3D::Plane { .. }));
                continue;
            };
            assert_eq!(displacement, Vec3::new(0., 0., 0.5));
            assert_eq!(f.domain.u, angles);
            if radius == 2. {
                assert_eq!(frame.normal, Vec3::unit_z());
                let j = [(0., PI), (PI, 2. * PI)]
                    .iter()
                    .position(|&a| a == (angles.min, angles.max))
                    .expect("outline retains a principal half-turn");
                assert!(!std::mem::replace(&mut outer[j], true));
            } else {
                assert_eq!(radius, 0.5);
                assert_eq!(frame.origin, Vec3::new(0.5, 3., 0.));
                let intervals = if reflected {
                    assert_eq!(frame.normal, Vec3::unit_z() * -1.);
                    [(-2. * PI, -PI), (-PI, 0.)]
                } else {
                    assert_eq!(frame.normal, Vec3::unit_z());
                    [(0., PI), (PI, 2. * PI)]
                };
                let j = intervals
                    .iter()
                    .position(|&a| a == (angles.min, angles.max))
                    .expect("bore retains its exact signed half-turn");
                assert!(!std::mem::replace(&mut bore[j], true));
            }
        }
        assert_eq!(outer, [true; 2]);
        assert_eq!(bore, [true; 2]);
    };
    let check_rail_counts = |step: &str| {
        let data = parse(step).unwrap();
        let mut count = [0; 3];
        for wrapper in data.0.values().filter(|row| row.is("SURFACE_CURVE")) {
            let sc = wrapper.args("SURFACE_CURVE", 4).unwrap();
            let master = data.get(sc[1].id().unwrap()).unwrap();
            let trim = master.args("TRIMMED_CURVE", 6).unwrap();
            if data.get(trim[1].id().unwrap()).unwrap().is("LINE") {
                count[sc[2].refs().unwrap().len()] += 1;
            }
        }
        assert_eq!(count, [0, 4, 2], "four outline rails and two bore rails");
    };

    let signed_raw = [
        include_str!("fixtures/capsule-mixed-signed-214.stp"),
        include_str!("fixtures/capsule-mixed-signed-242.stp"),
    ];
    for ((schema, step), signed) in RAW.into_iter().zip(signed_raw) {
        let canonical = read_step(step).unwrap();
        let from_reflected = read_step(signed).unwrap();
        for (body, reflected) in [
            (&native, true),
            (&canonical, false),
            (&from_reflected, true),
        ] {
            check_sweeps(body, reflected);
            let written = write_step(body, schema).unwrap();
            check_rail_counts(&written);
            let reopened = read_step(&written).unwrap();
            check_sweeps(&reopened, reflected);
            assert_eq!(&reopened, body, "{schema:?}, reflected={reflected}");
        }
    }
}

#[test]
fn capsule_mixed_rejects_duplicate_bore_chart_owner_even_when_signed_uv_and_rail_agree() {
    for raw in [
        include_str!("fixtures/capsule-mixed-signed-214.stp"),
        include_str!("fixtures/capsule-mixed-signed-242.stp"),
    ] {
        read_step(raw).unwrap();
        let bad = replace_once(
            raw,
            "#329=PCURVE('',#263,#328);",
            "#329=PCURVE('',#251,#328);",
        );
        parse(&bad).unwrap();
        let result = read_step(&bad);
        assert!(
            matches!(&result, Err(BrepV2Error::UnsupportedInterchange(reason))
            if reason == "invalid explicit swept curve associations"),
            "{result:?}"
        );
    }
}
