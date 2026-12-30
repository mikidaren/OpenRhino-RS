//! Zero-panic regression tests for `KernelSessionV2` driven by `corpus/failures/`.
use std::path::Path;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::session::{KernelSessionErrorV2, KernelSessionV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
    Curve3D,
};

#[path = "kernel_blind_fillet_shell/fillet_actual.rs"]
mod actual_geometry;

fn fixture_bytes(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/failures")
        .join(name);
    std::fs::read(&p).expect("failure corpus fixture exists")
}

#[test]
fn step_3dm_and_extreme_command_corpus_never_panics() {
    let mut session = KernelSessionV2::new("corpus-failure-test").unwrap();

    // Truncated 3DM must fail cleanly without panicking.
    let bad_3dm = fixture_bytes("truncated_3dm.3dm");
    let res_3dm = session.execute(KernelCommandV2::Import3dmDocument { bytes: bad_3dm });
    assert!(res_3dm.is_err(), "truncated 3DM must return Err");

    // Truncated STEP must fail cleanly without panicking.
    let bad_step = String::from_utf8_lossy(&fixture_bytes("empty_step.step")).into_owned();
    let res_step = session.execute(KernelCommandV2::ImportStep { text: bad_step });
    assert!(res_step.is_err(), "truncated STEP must return Err");

    // This malformed geometry is intentionally well-formed wire input.
    // Don't let a decoder failure skip the native branch under test.
    let extreme_bytes = fixture_bytes("extreme_box_command.json");
    let cmd: KernelCommandV2 = serde_json::from_slice(&extreme_bytes)
        .expect("extreme fixture must enter native geometry validation");
    let before = session.export_checkpoint_json().unwrap();
    assert!(matches!(session.execute(cmd), Err(KernelSessionErrorV2::Geometry(_))),
        "native validation must reject a negative width and zero depth");
    assert_eq!(session.export_checkpoint_json().unwrap(), before);

    // Same public Box command and ordinary non-dyadic dimensions far from
    // the origin: legitimate survey geometry must not be rejected.
    let mut legal: serde_json::Value = serde_json::from_slice(&extreme_bytes).unwrap();
    legal["id"] = serde_json::json!("legal-survey");
    let [w,d,h] = [0.3, 1.7, 3.14159];
    let p = Vec3::new(2034.17, -1720.61, 3.17);
    legal["width"] = serde_json::json!(w);
    legal["depth"] = serde_json::json!(d);
    legal["height"] = serde_json::json!(h);
    legal["placement"]["origin"] = serde_json::json!(p);
    let command: KernelCommandV2 = serde_json::from_value(legal).unwrap();
    let revision = session.revision();
    assert_eq!(session.execute(command).unwrap().revision, revision + 1);
    let b = session.body(&EntityIdV2("legal-survey".into())).unwrap();
    tomo_nurbs::brep::v2::validate::validate(b, 1e-9).unwrap();
    let mass = tomo_nurbs::brep::v2::measure::measure(b).unwrap();
    assert!((mass.volume - w*d*h).abs() < 1e-10);
    assert!((mass.area - 2.*(w*d+d*h+w*h)).abs() < 1e-10);
    assert!(mass.centroid.distance(p+Vec3::new(w,d,h)*0.5) < 1e-9);
}

// Each fixture is a minimized sequence of actual session commands, with
// independently derived mass properties, not a serialized success receipt.
// An open failure can become a success without changing this test, but no
// open case may publish incorrect geometry or panic. A fixed case must work.
#[derive(Debug, serde::Deserialize)]
struct ExpectedKernelBody {
    body_id: String,
    volume: f64,
    area: f64,
    centroid: tomo_geom::Vec3,
    euler: isize,
}

#[derive(serde::Deserialize)]
struct ExpectedKernelCurve {
    id: String,
    #[serde(flatten)]
    shape: ExpectedCurveShape,
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ExpectedCurveShape {
    Line { start: Vec3, end: Vec3, length: f64 },
    LinearPolyline { vertices: Vec<Vec3>, tolerance: f64 },
    ClampedSpline { degree: usize, knots: Vec<f64>, controls: Vec<[f64; 4]>, tolerance: f64 },
}

fn stored_curve<'a>(session: &'a KernelSessionV2, id: &str, label: &str) -> &'a Curve3D {
    match session.entity(&EntityIdV2(id.into())) {
        Some(KernelEntityV2::Curve { curve, .. }) => curve,
        _ => panic!("{label}: expected native curve {id}"),
    }
}

fn check_curve(session: &KernelSessionV2, want: &ExpectedKernelCurve, label: &str) {
    let actual = stored_curve(session, &want.id, label);
    match (&want.shape, actual) {
        (ExpectedCurveShape::Line { start, end, length }, Curve3D::Line { start: a, end: b }) => {
            assert_eq!((a, b), (start, end), "{label}: exact authored endpoints");
            assert!(
                (a.distance(*b) - length).abs() <= 1e-12,
                "{label}: line length"
            );
        }
        (
            ExpectedCurveShape::LinearPolyline {
                vertices,
                tolerance,
            },
            Curve3D::NurbsCurve { curve },
        ) => {
            assert!(*tolerance >= 0. && tolerance.is_finite());
            curve
                .validate()
                .unwrap_or_else(|e| panic!("{label}: invalid polyline: {e}"));
            assert_eq!(curve.degree, 1, "{label}: linear polyline degree");
            assert!(!curve.closed, "{label}: open linear polyline required");
            let n = curve.control_points.len();
            let (a, b) = curve.domain();
            assert!(
                curve.knots[..2] == [a, a]
                    && curve.knots[n..] == [b, b]
                    && curve.knots[1..=n].windows(2).all(|w| w[0] < w[1]),
                "{label}: clamped, continuous linear spans"
            );
            assert_eq!(n, vertices.len(), "{label}: every authored corner");
            for (p, v) in curve.control_points.iter().zip(vertices) {
                assert!(
                    p.pos.distance(*v) <= *tolerance,
                    "{label}: {:?} vs {v:?}",
                    p.pos
                );
            }
        }
        (
            ExpectedCurveShape::ClampedSpline { degree, knots, controls, tolerance },
            Curve3D::NurbsCurve { curve },
        ) => {
            curve.validate().unwrap();
            assert!(!curve.closed, "{label}: expected an open spline");
            assert_eq!(curve.degree, *degree, "{label}: spline degree");
            assert_eq!(&curve.knots, knots, "{label}: exact spline span domains");
            assert_eq!(curve.control_points.len(), controls.len(), "{label}: spline control count");
            for (i, (cp, &[x,y,z,w])) in curve.control_points.iter().zip(controls).enumerate() {
                let p = Vec3::new(x,y,z);
                if i == 0 || i + 1 == controls.len() {
                    assert_eq!(cp.pos, p, "{label}: authored spline end");
                }
                assert!(cp.pos.distance(p) <= *tolerance, "{label}: spline pole {i}");
                assert_eq!(cp.weight, w, "{label}: spline pole {i} weight");
            }
        }
        _ => panic!("{label}: wrong native curve kind for {}", want.id),
    }
}

#[derive(serde::Deserialize)]
struct ExpectedPlanarSheet {
    id: String,
    width: f64,
    depth: f64,
}

fn check_planar_sheet(session: &KernelSessionV2, want: &ExpectedPlanarSheet, label: &str) {
    use tomo_nurbs::brep::v2::{validate, ShellKind, Surface3D};
    let b = session.body(&EntityIdV2(want.id.clone())).unwrap();
    validate::validate(b, 1e-9).unwrap();
    assert!(matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Open));
    assert_eq!((b.faces.len(), b.edges.len(), b.vertices.len()), (1, 4, 4));
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("{label}: expected exact native sheet");
    };
    let (u0,u1) = surface.domain_u();
    let (v0,v1) = surface.domain_v();
    let a = surface.evaluate(u0,v0);
    let u = surface.evaluate(u1,v0)-a;
    let v = surface.evaluate(u0,v1)-a;
    assert!((u.length()-want.width).abs() <= 1e-12, "{label}: width");
    assert!((v.length()-want.depth).abs() <= 1e-12, "{label}: depth");
    assert!(u.dot(v).abs() <= 1e-12);
    assert!(surface.evaluate(u1,v1).distance(a+u+v) <= 1e-12);
}

#[derive(Debug, serde::Deserialize)]
struct ExpectedOpenSheet {
    body_id: String,
    area: f64,
    centroid: tomo_geom::Vec3,
    euler: isize,
    vertices: usize,
    edges: usize,
    faces: usize,
    surface_degree: [usize; 2],
    master_curves: Vec<tomo_nurbs::brep::v2::Curve3D>,
}

#[derive(Debug, serde::Deserialize)]
struct ExpectedOpenCylinder {
    body_id: String,
    area: f64,
    centroid: tomo_geom::Vec3,
    euler: isize,
    radius: f64,
    domain: tomo_nurbs::brep::v2::SurfaceDomain,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum RegressionStatus {
    Open,
    Fixed,
}

#[derive(serde::Deserialize)]
struct KernelFailure {
    commands: Vec<KernelCommandV2>,
    status: RegressionStatus,
    #[serde(default)]
    expected: Option<ExpectedKernelBody>,
    #[serde(default)]
    expected_bodies: Vec<ExpectedKernelBody>,
    #[serde(default)]
    expected_open_sheet: Option<ExpectedOpenSheet>,
    #[serde(default)]
    expected_open_cylinder: Option<ExpectedOpenCylinder>,
    #[serde(default)]
    expected_section_sweep: Option<ExpectedKernelBody>,
    #[serde(default)]
    expected_empty: bool,
    #[serde(default)]
    expected_rejection: bool,
    #[serde(default)]
    expected_planar_sheets: Vec<ExpectedPlanarSheet>,
    #[serde(default)]
    retained_body_ids: Vec<String>,
    #[serde(default)]
    expected_curves: Vec<ExpectedKernelCurve>,
    #[serde(default)]
    retained_curve_ids: Vec<String>,
}

// Independent readback of the *emitted* rational derivatives, not a check
// against input coefficients alone or an integration of viewport triangles.
fn open_sheet_moments(s: &tomo_nurbs::NurbsSurface, parts: usize) -> (f64, tomo_geom::Vec3) {
    const GAUSS: [(f64, f64); 3] = [
        (0.2386191860831969, 0.4679139345726910),
        (0.6612093864662645, 0.3607615730481386),
        (0.9324695142031521, 0.1713244923791704),
    ];
    let nodes = |knots: &[f64], (lo, hi): (f64, f64)| {
        let mut out = Vec::new();
        for p in knots
            .windows(2)
            .filter(|p| p[0] >= lo && p[1] <= hi && p[0] < p[1])
        {
            let h = (p[1] - p[0]) / (2. * parts as f64);
            for i in 0..parts {
                let q = p[0] + (2 * i + 1) as f64 * h;
                for (x, w) in GAUSS {
                    out.extend([(q - h * x, h * w), (q + h * x, h * w)]);
                }
            }
        }
        out
    };
    let us = nodes(&s.knots_u, s.domain_u());
    let vs = nodes(&s.knots_v, s.domain_v());
    let mut area = 0.;
    let mut moment = tomo_geom::Vec3::zero();
    for (u, wu) in us {
        for &(v, wv) in &vs {
            let (point, du, dv) = s.derivatives(u, v);
            let da = wu * wv * du.cross(dv).length();
            area += da;
            moment = moment + point * da;
        }
    }
    (area, moment * (1. / area))
}

fn check_open_sheet(session: &KernelSessionV2, want: &ExpectedOpenSheet, label: &str) {
    use tomo_nurbs::brep::v2::{command::EntityIdV2, validate::validate, ShellKind, Surface3D};
    let b = session.body(&EntityIdV2(want.body_id.clone())).unwrap();
    validate(b, 1e-9).unwrap_or_else(|e| panic!("{label}: invalid open B-Rep {e}"));
    assert!(matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Open));
    assert_eq!(
        (b.vertices.len(), b.edges.len(), b.faces.len()),
        (want.vertices, want.edges, want.faces)
    );
    assert_eq!(
        b.vertices.len() as isize - b.edges.len() as isize + b.faces.len() as isize,
        want.euler
    );
    assert_eq!(b.coedges.len(), b.edges.len());
    assert!(b.coedges.iter().all(|c| c.twin.is_none()));
    let [face] = b.faces.as_slice() else {
        panic!("{label}: one actual open chart required")
    };
    assert!(face.outer_loop.is_some() && face.inner_loops.is_empty());
    let Surface3D::NurbsSurface { surface } = &face.surface else {
        panic!("{label}: missing exact NURBS chart");
    };
    assert_eq!([surface.degree_u, surface.degree_v], want.surface_degree);
    assert_eq!(surface.domain_u(), (face.domain.u.min, face.domain.u.max));
    assert_eq!(surface.domain_v(), (face.domain.v.min, face.domain.v.max));
    for master in &want.master_curves {
        assert_eq!(
            b.edges.iter().filter(|e| &e.curve == master).count(),
            1,
            "{label}: authored master must survive once"
        );
    }
    let mut coarse = open_sheet_moments(surface, 2);
    let (area, local) = [4, 8, 16]
        .into_iter()
        .find_map(|parts| {
            let fine = open_sheet_moments(surface, parts);
            let converged = (fine.0 - coarse.0).abs() < 2e-9 && fine.1.distance(coarse.1) < 2e-9;
            coarse = fine;
            converged.then_some(fine)
        })
        .unwrap_or_else(|| panic!("{label}: quadrature convergence"));
    let center = b.placement.world_point(local).unwrap();
    assert!(
        (area - want.area).abs() <= 2e-8_f64.max(want.area.abs() * 2e-9),
        "{label}: open sheet area"
    );
    assert!(
        center.distance(want.centroid) <= 2e-8,
        "{label}: open sheet centroid"
    );
}

fn check_open_cylinder(
    session: &KernelSessionV2,
    want: &ExpectedOpenCylinder,
    source: &tomo_nurbs::brep::v2::BrepBodyV2,
    label: &str,
) {
    use tomo_nurbs::brep::v2::{
        command::EntityIdV2,
        measure::{measure, spline_area_bounds},
        validate::validate,
        Curve3D, ShellKind, Surface3D,
    };
    let b = session.body(&EntityIdV2(want.body_id.clone())).unwrap();
    validate(b, 1e-9).unwrap_or_else(|e| panic!("{label}: invalid open cylinder {e}"));
    assert!(matches!(b.shells.as_slice(), [shell] if shell.kind == ShellKind::Open));
    assert_eq!(b.placement, source.placement);
    assert_eq!(b.shells, source.shells);
    assert_eq!(b.loops, source.loops);
    assert_eq!(b.coedges, source.coedges);
    assert_eq!((b.vertices.len(), b.edges.len(), b.faces.len()), (4, 4, 1));
    assert_eq!(
        b.vertices.len() as isize - b.edges.len() as isize + b.faces.len() as isize,
        want.euler
    );
    assert_eq!(b.faces[0].id, source.faces[0].id);
    assert_eq!(b.faces[0].domain, want.domain);
    assert!(b.coedges.iter().all(|c| c.twin.is_none()));
    let Surface3D::Cylinder { frame, radius } = b.faces[0].surface else {
        panic!("{label}: missing actual analytic open cylinder");
    };
    let Surface3D::Cylinder {
        frame: original, ..
    } = source.faces[0].surface
    else {
        panic!("{label}: expected real analytic source");
    };
    assert_eq!(frame, original);
    assert_eq!(radius, want.radius);
    for (a, e) in source.edges.iter().zip(&b.edges) {
        assert_eq!(
            (&a.id, &a.start, &a.end, a.domain),
            (&e.id, &e.start, &e.end, e.domain)
        );
        match (&a.curve, &e.curve) {
            (
                Curve3D::Arc {
                    frame: f,
                    angles: u,
                    ..
                },
                Curve3D::Arc {
                    frame: g,
                    angles: v,
                    radius: r,
                },
            ) => {
                assert_eq!((f, u, *r), (g, v, radius));
            }
            (Curve3D::Line { .. }, Curve3D::Line { .. }) => {}
            _ => panic!("{label}: changed or fake circular rim/generator master"),
        }
    }
    let a = spline_area_bounds(b, 1e-9, 1e-10).unwrap();
    assert!(a.lower <= want.area && want.area <= a.upper && a.upper - a.lower <= 1e-10);
    let (u, v) = (want.domain.u, want.domain.v);
    let span = u.max - u.min;
    let center = frame.point_at(
        radius * (u.max.sin() - u.min.sin()) / span,
        radius * (u.min.cos() - u.max.cos()) / span,
    ) + frame.normal * (v.min + (v.max - v.min) / 2.);
    let world = b.placement.world_point(center).unwrap();
    assert!(
        world.distance(want.centroid) < 2e-8,
        "{label}: open cylinder area centroid"
    );
    assert!(
        measure(b).is_err(),
        "{label}: open cylinder has no solid moments"
    );
}

fn checked_closed_body<'a>(
    session: &'a KernelSessionV2,
    want: &ExpectedKernelBody,
    label: &str,
) -> &'a tomo_nurbs::brep::v2::BrepBodyV2 {
    use tomo_nurbs::brep::v2::{command::EntityIdV2, validate::validate, ShellKind, Surface3D};
    let body = session
        .body(&EntityIdV2(want.body_id.clone()))
        .unwrap_or_else(|e| panic!("{label}: expected body {}: {e}", want.body_id));
    validate(body, 1e-9).unwrap_or_else(|e| panic!("{label}: invalid B-Rep {e}"));
    assert!(
        !body.shells.is_empty() && body.shells.iter().all(|s| s.kind != ShellKind::Open),
        "{label}: open shell"
    );
    let mut uses = std::collections::BTreeMap::new();
    for c in &body.coedges {
        uses.entry(&c.edge).or_insert_with(Vec::new).push(c);
    }
    assert!(
        uses.len() == body.edges.len()
            && uses.values().all(|v| v.len() == 2
                && v[0].orientation != v[1].orientation
                && v[0].twin.as_ref() == Some(&v[1].id)
                && v[1].twin.as_ref() == Some(&v[0].id)),
        "{label}: edge incidence not closed and consistently oriented"
    );
    // An untrimmed natural sphere has two pole cells and one seam even
    // when the analytic representation intentionally stores no explicit edges.
    let e: isize = body
        .faces
        .iter()
        .map(|f| {
            if f.outer_loop.is_none() {
                match f.surface {
                    Surface3D::Sphere { .. } => 2,
                    Surface3D::Torus { .. } => 0,
                    _ => 1 - f.inner_loops.len() as isize,
                }
            } else {
                1 - f.inner_loops.len() as isize
            }
        })
        .sum();
    let chi = body.vertices.len() as isize - body.edges.len() as isize + e;
    assert_eq!(chi, want.euler, "{label}: Euler characteristic");
    body
}

fn check_body(
    session: &KernelSessionV2,
    want: &ExpectedKernelBody,
    label: &str,
    variable_fillet: bool,
) {
    use tomo_nurbs::brep::v2::measure::{measure, volume_centroid};
    let body = checked_closed_body(session, want, label);
    let (volume, area, centroid) = if variable_fillet {
        let m = volume_centroid(body, 1e-9).unwrap_or_else(|e| panic!("{label}: measure {e}"));
        let a = actual_geometry::variable_area(body)
            .unwrap_or_else(|e| panic!("{label}: actual section area {e}"));
        (m.volume, a, m.centroid)
    } else {
        let m = measure(body).unwrap_or_else(|e| panic!("{label}: measure {e}"));
        (m.volume, m.area, m.centroid)
    };
    assert!(
        volume.is_finite() && area.is_finite() && centroid.distance(want.centroid).is_finite(),
        "{label}: non-finite measure"
    );
    assert!(
        (volume - want.volume).abs() <= 1e-8_f64.max(want.volume.abs() * 2e-9),
        "{label}: volume {} vs {}",
        volume,
        want.volume
    );
    assert!(
        (area - want.area).abs() <= 2e-8_f64.max(want.area.abs() * 2e-9),
        "{label}: area {} vs {}",
        area,
        want.area
    );
    assert!(
        centroid.distance(want.centroid) <= 2e-8,
        "{label}: centroid {:?} vs {:?}",
        centroid,
        want.centroid
    );
}

fn check_section_sweep(session: &KernelSessionV2, want: &ExpectedKernelBody, label: &str) {
    use tomo_nurbs::brep::v2::{
        measure::{spline_area_bounds, volume_centroid},
        Surface3D,
    };
    const T: f64 = 1e-9;
    const AREA_WIDTH: f64 = 0.05;
    let b = checked_closed_body(session, want, label);
    assert!(
        b.faces.iter().filter(|f| matches!(f.surface, Surface3D::Plane { .. })).count() == 2
            && b.faces.iter().filter(|f| matches!(&f.surface, Surface3D::NurbsSurface { surface }
                if (surface.degree_u, surface.num_u, surface.degree_v, surface.num_v) == (1, 2, 2, 3)
                && surface.control_points.iter().any(|cp| cp.weight != 1.))).count() == b.faces.len() - 2,
        "{label}: missing the actual rational section-sweep walls or cap faces"
    );
    let m = volume_centroid(b, T).unwrap_or_else(|e| panic!("{label}: section moments {e}"));
    assert!(
        (m.volume - want.volume).abs() <= 1e-8_f64.max(want.volume.abs() * 2e-9),
        "{label}: section volume"
    );
    assert!(
        m.centroid.distance(want.centroid) <= 2e-8,
        "{label}: section centroid"
    );
    let a = spline_area_bounds(b, T, AREA_WIDTH)
        .unwrap_or_else(|e| panic!("{label}: certified section area {e}"));
    assert!(
        a.lower <= want.area && want.area <= a.upper && a.upper - a.lower <= AREA_WIDTH,
        "{label}: expected area {} not in the required certified interval {a:?}",
        want.area
    );
}

#[test]
fn replay_kernel_geometry_failure_corpus() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/failures/kernel");
    let mut fixtures: Vec<_> = std::fs::read_dir(dir)
        .expect("kernel corpus directory")
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    fixtures.sort();
    assert!(
        !fixtures.is_empty(),
        "kernel failure corpus must not be empty"
    );
    let (mut fixed, mut recovered, mut open) = (0, 0, 0);
    for path in fixtures {
        let label = path.file_name().unwrap().to_string_lossy();
        let mut case: KernelFailure = serde_json::from_slice(&std::fs::read(&path).unwrap())
            .unwrap_or_else(|e| panic!("{label}: invalid fixture JSON: {e}"));
        let last = case.commands.pop().expect("at least one command");
        let variable_fillet = matches!(last, KernelCommandV2::VariableFilletEdge { .. });
        let mut session = KernelSessionV2::new("kernel-corpus").unwrap();
        for cmd in case.commands {
            session
                .execute(cmd)
                .unwrap_or_else(|e| panic!("{label}: setup must succeed: {e}"));
        }
        let before = session.export_checkpoint_json().unwrap();
        let cylinder_source = case.expected_open_cylinder.as_ref().map(|want| {
            session
                .body(&tomo_nurbs::brep::v2::command::EntityIdV2(
                    want.body_id.clone(),
                ))
                .unwrap()
                .clone()
        });
        let retained_curves: Vec<_> = case
            .retained_curve_ids
            .iter()
            .map(|id| (id.as_str(), stored_curve(&session, id, &label).clone()))
            .collect();
        let retained: Vec<_> = case
            .retained_body_ids
            .iter()
            .map(|id| {
                let id = tomo_nurbs::brep::v2::command::EntityIdV2(id.clone());
                let original = session
                    .body(&id)
                    .unwrap_or_else(|e| panic!("{label}: retained input {e}"))
                    .clone();
                (id, original)
            })
            .collect();
        // Unwinding the public command entry also fails the test directly.
        if case.expected_rejection {
            assert!(matches!(session.execute(last), Err(KernelSessionErrorV2::Geometry(_))),
                "{label}: invalid geometry accepted");
            assert_eq!(session.export_checkpoint_json().unwrap(), before,
                "{label}: rejection mutated input");
            match case.status {
                RegressionStatus::Fixed => fixed += 1,
                RegressionStatus::Open => recovered += 1,
            }
            continue;
        }
        match session.execute(last) {
            Err(e @ KernelSessionErrorV2::Geometry(_))
                if matches!(case.status, RegressionStatus::Open) =>
            {
                assert_eq!(
                    session.export_checkpoint_json().unwrap(),
                    before,
                    "{label}: rejected command mutated input"
                );
                open += 1;
                println!("kernel_corpus {label}: open controlled refusal: {e}");
                continue;
            }
            Err(e) => panic!("{label}: fixed geometric operation refused: {e}"),
            Ok(_) => {}
        }
        if let Some(w) = case.expected {
            case.expected_bodies.push(w);
        }
        assert!(
            case.expected_empty
                || !case.expected_bodies.is_empty()
                || case.expected_open_sheet.is_some()
                || case.expected_open_cylinder.is_some()
                || case.expected_section_sweep.is_some()
                || !case.expected_curves.is_empty()
                || !case.expected_planar_sheets.is_empty(),
            "{label}: missing independent oracle"
        );
        for want in &case.expected_bodies {
            check_body(&session, want, &label, variable_fillet);
        }
        if let Some(want) = &case.expected_open_sheet {
            check_open_sheet(&session, want, &label);
        }
        if let Some(want) = &case.expected_open_cylinder {
            check_open_cylinder(&session, want, cylinder_source.as_ref().unwrap(), &label);
        }
        if let Some(want) = &case.expected_section_sweep {
            check_section_sweep(&session, want, &label);
        }
        for want in &case.expected_planar_sheets {
            check_planar_sheet(&session, want, &label);
        }
        for (id, original) in retained {
            assert_eq!(
                session.body(&id).unwrap(),
                &original,
                "{label}: changed retained operand"
            );
        }
        let expected_ids = case
            .expected_bodies
            .iter()
            .map(|w| w.body_id.as_str())
            .chain(case.expected_open_sheet.iter().map(|w| w.body_id.as_str()))
            .chain(
                case.expected_open_cylinder
                    .iter()
                    .map(|w| w.body_id.as_str()),
            )
            .chain(
                case.expected_section_sweep
                    .iter()
                    .map(|w| w.body_id.as_str()),
            )
            .chain(case.expected_planar_sheets.iter().map(|w| w.id.as_str()))
            .chain(case.retained_body_ids.iter().map(String::as_str))
            .collect::<std::collections::BTreeSet<_>>();
        let got_ids = session
            .entities()
            .filter(|(_, e)| e.body().is_some())
            .map(|(id, _)| id.0.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(got_ids, expected_ids, "{label}: actual output identities");
        if !case.expected_curves.is_empty() || !retained_curves.is_empty() {
            for want in &case.expected_curves {
                check_curve(&session, want, &label);
            }
            for (id, original) in &retained_curves {
                assert_eq!(
                    stored_curve(&session, id, &label),
                    original,
                    "{label}: changed retained curve"
                );
            }
            let expected_ids = case
                .expected_curves
                .iter()
                .map(|w| w.id.as_str())
                .chain(retained_curves.iter().map(|(id, _)| *id))
                .collect::<std::collections::BTreeSet<_>>();
            let got_ids = session
                .entities()
                .filter(|(_, e)| matches!(e, KernelEntityV2::Curve { .. }))
                .map(|(id, _)| id.0.as_str())
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(got_ids, expected_ids, "{label}: actual curve identities");
        }
        match case.status {
            RegressionStatus::Fixed => fixed += 1,
            RegressionStatus::Open => recovered += 1,
        }
    }
    println!("kernel_corpus fixed={fixed} recovered_open={recovered} unresolved={open}");
}
