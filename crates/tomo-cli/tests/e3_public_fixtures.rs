//! Public, deterministic architectural witnesses authored through the exact APIs.
//! `TOMO_E3_FIXTURE_OUT=<new-directory> cargo test -p tomo-cli --test
//! e3_public_fixtures e3_public_fixture_generator -- --nocapture`
//! No private drawing, environment-dependent IDs, mesh surrogate or ignored test.
//! Without the environment variable all construction/assertions still execute.
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EdgeTargetV2, EntityIdV2, KernelCommandV2},
    measure::{measure, volume_centroid},
    primitives::create_box,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    sweep_extrude::{create_extrude_profile, create_planar_srf, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, BrepV2Error, Curve3D, FaceId, ParameterRange, RigidPlacement,
};
use tomo_nurbs::io_3dm_v2::{write_native_3dm_document, Native3dmWriteVersion};

const T: f64 = 1e-9;
const NATIVE: &[u8] = include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm");
type Files = BTreeMap<String, Vec<u8>>;

fn ring(x: f64, y: f64, width: f64, depth: f64) -> Vec<ProfileSegment> {
    let p = [
        [x, y],
        [x + width, y],
        [x + width, y + depth],
        [x, y + depth],
    ];
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}
fn profile(z: f64, outer: Vec<ProfileSegment>, holes: Vec<Vec<ProfileSegment>>) -> PlanarProfile {
    PlanarProfile {
        frame: Plane {
            origin: Vec3::new(0., 0., z),
            ..Plane::xy()
        },
        outer,
        holes,
    }
}
fn extrude(id: &str, p: PlanarProfile, height: f64) -> BrepBodyV2 {
    create_extrude_profile(BodyId(id.into()), &p, Vec3::new(0., 0., height), T).unwrap()
}
fn session(name: &str, bodies: Vec<BrepBodyV2>) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new(format!("e3-public-{name}")).unwrap();
    s.import_bodies_atomic_at(0, bodies).unwrap();
    s
}
fn checkpoint(files: &mut Files, name: &str, s: &KernelSessionV2) {
    let text = s.export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("e3-public-cold-check", &text).unwrap();
    assert!(s.entities().eq(cold.entities()));
    assert_eq!(s.history_depths(), cold.history_depths());
    assert_eq!(s.document_graph(), cold.document_graph());
    assert!(files
        .insert(format!("{name}.checkpoint.json"), text.into_bytes())
        .is_none());
}
fn batch(files: &mut Files, name: &str, revision: u64, commands: Vec<KernelCommandV2>) {
    files.insert(
        format!("{name}.commands.json"),
        serde_json::to_vec_pretty(&json!({
            "schema":"tomo.cli.kernel-batch/1", "expected_revision":revision, "commands":commands
        }))
        .unwrap(),
    );
}
fn step(files: &mut Files, name: &str, body: &BrepBodyV2) {
    validate(body, T).unwrap();
    for (label, schema) in [("ap214", StepSchema::Ap214), ("ap242", StepSchema::Ap242)] {
        let text = write_step(body, schema).unwrap();
        assert!(!text.contains("TESSELLATED"));
        let restored = read_step(&text).unwrap();
        assert_eq!(&restored, body);
        files.insert(format!("{name}-{label}.step"), text.into_bytes());
    }
}
fn edited(
    files: &mut Files,
    name: &str,
    mut s: KernelSessionV2,
    cmd: KernelCommandV2,
    id: &str,
) -> BrepBodyV2 {
    checkpoint(files, &format!("{name}-start"), &s);
    batch(files, name, s.revision(), vec![cmd.clone()]);
    s.execute(cmd).unwrap();
    let body = s.body(&EntityIdV2(id.into())).unwrap().clone();
    validate(&body, T).unwrap();
    assert!(body.coedges.iter().all(|c| c.twin.is_some()));
    checkpoint(files, name, &s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&EntityIdV2(id.into())).unwrap(), &body);
    step(files, name, &body);
    body
}

fn generate() -> Files {
    let mut files = Files::new();
    // V = (8*4-2)*1/4; A = 2*(32-2)+(24+8)/4.
    let panel = extrude(
        "panel",
        profile(
            0.,
            ring(0., 0., 8., 4.),
            vec![ring(1., 1., 1., 1.), ring(5., 1., 1., 1.)],
        ),
        0.25,
    );
    let mass = measure(&panel).unwrap();
    assert_eq!((mass.volume, mass.area), (7.5, 68.));
    checkpoint(&mut files, "panel", &session("panel", vec![panel.clone()]));
    step(&mut files, "panel", &panel);

    let stock = extrude(
        "doorway-wall",
        profile(0., ring(0., 0., 8., 1.), vec![]),
        4.,
    );
    let tool = extrude(
        "doorway-tool",
        profile(0., ring(2., -1., 3., 4.), vec![]),
        3.,
    );
    let difference = serde_json::from_value(json!({"type":"boolean", "operation":"difference",
        "left":"doorway-wall", "right":"doorway-tool"}))
    .unwrap();
    let doorway = edited(
        &mut files,
        "doorway",
        session("doorway", vec![stock, tool]),
        difference,
        "doorway-wall",
    );
    let m = measure(&doorway).unwrap();
    assert!((m.volume - 23.).abs() < 1e-10 && (m.area - 76.).abs() < 1e-10);

    let stock = create_box(
        BodyId("fillet-host".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap();
    // Select by exact authored geometry, never an incidental vector index.
    let edge = stock
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve, Curve3D::Line { start, end }
        if (start.x, start.y, end.x, end.y) == (0., 0., 0., 0.))
        })
        .unwrap()
        .id
        .clone();
    let cmd = KernelCommandV2::VariableFilletEdge {
        target: EdgeTargetV2 {
            body: stock.id.clone(),
            edge,
        },
        start_radius: 0.5,
        end_radius: 1.,
        new_face: FaceId("variable".into()),
    };
    let variable = edited(
        &mut files,
        "variable-fillet",
        session("variable-fillet", vec![stock]),
        cmd,
        "fillet-host",
    );
    let v = volume_centroid(&variable, T).unwrap().volume;
    assert!((v - (24. - 7. / 6. * (1. - std::f64::consts::FRAC_PI_4))).abs() < 1e-12);

    let arc = |radius, start_angle, sweep_angle| ProfileSegment::Arc {
        center: [0., 0.],
        radius,
        start_angle,
        sweep_angle,
    };
    let line = |start, end| ProfileSegment::Line { start, end };
    let half_pi = std::f64::consts::FRAC_PI_2;
    let wall = extrude(
        "wall",
        profile(
            0.,
            vec![
                arc(5., 0., half_pi),
                line([0., 5.], [0., 4.]),
                arc(4., half_pi, -half_pi),
                line([4., 0.], [5., 0.]),
            ],
            vec![],
        ),
        8.,
    );
    let before = measure(&wall).unwrap();
    let cmd = KernelCommandV2::CutOpening {
        body: wall.id.clone(),
        outer_face: FaceId("side:0:0".into()),
        inner_face: FaceId("side:0:2".into()),
        angle_range: ParameterRange { min: 0.3, max: 0.8 },
        sweep_range: ParameterRange {
            min: 0.25,
            max: 0.75,
        },
    };
    let opened = edited(
        &mut files,
        "curved-wall",
        session("curved-wall", vec![wall]),
        cmd,
        "wall",
    );
    assert!((before.volume - measure(&opened).unwrap().volume - 9.).abs() < 1e-10);

    // HLR fixture is explicitly TWO OPEN PLANAR SHEETS, not a closed solid.
    // One bounded aperture reveals two horizontal trace edges.
    let trace = create_planar_srf(
        BodyId("trace".into()),
        &profile(0., ring(-4., 3., 16., 1.), vec![]),
        T,
    )
    .unwrap();
    let mask = create_planar_srf(
        BodyId("panel".into()),
        &profile(2., ring(0., 0., 8., 8.), vec![ring(2., 2., 2., 3.)]),
        T,
    )
    .unwrap();
    checkpoint(
        &mut files,
        "opening",
        &session("opening", vec![trace, mask]),
    );

    // Exact original native document; opaque source tables are not dropped to
    // manufacture an apparent successful roundtrip. Export is a negative case.
    let mut native = KernelSessionV2::new("e3-public-native3dm").unwrap();
    let cmd = KernelCommandV2::Import3dmDocument {
        bytes: NATIVE.to_vec(),
    };
    batch(&mut files, "native3dm", 0, vec![cmd.clone()]);
    native.execute(cmd).unwrap();
    checkpoint(&mut files, "native3dm", &native);
    files.insert("native3dm-source.3dm".into(), NATIVE.to_vec());
    let unchanged = native.export_checkpoint_json().unwrap();
    for version in [Native3dmWriteVersion::V7, Native3dmWriteVersion::V8] {
        assert!(matches!(write_native_3dm_document(&native, version),
            Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("opaque")));
    }
    assert_eq!(native.export_checkpoint_json().unwrap(), unchanged);
    files.insert("fixture-invariants.json".into(), serde_json::to_vec_pretty(&json!({
        "schema":"tomo.bench.public-fixtures/1", "units":"metres", "private_inputs":false,
        "panel":{"body_id":"panel", "volume":7.5, "area":68.0, "closed":true},
        "doorway":{"body_id":"doorway-wall", "volume":23.0, "area":76.0, "closed":true},
        "variable-fillet":{"body_id":"fillet-host", "volume":v, "closed":true,
            "scope":"affine normal-section radius; not arbitrary rolling-ball fillet"},
        "curved-wall":{"body_id":"wall", "removed_volume":9.0, "closed":true,
            "scope":"certified bounded coaxial radial opening"},
        "opening":{"body_id":"trace", "closed":false, "view":"top", "aperture_count":1,
            "horizontal_visible_intervals":[[-4.0,0.0],[2.0,4.0],[8.0,12.0]],
            "horizontal_hidden_intervals":[[0.0,2.0],[4.0,8.0]]},
        "native3dm":{"source":"stage2_mixed_mm.3dm", "import":true, "export":"unsupported_opaque_tables",
            "note":"Original source bytes and opaque-table inventory retained; no sanitized substitute"},
        "skp":{"status":"not_generated", "reason":"No exact native SKP writer is claimed"}
    })).unwrap());
    files
}

fn publish(dir: &Path, files: &Files) {
    std::fs::create_dir_all(dir).unwrap();
    // Preflight every filename before any write; an unrelated existing artifact
    // is never replaced. Repeated identical fixture publication is idempotent.
    for (name, bytes) in files {
        let path = dir.join(name);
        if path.exists() {
            assert_eq!(
                std::fs::read(&path).unwrap(),
                *bytes,
                "refuse differing existing {}",
                path.display()
            );
        }
    }
    for (name, bytes) in files {
        let path = dir.join(name);
        if !path.exists() {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            file.write_all(bytes).unwrap();
            file.sync_all().unwrap();
        }
    }
}

#[test]
fn e3_public_fixture_generator() {
    let fixtures = generate();
    assert_eq!(
        fixtures,
        generate(),
        "authored outputs must be byte deterministic"
    );
    if let Some(dir) = std::env::var_os("TOMO_E3_FIXTURE_OUT") {
        publish(Path::new(&dir), &fixtures);
        eprintln!("wrote {} exact public fixture artifacts", fixtures.len());
    }
}
