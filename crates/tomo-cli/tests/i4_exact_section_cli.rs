//! Actual analytic source checkpoints, cold section CLI and MCP readback.
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    primitives,
    session::KernelSessionV2,
    step_io::{write_step, StepSchema},
    sweep_extrude::{
        create_extrude_profile, create_heightfield_solid, PlanarProfile, ProfileSegment,
    },
    BodyId, BrepBodyV2, RigidPlacement,
};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("tomo-i4-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn p(x: f64, y: f64, z: f64) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: Vec3::new(x, y, z),
        ..Plane::xy()
    })
    .unwrap()
}
fn plane(origin: Vec3, x: Vec3, y: Vec3, n: Vec3) -> Plane {
    Plane {
        origin,
        x_axis: x,
        y_axis: y,
        normal: n,
    }
}
fn point(v: Vec3) -> Value {
    json!({"x":v.x,"y":v.y,"z":v.z})
}
fn frame(p: Plane) -> Value {
    json!({"origin":point(p.origin),"x_axis":point(p.x_axis),"y_axis":point(p.y_axis),"normal":point(p.normal)})
}
fn ring(a: f64, b: f64) -> Vec<ProfileSegment> {
    let p = [[a, a], [b, a], [b, b], [a, b]];
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}
fn source(bodies: Vec<BrepBodyV2>) -> String {
    let mut s = KernelSessionV2::new("i4-public-source").unwrap();
    s.import_bodies_atomic_at(0, bodies).unwrap();
    s.export_checkpoint_json().unwrap()
}
fn run_case(
    d: &Scratch,
    name: &str,
    bodies: Vec<BrepBodyV2>,
    body_id: &str,
    cut: Plane,
    extra: &[&str],
    formats: &[&str],
    area: f64,
    hatches: usize,
) {
    let selected = bodies.iter().find(|b| b.id.0 == body_id).unwrap();
    let step = write_step(selected, StepSchema::Ap242).unwrap();
    let source = source(bodies);
    let file = format!("{name}-source.json");
    fs::write(d.0.join(&file), &source).unwrap();
    fs::write(d.0.join(format!("{name}-source.step")), step).unwrap();
    fs::write(
        d.0.join(format!("{name}-plane.json")),
        frame(cut).to_string(),
    )
    .unwrap();
    let chart = frame(cut).to_string();
    let mut receipts = vec![];
    for fmt in formats {
        let target = format!("{name}.{fmt}");
        let mut args = vec![
            "section",
            &file,
            "--body-id",
            body_id,
            "--expect-revision",
            "1",
            "--local-frame",
            &chart,
            "--out",
            &target,
        ];
        args.extend_from_slice(extra);
        let out = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&d.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{name}/{fmt}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!((r["area_m2"].as_f64().unwrap() - area).abs() < 1e-6);
        assert_eq!(r["hatch"].as_array().map_or(0, Vec::len), hatches);
        receipts.push(r);
        assert!(d.0.join(target).exists());
    }
    fs::write(
        d.0.join(format!("{name}-receipts.json")),
        serde_json::to_vec_pretty(&receipts).unwrap(),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(d.0.join(&file)).unwrap(), source);
    if name == "direction" {
        let mut child = Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(["mcp", "--profile", "exact-section"])
            .current_dir(&d.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        for v in [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"i4"}}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"tomo3d_section","arguments":{"schema":"tomo.section-request/1","checkpoint":source,"body_id":body_id,"expected_revision":1,"local_frame":frame(cut),"tolerance_m":1e-9,"hatch":{"spacing_m":3.,"phase_m":1.5,"direction_x":3.,"direction_y":4.},"format":"svg"}}}),
        ] {
            writeln!(stdin, "{v}").unwrap()
        }
        drop(stdin);
        let o = child.wait_with_output().unwrap();
        assert!(o.status.success());
        let rows = String::from_utf8(o.stdout).unwrap();
        let last: Value = serde_json::from_str(rows.lines().last().unwrap()).unwrap();
        assert_eq!(last["result"]["isError"], false);
        let last = &last["result"]["structuredContent"]["section"];
        assert_eq!(last["hatch"], receipts[0]["hatch"]);
        assert_eq!(
            last["drawing"].as_str().unwrap(),
            fs::read_to_string(d.0.join("direction.svg")).unwrap()
        );
        fs::write(d.0.join("direction-mcp.json"), last.to_string()).unwrap();
    }
    if let Some(dest) = std::env::var_os("TOMO_I4_WITNESS") {
        let dest = PathBuf::from(dest);
        for e in fs::read_dir(&d.0).unwrap() {
            let e = e.unwrap();
            fs::copy(e.path(), dest.join(e.file_name())).unwrap();
        }
    }
}
#[test]
fn real_oblique_conics_and_mixed_curved_hatch() {
    let d = Scratch::new();
    let pose = p(0., 0., 0.);
    let b = primitives::create_cylinder(BodyId("ellipse".into()), pose, 20., 64.).unwrap();
    let q = plane(
        Vec3::new(0., 0., 32.),
        Vec3::new(4., 0., -3.),
        Vec3::unit_y(),
        Vec3::new(3., 0., 4.),
    );
    run_case(
        &d,
        "ellipse",
        vec![b],
        "ellipse",
        q,
        &["--hatch-spacing-m", "12", "--hatch-phase-m", "0"],
        &["json", "dxf", "svg"],
        500. * std::f64::consts::PI,
        3,
    );
    let b = primitives::create_sphere(BodyId("sphere".into()), pose, 65.).unwrap();
    let q = plane(
        Vec3::new(0., 0., 75.),
        Vec3::new(4., 0., 3.),
        Vec3::unit_y(),
        Vec3::new(-3., 0., 4.),
    );
    run_case(
        &d,
        "sphere",
        vec![b],
        "sphere",
        q,
        &["--hatch-spacing-m", "15", "--hatch-phase-m", "0"],
        &["json", "dxf", "svg"],
        625. * std::f64::consts::PI,
        3,
    );
    let b = primitives::create_cone(BodyId("cone".into()), pose, 6., 24.).unwrap();
    let q = plane(
        Vec3::new(0., 0., 9.),
        Vec3::new(1., 0., 1.),
        Vec3::unit_y(),
        Vec3::new(-1., 0., 1.),
    );
    run_case(
        &d,
        "cone",
        vec![b],
        "cone",
        q,
        &[],
        &["json"],
        60. * std::f64::consts::PI * (2f64 / 15.).sqrt(),
        0,
    );
    let b = create_extrude_profile(
        BodyId("round-void".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: ring(-10., 10.),
            holes: vec![vec![ProfileSegment::Arc {
                center: [0., 0.],
                radius: 5.,
                start_angle: 0.,
                sweep_angle: std::f64::consts::TAU,
            }]],
        },
        Vec3::new(0., 0., 4.),
        1e-9,
    )
    .unwrap();
    let q = Plane {
        origin: Vec3::new(0., 0., 2.),
        ..Plane::xy()
    };
    run_case(
        &d,
        "round-void",
        vec![b],
        "round-void",
        q,
        &["--hatch-spacing-m", "6", "--hatch-phase-m", "3"],
        &["json", "dxf", "svg"],
        400. - 25. * std::f64::consts::PI,
        6,
    );
}
#[test]
fn real_directional_hatch_and_tilted_roof() {
    let d = Scratch::new();
    let b = create_extrude_profile(
        BodyId("direction".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: ring(0., 12.),
            holes: vec![ring(3., 9.)],
        },
        Vec3::new(0., 0., 4.),
        1e-9,
    )
    .unwrap();
    run_case(
        &d,
        "direction",
        vec![b],
        "direction",
        Plane {
            origin: Vec3::new(0., 0., 2.),
            ..Plane::xy()
        },
        &[
            "--hatch-spacing-m",
            "3",
            "--hatch-phase-m",
            "1.5",
            "--hatch-direction-x",
            "3",
            "--hatch-direction-y",
            "4",
        ],
        &["json", "dxf", "svg"],
        108.,
        8,
    );
    let k = vec![0., 0., 0., 1., 1., 1.];
    let pts = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                tomo_nurbs::ControlPoint::unweighted(Vec3::new(
                    3. * i as f64,
                    6. * j as f64,
                    4. + (7. - i as f64) * j as f64 * 0.5,
                ))
            })
        })
        .collect();
    let s = tomo_nurbs::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, pts).unwrap();
    let b = create_heightfield_solid(BodyId("tilted-roof".into()), Plane::xy(), 6., 12., &s, 1e-9)
        .unwrap();
    let q = plane(
        Vec3::new(0., 0., 3.),
        Vec3::unit_x(),
        Vec3::new(0., 4., 3.),
        Vec3::new(0., -3., 4.),
    );
    run_case(
        &d,
        "tilted-roof",
        vec![b],
        "tilted-roof",
        q,
        &[],
        &["json", "dxf"],
        45. * std::f64::consts::LN_2,
        0,
    );
}
#[test]
fn actual_mixed_curved_background_drawing() {
    let d = Scratch::new();
    let cut = primitives::create_box(BodyId("cut".into()), p(-8., 12., 4.), 4., 2., 8.).unwrap();
    let rear =
        primitives::create_box(BodyId("rear".into()), p(-8., -3., -8.), 64., 6., 1.).unwrap();
    let sphere = primitives::create_sphere(BodyId("sphere".into()), p(0., 0., 0.), 5.).unwrap();
    let c1 =
        primitives::create_cylinder(BodyId("column-1".into()), p(16., 0., 0.), 5., 4.).unwrap();
    let c2 =
        primitives::create_cylinder(BodyId("column-2".into()), p(32., 0., 0.), 5., 4.).unwrap();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let cps = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                tomo_nurbs::ControlPoint::unweighted(Vec3::new(
                    4. * i as f64,
                    4. * j as f64,
                    if i == 1 && j == 1 { 6. } else { 2. },
                ))
            })
        })
        .collect();
    let s = tomo_nurbs::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cps).unwrap();
    let roof = create_heightfield_solid(
        BodyId("roof".into()),
        p(44., -4., 0.).frame(),
        8.,
        8.,
        &s,
        1e-9,
    )
    .unwrap();
    let front = primitives::create_sphere(BodyId("front".into()), p(0., 0., 10.), 1.).unwrap();
    let q = Plane {
        origin: Vec3::new(0., 0., 4.),
        ..Plane::xy()
    };
    run_case(
        &d,
        "background",
        vec![cut, rear, sphere, c1, c2, roof, front],
        "cut",
        q,
        &[
            "--background",
            "--hatch-spacing-m",
            "0.5",
            "--hatch-phase-m",
            "0.25",
        ],
        &["json", "dxf", "svg"],
        8.,
        4,
    );
}
#[test]
fn actual_weighted_roof_metric_spline_and_certified_interval() {
    let d = Scratch::new();
    let k = vec![0., 0., 0., 1., 1., 1.];
    let pts = (0..3)
        .flat_map(|i| {
            (0..3).map(move |j| {
                tomo_nurbs::ControlPoint::new(
                    Vec3::new(
                        14.5 * i as f64,
                        21.75 * j as f64,
                        if i == 1 && j == 1 {
                            4. + 551. / 64.
                        } else {
                            4.
                        },
                    ),
                    if i == 1 && j == 1 { 0.5 } else { 1. },
                )
            })
        })
        .collect();
    let s = tomo_nurbs::NurbsSurface::new(2, 2, k.clone(), k, 3, 3, pts).unwrap();
    let b = create_heightfield_solid(
        BodyId("weighted-roof".into()),
        Plane::xy(),
        29.,
        43.5,
        &s,
        1e-9,
    )
    .unwrap();
    let q = plane(
        Vec3::new(0., 10.875, 0.),
        Vec3::new(4., 3., 0.),
        Vec3::unit_z(),
        Vec3::new(3., -4., 0.),
    );
    run_case(
        &d,
        "weighted-roof",
        vec![b],
        "weighted-roof",
        q,
        &[],
        &["json", "dxf"],
        173.93718924832288,
        0,
    );
    let r: Value =
        serde_json::from_str(&fs::read_to_string(d.0.join("weighted-roof.json")).unwrap()).unwrap();
    assert_eq!(r["area_kind"], "certified_interval_midpoint");
    let a = r["area_bounds_m2"].as_array().unwrap();
    assert!(
        a[0].as_f64().unwrap() <= 173.93718924832288
            && a[1].as_f64().unwrap() >= 173.93718924832288
    );
}
#[test]
fn exact_section_negative_refuses_atomically() {
    let d = Scratch::new();
    let b = primitives::create_cylinder(BodyId("c".into()), p(0., 0., 0.), 5., 10.).unwrap();
    let s = source(vec![b]);
    fs::write(d.0.join("source.json"), &s).unwrap();
    let run = |extra: &[&str]| {
        let mut a = vec![
            "section",
            "source.json",
            "--body-id",
            "c",
            "--expect-revision",
            "1",
            "--local-axis",
            "z",
            "--offset-m",
            "4",
            "--out",
            "refused.dxf",
        ];
        a.extend_from_slice(extra);
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(a)
            .current_dir(&d.0)
            .output()
            .unwrap()
    };
    for e in [
        vec!["--hatch-spacing-m", "2", "--hatch-phase-m", "0"],
        vec![
            "--hatch-spacing-m",
            "3",
            "--hatch-phase-m",
            "0",
            "--hatch-angle-deg",
            "45",
        ],
        vec![
            "--hatch-spacing-m",
            "3",
            "--hatch-phase-m",
            "0",
            "--hatch-direction-x",
            "1",
            "--hatch-direction-y",
            "1",
        ],
    ] {
        assert!(!run(&e).status.success());
        assert!(!d.0.join("refused.dxf").exists());
    }
    assert!(run(&[]).status.success());
    let a = fs::read(d.0.join("refused.dxf")).unwrap();
    assert!(!run(&[]).status.success());
    assert_eq!(a, fs::read(d.0.join("refused.dxf")).unwrap());
    assert_eq!(fs::read_to_string(d.0.join("source.json")).unwrap(), s);
}
