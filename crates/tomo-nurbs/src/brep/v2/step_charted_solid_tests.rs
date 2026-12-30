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

fn annular_models(witness: &str) -> [BrepBodyV2; 2] {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    let row: serde_json::Value = serde_json::from_str(witness).unwrap();
    let commands: Vec<KernelCommandV2> = serde_json::from_value(row["commands"].clone()).unwrap();
    let (edit, setup) = commands.split_last().unwrap();
    let mut session = KernelSessionV2::new("annular-step").unwrap();
    let id = EntityIdV2("stock".into());
    for command in setup {
        session.execute(command.clone()).unwrap();
    }
    let source = session.body(&id).unwrap().clone();
    session.execute(edit.clone()).unwrap();
    [source, session.body(&id).unwrap().clone()]
}

const AUTHORED_ANNULUS: &str =
    include_str!("../../../../../corpus/failures/kernel/shell-annular-single-aperture.json");
const BOOLEAN_ANNULUS: &str =
    include_str!("../../../../../corpus/failures/kernel/shell-annular-aperture-after-boolean.json");

#[test]
fn cardinal_planar_step_keeps_authored_annular_uv_and_legacy_byte_path() {
    let authored = annular_models(AUTHORED_ANNULUS);
    let legacy = annular_models(BOOLEAN_ANNULUS);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        for model in &authored {
            let implicit = super::super::writer::encode_step(model, schema).unwrap();
            assert_ne!(read_step(&implicit).unwrap(), *model);
            let exact = write_step(model, schema).unwrap();
            assert!(exact.contains(annular_planar::AXIS_NAME));
            assert_eq!(exact.matches("PCURVE(").count(), model.coedges.len());
            assert!(!exact.contains("FACETED_BREP"));
            assert_eq!(read_step(&exact).unwrap(), *model);
        }
        for model in &legacy {
            let implicit = super::super::writer::encode_step(model, schema).unwrap();
            assert_eq!(write_step(model, schema).unwrap(), implicit);
            assert!(!implicit.contains(annular_planar::AXIS_NAME));
            assert_eq!(read_step(&implicit).unwrap(), *model);
        }
    }
}

#[test]
fn cardinal_planar_step_does_not_trust_a_named_axis_or_its_uv_payload() {
    let [_, model] = annular_models(AUTHORED_ANNULUS);
    let text = write_step(&model, StepSchema::Ap242).unwrap();
    let data = parse(&text).unwrap();
    let replace = |id, body: &str| {
        let prefix = format!("#{id}=");
        let old = text.lines().find(|l| l.starts_with(&prefix)).unwrap();
        text.replacen(old, &format!("{prefix}{body};"), 1)
    };
    let axis = data
        .0
        .values()
        .filter_map(|v| v.args("AXIS2_PLACEMENT_3D", 4).ok())
        .find(|a| a[0].string().ok() == Some(annular_planar::AXIS_NAME))
        .unwrap();
    let x = axis[3].id().unwrap();
    let raw = data.triple(x, "DIRECTION").unwrap() * 2.;
    let forged = replace(
        x,
        &format!("DIRECTION('',({},{},{}))", real(raw.x), real(raw.y), real(raw.z)),
    );
    assert_ne!(forged, text);
    assert!(read_step(&forged).is_err(), "do not normalize an invalid raw basis");

    let pc = data
        .0
        .values()
        .find_map(|v| v.args("PCURVE", 3).ok())
        .unwrap();
    let item = parametric_item(&data, pc[2].id().unwrap()).unwrap();
    let control = data
        .args(item, "B_SPLINE_CURVE_WITH_KNOTS", 9)
        .unwrap()[2]
        .refs()
        .unwrap()[0];
    let forged = replace(control, "CARTESIAN_POINT('',(1000.,1000.))");
    assert_ne!(forged, text);
    assert!(read_step(&forged).is_err(), "face ownership must prove the actual model-edge lift");
}

#[test]
fn cardinal_planar_step_preserves_authored_void_charts_and_signed_shell_order() {
    let [_, model] = annular_models(include_str!(
        "../../../../../corpus/failures/kernel/shell-perforated-sealed.json"
    ));
    let mut cavity_first = model.clone();
    cavity_first.shells.swap(0, 1);
    for body in [model, cavity_first] {
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(&body, schema).unwrap();
            assert!(text.contains(annular_planar::AXIS_NAME));
            assert!(text.contains("BREP_WITH_VOIDS("));
            assert_eq!(text.matches("PCURVE(").count(), body.coedges.len());
            assert_eq!(
                serde_json::to_vec(&read_step(&text).unwrap()).unwrap(),
                serde_json::to_vec(&body).unwrap()
            );
            let old = text
                .lines()
                .find(|line| line.contains("=ORIENTED_CLOSED_SHELL("))
                .unwrap();
            let forged = text.replacen(old, &old.replace(",.F.);", ",.T.);"), 1);
            assert_ne!(forged, text);
            assert!(read_step(&forged).is_err(), "the cavity role comes from its actual reverse wrapper");
        }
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
#[test]
fn charted_height_partition_strict_exchange_of_actual_crossing_results() {
    use crate::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        measure::volume_centroid,
        primitives::create_box,
        sweep_extrude::create_heightfield_solid,
    };
    let k = vec![0., 0., 0., 1., 1., 1.];
    let points = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                crate::ControlPoint::new(
                    Vec3::new(
                        4. * f64::from(i),
                        4. * f64::from(j),
                        if i == 1 && j == 1 { 8. } else { 4. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let roof = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, points).unwrap();
    let stock =
        create_heightfield_solid(BodyId("f2-stock".into()), Plane::xy(), 8., 8., &roof, 1e-9)
            .unwrap();
    let tool = create_box(
        BodyId("f2-prism".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(2., 2., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        4.,
        4.,
        9.,
    )
    .unwrap();
    let old = (stock.clone(), tool.clone());
    for (name, op, expected) in [
        ("intersection", BooleanOpV2::Intersection, 697. / 9.),
        ("difference", BooleanOpV2::Difference, 207.),
        ("union", BooleanOpV2::Union, 351.),
    ] {
        let result = boolean_op(&stock, &tool, op, 1e-9).unwrap();
        assert_eq!(result.bodies.len(), 1);
        let body = &result.bodies[0];
        validate::validate(body, 1e-9).unwrap();
        assert!((volume_centroid(body, 1e-9).unwrap().volume - expected).abs() < 1e-9);
        let patches = body.faces.iter().filter(|f| matches!(&f.surface, Surface3D::NurbsSurface { surface } if roof_support(surface))).count();
        assert!(patches > 0);
        assert!(body.coedges.iter().all(|c| c.twin.is_some()));
        for (schema, suffix) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
            let output = write_step(body, schema).unwrap();
            assert_eq!(read_step(&output).unwrap(), *body);
            assert_eq!(
                output.matches("B_SPLINE_SURFACE_WITH_KNOTS(").count(),
                patches
            );
            assert_eq!(output.matches("SURFACE_CURVE(").count(), body.edges.len());
            assert_eq!(output.matches("PCURVE(").count(), body.coedges.len());
            assert!(!output.contains("FACETED_BREP") && !output.contains("TRIANGULATED_"));
            if let Some(dir) = std::env::var_os("TOMO_F2_ROOF_STEP_WITNESSES") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("roof-{name}-{suffix}.step")),
                    output.as_bytes(),
                )
                .unwrap();
            }
            // Swap a real pair of chart owners and retain the graph IDs;
            // this must never be mistaken for a valid same-geometry edge.
            let data = parse(&output).unwrap();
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
            let bad = output
                .replace(&row(a, m, &[p, q]), &row(a, m, &[p, t]))
                .replace(&row(b, n, &[r, t]), &row(b, n, &[r, q]));
            assert_ne!(bad, output);
            assert!(read_step(&bad).is_err(), "foreign curved/planar trim owner");
            // Mutate a middle planar quadratic UV pole only; the master,
            // vertices, support and all entity relationships remain intact.
            let mut changed = false;
            for pc in data.0.values().filter(|v| v.is("PCURVE")) {
                let a = pc.args("PCURVE", 3).unwrap();
                if !data.get(a[1].id().unwrap()).unwrap().is("PLANE") {
                    continue;
                }
                let item = parametric_item(&data, a[2].id().unwrap()).unwrap();
                let trim = data
                    .get(item)
                    .unwrap()
                    .args("B_SPLINE_CURVE_WITH_KNOTS", 9)
                    .unwrap();
                if trim[1].atom().unwrap() != "2" {
                    continue;
                }
                let pole = trim[2].refs().unwrap()[1];
                let original = output
                    .lines()
                    .find(|row| row.starts_with(&format!("#{pole}=")))
                    .unwrap();
                let [u, v] = pair(&data, pole, "CARTESIAN_POINT").unwrap();
                let changed_row = format!(
                    "#{pole}=CARTESIAN_POINT('',({},{}));",
                    real(u),
                    real(v + 0.125)
                );
                let altered = output.replace(original, &changed_row);
                assert_ne!(altered, output);
                assert!(
                    read_step(&altered).is_err(),
                    "quadratic planar chart no longer lifted from its master"
                );
                changed = true;
                break;
            }
            assert!(
                changed,
                "fixture crossing must have an actual curved wall chart"
            );
        }
    }
    assert_eq!((stock, tool), old, "Boolean must not mutate source masters");
}
#[test]
fn charted_height_partition_exchange_when_prism_extends_outside_roof_footprint() {
    use crate::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        measure::volume_centroid,
        primitives::create_box,
        sweep_extrude::create_heightfield_solid,
    };
    let k = vec![0., 0., 0., 1., 1., 1.];
    let poles = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                crate::ControlPoint::new(
                    Vec3::new(
                        4. * f64::from(i),
                        4. * f64::from(j),
                        if i == 1 && j == 1 { 8. } else { 4. },
                    ),
                    1.,
                )
            })
        })
        .collect();
    let roof = crate::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, poles).unwrap();
    let stock = create_heightfield_solid(
        BodyId("f2-partial-stock".into()),
        Plane::xy(),
        8.,
        8.,
        &roof,
        1e-9,
    )
    .unwrap();
    let tool = create_box(
        BodyId("f2-partial-prism".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(4., 2., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        8.,
        4.,
        9.,
    )
    .unwrap();
    for (name, op, vol) in [
        ("intersection", BooleanOpV2::Intersection, 664. / 9.),
        ("difference", BooleanOpV2::Difference, 632. / 3.),
        ("union", BooleanOpV2::Union, 1496. / 3.),
    ] {
        let result = boolean_op(&stock, &tool, op, 1e-9).unwrap();
        assert_eq!(result.bodies.len(), 1);
        let body = &result.bodies[0];
        assert!((volume_centroid(body, 1e-9).unwrap().volume - vol).abs() < 1e-9);
        for (schema, suffix) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
            let output = write_step(body, schema).unwrap();
            assert_eq!(read_step(&output).unwrap(), *body);
            if let Some(dir) = std::env::var_os("TOMO_F2_ROOF_STEP_WITNESSES") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("roof-partial-{name}-{suffix}.step")),
                    output.as_bytes(),
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn charted_level_circle_cylinder_native_crossing_exchange() {
    use crate::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        measure::volume_centroid,
        primitives::create_cylinder,
        sweep_extrude::create_heightfield_solid,
    };
    // Exact degree-elevated controls for nonradial positive roof:
    // f=4+9*u(1-u)*v(1-v)*(7/16-u(1-u)-v(1-v)).
    let a = [0, 3, 4, 3, 0];
    let z = [0, 0, 2, 0, 0];
    let cp = (0..5)
        .flat_map(|i| {
            (0..5).map(move |j| {
                let n = 7 * a[i] * a[j] - 16 * (z[i] * a[j] + a[i] * z[j]);
                crate::ControlPoint::new(
                    Vec3::new(2. * i as f64, 2. * j as f64, 4. + f64::from(n) / 256.),
                    1.,
                )
            })
        })
        .collect();
    let k = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
    let surface = crate::NurbsSurface::new(4, 4, k.clone(), k, 5, 5, cp).unwrap();
    let stock = create_heightfield_solid(
        BodyId("g1-level-stock".into()),
        Plane::xy(),
        8.,
        8.,
        &surface,
        1e-9,
    )
    .unwrap();
    let tool = create_cylinder(
        BodyId("g1-level-cutter".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(4., 4., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        2.,
        6.,
    )
    .unwrap();
    let vi = 522173. * std::f64::consts::PI / 32768.;
    let vs = 1283. / 5.;
    for (name, op, expected) in [
        ("intersection", BooleanOpV2::Intersection, vi),
        ("difference", BooleanOpV2::Difference, vs - vi),
        (
            "union",
            BooleanOpV2::Union,
            vs - vi + 24. * std::f64::consts::PI,
        ),
    ] {
        let result = boolean_op(&stock, &tool, op, 1e-9).unwrap();
        assert_eq!(result.bodies.len(), 1);
        let body = &result.bodies[0];
        assert!(level_graph_hint(body));
        assert!((volume_centroid(body, 1e-9).unwrap().volume - expected).abs() < 1e-9);
        for (schema, suffix) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
            let output = write_step(body, schema).unwrap();
            assert_eq!(read_step(&output).unwrap(), *body);
            assert_eq!(output.matches("CYLINDRICAL_SURFACE(").count(), 1);
            assert_eq!(output.matches("B_SPLINE_SURFACE_WITH_KNOTS(").count(), 1);
            assert_eq!(output.matches("PCURVE(").count(), body.coedges.len());
            assert_eq!(output.matches("SEAM_CURVE(").count(), 1);
            assert!(!output.contains("FACETED_BREP") && !output.contains("TRIANGULATED_"));
            if let Some(dir) = std::env::var_os("TOMO_G1_LEVEL_CYLINDER_STEP_WITNESSES") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("level-cylinder-{name}-{suffix}.step")),
                    output.as_bytes(),
                )
                .unwrap();
            }
            let data = parse(&output).unwrap();
            // Move only the actual dimensionless roof circle radius:
            // support, spatial master, labels, graph remain unchanged.
            let graph_pc = data
                .0
                .values()
                .find(|r| {
                    r.is("PCURVE")
                        && data
                            .get(r.args("PCURVE", 3).unwrap()[1].id().unwrap())
                            .is_ok_and(|t| spline_item(t, "B_SPLINE_SURFACE_WITH_KNOTS"))
                        && data
                            .get(
                                parametric_item(
                                    &data,
                                    r.args("PCURVE", 3).unwrap()[2].id().unwrap(),
                                )
                                .unwrap(),
                            )
                            .is_ok_and(|t| t.is("CIRCLE"))
                })
                .unwrap();
            let ci = parametric_item(&data, graph_pc.args("PCURVE", 3).unwrap()[2].id().unwrap())
                .unwrap();
            let actual = data.args(ci, "CIRCLE", 3).unwrap();
            let row = format!(
                "#{ci}=CIRCLE('',#{},{});",
                actual[1].id().unwrap(),
                real(actual[2].real().unwrap())
            );
            let changed = format!(
                "#{ci}=CIRCLE('',#{},{});",
                actual[1].id().unwrap(),
                real(actual[2].real().unwrap() + 0.125)
            );
            let corrupted = output.replace(&row, &changed);
            assert_ne!(corrupted, output);
            assert!(
                read_step(&corrupted).is_err(),
                "wrong actual graph chart radius"
            );
        }
    }
}

#[test]
fn charted_level_circle_cone_native_crossing_exchange() {
    use crate::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        measure::volume_centroid,
        primitives::create_cone,
        sweep_extrude::create_heightfield_solid,
    };
    let zs = [
        [8., 8., 8., 8., 8.],
        [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
        [8., 2045. / 256., 479. / 64., 2045. / 256., 8.],
        [8., 8471. / 1024., 2045. / 256., 8471. / 1024., 8.],
        [8., 8., 8., 8., 8.],
    ];
    let cp = (0..5)
        .flat_map(|i| {
            (0..5).map(move |j| {
                crate::ControlPoint::new(Vec3::new(2. * i as f64, 2. * j as f64, zs[i][j]), 1.)
            })
        })
        .collect();
    let k = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
    let surface = crate::NurbsSurface::new(4, 4, k.clone(), k, 5, 5, cp).unwrap();
    let stock = create_heightfield_solid(
        BodyId("g1-cone-stock".into()),
        Plane::xy(),
        8.,
        8.,
        &surface,
        1e-9,
    )
    .unwrap();
    let tool = create_cone(
        BodyId("g1-cone-tool".into()),
        RigidPlacement::try_from(Plane {
            origin: Vec3::new(4., 4., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        3.,
        12.,
    )
    .unwrap();
    let pi = std::f64::consts::PI;
    let vi = 872306935. / 25165824. * pi;
    let vs = 10267. / 20.;
    for (name, op, expected, nfaces, ncircles) in [
        ("intersection", BooleanOpV2::Intersection, vi, 3, 2),
        ("difference", BooleanOpV2::Difference, vs - vi, 7, 2),
        ("union", BooleanOpV2::Union, vs - vi + 36. * pi, 7, 1),
    ] {
        let result = boolean_op(&stock, &tool, op, 1e-9).unwrap();
        assert_eq!(result.bodies.len(), 1);
        let body = &result.bodies[0];
        assert!(level_graph_hint(body));
        assert_eq!(body.faces.len(), nfaces);
        assert_eq!(
            body.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Circle { .. }))
                .count(),
            ncircles
        );
        assert!((volume_centroid(body, 1e-9).unwrap().volume - expected).abs() < 1e-9);
        for (schema, suffix) in [(StepSchema::Ap214, "214"), (StepSchema::Ap242, "242")] {
            let output = write_step(body, schema).unwrap();
            let reopened = read_step(&output).unwrap();
            assert_eq!(reopened, *body);
            assert_eq!(write_step(&reopened, schema).unwrap(), output);
            assert_eq!(output.matches("CONICAL_SURFACE(").count(), 1);
            assert_eq!(output.matches("B_SPLINE_SURFACE_WITH_KNOTS(").count(), 1);
            assert_eq!(output.matches("PCURVE(").count(), body.coedges.len());
            assert_eq!(output.matches("SEAM_CURVE(").count(), 1);
            assert!(!output.contains("FACETED_BREP") && !output.contains("TRIANGULATED_"));
            let data = parse(&output).unwrap();
            let (&cid, cone) = data
                .0
                .iter()
                .find(|(_, v)| v.is("CONICAL_SURFACE"))
                .unwrap();
            let a = cone.args("CONICAL_SURFACE", 4).unwrap();
            let angle = a[3].real().unwrap();
            let actual = format!(
                "#{cid}=CONICAL_SURFACE('',#{},{},{});",
                a[1].id().unwrap(),
                real(a[2].real().unwrap()),
                real(angle)
            );
            let changed = format!(
                "#{cid}=CONICAL_SURFACE('',#{},{},{});",
                a[1].id().unwrap(),
                real(a[2].real().unwrap()),
                real(angle.next_up())
            );
            let corrupted = output.replace(&actual, &changed);
            assert_ne!(corrupted, output);
            assert!(read_step(&corrupted).is_err(), "drifted cone angle");
            let roof = data
                .0
                .iter()
                .find(|(_, v)| spline_item(v, "B_SPLINE_SURFACE_WITH_KNOTS"))
                .unwrap()
                .0;
            let graph_pc = data
                .0
                .values()
                .find(|v| {
                    v.is("PCURVE")
                        && v.args("PCURVE", 3).unwrap()[1].id().unwrap() == *roof
                        && data
                            .get(
                                parametric_item(
                                    &data,
                                    v.args("PCURVE", 3).unwrap()[2].id().unwrap(),
                                )
                                .unwrap(),
                            )
                            .unwrap()
                            .is("CIRCLE")
                })
                .unwrap();
            let chart_id =
                parametric_item(&data, graph_pc.args("PCURVE", 3).unwrap()[2].id().unwrap())
                    .unwrap();
            let c = data.args(chart_id, "CIRCLE", 3).unwrap();
            let rad = c[2].real().unwrap();
            let row = format!(
                "#{chart_id}=CIRCLE('',#{},{});",
                c[1].id().unwrap(),
                real(rad)
            );
            let bad = format!(
                "#{chart_id}=CIRCLE('',#{},{});",
                c[1].id().unwrap(),
                real(rad.next_up())
            );
            let corrupted = output.replace(&row, &bad);
            assert_ne!(output, corrupted);
            assert!(
                read_step(&corrupted).is_err(),
                "drifted dimensionless circle chart"
            );

            if let Some(dir) = std::env::var_os("TOMO_G1_LEVEL_CONE_STEP_WITNESSES") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("level-cone-{name}-{suffix}.step")),
                    output.as_bytes(),
                )
                .unwrap();
            }
        }
    }
}

fn line_prism_xy(id: &str, outline: &[[f64; 2]]) -> BrepBodyV2 {
    let outer = outline
        .iter()
        .zip(outline.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    create_extrude_profile(
        BodyId(id.into()),
        &PlanarProfile { frame: Plane::xy(), outer, holes: vec![] },
        Vec3::new(0., 0., 3.),
        1e-9,
    )
    .unwrap()
}

#[test]
fn charted_line_prisms_export_oblique_convex_and_concave_footprints() {
    // Both rings use exact dyadic coordinates and generic oblique sides.
    // The second contains a strict inward notch.
    let convex = [[0., 0.], [7., 1.], [8., 6.], [2., 9.], [-1., 4.]];
    let concave = [[0., 0.], [7., 1.], [8., 6.], [4., 3.], [2., 9.], [-1., 4.]];
    for (id, polygon, volume) in [
        ("convex-line-prism", convex.as_slice(), 166.5),
        ("concave-line-prism", concave.as_slice(), 121.5),
    ] {
        let body = line_prism_xy(id, polygon);
        let actual = crate::brep::v2::measure::volume_centroid(&body, 1e-9).unwrap().volume;
        assert!((actual - volume).abs() < 1e-9, "{id}: {actual}");
        assert_eq!(body.faces.len(), polygon.len() + 2);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            // Force the strict explicit-chart path as well as the public route.
            let charted = super::write(&body, schema).unwrap();
            assert_eq!(read_step(&charted).unwrap(), body);
            let step = write_step(&body, schema).unwrap();
            assert_eq!(step.matches("ADVANCED_FACE(").count(), polygon.len() + 2);
            assert!(!step.contains("FACETED_BREP"));
            assert_eq!(read_step(&step).unwrap(), body);
        }
    }
}

#[test]
fn charted_line_prism_rejects_nearby_but_off_carrier_chart() {
    let mut body = line_prism_xy("shifted-chart", &[[0., 0.], [7., 1.], [8., 6.], [2., 9.], [-1., 4.]]);
    // Genuinely off-carrier, despite lying inside the native chart-lift tolerance.
    let Surface3D::Plane { frame } = &mut body
        .faces
        .iter_mut()
        .find(|f| f.id.0 == "side:0:0")
        .unwrap()
        .surface
    else { panic!("expected plane") };
    frame.origin.x += 2f64.powi(-44);
    validate::validate(&body, 1e-9).unwrap();
    let err = super::write(&body, StepSchema::Ap242).unwrap_err();
    assert!(err.to_string().contains("chart origin is off the exact carrier"), "{err}");
}

#[test]
fn charted_nonconvex_line_shell_needs_exact_correspondence_of_rails() {
    let mut body = line_prism_xy(
        "slightly-tapered-notch",
        &[[0., 0.], [7., 1.], [8., 6.], [4., 3.], [2., 9.], [-1., 4.]],
    );
    let v = body.vertices.iter_mut().find(|v| v.position == Vec3::new(4., 3., 3.)).unwrap();
    v.position.x += 2f64.powi(-44);
    for edge in &mut body.edges {
        let Curve3D::Line { start, end } = &mut edge.curve else { unreachable!() };
        if edge.start == v.id {
            *start = v.position;
        }
        if edge.end == v.id {
            *end = v.position;
        }
    }
    validate::validate(&body, 1e-9).unwrap();
    assert!(super::write(&body, StepSchema::Ap242).is_err());
}

#[test]
fn charted_concave_prism_accepts_one_exact_noncardinal_translation() {
    let footprint = [[0., 0.], [7., 1.], [8., 6.], [4., 3.], [2., 9.], [-1., 4.]];
    let outer = footprint
        .iter()
        .zip(footprint.iter().cycle().skip(1))
        .map(|(&start, &end)| ProfileSegment::Line { start, end })
        .collect();
    let body = create_extrude_profile(
        BodyId("slanted-concave-prism".into()),
        &PlanarProfile { frame: Plane::xy(), outer, holes: vec![] },
        Vec3::new(1., -2., 3.),
        1e-9,
    )
    .unwrap();
    let step = write_step(&body, StepSchema::Ap242).unwrap();
    assert_eq!(read_step(&step).unwrap(), body);
}
