//! Zero-panic regression tests for `KernelSessionV2` driven by `corpus/failures/`.
use std::path::Path;
use tomo_nurbs::brep::v2::command::KernelCommandV2;
use tomo_nurbs::brep::v2::session::{KernelSessionErrorV2, KernelSessionV2};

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

    // Extreme / degenerate Box command must fail cleanly without panicking.
    let extreme_json =
        String::from_utf8_lossy(&fixture_bytes("extreme_box_command.json")).into_owned();
    if let Ok(cmd) = serde_json::from_str::<KernelCommandV2>(&extreme_json) {
        let _ = session.execute(cmd);
    }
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
    expected_empty: bool,
    #[serde(default)]
    expected_rejection: bool,
    #[serde(default)]
    retained_body_ids: Vec<String>,
}

fn check_body(
    session: &KernelSessionV2,
    want: &ExpectedKernelBody,
    label: &str,
    variable_fillet: bool,
) {
    use tomo_nurbs::brep::v2::{
        command::EntityIdV2,
        measure::{measure, volume_centroid},
        validate::validate,
        ShellKind, Surface3D,
    };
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
            assert!(matches!(case.status, RegressionStatus::Fixed), "{label}: expected rejection is a fixed regression");
            assert!(matches!(session.execute(last), Err(KernelSessionErrorV2::Geometry(_))),
                "{label}: nonclosed or invalid geometry was accepted");
            assert_eq!(session.export_checkpoint_json().unwrap(), before,
                "{label}: rejected command changed its source");
            fixed += 1;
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
            case.expected_empty || !case.expected_bodies.is_empty(),
            "{label}: missing independent oracle"
        );
        for want in &case.expected_bodies {
            check_body(&session, want, &label, variable_fillet);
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
            .chain(case.retained_body_ids.iter().map(String::as_str))
            .collect::<std::collections::BTreeSet<_>>();
        let got_ids = session
            .entities()
            .filter(|(_, e)| e.body().is_some())
            .map(|(id, _)| id.0.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(got_ids, expected_ids, "{label}: actual output identities");
        match case.status {
            RegressionStatus::Fixed => fixed += 1,
            RegressionStatus::Open => recovered += 1,
        }
    }
    println!("kernel_corpus fixed={fixed} recovered_open={recovered} unresolved={open}");
}
